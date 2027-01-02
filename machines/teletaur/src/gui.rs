//! La ventana de teletaur: el estado de la pantalla y lo que hacen el ratón y
//! el teclado. El dibujo está en `draw` (el sonido) y en `seq` (la secuencia y
//! los patterns).

use crate::model::*;
use crate::seq::RollDrag;
use crate::ui::{Field, Holder, TeletaurUi};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tele_gfx::widgets::Rect;
use tele_gfx::{MouseEvent, MouseKind};
use tele_ui::i18n::t;

/// Un parámetro con más valores que estos se mueve de a uno por píxel; con
/// menos, uno cada [`NOTCH`] píxeles.
const DETENTS: i32 = 24;
const NOTCH: i32 = 12;
/// Dos clics seguidos en lo mismo.
const DOUBLE: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum View {
    #[default]
    Main,
    Patterns,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Tab {
    #[default]
    Step,
    Roll,
}

/// Un canal MIDI en la lista y en su botón.
pub(crate) fn channel_label(channel: u8) -> String {
    if channel == 0 { "off".into() } else { channel.to_string() }
}

/// Una lista abierta.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuKind {
    Presets,
    Scale,
    /// Condición A:B del paso.
    Ratio,
    /// El canal MIDI.
    Channel,
    /// Lo que entra al filtro de afuera.
    Input,
    /// Qué perilla de la miniatura mueve un parámetro.
    Macro(Param),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Menu {
    pub kind: MenuKind,
    /// De dónde cuelga.
    pub at: Rect,
    pub cursor: usize,
    /// Primera columna a la vista.
    pub scroll: usize,
}

/// Lo que se está escribiendo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Naming {
    Preset,
    Pattern(usize),
}

/// Lo que borra trabajo y espera un enter.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Ask {
    ClearSteps,
    ClearPattern(usize),
    Init,
    DeletePreset(String),
}

/// Los números del pattern, en la cabecera de la secuencia.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Number {
    Length,
    Speed,
    Swing,
    Accent,
    Change,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Hit {
    Pattern(usize),
    PatternStep(i32),
    Patterns,
    KeysMode,
    Mute,
    /// Una perilla, un riel o un número que se arrastra.
    Param(Param),
    /// Un punto de un dibujo: qué mueve a lo ancho y a lo alto.
    Point(Option<Param>, Option<Param>),
    Set(Param, u8),
    Flip(Param),
    Open(MenuKind, Rect),
    MenuItem(usize),
    /// El resto de una lista abierta: el clic no pasa a lo que tapa.
    Sheet,
    Init,
    Save,
    Tab(Tab),
    Rotate(bool),
    Number(Number),
    Follow,
    Double,
    Clear,
    Page(usize),
    Step(usize),
    /// Algo de la nota del paso con el cursor.
    Field(Field),
    /// Un valor de los que son del paso.
    StepParam(Param),
    StepAccent,
    StepSlide,
    Cond(u8),
    /// Un p-lock de la lista.
    Lock(Param),
    Hold,
    Piano(u8),
    Rec,
    Quantize,
    Octave(i32),
    Roll,
    Velocity,
    PatternCell(usize),
    Rename,
    Fill,
    /// Lo que sólo está en la miniatura.
    Tile(crate::tile::TileHit),
}

/// Un parámetro agarrado: desde qué valor y cuántos valores por píxel.
type Grab = Option<(Param, i32, f32)>;

#[derive(Clone)]
pub(crate) enum Drag {
    /// Uno o dos valores que siguen al ratón.
    Values { x: i32, y: i32, across: Grab, up: Grab },
    /// Lo mismo, de los que son del paso o de un lock suyo.
    OfStep { p: Param, x: i32, y: i32, from: i32 },
    Field { f: Field, x: i32, y: i32, from: i32 },
    /// Una perilla de la miniatura: cuál, desde dónde y desde qué valor.
    Macro(usize, i32, i32, i32),
    /// Poner (o sacar) notas en los pasos que se cruzan.
    Paint(bool, usize),
    Number { n: Number, x: i32, y: i32, from: i32 },
    Piano,
    Roll(RollDrag),
    Velocity,
}

pub(crate) struct Gui {
    pub view: View,
    pub tab: Tab,
    pub playing: bool,
    pub hits: Vec<(Rect, Hit)>,
    pub drag: Option<Drag>,
    pub click: Option<(Hit, Instant)>,
    /// La última perilla tocada: la mueven ↑ y ↓.
    pub param: Option<Param>,
    pub menu: Option<Menu>,
    pub naming: Option<(Naming, String)>,
    pub ask: Option<Ask>,
    /// La página de la secuencia a la vista, y si sigue a lo que suena.
    pub page: usize,
    pub follow: bool,
    pub keys_mode: bool,
    /// La nota de arriba del roll.
    pub roll_top: i32,
    pub cursor: usize,
    pub midi_chip: Rect,
    /// La última nota que se está grabando: pattern, paso y nota.
    pub take: Option<(usize, usize, u8)>,
    pub surface_at: (usize, usize),
    /// Las columnas y filas de la superficie que pidió los pads, y cuándo: su
    /// marco se ve mientras está conectada.
    pub surface_seen: std::cell::Cell<Option<(usize, usize, Instant)>>,
    /// El pattern que se acaba de copiar o de pegar (`true`), para avisarlo en
    /// su celda.
    pub notice: Option<(usize, bool, Instant)>,
    /// Lo que un trackpad todavía no movió.
    pub rest: f32,
    pub tile: crate::tile::Tile,
}

impl Default for Gui {
    fn default() -> Self {
        Self {
            view: View::Main,
            tab: Tab::Step,
            playing: false,
            hits: Vec::new(),
            drag: None,
            click: None,
            param: None,
            menu: None,
            naming: None,
            ask: None,
            page: 0,
            follow: true,
            keys_mode: false,
            roll_top: 50,
            cursor: 0,
            midi_chip: Rect::default(),
            take: None,
            surface_at: (0, 0),
            surface_seen: Default::default(),
            notice: None,
            rest: 0.0,
            tile: crate::tile::Tile::default(),
        }
    }
}

impl Gui {
    pub(crate) fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|h| h.1)
    }
}

/// Cuántos valores mueve un píxel.
pub(crate) fn per_pixel(p: Param) -> f32 {
    if p.max() as i32 > DETENTS { 1.0 } else { 1.0 / NOTCH as f32 }
}

/// La nota que toca una tecla, contada desde el do de la octava: los números
/// son las blancas y, en el modo teclado, las letras de abajo las negras (las
/// mismas teclas que en teletrack).
pub(crate) fn key_note(c: char, sharps: bool) -> Option<u8> {
    const WHITE: [u8; 10] = [0, 2, 4, 5, 7, 9, 11, 12, 14, 16];
    match c {
        '1'..='9' => Some(WHITE[c as usize - '1' as usize]),
        '0' => Some(WHITE[9]),
        'q' if sharps => Some(1),
        'w' if sharps => Some(3),
        'r' if sharps => Some(6),
        't' if sharps => Some(8),
        'y' if sharps => Some(10),
        'i' if sharps => Some(13),
        'o' if sharps => Some(15),
        _ => None,
    }
}

