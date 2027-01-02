//! La miniatura: el frente de una máquina de verdad, con su pantalla, el corte
//! bien grande, ocho perillas que se asignan y dieciséis teclas. Sus zonas van
//! en la misma lista que las de la ventana (nunca se ven las dos a la vez).

use crate::draw::{arrow, big_knob, coral};
use crate::gui::{Drag, Hit, MenuKind, key_note, per_pixel};
use crate::model::*;
use crate::ui::{Holder, TeletaurUi};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use tele_gfx::skin::{self, Pad, Transport, hue, tok};
use tele_gfx::widgets::{Rect, small_c, small_w};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::HostView;
use tele_ui::i18n::t;

pub const TILE_SIZE: (i32, i32) = (440, 304);

/// Las letras que entran en una de las dieciséis teclas.
const KEY_CHARS: usize = 5;
/// Las teclas del teclado que hacen de las dieciséis, en dos filas.
const KEYS: [char; 16] = ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'z', 'x', 'c', 'v', 'b', 'n', 'm', ','];
/// Lo que toca cada una en el modo teclado: las negras arriba.
const NOTES_AT: [Option<u8>; 16] =
    [Some(1), Some(3), None, Some(6), Some(8), Some(10), None, None, Some(0), Some(2), Some(4), Some(5), Some(7), Some(9), Some(11), Some(12)];

/// Qué son las dieciséis teclas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Mode {
    #[default]
    Grid,
    Preset,
    Keys,
    Ptn,
    Bank,
}

#[derive(Default)]
pub(crate) struct Tile {
    pub mode: Mode,
    /// Por qué dieciséis presets va.
    presets: usize,
}

/// Lo que se toca en la miniatura y no está en la ventana.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TileHit {
    /// Una de las ocho perillas.
    Knob(usize),
    Mode(Mode),
    Key(usize),
    Run(bool),
    Restart,
    NextPage,
    Turn(i32),
    Screen,
}

/// El nombre en una perilla de la miniatura: sin el panel alrededor, tiene que
/// decir de qué es.
fn short_name(p: Param) -> &'static str {
    match p {
        Param::Glid => "glide",
        Param::Gtyp => "gl type",
        Param::Gleg => "gl leg",
        Param::Lpit => "vco lfo",
        Param::Lflt => "vcf lfo",
        Param::Lvc2 => "lfo v2",
        Param::Lkey => "lfo key",
        Param::Lsyn => "lfo bpm",
        Param::Wave => "lfo wav",
        Param::Rate => "lfo spd",
        Param::Hsyn => "h sync",
        Param::Nsyn => "n sync",
        Param::Subw => "sub wav",
        Param::Atk => "v atk",
        Param::Dec => "v dec",
        Param::Sus => "v sus",
        Param::Rel => "v rel",
        Param::Vvel => "v vel",
        Param::Bndd => "bend -",
        Param::Bndu => "bend +",
        Param::Prio => "prio",
        _ => p.name(),
    }
}

impl TeletaurUi {
    /// La perilla que se está moviendo: la pantalla muestra lo que mueve.
    pub(crate) fn touch_macro(&mut self, k: usize) {
        self.gui.param = self.macros()[k];
    }

