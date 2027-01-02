//! La configuración general del programa: qué interfaz de audio se usa para
//! salir y para entrar, a qué frecuencia de muestreo, por dónde va la
//! escucha (CUE) y el MIDI clock: a qué puertos sale el del composer, de
//! cuál se recibe y si el transporte lo sigue; y la paleta de colores. No es
//! del proyecto: vale para todos y vive en `~/.telesintesis/config.toml`. Se
//! cambia en la hoja que abre el botón CONFIG de la barra de arriba, y cada
//! cambio se aplica y se guarda en el momento.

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

/// Las partes de la hoja: las de audio a la izquierda, de arriba hacia
/// abajo, y las de MIDI a la derecha.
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
}

const ORDER: [Sec; 13] = [
    Sec::Output,
    Sec::Input,
    Sec::Rate,
    Sec::Buffer,
    Sec::CueOut,
    Sec::CueLevel,
    Sec::Palette,
    Sec::ClockOut,
    Sec::ClockIn,
    Sec::Sync,
    Sec::MetroOut,
    Sec::MetroLevel,
    Sec::Vst,
];
/// Las opciones de la parte de VST, en orden.
const VST_SYSTEM: usize = 0;
const VST_CUSTOM: usize = 1;
const VST_BROWSE: usize = 2;
const VST_RESCAN: usize = 3;
/// Las partes de la columna de la izquierda (las primeras de [`ORDER`]).
const LEFT_SECS: usize = 7;
/// El ancho de la muestra de una paleta.
const SWATCH_W: i32 = 54;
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
}