impl TeletaurUi {
    // ---------- escala ----------

    pub(crate) fn in_scale(&self, note: u8) -> bool {
        tele_seq::quantize(note as i32, self.key, self.scale) == note as i32
    }

    /// La nota `i` de la escala, desde la tónica en la octava elegida.
    pub(crate) fn scale_note(&self, i: usize) -> Option<u8> {
        let from = (self.octave as i32 + 1) * 12 + (self.key as i32 - 1).max(0);
        (from..128).filter(|&n| self.in_scale(n as u8)).nth(i).map(|n| n as u8)
    }

    pub(crate) fn scale_label(&self) -> String {
        if self.key == 0 {
            return t("tf.chromatic").into();
        }
        format!("{} {}", tele_seq::KEY_NAMES[self.key as usize - 1], tele_seq::SCALES[self.scale as usize].0).to_lowercase()
    }

    // ---------- lo que abre y cierra ----------

    pub(crate) fn toggle_patterns(&mut self) {
        self.gui.cursor = self.pattern_index();
        self.gui.view = if self.gui.view == View::Patterns { View::Main } else { View::Patterns };
    }

    pub(crate) fn patterns_open(&self) -> bool {
        self.gui.view == View::Patterns
    }

    pub(crate) fn open_menu(&mut self, kind: MenuKind, at: Rect) {
        if kind == MenuKind::Presets {
            self.read_own();
        }
        let cursor = self.menu_current(kind);
        self.gui.menu = Some(Menu { kind, at, cursor, scroll: 0 });
    }

    /// Los renglones de una lista.
    pub(crate) fn menu_items(&self, kind: MenuKind) -> Vec<String> {
        match kind {
            MenuKind::Presets => std::iter::once(format!("+ {}", t("tf.save_as")))
                .chain(self.preset_names().into_iter().map(|(own, n)| if own { format!("· {n}") } else { n }))
                .collect(),
            MenuKind::Scale => std::iter::once(t("tf.chromatic").to_string())
                .chain((0..12).flat_map(|k| tele_seq::SCALES.iter().map(move |s| format!("{} {}", tele_seq::KEY_NAMES[k], s.0).to_lowercase())))
                .collect(),
            MenuKind::Ratio => tele_seq::cond_ratios().map(|(_, a, b)| format!("{a}:{b}")).collect(),
            MenuKind::Channel => (0..=CHANNELS).map(channel_label).collect(),
            MenuKind::Input => std::iter::once(t("tf.no_dest").to_string()).chain(self.sources.iter().map(|s| s.0.clone())).collect(),
            MenuKind::Macro(_) => (0..MACROS)
                .map(|k| format!("{}  {}", macro_name(k), self.macros()[k].map_or_else(|| t("tt.macro_free").to_string(), Param::full_label)))
                .chain([t("tt.macro_reset").to_string()])
                .collect(),
        }
    }

    /// El renglón de lo que está puesto.
    fn menu_current(&self, kind: MenuKind) -> usize {
        match kind {
            MenuKind::Presets => self.preset_names().iter().position(|n| n.1 == self.pat().sound.as_str()).map_or(0, |i| i + 1),
            MenuKind::Scale if self.key == 0 => 0,
            MenuKind::Scale => 1 + (self.key as usize - 1) * tele_seq::SCALES.len() + self.scale as usize,
            MenuKind::Ratio => tele_seq::cond_ratios().position(|r| r.0 == self.step_value(Param::Cond)).unwrap_or(0),
            MenuKind::Channel => self.channel as usize,
            MenuKind::Input => self.sources.iter().position(|s| s.1).map_or(0, |i| i + 1),
            // La que ya lo tiene, o la primera libre.
            MenuKind::Macro(p) => self.macro_of(p).or(self.macros().iter().position(Option::is_none)).unwrap_or(0),
        }
    }

    fn menu_pick(&mut self, kind: MenuKind, i: usize) {
        self.gui.menu = None;
        match kind {
            MenuKind::Presets if i == 0 => self.start_save(),
            MenuKind::Presets => self.load_preset(i - 1),
            MenuKind::Scale => {
                (self.key, self.scale) = match i.checked_sub(1) {
                    None => (0, 0),
                    Some(k) => ((k / tele_seq::SCALES.len()) as u8 + 1, (k % tele_seq::SCALES.len()) as u8),
                }
            }
            MenuKind::Ratio => {
                if let Some((code, ..)) = tele_seq::cond_ratios().nth(i) {
                    self.set_step_value(Param::Cond, code as i32);
                }
            }
            MenuKind::Channel => self.set_channel(i as i32),
            // Conectar es cosa del host: lo mismo que un cable en la patchera.
            MenuKind::Input => self.wanted = Some(i.checked_sub(1).and_then(|i| self.sources.get(i)).map_or(String::new(), |s| s.0.clone())),
            MenuKind::Macro(p) if i >= MACROS => self.reset_value(p),
            // En la que ya lo tiene, lo suelta.
            MenuKind::Macro(p) => self.assign_macro(i, if self.macros()[i] == Some(p) { None } else { Some(p) }),
        }
    }

    fn start_save(&mut self) {
        // Uno de fábrica se guarda con otro nombre: el suyo queda como está.
        let name = self.pat().sound.as_str().to_string();
        let taken = self.factory.iter().any(|p| p.name == name);
        self.gui.naming = Some((Naming::Preset, if taken { format!("{name} 2") } else { name }));
    }

    fn confirm(&mut self, ask: Ask) {
        match ask {
            Ask::ClearSteps => self.clear_steps(),
            Ask::ClearPattern(id) => self.put_pattern(id, Arc::new(crate::presets::default_pattern())),
            Ask::Init => self.init_sound(),
            Ask::DeletePreset(name) => {
                if let Err(e) = self.delete_preset(&name) {
                    self.message = e;
                }
            }
        }
    }

    /// La pregunta que espera respuesta, para el pie.
    pub(crate) fn ask_text(&self) -> Option<String> {
        let here = pattern_name(self.pattern_index());
        let what = match self.gui.ask.as_ref()? {
            Ask::ClearSteps => format!("{} {here}", t("tf.ask_clear")),
            Ask::ClearPattern(id) => format!("{} {}", t("tf.ask_pattern"), pattern_name(*id)),
            Ask::Init => format!("{} {here}", t("tf.ask_init")),
            Ask::DeletePreset(name) => format!("{} «{name}»", t("tf.ask_preset")),
        };
        Some(format!("{what} · {}", t("tf.ask_keys")))
    }

    fn show_tab(&mut self, tab: Tab) {
        self.gui.tab = tab;
        self.show_notes();
    }

    /// Lleva el roll a donde están las notas del pattern.
    pub(crate) fn show_notes(&mut self) {
        let notes = self.pat().trigs.iter().filter(|t| t.is_note()).map(|t| t.note);
        let (low, high) = notes.fold((127, 0), |(a, b), n| (n.min(a), n.max(b)));
        let middle = if low > high { self.last.0 as i32 } else { (low as i32 + high as i32) / 2 };
        // Entra una octava y media: el medio, al medio.
        self.gui.roll_top = (middle + 8).clamp(16, 127);
    }

