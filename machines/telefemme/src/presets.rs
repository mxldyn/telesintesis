//! Presets: los de fábrica y los propios, que se guardan en un archivo del
//! usuario (sirven en todos los proyectos).

use crate::file::{PresetFile, params_of, read_params};
use crate::model::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Un sonido con su nombre.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub values: Values,
}

type Set = &'static [(Param, u8)];

use Param::*;

/// LFO 1 como caída de tono, que da una vuelta y para.
const DROP: [(Param, u8); 6] = [(Dst1, Tune as u8 + 1), (Wav1, 4), (Mod1, 3), (Mul1, 17), (Spd1, 110), (Dep1, 120)];

const fn steady(n: f32) -> u8 {
    // Índice de una relación entera en RATIO_A: 1 está en 3, 2 en 7 y 3 en 11.
    (n * 4.0) as u8 - 1
}

const FACTORY: [(&str, Set); 26] = [
    ("bass", &[(LevA, 74), (DecA, 48), (EndA, 20), (Fdbk, 34), (Freq, 84), (Fenv, 84), (Fdec, 46), (Reso, 20), (Dec, 66), (Sus, 70), (Rel, 24), (Note, 36)]),
    ("keys", &[(Algo, 1), (Mix, 46), (LevA, 44), (DecA, 62), (EndA, 26), (RatB2, 16), (LevB, 60), (DecB, 44), (EndB, 10), (Dec, 88), (Sus, 30), (Rel, 52), (Note, 60), (SndC, 40)]),
    ("bell", &[(RatA, 13), (LevA, 78), (DecA, 92), (EndA, 0), (Dec, 104), (Sus, 0), (Rel, 96), (Note, 72), (SndR, 60)]),
    ("pad", &[(Algo, 1), (Mix, 64), (Dtun, 62), (LevA, 36), (AtkA, 86), (EndA, 90), (TrgA, 0), (LevB, 30), (AtkB, 92), (EndB, 90), (Freq, 92), (Atk, 84), (Sus, 110), (Rel, 88), (Note, 60), (Len, 32), (SndC, 60), (SndR, 60)]),
    ("pluck", &[(RatA, steady(3.0)), (LevA, 66), (DecA, 36), (EndA, 0), (Harm, 52), (Freq, 88), (Fenv, 90), (Fdec, 40), (Dec, 62), (Sus, 0), (Rel, 50), (Note, 60), (SndD, 44)]),
    ("lead", &[(Harm, 34), (LevA, 52), (EndA, 90), (Fdbk, 50), (Filt, 1), (Freq, 88), (Reso, 50), (Fenv, 80), (Sus, 110), (Rel, 40), (Play, 2), (Port, 1), (Ptim, 46), (Dst1, Tune as u8 + 1), (Dep1, 70), (Wav1, 1), (Mul1, 5), (Spd1, 98), (Fad1, 40), (Mod1, 1), (Note, 60), (SndD, 40)]),
    ("kick", &[(DROP[0].0, DROP[0].1), (DROP[1].0, DROP[1].1), (DROP[2].0, DROP[2].1), (DROP[3].0, DROP[3].1), (DROP[4].0, DROP[4].1), (DROP[5].0, DROP[5].1), (LevA, 50), (DecA, 20), (EndA, 0), (Dec, 58), (Sus, 0), (Rel, 50), (Over, 50), (Note, 31), (Len, 16), (Vol, 120)]),
    ("snare", &[(Algo, 7), (Mix, 76), (Fdbk, 127), (RatB1, 14), (LevB, 43), (DecB, 58), (Over, 70), (Vol, 120), (EndB, 0), (RatA, 5), (LevA, 60), (DecA, 24), (EndA, 0), (DROP[0].0, DROP[0].1), (DROP[1].0, DROP[1].1), (DROP[2].0, DROP[2].1), (DROP[3].0, DROP[3].1), (Spd1, 118), (Dep1, 104), (Dec, 56), (Sus, 0), (Rel, 50), (Base, 30), (Note, 54), (Len, 16), (SndR, 30)]),
    ("hat", &[(RatC, 13), (RatA, 31), (OfsA, 93), (LevA, 118), (EndA, 127), (Fdbk, 127), (Type, 127), (Freq, 112), (Dec, 38), (Sus, 0), (Rel, 32), (Note, 84), (Len, 16), (Vol, 127)]),
    ("perc", &[(RatA, 9), (OfsA, 78), (LevA, 74), (DecA, 30), (EndA, 0), (Dec, 44), (Sus, 0), (Rel, 40), (Note, 67), (Len, 16), (SndD, 30)]),
    ("tom", &[(DROP[0].0, DROP[0].1), (DROP[1].0, DROP[1].1), (DROP[2].0, DROP[2].1), (Mul1, 16), (Spd1, 110), (Dep1, 100), (LevA, 34), (DecA, 30), (EndA, 0), (Dec, 66), (Sus, 0), (Rel, 60), (Note, 45), (Len, 16)]),
    ("stab", &[(Algo, 2), (Mix, 50), (Harm, 40), (RatB1, 4), (RatB2, 5), (LevA, 62), (DecA, 40), (EndA, 10), (Filt, 1), (Freq, 76), (Fenv, 96), (Fdec, 44), (Reso, 30), (Dec, 54), (Sus, 0), (Rel, 46), (Note, 57), (SndD, 50), (SndR, 40)]),
    ("drone", &[(Algo, 3), (LevA, 54), (EndA, 127), (LevB, 56), (EndB, 127), (RatB1, 5), (OfsB2, 70), (Dtun, 50), (Atk, 96), (Sus, 120), (Rel, 100), (Freq, 80), (Dst1, LevA as u8 + 1), (Dep1, 74), (Mul1, 0), (Dst2, Freq as u8 + 1), (Dep2, 76), (Mul2, 1), (Spd2, 90), (Note, 36), (Len, 88), (SndR, 80)]),
    ("organ", &[(Algo, 7), (Mix, 56), (RatB1, 4), (RatB2, 5), (LevB, 78), (EndB, 127), (Atk, 8), (Sus, 127), (Rel, 20), (Note, 60), (SndC, 70)]),
    ("strings", &[(Harm, 48), (Uni, 2), (Sprd, 70), (LevA, 24), (EndA, 127), (Atk, 78), (Sus, 120), (Rel, 80), (Freq, 86), (Dst1, Tune as u8 + 1), (Dep1, 69), (Wav1, 1), (Mul1, 5), (Spd1, 94), (Fad1, 30), (Mod1, 1), (Note, 60), (Len, 32), (SndC, 50), (SndR, 50)]),
    ("noise", &[(RatA, 31), (LevA, 127), (EndA, 127), (Fdbk, 127), (Freq, 88), (Type, 50), (Reso, 60), (Dst1, Freq as u8 + 1), (Dep1, 84), (Mul1, 1), (Atk, 60), (Sus, 110), (Rel, 80), (Note, 72), (Len, 56), (Vol, 120), (SndD, 50)]),
    ("sub", &[(LevA, 24), (EndA, 60), (Over, 40), (Sus, 120), (Rel, 24), (Note, 31)]),
    ("reese", &[(Algo, 1), (Mix, 64), (Dtun, 78), (Harm, 76), (LevA, 50), (EndA, 127), (LevB, 60), (EndB, 127), (Freq, 70), (Filt, 1), (Sus, 120), (Rel, 26), (Note, 36), (Uni, 1), (Sprd, 50)]),
    ("acid", &[(Harm, 36), (Filt, 1), (Freq, 52), (Reso, 104), (Fenv, 104), (Fdec, 50), (Fsus, 0), (Over, 60), (Dec, 60), (Sus, 80), (Rel, 20), (Play, 2), (Port, 0), (Note, 36)]),
    ("tines", &[(RatA, 29), (LevA, 42), (DecA, 40), (EndA, 0), (Harm, 60), (KeyA, 60), (Dec, 92), (Sus, 20), (Rel, 56), (Note, 60), (SndC, 50)]),
    ("glass", &[(Algo, 5), (Mix, 50), (RatA, 15), (RatB2, 8), (LevA, 50), (DecA, 84), (EndA, 0), (LevB, 64), (DecB, 74), (EndB, 0), (Dec, 98), (Sus, 0), (Rel, 92), (Note, 76), (SndD, 40), (SndR, 70)]),
    ("choir", &[(Algo, 0), (Harm, 70), (RatA, steady(2.0)), (RatB1, 4), (LevA, 30), (AtkA, 80), (EndA, 110), (LevB, 24), (EndB, 127), (Atk, 82), (Sus, 120), (Rel, 84), (Type, 20), (Freq, 88), (Uni, 2), (Sprd, 60), (Note, 60), (Len, 32), (SndC, 60), (SndR, 70)]),
    ("brass", &[(Harm, 54), (Fdbk, 56), (LevA, 58), (AtkA, 52), (DecA, 70), (EndA, 80), (Atk, 30), (Sus, 110), (Rel, 36), (Freq, 90), (Fenv, 84), (Fatk, 54), (Fdec, 70), (Fsus, 60), (Note, 60), (SndR, 30)]),
    ("marimba", &[(RatA, 15), (LevA, 48), (DecA, 24), (EndA, 0), (Dec, 60), (Sus, 0), (Rel, 56), (Note, 60), (Len, 16), (SndR, 30)]),
    ("lofi keys", &[(Algo, 1), (Mix, 40), (LevA, 40), (DecA, 70), (EndA, 20), (LevB, 40), (DecB, 50), (Bits, 70), (Srr, 40), (Dec, 86), (Sus, 30), (Rel, 50), (Dst1, Tune as u8 + 1), (Dep1, 70), (Mul1, 2), (Freq, 90), (Note, 60), (SndD, 30)]),
    ("metal", &[(Algo, 4), (Mix, 64), (RatA, 10), (OfsA, 80), (RatB1, 6), (OfsB1, 90), (Fdbk, 60), (LevA, 80), (EndA, 40), (DecA, 80), (LevB, 80), (DecB, 70), (EndB, 20), (Dec, 88), (Sus, 0), (Rel, 80), (Note, 55), (SndR, 50)]),
];

