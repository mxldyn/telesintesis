//! La ventana de telefemme: el estado de la pantalla y lo que hacen el ratón
//! y el teclado. El dibujo está en `draw` (el sonido) y en `seq` (la
//! secuencia y los patterns).

use crate::model::*;
use crate::seq::RollDrag;
use crate::ui::{Clip, Holder, TelefemmeUi};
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
    /// Traer lo de un Digitone.
    Import,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Tab {
    #[default]
    Step,
    Roll,
    All,
}

/// Un canal MIDI en la lista y en su botón.
pub(crate) fn channel_label(channel: u8) -> String {
    if channel == 0 { "off".into() } else { channel.to_string() }
}

/// Una lista abierta.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MenuKind {
    Presets,
    /// Destino de un LFO.
    Dest(usize),
    Scale,
    /// Condición A:B del paso.
    Ratio,
    /// El canal MIDI de la pista.
    Channel,
    /// Qué perilla de la miniatura mueve un parámetro de la pista.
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
    ClearTrack(usize),
    ClearPattern(usize),
    Init(usize),
    DeletePreset(String),
    /// Traer patterns encima de tantos que tienen algo.
    Import(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Hit {
    Track(usize),
    Level(usize, Rect),
    Mute(usize),
    Pattern(usize),
    PatternStep(i32),
    Patterns,
    KeysMode,
    /// Una perilla, o un número que se arrastra.
    Param(Param),
    /// Un punto de un dibujo: qué mueve a lo ancho y a lo alto.
    Point(Option<Param>, Option<Param>),
    Set(Param, u8),
    Flip(Param),
    More,
    Lfo(usize),
    Open(MenuKind, Rect),
    MenuItem(usize),
    /// El resto de una hoja abierta: el clic no pasa a lo que tapa.
    Sheet,
    SendKnob(Send),
    SendFlip(Send),
    SendsEdit,
    Init,
    Save,
    Tab(Tab),
    Rotate(bool),
    Length,
    Speed,
    PerTrack,
    Master,
    Change,
    Follow,
    Double,
    Clear,
    Page(usize),
    Step(usize, usize),
    AddNote,
    /// Nota del paso y qué número suyo: nota, velocity, largo o microtiming.
    NoteField(usize, usize),
    NoteRemove(usize),
    /// Un valor del paso con el cursor, aunque no esté tomado.
    StepParam(Param),
    StepSet(Param, u8),
    Cond(u8),
    Lock(Param),
    Hold,
    Piano(u8),
    Fold,
    Rec,
    Quantize,
    Octave(i32),
    Roll,
    Velocity,
    RollSelect(bool),
    PatternCell(usize),
    Rename,
    Fill,
    Import,
    Dn(crate::dnview::DnHit),
    /// Lo que sólo está en la miniatura.
    Tile(crate::tile::TileHit),
}

#[derive(Clone)]
pub(crate) enum Drag {
    /// Uno o dos valores que siguen al ratón: el parámetro, desde qué valor y
    /// cuántos valores por píxel.
    Values { x: i32, y: i32, across: Option<(Param, i32, f32)>, up: Option<(Param, i32, f32)>, step: bool },
    Send(Send, i32, i32, i32),
    Level(usize, Rect),
    LevelKnob(usize, i32, i32, i32),
    /// Una perilla de la miniatura: cuál, desde dónde y desde qué valor.
    Macro(usize, i32, i32, i32),
    /// Poner (o sacar) trigs en lo que se cruza.
    Paint(usize, bool, usize),
    Length(i32, i32),
    Speed(i32),
    Note { i: usize, field: usize, y: i32, from: i32 },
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
    pub lfo: usize,
    /// La segunda página del motor: desplazamientos, teclado y demoras.
    pub more: bool,
    pub sends: bool,
    pub menu: Option<Menu>,
    pub naming: Option<(Naming, String)>,
    pub ask: Option<Ask>,
    /// La página de la secuencia a la vista, y si sigue a lo que suena.
    pub page: usize,
    pub follow: bool,
    /// Sólo las notas de la escala.
    pub fold: bool,
    pub keys_mode: bool,
    /// El roll: la nota de arriba, si elige en vez de dibujar, lo elegido y
    /// el largo de la última nota.
    pub roll_top: i32,
    pub select: bool,
    pub chosen: Vec<(usize, u8)>,
    pub last_len: f32,
    pub cursor: usize,
    pub midi_chip: Rect,
    /// Notas grabándose: pista, nota, pattern y paso.
    pub takes: Vec<(usize, u8, usize, usize)>,
    pub surface_at: (usize, usize),
    /// Las columnas y filas de la superficie que pidió los pads, y cuándo: su
    /// marco se ve mientras está conectada.
    /// El pattern que se acaba de copiar o de pegar (`true`), para avisarlo
    /// en su celda.
    pub(crate) notice: Option<(usize, bool, Instant)>,
    /// Los pads de la superficie son los mutes de las pistas.
    pub(crate) pads_mutes: bool,
    pub surface_seen: std::cell::Cell<Option<(usize, usize, Instant)>>,
    /// Lo que un trackpad todavía no movió.
    pub rest: f32,
    /// La onda que se dibuja junto al algoritmo, con los valores de los que salió.
    pub wave: Option<(Values, Vec<f32>)>,
    pub tile: crate::tile::Tile,
    pub dn: crate::dnview::DnView,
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
            lfo: 0,
            more: false,
            sends: false,
            menu: None,
            naming: None,
            ask: None,
            page: 0,
            follow: true,
            fold: false,
            keys_mode: false,
            roll_top: 84,
            select: false,
            chosen: Vec::new(),
            last_len: 1.0,
            cursor: 0,
            midi_chip: Rect::default(),
            takes: Vec::new(),
            surface_at: (0, 0),
            notice: None,
            pads_mutes: false,
            surface_seen: Default::default(),
            rest: 0.0,
            wave: None,
            tile: crate::tile::Tile::default(),
            dn: crate::dnview::DnView::default(),
        }
    }
}

impl Gui {
    pub(crate) fn captures_keys(&self) -> bool {
        self.naming.is_some() || self.view == View::Import
    }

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

impl TelefemmeUi {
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

