//! Los proyectos del telefemme anterior: cuatro operadores en fila con sus
//! propios algoritmos, dieciséis pasos y un solo juego de sonidos para todos
//! los patterns. Las notas y los pasos pasan tal cual; el sonido, a lo que
//! más se le parece de este motor. También, los valores del formato 2, que
//! tenía escalas propias: las de ahora son las de un Digitone.

use crate::file::{Loaded, index};
use crate::model::*;
use crate::sends::{chorus_hz, feedback, reverb_hp, reverb_lp, reverb_secs};
use crate::synth::{
    AMP_ATTACK, AMP_DECAY, FILTER_ATTACK, FILTER_DECAY, OP_ATTACK, OP_DECAY, cutoff_hz, damping, delay_secs, detune, edge_hz, env_secs, fade_secs, hold_secs, level_b, modulation, time_of,
};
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

/// Las envolventes hasta el formato 2: lo más largo de cada perilla.
const ATTACK_MAX: f32 = 8.0;
const DECAY_MAX: f32 = 20.0;

/// El valor cuyo tiempo, en la lista `to`, se parece más a `secs`.
fn closest(secs: f32, to: crate::synth::Times) -> u8 {
    let far = |v: u8| (time_of(to, v as f32) / secs).ln().abs();
    (0..127).min_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap_or(0)
}

/// El valor que deja `of` más cerca de `want`.
fn least(want: f32, of: impl Fn(f32) -> f32) -> u8 {
    let far = |v: u8| (of(v as f32) - want).abs();
    (0..=127).min_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap_or(0)
}

/// El corte que tenía el valor `v` en el formato 2.
fn hz_before(v: f32) -> f32 {
    20.0 * 1000f32.powf(v / 127.0)
}

/// Cómo repartía LEV de B entre B1 y B2.
fn level_b_before(v: f32) -> (f32, f32) {
    let b1 = if v <= 43.0 {
        v / 43.0
    } else if v <= 85.0 {
        1.0 - (v - 43.0) / 42.0 * 0.85
    } else {
        0.15 + (v - 85.0) / 42.0 * 0.85
    };
    (b1, ((v - 43.0) / 42.0).clamp(0.0, 1.0))
}

/// Cuánto modulaba un nivel de 0 a 1, y en qué lugar de ahora está eso.
fn place(level: f32) -> f32 {
    let cycles = 1.4 * level * level;
    (0..=512).map(|i| i as f32 / 4.0).min_by(|a, b| (modulation(*a) - cycles).abs().total_cmp(&(modulation(*b) - cycles).abs())).unwrap_or(0.0)
}

/// El valor de LEV de B que reparte como `want`, en lugares.
fn closest_b(want: (f32, f32)) -> u8 {
    let miss = |v: u8| {
        let (x, y) = level_b(v as f32);
        (x - want.0).powi(2) + (y - want.1).powi(2)
    };
    (0..=127).min_by(|&a, &b| miss(a).total_cmp(&miss(b))).unwrap_or(0)
}

/// Un valor del formato 2 en las escalas de ahora. `all` son los del sonido
/// entero, todavía en las de antes.
fn retimed(p: Param, v: u8, all: &Values) -> u8 {
    use Param::*;
    let x = v as f32;
    let of = |p: Param| all[p as usize] as f32;
    let secs = |max: f32| env_secs(x, max);
    // Antes se medía hasta -40 dB; ahora, hasta -60.
    let fall = 1.5 * secs(DECAY_MAX);
    // A y B se oyen, no sólo modulan.
    let heard = match p {
        DecA | EndA => all[Algo as usize] == 6,
        _ => all[Algo as usize] >= 6,
    };
    let end = |level: f32| {
        let top = place(level);
        if top > 0.0 { round(place(level * x / 127.0) / top * 127.0) } else { v }
    };
    match p {
        Atk => closest(secs(ATTACK_MAX), AMP_ATTACK),
        Fatk => closest(secs(ATTACK_MAX), FILTER_ATTACK),
        AtkA | AtkB => closest(secs(ATTACK_MAX), OP_ATTACK),
        Dec | Rel => closest(fall, AMP_DECAY),
        Fdec | Frel => closest(fall, FILTER_DECAY),
        // La envolvente ahora baja el nivel antes de la curva y no después.
        DecA | DecB => closest(if heard { fall } else { fall * 1.07 }, OP_DECAY),
        EndA if !heard => end(of(LevA) / 127.0),
        EndB if !heard => {
            let (a, b) = level_b_before(of(LevB));
            end(a.max(b))
        }
        LevA => round(place(x / 127.0)),
        LevB => {
            let (a, b) = level_b_before(x);
            closest_b((place(a), place(b)))
        }
        Fdbk => round(119.7 * (x / 127.0).powi(2)),
        Dtun => {
            let (low, high) = ((x / 64.0).min(1.0), ((x - 64.0) / 63.0).max(0.0));
            least(low * low * 0.006 + high * high * 0.08, |v| detune(v).0)
        }
        Freq => least(hz_before(x).ln(), |v| cutoff_hz(v).ln()),
        Fenv => round(64.0 + (x - 64.0) * 0.828),
        Reso => least((2.0 - 1.95 * x / 127.0).ln(), |v| damping(v).ln()),
        Base if v > 0 => least(hz_before(x).ln(), |v| edge_hz(v).ln()),
        Wdth if v < 127 => {
            let (base, top) = (of(Base), of(Base) + x);
            let low = if base > 0.0 { least(hz_before(base).ln(), |v| edge_hz(v).ln()) } else { 0 };
            if top >= 127.0 { 127 } else { least(hz_before(top).ln(), |v| edge_hz(v).ln()).saturating_sub(low) }
        }
        // Lo que empuja una señal chica.
        Over if v > 0 => least(1.0 + 24.0 * (x / 127.0).powi(2), |v| 1.2 + 4.4 * (v / 127.0).powf(1.6)).max(1),
        // Iba en segundos: el tempo de entonces no se sabe.
        DelA | DelB | Fdel => round(hold_secs(x) / delay_secs(1.0, 120.0)),
        _ => v,
    }
}