    pub(crate) fn draw_tile_body(&mut self, c: &mut Canvas, b: Rect, host: &HostView) {
        self.poll();
        self.gui.playing = host.playing;
        self.gui.hits.clear();
        self.follow_page();
        // Las medidas son desde la esquina del cuadro, con su cabecera.
        let (x, y) = (b.x - 1, b.y - 21);

        self.tile_knob(c, Param::Vol, x + 33, y + 57, 15, "vol");
        self.zone(Rect { x: x + 10, y: y + 27, w: 46, h: 62 }, Hit::Param(Param::Vol));
        let mode = self.gui.tile.mode;
        for (i, (label, on, hit)) in [
            ("preset", mode == Mode::Preset, Hit::Tile(TileHit::Mode(Mode::Preset))),
            ("mute", self.mute, Hit::Mute),
            ("keys", mode == Mode::Keys, Hit::Tile(TileHit::Mode(Mode::Keys))),
            ("ptn", mode == Mode::Ptn, Hit::Tile(TileHit::Mode(Mode::Ptn))),
            ("bank", mode == Mode::Bank, Hit::Tile(TileHit::Mode(Mode::Bank))),
        ]
        .into_iter()
        .enumerate()
        {
            self.tile_button(c, Rect { x: x + 10, y: y + 96 + i as i32 * 26, w: 46, h: 24 }, label, on, hit);
        }
        self.draw_tile_screen(c, Rect { x: x + 62, y: y + 30, w: 150, h: 122 });

        // El corte, siempre en el mismo lugar.
        let (cx, cy, r) = (x + 266, y + 77, 30);
        big_knob(c, cx, cy, r, self.value(Param::Freq) as f32 / 127.0);
        small_c(c, cx, cy + r + 12, "cutoff", if self.gui.param == Some(Param::Freq) { tok::lit() } else { tok::label() });
        if self.locked(Param::Freq) {
            c.rect(cx - 20, cy + r + 26, 40, 2, coral());
        }
        self.zone(Rect { x: cx - r - 14, y: cy - r - 14, w: 2 * r + 28, h: 2 * r + 40 }, Hit::Param(Param::Freq));
        // A su derecha cuatro (a, b, c, d) y debajo las otras cuatro.
        for k in 0..MACROS {
            let (kx, ky) = if k < 4 { (x + 343 + (k as i32 % 2) * 54, y + 57 + (k as i32 / 2) * 56) } else { (x + 250 + (k as i32 - 4) * 49, y + 168) };
            self.draw_macro(c, k, kx, ky);
        }

        // El transporte de la secuencia.
        let (ty, th) = (y + 158, 26);
        for (i, (kind, on, color, hit)) in [
            (Transport::Rec, self.rec, tok::alert(), Hit::Rec),
            (Transport::Play, self.run, tok::go(), Hit::Tile(TileHit::Run(true))),
            (Transport::Stop, !self.run, tok::label(), Hit::Tile(TileHit::Run(false))),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect { x: x + 62 + i as i32 * 25, y: ty, w: 24, h: th };
            let dy = skin::key(c, r, on);
            skin::transport(c, r.cx(), r.y + th / 2 + dy, kind, if on { color } else { tok::label_dim() });
            self.zone(r, hit);
        }
        for (dx, w, label, hit) in [(77, 15, "<", Hit::PatternStep(-1)), (93, 41, "retrig", Hit::Tile(TileHit::Restart)), (135, 15, ">", Hit::PatternStep(1))] {
            self.tile_button(c, Rect { x: x + 62 + dx, y: ty, w, h: th }, label, false, hit);
        }

        for i in 0..16 {
            self.draw_tile_key(c, Rect { x: x + 62 + (i as i32 % 8) * 38, y: y + 206 + (i as i32 / 8) * 46, w: 35, h: 44 }, i);
        }

        // A la derecha de las teclas: las páginas y lo que las acompaña.
        let px = x + 370;
        let pages = self.length().div_ceil(PAGE);
        let caption = match mode {
            Mode::Keys => format!("{} {}", t("td.octave"), self.octave),
            Mode::Preset => format!("{}:{}", self.gui.tile.presets + 1, self.preset_names().len().div_ceil(16)),
            _ => format!("{}:{pages}", self.gui.page + 1),
        };
        small_c(c, px + 28, y + 205, &caption, tok::label_dim());
        let head = self.pos().map(|p| p as usize / PAGE);
        for i in 0..MAX_PAGES {
            let color = if head == Some(i) { tok::go() } else if i == self.gui.page { coral() } else if i < pages { tok::off() } else { tok::groove() };
            let r = Rect { x: px + 5 + i as i32 * 12, y: y + 220, w: 9, h: 5 };
            skin::led(c, r, Some(color));
            if i < pages {
                self.zone(Rect { x: r.x - 1, y: r.y - 2, w: 11, h: 9 }, Hit::Page(i));
            }
        }
        self.tile_button(c, Rect { x: px, y: y + 229, w: 56, h: 21 }, "page", false, Hit::Tile(TileHit::NextPage));
        self.tile_button(c, Rect { x: px, y: y + 252, w: 27, h: 21 }, "-", false, Hit::Tile(TileHit::Turn(-1)));
        self.tile_button(c, Rect { x: px + 29, y: y + 252, w: 27, h: 21 }, "+", false, Hit::Tile(TileHit::Turn(1)));
        self.tile_button(c, Rect { x: px, y: y + 275, w: 56, h: 21 }, "fill", self.fill, Hit::Fill);
    }

