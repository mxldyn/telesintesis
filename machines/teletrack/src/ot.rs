//! Proyectos del Octatrack: abrirlos como un proyecto de teletrack y armar
//! uno a partir del de teletrack.
//!
//! Los bancos (`bankNN.work`) y los markers (`markers.work`) se leen con
//! `ot-tools-io`. `project.work` es texto y se lee acá, porque los proyectos
//! de octamax traen una versión de sistema que esa biblioteca rechaza, y
//! slots estáticos por encima del 128 (con sus slices en `project.256`).
//!
//! Lo que no tiene equivalente (retrigs, trigs de grabación, máquinas
//! Neighbor y Pickup, efectos sin par) se cuenta y se informa: nada se
//! descarta en silencio.

use crate::file::Song;
use crate::fx::{FxCatalog, to_u8};
use crate::model::*;
use ot_tools_io::{BankFile, MarkersFile, OctatrackFileIO};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Slots FLEX y STATIC del Octatrack (octamax lleva los estáticos a 256).
pub(crate) const FLEX_SLOTS: usize = 128;
const STATIC_SLOTS: usize = 256;
/// Tamaño de cada registro de `project.256` y dónde están sus datos.
const SETB_RECORD: usize = 0x448;
const SETB_SLICES: usize = 0x138;
const SETB_TRIM: usize = 0x438;
/// Frecuencia a la que el Octatrack cuenta el tempo de un sample.
pub(crate) const OT_RATE: f64 = 44_100.0;
/// Nivel de pista (LEVEL) de fábrica del Octatrack.
pub(crate) const OT_LEVEL: f32 = 108.0;

/// Tipos de máquina de una pista de audio.
pub(crate) const STATIC: u8 = 0;
pub(crate) const FLEX: u8 = 1;
pub(crate) const THRU: u8 = 2;
const NEIGHBOR: u8 = 3;
const PICKUP: u8 = 4;

/// Un slot de samples: FLEX 0..128, STATIC 0..256.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum SlotId {
    Flex(u8),
    Static(u8),
}

/// Recorte, loop y slices de un slot, en cuadros del archivo.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Marks {
    pub trim: (u32, u32),
    pub loop_point: u32,
    /// (inicio, fin, punto de loop o `u32::MAX`).
    pub slices: Vec<(u32, u32, u32)>,
}

/// Lo que `project.work` dice de un slot.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Slot {
    /// La ruta como está escrita (relativa a la carpeta del proyecto).
    pub path: String,
    /// 0 = no, 1 = sí, 2 = ida y vuelta.
    pub loop_mode: u8,
    /// 0 = sin estirar, 2 = normal, 3 = por golpes.
    pub ts_mode: u8,
    pub gain: u8,
    /// -1 = directo, 0 = el pattern, n = índice de la lista de pasos.
    pub quant: i32,
    pub bars_x100: u32,
    pub bpm_x24: u32,
    pub marks: Marks,
}

/// Un sample que entra al pool de teletrack, con lo que hay que escribir a
/// su lado.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PoolSource {
    pub file: PathBuf,
    pub slot: SlotId,
    pub marks: Marks,
    /// El slot da vueltas (LOOPMODE): sus slices llevan punto de loop.
    pub looped: bool,
    pub quant: u8,
    /// Tempo del sample, si el Octatrack lo estira.
    pub tempo: Option<f32>,
}

impl PoolSource {
    /// Los slices como los guarda teletrack (fracciones del archivo de
    /// `frames` cuadros), el loop del sample entero y si hay un recorte
    /// hecho slice.
    pub fn slices(&self, frames: usize) -> (Vec<crate::slices::Slice>, Option<f32>) {
        let n = frames.max(1) as f64;
        let at = |x: u32| (x as f64 / n).clamp(0.0, 1.0) as f32;
        let slice = |&(s, e, l): &(u32, u32, u32)| {
            let inside = l != u32::MAX && l >= s && l < e;
            let point = if inside { Some(((l - s) as f64 / (e - s).max(1) as f64) as f32) } else { self.looped.then_some(0.0) };
            (at(s), at(e), point)
        };
        let m = &self.marks;
        let mut slices: Vec<_> = m.slices.iter().filter(|s| s.1 > s.0).map(slice).collect();
        let trimmed = m.trim.1 > m.trim.0 && (m.trim.0 > 0 || (m.trim.1 as usize) < frames);
        if slices.is_empty() && trimmed {
            // El recorte del sample, como su único slice.
            let l = m.loop_point;
            slices.push(slice(&(m.trim.0, m.trim.1, if self.looped && l >= m.trim.0 && l < m.trim.1 { l } else { u32::MAX })));
        }
        let whole = (self.looped && slices.is_empty()).then(|| at(m.loop_point).min(crate::slices::LOOP_LAST));
        (slices, whole)
    }
}

/// Un proyecto del Octatrack convertido.
pub(crate) struct Imported {
    pub song: Song,
    pub pool: Vec<PoolSource>,
    pub mutes: [bool; ALL_TRACKS],
    pub last_pattern: usize,
    pub tempo: Option<f32>,
    /// Lo que no pasó, o pasó a medias, para mostrar.
    pub notes: Vec<String>,
}

/// Cuenta de lo que se pierde, por motivo, y dónde pasó.
#[derive(Default)]
pub(crate) struct Notes {
    found: BTreeMap<String, (usize, Vec<String>)>,
    /// Dónde se está ahora: banco, part o pattern, pista.
    here: String,
}

/// Cuántos lugares se nombran por motivo.
const PLACES: usize = 24;

impl Notes {
    pub(crate) fn at(&mut self, here: impl Into<String>) {
        self.here = here.into();
    }

    pub(crate) fn add(&mut self, what: impl Into<String>) {
        let e = self.found.entry(what.into()).or_default();
        e.0 += 1;
        if !self.here.is_empty() && e.1.last() != Some(&self.here) {
            e.1.push(self.here.clone());
        }
    }

    pub(crate) fn list(self) -> Vec<String> {
        self.found
            .into_iter()
            .map(|(what, (n, places))| {
                let count = if n > 1 { format!(" ×{n}") } else { String::new() };
                let more = if places.len() > PLACES { format!(" · +{}", places.len() - PLACES) } else { String::new() };
                let places = if places.is_empty() { String::new() } else { format!(" → {}{more}", places[..places.len().min(PLACES)].join(" · ")) };
                format!("{what}{count}{places}")
            })
            .collect()
    }
}

/// Las secciones de `project.work`: nombre y sus `CLAVE=valor`, en orden.
pub(crate) fn sections(text: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut out: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut open = false;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix("[/") {
            open = false;
            let _ = name;
        } else if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push((name.to_string(), Vec::new()));
            open = true;
        } else if let (true, Some((k, v)), Some(last)) = (open, line.split_once('='), out.last_mut()) {
            last.1.push((k.to_string(), v.to_string()));
        }
    }
    out
}

fn value<'a>(section: &'a [(String, String)], key: &str) -> Option<&'a str> {
    section.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn number(section: &[(String, String)], key: &str) -> Option<i64> {
    value(section, key)?.trim().parse().ok()
}

/// Lo que se lee de la carpeta de un proyecto, antes de convertirlo.
pub(crate) struct Project {
    pub dir: PathBuf,
    /// El sistema que lo guardó es octamax (escalas del arpegio, slots altos).
    pub octamax: bool,
    pub tempo: Option<f32>,
    pub slots: BTreeMap<SlotId, Slot>,
    pub banks: Vec<Option<BankFile>>,
    pub bank: usize,
    pub pattern: usize,
    pub mutes: (u8, u8),
}

