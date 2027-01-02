//! Los kits y sonidos de fábrica, y los sonidos propios, que se guardan en un
//! archivo del usuario y sirven en todos los proyectos.
//!
//! Un kit de fábrica sin tocar no se escribe en el proyecto: si cambiara acá,
//! cambiaría en los proyectos que lo usan. Los nuevos se suman al final.

use crate::file::{FORMAT, PresetFile, read_sound, sound_file};
use crate::model::Param::*;
use crate::model::*;
use crate::models::Model::{self, *};
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Set = &'static [(Param, u8)];

/// Un sonido con su nombre.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub sound: Sound,
}

fn sound(model: Model, set: Set) -> Sound {
    let mut s = Sound::new(model);
    for &(p, v) in set {
        s.values[p as usize] = p.clamp(model, v as i32);
    }
    s
}

type Pads = [(Model, Set); TRACKS];

/// El primero es el que trae una máquina nueva.
const KITS_MADE: [(&str, Pads); 8] = [
    ("studio", [
        (BdHard, &[]), (SdNatural, &[(SndR, 30)]), (RsClassic, &[(Choke, 2), (Vol, 90)]), (CpClassic, &[(Choke, 2), (SndR, 44)]),
        (BtClassic, &[(Vol, 94)]), (XtClassic, &[(S1, 57), (Pan, 46)]), (XtClassic, &[(S1, 64)]), (XtClassic, &[(S1, 71), (Pan, 82)]),
        (ChMetallic, &[(Choke, 1), (Pan, 72), (Vol, 80)]), (OhMetallic, &[(Choke, 1), (Pan, 72), (Vol, 80)]), (CyRide, &[(Pan, 50), (Vol, 84)]), (CbClassic, &[(Vol, 76), (Pan, 76)]),
        (HhBasic, &[(S1, 76), (S2, 34), (S4, 0), (Atk, 12), (Vol, 74), (Pan, 54)]), (UtImpulse, &[(S2, 54), (Type, 2), (Freq, 102), (Reso, 100), (Vol, 120)]), (SyDual, &[(Vol, 84), (SndD, 50)]), (UtNoise, &[(Vol, 76), (SndR, 50)]),
    ]),
    ("eight", [
        (BdClassic, &[(S2, 96), (S5, 52)]), (SdClassic, &[(S3, 62), (S5, 46)]), (RsClassic, &[(S6, 0), (Choke, 2)]), (CpClassic, &[(S2, 62), (Choke, 2), (SndR, 30)]),
        (BtClassic, &[(S2, 88), (S4, 0)]), (XtClassic, &[(S1, 55), (S6, 12), (Pan, 46)]), (XtClassic, &[(S1, 62), (S6, 12)]), (XtClassic, &[(S1, 69), (S6, 12), (Pan, 82)]),
        (ChClassic, &[(Choke, 1), (Vol, 84)]), (OhClassic, &[(Choke, 1), (Vol, 84)]), (CyClassic, &[(Vol, 80)]), (CbClassic, &[(Vol, 80)]),
        (HhBasic, &[(S2, 26), (S3, 90), (Atk, 14), (Vol, 72)]), (RsClassic, &[(S1, 88), (S2, 34), (S3, 90), (S6, 0), (S7, 0)]), (SyDual, &[(S2, 74), (S4, 76)]), (UtNoise, &[(S3, 90), (Vol, 74)]),
    ]),
    ("nine", [
        (BdSharp, &[(S2, 54), (S5, 84)]), (SdHard, &[(S3, 40), (S5, 56)]), (RsHard, &[(Choke, 2)]), (CpClassic, &[(S4, 64), (Choke, 2), (SndR, 24)]),
        (BtClassic, &[(S5, 2)]), (XtClassic, &[(S1, 60), (S3, 60), (Pan, 46)]), (XtClassic, &[(S1, 67), (S3, 60)]), (XtClassic, &[(S1, 74), (S3, 60), (Pan, 82)]),
        (ChMetallic, &[(S1, 70), (Choke, 1), (Vol, 84)]), (OhMetallic, &[(S1, 70), (S2, 72), (Choke, 1), (Vol, 84)]), (CyMetallic, &[(S2, 100), (Vol, 84)]), (CyRide, &[(S4, 2), (Vol, 84)]),
        (HhBasic, &[(S2, 28), (Vol, 74)]), (RsClassic, &[(S1, 82)]), (SyRaw, &[(S5, 2), (S6, 2), (S4, 71), (Freq, 92), (Dec, 40)]), (UtNoise, &[(S2, 70), (Vol, 74)]),
    ]),
    ("velvet", [
        (BdSilky, &[]), (SdAcoustic, &[(Vol, 90), (SndR, 40)]), (RsClassic, &[(S3, 30), (Choke, 2), (SndR, 50)]), (CpClassic, &[(S1, 48), (S6, 70), (Choke, 2), (SndR, 60)]),
        (BtClassic, &[(S1, 60), (S4, 40)]), (XtClassic, &[(S1, 54), (S5, 44), (Pan, 46), (SndR, 30)]), (XtClassic, &[(S1, 61), (S5, 44), (SndR, 30)]), (XtClassic, &[(S1, 68), (S5, 44), (Pan, 82), (SndR, 30)]),
        (HhBasic, &[(S3, 40), (Choke, 1), (Vol, 74), (Pan, 72)]), (HhBasic, &[(S2, 70), (S3, 40), (Choke, 1), (Vol, 74), (Pan, 72)]), (CyRide, &[(S4, 1), (Vol, 80), (SndR, 40)]), (CbClassic, &[(S1, 58), (Vol, 66), (SndR, 50)]),
        (UtNoise, &[(S1, 118), (S6, 100), (S2, 34), (S7, 30), (Vol, 74)]), (RsClassic, &[(S1, 84), (S3, 20), (S7, 20), (Vol, 84), (SndR, 50)]), (SyDual, &[(S3, 40), (S4, 71), (Vol, 80), (SndR, 60)]), (UtNoise, &[(S2, 90), (S7, 80), (Vol, 66), (SndR, 80)]),
    ]),
    ("machine", [
        (BdFm, &[(S3, 76), (Over, 40)]), (SdFm, &[(S7, 84), (Over, 30)]), (RsHard, &[(S3, 80), (Choke, 2)]), (CpClassic, &[(S3, 84), (S4, 90), (Over, 30), (Choke, 2)]),
        (BtClassic, &[(S3, 80), (S5, 3), (Over, 50)]), (SdFm, &[(S1, 48), (S6, 10), (Pan, 46)]), (SdFm, &[(S1, 55), (S6, 10)]), (SdFm, &[(S1, 62), (S6, 10), (Pan, 82)]),
        (HhLab, &[(S2, 26), (S3, 80), (Choke, 1), (Vol, 84)]), (HhLab, &[(S2, 70), (S3, 80), (Choke, 1), (Vol, 84)]), (CyMetallic, &[(S1, 50), (Vol, 84)]), (CbMetallic, &[(Vol, 84), (SndD, 30)]),
        (HhBasic, &[(S1, 80), (S2, 26), (S4, 70), (Atk, 8), (Over, 20), (Vol, 76)]), (CbMetallic, &[(S1, 88), (S2, 24), (Vol, 80)]), (SyRaw, &[(S3, 30), (S5, 4), (S6, 3), (S4, 52), (Freq, 80), (Fenv, 90)]), (UtNoise, &[(Sbr, 0), (S5, 90), (S3, 20), (Over, 40), (Vol, 70)]),
    ]),
    ("arcade", [
        (SyChip, &[(S1, 42), (S2, 46), (S3, 1), (S4, 110), (S5, 52), (S6, 46), (S7, 40)]), (UtNoise, &[(S2, 46), (S1, 104)]), (SyChip, &[(S1, 88), (S2, 20), (S3, 3), (Choke, 2)]), (UtNoise, &[(S2, 38), (S3, 100), (Choke, 2)]),
        (SyChip, &[(S1, 54), (S2, 54), (S3, 3), (S4, 90), (S5, 60), (S6, 56), (S7, 52)]), (SyChip, &[(S1, 57), (S2, 50), (S3, 1), (S4, 100), (S5, 61), (S6, 58), (S7, 55)]), (SyChip, &[(S1, 64), (S2, 50), (S3, 1), (S4, 100), (S5, 61), (S6, 58), (S7, 55)]), (SyChip, &[(S1, 71), (S2, 50), (S3, 1), (S4, 100), (S5, 61), (S6, 58), (S7, 55)]),
        (UtNoise, &[(S2, 22), (S6, 110), (Choke, 1), (Vol, 84)]), (UtNoise, &[(S2, 58), (S6, 104), (Choke, 1), (Vol, 84)]), (UtNoise, &[(S2, 92), (S6, 96), (Vol, 74)]), (SyChip, &[(S1, 95), (S2, 44), (S3, 3), (S4, 40), (S5, 69), (S6, 64), (S7, 69)]),
        (UtNoise, &[(S2, 26), (S6, 114), (S7, 20), (Vol, 74)]), (SyChip, &[(S1, 100), (S2, 22), (S3, 4)]), (SyChip, &[(S3, 4), (S5, 67), (S6, 71), (S7, 76), (SndD, 40)]), (UtNoise, &[(S2, 80), (S3, 20), (S4, 90), (Vol, 80)]),
    ]),
    ("room", [
        (BdAcoustic, &[(SndR, 24)]), (SdAcoustic, &[(SndR, 40)]), (RsHard, &[(S4, 50), (S5, 10), (Choke, 2), (SndR, 40)]), (CpClassic, &[(S6, 90), (Choke, 2), (SndR, 60)]),
        (BdAcoustic, &[(S1, 70), (S2, 62), (Vol, 90), (SndR, 24)]), (XtClassic, &[(S1, 56), (S3, 24), (S6, 50), (Pan, 46), (SndR, 36)]), (XtClassic, &[(S1, 62), (S3, 24), (S6, 50), (SndR, 36)]), (XtClassic, &[(S1, 68), (S3, 24), (S6, 50), (Pan, 82), (SndR, 36)]),
        (HhBasic, &[(S4, 40), (Choke, 1), (Pan, 74), (Vol, 78), (SndR, 20)]), (HhBasic, &[(S2, 72), (S4, 40), (Choke, 1), (Pan, 74), (Vol, 78), (SndR, 20)]), (CyRide, &[(Vol, 84), (SndR, 30)]), (CbClassic, &[(S2, 40), (Vol, 76), (SndR, 36)]),
        (HhBasic, &[(S1, 82), (S2, 30), (S4, 0), (Atk, 14), (Vol, 72), (SndR, 30)]), (RsClassic, &[(S1, 82), (S4, 70), (S7, 30), (SndR, 40)]), (SyDual, &[(S5, 1), (S3, 40), (Vol, 80), (SndR, 50)]), (UtNoise, &[(S2, 74), (S7, 40), (Vol, 70), (SndR, 60)]),
    ]),
    ("warehouse", [
        (BdHard, &[(S2, 70), (S5, 84), (Over, 56), (SndR, 20)]), (SdHard, &[(Over, 50), (S5, 62)]), (RsHard, &[(S4, 100), (Over, 30), (Choke, 2), (SndD, 40)]), (CpClassic, &[(Over, 40), (S2, 62), (Choke, 2), (SndR, 50)]),
        (BdFm, &[(S1, 60), (S2, 80), (S3, 70), (Freq, 60), (SndR, 70)]), (XtClassic, &[(S1, 52), (S3, 60), (Over, 40), (SndD, 30)]), (XtClassic, &[(S1, 59), (S3, 60), (Over, 40), (SndD, 30)]), (XtClassic, &[(S1, 66), (S3, 60), (Over, 40), (SndD, 30)]),
        (ChMetallic, &[(S1, 72), (Over, 40), (Choke, 1), (Vol, 78)]), (OhMetallic, &[(S1, 72), (S2, 60), (Over, 40), (Choke, 1), (Vol, 78)]), (CyMetallic, &[(S2, 104), (Over, 30), (Vol, 74)]), (CbMetallic, &[(S1, 54), (Over, 30), (Vol, 80), (SndD, 50)]),
        (UtNoise, &[(S2, 28), (S6, 108), (S7, 24), (Vol, 78)]), (UtImpulse, &[(S2, 50), (Type, 2), (Freq, 94), (Reso, 104), (Vol, 120), (SndD, 50)]), (SyRaw, &[(S4, 64), (S5, 2), (S6, 2), (Freq, 66), (Reso, 50), (Fenv, 96), (Dec, 36), (SndD, 60)]), (UtNoise, &[(S2, 100), (S3, 96), (S4, 110), (S7, 70), (Vol, 70), (SndR, 80)]),
    ]),
];

