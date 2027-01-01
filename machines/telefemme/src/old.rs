//! Los proyectos del telefemme anterior: cuatro operadores en fila con sus
//! propios algoritmos, dieciséis pasos y un solo juego de sonidos para todos
//! los patterns. Las notas y los pasos pasan tal cual; el sonido, a lo que
//! más se le parece de este motor.

use crate::file::{Loaded, index};
use crate::model::*;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Arc;

type Map = BTreeMap<String, u8>;

#[derive(Deserialize, Default)]
struct OldFile {
    #[serde(default)]
    mutes: Vec<u8>,
    #[serde(default)]
    patches: Vec<OldPatch>,
    #[serde(default)]
    patterns: Vec<OldPattern>,
}

#[derive(Deserialize)]
struct OldPatch {
    track: u8,
    params: Map,
}

#[derive(Deserialize)]
struct OldPattern {
    pattern: u8,
    length: u8,
    #[serde(default)]
    trigs: Vec<OldTrig>,
}

#[derive(Deserialize)]
struct OldTrig {
    track: u8,
    step: u8,
    #[serde(default)]
    locks: Map,
}

/// Los valores que no se guardaban: los de fábrica.
const DEFAULTS: [(&str, u8); 41] = [
    ("algo", 0), ("rat1", 3), ("rat2", 3), ("rat3", 5), ("rat4", 3), ("dtun", 0), ("fdbk", 0), ("lev1", 100), ("lev2", 60), ("lev3", 30), ("lev4", 20), ("matk", 0),
    ("mdec", 50), ("mend", 40), ("ftyp", 0), ("freq", 100), ("reso", 10), ("fenv", 64), ("fatk", 0), ("fdec", 50), ("atk", 0), ("dec", 60), ("sus", 80), ("rel", 30),
    ("vol", 100), ("pan", 64), ("l1sp", 48), ("l1dp", 0), ("l1ds", 0), ("l1wv", 0), ("l2sp", 30), ("l2dp", 0), ("l2ds", 0), ("l2wv", 0), ("note", 48), ("vel", 100),
    ("len", 6), ("cond", 0), ("drv", 0), ("bits", 0), ("srr", 0),
];

/// Las cuatro primeras pistas traían su sonido.
const KIT: [(&str, &[(&str, u8)]); 4] = [
    ("bass", &[("rat2", 3), ("rat3", 3), ("lev2", 70), ("lev3", 40), ("mdec", 30), ("mend", 10), ("freq", 80), ("dec", 40), ("sus", 50), ("rel", 15), ("note", 36), ("len", 4)]),
    ("keys", &[("algo", 4), ("rat4", 19), ("lev2", 55), ("lev3", 70), ("lev4", 25), ("mdec", 45), ("mend", 20), ("dec", 70), ("sus", 40), ("rel", 45), ("note", 60), ("len", 10), ("pan", 54)]),
    ("bell", &[("rat2", 8), ("lev2", 70), ("lev3", 0), ("lev4", 0), ("mdec", 90), ("mend", 0), ("dec", 100), ("sus", 0), ("rel", 90), ("note", 72), ("len", 2), ("pan", 76)]),
    (
        "pad",
        &[("algo", 7), ("rat4", 1), ("lev1", 90), ("lev2", 70), ("lev3", 40), ("lev4", 50), ("dtun", 40), ("atk", 80), ("sus", 110), ("rel", 90), ("freq", 70), ("l1dp", 40), ("l1ds", 3),
          ("l1sp", 20), ("note", 60), ("len", 64), ("vol", 80)],
    ),
];

const RATIOS: [f32; 22] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0];

/// A qué algoritmo de ahora va cada uno de los de antes, y a cuál de los
/// operadores 2, 3 y 4 corresponden A, B1 y B2; y cuánto de la salida Y.
const ALGOS: [(u8, [usize; 3], u8); 8] = [
    (3, [2, 3, 4], 0),
    (4, [2, 3, 4], 0),
    (0, [2, 3, 4], 0),
    (0, [2, 3, 4], 0),
    (1, [2, 3, 4], 64),
    (2, [4, 3, 2], 48),
    (6, [2, 3, 4], 64),
    (7, [4, 3, 2], 48),
];

