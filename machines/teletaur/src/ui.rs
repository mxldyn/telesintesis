use crate::file::{self, TeletaurFile};
use crate::model::*;
use crate::synth::{cutoff_hz, env_secs, lfo_hz};
use crate::{Cmd, Shared};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use rtrb::Producer;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_ui::{HostView, MachineUi};

const STEP_KEYS: [char; STEPS] = ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'a', 's', 'd', 'f', 'g', 'h', 'j', 'k'];
pub const CC_PARAMS: [u8; 7] = [70, 71, 72, 73, 74, 75, 76];
/// Ancho de la etiqueta de fila y de cada paso en la grilla.
const LABEL_W: usize = 9;
const CELL_W: usize = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Prefix {
    Pattern,
    Length,
    Accent,
    Slide,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    Patch,
    Step(usize),
}

pub struct TeletaurUi {
    tx: Producer<Cmd>,
    shared: Arc<Shared>,
    bank: Bank,
    page: usize,
    param: usize,
    target: Target,
    prefix: Option<Prefix>,
    clipboard: Option<Pattern>,
    message: String,
}

impl TeletaurUi {
    pub(crate) fn new(tx: Producer<Cmd>, shared: Arc<Shared>) -> Self {
        Self {
            tx,
            shared,
            bank: Bank::default(),
            page: 0,
            param: 0,
            target: Target::Patch,
            prefix: None,
            clipboard: None,
            message: String::new(),
        }
    }

    fn send(&mut self, cmd: Cmd) {
        if self.tx.push(cmd).is_err() {
            self.message = "cola de comandos llena".into();
        }
    }

    fn pattern_index(&self) -> usize {
        self.shared.pattern.load(Ordering::Relaxed).clamp(0, PATTERNS as i32 - 1) as usize
    }

    fn current_param(&self) -> Param {
        let params = PAGES[self.page].1;
        params[self.param.min(params.len() - 1)]
    }

    fn send_trig(&mut self, pattern: usize, step: usize) {
        let trig = self.bank.patterns[pattern].trigs[step];
        self.send(Cmd::Trig { pattern, step, trig });
    }

    fn send_patch(&mut self) {
        let values = self.bank.patch;
        self.send(Cmd::Patch(values));
    }

    fn trig_mut(&mut self, step: usize) -> &mut Trig {
        let pattern = self.pattern_index();
        &mut self.bank.patterns[pattern].trigs[step]
    }

    pub fn set_trig(&mut self, step: usize, on: bool) {
        *self.trig_mut(step) = Trig { on, ..Trig::default() };
        self.send_trig(self.pattern_index(), step);
    }

    /// Prende el paso con una nota (p-lock de NOTE), acento y slide.
    pub fn set_note(&mut self, step: usize, note: u8, accent: bool, slide: bool) {
        let trig = self.trig_mut(step);
        trig.on = true;
        trig.accent = accent;
        trig.slide = slide;
        trig.locks[Param::Note as usize] = note;
        self.send_trig(self.pattern_index(), step);
    }

    pub fn set_param(&mut self, p: Param, value: u8) {
        self.bank.patch[p as usize] = p.clamp(value as i32);
        self.send_patch();
    }

    /// Línea de bajo para el demo: octavas, una quinta y un par de slides.
    pub fn demo(&mut self) {
        let line: [(usize, u8, bool, bool); 9] = [
            (0, 36, true, false),
            (2, 48, false, false),
            (3, 36, false, true),
            (4, 39, false, false),
            (6, 36, true, false),
            (8, 43, false, true),
            (9, 46, false, false),
            (11, 36, true, false),
            (14, 48, false, true),
        ];
        for (step, note, accent, slide) in line {
            self.set_note(step, note, accent, slide);
        }
        self.set_note(15, 34, false, false);
    }

    fn edit(&mut self, p: Param, delta: i32) {
        let i = p as usize;
        let base = self.bank.patch[i];
        match self.target {
            Target::Patch => {
                self.bank.patch[i] = p.clamp(base as i32 + delta);
                self.send_patch();
            }
            Target::Step(step) => {
                let lock = &mut self.trig_mut(step).locks[i];
                let cur = if *lock == NO_LOCK { base } else { *lock };
                *lock = p.clamp(cur as i32 + delta);
                self.send_trig(self.pattern_index(), step);
            }
        }
    }

    fn target_value(&self, p: Param) -> u8 {
        match self.target {
            Target::Patch => self.bank.patch[p as usize],
            Target::Step(step) => resolve(&self.bank.patch, &self.bank.patterns[self.pattern_index()].trigs[step].locks, p),
        }
    }

    fn is_locked(&self, p: Param) -> bool {
        match self.target {
            Target::Step(step) => self.bank.patterns[self.pattern_index()].trigs[step].locks[p as usize] != NO_LOCK,
            Target::Patch => false,
        }
    }