fn made(n: usize) -> Kit {
    let (name, pads) = &KITS_MADE[n];
    // Las perillas de la miniatura: lo que más se mueve de cada familia.
    let macros = [(0, S2), (0, S5), (1, S3), (1, Freq), (9, S2), (8, Freq), (14, Freq), (14, SndD)].map(Some);
    Kit {
        name: Name::new(name),
        sounds: pads.map(|(model, set)| sound(model, set)),
        scenes: std::array::from_fn(|_| Arc::new(Scene::default())),
        sides: [0, 1],
        sends: ALL_SENDS.map(tele_dsp::sends::Send::default_value),
        macros,
    }
}

pub fn default_kit() -> Kit {
    made(0)
}

pub fn factory_kits() -> Vec<Kit> {
    (0..KITS_MADE.len()).map(made).collect()
}

/// Los kits de un proyecto nuevo: los de fábrica y, en los lugares libres, el
/// primero sin nombre.
pub(crate) fn blank_kits() -> Vec<Arc<Kit>> {
    let free = Arc::new(Kit { name: Name::default(), ..default_kit() });
    factory_kits().into_iter().map(Arc::new).chain(std::iter::repeat(free)).take(KITS).collect()
}

pub(crate) fn blank_patterns() -> Vec<Arc<Pattern>> {
    let blank = Arc::new(Pattern::default());
    (0..PATTERNS).map(|_| Arc::clone(&blank)).collect()
}

