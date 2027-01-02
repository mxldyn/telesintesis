//! La configuración general del programa: qué interfaz de audio se usa para
//! salir y para entrar, a qué frecuencia de muestreo, por dónde va la
//! escucha (CUE) y el MIDI clock: a qué puertos sale el del composer, de
//! cuál se recibe y si el transporte lo sigue; y la paleta de colores. No es
//! del proyecto: vale para todos y vive en `~/.telesintesis/config.toml`. Se
//! cambia en la hoja que abre el botón CONFIG de la barra de arriba, y cada
//! cambio se aplica y se guarda en el momento.
//!
//! La hoja va por solapas. La última, PROJECT, es la excepción: tiene lo que
//! es del proyecto abierto y se guarda con él, como la afinación.

use crate::App;
use crate::home::{Rect, text, text_r, text_w};
use crate::save::{focus_ring, glass, mark, readout, sheet};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tele_engine::{AudioConfig, AudioDevices, Engine, EngineCmd};
use tele_gfx::palettes::{self, PALETTES};
use tele_gfx::skin::{self, tok};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::i18n::t;
use tele_ui::typed::Field;
use tele_ui::Follow;

/// Interfaces y frecuencia elegidas. Lo que falta es «lo del sistema»: la
/// salida por defecto, ninguna entrada, la frecuencia del dispositivo.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub(crate) struct AudioPrefs {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) input: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) sample_rate: Option<u32>,
    /// Cuadros por bloque (sin poner: los de la interfaz).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) buffer: Option<u32>,
}

impl AudioPrefs {
    pub(crate) fn to_engine(&self) -> AudioConfig {
        AudioConfig { output: self.output.clone(), input: self.input.clone(), sample_rate: self.sample_rate, buffer: self.buffer }
    }

    fn from_engine(audio: &AudioConfig) -> Self {
        Self { output: audio.output.clone(), input: audio.input.clone(), sample_rate: audio.sample_rate, buffer: audio.buffer }
    }
}

/// Salida de escucha (CUE): par físico 1.. y nivel 0..127 (100 = unidad).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct Cue {
    pub(crate) out: u8,
    pub(crate) level: u8,
}

impl Default for Cue {
    fn default() -> Self {
        Self { out: 1, level: 100 }
    }
}

/// Por dónde sale el metrónomo.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum MetroOut {
    /// Por la salida de escucha, con su nivel: sólo lo oye quien toca.
    #[default]
    Cue,
    /// Por la salida del principal, con la mezcla.
    Main,
}

/// El metrónomo: si suena (se prende y se apaga con el botón CLICK de la
/// barra de arriba), por dónde sale y su nivel 0..127 (100 = unidad).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct Metro {
    pub(crate) on: bool,
    pub(crate) out: MetroOut,
    pub(crate) level: u8,
}

impl Default for Metro {
    fn default() -> Self {
        Self { on: false, out: MetroOut::Cue, level: 100 }
    }
}

impl Metro {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// MIDI clock: los puertos de salida a los que va el del composer, el de
/// entrada por el que llega uno de afuera, y si el transporte lo sigue (EXT).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub(crate) struct MidiPrefs {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) clock_out: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) clock_in: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) sync: bool,
    /// El transporte va con la sesión de Ableton Link de la red (LINK).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) link: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub(crate) struct Config {
    /// La paleta de colores, por su nombre (vacío: la de fábrica). Va primera:
    /// en TOML, lo suelto se escribe antes que las secciones.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) palette: String,
    pub(crate) audio: AudioPrefs,
    pub(crate) cue: Cue,
    #[serde(skip_serializing_if = "Metro::is_default")]
    pub(crate) metronome: Metro,
    #[serde(skip_serializing_if = "MidiPrefs::is_empty")]
    pub(crate) midi: MidiPrefs,
    /// En qué carpetas se buscan los plugins VST.
    #[serde(skip_serializing_if = "crate::vst::VstPrefs::is_default")]
    pub(crate) vst: crate::vst::VstPrefs,
}

impl MidiPrefs {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

pub(crate) fn file() -> Option<PathBuf> {
    // Los tests no tocan la carpeta del usuario.
    if cfg!(test) {
        return None;
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".telesintesis").join("config.toml"))
}

impl Config {
    pub(crate) fn load() -> Self {
        file().map(|f| Self::load_from(&f)).unwrap_or_default()
    }

    /// Sin archivo, o con uno que no se entiende, va todo por defecto.
    pub(crate) fn load_from(file: &Path) -> Self {
        std::fs::read_to_string(file).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
    }

    pub(crate) fn save_to(&self, file: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(file, text).map_err(|e| e.to_string())
    }
}

/// Lo que hay que avisar después de abrir el audio: una interfaz guardada que
/// no está (se usa la salida del sistema, o ninguna entrada) o un error.
pub(crate) fn audio_note(saved: &AudioPrefs, engine: &Engine) -> String {
    let mut notes = Vec::new();
    if let Some(e) = &engine.audio_error {
        notes.push(format!("{}: {e}", t("config.error")));
    }
    if let Some(name) = saved.output.as_ref().filter(|n| engine.audio.output.as_ref() != Some(n)) {
        notes.push(format!("{name}: {} → {}", t("config.missing"), engine.device_name));
    }
    if let Some(name) = saved.input.as_ref().filter(|n| engine.audio.input.as_ref() != Some(n)) {
        notes.push(format!("{name}: {} → {}", t("config.missing"), t("config.none")));
    }
    if let Some(e) = &engine.input_error {
        notes.push(format!("{}: {e}", t("config.input")));
    }
    notes.join(" · ")
}

pub(crate) fn rate_label(rate: u32) -> String {
    if rate.is_multiple_of(1000) { format!("{} kHz", rate / 1000) } else { format!("{:.1} kHz", rate as f32 / 1000.0) }
}

/// Las solapas de la hoja.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Audio,
    Midi,
    Plugins,
    Look,
    /// Lo que es del proyecto abierto.
    Project,
}

const TABS: [Tab; 5] = [Tab::Audio, Tab::Midi, Tab::Plugins, Tab::Look, Tab::Project];

impl Tab {
    fn label(self) -> &'static str {
        t(match self {
            Tab::Audio => "config.tab_audio",
            Tab::Midi => "config.tab_midi",
            Tab::Plugins => "config.tab_plugins",
            Tab::Look => "config.tab_look",
            Tab::Project => "config.tab_project",
        })
    }

    /// Sus partes, en el orden en que las recorren las flechas. `vsts`:
    /// cuántos instrumentos VST tiene el proyecto.
    fn secs(self, vsts: usize) -> Vec<Sec> {
        match self {
            Tab::Audio => vec![Sec::Output, Sec::Input, Sec::Rate, Sec::Buffer, Sec::CueOut, Sec::CueLevel, Sec::MetroOut, Sec::MetroLevel],
            Tab::Midi => vec![Sec::ClockOut, Sec::ClockIn, Sec::Sync],
            Tab::Plugins => vec![Sec::Vst],
            Tab::Look => vec![Sec::Palette],
            Tab::Project => std::iter::once(Sec::Tuning).chain((0..vsts).map(Sec::Follow)).collect(),
        }
    }
}

/// Las partes de la hoja.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Sec {
    Output,
    Input,
    Rate,
    Buffer,
    CueOut,
    CueLevel,
    /// La paleta de colores de la interfaz.
    Palette,
    ClockOut,
    ClockIn,
    Sync,
    MetroOut,
    MetroLevel,
    /// Los VST: usar las carpetas del sistema, usar la propia, elegirla y
    /// volver a escanear.
    Vst,
    /// A cuántos Hz va el la de referencia del proyecto.
    Tuning,
    /// Cómo la sigue el instrumento VST de ese lugar entre los del proyecto.
    Follow(usize),
}

impl Sec {
    fn tab(self) -> Tab {
        match self {
            Sec::Output | Sec::Input | Sec::Rate | Sec::Buffer | Sec::CueOut | Sec::CueLevel | Sec::MetroOut | Sec::MetroLevel => Tab::Audio,
            Sec::ClockOut | Sec::ClockIn | Sec::Sync => Tab::Midi,
            Sec::Vst => Tab::Plugins,
            Sec::Palette => Tab::Look,
            Sec::Tuning | Sec::Follow(_) => Tab::Project,
        }
    }