    /// Desde qué banco y pattern muestran los pads. El último banco puede
    /// quedar primero, con las filas que siguen apagadas.
    pub(crate) fn surface_window(&self, cols: usize) -> (usize, usize) {
        let (bank, col) = self.gui.surface_at;
        (bank.min(PATTERNS / BANK - 1), col.min(BANK.saturating_sub(cols)))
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
            MenuKind::Dest(n) => lfo_dests(n).map(|v| Param::show(Param::Dst3, v)).collect(),
            MenuKind::Scale => std::iter::once(t("tf.chromatic").to_string())
                .chain((0..12).flat_map(|k| tele_seq::SCALES.iter().map(move |s| format!("{} {}", tele_seq::KEY_NAMES[k], s.0).to_lowercase())))
                .collect(),
            MenuKind::Ratio => tele_seq::cond_ratios().map(|(_, a, b)| format!("{a}:{b}")).collect(),
            MenuKind::Channel => (0..=CHANNELS).map(channel_label).collect(),
            MenuKind::Macro(_) => (0..MACROS)
                .map(|k| match self.macros()[k] {
                    Some((track, p)) => format!("{}  t{} {}", macro_name(k), track + 1, p.full_label()),
                    None => format!("{}  {}", macro_name(k), t("tt.macro_free")),
                })
                .chain([t("tt.macro_reset").to_string()])
                .collect(),
        }
    }

    /// El renglón de lo que está puesto.
    fn menu_current(&self, kind: MenuKind) -> usize {
        match kind {
            MenuKind::Presets => self.preset_names().iter().position(|n| n.1 == self.tr().name.as_str()).map_or(0, |i| i + 1),
            MenuKind::Dest(n) => lfo_dests(n).position(|v| v == self.value(ALL_PARAMS[lfo(n, LFO_DEST)])).unwrap_or(0),
            MenuKind::Scale if self.key == 0 => 0,
            MenuKind::Scale => 1 + (self.key as usize - 1) * tele_seq::SCALES.len() + self.scale as usize,
            MenuKind::Ratio => tele_seq::cond_ratios().position(|r| r.0 == self.step_value(Param::Cond)).unwrap_or(0),
            MenuKind::Channel => self.channels[self.track] as usize,
            // La que ya lo tiene, o la primera libre.
            MenuKind::Macro(p) => self.macro_of(p).or(self.macros().iter().position(Option::is_none)).unwrap_or(0),
        }
    }

    fn menu_pick(&mut self, kind: MenuKind, i: usize) {
        self.gui.menu = None;
        match kind {
            MenuKind::Presets if i == 0 => self.start_save(),
            MenuKind::Presets => self.load_preset(self.track, i - 1),
            MenuKind::Dest(n) => {
                if let Some(v) = lfo_dests(n).nth(i) {
                    self.set_value(ALL_PARAMS[lfo(n, LFO_DEST)], v as i32);
                }
            }
            MenuKind::Scale => {
                (self.key, self.scale) = match i.checked_sub(1) {
                    None => (0, 0),
                    Some(k) => ((k / tele_seq::SCALES.len()) as u8 + 1, (k % tele_seq::SCALES.len()) as u8),
                }
            }
            MenuKind::Ratio => {
                if let Some((code, ..)) = tele_seq::cond_ratios().nth(i) {
                    self.set_lock(self.track, self.step, Param::Cond, code);
                }
            }
            MenuKind::Channel => self.set_channel(self.track, i as i32),
            MenuKind::Macro(p) if i >= MACROS => self.reset_value(p),
            MenuKind::Macro(p) => {
                // En la que ya lo tiene, lo suelta.
                let to = Some((self.track, p));
                self.assign_macro(i, if self.macros()[i] == to { None } else { to });
            }
        }
    }

    fn start_save(&mut self) {
        // Uno de fábrica se guarda con otro nombre: el suyo queda como está.
        let name = self.tr().name.as_str().to_string();
        let taken = self.factory.iter().any(|p| p.name == name);
        self.gui.naming = Some((Naming::Preset, if taken { format!("{name} 2") } else { name }));
    }

    fn confirm(&mut self, ask: Ask) {
        match ask {
            Ask::ClearTrack(track) => self.clear_track(track),
            Ask::ClearPattern(id) => self.put_pattern(id, Arc::new(crate::presets::default_pattern())),
            Ask::Init(track) => {
                self.select_track(track);
                self.init_sound();
            }
            Ask::Import(_) => self.dn_patterns(),
            Ask::DeletePreset(name) => {
                if let Err(e) = self.delete_preset(&name) {
                    self.message = e;
                }
            }
        }
    }

    /// La pregunta que espera respuesta, para el pie.
    pub(crate) fn ask_text(&self) -> Option<String> {
        let what = match self.gui.ask.as_ref()? {
            Ask::ClearTrack(track) => format!("{} t{}", t("tf.ask_clear"), track + 1),
            Ask::ClearPattern(id) => format!("{} {}", t("tf.ask_pattern"), pattern_name(*id)),
            Ask::Init(track) => format!("{} t{}", t("tf.ask_init"), track + 1),
            Ask::Import(n) => t("tf.ask_import").replace("{n}", &n.to_string()),
            Ask::DeletePreset(name) => format!("{} «{name}»", t("tf.ask_preset")),
        };
        Some(format!("{what} · {}", t("tf.ask_keys")))
    }

    fn show_tab(&mut self, tab: Tab) {
        self.gui.tab = tab;
        self.gui.chosen.clear();
        self.show_notes();
    }

    /// Lleva el roll a donde están las notas de la pista.
    pub(crate) fn show_notes(&mut self) {
        let base = self.tr().values[Param::Note as usize];
        let notes = self.tr().trigs.iter().flat_map(|t| t.notes()).map(|e| if e.note == NO_LOCK { base } else { e.note });
        let (low, high) = notes.fold((127, 0), |(a, b), n| (n.min(a), n.max(b)));
        let middle = if low > high { base as i32 } else { (low as i32 + high as i32) / 2 };
        // Entran unas dos octavas: el medio, al medio.
        self.gui.roll_top = (middle + 12).clamp(23, 127);
    }

    // ---------- el paso con el cursor ----------

    pub(crate) fn step_value(&self, p: Param) -> u8 {
        crate::synth::resolve(&self.tr().values, &self.trig(self.track, self.step).locks, p)
    }

    /// Lleva el cursor a un paso, y la página con él.
    pub(crate) fn go_step(&mut self, step: usize) {
        self.step = step.min(self.length(self.track) - 1);
        self.gui.page = self.step / PAGE;
    }

    /// Cuántos pasos entran a la vista, y desde cuál.
    pub(crate) fn window(&self) -> (usize, usize) {
        (self.gui.page / 2 * 2 * PAGE, 2 * PAGE)
    }

    fn note_field(&self, i: usize, field: usize) -> i32 {
        let Some(ev) = self.trig(self.track, self.step).notes().get(i) else { return 0 };
        let pick = |v: u8, p: Param| if v == NO_LOCK { self.tr().values[p as usize] } else { v } as i32;
        match field {
            0 => pick(ev.note, Param::Note),
            1 => pick(ev.vel, Param::Vel),
            2 => pick(ev.len, Param::Len),
            _ => ev.micro as i32,
        }
    }