impl ConfigSheet {
    fn new(notice: String) -> Self {
        Self { devices: AudioDevices::default(), midi_outs: Vec::new(), midi_ins: Vec::new(), midi_live: [0; 2], rates: Vec::new(), focus: (Sec::Output, 0), top: [0; 4], notice, drag: None }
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

/// Dónde cae cada parte de la hoja (lo usan el dibujo y los clics).
struct Zones {
    r: Rect,
    /// Dónde empieza la columna de MIDI.
    split: i32,
    /// y del título de cada parte, en el orden de [`ORDER`].
    labels: [i32; 13],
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
    notice_y: i32,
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

fn sync_labels() -> Vec<String> {
    vec!["int".to_string(), "ext".to_string(), "link".to_string()]
}

fn pair_label(pair: usize) -> String {
    format!("{}-{}", pair * 2 + 1, pair * 2 + 2)
}

fn zones(w: i32, rows: [usize; 4], rates: &[u32], pairs: usize) -> Zones {
    let pw = 1160.min(w - 32);
    let x = (w - pw) / 2;
    let cw = pw / 2;
    let mut labels = [0; 13];
    let mut lists = [Rect::default(); 4];
    // Audio, a la izquierda.
    let mut y = 40 + 34;
    for k in 0..2 {
        labels[k] = y;
        lists[k] = Rect { x: x + 12, y: y + 20, w: cw - 24, h: rows[k].min(LIST_ROWS) as i32 * ROW_H };
        y += 20 + lists[k].h + 16;
    }
    // `lift`: lo que ocuparon de más las filas de la sección de arriba.
    let mut chip_row = |i: usize, lift: i32| {
        y += lift;
        labels[i] = y;
        y += 22 + CHIP_H + 16;
        y - CHIP_H - 16
    };
    let rate_labels: Vec<String> = rates.iter().map(|r| rate_label(*r)).collect();
    let rates = chips(x + 16, chip_row(2, 0), &rate_labels);
    let buffers = chips(x + 16, chip_row(3, 0), &buffer_labels());
    let pair_labels: Vec<String> = (0..pairs).map(pair_label).collect();
    let cue_outs = chips_wrapped(x + 16, chip_row(4, 0), x + cw - 12, &pair_labels);
    let extra = cue_outs.last().map_or(0, |b| b.y - cue_outs[0].y);
    let level = Rect { x: x + 16, y: chip_row(5, extra), w: 127 * LEVEL_PX, h: CHIP_H };
    let py = chip_row(6, 0);
    let palettes = (0..PALETTES.len() as i32).map(|k| Rect { x: x + 16 + k * (SWATCH_W + 6), y: py, w: SWATCH_W, h: CHIP_H }).collect();
    // MIDI, a la derecha.
    let split = x + cw;
    let mut ry = 40 + 34;
    for (k, label) in [(2, 7), (3, 8)] {
        labels[label] = ry;
        lists[k] = Rect { x: split + 12, y: ry + 20, w: pw - cw - 24, h: rows[k].clamp(1, LIST_ROWS) as i32 * ROW_H };
        ry += 20 + lists[k].h + 16;
    }
    labels[9] = ry;
    let syncs = chips(split + 16, ry + 22, &sync_labels());
    let sync_note_y = ry + 22 + CHIP_H + 8;
    ry = sync_note_y + 18 + 16;
    // El metrónomo: por dónde sale y su nivel.
    labels[10] = ry;
    let metro_outs = chips(split + 16, ry + 22, &metro_labels());
    ry += 22 + CHIP_H + 16;
    labels[11] = ry;
    let metro_level = Rect { x: split + 16, y: ry + 22, w: 127 * LEVEL_PX, h: CHIP_H };
    ry += 22 + CHIP_H + 16;
    // Los VST: dónde se buscan y el botón de volver a escanear.
    labels[12] = ry;
    let vst = chips(split + 16, ry + 22, &vst_labels());
    let vst_note_y = ry + 22 + CHIP_H + 8;
    ry = vst_note_y + 36 + 12;
    let notice_y = y.max(ry);
    Zones { r: Rect { x, y: 40, w: pw, h: notice_y + 88 - 40 }, split, labels, lists, rates, buffers, cue_outs, level, palettes, syncs, sync_note_y, metro_outs, metro_level, vst, vst_note_y, notice_y }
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
        zones(w, s.lens(), &s.rates, self.out_pairs())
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

    fn config_focus(&self, s: &mut ConfigSheet, sec: Sec) {
        s.focus = (sec, self.config_selected(s, sec).unwrap_or(0));
        s.reveal();
    }

    pub(crate) fn config_key(&mut self, key: KeyEvent) {
        let Some(mut s) = self.config_sheet.take() else { return };
        let (sec, i) = s.focus;
        let at = ORDER.iter().position(|o| *o == sec).unwrap_or(0);
        let list = LISTS.contains(&sec);
        let bar = matches!(sec, Sec::CueLevel | Sec::MetroLevel);
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Tab => self.config_focus(&mut s, ORDER[(at + 1) % ORDER.len()]),
            KeyCode::BackTab => self.config_focus(&mut s, ORDER[(at + ORDER.len() - 1) % ORDER.len()]),
            KeyCode::Up if list && i > 0 => s.focus.1 = i - 1,
            KeyCode::Down if list && i + 1 < self.config_count(&s, sec) => s.focus.1 = i + 1,
            KeyCode::Up if at > 0 => self.config_focus(&mut s, ORDER[at - 1]),
            KeyCode::Down if at + 1 < ORDER.len() => self.config_focus(&mut s, ORDER[at + 1]),
            KeyCode::Left if bar => self.set_config_level(&mut s, sec, self.config_level(sec) - 1),
            KeyCode::Right if bar => self.set_config_level(&mut s, sec, self.config_level(sec) + 1),
            KeyCode::Left if !list => s.focus.1 = i.saturating_sub(1),
            KeyCode::Right if !list && i + 1 < self.config_count(&s, sec) => s.focus.1 = i + 1,
            KeyCode::Enter | KeyCode::Char(' ') => self.config_choose(&mut s, sec, i),
            _ => {}
        }
        s.reveal();
        self.config_sheet = Some(s);
    }

    pub(crate) fn config_mouse(&mut self, e: MouseEvent, w: i32) {
        let Some(mut s) = self.config_sheet.take() else { return };
        let z = self.config_zones(&s, w);
        let on = |r: Rect| r.contains(e.x, e.y);
        let bars = [(Sec::CueLevel, z.level), (Sec::MetroLevel, z.metro_level)];
        let bar = bars.iter().find(|(_, r)| on(*r)).copied();
        let list = z.lists.iter().position(|r| on(*r) && r.h > 0);
        match e.kind {
            MouseKind::Down if !on(z.r) => return,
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
                } else if let Some(i) = z.rates.iter().position(|r| on(*r)) {
                    self.config_choose(&mut s, Sec::Rate, i);
                } else if let Some(i) = z.buffers.iter().position(|r| on(*r)) {
                    self.config_choose(&mut s, Sec::Buffer, i);
                } else if let Some(i) = z.cue_outs.iter().position(|r| on(*r)) {
                    self.config_choose(&mut s, Sec::CueOut, i);
                } else if let Some(i) = z.palettes.iter().position(|r| on(*r)) {
                    self.config_choose(&mut s, Sec::Palette, i);
                } else if let Some(i) = z.syncs.iter().position(|r| on(*r)) {
                    self.config_choose(&mut s, Sec::Sync, i);
                } else if let Some(i) = z.metro_outs.iter().position(|r| on(*r)) {
                    self.config_choose(&mut s, Sec::MetroOut, i);
                } else if let Some(i) = z.vst.iter().position(|r| on(*r)) {
                    self.config_choose(&mut s, Sec::Vst, i);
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

        c.rect(z.split, r.y + 30, 1, r.h - 30 - 96, skin::rule());
        let titles = [
            "config.output",
            "config.input",
            "config.rate",
            "config.buffer",
            "config.cue_out",
            "config.cue_level",
            "config.palette",
            "config.clock_out",
            "config.clock_in",
            "config.sync",
            "config.metro_out",
            "config.metro_level",
            "config.vst",
        ];
        // La leyenda de cada parte; la del foco, en tinta.
        for (i, key) in titles.into_iter().enumerate() {
            let x = if i < LEFT_SECS { r.x + 16 } else { z.split + 16 };
            text(c, x, z.labels[i], t(key), if s.focus.0 == ORDER[i] { tok::ink() } else { tok::label_dim() });
        }

        // Las listas, cada una en su visor: interfaces de audio y puertos MIDI.
        for (k, area) in z.lists.iter().enumerate() {
            let (sec, len) = (LISTS[k], s.list_len(k));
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
                text_r(c, area.x + area.w, z.labels[ORDER.iter().position(|o| *o == sec).unwrap_or(0)], &range, tok::label_dim());
            }
        }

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
        for (sec, rects, labels) in chip_rows {
            let selected = self.config_selected(s, sec);
            for (i, (b, label)) in rects.iter().zip(&labels).enumerate() {
                skin::chip_label(c, *b, label, selected == Some(i), tok::lit());
                if s.focus == (sec, i) {
                    focus_ring(c, *b);
                }
            }
        }
        // Al lado del buffer: lo que está pidiendo la interfaz, en cuadros y en ms.
        let block = self.engine.status().block();
        if let Some(last) = z.buffers.last().filter(|_| block > 0) {
            let ms = block as f64 * 1000.0 / self.engine.sample_rate.max(1.0) as f64;
            readout(c, last.x + last.w + 12, last.y + 1, &format!("{block} · {ms:.1} ms"), glass(0.7));
        }
        // Sin frecuencias que ofrecer, se muestra la que hay.
        if s.rates.is_empty() {
            readout(c, r.x + 16, z.labels[2] + 23, &rate_label(self.engine.sample_rate as u32).to_lowercase(), tok::lit());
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
        // Las paletas: una muestra de cada una, y arriba el nombre de la que
        // tiene el foco (o de la puesta).
        for (i, (b, p)) in z.palettes.iter().zip(&PALETTES).enumerate() {
            draw_swatch(c, *b, p, p == palettes::now());
            if s.focus == (Sec::Palette, i) {
                focus_ring(c, *b);
            }
        }
        let named = if s.focus.0 == Sec::Palette { &PALETTES[s.focus.1.min(PALETTES.len() - 1)] } else { palettes::now() };
        if let (Some(at), Some(last)) = (ORDER.iter().position(|o| *o == Sec::Palette), z.palettes.last()) {
            text_r(c, last.x + last.w, z.labels[at], t(named.name), if named == palettes::now() { tok::lit() } else { tok::label_dim() });
        }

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
        let room = r.x + r.w - z.split - 32;
        let folder = prefs.folder.clone().unwrap_or_else(|| t("vst.no_folder").to_string());
        text(c, z.split + 16, z.vst_note_y, &fit(&folder, room), if prefs.custom && prefs.folder.is_some() { tok::label() } else { tok::label_dim() });
        text(c, z.split + 16, z.vst_note_y + 18, &fit(&self.vst.status(), room), if self.vst.scanning() { tok::lit() } else { tok::label_dim() });

        // Al lado de CUE / MAIN: cómo se prende.
        if let Some(last) = z.metro_outs.last() {
            let x = last.x + last.w + 12;
            text(c, x, last.y + 2, &fit(t("config.metro_note"), r.x + r.w - x - 16), tok::label_dim());
        }
        let note = match (self.config.midi.link, self.config.midi.sync) {
            (true, _) => format!("link · {} {} · {}", self.engine.status().peers(), t("config.link_peers"), t("config.sync_link")),
            (_, true) => t("config.sync_ext").to_string(),
            _ => t("config.sync_int").to_string(),
        };
        text(c, z.split + 16, z.sync_note_y, &fit(&note, r.x + r.w - z.split - 32), tok::label_dim());

        // Hasta dos avisos, uno por renglón.
        for (i, note) in s.notice.split(" · ").filter(|n| !n.is_empty()).take(2).enumerate() {
            text(c, r.x + 16, z.notice_y + i as i32 * 18, &fit(note, r.w - 32), tok::alert());
        }
        // La versión que está corriendo, contra el borde.
        let version = concat!("telesintesis ", env!("CARGO_PKG_VERSION"));
        let vw = text_w(version);
        text(c, r.x + r.w - 16 - vw, z.notice_y + 42, version, tok::label());
        text(c, r.x + 16, z.notice_y + 42, &fit(&format!("{} ~/.telesintesis/config.toml", t("config.global")), r.w - 48 - vw), tok::label_dim());
        text(c, r.x + 16, z.notice_y + 62, &fit(t("config.hint"), r.w - 32), tok::label_dim());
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
    fn the_sheet_lays_out_its_parts_top_to_bottom_without_overlap() {
        for (rows, pairs) in [([1, 1, 0, 1], 1), ([3, 4, 2, 3], 2), ([20, 20, 20, 20], 4), ([2, 2, 2, 2], 11), ([2, 2, 2, 2], 16)] {
            let z = zones(1200, rows, &tele_engine::SAMPLE_RATES, pairs);
            // Cada columna, de arriba hacia abajo.
            assert!(z.labels[..LEFT_SECS].windows(2).all(|w| w[0] < w[1]) && z.labels[LEFT_SECS..].windows(2).all(|w| w[0] < w[1]));
            for (k, label) in [(0, 0), (1, 1), (2, 7), (3, 8)] {
                assert_eq!(z.lists[k].h, rows[k].clamp(if k < 2 { 0 } else { 1 }, LIST_ROWS) as i32 * ROW_H);
                assert!(z.lists[k].y > z.labels[label] && z.lists[k].y + z.lists[k].h < z.labels[label + 1]);
            }
            // Las dos columnas no se pisan.
            assert!(z.lists[0].x + z.lists[0].w < z.split && z.lists[2].x > z.split);
            assert!(z.rates.windows(2).all(|w| w[0].x + w[0].w < w[1].x));
            assert!(z.rates.last().is_some_and(|b| b.x + b.w < z.split));
            assert_eq!((z.cue_outs.len(), z.syncs.len()), (pairs, 3));
            // Los pares de salida entran en su columna, en las filas que hagan falta.
            assert!(z.cue_outs.iter().all(|b| b.x + b.w < z.split && b.y + b.h < z.level.y));
            assert!(z.buffers.last().is_some_and(|b| b.x + b.w < z.split) && z.level.y > z.labels[5] && z.notice_y > z.level.y + z.level.h && z.notice_y > z.sync_note_y + 16);
            assert!(z.r.y + z.r.h <= 800 - 8 && z.notice_y + 62 + 16 < z.r.y + z.r.h);
            // Las muestras de las paletas, debajo del nivel de escucha y en su columna.
            assert!(z.palettes.len() == PALETTES.len() && z.palettes[0].y > z.level.y + z.level.h && z.notice_y > z.palettes[0].y + CHIP_H);
            assert!(z.palettes.last().is_some_and(|b| b.x + b.w < z.split - 8));
            // El metrónomo, debajo del clock del transporte y arriba de los avisos.
            assert!(z.metro_outs.len() == 2 && z.metro_outs[0].y > z.sync_note_y + 16 && z.metro_outs[0].x > z.split);
            assert!(z.metro_level.y > z.metro_outs[0].y + z.metro_outs[0].h && z.notice_y > z.metro_level.y + z.metro_level.h);
            // Los VST, al final de la columna: cuatro teclas en fila que entran, y sus dos renglones.
            assert!(z.vst.len() == 4 && z.vst[0].x > z.split && z.vst[0].y > z.metro_level.y + z.metro_level.h);
            assert!(z.vst.windows(2).all(|w| w[0].x + w[0].w < w[1].x) && z.vst[3].x + z.vst[3].w < z.r.x + z.r.w);
            assert!(z.vst_note_y > z.vst[0].y + z.vst[0].h && z.notice_y > z.vst_note_y + 34);
        }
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