fn be(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn marks_of(m: &ot_tools_io::markers::SlotMarkers) -> Marks {
    let n = (m.slice_count as usize).min(MAX_SLICES);
    Marks { trim: (m.trim_offset, m.trim_end), loop_point: m.loop_point, slices: m.slices.iter().take(n).map(|s| (s.trim_start, s.trim_end, s.loop_start)).collect() }
}

/// ¿Hay un proyecto del Octatrack en esta carpeta?
pub(crate) fn is_project(dir: &Path) -> bool {
    // Un `project.work` suelto no alcanza: tiene que haber algún banco.
    (dir.join("project.work").is_file() || dir.join("project.strd").is_file()) && (1..=16).any(|b| dir.join(format!("bank{b:02}.work")).is_file() || dir.join(format!("bank{b:02}.strd")).is_file())
}

impl Project {
    pub fn read(dir: &Path) -> Result<Self, String> {
        let file = ["project.work", "project.strd"].iter().map(|n| dir.join(n)).find(|p| p.is_file()).ok_or_else(|| format!("{}: no hay project.work", dir.display()))?;
        let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        // El Octatrack escribe los nombres en Latin-1, no en UTF-8.
        let text = match std::str::from_utf8(&bytes) {
            Ok(text) => std::borrow::Cow::Borrowed(text),
            Err(_) => std::borrow::Cow::Owned(bytes.iter().map(|&b| b as char).collect::<String>()),
        };
        let sections = sections(&text);
        let find = |name: &str| sections.iter().find(|(n, _)| n == name).map(|(_, s)| s.as_slice()).unwrap_or(&[]);
        let meta = find("META");
        if !value(meta, "TYPE").is_some_and(|t| t.contains("OCTATRACK")) {
            return Err(format!("{}: no es un proyecto de Octatrack", file.display()));
        }
        let named = value(meta, "OS_VERSION").is_some_and(|v| v.to_ascii_uppercase().contains("OCTAMAX"));
        let settings = find("SETTINGS");
        let states = find("STATES");
        let mut slots = BTreeMap::new();
        for (_, s) in sections.iter().filter(|(n, _)| n == "SAMPLE") {
            let (Some(kind), Some(n), Some(path)) = (value(s, "TYPE"), number(s, "SLOT"), value(s, "PATH")) else { continue };
            if path.trim().is_empty() || n < 1 {
                continue;
            }
            let id = match kind {
                // Los FLEX 129..136 son los buffers de las grabadoras.
                "FLEX" if n as usize <= FLEX_SLOTS => SlotId::Flex(n as u8 - 1),
                "STATIC" if n as usize <= STATIC_SLOTS => SlotId::Static((n - 1) as u8),
                _ => continue,
            };
            let get = |k: &str| number(s, k).unwrap_or(0);
            slots.insert(
                id,
                Slot {
                    path: path.trim().to_string(),
                    loop_mode: get("LOOPMODE") as u8,
                    ts_mode: get("TSMODE") as u8,
                    gain: number(s, "GAIN").unwrap_or(48) as u8,
                    quant: number(s, "TRIGQUANTIZATION").unwrap_or(-1) as i32,
                    bars_x100: get("TRIM_BARSx100") as u32,
                    bpm_x24: get("BPMx24") as u32,
                    marks: Marks::default(),
                },
            );
        }
        // Recortes y slices: los de siempre en markers, los altos en project.256.
        let markers = ["markers.work", "markers.strd"].iter().map(|n| dir.join(n)).find(|p| p.is_file());
        if let Some(m) = markers.and_then(|p| MarkersFile::from_data_file(&p).ok()) {
            for (id, slot) in slots.iter_mut() {
                match *id {
                    SlotId::Flex(i) => slot.marks = marks_of(&m.flex_slots[i as usize]),
                    SlotId::Static(i) if (i as usize) < 128 => slot.marks = marks_of(&m.static_slots[i as usize]),
                    _ => {}
                }
            }
        }
        if let Ok(high) = std::fs::read(dir.join("project.256")) {
            for (id, slot) in slots.iter_mut() {
                let SlotId::Static(i) = *id else { continue };
                let Some(rec) = (i as usize).checked_sub(128).and_then(|k| high.get(k * SETB_RECORD..(k + 1) * SETB_RECORD)) else { continue };
                let n = (be(rec, SETB_TRIM + 12) as usize).min(MAX_SLICES);
                slot.marks = Marks {
                    trim: (be(rec, SETB_TRIM), be(rec, SETB_TRIM + 4)),
                    loop_point: be(rec, SETB_TRIM + 8),
                    slices: (0..n).map(|k| (be(rec, SETB_SLICES + k * 12), be(rec, SETB_SLICES + k * 12 + 4), be(rec, SETB_SLICES + k * 12 + 8))).collect(),
                };
            }
        }
        let banks = (1..=16)
            .map(|b| {
                let path = [format!("bank{b:02}.work"), format!("bank{b:02}.strd")].into_iter().map(|n| dir.join(n)).find(|p| p.is_file())?;
                BankFile::from_data_file(&path).ok()
            })
            .collect();
        // octamax: lo dice el archivo, o lo delatan sus slots altos o una
        // escala del arpegio que el sistema de fábrica no tiene.
        let banks: Vec<Option<BankFile>> = banks;
        let keys = banks.iter().flatten().any(|b| b.parts_unsaved.iter().any(|p| p.midi_track_params_setup.iter().any(|s| s.arp.key > 24)));
        let octamax = named || keys || dir.join("project.256").is_file();
        Ok(Self {
            dir: dir.to_path_buf(),
            octamax,
            tempo: number(settings, "TEMPOx24").map(|t| t as f32 / 24.0).filter(|t| *t > 0.0),
            slots,
            banks,
            bank: number(states, "BANK").unwrap_or(0).clamp(0, 15) as usize,
            pattern: number(states, "PATTERN").unwrap_or(0).clamp(0, 15) as usize,
            mutes: (number(states, "TRACK_MUTE_MASK").unwrap_or(0) as u8, number(states, "MIDI_TRACK_MUTE_MASK").unwrap_or(0) as u8),
        })
    }

    /// Dónde está en el disco el archivo de un slot.
    pub fn file_of(&self, slot: &Slot) -> PathBuf {
        let p = Path::new(&slot.path);
        if p.is_absolute() { p.to_path_buf() } else { clean(&self.dir.join(p)) }
    }
}

/// Saca los `..` de una ruta sin tocar el disco.
pub(crate) fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// Paso `step` (0..64) en una máscara de trigs del Octatrack: las páginas
/// van al revés, y la primera además con sus mitades cruzadas.
fn mask_bit(mask: &[u8; 8], step: usize) -> bool {
    mask[mask_byte(step)] >> (step % 8) & 1 != 0
}

pub(crate) fn mask_byte(step: usize) -> usize {
    let (page, half) = (step / 16, step % 16 / 8);
    match page {
        0 => 7 - half,
        p => (3 - p) * 2 + half,
    }
}

/// El microtiming (en 384avos de compás, ±23) que guardan los dos bytes de
/// un trig junto con sus repeticiones y su condición.
pub(crate) fn micro_of(count: u8, condition: u8) -> i8 {
    let coarse = (count & 31) as i8;
    let coarse = if coarse >= 16 { coarse - 32 } else { coarse };
    coarse * 2 + (condition >> 7) as i8
}

/// Lo inverso: los 5 bits bajos del primer byte y el bit alto del segundo.
pub(crate) fn micro_bytes(micro: i8) -> (u8, u8) {
    let m = micro.clamp(-(MICRO_MAX as i8), MICRO_MAX as i8);
    let half = m.rem_euclid(2);
    (((m - half) / 2) as u8 & 31, (half as u8) << 7)
}

/// PTCH del Octatrack (±12 semitonos en ±64) como PTCH y FINE de teletrack.
pub(crate) fn pitch_in(raw: u8) -> (u8, u8) {
    let cents = ((raw.min(127) as f32 - 64.0) * 1200.0 / 64.0).round() as i32;
    let semis = (cents as f32 / 100.0).round() as i32;
    ((64 + semis) as u8, (64 + cents - semis * 100) as u8)
}

pub(crate) fn pitch_out(ptch: u8, fine: u8) -> u8 {
    let cents = (ptch as i32 - 64) * 100 + (fine as i32 - 64);
    (64.0 + cents as f32 * 64.0 / 1200.0).round().clamp(0.0, 127.0) as u8
}

/// RATE: en el Octatrack 127 es la velocidad normal; en teletrack, 128.
fn rate_in(raw: u8) -> u8 {
    if raw >= 127 { 128 } else { raw }
}

pub(crate) fn rate_out(v: u8) -> u8 {
    v.min(127)
}

/// VOL de teletrack (100 = sin cambio) con el LEVEL de la pista y el VOL de
/// la página AMP (64 = sin cambio).
fn vol_in(level: u8, amp: u8) -> u8 {
    (100.0 * level as f32 / OT_LEVEL * amp as f32 / 64.0).round().clamp(0.0, 127.0) as u8
}

/// Los efectos del Octatrack que tienen par en teletrack: su número, el
/// plugin y a qué parámetro va cada una de sus seis perillas.
pub(crate) const FX_MAP: [(u8, &str, [&str; 6]); 12] = [
    (4, "tele.filter", ["hp", "lp", "reso", "", "", ""]),
    (13, "tele.djeq", ["xlo", "xhi", "low", "mid", "high", ""]),
    (17, "tele.flanger", ["del", "dep", "spd", "fb", "wid", "mix"]),
    (18, "tele.chorus", ["del", "dep", "spd", "fb", "wid", "mix"]),
    (8, "tele.delay", ["time", "fb", "mix", "", "", "mix"]),
    (20, "tele.plate", ["time", "damp", "gate", "hp", "lp", "mix"]),
    (21, "tele.spring", ["time", "", "", "hp", "lp", "mix"]),
    (22, "tele.darkverb", ["time", "shvg", "shvf", "hp", "lp", "mix"]),
    (16, "tele.phaser", ["cntr", "dep", "spd", "fb", "wid", "mix"]),
    (19, "tele.comb", ["ptch", "tune", "lp", "fb", "mix", ""]),
    (5, "tele.spatial", ["inp", "dpth", "wdth", "hp", "lp", "send"]),
    (24, "tele.comp", ["atk", "rel", "thrs", "rat", "gain", "mix"]),
];
pub(crate) const FX_FILTER: u8 = 4;
pub(crate) const FX_DELAY: u8 = 8;
/// El FB más alto del delay de teletrack, en %: el 127 del Octatrack.
pub(crate) const DELAY_FB_MAX: f32 = 98.0;

pub(crate) fn fx_name(kind: u8) -> &'static str {
    match kind {
        0 => "NONE",
        4 => "FILTER",
        5 => "SPATIALIZER",
        8 => "DELAY",
        12 => "EQ",
        13 => "DJ EQ",
        16 => "PHASER",
        17 => "FLANGER",
        18 => "CHORUS",
        19 => "COMB FILTER",
        20 => "PLATE",
        21 => "SPRING",
        22 => "DARK REVERB",
        24 => "COMPRESSOR",
        25 => "LO-FI",
        _ => "?",
    }
}