const SOUNDS: [(&str, Model, Set); 22] = [
    ("deep kick", BdClassic, &[(S1, 60), (S2, 102), (S5, 60)]),
    ("punch kick", BdHard, &[(S3, 44), (S5, 88), (Over, 34)]),
    ("click kick", BdSharp, &[(S2, 44), (S7, 110)]),
    ("rubber kick", BdFm, &[(S3, 34), (S5, 70), (S7, 76)]),
    ("rumble", BdFm, &[(S2, 92), (S3, 60), (Freq, 58), (SndR, 90)]),
    ("tight snare", SdNatural, &[(S2, 36), (S3, 38), (S5, 76)]),
    ("noise snare", SdHard, &[(S5, 70), (S6, 120), (Over, 40)]),
    ("rim echo", RsClassic, &[(SndD, 70)]),
    ("loose clap", CpClassic, &[(S6, 100), (S3, 70), (SndR, 50)]),
    ("dub tom", XtClassic, &[(S1, 52), (S2, 80), (SndD, 70)]),
    ("zap", XtClassic, &[(S1, 88), (S3, 127), (S4, 70), (S6, 0)]),
    ("dry hat", ChClassic, &[(S2, 14), (S3, 90)]),
    ("pedal hat", HhBasic, &[(S2, 20), (S3, 50), (S4, 50)]),
    ("dark crash", CyClassic, &[(S2, 110), (S3, 30), (Freq, 104)]),
    ("bell", CbMetallic, &[(S1, 84), (S2, 80), (S3, 20), (SndR, 50)]),
    ("shaker", HhBasic, &[(S1, 76), (S2, 34), (S4, 0), (Atk, 30)]),
    ("clave", UtImpulse, &[(S2, 54), (Type, 2), (Freq, 102), (Reso, 100), (Vol, 120)]),
    ("bass note", SyRaw, &[(S1, 52), (S5, 2), (S6, 3), (Freq, 74), (Fenv, 92), (Fdec, 40), (Dec, 34)]),
    ("siren", SyRaw, &[(S2, 110), (S5, 1), (S6, 1), (Dst, S1 as u8 + 1), (Wav, 1), (Mul, 4), (Dep, 74)]),
    ("chip chord", SyChip, &[(S3, 3), (S4, 84), (S5, 68), (S6, 71), (S7, 76)]),
    ("riser", UtNoise, &[(S2, 120), (S7, 127), (S3, 90), (SndR, 70)]),
    ("wind", UtNoise, &[(S1, 80), (S2, 120), (S5, 70), (S7, 110), (Dst, Freq as u8 + 1), (Type, 2), (Freq, 84), (Dep, 84), (Mul, 1)]),
];

