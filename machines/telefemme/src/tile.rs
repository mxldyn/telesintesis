//! La miniatura: el frente de una máquina de verdad, con su pantalla, ocho
//! perillas por página y dieciséis teclas. Sus zonas van en la misma lista que
//! las de la ventana (nunca se ven las dos a la vez), así el ratón es uno solo.

use crate::draw::{algo_diagram, pink};
use crate::gui::{Drag, Hit, key_note};
use crate::model::*;
use crate::ui::{Holder, TelefemmeUi};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::sync::Arc;
use tele_gfx::skin::{self, Pad, Transport, hue, tok};
use tele_gfx::widgets::{Rect, small_c, small_w};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::HostView;

/// La proporción del frente de un Digitone (215 × 176 mm), con el alto de la
/// miniatura de teletrack y el ancho de las chicas.
pub const TILE_SIZE: (i32, i32) = (376, 304);

/// Las letras que entran en una de las dieciséis teclas.
const KEY_CHARS: usize = 5;

/// Las teclas del teclado que hacen de las dieciséis, en dos filas.
const KEYS: [char; 16] = ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'z', 'x', 'c', 'v', 'b', 'n', 'm', ','];
/// Lo que toca cada una en el modo teclado: las negras arriba.
const NOTES_AT: [Option<u8>; 16] =
    [None, Some(1), Some(3), None, Some(6), Some(8), Some(10), None, Some(0), Some(2), Some(4), Some(5), Some(7), Some(9), Some(11), Some(12)];

const PAGES: [&str; 6] = ["trig", "syn", "fltr", "amp", "fx", "mod"];

/// Las perillas de cada página.
type Knobs = [Option<Param>; 8];
macro_rules! knobs {
    ($($p:ident),*) => { [$(Some(Param::$p)),*] };
}
const TRIG: [Knobs; 3] = [
    knobs![Note, Vel, Len, Prob, Cond, Vfad, LfoT, FltT],
    knobs![Rtrg, Rate, Rlen, Port, Ptim, Play, Uni, Sprd],
    [Some(Param::Oct), Some(Param::Velo), Some(Param::Vcs), None, None, None, None, None],
];
const SYN: [Knobs; 4] = [
    knobs![Algo, RatC, RatA, RatB1, Harm, Dtun, Fdbk, Mix],
    knobs![AtkA, DecA, EndA, LevA, AtkB, DecB, EndB, LevB],
    knobs![DelA, TrgA, RstA, Phrt, DelB, TrgB, RstB, Tune],
    knobs![OfsC, OfsA, OfsB1, OfsB2, KeyA, KeyB1, KeyB2, RatB2],
];
const FLTR: [Knobs; 2] = [knobs![Fatk, Fdec, Fsus, Frel, Freq, Reso, Type, Fenv], [Some(Param::Fdel), Some(Param::Fkey), Some(Param::Base), Some(Param::Wdth), Some(Param::Filt), Some(Param::Bwrt), Some(Param::Frst), None]];
const AMP: [Knobs; 2] = [knobs![Atk, Hold, Dec, Sus, Rel, Mode, Pan, Vol], [Some(Param::Arst), None, None, None, None, None, None, None]];
const FX: [Knobs; 1] = [knobs![Over, Bits, Srr, Odrt, SndD, SndR, SndC, Srrt]];

/// Qué son las dieciséis teclas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Mode {
    #[default]
    Grid,
    Preset,
    Mute,
    Keys,
    Trk,
    Ptn,
    Bank,
}

#[derive(Default)]
pub(crate) struct Tile {
    pub mode: Mode,
    /// La página de parámetros (en `PAGES`) y la hoja de cada una.
    page: Option<usize>,
    sheet: [usize; 6],
    /// Por qué dieciséis presets va.
    presets: usize,
}

impl Tile {
    /// De fábrica, la del motor.
    fn page(&self) -> usize {
        self.page.unwrap_or(1)
    }
}

/// Lo que se toca en la miniatura y no está en la ventana.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TileHit {
    Page(usize),
    Mode(Mode),
    Key(usize),
    /// Los dos operadores B en una perilla: a lo alto B1, a lo ancho B2.
    RatioB,
    Run(bool),
    Restart,
    NextPage,
    Turn(i32),
    Screen,
}