    // ---------- el paso con el cursor ----------

    /// Lleva el cursor a un paso, y la página con él.
    pub(crate) fn go_step(&mut self, step: usize) {
        self.step = step.min(self.length() - 1);
        self.gui.page = self.step / PAGE;
    }

    /// Cuántos pasos entran a la vista, y desde cuál.
    pub(crate) fn window(&self) -> (usize, usize) {
        (self.gui.page / 2 * 2 * PAGE, 2 * PAGE)
    }

    /// Un clic en una condición: la pone; en la puesta, la da vuelta; en la
    /// dada vuelta, la saca.
    fn press_cond(&mut self, code: u8) {
        let not = cond_not(code);
        let now = self.step_value(Param::Cond);
        self.set_step_value(Param::Cond, if now == code { not } else if now == not { 0 } else { code } as i32);
    }

    // ---------- los números del pattern ----------

    fn number(&self, n: Number) -> i32 {
        let p = self.pat();
        match n {
            Number::Length => p.length as i32,
            Number::Speed => p.speed as i32,
            Number::Swing => p.swing as i32,
            Number::Accent => p.accent as i32,
            Number::Change => p.change as i32,
        }
    }

    fn set_number(&mut self, n: Number, v: i32) {
        self.edit_pattern(|p| match n {
            Number::Length => p.length = v.clamp(1, STEPS as i32) as u8,
            Number::Speed => p.speed = v.clamp(0, SPEEDS.len() as i32 - 1) as u8,
            Number::Swing => p.swing = v.clamp(SWING.0 as i32, SWING.1 as i32) as u8,
            Number::Accent => p.accent = v.clamp(0, 127) as u8,
            Number::Change => p.change = v.clamp(0, CHANGES.len() as i32 - 1) as u8,
        });
    }

    // ---------- ratón ----------

    fn drag_to(&mut self, e: MouseEvent) {
        let Some(drag) = self.gui.drag.clone() else { return };
        // Fino con el modificador: un cuarto.
        let fine = if e.command { 0.25 } else { 1.0 };
        let moved = |x: i32, y: i32, rate: f32| ((e.x - x + y - e.y) as f32 * rate * fine).round() as i32;
        match drag {
            Drag::Values { x, y, across, up } => {
                let (dx, dy) = ((e.x - x) as f32 * fine, (y - e.y) as f32 * fine);
                match (across, up) {
                    (Some((p, v, k)), Some((q, ..))) if p == q => self.set_value(p, v + ((dx + dy) * k).round() as i32),
                    _ => {
                        for (grab, d) in [(across, dx), (up, dy)] {
                            if let Some((p, v, k)) = grab {
                                self.set_value(p, v + (d * k).round() as i32);
                            }
                        }
                    }
                }
            }
            Drag::OfStep { p, x, y, from } => self.set_of_step(p, from + moved(x, y, per_pixel(p))),
            Drag::Field { f, x, y, from } => self.set_field(f, from + moved(x, y, if f == Field::Note { 0.25 } else { 1.0 })),
            Drag::Macro(k, x, y, v) => {
                if let Some(p) = self.macros()[k] {
                    self.set_value(p, v + moved(x, y, per_pixel(p)));
                }
            }
            Drag::Paint(on, last) => {
                if let Some(Hit::Step(step)) = self.gui.hit(e.x, e.y)
                    && step != last
                {
                    self.set_trig(step, on);
                    self.gui.drag = Some(Drag::Paint(on, step));
                }
            }
            Drag::Number { n, x, y, from } => {
                let rate = match n {
                    Number::Length | Number::Swing => 0.25,
                    Number::Accent => 1.0,
                    Number::Speed | Number::Change => 1.0 / NOTCH as f32,
                };
                self.set_number(n, from + moved(x, y, rate));
            }
            Drag::Piano => {
                if let Some(Hit::Piano(note)) = self.gui.hit(e.x, e.y)
                    && !self.held.contains(&(Holder::Mouse, note))
                {
                    self.lift(Holder::Mouse);
                    self.press(Holder::Mouse, note);
                }
            }
            Drag::Roll(d) => self.roll_drag(d, e),
            Drag::Velocity => self.roll_velocity(e.x, e.y),
        }
    }

    /// Un valor del paso con el cursor: de los suyos, o un p-lock.
    fn set_of_step(&mut self, p: Param, v: i32) {
        if p.is_sound() { self.set_lock(self.step, p, p.clamp(v)) } else { self.set_step_value(p, v) }
    }

    fn of_step(&self, p: Param) -> i32 {
        resolve(&self.pat().values, &self.trig(self.step).locks, p) as i32
    }

    pub(crate) fn gui_mouse(&mut self, e: MouseEvent) {
        self.poll();
        let hit = self.gui.hit(e.x, e.y);
        match e.kind {
            MouseKind::Move => self.drag_to(e),
            MouseKind::Up => {
                self.gui.drag = None;
                self.lift(Holder::Mouse);
                // Lo que se escuchó con ⌥ dura lo que el clic.
                self.lift(Holder::Step);
            }
            MouseKind::Down => {
                // Un clic afuera de una lista la cierra.
                if let Some(m) = self.gui.menu {
                    match hit {
                        Some(Hit::MenuItem(i)) => self.menu_pick(m.kind, i),
                        Some(Hit::Sheet) => {}
                        _ => self.gui.menu = None,
                    }
                    return;
                }
                self.gui.ask = None;
                if self.gui.naming.is_some() && hit != Some(Hit::Save) {
                    self.gui.naming = None;
                }
                let Some(hit) = hit else { return };
                let twice = self.gui.click.is_some_and(|(h, at)| h == hit && at.elapsed() < DOUBLE);
                self.gui.click = (!twice).then_some((hit, Instant::now()));
                self.press_hit(hit, e, twice);
            }
            MouseKind::Wheel(lines) => {
                let d = if tele_gfx::turn(lines) > 0.0 { 1 } else { -1 };
                self.wheel(hit, d, if lines > 0.0 { 1 } else { -1 });
            }
            MouseKind::HWheel(lines) => self.turn_page(if lines > 0.0 { 1 } else { -1 }),
        }
    }

