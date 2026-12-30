//! Arma un proyecto del Octatrack a partir del de teletrack: lo inverso de
//! `crate::ot::import`.
//!
//! En la carpeta elegida quedan el proyecto (`<nombre>/project.work`,
//! `markers.work`, `bankNN.work`, `arrNN.work`) y, si se pide, los samples
//! en `AUDIO/`, como en un set del Octatrack.

use crate::file::Song;
use crate::fx::FxCatalog;
use crate::model::*;
use crate::ot::*;
use crate::slices::Slice;
use ot_tools_io::{ArrangementFile, BankFile, HasChecksumField, MarkersFile, OctatrackFileIO, ProjectFile};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Un sample del pool, con lo que el Octatrack necesita saber de él.
#[derive(Clone, Debug)]
pub(crate) struct OutSample {
    pub source: PathBuf,
    pub frames: usize,
    pub rate: f32,
    pub slices: Vec<Slice>,
    pub whole_loop: Option<f32>,
    pub tempo: Option<f32>,
    pub quant: u8,
}

/// Lo que dura un sample para ir a un slot STATIC (se lee de la tarjeta) en
/// vez de a uno FLEX (entra en la memoria).
const STATIC_SECONDS: f32 = 30.0;
/// Bancos y pasos por pattern del Octatrack.
const OT_BANKS: usize = 16;
const OT_STEPS: usize = 64;

/// Valores de fábrica de las perillas y del setup de cada efecto.
fn fx_defaults(kind: u8) -> ([u8; 6], [u8; 6]) {
    match kind {
        4 => ([0, 127, 0, 64, 0, 64], [0, 0, 1, 0, 3, 0]),
        8 => ([47, 0, 127, 0, 127, 0], [0, 1, 127, 1, 0, 0]),
        13 => ([64; 6], [0; 6]),
        20..=22 => ([64, 64, 64, 0, 127, 0], [0, 64, 0, 0, 0, 0]),
        _ => ([64, 64, 64, 64, 64, 0], [0; 6]),
    }
}

/// Efectos que el Octatrack sólo admite en FX2.
fn fx2_only(kind: u8) -> bool {
    matches!(kind, 8 | 20..=22)
}

/// Los dos efectos del Octatrack de una pista: de qué slot de teletrack
/// salen, qué son allá y el plugin.
#[derive(Clone, Copy, Default)]
struct Side {
    slot: usize,
    kind: u8,
    plugin: u16,
}

fn sides_of(cat: &FxCatalog, fx: &[u16; FX_SLOTS], notes: &mut Notes) -> [Option<Side>; 2] {
    let mut sides = [None; 2];
    for (slot, &plugin) in fx.iter().enumerate() {
        let Some(entry) = cat.get(plugin) else { continue };
        let Some(&(kind, _, _)) = FX_MAP.iter().find(|m| m.1 == entry.id) else {
            notes.add(format!("efecto {} (sin equivalente en el Octatrack)", entry.name));
            continue;
        };
        let place = if !fx2_only(kind) && sides[0].is_none() { Some(0) } else { sides[1].is_none().then_some(1) };
        match place {
            Some(i) => sides[i] = Some(Side { slot, kind, plugin }),
            None => notes.add(format!("efecto {} (el Octatrack tiene dos por pista)", entry.name)),
        }
    }
    sides
}

/// Las seis perillas de un efecto con los valores `get` (255 = no dice
/// nada) y, donde hace falta el otro valor de un par, los de `base`.
fn fx_out(cat: &FxCatalog, side: &Side, get: impl Fn(Param) -> u8, base: impl Fn(Param) -> u8) -> [u8; 6] {
    let mut out = [NO_LOCK; 6];
    let (Some(entry), Some((_, _, ids))) = (cat.get(side.plugin), FX_MAP.iter().find(|m| m.0 == side.kind)) else { return out };
    let param = |id: &str| entry.params.iter().position(|p| p.id == id).filter(|&n| n < FX_PARAMS).map(|n| (n, Param::fx(side.slot, n)));
    let now = |p: Param| if get(p) == NO_LOCK { base(p) } else { get(p) };
    for (i, id) in ids.iter().enumerate() {
        let Some((n, p)) = param(id) else { continue };
        let v = get(p);
        if v == NO_LOCK {
            continue;
        }
        out[i] = match (side.kind, i) {
            (FX_FILTER, 1) => v.saturating_sub(param("hp").map_or(0, |(_, hp)| now(hp))),
            (FX_DELAY, 0) => (entry.plain(n, v) * 16.0 - 1.0).round().clamp(0.0, 127.0) as u8,
            (FX_DELAY, 1) => (entry.plain(n, v) * 127.0 / crate::ot::DELAY_FB_MAX).round().clamp(0.0, 127.0) as u8,
            // El nivel del eco va en SEND; VOL queda en su valor de fábrica.
            (FX_DELAY, 2) => NO_LOCK,
            _ => v.min(127),
        };
    }
    // Mover el pasa-altos cambia el ancho que le queda al pasa-bajos.
    if side.kind == FX_FILTER && out[0] != NO_LOCK && out[1] == NO_LOCK && let Some((_, lp)) = param("lp") {
        out[1] = now(lp).saturating_sub(out[0]);
    }
    out
}

