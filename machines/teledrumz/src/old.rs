//! Los proyectos del primer teledrumz: un solo kit de ocho pistas y dieciséis
//! patterns de dieciséis pasos. Se abren con sus mismos sonidos, cada uno en
//! el pad que le toca.

use crate::legacy::Model;
use crate::model as new;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Arc;

const TRACKS: usize = 8;
const STEPS: usize = 16;
const PATTERNS: usize = 16;
const NO_LOCK: u8 = 255;
const CHOKE_GROUPS: u8 = 4;
/// El pad de cada pista: BD SD CP CH OH LT HT CB.
const PADS: [usize; TRACKS] = [0, 1, 3, 8, 9, 5, 7, 11];
/// La fuerza de un paso sin acento: aquel sonaba a 0.6 de uno con acento.
const SOFT: u8 = 76;

type ParamMap = BTreeMap<String, u8>;

#[derive(Deserialize, Default)]
pub(crate) struct OldFile {
    #[serde(default)]
    mutes: Vec<u8>,
    #[serde(default)]
    kit: Vec<SoundFile>,
    #[serde(default)]
    patterns: Vec<PatternFile>,
}

#[derive(Deserialize)]
struct SoundFile {
    track: u8,
    model: String,
    #[serde(default)]
    params: ParamMap,
}

#[derive(Deserialize)]
struct PatternFile {
    pattern: u8,
    length: u8,
    #[serde(default)]
    trigs: Vec<TrigFile>,
}

#[derive(Deserialize)]
struct TrigFile {
    track: u8,
    step: u8,
    #[serde(default)]
    accent: bool,
    #[serde(default)]
    locks: ParamMap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Param {
    Tune,
    Decay,
    Tone,
    Punch,
    Vol,
    Pan,
    Drive,
    Choke,
}

const PARAMS: usize = 8;
const ALL_PARAMS: [Param; PARAMS] =
    [Param::Tune, Param::Decay, Param::Tone, Param::Punch, Param::Vol, Param::Pan, Param::Drive, Param::Choke];

impl Param {
    fn key(self) -> &'static str {
        match self {
            Param::Tune => "tune",
            Param::Decay => "decay",
            Param::Tone => "tone",
            Param::Punch => "punch",
            Param::Vol => "vol",
            Param::Pan => "pan",
            Param::Drive => "drive",
            Param::Choke => "choke",
        }
    }

    fn from_key(key: &str) -> Option<Param> {
        ALL_PARAMS.into_iter().find(|p| p.key() == key)
    }

    fn max(self) -> u8 {
        if self == Param::Choke { CHOKE_GROUPS } else { 127 }
    }

    fn clamp(self, v: i32) -> u8 {
        v.clamp(0, self.max() as i32) as u8
    }
}

type Values = [u8; PARAMS];
const EMPTY_LOCKS: Values = [NO_LOCK; PARAMS];

/// Sonido de una pista del kit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sound {
    model: Model,
    params: Values,
}

impl Sound {
    /// Perillas de síntesis por defecto de un modelo; VOL/PAN/DRIVE/CHOKE neutros.
    fn new(model: Model) -> Self {
        let synth = match model {
            Model::Kick => [40, 60, 30, 80],
            Model::Snare => [50, 50, 70, 60],
            Model::Clap => [50, 50, 50, 50],
            Model::Hat => [64, 12, 70, 20],
            Model::Tom => [40, 60, 20, 50],
            Model::Metal => [60, 40, 60, 30],
        };
        Self { model, params: [synth[0], synth[1], synth[2], synth[3], 100, 64, 0, 0] }
    }

    /// Cambia de modelo: las perillas de síntesis vuelven a las del modelo nuevo.
    fn with_model(&self, model: Model) -> Self {
        let mut s = Sound::new(model);
        s.params[Param::Vol as usize..].copy_from_slice(&self.params[Param::Vol as usize..]);
        s
    }
}