    pub(crate) fn press_hit(&mut self, hit: Hit, e: MouseEvent, twice: bool) {
        match hit {
            Hit::Pattern(n) => self.select_pattern(self.pattern_index() / BANK * BANK + n),
            Hit::PatternStep(by) => self.step_pattern(by),
            Hit::Patterns => self.toggle_patterns(),
            Hit::KeysMode => self.set_keys_mode(!self.gui.keys_mode),
            Hit::Mute => self.set_mute(!self.mute),
            // Dos clics: sacan el lock del paso tomado o, sin él, abren la
            // lista que lo asigna a una perilla de la miniatura.
            Hit::Param(p) if twice && self.hold && p.lockable() => self.clear_lock(p),
            Hit::Param(p) if twice => {
                self.gui.drag = None;
                self.open_menu(MenuKind::Macro(p), Rect { x: e.x, y: e.y - 8, w: 0, h: 0 });
            }
            Hit::Param(p) => {
                self.gui.param = Some(p);
                let grab = Some((p, self.value(p) as i32, per_pixel(p)));
                self.gui.drag = Some(Drag::Values { x: e.x, y: e.y, across: grab, up: grab });
            }
            Hit::Point(across, up) => {
                if twice {
                    for p in [across, up].into_iter().flatten() {
                        self.reset_value(p);
                    }
                    return;
                }
                let take = |p: Param| (p, self.value(p) as i32, if p.max() as i32 > DETENTS { 1.5 } else { 1.0 / NOTCH as f32 });
                let (across, up) = (across.map(take), up.map(take));
                self.gui.param = across.or(up).map(|p| p.0);
                self.gui.drag = Some(Drag::Values { x: e.x, y: e.y, across, up });
            }
            Hit::Set(p, v) => {
                self.gui.param = Some(p);
                self.set_value(p, v as i32);
            }
            Hit::Flip(p) => self.set_value(p, (self.value(p) as i32 + 1) % (p.max() as i32 + 1)),
            Hit::Open(kind, at) => self.open_menu(kind, at),
            Hit::MenuItem(_) | Hit::Sheet => {}
            Hit::Init => self.gui.ask = Some(Ask::Init),
            Hit::Save => match self.gui.naming.take() {
                Some((Naming::Preset, name)) => self.finish_naming(Naming::Preset, name),
                _ => self.start_save(),
            },
            Hit::Tab(tab) => self.show_tab(tab),
            Hit::Rotate(right) => self.rotate(right),
            Hit::Number(n) => self.gui.drag = Some(Drag::Number { n, x: e.x, y: e.y, from: self.number(n) }),
            Hit::Follow => self.gui.follow = !self.gui.follow,
            Hit::Double => self.double(),
            Hit::Clear => self.gui.ask = Some(Ask::ClearSteps),
            Hit::Page(n) => (self.gui.page, self.gui.follow) = (n, false),
            Hit::Step(step) => {
                self.step = step;
                if e.alt {
                    self.audition(step);
                } else if e.shift {
                    self.toggle_lock_trig(step);
                } else if !e.command {
                    let on = !self.trig(step).is_note();
                    self.set_trig(step, on);
                    self.gui.drag = Some(Drag::Paint(on, step));
                }
            }
            Hit::Field(f) => self.gui.drag = Some(Drag::Field { f, x: e.x, y: e.y, from: self.field(f) }),
            Hit::StepParam(p) | Hit::Lock(p) if twice => self.clear_lock(p),
            Hit::StepParam(p) | Hit::Lock(p) => {
                self.gui.param = Some(p).filter(|p| p.is_sound());
                self.gui.drag = Some(Drag::OfStep { p, x: e.x, y: e.y, from: self.of_step(p) });
            }
            Hit::StepAccent => self.toggle_accent(),
            Hit::StepSlide => self.toggle_slide(),
            Hit::Cond(code) => self.press_cond(code),
            Hit::Hold => self.toggle_hold(),
            Hit::Piano(note) => {
                self.press(Holder::Mouse, note);
                self.gui.drag = Some(Drag::Piano);
            }
            Hit::Rec => self.set_rec(!self.rec),
            Hit::Quantize => self.quantize = !self.quantize,
            Hit::Octave(by) => self.shift_octave(by),
            Hit::Roll => self.roll_press(e, twice),
            Hit::Velocity => {
                self.gui.drag = Some(Drag::Velocity);
                self.roll_velocity(e.x, e.y);
            }
            Hit::PatternCell(id) => {
                self.gui.cursor = id;
                if !e.command {
                    self.select_pattern(id);
                }
            }
            Hit::Rename => self.start_rename(),
            Hit::Fill => self.set_fill(!self.fill),
            Hit::Tile(h) => self.tile_hit(h, e, twice),
        }
    }

    fn start_rename(&mut self) {
        let id = self.gui.cursor;
        self.gui.naming = Some((Naming::Pattern(id), self.patterns[id].name.as_str().into()));
    }

    /// La rueda: `d` es para valores (sigue al gesto) y `by`, para desplazar.
    fn wheel(&mut self, hit: Option<Hit>, d: i32, by: i32) {
        if let Some(m) = &mut self.gui.menu {
            m.scroll = (m.scroll as i32 - by).max(0) as usize;
            return;
        }
        match hit {
            Some(Hit::Param(p) | Hit::Point(Some(p), _) | Hit::Point(None, Some(p)) | Hit::Set(p, _) | Hit::Flip(p)) => {
                self.gui.param = Some(p);
                self.nudge(p, d);
            }
            Some(Hit::Tile(crate::tile::TileHit::Knob(k))) => self.nudge_macro(k, d),
            Some(Hit::Open(MenuKind::Channel, _)) => self.set_channel(self.channel as i32 + d),
            Some(Hit::Number(n)) => self.set_number(n, self.number(n) + d),
            Some(Hit::Field(f)) => self.set_field(f, self.field(f) + d),
            Some(Hit::StepParam(p) | Hit::Lock(p)) => self.set_of_step(p, self.of_step(p) + d),
            Some(Hit::Roll) => self.gui.roll_top = (self.gui.roll_top + by * 2).clamp(11, 127),
            Some(Hit::Piano(_) | Hit::Octave(_)) => self.shift_octave(d),
            _ => {}
        }
    }

    pub(crate) fn nudge_macro(&mut self, k: usize, by: i32) {
        self.touch_macro(k);
        if let Some(p) = self.macros()[k] {
            self.nudge(p, by);
        }
    }

    /// El trackpad mueve una perilla lo mismo que arrastrarla.
    pub(crate) fn gui_scroll(&mut self, x: i32, y: i32, px: f32) -> bool {
        if self.gui.menu.is_some() {
            return false;
        }
        match self.gui.hit(x, y) {
            Some(Hit::Param(p)) => {
                let whole = self.take_scroll(px, per_pixel(p));
                self.gui.param = Some(p);
                self.nudge(p, whole);
            }
            Some(Hit::StepParam(p) | Hit::Lock(p)) => {
                let whole = self.take_scroll(px, per_pixel(p));
                if whole != 0 {
                    self.set_of_step(p, self.of_step(p) + whole);
                }
            }
            Some(Hit::Tile(crate::tile::TileHit::Knob(k))) => {
                if let Some(p) = self.macros()[k] {
                    let whole = self.take_scroll(px, per_pixel(p));
                    self.nudge_macro(k, whole);
                }
            }
            _ => return false,
        }
        true
    }

    /// Los valores enteros que ya juntó un desplazamiento.
    fn take_scroll(&mut self, px: f32, rate: f32) -> i32 {
        let sum = self.gui.rest + px * rate;
        let whole = sum.trunc();
        self.gui.rest = sum - whole;
        whole as i32
    }

    // ---------- teclado ----------

    pub(crate) fn shift_octave(&mut self, by: i32) {
        self.octave = (self.octave as i32 + by).clamp(0, 8) as u8;
    }

    pub(crate) fn toggle_hold(&mut self) {
        self.hold = !self.hold;
        self.step = self.step.min(self.length() - 1);
    }

    pub(crate) fn turn_page(&mut self, by: i32) {
        let pages = self.length().div_ceil(PAGE) as i32;
        (self.gui.page, self.gui.follow) = ((self.gui.page as i32 + by).clamp(0, pages - 1) as usize, false);
    }