/// Destino de un LFO de audio en la numeración del Octatrack.
fn pmtr_audio(cat: &FxCatalog, sides: &[Option<Side>; 2], slic: bool, target: Option<Param>) -> Option<u8> {
    let p = target?;
    if let Some((slot, n)) = p.fx_slot() {
        let (k, side) = sides.iter().enumerate().find_map(|(k, s)| s.filter(|s| s.slot == slot).map(|s| (k, s)))?;
        let id = &cat.get(side.plugin)?.params.get(n)?.id;
        let (_, _, ids) = FX_MAP.iter().find(|m| m.0 == side.kind)?;
        return ids.iter().rposition(|i| i == id).map(|i| (18 + k * 6 + i) as u8);
    }
    Some(match p {
        Param::Ptch | Param::Fine => 0,
        Param::Strt if !slic => 1,
        Param::Len => 2,
        Param::Rate => 3,
        Param::Lfo1Spd => 6,
        Param::Lfo2Spd => 7,
        Param::Lfo1Dep => 9,
        Param::Lfo2Dep => 10,
        Param::Atk => 12,
        Param::Hold => 13,
        Param::Dec => 14,
        Param::Vol => 15,
        Param::Pan => 16,
        _ => return None,
    })
}

fn pmtr_midi(target: Option<Param>) -> Option<u8> {
    Some(match target? {
        Param::Note => 0,
        Param::Vel => 1,
        Param::MLen => 2,
        Param::Not2 => 3,
        Param::Not3 => 4,
        Param::Not4 => 5,
        Param::Lfo1Spd => 6,
        Param::Lfo2Spd => 7,
        Param::Lfo1Dep => 9,
        Param::Lfo2Dep => 10,
        Param::Tran => 12,
        Param::ArpSpd => 15,
        Param::ArpRnge => 16,
        Param::ArpNlen => 17,
        Param::Cc1V => 20,
        Param::Cc2V => 21,
        _ => return None,
    })
}

/// VOL de la página AMP para un VOL de teletrack (con LEVEL de fábrica).
fn vol_out(v: u8) -> u8 {
    (v as f32 * 64.0 / 100.0).round().clamp(0.0, 127.0) as u8
}

fn program_out(v: u8) -> u8 {
    if v == 0 { 128 } else { v - 1 }
}

/// LEN y su modo: (valor, es TIME).
fn len_out(slic: bool, v: u8) -> (u8, bool) {
    match (slic, v) {
        (true, v) if v >= LEN_ONE => (v - LEN_ONE, false),
        (false, LEN_ONE) => (0, false),
        (_, v) => ((v.min(LEN_ONE) as u32 * 127 / LEN_ONE as u32) as u8, true),
    }
}

/// RATE, con el sentido de la pista.
fn rate_dir(rate: u8, dir: u8) -> u8 {
    let v = rate_out(rate);
    if dir == 1 { 127u8.saturating_sub(v) } else { v }
}

/// Lo que una pista de audio de una part es allá.
#[derive(Clone, Copy)]
struct TrackOut {
    is_static: bool,
    slic: bool,
    sides: [Option<Side>; 2],
}

/// Los locks de una pista de audio (trig o scene) en las cinco páginas.
fn audio_out(cat: &FxCatalog, part: &PartTrack, ctx: &TrackOut, locks: &Locks, notes: &mut Notes) -> [[u8; 6]; 5] {
    let get = |p: Param| locks[p as usize];
    let base = |p: Param| part.params[p as usize];
    let mut machine = [NO_LOCK; 6];
    if get(Param::Ptch) != NO_LOCK || get(Param::Fine) != NO_LOCK {
        let now = |p: Param| if get(p) == NO_LOCK { base(p) } else { get(p) };
        machine[0] = pitch_out(now(Param::Ptch), now(Param::Fine));
    }
    if ctx.slic && get(Param::Slic) != NO_LOCK {
        machine[1] = crate::ot::slice_out(get(Param::Slic));
    } else if !ctx.slic && get(Param::Strt) != NO_LOCK {
        machine[1] = get(Param::Strt);
    }
    if get(Param::Len) != NO_LOCK {
        machine[2] = len_out(ctx.slic, get(Param::Len)).0;
    }
    if get(Param::Rate) != NO_LOCK {
        machine[3] = rate_dir(get(Param::Rate), base(Param::Dir));
    }
    (machine[4], machine[5]) = (get(Param::Rtrg), get(Param::Rtim));
    let mut lfo = [NO_LOCK; 6];
    for n in 0..LFOS {
        lfo[n] = get(Param::lfo(n, LFO_SPD));
        lfo[n + 3] = get(Param::lfo(n, LFO_DEP));
    }
    let vol = if get(Param::Vol) == NO_LOCK { NO_LOCK } else { vol_out(get(Param::Vol)) };
    let amp = [get(Param::Atk), get(Param::Hold), get(Param::Dec), vol, get(Param::Pan), NO_LOCK];
    let fx = |k: usize| ctx.sides[k].map_or([NO_LOCK; 6], |s| fx_out(cat, &s, get, base));
    for p in [Param::Sus, Param::Rel, Param::Mode, Param::Dir, Param::Loop] {
        if get(p) != NO_LOCK {
            notes.add(format!("locks de {} (sin equivalente en el Octatrack)", p.label()));
        }
    }
    [machine, lfo, amp, fx(0), fx(1)]
}