const CONDITIONS: [(u8, u32, u32); 15] =
    [(100, 0, 0), (12, 0, 0), (25, 0, 0), (50, 0, 0), (75, 0, 0), (88, 0, 0), (100, 1, 2), (100, 2, 2), (100, 1, 3), (100, 2, 3), (100, 3, 3), (100, 1, 4), (100, 2, 4), (100, 3, 4), (100, 4, 4)];

/// El valor de un tiempo de ahora que dura `secs`.
fn time(secs: f32, max: f32) -> u8 {
    ((secs * 1000.0).max(1.0).ln() / (max * 1000.0).ln() * 127.0).round().clamp(0.0, 127.0) as u8
}

fn round(x: f32) -> u8 {
    x.round().clamp(0.0, 127.0) as u8
}

/// Un sonido de antes, entero, en los valores de ahora.
fn convert(old: &Map) -> Values {
    let raw = |k: &str| old.get(k).copied().unwrap_or(0);
    let n = |k: &str| raw(k).min(127) as f32 / 127.0;
    let secs = |k: &str, max: f32| 0.001 * (max * 1000.0).powf(n(k));
    let mut v = default_patch();
    let mut set = |p: Param, x: u8| v[p as usize] = x.min(p.max());

    let (algo, ops, mix) = ALGOS[raw("algo") as usize % 8];
    let ratio = |op: usize| RATIOS[raw(&format!("rat{op}")) as usize % RATIOS.len()];
    let level = |op: usize| raw(&format!("lev{op}")) as f32;
    set(Param::Algo, algo);
    set(Param::Mix, mix);
    set(Param::RatC, nearest(&RATIO_C, ratio(1)));
    set(Param::RatA, nearest(&RATIO_A, ratio(ops[0])));
    set(Param::RatB1, nearest(&RATIO_B, ratio(ops[1])));
    set(Param::RatB2, nearest(&RATIO_B, ratio(ops[2])));
    // Lo que la lista no tiene (1,5 en C o en B) va en el desplazamiento.
    for (p, list, op) in [(Param::OfsC, &RATIO_C[..], 1), (Param::OfsB1, &RATIO_B[..], ops[1]), (Param::OfsB2, &RATIO_B[..], ops[2])] {
        let rest = ratio(op) - list[nearest(list, ratio(op)) as usize];
        set(p, round(64.0 + rest * 64.0));
    }
    set(Param::Dtun, round((n("dtun") * 0.03 / 0.006).sqrt().min(1.0) * 64.0));
    set(Param::Fdbk, round(raw("fdbk") as f32 * 0.816));
    set(Param::LevA, round(level(ops[0])));
    let (b1, b2) = (level(ops[1]) / 127.0, level(ops[2]) / 127.0);
    let miss = |v: &u8| {
        let (x, y) = crate::synth::level_b(*v as f32);
        (x - b1).powi(2) + (y - b2).powi(2)
    };
    set(Param::LevB, (0..=127).min_by(|a, b| miss(a).total_cmp(&miss(b))).unwrap_or(0));
    // El nivel de un modulador ahora va al cuadrado con su envolvente.
    for (atk, dec, end) in [(Param::AtkA, Param::DecA, Param::EndA), (Param::AtkB, Param::DecB, Param::EndB)] {
        set(atk, time(secs("matk", 4.0), crate::synth::ATTACK_MAX));
        set(dec, time(secs("mdec", 8.0) * 2.0, crate::synth::DECAY_MAX));
        set(end, round(n("mend").sqrt() * 127.0));
    }

    set(Param::Type, [0, 127, 64][raw("ftyp") as usize % 3]);
    set(Param::Freq, raw("freq"));
    set(Param::Reso, raw("reso"));
    // ±6 octavas de antes, en las diez que recorre FREQ.
    let octaves = |x: f32| x / 1000f32.log2();
    set(Param::Fenv, round(64.0 + octaves((raw("fenv") as f32 - 64.0) / 63.0 * 6.0) * 64.0));
    set(Param::Fatk, time(secs("fatk", 4.0), crate::synth::ATTACK_MAX));
    set(Param::Fdec, time(secs("fdec", 8.0), crate::synth::DECAY_MAX));
    set(Param::Frel, time(secs("fdec", 8.0), crate::synth::DECAY_MAX));
    set(Param::Atk, time(secs("atk", 4.0), crate::synth::ATTACK_MAX));
    set(Param::Dec, time(secs("dec", 8.0), crate::synth::DECAY_MAX));
    set(Param::Rel, time(secs("rel", 8.0), crate::synth::DECAY_MAX));
    set(Param::Sus, raw("sus"));
    set(Param::Vol, raw("vol"));
    set(Param::Pan, raw("pan"));
    set(Param::Over, round((n("drv") * 10.0 / 24.0).sqrt() * 127.0));
    set(Param::Bits, round(n("bits") * 14.0 / 15.0 * 127.0));
    set(Param::Srr, round((1.0 + n("srr") * 31.0).ln() / 120f32.ln() * 127.0));

    for (k, [sp, dp, ds, wv]) in [["l1sp", "l1dp", "l1ds", "l1wv"], ["l2sp", "l2dp", "l2ds", "l2wv"]].into_iter().enumerate() {
        let depth = n(dp);
        let (dest, depth) = match raw(ds) {
            1 => (Some(Param::Tune), (depth / 2.0).sqrt()),
            2 => (Some(Param::LevA), depth * 0.5),
            3 => (Some(Param::Freq), octaves(depth * 4.0)),
            4 => (Some(Param::Vol), depth * 0.3),
            5 => (Some(Param::Pan), depth * 0.5),
            _ => (None, 0.0),
        };
        // La sierra de antes subía: es la de ahora al revés.
        let (wave, flip) = [(1, 1.0), (0, 1.0), (3, -1.0), (2, 1.0), (6, 1.0)][raw(wv) as usize % 5];
        // SPD × MULT / 256 vueltas por segundo, a 120 BPM fijos.
        let hz = 0.05 * 400f32.powf(n(sp));
        let mult = (0..12).find(|m| hz * 256.0 / (1 << m) as f32 <= 63.0).unwrap_or(11);
        let mut field = |f: usize, x: u8| v[lfo(k, f)] = x;
        field(LFO_DEST, dest.map_or(0, |p| p as u8 + 1));
        field(LFO_DEPTH, round(64.0 + flip * depth * 64.0));
        field(LFO_WAVE, wave);
        field(LFO_MULT, 12 + mult as u8);
        field(LFO_SPD, round(64.0 + hz * 256.0 / (1 << mult) as f32));
    }

    v[Param::Note as usize] = raw("note").min(127);
    v[Param::Vel as usize] = raw("vel").min(127);
    v[Param::Len as usize] = len_from_steps(raw("len").max(1) as f32 / 8.0);
    let (prob, a, b) = CONDITIONS[raw("cond") as usize % CONDITIONS.len()];
    v[Param::Prob as usize] = prob;
    v[Param::Cond as usize] = cond_of_ratio(a, b).unwrap_or(0);
    v
}

