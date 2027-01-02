//! Presets: los de fábrica y los propios, que se guardan en un archivo del
//! usuario (sirven en todos los proyectos).

use crate::file::{FORMAT, PresetEntry, PresetFile, params_of, read_params};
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

/// El primero es el de una máquina nueva.
const FACTORY: [(&str, Set); 28] = [
    ("acid bass", &[(Wav2, 44), (Fin2, 69), (Vco1, 100), (Vco2, 80), (Sub, 64), (Subw, 0), (Freq, 51), (Reso, 70), (Fenv, 110), (Ktrk, 127), (Fvel, 40), (Fdec, 44), (Fsus, 12), (Frel, 38), (Glid, 38), (Lflt, 0), (Vvel, 40)]),
    ("tb saw", &[(Vco1, 127), (Vco2, 0), (Sub, 0), (Freq, 44), (Reso, 104), (Fenv, 104), (Fdec, 50), (Dec, 88), (Sus, 70), (Rel, 12), (Fdrv, 50), (Glid, 34)]),
    ("tb square", &[(Wav1, 127), (Vco1, 120), (Vco2, 0), (Sub, 0), (Freq, 42), (Reso, 108), (Fenv, 106), (Fdec, 46), (Dec, 88), (Sus, 70), (Rel, 12), (Fdrv, 60), (Glid, 34)]),
    ("round sub", &[(Vco1, 30), (Vco2, 0), (Sub, 127), (Subw, 0), (Freq, 48), (Reso, 0), (Fenv, 70), (Fdec, 40), (Sus, 120), (Rel, 24), (Drv, 30), (Vol, 110)]),
    ("taurus", &[(Fin2, 71), (Vco1, 110), (Vco2, 110), (Sub, 40), (Freq, 50), (Reso, 24), (Fenv, 84), (Fdec, 74), (Fsus, 50), (Dec, 90), (Sus, 110), (Rel, 60), (Gleg, 0), (Glid, 30)]),
    ("moog pluck", &[(Fin2, 68), (Vco1, 100), (Vco2, 90), (Sub, 50), (Freq, 40), (Reso, 30), (Fenv, 112), (Fdec, 40), (Dec, 56), (Sus, 0), (Rel, 36)]),
    ("rubber", &[(Wav1, 127), (Wav2, 127), (Fin2, 72), (Freq, 38), (Reso, 66), (Fenv, 104), (Fatk, 20), (Fdec, 46), (Dec, 70), (Sus, 60), (Glid, 44)]),
    ("reese", &[(Fin2, 82), (Vco1, 110), (Vco2, 110), (Sub, 60), (Subw, 0), (Nsyn, 0), (Freq, 62), (Reso, 10), (Fenv, 64), (Sus, 127), (Rel, 30), (Fdrv, 70), (Lflt, 24), (Rate, 32), (Lkey, 0)]),
    ("wobble", &[(Wav1, 70), (Wav2, 127), (Fin2, 74), (Vco1, 110), (Vco2, 100), (Sub, 80), (Subw, 0), (Freq, 46), (Reso, 50), (Fenv, 64), (Sus, 127), (Lflt, 88), (Rate, 88), (Lkey, 0), (Fdrv, 70)]),
    ("growl", &[(Hsyn, 1), (Tun2, 31), (Vco1, 40), (Vco2, 120), (Sub, 70), (Freq, 54), (Reso, 54), (Fenv, 96), (Fdec, 60), (Fsus, 40), (Lpit, 50), (Lvc2, 1), (Rate, 80), (Fdrv, 80), (Sus, 120)]),
    ("sync lead", &[(Hsyn, 1), (Tun2, 36), (Vco1, 20), (Vco2, 127), (Sub, 0), (Freq, 88), (Reso, 20), (Fenv, 76), (Wave, 5), (Lpit, 90), (Lvc2, 1), (Fdec, 70), (Sus, 120), (Oct, 3), (Glid, 40)]),
    ("fifth stab", &[(Tun2, 31), (Fin2, 64), (Vco1, 110), (Vco2, 90), (Sub, 50), (Freq, 52), (Reso, 40), (Fenv, 100), (Fdec, 42), (Dec, 52), (Sus, 0), (Rel, 42)]),
    ("octaves", &[(Tun2, 36), (Fin2, 66), (Vco1, 100), (Vco2, 60), (Sub, 40), (Freq, 56), (Reso, 36), (Fenv, 96), (Fdec, 38), (Sus, 60), (Rel, 20)]),
    ("hollow", &[(Wav1, 127), (Wav2, 127), (Fin2, 66), (Vco1, 100), (Vco2, 40), (Sub, 0), (Freq, 64), (Reso, 20), (Fenv, 74), (Ktrk, 127), (Sus, 110), (Rel, 30)]),
    ("soft 12", &[(Pole, 1), (Vco1, 80), (Vco2, 70), (Sub, 50), (Freq, 46), (Reso, 30), (Fenv, 84), (Fdec, 60), (Sus, 100), (Rel, 40)]),
    ("bright 12", &[(Pole, 1), (Vco1, 100), (Vco2, 90), (Sub, 30), (Freq, 58), (Reso, 60), (Fenv, 100), (Fdec, 48), (Sus, 80), (Rel, 24)]),
    ("dub", &[(Vco1, 20), (Vco2, 0), (Sub, 127), (Subw, 0), (Subo, 0), (Oct, 2), (Freq, 40), (Reso, 0), (Fenv, 64), (Dec, 92), (Sus, 90), (Rel, 50), (Glid, 50), (Vol, 115)]),
    ("808 slide", &[(Vco1, 0), (Vco2, 0), (Sub, 127), (Subw, 0), (Oct, 3), (Freq, 70), (Reso, 0), (Fenv, 64), (Dec, 96), (Sus, 0), (Rel, 90), (Glid, 60), (Drv, 60), (Vol, 115)]),
    ("hoover low", &[(Wav1, 40), (Wav2, 90), (Fin2, 90), (Sub, 90), (Subo, 1), (Freq, 70), (Reso, 20), (Fenv, 70), (Lpit, 30), (Rate, 96), (Glid, 56), (Gleg, 0), (Gtyp, 1), (Sus, 120), (Rel, 50)]),
    ("rave", &[(Vco1, 127), (Vco2, 127), (Fin2, 78), (Sub, 60), (Freq, 60), (Reso, 80), (Fenv, 106), (Fdec, 54), (Fdrv, 110), (Drv, 70), (Sus, 80), (Vol, 90)]),
    ("dirty", &[(Wav1, 30), (Wav2, 127), (Fin2, 70), (Sub, 90), (Freq, 48), (Reso, 50), (Fenv, 90), (Fdec, 50), (Fdrv, 127), (Drv, 110), (Nois, 20), (Vol, 84)]),
    ("noise kick", &[(Vco1, 0), (Vco2, 0), (Sub, 127), (Subw, 0), (Oct, 3), (Nois, 14), (Freq, 44), (Reso, 20), (Fenv, 112), (Fdec, 22), (Wave, 5), (Lpit, 127), (Dec, 52), (Sus, 0), (Rel, 46), (Drv, 50), (Vol, 115)]),
    ("zap", &[(Wave, 5), (Lpit, 120), (Vco1, 90), (Vco2, 0), (Sub, 0), (Freq, 70), (Reso, 50), (Fdec, 34), (Fenv, 100), (Dec, 50), (Sus, 0), (Rel, 40)]),
    ("wind", &[(Vco1, 0), (Vco2, 0), (Sub, 0), (Nois, 127), (Freq, 62), (Reso, 100), (Fenv, 74), (Lflt, 50), (Rate, 40), (Lkey, 0), (Atk, 80), (Sus, 127), (Rel, 80), (Vol, 110)]),
    ("s&h bass", &[(Wav1, 127), (Vco1, 100), (Vco2, 40), (Sub, 50), (Wave, 4), (Rate, 112), (Lflt, 60), (Lkey, 0), (Freq, 52), (Reso, 72), (Fenv, 70), (Sus, 110)]),
    ("vibrato", &[(Wav1, 50), (Vco1, 110), (Vco2, 50), (Sub, 0), (Freq, 74), (Reso, 24), (Fenv, 76), (Lsyn, 0), (Rate, 97), (Lpit, 20), (Lkey, 0), (Oct, 3), (Glid, 46), (Sus, 120), (Rel, 34)]),
    ("pedal", &[(Fin2, 67), (Vco1, 90), (Vco2, 90), (Sub, 90), (Subo, 1), (Freq, 44), (Reso, 16), (Fenv, 70), (Atk, 36), (Sus, 127), (Rel, 70)]),
    ("filter in", &[(Vco1, 0), (Vco2, 0), (Sub, 0), (Ext, 100), (Freq, 64), (Reso, 50), (Fenv, 84), (Fdec, 56), (Fsus, 40), (Ktrk, 0), (Sus, 127), (Rel, 40)]),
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
    v
}

