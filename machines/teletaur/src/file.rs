//! Formato de archivo de teletaur: lo que difiere del patch por defecto y los
//! pasos presentes (nota, acento, slide, locks).

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type ParamMap = BTreeMap<String, u8>;

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct TeletaurFile {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub patch: ParamMap,
    #[serde(default)]
    pub patterns: Vec<PatternFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct PatternFile {
    pub pattern: u8,
    pub length: u8,
    #[serde(default)]
    pub steps: Vec<StepFile>,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub(crate) struct StepFile {
    pub step: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub accent: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slide: bool,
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

pub(crate) fn to_file(bank: &Bank) -> TeletaurFile {
    let defaults = default_patch();
    let patterns = bank
        .patterns
        .iter()
        .enumerate()
        .filter(|(_, p)| **p != Pattern::default())
        .map(|(i, p)| PatternFile {
            pattern: i as u8 + 1,
            length: p.length,
            steps: p
                .trigs
                .iter()
                .enumerate()
                .filter(|(_, t)| t.on)
                .map(|(s, t)| StepFile {
                    step: s as u8 + 1,
                    accent: t.accent,
                    slide: t.slide,
                    locks: to_map(&t.locks, |q| t.locks[q as usize] != NO_LOCK),
                })
                .collect(),
        })
        .collect();
    TeletaurFile { patch: to_map(&bank.patch, |q| bank.patch[q as usize] != defaults[q as usize]), patterns }
}

pub(crate) fn from_file(f: &TeletaurFile) -> Result<(Bank, Vec<String>), String> {
    let mut bank = Bank::default();
    let mut warnings = Vec::new();
    apply(&f.patch, &mut bank.patch, &mut warnings);
    for pf in &f.patterns {
        let p = &mut bank.patterns[index(pf.pattern, PATTERNS, "pattern")?];
        p.length = pf.length.clamp(1, STEPS as u8);
        for sf in &pf.steps {
            let t = &mut p.trigs[index(sf.step, STEPS, "paso")?];
            t.on = true;
            t.accent = sf.accent;
            t.slide = sf.slide;
            apply(&sf.locks, &mut t.locks, &mut warnings);
        }
    }
    Ok((bank, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_through_toml() {
        let mut bank = Bank::default();
        bank.patch[Param::Reso as usize] = 110;
        bank.patterns[1].length = 8;
        bank.patterns[1].trigs[2] = Trig { on: true, accent: true, slide: true, locks: EMPTY_LOCKS };
        bank.patterns[1].trigs[2].locks[Param::Note as usize] = 41;
        bank.patterns[1].trigs[5].on = true;
        let text = toml::to_string(&to_file(&bank)).unwrap();
        assert!(text.contains("slide = true") && text.contains("reso = 110"), "{text}");
        let (loaded, w) = from_file(&toml::from_str(&text).unwrap()).unwrap();
        assert_eq!(loaded, bank, "{text}");
        assert!(w.is_empty());
    }
}
