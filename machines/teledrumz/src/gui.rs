//! La ventana de teledrumz: el estado de la pantalla y lo que hacen el ratón
//! y el teclado. El dibujo está en `draw` (los pads y el sonido), en `seq`
//! (la secuencia y los patterns) y en `browser` (los samples).

use crate::browser::{BHit, Browser};
use crate::model::*;
use crate::models::Model;
use crate::tile::TileHit;
use crate::ui::{Clip, Holder, PadMode, TeledrumzUi};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tele_gfx::widgets::Rect;
use tele_gfx::{MouseEvent, MouseKind};
use tele_ui::i18n::t;

/// Un parámetro con más valores que estos se mueve de a uno por píxel; con
/// menos, uno cada [`NOTCH`] píxeles.
pub(crate) const DETENTS: i32 = 24;
const NOTCH: i32 = 12;
/// Dos clics seguidos en lo mismo.
pub(crate) const DOUBLE: Duration = Duration::from_millis(400);
/// Cuánto hay que arrastrar un paso para que cambie su fuerza.
const PULL: i32 = 4;

/// Las teclas que tocan los pads, en la misma grilla que se ve.
const GRID_KEYS: [char; TRACKS] = ['z', 'x', 'c', 'v', 'a', 's', 'd', 'f', 'q', 'w', 'e', 'r', '1', '2', '3', '4'];

/// Una onda ya medida: de cuántas muestras, en cuántas columnas, y el mínimo
/// y el máximo de cada una.
pub(crate) type Peaks = (usize, usize, Vec<(f32, f32)>);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum View {
    #[default]
    Main,
    Patterns,
    /// Los samples, en lugar de los paneles del sonido.
    Browser,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Tab {
    #[default]
    Step,
    All,
}

/// Una lista abierta.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuKind {
    Model,
    Sounds,
    Kits,
    /// Los valores de un parámetro que elige entre pocos.
    Options(Param),
    /// Condición A:B del paso.
    Ratio,
    Euclid,
    /// Qué perilla de la miniatura mueve un parámetro del pad.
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
    Sound,
    /// El kit a la vista, o una copia suya.
    Kit,
    KitCopy,
    Pattern(usize),
    Scene(usize),
}

/// Lo que borra trabajo y espera un enter.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Ask {
    ClearTrack(usize),
    ClearPattern(usize),
    Init(usize),
    ClearScene(usize),
    DeleteSound(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Hit {
    Mode(PadMode),
    Pad(usize, Rect),
    Arm(bool),
    Xfade(Rect),
    Pattern(usize),
    PatternStep(i32),
    Patterns,
    KeysMode,
    Fill,
    /// Una perilla del pad elegido.
    Param(Param),
    /// Un punto de un dibujo: qué mueve a lo ancho.
    Point(Param),
    /// Un valor de una lista corta: el clic pasa al que sigue.
    Flip(Param),
    Open(MenuKind, Rect),
    MenuItem(usize),
    /// El resto de una hoja abierta: el clic no pasa a lo que tapa.
    Sheet,
    SendKnob(Send),
    SendFlip(Send),
    SendsEdit,
    ModelStep(i32),
    Init,
    Save,
    Samples,
    Unload,
    Tab(Tab),
    Rotate(bool),
    Length,
    Speed,
    PerTrack,
    Master,
    Change,
    Swing,
    Accent,
    Follow,
    Double,
    Clear,
    Rec,
    Quantize,
    Page(usize),
    Step(usize, usize),
    Mute(usize),
    Solo(usize),
    StepAccent,
    StepParam(Param),
    StepFlip(Param),
    StepSet(Param, u8),
    Micro,
    Cond(u8),
    Lock(Param),
    Hold,
    /// Un cambio de la scene que se edita.
    SceneRow(usize, Param),
    SceneClear,
    PatternCell(usize),
    Rename,
    Browser(BHit),
    /// Lo que sólo está en la miniatura.
    Tile(TileHit),
}

#[derive(Clone, Copy)]
pub(crate) enum Drag {
    /// Un valor que sigue al ratón: el pad y el parámetro, desde dónde, desde
    /// qué valor y cuántos valores por píxel.
    Value { pad: usize, p: Param, x: i32, y: i32, from: i32, rate: f32, step: bool },
    Send(Send, i32, i32, i32),
    /// Una perilla de la miniatura: cuál, desde dónde y desde qué valor.
    Macro(usize, i32, i32, i32),
    /// Un paso recién apretado: soltarlo lo saca si ya estaba, arrastrarlo
    /// para arriba o abajo cambia su fuerza y para el costado pinta.
    Press { pad: usize, step: usize, y: i32, from: i32, was: bool },
    Vel { pad: usize, step: usize, y: i32, from: i32 },
    /// Poner (o sacar) trigs en lo que se cruza.
    Paint(usize, bool, usize),
    Length(i32, i32),
    Speed(i32),
    Swing(i32, i32),
    Accent(i32, i32),
    Micro(i32, i32, i32),
    Xfade(Rect),
}

pub(crate) struct Gui {
    pub view: View,
    pub tab: Tab,
    pub playing: bool,
    pub hits: Vec<(Rect, Hit)>,
    pub drag: Option<Drag>,
    pub click: Option<(Hit, Instant)>,
    /// La última perilla tocada: la mueven ↑ y ↓.
    pub param: Option<(usize, Param)>,
    pub sends: bool,
    pub menu: Option<Menu>,
    pub naming: Option<(Naming, String)>,
    pub ask: Option<Ask>,
    /// La página de la secuencia a la vista, y si sigue a lo que suena.
    pub page: usize,
    pub follow: bool,
    /// Las letras tocan los pads en vez de ser atajos.
    pub keys_mode: bool,
    /// El pad que está abajo del ratón.
    pub over_pad: Option<usize>,
    /// El pattern con el cursor.
    pub cursor: usize,
    pub midi_chip: Rect,
    pub surface_at: (usize, usize),
    /// Las columnas y filas de la superficie que pidió los patterns, y cuándo:
    /// su marco se ve mientras está conectada.
    pub surface_seen: std::cell::Cell<Option<(usize, usize, Instant)>>,
    /// Lo que muestra la superficie a la derecha de los pads, y si los pads
    /// son los mutes.
    pub surface_seq: bool,
    pub surface_mutes: bool,
    /// El pattern que se acaba de copiar o de pegar (`true`).
    pub notice: Option<(usize, bool, Instant)>,
    /// Lo que un trackpad todavía no movió.
    pub rest: f32,
    /// La onda del sintetizador, con lo que salió de ella.
    pub wave: Option<(Model, [u8; 8], Vec<f32>)>,
    /// La del sample: cuál, en cuántas columnas, y sus picos.
    pub peaks: Option<Peaks>,
    pub browser: Browser,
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
            sends: false,
            menu: None,
            naming: None,
            ask: None,
            page: 0,
            follow: true,
            keys_mode: false,
            over_pad: None,
            cursor: 0,
            midi_chip: Rect::default(),
            surface_at: (0, 0),
            surface_seen: Default::default(),
            surface_seq: false,
            surface_mutes: false,
            notice: None,
            rest: 0.0,
            wave: None,
            peaks: None,
            browser: Browser::default(),
            tile: crate::tile::Tile::default(),
        }
    }
}

impl Gui {
    /// Mientras se escribe, las teclas son letras.
    pub(crate) fn captures_keys(&self) -> bool {
        self.naming.is_some() || self.view == View::Browser
    }