    /// La leyenda de la parte (la de cada VST es su nombre).
    fn title(self) -> &'static str {
        t(match self {
            Sec::Output => "config.output",
            Sec::Input => "config.input",
            Sec::Rate => "config.rate",
            Sec::Buffer => "config.buffer",
            Sec::CueOut => "config.cue_out",
            Sec::CueLevel => "config.cue_level",
            Sec::Palette => "config.palette",
            Sec::ClockOut => "config.clock_out",
            Sec::ClockIn => "config.clock_in",
            Sec::Sync => "config.sync",
            Sec::MetroOut => "config.metro_out",
            Sec::MetroLevel => "config.metro_level",
            Sec::Vst => "config.vst",
            Sec::Tuning => "config.tuning",
            Sec::Follow(_) => "config.follow",
        })
    }
}

/// Las teclas de cada VST para seguir la afinación: no, por nota, con pitch
/// bend, y el rango de ese bend con − y +. El rango es libre porque cada
/// plugin trae el suyo (los de u-he, 7 semitonos para abajo).
const FOLLOW_KEYS: usize = 6;
const FOLLOW_BEND: usize = 2;
const FOLLOW_LESS: usize = 3;
const FOLLOW_MORE: usize = 5;
/// El rango de pitch bend con que empieza, y el más grande.
const BEND: u8 = 2;
const BEND_MAX: u8 = 48;
/// Píxeles por Hz de la barra de la afinación.
const A4_PX: i32 = 5;
/// Las opciones de la parte de VST, en orden.
const VST_SYSTEM: usize = 0;
const VST_CUSTOM: usize = 1;
const VST_BROWSE: usize = 2;
const VST_RESCAN: usize = 3;
/// El ancho de la muestra de una paleta.
const SWATCH_W: i32 = 54;
/// Cuántas paletas van por fila, cada una con su nombre al lado.
const SWATCH_COLS: usize = 3;
/// Las partes que son listas, en el orden de `top` y de `Zones::lists`.
const LISTS: [Sec; 4] = [Sec::Output, Sec::Input, Sec::ClockOut, Sec::ClockIn];
/// Filas a la vista de cada lista de interfaces (con más, la lista corre).
const LIST_ROWS: usize = 6;
const ROW_H: i32 = 18;
const CHIP_H: i32 = 20;
/// Píxeles por unidad de la barra del nivel de escucha.
const LEVEL_PX: i32 = 2;

pub(crate) struct ConfigSheet {
    devices: AudioDevices,
    /// Puertos MIDI de salida y de entrada: los conectados y, atrás, los
    /// elegidos que no están (para poder quitarlos).
    midi_outs: Vec<String>,
    midi_ins: Vec<String>,
    /// Cuántos de cada lista están conectados (los primeros).
    midi_live: [usize; 2],
    /// Frecuencias que acepta la salida en uso.
    rates: Vec<u32>,
    /// Dónde está el foco: la parte y, adentro, cuál opción.
    focus: (Sec, usize),
    /// Primera fila a la vista de cada lista (en el orden de [`LISTS`]).
    top: [usize; 4],
    /// Lo último que salió mal, o una interfaz guardada que no está.
    notice: String,
    /// La barra de nivel que se está arrastrando: la de la escucha o la del metrónomo.
    drag: Option<Sec>,
    /// La afinación, mientras se la escribe.
    typing: Option<Field>,
}

impl ConfigSheet {
    fn new(notice: String) -> Self {
        Self { devices: AudioDevices::default(), midi_outs: Vec::new(), midi_ins: Vec::new(), midi_live: [0; 2], rates: Vec::new(), focus: (Sec::Output, 0), top: [0; 4], notice, drag: None, typing: None }
    }

    fn refresh(&mut self, engine: &Engine, midi: &MidiPrefs) {
        self.devices = tele_engine::audio_devices();
        self.rates = tele_engine::sample_rates(&engine.device_name);
        self.refresh_midi(midi);
    }

    fn refresh_midi(&mut self, midi: &MidiPrefs) {
        let with_chosen = |mut live: Vec<String>, chosen: &mut dyn Iterator<Item = &String>| {
            let n = live.len();
            for c in chosen {
                if !live.contains(c) {
                    live.push(c.clone());
                }
            }
            (live, n)
        };
        let (outs, n_out) = with_chosen(tele_engine::midi::output_names(), &mut midi.clock_out.iter());
        let (ins, n_in) = with_chosen(tele_engine::midi::input_names(), &mut midi.clock_in.iter());
        (self.midi_outs, self.midi_ins, self.midi_live) = (outs, ins, [n_out, n_in]);
    }

    /// Cuántas opciones tiene la lista `k` de [`LISTS`] (las de entrada, con «ninguna»).
    fn list_len(&self, list: usize) -> usize {
        match list {
            0 => self.devices.outputs.len(),
            1 => self.devices.inputs.len() + 1,
            2 => self.midi_outs.len(),
            _ => self.midi_ins.len() + 1,
        }
    }

    /// Corre la lista del foco para que su opción quede a la vista.
    fn reveal(&mut self) {
        let Some(list) = LISTS.iter().position(|l| *l == self.focus.0) else { return };
        let rows = self.list_len(list).min(LIST_ROWS);
        self.top[list] = self.top[list].min(self.focus.1).max((self.focus.1 + 1).saturating_sub(rows));
    }

    fn lens(&self) -> [usize; 4] {
        [0, 1, 2, 3].map(|k| self.list_len(k))
    }
}

/// Dónde cae cada parte de la hoja (lo usan el dibujo y los clics). Están
/// las de todas las solapas; se ven y se tocan las de la que está abierta.
struct Zones {
    r: Rect,
    tabs: Vec<Rect>,
    /// Dónde empieza la segunda columna, en las solapas que tienen dos.
    split: i32,
    /// x e y del título de cada parte.
    labels: Vec<(Sec, i32, i32)>,
    lists: [Rect; 4],
    rates: Vec<Rect>,
    buffers: Vec<Rect>,
    cue_outs: Vec<Rect>,
    level: Rect,
    /// Una muestra por paleta, en el orden de [`PALETTES`].
    palettes: Vec<Rect>,
    syncs: Vec<Rect>,
    /// Debajo de INT / EXT, qué hace lo elegido.
    sync_note_y: i32,
    metro_outs: Vec<Rect>,
    metro_level: Rect,
    /// Las cuatro teclas de VST y, debajo, la carpeta elegida y el catálogo.
    vst: Vec<Rect>,
    vst_note_y: i32,
    /// La barra de la afinación y el número al lado, que se puede escribir.
    a4: Rect,
    a4_value: Rect,
    /// Las opciones de cada instrumento VST.
    follows: Vec<Vec<Rect>>,
    follow_note_y: i32,
    notice_y: i32,
}

impl Zones {
    fn label(&self, sec: Sec) -> (i32, i32) {
        self.labels.iter().find(|(s, ..)| *s == sec).map_or((0, 0), |&(_, x, y)| (x, y))
    }
}

/// Una fila de botones, uno al lado del otro.
fn chips(x: i32, y: i32, labels: &[String]) -> Vec<Rect> {
    let mut x = x;
    labels
        .iter()
        .map(|l| {
            let r = Rect { x, y, w: text_w(l) + 16, h: CHIP_H };
            x += r.w + 6;
            r
        })
        .collect()
}

/// Una fila de teclas que sigue en otra cuando no entran hasta `right` (los
/// pares de salida de una interfaz de muchos canales).
fn chips_wrapped(x: i32, y: i32, right: i32, labels: &[String]) -> Vec<Rect> {
    let (mut cx, mut cy) = (x, y);
    labels
        .iter()
        .map(|l| {
            let w = text_w(l) + 16;
            if cx > x && cx + w > right {
                (cx, cy) = (x, cy + CHIP_H + 4);
            }
            let r = Rect { x: cx, y: cy, w, h: CHIP_H };
            cx += w + 6;
            r
        })
        .collect()
}

/// Las opciones del tamaño de buffer: el de la interfaz y los fijos.
fn buffer_labels() -> Vec<String> {
    std::iter::once("auto".to_string()).chain(tele_engine::BUFFER_SIZES.iter().map(|n| n.to_string())).collect()
}

fn metro_labels() -> Vec<String> {
    vec!["cue".to_string(), "main".to_string()]
}

fn vst_labels() -> Vec<String> {
    ["system folders", "custom folder", "browse…", "rescan"].map(String::from).to_vec()
}

fn follow_labels(range: u8) -> Vec<String> {
    vec![t("config.follow_off").to_string(), t("config.follow_note").to_string(), "bend".to_string(), "−".to_string(), format!("±{range}"), "+".to_string()]
}

