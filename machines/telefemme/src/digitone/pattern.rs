//! Un pattern del Digitone con su kit, y cómo se vuelve uno de telefemme.

use super::sound::{self, Sound};
use super::{Gen, Miss, Misses, be16, name};
use crate::model::*;
use crate::presets::default_kit;
use std::sync::Arc;

pub(super) struct Read {
    pub pattern: Pattern,
    pub sounds: Vec<Sound>,
    pub silent: bool,
    pub tempo: Option<f32>,
}

/// Una pista, con lo que las dos generaciones guardan distinto ya resuelto.
struct Lane {
    /// Qué hay en cada paso: si toca nota o sólo cambia parámetros.
    kinds: [TrigKind; STEPS],
    notes: Vec<(usize, NoteEv)>,
    /// La condición, ya la nuestra; adentro, `None` = no tenemos esa.
    cond: [Option<Option<u8>>; STEPS],
    fill: [Option<bool>; STEPS],
    prob: [Option<u8>; STEPS],
    sound_lock: [u8; STEPS],
    note: u8,
    vel: u8,
    len: u8,
    length: u8,
    speed: u8,
}

/// Lo que dura un largo del Digitone, en el nuestro.
pub(super) fn length(b: u8) -> u8 {
    let b = b as u32;
    let sixteenths = match b {
        127.. => return LEN_INF,
        ..=29 => b + 2,
        30..=45 => 32 + (b - 30) * 2,
        46..=61 => 64 + (b - 46) * 4,
        62..=77 => 128 + (b - 62) * 8,
        78..=93 => 256 + (b - 78) * 16,
        94..=109 => 512 + (b - 94) * 32,
        _ => 1024 + (b - 110) * 64,
    };
    len_from_steps(sixteenths as f32 / 16.0)
}

/// La condición de un código del II.
pub(super) fn condition(code: u8) -> Option<u8> {
    match code {
        // PRE, !PRE, NEI, !NEI, 1ST, !1ST.
        0..=5 => Some(code + 3),
        6 => Some(COND_LAST),
        7 => Some(COND_NOT_LAST),
        _ => {
            const FROM: [u8; 8] = [0x08, 0x0A, 0x10, 0x18, 0x22, 0x2E, 0x3C, 0x4C];
            let i = FROM.windows(2).position(|w| (w[0]..w[1]).contains(&code))?;
            let (b, k) = (i as u32 + 2, code - FROM[i]);
            // Las impares son "menos en esa vuelta": sólo de dos tiene reverso.
            match (b, k % 2) {
                (_, 0) if k < 2 * b as u8 => cond_of_ratio(k as u32 / 2 + 1, b),
                (2, 1) => cond_of_ratio(2 - k as u32 / 2, 2),
                _ => None,
            }
        }
    }
}

/// La del primer Digitone, que junta en una lista las probabilidades, FILL y
/// lo demás: condición, FILL y probabilidad.
fn old_condition(code: u8) -> (Option<Option<u8>>, Option<bool>, Option<u8>) {
    match code {
        255 => (None, None, None),
        // Las del Octatrack y las nuestras, corridas.
        0..=20 => (None, None, Some(tele_seq::COND_PERCENT[code as usize])),
        21 => (None, None, Some(100)),
        22 | 23 => (None, Some(code == 22), None),
        24..=29 => (Some(condition(code - 24)), None, None),
        30..=64 => (Some(Some(code)), None, None),
        _ => (Some(None), None, None),
    }
}

fn inherit(v: u8) -> u8 {
    if v > 127 { NO_LOCK } else { v }
}

/// Una nota guardada, en las nuestras.
fn event(note: u8, vel: u8, len: u8, micro: i8) -> NoteEv {
    NoteEv { note: inherit(note), vel: if vel > 127 { NO_LOCK } else { vel.max(1) }, len: if len == 255 { NO_LOCK } else { length(len) }, micro: micro.clamp(-MICRO_MAX, MICRO_MAX) }
}

/// Cuánto ocupa una pista en el II: en la versión 3 creció, y corrió lo demás.
fn two_track(d: &[u8]) -> usize {
    if d[3] < 3 { 1_183 } else { 1_187 }
}

const TWO: usize = 89_088;
const ONE: usize = 18_432;
/// Dónde empiezan, en un kit del primero, las voces de cada pista.
pub(super) const VOICES: usize = 0x7F9;