    fn clear_lock(&mut self, all: bool) {
        let Target::Step(step) = self.target else { return };
        let p = self.current_param();
        let locks = &mut self.trig_mut(step).locks;
        if all {
            *locks = EMPTY_LOCKS;
        } else {
            locks[p as usize] = NO_LOCK;
        }
        self.send_trig(self.pattern_index(), step);
    }

    fn complete_prefix(&mut self, prefix: Prefix, key: &KeyEvent) {
        let KeyCode::Char(c) = key.code else { return };
        let Some(step) = STEP_KEYS.iter().position(|&k| k == c) else {
            self.message = "prefijo cancelado".into();
            return;
        };
        let pattern = self.pattern_index();
        match prefix {
            Prefix::Pattern => {
                self.send(Cmd::SelectPattern(step));
                self.target = Target::Patch;
            }
            Prefix::Length => {
                self.bank.patterns[pattern].length = step as u8 + 1;
                self.send(Cmd::Length { pattern, length: step as u8 + 1 });
            }
            Prefix::Accent => {
                let t = self.trig_mut(step);
                t.accent = !t.accent;
                t.on |= t.accent;
                self.send_trig(pattern, step);
            }
            Prefix::Slide => {
                let t = self.trig_mut(step);
                t.slide = !t.slide;
                t.on |= t.slide;
                self.send_trig(pattern, step);
            }
        }
    }

    fn sync_all(&mut self) {
        self.send_patch();
        for pattern in 0..PATTERNS {
            let length = self.bank.patterns[pattern].length;
            self.send(Cmd::Length { pattern, length });
            for step in 0..STEPS {
                self.send_trig(pattern, step);
            }
        }
    }

    // ---------- dibujo ----------

    fn fmt_value(&self, p: Param, v: u8) -> String {
        let secs = |max: f32| {
            let s = env_secs(v, max);
            if s >= 1.0 { format!("{s:.1}s") } else { format!("{:.0}ms", s * 1000.0) }
        };
        let shape = |v: u8| match v {
            0 => "SAW".to_string(),
            127 => "SQR".to_string(),
            v => format!("{v}"),
        };
        match p {
            Param::Wav1 | Param::Wav2 => shape(v),
            Param::Tun2 => format!("{:+}", v as i32 - 24),
            Param::Fin2 | Param::Fenv => format!("{:+}", v as i32 - 64),
            Param::Glid => if v == 0 { "OFF".into() } else { secs(2.0) },
            Param::Freq => {
                let hz = cutoff_hz(v);
                if hz >= 1000.0 { format!("{:.1}k", hz / 1000.0) } else { format!("{hz:.0}") }
            }
            Param::Fatk | Param::Atk => secs(4.0),
            Param::Fdec | Param::Frel | Param::Dec | Param::Rel => secs(8.0),
            Param::Rate => format!("{:.2}Hz", lfo_hz(v)),
            Param::Wave => LFO_WAVES[v as usize % LFO_WAVES.len()].into(),
            Param::Note => note_name(v),
            Param::Len => format!("{:.2}", v as f32 / 8.0),
            _ => v.to_string(),
        }
    }

