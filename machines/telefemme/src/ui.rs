use crate::file::{self, TelefemmeFile};
use crate::model::*;
use crate::synth::{algo_diagram, cutoff_hz, env_secs, lfo_hz};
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
/// CC de los parámetros de la página actual (como en las otras máquinas).
pub const CC_PARAMS: [u8; 8] = [70, 71, 72, 73, 74, 75, 76, 77];
/// Ancho de la columna de nombre de la grilla.
const NAME_W: usize = 18;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Prefix {
    Pattern,
    Length,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    Patch,
    Step(usize),
}

pub struct TelefemmeUi {
    tx: Producer<Cmd>,
    shared: Arc<Shared>,
    bank: Bank,
    mutes: [bool; TRACKS],
    track: usize,
    page: usize,
    param: usize,
    target: Target,
    prefix: Option<Prefix>,
    clipboard: Option<Pattern>,
    message: String,
}

impl TelefemmeUi {
    pub(crate) fn new(tx: Producer<Cmd>, shared: Arc<Shared>) -> Self {
        Self {
            tx,
            shared,
            bank: Bank::default(),
            mutes: [false; TRACKS],
            track: 0,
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

    fn send_trig(&mut self, pattern: usize, track: usize, step: usize) {
        let trig = self.bank.patterns[pattern].trigs[track][step];
        self.send(Cmd::Trig { pattern, track, step, trig });
    }

    fn send_patch(&mut self, track: usize) {
        let values = self.bank.patches[track];
        self.send(Cmd::Patch { track, values });
    }

    fn select_track(&mut self, track: usize) {
        self.track = track;
        self.send(Cmd::Focus(track));
    }

    pub fn set_trig(&mut self, track: usize, step: usize, on: bool) {
        let pattern = self.pattern_index();
        let trig = &mut self.bank.patterns[pattern].trigs[track][step];
        *trig = Trig { on, ..Trig::default() };
        self.send_trig(pattern, track, step);
    }

    /// Prende el paso con una nota (p-lock de NOTE) y opcionalmente otro lock.
    pub fn set_note(&mut self, track: usize, step: usize, note: u8) {
        let pattern = self.pattern_index();
        let trig = &mut self.bank.patterns[pattern].trigs[track][step];
        trig.on = true;
        trig.locks[Param::Note as usize] = note;
        self.send_trig(pattern, track, step);
    }

    pub fn set_lock(&mut self, track: usize, step: usize, p: Param, value: u8) {
        let pattern = self.pattern_index();
        let trig = &mut self.bank.patterns[pattern].trigs[track][step];
        trig.on = true;
        trig.locks[p as usize] = p.clamp(value as i32);
        self.send_trig(pattern, track, step);
    }

    pub fn set_param(&mut self, track: usize, p: Param, value: u8) {
        self.bank.patches[track][p as usize] = p.clamp(value as i32);
        self.send_patch(track);
    }

    /// Bajo y piano eléctrico que acompañan a los demos de las otras máquinas.
    pub fn demo(&mut self) {
        // Bajo (pista 1): C2 con octavas y una quinta.
        for (step, note) in [(0, 36), (3, 36), (6, 48), (8, 36), (10, 43), (11, 46), (14, 48)] {
            self.set_note(0, step, note);
        }
        // Piano eléctrico (pista 2): acordes partidos en las pistas 2 y 3... con
        // una sola nota por trig, cada voz del acorde es un trig en su pista.
        for (step, note) in [(2, 63), (7, 67), (10, 63), (15, 70)] {
            self.set_note(1, step, note);
        }
        // Campana (pista 3) cada dos vueltas.
        self.set_note(2, 12, 79);
        self.set_lock(2, 12, Param::Cond, 6); // 1:2
    }

    fn edit(&mut self, p: Param, delta: i32) {
        let (pattern, track) = (self.pattern_index(), self.track);
        let i = p as usize;
        let base = self.bank.patches[track][i];
        match self.target {
            Target::Patch => {
                self.bank.patches[track][i] = p.clamp(base as i32 + delta);
                self.send_patch(track);
            }
            Target::Step(step) => {
                let lock = &mut self.bank.patterns[pattern].trigs[track][step].locks[i];
                let cur = if *lock == NO_LOCK { base } else { *lock };
                *lock = p.clamp(cur as i32 + delta);
                self.send_trig(pattern, track, step);
            }
        }
    }

    fn target_value(&self, p: Param) -> u8 {
        let patch = &self.bank.patches[self.track];
        match self.target {
            Target::Patch => patch[p as usize],
            Target::Step(step) => resolve(patch, &self.bank.patterns[self.pattern_index()].trigs[self.track][step].locks, p),
        }
    }

    fn is_locked(&self, p: Param) -> bool {
        match self.target {
            Target::Step(step) => {
                self.bank.patterns[self.pattern_index()].trigs[self.track][step].locks[p as usize] != NO_LOCK
            }
            Target::Patch => false,
        }
    }

    fn clear_lock(&mut self, all: bool) {
        let Target::Step(step) = self.target else { return };
        let (pattern, track) = (self.pattern_index(), self.track);
        let p = self.current_param();
        let locks = &mut self.bank.patterns[pattern].trigs[track][step].locks;
        if all {
            *locks = EMPTY_LOCKS;
        } else {
            locks[p as usize] = NO_LOCK;
        }
        self.send_trig(pattern, track, step);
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
        }
    }

    fn sync_all(&mut self) {
        for track in 0..TRACKS {
            self.send_patch(track);
            let on = self.mutes[track];
            self.send(Cmd::Mute { track, on });
        }
        for pattern in 0..PATTERNS {
            let length = self.bank.patterns[pattern].length;
            self.send(Cmd::Length { pattern, length });
            for track in 0..TRACKS {
                for step in 0..STEPS {
                    self.send_trig(pattern, track, step);
                }
            }
        }
        let track = self.track;
        self.send(Cmd::Focus(track));
    }

    // ---------- dibujo ----------

    fn fmt_value(&self, p: Param, v: u8) -> String {
        let secs = |max: f32| {
            let s = env_secs(v, max);
            if s >= 1.0 { format!("{s:.1}s") } else { format!("{:.0}ms", s * 1000.0) }
        };
        let bip = |v: u8| format!("{:+}", v as i32 - 64);
        match p {
            Param::Algo => format!("{} {}", v + 1, algo_diagram(v)),
            Param::Rat1 | Param::Rat2 | Param::Rat3 | Param::Rat4 => {
                let r = RATIOS[v as usize % RATIOS.len()];
                if r.fract() == 0.0 { format!("{r:.0}") } else { format!("{r}") }
            }
            Param::Matk | Param::Fatk | Param::Atk => secs(4.0),
            Param::Mdec | Param::Fdec | Param::Dec | Param::Rel => secs(8.0),
            Param::Ftyp => FILTER_TYPES[v as usize % FILTER_TYPES.len()].into(),
            Param::Freq => {
                let hz = cutoff_hz(v);
                if hz >= 1000.0 { format!("{:.1}k", hz / 1000.0) } else { format!("{hz:.0}") }
            }
            Param::Fenv => bip(v),
            Param::Pan => match v as i32 - 64 {
                0 => "C".into(),
                d if d < 0 => format!("L{}", -d),
                d => format!("R{d}"),
            },
            Param::L1sp | Param::L2sp => format!("{:.2}Hz", lfo_hz(v)),
            Param::L1ds | Param::L2ds => LFO_DESTS[v as usize % LFO_DESTS.len()].into(),
            Param::L1wv | Param::L2wv => LFO_WAVES[v as usize % LFO_WAVES.len()].into(),
            Param::Note => note_name(v),
            Param::Len => format!("{:.2}", v as f32 / 8.0),
            Param::Cond => CONDITIONS[v as usize % CONDITIONS.len()].into(),
            _ => v.to_string(),
        }
    }

    fn status_line(&self) -> Line<'static> {
        let pattern = self.pattern_index();
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let voices = self.shared.voices.load(Ordering::Relaxed);
        let mut spans = vec![
            Span::styled(format!(" PTN {:02} ", pattern + 1), Style::new().black().on_cyan()),
            Span::raw(if queued >= 0 { format!(" → {:02}", queued + 1) } else { String::new() }),
            Span::raw(format!("  LEN {}   VOCES {voices:>2}/{VOICES}", self.bank.patterns[pattern].length)),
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
        let mut spans = vec![Span::styled(format!(" T{} ", self.track + 1), Style::new().black().on_yellow())];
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

    fn grid_line(&self, track: usize, playhead: i32) -> Line<'static> {
        let pattern = &self.bank.patterns[self.pattern_index()];
        let selected = track == self.track;
        let mut name_style = Style::new();
        if selected {
            name_style = name_style.fg(Color::Yellow).add_modifier(Modifier::BOLD);
        }
        if self.mutes[track] {
            name_style = name_style.add_modifier(Modifier::DIM | Modifier::CROSSED_OUT);
        }
        let patch = &self.bank.patches[track];
        let name = format!(
            "{} T{:<3}{} {}",
            if selected { '▸' } else { ' ' },
            track + 1,
            algo_diagram(patch[Param::Algo as usize]),
            note_name(patch[Param::Note as usize])
        );
        let mut spans = vec![Span::styled(format!("{name:<NAME_W$.NAME_W$}"), name_style)];
        for step in 0..STEPS {
            if step % 4 == 0 {
                spans.push(Span::raw("  "));
            }
            let trig = pattern.trigs[track][step];
            let cond = trig.locks[Param::Cond as usize];
            let (glyph, mut style) = match (trig.on, trig.has_locks()) {
                (true, _) if cond != NO_LOCK && cond != 0 => (" ◇", Style::new().fg(Color::LightBlue)),
                (true, true) => (" ◆", Style::new().fg(Color::LightMagenta)),
                (true, false) => (" ■", Style::new().fg(Color::LightGreen)),
                _ => (" ·", Style::new().dark_gray()),
            };
            if step >= pattern.length as usize || self.mutes[track] {
                style = style.add_modifier(Modifier::DIM);
            }
            if step as i32 == playhead {
                style = style.add_modifier(Modifier::REVERSED);
            }
            if selected && self.target == Target::Step(step) {
                style = style.bg(Color::Yellow).fg(Color::Black);
            }
            spans.push(Span::styled(glyph, style));
        }
        Line::from(spans)
    }

    fn patterns_line(&self) -> Line<'static> {
        let current = self.pattern_index() as i32;
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let mut spans = vec![Span::raw(format!("{:NAME_W$}", "  patterns")).dark_gray()];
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
            spans.push(Span::styled(if p.is_empty() { " ○" } else { " ●" }, style));
        }
        Line::from(spans)
    }

    fn key_char(&mut self, c: char) -> bool {
        if let Some(d) = c.to_digit(10).filter(|d| (1..=8).contains(d)) {
            // 1-8 eligen dentro del grupo actual (1-8 o 9-16).
            let group = self.track / 8 * 8;
            self.select_track(group + d as usize - 1);
            return true;
        }
        if let Some(step) = STEP_KEYS.iter().position(|&k| k == c) {
            let on = !self.bank.patterns[self.pattern_index()].trigs[self.track][step].on;
            self.set_trig(self.track, step, on);
            return true;
        }
        if let Some(step) = STEP_KEYS.iter().position(|&k| k.to_ascii_uppercase() == c) {
            if self.target == Target::Step(step) {
                self.target = Target::Patch;
            } else {
                if !self.bank.patterns[self.pattern_index()].trigs[self.track][step].on {
                    self.set_trig(self.track, step, true);
                }
                self.target = Target::Step(step);
            }
            return true;
        }
        match c {
            'n' => {
                self.select_track((self.track + 8) % TRACKS);
                self.target = Target::Patch;
            }
            'm' => {
                let track = self.track;
                self.mutes[track] = !self.mutes[track];
                let on = self.mutes[track];
                self.send(Cmd::Mute { track, on });
            }
            'b' => {
                let track = self.track;
                self.send(Cmd::Preview(track));
            }
            'p' => self.prefix = Some(Prefix::Pattern),
            'l' => self.prefix = Some(Prefix::Length),
            'c' => {
                self.clipboard = Some(self.bank.patterns[self.pattern_index()]);
                self.message = "pattern copiado".into();
            }
            'v' => {
                if let Some(p) = self.clipboard {
                    let pattern = self.pattern_index();
                    self.bank.patterns[pattern] = p;
                    self.send(Cmd::Length { pattern, length: p.length });
                    for track in 0..TRACKS {
                        for step in 0..STEPS {
                            self.send_trig(pattern, track, step);
                        }
                    }
                    self.message = "pattern pegado".into();
                }
            }
            _ => return false,
        }
        true
    }

    pub fn patch(&self, track: usize) -> &Values {
        &self.bank.patches[track]
    }
}

