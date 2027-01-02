//! Un banco suelto: sus 16 patterns, sus 4 parts y los samples que usan,
//! para llevarlo a una carpeta y traerlo a otro proyecto. El archivo es el
//! mismo del proyecto, con ese banco solo en el lugar del primero.

use crate::file::Song;
use crate::model::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) const EXT: &str = "telebank";

/// El archivo de banco que hay en una carpeta (el primero, por nombre).
pub(crate) fn bank_file(dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> =
        std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXT))).collect();
    found.sort();
    found.into_iter().next()
}

/// Sin patterns, sin parts propias y sin nombre.
pub(crate) fn is_empty(song: &Song, bank: usize) -> bool {
    song.patterns[bank * PATTERNS..][..PATTERNS].iter().all(Option::is_none) && song.parts[bank * PARTS..][..PARTS].iter().all(Option::is_none) && song.bank_names[bank].is_empty()
}

/// Los lugares del pool que nombra un banco: en sus parts, sus scenes y
/// los locks de sus trigs.
pub(crate) fn used(song: &Song, bank: usize) -> BTreeSet<u8> {
    let mut out = BTreeSet::new();
    song.parts[bank * PARTS..][..PARTS].iter().flatten().for_each(|p| used_in_part(p, &mut out));
    song.patterns[bank * PATTERNS..][..PATTERNS].iter().flatten().for_each(|p| used_in_pattern(p, &mut out));
    out
}

pub(crate) fn used_in_part(part: &Part, out: &mut BTreeSet<u8>) {
    let smpl = Param::Smpl as usize;
    for t in 0..TRACKS {
        out.insert(part.tracks[t].params[smpl]);
        out.extend(part.scenes.iter().map(|s| s[t][smpl]));
    }
    out.remove(&NO_SAMPLE);
    out.remove(&NO_LOCK);
}

pub(crate) fn used_in_pattern(pattern: &Pattern, out: &mut BTreeSet<u8>) {
    for track in &pattern.tracks[..TRACKS] {
        out.extend(track.trigs.iter().map(|trig| trig.locks[Param::Smpl as usize]));
    }
    out.remove(&NO_SAMPLE);
    out.remove(&NO_LOCK);
}

/// Cambia cada sample que nombra el banco por el que diga `to`.
pub(crate) fn remap(song: &mut Song, bank: usize, to: &dyn Fn(u8) -> u8) {
    for part in song.parts[bank * PARTS..][..PARTS].iter_mut().flatten() {
        remap_part(Arc::make_mut(part), to);
    }
    for pattern in song.patterns[bank * PATTERNS..][..PATTERNS].iter_mut().flatten() {
        // Sólo se copia el pattern que de verdad nombra un sample.
        if (0..TRACKS).any(|t| pattern.tracks[t].trigs.iter().any(|trig| trig.locks[Param::Smpl as usize] != NO_LOCK)) {
            remap_pattern(Arc::make_mut(pattern), to);
        }
    }
}

fn remap_lock(v: &mut u8, to: &dyn Fn(u8) -> u8) {
    if *v != NO_LOCK {
        *v = to(*v);
    }
}

pub(crate) fn remap_part(part: &mut Part, to: &dyn Fn(u8) -> u8) {
    let smpl = Param::Smpl as usize;
    for t in 0..TRACKS {
        let v = &mut part.tracks[t].params[smpl];
        if *v != NO_SAMPLE {
            *v = to(*v);
        }
        part.scenes.iter_mut().for_each(|s| remap_lock(&mut s[t][smpl], to));
    }
}

pub(crate) fn remap_pattern(pattern: &mut Pattern, to: &dyn Fn(u8) -> u8) {
    for track in &mut pattern.tracks[..TRACKS] {
        track.trigs.iter_mut().for_each(|trig| remap_lock(&mut trig.locks[Param::Smpl as usize], to));
    }
}

/// Copia el banco `from` de `source` al lugar `to` de `song`.
pub(crate) fn copy(song: &mut Song, to: usize, source: &Song, from: usize) {
    for i in 0..PATTERNS {
        song.patterns[to * PATTERNS + i] = source.patterns[from * PATTERNS + i].clone();
        song.names[to * PATTERNS + i] = source.names[from * PATTERNS + i].clone();
        song.colors[to * PATTERNS + i] = source.colors[from * PATTERNS + i];
    }
    for i in 0..PARTS {
        song.parts[to * PARTS + i] = source.parts[from * PARTS + i].clone();
    }
    song.bank_names[to] = source.bank_names[from].clone();
}

/// Dónde queda el banco `b` cuando el `from` pasa al lugar `to` y los del
/// medio se corren uno.
pub(crate) fn moved(b: usize, from: usize, to: usize) -> usize {
    match b {
        b if b == from => to,
        b if from < b && b <= to => b - 1,
        b if to <= b && b < from => b + 1,
        b => b,
    }
}

/// Lleva el tramo del banco `from` al lugar `to` en una lista con `each`
/// elementos por banco; los del medio se corren.
pub(crate) fn shift<T>(list: &mut [T], each: usize, from: usize, to: usize) {
    if from < to {
        list[from * each..(to + 1) * each].rotate_left(each);
    } else {
        list[to * each..(from + 1) * each].rotate_right(each);
    }
}

/// Deja un banco como recién hecho.
pub(crate) fn clear(song: &mut Song, bank: usize) {
    song.patterns[bank * PATTERNS..][..PATTERNS].fill(None);
    song.names[bank * PATTERNS..][..PATTERNS].fill(String::new());
    song.colors[bank * PATTERNS..][..PATTERNS].fill(0);
    song.parts[bank * PARTS..][..PARTS].fill(None);
    song.bank_names[bank].clear();
}

/// Una canción con ese banco solo, en el lugar del primero.
pub(crate) fn alone(song: &Song, bank: usize) -> Song {
    let mut out = song.clone();
    for b in 0..MAX_BANKS {
        clear(&mut out, b);
    }
    copy(&mut out, 0, song, bank);
    out.banks = 1;
    out.chain.clear();
    out.chain_on = false;
    out
}

/// Nombre de carpeta y de archivo para un banco.
pub(crate) fn folder_name(song: &Song, bank: usize) -> String {
    let clean: String = song.bank_names[bank].trim().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    if clean.trim_matches('-').is_empty() { format!("bank-{}", crate::file::bank_label(bank)) } else { clean }
}