    /// Una perilla con su nombre arriba y su valor abajo.
    fn tile_knob(&mut self, c: &mut Canvas, p: Param, cx: i32, cy: i32, r: i32, label: &str) {
        let v = self.value(p);
        if per_pixel(p) < 1.0 {
            skin::knob_steps(c, cx, cy, r, v as usize, p.max() as usize + 1, coral(), tok::ink());
        } else {
            skin::knob(c, cx, cy, r, v as f32 / p.max() as f32, coral(), tok::ink());
        }
        small_c(c, cx, cy - r - 14, label, if self.gui.param == Some(p) { tok::lit() } else { tok::label_dim() });
        let shown = self.shown(p, v);
        if self.locked(p) {
            let w = small_w(&shown) + 6;
            c.rect(cx - w / 2, cy + r + 2, w, 13, coral());
            small_c(c, cx, cy + r + 2, &shown, skin::over(coral()));
        } else {
            small_c(c, cx, cy + r + 2, &shown, tok::ink());
        }
    }

    /// Una de las ocho. Las libres, apagadas y con su letra.
    fn draw_macro(&mut self, c: &mut Canvas, k: usize, cx: i32, cy: i32) {
        self.zone(Rect { x: cx - 24, y: cy - 27, w: 48, h: 55 }, Hit::Tile(TileHit::Knob(k)));
        match self.macros()[k] {
            Some(p) => self.tile_knob(c, p, cx, cy, 13, short_name(p)),
            None => {
                skin::knob(c, cx, cy, 13, 0.0, tok::edge(), tok::off());
                small_c(c, cx, cy - 27, &macro_name(k).to_string(), tok::off());
            }
        }
    }

    fn tile_button(&mut self, c: &mut Canvas, r: Rect, label: &str, on: bool, hit: Hit) {
        let dy = skin::key(c, r, on);
        small_c(c, r.cx(), r.y + (r.h - 12) / 2 + dy, label, if on { tok::lit() } else { tok::label() });
        self.zone(r, hit);
    }

    fn draw_tile_key(&mut self, c: &mut Canvas, r: Rect, i: usize) {
        let mode = self.gui.tile.mode;
        if mode == Mode::Keys {
            return self.draw_tile_note(c, r, i);
        }
        // Lo que dice la tecla, cómo está y si por ahí va la secuencia.
        let (mut state, mut head, mut title, mut note, mut hue) = (Pad::Off, false, (i + 1).to_string(), String::new(), coral());
        let mut trig = Trig::default();
        match mode {
            Mode::Grid => {
                let s = self.gui.page * PAGE + i;
                head = self.pos().is_some_and(|p| p as usize == s);
                trig = *self.trig(s);
                if s >= self.length() {
                    state = Pad::Dead;
                } else if trig.is_note() {
                    state = if self.mute { Pad::Dim } else { Pad::Lit };
                    note = note_name(trig.note);
                } else if trig.kind == TrigKind::Lock {
                    (state, note, hue) = (Pad::Dim, "lock".into(), hue::sun());
                }
            }
            Mode::Keys => {}
            Mode::Ptn => {
                let p = self.pattern_index() / BANK * BANK + i;
                title = pattern_name(p);
                let pat = &self.patterns[p];
                let name = if pat.name.as_str().is_empty() && !pat.is_empty() { pat.sound } else { pat.name };
                note = name.as_str().chars().take(KEY_CHARS).collect();
                let on = p == self.pattern_index() || self.queued() == Some(p) && self.gui_blink();
                state = if on { Pad::Lit } else if pat.is_empty() { Pad::Off } else { Pad::Dim };
            }
            Mode::Bank if i < PATTERNS / BANK => {
                title = ((b'a' + i as u8) as char).to_string();
                state = if i == self.pattern_index() / BANK { Pad::Lit } else if self.patterns[i * BANK..(i + 1) * BANK].iter().all(|p| p.is_empty()) { Pad::Off } else { Pad::Dim };
            }
            Mode::Bank => state = Pad::Dead,
            Mode::Preset => match self.preset_names().get(self.gui.tile.presets * 16 + i) {
                Some((_, name)) => {
                    state = if name == self.pat().sound.as_str() { Pad::Lit } else { Pad::Dim };
                    // El nombre en dos renglones, cortado en su espacio.
                    let (a, b) = name.split_once(' ').unwrap_or((name, ""));
                    title = a.to_lowercase().chars().take(KEY_CHARS).collect();
                    note = b.to_lowercase().chars().take(KEY_CHARS).collect();
                }
                None => state = Pad::Dead,
            },
        }
        let ink = skin::pad(c, r, hue, state, head);
        if state == Pad::Dead {
            return;
        }
        if trig.accent {
            c.rect(r.x + 4, r.y + 4, 5, 5, ink);
        } else if mode == Mode::Grid && i.is_multiple_of(4) {
            skin::pad_mark(c, r, state, ink);
        }
        small_c(c, r.cx(), r.y + 5, &title, ink);
        small_c(c, r.cx(), r.y + 19, &note, ink);
        if trig.slide && trig.is_note() {
            arrow(c, r.cx(), r.y + 36, ink);
        }
        if mode == Mode::Grid && self.step == self.gui.page * PAGE + i && self.hold {
            skin::round_frame(c, Rect { x: r.x - 1, y: r.y - 1, w: r.w + 2, h: r.h + 2 }, 4, hue::sun());
        }
        self.zone(r, Hit::Tile(TileHit::Key(i)));
    }