impl MachineUi for TelefemmeUi {
    fn undo_snapshot(&self) -> Option<Box<dyn std::any::Any>> {
        Some(Box::new((self.bank.clone(), self.mutes)))
    }

    fn undo_changed(&self, snapshot: &dyn std::any::Any) -> bool {
        snapshot.downcast_ref::<(Bank, [bool; TRACKS])>().is_some_and(|snap| self.bank != snap.0 || self.mutes != snap.1)
    }

    fn undo_cost(&self, _snapshot: &dyn std::any::Any) -> usize {
        // Cada foto lleva su copia entera del banco.
        std::mem::size_of::<Bank>() + 256
    }

    fn undo_restore(&mut self, snapshot: Box<dyn std::any::Any>) {
        let Ok(snap) = snapshot.downcast::<(Bank, [bool; TRACKS])>() else { return };
        let (bank, mutes) = *snap;
        self.bank = bank;
        self.mutes = mutes;
        self.target = Target::Patch;
        self.sync_all();
    }

    fn name(&self) -> &str {
        "telefemme"
    }

    fn render(&mut self, frame: &mut Frame, area: Rect, _host: &HostView) {
        let block = Block::bordered().title(" telefemme ");
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let [status, params, _, grid, _, patterns] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(TRACKS as u16 + 1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        frame.render_widget(Paragraph::new(self.status_line()), status);
        frame.render_widget(Paragraph::new(self.params_line()), params);
        let playhead = self.shared.step.load(Ordering::Relaxed);
        let mut header = " ".repeat(NAME_W);
        for (step, k) in STEP_KEYS.iter().enumerate() {
            if step % 4 == 0 {
                header.push_str("  ");
            }
            header.push(' ');
            header.push(*k);
        }
        let mut lines = vec![Line::from(Span::raw(header).dark_gray())];
        lines.extend((0..TRACKS).map(|t| self.grid_line(t, playhead)));
        frame.render_widget(Paragraph::new(lines), grid);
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
            "1-8 pista · n pistas 9-16 · q..k paso · Q..K p-lock (nota, condición…) · tab página · ←→ param · ↑↓ PgUp/PgDn valor · ⌫ borrar lock".into(),
            "b escuchar · m mute · p+paso pattern · l+paso largo · c/v copiar/pegar · MIDI canal 11 toca la pista elegida".into(),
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
        toml::Table::try_from(file::to_file(&self.bank, &self.mutes)).unwrap_or_default()
    }

    fn load(&mut self, table: &toml::Table, _base_dir: &Path) -> Result<(), String> {
        let f: TelefemmeFile = table.clone().try_into().map_err(|e| format!("telefemme: {e}"))?;
        let (bank, mutes, warnings) = file::from_file(&f)?;
        self.bank = bank;
        self.mutes = mutes;
        self.target = Target::Patch;
        self.sync_all();
        if !warnings.is_empty() {
            self.message = warnings.join(" · ");
        }
        Ok(())
    }
}