fn lanes(g: Gen, d: &[u8]) -> Vec<Lane> {
    let blank = || Lane {
        kinds: [TrigKind::Off; STEPS],
        notes: Vec::new(),
        cond: [None; STEPS],
        fill: [None; STEPS],
        prob: [None; STEPS],
        sound_lock: [NO_LOCK; STEPS],
        note: 60,
        vel: 100,
        len: 14,
        length: PAGE as u8,
        speed: 2,
    };
    match g {
        Gen::One => (0..8)
            .map(|k| {
                let t = &d[4 + k * 976..][..976];
                let mut l = blank();
                for s in 0..64 {
                    let flags = be16(t, 2 * s);
                    l.kinds[s] = if flags & 1 != 0 { TrigKind::Note } else if flags & 2 != 0 { TrigKind::Lock } else { TrigKind::Off };
                    if l.kinds[s] == TrigKind::Note {
                        let (vel, len, micro) = (t[0x80 + s], t[0xC0 + s], t[0x100 + s] as i8);
                        let chord = &t[0x180 + 8 * s..][..8];
                        l.notes.push((s, event(chord[0], vel, len, micro)));
                        // Las demás, contadas desde la primera (o la de la pista).
                        let root = if chord[0] > 127 { t[0x3C2] } else { chord[0] } as i32;
                        for &by in chord[1..].iter().filter(|&&b| b != 0) {
                            l.notes.push((s, event((root + by as i8 as i32).clamp(0, 127) as u8, vel, len, micro)));
                        }
                    }
                    (l.cond[s], l.fill[s], l.prob[s]) = old_condition(t[0x140 + s]);
                    l.sound_lock[s] = t[0x380 + s];
                }
                (l.note, l.vel, l.len, l.length, l.speed) = (t[0x3C2], t[0x3C3], t[0x3C4], t[0x3CC], t[0x3CD]);
                l
            })
            .collect(),
        Gen::Two => {
            let size = two_track(d);
            let mut all: Vec<Lane> = (0..TRACKS)
                .map(|k| {
                    let t = &d[4 + k * size..][..size];
                    let mut l = blank();
                    let some = |v: u8| (v != 255).then_some(v);
                    for s in 0..STEPS {
                        let flags = be16(t, 2 * s);
                        l.kinds[s] = if flags & 1 != 0 { TrigKind::Note } else if flags & 0x800 != 0 { TrigKind::Lock } else { TrigKind::Off };
                        l.cond[s] = some(t[0x100 + s]).map(condition);
                        l.fill[s] = some(t[0x180 + s]).map(|f| f != 0);
                        l.prob[s] = some(t[0x200 + s]);
                        l.sound_lock[s] = t[0x400 + s];
                    }
                    let set = &t[0x480..];
                    (l.note, l.vel, l.len, l.length, l.speed) = (set[0], set[1], set[2], set[0x0D], set[0x0F]);
                    l
                })
                .collect();
            let notes = 4 + TRACKS * size;
            for n in d[notes..notes + 8_192 * 6].as_chunks::<6>().0 {
                let (track, step) = (n[0] as usize, n[1] as usize);
                if track < TRACKS && step < STEPS {
                    all[track].notes.push((step, event(n[2], n[3], n[4], n[5] as i8)));
                }
            }
            all
        }
    }
}

/// Dónde quedan los p-locks y los datos del pattern.
fn tables(g: Gen, d: &[u8]) -> (usize, usize, usize) {
    match g {
        Gen::One => (0x1E84, 64, 0x4724),
        Gen::Two => {
            let moved = TRACKS * (1_187 - two_track(d));
            (0x10A34 - moved, 128, 0x15AD4 - moved)
        }
    }
}

fn fits(g: Gen, d: &[u8]) -> bool {
    d.len() >= if g == Gen::One { ONE } else { TWO }
}

pub(super) fn is_silent(g: Gen, d: &[u8]) -> bool {
    fits(g, d) && lanes(g, d).iter().all(|l| l.kinds.iter().all(|&k| k == TrigKind::Off))
}