fn midi_out(locks: &Locks) -> [[u8; 6]; 5] {
    let get = |p: Param| locks[p as usize];
    let plus = |p: Param| if get(p) == NO_LOCK { NO_LOCK } else { get(p).saturating_sub(1) };
    let mut lfo = [NO_LOCK; 6];
    for n in 0..LFOS {
        lfo[n] = get(Param::lfo(n, LFO_SPD));
        lfo[n + 3] = get(Param::lfo(n, LFO_DEP));
    }
    let mode = match (get(Param::Arp), get(Param::ArpMode)) {
        (0, _) => 0,
        (NO_LOCK, NO_LOCK) => NO_LOCK,
        (_, NO_LOCK) => NO_LOCK,
        (_, m) => m + 1,
    };
    [
        [get(Param::Note), get(Param::Vel), get(Param::MLen), get(Param::Not2), get(Param::Not3), get(Param::Not4)],
        lfo,
        [get(Param::Tran), get(Param::Leg), mode, plus(Param::ArpSpd), plus(Param::ArpRnge), get(Param::ArpNlen)],
        [NO_LOCK, NO_LOCK, get(Param::Cc1V), get(Param::Cc2V), NO_LOCK, NO_LOCK],
        [NO_LOCK; 6],
    ]
}

/// La ruta de `to` vista desde la carpeta `from`.
fn relative(from: &Path, to: &Path) -> PathBuf {
    let (a, b): (Vec<_>, Vec<_>) = (clean(from).components().map(|c| c.as_os_str().to_owned()).collect(), clean(to).components().map(|c| c.as_os_str().to_owned()).collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in same..a.len() {
        out.push("..");
    }
    for part in &b[same..] {
        out.push(part);
    }
    out
}

/// Un nombre que no pise otro archivo distinto en `dir`.
fn free_name(dir: &Path, from: &Path, taken: &mut BTreeSet<String>) -> String {
    let stem = from.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = from.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let size = std::fs::metadata(from).map(|m| m.len()).ok();
    let mut name = format!("{stem}{ext}");
    let mut n = 2;
    while taken.contains(&name) || (dir.join(&name).exists() && std::fs::metadata(dir.join(&name)).map(|m| m.len()).ok() != size) {
        name = format!("{stem}-{n}{ext}");
        n += 1;
    }
    taken.insert(name.clone());
    name
}

/// Deja un sample donde el proyecto `dir/name` lo va a buscar: copiado a
/// `dir/AUDIO` si `copy`, o donde está. Devuelve la ruta que se escribe en
/// el proyecto y si hubo que copiar.
pub(crate) fn place(dir: &Path, name: &str, source: &Path, copy: bool, taken: &mut BTreeSet<String>) -> Result<(String, bool), String> {
    if !copy {
        return Ok((relative(&dir.join(name), source).to_string_lossy().replace('\\', "/"), false));
    }
    let audio = dir.join("AUDIO");
    std::fs::create_dir_all(&audio).map_err(|e| format!("{}: {e}", audio.display()))?;
    let file = free_name(&audio, source, taken);
    let to = audio.join(&file);
    let fresh = !to.exists();
    if fresh {
        std::fs::copy(source, &to).map_err(|e| format!("{}: {e}", source.display()))?;
    }
    Ok((format!("../AUDIO/{file}"), fresh))
}

pub(crate) struct Exported {
    pub project: PathBuf,
    pub samples: usize,
    pub copied: usize,
    pub patterns: usize,
    pub notes: Vec<String>,
}

/// Escribe en `dir/name` el proyecto, y en `dir/AUDIO` los samples si
/// `copy`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn export(song: &Song, pool: &[Option<OutSample>], mutes: &[bool; ALL_TRACKS], current: usize, tempo: f32, cat: &FxCatalog, dir: &Path, name: &str, paths: &BTreeMap<usize, String>, copied: usize, octamax: bool) -> Result<Exported, String> {
    let mut notes = Notes::default();
    let project = dir.join(name);
    let err = |p: &Path, e: &dyn std::fmt::Display| format!("{}: {e}", p.display());
    let natural = |i: usize| pool.get(i).and_then(|s| s.as_ref()).is_some_and(|s| s.frames as f32 / s.rate.max(1.0) > STATIC_SECONDS);
    let sample_of = |v: u8| (v != NO_LOCK && v != NO_SAMPLE && pool.get(v as usize).is_some_and(|s| s.is_some())).then_some(v as usize);

    // Qué es cada pista de cada part, y qué samples van a cada lista.
    let banks: Vec<usize> = (0..OT_BANKS).collect();
    if song.patterns.iter().enumerate().any(|(i, p)| p.is_some() && i / PATTERNS >= OT_BANKS) || song.parts.iter().enumerate().any(|(i, p)| p.is_some() && i / PARTS >= OT_BANKS) {
        notes.add("bancos después del P (el Octatrack tiene 16)");
    }
    let mut kinds: BTreeMap<(usize, usize), bool> = BTreeMap::new();
    let (mut statics, mut flexes): (BTreeSet<usize>, BTreeSet<usize>) = Default::default();
    for &b in &banks {
        for pi in 0..PARTS {
            let part = song.part(b * PARTS + pi);
            for t in 0..TRACKS {
                let base = sample_of(part.tracks[t].params[Param::Smpl as usize]);
                let mut used: Vec<usize> = base.into_iter().collect();
                for id in b * PATTERNS..(b + 1) * PATTERNS {
                    let p = song.pat(id);
                    if song.patterns[id].is_some() && p.part as usize == pi {
                        used.extend(p.tracks[t].trigs.iter().take(OT_STEPS).filter_map(|trig| sample_of(trig.locks[Param::Smpl as usize])));
                    }
                }
                let is_static = used.first().is_some_and(|&i| natural(i));
                kinds.insert((b * PARTS + pi, t), is_static);
                if is_static { statics.extend(used) } else { flexes.extend(used) }
            }
        }
    }
    for (i, sample) in pool.iter().enumerate() {
        if sample.is_some() && !statics.contains(&i) && !flexes.contains(&i) {
            if natural(i) { statics.insert(i) } else { flexes.insert(i) };
        }
    }
    // El Octatrack tiene 128 lugares de cada clase: lo que no entra queda afuera.
    for (kind, set) in [("FLEX", &mut flexes), ("STATIC", &mut statics)] {
        if set.len() > 128 {
            notes.add(format!("{} samples no entran en los 128 lugares {kind}: sus pistas quedan sin sample", set.len() - 128));
            *set = set.iter().copied().take(128).collect();
        }
    }
    let slot_of = |set: &BTreeSet<usize>, i: usize| set.iter().position(|&x| x == i).map(|n| n as u8);

    std::fs::create_dir_all(&project).map_err(|e| err(&project, &e))?;
    for s in pool.iter().flatten() {
        if (s.rate - 44_100.0).abs() > 1.0 {
            notes.add("samples que no están a 44,1 kHz (el Octatrack los toca a otra velocidad)");
        }
    }

    // project.work: el de fábrica, con el tempo, dónde estaba y los samples.
    let mut pf = ProjectFile::default();
    pf.settings.tempo.tempo = tempo.round().clamp(30.0, 300.0) as u32;
    let current = if current / PATTERNS < OT_BANKS { current } else { 0 };
    pf.states.bank = (current / PATTERNS) as u8;
    pf.states.pattern = (current % PATTERNS) as u8;
    pf.states.part = song.pat(current).part.min(3);
    pf.states.track_mute_mask = (0..TRACKS).fold(0, |m, t| m | (mutes[t] as u8) << t);
    pf.states.midi_track_mute_mask = (0..MIDI_TRACKS).fold(0, |m, t| m | (mutes[TRACKS + t] as u8) << t);
    let text = String::from_utf8_lossy(&pf.to_bytes().map_err(|e| format!("project.work: {e}"))?).into_owned();
    let mut samples = String::new();
    let mut markers = MarkersFile::default();
    for (kind, set) in [("FLEX", &flexes), ("STATIC", &statics)] {
        for (n, &i) in set.iter().enumerate() {
            let s = pool[i].as_ref().unwrap();
            let looped = s.whole_loop.is_some() || s.slices.iter().any(|x| x.2.is_some());
            let quant = match s.quant {
                QUANT_DIRECT => 255,
                QUANT_PATTERN => 0,
                q => q as i32 - 1,
            };
            let bpm = s.tempo.map_or(2880, |t| (t * 24.0).round().clamp(720.0, 7200.0) as u32);
            samples.push_str(&format!(
                "[SAMPLE]\r\nTYPE={kind}\r\nSLOT={:03}\r\nPATH={}\r\nBPMx24={bpm}\r\nTSMODE={}\r\nLOOPMODE={}\r\nGAIN=48\r\nTRIGQUANTIZATION={quant}\r\n[/SAMPLE]\r\n\r\n",
                n + 1,
                paths[&i],
                if s.tempo.is_some() { 2 } else { 0 },
                looped as u8,
            ));
            let m = if kind == "FLEX" { &mut markers.flex_slots[n] } else { &mut markers.static_slots[n] };
            let at = |x: f32| (x as f64 * s.frames as f64).round() as u32;
            m.trim_offset = 0;
            m.trim_end = s.frames as u32;
            m.loop_point = s.whole_loop.map_or(0, at);
            m.slice_count = s.slices.len().min(MAX_SLICES) as u32;
            for (k, x) in s.slices.iter().take(MAX_SLICES).enumerate() {
                m.slices[k].trim_start = at(x.0);
                m.slices[k].trim_end = at(x.1);
                m.slices[k].loop_start = x.2.map_or(ot_tools_io::slices::SLICE_LOOP_POINT_DISABLED, |l| at(x.0 + (x.1 - x.0) * l));
            }
        }
    }
    let text = match text.find("[SAMPLE]") {
        Some(at) => format!("{}{samples}{}", &text[..at], &text[at..]),
        None => format!("{text}{samples}"),
    };
    let write = |file: &str, bytes: Vec<u8>| {
        let path = project.join(file);
        std::fs::write(&path, bytes).map_err(|e| err(&path, &e))
    };
    // El Octatrack lee los nombres en Latin-1.
    let latin: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(c as u32).ok()).collect();
    if latin.is_none() {
        notes.add("nombres de samples con letras que el Octatrack no tiene");
    }
    write("project.work", latin.unwrap_or_else(|| text.into_bytes()))?;
    markers.update_checksum().map_err(|e| format!("markers.work: {e}"))?;
    write("markers.work", markers.to_bytes().map_err(|e| format!("markers.work: {e}"))?)?;
    for n in 1..=8 {
        write(&format!("arr{n:02}.work"), ArrangementFile::default().to_bytes().map_err(|e| format!("arr: {e}"))?)?;
    }

    let mut patterns = 0;
    for &b in &banks {
        let mut bank = BankFile::default();
        let mut outs: Vec<[TrackOut; TRACKS]> = Vec::new();
        for pi in 0..PARTS {
            let part = song.part(b * PARTS + pi);
            let mut ot = bank.parts_unsaved[pi];
            let mut ctxs = [TrackOut { is_static: false, slic: false, sides: [None; 2] }; TRACKS];
            for t in 0..TRACKS {
                notes.at(format!("{}/part {}/T{}", crate::file::bank_label(b), pi + 1, t + 1));
                let pt = &part.tracks[t];
                let v = |p: Param| pt.params[p as usize];
                let is_static = kinds[&(b * PARTS + pi, t)];
                let sides = sides_of(cat, &pt.fx, &mut notes);
                let slic = v(Param::Slic) > 0;
                ctxs[t] = TrackOut { is_static, slic, sides };
                let sample = sample_of(v(Param::Smpl));
                let inputs = (v(Param::InL), v(Param::InR));
                if sample.is_none() && inputs != (0, 0) {
                    ot.audio_track_machine_types[t] = THRU;
                    let m = &mut ot.audio_track_machine_params[t].thru_machine;
                    let pair = |first: u8| match inputs {
                        (l, r) if l == first && r == first + 1 => 1,
                        (l, _) if l == first => 2,
                        (l, r) if l == first + 1 || r == first + 1 => 3,
                        _ => 0,
                    };
                    (m.in_ab, m.in_cd) = (pair(1), pair(3));
                    if (m.in_ab, m.in_cd) == (0, 0) {
                        notes.add("entradas después de la 4 (el Octatrack tiene A, B, C y D)");
                    }
                } else {
                    ot.audio_track_machine_types[t] = if is_static { STATIC } else { FLEX };
                    // Sin sample: un slot que quede vacío en las dos listas.
                    ot.audio_track_machine_slots[t].static_slot_id = statics.len().min(127) as u8;
                    ot.audio_track_machine_slots[t].flex_slot_id = flexes.len().min(127) as u8;
                    if let Some(i) = sample {
                        if is_static {
                            ot.audio_track_machine_slots[t].static_slot_id = slot_of(&statics, i).unwrap_or(0);
                        } else {
                            ot.audio_track_machine_slots[t].flex_slot_id = slot_of(&flexes, i).unwrap_or(0);
                        }
                    }
                }
                let cents = (v(Param::Ptch) as i32 - 64) * 100 + v(Param::Fine) as i32 - 64;
                if cents.abs() > 1200 {
                    notes.add("PTCH a más de una octava (el Octatrack llega a ±12)");
                }
                let (len, time) = len_out(slic, v(Param::Len));
                let mode = v(Param::Mode);
                if mode == MODE_TAPE {
                    notes.add("pistas en modo TAPE (allá quedan sin estirar)");
                }
                let values = ot_tools_io::parts::AudioTrackMachineParamsValuesStd { ptch: pitch_out(v(Param::Ptch), v(Param::Fine)), strt: if slic { crate::ot::slice_out(v(Param::Slic)) } else { v(Param::Strt) }, len, rate: rate_dir(v(Param::Rate), v(Param::Dir)), rtrg: v(Param::Rtrg).min(127), rtim: v(Param::Rtim).min(127) };
                let setup = ot_tools_io::parts::AudioTrackMachineParamsSetupStd {
                    xloop: match (v(Param::Loop), v(Param::Dir)) {
                        (LOOP_OFF, _) => 0,
                        (LOOP_AUTO, _) => 1,
                        (_, 2) => 3,
                        _ => 2,
                    },
                    slic: slic as u8,
                    len: time as u8,
                    rate: !matches!(mode, MODE_PITCH | MODE_TAPE) as u8,
                    tstr: match mode {
                        MODE_PITCH | MODE_TAPE => 0,
                        MODE_BEAT => 3,
                        _ => 2,
                    },
                    tsns: 64,
                };
                ot.audio_track_machine_params[t].static_machine = values;
                ot.audio_track_machine_params[t].flex_machine = values;
                ot.audio_track_machine_setup[t].static_machine = setup;
                ot.audio_track_machine_setup[t].flex_machine = setup;
                if v(Param::Sus) > 0 {
                    notes.add("envolventes con SUS (el Octatrack no tiene sostén)");
                }
                let pv = &mut ot.audio_track_params_values[t];
                pv.amp.atk = v(Param::Atk).min(127);
                pv.amp.hold = v(Param::Hold).min(127);
                pv.amp.rel = v(Param::Dec).min(127);
                pv.amp.vol = vol_out(v(Param::Vol));
                pv.amp.bal = v(Param::Pan).min(127);
                pv.lfo = ot_tools_io::parts::LfoParamsValues { spd1: v(Param::Lfo1Spd), spd2: v(Param::Lfo2Spd), spd3: v(Param::Lfo3Spd), dep1: v(Param::Lfo1Dep), dep2: v(Param::Lfo2Dep), dep3: v(Param::Lfo3Dep) };
                let mut pmtr = [0u8; LFOS];
                #[allow(clippy::needless_range_loop)]
                for n in 0..LFOS {
                    let dest = v(Param::lfo(n, LFO_DEST));
                    match pmtr_audio(cat, &sides, slic, lfo_target(t, dest)) {
                        Some(p) => pmtr[n] = p,
                        None => {
                            if dest != 0 && v(Param::lfo(n, LFO_DEP)) > 0 {
                                notes.add("LFO con un destino sin equivalente (queda sin profundidad)");
                            }
                            match n {
                                0 => pv.lfo.dep1 = 0,
                                1 => pv.lfo.dep2 = 0,
                                _ => pv.lfo.dep3 = 0,
                            }
                        }
                    }
                }
                let ps = &mut ot.audio_track_params_setup[t];
                ps.lfo_setup_1 = ot_tools_io::parts::LfoParamsSetup1 { lfo1_pmtr: pmtr[0], lfo2_pmtr: pmtr[1], lfo3_pmtr: pmtr[2], lfo1_wave: v(Param::Lfo1Wave), lfo2_wave: v(Param::Lfo2Wave), lfo3_wave: v(Param::Lfo3Wave) };
                ps.lfo_setup_2 = ot_tools_io::parts::LfoParamsSetup2 { lfo1_mult: v(Param::Lfo1Mult), lfo2_mult: v(Param::Lfo2Mult), lfo3_mult: v(Param::Lfo3Mult), lfo1_trig: v(Param::Lfo1Trig), lfo2_trig: v(Param::Lfo2Trig), lfo3_trig: v(Param::Lfo3Trig) };
                for (k, side) in sides.iter().enumerate() {
                    let kind = side.map_or(0, |s| s.kind);
                    let (mut main, mut su) = fx_defaults(kind);
                    if let Some(s) = side {
                        for (i, x) in fx_out(cat, s, v, v).into_iter().enumerate() {
                            if x != NO_LOCK {
                                main[i] = x;
                            }
                        }
                        let knob = |id: &str| cat.get(s.plugin).and_then(|e| e.params.iter().position(|p| p.id == id)).filter(|&n| n < FX_PARAMS).map(|n| v(Param::fx(s.slot, n)));
                        match kind {
                            20 => (su[0], su[2]) = (knob("gvol").unwrap_or(0), knob("mono").unwrap_or(0)),
                            22 => (su[0], su[2]) = (knob("pre").unwrap_or(0), knob("mono").unwrap_or(0)),
                            // De las listas, el lugar en la lista.
                            16 => su[1] = ((knob("num").unwrap_or(0) as u32 * 4 + 63) / 127) as u8 + 1,
                            5 => {
                                su[0] = ((knob("phse").unwrap_or(0) as u32 * 3 + 63) / 127) as u8;
                                su[1] = (knob("ms").unwrap_or(0) >= 64) as u8;
                                (su[4], su[5]) = (knob("mg").unwrap_or(64), knob("sg").unwrap_or(64));
                            }
                            24 => su[0] = knob("rms").unwrap_or(0),
                            _ => {}
                        }
                        if matches!(kind, 20..=22) {
                            su[5] = (knob("send").unwrap_or(0) >= 64) as u8;
                        }
                    }
                    let values = ot_tools_io::parts::AudioTrackFxParamsValues { param_1: main[0], param_2: main[1], param_3: main[2], param_4: main[3], param_5: main[4], param_6: main[5] };
                    let setup = ot_tools_io::parts::AudioTrackFxParamsSetup { setting1: su[0], setting2: su[1], setting3: su[2], setting4: su[3], setting5: su[4], setting6: su[5] };
                    if k == 0 {
                        (ot.audio_track_fx1[t], pv.fx1, ps.fx1) = (kind, values, setup);
                    } else {
                        (ot.audio_track_fx2[t], pv.fx2, ps.fx2) = (kind, values, setup);
                    }
                }
                ot.audio_tracks_custom_lfo_designs[t].0 = pt.design.map(|x| x as u8);
                ot.audio_tracks_custom_lfos_interpolation_masks[t].0 = [(pt.design_interp >> 8) as u8, pt.design_interp as u8];
            }
            for t in 0..MIDI_TRACKS {
                let track = TRACKS + t;
                let pt = &part.tracks[track];
                let v = |p: Param| pt.params[p as usize];
                let (mv, ms) = (&mut ot.midi_track_params_values[t], &mut ot.midi_track_params_setup[t]);
                ms.note.chan = v(Param::Chan).min(16);
                ms.note.bank = program_out(v(Param::Bank));
                ms.note.prog = program_out(v(Param::Prog));
                ms.note.sbank = program_out(v(Param::Sbnk));
                mv.midi = ot_tools_io::parts::MidiTrackMidiParamsValues { note: v(Param::Note), vel: v(Param::Vel), len: v(Param::MLen), not2: v(Param::Not2), not3: v(Param::Not3), not4: v(Param::Not4) };
                mv.arp = ot_tools_io::parts::MidiTrackArpParamsValues {
                    tran: v(Param::Tran),
                    leg: v(Param::Leg),
                    mode: if v(Param::Arp) == 0 { 0 } else { v(Param::ArpMode) + 1 },
                    spd: v(Param::ArpSpd).saturating_sub(1),
                    rnge: v(Param::ArpRnge).saturating_sub(1),
                    nlen: v(Param::ArpNlen),
                };
                ms.arp.len = v(Param::ArpLen).saturating_sub(1);
                // Las doce escalas son de octamax: el sistema de fábrica sólo
                // conoce mayor y menor.
                if !octamax && v(Param::Key) > 0 && v(Param::Scal) > 1 {
                    notes.add("escalas que no son mayor ni menor (necesitan octamax; quedan en menor)");
                }
                ms.arp.key = key_out(v(Param::Key), v(Param::Scal), octamax);
                (ms.ctrl1.cc1, ms.ctrl1.cc2) = (v(Param::Cc1N), v(Param::Cc2N));
                (mv.ctrl1.cc1, mv.ctrl1.cc2) = (v(Param::Cc1V), v(Param::Cc2V));
                mv.lfo = ot_tools_io::parts::LfoParamsValues { spd1: v(Param::Lfo1Spd), spd2: v(Param::Lfo2Spd), spd3: v(Param::Lfo3Spd), dep1: v(Param::Lfo1Dep), dep2: v(Param::Lfo2Dep), dep3: v(Param::Lfo3Dep) };
                let mut pmtr = [0u8; LFOS];
                #[allow(clippy::needless_range_loop)]
                for n in 0..LFOS {
                    match pmtr_midi(lfo_target(track, v(Param::lfo(n, LFO_DEST)))) {
                        Some(p) => pmtr[n] = p,
                        None => match n {
                            0 => mv.lfo.dep1 = 0,
                            1 => mv.lfo.dep2 = 0,
                            _ => mv.lfo.dep3 = 0,
                        },
                    }
                }
                ms.lfo1 = ot_tools_io::parts::LfoParamsSetup1 { lfo1_pmtr: pmtr[0], lfo2_pmtr: pmtr[1], lfo3_pmtr: pmtr[2], lfo1_wave: v(Param::Lfo1Wave), lfo2_wave: v(Param::Lfo2Wave), lfo3_wave: v(Param::Lfo3Wave) };
                ms.lfo2 = ot_tools_io::parts::LfoParamsSetup2 { lfo1_mult: v(Param::Lfo1Mult), lfo2_mult: v(Param::Lfo2Mult), lfo3_mult: v(Param::Lfo3Mult), lfo1_trig: v(Param::Lfo1Trig), lfo2_trig: v(Param::Lfo2Trig), lfo3_trig: v(Param::Lfo3Trig) };
                ot.midi_tracks_custom_lfos[t].0 = pt.design.map(|x| x as u8);
                ot.midi_tracks_custom_lfos_interpolation_masks[t].0 = [(pt.design_interp >> 8) as u8, pt.design_interp as u8];
                ot.midi_tracks_arp_seqs[t].0 = pt.arp.map(|x| x as u8);
                let on = !pt.arp_off;
                (ot.midi_tracks_arp_mute_masks[t * 2], ot.midi_tracks_arp_mute_masks[t * 2 + 1]) = (on as u8, (on >> 8) as u8);
            }
            for s in 0..SCENES {
                for t in 0..TRACKS {
                    let locks = &part.scenes[s][t];
                    if locks.iter().all(|&x| x == NO_LOCK) {
                        continue;
                    }
                    let [machine, lfo, amp, fx1, fx2] = audio_out(cat, &part.tracks[t], &ctxs[t], locks, &mut notes);
                    let sp = &mut ot.scenes[s][t];
                    sp.machine = ot_tools_io::parts::AudioTrackSceneLockPlayback { param1: machine[0], param2: machine[1], param3: machine[2], param4: machine[3], param5: machine[4], param6: machine[5] };
                    sp.lfo = ot_tools_io::parts::LfoParamsValues { spd1: lfo[0], spd2: lfo[1], spd3: lfo[2], dep1: lfo[3], dep2: lfo[4], dep3: lfo[5] };
                    (sp.amp.atk, sp.amp.hold, sp.amp.rel, sp.amp.vol, sp.amp.bal) = (amp[0], amp[1], amp[2], amp[3], amp[4]);
                    sp.fx1 = ot_tools_io::parts::AudioTrackFxParamsValues { param_1: fx1[0], param_2: fx1[1], param_3: fx1[2], param_4: fx1[3], param_5: fx1[4], param_6: fx1[5] };
                    sp.fx2 = ot_tools_io::parts::AudioTrackFxParamsValues { param_1: fx2[0], param_2: fx2[1], param_3: fx2[2], param_4: fx2[3], param_5: fx2[4], param_6: fx2[5] };
                }
                if part.scenes[s][TRACKS..].iter().any(|l| l.iter().any(|&x| x != NO_LOCK)) {
                    notes.add("scenes sobre pistas MIDI (allá las scenes son de las de audio)");
                }
            }
            ot.active_scenes.scene_a = part.scene_a.min(15);
            ot.active_scenes.scene_b = part.scene_b.min(15);
            bank.parts_unsaved[pi] = ot;
            bank.parts_saved[pi] = ot;
            outs.push(ctxs);
        }

        for pi in 0..PATTERNS {
            let id = b * PATTERNS + pi;
            if song.patterns[id].is_none() {
                continue;
            }
            patterns += 1;
            let p = song.pat(id);
            let part = (p.part as usize).min(PARTS - 1);
            let tele_part = song.part(b * PARTS + part);
            let ot = &mut bank.patterns[pi];
            // Ver `pattern_part`: el byte de la part no es el que la biblioteca dice.
            ot.chain_behaviour.use_project_setting = part as u8;
            let scale = |speed: u8| 6 - speed.min(6);
            let short = |len: usize, notes: &mut Notes| {
                if len > OT_STEPS {
                    notes.add("pistas de más de 64 pasos (se cortan en el 64)");
                }
                len.clamp(1, OT_STEPS) as u8
            };
            if p.per_track {
                ot.scale.scale_mode = 1;
                (ot.scale.master_len_per_track, ot.scale.master_len_per_track_multiplier) = match p.length {
                    0 => (255, 255),
                    n => ((n % 256) as u8, (n / 256) as u8),
                };
                ot.scale.master_scale_per_track = scale(p.speed);
            } else {
                ot.scale.scale_mode = 0;
                ot.scale.master_len = short(p.length as usize, &mut notes);
                ot.scale.master_scale = scale(p.speed);
            }
            let mut quiet = Notes::default();
            for t in 0..ALL_TRACKS {
                let seq = &p.tracks[t];
                notes.at(format!("{}/{}{}", crate::file::pattern_label(id), if is_midi(t) { "M" } else { "T" }, if is_midi(t) { t - TRACKS + 1 } else { t + 1 }));
                let len = short(seq.length as usize, if p.per_track { &mut notes } else { &mut quiet });
                let speed = scale(seq.speed);
                let midi = is_midi(t);
                let mut masks = [[0u8; 8]; 3];
                for step in 0..OT_STEPS {
                    let trig = &seq.trigs[step];
                    if !trig.on && !trig.has_locks() {
                        continue;
                    }
                    // Un paso con locks y sin disparo es un trig de sólo locks.
                    masks[if trig.on { 0 } else { 2 }][mask_byte(step)] |= 1 << (step % 8);
                    let cond = trig.locks[Param::Cond as usize];
                    let micro = trig.locks[Param::Micr as usize];
                    let (count, half) = if micro == NO_LOCK { (0, 0) } else { micro_bytes((micro as i32 - 64) as i8) };
                    let extras = (count, half | if cond == NO_LOCK { 0 } else { cond.min(COND_MAX) });
                    if midi {
                        let [note, lfo, arp, cc1, _] = midi_out(&trig.locks);
                        let tr = &mut ot.midi_track_trigs[t - TRACKS];
                        (tr.trig_offsets_repeats_conditions[step].count, tr.trig_offsets_repeats_conditions[step].condition) = extras;
                        let l = &mut tr.plocks[step];
                        l.midi = ot_tools_io::parts::MidiTrackMidiParamsValues { note: note[0], vel: note[1], len: note[2], not2: note[3], not3: note[4], not4: note[5] };
                        l.lfo = ot_tools_io::parts::LfoParamsValues { spd1: lfo[0], spd2: lfo[1], spd3: lfo[2], dep1: lfo[3], dep2: lfo[4], dep3: lfo[5] };
                        l.arp = ot_tools_io::parts::MidiTrackArpParamsValues { tran: arp[0], leg: arp[1], mode: arp[2], spd: arp[3], rnge: arp[4], nlen: arp[5] };
                        (l.ctrl1.cc1, l.ctrl1.cc2) = (cc1[2], cc1[3]);
                    } else {
                        let ctx = &outs[part][t];
                        let [machine, lfo, amp, fx1, fx2] = audio_out(cat, &tele_part.tracks[t], ctx, &trig.locks, &mut notes);
                        let tr = &mut ot.audio_track_trigs[t];
                        (tr.trig_offsets_repeats_conditions[step].count, tr.trig_offsets_repeats_conditions[step].condition) = extras;
                        let l = &mut tr.plocks[step];
                        (l.machine.param1, l.machine.param2, l.machine.param3, l.machine.param4, l.machine.param5, l.machine.param6) = (machine[0], machine[1], machine[2], machine[3], machine[4], machine[5]);
                        l.lfo = ot_tools_io::parts::LfoParamsValues { spd1: lfo[0], spd2: lfo[1], spd3: lfo[2], dep1: lfo[3], dep2: lfo[4], dep3: lfo[5] };
                        (l.amp.atk, l.amp.hold, l.amp.rel, l.amp.vol, l.amp.bal) = (amp[0], amp[1], amp[2], amp[3], amp[4]);
                        l.fx1 = ot_tools_io::parts::AudioTrackFxParamsValues { param_1: fx1[0], param_2: fx1[1], param_3: fx1[2], param_4: fx1[3], param_5: fx1[4], param_6: fx1[5] };
                        l.fx2 = ot_tools_io::parts::AudioTrackFxParamsValues { param_1: fx2[0], param_2: fx2[1], param_3: fx2[2], param_4: fx2[3], param_5: fx2[4], param_6: fx2[5] };
                        if let Some(i) = sample_of(trig.locks[Param::Smpl as usize]) {
                            match (ctx.is_static, slot_of(if ctx.is_static { &statics } else { &flexes }, i)) {
                                (true, Some(n)) => l.static_slot_id = n,
                                (false, Some(n)) => l.flex_slot_id = n,
                                _ => {}
                            }
                        }
                    }
                }
                if midi {
                    let tr = &mut ot.midi_track_trigs[t - TRACKS];
                    (tr.trig_masks.trigger, tr.trig_masks.plock) = (ot_tools_io::types::Tracks::new(masks[0]), ot_tools_io::types::Tracks::new(masks[2]));
                    (tr.scale_per_track_mode.per_track_len, tr.scale_per_track_mode.per_track_scale) = (len, speed);
                } else {
                    let tr = &mut ot.audio_track_trigs[t];
                    (tr.trig_masks.trigger, tr.trig_masks.plock) = (ot_tools_io::types::Tracks::new(masks[0]), ot_tools_io::types::Tracks::new(masks[2]));
                    (tr.scale_per_track_mode.per_track_len, tr.scale_per_track_mode.per_track_scale) = (len, speed);
                }
            }
        }
        notes.at("");
        bank.update_checksum().map_err(|e| format!("bank{:02}.work: {e}", b + 1))?;
        write(&format!("bank{:02}.work", b + 1), bank.to_bytes().map_err(|e| format!("bank{:02}.work: {e}", b + 1))?)?;
    }
    let notes = notes.list();
    Ok(Exported { project, samples: statics.len() + flexes.len(), copied, patterns, notes })
}