/// Lo que queda después de apretar la tecla `i`.
fn follow_after(now: Follow, i: usize) -> Follow {
    let range = if let Follow::Bend(range) = now { range } else { BEND };
    match (i, now) {
        (0, _) => Follow::Off,
        (1, _) => Follow::Note,
        // Sin estar siguiéndola con bend, − y + lo prenden como viene.
        (FOLLOW_LESS, Follow::Bend(_)) => Follow::Bend(range.saturating_sub(1).max(1)),
        (FOLLOW_MORE, Follow::Bend(_)) => Follow::Bend((range + 1).min(BEND_MAX)),
        _ => Follow::Bend(range),
    }
}

fn sync_labels() -> Vec<String> {
    vec!["int".to_string(), "ext".to_string(), "link".to_string()]
}

fn pair_label(pair: usize) -> String {
    format!("{}-{}", pair * 2 + 1, pair * 2 + 2)
}

fn zones(w: i32, rows: [usize; 4], rates: &[u32], pairs: usize, vsts: usize) -> Zones {
    let pw = 1000.min(w - 32);
    let x = (w - pw) / 2;
    let split = x + pw / 2;
    let (left, right) = (x + 16, split + 16);
    let list_w = pw / 2 - 24;
    let tab_labels: Vec<String> = TABS.iter().map(|k| k.label().to_string()).collect();
    let tabs = chips(left, 40 + 32, &tab_labels);
    let top = tabs[0].y + CHIP_H + 20;
    let mut labels = Vec::new();
    let mut lists = [Rect::default(); 4];
    // Una parte con una fila de teclas (o más, si no entran): las pone y
    // deja `y` donde arranca la que sigue.
    let row = |labels: &mut Vec<(Sec, i32, i32)>, sec: Sec, lx: i32, y: &mut i32, keys: &[String]| {
        labels.push((sec, lx, *y));
        let keys = chips_wrapped(lx, *y + 22, if lx == left { split - 12 } else { x + pw - 12 }, keys);
        *y = keys.last().map_or(*y + 22, |k| k.y) + CHIP_H + 16;
        keys
    };

    // AUDIO: las interfaces y cómo se las abre; al lado, la escucha y el metrónomo.
    let mut y = top;
    for (k, sec) in [(0, Sec::Output), (1, Sec::Input)] {
        labels.push((sec, left, y));
        lists[k] = Rect { x: x + 12, y: y + 20, w: list_w, h: rows[k].min(LIST_ROWS) as i32 * ROW_H };
        y += 20 + lists[k].h + 16;
    }
    let rates = row(&mut labels, Sec::Rate, left, &mut y, &rates.iter().map(|r| rate_label(*r)).collect::<Vec<_>>());
    let buffers = row(&mut labels, Sec::Buffer, left, &mut y, &buffer_labels());
    let mut bottom = y;
    y = top;
    let cue_outs = row(&mut labels, Sec::CueOut, right, &mut y, &(0..pairs).map(pair_label).collect::<Vec<_>>());
    let bar = |labels: &mut Vec<(Sec, i32, i32)>, sec: Sec, y: &mut i32| {
        labels.push((sec, right, *y));
        *y += 22 + CHIP_H + 16;
        Rect { x: right, y: *y - CHIP_H - 16, w: 127 * LEVEL_PX, h: CHIP_H }
    };
    let level = bar(&mut labels, Sec::CueLevel, &mut y);
    let metro_outs = row(&mut labels, Sec::MetroOut, right, &mut y, &metro_labels());
    let metro_level = bar(&mut labels, Sec::MetroLevel, &mut y);
    bottom = bottom.max(y);

    // MIDI: los puertos del clock; al lado, a quién sigue el transporte.
    y = top;
    for (k, sec) in [(2, Sec::ClockOut), (3, Sec::ClockIn)] {
        labels.push((sec, left, y));
        lists[k] = Rect { x: x + 12, y: y + 20, w: list_w, h: rows[k].clamp(1, LIST_ROWS) as i32 * ROW_H };
        y += 20 + lists[k].h + 16;
    }
    bottom = bottom.max(y);
    y = top;
    let syncs = row(&mut labels, Sec::Sync, right, &mut y, &sync_labels());
    let sync_note_y = y - 8;

    // PLUGINS: dónde se buscan los VST y el botón de volver a escanear.
    labels.push((Sec::Vst, left, top));
    let vst = chips(left, top + 22, &vst_labels());
    let vst_note_y = top + 22 + CHIP_H + 8;

    // LOOK: las paletas, cada una con su nombre al lado.
    labels.push((Sec::Palette, left, top));
    let cell = (pw - 32) / SWATCH_COLS as i32;
    let palettes = (0..PALETTES.len()).map(|k| Rect { x: left + (k % SWATCH_COLS) as i32 * cell, y: top + 24 + (k / SWATCH_COLS) as i32 * 32, w: SWATCH_W, h: CHIP_H }).collect();

    // PROJECT: la afinación y, abajo, cómo la sigue cada instrumento VST.
    labels.push((Sec::Tuning, left, top));
    let (low, high) = tele_core::A4_RANGE;
    let a4 = Rect { x: left, y: top + 22, w: (high - low) as i32 * A4_PX, h: CHIP_H };
    let a4_value = Rect { x: a4.x + a4.w + 16, y: a4.y + 1, w: 88, h: 18 };
    y = a4.y + CHIP_H + 24;
    labels.push((Sec::Follow(0), left, y));
    let keys_x = left + 260;
    let follows: Vec<Vec<Rect>> = (0..vsts as i32).map(|k| chips(keys_x, y + 24 + k * (CHIP_H + 8), &follow_labels(BEND_MAX))).collect();
    let follow_note_y = y + 24 + (vsts as i32).max(1) * (CHIP_H + 8) + 4;
    // La hoja mide siempre lo de la solapa más alta: cambiar de solapa no la mueve.
    let notice_y = bottom.max(follow_note_y + 36 + 12);
    Zones { r: Rect { x, y: 40, w: pw, h: notice_y + 88 - 40 }, tabs, split, labels, lists, rates, buffers, cue_outs, level, palettes, syncs, sync_note_y, metro_outs, metro_level, vst, vst_note_y, a4, a4_value, follows, follow_note_y, notice_y }
}

/// La muestra de una paleta: su cara, con lo encendido, lo MIDI y los loops
/// en su pantalla. La puesta, con un contorno de tinta.
fn draw_swatch(c: &mut Canvas, r: Rect, p: &palettes::Palette, worn: bool) {
    skin::round_fill(c, r, 3, p.panel);
    let glass = Rect { x: r.x + 6, y: r.y + 5, w: r.w - 12, h: r.h - 10 };
    c.rect(glass.x, glass.y, glass.w, glass.h, p.screen);
    for (k, (color, w)) in [(p.lit, 17), (p.indigo, 8), (p.coral, 5)].into_iter().enumerate() {
        c.rect(glass.x + 4 + [0, 20, 31][k], glass.y + 3, w, 4, color);
    }
    skin::round_frame(c, r, 3, if worn { tok::ink() } else { tok::edge() });
}

/// Un texto recortado a lo que entra en `w` píxeles.
fn fit(s: &str, w: i32) -> String {
    let max = (w / 8).max(1) as usize;
    if s.chars().count() > max { format!("{}…", s.chars().take(max - 1).collect::<String>()) } else { s.to_string() }
}

impl App {
    pub(crate) fn open_config(&mut self) {
        (self.open_dialog, self.save_dialog) = (None, None);
        let mut sheet = ConfigSheet::new(audio_note(&self.config.audio, &self.engine));
        sheet.refresh(&self.engine, &self.config.midi);
        sheet.focus.1 = self.config_selected(&sheet, Sec::Output).unwrap_or(0);
        sheet.reveal();
        self.config_sheet = Some(sheet);
    }

    /// La configuración con el atajo: lo que tapaba la pantalla se cierra.
    pub(crate) fn open_config_from_anywhere(&mut self) {
        self.tempo_dialog = None;
        self.midi_menu = None;
        self.detail.cancel_edit();
        self.open_config();
    }

    fn config_count(&self, s: &ConfigSheet, sec: Sec) -> usize {
        match sec {
            Sec::Output => s.list_len(0),
            Sec::Input => s.list_len(1),
            Sec::Rate => s.rates.len(),
            Sec::Buffer => tele_engine::BUFFER_SIZES.len() + 1,
            Sec::CueOut => self.out_pairs(),
            Sec::CueLevel => 1,
            Sec::Palette => PALETTES.len(),
            Sec::ClockOut => s.list_len(2),
            Sec::ClockIn => s.list_len(3),
            Sec::Sync => 3,
            Sec::MetroOut => 2,
            Sec::MetroLevel => 1,
            Sec::Vst => 4,
            Sec::Tuning => 1,
            Sec::Follow(_) => FOLLOW_KEYS,
        }
    }