/// Los envíos y el nivel de cada pista.
pub(super) fn sends(g: Gen, kit: &[u8]) -> Option<[u8; SENDS]> {
    // El primer Digitone guarda lo mismo, más junto.
    let at = |two: usize| match g {
        Gen::Two => kit.get(two).copied(),
        Gen::One => {
            let one = match two {
                5810..=5814 => two - 5810 + 0x06,
                5816..=5822 => two - 5816 + 0x0C,
                5824..=5838 => two - 5824 + 0x16,
                _ => two - 5842 + 0x26,
            };
            kit.get(0x4D4 + one).copied()
        }
    };
    let mut out = ALL_SENDS.map(Send::default_value);
    let list = [
        (Send::ChoDepth, 5810),
        (Send::ChoSpd, 5812),
        (Send::ChoHp, 5814),
        (Send::ChoWidth, 5816),
        (Send::ChoDel, 5818),
        (Send::ChoRev, 5820),
        (Send::ChoVol, 5822),
        (Send::DelWidth, 5828),
        (Send::DelFdbk, 5830),
        (Send::DelHp, 5832),
        (Send::DelLp, 5834),
        (Send::DelRev, 5836),
        (Send::DelVol, 5838),
        (Send::RevPre, 5842),
        (Send::RevDec, 5844),
        (Send::RevFreq, 5846),
        (Send::RevHp, 5850),
        (Send::RevLp, 5852),
        (Send::RevVol, 5854),
    ];
    for (s, two) in list {
        out[s as usize] = at(two)?.min(127);
    }
    out[Send::DelPing as usize] = if at(5826)? != 0 { 127 } else { 0 };
    // GAIN al tope no apaga los agudos de la cola.
    out[Send::RevDamp as usize] = 127 - at(5848)?.min(127);
    // TIME cuenta desde uno, en 128avos.
    let steps = (at(5824)? as f32 + at(5825)? as f32 / 256.0 + 1.0) / 8.0;
    let i = nearest(&DELAY_TIMES, steps) as usize;
    out[Send::DelTime as usize] = (0..=127).find(|&v| delay_steps(v) == DELAY_TIMES[i]).unwrap_or(0);
    Some(out)
}

fn speed(code: u8) -> u8 {
    // Los dos tienen las mismas siete, al revés.
    if code > 6 { DEFAULT_SPEED } else { 6 - code }
}