    fn status_line(&self) -> Line<'static> {
        let pattern = self.pattern_index();
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let note = self.shared.note.load(Ordering::Relaxed);
        let mut spans = vec![
            Span::styled(format!(" PTN {:02} ", pattern + 1), Style::new().black().on_cyan()),
            Span::raw(if queued >= 0 { format!(" → {:02}", queued + 1) } else { String::new() }),
            Span::raw(format!("  LEN {}   ", self.bank.patterns[pattern].length)),
            Span::styled(
                if note >= 0 { format!("♪ {:<4}", note_name(note as u8)) } else { "♪ —   ".into() },
                Style::new().fg(Color::LightRed).bold(),
            ),
        ];
        let mode = match (self.prefix, self.target) {
            (Some(p), _) => format!("  ⟨{p:?}: elegí paso⟩"),
            (None, Target::Step(s)) => format!("  ⟨p-lock paso {}⟩", s + 1),
            _ => String::new(),
        };
        spans.push(Span::styled(mode, Style::new().fg(Color::Yellow).bold()));
        if !self.message.is_empty() {
            spans.push(Span::raw(format!("  {}", self.message)).dark_gray());
        }
        Line::from(spans)
    }

    fn params_line(&self) -> Line<'static> {
        let mut spans = vec![Span::styled(" TAUR ", Style::new().black().on_yellow())];
        for (i, (name, _)) in PAGES.iter().enumerate() {
            let style = if i == self.page { Style::new().bold().underlined() } else { Style::new().dark_gray() };
            spans.push(Span::raw(" "));
            spans.push(Span::styled(*name, style));
        }
        spans.push(Span::raw("  │"));
        for (i, &p) in PAGES[self.page].1.iter().enumerate() {
            let mut style = if self.is_locked(p) { Style::new().fg(Color::Magenta).bold() } else { Style::new() };
            if i == self.param {
                style = style.add_modifier(Modifier::REVERSED);
            }
            spans.push(Span::raw(" "));
            spans.push(Span::styled(format!("{} {}", p.label(), self.fmt_value(p, self.target_value(p))), style));
        }
        Line::from(spans)
    }

    /// Una fila de la grilla: `cell` da el texto y estilo de cada paso.
    fn row(&self, label: &str, cell: impl Fn(&Trig) -> (String, Style)) -> Line<'static> {
        let pattern = &self.bank.patterns[self.pattern_index()];
        let playhead = self.shared.step.load(Ordering::Relaxed);
        let mut spans = vec![Span::raw(format!("{label:<LABEL_W$}")).dark_gray()];
        for (step, trig) in pattern.trigs.iter().enumerate() {
            if step % 4 == 0 {
                spans.push(Span::raw("  "));
            }
            let (text, mut style) = cell(trig);
            if step >= pattern.length as usize {
                style = style.add_modifier(Modifier::DIM);
            }
            if step as i32 == playhead {
                style = style.add_modifier(Modifier::REVERSED);
            }
            if self.target == Target::Step(step) {
                style = style.bg(Color::Yellow).fg(Color::Black);
            }
            spans.push(Span::styled(format!("{text:<CELL_W$}"), style));
        }
        Line::from(spans)
    }

    fn grid(&self) -> Vec<Line<'static>> {
        let patch = self.bank.patch;
        let mut header = " ".repeat(LABEL_W);
        for (step, k) in STEP_KEYS.iter().enumerate() {
            if step % 4 == 0 {
                header.push_str("  ");
            }
            header.push_str(&format!("{k:<CELL_W$}"));
        }
        vec![
            Line::from(Span::raw(header).dark_gray()),
            self.row(" nota", |t| {
                if !t.on {
                    return ("·".into(), Style::new().dark_gray());
                }
                let color = if t.has_locks() && t.locks.iter().enumerate().any(|(i, &l)| l != NO_LOCK && i != Param::Note as usize) {
                    Color::LightMagenta
                } else {
                    Color::LightRed
                };
                (note_name(resolve(&patch, &t.locks, Param::Note)), Style::new().fg(color).bold())
            }),
            self.row(" acento", |t| {
                if t.on && t.accent { ("▲".into(), Style::new().fg(Color::Red).bold()) } else { (" ".into(), Style::new()) }
            }),
            self.row(" slide", |t| {
                if t.on && t.slide { ("⌒".into(), Style::new().fg(Color::Cyan).bold()) } else { (" ".into(), Style::new()) }
            }),
        ]
    }

    fn patterns_line(&self) -> Line<'static> {
        let current = self.pattern_index() as i32;
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let mut spans = vec![Span::raw(format!("{:LABEL_W$}", " patterns")).dark_gray()];
        for (i, p) in self.bank.patterns.iter().enumerate() {
            if i % 4 == 0 {
                spans.push(Span::raw("  "));
            }
            let mut style = if p.is_empty() { Style::new().dark_gray() } else { Style::new().fg(Color::Cyan) };
            if i as i32 == queued {
                style = style.add_modifier(Modifier::SLOW_BLINK | Modifier::UNDERLINED);
            }
            if i as i32 == current {
                style = style.add_modifier(Modifier::REVERSED);
            }
            spans.push(Span::styled(format!("{:<CELL_W$}", if p.is_empty() { "○" } else { "●" }), style));
        }
        Line::from(spans)
    }

    fn key_char(&mut self, c: char) -> bool {
        if let Some(step) = STEP_KEYS.iter().position(|&k| k == c) {
            let on = !self.bank.patterns[self.pattern_index()].trigs[step].on;
            self.set_trig(step, on);
            return true;
        }
        if let Some(step) = STEP_KEYS.iter().position(|&k| k.to_ascii_uppercase() == c) {
            if self.target == Target::Step(step) {
                self.target = Target::Patch;
            } else {
                if !self.bank.patterns[self.pattern_index()].trigs[step].on {
                    self.set_trig(step, true);
                }
                self.target = Target::Step(step);
            }
            return true;
        }
        match c {
            'b' => self.send(Cmd::Preview),
            'p' => self.prefix = Some(Prefix::Pattern),
            'l' => self.prefix = Some(Prefix::Length),
            'z' => self.prefix = Some(Prefix::Accent),
            'x' => self.prefix = Some(Prefix::Slide),
            'c' => {
                self.clipboard = Some(self.bank.patterns[self.pattern_index()]);
                self.message = "pattern copiado".into();
            }
            'v' => {
                if let Some(p) = self.clipboard {
                    let pattern = self.pattern_index();
                    self.bank.patterns[pattern] = p;
                    self.send(Cmd::Length { pattern, length: p.length });
                    for step in 0..STEPS {
                        self.send_trig(pattern, step);
                    }
                    self.message = "pattern pegado".into();
                }
            }
            _ => return false,
        }
        true
    }

    pub fn patch(&self) -> &Values {
        &self.bank.patch
    }
}