impl TelefemmeUi {
    fn sheets(&self, page: usize) -> usize {
        [TRIG.len(), SYN.len(), FLTR.len(), AMP.len(), FX.len(), LFOS][page]
    }

    /// Las perillas a la vista: también las de una superficie y los CC.
    pub(crate) fn tile_params(&self) -> Knobs {
        let page = self.gui.tile.page();
        let n = self.gui.tile.sheet[page];
        match page {
            0 => TRIG[n],
            1 => SYN[n],
            2 => FLTR[n],
            3 => AMP[n],
            4 => FX[n],
            _ => std::array::from_fn(|f| Some(ALL_PARAMS[lfo(n, f)])),
        }
    }

    pub(crate) fn draw_tile_body(&mut self, c: &mut Canvas, b: Rect, host: &HostView) {
        self.poll();
        self.gui.playing = host.playing;
        self.gui.hits.clear();
        if self.gui.follow
            && let Some(p) = self.pos(self.track)
        {
            self.gui.page = p as usize / PAGE;
        }
        self.gui.page = self.gui.page.min(self.length(self.track).div_ceil(PAGE) - 1);
        self.step = self.step.min(self.length(self.track) - 1);

        let (x, y) = (b.x + 7, b.y + 6);
        // Izquierda: el nivel de la pista y qué son las teclas.
        let level = self.tr().level;
        skin::knob(c, x + 21, y + 28, 14, level as f32 / 127.0, pink(), tok::ink());
        small_c(c, x + 21, y, &format!("t{} lev", self.track + 1), tok::label_dim());
        small_c(c, x + 21, y + 44, &level.to_string(), tok::ink());
        self.zone(Rect { x, y, w: 42, h: 58 }, Hit::Level(self.track, Rect { x, y, w: 0, h: 0 }));
        for (label, mode, dy, h) in [
            ("preset", Mode::Preset, 90, 24),
            ("mute", Mode::Mute, 118, 24),
            ("keys", Mode::Keys, 148, 28),
            ("trk", Mode::Trk, 180, 28),
            ("ptn", Mode::Ptn, 212, 28),
            ("bank", Mode::Bank, 244, 26),
        ] {
            self.tile_button(c, Rect { x, y: y + dy, w: 42, h }, label, self.gui.tile.mode == mode, TileHit::Mode(mode));
        }

        let sx = x + 47;
        self.draw_tile_screen(c, Rect { x: sx, y, w: 150, h: 112 });
        // El transporte de la secuencia.
        let (ty, th) = (y + 118, 24);
        for (i, (kind, on, color, hit)) in [
            (Transport::Rec, self.rec, tok::alert(), Hit::Rec),
            (Transport::Play, self.run, tok::go(), Hit::Tile(TileHit::Run(true))),
            (Transport::Stop, !self.run, tok::label(), Hit::Tile(TileHit::Run(false))),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect { x: sx + i as i32 * 25, y: ty, w: 24, h: th };
            let dy = skin::key(c, r, on);
            skin::transport(c, r.cx(), r.y + th / 2 + dy, kind, if on { color } else { tok::label_dim() });
            self.zone(r, hit);
        }
        for (dx, w, label, hit) in [(77, 15, "<", Hit::PatternStep(-1)), (93, 41, "retrig", Hit::Tile(TileHit::Restart)), (135, 15, ">", Hit::PatternStep(1))] {
            let r = Rect { x: sx + dx, y: ty, w, h: th };
            skin::key(c, r, false);
            small_c(c, r.cx(), r.y + 6, label, tok::label());
            self.zone(r, hit);
        }

        // Las ocho perillas.
        let kx = sx + 154;
        for (i, p) in self.tile_params().into_iter().enumerate() {
            let (cx, cy) = (kx + 20 + (i as i32 % 4) * 40, y + 28 + (i as i32 / 4) * 58);
            match p {
                Some(Param::RatB1) if self.gui.tile.page() == 1 => {
                    // Las dos relaciones en una perilla, sin los ceros que sobran.
                    let short = |p: Param| {
                        let s = p.show(self.value(p));
                        s.trim_end_matches('0').trim_end_matches('.').trim_start_matches('0').to_string()
                    };
                    let both = format!("{}/{}", short(Param::RatB1), short(Param::RatB2));
                    let locked = self.locked(Param::RatB2);
                    self.knob_with(c, Param::RatB1, cx, cy, 14, "b1/b2", pink(), &both);
                    if locked && !self.locked(Param::RatB1) {
                        small_c(c, cx, cy + 16, &both, pink());
                    }
                    self.zone(Rect { x: cx - 20, y: cy - 28, w: 40, h: 58 }, Hit::Tile(TileHit::RatioB));
                }
                Some(p) => {
                    // Una sola palabra, y de un destino, sólo su nombre: no
                    // hay lugar para más.
                    let label = p.label().split(' ').next().unwrap_or_default();
                    // La fuente chica no tiene la raya.
                    let v = p.show(self.value(p)).replace('—', "-");
                    let short = if matches!(p.kind(), Kind::Dest) { v.rsplit(" · ").next().unwrap_or_default().split(' ').next().unwrap_or_default() } else { &v };
                    self.knob_with(c, p, cx, cy, 14, label, pink(), short);
                }
                None => skin::knob(c, cx, cy, 14, 0.0, tok::edge(), tok::off()),
            }
        }
        for (i, name) in PAGES.into_iter().enumerate() {
            self.tile_button(c, Rect { x: kx + i as i32 * 27, y: ty, w: 26, h: th }, name, self.gui.tile.page() == i, TileHit::Page(i));
        }

        let ky = y + 148;
        for i in 0..16 {
            let r = Rect { x: sx + (i as i32 % 8) * 33, y: ky + (i as i32 / 8) * 62, w: 32, h: 60 };
            self.draw_tile_key(c, r, i);
        }

        // A la derecha de las teclas: las páginas y lo que las acompaña.
        let px = sx + 269;
        let mode = self.gui.tile.mode;
        let pages = self.length(self.track).div_ceil(PAGE);
        let caption = match mode {
            Mode::Keys => format!("oct {}", self.octave),
            Mode::Preset => format!("{}:{}", self.gui.tile.presets + 1, self.preset_names().len().div_ceil(16)),
            _ => format!("{}:{pages}", self.gui.page + 1),
        };
        small_c(c, px + 23, ky, &caption, tok::label_dim());
        let head = self.pos(self.track).map(|p| p as usize / PAGE);
        for i in 0..MAX_PAGES {
            let color = if head == Some(i) { tok::go() } else if i == self.gui.page { pink() } else if i < pages { tok::off() } else { tok::groove() };
            let r = Rect { x: px + 1 + (i as i32 % 4) * 12, y: ky + 16 + (i as i32 / 4) * 9, w: 9, h: 5 };
            skin::led(c, r, Some(color));
            if i < pages {
                self.zone(Rect { x: r.x - 1, y: r.y - 2, w: 11, h: 9 }, Hit::Page(i));
            }
        }
        self.tile_button(c, Rect { x: px, y: ky + 36, w: 46, h: 24 }, "page", false, TileHit::NextPage);
        self.tile_button(c, Rect { x: px, y: ky + 64, w: 22, h: 26 }, "-", false, TileHit::Turn(-1));
        self.tile_button(c, Rect { x: px + 24, y: ky + 64, w: 22, h: 26 }, "+", false, TileHit::Turn(1));
        let r = Rect { x: px, y: ky + 94, w: 46, h: 28 };
        let dy = skin::key(c, r, self.fill);
        small_c(c, r.cx(), r.y + 8 + dy, "fill", if self.fill { tok::lit() } else { tok::label() });
        self.zone(r, Hit::Fill);
    }