pub(super) fn read(g: Gen, d: &[u8], kit: Option<&[u8]>, pool: &[Option<Sound>], id: usize, misses: &mut Misses) -> Option<Read> {
    if !fits(g, d) {
        return None;
    }
    let lanes = lanes(g, d);
    let (locks_at, lock_steps, meta) = tables(g, d);
    let silent = lanes.iter().all(|l| l.kinds.iter().all(|&k| k == TrigKind::Off));

    // Qué parámetro cambia cada paso: [pista][paso] = (número, valor).
    let mut changes: Vec<Vec<(usize, usize, [u8; 2])>> = vec![Vec::new(); lanes.len()];
    for l in d[locks_at..].chunks_exact(2 + 2 * lock_steps).take(80) {
        let (param, track) = (l[0] as usize, l[1] as usize);
        if param == 255 || track >= lanes.len() {
            continue;
        }
        for (s, v) in l[2..].as_chunks::<2>().0.iter().enumerate().filter(|(_, v)| **v != [255, 255]) {
            changes[track].push((s, param, [v[0], v[1]]));
        }
    }

    let sound_size = g.layout().sound;
    let (levels, sounds_at, synths) = if g == Gen::One { (0x14, 0x1C, 4) } else { (0x1C, 60, TRACKS) };
    let mut tracks = default_kit();
    let mut sounds = Vec::new();
    for (k, lane) in lanes.iter().enumerate() {
        let of = |s: usize| format!("{} t{} · {}", pattern_name(id), k + 1, s + 1);
        let here = || format!("{} t{}", pattern_name(id), k + 1);
        let used = lane.kinds.iter().any(|&k| k != TrigKind::Off);
        let sound = kit.filter(|_| k < synths).and_then(|kit| sound::parse(kit.get(sounds_at + k * sound_size..)?.get(..sound_size)?));
        // Las pistas MIDI del primero vienen después de las cuatro de sonido.
        let midi = (g == Gen::One && k >= synths) || sound.as_ref().is_some_and(|s| s.raw.is_midi());
        let t = Arc::make_mut(&mut tracks[k]);
        if let Some(level) = kit.filter(|_| k < synths).and_then(|kit| kit.get(levels + 2 * k)) {
            t.level = (*level).min(127);
        }
        if midi {
            (t.name, t.values, t.level) = (Name::new("midi"), default_patch(), 0);
            if used {
                misses.add(Miss::Midi, here);
            }
        } else if let Some(s) = &sound {
            (t.name, t.values) = (Name::new(&s.name), s.raw.values());
            if used {
                if let Some(m) = s.raw.other_machine() {
                    misses.add(Miss::Machine(m), here);
                }
                if let Some(f) = s.raw.other_filter() {
                    misses.add(Miss::Filter(f), here);
                }
                if s.raw.arp {
                    misses.add(Miss::Arp, here);
                }
            }
        }
        // El menú VOICE del primero, de a cinco bytes por pista: voces propias
        // (0 = las que haya), las de más del unísono y cuánto se abren.
        if let Some(&[own, more, spread, ..]) = kit.filter(|_| g == Gen::One && k < synths).and_then(|kit| kit.get(VOICES + 5 * k..)?.first_chunk::<5>()) {
            t.values[Param::Uni as usize] = Param::Uni.clamp(more as i32);
            t.values[Param::Sprd as usize] = Param::Sprd.clamp(spread as i32);
            t.values[Param::Vcs as usize] = Param::Vcs.clamp(own as i32);
        }
        for (p, v) in [(Param::Note, lane.note), (Param::Vel, lane.vel.max(1))] {
            t.values[p as usize] = p.clamp(v as i32);
        }
        t.values[Param::Len as usize] = length(lane.len);
        t.length = lane.length.clamp(1, STEPS as u8);
        t.speed = speed(lane.speed);

        for (s, trig) in t.trigs.iter_mut().enumerate() {
            trig.kind = lane.kinds[s];
            if trig.kind == TrigKind::Off {
                continue;
            }
            if trig.kind == TrigKind::Note {
                for (_, ev) in lane.notes.iter().filter(|n| n.0 == s) {
                    if !trig.add(*ev) {
                        misses.add(Miss::Chord, || of(s));
                    }
                }
                if trig.count == 0 {
                    trig.add(NoteEv::FOLLOW);
                }
            }
            if let Some(base) = sound.as_ref().filter(|_| !midi) {
                // El sonido que pide el paso, con sus cambios encima.
                let mut raw = base.raw.clone();
                let pick = lane.sound_lock[s] as usize;
                if pick < 128 {
                    match pool.get(pick).and_then(Option::as_ref).filter(|s| s.raw.other_machine().is_none()) {
                        Some(s) => raw = s.raw.clone(),
                        None => misses.add(Miss::SoundLock, || of(s)),
                    }
                }
                let changed = changes[k].iter().filter(|c| c.0 == s).fold(pick < 128, |_, c| {
                    if !raw.set(g, c.1, c.2) {
                        misses.add(Miss::Lock, || of(s));
                    }
                    true
                });
                if changed {
                    trig.locks = sound::locks(&t.values, &raw.values());
                }
            }
            if let Some(p) = lane.prob[s].filter(|&p| p <= 100) {
                trig.locks[Param::Prob as usize] = p;
            }
            let cond = lane.cond[s];
            let fill = lane.fill[s].map(|f| if f { COND_FILL } else { COND_NOT_FILL });
            match (cond, fill) {
                (Some(None), _) => misses.add(Miss::Condition, || of(s)),
                (Some(Some(_)), Some(_)) => misses.add(Miss::TwoConditions, || of(s)),
                _ => {}
            }
            if let Some(c) = fill.or(cond.flatten()) {
                trig.locks[Param::Cond as usize] = c;
            }
        }
        sounds.extend(sound.filter(|s| used && !s.raw.is_midi()));
    }

    let m = &d[meta..meta + 0x1B];
    let (master, change, per_track) = (be16(m, 0x14), be16(m, 0x16), m[0x19] == 1);
    let mut pattern = Pattern { per_track, speed: speed(m[0x1A]), tracks, ..Pattern::default() };
    pattern.length = match master {
        // 1 es INF: cada pista sigue por su cuenta.
        0 | 1 if per_track => 0,
        0 => pattern.tracks[0].length,
        n if n as usize <= STEPS => n as u8,
        _ => {
            if !silent {
                misses.add(Miss::Reset, || pattern_name(id));
            }
            if per_track { 0 } else { STEPS as u8 }
        }
    };
    if change > 1 {
        let i = (1..CHANGES.len()).min_by_key(|&i| CHANGES[i].abs_diff(change)).unwrap_or(0);
        if CHANGES[i] != change && !silent {
            misses.add(Miss::Change, || pattern_name(id));
        }
        pattern.change = i as u8;
    }
    if let Some(kit) = kit {
        if let Some(s) = sends(g, kit) {
            pattern.sends = s;
        }
        pattern.name = Name::new(&name(&m[..16]));
        if pattern.name.as_str().is_empty() {
            let at = if g == Gen::One { 4 } else { 8 };
            let of_kit = name(kit.get(at..at + 16).unwrap_or(&[]));
            // "KIT 1" es como nace: no dice nada.
            pattern.name = Name::new(if of_kit.starts_with("KIT ") { "" } else { &of_kit });
        }
    }
    let tempo = Some(be16(m, 0x12) as f32 / 120.0).filter(|t| (30.0..=300.0).contains(t));
    Some(Read { pattern, sounds, silent, tempo })
}