    pub(crate) fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|h| h.1)
    }
}

/// Un clic sin lugar, para lo que también se hace con una tecla.
pub(crate) const NOWHERE: MouseEvent = MouseEvent { x: 0, y: 0, kind: MouseKind::Down, command: false, shift: false, alt: false };

impl TeledrumzUi {
    /// Cuántos valores mueve un píxel.
    pub(crate) fn rate_of(&self, pad: usize, p: Param) -> f32 {
        if p.max(self.model(pad)) as i32 > DETENTS { 1.0 } else { 1.0 / NOTCH as f32 }
    }

    // ---------- lo que abre y cierra ----------

    pub(crate) fn toggle_patterns(&mut self) {
        self.close_browser();
        self.gui.cursor = self.pattern_index();
        self.gui.view = if self.gui.view == View::Patterns { View::Main } else { View::Patterns };
    }

    pub(crate) fn patterns_open(&self) -> bool {
        self.gui.view == View::Patterns
    }

    pub(crate) fn open_menu(&mut self, kind: MenuKind, at: Rect) {
        if kind == MenuKind::Sounds {
            self.read_own();
        }
        let cursor = self.menu_current(kind);
        self.gui.menu = Some(Menu { kind, at, cursor, scroll: 0 });
    }

    /// Los valores posibles de un parámetro que se elige de una lista.
    fn options(&self, p: Param) -> Vec<u8> {
        let m = self.model(self.pad);
        if p == Param::Dst { lfo_dests(m).collect() } else { (0..=p.max(m)).collect() }
    }

    /// Los renglones de una lista.
    pub(crate) fn menu_items(&self, kind: MenuKind) -> Vec<String> {
        let m = self.model(self.pad);
        match kind {
            MenuKind::Model => Model::ALL.iter().map(|m| m.name().to_string()).collect(),
            MenuKind::Sounds => std::iter::once(format!("+ {}", t("tf.save_as")))
                .chain(self.preset_names().into_iter().map(|(own, n)| if own { format!("· {n}") } else { n }))
                .collect(),
            MenuKind::Kits => [format!("+ {}", t("td.kit_copy")), t("tf.rename").to_string()].into_iter().chain((0..KITS).map(|k| format!("{:02} {}", k + 1, self.kits[k].name.as_str()))).collect(),
            MenuKind::Options(p) => self
                .options(p)
                .into_iter()
                .map(|v| match lfo_target(m, v) {
                    Some(to) if p == Param::Dst => to.full_label(m),
                    _ => p.show(m, v),
                })
                .collect(),
            MenuKind::Ratio => cond_ratios().map(|(_, a, b)| format!("{a}:{b}")).collect(),
            MenuKind::Euclid => (1..=self.length(self.pad)).map(|n| format!("{n}/{}", self.length(self.pad))).collect(),
            MenuKind::Macro(_) => (0..MACROS)
                .map(|k| match self.macros()[k] {
                    Some((pad, p)) => format!("{}  {} {}", macro_name(k), PAD_NAMES[pad], p.full_label(self.model(pad))),
                    None => format!("{}  {}", macro_name(k), t("tt.macro_free")),
                })
                .chain([t("tt.macro_reset").to_string()])
                .collect(),
        }
    }

    /// El renglón de lo que está puesto.
    fn menu_current(&self, kind: MenuKind) -> usize {
        match kind {
            MenuKind::Model => self.sound().model as usize,
            MenuKind::Sounds => self.preset_names().iter().position(|n| n.1 == self.sound().name.as_str()).map_or(0, |i| i + 1),
            MenuKind::Kits => 2 + self.kit_index(),
            MenuKind::Options(p) => self.options(p).iter().position(|&v| v == self.value(p)).unwrap_or(0),
            MenuKind::Ratio => cond_ratios().position(|r| r.0 == self.step_value(Param::Cond)).unwrap_or(0),
            MenuKind::Euclid => self.hits_in(self.pad).saturating_sub(1),
            // La que ya lo tiene, o la primera libre.
            MenuKind::Macro(p) => self.macro_of(p).or(self.macros().iter().position(Option::is_none)).unwrap_or(0),
        }
    }

    fn menu_pick(&mut self, kind: MenuKind, i: usize) {
        self.gui.menu = None;
        match kind {
            MenuKind::Model => self.set_model(self.pad, Model::ALL[i]),
            MenuKind::Sounds if i == 0 => self.start_save(),
            MenuKind::Sounds => self.load_preset(i - 1),
            MenuKind::Kits if i == 0 => {
                let name = self.kit().name.as_str();
                self.gui.naming = Some((Naming::KitCopy, if name.is_empty() { String::new() } else { format!("{name} 2") }));
            }
            MenuKind::Kits if i == 1 => self.gui.naming = Some((Naming::Kit, self.kit().name.as_str().into())),
            MenuKind::Kits => self.choose_kit(i - 2),
            MenuKind::Options(p) => {
                if let Some(&v) = self.options(p).get(i) {
                    self.set_value(p, v as i32);
                }
            }
            MenuKind::Ratio => {
                if let Some((code, ..)) = cond_ratios().nth(i) {
                    self.set_lock(self.pad, self.step, Param::Cond, code);
                }
            }
            MenuKind::Euclid => self.spread(i + 1),
            MenuKind::Macro(p) if i >= MACROS => self.reset_value_on(self.pad, p),
            MenuKind::Macro(p) => {
                // En la que ya lo tiene, lo suelta.
                let to = Some((self.pad, p));
                self.assign_macro(i, if self.macros()[i] == to { None } else { to });
            }
        }
    }

    fn start_save(&mut self) {
        // Uno de fábrica se guarda con otro nombre: el suyo queda como está.
        let name = self.sound().name.as_str();
        let name = if name.is_empty() { self.sound().model.name() } else { name }.to_string();
        let taken = self.factory.iter().any(|p| p.name == name);
        self.gui.naming = Some((Naming::Sound, if taken { format!("{name} 2") } else { name }));
    }

    fn confirm(&mut self, ask: Ask) {
        match ask {
            Ask::ClearTrack(pad) => self.clear_track(pad),
            // El kit queda elegido: se vacía la secuencia.
            Ask::ClearPattern(id) => {
                let kit = self.patterns[id].kit;
                self.put_pattern(id, Arc::new(Pattern { kit, ..Pattern::default() }));
            }
            Ask::Init(pad) => self.init_sound(pad),
            Ask::ClearScene(n) => self.edit_scene(n, |s| *s = Scene::default()),
            Ask::DeleteSound(name) => {
                if let Err(e) = self.delete_preset(&name) {
                    self.message = e;
                }
            }
        }
    }

    /// La pregunta que espera respuesta, para el pie.
    pub(crate) fn ask_text(&self) -> Option<String> {
        let what = match self.gui.ask.as_ref()? {
            Ask::ClearTrack(pad) => format!("{} {}", t("tf.ask_clear"), PAD_NAMES[*pad]),
            Ask::ClearPattern(id) => format!("{} {}", t("tf.ask_pattern"), pattern_name(*id)),
            Ask::Init(pad) => format!("{} {}", t("td.ask_init"), PAD_NAMES[*pad]),
            Ask::ClearScene(n) => format!("{} {}", t("td.ask_scene"), n + 1),
            Ask::DeleteSound(name) => format!("{} «{name}»", t("td.ask_sound")),
        };
        Some(format!("{what} · {}", t("tf.ask_keys")))
    }