/// Los efectos de un pattern del formato 2, en las escalas de ahora.
pub(crate) fn resend(sends: &mut [u8; SENDS]) {
    let old = *sends;
    let x = |s: Send| old[s as usize] as f32 / 127.0;
    let range = |s: Send, lo: f32, hi: f32| lo * (hi / lo).powf(x(s));
    let whole = |f: fn(u8) -> f32| move |v: f32| f(v as u8).ln();
    let mut set = |s: Send, v: u8| sends[s as usize] = v;
    set(Send::RevDec, least((range(Send::RevDec, 0.2, 10.0) * (1.0 - 0.5 * x(Send::RevDamp))).ln(), whole(reverb_secs)));
    set(Send::RevHp, least(range(Send::RevHp, 20.0, 4_000.0).ln(), whole(reverb_hp)));
    set(Send::RevLp, least(range(Send::RevLp, 500.0, 20_000.0).ln(), whole(reverb_lp)));
    set(Send::DelFdbk, least(x(Send::DelFdbk).min(0.98), |v| feedback(v as u8)));
    set(Send::DelHp, least(range(Send::DelHp, 20.0, 4_000.0).ln(), |v| edge_hz(v).ln()));
    set(Send::DelLp, least(range(Send::DelLp, 500.0, 20_000.0).ln(), |v| edge_hz(v).ln()));
    set(Send::ChoSpd, least(range(Send::ChoSpd, 0.02, 10.0).ln(), whole(chorus_hz)));
    // El ping iba siempre de lado a lado.
    if old[Send::DelPing as usize] >= 64 {
        set(Send::DelWidth, 127);
    }
}

/// Los valores de un sonido del formato 2, en los de ahora; y `locks`, lo que
/// un paso fija sobre él.
pub(crate) fn retime(values: &mut Values, locks: &mut [&mut Values]) {
    let all = *values;
    for p in ALL_PARAMS {
        for v in std::iter::once(&mut *values).chain(locks.iter_mut().map(|l| &mut **l)) {
            let x = &mut v[p as usize];
            if *x != NO_LOCK {
                *x = retimed(p, *x, &all);
            }
        }
    }
    for k in 0..LFOS {
        // FADE: la misma entrada o salida, en la escala nueva.
        let p = lfo(k, LFO_FADE);
        for v in std::iter::once(&mut *values).chain(locks.iter_mut().map(|l| &mut **l)) {
            let x = v[p] as f32 - 64.0;
            if v[p] != NO_LOCK && x != 0.0 {
                let secs = env_secs(x.abs() * 2.0, 16.0);
                let far = |n: &i32| (fade_secs(*n as f32) / secs).ln().abs();
                let n = (1..=63).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(1);
                v[p] = (64 + n * x.signum() as i32) as u8;
            }
        }
    }
}