    /// La opción en uso de cada parte.
    fn config_selected(&self, s: &ConfigSheet, sec: Sec) -> Option<usize> {
        let audio = &self.engine.audio;
        match sec {
            Sec::Output => s.devices.outputs.iter().position(|n| Some(n) == audio.output.as_ref()),
            Sec::Input => match &audio.input {
                Some(name) => s.devices.inputs.iter().position(|n| n == name).map(|i| i + 1),
                None => Some(0),
            },
            Sec::Rate => s.rates.iter().position(|r| Some(*r) == audio.sample_rate),
            Sec::Buffer => match audio.buffer {
                None => Some(0),
                Some(n) => tele_engine::BUFFER_SIZES.iter().position(|&b| b == n).map(|i| i + 1),
            },
            Sec::CueOut => Some(self.cue_pair()),
            Sec::CueLevel => Some(0),
            Sec::Palette => PALETTES.iter().position(|p| p == palettes::now()),
            // Varios a la vez: se ven con [`Self::config_checked`].
            Sec::ClockOut => s.midi_outs.iter().position(|p| self.config.midi.clock_out.contains(p)),
            Sec::ClockIn => match &self.config.midi.clock_in {
                Some(port) => s.midi_ins.iter().position(|p| p == port).map(|i| i + 1),
                None => Some(0),
            },
            Sec::Sync => Some(if self.config.midi.link { 2 } else { self.config.midi.sync as usize }),
            Sec::MetroOut => Some((self.config.metronome.out == MetroOut::Main) as usize),
            Sec::MetroLevel => Some(0),
            // Dos interruptores y dos botones: ver [`Self::config_checked`].
            Sec::Vst => None,
            Sec::Tuning => Some(0),
            Sec::Follow(k) => self.vst_instruments().get(k).and_then(|&i| self.machines[i].follow()).map(|f| match f {
                Follow::Off => 0,
                Follow::Note => 1,
                Follow::Bend(_) => FOLLOW_BEND,
            }),
        }
    }

    /// Las máquinas que son un instrumento VST, por su lugar.
    fn vst_instruments(&self) -> Vec<usize> {
        (0..self.machines.len()).filter(|&i| self.machines[i].follow().is_some()).collect()
    }

    /// La afinación del proyecto → motor.
    pub(crate) fn push_tuning(&mut self) {
        self.engine.send(EngineCmd::Tuning(self.setup.tuning));
    }

    /// Pone el la de referencia, de a décimas de Hz. Es del proyecto: se
    /// guarda con él y se deshace.
    fn set_tuning(&mut self, hz: f64) {
        let (low, high) = tele_core::A4_RANGE;
        self.setup.tuning = ((hz * 10.0).round() / 10.0).clamp(low, high);
        self.push_tuning();
    }

    /// Lo escrito pasa a ser la afinación, si es un número.
    fn type_tuning(&mut self, s: &mut ConfigSheet) {
        let Some(field) = s.typing.take() else { return };
        let typed = field.text().trim().replace(',', ".");
        if typed.is_empty() {
            return;
        }
        let (low, high) = tele_core::A4_RANGE;
        match typed.parse::<f64>() {
            Ok(hz) if (low..=high).contains(&hz) => {
                s.notice.clear();
                self.set_tuning(hz);
            }
            _ => s.notice = format!("{typed}: {low:.0}–{high:.0} hz"),
        }
    }

    /// Si la opción `i` de una parte está elegida.
    fn config_checked(&self, s: &ConfigSheet, sec: Sec, i: usize) -> bool {
        match sec {
            Sec::Vst => (i == VST_SYSTEM && self.config.vst.system) || (i == VST_CUSTOM && self.config.vst.custom),
            Sec::ClockOut => s.midi_outs.get(i).is_some_and(|p| self.config.midi.clock_out.contains(p)),
            _ => self.config_selected(s, sec) == Some(i),
        }
    }

    fn config_zones(&self, s: &ConfigSheet, w: i32) -> Zones {
        zones(w, s.lens(), &s.rates, self.out_pairs(), self.vst_instruments().len())
    }

    pub(crate) fn save_config(&mut self) -> Result<(), String> {
        match file() {
            Some(f) => self.config.save_to(&f),
            None => Ok(()),
        }
    }

    /// Cierra el audio y lo abre con otra interfaz u otra frecuencia. Las
    /// máquinas y el mixer siguen como estaban; con otra frecuencia, los
    /// efectos se vuelven a crear.
    fn apply_audio(&mut self, s: &mut ConfigSheet, audio: AudioConfig) {
        let rate = self.engine.sample_rate;
        let opened = self.engine.reopen(&audio);
        if self.engine.sample_rate != rate {
            for m in self.machines.iter_mut() {
                m.audio_ready(self.engine.sample_rate, tele_engine::MAX_BLOCK);
            }
            self.push_mixer();
        }
        // La salida nueva puede tener menos pares: la escucha se acomoda.
        self.push_cue();
        s.refresh(&self.engine, &self.config.midi);
        s.notice = match opened {
            Err(e) => format!("{}: {e}", t("config.error")),
            // Lo que no abrió no se guarda: queda lo que andaba.
            Ok(()) if self.engine.audio_error.is_some() => audio_note(&AudioPrefs::default(), &self.engine),
            Ok(()) => {
                self.config.audio = AudioPrefs::from_engine(&self.engine.audio);
                let saved = self.save_config().err().map(|e| format!("{}: {e}", t("save.error")));
                saved.unwrap_or_else(|| audio_note(&AudioPrefs::from_engine(&audio), &self.engine))
            }
        };
    }

    fn set_cue(&mut self, s: &mut ConfigSheet, cue: Cue) {
        self.config.cue = Cue { out: cue.out.max(1), level: cue.level.min(127) };
        self.push_cue();
        if let Err(e) = self.save_config() {
            s.notice = format!("{}: {e}", t("save.error"));
        }
    }

    fn set_metro(&mut self, s: &mut ConfigSheet, metro: Metro) {
        self.config.metronome = Metro { level: metro.level.min(127), ..metro };
        self.push_metronome();
        if let Err(e) = self.save_config() {
            s.notice = format!("{}: {e}", t("save.error"));
        }
    }

    /// Pone una paleta: se ve en el próximo cuadro.
    fn set_palette(&mut self, s: &mut ConfigSheet, i: usize) {
        palettes::wear(&PALETTES[i]);
        self.config.palette = PALETTES[i].id.to_string();
        if let Err(e) = self.save_config() {
            s.notice = format!("{}: {e}", t("save.error"));
        }
    }

    /// El nivel de una de las dos barras, y cómo se pone.
    fn config_level(&self, sec: Sec) -> i32 {
        (if sec == Sec::MetroLevel { self.config.metronome.level } else { self.config.cue.level }) as i32
    }

    fn set_config_level(&mut self, s: &mut ConfigSheet, sec: Sec, level: i32) {
        let level = level.clamp(0, 127) as u8;
        if sec == Sec::MetroLevel {
            self.set_metro(s, Metro { level, ..self.config.metronome });
        } else {
            self.set_cue(s, Cue { level, ..self.config.cue });
        }
    }

    /// Elige la opción `i` de una parte.
    fn config_choose(&mut self, s: &mut ConfigSheet, sec: Sec, i: usize) {
        if i >= self.config_count(s, sec) {
            return;
        }
        s.focus = (sec, i);
        s.reveal();
        if sec != Sec::ClockOut && self.config_selected(s, sec) == Some(i) {
            return;
        }
        let mut audio = self.engine.audio.clone();
        match sec {
            Sec::Output => audio.output = Some(s.devices.outputs[i].clone()),
            Sec::Input => audio.input = i.checked_sub(1).map(|k| s.devices.inputs[k].clone()),
            Sec::Rate => audio.sample_rate = Some(s.rates[i]),
            Sec::Buffer => audio.buffer = i.checked_sub(1).map(|k| tele_engine::BUFFER_SIZES[k]),
            Sec::CueOut => return self.set_cue(s, Cue { out: i as u8 + 1, ..self.config.cue }),
            Sec::CueLevel | Sec::MetroLevel => return,
            Sec::Tuning => return,
            Sec::Follow(k) => {
                if let Some(&m) = self.vst_instruments().get(k) {
                    let now = self.machines[m].follow().unwrap_or_default();
                    self.machines[m].set_follow(follow_after(now, i));
                }
                return;
            }
            Sec::Palette => return self.set_palette(s, i),
            Sec::MetroOut => return self.set_metro(s, Metro { out: if i == 1 { MetroOut::Main } else { MetroOut::Cue }, ..self.config.metronome }),
            Sec::ClockOut | Sec::ClockIn | Sec::Sync => return self.config_midi(s, sec, i),
            Sec::Vst => return self.config_vst(s, i),
        }
        self.apply_audio(s, audio);
    }

