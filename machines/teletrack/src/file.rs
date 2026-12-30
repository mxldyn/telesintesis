//! Formato de archivo de teletrack: TOML legible que guarda sólo lo que difiere
//! de los valores por defecto (trigs presentes, locks puestos, params tocados).
//!
//! Los parámetros de los slots FX se guardan con el id que les da el plugin
//! (`fx1_lp`, `fx2_mix`), así el archivo se entiende y sobrevive a que un
//! plugin agregue parámetros al final.

use crate::fx::FxCatalog;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

type ParamMap = BTreeMap<String, u8>;

/// Todo lo que el proyecto guarda de teletrack, en memoria.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Song {
    /// `MAX_PATTERNS` lugares (banco × 16 + pattern); `None` = vacío.
    pub patterns: Vec<Option<Arc<Pattern>>>,
    /// `MAX_PARTS` lugares (banco × 4 + part); `None` = la de fábrica.
    pub parts: Vec<Option<Arc<Part>>>,
    pub default_part: Part,
    /// Nombre de cada pattern ("" = sin nombre).
    pub names: Vec<String>,
    /// Color de cada pattern, entre `tele_ui::PAD_COLORS` (0 = el de la máquina).
    pub colors: Vec<u8>,
    /// Nombre de cada banco ("" = sólo su letra).
    pub bank_names: Vec<String>,
    /// Bancos a la vista.
    pub banks: usize,
    /// Cadena: (pattern, repeticiones).
    pub chain: Vec<(u16, u8)>,
    pub chain_on: bool,
    empty: Box<Pattern>,
}

impl Song {
    pub fn new(d: &FxDefaults) -> Self {
        Self {
            patterns: (0..MAX_PATTERNS).map(|_| None).collect(),
            parts: (0..MAX_PARTS).map(|_| None).collect(),
            default_part: Part::new(d),
            names: vec![String::new(); MAX_PATTERNS],
            colors: vec![0; MAX_PATTERNS],
            bank_names: vec![String::new(); MAX_BANKS],
            banks: DEFAULT_BANKS,
            chain: Vec::new(),
            chain_on: false,
            empty: Box::default(),
        }
    }

    pub fn pat(&self, id: usize) -> &Pattern {
        self.patterns[id].as_deref().unwrap_or(&self.empty)
    }

    pub fn part(&self, part: usize) -> &Part {
        self.parts[part].as_deref().unwrap_or(&self.default_part)
    }

    /// Part (global) que usa un pattern.
    pub fn part_of(&self, id: usize) -> usize {
        id / PATTERNS * PARTS + (self.pat(id).part as usize).min(PARTS - 1)
    }
}

/// "A01" … "P16" (y "AA01"… después del banco Z).
pub(crate) fn pattern_label(id: usize) -> String {
    format!("{}{:02}", bank_label(id / PATTERNS), id % PATTERNS + 1)
}

pub(crate) fn bank_label(bank: usize) -> String {
    let letter = |n: usize| (b'A' + (n % 26) as u8) as char;
    if bank < 26 { letter(bank).to_string() } else { format!("{}{}", letter(bank / 26 - 1), letter(bank)) }
}

fn one() -> u8 {
    1
}
fn yes() -> bool {
    true
}
fn is_zero(v: &u8) -> bool {
    *v == 0
}
fn is_one(v: &u8) -> bool {
    *v == 1
}
fn is_true(v: &bool) -> bool {
    *v
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TeletrackFile {
    /// Versión del formato. Antes de la 2, una pista sin `smpl` usaba el slot
    /// de su número. Antes de la 3 había un solo banco y un largo por pattern.
    /// Antes de la 4 no había DEC: la caída después de HOLD la daba REL.
    /// Antes de la 5 los largos de nota MIDI iban en octavos de paso.
    /// Antes de la 7 el pool tenía 128 lugares y "sin sample" era el 127.
    #[serde(default)]
    pub version: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banks: Option<u8>,
    /// Los bancos con nombre: su letra ("A", "M"…) y el nombre.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub bank_names: std::collections::BTreeMap<String, String>,
    /// Fuentes del pool: rutas (relativas al proyecto) o `builtin:<nombre>`.
    #[serde(default)]
    pub pool: Vec<String>,
    /// Pistas en mute (1..16; 9..16 = MIDI).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mutes: Vec<u8>,
    /// La salida MIDI de la máquina está cerrada: no manda nada.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub midi_off: bool,
    /// El pattern en el que estaba al guardar ("A01"): al abrir se retoma ahí.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last_pattern: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<ChainFile>,
    /// Los VST puestos en las cadenas (las parts los nombran `vst:<id>`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vst: Vec<crate::vst::VstFile>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chain_on: bool,
    /// A qué está asignada cada perilla de la miniatura.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<MacroFile>,
    /// La espera con que graba cada pista (1..16): pasos, 0 = el largo del
    /// pattern, -1 = sin espera.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rec_quant: Vec<i32>,
    #[serde(default)]
    pub parts: Vec<PartFile>,
    #[serde(default)]
    pub patterns: Vec<PatternFile>,
}

/// Una perilla de la miniatura (1..8) y el parámetro que mueve: la pista
/// (1..16; 9..16 = MIDI) y su clave.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct MacroFile {
    /// La part (1…) que tiene la asignación. Sin ella (un proyecto de
    /// antes, cuando eran de toda la máquina), vale para todas.
    #[serde(default, skip_serializing_if = "no_part")]
    pub part: u16,
    pub knob: u8,
    pub track: u8,
    pub param: String,
}