    fn tile_button(&mut self, c: &mut Canvas, r: Rect, label: &str, on: bool, hit: TileHit) {
        let dy = skin::key(c, r, on);
        small_c(c, r.cx(), r.y + (r.h - 12) / 2 + dy, label, if on { tok::lit() } else { tok::label() });
        self.zone(r, Hit::Tile(hit));
    }

    fn draw_tile_key(&mut self, c: &mut Canvas, r: Rect, i: usize) {
        let mode = self.gui.tile.mode;
        // Lo que dice la tecla, cómo está y si por ahí va la secuencia.
        let (mut state, mut head, mut title, mut note, mut hue) = (Pad::Off, false, (i + 1).to_string(), String::new(), pink());
        match mode {
            Mode::Grid => {
                let s = self.gui.page * PAGE + i;
                head = self.pos(self.track).is_some_and(|p| p as usize == s);
                let trig = self.trig(self.track, s);
                let base = self.tr().values[Param::Note as usize];
                if s >= self.length(self.track) {
                    state = Pad::Dead;
                } else if trig.kind == TrigKind::Note {
                    state = if self.mutes[self.track] { Pad::Dim } else { Pad::Lit };
                    let n = trig.notes()[0].note;
                    note = note_name(if n == NO_LOCK { base } else { n });
                } else if trig.kind == TrigKind::Lock {
                    (state, note, hue) = (Pad::Dim, "lock".into(), hue::sun());
                }
            }
            Mode::Keys => {
                let Some(at) = NOTES_AT[i] else {
                    skin::pad(c, r, hue, Pad::Dead, false);
                    return;
                };
                let n = (self.octave + 1) * 12 + at;
                title = note_name(n.min(127));
                state = if self.held.iter().any(|h| h.2 == n) { Pad::Lit } else if self.in_scale(n.min(127)) { Pad::Dim } else { Pad::Off };
            }
            Mode::Trk | Mode::Mute => {
                let t = Arc::clone(&self.pat().tracks[i]);
                note = t.name.as_str().chars().take(KEY_CHARS).collect();
                let on = if mode == Mode::Trk { i == self.track } else { !self.mutes[i] };
                head = mode == Mode::Trk && self.track_sounding(i);
                state = if on { Pad::Lit } else if t.is_silent() { Pad::Off } else { Pad::Dim };
            }
            Mode::Ptn => {
                let p = self.pattern_index() / BANK * BANK + i;
                title = pattern_name(p);
                note = self.patterns[p].name.as_str().chars().take(KEY_CHARS).collect();
                let on = p == self.pattern_index() || self.queued() == Some(p) && self.gui_blink();
                state = if on { Pad::Lit } else if self.patterns[p].is_empty() { Pad::Off } else { Pad::Dim };
            }
            Mode::Bank if i < PATTERNS / BANK => {
                title = ((b'a' + i as u8) as char).to_string();
                state = if i == self.pattern_index() / BANK { Pad::Lit } else if self.patterns[i * BANK..(i + 1) * BANK].iter().all(|p| p.is_empty()) { Pad::Off } else { Pad::Dim };
            }
            Mode::Bank => state = Pad::Dead,
            Mode::Preset => {
                let names = self.preset_names();
                match names.get(self.gui.tile.presets * 16 + i) {
                    Some((_, name)) => {
                        state = if name == self.tr().name.as_str() { Pad::Lit } else { Pad::Dim };
                        // El nombre en dos renglones, cortado en su espacio.
                        let (a, b) = name.split_once(' ').unwrap_or((name, ""));
                        title = a.to_lowercase().chars().take(KEY_CHARS).collect();
                        note = b.to_lowercase().chars().take(KEY_CHARS).collect();
                    }
                    None => state = Pad::Dead,
                }
            }
        }
        let ink = skin::pad(c, r, hue, state, head);
        if state == Pad::Dead {
            return;
        }
        if mode == Mode::Grid && i.is_multiple_of(4) {
            skin::pad_mark(c, r, state, ink);
        }
        small_c(c, r.cx(), r.y + 14, &title, ink);
        small_c(c, r.cx(), r.y + 34, &note, ink);
        if mode == Mode::Grid && self.step == self.gui.page * PAGE + i && self.hold {
            skin::round_frame(c, Rect { x: r.x - 1, y: r.y - 1, w: r.w + 2, h: r.h + 2 }, 4, hue::sun());
        }
        self.zone(r, Hit::Tile(TileHit::Key(i)));
    }