/// Un efecto de una pista: qué era en el Octatrack, el plugin que lo
/// reemplaza y sus valores de base allá.
#[derive(Clone, Copy)]
struct FxSide {
    kind: u8,
    plugin: u16,
    base: [u8; 6],
}

/// Valores de teletrack para las perillas `raw` de un efecto (255 = no
/// dice nada): (número de parámetro del plugin, valor).
fn fx_values(cat: &FxCatalog, fx: &FxSide, raw: [u8; 6]) -> Vec<(usize, u8)> {
    let Some((_, _, ids)) = FX_MAP.iter().find(|m| m.0 == fx.kind) else { return Vec::new() };
    let Some(entry) = cat.get(fx.plugin) else { return Vec::new() };
    let now = |i: usize| if raw[i] == NO_LOCK { fx.base[i] } else { raw[i] };
    let index = |id: &str| entry.params.iter().position(|p| p.id == id).filter(|&n| n < FX_PARAMS);
    let mut out = Vec::new();
    for (i, id) in ids.iter().enumerate() {
        if raw[i] == NO_LOCK || id.is_empty() {
            continue;
        }
        let Some(n) = index(id) else { continue };
        let v = match (fx.kind, i) {
            // WIDTH: el pasa-bajos queda por encima de BASE.
            (FX_FILTER, 1) => (now(0) as u16 + raw[1] as u16).min(127) as u8,
            // TIME en 16avos de paso.
            (FX_DELAY, 0) => to_u8(&entry.params[n], (raw[0] as f32 + 1.0) / 16.0),
            // FB: la perilla entera (0..127) es todo el recorrido del nuestro.
            (FX_DELAY, 1) => to_u8(&entry.params[n], raw[1].min(127) as f32 * DELAY_FB_MAX / 127.0),
            // VOL y SEND juntos dan el nivel del eco.
            (FX_DELAY, 2 | 5) => (now(2) as u16 * now(5) as u16 / 127) as u8,
            _ => raw[i].min(127),
        };
        if !out.iter().any(|&(m, _)| m == n) {
            out.push((n, v));
        }
    }
    // Mover BASE corre también el pasa-bajos.
    if fx.kind == FX_FILTER && raw[0] != NO_LOCK && raw[1] == NO_LOCK && let Some(n) = index("lp") {
        out.push((n, (raw[0] as u16 + fx.base[1] as u16).min(127) as u8));
    }
    out
}

/// Lo que se toma de la página de setup de un efecto: parámetro y valor.
fn setup_in(kind: u8, s: [u8; 6]) -> Vec<(&'static str, u8)> {
    let send = ("send", if s[5] > 0 { 127 } else { 0 });
    match kind {
        20 => vec![("gvol", s[0].min(127)), ("mono", s[2].min(127)), send],
        21 => vec![send],
        22 => vec![("pre", s[0].min(127)), ("mono", s[2].min(127)), send],
        // Supuestos, por lo que traen los proyectos: NUM es la segunda del
        // setup y cuenta pares de etapas; MG y SG son las dos últimas.
        16 => vec![("num", choice_knob(s[1].saturating_sub(1), 5))],
        5 => vec![("phse", choice_knob(s[0], 4)), ("ms", if s[1] > 0 { 127 } else { 0 }), ("mg", s[4].min(127)), ("sg", s[5].min(127))],
        24 => vec![("rms", s[0].min(127))],
        _ => Vec::new(),
    }
}

/// La perilla que deja una lista de `options` opciones en la número `index`.
pub(crate) fn choice_knob(index: u8, options: u8) -> u8 {
    (index.min(options - 1) as u32 * 127 / (options as u32 - 1)) as u8
}

/// A qué parámetro del plugin apunta la perilla `i` del efecto.
fn fx_target(cat: &FxCatalog, fx: &FxSide, i: usize) -> Option<usize> {
    let (_, _, ids) = FX_MAP.iter().find(|m| m.0 == fx.kind)?;
    cat.get(fx.plugin)?.params.iter().position(|p| p.id == ids[i]).filter(|&n| n < FX_PARAMS)
}

/// Lo que hace falta saber de una pista de audio de una part para traducir
/// sus locks.
#[derive(Clone, Copy)]
struct AudioCtx {
    kind: u8,
    slic: bool,
    /// LEN en modo TIME.
    len_time: bool,
    level: u8,
    amp_vol: u8,
    fx: [FxSide; 2],
}

/// Los seis valores de una página, o 255 donde no hay lock.
type Six = [u8; 6];

struct AudioRaw {
    machine: Six,
    lfo: Six,
    amp: Six,
    fx: [Six; 2],
}

/// Convierte los locks de una pista de audio (de un trig o de una scene).
fn audio_locks(cat: &FxCatalog, ctx: &AudioCtx, raw: &AudioRaw, into: &mut Locks, notes: &mut Notes) {
    let mut set = |p: Param, v: u8| into[p as usize] = p.clamp(v as i32);
    if matches!(ctx.kind, STATIC | FLEX) {
        let [ptch, strt, len, rate, rtrg, rtim] = raw.machine;
        if ptch != NO_LOCK {
            let (semis, fine) = pitch_in(ptch);
            set(Param::Ptch, semis);
            set(Param::Fine, fine);
        }
        if strt != NO_LOCK {
            if ctx.slic { set(Param::Slic, slice_in(strt)) } else { set(Param::Strt, strt) }
        }
        if len != NO_LOCK {
            set(Param::Len, len_in(ctx, len));
        }
        if rate != NO_LOCK {
            set(Param::Rate, rate_in(rate));
        }
        if rtrg != NO_LOCK {
            set(Param::Rtrg, rtrg);
        }
        if rtim != NO_LOCK {
            set(Param::Rtim, rtim);
        }
    }
    for n in 0..LFOS {
        if raw.lfo[n] != NO_LOCK {
            set(Param::lfo(n, LFO_SPD), raw.lfo[n]);
        }
        if raw.lfo[n + 3] != NO_LOCK {
            set(Param::lfo(n, LFO_DEP), raw.lfo[n + 3]);
        }
    }
    let [atk, hold, rel, vol, bal, _] = raw.amp;
    for (p, v) in [(Param::Atk, atk), (Param::Hold, hold), (Param::Dec, rel), (Param::Pan, bal)] {
        if v != NO_LOCK {
            set(p, v);
        }
    }
    if vol != NO_LOCK {
        set(Param::Vol, vol_in(ctx.level, vol));
    }
    for (slot, fx) in ctx.fx.iter().enumerate() {
        if raw.fx[slot].iter().all(|&v| v == NO_LOCK) {
            continue;
        }
        let values = fx_values(cat, fx, raw.fx[slot]);
        if values.is_empty() {
            notes.add(format!("locks de {} en perillas sin equivalente", fx_name(fx.kind)));
        }
        for (n, v) in values {
            set(Param::fx(slot, n), v);
        }
    }
}

/// STRT con SLIC: el Octatrack guarda dos valores por slice (SL1 = 0,
/// SL2 = 2, SL3 = 4…, como dice su manual); teletrack los cuenta desde 1.
pub(crate) fn slice_in(strt: u8) -> u8 {
    (strt / 2).min(MAX_SLICES as u8 - 1) + 1
}

/// El slice de teletrack, como STRT del Octatrack.
pub(crate) fn slice_out(slic: u8) -> u8 {
    (slic.clamp(1, MAX_SLICES as u8) - 1) * 2
}

/// LEN: con slices cuenta slices (0 = uno); sin ellos y en TIME, la parte
/// del sample que suena.
fn len_in(ctx: &AudioCtx, raw: u8) -> u8 {
    match (ctx.slic, ctx.len_time) {
        (true, false) => (LEN_ONE as u16 + raw as u16).min(127) as u8,
        (false, true) => ((raw as u32 * LEN_ONE as u32 + 63) / 127) as u8,
        _ => LEN_ONE,
    }
}

/// Destinos de los LFO: el Octatrack numera SRC, LFO, AMP, FX1 y FX2, de a
/// seis.
fn lfo_dest_audio(cat: &FxCatalog, ctx: &AudioCtx, track: usize, pmtr: u8) -> u8 {
    let p = match pmtr {
        0 => Some(Param::Ptch),
        1 if !ctx.slic => Some(Param::Strt),
        2 => Some(Param::Len),
        3 => Some(Param::Rate),
        6 => Some(Param::Lfo1Spd),
        7 => Some(Param::Lfo2Spd),
        9 => Some(Param::Lfo1Dep),
        10 => Some(Param::Lfo2Dep),
        12 => Some(Param::Atk),
        13 => Some(Param::Hold),
        14 => Some(Param::Dec),
        15 => Some(Param::Vol),
        16 => Some(Param::Pan),
        18..=29 => {
            let slot = (pmtr as usize - 18) / 6;
            fx_target(cat, &ctx.fx[slot], (pmtr as usize - 18) % 6).map(|n| Param::fx(slot, n))
        }
        _ => None,
    };
    p.map_or(0, |p| lfo_dest(track, p))
}