/// Los de fábrica, en el orden de la lista.
pub fn factory() -> Vec<Preset> {
    FACTORY.iter().map(|(name, set)| Preset { name: (*name).into(), values: patch(set) }).collect()
}

fn patch(set: Set) -> Values {
    let mut v = default_patch();
    for &(p, x) in set {
        v[p as usize] = p.clamp(x as i32);
    }
    // La lista está escrita con los tiempos del formato 2.
    crate::old::retime(&mut v, &mut []);
    v
}

/// El kit con el que nace un pattern: los dieciséis primeros de fábrica.
pub fn default_kit() -> [Arc<Track>; TRACKS] {
    std::array::from_fn(|t| {
        let (name, set) = FACTORY[t];
        Arc::new(Track { name: Name::new(name), values: patch(set), ..Track::default() })
    })
}

/// Todos los patterns, de fábrica: el mismo, compartido hasta que se toca.
pub(crate) fn blank_patterns() -> Vec<std::sync::Arc<Pattern>> {
    let blank = std::sync::Arc::new(default_pattern());
    (0..PATTERNS).map(|_| std::sync::Arc::clone(&blank)).collect()
}

/// El pattern que trae una máquina nueva.
pub fn default_pattern() -> Pattern {
    Pattern { tracks: default_kit(), ..Pattern::default() }
}