    fn set_note_field(&mut self, i: usize, field: usize, v: i32) {
        self.edit_trig(self.track, self.step, |t| {
            if i >= t.count as usize {
                return;
            }
            let ev = &mut t.notes[i];
            match field {
                0 => ev.note = v.clamp(0, 127) as u8,
                1 => ev.vel = v.clamp(1, 127) as u8,
                2 => ev.len = v.clamp(1, LEN_INF as i32) as u8,
                _ => ev.micro = v.clamp(-MICRO_MAX as i32, MICRO_MAX as i32) as i8,
            }
        });
    }

    /// Un clic en una condición: la pone; en la puesta, la da vuelta.
    fn press_cond(&mut self, code: u8) {
        let now = self.step_value(Param::Cond);
        let other = match code {
            COND_LAST => COND_NOT_LAST,
            0 => 0,
            c => c + 1,
        };
        self.set_lock(self.track, self.step, Param::Cond, if now == code { other } else { code });
    }

    // ---------- ratón ----------

    /// Agarra un parámetro: con `step`, el del paso con el cursor.
    fn grab(&mut self, p: Param, e: MouseEvent, step: bool) {
        let v = if step { self.step_value(p) } else { self.value(p) } as i32;
        let k = per_pixel(p);
        self.gui.param = (!step).then_some(p);
        self.gui.drag = Some(Drag::Values { x: e.x, y: e.y, across: Some((p, v, k)), up: Some((p, v, k)), step });
    }

    fn change(&mut self, p: Param, v: i32, step: bool) {
        if step {
            self.set_lock(self.track, self.step, p, p.clamp(v));
        } else {
            self.set_value(p, v);
        }
    }

    pub(crate) fn drag_to(&mut self, e: MouseEvent) {
        let Some(drag) = self.gui.drag.clone() else { return };
        match drag {
            Drag::Values { x, y, across, up, step } => {
                // Fino con el modificador: un cuarto.
                let fine = if e.command { 0.25 } else { 1.0 };
                let (dx, dy) = ((e.x - x) as f32 * fine, (y - e.y) as f32 * fine);
                match (across, up) {
                    (Some((p, v, k)), Some((q, ..))) if p == q => self.change(p, v + ((dx + dy) * k).round() as i32, step),
                    _ => {
                        if let Some((p, v, k)) = across {
                            self.change(p, v + (dx * k).round() as i32, step);
                        }
                        if let Some((p, v, k)) = up {
                            self.change(p, v + (dy * k).round() as i32, step);
                        }
                    }
                }
            }
            Drag::Send(s, x, y, v) => self.set_send(s, v + e.x - x + y - e.y),
            Drag::Level(track, r) => self.set_level(track, ((e.x - r.x) * 127 + r.w / 2) / r.w.max(1)),
            Drag::Macro(k, x, y, v) => {
                if let Some((_, p)) = self.macros()[k] {
                    let rate = per_pixel(p) * if e.command { 0.25 } else { 1.0 };
                    self.set_macro(k, v + ((e.x - x + y - e.y) as f32 * rate).round() as i32);
                }
            }
            Drag::LevelKnob(track, x, y, v) => self.set_level(track, v + e.x - x + y - e.y),
            Drag::Paint(track, on, last) => {
                if let Some(Hit::Step(of, step)) = self.gui.hit(e.x, e.y)
                    && of == track
                    && step != last
                {
                    self.set_trig(track, step, on);
                    self.gui.drag = Some(Drag::Paint(track, on, step));
                }
            }
            Drag::Length(x, from) => self.set_length(self.track, from + (e.x - x) / 6),
            Drag::Speed(y) => {
                let by = (y - e.y) / NOTCH;
                if by != 0 {
                    self.nudge_speed(self.track, by);
                    self.gui.drag = Some(Drag::Speed(y - by * NOTCH));
                }
            }
            Drag::Note { i, field, y, from } => self.set_note_field(i, field, from + (y - e.y) / if field == 0 { 4 } else { 1 }),
            Drag::Piano => {
                if let Some(Hit::Piano(note)) = self.gui.hit(e.x, e.y)
                    && !self.held.iter().any(|h| h.0 == Holder::Mouse && h.2 == note)
                {
                    self.lift(Holder::Mouse);
                    self.press(Holder::Mouse, note);
                }
            }
            Drag::Roll(d) => self.roll_drag(d, e),
            Drag::Velocity => self.roll_velocity(e.x, e.y),
        }
    }