    /// Las dieciséis como teclado: las negras arriba y las blancas abajo.
    fn draw_tile_note(&mut self, c: &mut Canvas, r: Rect, i: usize) {
        let Some(at) = NOTES_AT[i] else {
            skin::pad(c, r, coral(), Pad::Dead, false);
            return;
        };
        let n = ((self.octave + 1) * 12 + at).min(127);
        let on = self.sounding() == Some(n) || self.held.iter().any(|h| h.1 == n);
        let base = if i < 8 { tok::key() } else { 0xd8d8d6 };
        let fill = if on { coral() } else if self.in_scale(n) { base } else { skin::mix(base, tok::panel(), 0.6) };
        skin::round_fill(c, Rect { x: r.x + 1, y: r.y + 1, w: r.w - 2, h: r.h - 2 }, 3, fill);
        small_c(c, r.cx(), r.y + 15, &note_name(n), skin::over(fill));
        self.zone(r, Hit::Tile(TileHit::Key(i)));
    }

    fn draw_tile_screen(&mut self, c: &mut Canvas, s: Rect) {
        skin::screen(c, s);
        self.zone(s, Hit::Tile(TileHit::Screen));
        let bar = Rect { x: s.x + 1, y: s.y + 1, w: s.w - 2, h: 18 };
        c.rect(bar.x, bar.y, bar.w, bar.h, coral());
        let ink = skin::over(coral());
        c.text_small(bar.x + 5, bar.y + 3, &pattern_name(self.pattern_index()), ink);
        let name: String = self.pat().sound.as_str().to_lowercase().chars().take(18).collect();
        c.text_small(bar.x + bar.w - 5 - small_w(&name), bar.y + 3, &name, ink);
        // El dibujo de lo último que se movió; si no, el filtro.
        let inner = Rect { x: s.x + 6, y: s.y + 26, w: s.w - 12, h: s.h - 46 };
        match self.gui.param.map(Param::group) {
            Some(Group::Fenv) => self.draw_env_of(c, inner, true),
            Some(Group::Aenv) => self.draw_env_of(c, inner, false),
            Some(Group::Lfo) => self.draw_lfo_wave(c, inner),
            _ => self.draw_response(c, inner, false),
        }
        let y = s.y + s.h - 15;
        let line = if !self.message.is_empty() {
            self.message.clone()
        } else if self.hold {
            format!("p-lock · {} {}", t("tf.step"), self.step + 1)
        } else if let Some(p) = self.gui.param {
            format!("{} {}", p.full_label(), self.shown(p, self.value(p)))
        } else {
            // Sin nada que decir: el corte y la nota que suena.
            if let Some(n) = self.sounding() {
                let n = note_name(n);
                c.text_small(s.x + s.w - 6 - small_w(&n), y, &n, tok::ink());
            }
            c.text_small(s.x + 6, y, &self.shown(Param::Freq, self.value(Param::Freq)), tok::label_dim());
            return;
        };
        let line: String = line.chars().take(23).collect();
        c.text_small(s.x + 6, y, &line, tok::label());
    }

    // ---------- ratón y teclas ----------

