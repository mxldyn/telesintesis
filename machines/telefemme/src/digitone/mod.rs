//! Proyectos y sonidos de un Digitone o un Digitone II, leídos de los
//! archivos de Elektron Transfer (`.dnprj`, `.dn2prj`, `.dnsnd`, `.dn2snd`,
//! `.dn2pst`) o de un volcado SysEx (`.syx`).
//!
//! Elektron no publica el formato: los datos salen de lo que documentaron
//! otros proyectos libres (ver el manual) y de comparar archivos reales. El
//! Digitone II cambió los números de los parámetros pero no lo que valen, así
//! que un sonido del primero se lee como uno del segundo y se convierte una
//! sola vez.

mod pack;
mod pattern;
mod sound;

use crate::model::*;
use crate::presets::Preset;
use pack::Packed;
use std::collections::BTreeMap;
use std::sync::Arc;
use tele_ui::i18n::t;

/// Las extensiones que se ofrecen.
pub(crate) const EXTENSIONS: [&str; 6] = ["dnprj", "dn2prj", "dnsnd", "dn2snd", "dn2pst", "syx"];

/// De qué aparato es lo que se lee.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gen {
    One,
    Two,
}

/// Lo que no pasa, o pasa cambiado.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Miss {
    /// Un pedazo del archivo no se entiende o está roto.
    Broken,
    Machine(&'static str),
    Filter(&'static str),
    Midi,
    Arp,
    Chord,
    Reset,
    Change,
    Condition,
    TwoConditions,
    Lock,
    SoundLock,
}

impl Miss {
    fn text(&self) -> String {
        let name = match self {
            Miss::Machine(n) | Miss::Filter(n) => n,
            _ => "",
        };
        t(match self {
            Miss::Broken => "tf.dn.miss.broken",
            Miss::Machine(_) => "tf.dn.miss.machine",
            Miss::Filter(_) => "tf.dn.miss.filter",
            Miss::Midi => "tf.dn.miss.midi",
            Miss::Arp => "tf.dn.miss.arp",
            Miss::Chord => "tf.dn.miss.chord",
            Miss::Reset => "tf.dn.miss.reset",
            Miss::Change => "tf.dn.miss.change",
            Miss::Condition => "tf.dn.miss.condition",
            Miss::TwoConditions => "tf.dn.miss.two_conditions",
            Miss::Lock => "tf.dn.miss.lock",
            Miss::SoundLock => "tf.dn.miss.sound_lock",
        })
        .replace("{name}", name)
    }
}

/// Cuántas veces quedó afuera cada cosa, y dónde la primera.
#[derive(Default, Clone, PartialEq, Debug)]
pub(crate) struct Misses(BTreeMap<Miss, (usize, String)>);

impl Misses {
    fn add(&mut self, what: Miss, at: impl FnOnce() -> String) {
        self.0.entry(what).or_insert_with(|| (0, at())).0 += 1;
    }

    #[cfg(test)]
    fn count(&self, what: &Miss) -> usize {
        self.0.get(what).map_or(0, |m| m.0)
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        self.0.iter().map(|(what, (n, at))| if at.is_empty() { format!("{n} × {}", what.text()) } else { format!("{n} × {} ({at})", what.text()) }).collect()
    }
}

/// Lo que trae un archivo, ya convertido.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Import {
    pub model: Gen,
    /// Los patterns con algo, cada uno en su lugar.
    pub patterns: Vec<(usize, Arc<Pattern>)>,
    /// Es un proyecto entero: los patterns que no trae estaban vacíos.
    pub whole: bool,
    pub sounds: Vec<Preset>,
    /// El tempo del primer pattern.
    pub tempo: Option<f32>,
    pub misses: Misses,
}

/// Las piezas de un proyecto, todavía en bytes.
#[derive(Default)]
struct Pieces {
    /// Número de pattern, pattern y kit (uno suelto puede venir sin el otro).
    patterns: Vec<(usize, Vec<u8>)>,
    kits: Vec<(usize, Vec<u8>)>,
    sounds: Vec<Vec<u8>>,
}

/// Dónde está cada cosa en la imagen de un proyecto.
struct Layout {
    pattern: usize,
    kit: usize,
    sound: usize,
    /// Desde dónde, contado del final de los kits, están los sonidos sueltos.
    pool: usize,
}

const PROJECT_HEADER: usize = 0x200;

impl Gen {
    fn layout(self) -> Layout {
        match self {
            Gen::One => Layout { pattern: 18_432, kit: 2_560, sound: 302, pool: 4 },
            Gen::Two => Layout { pattern: 89_088, kit: 10_752, sound: 359, pool: 10_756 },
        }
    }

    pub(crate) fn name(self) -> &'static str {
        if self == Gen::One { "digitone" } else { "digitone ii" }
    }
}