    // ---------- el paso con el cursor ----------

    pub(crate) fn step_value(&self, p: Param) -> u8 {
        let g = self.trig(self.pad, self.step);
        if p.group() == Group::Trig {
            return g.get(p);
        }
        let lock = g.locks[p as usize];
        if lock == NO_LOCK { self.sound().values[p as usize] } else { lock }
    }

    /// Lleva el cursor a un paso, y la página con él.
    pub(crate) fn go_step(&mut self, step: usize) {
        self.step = step.min(self.length(self.pad) - 1);
        self.gui.page = self.step / PAGE;
    }

    /// Desde qué paso se ven los 32.
    pub(crate) fn window(&self) -> usize {
        self.gui.page / 2 * 2 * PAGE
    }

    /// Cuántos golpes tiene un pad en su largo.
    pub(crate) fn hits_in(&self, pad: usize) -> usize {
        self.pat().tracks[pad].trigs[..self.length(pad)].iter().filter(|g| g.kind == TrigKind::Hit).count()
    }

    /// Un clic en una condición: la pone; en la puesta, la da vuelta.
    fn press_cond(&mut self, code: u8) {
        let now = self.step_value(Param::Cond);
        let other = match code {
            COND_LAST => COND_NOT_LAST,
            0 => 0,
            c => c + 1,
        };
        self.set_lock(self.pad, self.step, Param::Cond, if now == code { other } else { code });
    }

    fn set_micro(&mut self, v: i32) {
        self.edit_trig(self.pad, self.step, |g| {
            if g.kind != TrigKind::Off {
                g.micro = v.clamp(-MICRO_MAX as i32, MICRO_MAX as i32) as i8;
            }
        });
    }

    // ---------- ratón ----------

    /// Agarra un parámetro: con `step`, el del paso con el cursor.
    fn grab(&mut self, pad: usize, p: Param, e: MouseEvent, step: bool) {
        let from = if step { self.step_value(p) } else { self.value_on(pad, p) } as i32;
        if !step {
            self.gui.param = Some((pad, p));
        }
        self.gui.drag = Some(Drag::Value { pad, p, x: e.x, y: e.y, from, rate: self.rate_of(pad, p), step });
    }

    fn change(&mut self, pad: usize, p: Param, v: i32, step: bool) {
        if step {
            self.set_lock(pad, self.step, p, p.clamp(self.model(pad), v));
        } else {
            self.set_value_on(pad, p, v);
        }
    }

    pub(crate) fn drag_to(&mut self, e: MouseEvent) {
        let Some(drag) = self.gui.drag else { return };
        // Fino con el modificador: un cuarto.
        let fine = if e.command { 0.25 } else { 1.0 };
        match drag {
            Drag::Value { pad, p, x, y, from, rate, step } => {
                let by = ((e.x - x + y - e.y) as f32 * rate * fine).round() as i32;
                // Un destino de LFO o un sample van por su lista.
                let to = if matches!(p, Param::Dst | Param::Smp) { self.stepped(pad, p, from as u8, by) } else { from + by };
                self.change(pad, p, to, step);
            }
            Drag::Send(s, x, y, v) => self.set_send(s, v + e.x - x + y - e.y),
            Drag::Macro(k, x, y, v) => {
                if let Some((pad, p)) = self.macros()[k] {
                    let by = ((e.x - x + y - e.y) as f32 * self.rate_of(pad, p) * fine).round() as i32;
                    self.touch_macro(k);
                    let to = self.stepped(pad, p, v as u8, by);
                    self.set_value_on(pad, p, to);
                }
            }
            Drag::Press { pad, step, y, from, was } => {
                if let Some(Hit::Step(of, s)) = self.gui.hit(e.x, e.y)
                    && of == pad
                    && s != step
                {
                    self.set_trig(pad, step, !was);
                    self.set_trig(pad, s, !was);
                    self.gui.drag = Some(Drag::Paint(pad, !was, s));
                } else if (y - e.y).abs() > PULL {
                    self.gui.drag = Some(Drag::Vel { pad, step, y, from });
                    self.drag_to(e);
                }
            }
            Drag::Vel { pad, step, y, from } => self.set_lock(pad, step, Param::Vel, (from + y - e.y).clamp(1, 127) as u8),
            Drag::Paint(pad, on, last) => {
                if let Some(Hit::Step(of, step)) = self.gui.hit(e.x, e.y)
                    && of == pad
                    && step != last
                {
                    self.set_trig(pad, step, on);
                    self.gui.drag = Some(Drag::Paint(pad, on, step));
                }
            }
            Drag::Length(x, from) => self.set_length(from + (e.x - x) / 6),
            Drag::Speed(y) => {
                let by = (y - e.y) / NOTCH;
                if by != 0 {
                    self.nudge_speed(by);
                    self.gui.drag = Some(Drag::Speed(y - by * NOTCH));
                }
            }
            Drag::Swing(y, from) => self.set_swing(from + (y - e.y) / 4),
            Drag::Accent(y, from) => self.edit_pattern(|p| p.accent = (from + y - e.y).clamp(0, 127) as u8),
            Drag::Micro(x, y, from) => self.set_micro(from + (e.x - x + y - e.y) / 4),
            Drag::Xfade(r) => self.set_xfade(((e.x - r.x) * 127 + r.w / 2) / r.w.max(1)),
        }
    }

    fn set_swing(&mut self, v: i32) {
        self.edit_pattern(|p| p.swing = v.clamp(SWING.0 as i32, SWING.1 as i32) as u8);
    }