fn lfo_dest_midi(track: usize, pmtr: u8) -> u8 {
    let p = match pmtr {
        0 => Some(Param::Note),
        1 => Some(Param::Vel),
        2 => Some(Param::MLen),
        3 => Some(Param::Not2),
        4 => Some(Param::Not3),
        5 => Some(Param::Not4),
        6 => Some(Param::Lfo1Spd),
        7 => Some(Param::Lfo2Spd),
        9 => Some(Param::Lfo1Dep),
        10 => Some(Param::Lfo2Dep),
        12 => Some(Param::Tran),
        15 => Some(Param::ArpSpd),
        16 => Some(Param::ArpRnge),
        17 => Some(Param::ArpNlen),
        20 => Some(Param::Cc1V),
        21 => Some(Param::Cc2V),
        _ => None,
    };
    p.map_or(0, |p| lfo_dest(track, p))
}

/// Los cuatro valores de setup de los tres LFO de una pista.
fn lfo_setup(params: &mut [u8; PARAMS], s1: &ot_tools_io::parts::LfoParamsSetup1, s2: &ot_tools_io::parts::LfoParamsSetup2, values: &ot_tools_io::parts::LfoParamsValues, dest: impl Fn(u8) -> u8, notes: &mut Notes) {
    let rows = [
        (s1.lfo1_pmtr, s1.lfo1_wave, s2.lfo1_mult, s2.lfo1_trig, values.spd1, values.dep1),
        (s1.lfo2_pmtr, s1.lfo2_wave, s2.lfo2_mult, s2.lfo2_trig, values.spd2, values.dep2),
        (s1.lfo3_pmtr, s1.lfo3_wave, s2.lfo3_mult, s2.lfo3_trig, values.spd3, values.dep3),
    ];
    for (n, (pmtr, wave, mult, trig, spd, dep)) in rows.into_iter().enumerate() {
        let to = dest(pmtr);
        if to == 0 && dep > 0 {
            notes.add("LFO con un destino sin equivalente");
        }
        if mult as usize >= LFO_MULTS.len() {
            notes.add("LFO con multiplicador sin sincronía (queda sincronizado)");
        }
        let mut set = |field: usize, v: u8| {
            let p = Param::lfo(n, field);
            params[p as usize] = p.clamp(v as i32);
        };
        set(LFO_SPD, spd);
        set(LFO_DEP, dep);
        set(LFO_DEST, to);
        set(LFO_WAVE, wave);
        set(LFO_MULT, mult % LFO_MULTS.len() as u8);
        set(LFO_TRIG, trig);
    }
}

/// La onda dibujada de una pista y sus pasos en rampa.
fn design_in(wave: &[u8; 16], interp: &[u8; 2]) -> ([i8; LFO_STEPS], u16) {
    (wave.map(|v| (v as i8).max(-127)), interp[1] as u16 | (interp[0] as u16) << 8)
}

/// KEY del arpegiador: tónica y escala. En el sistema de fábrica son doce
/// tónicas por mayor y menor; en octamax, doce por doce escalas.
pub(crate) fn key_in(v: u8, octamax: bool) -> (u8, u8) {
    match (v, octamax) {
        (0, _) => (0, 0),
        (v, true) => ((v - 1) % 12 + 1, ((v - 1) / 12).min(SCALES.len() as u8 - 1)),
        (v, false) => (((v - 1) >> 1).min(11) + 1, (v - 1) & 1),
    }
}

pub(crate) fn key_out(key: u8, scale: u8, octamax: bool) -> u8 {
    match (key, octamax) {
        (0, _) => 0,
        (k, true) => (k - 1) + scale * 12 + 1,
        (k, false) => (k - 1) * 2 + scale.min(1) + 1,
    }
}

/// Valor de teletrack para BANK, PROG y SBNK: allá 128 es «no se manda».
fn program_in(v: u8) -> u8 {
    if v >= 128 { 0 } else { v + 1 }
}

struct MidiRaw {
    note: Six,
    lfo: Six,
    arp: Six,
    cc1: Six,
    cc2: Six,
}

fn midi_locks(raw: &MidiRaw, into: &mut Locks, notes: &mut Notes) {
    let mut set = |p: Param, v: u8| into[p as usize] = p.clamp(v as i32);
    let [note, vel, len, not2, not3, not4] = raw.note;
    for (p, v) in [(Param::Note, note), (Param::Vel, vel), (Param::MLen, len), (Param::Not2, not2), (Param::Not3, not3), (Param::Not4, not4)] {
        if v != NO_LOCK {
            set(p, v);
        }
    }
    for n in 0..LFOS {
        if raw.lfo[n] != NO_LOCK {
            set(Param::lfo(n, LFO_SPD), raw.lfo[n]);
        }
        if raw.lfo[n + 3] != NO_LOCK {
            set(Param::lfo(n, LFO_DEP), raw.lfo[n + 3]);
        }
    }
    let [tran, leg, mode, spd, rnge, nlen] = raw.arp;
    if tran != NO_LOCK {
        set(Param::Tran, tran);
    }
    if leg != NO_LOCK {
        set(Param::Leg, leg.min(1));
    }
    if mode != NO_LOCK {
        set(Param::Arp, (mode > 0) as u8);
        if mode > 0 {
            set(Param::ArpMode, mode - 1);
        }
    }
    if spd != NO_LOCK {
        set(Param::ArpSpd, spd.saturating_add(1));
    }
    if rnge != NO_LOCK {
        set(Param::ArpRnge, rnge.saturating_add(1));
    }
    if nlen != NO_LOCK {
        set(Param::ArpNlen, nlen);
    }
    let [pb, at, cc1, cc2, cc3, cc4] = raw.cc1;
    if cc1 != NO_LOCK {
        set(Param::Cc1V, cc1);
    }
    if cc2 != NO_LOCK {
        set(Param::Cc2V, cc2);
    }
    if [pb, at, cc3, cc4].iter().chain(&raw.cc2).any(|&v| v != NO_LOCK) {
        notes.add("locks de PB, AT o CC3..CC10 (teletrack tiene dos CC por pista)");
    }
}

/// El slot que usa una pista de audio de una part, si es una máquina de
/// samples.
/// La part de un pattern. ot-tools-io 0.11 la busca dos bytes más allá de
/// donde está (ahí hay siempre un cero): en los archivos del Octatrack es
/// el byte que la biblioteca llama `use_project_setting`.
pub(crate) fn pattern_part(p: &ot_tools_io::patterns::Pattern) -> usize {
    p.chain_behaviour.use_project_setting as usize % PARTS
}

fn track_slot(part: &ot_tools_io::parts::Part, t: usize) -> Option<SlotId> {
    let s = &part.audio_track_machine_slots[t];
    match part.audio_track_machine_types[t] {
        STATIC => Some(SlotId::Static(s.static_slot_id)),
        FLEX if (s.flex_slot_id as usize) < FLEX_SLOTS => Some(SlotId::Flex(s.flex_slot_id)),
        _ => None,
    }
}

fn pattern_used(p: &ot_tools_io::patterns::Pattern) -> bool {
    let any = |m: &[u8; 8]| m.iter().any(|&b| b != 0);
    p.audio_track_trigs.iter().any(|t| any(&t.trig_masks.trigger) || any(&t.trig_masks.trigless) || any(&t.trig_masks.plock))
        || p.midi_track_trigs.iter().any(|t| any(&t.trig_masks.trigger) || any(&t.trig_masks.trigless) || any(&t.trig_masks.plock))
}

/// Entradas de una máquina Thru como las de teletrack (1.. = entrada).
fn thru_inputs(ab: u8, cd: u8) -> (u8, u8) {
    let pair = |v: u8, first: u8| match v {
        1 => Some((first, first + 1)),
        2 => Some((first, first)),
        3 => Some((first + 1, first + 1)),
        _ => None,
    };
    pair(ab, 1).or_else(|| pair(cd, 3)).unwrap_or((0, 0))
}

/// Espera de los disparos a mano de un slot.
pub(crate) fn quant_in(q: i32) -> u8 {
    match q {
        i32::MIN..0 | 255 => QUANT_DIRECT,
        0 => QUANT_PATTERN,
        n => (n as usize + 1).min(QUANT_COUNT - 1) as u8,
    }
}