/// Kit por defecto: BD SD CP CH OH LT HT CB. Los dos hats se cortan entre sí.
fn default_kit() -> [Sound; TRACKS] {
    let mut kit = [Model::Kick, Model::Snare, Model::Clap, Model::Hat, Model::Hat, Model::Tom, Model::Tom, Model::Metal]
        .map(Sound::new);
    kit[4].params[Param::Decay as usize] = 70; // hat abierto
    kit[3].params[Param::Choke as usize] = 1;
    kit[4].params[Param::Choke as usize] = 1;
    kit[5].params[Param::Tune as usize] = 25; // tom grave
    kit[6].params[Param::Tune as usize] = 70; // tom agudo
    kit[3].params[Param::Pan as usize] = 74;
    kit[4].params[Param::Pan as usize] = 74;
    kit[5].params[Param::Pan as usize] = 50;
    kit[6].params[Param::Pan as usize] = 78;
    kit
}

/// Sonido de referencia de una pista con un modelo dado: el del kit por
/// defecto si es el mismo modelo; si no, ese con el modelo cambiado.
fn base_sound(track: usize, model: Model) -> Sound {
    let d = default_kit()[track];
    if d.model == model { d } else { d.with_model(model) }
}

fn apply(map: &ParamMap, into: &mut Values, warnings: &mut Vec<String>) {
    for (k, &v) in map {
        match Param::from_key(k) {
            Some(p) => into[p as usize] = p.clamp(v as i32),
            None => warnings.push(format!("parámetro desconocido: {k}")),
        }
    }
}

/// Pasa los valores de aquellas perillas a las de ahora.
fn carry(from: &Values, into: &mut new::Values) {
    use new::Param as New;
    let to = [New::S1, New::S2, New::S3, New::S4, New::Vol, New::Pan, New::Over, New::Choke];
    for (p, &v) in to.into_iter().zip(from) {
        if v != NO_LOCK {
            into[p as usize] = v;
        }
    }
}

pub(crate) fn convert(f: &OldFile) -> Result<crate::file::Loaded, String> {
    use crate::file::index;
    let mut warnings = Vec::new();
    let mut kit = default_kit();
    for sf in &f.kit {
        let t = index(sf.track, TRACKS, "pista")?;
        let model = Model::from_key(&sf.model).ok_or_else(|| format!("modelo desconocido: {}", sf.model))?;
        kit[t] = base_sound(t, model);
        apply(&sf.params, &mut kit[t].params, &mut warnings);
    }
    let mut out = crate::file::Loaded::blank();
    let mut now = crate::presets::default_kit();
    now.name = new::Name::default();
    for (t, s) in kit.iter().enumerate() {
        let mut sound = new::Sound::new(crate::models::Model::from_legacy(s.model));
        carry(&s.params, &mut sound.values);
        now.sounds[PADS[t]] = sound;
    }
    // Aquel tenía un kit para todo: es el primero, el que usan los patterns
    // si no se les elige otro.
    out.kits[0] = Arc::new(now);
    for pf in &f.patterns {
        let mut p = new::Pattern { length: pf.length.clamp(1, STEPS as u8), ..new::Pattern::default() };
        for tf in &pf.trigs {
            let (t, step) = (index(tf.track, TRACKS, "pista")?, index(tf.step, STEPS, "paso")?);
            let mut locks = EMPTY_LOCKS;
            apply(&tf.locks, &mut locks, &mut warnings);
            let mut trig = new::Trig { accent: tf.accent, ..new::Trig::HIT };
            carry(&locks, &mut trig.locks);
            trig.locks[new::Param::Vel as usize] = SOFT;
            Arc::make_mut(&mut p.tracks[PADS[t]]).trigs[step] = trig;
        }
        out.patterns[index(pf.pattern, PATTERNS, "pattern")?] = Arc::new(p);
    }
    for &m in &f.mutes {
        out.mutes[PADS[index(m, TRACKS, "mute")?]] = true;
    }
    out.warnings = warnings;
    Ok(out)
}