    /// Los VST: prende o apaga dónde se buscan, elige la carpeta propia (con
    /// el diálogo del sistema) o arranca el escaneo.
    fn config_vst(&mut self, s: &mut ConfigSheet, i: usize) {
        s.notice.clear();
        match i {
            VST_SYSTEM => self.config.vst.system = !self.config.vst.system,
            VST_CUSTOM => self.config.vst.custom = !self.config.vst.custom,
            VST_BROWSE if !self.config.vst.custom => return,
            VST_BROWSE => {
                let start = self.config.vst.folder.clone().map(std::path::PathBuf::from);
                match tele_vst::choose_folder(start.as_deref()) {
                    Some(dir) => self.config.vst.folder = Some(dir.to_string_lossy().into_owned()),
                    None => return,
                }
            }
            _ => return self.vst_rescan(),
        }
        if let Err(e) = self.save_config() {
            s.notice = format!("{}: {e}", t("save.error"));
        }
    }

    /// Elige (o, en CLOCK OUT, marca y desmarca) la opción `i` de una parte de MIDI.
    fn config_midi(&mut self, s: &mut ConfigSheet, sec: Sec, i: usize) {
        let midi = &mut self.config.midi;
        match sec {
            Sec::ClockOut => {
                let port = s.midi_outs[i].clone();
                if midi.clock_out.contains(&port) {
                    midi.clock_out.retain(|p| *p != port);
                } else {
                    midi.clock_out.push(port);
                }
            }
            Sec::ClockIn => midi.clock_in = i.checked_sub(1).map(|k| s.midi_ins[k].clone()),
            _ => (midi.sync, midi.link) = (i == 1, i == 2),
        }
        s.notice.clear();
        if let Err(e) = self.save_config() {
            s.notice = format!("{}: {e}", t("save.error"));
        }
        self.sync_routes();
        if let Some(note) = self.sync_master() {
            s.notice = note;
        }
        s.refresh_midi(&self.config.midi);
    }

    /// Con la hoja abierta, lleva el foco a MIDI CLOCK IN.
    pub(crate) fn config_focus_clock_in(&mut self) {
        if let Some(mut s) = self.config_sheet.take() {
            self.config_focus(&mut s, Sec::ClockIn);
            self.config_sheet = Some(s);
        }
    }

    /// Abre una solapa, con el foco en su primera parte.
    fn config_tab(&self, s: &mut ConfigSheet, tab: Tab) {
        self.config_focus(s, tab.secs(0)[0]);
    }

    fn config_focus(&self, s: &mut ConfigSheet, sec: Sec) {
        s.focus = (sec, self.config_selected(s, sec).unwrap_or(0));
        s.reveal();
    }