/// Lo que mueve cada perilla de la miniatura: pista y parámetro.
pub(crate) type Macros = [Option<(usize, Param)>; MACROS];
/// Las de cada part, por su índice.
pub(crate) type PartMacros = std::collections::BTreeMap<usize, Macros>;

fn no_part(n: &u16) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct ChainFile {
    /// "A01".
    pub pattern: String,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub repeats: u8,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PartFile {
    /// Banco 1.. y part 1..4.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub bank: u8,
    pub part: u8,
    pub scene_a: u8,
    pub scene_b: u8,
    /// Forma del crossfade (0 = lineal, lo de antes).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub xfade_curve: u8,
    #[serde(default)]
    pub tracks: Vec<PartTrackFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<SceneFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PartTrackFile {
    /// Pista 1..16.
    pub track: u8,
    /// Plugin de cada slot, si no es el de fábrica (`"none"` = vacío).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx1: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx3: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx4: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: ParamMap,
    /// Los efectos apagados de la cadena (1..4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx_off: Vec<u8>,
    /// Secuencia del arpegiador de una pista MIDI: semitonos que corre la
    /// nota cada paso, y los pasos apagados (1..16).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arp: Vec<i8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arp_off: Vec<u8>,
    /// La onda dibujada de la pista para los LFO: el valor de cada paso
    /// (-127..127) y los pasos (1..16) que van en rampa al siguiente.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lfo_design: Vec<i8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lfo_ramp: Vec<u8>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct SceneFile {
    /// Scene 1..16 y pista 1..16, como en la pantalla.
    pub scene: u8,
    pub track: u8,
    pub locks: ParamMap,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PatternFile {
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub bank: u8,
    /// Pattern 1..16.
    pub pattern: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// El color del pattern, por su nombre ("red", "cyan"…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    pub part: u8,
    /// Largo maestro (0 = automático) y velocidad ("1x").
    #[serde(default)]
    pub length: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
    /// `false` = todas las pistas usan el largo y la velocidad del pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_track: Option<bool>,
    /// Cuándo cambia ("end", "bar", "beat", "now") y cómo arranca el que
    /// sigue ("first", "keep").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
    /// Cuánto espera RETRIG, como el QUANT de los slices: ausente = FREE,
    /// 0 = el pattern entero, n = pasos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrig_quant: Option<u16>,
    /// Pistas con largo o velocidad distintos de 16 / 1x.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackFile>,
    #[serde(default)]
    pub trigs: Vec<TrigFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TrackFile {
    pub track: u8,
    pub length: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TrigFile {
    pub track: u8,
    pub step: u16,
    /// `false` = sólo p-locks, sin disparo.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub on: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locks: ParamMap,
}

/// Nombres de parámetros de una pista, según los plugins de sus slots.
struct Keys<'a> {
    cat: &'a FxCatalog,
    fx: [u16; FX_SLOTS],
}

impl Keys<'_> {
    fn key(&self, p: Param) -> Option<String> {
        match p.fx_slot() {
            None => Some(p.info().key.to_string()),
            Some((slot, n)) => {
                let e = self.cat.get(self.fx[slot])?;
                e.params.get(n).map(|pi| format!("fx{}_{}", slot + 1, pi.id))
            }
        }
    }

    fn param(&self, key: &str) -> Option<Param> {
        for slot in 0..FX_SLOTS {
            if let Some(id) = key.strip_prefix(["fx1_", "fx2_", "fx3_", "fx4_"][slot]) {
                let e = self.cat.get(self.fx[slot])?;
                return e.params.iter().position(|pi| pi.id == id).map(|n| Param::fx(slot, n));
            }
        }
        Param::from_key(key).filter(|p| p.fx_slot().is_none())
    }

    fn to_map(&self, values: &Locks, keep: impl Fn(Param) -> bool) -> ParamMap {
        ALL_PARAMS
            .into_iter()
            .filter(|&p| keep(p))
            .filter_map(|p| Some((self.key(p)?, values[p as usize])))
            .collect()
    }

    /// Aplica `map` sobre `into`; las claves desconocidas van a `warnings`.
    fn apply(&self, map: &ParamMap, into: &mut Locks, warnings: &mut Vec<String>) {
        for (k, &v) in map {
            match self.param(k) {
                Some(p) => into[p as usize] = p.clamp(v as i32),
                None => warnings.push(format!("parámetro desconocido: {k}")),
            }
        }
    }
}

/// En los proyectos de antes de DEC, REL era la caída después de HOLD (lo
/// que ahora hace DEC): donde había un REL escrito, pasa a DEC, y REL queda
/// en su valor inicial.
fn old_decay(version: u8, map: &ParamMap, into: &mut Locks) {
    if version < 4 && map.contains_key("rel") && !map.contains_key("dec") {
        into[Param::Dec as usize] = into[Param::Rel as usize];
        into[Param::Rel as usize] = Param::Rel.info().default;
    }
}

/// Antes de la versión 6, LEN era la fracción del slice que sonaba (127 =
/// entero); ahora 64 es el slice entero y de ahí para arriba cuenta slices.
fn old_len(version: u8, map: &ParamMap, into: &mut Locks) {
    if version < 6 && let Some(&v) = map.get("len") {
        into[Param::Len as usize] = len_from_fraction(v);
    }
}

/// Antes de la versión 5, el largo de las notas MIDI iba en octavos de paso
/// y el de las del arpegio en octavos de su propio paso; ahora los dos van
/// en ticks (6 = un paso), como en el Octatrack.
fn old_lengths(version: u8, map: &ParamMap, into: &mut Locks) {
    if version >= 5 {
        return;
    }
    if let Some(&v) = map.get("mlen").filter(|&&v| v < LEN_INF) {
        into[Param::MLen as usize] = ((v as u32 * 6 + 4) / 8).clamp(1, LEN_INF as u32 - 1) as u8;
    }
    if let Some(&v) = map.get("arp_nlen") {
        let spd = match into[Param::ArpSpd as usize] {
            NO_LOCK => Param::ArpSpd.info().default,
            spd => spd,
        };
        into[Param::ArpNlen as usize] = ((v as u32 * spd as u32 + 4) / 8).clamp(1, 127) as u8;
    }
}

/// Índice 1-based de archivo → índice 0-based, validado.
fn index(v: impl Into<usize>, max: usize, what: &str) -> Result<usize, String> {
    let v = v.into();
    match v {
        i @ 1.. if i <= max => Ok(i - 1),
        _ => Err(format!("{what} fuera de rango: {v} (1..{max})")),
    }
}

fn plugin_name(cat: &FxCatalog, plugin: u16) -> String {
    cat.get(plugin).map_or_else(|| "none".to_string(), |e| e.id.clone())
}


fn speed_name(speed: u8) -> Option<String> {
    (speed != DEFAULT_SPEED).then(|| SPEEDS[(speed as usize).min(SPEEDS.len() - 1)].0.to_string())
}

fn speed_index(name: &Option<String>, warnings: &mut Vec<String>) -> u8 {
    let Some(name) = name else { return DEFAULT_SPEED };
    SPEEDS.iter().position(|s| s.0 == name).map_or_else(
        || {
            warnings.push(format!("velocidad desconocida: {name}"));
            DEFAULT_SPEED
        },
        |i| i as u8,
    )
}

fn named(names: &[&str], value: &Option<String>, warnings: &mut Vec<String>) -> u8 {
    let Some(v) = value else { return 0 };
    names.iter().position(|n| n == v).map_or_else(
        || {
            warnings.push(format!("valor desconocido: {v}"));
            0
        },
        |i| i as u8,
    )
}

/// "A01" → id del pattern.
fn parse_label(label: &str) -> Option<usize> {
    let letters = label.chars().take_while(|c| c.is_ascii_uppercase()).count();
    let n: usize = label.get(letters..)?.parse().ok()?;
    let bank = (0..MAX_BANKS).find(|&b| bank_label(b) == label[..letters])?;
    (1..=PATTERNS).contains(&n).then(|| bank * PATTERNS + n - 1)
}

pub(crate) fn to_file(song: &Song, pool: &[String], mutes: &[bool; ALL_TRACKS], midi_off: bool, last: usize, macros: &PartMacros, cat: &FxCatalog) -> TeletrackFile {
    let defaults = cat.defaults();
    let parts = song
        .parts
        .iter()
        .enumerate()
        .filter_map(|(i, part)| Some((i, part.as_deref()?)))
        .filter(|(_, part)| **part != Part::new(&defaults))
        .map(|(i, part)| {
            let tracks = part
                .tracks
                .iter()
                .enumerate()
                .filter(|(t, pt)| **pt != PartTrack::new(*t, &defaults))
                .map(|(t, pt)| {
                    let base = PartTrack::new(t, &defaults);
                    let keys = Keys { cat, fx: pt.fx };
                    let changed = |slot: usize| (pt.fx[slot] != base.fx[slot]).then(|| plugin_name(cat, pt.fx[slot]));
                    // Un parámetro FX se guarda si cambió el plugin o el valor.
                    let params = keys.to_map(&pt.params, |p| match p.fx_slot() {
                        Some((slot, _)) if pt.fx[slot] != base.fx[slot] => true,
                        _ => pt.params[p as usize] != base.params[p as usize],
                    });
                    // La secuencia del arpegio, hasta su último paso tocado.
                    let last = pt.arp.iter().rposition(|&o| o != 0).map_or(0, |i| i + 1);
                    let arp_off = (0..ARP_STEPS).filter(|&i| pt.arp_off >> i & 1 != 0).map(|i| i as u8 + 1).collect();
                    PartTrackFile {
                        track: t as u8 + 1,
                        fx1: changed(0),
                        fx2: changed(1),
                        fx3: changed(2),
                        fx4: changed(3),
                        params,
                        fx_off: (0..FX_SLOTS).filter(|&i| pt.fx_off >> i & 1 != 0).map(|i| i as u8 + 1).collect(),
                        arp: pt.arp[..last].to_vec(),
                        arp_off,
                        lfo_design: pt.design[..pt.design.iter().rposition(|&v| v != 0).map_or(0, |i| i + 1)].to_vec(),
                        lfo_ramp: (0..LFO_STEPS).filter(|&i| pt.design_interp >> i & 1 != 0).map(|i| i as u8 + 1).collect(),
                    }
                })
                .collect();
            let mut scenes = Vec::new();
            for (s, scene) in part.scenes.iter().enumerate() {
                for (t, locks) in scene.iter().enumerate() {
                    let keys = Keys { cat, fx: part.tracks[t].fx };
                    let locks = keys.to_map(locks, |p| locks[p as usize] != NO_LOCK);
                    if !locks.is_empty() {
                        scenes.push(SceneFile { scene: s as u8 + 1, track: t as u8 + 1, locks });
                    }
                }
            }
            PartFile {
                bank: (i / PARTS) as u8 + 1,
                part: (i % PARTS) as u8 + 1,
                scene_a: part.scene_a + 1,
                scene_b: part.scene_b + 1,
                xfade_curve: part.xfade_curve,
                tracks,
                scenes,
            }
        })
        .collect();

    let blank = Pattern::default();
    let patterns = song
        .patterns
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, p.as_deref()?)))
        .filter(|(i, p)| **p != blank || !song.names[*i].is_empty() || song.colors[*i] != 0)
        .map(|(i, p)| {
            let part = song.part(song.part_of(i));
            let mut trigs = Vec::new();
            let mut tracks = Vec::new();
            for (t, seq) in p.tracks.iter().enumerate() {
                if seq.length != blank.tracks[t].length || seq.speed != DEFAULT_SPEED {
                    tracks.push(TrackFile { track: t as u8 + 1, length: seq.length, speed: speed_name(seq.speed) });
                }
                let keys = Keys { cat, fx: part.tracks[t].fx };
                for (s, trig) in seq.trigs.iter().enumerate() {
                    if trig.on || trig.has_locks() {
                        let locks = keys.to_map(&trig.locks, |q| trig.locks[q as usize] != NO_LOCK);
                        trigs.push(TrigFile { track: t as u8 + 1, step: s as u16 + 1, on: trig.on, locks });
                    }
                }
            }
            PatternFile {
                bank: (i / PATTERNS) as u8 + 1,
                pattern: (i % PATTERNS) as u8 + 1,
                name: song.names[i].clone(),
                color: tele_ui::PAD_COLORS.get(song.colors[i] as usize).filter(|_| song.colors[i] != 0).map(|c| c.0.to_string()),
                part: p.part + 1,
                length: p.length,
                speed: speed_name(p.speed),
                per_track: (!p.per_track).then_some(false),
                change: (p.change != CHANGE_END).then(|| CHANGES[p.change as usize % CHANGES.len()].to_string()),
                start: (p.start != START_FIRST).then(|| STARTS[p.start as usize % STARTS.len()].to_string()),
                retrig_quant: quant_to_file(p.retrig_quant),
                tracks,
                trigs,
            }
        })
        .collect();

    TeletrackFile {
        version: 7,
        vst: Vec::new(),
        banks: (song.banks != DEFAULT_BANKS).then_some(song.banks as u8),
        bank_names: song.bank_names.iter().enumerate().filter(|(_, n)| !n.is_empty()).map(|(b, n)| (bank_label(b), n.clone())).collect(),
        pool: pool.to_vec(),
        mutes: (0..ALL_TRACKS).filter(|&t| mutes[t]).map(|t| t as u8 + 1).collect(),
        midi_off,
        last_pattern: pattern_label(last),
        chain: song.chain.iter().map(|&(id, repeats)| ChainFile { pattern: pattern_label(id as usize), repeats }).collect(),
        chain_on: song.chain_on,
        rec_quant: Vec::new(),
        macros: macros
            .iter()
            .flat_map(|(&part, of_part)| {
                of_part.iter().enumerate().filter_map(move |(k, m)| {
                    m.map(|(track, p)| MacroFile { part: part as u16 + 1, knob: k as u8 + 1, track: track as u8 + 1, param: p.info().key.to_string() })
                })
            })
            .collect(),
        parts,
        patterns,
    }
}