    pub(crate) fn tile_hit(&mut self, hit: TileHit, e: MouseEvent, twice: bool) {
        match hit {
            // Dos clics: a su valor de fábrica, o fuera el lock.
            TileHit::Knob(k) => {
                self.touch_macro(k);
                let Some(p) = self.macros()[k] else {
                    self.message = t("tf.macro_hint").into();
                    return;
                };
                if twice {
                    self.reset_value(p);
                } else {
                    self.gui.drag = Some(Drag::Macro(k, e.x, e.y, self.value(p) as i32));
                }
            }
            TileHit::Mode(m) => {
                if m == Mode::Preset {
                    self.read_own();
                }
                self.lift_all();
                self.gui.tile.mode = if self.gui.tile.mode == m { Mode::Grid } else { m };
            }
            TileHit::Key(i) => self.tile_press(i, Holder::Mouse, e.command, e.alt),
            TileHit::Run(on) => self.set_run(on),
            TileHit::Restart => self.restart(),
            TileHit::NextPage => {
                let pages = self.length().div_ceil(PAGE);
                (self.gui.page, self.gui.follow) = ((self.gui.page + 1) % pages, false);
            }
            TileHit::Turn(by) => self.tile_turn(by),
            TileHit::Screen => {}
        }
    }

    fn tile_turn(&mut self, by: i32) {
        match self.gui.tile.mode {
            Mode::Keys => self.shift_octave(by),
            Mode::Preset => {
                let last = self.preset_names().len().div_ceil(16) as i32 - 1;
                self.gui.tile.presets = (self.gui.tile.presets as i32 + by).clamp(0, last) as usize;
            }
            _ => self.turn_page(by),
        }
    }

    /// Aprieta una de las dieciséis. `only`: en la grilla, toma el paso para
    /// p-lockear en vez de prenderlo; `listen`: lo escucha.
    fn tile_press(&mut self, i: usize, who: Holder, only: bool, listen: bool) {
        match self.gui.tile.mode {
            Mode::Grid => {
                let s = self.gui.page * PAGE + i;
                if s >= self.length() {
                    return;
                }
                if listen {
                    self.audition(s);
                } else if only {
                    self.hold = !(self.hold && self.step == s);
                } else {
                    self.set_trig(s, !self.trig(s).is_note());
                }
                self.step = s;
            }
            Mode::Keys => {
                if let Some(at) = NOTES_AT[i] {
                    self.press(who, ((self.octave + 1) * 12 + at).min(127));
                }
            }
            Mode::Ptn => self.select_pattern(self.pattern_index() / BANK * BANK + i),
            Mode::Bank if i < PATTERNS / BANK => {
                self.select_pattern(i * BANK + self.pattern_index() % BANK);
                // Elegido el banco, falta el pattern.
                self.gui.tile.mode = Mode::Ptn;
            }
            Mode::Bank => {}
            Mode::Preset => self.load_preset(self.gui.tile.presets * 16 + i),
        }
    }

    pub(crate) fn gui_tile_mouse(&mut self, _body: Rect, e: MouseEvent) -> bool {
        // Las listas y preguntas son de la ventana.
        (self.gui.menu, self.gui.ask, self.gui.naming) = (None, None, None);
        let hit = self.gui.hit(e.x, e.y);
        let busy = self.gui.drag.is_some() || !self.held.is_empty();
        if e.kind == MouseKind::Down {
            self.message.clear();
        }
        self.gui_mouse(e);
        // Dos clics en el corte o en el volumen: a su valor, como las otras.
        if let Some(MenuKind::Macro(p)) = self.gui.menu.take().map(|m| m.kind) {
            self.reset_value(p);
        }
        match e.kind {
            MouseKind::Down | MouseKind::Wheel(_) => hit.is_some_and(|h| h != Hit::Tile(TileHit::Screen)),
            _ => busy,
        }
    }

    /// Un doble clic abre la ventana donde no hay nada que tocar.
    pub(crate) fn gui_tile_opens(&self, x: i32, y: i32) -> bool {
        matches!(self.gui.hit(x, y), None | Some(Hit::Tile(TileHit::Screen)))
    }

    pub(crate) fn gui_tile_key(&mut self, key: KeyEvent) -> bool {
        // Soltar sólo importa si la tecla sostenía una nota.
        if key.kind == KeyEventKind::Release {
            return matches!(key.code, KeyCode::Char(c) if self.lift(Holder::Key(c.to_ascii_lowercase())));
        }
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT) {
            return false;
        }
        let KeyCode::Char(c) = key.code else { return false };
        let c = c.to_ascii_lowercase();
        if let Some(i) = KEYS.iter().position(|&k| k == c) {
            if key.kind != KeyEventKind::Repeat {
                self.tile_press(i, Holder::Key(c), false, false);
            }
            return true;
        }
        match c {
            _ if self.gui.tile.mode == Mode::Keys && key_note(c, false).is_some() => return self.play_key(&key),
            '[' => self.tile_turn(-1),
            ']' => self.tile_turn(1),
            _ => return false,
        }
        true
    }
}