/// Convierte el proyecto de la carpeta `dir`.
pub(crate) fn import(dir: &Path, cat: &FxCatalog) -> Result<Imported, String> {
    let project = Project::read(dir)?;
    let mut notes = Notes::default();
    let used_banks: Vec<usize> = (0..16).filter(|&b| project.banks[b].as_ref().is_some_and(|bank| bank.patterns.iter().any(pattern_used))).collect();
    if used_banks.is_empty() {
        return Err(format!("{}: el proyecto no tiene ningún pattern con trigs", dir.display()));
    }

    // El pool: primero los slots que usa alguna pista o algún trig, después
    // los demás que estén cargados, mientras entren.
    let mut wanted: Vec<SlotId> = Vec::new();
    let want = |id: SlotId, wanted: &mut Vec<SlotId>| {
        if project.slots.contains_key(&id) && !wanted.contains(&id) {
            wanted.push(id);
        }
    };
    for &b in &used_banks {
        let bank = project.banks[b].as_ref().unwrap();
        for part in bank.parts_unsaved.iter() {
            for t in 0..TRACKS {
                if let Some(id) = track_slot(part, t) {
                    want(id, &mut wanted);
                }
            }
        }
        for pattern in bank.patterns.iter().filter(|p| pattern_used(p)) {
            let part = &bank.parts_unsaved[pattern_part(pattern)];
            for t in 0..TRACKS {
                for lock in pattern.audio_track_trigs[t].plocks.iter() {
                    match part.audio_track_machine_types[t] {
                        STATIC if lock.static_slot_id != NO_LOCK => want(SlotId::Static(lock.static_slot_id), &mut wanted),
                        FLEX if (lock.flex_slot_id as usize) < FLEX_SLOTS => want(SlotId::Flex(lock.flex_slot_id), &mut wanted),
                        _ => {}
                    }
                }
            }
        }
    }
    wanted.sort();
    let room = POOL - 1;
    if wanted.len() > room {
        notes.add(format!("el proyecto usa {} samples y el pool tiene {room} lugares: quedan afuera los últimos", wanted.len()));
        wanted.truncate(room);
    }
    let rest: Vec<SlotId> = project.slots.keys().filter(|id| !wanted.contains(id)).copied().collect();
    let spare = room - wanted.len();
    if rest.len() > spare {
        notes.add(format!("{} samples cargados que ninguna pista usa no entran al pool", rest.len() - spare));
    }
    wanted.extend(rest.into_iter().take(spare));
    let index_of = |id: SlotId| wanted.iter().position(|&w| w == id).map(|i| i as u8);
    let pool: Vec<PoolSource> = wanted
        .iter()
        .map(|id| {
            let slot = &project.slots[id];
            let frames = slot.marks.trim.1.saturating_sub(slot.marks.trim.0);
            let tempo = match (slot.ts_mode, slot.bpm_x24, slot.bars_x100, frames) {
                (0, ..) => None,
                (_, bpm, ..) if bpm > 0 => Some(bpm as f32 / 24.0),
                (_, _, bars, frames) if bars > 0 && frames > 0 => Some((bars as f64 / 100.0 * 4.0 * 60.0 * OT_RATE / frames as f64) as f32),
                _ => None,
            };
            PoolSource { file: project.file_of(slot), slot: *id, marks: slot.marks.clone(), looped: slot.loop_mode > 0, quant: quant_in(slot.quant), tempo: tempo.filter(|t| t.is_finite() && *t > 20.0 && *t < 400.0) }
        })
        .collect();
    // Un sample recortado y sin slices entra con el recorte como slice 1.
    let trimmed = |id: SlotId| project.slots.get(&id).is_some_and(|s| s.marks.slices.is_empty() && s.marks.trim.0 > 0);
    // El modo de estirado que le toca a un slot con TSTR en AUTO.
    let stretch = |tstr: u8, id: Option<SlotId>| match if tstr == 1 { id.and_then(|id| project.slots.get(&id)).map_or(0, |s| s.ts_mode) } else { tstr } {
        0 => MODE_PITCH,
        3 => MODE_BEAT,
        _ => MODE_TONE,
    };

    let defaults = cat.defaults();
    let mut song = Song::new(&defaults);
    song.banks = DEFAULT_BANKS;
    for &b in &used_banks {
        let bank = project.banks[b].as_ref().unwrap();
        let mut contexts: Vec<[AudioCtx; TRACKS]> = Vec::new();
        for (pi, ot) in bank.parts_unsaved.iter().enumerate() {
            let mut part = Part::new(&defaults);
            let mut ctxs = Vec::new();
            for t in 0..TRACKS {
                notes.at(format!("{}/part {}/T{}", crate::file::bank_label(b), pi + 1, t + 1));
                let kind = ot.audio_track_machine_types[t];
                let (v, s) = match kind {
                    FLEX => (&ot.audio_track_machine_params[t].flex_machine, &ot.audio_track_machine_setup[t].flex_machine),
                    _ => (&ot.audio_track_machine_params[t].static_machine, &ot.audio_track_machine_setup[t].static_machine),
                };
                let values = &ot.audio_track_params_values[t];
                let setup = &ot.audio_track_params_setup[t];
                let slot = track_slot(ot, t);
                let pt = &mut part.tracks[t];
                // Los efectos: FX1 y FX2 a los dos primeros slots.
                let mut sides = [FxSide { kind: 0, plugin: NO_FX, base: [0; 6] }; 2];
                for (n, (ot_kind, base)) in [(ot.audio_track_fx1[t], &values.fx1), (ot.audio_track_fx2[t], &values.fx2)].into_iter().enumerate() {
                    let plugin = FX_MAP.iter().find(|m| m.0 == ot_kind).and_then(|m| cat.find(m.1)).unwrap_or(NO_FX);
                    if plugin == NO_FX && ot_kind != 0 {
                        let name = match fx_name(ot_kind) {
                            "?" => format!("nº {ot_kind}"),
                            name => name.to_string(),
                        };
                        notes.add(format!("efecto {name} (sin equivalente: el slot queda vacío)"));
                    }
                    sides[n] = FxSide { kind: ot_kind, plugin, base: [base.param_1, base.param_2, base.param_3, base.param_4, base.param_5, base.param_6] };
                }
                for slot in 0..FX_SLOTS {
                    pt.fx[slot] = sides.get(slot).map_or(NO_FX, |s| s.plugin);
                    let d = cat.get(pt.fx[slot]).map_or([0; FX_PARAMS], |e| e.defaults);
                    for (n, v) in d.into_iter().enumerate() {
                        pt.params[Param::fx(slot, n) as usize] = v;
                    }
                }
                for (slot, side) in sides.iter().enumerate() {
                    for (n, v) in fx_values(cat, side, side.base) {
                        pt.params[Param::fx(slot, n) as usize] = v;
                    }
                    // Del setup de las reverbs: PRE o GVOL, MONO y MIXF (envío).
                    let su = if slot == 0 { &setup.fx1 } else { &setup.fx2 };
                    for (id, v) in setup_in(side.kind, [su.setting1, su.setting2, su.setting3, su.setting4, su.setting5, su.setting6]) {
                        if let Some(n) = cat.get(side.plugin).and_then(|e| e.params.iter().position(|p| p.id == id)).filter(|&n| n < FX_PARAMS) {
                            pt.params[Param::fx(slot, n) as usize] = v;
                        }
                    }
                    // El delay del Octatrack es un envío: los ecos siguen al cerrarlo.
                    if side.kind == FX_DELAY && let Some(n) = cat.get(side.plugin).and_then(|e| e.params.iter().position(|p| p.id == "send")) {
                        pt.params[Param::fx(slot, n) as usize] = 127;
                    }
                }
                // Perillas enlazadas (los dos tiempos del delay): valen lo que la primera.
                for slot in 0..FX_SLOTS {
                    let Some(e) = cat.get(pt.fx[slot]) else { continue };
                    for (toggle, group) in &e.links {
                        if e.plain(*toggle, pt.params[Param::fx(slot, *toggle) as usize]) >= 0.5 {
                            for &k in group.iter().skip(1) {
                                pt.params[Param::fx(slot, k) as usize] = pt.params[Param::fx(slot, group[0]) as usize];
                            }
                        }
                    }
                }
                let ctx = AudioCtx { kind, slic: s.slic != 0, len_time: s.len != 0, level: ot.audio_track_volumes[t].main, amp_vol: values.amp.vol, fx: sides };
                let mut set = |p: Param, v: u8| pt.params[p as usize] = p.clamp(v as i32);
                set(Param::Smpl, slot.and_then(index_of).unwrap_or(NO_SAMPLE));
                match kind {
                    STATIC | FLEX => {
                        let (semis, fine) = pitch_in(v.ptch);
                        set(Param::Ptch, semis);
                        set(Param::Fine, fine);
                        if ctx.slic {
                            set(Param::Slic, slice_in(v.strt));
                        } else {
                            set(Param::Slic, slot.is_some_and(trimmed) as u8);
                            set(Param::Strt, v.strt);
                        }
                        if ctx.slic && ctx.len_time {
                            notes.add("LEN en modo TIME con slices (suena el slice entero)");
                        }
                        set(Param::Len, len_in(&ctx, v.len));
                        set(Param::Rate, rate_in(v.rate));
                        set(Param::Mode, stretch(s.tstr, slot));
                        let (looping, dir) = match s.xloop {
                            0 => (LOOP_OFF, 0),
                            1 => (LOOP_AUTO, 0),
                            3 => (LOOP_ON, 2),
                            _ => (LOOP_ON, 0),
                        };
                        set(Param::Loop, looping);
                        set(Param::Dir, dir);
                        set(Param::Rtrg, v.rtrg);
                        set(Param::Rtim, v.rtim);
                    }
                    THRU => {
                        let m = &ot.audio_track_machine_params[t].thru_machine;
                        let (l, r) = thru_inputs(m.in_ab, m.in_cd);
                        set(Param::InL, l);
                        set(Param::InR, r);
                        set(Param::InMx, 127);
                    }
                    NEIGHBOR => notes.add("máquina Neighbor (la pista queda vacía)"),
                    PICKUP => notes.add("máquina Pickup (la pista queda vacía)"),
                    _ => {}
                }
                set(Param::Atk, values.amp.atk);
                set(Param::Hold, values.amp.hold);
                set(Param::Dec, values.amp.rel);
                set(Param::Vol, vol_in(ctx.level, values.amp.vol));
                set(Param::Pan, values.amp.bal);
                lfo_setup(&mut pt.params, &setup.lfo_setup_1, &setup.lfo_setup_2, &values.lfo, |pmtr| lfo_dest_audio(cat, &ctx, t, pmtr), &mut notes);
                (pt.design, pt.design_interp) = design_in(&ot.audio_tracks_custom_lfo_designs[t].0, &ot.audio_tracks_custom_lfos_interpolation_masks[t].0);
                ctxs.push(ctx);
            }
            for t in 0..MIDI_TRACKS {
                notes.at(format!("{}/part {}/M{}", crate::file::bank_label(b), pi + 1, t + 1));
                let (v, s) = (&ot.midi_track_params_values[t], &ot.midi_track_params_setup[t]);
                let track = TRACKS + t;
                let pt = &mut part.tracks[track];
                let mut set = |p: Param, v: u8| pt.params[p as usize] = p.clamp(v as i32);
                // En el archivo 0 es OFF y 1–16 el canal, igual que acá.
                set(Param::Chan, s.note.chan.min(16));
                set(Param::Bank, program_in(s.note.bank));
                set(Param::Prog, program_in(s.note.prog));
                set(Param::Sbnk, program_in(s.note.sbank));
                set(Param::Note, v.midi.note);
                set(Param::Vel, v.midi.vel);
                set(Param::MLen, v.midi.len);
                set(Param::Not2, v.midi.not2);
                set(Param::Not3, v.midi.not3);
                set(Param::Not4, v.midi.not4);
                set(Param::Tran, v.arp.tran);
                set(Param::Leg, v.arp.leg.min(1));
                set(Param::Arp, (v.arp.mode > 0) as u8);
                if v.arp.mode > 0 {
                    set(Param::ArpMode, v.arp.mode - 1);
                }
                set(Param::ArpSpd, v.arp.spd.saturating_add(1));
                set(Param::ArpRnge, v.arp.rnge.saturating_add(1));
                set(Param::ArpNlen, v.arp.nlen);
                set(Param::ArpLen, s.arp.len.saturating_add(1));
                let (key, scale) = key_in(s.arp.key, project.octamax);
                set(Param::Key, key);
                set(Param::Scal, scale);
                set(Param::Cc1N, s.ctrl1.cc1);
                set(Param::Cc1V, v.ctrl1.cc1);
                set(Param::Cc2N, s.ctrl1.cc2);
                set(Param::Cc2V, v.ctrl1.cc2);
                lfo_setup(&mut pt.params, &s.lfo1, &s.lfo2, &v.lfo, |pmtr| lfo_dest_midi(track, pmtr), &mut notes);
                (pt.design, pt.design_interp) = design_in(&ot.midi_tracks_custom_lfos[t].0, &ot.midi_tracks_custom_lfos_interpolation_masks[t].0);
                let steps = (s.arp.len as usize + 1).min(ARP_STEPS);
                for step in 0..ARP_STEPS {
                    pt.arp[step] = (ot.midi_tracks_arp_seqs[t].0[step] as i8).clamp(-ARP_OFFSET, ARP_OFFSET);
                    let on = ot.midi_tracks_arp_mute_masks[t * 2 + step / 8] >> (step % 8) & 1 != 0;
                    if step < steps && !on {
                        pt.arp_off |= 1 << step;
                    }
                }
            }
            // Las scenes: sus locks, y XLV como volumen.
            for (si, scene) in ot.scenes.iter().enumerate() {
                for t in 0..TRACKS {
                    notes.at(format!("{}/part {}/scene {}/T{}", crate::file::bank_label(b), pi + 1, si + 1, t + 1));
                    let sp = &scene[t];
                    let raw = AudioRaw {
                        machine: [sp.machine.param1, sp.machine.param2, sp.machine.param3, sp.machine.param4, sp.machine.param5, sp.machine.param6],
                        lfo: [sp.lfo.spd1, sp.lfo.spd2, sp.lfo.spd3, sp.lfo.dep1, sp.lfo.dep2, sp.lfo.dep3],
                        amp: [sp.amp.atk, sp.amp.hold, sp.amp.rel, sp.amp.vol, sp.amp.bal, NO_LOCK],
                        fx: [[sp.fx1.param_1, sp.fx1.param_2, sp.fx1.param_3, sp.fx1.param_4, sp.fx1.param_5, sp.fx1.param_6], [sp.fx2.param_1, sp.fx2.param_2, sp.fx2.param_3, sp.fx2.param_4, sp.fx2.param_5, sp.fx2.param_6]],
                    };
                    audio_locks(cat, &ctxs[t], &raw, &mut part.scenes[si][t], &mut notes);
                    let xlv = ot.scene_xlvs[si].track_xlvs[t];
                    if xlv != NO_LOCK {
                        let amp = if sp.amp.vol != NO_LOCK { sp.amp.vol } else { ctxs[t].amp_vol };
                        part.scenes[si][t][Param::Vol as usize] = vol_in(xlv, amp);
                    }
                }
            }
            // Una scene «apagada» allá: acá, una que no tenga nada.
            let empty = |s: usize| part.scenes[s].iter().all(|l| l.iter().all(|&v| v == NO_LOCK));
            let free = |not: u8| (0..SCENES).find(|&s| s as u8 != not && empty(s)).unwrap_or(0) as u8;
            part.scene_a = if (ot.active_scenes.scene_a as usize) < SCENES { ot.active_scenes.scene_a } else { free(NO_LOCK) };
            part.scene_b = if (ot.active_scenes.scene_b as usize) < SCENES { ot.active_scenes.scene_b } else { free(part.scene_a) };
            song.parts[b * PARTS + pi] = Some(Arc::new(part));
            contexts.push(std::array::from_fn(|t| ctxs[t]));
        }

        for (pi, ot) in bank.patterns.iter().enumerate().filter(|(_, p)| pattern_used(p)) {
            let part = pattern_part(ot);
            let ot_part = &bank.parts_unsaved[part];
            let mut p = Box::<Pattern>::default();
            p.part = part as u8;
            let speed = |scale: u8| 6 - scale.min(6);
            p.per_track = ot.scale.scale_mode != 0;
            if p.per_track {
                let (len, mult) = (ot.scale.master_len_per_track, ot.scale.master_len_per_track_multiplier);
                p.length = if len == 255 { 0 } else { (len as u16 + 256 * mult.min(3) as u16).clamp(1, STEPS as u16) };
                p.speed = speed(ot.scale.master_scale_per_track);
            } else {
                p.length = (ot.scale.master_len as u16).clamp(1, 64);
                p.speed = speed(ot.scale.master_scale);
            }
            for t in 0..TRACKS {
                notes.at(format!("{}/T{}", crate::file::pattern_label(b * PATTERNS + pi), t + 1));
                let tr = &ot.audio_track_trigs[t];
                let ctx = &contexts[part][t];
                let seq = &mut p.tracks[t];
                seq.length = (tr.scale_per_track_mode.per_track_len as u16).clamp(1, 64);
                seq.speed = speed(tr.scale_per_track_mode.per_track_scale);
                let base_slot = track_slot(ot_part, t);
                let masks = &tr.trig_masks;
                for (what, mask) in [("trigs one-shot (quedan como trigs comunes)", &masks.oneshot), ("trigs con slide (sin equivalente)", &masks.slide)] {
                    for _ in 0..mask.iter().map(|b| b.count_ones()).sum::<u32>() {
                        notes.add(what);
                    }
                }
                if masks.recorder.iter().any(|&b| b != 0) {
                    notes.add("trigs de grabación (sin equivalente)");
                }
                for step in 0..64 {
                    let on = mask_bit(&masks.trigger, step);
                    if !(on || mask_bit(&masks.trigless, step) || mask_bit(&masks.plock, step)) {
                        continue;
                    }
                    let trig = &mut seq.trigs[step];
                    trig.on = on;
                    let l = &tr.plocks[step];
                    let raw = AudioRaw {
                        machine: [l.machine.param1, l.machine.param2, l.machine.param3, l.machine.param4, l.machine.param5, l.machine.param6],
                        lfo: [l.lfo.spd1, l.lfo.spd2, l.lfo.spd3, l.lfo.dep1, l.lfo.dep2, l.lfo.dep3],
                        amp: [l.amp.atk, l.amp.hold, l.amp.rel, l.amp.vol, l.amp.bal, NO_LOCK],
                        fx: [[l.fx1.param_1, l.fx1.param_2, l.fx1.param_3, l.fx1.param_4, l.fx1.param_5, l.fx1.param_6], [l.fx2.param_1, l.fx2.param_2, l.fx2.param_3, l.fx2.param_4, l.fx2.param_5, l.fx2.param_6]],
                    };
                    audio_locks(cat, ctx, &raw, &mut trig.locks, &mut notes);
                    // El sample del trig.
                    let locked = match ctx.kind {
                        STATIC if l.static_slot_id != NO_LOCK => Some(SlotId::Static(l.static_slot_id)),
                        FLEX if (l.flex_slot_id as usize) < FLEX_SLOTS => Some(SlotId::Flex(l.flex_slot_id)),
                        _ => None,
                    };
                    if let Some(id) = locked {
                        match index_of(id) {
                            Some(i) => {
                                trig.locks[Param::Smpl as usize] = i;
                                let s = if ctx.kind == FLEX { &ot_part.audio_track_machine_setup[t].flex_machine } else { &ot_part.audio_track_machine_setup[t].static_machine };
                                let (mode, base) = (stretch(s.tstr, Some(id)), stretch(s.tstr, base_slot));
                                if mode != base {
                                    trig.locks[Param::Mode as usize] = mode;
                                }
                                if !ctx.slic && trimmed(id) != base_slot.is_some_and(trimmed) {
                                    trig.locks[Param::Slic as usize] = trimmed(id) as u8;
                                }
                            }
                            None => notes.add("locks a un slot sin sample"),
                        }
                    }
                    trig_extras(tr.trig_offsets_repeats_conditions[step].count, tr.trig_offsets_repeats_conditions[step].condition, on && mask_bit(&masks.swing, step), tr.swing_amount, &mut trig.locks, &mut notes);
                }
            }
            for t in 0..MIDI_TRACKS {
                notes.at(format!("{}/M{}", crate::file::pattern_label(b * PATTERNS + pi), t + 1));
                let tr = &ot.midi_track_trigs[t];
                let seq = &mut p.tracks[TRACKS + t];
                seq.length = (tr.scale_per_track_mode.per_track_len as u16).clamp(1, 64);
                seq.speed = speed(tr.scale_per_track_mode.per_track_scale);
                let masks = &tr.trig_masks;
                for step in 0..64 {
                    let on = mask_bit(&masks.trigger, step);
                    if !(on || mask_bit(&masks.trigless, step) || mask_bit(&masks.plock, step)) {
                        continue;
                    }
                    let trig = &mut seq.trigs[step];
                    trig.on = on;
                    let l = &tr.plocks[step];
                    let raw = MidiRaw {
                        note: [l.midi.note, l.midi.vel, l.midi.len, l.midi.not2, l.midi.not3, l.midi.not4],
                        lfo: [l.lfo.spd1, l.lfo.spd2, l.lfo.spd3, l.lfo.dep1, l.lfo.dep2, l.lfo.dep3],
                        arp: [l.arp.tran, l.arp.leg, l.arp.mode, l.arp.spd, l.arp.rnge, l.arp.nlen],
                        cc1: [l.ctrl1.pb, l.ctrl1.at, l.ctrl1.cc1, l.ctrl1.cc2, l.ctrl1.cc3, l.ctrl1.cc4],
                        cc2: [l.ctrl2.cc5, l.ctrl2.cc6, l.ctrl2.cc7, l.ctrl2.cc8, l.ctrl2.cc9, l.ctrl2.cc10],
                    };
                    midi_locks(&raw, &mut trig.locks, &mut notes);
                    trig_extras(tr.trig_offsets_repeats_conditions[step].count, tr.trig_offsets_repeats_conditions[step].condition, on && mask_bit(&masks.swing, step), tr.swing_amount, &mut trig.locks, &mut notes);
                }
            }
            song.patterns[b * PATTERNS + pi] = Some(Arc::from(p));
        }
    }

    let mut mutes = [false; ALL_TRACKS];
    for t in 0..TRACKS {
        mutes[t] = project.mutes.0 >> t & 1 != 0;
        mutes[TRACKS + t] = project.mutes.1 >> t & 1 != 0;
    }
    let last = project.bank * PATTERNS + project.pattern;
    let last_pattern = if song.patterns[last].is_some() { last } else { song.patterns.iter().position(|p| p.is_some()).unwrap_or(0) };
    Ok(Imported { song, pool, mutes, last_pattern, tempo: project.tempo, notes: notes.list() })
}