pub(crate) struct Loaded {
    pub song: Song,
    pub mutes: [bool; ALL_TRACKS],
    pub midi_off: bool,
    pub macros: PartMacros,
    /// El pattern en el que se guardó (el primero, en un proyecto que no lo dice).
    pub last_pattern: usize,
    /// Cosas que no se pudieron cargar (plugins que faltan, claves viejas).
    pub warnings: Vec<String>,
}

pub(crate) fn from_file(f: &TeletrackFile, cat: &FxCatalog) -> Result<Loaded, String> {
    let defaults = cat.defaults();
    let mut song = Song::new(&defaults);
    let mut warnings = Vec::new();
    if f.pool.len() > POOL {
        return Err(format!("el pool tiene {} samples (máximo {POOL})", f.pool.len()));
    }
    song.banks = f.banks.map_or(DEFAULT_BANKS, |b| (b as usize).clamp(1, MAX_BANKS));
    for (letter, name) in &f.bank_names {
        if let Some(b) = (0..MAX_BANKS).find(|&b| bank_label(b) == *letter) {
            song.bank_names[b] = name.clone();
        }
    }
    // Parts de fábrica según la versión del archivo.
    let mut base = Part::new(&defaults);
    if f.version < 2 {
        for (t, track) in base.tracks.iter_mut().take(TRACKS).enumerate() {
            track.params[Param::Smpl as usize] = t as u8;
        }
        // En esos archivos toda part valía así, la nombraran o no.
        for part in song.parts.iter_mut().take(PARTS) {
            *part = Some(Arc::new(base));
        }
    }
    for pf in &f.parts {
        let bank = index(pf.bank, MAX_BANKS, "banco")?;
        let slot = &mut song.parts[bank * PARTS + index(pf.part, PARTS, "part")?];
        let part = Arc::make_mut(slot.get_or_insert_with(|| Arc::new(base)));
        part.scene_a = index(pf.scene_a, SCENES, "scene A")? as u8;
        part.scene_b = index(pf.scene_b, SCENES, "scene B")? as u8;
        part.xfade_curve = pf.xfade_curve.min(XFADE_CURVES.len() as u8 - 1);
        for tf in &pf.tracks {
            let t = index(tf.track, ALL_TRACKS, "pista")?;
            let pt = &mut part.tracks[t];
            for (slot, name) in [&tf.fx1, &tf.fx2, &tf.fx3, &tf.fx4].into_iter().enumerate() {
                let Some(name) = name else { continue };
                // Plugin nuevo en el slot: sus parámetros arrancan en sus defaults.
                let plugin = match name.as_str() {
                    "none" => NO_FX,
                    id => cat.find(id).unwrap_or_else(|| {
                        warnings.push(format!("pista {}: falta el plugin {id}", tf.track));
                        NO_FX
                    }),
                };
                pt.fx[slot] = plugin;
                let values = cat.get(plugin).map_or([0; FX_PARAMS], |e| e.defaults);
                for (n, v) in values.into_iter().enumerate() {
                    pt.params[Param::fx(slot, n) as usize] = v;
                }
            }
            let keys = Keys { cat, fx: pt.fx };
            keys.apply(&tf.params, &mut pt.params, &mut warnings);
            old_decay(f.version, &tf.params, &mut pt.params);
            old_lengths(f.version, &tf.params, &mut pt.params);
            old_len(f.version, &tf.params, &mut pt.params);
            for (step, &offset) in pt.arp.iter_mut().zip(&tf.arp) {
                *step = offset.clamp(-ARP_OFFSET, ARP_OFFSET);
            }
            for &slot in &tf.fx_off {
                pt.fx_off |= 1 << index(slot, FX_SLOTS, "efecto apagado")?;
            }
            for &step in &tf.arp_off {
                pt.arp_off |= 1 << index(step, ARP_STEPS, "paso del arpegio")?;
            }
            for (step, &value) in pt.design.iter_mut().zip(&tf.lfo_design) {
                *step = value.max(-127);
            }
            for &step in &tf.lfo_ramp {
                pt.design_interp |= 1 << index(step, LFO_STEPS, "paso de la onda")?;
            }
            // Perillas enlazadas (los dos tiempos de un delay con SYNC): valen
            // lo que la primera, aunque el archivo sea de antes de tener la otra.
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
        }
        for sf in &pf.scenes {
            let (s, t) = (index(sf.scene, SCENES, "scene")?, index(sf.track, ALL_TRACKS, "pista")?);
            let keys = Keys { cat, fx: part.tracks[t].fx };
            keys.apply(&sf.locks, &mut part.scenes[s][t], &mut warnings);
            old_decay(f.version, &sf.locks, &mut part.scenes[s][t]);
            old_lengths(f.version, &sf.locks, &mut part.scenes[s][t]);
            old_len(f.version, &sf.locks, &mut part.scenes[s][t]);
        }
    }
    for pf in &f.patterns {
        let bank = index(pf.bank, MAX_BANKS, "banco")?;
        let id = bank * PATTERNS + index(pf.pattern, PATTERNS, "pattern")?;
        let part = index(pf.part, PARTS, "part")?;
        let fx_of: Vec<[u16; FX_SLOTS]> = song.part(bank * PARTS + part).tracks.iter().map(|t| t.fx).collect();
        let mut p = Box::<Pattern>::default();
        p.part = part as u8;
        p.length = pf.length.min(STEPS as u16);
        p.speed = speed_index(&pf.speed, &mut warnings);
        // Los archivos viejos tenían un solo largo para todo el pattern.
        p.per_track = pf.per_track.unwrap_or(f.version >= 3);
        p.change = named(&CHANGES, &pf.change, &mut warnings);
        // «Arranca desde» ya no se elige: lo que seguía por donde venía en la
        // negra es JUMP, y el resto arranca desde el paso 1.
        if named(&STARTS, &pf.start, &mut warnings) == START_KEEP && p.change == CHANGE_BEAT {
            p.change = CHANGE_JUMP;
        }
        p.retrig_quant = quant_from_file(pf.retrig_quant);
        for tf in &pf.tracks {
            let seq = &mut p.tracks[index(tf.track, ALL_TRACKS, "pista")?];
            seq.length = tf.length.clamp(1, STEPS as u16);
            seq.speed = speed_index(&tf.speed, &mut warnings);
        }
        for tf in &pf.trigs {
            let t = index(tf.track, ALL_TRACKS, "pista")?;
            let trig = &mut p.tracks[t].trigs[index(tf.step, STEPS, "paso")?];
            trig.on = tf.on;
            Keys { cat, fx: fx_of[t] }.apply(&tf.locks, &mut trig.locks, &mut warnings);
            old_decay(f.version, &tf.locks, &mut trig.locks);
            old_lengths(f.version, &tf.locks, &mut trig.locks);
            old_len(f.version, &tf.locks, &mut trig.locks);
        }
        song.names[id] = pf.name.clone();
        // Un color que esta versión no conoce queda sin color.
        song.colors[id] = pf.color.as_ref().and_then(|name| tele_ui::PAD_COLORS.iter().position(|c| c.0 == name)).unwrap_or(0) as u8;
        song.patterns[id] = Some(Arc::from(p));
        song.banks = song.banks.max(bank + 1);
    }
    for c in f.chain.iter().take(crate::CHAIN_MAX) {
        match parse_label(&c.pattern) {
            Some(id) => song.chain.push((id as u16, c.repeats.max(1))),
            None => warnings.push(format!("cadena: pattern desconocido {}", c.pattern)),
        }
    }
    song.chain_on = f.chain_on && !song.chain.is_empty();
    let mut mutes = [false; ALL_TRACKS];
    for &m in &f.mutes {
        mutes[index(m, ALL_TRACKS, "mute")?] = true;
    }
    warnings.dedup();
    let last_pattern = parse_label(&f.last_pattern).filter(|&id| id < MAX_PATTERNS).unwrap_or(0);
    // Una perilla que apunta a algo que no existe queda libre.
    let mut macros = PartMacros::new();
    let parts = song.banks.max(1) * PARTS;
    for m in &f.macros {
        let p = ALL_PARAMS.into_iter().find(|p| p.info().key == m.param);
        if let (Some(p), true, true) = (p, (1..=MACROS as u8).contains(&m.knob), (1..=ALL_TRACKS as u8).contains(&m.track)) {
            // Sin part (de cuando eran de toda la máquina): en todas.
            let which = if m.part == 0 { 0..parts } else { m.part as usize - 1..m.part as usize };
            for part in which.filter(|&part| part < parts) {
                macros.entry(part).or_insert([None; MACROS])[m.knob as usize - 1] = Some((m.track as usize - 1, p));
            }
        }
    }
    // Antes de la 7 el pool tenía 128 lugares y "sin sample" era el 127.
    if f.version < 7 {
        for bank in 0..MAX_BANKS {
            crate::bank::remap(&mut song, bank, &|v| if v == 127 { NO_SAMPLE } else { v });
        }
    }
    Ok(Loaded { song, mutes, midi_off: f.midi_off, macros, last_pattern, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> FxCatalog {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        FxCatalog::new(&reg)
    }

    #[test]
    fn round_trip_through_toml() {
        let cat = catalog();
        let reverb = cat.find("tele.reverb").unwrap();
        let mut song = Song::new(&cat.defaults());
        // Banco B, pattern 4, part 3.
        let id = PATTERNS + 3;
        let mut p = Box::<Pattern>::default();
        (p.part, p.length, p.speed, p.change, p.start) = (2, 192, 5, CHANGE_BAR, START_FIRST);
        p.retrig_quant = 5; // 4 pasos
        p.tracks[1].length = 300;
        p.tracks[1].speed = 2;
        p.tracks[1].trigs[299].on = true;
        p.tracks[1].trigs[5].on = true;
        p.tracks[1].trigs[5].locks[Param::Ptch as usize] = 70;
        p.tracks[1].trigs[5].locks[Param::Fx1P2 as usize] = 30; // LP del filtro
        p.tracks[1].trigs[9].locks[Param::Slic as usize] = 12; // lock sin trig
        song.patterns[id] = Some(Arc::from(p));
        song.names[id] = "DROP".into();
        song.colors[id] = 6;
        let mut part = Box::new(song.default_part);
        part.tracks[4].params[Param::Vol as usize] = 80;
        part.tracks[4].fx[1] = reverb;
        part.tracks[4].params[Param::Fx2P3 as usize] = 90; // MIX de la reverb
        part.tracks[4].fx[2] = reverb; // tercer efecto de la cadena
        part.tracks[4].fx_off = 0b100; // y apagado
        part.tracks[4].params[Param::fx(2, 2) as usize] = 55;
        part.scenes[7][4][Param::Fx1P2 as usize] = 20;
        part.scene_a = 7;
        // M2: un acorde, su programa y un arpegio con la secuencia dibujada.
        let midi = &mut part.tracks[TRACKS + 1];
        let set = [(Param::Not2, 71), (Param::Tran, 60), (Param::Prog, 13), (Param::Arp, 1), (Param::ArpMode, ARP_CYCLE), (Param::Key, 3), (Param::Scal, 7)];
        for (p, v) in set {
            midi.params[p as usize] = v;
        }
        midi.arp[..4].copy_from_slice(&[0, 12, -5, 7]);
        midi.arp_off = 0b1000_0100;
        midi.design[..3].copy_from_slice(&[127, -127, 40]);
        midi.design_interp = 0b101;
        midi.params[Param::Lfo2Dest as usize] = lfo_dest(TRACKS + 1, Param::Cc1V);
        midi.params[Param::Lfo2Dep as usize] = 50;
        song.parts[PARTS + 2] = Some(Arc::from(part));
        song.chain = vec![(id as u16, 4), (0, 1)];
        song.chain_on = true;
        song.banks = 18;
        song.bank_names[1] = "DNB".into();
        let mut mutes = [false; ALL_TRACKS];
        mutes[6] = true;
        mutes[12] = true;
        let pool = vec!["builtin:kick".to_string(), "samples/a.wav".to_string()];

        let mut of_part: Macros = [None; MACROS];
        (of_part[0], of_part[7]) = (Some((2, Param::Ptch)), Some((9, Param::fx(1, 4))));
        // Cada part tiene las suyas.
        let macros = PartMacros::from([(1, of_part)]);
        let text = toml::to_string(&to_file(&song, &pool, &mutes, true, id, &macros, &cat)).unwrap();
        assert!(text.contains("fx2 = \"tele.reverb\"") && text.contains("fx2_mix = 90"), "{text}");
        assert!(text.contains("fx3 = \"tele.reverb\"") && text.contains("fx3_mix = 55"), "{text}");
        assert!(text.contains("fx_off = [3]"), "{text}");
        assert!(text.contains("fx1_lp = 30") && text.contains("fx1_lp = 20"), "{text}");
        assert!(text.contains("pattern = \"B04\"") && text.contains("speed = \"3/2\""), "{text}");
        assert!(text.contains("retrig_quant = 4"), "{text}");
        assert!(text.contains("arp = [0, 12, -5, 7]") && text.contains("arp_off = [3, 8]"), "{text}");
        assert!(text.contains("lfo_design = [127, -127, 40]") && text.contains("lfo_ramp = [1, 3]") && text.contains("lfo2_dest = 8") && text.contains("lfo2_dep = 50"), "{text}");
        assert!(text.contains("arp_mode = 3") && text.contains("not2 = 71") && text.contains("prog = 13"), "{text}");
        let parsed: TeletrackFile = toml::from_str(&text).unwrap();
        let loaded = from_file(&parsed, &cat).unwrap();
        assert!(loaded.song == song, "{text}");
        assert_eq!(loaded.mutes, mutes);
        assert!(text.contains("midi_off = true") && loaded.midi_off, "la salida MIDI cerrada se guarda");
        assert!(text.contains("param = \"ptch\"") && loaded.macros == macros, "las perillas de la miniatura se guardan: {:?}", loaded.macros);
        assert!(text.contains("last_pattern = \"B04\"") && loaded.last_pattern == id, "el pattern en el que estaba se guarda");
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        assert_eq!(parsed.pool, pool);
    }

    #[test]
    fn missing_plugin_is_a_warning_not_an_error() {
        let cat = catalog();
        let text = r#"
            [[parts]]
            part = 1
            scene_a = 1
            scene_b = 2
            [[parts.tracks]]
            track = 1
            fx2 = "someone.chorus"
            params = { fx2_depth = 40 }
        "#;
        let loaded = from_file(&toml::from_str(text).unwrap(), &cat).unwrap();
        assert_eq!(loaded.song.part(0).tracks[0].fx[1], NO_FX);
        assert!(loaded.warnings.iter().any(|w| w.contains("someone.chorus")), "{:?}", loaded.warnings);
    }

    #[test]
    fn rejects_out_of_range_indices() {
        let cat = catalog();
        let f = TeletrackFile {
            patterns: vec![PatternFile { bank: 1, pattern: 17, part: 1, length: 16, ..Default::default() }],
            ..Default::default()
        };
        assert!(from_file(&f, &cat).is_err());
    }

    #[test]
    fn old_files_keep_their_meaning() {
        let cat = FxCatalog::new(&teleplug::Registry::default());
        // Antes de la versión 2 cada pista usaba el slot de su número.
        let old = from_file(&TeletrackFile::default(), &cat).unwrap();
        assert_eq!(old.song.part(0).tracks[2].params[Param::Smpl as usize], 2);
        let new = from_file(&TeletrackFile { version: 3, ..Default::default() }, &cat).unwrap();
        assert_eq!(new.song.part(0).tracks[2].params[Param::Smpl as usize], NO_SAMPLE);
        // Antes de la 3 el largo era del pattern entero.
        let text = "version = 2\n[[patterns]]\npattern = 2\npart = 1\nlength = 12\n[[patterns.trigs]]\ntrack = 1\nstep = 3\n";
        let v2 = from_file(&toml::from_str(text).unwrap(), &cat).unwrap();
        let p = v2.song.pat(1);
        assert!(!p.per_track && p.track_len(5) == 12 && p.tracks[0].trigs[2].on);
    }

    #[test]
    fn projects_from_before_dec_keep_their_fade_after_hold() {
        let cat = catalog();
        // Antes de la 4, REL era también la caída después de HOLD.
        let text = "version = 3\n[[parts]]\npart = 1\nscene_a = 1\nscene_b = 2\n[[parts.tracks]]\ntrack = 1\n[parts.tracks.params]\nrel = 90\n";
        let old = from_file(&toml::from_str(text).unwrap(), &cat).unwrap();
        let params = old.song.part(0).tracks[0].params;
        assert_eq!((params[Param::Rel as usize], params[Param::Dec as usize]), (127, 90));
        // En un proyecto de ahora son independientes.
        let new = from_file(&toml::from_str(&text.replace("version = 3", "version = 4")).unwrap(), &cat).unwrap();
        let params = new.song.part(0).tracks[0].params;
        assert_eq!((params[Param::Rel as usize], params[Param::Dec as usize]), (90, 24));
    }

    #[test]
    fn the_len_of_an_older_project_becomes_slices() {
        // Antes LEN era la fracción del slice (127 = entero); ahora 64 es un slice.
        let cat = catalog();
        let text = "version = 5\n[[parts]]\npart = 1\nscene_a = 1\nscene_b = 2\n[[parts.tracks]]\ntrack = 1\n[parts.tracks.params]\nlen = 127\nloop = 1\n[[parts.tracks]]\ntrack = 2\n[parts.tracks.params]\nlen = 64\n\n[[parts.scenes]]\nscene = 2\ntrack = 1\nlocks = { len = 32 }\n[[patterns]]\npattern = 1\npart = 1\nlength = 16\n[[patterns.trigs]]\ntrack = 1\nstep = 3\nlocks = { len = 0 }\n";
        let old = from_file(&toml::from_str(text).unwrap(), &cat).unwrap();
        let part = old.song.parts[0].as_deref().unwrap();
        assert_eq!((part.tracks[0].params[Param::Len as usize], part.tracks[1].params[Param::Len as usize]), (64, 32));
        assert_eq!(part.tracks[0].params[Param::Loop as usize], LOOP_ON, "LOOP 1 sigue siendo todo el tramo");
        assert_eq!(part.tracks[2].params[Param::Len as usize], LEN_ONE, "sin escribir, un slice");
        assert_eq!(part.scenes[1][0][Param::Len as usize], 16);
        assert_eq!(old.song.patterns[0].as_deref().unwrap().tracks[0].trigs[2].locks[Param::Len as usize], 0);
        // Guardado de nuevo ya va en la versión de ahora y se lee tal cual.
        let again = toml::to_string(&to_file(&old.song, &[], &old.mutes, false, 0, &PartMacros::new(), &cat)).unwrap();
        assert!(again.contains("version = 7") && again.contains("len = 32"), "{again}");
        let new = from_file(&toml::from_str(&again).unwrap(), &cat).unwrap();
        assert!(new.song == old.song);
    }

    #[test]
    fn a_file_from_before_the_bigger_pool_keeps_its_tracks_without_sample() {
        let cat = FxCatalog::new(&teleplug::Registry::default());
        // En la 6, "sin sample" era el 127: puesto a mano en una pista y en un lock.
        let text = "version = 6\n[[parts]]\npart = 1\nscene_a = 1\nscene_b = 2\n[[parts.tracks]]\ntrack = 1\n[parts.tracks.params]\nsmpl = 127\n[[parts.tracks]]\ntrack = 2\n[parts.tracks.params]\nsmpl = 3\n[[patterns]]\npattern = 1\npart = 1\nlength = 16\n[[patterns.trigs]]\ntrack = 1\nstep = 3\nlocks = { smpl = 127 }\n";
        let old = from_file(&toml::from_str(text).unwrap(), &cat).unwrap();
        let smpl = Param::Smpl as usize;
        assert_eq!(old.song.part(0).tracks[0].params[smpl], NO_SAMPLE);
        assert_eq!(old.song.part(0).tracks[1].params[smpl], 3);
        assert_eq!(old.song.pat(0).tracks[0].trigs[2].locks[smpl], NO_SAMPLE);
        // En la 7, el 127 es un lugar más del pool.
        let new = from_file(&toml::from_str(&text.replace("version = 6", "version = 7")).unwrap(), &cat).unwrap();
        assert_eq!(new.song.part(0).tracks[0].params[smpl], 127);
    }

    #[test]
    fn a_pattern_that_kept_its_position_on_the_beat_opens_as_jump() {
        let cat = FxCatalog::new(&teleplug::Registry::default());
        // «Arranca desde» ya no se elige: negra + posición es JUMP; con las
        // otras reglas, el que sigue arranca desde el paso 1.
        let text = "version = 7\n[[patterns]]\npattern = 1\npart = 1\nlength = 16\nchange = \"beat\"\nstart = \"keep\"\n[[patterns]]\npattern = 2\npart = 1\nlength = 16\nchange = \"bar\"\nstart = \"keep\"\n";
        let f = from_file(&toml::from_str(text).unwrap(), &cat).unwrap();
        assert_eq!((f.song.pat(0).change, f.song.pat(0).start), (CHANGE_JUMP, START_FIRST));
        assert_eq!((f.song.pat(1).change, f.song.pat(1).start), (CHANGE_BAR, START_FIRST));
        assert_eq!(f.warnings, Vec::<String>::new());
    }

    #[test]
    fn scenes_imported_from_an_octatrack_load_with_inline_locks() {
        // Como las escribe tools/ot2tele: una tabla en línea por scene y pista.
        let cat = catalog();
        let text = "version = 5\n[[parts]]\npart = 1\nscene_a = 15\nscene_b = 9\n\n[[parts.scenes]]\nscene = 9\ntrack = 5\nlocks = { fx1_lp = 30, vol = 43 }\n";
        let f = from_file(&toml::from_str(text).unwrap(), &cat).unwrap();
        let part = f.song.part(0);
        assert_eq!((part.scene_a, part.scene_b), (14, 8));
        assert_eq!(part.scenes[8][4][Param::Vol as usize], 43);
        assert_eq!(part.scenes[8][4][Param::Fx1P2 as usize], 30);
        assert_eq!(part.scenes[0][4][Param::Vol as usize], NO_LOCK);
    }

    #[test]
    fn pattern_labels_round_trip() {
        for id in [0, 15, 16, 255, 26 * PATTERNS, MAX_PATTERNS - 1] {
            assert_eq!(parse_label(&pattern_label(id)), Some(id), "{}", pattern_label(id));
        }
        assert_eq!(pattern_label(17), "B02");
        assert_eq!(parse_label("A17"), None);
    }
}