    pub(crate) fn set_keys_mode(&mut self, on: bool) {
        if self.gui.keys_mode != on {
            self.gui.keys_mode = on;
            self.lift_all();
            self.message = t(if on { "tf.keys_on" } else { "tf.keys_off" }).into();
        }
    }

    /// Bloq Mayús. En macOS la ventana avisa cuando cambia su luz (apretada
    /// al prenderse, soltada al apagarse); en el resto, cada toque.
    fn caps_lock(&mut self, kind: KeyEventKind) {
        match kind {
            KeyEventKind::Press if cfg!(target_os = "macos") => self.set_keys_mode(true),
            KeyEventKind::Release if cfg!(target_os = "macos") => self.set_keys_mode(false),
            KeyEventKind::Press => self.set_keys_mode(!self.gui.keys_mode),
            _ => {}
        }
    }

    /// Una tecla que toca una nota.
    pub(crate) fn play_key(&mut self, key: &KeyEvent) -> bool {
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT) {
            return false;
        }
        let KeyCode::Char(c) = key.code else { return false };
        let c = c.to_ascii_lowercase();
        let Some(offset) = key_note(c, self.gui.keys_mode) else { return false };
        if key.kind != KeyEventKind::Repeat {
            let note = (self.octave as i32 + 1) * 12 + offset as i32;
            if note <= 127 {
                self.press(Holder::Key(c), note as u8);
            }
        }
        true
    }

    pub(crate) fn gui_key_release(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::CapsLock => {
                self.caps_lock(key.kind);
                true
            }
            KeyCode::Char(c) => self.lift(Holder::Key(c.to_ascii_lowercase())),
            _ => false,
        }
    }

    fn finish_naming(&mut self, what: Naming, name: String) {
        match what {
            Naming::Preset => {
                if let Err(e) = self.save_preset(&name) {
                    self.message = e;
                    self.gui.naming = Some((Naming::Preset, name));
                }
            }
            Naming::Pattern(id) => self.edit_pattern_of(id, |p| p.name = Name::new(name.trim())),
        }
    }

    fn naming_key(&mut self, code: KeyCode) {
        let Some((what, mut name)) = self.gui.naming.take() else { return };
        match code {
            KeyCode::Enter => return self.finish_naming(what, name),
            KeyCode::Esc => return,
            KeyCode::Backspace | KeyCode::Delete => {
                name.pop();
            }
            KeyCode::Char(c) if !c.is_control() && name.len() + c.len_utf8() <= 16 => name.push(c),
            _ => {}
        }
        self.gui.naming = Some((what, name));
    }

    fn menu_key(&mut self, mut m: Menu, code: KeyCode) {
        let n = self.menu_items(m.kind).len();
        let rows = crate::draw::menu_rows(n);
        match code {
            KeyCode::Up => m.cursor = m.cursor.saturating_sub(1),
            KeyCode::Down => m.cursor = (m.cursor + 1).min(n - 1),
            KeyCode::Left => m.cursor = m.cursor.saturating_sub(rows),
            KeyCode::Right => m.cursor = (m.cursor + rows).min(n - 1),
            KeyCode::Enter => return self.menu_pick(m.kind, m.cursor),
            KeyCode::Backspace | KeyCode::Delete if m.kind == MenuKind::Presets => {
                match m.cursor.checked_sub(1 + self.factory.len()).and_then(|i| self.own.get(i)) {
                    Some(p) => {
                        self.gui.ask = Some(Ask::DeletePreset(p.name.clone()));
                        self.gui.menu = None;
                    }
                    None => self.message = t("tf.preset_factory").into(),
                }
                return;
            }
            _ => {
                self.gui.menu = None;
                return;
            }
        }
        self.gui.menu = Some(m);
    }

    pub(crate) fn gui_key(&mut self, mut key: KeyEvent) -> bool {
        self.poll();
        if self.gui.naming.is_some() {
            self.naming_key(key.code);
            return true;
        }
        if let Some(ask) = self.gui.ask.take() {
            if key.code == KeyCode::Enter {
                self.confirm(ask);
            }
            return true;
        }
        // Una mayúscula sin shift es Bloq Mayús: los atajos son los de siempre.
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        if let KeyCode::Char(c) = key.code
            && c.is_uppercase()
            && !shift
        {
            key.code = KeyCode::Char(c.to_ascii_lowercase());
        }
        if let Some(m) = self.gui.menu {
            self.menu_key(m, key.code);
            return true;
        }
        if tele_ui::command(key.modifiers) {
            return match key.code {
                KeyCode::Char('c' | 'C') => self.copy(),
                KeyCode::Char('v' | 'V') => self.paste(),
                _ => false,
            };
        }
        if key.code == KeyCode::CapsLock {
            self.caps_lock(key.kind);
            return true;
        }
        if self.play_key(&key) {
            return true;
        }
        if self.gui.view == View::Patterns {
            return self.patterns_key(key.code);
        }
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Tab => self.toggle_patterns(),
            KeyCode::Left | KeyCode::Right => {
                let by = if key.code == KeyCode::Right { 1 } else { -1 };
                if alt && shift {
                    self.rotate(by > 0);
                } else {
                    let len = self.length() as i32;
                    self.go_step((self.step as i32 + by).rem_euclid(len) as usize);
                }
            }
            KeyCode::Up | KeyCode::Down => {
                let by = if key.code == KeyCode::Up { 1 } else { -1 };
                if let Some(p) = self.gui.param {
                    self.nudge(p, if shift { by * 8 } else { by });
                } else {
                    // Sin perilla elegida, la nota del paso.
                    self.set_field(Field::Note, self.field(Field::Note) + if shift { by * 12 } else { by });
                }
            }
            KeyCode::Enter if shift => self.set_trig(self.step, !self.trig(self.step).is_note()),
            KeyCode::Enter => self.restart(),
            KeyCode::Backspace | KeyCode::Delete => match self.gui.param.filter(|&p| self.trig(self.step).locks[p as usize] != NO_LOCK) {
                Some(p) => self.clear_lock(p),
                None => self.set_trig(self.step, false),
            },
            KeyCode::Esc => {
                // De a una cosa: el paso, la perilla.
                if self.hold {
                    self.hold = false;
                } else if self.gui.param.take().is_none() {
                    return false;
                }
            }
            KeyCode::Char('{') => self.step_pattern(-1),
            KeyCode::Char('}') => self.step_pattern(1),
            KeyCode::Char('[') => self.turn_page(-1),
            KeyCode::Char(']') => self.turn_page(1),
            KeyCode::Char('v') => self.show_tab(if self.gui.tab == Tab::Step { Tab::Roll } else { Tab::Step }),
            KeyCode::Char('a') => self.toggle_accent(),
            KeyCode::Char('s') => self.toggle_slide(),
            KeyCode::Char('k') => self.toggle_hold(),
            KeyCode::Char('j') => self.toggle_lock_trig(self.step),
            KeyCode::Char('m') => self.set_mute(!self.mute),
            KeyCode::Char('l') => {
                let at = self.gui.hits.iter().find(|h| matches!(h.1, Hit::Open(MenuKind::Presets, _))).map_or(Rect::default(), |h| h.0);
                self.open_menu(MenuKind::Presets, at);
            }
            KeyCode::Char('f') => self.gui.follow = !self.gui.follow,
            KeyCode::Char('e') => self.set_fill(!self.fill),
            KeyCode::Char('g') => self.set_rec(!self.rec),
            KeyCode::Char(',') => self.shift_octave(-1),
            KeyCode::Char('.') => self.shift_octave(1),
            _ => return false,
        }
        true
    }

    fn patterns_key(&mut self, code: KeyCode) -> bool {
        let at = self.gui.cursor as i32;
        let go = |by: i32| (at + by).clamp(0, PATTERNS as i32 - 1) as usize;
        // El aviso de lo pegado se va al seguir: no tapa lo que se hace ahí.
        if !matches!(code, KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down) {
            self.gui.notice = None;
        }
        match code {
            KeyCode::Left => self.gui.cursor = go(-1),
            KeyCode::Right => self.gui.cursor = go(1),
            KeyCode::Up if at >= BANK as i32 => self.gui.cursor = go(-(BANK as i32)),
            KeyCode::Down if at + (BANK as i32) < PATTERNS as i32 => self.gui.cursor = go(BANK as i32),
            KeyCode::Up | KeyCode::Down => {}
            KeyCode::Enter => self.select_pattern(self.gui.cursor),
            KeyCode::Backspace | KeyCode::Delete => self.gui.ask = Some(Ask::ClearPattern(self.gui.cursor)),
            KeyCode::Char('n') => self.start_rename(),
            KeyCode::Char('{') => self.step_pattern(-1),
            KeyCode::Char('}') => self.step_pattern(1),
            KeyCode::Tab | KeyCode::Esc => self.toggle_patterns(),
            _ => return false,
        }
        true
    }

    fn copy(&mut self) -> bool {
        if self.gui.view == View::Patterns {
            crate::ui::COPIED.set(Some(Arc::clone(&self.patterns[self.gui.cursor])));
            self.message = t("tt.copied").replace("{p}", &pattern_name(self.gui.cursor).to_uppercase());
            self.gui.notice = Some((self.gui.cursor, false, Instant::now()));
        } else {
            self.copy_step();
        }
        true
    }

    fn paste(&mut self) -> bool {
        if self.gui.view != View::Patterns {
            return self.paste_step();
        }
        let Some(p) = crate::ui::COPIED.with_borrow(Clone::clone) else {
            self.message = t("tt.paste_none").into();
            return true;
        };
        self.put_pattern(self.gui.cursor, p);
        self.message = t("tt.pasted").replace("{p}", &pattern_name(self.gui.cursor).to_uppercase());
        self.gui.notice = Some((self.gui.cursor, true, Instant::now()));
        true
    }
}