    fn draw_tile_screen(&mut self, c: &mut Canvas, s: Rect) {
        skin::screen(c, s);
        self.zone(s, Hit::Tile(TileHit::Screen));
        let bar = Rect { x: s.x + 1, y: s.y + 1, w: s.w - 2, h: 18 };
        c.rect(bar.x, bar.y, bar.w, bar.h, pink());
        let ink = skin::over(pink());
        let page = self.gui.tile.page();
        let sheet = self.gui.tile.sheet[page];
        c.text_small(bar.x + 4, bar.y + 3, &pattern_name(self.pattern_index()), ink);
        c.text_small(bar.x + 27, bar.y + 3, &format!("{} {}/{}", PAGES[page], sheet + 1, self.sheets(page)), ink);
        // El nombre, hasta donde entra.
        let name: String = format!("t{} {}", self.track + 1, self.tr().name.as_str().to_lowercase()).chars().take(12).collect();
        c.text_small(bar.x + bar.w - 4 - small_w(&name), bar.y + 3, &name, ink);
        let inner = Rect { x: s.x + 8, y: s.y + 26, w: s.w - 16, h: 62 };
        match (page, sheet) {
            (1, 0) => {
                let algo = self.value(Param::Algo) as usize;
                algo_diagram(c, s.x + 12, s.y + 22, algo, 15, (23, 16), None);
                self.draw_wave(c, Rect { x: s.x + 98, y: s.y + 34, w: 44, h: 44 });
            }
            (1, 1) => {
                let w = inner.w / 2 - 4;
                for (i, e) in [[Param::AtkA, Param::DecA, Param::EndA, Param::LevA], [Param::AtkB, Param::DecB, Param::EndB, Param::LevB]].into_iter().enumerate() {
                    let r = Rect { x: inner.x + i as i32 * (w + 8), w, ..inner };
                    self.draw_env(c, r, crate::draw::EnvShape { attack: e[0], decay: e[1], end: e[2], release: None, peak: Some(e[3]) });
                }
            }
            (2, 0) => self.draw_env(c, inner, crate::draw::EnvShape { attack: Param::Fatk, decay: Param::Fdec, end: Param::Fsus, release: Some(Param::Frel), peak: None }),
            (3, 0) if self.value(Param::Mode) != 0 => self.draw_ahd(c, inner),
            (3, 0) => self.draw_env(c, inner, crate::draw::EnvShape { attack: Param::Atk, decay: Param::Dec, end: Param::Sus, release: Some(Param::Rel), peak: None }),
            (5, n) => self.draw_lfo_wave(c, inner, n),
            _ => {
                // Lo que no tiene dibujo, como barras.
                for (i, p) in self.tile_params().into_iter().enumerate() {
                    let Some(p) = p else { continue };
                    let x = inner.x + i as i32 * inner.w / 8;
                    let h = inner.h * self.value(p) as i32 / p.max() as i32;
                    c.rect(x, inner.y, inner.w / 8 - 4, inner.h, tok::groove());
                    c.rect(x, inner.y + inner.h - h, inner.w / 8 - 4, h, pink());
                }
            }
        }
        let line = if !self.message.is_empty() {
            self.message.clone()
        } else if self.hold {
            format!("p-lock · {} {}", tele_ui::i18n::t("tf.step"), self.step + 1)
        } else {
            self.gui.param.map_or(String::new(), |p| format!("{}  {}", p.full_label(), p.show(self.value(p))))
        };
        let voices = self.shared.voices.load(std::sync::atomic::Ordering::Relaxed);
        if line.is_empty() && voices > 0 {
            let line = format!("{} {voices}/{VOICES}", tele_ui::i18n::t("tf.voices"));
            c.text_small(s.x + 8, s.y + s.h - 13, &line, tok::label_dim());
        }
        let line: String = line.chars().take(22).collect();
        c.text_small(s.x + 8, s.y + s.h - 13, &line, tok::label());
    }

