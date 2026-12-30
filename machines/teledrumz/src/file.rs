//! Formato de archivo de teledrumz: TOML que guarda sólo lo que difiere del
//! kit por defecto y los trigs presentes.

use crate::model::*;
use crate::synth::Model;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type ParamMap = BTreeMap<String, u8>;

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TeledrumzFile {
    /// Pistas en mute (1..8).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mutes: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kit: Vec<SoundFile>,
    #[serde(default)]
    pub patterns: Vec<PatternFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct SoundFile {
    pub track: u8,
    pub model: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: ParamMap,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PatternFile {
    pub pattern: u8,
    pub length: u8,
    #[serde(default)]
    pub trigs: Vec<TrigFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TrigFile {
    pub track: u8,
    pub step: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub accent: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locks: ParamMap,
}

/// Sonido de referencia de una pista con un modelo dado: el del kit por
/// defecto si es el mismo modelo; si no, ese con el modelo cambiado.
fn base_sound(track: usize, model: Model) -> Sound {
    let d = default_kit()[track];
    if d.model == model { d } else { d.with_model(model) }
}

fn index(v: u8, max: usize, what: &str) -> Result<usize, String> {
    match v as usize {
        i @ 1.. if i <= max => Ok(i - 1),
        _ => Err(format!("{what} fuera de rango: {v} (1..{max})")),
    }
}

fn apply(map: &ParamMap, into: &mut Values, warnings: &mut Vec<String>) {
    for (k, &v) in map {
        match Param::from_key(k) {
            Some(p) => into[p as usize] = p.clamp(v as i32),
            None => warnings.push(format!("parámetro desconocido: {k}")),
        }
    }
}

pub(crate) fn to_file(bank: &Bank, mutes: &[bool; TRACKS]) -> TeledrumzFile {
    let defaults = default_kit();
    let kit = bank
        .kit
        .iter()
        .enumerate()
        .filter(|(t, s)| **s != defaults[*t])
        .map(|(t, s)| {
            let base = base_sound(t, s.model);
            let params = ALL_PARAMS
                .into_iter()
                .filter(|&p| s.params[p as usize] != base.params[p as usize])
                .map(|p| (p.key().to_string(), s.params[p as usize]))
                .collect();
            SoundFile { track: t as u8 + 1, model: s.model.key().into(), params }
        })
        .collect();
    let patterns = bank
        .patterns
        .iter()
        .enumerate()
        .filter(|(_, p)| **p != Pattern::default())
        .map(|(i, p)| {
            let mut trigs = Vec::new();
            for (t, row) in p.trigs.iter().enumerate() {
                for (s, trig) in row.iter().enumerate() {
                    if trig.on {
                        let locks = ALL_PARAMS
                            .into_iter()
                            .filter(|&q| trig.locks[q as usize] != NO_LOCK)
                            .map(|q| (q.key().to_string(), trig.locks[q as usize]))
                            .collect();
                        trigs.push(TrigFile { track: t as u8 + 1, step: s as u8 + 1, accent: trig.accent, locks });
                    }
                }
            }
            PatternFile { pattern: i as u8 + 1, length: p.length, trigs }
        })
        .collect();
    TeledrumzFile { mutes: (0..TRACKS).filter(|&t| mutes[t]).map(|t| t as u8 + 1).collect(), kit, patterns }
}

pub(crate) type Loaded = (Bank, [bool; TRACKS], Vec<String>);

pub(crate) fn from_file(f: &TeledrumzFile) -> Result<Loaded, String> {
    let mut bank = Bank::default();
    let mut warnings = Vec::new();
    for sf in &f.kit {
        let t = index(sf.track, TRACKS, "pista")?;
        let model = Model::from_key(&sf.model).ok_or_else(|| format!("modelo desconocido: {}", sf.model))?;
        let mut sound = base_sound(t, model);
        apply(&sf.params, &mut sound.params, &mut warnings);
        bank.kit[t] = sound;
    }
    for pf in &f.patterns {
        let p = &mut bank.patterns[index(pf.pattern, PATTERNS, "pattern")?];
        p.length = pf.length.clamp(1, STEPS as u8);
        for tf in &pf.trigs {
            let trig = &mut p.trigs[index(tf.track, TRACKS, "pista")?][index(tf.step, STEPS, "paso")?];
            trig.on = true;
            trig.accent = tf.accent;
            apply(&tf.locks, &mut trig.locks, &mut warnings);
        }
    }
    let mut mutes = [false; TRACKS];
    for &m in &f.mutes {
        mutes[index(m, TRACKS, "mute")?] = true;
    }
    Ok((bank, mutes, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_through_toml() {
        let mut bank = Bank::default();
        bank.kit[2] = bank.kit[2].with_model(Model::Metal);
        bank.kit[2].params[Param::Tune as usize] = 90;
        bank.kit[0].params[Param::Decay as usize] = 100;
        bank.patterns[5].length = 12;
        bank.patterns[5].trigs[3][4] = Trig { on: true, accent: true, locks: EMPTY_LOCKS };
        bank.patterns[5].trigs[1][7].on = true;
        bank.patterns[5].trigs[1][7].locks[Param::Tune as usize] = 10;
        let mut mutes = [false; TRACKS];
        mutes[6] = true;

        let text = toml::to_string(&to_file(&bank, &mutes)).unwrap();
        assert!(text.contains("model = \"metal\"") && text.contains("accent = true"), "{text}");
        let (loaded, m, warnings) = from_file(&toml::from_str(&text).unwrap()).unwrap();
        assert_eq!(loaded, bank, "{text}");
        assert_eq!(m, mutes);
        assert!(warnings.is_empty());
    }

    #[test]
    fn empty_bank_saves_nothing_but_the_header() {
        let f = to_file(&Bank::default(), &[false; TRACKS]);
        assert!(f.kit.is_empty() && f.patterns.is_empty() && f.mutes.is_empty());
    }
}