/// Condición, microtiming, repeticiones y swing de un trig.
fn trig_extras(count: u8, condition: u8, swung: bool, swing: u8, locks: &mut Locks, notes: &mut Notes) {
    let cond = condition & 127;
    if cond != 0 && cond <= COND_MAX {
        locks[Param::Cond as usize] = cond;
    }
    if count >> 5 != 0 {
        notes.add("trigs con repeticiones (TRIG COUNT, sin equivalente)");
    }
    let mut micro = micro_of(count, condition) as i32;
    if micro == 0 && swung && swing > 0 {
        // El swing, como el atraso que le da a sus pasos.
        micro = (swing as i32 * 24 + 25) / 50;
    }
    if micro != 0 {
        locks[Param::Micr as usize] = Param::Micr.clamp(64 + micro);
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn strt_with_slices_counts_two_values_per_slice_like_the_manual_says() {
        // SL1 = 0, SL2 = 2, SL3 = 4, SL4 = 6; el último valor es SL64.
        assert_eq!([0, 1, 2, 4, 6, 127].map(slice_in), [1, 1, 2, 3, 4, 64]);
        assert_eq!([1, 2, 3, 4, 64].map(slice_out), [0, 2, 4, 6, 126]);
        for n in 1..=MAX_SLICES as u8 {
            assert_eq!(slice_in(slice_out(n)), n);
        }
    }

    #[test]
    fn the_first_page_of_a_trig_mask_has_its_halves_crossed() {
        assert_eq!([0, 8, 16, 24, 32, 48, 63].map(mask_byte), [7, 6, 4, 5, 2, 0, 1]);
        let mut mask = [0u8; 8];
        mask[7] = 1;
        assert!(mask_bit(&mask, 0) && !mask_bit(&mask, 1));
    }

    #[test]
    fn microtiming_reads_the_values_seen_on_the_machine() {
        // (primer byte, segundo byte) → 384avos, de los ejemplos de ot-tools-io.
        for ((count, cond), micro) in [((20, 128), -23), ((26, 0), -12), ((29, 0), -6), ((30, 128), -3), ((1, 128), 3), ((3, 0), 6), ((6, 0), 12), ((11, 128), 23)] {
            assert_eq!(micro_of(count, cond), micro, "{count} {cond}");
            assert_eq!(micro_bytes(micro), (count, cond), "{micro}");
        }
        // Las repeticiones y la condición comparten esos bytes.
        assert_eq!(micro_of(20 + 32 * 2, 128 + 1), -23);
    }

    #[test]
    fn pitch_goes_to_semitones_and_cents_and_back() {
        assert_eq!(pitch_in(64), (64, 64));
        assert_eq!(pitch_in(127).0, 76);
        assert_eq!(pitch_in(0), (52, 64));
        for raw in 0..=127 {
            let (semis, fine) = pitch_in(raw);
            assert_eq!(pitch_out(semis, fine), raw);
        }
    }

    #[test]
    fn the_arp_key_is_read_as_the_system_that_saved_it_wrote_it() {
        // De fábrica: 1 = C mayor, 2 = C menor, 24 = B menor.
        assert_eq!((key_in(1, false), key_in(2, false), key_in(24, false)), ((1, 0), (1, 1), (12, 1)));
        // octamax: doce tónicas por escala.
        assert_eq!((key_in(1, true), key_in(13, true), key_in(62, true)), ((1, 0), (1, 1), (2, 5)));
        for v in 0..=24 {
            let (k, s) = key_in(v, false);
            assert_eq!(key_out(k, s, false), v);
        }
        for v in 0..=144 {
            let (k, s) = key_in(v, true);
            assert_eq!(key_out(k, s, true), v);
        }
    }

    #[test]
    fn project_work_is_read_by_sections() {
        let text = "[META]\r\nTYPE=OCTATRACK DPS-1 PROJECT\r\nOS_VERSION=R0178OCTAMAX_2j\r\n[/META]\r\n\r\n[SAMPLE]\r\nTYPE=STATIC\r\nSLOT=160\r\nPATH=../AUDIO/a.aif\r\n[/SAMPLE]\r\n";
        let s = sections(text);
        assert_eq!(s.len(), 2);
        assert_eq!(value(&s[0].1, "OS_VERSION"), Some("R0178OCTAMAX_2j"));
        assert_eq!((number(&s[1].1, "SLOT"), value(&s[1].1, "PATH")), (Some(160), Some("../AUDIO/a.aif")));
    }

    fn catalog() -> FxCatalog {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        FxCatalog::new(&reg)
    }

    /// Con `OT_PROJECT=<carpeta>` convierte un proyecto de verdad (sólo lo
    /// lee) y cuenta lo que salió: `cargo test -p teletrack real_project -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn a_real_project_converts_and_survives_the_project_file() {
        let Ok(dir) = std::env::var("OT_PROJECT") else { return };
        let cat = catalog();
        let got = import(Path::new(&dir), &cat).unwrap();
        let patterns = got.song.patterns.iter().flatten().count();
        let trigs: usize = got.song.patterns.iter().flatten().map(|p| p.tracks.iter().map(|t| t.trigs.iter().filter(|t| t.on).count()).sum::<usize>()).sum();
        let locks: usize = got.song.patterns.iter().flatten().map(|p| p.tracks.iter().map(|t| t.trigs.iter().map(|t| t.locks.iter().filter(|&&v| v != NO_LOCK).count()).sum::<usize>()).sum::<usize>()).sum();
        let mut hist = [0usize; 4];
        for p in got.song.patterns.iter().flatten() {
            hist[p.part as usize % 4] += 1;
        }
        println!("parts de los patterns: {hist:?}");
        println!("tempo {:?} · pool {} · parts {} · patterns {patterns} · trigs {trigs} · locks {locks} · último {}", got.tempo, got.pool.len(), got.song.parts.iter().flatten().count(), crate::file::pattern_label(got.last_pattern));
        let missing: Vec<_> = got.pool.iter().filter(|s| !s.file.is_file()).map(|s| s.file.display().to_string()).collect();
        println!("faltan {} archivos {:?}", missing.len(), missing.iter().take(5).collect::<Vec<_>>());
        for s in got.pool.iter().take(6) {
            println!("  {:?} {} slices {} trim {:?} loop {} tempo {:?} q {}", s.slot, s.file.display(), s.marks.slices.len(), s.marks.trim, s.looped, s.tempo, s.quant);
        }
        for n in &got.notes {
            println!("  · {n}");
        }
        let pool: Vec<String> = got.pool.iter().map(|s| s.file.to_string_lossy().into_owned()).collect();
        let f = crate::file::to_file(&got.song, &pool, &got.mutes, false, got.last_pattern, &Default::default(), &cat);
        let text = toml::to_string(&f).unwrap();
        println!("proyecto: {} kB", text.len() / 1024);
        let back = crate::file::from_file(&toml::from_str(&text).unwrap(), &cat).unwrap();
        assert_eq!(back.warnings, Vec::<String>::new());
        for i in 0..MAX_PARTS {
            let (a, b) = (got.song.part(i), back.song.part(i));
            for t in 0..ALL_TRACKS {
                for p in ALL_PARAMS {
                    assert_eq!(a.tracks[t].params[p as usize], b.tracks[t].params[p as usize], "part {i} pista {t} {:?}", p);
                }
                assert!(a.tracks[t] == b.tracks[t], "part {i} pista {t}");
            }
            assert!(a == b, "part {i}");
        }
        for i in 0..MAX_PATTERNS {
            assert!(got.song.pat(i) == back.song.pat(i), "pattern {i}");
        }
    }

    /// Con `OT_PROJECT` y `OT_OUT` (una carpeta de prueba): convierte el
    /// proyecto, lo exporta ahí sin copiar samples, lo vuelve a leer y
    /// cuenta lo que cambió en la vuelta.
    #[test]
    #[ignore]
    fn a_real_project_goes_out_and_comes_back() {
        let (Ok(dir), Ok(out)) = (std::env::var("OT_PROJECT"), std::env::var("OT_OUT")) else { return };
        let cat = catalog();
        let got = import(Path::new(&dir), &cat).unwrap();
        let pool: Vec<Option<crate::ot_out::OutSample>> = got
            .pool
            .iter()
            .map(|s| {
                let frames = s.marks.trim.1.max(s.marks.slices.iter().map(|x| x.1).max().unwrap_or(0)).max(1) as usize;
                let (slices, whole_loop) = s.slices(frames);
                Some(crate::ot_out::OutSample { source: s.file.clone(), frames, rate: 44_100.0, slices, whole_loop, tempo: s.tempo, quant: s.quant })
            })
            .collect();
        let mut taken = Default::default();
        let paths: BTreeMap<usize, String> = pool.iter().enumerate().filter_map(|(i, s)| Some((i, crate::ot_out::place(Path::new(&out), "vuelta", &s.as_ref()?.source, false, &mut taken).ok()?.0))).collect();
        let done = crate::ot_out::export(&got.song, &pool, &got.mutes, got.last_pattern, got.tempo.unwrap_or(120.0), &cat, Path::new(&out), "vuelta", &paths, 0, true).unwrap();
        println!("exportado {} · samples {} · patterns {}", done.project.display(), done.samples, done.patterns);
        for n in &done.notes {
            println!("  · {n}");
        }
        for b in 1..=16 {
            let bank = BankFile::from_data_file(&done.project.join(format!("bank{b:02}.work"))).unwrap();
            assert!(ot_tools_io::HasChecksumField::check_checksum(&bank).unwrap(), "checksum del banco {b}");
        }
        // La biblioteca de referencia lee lo escrito como un proyecto de fábrica.
        let project = ot_tools_io::ProjectFile::from_data_file(&done.project.join("project.work")).unwrap();
        assert_eq!(project.slots.flex_slots.iter().flatten().count() + project.slots.static_slots.iter().flatten().count(), done.samples);
        let markers = MarkersFile::from_data_file(&done.project.join("markers.work")).unwrap();
        assert!(ot_tools_io::HasChecksumField::check_checksum(&markers).unwrap());
        let back = import(&done.project, &cat).unwrap();
        assert_eq!(back.pool.len(), got.pool.len());
        let mut diffs: BTreeMap<String, usize> = BTreeMap::new();
        for i in 0..MAX_PARTS {
            let (a, b) = (got.song.part(i), back.song.part(i));
            for t in 0..ALL_TRACKS {
                for p in ALL_PARAMS {
                    if p != Param::Smpl && a.tracks[t].params[p as usize] != b.tracks[t].params[p as usize] {
                        *diffs.entry(format!("part {:?}", p)).or_default() += 1;
                        if p.lfo_field().is_some_and(|f| f.1 == LFO_DEST) && diffs[&format!("part {:?}", p)] < 8 {
                            println!("    part {i} pista {t} {:?}: {:?} → {:?}", p, lfo_target(t, a.tracks[t].params[p as usize]), lfo_target(t, b.tracks[t].params[p as usize]));
                        }
                    }
                }
                let name = |song: &Song, v: u8, pool: &[PoolSource]| pool.get(v as usize).map(|s| s.file.clone()).filter(|_| song.banks > 0);
                if !is_midi(t) && name(&got.song, a.tracks[t].params[Param::Smpl as usize], &got.pool) != name(&back.song, b.tracks[t].params[Param::Smpl as usize], &back.pool) {
                    *diffs.entry("part sample".into()).or_default() += 1;
                    if diffs["part sample"] < 6 {
                        println!("    part {i} pista {t}: {:?} → {:?}", a.tracks[t].params[Param::Smpl as usize], b.tracks[t].params[Param::Smpl as usize]);
                    }
                }
                if a.tracks[t].fx != b.tracks[t].fx {
                    *diffs.entry("part fx".into()).or_default() += 1;
                }
                for s in 0..SCENES {
                    for p in ALL_PARAMS {
                        if a.scenes[s][t][p as usize] != b.scenes[s][t][p as usize] {
                            *diffs.entry(format!("scene {:?}", p)).or_default() += 1;
                        }
                    }
                }
            }
        }
        let mut trigs = 0;
        for i in 0..MAX_PATTERNS {
            let (a, b) = (got.song.pat(i), back.song.pat(i));
            if (a.part, a.length, a.speed, a.per_track) != (b.part, b.length, b.speed, b.per_track) {
                *diffs.entry("pattern cabecera".into()).or_default() += 1;
            }
            for t in 0..ALL_TRACKS {
                if (a.tracks[t].length, a.tracks[t].speed) != (b.tracks[t].length, b.tracks[t].speed) {
                    *diffs.entry("pattern largo de pista".into()).or_default() += 1;
                }
                for s in 0..64 {
                    let (x, y) = (&a.tracks[t].trigs[s], &b.tracks[t].trigs[s]);
                    trigs += x.on as usize;
                    if x.on != y.on {
                        *diffs.entry("trig on".into()).or_default() += 1;
                    }
                    for p in ALL_PARAMS {
                        if p != Param::Smpl && x.locks[p as usize] != y.locks[p as usize] {
                            *diffs.entry(format!("lock {:?} ({} → {})", p, x.locks[p as usize].min(200), y.locks[p as usize].min(200))).or_default() += 1;
                        }
                    }
                    let file = |v: u8, pool: &[PoolSource]| pool.get(v as usize).map(|s| s.file.clone());
                    if file(x.locks[Param::Smpl as usize], &got.pool) != file(y.locks[Param::Smpl as usize], &back.pool) {
                        *diffs.entry("lock sample".into()).or_default() += 1;
                    }
                }
            }
        }
        println!("{trigs} trigs comparados");
        let mut list: Vec<_> = diffs.into_iter().collect();
        list.sort_by_key(|a| std::cmp::Reverse(a.1));
        for (what, n) in list.iter().take(60) {
            println!("  ≠ {n:6} {what}");
        }
    }
}
