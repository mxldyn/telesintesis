//! Formato de archivo de telefemme: TOML con los patterns que no son el de
//! fábrica y, de cada pista, lo que difiere de un sonido en blanco. Todo lo
//! que se numera empieza en 1.

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// El formato de ahora. El primer telefemme no llevaba número, y en el 2 los
/// tiempos tenían otra escala (ver `old`).
pub(crate) const FORMAT: u8 = 3;

type ParamMap = BTreeMap<String, u8>;

fn is_default<T: Default + PartialEq>(x: &T) -> bool {
    *x == T::default()
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TelefemmeFile {
    pub format: u8,
    /// El pattern que estaba elegido.
    #[serde(default, skip_serializing_if = "is_default")]
    pub current: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mutes: Vec<u8>,
    /// El canal MIDI de cada pista, de 1 a 16 (0 = ninguno). Vacío: cada una el de su número.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<u8>,
    /// Las perillas de la miniatura, de cuando (hasta la 0.1.3) valían para
    /// todos los patterns. Ya no se escribe.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<MacroFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<PatternFile>,
}

/// Una perilla de la miniatura (1..8), la pista (1..16) y el parámetro que mueve.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct MacroFile {
    pub knob: u8,
    pub track: u8,
    pub param: String,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PatternFile {
    pub pattern: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<u8>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub per_track: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub change: u8,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sends: ParamMap,
    /// A qué está asignada cada perilla de la miniatura.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<MacroFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TrackFile {
    pub track: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<u8>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: ParamMap,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trigs: Vec<TrigFile>,
}

/// Un paso con algo: con notas, o sólo con valores fijados.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TrigFile {
    pub step: u8,
    /// Nota, velocity, largo y microtiming; -1 = lo que diga la pista.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<[i16; 4]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locks: ParamMap,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PresetFile {
    /// Sin número, es de cuando los proyectos eran formato 2.
    #[serde(default)]
    pub format: u8,
    #[serde(default)]
    pub preset: Vec<PresetEntry>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PresetEntry {
    pub name: String,
    #[serde(default)]
    pub params: ParamMap,
}

/// De 1.. a 0.., si entra.
pub(crate) fn index(v: u8, max: usize, what: &str) -> Result<usize, String> {
    match v as usize {
        i @ 1.. if i <= max => Ok(i - 1),
        _ => Err(format!("{what} fuera de rango: {v} (1..{max})")),
    }
}

/// Lo que difiere de un sonido en blanco.
pub(crate) fn params_of(values: &Values) -> ParamMap {
    let blank = default_patch();
    ALL_PARAMS.into_iter().filter(|&p| values[p as usize] != blank[p as usize]).map(|p| (p.key().to_string(), values[p as usize])).collect()
}

pub(crate) fn read_params(map: &ParamMap, warnings: &mut Vec<String>) -> Values {
    let mut v = default_patch();
    apply(map, &mut v, warnings);
    v
}

fn apply(map: &ParamMap, into: &mut Values, warnings: &mut Vec<String>) {
    for (k, &v) in map {
        match Param::from_key(k) {
            Some(p) => into[p as usize] = p.clamp(v as i32),
            None => warnings.push(format!("parámetro desconocido: {k}")),
        }
    }
}

fn trig_file(step: usize, t: &Trig) -> TrigFile {
    let raw = |v: u8| if v == NO_LOCK { -1 } else { v as i16 };
    TrigFile {
        step: step as u8 + 1,
        notes: t.notes().iter().map(|n| [raw(n.note), raw(n.vel), raw(n.len), n.micro as i16]).collect(),
        locks: ALL_PARAMS.into_iter().filter(|&p| t.locks[p as usize] != NO_LOCK).map(|p| (p.key().to_string(), t.locks[p as usize])).collect(),
    }
}

fn read_trig(f: &TrigFile, warnings: &mut Vec<String>) -> Trig {
    let mut t = Trig { kind: TrigKind::Lock, ..Trig::default() };
    for &[note, vel, len, micro] in f.notes.iter().take(NOTES) {
        let value = |v: i16, max: u8| if v < 0 { NO_LOCK } else { v.min(max as i16) as u8 };
        t.add(NoteEv { note: value(note, 127), vel: value(vel, 127), len: value(len, LEN_INF), micro: micro.clamp(-MICRO_MAX as i16, MICRO_MAX as i16) as i8 });
    }
    apply(&f.locks, &mut t.locks, warnings);
    t
}

fn track_file(i: usize, t: &Track) -> TrackFile {
    let blank = Track::default();
    let differs = |a: u8, b: u8| (a != b).then_some(a);
    TrackFile {
        track: i as u8 + 1,
        name: t.name.as_str().into(),
        level: differs(t.level, blank.level),
        length: differs(t.length, blank.length),
        speed: differs(t.speed, blank.speed),
        params: params_of(&t.values),
        trigs: t.trigs.iter().enumerate().filter(|(_, t)| t.kind != TrigKind::Off).map(|(s, t)| trig_file(s, t)).collect(),
    }
}

pub(crate) fn to_file(patterns: &[Arc<Pattern>], current: usize, mutes: &[bool; TRACKS], channels: &Channels) -> TelefemmeFile {
    let fresh = crate::presets::default_pattern();
    let blank = (Track::default(), Pattern::default());
    TelefemmeFile {
        format: FORMAT,
        current: if current == 0 { 0 } else { current as u8 + 1 },
        mutes: (0..TRACKS).filter(|&t| mutes[t]).map(|t| t as u8 + 1).collect(),
        channels: if *channels == default_channels() { Vec::new() } else { channels.to_vec() },
        macros: Vec::new(),
        patterns: patterns
            .iter()
            .enumerate()
            .filter(|(_, p)| ***p != fresh)
            .map(|(i, p)| PatternFile {
                pattern: i as u8 + 1,
                name: p.name.as_str().into(),
                length: (p.length != blank.1.length).then_some(p.length),
                speed: (p.speed != blank.1.speed).then_some(p.speed),
                per_track: p.per_track,
                change: p.change,
                sends: ALL_SENDS.into_iter().filter(|s| p.sends[*s as usize] != s.default_value()).map(|s| (s.key().to_string(), p.sends[s as usize])).collect(),
                macros: p.macros.iter().enumerate().filter_map(|(k, m)| m.map(|(track, p)| MacroFile { knob: k as u8 + 1, track: track as u8 + 1, param: p.key().into() })).collect(),
                tracks: p.tracks.iter().enumerate().filter(|(_, t)| ***t != blank.0).map(|(i, t)| track_file(i, t)).collect(),
            })
            .collect(),
    }
}

#[derive(Debug)]
pub(crate) struct Loaded {
    /// Siempre `PATTERNS`.
    pub patterns: Vec<Arc<Pattern>>,
    pub mutes: [bool; TRACKS],
    pub channels: Channels,
    pub warnings: Vec<String>,
}

fn read_macros(list: &[MacroFile], warnings: &mut Vec<String>) -> Result<Macros, String> {
    let mut macros: Macros = [None; MACROS];
    for m in list {
        let (knob, track) = (index(m.knob, MACROS, "perilla")?, index(m.track, TRACKS, "pista")?);
        match Param::from_key(&m.param) {
            Some(p) => macros[knob] = Some((track, p)),
            None => warnings.push(format!("parámetro desconocido: {}", m.param)),
        }
    }
    Ok(macros)
}

pub(crate) fn from_file(f: &TelefemmeFile) -> Result<Loaded, String> {
    if f.format > FORMAT {
        return Err(format!("el proyecto es de una versión más nueva (formato {})", f.format));
    }
    let mut warnings = Vec::new();
    let mut patterns = crate::presets::blank_patterns();
    // Las que valían para todos van a cada pattern con algo y al elegido; los
    // vacíos quedan libres, para no escribir los 128.
    let shared = read_macros(&f.macros, &mut warnings)?;
    if shared != [None; MACROS] {
        let current = (f.current as usize).saturating_sub(1).min(PATTERNS - 1);
        patterns[current] = Arc::new(Pattern { macros: shared, ..crate::presets::default_pattern() });
    }
    for pf in &f.patterns {
        let mut p = Pattern { name: Name::new(&pf.name), per_track: pf.per_track, change: pf.change.min(CHANGES.len() as u8 - 1), ..Pattern::default() };
        p.length = pf.length.unwrap_or(p.length).min(STEPS as u8);
        p.speed = pf.speed.unwrap_or(p.speed).min(SPEEDS.len() as u8 - 1);
        for (k, &v) in &pf.sends {
            match ALL_SENDS.into_iter().find(|s| s.key() == k) {
                Some(s) => p.sends[s as usize] = v.min(127),
                None => warnings.push(format!("parámetro desconocido: {k}")),
            }
        }
        p.macros = if pf.macros.is_empty() { shared } else { read_macros(&pf.macros, &mut warnings)? };
        if f.format < 3 {
            crate::old::resend(&mut p.sends);
        }
        for tf in &pf.tracks {
            let mut t = Track { name: Name::new(&tf.name), values: read_params(&tf.params, &mut warnings), ..Track::default() };
            t.level = tf.level.unwrap_or(t.level).min(127);
            t.length = tf.length.unwrap_or(t.length).clamp(1, STEPS as u8);
            t.speed = tf.speed.unwrap_or(t.speed).min(SPEEDS.len() as u8 - 1);
            for trig in &tf.trigs {
                t.trigs[index(trig.step, STEPS, "paso")?] = read_trig(trig, &mut warnings);
            }
            if f.format < 3 {
                let mut locks: Vec<&mut Values> = t.trigs.iter_mut().map(|t| &mut t.locks).collect();
                crate::old::retime(&mut t.values, &mut locks);
            }
            p.tracks[index(tf.track, TRACKS, "pista")?] = Arc::new(t);
        }
        patterns[index(pf.pattern, PATTERNS, "pattern")?] = Arc::new(p);
    }
    let mut mutes = [false; TRACKS];
    for &m in &f.mutes {
        mutes[index(m, TRACKS, "mute")?] = true;
    }
    let mut channels = default_channels();
    for (to, &c) in channels.iter_mut().zip(&f.channels) {
        *to = c.min(CHANNELS);
    }
    Ok(Loaded { patterns, mutes, channels, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_survives_the_file() {
        let fresh = Arc::new(crate::presets::default_pattern());
        let mut patterns = vec![Arc::clone(&fresh); PATTERNS];
        let mut p = (*fresh).clone();
        (p.name, p.length, p.speed, p.per_track, p.change) = (Name::new("intro"), 0, 6, true, 3);
        p.sends[Send::RevDec as usize] = 3;
        let mut t = Track { name: Name::new("mío"), level: 12, length: 128, speed: 0, ..Track::default() };
        t.values[Param::Algo as usize] = 5;
        t.trigs[127] = Trig::note(NoteEv { note: 70, vel: 1, len: LEN_INF, micro: -23 });
        t.trigs[127].add(NoteEv::new(0));
        t.trigs[127].locks[Param::Freq as usize] = 0;
        t.trigs[3] = Trig { kind: TrigKind::Lock, ..Trig::default() };
        p.tracks[15] = Arc::new(t);
        p.tracks[2] = Arc::new(Track::default());
        (p.macros[0], p.macros[7]) = (Some((15, Param::Freq)), Some((0, Param::LevA)));
        patterns[127] = Arc::new(p);
        let mut mutes = [false; TRACKS];
        mutes[11] = true;
        let mut channels = default_channels();
        (channels[0], channels[3]) = (11, 0);
        let text = toml::to_string(&to_file(&patterns, 127, &mutes, &channels)).unwrap();
        let file: TelefemmeFile = toml::from_str(&text).unwrap();
        assert_eq!(file.current, 128);
        let l = from_file(&file).unwrap();
        assert!(l.patterns == patterns && l.mutes == mutes && l.channels == channels && l.warnings.is_empty(), "{text}");
    }

    #[test]
    fn the_knobs_that_were_for_every_pattern_go_to_the_ones_in_use() {
        let old = "format = 3\ncurrent = 5\nmacros = [{ knob = 2, track = 3, param = \"freq\" }]\n[[patterns]]\npattern = 1\nname = \"a\"\n";
        let l = from_file(&toml::from_str(old).unwrap()).unwrap();
        let mut want: Macros = [None; MACROS];
        want[1] = Some((2, Param::Freq));
        assert_eq!((l.patterns[0].macros, l.patterns[4].macros, l.patterns[1].macros), (want, want, [None; MACROS]));
        let again = to_file(&l.patterns, 4, &l.mutes, &l.channels);
        assert!(again.macros.is_empty() && again.patterns.len() == 2);
        assert!(from_file(&again).unwrap().patterns == l.patterns);
    }

    #[test]
    fn a_new_machine_writes_almost_nothing() {
        let patterns = crate::presets::blank_patterns();
        assert_eq!(toml::to_string(&to_file(&patterns, 0, &[false; TRACKS], &default_channels())).unwrap().trim(), "format = 3");
    }

    #[test]
    fn what_it_does_not_know_is_reported_and_bad_numbers_are_errors() {
        let read = |s: &str| from_file(&toml::from_str(s).unwrap());
        let l = read("format = 2\npatterns = [{pattern = 1, tracks = [{track = 1, params = {zzz = 3, algo = 200}}]}]").unwrap();
        assert_eq!(l.warnings.len(), 1);
        assert_eq!(l.patterns[0].tracks[0].values[Param::Algo as usize], ALGORITHMS - 1);
        assert!(read("format = 2\npatterns = [{pattern = 129}]").is_err());
        assert!(read("format = 9").is_err());
    }
}