    // ---------- ratón y teclas ----------

    pub(crate) fn tile_hit(&mut self, hit: TileHit, e: MouseEvent, twice: bool) {
        match hit {
            // La página elegida otra vez: su hoja siguiente.
            TileHit::Page(p) => {
                if self.gui.tile.page() == p {
                    self.gui.tile.sheet[p] = (self.gui.tile.sheet[p] + 1) % self.sheets(p);
                }
                self.gui.tile.page = Some(p);
            }
            TileHit::Mode(m) => {
                if m == Mode::Preset {
                    self.read_own();
                }
                self.lift_all();
                self.gui.tile.mode = if self.gui.tile.mode == m { Mode::Grid } else { m };
            }
            TileHit::Key(i) => self.tile_press(i, Holder::Mouse, e.command, e.alt),
            TileHit::RatioB if twice => {
                self.reset_value(Param::RatB1);
                self.reset_value(Param::RatB2);
            }
            TileHit::RatioB => {
                let take = |p: Param| Some((p, self.value(p) as i32, crate::gui::per_pixel(p)));
                let (across, up) = (take(Param::RatB2), take(Param::RatB1));
                self.gui.param = Some(Param::RatB1);
                self.gui.drag = Some(Drag::Values { x: e.x, y: e.y, across, up, step: false });
            }
            TileHit::Run(on) => self.set_run(on),
            TileHit::Restart => self.restart(),
            TileHit::NextPage => {
                let pages = self.length(self.track).div_ceil(PAGE);
                (self.gui.page, self.gui.follow) = ((self.gui.page + 1) % pages, false);
            }
            TileHit::Turn(by) => match self.gui.tile.mode {
                Mode::Keys => self.shift_octave(by),
                Mode::Preset => {
                    let last = self.preset_names().len().div_ceil(16) as i32 - 1;
                    self.gui.tile.presets = (self.gui.tile.presets as i32 + by).clamp(0, last) as usize;
                }
                _ => self.turn_page(by),
            },
            TileHit::Screen => {}
        }
    }