/// El pattern que trae una máquina nueva.
pub fn default_pattern() -> Pattern {
    let (name, set) = FACTORY[0];
    Pattern { sound: Name::new(name), values: patch(set), ..Pattern::default() }
}

/// Todos los patterns, de fábrica: el mismo, compartido hasta que se toca.
pub(crate) fn blank_patterns() -> Vec<Arc<Pattern>> {
    let blank = Arc::new(default_pattern());
    (0..PATTERNS).map(|_| Arc::clone(&blank)).collect()
}

/// Dónde se guardan los propios.
pub(crate) fn user_file() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".telesintesis").join("teletaur.presets"))
}

pub(crate) fn read(path: &Path) -> Result<Vec<Preset>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let file: PresetFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(file.preset.iter().map(|p| Preset { name: p.name.clone(), values: read_params(&p.params, &mut Vec::new()) }).collect())
}

/// Escribe todos los propios: primero al lado y después en su lugar, para no
/// dejar nunca el archivo por la mitad.
pub(crate) fn write(path: &Path, presets: &[Preset]) -> Result<(), String> {
    let file = PresetFile { format: FORMAT, preset: presets.iter().map(|p| PresetEntry { name: p.name.clone(), params: params_of(&p.values) }).collect() };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{Block, Mono, NoteOn};

    #[test]
    fn every_factory_preset_sounds_and_none_is_too_loud() {
        for p in factory() {
            let mut m = Mono::new(48_000.0);
            m.note_on(NoteOn { note: FIRST_NOTE, velocity: 0.8, accent: 0.0, legato: false, gate: 24_000 }, &p.values, &EMPTY_LOCKS);
            let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
            let wave: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.03).sin() * 0.3).collect();
            m.render(&mut l, &mut r, &Block { ext: &wave, ..Block::FREE });
            let peak = l.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            // Lo más fuerte que suena en 50 ms: lo que se percibe.
            let loud = l.chunks(2400).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).fold(0.0, f32::max);
            println!("{:<12} pico {peak:.2} fuerza {loud:.3}", p.name);
            assert!(peak < 1.0 && loud > 0.06, "{}: pico {peak}, fuerza {loud}", p.name);
        }
    }

    #[test]
    fn factory_names_are_not_repeated_and_fit() {
        let all = factory();
        for (i, p) in all.iter().enumerate() {
            assert_eq!(Name::new(&p.name).as_str(), p.name);
            assert!(all[i + 1..].iter().all(|q| q.name != p.name && q.values != p.values), "{}", p.name);
        }
    }

    #[test]
    fn own_presets_survive_the_file() {
        let dir = std::env::temp_dir().join(format!("teletaur-presets-{}", std::process::id()));
        let path = dir.join("teletaur.presets");
        assert_eq!(read(&path), Ok(Vec::new()));
        let mine = vec![Preset { name: "bajo ñ".into(), values: factory()[3].values }, factory()[0].clone()];
        write(&path, &mine).unwrap();
        assert_eq!(read(&path).unwrap(), mine);
        std::fs::write(&path, "preset = 3").unwrap();
        assert!(read(&path).is_err(), "un archivo roto se avisa");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
