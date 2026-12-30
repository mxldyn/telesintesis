//! Formato de archivo de telefemme: TOML con lo que difiere de los patches
//! por defecto y los trigs presentes.

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type ParamMap = BTreeMap<String, u8>;

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TelefemmeFile {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mutes: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub patches: Vec<PatchFile>,
    #[serde(default)]
    pub patterns: Vec<PatternFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PatchFile {
    pub track: u8,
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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub locks: ParamMap,
}

fn index(v: u8, max: usize, what: &str) -> Result<usize, String> {
    match v as usize {
        i @ 1.. if i <= max => Ok(i - 1),
        _ => Err(format!("{what} fuera de rango: {v} (1..{max})")),
    }
}

fn to_map(values: &Values, keep: impl Fn(Param) -> bool) -> ParamMap {
    ALL_PARAMS.into_iter().filter(|&p| keep(p)).map(|p| (p.key().to_string(), values[p as usize])).collect()
}

fn apply(map: &ParamMap, into: &mut Values, warnings: &mut Vec<String>) {
    for (k, &v) in map {
        match Param::from_key(k) {
            Some(p) => into[p as usize] = p.clamp(v as i32),
            None => warnings.push(format!("parámetro desconocido: {k}")),
        }
    }
}

pub(crate) fn to_file(bank: &Bank, mutes: &[bool; TRACKS]) -> TelefemmeFile {
    let defaults = default_patches();
    let patches = bank
        .patches
        .iter()
        .enumerate()
        .filter(|(t, p)| **p != defaults[*t])
        .map(|(t, p)| PatchFile { track: t as u8 + 1, params: to_map(p, |q| p[q as usize] != defaults[t][q as usize]) })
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
                        let locks = to_map(&trig.locks, |q| trig.locks[q as usize] != NO_LOCK);
                        trigs.push(TrigFile { track: t as u8 + 1, step: s as u8 + 1, locks });
                    }
                }
            }
            PatternFile { pattern: i as u8 + 1, length: p.length, trigs }
        })
        .collect();
    TelefemmeFile { mutes: (0..TRACKS).filter(|&t| mutes[t]).map(|t| t as u8 + 1).collect(), patches, patterns }
}

pub(crate) type Loaded = (Bank, [bool; TRACKS], Vec<String>);

pub(crate) fn from_file(f: &TelefemmeFile) -> Result<Loaded, String> {
    let mut bank = Bank::default();
    let mut warnings = Vec::new();
    for pf in &f.patches {
        let t = index(pf.track, TRACKS, "pista")?;
        apply(&pf.params, &mut bank.patches[t], &mut warnings);
    }
    for pf in &f.patterns {
        let p = &mut bank.patterns[index(pf.pattern, PATTERNS, "pattern")?];
        p.length = pf.length.clamp(1, STEPS as u8);
        for tf in &pf.trigs {
            let trig = &mut p.trigs[index(tf.track, TRACKS, "pista")?][index(tf.step, STEPS, "paso")?];
            trig.on = true;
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
        bank.patches[9][Param::Algo as usize] = 5;
        bank.patches[0][Param::Freq as usize] = 40;
        bank.patterns[2].length = 7;
        bank.patterns[2].trigs[15][3].on = true;
        bank.patterns[2].trigs[15][3].locks[Param::Note as usize] = 70;
        bank.patterns[2].trigs[15][3].locks[Param::Cond as usize] = 9;
        bank.patterns[2].trigs[0][0].on = true;
        let mut mutes = [false; TRACKS];
        mutes[11] = true;
        let text = toml::to_string(&to_file(&bank, &mutes)).unwrap();
        assert!(text.contains("cond = 9") && text.contains("algo = 5"), "{text}");
        let (loaded, m, w) = from_file(&toml::from_str(&text).unwrap()).unwrap();
        assert_eq!(loaded, bank, "{text}");
        assert_eq!(m, mutes);
        assert!(w.is_empty());
    }
}