    /// Aprieta una de las dieciséis. `only`: en la grilla, toma el paso para
    /// p-lockear en vez de prenderlo; `listen`: lo escucha.
    fn tile_press(&mut self, i: usize, who: Holder, only: bool, listen: bool) {
        match self.gui.tile.mode {
            Mode::Grid => {
                let s = self.gui.page * PAGE + i;
                if s >= self.length(self.track) {
                    return;
                }
                if listen {
                    self.audition(self.track, s);
                } else if only {
                    self.hold = !(self.hold && self.step == s);
                } else {
                    let on = self.trig(self.track, s).kind != TrigKind::Note;
                    self.set_trig(self.track, s, on);
                }
                self.step = s;
            }
            Mode::Keys => {
                if let Some(at) = NOTES_AT[i] {
                    self.press(who, ((self.octave + 1) * 12 + at).min(127));
                }
            }
            Mode::Trk => self.select_track(i),
            Mode::Mute => self.set_mute(i, !self.mutes[i]),
            Mode::Ptn => self.select_pattern(self.pattern_index() / BANK * BANK + i),
            Mode::Bank if i < PATTERNS / BANK => {
                self.select_pattern(i * BANK + self.pattern_index() % BANK);
                // Elegido el banco, falta el pattern.
                self.gui.tile.mode = Mode::Ptn;
            }
            Mode::Bank => {}
            Mode::Preset => self.load_preset(self.track, self.gui.tile.presets * 16 + i),
        }
    }

    pub(crate) fn gui_tile_mouse(&mut self, _body: Rect, e: MouseEvent) -> bool {
        // Las listas y preguntas son de la ventana.
        (self.gui.menu, self.gui.ask, self.gui.naming, self.gui.sends) = (None, None, None, false);
        let hit = self.gui.hit(e.x, e.y);
        let busy = self.gui.drag.is_some() || !self.held.is_empty();
        if e.kind == MouseKind::Down {
            self.message.clear();
        }
        self.gui_mouse(e);
        match e.kind {
            MouseKind::Down | MouseKind::Wheel(_) => hit.is_some_and(|h| h != Hit::Tile(TileHit::Screen)),
            _ => busy,
        }
    }

    pub(crate) fn gui_tile_scroll(&mut self, _body: Rect, x: i32, y: i32, px: f32) -> bool {
        self.gui_scroll(x, y, px)
    }

    /// Un doble clic abre la ventana donde no hay nada que tocar.
    pub(crate) fn gui_tile_opens(&self, _body: Rect, x: i32, y: i32) -> bool {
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
            '1'..='8' if self.gui.tile.mode != Mode::Keys => {
                let t = c as usize - '1' as usize;
                self.set_mute(t, !self.mutes[t]);
            }
            _ if self.gui.tile.mode == Mode::Keys && key_note(c, false).is_some() => return self.play_key(&key),
            '[' => self.tile_turn(-1),
            ']' => self.tile_turn(1),
            _ => return false,
        }
        true
    }

    fn tile_turn(&mut self, by: i32) {
        let e = MouseEvent { x: 0, y: 0, kind: MouseKind::Down, command: false, shift: false, alt: false };
        self.tile_hit(TileHit::Turn(by), e, false);
    }
}