/// Lee un archivo entero. El error es la clave de su texto.
pub(crate) fn read(bytes: &[u8]) -> Result<Import, &'static str> {
    let (packed, bad) = pack::open(bytes);
    let mut misses = Misses::default();
    for _ in 0..bad {
        misses.add(Miss::Broken, String::new);
    }
    let (mut gene, mut whole, mut all) = (None, false, Pieces::default());
    for p in packed {
        match p {
            Packed::File(body) => match image(&body) {
                Some(g) => {
                    (gene, whole) = (Some(g), true);
                    split(g, &body, &mut all);
                }
                None => all.sounds.push(body),
            },
            Packed::Message { product, kind, number, data } => {
                let g = if product == 0x0D { Gen::One } else { Gen::Two };
                // No se mezclan dos aparatos: manda el primero.
                if *gene.get_or_insert(g) != g {
                    continue;
                }
                let size = g.layout().pattern;
                match kind {
                    0x50 if data.len() > size => {
                        all.patterns.push((number as usize, data[..size].to_vec()));
                        all.kits.push((number as usize, data[size..].to_vec()));
                    }
                    0x51 => all.patterns.push((number as usize, data)),
                    0x52 => all.kits.push((number as usize, data)),
                    0x53 => all.sounds.push(data),
                    _ => misses.add(Miss::Broken, String::new),
                }
            }
        }
    }
    // En un volcado largo el número se repite: ahí vale el orden.
    for list in [&mut all.patterns, &mut all.kits] {
        let mut seen = [false; 256];
        if list.iter().any(|p| std::mem::replace(&mut seen[p.0 & 255], true)) {
            list.iter_mut().enumerate().for_each(|(i, p)| p.0 = i);
        }
        list.retain(|p| p.0 < PATTERNS);
    }
    let pool: Vec<Option<sound::Sound>> = all.sounds.iter().map(|s| sound::parse(s)).collect();
    let gene = gene.or_else(|| pool.iter().flatten().next().map(|s| s.gene));
    let Some(model) = gene else { return Err(if bad > 0 { "tf.dn.damaged" } else { "tf.dn.not_one" }) };

    let mut out = Import { model, patterns: Vec::new(), whole, sounds: Vec::new(), tempo: None, misses };
    for s in pool.iter().flatten().filter(|s| !s.name.is_empty()) {
        keep(&mut out, s, String::new);
    }
    let kits: BTreeMap<usize, Vec<u8>> = all.kits.into_iter().collect();
    let initial = initial_kit(model, &all.patterns, &kits);
    for (id, data) in &all.patterns {
        let kit = kits.get(id);
        let Some(read) = pattern::read(model, data, kit.map(Vec::as_slice), &pool, *id, &mut out.misses) else {
            out.misses.add(Miss::Broken, || pattern_name(*id));
            continue;
        };
        if read.silent && kit.is_none_or(|k| Some(kit_sounds(model, k)) == initial) {
            continue;
        }
        out.tempo = out.tempo.or(read.tempo);
        for s in &read.sounds {
            keep(&mut out, s, || pattern_name(*id));
        }
        out.patterns.push((*id, Arc::new(read.pattern)));
    }
    if out.patterns.is_empty() && out.sounds.is_empty() && !whole {
        return Err("tf.dn.nothing");
    }
    Ok(out)
}

/// Suma un sonido a la lista, si es FM y no está ya.
fn keep(out: &mut Import, s: &sound::Sound, at: impl FnOnce() -> String) {
    // Los de otras máquinas se cuentan donde se usan: en los patterns.
    if let Some(machine) = s.raw.other_machine() {
        if at().is_empty() {
            out.misses.add(Miss::Machine(machine), || s.name.clone());
        }
        return;
    }
    let p = Preset { name: s.name.clone(), values: s.raw.values() };
    if !p.name.is_empty() && !out.sounds.contains(&p) {
        out.sounds.push(p);
    }
}

fn kit_sounds(g: Gen, kit: &[u8]) -> Option<&[u8]> {
    let (from, n) = if g == Gen::One { (0x1C, 4) } else { (60, 16) };
    kit.get(from..from + n * g.layout().sound)
}

/// El kit con el que nace un proyecto: el que se repite en los patterns sin
/// trigs. Esos no se traen; uno vacío con su propio kit, sí.
fn initial_kit<'a>(g: Gen, patterns: &[(usize, Vec<u8>)], kits: &'a BTreeMap<usize, Vec<u8>>) -> Option<Option<&'a [u8]>> {
    let mut seen: BTreeMap<&[u8], usize> = BTreeMap::new();
    for (id, _) in patterns.iter().filter(|p| pattern::is_silent(g, &p.1)) {
        if let Some(s) = kits.get(id).and_then(|k| kit_sounds(g, k)) {
            *seen.entry(s).or_default() += 1;
        }
    }
    seen.into_iter().max_by_key(|s| s.1).filter(|s| s.1 > 1).map(|s| Some(s.0))
}

/// De qué aparato es la imagen de un proyecto: por dónde caen sus sonidos,
/// que no cambia con la versión del sistema.
fn image(d: &[u8]) -> Option<Gen> {
    [Gen::Two, Gen::One].into_iter().find(|g| {
        let l = g.layout();
        let first = PROJECT_HEADER + PATTERNS * l.pattern + if *g == Gen::One { 0x1C } else { 60 };
        d.len() >= PROJECT_HEADER + PATTERNS * (l.pattern + l.kit + l.sound) && d[first..].starts_with(&sound::MAGIC)
    })
}

fn split(g: Gen, d: &[u8], all: &mut Pieces) {
    let l = g.layout();
    let kits = PROJECT_HEADER + PATTERNS * l.pattern;
    let pool = kits + PATTERNS * l.kit + l.pool;
    let list = |from: usize, size: usize| d.get(from..).unwrap_or(&[]).chunks_exact(size).take(PATTERNS).map(<[u8]>::to_vec);
    all.patterns.extend(list(PROJECT_HEADER, l.pattern).enumerate());
    all.kits.extend(list(kits, l.kit).enumerate());
    all.sounds.extend(list(pool, l.sound));
}

fn be16(d: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([d[at], d[at + 1]])
}

/// Un nombre: latin-1 hasta el primer cero.
fn name(d: &[u8]) -> String {
    let s: String = d.iter().take_while(|&&b| b != 0).map(|&b| b as char).filter(|c| !c.is_control()).collect();
    Name::new(s.trim()).as_str().to_string()
}

#[cfg(test)]
pub(crate) mod tests;
