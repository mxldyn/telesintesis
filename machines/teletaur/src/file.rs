//! Formato de archivo de teletaur: TOML con los patterns que no son el de
//! fábrica y, de cada uno, lo que difiere de un sonido en blanco. Todo lo que
//! se numera empieza en 1.

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// El formato de ahora. El primer teletaur no llevaba número (ver `old`).
pub(crate) const FORMAT: u8 = 2;

type ParamMap = BTreeMap<String, u8>;

fn is_default<T: Default + PartialEq>(x: &T) -> bool {
    *x == T::default()
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TeletaurFile {
    pub format: u8,
    /// El pattern que estaba elegido.
    #[serde(default, skip_serializing_if = "is_default")]
    pub current: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub mute: bool,
    /// El canal MIDI, de 1 a 16 (0 = ninguno).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<u8>,
    /// Las entradas que van al filtro: izquierda y derecha, desde 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<[u8; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<PatternFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PatternFile {
    pub pattern: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// El preset del que salió el sonido.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sound: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swing: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<u8>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub change: u8,
    /// Qué mueve cada perilla de la miniatura (`""` = nada). Sin la lista, lo
    /// de fábrica.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macros: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: ParamMap,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<StepFile>,
}

/// Un paso con algo: una nota, o sólo valores fijados.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct StepFile {
    pub step: u8,
    /// Nota, fuerza, largo y microtiming. Sin nota, el paso sólo fija valores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<[i16; 4]>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub accent: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub slide: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locks: ParamMap,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PresetFile {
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
fn index(v: u8, max: usize, what: &str) -> Result<usize, String> {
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

fn step_file(step: usize, t: &Trig) -> StepFile {
    StepFile {
        step: step as u8 + 1,
        note: t.is_note().then_some([t.note as i16, t.vel as i16, t.len as i16, t.micro as i16]),
        accent: t.accent,
        slide: t.slide,
        locks: ALL_PARAMS.into_iter().filter(|&p| t.locks[p as usize] != NO_LOCK).map(|p| (p.key().to_string(), t.locks[p as usize])).collect(),
    }
}

fn read_step(f: &StepFile, warnings: &mut Vec<String>) -> Trig {
    let mut t = Trig { kind: TrigKind::Lock, ..Trig::default() };
    if let Some([note, vel, len, micro]) = f.note {
        let fit = |v: i16, low: i16, max: i16| v.clamp(low, max);
        t = Trig {
            kind: TrigKind::Note,
            note: fit(note, 0, 127) as u8,
            vel: fit(vel, 1, 127) as u8,
            len: fit(len, 1, LEN_INF as i16) as u8,
            micro: fit(micro, -MICRO_MAX as i16, MICRO_MAX as i16) as i8,
            accent: f.accent,
            slide: f.slide,
            locks: EMPTY_LOCKS,
        };
    }
    apply(&f.locks, &mut t.locks, warnings);
    t
}

/// Lo que es de la máquina y no de un pattern.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Settings {
    pub current: usize,
    pub mute: bool,
    pub channel: u8,
    pub input: (u8, u8),
}

impl Default for Settings {
    fn default() -> Self {
        Self { current: 0, mute: false, channel: DEFAULT_CHANNEL, input: (0, 0) }
    }
}

pub(crate) fn to_file(patterns: &[Arc<Pattern>], s: &Settings) -> TeletaurFile {
    let fresh = crate::presets::default_pattern();
    let blank = Pattern::default();
    let differs = |a: u8, b: u8| (a != b).then_some(a);
    TeletaurFile {
        format: FORMAT,
        current: if s.current == 0 { 0 } else { s.current as u8 + 1 },
        mute: s.mute,
        channel: differs(s.channel, DEFAULT_CHANNEL),
        input: (s.input != (0, 0)).then_some([s.input.0, s.input.1]),
        patterns: patterns
            .iter()
            .enumerate()
            .filter(|(_, p)| ***p != fresh)
            .map(|(i, p)| PatternFile {
                pattern: i as u8 + 1,
                name: p.name.as_str().into(),
                sound: if p.sound == blank.sound { String::new() } else { p.sound.as_str().into() },
                length: differs(p.length, blank.length),
                speed: differs(p.speed, blank.speed),
                swing: differs(p.swing, blank.swing),
                accent: differs(p.accent, blank.accent),
                change: p.change,
                macros: (p.macros != DEFAULT_MACROS).then(|| p.macros.iter().map(|m| m.map_or("", Param::key).to_string()).collect()),
                params: params_of(&p.values),
                steps: p.trigs.iter().enumerate().filter(|(_, t)| t.kind != TrigKind::Off).map(|(s, t)| step_file(s, t)).collect(),
            })
            .collect(),
    }
}

/// Los 128 patterns, lo de la máquina y lo que no se entendió.
pub(crate) type Loaded = (Vec<Arc<Pattern>>, Settings, Vec<String>);

pub(crate) fn from_file(f: &TeletaurFile) -> Result<Loaded, String> {
    if f.format > FORMAT {
        return Err(format!("el proyecto es de una versión más nueva (formato {})", f.format));
    }
    let mut warnings = Vec::new();
    let mut patterns = crate::presets::blank_patterns();
    for pf in &f.patterns {
        let mut p = Pattern { name: Name::new(&pf.name), values: read_params(&pf.params, &mut warnings), change: pf.change.min(CHANGES.len() as u8 - 1), ..Pattern::default() };
        if !pf.sound.is_empty() {
            p.sound = Name::new(&pf.sound);
        }
        p.length = pf.length.unwrap_or(p.length).clamp(1, STEPS as u8);
        p.speed = pf.speed.unwrap_or(p.speed).min(SPEEDS.len() as u8 - 1);
        p.swing = pf.swing.unwrap_or(p.swing).clamp(SWING.0, SWING.1);
        p.accent = pf.accent.unwrap_or(p.accent).min(127);
        if let Some(list) = &pf.macros {
            p.macros = std::array::from_fn(|k| list.get(k).and_then(|key| Param::from_key(key)));
        }
        for sf in &pf.steps {
            p.trigs[index(sf.step, STEPS, "paso")?] = read_step(sf, &mut warnings);
        }
        patterns[index(pf.pattern, PATTERNS, "pattern")?] = Arc::new(p);
    }
    let settings = Settings {
        current: (f.current as usize).saturating_sub(1).min(PATTERNS - 1),
        mute: f.mute,
        channel: f.channel.unwrap_or(DEFAULT_CHANNEL).min(CHANNELS),
        input: f.input.map_or((0, 0), |[l, r]| (l, r)),
    };
    Ok((patterns, settings, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_survives_the_file() {
        let mut patterns = crate::presets::blank_patterns();
        let mut p = Pattern { name: Name::new("intro"), sound: Name::new("mío"), length: 64, speed: 6, swing: 66, accent: 30, change: 3, ..Pattern::default() };
        p.values[Param::Reso as usize] = 110;
        p.values[Param::Ktrk as usize] = 254;
        p.trigs[63] = Trig { note: 70, vel: 1, len: LEN_INF, micro: -23, accent: true, slide: true, ..Trig::note(0) };
        p.trigs[63].locks[Param::Freq as usize] = 0;
        p.trigs[3] = Trig { kind: TrigKind::Lock, ..Trig::default() };
        (p.macros[0], p.macros[7]) = (None, Some(Param::Vol));
        patterns[127] = Arc::new(p);
        patterns[1] = Arc::new(Pattern::default());
        let s = Settings { current: 127, mute: true, channel: 0, input: (65, 66) };
        let text = toml::to_string(&to_file(&patterns, &s)).unwrap();
        let l = from_file(&toml::from_str(&text).unwrap()).unwrap();
        assert!(l.0 == patterns && l.1 == s && l.2.is_empty(), "{text}");
    }

    #[test]
    fn a_new_machine_writes_almost_nothing() {
        let text = toml::to_string(&to_file(&crate::presets::blank_patterns(), &Settings::default())).unwrap();
        assert_eq!(text.trim(), "format = 2");
    }

    #[test]
    fn what_it_does_not_know_is_reported_and_bad_numbers_are_errors() {
        let read = |s: &str| from_file(&toml::from_str(s).unwrap());
        let l = read("format = 2\npatterns = [{pattern = 1, params = {zzz = 3, wave = 200}}]").unwrap();
        assert_eq!((l.2.len(), l.0[0].values[Param::Wave as usize]), (1, 5));
        assert!(read("format = 2\npatterns = [{pattern = 129}]").is_err());
        assert!(read("format = 2\npatterns = [{pattern = 1, steps = [{step = 65}]}]").is_err());
        assert!(read("format = 9").is_err());
    }
}