/// Si la tabla es de un proyecto de aquel telefemme.
pub(crate) fn is_old(table: &toml::Table) -> bool {
    !table.contains_key("format") && ["patches", "patterns", "mutes"].iter().any(|k| table.contains_key(*k))
}

pub(crate) fn load(table: &toml::Table) -> Result<Loaded, String> {
    let file: OldFile = table.clone().try_into().map_err(|e: toml::de::Error| e.to_string())?;
    let mut patches: [Map; TRACKS] = std::array::from_fn(|t| {
        let mut m: Map = DEFAULTS.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        for (k, v) in KIT.get(t).map_or(&[][..], |k| k.1) {
            m.insert(k.to_string(), *v);
        }
        m
    });
    for p in &file.patches {
        patches[index(p.track, TRACKS, "pista")?].extend(p.params.iter().map(|(k, v)| (k.clone(), *v)));
    }
    let kit: [Track; TRACKS] =
        std::array::from_fn(|t| Track { name: Name::new(KIT.get(t).map_or("", |k| k.0)), values: convert(&patches[t]), ..Track::default() });
    // Los dieciséis patterns de antes usaban esos sonidos.
    let shared = kit.clone().map(Arc::new);
    let mut patterns: Vec<Arc<Pattern>> = (0..BANK).map(|_| Arc::new(Pattern { tracks: shared.clone(), ..Pattern::default() })).collect();
    for p in &file.patterns {
        let id = index(p.pattern, BANK, "pattern")?;
        let mut tracks = kit.clone();
        for old in &p.trigs {
            let t = index(old.track, TRACKS, "pista")?;
            let mut with = patches[t].clone();
            with.extend(old.locks.iter().map(|(k, v)| (k.clone(), *v)));
            let (base, now) = (&kit[t].values, convert(&with));
            let own = |p: Param| if old.locks.contains_key(p.key()) { now[p as usize] } else { NO_LOCK };
            let mut trig = Trig::note(NoteEv { note: own(Param::Note), vel: own(Param::Vel), len: own(Param::Len), micro: 0 });
            for q in ALL_PARAMS.into_iter().filter(|q| q.lockable()) {
                if now[q as usize] != base[q as usize] {
                    trig.locks[q as usize] = now[q as usize];
                }
            }
            tracks[t].trigs[index(old.step, PAGE, "paso")?] = trig;
        }
        patterns[id] = Arc::new(Pattern { length: p.length.clamp(1, PAGE as u8), tracks: tracks.map(Arc::new), ..Pattern::default() });
    }
    let mut mutes = [false; TRACKS];
    for &m in &file.mutes {
        mutes[index(m, TRACKS, "mute")?] = true;
    }
    let blank = Arc::new(crate::presets::default_pattern());
    patterns.resize(PATTERNS, blank);
    Ok(Loaded { patterns, mutes, warnings: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_project_keeps_its_notes_steps_and_conditions() {
        let text = r#"
mutes = [3]
[[patches]]
track = 5
params = { algo = 5, freq = 40, note = 50 }
[[patterns]]
pattern = 2
length = 12
[[patterns.trigs]]
track = 5
step = 1
[[patterns.trigs]]
track = 5
step = 7
locks = { note = 62, len = 16, cond = 8, freq = 90 }
"#;
        let table: toml::Table = text.parse().unwrap();
        assert!(is_old(&table) && !is_old(&toml::Table::new()));
        let l = load(&table).unwrap();
        assert_eq!(l.patterns.len(), PATTERNS);
        assert!(l.mutes[2] && !l.mutes[0]);
        let p = &l.patterns[1];
        assert_eq!(p.length, 12);
        let t = &p.tracks[4];
        assert_eq!((t.values[Param::Algo as usize], t.values[Param::Freq as usize], t.values[Param::Note as usize]), (2, 40, 50));
        assert_eq!(t.trigs[0], Trig::note(NoteEv::FOLLOW));
        let s = &t.trigs[6];
        assert_eq!((s.notes()[0].note, len_steps(s.notes()[0].len)), (62, Some(2.0)));
        assert_eq!(s.locks[Param::Freq as usize], 90);
        assert_eq!(s.locks[Param::Cond as usize], cond_of_ratio(1, 3).unwrap());
        assert_eq!(s.locks.iter().filter(|&&l| l != NO_LOCK).count(), 2, "sólo lo que el paso fijaba");
        // El bajo que traía la pista 1 sigue ahí, también en los patterns vacíos.
        assert_eq!(l.patterns[0].tracks[0].name.as_str(), "bass");
        assert_eq!(l.patterns[0].tracks[0].values[Param::Note as usize], 36);
    }

    #[test]
    fn a_broken_old_project_is_an_error_and_not_a_crash() {
        for bad in ["patterns = [{pattern = 99, length = 16}]", "patches = [{track = 0, params = {}}]", "mutes = [40]"] {
            assert!(load(&bad.parse().unwrap()).is_err(), "{bad}");
        }
    }
}