impl MachineUi for TeletaurUi {
    fn undo_snapshot(&self) -> Option<Box<dyn std::any::Any>> {
        Some(Box::new(self.bank.clone()))
    }

    fn undo_changed(&self, snapshot: &dyn std::any::Any) -> bool {
        snapshot.downcast_ref::<Bank>().is_some_and(|snap| self.bank != *snap)
    }

    fn undo_cost(&self, _snapshot: &dyn std::any::Any) -> usize {
        // Cada foto lleva su copia entera del banco.
        std::mem::size_of::<Bank>() + 256
    }

    fn undo_restore(&mut self, snapshot: Box<dyn std::any::Any>) {
        let Ok(snap) = snapshot.downcast::<Bank>() else { return };
        self.bank = *snap;
        self.target = Target::Patch;
        self.sync_all();
    }

    fn name(&self) -> &str {
        "teletaur"
    }

    fn render(&mut self, frame: &mut Frame, area: Rect, _host: &HostView) {
        let block = Block::bordered().title(" teletaur ");
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let [status, params, _, grid, _, patterns] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(4),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        frame.render_widget(Paragraph::new(self.status_line()), status);
        frame.render_widget(Paragraph::new(self.params_line()), params);
        frame.render_widget(Paragraph::new(self.grid()), grid);
        frame.render_widget(Paragraph::new(self.patterns_line()), patterns);
    }

    fn key(&mut self, key: KeyEvent) -> bool {
        if let Some(prefix) = self.prefix.take() {
            self.complete_prefix(prefix, &key);
            return true;
        }
        self.message.clear();
        let p = self.current_param();
        match key.code {
            KeyCode::Tab => {
                self.page = (self.page + 1) % PAGES.len();
                self.param = self.param.min(PAGES[self.page].1.len() - 1);
            }
            KeyCode::BackTab => {
                self.page = (self.page + PAGES.len() - 1) % PAGES.len();
                self.param = self.param.min(PAGES[self.page].1.len() - 1);
            }
            KeyCode::Left => self.param = self.param.saturating_sub(1),
            KeyCode::Right => self.param = (self.param + 1).min(PAGES[self.page].1.len() - 1),
            KeyCode::Up => self.edit(p, 1),
            KeyCode::Down => self.edit(p, -1),
            KeyCode::PageUp => self.edit(p, if p == Param::Note { 12 } else { 8 }),
            KeyCode::PageDown => self.edit(p, if p == Param::Note { -12 } else { -8 }),
            KeyCode::Backspace => self.clear_lock(false),
            KeyCode::Delete => self.clear_lock(true),
            KeyCode::Esc => {
                if self.target == Target::Patch {
                    return false;
                }
                self.target = Target::Patch;
            }
            KeyCode::Char(c) => return self.key_char(c),
            _ => return false,
        }
        true
    }

    fn help(&self) -> Vec<String> {
        vec![
            "q..k paso · Q..K editar paso (nota y locks) · z+paso acento · x+paso slide · tab página · ←→ param · ↑↓ PgUp/PgDn valor (NOTE: octava)".into(),
            "b escuchar · ⌫ borrar lock · p+paso pattern · l+paso largo · c/v copiar/pegar · MIDI canal 12 (mono, legato = glide)".into(),
        ]
    }

    fn midi_cc(&mut self, _channel: u8, cc: u8, value: u8) {
        if let Some(i) = CC_PARAMS.iter().position(|&c| c == cc)
            && let Some(&p) = PAGES[self.page].1.get(i)
        {
            let v = (value as u32 * (p.max() as u32 + 1) / 128) as i32;
            let current = self.target_value(p) as i32;
            self.edit(p, p.clamp(v) as i32 - current);
        }
    }

    fn save(&self, _base_dir: &Path) -> toml::Table {
        toml::Table::try_from(file::to_file(&self.bank)).unwrap_or_default()
    }

    fn load(&mut self, table: &toml::Table, _base_dir: &Path) -> Result<(), String> {
        let f: TeletaurFile = table.clone().try_into().map_err(|e| format!("teletaur: {e}"))?;
        let (bank, warnings) = file::from_file(&f)?;
        self.bank = bank;
        self.target = Target::Patch;
        self.sync_all();
        if !warnings.is_empty() {
            self.message = warnings.join(" · ");
        }
        Ok(())
    }
}
