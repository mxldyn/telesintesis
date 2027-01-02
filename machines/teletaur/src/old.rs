//! Los proyectos del primer teletaur: un solo sonido para dieciséis patterns
//! de dieciséis pasos. Se abren sonando igual: el sonido va entero a cada uno.

use crate::model as new;
use crate::model::{Param, Pattern, Trig, TrigKind, Values};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Arc;

const STEPS: usize = 16;
const PATTERNS: usize = 16;

type ParamMap = BTreeMap<String, u8>;

#[derive(Deserialize, Default)]
struct OldFile {
    #[serde(default)]
    patch: ParamMap,
    #[serde(default)]
    patterns: Vec<PatternFile>,
}

#[derive(Deserialize)]
struct PatternFile {
    pattern: u8,
    length: u8,
    #[serde(default)]
    steps: Vec<StepFile>,
}

#[derive(Deserialize)]
struct StepFile {
    step: u8,
    #[serde(default)]
    accent: bool,
    #[serde(default)]
    slide: bool,
    #[serde(default)]
    locks: ParamMap,
}

/// Lo que traía de fábrica y su máximo. El archivo guarda sólo lo que cambió.
const DEFAULTS: [(&str, u8, u8); 29] = [
    ("wav1", 0, 127), ("wav2", 0, 127), ("tun2", 24, 48), ("fin2", 70, 127), ("mix", 50, 127), ("sub", 40, 127), ("glid", 0, 127),
    ("freq", 45, 127), ("reso", 40, 127), ("fenv", 90, 127), ("ktrk", 40, 127), ("fdrv", 30, 127),
    ("fatk", 0, 127), ("fdec", 55, 127), ("fsus", 0, 127), ("frel", 40, 127), ("atk", 0, 127), ("dec", 70, 127), ("sus", 100, 127), ("rel", 25, 127),
    ("rate", 50, 127), ("wave", 0, 3), ("lpit", 0, 127), ("lflt", 0, 127),
    ("note", 36, 127), ("vel", 100, 127), ("len", 6, 127), ("vol", 100, 127), ("drv", 20, 127),
];

/// Cómo estaba hecho aquel, en lo que hoy se elige.
const FIXED: [(Param, u8); 12] = [
    (Param::Subw, 1), (Param::Subo, 0), (Param::Nsyn, 0), (Param::Hsyn, 0), (Param::Gtyp, 2), (Param::Gleg, 0), (Param::Fvel, 50), (Param::Vvel, 65),
    (Param::Trig, 0), (Param::Lsyn, 0), (Param::Lkey, 0), (Param::Prio, 2),
];

pub(crate) fn is_old(table: &toml::Table) -> bool {
    !table.contains_key("format")
}

/// Escribe en `to` lo que dice una clave de antes. `true` = era del sonido.
fn put(to: &mut Values, key: &str, v: u8) -> bool {
    match key {
        // Un solo control iba de un oscilador al otro.
        "mix" => (to[Param::Vco1 as usize], to[Param::Vco2 as usize]) = (127 - v, v),
        // Aquella sierra subía: hoy es la rampa.
        "wave" => to[Param::Wave as usize] = [0, 1, 3, new::LFO_SAMPLE][v as usize & 3],
        _ => match Param::from_key(key) {
            Some(p) => to[p as usize] = p.clamp(v as i32),
            None => return false,
        },
    }
    true
}

fn index(v: u8, max: usize, what: &str) -> Result<usize, String> {
    match v as usize {
        i @ 1.. if i <= max => Ok(i - 1),
        _ => Err(format!("{what} fuera de rango: {v} (1..{max})")),
    }
}

/// El largo iba en octavos de paso.
fn length(v: u8) -> u8 {
    new::len_from_steps(v.max(1) as f32 / 8.0)
}