/// Dónde se guardan los propios.
pub(crate) fn user_file() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".telesintesis").join("telefemme.presets"))
}

pub(crate) fn read(path: &Path) -> Result<Vec<Preset>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let file: PresetFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let values = |params| {
        let mut v = read_params(params, &mut Vec::new());
        if file.format < 3 {
            crate::old::retime(&mut v, &mut []);
        }
        v
    };
    Ok(file.preset.iter().map(|p| Preset { name: p.name.clone(), values: values(&p.params) }).collect())
}

/// Escribe todos los propios: primero al lado y después en su lugar, para no
/// dejar nunca el archivo por la mitad.
pub(crate) fn write(path: &Path, presets: &[Preset]) -> Result<(), String> {
    let file = PresetFile { format: crate::file::FORMAT, preset: presets.iter().map(|p| crate::file::PresetEntry { name: p.name.clone(), params: params_of(&p.values) }).collect() };
    let text = toml::to_string(&file).map_err(|e| e.to_string())?;
    let run = || {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let aside = path.with_extension("presets.new");
        std::fs::write(&aside, text)?;
        std::fs::rename(&aside, path)
    };
    run().map_err(|e| format!("{}: {e}", path.display()))
}

/// Suma `new` a `own` sin repetir. Uno igual salvo el número del final es el
/// mismo, traído otra vez.
pub(crate) fn merge(own: &mut Vec<Preset>, factory: &[Preset], new: Vec<Preset>) {
    let mut names: std::collections::HashSet<String> = own.iter().chain(factory).map(|p| p.name.clone()).collect();
    for p in new {
        let numbered = |n: u32| {
            // Con el número también entra en los 16 bytes de un nombre.
            let end = format!(" {n}");
            let mut base = p.name.clone();
            while base.len() + end.len() > 16 {
                base.pop();
            }
            base + &end
        };
        let known = |own: &[Preset], name: &str| own.iter().any(|o| o.name == name && o.values == p.values);
        let mut name = p.name.clone();
        let mut n = 2;
        while names.contains(&name) && !known(own, &name) {
            name = numbered(n);
            n += 1;
        }
        if names.insert(name.clone()) {
            own.push(Preset { name, values: p.values });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{BlockCtx, CONTROL, Lfo, Mix, NoteOn, Voice};

    #[test]
    fn every_factory_preset_sounds_and_none_is_too_loud() {
        for p in factory() {
            let mut v = Voice::default();
            let note = p.values[Param::Note as usize];
            v.start(&NoteOn::new(0, note, 0.8, 24_000), &p.values, &EMPTY_LOCKS, &[Lfo::new(5); LFOS], None, 48_000.0);
            let mut x = Vec::new();
            while x.len() < 96_000 {
                let mut mix = Mix::SILENT;
                v.render(&mut mix, CONTROL, &BlockCtx { tempo: 120.0, level: 1.0, a4: 440.0 });
                x.extend(mix.main[0]);
            }
            let peak = x.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            // Lo más fuerte que suena en 50 ms: lo que se percibe.
            let loud = x.chunks(2400).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).fold(0.0, f32::max);
            println!("{:<10} pico {peak:.2} fuerza {loud:.3}", p.name);
            assert!(peak < 0.9 && loud > 0.03, "{}: pico {peak}, fuerza {loud}", p.name);
        }
    }

    #[test]
    fn merging_numbers_a_used_name_and_never_repeats_a_sound() {
        let p = |name: &str, v: u8| Preset { name: name.into(), values: { let mut x = default_patch(); x[Param::Freq as usize] = v; x } };
        let mut own = vec![p("LEAD", 1)];
        let new = vec![p("LEAD", 1), p("LEAD", 2), p("LEAD", 3), p("bass", 4), p("SIXTEEN LETTERS!", 5), p("SIXTEEN LETTERS!", 6)];
        for _ in 0..2 {
            merge(&mut own, &factory(), new.clone());
            assert_eq!(own.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["LEAD", "LEAD 2", "LEAD 3", "bass 2", "SIXTEEN LETTERS!", "SIXTEEN LETTER 2"]);
        }
    }

    #[test]
    fn own_presets_survive_the_file() {
        let dir = std::env::temp_dir().join(format!("telefemme-presets-{}", std::process::id()));
        let path = dir.join("telefemme.presets");
        assert_eq!(read(&path), Ok(Vec::new()));
        let mine = vec![Preset { name: "bajo ñ".into(), values: factory()[3].values }, factory()[0].clone()];
        write(&path, &mine).unwrap();
        assert_eq!(read(&path).unwrap(), mine);
        std::fs::write(&path, "preset = 3").unwrap();
        assert!(read(&path).is_err(), "un archivo roto se avisa");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