    pub(crate) fn gui_mouse(&mut self, e: MouseEvent) {
        self.poll();
        let hit = self.gui.hit(e.x, e.y);
        match e.kind {
            MouseKind::Move => self.drag_to(e),
            MouseKind::Up => {
                if let Some(Drag::Roll(d)) = self.gui.drag.take() {
                    self.roll_drop(d, e);
                }
                self.lift(Holder::Mouse);
                // Lo que se escuchó con ⌥ dura lo que el clic.
                while self.held.iter().any(|h| matches!(h.0, Holder::Pad(100..))) {
                    let who = self.held.iter().find(|h| matches!(h.0, Holder::Pad(100..))).map(|h| h.0);
                    who.map(|w| self.lift(w));
                }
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

    fn press_hit(&mut self, hit: Hit, e: MouseEvent, twice: bool) {
        match hit {
            Hit::Track(t) if e.command => self.set_mute(t, !self.mutes[t]),
            Hit::Track(t) => self.select_track(t),
            Hit::Mute(t) => self.set_mute(t, !self.mutes[t]),
            Hit::Level(t, _) if twice => self.set_level(t, DEFAULT_LEVEL as i32),
            // En la miniatura es una perilla: no hay riel que seguir.
            Hit::Level(t, Rect { w: 0, .. }) => self.gui.drag = Some(Drag::LevelKnob(t, e.x, e.y, self.pat().tracks[t].level as i32)),
            Hit::Level(t, r) => {
                self.select_track(t);
                self.gui.drag = Some(Drag::Level(t, r));
                self.drag_to(e);
            }
            Hit::Pattern(n) => self.select_pattern(self.pattern_index() / BANK * BANK + n),
            Hit::PatternStep(by) => self.step_pattern(by),
            Hit::Patterns => self.toggle_patterns(),
            Hit::KeysMode => self.set_keys_mode(!self.gui.keys_mode),
            // Dos clics: sacan el lock del paso tomado o, sin él, abren la
            // lista que lo asigna a una perilla de la miniatura.
            Hit::Param(p) if twice && self.hold && p.lockable() => self.reset_value(p),
            Hit::Param(p) if twice => {
                self.gui.drag = None;
                self.open_menu(MenuKind::Macro(p), Rect { x: e.x, y: e.y - 8, w: 0, h: 0 });
            }
            Hit::Param(p) => self.grab(p, e, false),
            Hit::Point(across, up) => {
                if twice {
                    for p in [across, up].into_iter().flatten() {
                        self.reset_value(p);
                    }
                    return;
                }
                let take = |s: &Self, p: Param| (p, s.value(p) as i32, if p.max() as i32 > DETENTS { 1.5 } else { 1.0 / NOTCH as f32 });
                let (across, up) = (across.map(|p| take(self, p)), up.map(|p| take(self, p)));
                self.gui.param = across.or(up).map(|p| p.0);
                self.gui.drag = Some(Drag::Values { x: e.x, y: e.y, across, up, step: false });
            }
            Hit::Set(p, v) => {
                self.gui.param = Some(p);
                self.set_value(p, v as i32);
            }
            Hit::Flip(p) => self.set_value(p, (self.value(p) as i32 + 1) % (p.max() as i32 + 1)),
            Hit::More => self.gui.more = !self.gui.more,
            Hit::Lfo(n) => self.gui.lfo = n,
            Hit::Open(kind, at) => self.open_menu(kind, at),
            Hit::MenuItem(_) | Hit::Sheet => {}
            Hit::SendKnob(s) if twice => self.set_send(s, s.default_value() as i32),
            Hit::SendKnob(s) => self.gui.drag = Some(Drag::Send(s, e.x, e.y, self.pat().sends[s as usize] as i32)),
            Hit::SendFlip(s) => self.set_send(s, if self.pat().sends[s as usize] >= 64 { 0 } else { 127 }),
            Hit::SendsEdit => self.gui.sends = true,
            Hit::Init => self.gui.ask = Some(Ask::Init(self.track)),
            Hit::Save => match self.gui.naming.take() {
                Some((Naming::Preset, name)) => self.finish_naming(Naming::Preset, name),
                _ => self.start_save(),
            },
            Hit::Tab(tab) => self.show_tab(tab),
            Hit::Rotate(right) => self.rotate(self.track, right),
            Hit::Length => self.gui.drag = Some(Drag::Length(e.x, self.length(self.track) as i32)),
            Hit::Speed => self.gui.drag = Some(Drag::Speed(e.y)),
            Hit::PerTrack => self.toggle_per_track(),
            Hit::Master | Hit::Change => self.wheel(Some(hit), 1, 1, e),
            Hit::Follow => self.gui.follow = !self.gui.follow,
            Hit::Double => self.double(self.track),
            Hit::Clear => self.gui.ask = Some(Ask::ClearTrack(self.track)),
            Hit::Page(n) => (self.gui.page, self.gui.follow) = (n, false),
            Hit::Step(track, step) => {
                self.select_track(track);
                self.step = step;
                if e.alt {
                    self.audition(track, step);
                } else if e.shift {
                    self.toggle_lock_trig(track, step);
                } else if !e.command {
                    let on = self.trig(track, step).kind != TrigKind::Note;
                    self.set_trig(track, step, on);
                    self.gui.drag = Some(Drag::Paint(track, on, step));
                }
            }
            Hit::AddNote => self.add_note(),
            Hit::NoteField(i, field) => self.gui.drag = Some(Drag::Note { i, field, y: e.y, from: self.note_field(i, field) }),
            Hit::NoteRemove(i) => self.edit_trig(self.track, self.step, |t| t.remove(i)),
            Hit::StepParam(p) if twice => self.edit_trig(self.track, self.step, |t| t.locks[p as usize] = NO_LOCK),
            Hit::StepParam(p) => self.grab(p, e, true),
            Hit::StepSet(p, v) => self.set_lock(self.track, self.step, p, v),
            Hit::Cond(code) => self.press_cond(code),
            Hit::Lock(p) if twice => self.edit_trig(self.track, self.step, |t| t.locks[p as usize] = NO_LOCK),
            Hit::Lock(p) => {
                self.grab(p, e, true);
                self.gui.param = Some(p);
            }
            Hit::Hold => self.toggle_hold(),
            Hit::Piano(note) => {
                self.press(Holder::Mouse, note);
                self.gui.drag = Some(Drag::Piano);
            }
            Hit::Fold => self.gui.fold = !self.gui.fold,
            Hit::Rec => self.set_rec(!self.rec),
            Hit::Quantize => self.quantize = !self.quantize,
            Hit::Octave(by) => self.shift_octave(by),
            Hit::Roll => self.roll_press(e),
            Hit::Velocity => {
                self.gui.drag = Some(Drag::Velocity);
                self.roll_velocity(e.x, e.y);
            }
            Hit::RollSelect(on) => {
                self.gui.select = on;
                self.gui.chosen.clear();
            }
            Hit::PatternCell(id) => {
                self.gui.cursor = id;
                if !e.command {
                    self.select_pattern(id);
                }
            }
            Hit::Rename => {
                let id = self.gui.cursor;
                self.gui.naming = Some((Naming::Pattern(id), self.patterns[id].name.as_str().into()));
            }
            Hit::Fill => self.set_fill(!self.fill),
            Hit::Import => self.open_import(),
            Hit::Dn(h) => self.dn_hit(h, twice),
            Hit::Tile(h) => self.tile_hit(h, e, twice),
        }
    }

    fn add_note(&mut self) {
        let base = self.tr().values[Param::Note as usize];
        self.edit_trig(self.track, self.step, |t| {
            // Una tercera arriba de la más alta; la primera sigue a la pista.
            let top = t.notes().iter().map(|n| if n.note == NO_LOCK { base } else { n.note }).max();
            t.add(top.map_or(NoteEv::FOLLOW, |n| NoteEv::new(n.saturating_add(4))));
        });
    }

    /// La rueda: `d` es para valores (sigue al gesto) y `by`, para desplazar.
    fn wheel(&mut self, hit: Option<Hit>, d: i32, by: i32, e: MouseEvent) {
        if let Some(m) = &mut self.gui.menu {
            m.scroll = (m.scroll as i32 - by).max(0) as usize;
            return;
        }
        if self.gui.view == View::Import {
            return self.dn_wheel(hit, by);
        }
        match hit {
            Some(Hit::Param(p) | Hit::Point(Some(p), _) | Hit::Point(None, Some(p)) | Hit::Set(p, _) | Hit::Flip(p)) => {
                self.gui.param = Some(p);
                self.nudge(p, d);
            }
            Some(Hit::SendKnob(s)) => self.set_send(s, self.pat().sends[s as usize] as i32 + d),
            Some(Hit::Tile(crate::tile::TileHit::Knob(k))) => {
                self.touch_macro(k);
                self.nudge_macro(k, d);
            }
            Some(Hit::Open(MenuKind::Dest(n), _)) => self.nudge(ALL_PARAMS[lfo(n, LFO_DEST)], d),
            Some(Hit::Level(t, _) | Hit::Track(t)) => self.set_level(t, self.pat().tracks[t].level as i32 + d * if e.command { 1 } else { 3 }),
            Some(Hit::Open(MenuKind::Channel, _)) => self.set_channel(self.track, self.channels[self.track] as i32 + d),
            Some(Hit::Length) => self.set_length(self.track, self.length(self.track) as i32 + d),
            Some(Hit::Speed) => self.nudge_speed(self.track, d),
            // 0 = las pistas nunca vuelven juntas.
            Some(Hit::Master) => self.edit_pattern(|p| p.length = (p.length as i32 + d * if e.command { 1 } else { PAGE as i32 }).rem_euclid(STEPS as i32 + 1) as u8),
            Some(Hit::Change) => self.edit_pattern(|p| p.change = (p.change as i32 + d).rem_euclid(CHANGES.len() as i32) as u8),
            Some(Hit::NoteField(i, field)) => self.set_note_field(i, field, self.note_field(i, field) + d),
            Some(Hit::StepParam(p)) => self.set_lock(self.track, self.step, p, p.clamp(self.step_value(p) as i32 + d)),
            Some(Hit::Lock(p)) => self.set_lock(self.track, self.step, p, p.clamp(self.step_value(p) as i32 + d)),
            Some(Hit::Roll) => self.gui.roll_top = (self.gui.roll_top + by * 2).clamp(11, 127),
            Some(Hit::Piano(_) | Hit::Octave(_)) => self.shift_octave(d),
            _ => {}
        }
    }

    /// El trackpad mueve una perilla lo mismo que arrastrarla.
    pub(crate) fn gui_scroll(&mut self, x: i32, y: i32, px: f32) -> bool {
        if self.gui.menu.is_some() {
            return false;
        }
        let (p, step) = match self.gui.hit(x, y) {
            Some(Hit::Param(p)) => (p, false),
            Some(Hit::StepParam(p) | Hit::Lock(p)) => (p, true),
            Some(Hit::Tile(crate::tile::TileHit::Knob(k))) => {
                if let Some((_, p)) = self.macros()[k] {
                    let whole = self.take_scroll(px, per_pixel(p));
                    self.touch_macro(k);
                    self.nudge_macro(k, whole);
                }
                return true;
            }
            Some(Hit::SendKnob(s)) => {
                let whole = self.take_scroll(px, 1.0);
                self.set_send(s, self.pat().sends[s as usize] as i32 + whole);
                return true;
            }
            _ => return false,
        };
        let whole = self.take_scroll(px, per_pixel(p));
        if whole != 0 {
            if step {
                self.set_lock(self.track, self.step, p, p.clamp(self.step_value(p) as i32 + whole));
            } else {
                self.gui.param = Some(p);
                self.nudge(p, whole);
            }
        }
        true
    }

    /// Los valores enteros que ya juntó un desplazamiento.
    pub(crate) fn take_scroll(&mut self, px: f32, rate: f32) -> i32 {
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
        if self.hold {
            self.step = self.step.min(self.length(self.track) - 1);
        }
    }

    pub(crate) fn turn_page(&mut self, by: i32) {
        let pages = self.length(self.track).div_ceil(PAGE) as i32;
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
    pub(crate) fn caps_lock(&mut self, kind: KeyEventKind) {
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
                let own = m.cursor.checked_sub(1 + self.factory.len()).and_then(|i| self.own.get(i));
                match own {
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
        if self.gui.view == View::Import {
            return self.dn_key(key);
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
        if self.play_key(&key) {
            return true;
        }
        if self.gui.view == View::Patterns {
            return self.patterns_key(key.code);
        }
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let roll = self.gui.tab == Tab::Roll && !self.gui.chosen.is_empty();
        match key.code {
            KeyCode::Tab => self.toggle_patterns(),
            KeyCode::Left | KeyCode::Right => {
                let by = if key.code == KeyCode::Right { 1 } else { -1 };
                if alt && shift {
                    self.rotate(self.track, by > 0);
                } else if roll && !alt {
                    self.move_chosen(by, 0, false);
                } else if alt {
                    let len = self.length(self.track) as i32;
                    self.go_step((self.step as i32 + by).rem_euclid(len) as usize);
                } else {
                    self.select_track((self.track as i32 + by).clamp(0, TRACKS as i32 - 1) as usize);
                }
            }
            KeyCode::Up | KeyCode::Down => {
                let by = if key.code == KeyCode::Up { 1 } else { -1 };
                if roll {
                    self.move_chosen(0, if shift { by * 12 } else { by }, false);
                } else if let Some(p) = self.gui.param {
                    self.nudge(p, if shift { by * 8 } else { by });
                } else {
                    return false;
                }
            }
            KeyCode::Enter if shift => {
                let on = self.trig(self.track, self.step).kind != TrigKind::Note;
                self.set_trig(self.track, self.step, on);
            }
            KeyCode::Enter => self.restart(),
            KeyCode::Backspace | KeyCode::Delete => {
                if roll {
                    self.delete_chosen();
                } else if let Some(p) = self.gui.param.filter(|&p| self.trig(self.track, self.step).locks[p as usize] != NO_LOCK) {
                    self.clear_lock(p);
                } else {
                    self.set_trig(self.track, self.step, false);
                }
            }
            KeyCode::Esc => {
                // De a una cosa: las notas elegidas, el paso, la perilla.
                if !self.gui.chosen.is_empty() {
                    self.gui.chosen.clear();
                } else if self.hold {
                    self.hold = false;
                } else if self.gui.param.take().is_none() {
                    return false;
                }
            }
            KeyCode::Char('{') => self.step_pattern(-1),
            KeyCode::Char('}') => self.step_pattern(1),
            KeyCode::Char('[') => self.turn_page(-1),
            KeyCode::Char(']') => self.turn_page(1),
            KeyCode::Char('v') => {
                self.show_tab(match self.gui.tab {
                    Tab::Step => Tab::Roll,
                    Tab::Roll => Tab::All,
                    Tab::All => Tab::Step,
                });
            }
            KeyCode::Char('k') => self.toggle_hold(),
            KeyCode::Char('j') => self.toggle_lock_trig(self.track, self.step),
            KeyCode::Char('m') => self.set_mute(self.track, !self.mutes[self.track]),
            KeyCode::Char('l') => {
                let at = self.gui.hits.iter().find(|h| matches!(h.1, Hit::Open(MenuKind::Presets, _))).map_or(Rect::default(), |h| h.0);
                self.open_menu(MenuKind::Presets, at);
            }
            KeyCode::Char('f') => self.gui.follow = !self.gui.follow,
            KeyCode::Char('i') => self.open_import(),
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
            KeyCode::Char('n') => self.press_hit(Hit::Rename, MouseEvent { x: 0, y: 0, kind: MouseKind::Down, command: false, shift: false, alt: false }, false),
            KeyCode::Char('i') => self.open_import(),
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
            return true;
        }
        let clip = if self.gui.tab == Tab::Roll && !self.gui.chosen.is_empty() {
            Clip::Notes(self.chosen_notes())
        } else {
            Clip::Trig(Box::new(*self.trig(self.track, self.step)))
        };
        self.message = t(match clip {
            Clip::Trig(_) => "tf.copied_step",
            Clip::Notes(_) => "tf.copied_notes",
        })
        .into();
        self.clip = Some(clip);
        true
    }

    fn paste(&mut self) -> bool {
        if self.gui.view == View::Patterns {
            let Some(p) = crate::ui::COPIED.with_borrow(Clone::clone) else {
                self.message = t("tt.paste_none").into();
                return true;
            };
            self.put_pattern(self.gui.cursor, p);
            self.message = t("tt.pasted").replace("{p}", &pattern_name(self.gui.cursor).to_uppercase());
            self.gui.notice = Some((self.gui.cursor, true, Instant::now()));
            return true;
        }
        match (self.clip.clone(), self.gui.view) {
            (Some(Clip::Trig(trig)), View::Main) => self.edit_trig(self.track, self.step, |t| *t = *trig),
            (Some(Clip::Notes(notes)), View::Main) => self.paste_notes(&notes),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tele_gfx::Canvas;
    use tele_ui::{HostView, MachineUi, PadLight};

    const HOST: HostView = HostView { playing: false, tempo: 120.0, beat: 0.0 };

    /// La mitad de audio se devuelve para que siga viva la cola.
    fn ui() -> (Box<dyn tele_core::Machine>, TelefemmeUi) {
        let (rt, mut ui) = crate::new();
        ui.demo();
        (rt, ui)
    }

    fn draw(ui: &mut TelefemmeUi) {
        ui.draw_window(&mut Canvas::new(1456, 900), 26, &HOST);
    }

    fn mouse(ui: &mut TelefemmeUi, kind: MouseKind, x: i32, y: i32, alt: bool) {
        ui.gui_mouse(MouseEvent { x, y, kind, command: false, shift: false, alt });
    }

    fn key(ui: &mut TelefemmeUi, code: KeyCode) -> bool {
        ui.gui_key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn find(ui: &TelefemmeUi, hit: Hit) -> Rect {
        ui.gui.hits.iter().rev().find(|h| h.1 == hit).unwrap_or_else(|| panic!("no está {hit:?}")).0
    }

    /// Dónde está una nota en el roll: el medio de su primer paso.
    fn cell(ui: &TelefemmeUi, step: i32, note: u8) -> (i32, i32) {
        let (r, k) = (find(ui, Hit::Roll), find(ui, Hit::Piano(note)));
        (r.x + r.w * step / 32 + 8, k.y + 4)
    }

    fn notes(ui: &TelefemmeUi, step: usize) -> Vec<u8> {
        ui.trig(ui.track, step).notes().iter().map(|n| n.note).collect()
    }

    #[test]
    fn every_zone_of_every_screen_takes_a_click_a_drag_and_the_wheel() {
        for (w, h) in [(1200, 800), (1456, 900), (2200, 1200)] {
            for screen in 0..9 {
                let (_rt, mut base) = ui();
                match screen {
                    0..=2 => base.show_tab([Tab::Step, Tab::Roll, Tab::All][screen]),
                    3 => base.toggle_patterns(),
                    4 => base.gui.more = true,
                    5 => base.gui.sends = true,
                    6 => base.open_menu(MenuKind::Scale, Rect::default()),
                    // No en la carpeta personal de quien corre los tests.
                    7 => base.dn_drop(std::path::Path::new("/nada/x.syx")),
                    _ => base.toggle_hold(),
                }
                let mut c = Canvas::new(w, h);
                base.draw_window(&mut c, 26, &HOST);
                let zones = base.gui.hits.clone();
                assert!(zones.len() > 10);
                for (r, hit) in zones {
                    assert!(r.x + r.w > 0 && r.x < w as i32 && r.y >= 0 && r.y < h as i32, "{hit:?} quedó afuera en {w}x{h}: {r:?}");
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
        }
    }

    #[test]
    fn a_held_step_takes_the_knobs_and_the_track_keeps_its_sound() {
        let (_rt, mut ui) = ui();
        let was = ui.tr().values[Param::Freq as usize];
        key(&mut ui, KeyCode::Char('k'));
        draw(&mut ui);
        let r = find(&ui, Hit::Param(Param::Freq));
        mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 20, false);
        mouse(&mut ui, MouseKind::Move, r.cx() - 10, r.y + 20, false);
        mouse(&mut ui, MouseKind::Up, r.cx() - 10, r.y + 20, false);
        assert_eq!((ui.trig(0, 0).locks[Param::Freq as usize], ui.tr().values[Param::Freq as usize]), (was - 10, was));
        // Retroceso saca el lock de la perilla tocada, y esc suelta el paso.
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.trig(0, 0).locks[Param::Freq as usize], NO_LOCK);
        key(&mut ui, KeyCode::Esc);
        assert!(!ui.hold);
    }

    #[test]
    fn the_roll_draws_moves_copies_and_deletes_notes() {
        let (_rt, mut ui) = ui();
        ui.select_track(1);
        ui.show_tab(Tab::Roll);
        draw(&mut ui);
        // Un clic en lo vacío dibuja, y arrastrar le da el largo.
        let (x, y) = cell(&ui, 5, 60);
        let wide = find(&ui, Hit::Roll).w / 32;
        mouse(&mut ui, MouseKind::Down, x, y, false);
        mouse(&mut ui, MouseKind::Move, x + 2 * wide, y, false);
        mouse(&mut ui, MouseKind::Up, x + 2 * wide, y, false);
        assert_eq!(notes(&ui, 5), [60]);
        assert_eq!(len_steps(ui.trig(1, 5).notes()[0].len), Some(3.0));
        // Arrastrarla la corre; con alt deja la que estaba.
        let (x2, y2) = cell(&ui, 6, 62);
        mouse(&mut ui, MouseKind::Down, x, y, false);
        mouse(&mut ui, MouseKind::Move, x2, y2, false);
        mouse(&mut ui, MouseKind::Up, x2, y2, false);
        assert_eq!((notes(&ui, 5), notes(&ui, 6)), (vec![], vec![62]));
        mouse(&mut ui, MouseKind::Down, x2, y2, true);
        mouse(&mut ui, MouseKind::Move, x, y, true);
        mouse(&mut ui, MouseKind::Up, x, y, true);
        assert_eq!((notes(&ui, 5), notes(&ui, 6)), (vec![60], vec![62]));
        // Un clic sin moverse la borra.
        mouse(&mut ui, MouseKind::Down, x2, y2, false);
        mouse(&mut ui, MouseKind::Up, x2, y2, false);
        assert!(notes(&ui, 6).is_empty());
    }

    #[test]
    fn chosen_notes_move_together_and_take_their_locks_along() {
        let (_rt, mut ui) = ui();
        ui.show_tab(Tab::Roll);
        ui.gui.select = true;
        // El paso 4 del bajo lleva dos locks.
        ui.gui.chosen = vec![(3, 39)];
        key(&mut ui, KeyCode::Right);
        key(&mut ui, KeyCode::Up);
        assert_eq!((ui.trig(0, 3).kind, notes(&ui, 4)), (TrigKind::Off, vec![40]));
        assert_eq!(ui.trig(0, 4).locks[Param::Freq as usize], 96);
        // No se salen de la pista ni de las notas que hay.
        ui.gui.chosen = vec![(0, 36), (28, 34)];
        for _ in 0..9 {
            key(&mut ui, KeyCode::Right);
        }
        assert_eq!((notes(&ui, 3), notes(&ui, 31)), (vec![36], vec![34]));
        key(&mut ui, KeyCode::Backspace);
        assert!(notes(&ui, 3).is_empty() && notes(&ui, 31).is_empty());
    }

    #[test]
    fn saving_a_preset_keeps_it_for_other_projects_and_factory_ones_stay() {
        let dir = std::env::temp_dir().join(format!("telefemme-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("telefemme.presets");
        let (_rt, mut ui) = ui();
        ui.presets_at(file.clone());
        ui.set_param(0, Param::Freq, 33);
        draw(&mut ui);
        let r = find(&ui, Hit::Save);
        mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 4, false);
        // Sobre uno de fábrica propone otro nombre.
        for c in "b!".chars() {
            key(&mut ui, KeyCode::Char(c));
        }
        key(&mut ui, KeyCode::Enter);
        let name = ui.tr().name.as_str().to_string();
        assert!(name.ends_with("2b!") && !ui.preset_touched(0), "{name}");
        let (_rt2, mut other) = super::tests::ui();
        other.presets_at(file.clone());
        let at = other.preset_names().iter().position(|p| *p == (true, name.clone())).expect("el guardado");
        other.load_preset(2, at);
        assert_eq!(other.pat().tracks[2].values[Param::Freq as usize], 33);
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
    fn the_pads_can_mute_the_sixteen_tracks() {
        let (_rt, mut ui) = ui();
        ui.surface_next_mutes();
        ui.surface_steps_pad(3, 1, 8, 5);
        ui.surface_steps_pad(0, 4, 8, 5);
        let pads = ui.surface_steps(8, 5);
        assert!(ui.mutes[11] && ui.mutes.iter().filter(|m| **m).count() == 1);
        assert_eq!([0, 11, 16].map(|i| (pads[i].color, pads[i].light)), [(10, PadLight::On), (1, PadLight::Dim), (0, PadLight::Off)]);
        // Sin slices, el otro botón vuelve a la secuencia.
        ui.surface_next_mode();
        assert!(!ui.surface_mutes_on());
    }

    #[test]
    fn a_pattern_copied_in_a_telefemme_is_pasted_in_another() {
        let ((_a, mut one), (_b, mut other)) = (ui(), ui());
        one.set_param(3, Param::Freq, 41);
        one.assign_macro(2, Some((3, Param::Freq)));
        (one.gui.view, other.gui.view) = (View::Patterns, View::Patterns);
        assert!(one.copy());
        other.gui.cursor = 20;
        assert!(other.paste());
        assert_eq!(other.gui.notice.map(|n| (n.0, n.1)), Some((20, true)), "y su celda lo avisa");
        draw(&mut other);
        assert_eq!(other.patterns[20], one.patterns[0], "con sus sonidos y sus perillas");
        // Cambiar el de una no toca el de la otra.
        one.set_param(3, Param::Freq, 42);
        assert_eq!(other.patterns[20].tracks[3].values[Param::Freq as usize], 41);
    }

    #[test]
    fn the_keys_of_the_thumbnail_are_steps_notes_tracks_or_patterns() {
        let (_rt, mut ui) = ui();
        let body = Rect { x: 1, y: 21, w: TILE.0 - 2, h: TILE.1 - 22 };
        const TILE: (i32, i32) = crate::TILE_SIZE;
        let mut c = Canvas::new(TILE.0 as usize, TILE.1 as usize);
        let tap = |ui: &mut TelefemmeUi, c: char| {
            ui.gui_tile_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            ui.gui_tile_key(KeyEvent::new_with_kind(KeyCode::Char(c), KeyModifiers::NONE, KeyEventKind::Release));
        };
        tap(&mut ui, 's');
        assert_eq!(ui.trig(0, 1).kind, TrigKind::Note);
        ui.gui.tile.mode = crate::tile::Mode::Keys;
        ui.gui_tile_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::NONE));
        assert_eq!(ui.held.iter().map(|h| h.2).collect::<Vec<_>>(), [60]);
        tap(&mut ui, 'z');
        assert!(ui.held.is_empty());
        ui.gui.tile.mode = crate::tile::Mode::Trk;
        tap(&mut ui, 'd');
        assert_eq!(ui.track, 2);
        ui.gui.tile.mode = crate::tile::Mode::Ptn;
        tap(&mut ui, 'd');
        assert_eq!(ui.pattern_index(), 2);
        // Todo lo que se ve, en todos los modos y con cualquier parámetro en
        // las perillas, está adentro y se toca.
        for page in 0..PARAMS.div_ceil(MACROS) {
            let track = ui.track;
            ui.edit_pattern(|pat| pat.macros = std::array::from_fn(|k| ALL_PARAMS.get(page * MACROS + k).map(|&p| (if k % 2 == 0 { track } else { 15 }, p))));
            for mode in [crate::tile::Mode::Grid, crate::tile::Mode::Keys, crate::tile::Mode::Preset, crate::tile::Mode::Mute, crate::tile::Mode::Bank] {
                ui.gui.tile.mode = mode;
                ui.draw_tile_body(&mut c, body, &HOST);
                for (r, hit) in ui.gui.hits.clone() {
                    assert!(r.x >= 0 && r.y >= 0 && r.x + r.w <= TILE.0 && r.y + r.h <= TILE.1, "{hit:?} {r:?}");
                    for kind in [MouseKind::Down, MouseKind::Move, MouseKind::Up, MouseKind::Wheel(1.0)] {
                        ui.gui_tile_mouse(body, MouseEvent { x: r.x + r.w / 2, y: r.y + r.h / 2, kind, command: false, shift: false, alt: false });
                    }
                }
                assert!(ui.held.is_empty());
            }
        }
    }

    #[test]
    fn the_pads_go_to_the_row_of_the_pattern_that_plays() {
        use tele_ui::PadLight;
        let (_rt, mut ui) = ui();
        ui.select_pattern(7 * BANK + 9);
        ui.surface_overview();
        ui.surface_locate(8, 5);
        let pads = ui.surface_pads(8, 5);
        assert_eq!((ui.surface_window(8), pads[1].light), ((7, 8), PadLight::On));
        // Debajo del último banco no hay nada, y apretar ahí no hace nada.
        assert!(pads[8..].iter().all(|p| p.light == PadLight::Off));
        ui.surface_pad(0, 3, 8, 5);
        assert_eq!(ui.pattern_index(), 7 * BANK + 9);
        ui.surface_scroll(-1, -1, 8, 5);
        assert_eq!(ui.surface_window(8), (6, 0));
    }

    #[test]
    fn the_knobs_of_the_thumbnail_move_what_was_assigned_to_them_whatever_the_track() {
        use crate::tile::TileHit;
        let (_rt, mut ui) = ui();
        let body = Rect { x: 1, y: 21, w: crate::TILE_SIZE.0 - 2, h: crate::TILE_SIZE.1 - 22 };
        let mut c = Canvas::new(crate::TILE_SIZE.0 as usize, crate::TILE_SIZE.1 as usize);
        let freq = |ui: &TelefemmeUi, t: usize| ui.pat().tracks[t].values[Param::Freq as usize];
        // Dos clics en la perilla de la ventana abren la lista; la segunda es la b.
        ui.select_track(2);
        draw(&mut ui);
        let r = find(&ui, Hit::Param(Param::Freq));
        for _ in 0..2 {
            mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 20, false);
            mouse(&mut ui, MouseKind::Up, r.cx(), r.y + 20, false);
        }
        draw(&mut ui);
        let r = find(&ui, Hit::MenuItem(1));
        mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 9, false);
        assert_eq!((ui.macros()[1], ui.macro_of(Param::Freq)), (Some((2, Param::Freq)), Some(1)));
        // Con otra pista elegida (con TRK y su tecla), sigue moviendo la 3.
        ui.set_param(2, Param::Freq, 50);
        ui.draw_tile_body(&mut c, body, &HOST);
        for hit in [TileHit::Mode(crate::tile::Mode::Trk), TileHit::Key(9)] {
            let r = find(&ui, Hit::Tile(hit));
            mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 9, false);
            mouse(&mut ui, MouseKind::Up, r.cx(), r.y + 9, false);
        }
        assert_eq!(ui.track, 9);
        let other = freq(&ui, 9);
        let r = find(&ui, Hit::Tile(TileHit::Knob(1)));
        mouse(&mut ui, MouseKind::Down, r.cx(), r.y + 20, false);
        mouse(&mut ui, MouseKind::Move, r.cx() + 10, r.y + 20, false);
        mouse(&mut ui, MouseKind::Up, r.cx() + 10, r.y + 20, false);
        assert_eq!((freq(&ui, 2), freq(&ui, 9)), (60, other));
        ui.set_surface_knob(1, 127);
        assert_eq!((freq(&ui, 2), ui.surface_knob(1), ui.surface_knob(0)), (127, Some(127), None));
        // Un parámetro va en una sola; en la que ya lo tiene, se suelta.
        ui.select_track(2);
        let snap = ui.undo_snapshot().unwrap();
        ui.assign_macro(4, Some((2, Param::Freq)));
        assert_eq!((ui.macros()[1], ui.macro_of(Param::Freq)), (None, Some(4)));
        assert!(ui.undo_changed(&*snap));
        ui.undo_restore(snap);
        assert_eq!(ui.macro_of(Param::Freq), Some(1));
        // Son de cada pattern, y cambiar suelta la perilla agarrada.
        ui.gui.drag = Some(Drag::Macro(1, 0, 0, 50));
        ui.select_pattern(1);
        assert!(ui.macro_of(Param::Freq).is_none() && ui.gui.drag.is_none() && ui.surface_knob(1).is_none());
        ui.assign_macro(1, Some((0, Param::Reso)));
        ui.select_pattern(0);
        assert_eq!(ui.macros()[1], Some((2, Param::Freq)));
        ui.open_menu(MenuKind::Macro(Param::Freq), Rect::default());
        key(&mut ui, KeyCode::Enter);
        assert_eq!(*ui.macros(), [None; MACROS]);
    }

    #[test]
    fn with_the_window_open_the_pads_show_and_edit_the_steps_of_the_track() {
        let (_rt, mut ui) = ui();
        let light = |ui: &TelefemmeUi, i: usize| ui.surface_steps(8, 5)[i];
        // El bajo de muestra: trig en el 1, nada en el 2 y sólo locks en el 16.
        assert_eq!([0, 1, 15].map(|i| light(&ui, i).light), [PadLight::On, PadLight::Off, PadLight::On]);
        assert_ne!(light(&ui, 0).color, light(&ui, 15).color);
        ui.surface_steps_pad(1, 0, 8, 5);
        ui.surface_steps_pad(0, 0, 8, 5);
        assert_eq!([0, 1].map(|i| light(&ui, i).light), [PadLight::Off, PadLight::On]);
        // El de los locks pasa a tocar, sin perderlos.
        ui.surface_steps_pad(7, 1, 8, 5);
        assert!(ui.trig(0, 15).kind == TrigKind::Note && ui.trig(0, 15).has_locks());
        // La última fila elige el tramo.
        ui.set_length(0, 64);
        ui.surface_steps_pad(1, 4, 8, 5);
        ui.surface_steps_pad(0, 0, 8, 5);
        assert!(ui.trig(0, 32).kind == TrigKind::Note && ui.gui.page == 2);
    }
}