/// El valor de un tiempo del formato 2 que dura `secs`.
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
        let (x, y) = level_b_before(*v as f32);
        (x - b1).powi(2) + (y - b2).powi(2)
    };
    set(Param::LevB, (0..=127).min_by(|a, b| miss(a).total_cmp(&miss(b))).unwrap_or(0));
    // En el formato 2 el nivel de un modulador iba al cuadrado con su envolvente.
    for (atk, dec, end) in [(Param::AtkA, Param::DecA, Param::EndA), (Param::AtkB, Param::DecB, Param::EndB)] {
        set(atk, time(secs("matk", 4.0), ATTACK_MAX));
        set(dec, time(secs("mdec", 8.0) * 2.0, DECAY_MAX));
        set(end, round(n("mend").sqrt() * 127.0));
    }

    set(Param::Type, [0, 127, 64][raw("ftyp") as usize % 3]);
    set(Param::Freq, raw("freq"));
    set(Param::Reso, raw("reso"));
    // ±6 octavas de antes, en las diez que recorre FREQ.
    let octaves = |x: f32| x / 1000f32.log2();
    set(Param::Fenv, round(64.0 + octaves((raw("fenv") as f32 - 64.0) / 63.0 * 6.0) * 64.0));
    set(Param::Fatk, time(secs("fatk", 4.0), ATTACK_MAX));
    set(Param::Fdec, time(secs("fdec", 8.0), DECAY_MAX));
    set(Param::Frel, time(secs("fdec", 8.0), DECAY_MAX));
    set(Param::Atk, time(secs("atk", 4.0), ATTACK_MAX));
    set(Param::Dec, time(secs("dec", 8.0), DECAY_MAX));
    set(Param::Rel, time(secs("rel", 8.0), DECAY_MAX));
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
    retime(&mut v, &mut []);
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
    Ok(Loaded { patterns, mutes, channels: default_channels(), warnings: Vec::new() })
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
        assert_eq!((t.values[Param::Algo as usize], t.values[Param::Freq as usize], t.values[Param::Note as usize]), (2, 54, 50));
        assert_eq!(t.trigs[0], Trig::note(NoteEv::FOLLOW));
        let s = &t.trigs[6];
        assert_eq!((s.notes()[0].note, len_steps(s.notes()[0].len)), (62, Some(2.0)));
        assert_eq!(s.locks[Param::Freq as usize], 96);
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

    #[test]
    fn a_sound_of_format_two_keeps_how_long_it_lasts() {
        let mut v = default_patch();
        (v[Param::Dec as usize], v[Param::DecA as usize], v[Param::Algo as usize]) = (96, 80, 0);
        let mut step = EMPTY_LOCKS;
        step[Param::Dec as usize] = 80;
        retime(&mut v, &mut [&mut step]);
        let secs = |list, v: u8| time_of(list, v as f32);
        // 1,78 s hasta -40 dB son 2,67 hasta -60.
        assert!((secs(AMP_DECAY, v[Param::Dec as usize]) / 2.67).ln().abs() < 0.05);
        assert!((secs(AMP_DECAY, step[Param::Dec as usize]) / 0.768).ln().abs() < 0.05);
        // La modulación iba con el cuadrado de su envolvente: 0,51 s hasta -40.
        assert!((secs(OP_DECAY, v[Param::DecA as usize]) / 0.822).ln().abs() < 0.05);
        assert_eq!(step[Param::Freq as usize], NO_LOCK);
        // Un archivo de ahora no se vuelve a convertir.
        let load = |n: u8| crate::file::from_file(&toml::from_str(&format!("format = {n}\npatterns = [{{pattern = 1, tracks = [{{track = 1, params = {{dec = 96}}}}]}}]")).unwrap()).unwrap();
        assert_eq!(load(3).patterns[0].tracks[0].values[Param::Dec as usize], 96);
        assert_eq!(load(2).patterns[0].tracks[0].values[Param::Dec as usize], v[Param::Dec as usize]);
    }

    #[test]
    fn a_sound_of_format_two_keeps_how_bright_it_is() {
        let mut v = default_patch();
        let set = [(Param::LevA, 90), (Param::EndA, 64), (Param::Freq, 70), (Param::Reso, 80), (Param::Base, 30), (Param::Wdth, 60), (Param::Algo, 0)];
        set.iter().for_each(|&(p, x)| v[p as usize] = x);
        retime(&mut v, &mut []);
        let at = |p: Param| v[p as usize] as f32;
        let near = |a: f32, b: f32| (a / b).ln().abs() < 0.06;
        // A: 1,4 vueltas por el cuadrado del nivel, y al final por el de END.
        assert!(near(modulation(at(Param::LevA)), 1.4 * (90f32 / 127.0).powi(2)));
        assert!(near(modulation(at(Param::LevA) * at(Param::EndA) / 127.0), 1.4 * (90.0 * 64.0 / 127f32.powi(2)).powi(2)));
        assert!(near(cutoff_hz(at(Param::Freq)), 20.0 * 1000f32.powf(70.0 / 127.0)));
        assert!(near(damping(at(Param::Reso)), 2.0 - 1.95 * 80.0 / 127.0));
        assert!(near(edge_hz(at(Param::Base)), hz_before(30.0)) && near(edge_hz(at(Param::Base) + at(Param::Wdth)), hz_before(90.0)));
        // Los efectos: la reverb dura lo mismo, también la que estaba de fábrica.
        let load = |n: u8| crate::file::from_file(&toml::from_str(&format!("format = {n}\npatterns = [{{pattern = 1, sends = {{d_ping = 127}}}}]")).unwrap()).unwrap().patterns[0].sends;
        let (before, now) = (load(2), load(3));
        let secs = 0.2 * 50f32.powf(now[Send::RevDec as usize] as f32 / 127.0) * (1.0 - 0.5 * now[Send::RevDamp as usize] as f32 / 127.0);
        assert!(near(reverb_secs(before[Send::RevDec as usize]), secs));
        assert_eq!((before[Send::DelWidth as usize], now[Send::DelWidth as usize]), (127, 64));
    }
}
