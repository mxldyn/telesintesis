//! Formato de archivo de teledrumz: TOML con los patterns y kits que no son
//! los de fábrica y, de cada sonido, lo que difiere de su modelo. Todo lo que
//! se numera empieza en 1.

use crate::model::*;
use crate::models::Model;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// El formato de ahora. El primer teledrumz no llevaba número (ver `old`).
pub(crate) const FORMAT: u8 = 2;

type ParamMap = BTreeMap<String, u8>;

fn is_default<T: Default + PartialEq>(x: &T) -> bool {
    *x == T::default()
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TeledrumzFile {
    pub format: u8,
    /// El pattern que estaba elegido.
    #[serde(default, skip_serializing_if = "is_default")]
    pub current: u8,
    /// Dónde quedó el crossfader.
    #[serde(default, skip_serializing_if = "is_default")]
    pub xfade: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mutes: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<SampleFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kits: Vec<KitFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patterns: Vec<PatternFile>,
}

/// Un lugar del pool y el archivo que tiene, relativo al proyecto.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct SampleFile {
    pub slot: u8,
    pub source: String,
}

/// Una perilla de la miniatura (1..8), el pad (1..16) y el parámetro que mueve.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct MacroFile {
    pub knob: u8,
    pub pad: u8,
    pub param: String,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct KitFile {
    pub kit: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Las scenes de A y de B.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<[u8; 2]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sends: ParamMap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macros: Option<Vec<MacroFile>>,
    /// Los pads que no suenan como en el kit de fábrica.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sounds: Vec<SoundFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<SceneFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
pub(crate) struct SoundFile {
    /// 0 en la lista de sonidos propios: no es de ningún pad.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pad: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: ParamMap,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct SceneFile {
    pub scene: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<LocksFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct LocksFile {
    pub pad: u8,
    pub locks: ParamMap,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PatternFile {
    pub pattern: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Sin número, el primero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<u8>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub per_track: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub change: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swing: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TrackFile {
    pub pad: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trigs: Vec<TrigFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TrigFile {
    pub step: u8,
    /// No toca: sólo cambia valores.
    #[serde(default, skip_serializing_if = "is_default")]
    pub lock: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub accent: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub micro: i8,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locks: ParamMap,
}

/// Los sonidos propios, que sirven en todos los proyectos.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PresetFile {
    pub format: u8,
    #[serde(default)]
    pub sound: Vec<SoundFile>,
}

/// De 1.. a 0.., si entra.
pub(crate) fn index(v: u8, max: usize, what: &str) -> Result<usize, String> {
    match v as usize {
        i @ 1.. if i <= max => Ok(i - 1),
        _ => Err(format!("{what} fuera de rango: {v} (1..{max})")),
    }
}

fn apply(map: &ParamMap, model: Model, into: &mut Values, warnings: &mut Vec<String>) {
    for (k, &v) in map {
        match Param::from_key(k) {
            Some(p) => into[p as usize] = p.clamp(model, v as i32),
            None => warnings.push(format!("parámetro desconocido: {k}")),
        }
    }
}

fn locks_of(locks: &Values) -> ParamMap {
    ALL_PARAMS.into_iter().filter(|&p| locks[p as usize] != NO_LOCK).map(|p| (p.key().to_string(), locks[p as usize])).collect()
}

pub(crate) fn sound_file(pad: u8, s: &Sound) -> SoundFile {
    let params = ALL_PARAMS.into_iter().filter(|&p| s.values[p as usize] != p.default_for(s.model)).map(|p| (p.key().to_string(), s.values[p as usize])).collect();
    SoundFile { pad, name: s.name.as_str().into(), model: s.model.info().key.into(), params }
}

pub(crate) fn read_sound(f: &SoundFile, warnings: &mut Vec<String>) -> Result<Sound, String> {
    let model = Model::from_key(&f.model).ok_or_else(|| format!("modelo desconocido: {}", f.model))?;
    let mut s = Sound { name: Name::new(&f.name), ..Sound::new(model) };
    apply(&f.params, model, &mut s.values, warnings);
    Ok(s)
}

fn kit_file(i: usize, k: &Kit) -> KitFile {
    let base = crate::presets::default_kit();
    KitFile {
        kit: i as u8 + 1,
        name: k.name.as_str().into(),
        sides: (k.sides != base.sides).then(|| k.sides.map(|s| s + 1)),
        sends: ALL_SENDS.into_iter().filter(|s| k.sends[*s as usize] != s.default_value()).map(|s| (s.key().to_string(), k.sends[s as usize])).collect(),
        macros: (k.macros != base.macros)
            .then(|| k.macros.iter().enumerate().filter_map(|(n, m)| m.map(|(pad, p)| MacroFile { knob: n as u8 + 1, pad: pad as u8 + 1, param: p.key().into() })).collect()),
        sounds: k.sounds.iter().enumerate().filter(|(t, s)| **s != base.sounds[*t]).map(|(t, s)| sound_file(t as u8 + 1, s)).collect(),
        scenes: k
            .scenes
            .iter()
            .enumerate()
            .filter(|(_, s)| ***s != Scene::default())
            .map(|(n, s)| SceneFile {
                scene: n as u8 + 1,
                name: s.name.as_str().into(),
                pads: s.locks.iter().enumerate().filter(|(_, l)| **l != EMPTY_LOCKS).map(|(t, l)| LocksFile { pad: t as u8 + 1, locks: locks_of(l) }).collect(),
            })
            .collect(),
    }
}

fn read_kit(f: &KitFile, warnings: &mut Vec<String>) -> Result<Kit, String> {
    let mut k = Kit { name: Name::new(&f.name), ..crate::presets::default_kit() };
    for s in &f.sounds {
        k.sounds[index(s.pad, TRACKS, "pad")?] = read_sound(s, warnings)?;
    }
    if let Some([a, b]) = f.sides {
        k.sides = [index(a, SCENES, "scene")? as u8, index(b, SCENES, "scene")? as u8];
    }
    for (key, &v) in &f.sends {
        match ALL_SENDS.into_iter().find(|s| s.key() == key) {
            Some(s) => k.sends[s as usize] = v.min(127),
            None => warnings.push(format!("parámetro desconocido: {key}")),
        }
    }
    if let Some(list) = &f.macros {
        k.macros = [None; MACROS];
        for m in list {
            let (knob, pad) = (index(m.knob, MACROS, "perilla")?, index(m.pad, TRACKS, "pad")?);
            match Param::from_key(&m.param) {
                Some(p) => k.macros[knob] = Some((pad, p)),
                None => warnings.push(format!("parámetro desconocido: {}", m.param)),
            }
        }
    }
    for s in &f.scenes {
        let mut scene = Scene { name: Name::new(&s.name), ..Scene::default() };
        for l in &s.pads {
            let t = index(l.pad, TRACKS, "pad")?;
            apply(&l.locks, k.sounds[t].model, &mut scene.locks[t], warnings);
        }
        k.scenes[index(s.scene, SCENES, "scene")?] = Arc::new(scene);
    }
    Ok(k)
}

fn pattern_file(i: usize, p: &Pattern) -> PatternFile {
    let blank = Pattern::default();
    let differs = |a: u8, b: u8| (a != b).then_some(a);
    let trig = |step: usize, t: &Trig| TrigFile { step: step as u8 + 1, lock: t.kind == TrigKind::Lock, accent: t.accent, micro: t.micro, locks: locks_of(&t.locks) };
    PatternFile {
        pattern: i as u8 + 1,
        name: p.name.as_str().into(),
        kit: (p.kit != 0).then_some(p.kit + 1),
        length: differs(p.length, blank.length),
        speed: differs(p.speed, blank.speed),
        per_track: p.per_track,
        change: p.change,
        swing: differs(p.swing, blank.swing),
        accent: differs(p.accent, blank.accent),
        tracks: p
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| ***t != Track::default())
            .map(|(n, t)| TrackFile {
                pad: n as u8 + 1,
                length: differs(t.length, PAGE as u8),
                speed: differs(t.speed, DEFAULT_SPEED),
                trigs: t.trigs.iter().enumerate().filter(|(_, t)| t.kind != TrigKind::Off).map(|(s, t)| trig(s, t)).collect(),
            })
            .collect(),
    }
}

fn read_pattern(f: &PatternFile, warnings: &mut Vec<String>) -> Result<Pattern, String> {
    let top = SPEEDS.len() as u8 - 1;
    let mut p = Pattern { name: Name::new(&f.name), per_track: f.per_track, change: f.change.min(CHANGES.len() as u8 - 1), ..Pattern::default() };
    p.kit = f.kit.map_or(Ok(0), |k| index(k, KITS, "kit"))? as u8;
    p.length = f.length.unwrap_or(p.length).min(STEPS as u8);
    p.speed = f.speed.unwrap_or(p.speed).min(top);
    p.swing = f.swing.unwrap_or(p.swing).clamp(SWING.0, SWING.1);
    p.accent = f.accent.unwrap_or(p.accent).min(127);
    for tf in &f.tracks {
        let mut t = Track { length: tf.length.unwrap_or(PAGE as u8).clamp(1, STEPS as u8), speed: tf.speed.unwrap_or(DEFAULT_SPEED).min(top), ..Track::default() };
        for g in &tf.trigs {
            let trig = &mut t.trigs[index(g.step, STEPS, "paso")?];
            *trig = Trig { kind: if g.lock { TrigKind::Lock } else { TrigKind::Hit }, accent: g.accent, micro: g.micro.clamp(-MICRO_MAX, MICRO_MAX), ..Trig::default() };
            for (k, &v) in &g.locks {
                match Param::from_key(k) {
                    // El modelo puede ser otro mañana: se recorta al tocar.
                    Some(p) => trig.locks[p as usize] = v.min(if p.group() == Group::Syn { 127 } else { p.max(Model::BdHard) }),
                    None => warnings.push(format!("parámetro desconocido: {k}")),
                }
            }
        }
        p.tracks[index(tf.pad, TRACKS, "pad")?] = Arc::new(t);
    }
    Ok(p)
}

pub(crate) struct Saving<'a> {
    pub patterns: &'a [Arc<Pattern>],
    pub kits: &'a [Arc<Kit>],
    pub current: usize,
    pub xfade: u8,
    pub mutes: &'a [bool; TRACKS],
    pub samples: Vec<SampleFile>,
}

pub(crate) fn to_file(s: Saving) -> TeledrumzFile {
    TeledrumzFile {
        format: FORMAT,
        current: if s.current == 0 { 0 } else { s.current as u8 + 1 },
        xfade: s.xfade,
        mutes: (0..TRACKS).filter(|&t| s.mutes[t]).map(|t| t as u8 + 1).collect(),
        samples: s.samples,
        kits: s.kits.iter().zip(crate::presets::blank_kits()).enumerate().filter(|(_, (k, fresh))| *k != fresh).map(|(i, (k, _))| kit_file(i, k)).collect(),
        patterns: s.patterns.iter().enumerate().filter(|(_, p)| ***p != Pattern::default()).map(|(i, p)| pattern_file(i, p)).collect(),
    }
}

pub(crate) struct Loaded {
    /// Siempre `PATTERNS` y `KITS`.
    pub patterns: Vec<Arc<Pattern>>,
    pub kits: Vec<Arc<Kit>>,
    pub mutes: [bool; TRACKS],
    pub xfade: u8,
    pub warnings: Vec<String>,
}

impl Loaded {
    pub fn blank() -> Self {
        Self { patterns: crate::presets::blank_patterns(), kits: crate::presets::blank_kits(), mutes: [false; TRACKS], xfade: 0, warnings: Vec::new() }
    }
}

pub(crate) fn from_file(f: &TeledrumzFile) -> Result<Loaded, String> {
    if f.format > FORMAT {
        return Err(format!("el proyecto es de una versión más nueva (formato {})", f.format));
    }
    let mut out = Loaded::blank();
    out.xfade = f.xfade.min(127);
    for k in &f.kits {
        out.kits[index(k.kit, KITS, "kit")?] = Arc::new(read_kit(k, &mut out.warnings)?);
    }
    for p in &f.patterns {
        out.patterns[index(p.pattern, PATTERNS, "pattern")?] = Arc::new(read_pattern(p, &mut out.warnings)?);
    }
    for &m in &f.mutes {
        out.mutes[index(m, TRACKS, "mute")?] = true;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(l: &Loaded, current: usize) -> String {
        toml::to_string(&to_file(Saving { patterns: &l.patterns, kits: &l.kits, current, xfade: l.xfade, mutes: &l.mutes, samples: Vec::new() })).unwrap()
    }

    #[test]
    fn everything_survives_the_file() {
        let mut l = Loaded::blank();
        let mut p = Pattern { name: Name::new("intro"), kit: 127, length: 0, speed: 6, per_track: true, change: 3, swing: 66, accent: 90, ..Pattern::default() };
        let mut t = Track { length: 64, speed: 0, ..Track::default() };
        t.trigs[63] = Trig { accent: true, micro: -23, ..Trig::HIT };
        t.trigs[63].locks[Param::Freq as usize] = 0;
        t.trigs[3].kind = TrigKind::Lock;
        p.tracks[15] = Arc::new(t);
        l.patterns[127] = Arc::new(p);
        let mut k = (*l.kits[127]).clone();
        (k.name, k.sides, k.macros) = (Name::new("mío"), [15, 2], [None; MACROS]);
        k.sounds[4] = Sound { name: Name::new("zumbido"), ..k.sounds[4].with_model(Model::SyRaw) };
        k.sounds[4].values[Param::Smp as usize] = 9;
        k.macros[7] = Some((4, Param::S3));
        k.sends[Send::RevDec as usize] = 3;
        let mut s = Scene { name: Name::new("rota"), ..Scene::default() };
        s.locks[4][Param::S5 as usize] = 4;
        k.scenes[15] = Arc::new(s);
        l.kits[127] = Arc::new(k);
        (l.mutes[11], l.xfade) = (true, 99);
        let text = saved(&l, 127);
        let file: TeledrumzFile = toml::from_str(&text).unwrap();
        assert_eq!(file.current, 128);
        let b = from_file(&file).unwrap();
        assert!(b.patterns == l.patterns && b.kits == l.kits && b.mutes == l.mutes && b.xfade == 99 && b.warnings.is_empty(), "{text}");
    }

    #[test]
    fn a_new_machine_writes_almost_nothing() {
        assert_eq!(saved(&Loaded::blank(), 0).trim(), "format = 2");
    }

    #[test]
    fn what_it_does_not_know_is_reported_and_bad_numbers_are_errors() {
        let read = |s: &str| from_file(&toml::from_str(s).unwrap());
        let l = read("format = 2\nkits = [{kit = 1, sounds = [{pad = 1, model = \"bd hard\", params = {zzz = 3, s6 = 200}}]}]").unwrap();
        assert_eq!((l.warnings.len(), l.kits[0].sounds[0].values[Param::S6 as usize]), (1, 2));
        assert!(read("format = 2\npatterns = [{pattern = 129}]").is_err());
        assert!(read("format = 2\nkits = [{kit = 1, sounds = [{pad = 1, model = \"no\"}]}]").is_err());
        assert!(read("format = 9").is_err());
    }
}