    pub(crate) fn gui_mouse(&mut self, e: MouseEvent) {
        self.poll();
        let hit = self.gui.hit(e.x, e.y);
        self.gui.over_pad = match hit {
            Some(Hit::Pad(n, _)) => Some(n),
            _ => None,
        };
        match e.kind {
            MouseKind::Move => self.drag_to(e),
            MouseKind::Up => {
                // Soltado sin arrastrar: el que ya estaba se va.
                if let Some(Drag::Press { pad, step, was: true, .. }) = self.gui.drag.take() {
                    self.set_trig(pad, step, false);
                }
                self.lift(Holder::Mouse);
            }
            MouseKind::Down => {
                // Un clic afuera de una lista o de una hoja la cierra.
                if let Some(m) = self.gui.menu {
                    match hit {
                        Some(Hit::MenuItem(i)) => self.menu_pick(m.kind, i),
                        Some(Hit::Sheet) => {}
                        _ => self.gui.menu = None,
                    }
                    return;
                }
                if self.gui.sends && !matches!(hit, Some(Hit::Sheet | Hit::SendKnob(_) | Hit::SendFlip(_))) {
                    self.gui.sends = false;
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
                self.wheel(hit, d, if lines > 0.0 { 1 } else { -1 }, e);
            }
            MouseKind::HWheel(lines) => self.turn_page(if lines > 0.0 { 1 } else { -1 }),
        }
    }

    pub(crate) fn press_hit(&mut self, hit: Hit, e: MouseEvent, twice: bool) {
        match hit {
            Hit::Mode(m) => {
                self.mode = if self.mode == m { PadMode::Play } else { m };
                self.arm = None;
                // En el modo scene las perillas son de la scene, no del paso.
                self.hold &= m != PadMode::Scene;
            }
            Hit::Pad(n, _) if e.command && self.pad_mode() != PadMode::Scene => self.select_pad(n),
            // Más arriba, más fuerte.
            Hit::Pad(n, r) => self.press(Holder::Mouse, n, (127 - (e.y - r.y) * 87 / r.h.max(1)).clamp(40, 127) as u8),
            Hit::Arm(side) => self.toggle_arm(side),
            Hit::Xfade(r) => {
                self.gui.drag = Some(Drag::Xfade(r));
                self.drag_to(e);
            }
            Hit::Pattern(n) => self.select_pattern(self.pattern_index() / BANK * BANK + n),
            Hit::PatternStep(by) => self.step_pattern(by),
            Hit::Patterns => self.toggle_patterns(),
            Hit::KeysMode => self.set_keys_mode(!self.gui.keys_mode),
            Hit::Fill => self.set_fill(!self.fill),
            // Dos clics: sacan lo que tiene el paso tomado o la scene o, sin
            // eso, abren la lista que lo asigna a una perilla de la miniatura.
            Hit::Param(p) if twice && self.locked_on(self.pad, p) => self.reset_value_on(self.pad, p),
            Hit::Param(p) if twice => {
                self.gui.drag = None;
                self.open_menu(MenuKind::Macro(p), Rect { x: e.x, y: e.y - 8, w: 0, h: 0 });
            }
            Hit::Param(p) => self.grab(self.pad, p, e, false),
            Hit::Point(p) if twice => self.reset_value_on(self.pad, p),
            Hit::Point(p) => {
                self.grab(self.pad, p, e, false);
                if let Some(Drag::Value { rate, .. }) = &mut self.gui.drag {
                    *rate = 1.0;
                }
            }
            Hit::Flip(p) => {
                let max = p.max(self.model(self.pad)) as i32;
                self.set_value(p, (self.value(p) as i32 + 1) % (max + 1));
            }
            Hit::Open(kind, at) => self.open_menu(kind, at),
            Hit::MenuItem(_) | Hit::Sheet => {}
            Hit::SendKnob(s) if twice => self.set_send(s, s.default_value() as i32),
            Hit::SendKnob(s) => self.gui.drag = Some(Drag::Send(s, e.x, e.y, self.kit().sends[s as usize] as i32)),
            Hit::SendFlip(s) => self.set_send(s, if self.kit().sends[s as usize] >= 64 { 0 } else { 127 }),
            Hit::SendsEdit => self.gui.sends = true,
            Hit::ModelStep(by) => self.step_model(by),
            Hit::Init => self.gui.ask = Some(Ask::Init(self.pad)),
            Hit::Save => match self.gui.naming.take() {
                Some((what, name)) => self.finish_naming(what, name),
                None => self.start_save(),
            },
            Hit::Samples if self.gui.view == View::Browser => self.close_browser(),
            Hit::Samples => self.open_browser(),
            Hit::Unload => self.set_value(Param::Smp, 0),
            Hit::Tab(tab) => self.gui.tab = tab,
            Hit::Rotate(right) => self.rotate(right),
            Hit::Length => self.gui.drag = Some(Drag::Length(e.x, self.length(self.pad) as i32)),
            Hit::Speed => self.gui.drag = Some(Drag::Speed(e.y)),
            Hit::PerTrack => self.toggle_per_track(),
            Hit::Master | Hit::Change => self.wheel(Some(hit), 1, 1, e),
            Hit::Swing if twice => self.set_swing(SWING.0 as i32),
            Hit::Swing => self.gui.drag = Some(Drag::Swing(e.y, self.pat().swing as i32)),
            Hit::Accent if twice => self.edit_pattern(|p| p.accent = DEFAULT_ACCENT),
            Hit::Accent => self.gui.drag = Some(Drag::Accent(e.y, self.pat().accent as i32)),
            Hit::Follow => self.gui.follow = !self.gui.follow,
            Hit::Double => self.double(),
            Hit::Clear => self.gui.ask = Some(Ask::ClearTrack(self.pad)),
            Hit::Rec => self.set_rec(!self.rec),
            Hit::Quantize => self.quantize = !self.quantize,
            Hit::Page(n) => (self.gui.page, self.gui.follow) = (n, false),
            Hit::Step(pad, step) => self.press_step(pad, step, e),
            Hit::Mute(pad) => self.set_mute(pad, !self.mutes[pad]),
            Hit::Solo(pad) => self.toggle_solo(pad),
            Hit::StepAccent => self.edit_trig(self.pad, self.step, |g| g.accent = !g.accent && g.kind == TrigKind::Hit),
            Hit::StepParam(p) | Hit::Lock(p) if twice => self.edit_trig(self.pad, self.step, |g| g.locks[p as usize] = NO_LOCK),
            Hit::StepParam(p) => self.grab(self.pad, p, e, true),
            Hit::Lock(p) => {
                self.grab(self.pad, p, e, true);
                self.gui.param = Some((self.pad, p));
            }
            Hit::StepFlip(p) => self.set_lock(self.pad, self.step, p, 1 - self.step_value(p).min(1)),
            Hit::StepSet(p, v) => self.set_lock(self.pad, self.step, p, v),
            Hit::Micro if twice => self.set_micro(0),
            Hit::Micro => self.gui.drag = Some(Drag::Micro(e.x, e.y, self.trig(self.pad, self.step).micro as i32)),
            Hit::Cond(code) => self.press_cond(code),
            Hit::Hold => self.toggle_hold(),
            Hit::SceneRow(pad, p) if twice => self.reset_value_on(pad, p),
            Hit::SceneRow(pad, p) => self.grab(pad, p, e, false),
            Hit::SceneClear => self.gui.ask = Some(Ask::ClearScene(self.scene)),
            Hit::PatternCell(id) => {
                self.gui.cursor = id;
                if !e.command {
                    self.select_pattern(id);
                }
            }
            Hit::Rename if self.gui.view == View::Patterns => {
                let id = self.gui.cursor;
                self.gui.naming = Some((Naming::Pattern(id), self.patterns[id].name.as_str().into()));
            }
            Hit::Rename => self.gui.naming = Some((Naming::Scene(self.scene), self.kit().scenes[self.scene].name.as_str().into())),
            Hit::Browser(h) => self.browser_press(h, e),
            Hit::Tile(h) => self.tile_hit(h, e, twice),
        }
    }

    pub(crate) fn press_step(&mut self, pad: usize, step: usize, e: MouseEvent) {
        self.select_pad(pad);
        self.step = step;
        if e.alt {
            self.audition(pad, step);
        } else if e.shift {
            self.toggle_lock_trig(pad, step);
        } else if !e.command {
            let was = self.trig(pad, step).kind == TrigKind::Hit;
            self.set_trig(pad, step, true);
            self.gui.drag = Some(Drag::Press { pad, step, y: e.y, from: self.trig(pad, step).get(Param::Vel) as i32, was });
        }
    }

    /// La rueda: `d` es para valores (sigue al gesto) y `by`, para desplazar.
    fn wheel(&mut self, hit: Option<Hit>, d: i32, by: i32, e: MouseEvent) {
        if let Some(m) = &mut self.gui.menu {
            m.scroll = (m.scroll as i32 - by).max(0) as usize;
            return;
        }
        let m = self.model(self.pad);
        match hit {
            Some(Hit::Param(p) | Hit::Point(p) | Hit::Flip(p) | Hit::Open(MenuKind::Options(p), _)) => {
                self.gui.param = Some((self.pad, p));
                self.nudge(p, d);
            }
            Some(Hit::SceneRow(pad, p)) => self.nudge_on(pad, p, d),
            Some(Hit::Pad(n, _)) => self.nudge_on(n, Param::Vol, d * if e.command { 1 } else { 3 }),
            Some(Hit::SendKnob(s)) => self.set_send(s, self.kit().sends[s as usize] as i32 + d),
            Some(Hit::Xfade(_)) => self.set_xfade(self.xfade as i32 + d * if e.command { 1 } else { 4 }),
            Some(Hit::Tile(h)) => self.tile_wheel(h, d),
            Some(Hit::Open(MenuKind::Model, _)) => self.step_model(-by),
            Some(Hit::Open(MenuKind::Kits, _)) => self.choose_kit((self.kit_index() as i32 - by).clamp(0, KITS as i32 - 1) as usize),
            Some(Hit::Length) => self.set_length(self.length(self.pad) as i32 + d),
            Some(Hit::Speed) => self.nudge_speed(d),
            // 0 = las pistas nunca vuelven juntas.
            Some(Hit::Master) => self.edit_pattern_of(self.header_pattern(), |p| p.length = (p.length as i32 + d * if e.command { 1 } else { PAGE as i32 }).rem_euclid(STEPS as i32 + 1) as u8),
            Some(Hit::Change) => self.edit_pattern_of(self.header_pattern(), |p| p.change = (p.change as i32 + d).rem_euclid(CHANGES.len() as i32) as u8),
            Some(Hit::Swing) => self.set_swing(self.pat().swing as i32 + d),
            Some(Hit::Accent) => self.edit_pattern(|p| p.accent = (p.accent as i32 + d).clamp(0, 127) as u8),
            Some(Hit::Step(pad, step)) if self.trig(pad, step).kind == TrigKind::Hit => {
                let v = self.trig(pad, step).get(Param::Vel) as i32 + d * 3;
                self.set_lock(pad, step, Param::Vel, v.clamp(1, 127) as u8);
            }
            Some(Hit::Micro) => self.set_micro(self.trig(self.pad, self.step).micro as i32 + d),
            Some(Hit::StepParam(p) | Hit::Lock(p)) => self.set_lock(self.pad, self.step, p, p.clamp(m, self.step_value(p) as i32 + d)),
            Some(Hit::Browser(_)) => self.browser_move(-by * 3),
            _ => {}
        }
    }

    /// De qué pattern son los datos del encabezado: en la vista de patterns,
    /// del que tiene el cursor.
    pub(crate) fn header_pattern(&self) -> usize {
        if self.gui.view == View::Patterns { self.gui.cursor } else { self.pattern_index() }
    }

    /// El trackpad mueve una perilla lo mismo que arrastrarla.
    pub(crate) fn gui_scroll(&mut self, x: i32, y: i32, px: f32) -> bool {
        if self.gui.menu.is_some() {
            return false;
        }
        let (pad, p, step) = match self.gui.hit(x, y) {
            Some(Hit::Param(p)) => (self.pad, p, false),
            Some(Hit::SceneRow(pad, p)) => (pad, p, false),
            Some(Hit::StepParam(p) | Hit::Lock(p)) => (self.pad, p, true),
            Some(Hit::Tile(TileHit::Knob(k))) => {
                let Some((pad, p)) = self.macros()[k] else { return true };
                self.touch_macro(k);
                (pad, p, false)
            }
            Some(Hit::SendKnob(s)) => {
                let whole = self.take_scroll(px, 1.0);
                self.set_send(s, self.kit().sends[s as usize] as i32 + whole);
                return true;
            }
            _ => return false,
        };
        let whole = self.take_scroll(px, self.rate_of(pad, p));
        if whole != 0 {
            if step {
                self.change(pad, p, self.step_value(p) as i32 + whole, true);
            } else {
                self.gui.param = Some((pad, p));
                self.nudge_on(pad, p, whole);
            }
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
        self.octave = (self.octave + by).clamp(-4, 4);
        self.message = format!("{} {}", t("td.octave"), signed(self.octave));
    }

    pub(crate) fn toggle_hold(&mut self) {
        self.hold = !self.hold;
        if self.hold {
            self.step = self.step.min(self.length(self.pad) - 1);
            if self.mode == PadMode::Scene {
                self.mode = PadMode::Play;
            }
        }
    }

    pub(crate) fn turn_page(&mut self, by: i32) {
        let pages = self.length(self.pad).div_ceil(PAGE) as i32;
        (self.gui.page, self.gui.follow) = ((self.gui.page as i32 + by).clamp(0, pages - 1) as usize, false);
    }

    pub(crate) fn set_keys_mode(&mut self, on: bool) {
        if self.gui.keys_mode != on {
            self.gui.keys_mode = on;
            while let Some(&(who, _)) = self.held.first() {
                self.lift(who);
            }
            self.message = t(if on { "td.keys_on" } else { "td.keys_off" }).into();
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

    /// Una tecla que toca un pad. Sin el modo teclado, sólo los números.
    pub(crate) fn play_key(&mut self, key: &KeyEvent, letters: bool) -> bool {
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT) {
            return false;
        }
        let KeyCode::Char(c) = key.code else { return false };
        let c = c.to_ascii_lowercase();
        let Some(n) = GRID_KEYS.iter().position(|&k| k == c).filter(|_| letters || c.is_ascii_digit()) else { return false };
        if key.kind != KeyEventKind::Repeat {
            self.press(Holder::Key(c), n, self.vel);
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
        let result = match what {
            Naming::Sound => self.save_preset(&name),
            Naming::KitCopy => self.save_kit_as(&name),
            Naming::Kit => {
                self.edit_kit(|k| k.name = Name::new(name.trim()));
                Ok(())
            }
            Naming::Pattern(id) => {
                self.edit_pattern_of(id, |p| p.name = Name::new(name.trim()));
                Ok(())
            }
            Naming::Scene(n) => {
                self.edit_scene(n, |s| s.name = Name::new(name.trim()));
                Ok(())
            }
        };
        if let Err(e) = result {
            self.message = e;
            self.gui.naming = Some((what, name));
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
            KeyCode::Backspace | KeyCode::Delete if m.kind == MenuKind::Sounds => {
                match m.cursor.checked_sub(1).and_then(|i| self.preset_names().get(i).cloned()) {
                    Some((true, name)) => {
                        self.gui.ask = Some(Ask::DeleteSound(name));
                        self.gui.menu = None;
                    }
                    _ => self.message = t("td.sound_factory").into(),
                }
                return;
            }
            _ => {
                self.gui.menu = None;
                return;
            }
        }
        m.scroll = 0;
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
        if self.gui.view == View::Browser && self.gui.menu.is_none() {
            // Los atajos del programa (guardar, deshacer) siguen andando.
            return !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER) && self.browser_key(key);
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
        if self.gui.sends && key.code == KeyCode::Esc {
            self.gui.sends = false;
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
        if self.play_key(&key, self.gui.keys_mode) {
            return true;
        }
        if self.gui.view == View::Patterns {
            return self.patterns_key(key.code);
        }
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let scene = self.mode == PadMode::Scene;
        match key.code {
            KeyCode::Tab => self.toggle_patterns(),
            KeyCode::Left | KeyCode::Right => {
                let by = if key.code == KeyCode::Right { 1 } else { -1 };
                if alt && shift {
                    self.rotate(by > 0);
                } else if alt {
                    let len = self.length(self.pad) as i32;
                    self.go_step((self.step as i32 + by).rem_euclid(len) as usize);
                } else {
                    self.select_pad((self.pad as i32 + by).clamp(0, TRACKS as i32 - 1) as usize);
                }
            }
            KeyCode::Up | KeyCode::Down => {
                let by = if key.code == KeyCode::Up { 1 } else { -1 };
                if let Some((pad, p)) = self.gui.param {
                    self.nudge_on(pad, p, if shift { by * 8 } else { by });
                } else {
                    // La fila de arriba o de abajo de los pads.
                    let to = self.pad as i32 + by * 4;
                    if (0..TRACKS as i32).contains(&to) {
                        self.select_pad(to as usize);
                    }
                }
            }
            KeyCode::Enter if shift => {
                let on = self.trig(self.pad, self.step).kind != TrigKind::Hit;
                self.set_trig(self.pad, self.step, on);
            }
            KeyCode::Enter => self.restart(),
            KeyCode::Backspace | KeyCode::Delete => {
                let chosen = self.gui.param;
                match chosen {
                    Some((pad, p)) if scene && self.locked_on(pad, p) => self.reset_value_on(pad, p),
                    _ if scene => self.gui.ask = (!self.kit().scenes[self.scene].is_empty()).then_some(Ask::ClearScene(self.scene)),
                    Some((pad, p)) if pad == self.pad && self.trig(pad, self.step).locks[p as usize] != NO_LOCK => self.edit_trig(pad, self.step, |g| g.locks[p as usize] = NO_LOCK),
                    _ => self.set_trig(self.pad, self.step, false),
                }
            }
            KeyCode::Esc => {
                // De a una cosa: el lado, el paso, la perilla y el modo.
                if self.arm.is_some() {
                    self.arm = None;
                } else if self.hold {
                    self.hold = false;
                } else if self.gui.param.take().is_none() {
                    if self.mode == PadMode::Play {
                        return false;
                    }
                    self.mode = PadMode::Play;
                }
            }
            KeyCode::Char('{') => self.step_pattern(-1),
            KeyCode::Char('}') => self.step_pattern(1),
            KeyCode::Char('[') => self.turn_page(-1),
            KeyCode::Char(']') => self.turn_page(1),
            KeyCode::Char('v') => self.gui.tab = if self.gui.tab == Tab::Step { Tab::All } else { Tab::Step },
            KeyCode::Char('k') => self.toggle_hold(),
            KeyCode::Char('j') => self.toggle_lock_trig(self.pad, self.step),
            KeyCode::Char('m') => self.set_mute(self.pad, !self.mutes[self.pad]),
            KeyCode::Char('s') => self.press_hit(Hit::Mode(PadMode::Scene), NOWHERE, false),
            KeyCode::Char('l') => self.open_browser(),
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
            KeyCode::Char('n') => self.press_hit(Hit::Rename, NOWHERE, false),
            KeyCode::Char('{') => self.step_pattern(-1),
            KeyCode::Char('}') => self.step_pattern(1),
            KeyCode::Tab | KeyCode::Esc => self.toggle_patterns(),
            _ => return false,
        }
        true
    }

    // ---------- copiar y pegar ----------

    fn copy(&mut self) -> bool {
        if self.gui.view == View::Patterns {
            self.copy_pattern(self.gui.cursor);
            self.message = t("tt.copied").replace("{p}", &pattern_name(self.gui.cursor).to_uppercase());
            self.gui.notice = Some((self.gui.cursor, false, Instant::now()));
            return true;
        }
        if self.mode == PadMode::Scene {
            self.clip = Some(Clip::Scene(Arc::clone(&self.kit().scenes[self.scene])));
            self.message = t("td.copied_scene").replace("{n}", &(self.scene + 1).to_string());
        } else {
            self.clip = Some(Clip::Trig(Box::new(*self.trig(self.pad, self.step))));
            self.message = t("tf.copied_step").into();
        }
        true
    }

    fn paste(&mut self) -> bool {
        if self.gui.view == View::Patterns {
            let id = self.gui.cursor;
            match self.paste_pattern(id) {
                Ok(false) => self.message = t("tt.paste_none").into(),
                Ok(true) => {
                    self.message = t("tt.pasted").replace("{p}", &pattern_name(id).to_uppercase());
                    self.gui.notice = Some((id, true, Instant::now()));
                }
                Err(e) => self.message = e,
            }
            return true;
        }
        match self.clip.clone() {
            Some(Clip::Scene(s)) if self.mode == PadMode::Scene => {
                let n = self.scene;
                self.edit_kit(|k| k.scenes[n] = s);
                self.message = t("td.pasted_scene").replace("{n}", &(n + 1).to_string());
            }
            Some(Clip::Trig(trig)) if self.mode != PadMode::Scene => self.edit_trig(self.pad, self.step, |g| *g = *trig),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tele_gfx::Canvas;
    use tele_ui::{HostView, MachineUi, PadLight};

    const HOST: HostView = HostView { playing: false, tempo: 120.0, beat: 0.0 };

    /// La UI sola. El hilo de audio sigue vivo: la cola no se llena.
    fn ui() -> (Box<dyn tele_core::Machine>, TeledrumzUi) {
        let (rt, mut ui) = crate::new();
        ui.demo();
        (rt, ui)
    }

    fn draw(ui: &mut TeledrumzUi, w: usize, h: usize) -> Canvas {
        let mut c = Canvas::new(w, h);
        ui.draw_window(&mut c, 26, &HOST);
        c
    }

    fn draw_tile(ui: &mut TeledrumzUi) -> Canvas {
        let (w, h) = crate::TILE_SIZE;
        let mut c = Canvas::new(w as usize + 20, h as usize + 20);
        ui.draw_tile_body(&mut c, Rect { x: 11, y: 31, w: w - 2, h: h - 22 }, &HOST);
        c
    }

    fn mouse(ui: &mut TeledrumzUi, kind: MouseKind, x: i32, y: i32) {
        ui.gui_mouse(MouseEvent { kind, x, y, ..NOWHERE });
    }

    /// El centro de la zona que cumple `f` (la de más arriba).
    fn zone(ui: &TeledrumzUi, f: impl Fn(&Hit) -> bool) -> (i32, i32) {
        let r = ui.gui.hits.iter().rev().find(|h| f(&h.1)).expect("no está esa zona").0;
        (r.cx(), r.y + r.h / 2)
    }

    fn click(ui: &mut TeledrumzUi, f: impl Fn(&Hit) -> bool) {
        let (x, y) = zone(ui, f);
        mouse(ui, MouseKind::Down, x, y);
        mouse(ui, MouseKind::Up, x, y);
    }

    fn key(ui: &mut TeledrumzUi, code: KeyCode) {
        ui.key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn typed(ui: &mut TeledrumzUi, s: &str) {
        s.chars().for_each(|c| key(ui, KeyCode::Char(c)));
    }

    fn commanded(ui: &mut TeledrumzUi, c: char) {
        let m = if cfg!(target_os = "macos") { KeyModifiers::SUPER } else { KeyModifiers::CONTROL };
        ui.key(KeyEvent::new(KeyCode::Char(c), m));
    }

    /// Una pantalla a un tamaño: nada se sale, y todo se puede tocar.
    fn try_screen(screen: usize, w: usize, h: usize) {
        let setup = |ui: &mut TeledrumzUi| {
            match screen {
                0 => {}
                1 => ui.gui.tab = Tab::All,
                2 => ui.mode = PadMode::Scene,
                3 => ui.gui.view = View::Patterns,
                4 => ui.gui.sends = true,
                5 => ui.mode = PadMode::Chrom,
                6 => (ui.mode, ui.hold) = (PadMode::Vel, true),
                _ => ui.toggle_per_track(),
            }
            draw(ui, w, h);
        };
        let (_rt, mut first) = ui();
        setup(&mut first);
        let zones = first.gui.hits.clone();
        for (r, hit) in &zones {
            assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= w as i32 && r.y + r.h <= h as i32, "pantalla {screen} a {w}x{h}: {hit:?} en {r:?} se sale");
        }
        // De las que se repiten (los pasos, los patterns), unas cuantas.
        let kind = |h: &Hit| format!("{h:?}").split(['(', ' ']).next().unwrap_or_default().to_string();
        let mut seen = std::collections::HashMap::new();
        let (mut rt, mut u) = ui();
        setup(&mut u);
        for (i, (r, hit)) in zones.iter().enumerate() {
            let n = seen.entry(kind(hit)).or_insert(0);
            *n += 1;
            if *n > 40 && *n % 37 != 0 {
                continue;
            }
            // Cada una desde donde dejó todo la anterior, y cada tanto de cero.
            if i % 8 == 0 {
                (rt, u) = ui();
                setup(&mut u);
            }
            let (x, y) = (r.cx(), r.y + r.h / 2);
            mouse(&mut u, MouseKind::Down, x, y);
            mouse(&mut u, MouseKind::Move, x + 9, y - 30);
            mouse(&mut u, MouseKind::Up, x + 9, y - 30);
            mouse(&mut u, MouseKind::Wheel(1.0), x, y);
            draw(&mut u, w, h);
        }
        drop(rt);
    }

    #[test]
    fn every_zone_of_every_screen_takes_a_click_a_drag_and_the_wheel() {
        std::thread::scope(|s| {
            for (w, h) in [(1200, 800), (1456, 900), (2200, 1200)] {
                for screens in [[0, 1], [2, 3], [4, 5], [6, 7]] {
                    s.spawn(move || screens.into_iter().for_each(|n| try_screen(n, w, h)));
                }
            }
        });
    }

    #[test]
    fn every_zone_of_the_tile_takes_a_click_a_drag_and_the_wheel() {
        for mode in [PadMode::Play, PadMode::Mute, PadMode::Chrom, PadMode::Scene] {
            let (_rt, mut u) = ui();
            u.mode = mode;
            draw_tile(&mut u);
            let zones = u.gui.hits.clone();
            let (w, h) = crate::TILE_SIZE;
            for (r, hit) in &zones {
                assert!(r.x >= 10 && r.y >= 10 && r.x + r.w <= 10 + w && r.y + r.h <= 10 + h, "{hit:?} se sale: {r:?}");
            }
            for (r, _) in zones {
                let (x, y) = (r.cx(), r.y + r.h / 2);
                for (kind, dy) in [(MouseKind::Down, 0), (MouseKind::Move, -20), (MouseKind::Up, -20), (MouseKind::Wheel(1.0), 0)] {
                    u.gui_tile_mouse(MouseEvent { kind, x, y: y + dy, ..NOWHERE });
                }
                draw_tile(&mut u);
            }
        }
    }

    #[test]
    fn a_pad_is_played_where_it_is_and_a_click_higher_up_is_louder() {
        let (_rt, mut u) = ui();
        draw(&mut u, 1456, 900);
        // El 1, abajo a la izquierda.
        let place = |n: usize| zone(&u, |h| matches!(h, Hit::Pad(p, r) if *p == n && r.h > 40));
        let (first, last) = (place(0), place(15));
        assert!(first.0 < last.0 && first.1 > last.1);
        click(&mut u, |h| matches!(h, Hit::Pad(5, r) if r.h > 40));
        assert_eq!(u.pad, 5);
    }

    #[test]
    fn a_click_puts_a_trig_another_takes_it_out_and_dragging_changes_how_hard_it_is() {
        let (_rt, mut u) = ui();
        draw(&mut u, 1456, 900);
        let at = zone(&u, |h| *h == Hit::Step(0, 1));
        mouse(&mut u, MouseKind::Down, at.0, at.1);
        mouse(&mut u, MouseKind::Up, at.0, at.1);
        assert_eq!(u.trig(0, 1).kind, TrigKind::Hit);
        mouse(&mut u, MouseKind::Down, at.0, at.1);
        mouse(&mut u, MouseKind::Move, at.0, at.1 + 30);
        mouse(&mut u, MouseKind::Up, at.0, at.1 + 30);
        assert_eq!((u.trig(0, 1).kind, u.trig(0, 1).get(Param::Vel)), (TrigKind::Hit, 70));
        mouse(&mut u, MouseKind::Down, at.0, at.1);
        mouse(&mut u, MouseKind::Up, at.0, at.1);
        assert_eq!(u.trig(0, 1).kind, TrigKind::Off);
    }

    #[test]
    fn in_scene_mode_a_knob_of_any_pad_goes_to_the_scene_and_a_side_takes_the_next_one_picked() {
        let (_rt, mut u) = ui();
        key(&mut u, KeyCode::Char('s'));
        draw(&mut u, 1456, 900);
        click(&mut u, |h| matches!(h, Hit::Pad(6, r) if r.h > 40));
        assert_eq!((u.scene, u.pad), (6, 0));
        let was = u.sound().values[Param::S1 as usize];
        u.set_value(Param::S1, was as i32 + 10);
        assert_eq!((u.sound().values[Param::S1 as usize], u.kit().scenes[6].locks[0][Param::S1 as usize]), (was, was + 10));
        click(&mut u, |h| *h == Hit::Arm(true));
        click(&mut u, |h| matches!(h, Hit::Pad(6, r) if r.h > 40));
        assert_eq!((u.kit().sides[1], u.arm), (6, None));
        // Con el fader en B suena lo de la scene; a mitad de camino, la mitad.
        u.set_xfade(127);
        assert_eq!(u.now(0, Param::S1), was + 10);
        u.set_xfade(64);
        assert_eq!(u.now(0, Param::S1), was + 5);
    }

    #[test]
    fn with_a_step_held_a_knob_is_a_p_lock_and_a_double_click_removes_it() {
        let (_rt, mut u) = ui();
        u.step = 8;
        key(&mut u, KeyCode::Char('k'));
        u.set_value(Param::Freq, 50);
        assert_eq!((u.trig(0, 8).locks[Param::Freq as usize], u.sound().values[Param::Freq as usize]), (50, 127));
        draw(&mut u, 1456, 900);
        click(&mut u, |h| *h == Hit::Param(Param::Freq));
        click(&mut u, |h| *h == Hit::Param(Param::Freq));
        assert_eq!(u.trig(0, 8).locks[Param::Freq as usize], NO_LOCK);
    }

    #[test]
    fn a_double_click_on_a_knob_puts_it_on_the_tile_and_it_stays_with_the_kit() {
        let (_rt, mut u) = ui();
        u.assign_macro(4, None);
        u.select_pad(3);
        draw(&mut u, 1456, 900);
        click(&mut u, |h| *h == Hit::Param(Param::Pan));
        click(&mut u, |h| *h == Hit::Param(Param::Pan));
        assert!(matches!(u.gui.menu, Some(Menu { kind: MenuKind::Macro(Param::Pan), cursor: 4, .. })));
        key(&mut u, KeyCode::Enter);
        assert_eq!(u.macros()[4], Some((3, Param::Pan)));
        u.set_surface_knob(4, 127);
        assert_eq!(u.kit().sounds[3].values[Param::Pan as usize], 127);
        // Otro kit tiene las suyas.
        u.choose_kit(1);
        assert_ne!(u.macros()[4], Some((3, Param::Pan)));
        u.choose_kit(0);
        assert_eq!(u.macros()[4], Some((3, Param::Pan)));
    }

    #[test]
    fn a_pattern_goes_to_another_machine_with_its_kit_and_its_samples() {
        let (_a, mut from) = ui();
        let (_b, mut to) = crate::new();
        let wav = wav("copied.wav");
        from.load_into(&wav, 2);
        from.set_param(0, Param::S2, 11);
        for (u, c, at) in [(&mut from, 'c', 0), (&mut to, 'v', 20)] {
            u.toggle_patterns();
            u.gui.cursor = at;
            commanded(u, c);
            assert!(u.gui.notice.is_some_and(|n| n.0 == at && n.1 == (c == 'v')), "se avisa en la celda");
        }
        let kit = to.patterns[20].kit as usize;
        assert!(kit >= 8, "no pisa los de fábrica");
        assert_eq!(to.kits[kit].sounds[0].values[Param::S2 as usize], 11);
        let slot = to.kits[kit].sounds[2].values[Param::Smp as usize] as usize;
        assert!(to.pool[slot - 1].as_ref().is_some_and(|e| e.source.ends_with("copied.wav")));
        // Pegado otra vez, usa el mismo kit.
        assert_eq!(to.paste_pattern(21), Ok(true));
        assert_eq!(to.patterns[21].kit as usize, kit);
    }

    fn wav(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("teledrumz-gui-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        tele_dsp::sample::write_wav(&path, 48_000.0, 1, &[0.5, -0.5, 0.25, -0.25]).unwrap();
        path
    }

    #[test]
    fn the_browser_searches_loads_into_the_pad_and_another_pad_changes_where_it_goes() {
        let file = wav("room kick.wav");
        let (_rt, mut u) = ui();
        u.base_dir = Some(file.parent().unwrap().into());
        key(&mut u, KeyCode::Char('l'));
        typed(&mut u, "kick room");
        draw(&mut u, 1200, 800);
        key(&mut u, KeyCode::Enter);
        assert_eq!(u.sample_of(0).map(|e| e.name()), Some("room kick".into()));
        // Las letras buscan: no son atajos. El pad se elige con el ratón.
        click(&mut u, |h| matches!(h, Hit::Pad(9, r) if r.h > 40));
        key(&mut u, KeyCode::Enter);
        assert!(u.sample_of(9).is_some());
        assert_eq!(u.pool.iter().flatten().count(), 1);
        key(&mut u, KeyCode::Esc);
        key(&mut u, KeyCode::Esc);
        assert!(u.gui.view == View::Main);
        // Soltado sobre un pad, va a ese.
        draw(&mut u, 1456, 900);
        let (x, y) = zone(&u, |h| matches!(h, Hit::Pad(12, r) if r.h > 40));
        mouse(&mut u, MouseKind::Move, x, y);
        u.drop_file(&file);
        assert!(u.sample_of(12).is_some() && u.pad != 12);
    }

    #[test]
    fn undo_brings_back_the_sound_the_steps_and_the_sample() {
        let (_rt, mut u) = ui();
        let snap = u.undo_snapshot().unwrap();
        assert!(!u.undo_changed(&*snap));
        let (kit, pattern) = (Arc::clone(&u.kits[0]), Arc::clone(&u.patterns[0]));
        u.load_into(&wav("undo.wav"), 1);
        u.set_trig(4, 2, true);
        u.set_mute(3, true);
        assert!(u.undo_changed(&*snap) && u.undo_cost(&*snap) > 0);
        u.undo_restore(snap);
        assert!(Arc::ptr_eq(&kit, &u.kits[0]) && Arc::ptr_eq(&pattern, &u.patterns[0]) && !u.mutes[3] && u.pool[0].is_none());
    }

    #[test]
    fn own_sounds_are_saved_listed_and_deleted_and_the_sample_stays_with_the_pad() {
        let (_rt, mut u) = ui();
        let path = std::env::temp_dir().join(format!("teledrumz-own-{}", std::process::id())).join("x.presets");
        u.presets_at(path);
        u.load_into(&wav("mine.wav"), 0);
        u.set_param(0, Param::S2, 33);
        u.save_preset("my kick").unwrap();
        u.select_pad(7);
        let i = u.preset_names().iter().position(|n| n.1 == "my kick").unwrap();
        u.load_preset(i);
        assert_eq!((u.sound().name.as_str(), u.value(Param::S2), u.value(Param::Smp)), ("my kick", 33, 0));
        u.delete_preset("my kick").unwrap();
        assert!(!u.preset_names().iter().any(|n| n.1 == "my kick"));
    }

    #[test]
    fn the_surface_has_the_pads_on_the_left_and_levels_steps_or_scenes() {
        let (_rt, mut u) = ui();
        // 8×5: la fila de abajo a la izquierda es el pad 1.
        u.surface_steps_pad(1, 4, 8, 5);
        assert_eq!(u.pad, 1);
        u.surface_steps_pad(0, 1, 8, 5);
        assert_eq!(u.pad, 12);
        // A la derecha, las fuerzas: abajo la más suave.
        u.surface_steps_pad(7, 1, 8, 5);
        assert_eq!(u.vel, 127);
        let lit = u.surface_steps(8, 5).iter().enumerate().filter(|p| p.1.light == PadLight::On).map(|p| p.0).collect::<Vec<_>>();
        assert!(lit.contains(&15) && lit.contains(&8), "{lit:?}");
        // CLIP/DEV. VIEW: los pasos del pad elegido.
        u.surface_next_mode();
        u.select_pad(0);
        let was = u.trig(0, 1).kind;
        u.surface_steps_pad(5, 1, 8, 5);
        assert_ne!(u.trig(0, 1).kind, was);
        // DEV. ON/OFF: los pads son mutes.
        u.surface_next_mutes();
        u.surface_steps_pad(2, 4, 8, 5);
        assert!(u.mutes[2]);
        assert_eq!(u.surface_steps(8, 5)[4 * 8 + 2].light, PadLight::Off);
        u.surface_next_mutes();
        // A|B: las scenes, para el lado elegido.
        u.surface_next_side();
        u.surface_next_side();
        assert_eq!(u.surface_side(), Some(true));
        u.surface_steps_pad(3, 4, 8, 5);
        assert_eq!((u.kit().sides[1], u.surface_side()), (3, None));
        u.surface_fader(127);
        assert_eq!(u.xfade, 127);
    }

    #[test]
    fn the_tile_picks_a_bank_and_then_a_pattern_with_its_pads() {
        let (_rt, mut u) = ui();
        draw_tile(&mut u);
        for want in [Hit::Tile(TileHit::Bank), Hit::Tile(TileHit::Pick(2)), Hit::Tile(TileHit::Pick(4))] {
            let (x, y) = zone(&u, |h| *h == want);
            for kind in [MouseKind::Down, MouseKind::Up] {
                u.gui_tile_mouse(MouseEvent { kind, x, y, ..NOWHERE });
            }
            draw_tile(&mut u);
        }
        assert_eq!((u.pattern_index(), u.gui.tile.pick), (2 * BANK + 4, None));
    }
}