/// La contraria de una condición que se puede dar vuelta.
pub(crate) fn cond_not(code: u8) -> u8 {
    if code == COND_LAST { COND_NOT_LAST } else { code + 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tele_gfx::Canvas;
    use tele_ui::{HostView, MachineUi, PadLight};

    const HOST: HostView = HostView { playing: false, tempo: 120.0, beat: 0.0 };
    const BODY: Rect = Rect { x: 1, y: 21, w: crate::TILE_SIZE.0 - 2, h: crate::TILE_SIZE.1 - 22 };

    /// La mitad de audio se devuelve para que siga viva la cola.
    fn ui() -> (Box<dyn tele_core::Machine>, TeletaurUi) {
        let (rt, mut ui) = crate::new();
        ui.demo();
        (rt, ui)
    }

    fn draw(ui: &mut TeletaurUi) {
        ui.draw_window(&mut Canvas::new(1456, 900), 26, &HOST);
    }

    fn mouse(ui: &mut TeletaurUi, kind: MouseKind, x: i32, y: i32, alt: bool) {
        ui.gui_mouse(MouseEvent { x, y, kind, command: false, shift: false, alt });
    }

    /// Apretar, mover y soltar, lejos de un doble clic.
    fn drag(ui: &mut TeletaurUi, from: (i32, i32), to: (i32, i32), alt: bool) {
        ui.gui.click = None;
        mouse(ui, MouseKind::Down, from.0, from.1, alt);
        mouse(ui, MouseKind::Move, to.0, to.1, alt);
        mouse(ui, MouseKind::Up, to.0, to.1, alt);
    }

    fn key(ui: &mut TeletaurUi, code: KeyCode) -> bool {
        ui.gui_key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn find(ui: &TeletaurUi, hit: Hit) -> Rect {
        ui.gui.hits.iter().rev().find(|h| h.1 == hit).unwrap_or_else(|| panic!("no está {hit:?}")).0
    }

    /// Dónde está una nota en el roll: el principio de su paso.
    fn cell(ui: &TeletaurUi, step: i32, note: u8) -> (i32, i32) {
        let (r, k) = (find(ui, Hit::Roll), find(ui, Hit::Piano(note)));
        (r.x + r.w * step / 32 + 8, k.y + 6)
    }

    fn every_zone(w: usize, h: usize, screen: usize) {
        let (_rt, mut base) = ui();
        match screen {
            0 => {}
            1 => base.show_tab(Tab::Roll),
            2 => base.toggle_patterns(),
            3 => base.open_menu(MenuKind::Scale, Rect::default()),
            4 => base.toggle_hold(),
            _ => {
                base.sources = vec![("telefemme".into(), false), ("in 1".into(), true)];
                base.open_menu(MenuKind::Input, Rect { x: w as i32 - 20, y: h as i32 - 30, w: 10, h: 10 });
            }
        }
        // No en la carpeta personal de quien corre los tests.
        base.presets_at("/nada/teletaur.presets".into());
        let mut c = Canvas::new(w, h);
        base.draw_window(&mut c, 26, &HOST);
        let zones = base.gui.hits.clone();
        assert!(zones.len() > 10);
        for (r, hit) in zones {
            assert!(r.x >= 0 && r.x + r.w <= w as i32 && r.y >= 0 && r.y + r.h <= h as i32, "{hit:?} quedó afuera en {w}x{h}: {r:?}");
            let (x, y) = (r.x + r.w / 2, r.y + r.h / 2);
            mouse(&mut base, MouseKind::Down, x, y, false);
            mouse(&mut base, MouseKind::Move, x + 37, y - 23, false);
            mouse(&mut base, MouseKind::Move, x - 400, y + 300, false);
            mouse(&mut base, MouseKind::Up, x, y, false);
            mouse(&mut base, MouseKind::Wheel(1.0), x, y, false);
            assert!(base.held.is_empty(), "{hit:?} dejó una nota sonando");
        }
        base.draw_window(&mut c, 26, &HOST);
    }

    #[test]
    fn every_zone_of_every_screen_takes_a_click_a_drag_and_the_wheel() {
        std::thread::scope(|s| {
            for (w, h) in [(1200, 800), (1456, 900), (2200, 1200)] {
                for screen in 0..6 {
                    s.spawn(move || every_zone(w, h, screen));
                }
            }
        });
    }

    #[test]
    fn every_sound_parameter_is_in_the_window() {
        let (_rt, mut ui) = ui();
        draw(&mut ui);
        for p in ALL_PARAMS.into_iter().filter(|p| p.is_sound()) {
            assert!(ui.gui.hits.iter().any(|h| matches!(h.1, Hit::Param(q) | Hit::Set(q, _) | Hit::Flip(q) if q == p)), "falta {p:?}");
        }
        for p in [Param::Prob, Param::Rtrg, Param::Rlen, Param::Vfad] {
            find(&ui, Hit::StepParam(p));
        }
    }

    #[test]
    fn a_held_step_takes_the_knobs_and_the_pattern_keeps_its_sound() {
        let (_rt, mut ui) = ui();
        let was = ui.pat().values[Param::Reso as usize];
        key(&mut ui, KeyCode::Char('k'));
        draw(&mut ui);
        let r = find(&ui, Hit::Param(Param::Reso));
        drag(&mut ui, (r.cx(), r.y + 20), (r.cx() - 10, r.y + 20), false);
        assert_eq!((ui.trig(0).locks[Param::Reso as usize], ui.pat().values[Param::Reso as usize]), (was - 10, was));
        // Retroceso saca el lock de la perilla tocada, y esc suelta el paso.
        key(&mut ui, KeyCode::Backspace);
        assert!(ui.trig(0).locks[Param::Reso as usize] == NO_LOCK && ui.trig(0).is_note());
        key(&mut ui, KeyCode::Esc);
        assert!(!ui.hold);
        // Lo que es de cómo se toca a mano no se fija en un paso.
        ui.hold = true;
        ui.set_value(Param::Prio, 0);
        assert_eq!((ui.trig(0).has_locks(), ui.pat().values[Param::Prio as usize]), (false, 0));
    }

    #[test]
    fn accent_and_slide_are_of_the_note_and_an_empty_step_says_so() {
        let (_rt, mut ui) = ui();
        key(&mut ui, KeyCode::Char('a'));
        key(&mut ui, KeyCode::Char('s'));
        assert!(ui.trig(0).accent && ui.trig(0).slide);
        ui.go_step(1);
        key(&mut ui, KeyCode::Char('s'));
        assert!(*ui.trig(1) == Trig::default() && !ui.message.is_empty());
        // Un valor del paso como el de fábrica no queda guardado.
        ui.go_step(0);
        ui.set_step_value(Param::Prob, 40);
        assert_eq!(ui.step_value(Param::Prob), 40);
        ui.set_step_value(Param::Prob, 100);
        assert!(!ui.trig(0).has_locks());
    }

    #[test]
    fn the_roll_draws_moves_and_copies_notes_and_a_double_click_deletes() {
        let (_rt, mut ui) = ui();
        ui.clear_steps();
        ui.show_tab(Tab::Roll);
        draw(&mut ui);
        let (x, y) = cell(&ui, 5, 40);
        let wide = find(&ui, Hit::Roll).w / 32;
        drag(&mut ui, (x, y), (x + 2 * wide, y), false);
        assert_eq!((ui.trig(5).note, len_steps(ui.trig(5).len)), (40, Some(3.0)));
        // Moverla lleva todo lo suyo; con alt deja la que estaba.
        ui.set_lock(5, Param::Freq, 90);
        let to = cell(&ui, 7, 42);
        drag(&mut ui, (x, y), to, false);
        assert!(!ui.trig(5).is_note() && ui.trig(7).note == 42 && ui.trig(7).locks[Param::Freq as usize] == 90);
        drag(&mut ui, to, (x, y), true);
        assert!(ui.trig(5).note == 40 && ui.trig(7).note == 42);
        // Un clic en otra altura del mismo paso la cambia: suena de a una.
        let at = cell(&ui, 7, 43);
        drag(&mut ui, at, at, false);
        assert_eq!(ui.trig(7).note, 43);
        let (x, y) = cell(&ui, 7, 43);
        ui.gui.click = None;
        for _ in 0..2 {
            mouse(&mut ui, MouseKind::Down, x, y, false);
            mouse(&mut ui, MouseKind::Up, x, y, false);
        }
        assert!(!ui.trig(7).is_note() && ui.trig(5).is_note());
    }

    #[test]
    fn stretching_a_note_until_the_next_one_makes_a_slide_and_shortening_it_undoes_it() {
        let (_rt, mut ui) = ui();
        ui.clear_steps();
        ui.set_note(2, 40, false, false);
        ui.set_note(6, 43, false, false);
        ui.show_tab(Tab::Roll);
        draw(&mut ui);
        let (r, y) = (find(&ui, Hit::Roll), cell(&ui, 2, 40).1);
        let at = |s: f32| r.x + (r.w as f32 * s / 32.0) as i32;
        drag(&mut ui, (at(2.75) - 2, y), (at(6.0), y), false);
        assert!(ui.trig(2).slide && ui.pat().note_steps(2) == 4.0);
        drag(&mut ui, (at(6.0) - 2, y), (at(4.0), y), false);
        assert!(!ui.trig(2).slide && ui.pat().note_steps(2) == 2.0, "{}", ui.pat().note_steps(2));
    }

    #[test]
    fn saving_a_preset_keeps_it_for_other_projects_and_factory_ones_stay() {
        let dir = std::env::temp_dir().join(format!("teletaur-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("teletaur.presets");
        let (_rt, mut ui) = ui();
        ui.presets_at(file.clone());
        ui.set_param(Param::Freq, 33);
        draw(&mut ui);
        let r = find(&ui, Hit::Save);
        mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 4, false);
        // Sobre uno de fábrica propone otro nombre.
        for c in "b!".chars() {
            key(&mut ui, KeyCode::Char(c));
        }
        key(&mut ui, KeyCode::Enter);
        let name = ui.pat().sound.as_str().to_string();
        assert!(name.ends_with("2b!") && !ui.preset_touched(), "{name}");
        let (_rt2, mut other) = super::tests::ui();
        other.presets_at(file.clone());
        let at = other.preset_names().iter().position(|p| *p == (true, name.clone())).expect("el guardado");
        other.load_preset(at);
        assert_eq!(other.pat().values[Param::Freq as usize], 33);
        // Borrarlo pregunta antes.
        key(&mut other, KeyCode::Char('l'));
        other.gui.menu.as_mut().unwrap().cursor = at + 1;
        key(&mut other, KeyCode::Backspace);
        assert!(other.gui.ask.is_some() && other.own.len() == 1);
        key(&mut other, KeyCode::Enter);
        assert!(other.own.is_empty());
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn a_pattern_copied_in_a_teletaur_is_pasted_in_another_with_its_sound() {
        let ((_a, mut one), (_b, mut other)) = (ui(), ui());
        one.set_param(Param::Freq, 41);
        one.assign_macro(2, Some(Param::Freq));
        (one.gui.view, other.gui.view) = (View::Patterns, View::Patterns);
        assert!(one.copy());
        other.gui.cursor = 20;
        assert!(other.paste());
        draw(&mut other);
        assert_eq!(other.patterns[20], one.patterns[0]);
        one.set_param(Param::Freq, 42);
        assert_eq!(other.patterns[20].values[Param::Freq as usize], 41);
    }

    #[test]
    fn the_keys_of_the_thumbnail_are_steps_notes_presets_or_patterns() {
        use crate::tile::{Mode, TileHit};
        let (_rt, mut ui) = ui();
        ui.presets_at("/nada/teletaur.presets".into());
        const TILE: (i32, i32) = crate::TILE_SIZE;
        let mut c = Canvas::new(TILE.0 as usize, TILE.1 as usize);
        let tap = |ui: &mut TeletaurUi, c: char| {
            ui.gui_tile_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            ui.gui_tile_key(KeyEvent::new_with_kind(KeyCode::Char(c), KeyModifiers::NONE, KeyEventKind::Release));
        };
        tap(&mut ui, 's');
        assert!(ui.trig(1).is_note());
        ui.gui.tile.mode = Mode::Keys;
        ui.gui_tile_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::NONE));
        assert_eq!(ui.held, [(Holder::Key('z'), 36)]);
        tap(&mut ui, 'z');
        assert!(ui.held.is_empty());
        ui.gui.tile.mode = Mode::Ptn;
        tap(&mut ui, 'd');
        assert_eq!(ui.pattern_index(), 2);
        ui.select_pattern(0);
        // Todo lo que se ve, en todos los modos y con cualquier parámetro en
        // las perillas, está adentro y se toca.
        for page in 0..PARAMS.div_ceil(MACROS) {
            ui.edit_pattern(|pat| pat.macros = std::array::from_fn(|k| ALL_PARAMS.get(page * MACROS + k).copied().filter(|p| p.is_sound())));
            for mode in [Mode::Grid, Mode::Keys, Mode::Preset, Mode::Ptn, Mode::Bank] {
                ui.gui.tile.mode = mode;
                ui.draw_tile_body(&mut c, BODY, &HOST);
                for (r, hit) in ui.gui.hits.clone() {
                    assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= TILE.0 && r.y + r.h <= TILE.1, "{hit:?} {r:?}");
                    for kind in [MouseKind::Down, MouseKind::Move, MouseKind::Up, MouseKind::Wheel(1.0)] {
                        ui.gui_tile_mouse(BODY, MouseEvent { x: r.x + r.w / 2, y: r.y + r.h / 2, kind, command: false, shift: false, alt: false });
                    }
                }
                assert!(ui.held.is_empty());
            }
        }
        // El corte está siempre, aunque no esté en ninguna de las ocho.
        ui.gui.tile.mode = Mode::Grid;
        ui.draw_tile_body(&mut c, BODY, &HOST);
        assert!(find(&ui, Hit::Param(Param::Freq)).w > 50 && find(&ui, Hit::Tile(TileHit::Knob(7))).w > 0);
    }

    #[test]
    fn the_knobs_of_the_thumbnail_are_of_each_pattern_and_follow_the_surface() {
        let (_rt, mut ui) = ui();
        // Dos clics en una perilla de la ventana abren la lista; la segunda es la b.
        draw(&mut ui);
        let r = find(&ui, Hit::Param(Param::Freq));
        for _ in 0..2 {
            mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 30, false);
            mouse(&mut ui, MouseKind::Up, r.cx(), r.y + 30, false);
        }
        draw(&mut ui);
        let r = find(&ui, Hit::MenuItem(1));
        mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 9, false);
        assert_eq!((ui.macros()[1], ui.macro_of(Param::Freq), ui.macro_of(Param::Fenv)), (Some(Param::Freq), Some(1), None));
        ui.set_surface_knob(1, 127);
        assert_eq!((ui.pat().values[Param::Freq as usize], ui.surface_knob(1)), (127, Some(127)));
        ui.midi_cc(0, 71, 0);
        assert_eq!(ui.surface_knob(1), Some(0));
        // Un parámetro va en una sola.
        let snap = ui.undo_snapshot().unwrap();
        ui.assign_macro(4, Some(Param::Freq));
        assert_eq!((ui.macros()[1], ui.macro_of(Param::Freq)), (None, Some(4)));
        assert!(ui.undo_changed(&*snap));
        ui.undo_restore(snap);
        assert_eq!(ui.macro_of(Param::Freq), Some(1));
        ui.gui.drag = Some(Drag::Macro(1, 0, 0, 50));
        ui.select_pattern(1);
        assert!(ui.gui.drag.is_none() && *ui.macros() == DEFAULT_MACROS);
    }

    #[test]
    fn with_the_window_open_the_pads_show_and_edit_the_steps() {
        let (_rt, mut ui) = ui();
        let light = |ui: &TeletaurUi, i: usize| ui.surface_steps(8, 5)[i].light;
        assert_eq!([0, 1].map(|i| light(&ui, i)), [PadLight::On, PadLight::Off]);
        ui.surface_steps_pad(1, 0, 8, 5);
        ui.surface_steps_pad(0, 0, 8, 5);
        assert_eq!([0, 1].map(|i| light(&ui, i)), [PadLight::Off, PadLight::On]);
        // La última fila elige el tramo.
        ui.set_number(Number::Length, 64);
        ui.surface_steps_pad(1, 4, 8, 5);
        ui.surface_steps_pad(0, 0, 8, 5);
        assert!(ui.trig(32).is_note() && ui.gui.page == 2);
        // Y los patterns, desde la fila del que suena.
        ui.select_pattern(7 * BANK + 9);
        ui.surface_locate(8, 5);
        assert_eq!((ui.surface_window(8), ui.surface_pads(8, 5)[1].light), ((7, 8), PadLight::On));
    }

    #[test]
    fn the_input_is_asked_to_the_host_and_shows_what_is_connected() {
        let (_rt, mut ui) = ui();
        ui.audio_sources(vec![("telefemme".into(), false), ("in 1".into(), true)]);
        draw(&mut ui);
        let r = find(&ui, Hit::Open(MenuKind::Input, ui.gui.hits.iter().find(|h| matches!(h.1, Hit::Open(MenuKind::Input, _))).unwrap().0));
        mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 9, false);
        assert_eq!(ui.gui.menu.unwrap().cursor, 2);
        key(&mut ui, KeyCode::Up);
        key(&mut ui, KeyCode::Enter);
        assert_eq!((ui.audio_request().as_deref(), ui.audio_request()), (Some("telefemme"), None));
        ui.open_menu(MenuKind::Input, r);
        ui.menu_pick(MenuKind::Input, 0);
        assert_eq!(ui.audio_request().as_deref(), Some(""), "«nada» desconecta");
    }

    #[test]
    fn the_project_keeps_the_patterns_and_how_the_machine_is_connected() {
        let (_rt, mut ui) = ui();
        ui.select_pattern(3);
        ui.set_note(4, 50, true, true);
        ui.set_channel(5);
        ui.set_input(65, 66);
        ui.set_mute(true);
        let table = ui.save(std::path::Path::new("."));
        let (_rt2, mut other) = crate::new();
        other.load(&table, std::path::Path::new(".")).unwrap();
        assert!(other.patterns == ui.patterns && other.pattern_index() == 3);
        assert_eq!((other.channel, other.input, other.mute, other.last.0), (5, (65, 66), true, 50));
        assert_eq!(other.save(std::path::Path::new(".")), table);
    }
}
