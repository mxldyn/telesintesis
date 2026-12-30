use crate::file::{self, TeledrumzFile};
use crate::model::*;
use crate::synth::Model;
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

/// Las mismas teclas de pasos que teletrack: dos filas del teclado.
const STEP_KEYS: [char; STEPS] = ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'a', 's', 'd', 'f', 'g', 'h', 'j', 'k'];

/// CC de los parámetros de la página actual (como en teletrack).
pub const CC_PARAMS: [u8; 4] = [70, 71, 72, 73];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Prefix {
    Pattern,
    Length,
    Accent,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Target {
    Kit,
    /// p-lock del paso enfocado.
    Step(usize),
}

pub struct TeledrumzUi {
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

impl TeledrumzUi {
    pub(crate) fn new(tx: Producer<Cmd>, shared: Arc<Shared>) -> Self {
        Self {
            tx,
            shared,
            bank: Bank::default(),
            mutes: [false; TRACKS],
            track: 0,
            page: 0,
            param: 0,
            target: Target::Kit,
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

    fn send_sound(&mut self, track: usize) {
        let sound = self.bank.kit[track];
        self.send(Cmd::Sound { track, sound });
    }

    /// Prende o apaga un paso de la pista en el pattern actual.
    pub fn set_trig(&mut self, track: usize, step: usize, on: bool) {
        let pattern = self.pattern_index();
        let trig = &mut self.bank.patterns[pattern].trigs[track][step];
        trig.on = on;
        if !on {
            *trig = Trig::default();
        }
        self.send_trig(pattern, track, step);
    }

    pub fn set_accent(&mut self, track: usize, step: usize, accent: bool) {
        let pattern = self.pattern_index();
        let trig = &mut self.bank.patterns[pattern].trigs[track][step];
        trig.on |= accent;
        trig.accent = accent;
        self.send_trig(pattern, track, step);
    }

    /// Beat de percusión que acompaña al demo de teletrack (sin bombo ni caja).
    pub fn demo(&mut self) {
        let rows: [(usize, &str); 5] = [
            (2, "............x..."),
            (3, "x.x.x.x.x.x.x..x"),
            (4, "......x.......x."),
            (5, "...............x"),
            (7, "..x.....x.x....."),
        ];
        for (track, row) in rows {
            for (step, c) in row.chars().enumerate() {
                if c == 'x' {
                    self.set_trig(track, step, true);
                }
            }
        }
        for step in [0, 8] {
            self.set_accent(3, step, true);
        }
    }

    fn edit(&mut self, p: Param, delta: i32) {
        let (pattern, track) = (self.pattern_index(), self.track);
        let i = p as usize;
        let base = self.bank.kit[track].params[i];
        match self.target {
            Target::Kit => {
                self.bank.kit[track].params[i] = p.clamp(base as i32 + delta);
                self.send_sound(track);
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
        let base = self.bank.kit[self.track].params[p as usize];
        match self.target {
            Target::Kit => base,
            Target::Step(step) => match self.bank.patterns[self.pattern_index()].trigs[self.track][step].locks[p as usize] {
                NO_LOCK => base,
                l => l,
            },
        }
    }

    fn is_locked(&self, p: Param) -> bool {
        match self.target {
            Target::Step(step) => {
                self.bank.patterns[self.pattern_index()].trigs[self.track][step].locks[p as usize] != NO_LOCK
            }
            Target::Kit => false,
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
                self.target = Target::Kit;
            }
            Prefix::Length => {
                self.bank.patterns[pattern].length = step as u8 + 1;
                self.send(Cmd::Length { pattern, length: step as u8 + 1 });
            }
            Prefix::Accent => {
                let accent = !self.bank.patterns[pattern].trigs[self.track][step].accent;
                self.set_accent(self.track, step, accent);
            }
        }
    }

    fn sync_all(&mut self) {
        for track in 0..TRACKS {
            self.send_sound(track);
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
    }

    // ---------- dibujo ----------

    fn fmt_value(&self, p: Param, v: u8) -> String {
        let model = self.bank.kit[self.track].model;
        let x = v as f32 / 127.0;
        match p {
            Param::Tune => format!("{:.0}Hz", model.base_hz(x)),
            // Tiempo hasta -60 dB ≈ 6.9 constantes de tiempo.
            Param::Decay => {
                let ms = model.decay_secs(x) * 6.9 * 1000.0;
                if ms >= 1000.0 { format!("{:.1}s", ms / 1000.0) } else { format!("{ms:.0}ms") }
            }
            Param::Pan => match v as i32 - 64 {
                0 => "C".into(),
                d if d < 0 => format!("L{}", -d),
                d => format!("R{d}"),
            },
            Param::Choke if v == 0 => "OFF".into(),
            _ => v.to_string(),
        }
    }

    fn status_line(&self) -> Line<'static> {
        let pattern = self.pattern_index();
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let mut spans = vec![
            Span::styled(format!(" PTN {:02} ", pattern + 1), Style::new().black().on_cyan()),
            Span::raw(if queued >= 0 { format!(" → {:02}", queued + 1) } else { String::new() }),
            Span::raw(format!("  LEN {}", self.bank.patterns[pattern].length)),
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
        let model = self.bank.kit[self.track].model;
        let mut spans = vec![Span::styled(format!(" {} ", TRACK_NAMES[self.track]), Style::new().black().on_yellow())];
        spans.push(Span::styled(format!(" [{}]", model.name()), Style::new().fg(Color::Green)));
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
        let sound = &self.bank.kit[track];
        let mut spans = vec![
            Span::styled(format!("{} {} ", if selected { '▸' } else { ' ' }, TRACK_NAMES[track]), name_style),
            Span::styled(format!("{:<13}", sound.model.name()), name_style),
        ];
        for step in 0..STEPS {
            if step % 4 == 0 {
                spans.push(Span::raw("  "));
            }
            let trig = pattern.trigs[track][step];
            let (glyph, mut style) = match (trig.on, trig.accent, trig.has_locks()) {
                (true, _, true) => (" ◆", Style::new().fg(Color::LightMagenta)),
                (true, true, false) => (" ▲", Style::new().fg(Color::LightRed).bold()),
                (true, false, false) => (" ■", Style::new().fg(Color::Red)),
                _ => (" ·", Style::new().dark_gray()),
            };
            if trig.on && trig.accent {
                style = style.add_modifier(Modifier::BOLD);
            }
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
        let mut spans = vec![Span::raw(format!("{:18}", "  patterns")).dark_gray()];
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
        if let Some(d) = c.to_digit(10).filter(|d| (1..=TRACKS as u32).contains(d)) {
            self.track = d as usize - 1;
            return true;
        }
        if let Some(step) = STEP_KEYS.iter().position(|&k| k == c) {
            let on = !self.bank.patterns[self.pattern_index()].trigs[self.track][step].on;
            self.set_trig(self.track, step, on);
            return true;
        }
        if let Some(step) = STEP_KEYS.iter().position(|&k| k.to_ascii_uppercase() == c) {
            if self.target == Target::Step(step) {
                self.target = Target::Kit;
            } else {
                if !self.bank.patterns[self.pattern_index()].trigs[self.track][step].on {
                    self.set_trig(self.track, step, true);
                }
                self.target = Target::Step(step);
            }
            return true;
        }
        match c {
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
            'z' => self.prefix = Some(Prefix::Accent),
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

    /// Enter en SYNTH: siguiente modelo para la pista.
    fn cycle_model(&mut self) {
        let track = self.track;
        let next = self.bank.kit[track].model.next();
        self.bank.kit[track] = self.bank.kit[track].with_model(next);
        self.send_sound(track);
        self.send(Cmd::Preview(track));
    }

    pub fn model(&self, track: usize) -> Model {
        self.bank.kit[track].model
    }
}

impl MachineUi for TeledrumzUi {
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
        self.target = Target::Kit;
        self.sync_all();
    }

    fn name(&self) -> &str {
        "teledrumz"
    }

    fn render(&mut self, frame: &mut Frame, area: Rect, _host: &HostView) {
        let block = Block::bordered().title(" teledrumz ");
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
        let mut header = " ".repeat(18);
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
            KeyCode::Tab | KeyCode::BackTab => self.page = (self.page + 1) % PAGES.len(),
            KeyCode::Left => self.param = self.param.saturating_sub(1),
            KeyCode::Right => self.param = (self.param + 1).min(PAGES[self.page].1.len() - 1),
            KeyCode::Up => self.edit(p, 1),
            KeyCode::Down => self.edit(p, -1),
            KeyCode::PageUp => self.edit(p, 8),
            KeyCode::PageDown => self.edit(p, -8),
            KeyCode::Backspace => self.clear_lock(false),
            KeyCode::Delete => self.clear_lock(true),
            KeyCode::Enter if self.page == 0 && self.target == Target::Kit => self.cycle_model(),
            KeyCode::Esc => {
                if self.target == Target::Kit {
                    return false;
                }
                self.target = Target::Kit;
            }
            KeyCode::Char(c) => return self.key_char(c),
            _ => return false,
        }
        true
    }

    fn help(&self) -> Vec<String> {
        vec![
            "1-8 pista · q..k paso · Q..K p-lock · z+paso acento · tab página · ←→ param · ↑↓ PgUp/PgDn valor · ⌫ borrar lock".into(),
            "enter (SYNTH) modelo · b escuchar · m mute · p+paso pattern · l+paso largo · c/v copiar/pegar · MIDI: canal 10, mapa GM".into(),
        ]
    }

    fn midi_cc(&mut self, _channel: u8, cc: u8, value: u8) {
        if let Some(i) = CC_PARAMS.iter().position(|&c| c == cc)
            && let Some(&p) = PAGES[self.page].1.get(i)
        {
            let v = if p == Param::Choke { (value as u32 * (CHOKE_GROUPS as u32 + 1) / 128) as i32 } else { value as i32 };
            let current = self.target_value(p) as i32;
            self.edit(p, p.clamp(v) as i32 - current);
        }
    }

    fn save(&self, _base_dir: &Path) -> toml::Table {
        toml::Table::try_from(file::to_file(&self.bank, &self.mutes)).unwrap_or_default()
    }

    fn load(&mut self, table: &toml::Table, _base_dir: &Path) -> Result<(), String> {
        let f: TeledrumzFile = table.clone().try_into().map_err(|e| format!("teledrumz: {e}"))?;
        let (bank, mutes, warnings) = file::from_file(&f)?;
        self.bank = bank;
        self.mutes = mutes;
        self.target = Target::Kit;
        self.sync_all();
        if !warnings.is_empty() {
            self.message = warnings.join(" · ");
        }
        Ok(())
    }
}