    pub(crate) fn config_key(&mut self, key: KeyEvent) {
        let Some(mut s) = self.config_sheet.take() else { return };
        let (sec, i) = s.focus;
        if s.typing.is_some() {
            match key.code {
                KeyCode::Esc => s.typing = None,
                KeyCode::Enter => self.type_tuning(&mut s),
                code => s.typing.iter_mut().for_each(|f| f.key(code)),
            }
            self.config_sheet = Some(s);
            return;
        }
        let order = sec.tab().secs(self.vst_instruments().len());
        let at = order.iter().position(|o| *o == sec).unwrap_or(0);
        let list = LISTS.contains(&sec);
        let bar = matches!(sec, Sec::CueLevel | Sec::MetroLevel);
        let tab = TABS.iter().position(|k| *k == sec.tab()).unwrap_or(0);
        let count = self.config_count(&s, sec);
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Tab => self.config_tab(&mut s, TABS[(tab + 1) % TABS.len()]),
            KeyCode::BackTab => self.config_tab(&mut s, TABS[(tab + TABS.len() - 1) % TABS.len()]),
            KeyCode::Up if list && i > 0 => s.focus.1 = i - 1,
            KeyCode::Down if list && i + 1 < count => s.focus.1 = i + 1,
            KeyCode::Up if sec == Sec::Palette => s.focus.1 = i.checked_sub(SWATCH_COLS).unwrap_or(i),
            KeyCode::Down if sec == Sec::Palette => s.focus.1 = if i + SWATCH_COLS < count { i + SWATCH_COLS } else { i },
            KeyCode::Up if at > 0 => self.config_focus(&mut s, order[at - 1]),
            KeyCode::Down if at + 1 < order.len() => self.config_focus(&mut s, order[at + 1]),
            KeyCode::Left if sec == Sec::Tuning => self.set_tuning(self.setup.tuning - 1.0),
            KeyCode::Right if sec == Sec::Tuning => self.set_tuning(self.setup.tuning + 1.0),
            KeyCode::Enter if sec == Sec::Tuning => s.typing = Some(Field::default()),
            KeyCode::Char(c) if sec == Sec::Tuning && c.is_ascii_digit() => {
                let mut field = Field::default();
                field.key(key.code);
                s.typing = Some(field);
            }
            KeyCode::Left if bar => self.set_config_level(&mut s, sec, self.config_level(sec) - 1),
            KeyCode::Right if bar => self.set_config_level(&mut s, sec, self.config_level(sec) + 1),
            KeyCode::Left if !list => s.focus.1 = i.saturating_sub(1),
            KeyCode::Right if !list && i + 1 < count => s.focus.1 = i + 1,
            KeyCode::Enter | KeyCode::Char(' ') => self.config_choose(&mut s, sec, i),
            _ => {}
        }
        s.reveal();
        self.config_sheet = Some(s);
    }

    pub(crate) fn config_mouse(&mut self, e: MouseEvent, w: i32) {
        let Some(mut s) = self.config_sheet.take() else { return };
        let z = self.config_zones(&s, w);
        let tab = s.focus.0.tab();
        let on = |r: Rect| r.contains(e.x, e.y);
        // Las partes de las otras solapas están en el mismo lugar: no cuentan.
        let at = |sec: Sec, r: Rect| sec.tab() == tab && on(r);
        let bars = [(Sec::CueLevel, z.level), (Sec::MetroLevel, z.metro_level)];
        let bar = bars.iter().find(|(sec, r)| at(*sec, *r)).copied();
        let list = z.lists.iter().zip(LISTS).position(|(r, sec)| at(sec, *r) && r.h > 0);
        let a4_at = |x: i32| tele_core::A4_RANGE.0 + ((x - z.a4.x) as f64 / A4_PX as f64).round();
        // Un clic en otro lado confirma lo que se estaba escribiendo.
        if e.kind == MouseKind::Down {
            self.type_tuning(&mut s);
        }
        match e.kind {
            MouseKind::Down if !on(z.r) => return,
            MouseKind::Down if z.tabs.iter().any(|r| on(*r)) => {
                let k = z.tabs.iter().position(|r| on(*r)).unwrap_or(0);
                if TABS[k] != tab {
                    self.config_tab(&mut s, TABS[k]);
                }
            }
            MouseKind::Down if at(Sec::Tuning, z.a4) => {
                (s.focus, s.drag) = ((Sec::Tuning, 0), Some(Sec::Tuning));
                self.set_tuning(a4_at(e.x));
            }
            MouseKind::Down if at(Sec::Tuning, z.a4_value) => (s.focus, s.typing) = ((Sec::Tuning, 0), Some(Field::default())),
            MouseKind::Move if s.drag == Some(Sec::Tuning) => self.set_tuning(a4_at(e.x)),
            MouseKind::Wheel(lines) if at(Sec::Tuning, z.a4) || at(Sec::Tuning, z.a4_value) => {
                self.set_tuning(self.setup.tuning + if tele_gfx::turn(lines) > 0.0 { 1.0 } else { -1.0 });
            }
            MouseKind::Down if bar.is_some() => {
                let (sec, r) = bar.unwrap_or(bars[0]);
                (s.focus, s.drag) = ((sec, 0), Some(sec));
                self.set_config_level(&mut s, sec, (e.x - r.x) / LEVEL_PX);
            }
            MouseKind::Move if s.drag.is_some() => {
                let (sec, r) = bars.iter().find(|(sec, _)| Some(*sec) == s.drag).copied().unwrap_or(bars[0]);
                self.set_config_level(&mut s, sec, (e.x - r.x) / LEVEL_PX);
            }
            MouseKind::Up => s.drag = None,
            MouseKind::Down => {
                if let Some(k) = list {
                    let row = s.top[k] + ((e.y - z.lists[k].y) / ROW_H) as usize;
                    self.config_choose(&mut s, LISTS[k], row);
                } else {
                    let rows = [
                        (Sec::Rate, &z.rates),
                        (Sec::Buffer, &z.buffers),
                        (Sec::CueOut, &z.cue_outs),
                        (Sec::Palette, &z.palettes),
                        (Sec::Sync, &z.syncs),
                        (Sec::MetroOut, &z.metro_outs),
                        (Sec::Vst, &z.vst),
                    ];
                    let follows = z.follows.iter().enumerate().map(|(k, keys)| (Sec::Follow(k), keys));
                    let hit = rows.into_iter().chain(follows).find_map(|(sec, keys)| Some((sec, keys.iter().position(|r| at(sec, *r))?)));
                    if let Some((sec, i)) = hit {
                        self.config_choose(&mut s, sec, i);
                    }
                }
            }
            MouseKind::Wheel(lines) if bar.is_some() => {
                let lines = tele_gfx::turn(lines);
                let (sec, _) = bar.unwrap_or(bars[0]);
                self.set_config_level(&mut s, sec, self.config_level(sec) + if lines > 0.0 { 5 } else { -5 });
            }
            MouseKind::Wheel(lines) => {
                if let Some(k) = list {
                    let max = s.list_len(k).saturating_sub(LIST_ROWS) as i32;
                    s.top[k] = (s.top[k] as i32 - if lines > 0.0 { 1 } else { -1 }).clamp(0, max) as usize;
                }
            }
            _ => {}
        }
        self.config_sheet = Some(s);
    }

    pub(crate) fn draw_config(&self, c: &mut Canvas) {
        let Some(s) = &self.config_sheet else { return };
        let z = self.config_zones(s, c.w as i32);
        let r = z.r;
        sheet(c, r, t("config.title"));
        text_r(c, r.x + r.w - 12, r.y + 4, t("config.close"), tok::label_dim());

        // Las solapas; la abierta, apretada.
        let tab = s.focus.0.tab();
        for (b, k) in z.tabs.iter().zip(TABS) {
            skin::chip_label(c, *b, k.label(), k == tab, tok::lit());
        }
        c.rect(r.x + 12, z.tabs[0].y + CHIP_H + 8, r.w - 24, 1, skin::rule());
        if matches!(tab, Tab::Audio | Tab::Midi) {
            let top = z.tabs[0].y + CHIP_H + 18;
            c.rect(z.split, top, 1, z.notice_y - 8 - top, skin::rule());
        }
        // La leyenda de cada parte; la del foco, en tinta.
        for &(sec, x, y) in z.labels.iter().filter(|(sec, ..)| sec.tab() == tab) {
            let here = s.focus.0 == sec || matches!((s.focus.0, sec), (Sec::Follow(_), Sec::Follow(_)));
            text(c, x, y, sec.title(), if here { tok::ink() } else { tok::label_dim() });
        }
        match tab {
            Tab::Audio => self.draw_audio(c, s, &z),
            Tab::Midi => self.draw_midi(c, s, &z),
            Tab::Plugins => self.draw_plugins(c, s, &z),
            Tab::Look => self.draw_look(c, s, &z),
            Tab::Project => self.draw_project(c, s, &z),
        }

        // Hasta dos avisos, uno por renglón.
        for (i, note) in s.notice.split(" · ").filter(|n| !n.is_empty()).take(2).enumerate() {
            text(c, r.x + 16, z.notice_y + i as i32 * 18, &fit(note, r.w - 32), tok::alert());
        }
        // La versión que está corriendo, contra el borde.
        let version = concat!("telesintesis ", env!("CARGO_PKG_VERSION"));
        let vw = text_w(version);
        let kept = match tab {
            Tab::Project => t("config.in_project").to_string(),
            _ => format!("{} ~/.telesintesis/config.toml", t("config.global")),
        };
        text(c, r.x + r.w - 16 - vw, z.notice_y + 42, version, tok::label());
        text(c, r.x + 16, z.notice_y + 42, &fit(&kept, r.w - 48 - vw), tok::label_dim());
        text(c, r.x + 16, z.notice_y + 62, &fit(t("config.hint"), r.w - 32), tok::label_dim());
    }

    fn draw_lists(&self, c: &mut Canvas, s: &ConfigSheet, z: &Zones) {
        let tab = s.focus.0.tab();
        // Las listas, cada una en su visor: interfaces de audio y puertos MIDI.
        for (k, area) in z.lists.iter().enumerate() {
            let (sec, len) = (LISTS[k], s.list_len(k));
            if sec.tab() != tab {
                continue;
            }
            if area.h > 0 {
                skin::screen(c, Rect { x: area.x - 1, y: area.y - 1, w: area.w + 2, h: area.h + 2 });
            }
            if len == 0 {
                text(c, area.x + 10, area.y + 1, t("config.no_ports"), if area.h > 0 { glass(0.35) } else { tok::off() });
            }
            for (row, i) in (s.top[k]..len).take(LIST_ROWS).enumerate() {
                let y = area.y + row as i32 * ROW_H;
                let (chosen, focus) = (self.config_checked(s, sec, i), s.focus == (sec, i));
                let ink = skin::row(c, Rect { x: area.x, y, w: area.w, h: ROW_H - 1 }, focus);
                let (name, note) = match (sec, i) {
                    (Sec::Output, i) => (s.devices.outputs[i].clone(), (s.devices.default_output.as_ref() == Some(&s.devices.outputs[i])).then(|| t("config.default"))),
                    (Sec::Input | Sec::ClockIn, 0) => (t("config.none").to_string(), None),
                    (Sec::Input, i) => (s.devices.inputs[i - 1].clone(), None),
                    (Sec::ClockOut, i) => (crate::midimenu::port_label(&s.midi_outs[i]), (i >= s.midi_live[0]).then(|| t("config.not_connected"))),
                    (_, i) => (crate::midimenu::port_label(&s.midi_ins[i - 1]), (i > s.midi_live[1]).then(|| t("config.not_connected"))),
                };
                // La elegida, con su luz. CLOCK OUT se marca de a varios:
                // casillas en vez de redondeles.
                mark(c, area.x + 10, y + 1, chosen, sec == Sec::ClockOut);
                let name = fit(&name, area.w - 40 - note.map_or(0, |n| text_w(n) + 16));
                text(c, area.x + 30, y + 1, &name, if chosen { tok::lit() } else { ink });
                if let Some(note) = note {
                    text_r(c, area.x + area.w - 10, y + 1, note, glass(0.4));
                }
            }
            if len > LIST_ROWS {
                let range = format!("{}–{} / {len}", s.top[k] + 1, (s.top[k] + LIST_ROWS).min(len));
                text_r(c, area.x + area.w, z.label(sec).1, &range, tok::label_dim());
            }
        }
    }

    fn draw_keys(&self, c: &mut Canvas, s: &ConfigSheet, z: &Zones) {
        let tab = s.focus.0.tab();
        // Frecuencia de muestreo, buffer, par de salida de la escucha…: una
        // fila de teclas, apretada la elegida.
        let rate_labels: Vec<String> = s.rates.iter().map(|r| rate_label(*r).to_lowercase()).collect();
        let pair_labels: Vec<String> = (0..z.cue_outs.len()).map(pair_label).collect();
        let chip_rows = [
            (Sec::Rate, &z.rates, rate_labels),
            (Sec::Buffer, &z.buffers, buffer_labels()),
            (Sec::CueOut, &z.cue_outs, pair_labels),
            (Sec::Sync, &z.syncs, sync_labels()),
            (Sec::MetroOut, &z.metro_outs, metro_labels()),
        ];
        for (sec, rects, labels) in chip_rows.into_iter().filter(|(sec, ..)| sec.tab() == tab) {
            let selected = self.config_selected(s, sec);
            for (i, (b, label)) in rects.iter().zip(&labels).enumerate() {
                skin::chip_label(c, *b, label, selected == Some(i), tok::lit());
                if s.focus == (sec, i) {
                    focus_ring(c, *b);
                }
            }
        }
    }

    fn draw_audio(&self, c: &mut Canvas, s: &ConfigSheet, z: &Zones) {
        let r = z.r;
        self.draw_lists(c, s, z);
        self.draw_keys(c, s, z);
        // Al lado del buffer: lo que está pidiendo la interfaz, en cuadros y en ms.
        let block = self.engine.status().block();
        if let Some(last) = z.buffers.last().filter(|_| block > 0) {
            let ms = block as f64 * 1000.0 / self.engine.sample_rate.max(1.0) as f64;
            readout(c, last.x + last.w + 12, last.y + 1, &format!("{block} · {ms:.1} ms"), glass(0.7));
        }
        // Sin frecuencias que ofrecer, se muestra la que hay.
        if s.rates.is_empty() {
            readout(c, z.label(Sec::Rate).0, z.label(Sec::Rate).1 + 23, &rate_label(self.engine.sample_rate as u32).to_lowercase(), tok::lit());
        }

        // Nivel de la escucha y del metrónomo: un fader acostado, con la marca
        // de la unidad en 100, y el valor en su visor.
        let tick = skin::mix(tok::panel(), tok::label(), 0.25);
        for (sec, b) in [(Sec::CueLevel, z.level), (Sec::MetroLevel, z.metro_level)] {
            let level = self.config_level(sec);
            for k in (0..=127).step_by(25) {
                c.rect(b.x + k * LEVEL_PX, b.y + 1, 1, 4, if k == 100 { tok::focus() } else { tick });
            }
            skin::slot(c, b.x - 3, b.y + 9, b.w + 6, 4);
            c.rect(b.x, b.y + 10, level * LEVEL_PX, 2, glass(0.6));
            skin::fader_cap(c, b.x + level * LEVEL_PX, b.y + 11, 11, 16, true, if s.drag == Some(sec) { tok::lit() } else { tok::ink() });
            if s.focus.0 == sec {
                focus_ring(c, Rect { x: b.x - 6, y: b.y, w: b.w + 12, h: b.h + 1 });
            }
            readout(c, b.x + b.w + 16, b.y + 2, &level.to_string(), tok::lit());
        }
        // Al lado de CUE / MAIN: cómo se prende.
        if let Some(last) = z.metro_outs.last() {
            let x = last.x + last.w + 12;
            text(c, x, last.y + 2, &fit(t("config.metro_note"), r.x + r.w - x - 16), tok::label_dim());
        }
    }

    fn draw_midi(&self, c: &mut Canvas, s: &ConfigSheet, z: &Zones) {
        let r = z.r;
        self.draw_lists(c, s, z);
        self.draw_keys(c, s, z);
        let note = match (self.config.midi.link, self.config.midi.sync) {
            (true, _) => format!("link · {} {} · {}", self.engine.status().peers(), t("config.link_peers"), t("config.sync_link")),
            (_, true) => t("config.sync_ext").to_string(),
            _ => t("config.sync_int").to_string(),
        };
        text(c, z.split + 16, z.sync_note_y, &fit(&note, r.x + r.w - z.split - 32), tok::label_dim());
    }

    fn draw_plugins(&self, c: &mut Canvas, s: &ConfigSheet, z: &Zones) {
        let r = z.r;
        // Los VST: dos interruptores (prendidos, encendidos), elegir la carpeta
        // (apagado si no se usa una propia) y volver a escanear. Debajo, la
        // carpeta elegida y lo que encontró el último escaneo.
        let prefs = &self.config.vst;
        for (i, (b, label)) in z.vst.iter().zip(vst_labels()).enumerate() {
            let lit = self.config_checked(s, Sec::Vst, i) || (i == VST_RESCAN && self.vst.scanning());
            if i == VST_BROWSE && !prefs.custom {
                skin::chip(c, *b, false);
                text(c, b.x + 8, b.y, &label, tok::off());
            } else {
                skin::chip_label(c, *b, &label, lit, tok::lit());
            }
            if s.focus == (Sec::Vst, i) {
                focus_ring(c, *b);
            }
        }
        let (x, room) = (z.label(Sec::Vst).0, r.w - 32);
        let folder = prefs.folder.clone().unwrap_or_else(|| t("vst.no_folder").to_string());
        text(c, x, z.vst_note_y, &fit(&folder, room), if prefs.custom && prefs.folder.is_some() { tok::label() } else { tok::label_dim() });
        text(c, x, z.vst_note_y + 18, &fit(&self.vst.status(), room), if self.vst.scanning() { tok::lit() } else { tok::label_dim() });
    }

    fn draw_look(&self, c: &mut Canvas, s: &ConfigSheet, z: &Zones) {
        for (i, (b, p)) in z.palettes.iter().zip(&PALETTES).enumerate() {
            let worn = p == palettes::now();
            draw_swatch(c, *b, p, worn);
            if s.focus == (Sec::Palette, i) {
                focus_ring(c, *b);
            }
            text(c, b.x + b.w + 12, b.y + 2, t(p.name), if worn { tok::lit() } else { tok::label() });
        }
    }

    fn draw_project(&self, c: &mut Canvas, s: &ConfigSheet, z: &Zones) {
        // La afinación: un fader acostado con la marca de los 440, el número
        // (que se puede escribir) y cuánto es eso en centésimos de semitono.
        let (b, hz) = (z.a4, self.setup.tuning);
        let (low, high) = tele_core::A4_RANGE;
        let px = |hz: f64| b.x + ((hz - low) * A4_PX as f64).round() as i32;
        let tick = skin::mix(tok::panel(), tok::label(), 0.25);
        for k in (low as i32..=high as i32).step_by(10) {
            c.rect(px(k as f64), b.y + 1, 1, 4, if k as f64 == tele_core::A4 { tok::focus() } else { tick });
        }
        skin::slot(c, b.x - 3, b.y + 9, b.w + 6, 4);
        c.rect(b.x, b.y + 10, px(hz) - b.x, 2, glass(0.6));
        skin::fader_cap(c, px(hz), b.y + 11, 11, 16, true, if s.drag == Some(Sec::Tuning) { tok::lit() } else { tok::ink() });
        if s.focus.0 == Sec::Tuning && s.typing.is_none() {
            focus_ring(c, Rect { x: b.x - 6, y: b.y, w: b.w + 12, h: b.h + 1 });
        }
        let v = z.a4_value;
        let shown = format!("{hz:.1} hz");
        match &s.typing {
            Some(field) => field.draw(c, v.cx(), v.y, v.h, v.w, &shown),
            None => {
                skin::screen(c, v);
                text_r(c, v.x + v.w - 8, v.y + 1, &shown, tok::lit());
            }
        }
        let cents = 1200.0 * (hz / tele_core::A4).log2();
        let note = if cents == 0.0 { t("config.tuning_standard").to_string() } else { format!("{cents:+.0} cents").replace('-', "−") };
        text(c, v.x + v.w + 14, v.y + 1, &note, tok::label_dim());

        // Los instrumentos VST, uno por fila.
        let (x, y) = z.label(Sec::Follow(0));
        let vsts = self.vst_instruments();
        if vsts.is_empty() {
            text(c, x, y + 26, t("config.follow_none"), tok::off());
        }
        for (k, (keys, &m)) in z.follows.iter().zip(&vsts).enumerate() {
            let Some(first) = keys.first() else { continue };
            let name = self.machines[m].title().unwrap_or_else(|| self.instances[m].id.clone());
            text(c, x, first.y + 2, &fit(&name, first.x - x - 12), if s.focus.0 == Sec::Follow(k) { tok::ink() } else { tok::label() });
            let chosen = self.config_selected(s, Sec::Follow(k));
            let bend = self.machines[m].follow().and_then(|f| if let Follow::Bend(range) = f { Some(range) } else { None });
            for (i, (b, label)) in keys.iter().zip(follow_labels(bend.unwrap_or(BEND))).enumerate() {
                // El rango es un visor, apagado mientras no se usa.
                if i == FOLLOW_LESS + 1 {
                    skin::screen(c, *b);
                    c.text(b.cx() - text_w(&label) / 2, b.y + 2, &label, if bend.is_some() { tok::lit() } else { glass(0.35) });
                } else {
                    skin::chip_label(c, *b, &label, chosen == Some(i), tok::lit());
                }
                if s.focus == (Sec::Follow(k), i) {
                    focus_ring(c, *b);
                }
            }
        }
        let room = z.r.w - 32;
        text(c, x, z.follow_note_y, &fit(t("config.follow_hint"), room), tok::label_dim());
        text(c, x, z.follow_note_y + 18, &fit(t("config.follow_hint2"), room), tok::label_dim());
    }

    /// Par físico (0 = el principal) por el que sale la escucha: el elegido,
    /// o el último que tenga la interfaz si tiene menos.
    pub(crate) fn cue_pair(&self) -> usize {
        (self.config.cue.out.max(1) as usize - 1).min(self.out_pairs() - 1)
    }

    /// Salida y nivel de la escucha → motor. Y el metrónomo, que puede salir por ahí.
    pub(crate) fn push_cue(&mut self) {
        let (out, level) = (self.cue_pair() as u8, self.config.cue.level);
        self.engine.send(EngineCmd::Cue { out, level });
        self.push_metronome();
    }

    pub(crate) fn push_metronome(&mut self) {
        let m = self.config.metronome;
        self.engine.send(EngineCmd::Metronome { on: m.on, cue: m.out == MetroOut::Cue, level: m.level });
    }

    /// El botón CLICK de la barra de arriba: prende y apaga el metrónomo.
    pub(crate) fn toggle_metronome(&mut self) {
        self.config.metronome.on = !self.config.metronome.on;
        self.push_metronome();
        if let Err(e) = self.save_config() {
            self.toast = Some((std::time::Instant::now(), format!("{}: {e}", t("save.error"))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_round_trips_and_a_missing_or_broken_file_is_the_default() {
        let dir = std::env::temp_dir().join(format!("tele-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("config.toml");
        assert_eq!(Config::load_from(&file), Config::default());
        assert_eq!(Config::default().cue, Cue { out: 1, level: 100 });
        let config = Config {
            palette: "paper".into(),
            audio: AudioPrefs { output: Some("Scarlett 2i4 USB".into()), input: None, sample_rate: Some(44_100), buffer: Some(512) },
            cue: Cue { out: 2, level: 90 },
            metronome: Metro { on: true, out: MetroOut::Main, level: 70 },
            midi: MidiPrefs { clock_out: vec!["Scarlett 2i4 USB".into(), "IAC".into()], clock_in: Some("Digitakt".into()), sync: true, link: false },
            vst: crate::vst::VstPrefs { system: false, custom: true, folder: Some("/Volumes/Audio/VST".into()) },
        };
        config.save_to(&file).unwrap();
        assert_eq!(Config::load_from(&file), config);
        // Sin entrada no se escribe nada: al leer vuelve a ser «ninguna».
        assert!(!std::fs::read_to_string(&file).unwrap().contains("input ="));
        assert!(std::fs::read_to_string(&file).unwrap().contains("out = \"main\""));
        // La paleta de fábrica no se escribe.
        assert!(std::fs::read_to_string(&file).unwrap().starts_with("palette = \"paper\""));
        // Sin nada de MIDI elegido no se escribe la sección; ni la del metrónomo, si está como viene.
        Config::default().save_to(&file).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("[midi]"));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("palette"));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("[metronome]"));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("[vst]"), "los VST como vienen (carpetas del sistema) no se escriben");
        assert_eq!(Config::default().metronome, Metro { on: false, out: MetroOut::Cue, level: 100 });
        // Lo que falta en el archivo queda por defecto.
        std::fs::write(&file, "[audio]\ninput = \"Mic\"\n").unwrap();
        let partial = Config::load_from(&file);
        assert_eq!((partial.audio.input.as_deref(), partial.audio.output, partial.cue), (Some("Mic"), None, Cue::default()));
        std::fs::write(&file, "esto no es toml [").unwrap();
        assert_eq!(Config::load_from(&file), Config::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sample_rates_read_as_kilohertz() {
        assert_eq!([44_100, 48_000, 88_200, 192_000].map(rate_label), ["44.1 kHz", "48 kHz", "88.2 kHz", "192 kHz"]);
    }

    #[test]
    fn every_tab_lays_out_its_parts_inside_the_sheet_without_overlap() {
        for (rows, pairs, vsts) in [([1, 1, 0, 1], 1, 0), ([3, 4, 2, 3], 2, 1), ([20, 20, 20, 20], 4, 6), ([2, 2, 2, 2], 11, 2), ([2, 2, 2, 2], 16, 6)] {
            let z = zones(1200, rows, &tele_engine::SAMPLE_RATES, pairs, vsts);
            assert!(z.r.y + z.r.h <= 800 - 8 && z.notice_y + 62 + 16 < z.r.y + z.r.h);
            assert!(z.tabs.len() == TABS.len() && z.tabs.windows(2).all(|w| w[0].x + w[0].w < w[1].x));
            let bars = [(Sec::CueLevel, z.level), (Sec::MetroLevel, z.metro_level), (Sec::Tuning, z.a4), (Sec::Tuning, z.a4_value)];
            let rows = [(Sec::Rate, &z.rates), (Sec::Buffer, &z.buffers), (Sec::CueOut, &z.cue_outs), (Sec::Palette, &z.palettes), (Sec::Sync, &z.syncs), (Sec::MetroOut, &z.metro_outs), (Sec::Vst, &z.vst)];
            let mut parts: Vec<(Sec, Rect)> = bars.to_vec();
            parts.extend(LISTS.into_iter().zip(z.lists).filter(|(_, r)| r.h > 0));
            parts.extend(rows.into_iter().flat_map(|(sec, keys)| keys.iter().map(move |r| (sec, *r))));
            parts.extend(z.follows.iter().enumerate().flat_map(|(k, keys)| keys.iter().map(move |r| (Sec::Follow(k), *r))));
            // Los títulos también ocupan su renglón.
            parts.extend(z.labels.iter().map(|&(sec, x, y)| (sec, Rect { x, y, w: 100, h: 16 })));
            for (i, (sec, a)) in parts.iter().enumerate() {
                assert!(a.x > z.r.x && a.x + a.w < z.r.x + z.r.w && a.y >= z.tabs[0].y + CHIP_H + 8 && a.y + a.h <= z.notice_y, "{sec:?} se sale: {a:?}");
                for (other, b) in parts[i + 1..].iter().filter(|(o, _)| o.tab() == sec.tab()) {
                    let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                    assert!(apart, "{sec:?} {a:?} pisa {other:?} {b:?}");
                }
            }
            // En las solapas de dos columnas, cada una en la suya.
            assert!(z.rates.iter().chain(&z.buffers).chain(&z.lists).all(|b| b.x + b.w < z.split) && z.cue_outs.iter().all(|b| b.x > z.split));
            assert!(z.sync_note_y > z.syncs[0].y + CHIP_H && z.vst_note_y > z.vst[0].y + CHIP_H && z.follow_note_y + 34 < z.notice_y);
        }
    }

    #[test]
    fn the_bend_range_of_a_plugin_goes_one_semitone_at_a_time() {
        assert_eq!([0, 1, 2, 3, 5].map(|i| follow_after(Follow::Off, i)), [Follow::Off, Follow::Note, Follow::Bend(2), Follow::Bend(2), Follow::Bend(2)]);
        assert_eq!([2, 3, 4, 5].map(|i| follow_after(Follow::Bend(7), i)), [7, 6, 7, 8].map(Follow::Bend));
        assert_eq!((follow_after(Follow::Bend(1), FOLLOW_LESS), follow_after(Follow::Bend(48), FOLLOW_MORE)), (Follow::Bend(1), Follow::Bend(48)));
    }

    #[test]
    fn every_part_belongs_to_the_tab_that_lists_it() {
        for tab in TABS {
            let secs = tab.secs(3);
            assert!(!secs.is_empty() && secs.iter().all(|s| s.tab() == tab));
        }
        assert_eq!(Tab::Project.secs(2), [Sec::Tuning, Sec::Follow(0), Sec::Follow(1)]);
    }

    #[test]
    fn long_lists_scroll_to_keep_the_focus_in_view() {
        let mut s = ConfigSheet::new(String::new());
        s.devices.outputs = (0..10).map(|i| format!("out {i}")).collect();
        s.focus.1 = 8;
        s.reveal();
        assert_eq!(s.top, [3, 0, 0, 0]);
        s.focus.1 = 1;
        s.reveal();
        assert_eq!(s.top, [1, 0, 0, 0]);
        // Las listas de entradas tienen una fila más: «ninguna».
        assert_eq!(s.lens(), [10, 1, 0, 1]);
        // Un puerto elegido que no está conectado igual aparece, al final.
        s.midi_outs = vec!["A".into()];
        s.midi_live = [1, 0];
        s.focus = (Sec::ClockOut, 0);
        s.reveal();
        assert_eq!(s.top, [1, 0, 0, 0]);
    }
}