/// Los 128 patterns, y lo que no se entendió.
pub(crate) fn load(table: &toml::Table) -> Result<(Vec<Arc<Pattern>>, Vec<String>), String> {
    let f: OldFile = table.clone().try_into().map_err(|e: toml::de::Error| format!("teletaur: {e}"))?;
    let mut warnings = Vec::new();
    let known = |key: &str| DEFAULTS.iter().find(|d| d.0 == key).copied();
    let mut read = |map: &ParamMap| {
        let mut out = Vec::new();
        for (key, &v) in map {
            match known(key) {
                Some((key, _, max)) => out.push((key, v.min(max))),
                None => warnings.push(format!("parámetro desconocido: {key}")),
            }
        }
        out
    };
    let patch = read(&f.patch);
    let mut values = new::default_patch();
    for (p, v) in FIXED {
        values[p as usize] = v;
    }
    // Nota, fuerza y largo eran del sonido: hoy los tiene cada paso.
    let mut base = Trig::default();
    let step = |t: &mut Trig, key: &str, v: u8| match key {
        "note" => t.note = v,
        "vel" => t.vel = v,
        "len" => t.len = length(v),
        _ => {}
    };
    for (key, v) in DEFAULTS.iter().map(|d| (d.0, d.1)).chain(patch) {
        if !put(&mut values, key, v) {
            step(&mut base, key, v);
        }
    }
    let blank = Pattern { values, ..Pattern::default() };
    let mut old: Vec<Pattern> = vec![blank; PATTERNS];
    for pf in &f.patterns {
        let p = &mut old[index(pf.pattern, PATTERNS, "pattern")?];
        p.length = pf.length.clamp(1, STEPS as u8);
        for sf in &pf.steps {
            let t = &mut p.trigs[index(sf.step, STEPS, "paso")?];
            *t = Trig { kind: TrigKind::Note, accent: sf.accent, slide: sf.slide, ..base };
            for (key, v) in read(&sf.locks) {
                if !put(&mut t.locks, key, v) {
                    step(t, key, v);
                }
            }
        }
        retie(p);
    }
    let mut patterns = crate::presets::blank_patterns();
    for (to, p) in patterns.iter_mut().zip(old) {
        *to = Arc::new(p);
    }
    Ok((patterns, warnings))
}

/// El slide de antes sólo llegaba al paso siguiente: si estaba vacío, la nota
/// duraba un paso entero. Y una nota ligada no tomaba su acento.
fn retie(p: &mut Pattern) {
    let len = p.len();
    let was = p.trigs;
    for s in 0..len {
        let (next, before) = ((s + 1) % len, (s + len - 1) % len);
        if was[s].slide && !was[next].is_note() {
            (p.trigs[s].slide, p.trigs[s].len) = (false, new::len_from_steps(1.0));
        }
        if was[before].slide && was[before].is_note() {
            p.trigs[s].accent = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<Arc<Pattern>> {
        let (p, w) = load(&text.parse().unwrap()).unwrap();
        assert!(w.is_empty(), "{w:?}");
        p
    }

    #[test]
    fn every_pattern_it_had_gets_the_sound_and_the_rest_are_new() {
        let p = read("[patch]\nmix = 27\nwave = 2\nnote = 40\nlen = 16\n[[patterns]]\npattern = 1\nlength = 16\nsteps = [{step=4}]");
        for p in &p[..PATTERNS] {
            let v = |q: Param| p.values[q as usize];
            assert_eq!((v(Param::Vco1), v(Param::Vco2), v(Param::Wave), v(Param::Nsyn)), (100, 27, 3, 0));
        }
        assert_eq!((p[0].trigs[3].note, p[0].trigs[3].len, p[1].is_empty()), (40, 16, true));
        assert_eq!(*p[PATTERNS], crate::presets::default_pattern());
    }

    #[test]
    fn a_slide_that_went_nowhere_ends_with_its_step() {
        let p = read("[[patterns]]\npattern = 2\nlength = 8\nsteps = [{step=1,slide=true},{step=2,accent=true,slide=true,locks={mix=127,vel=9}},{step=8,slide=true}]");
        let t = &p[1].trigs;
        assert!(t[0].slide && !t[1].slide && t[7].slide, "el último liga con el primero");
        assert_eq!((t[1].len, t[1].accent, t[1].vel), (8, false, 9));
        assert_eq!((t[1].locks[Param::Vco1 as usize], t[1].locks[Param::Vco2 as usize]), (0, 127));
        assert_eq!(p[1].length, 8);
    }

    #[test]
    fn a_bad_number_is_an_error_and_an_unknown_parameter_a_warning() {
        assert!(load(&"[[patterns]]\npattern = 17\nlength = 1".parse().unwrap()).is_err());
        assert_eq!(load(&"[patch]\nzzz = 1".parse().unwrap()).unwrap().1.len(), 1);
    }
}