/// Los de fábrica: cada modelo como sale y después los hechos.
pub fn factory() -> Vec<Preset> {
    let plain = Model::ALL.iter().map(|&m| Preset { name: m.name().into(), sound: Sound::new(m) });
    plain.chain(SOUNDS.iter().map(|(name, m, set)| Preset { name: (*name).into(), sound: Sound { name: Name::new(name), ..sound(*m, set) } })).collect()
}

/// Dónde se guardan los propios.
pub(crate) fn user_file() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".telesintesis").join("teledrumz.presets"))
}

pub(crate) fn read(path: &Path) -> Result<Vec<Preset>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let file: PresetFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    file.sound.iter().map(|s| Ok(Preset { name: s.name.clone(), sound: read_sound(s, &mut Vec::new()).map_err(|e| format!("{}: {e}", path.display()))? })).collect()
}

/// Escribe todos los propios: primero al lado y después en su lugar, para no
/// dejar nunca el archivo por la mitad.
pub(crate) fn write(path: &Path, presets: &[Preset]) -> Result<(), String> {
    let file = PresetFile { format: FORMAT, sound: presets.iter().map(|p| sound_file(0, &p.sound)).collect() };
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
    use crate::voice::{Block, CONTROL, Hit, Mix, Voice};
    use tele_dsp::parts::Lfo;

    /// El pico de un pad del kit, tocado fuerte, y si terminó en `secs`.
    fn peak(kit: &Kit, pad: usize, secs: f32) -> (f32, bool) {
        let b = Block { tempo: 120.0, level: 1.0, a4: 440.0, pool: &[] };
        let mut v = Voice::default();
        v.start(0, kit, pad, &Hit { vel: 1.0, gate: 6000, age: 1 }, &EMPTY_LOCKS, 0, &Lfo::new(1), &b, 48_000.0);
        let mut top = 0.0f32;
        for _ in 0..(secs * 48_000.0) as usize / CONTROL {
            let mut mix = Mix::SILENT;
            v.render(&mut mix, CONTROL, &b);
            top = mix.main.iter().flatten().fold(top, |a, x| a.max(x.abs()));
        }
        (top, !v.active)
    }

    #[test]
    fn every_factory_sound_is_heard_at_a_sane_level_and_ends() {
        let mut kit = default_kit();
        let sounds = factory().into_iter().map(|p| (p.name, p.sound));
        let pads = factory_kits().into_iter().flat_map(|k| (0..TRACKS).map(move |t| (format!("{} {}", k.name.as_str(), PAD_NAMES[t]), k.sounds[t])));
        for (name, s) in sounds.chain(pads) {
            kit.sounds[0] = s;
            let (p, ended) = peak(&kit, 0, 12.0);
            // Los del primer teledrumz quedan como eran, también de fuertes.
            let top = if s.model.legacy().is_some() { 3.2 } else { 2.4 };
            assert!((0.12..top).contains(&p) && ended, "{name}: pico {p:.2}, terminó {ended}");
        }
    }

    #[test]
    fn own_sounds_come_back_from_their_file() {
        let path = std::env::temp_dir().join(format!("teledrumz-presets-{}", std::process::id())).join("x.presets");
        assert_eq!(read(&path), Ok(Vec::new()));
        let mut own: Vec<Preset> = factory().into_iter().rev().take(3).collect();
        own[1].sound.values[Param::Smp as usize] = 0;
        write(&path, &own).unwrap();
        assert_eq!(read(&path), Ok(own));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
