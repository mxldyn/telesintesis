//! Slices de un sample: cómo se crean (rejilla, detección de golpes) y el
//! archivo que los guarda al lado del audio.
//!
//! El archivo acompañante (`break.wav.tele`) guarda sólo definiciones del
//! sample; lo que es de la pista (volumen, efectos, qué slice dispara) queda
//! en el proyecto.

use crate::model::MAX_SLICES;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Un slice: inicio y fin como fracciones 0..1 del sample y, si tiene loop,
/// dónde empieza, como fracción 0..1 del propio slice (0 = da vueltas
/// entero; 0.5 = repite su segunda mitad). El loop va siempre hasta el fin.
pub type Slice = (f32, f32, Option<f32>);

/// Lo más tarde que puede empezar el loop de un slice (fracción del slice).
pub const LOOP_LAST: f32 = 0.995;

/// Puntos de loop que se ofrecen en el menú: fracciones del slice.
pub const LOOP_POINTS: [(u8, u8); 11] = [(0, 1), (1, 8), (1, 4), (1, 3), (3, 8), (1, 2), (5, 8), (2, 3), (3, 4), (7, 8), (15, 16)];

/// Dónde empieza el loop del slice, como fracción 0..1 del sample.
pub fn loop_start(s: &Slice) -> Option<f32> {
    s.2.map(|l| s.0 + (s.1 - s.0) * l)
}

/// El punto de loop como se lee: «1/2» si es una de las fracciones del menú
/// (0 = «START», el slice entero), si no su porcentaje; «—» sin loop.
pub fn loop_label(l: Option<f32>) -> String {
    let Some(l) = l else { return "—".into() };
    match LOOP_POINTS.iter().find(|&&(n, d)| (l - n as f32 / d as f32).abs() < 1e-3) {
        Some((0, _)) => "START".into(),
        Some((n, d)) => format!("{n}/{d}"),
        None => format!("{:.0}%", l * 100.0),
    }
}

/// `n` slices iguales.
pub fn grid(n: usize) -> Vec<Slice> {
    let n = n.clamp(1, MAX_SLICES);
    (0..n).map(|i| (i as f32 / n as f32, (i + 1) as f32 / n as f32, None)).collect()
}

/// Dónde empieza cada golpe del audio, como fracción 0..1, todos (sin el
/// tope de `MAX_SLICES`): para el estirado por golpes.
pub fn onsets(data: &[f32], sample_rate: f32, sensitivity: u8) -> Vec<f32> {
    let n = data.len().max(1);
    detect(data, sample_rate, sensitivity).iter().map(|&(i, _)| (i * HOP) as f32 / n as f32).collect()
}

const HOP: usize = 256;

/// Los golpes del audio: (ventana en que arranca, fuerza).
fn detect(data: &[f32], sample_rate: f32, sensitivity: u8) -> Vec<(usize, f32)> {
    let n = data.len();
    if n < HOP * 4 {
        return Vec::new();
    }
    let energy: Vec<f32> = data.chunks(HOP).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let peak = energy.iter().copied().fold(0.0f32, f32::max);
    if peak <= 1e-6 {
        return Vec::new();
    }
    let s = sensitivity.clamp(1, 9) as f32;
    // Cuánto tiene que crecer respecto de lo que venía sonando.
    let ratio = 4.0 - s * 0.3;
    let floor = peak * (0.22 - s * 0.02);
    let gap = ((0.04 * sample_rate) as usize / HOP).max(1);
    let mut onsets: Vec<(usize, f32)> = Vec::new();
    let mut last = None::<usize>;
    for i in 0..energy.len() {
        let from = i.saturating_sub(6);
        let before = if i == from { 0.0 } else { energy[from..i].iter().sum::<f32>() / (i - from) as f32 };
        let rise = energy[i] / before.max(peak * 0.01);
        if energy[i] > floor && rise > ratio && last.is_none_or(|l| i - l >= gap) {
            onsets.push((i, rise * energy[i]));
            last = Some(i);
        }
    }
    onsets
}

/// El cruce por cero más cercano al cuadro `at` (en la mezcla de los dos
/// canales), buscando hasta `reach` cuadros para cada lado: el cuadro del
/// cruce que queda más cerca del cero. Cortar ahí no hace clic. `None` si
/// no hay ninguno tan cerca (silencio digital cuenta como cero).
pub fn zero_crossing(sample: &tele_dsp::Sample, at: usize, reach: usize) -> Option<usize> {
    let n = sample.len();
    if n < 2 {
        return None;
    }
    let at = at.min(n - 1);
    let mono = |i: usize| {
        let (l, r) = sample.frame(i);
        (l + r) * 0.5
    };
    // ¿Hay un cruce entre i y i + 1? Devuelve el más bajo de los dos.
    let cross = |i: usize| -> Option<usize> {
        let (a, b) = (mono(i), mono(i + 1));
        if a == 0.0 {
            Some(i)
        } else if (a < 0.0) != (b < 0.0) || b == 0.0 {
            Some(if a.abs() <= b.abs() { i } else { i + 1 })
        } else {
            None
        }
    };
    for d in 0..=reach {
        let right = (at + d + 1 < n).then(|| cross(at + d)).flatten();
        let left = (d > 0 && at >= d).then(|| cross(at - d)).flatten();
        // Si aparecen dos a la misma distancia, el más cercano a `at`.
        match (left, right) {
            (Some(l), Some(r)) => return Some(if at.abs_diff(l) <= at.abs_diff(r) { l } else { r }),
            (Some(i), None) | (None, Some(i)) => return Some(i),
            _ => {}
        }
        if d >= at && at + d + 1 >= n {
            break;
        }
    }
    None
}

/// Deja los slices válidos: dentro del sample, con largo, ordenados y no más
/// de `MAX_SLICES`.
/// Los slices de un sample al que se le cambia el tempo de `from` a `to`
/// BPM: cada borde queda en el mismo tiempo musical (contado desde el
/// principio), así que se corren en proporción. Lo que cae después del
/// final se recorta o sale.
pub fn retempo(slices: &[Slice], from: f32, to: f32) -> Vec<Slice> {
    if from <= 0.0 || to <= 0.0 {
        return slices.to_vec();
    }
    let k = from / to;
    tidy(slices.iter().map(|&(a, b, l)| (a * k, b * k, l)).collect())
}

pub fn tidy(mut slices: Vec<Slice>) -> Vec<Slice> {
    for s in slices.iter_mut() {
        let (a, b) = (s.0.clamp(0.0, 1.0), s.1.clamp(0.0, 1.0));
        *s = (a.min(b), a.max(b), s.2.filter(|l| l.is_finite()).map(|l| l.clamp(0.0, LOOP_LAST)));
    }
    slices.retain(|s| s.1 - s.0 > 1e-6);
    slices.sort_by(|a, b| a.0.total_cmp(&b.0));
    slices.truncate(MAX_SLICES);
    slices
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
struct Sidecar {
    version: u8,
    /// Largo del audio cuando se guardó, en muestras.
    frames: u64,
    /// Inicio y fin de cada slice, en muestras.
    #[serde(default)]
    slices: Vec<[u64; 2]>,
    /// Dónde empieza el loop de cada slice, en muestras (−1 = no tiene).
    /// Ausente si ninguno tiene.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    loops: Vec<i64>,
    /// Sin slices: la muestra donde empieza el loop del sample entero.
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    whole_loop: Option<u64>,
    /// Tempo del sample, si el usuario lo definió (si no, se adivina).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tempo: Option<f32>,
    /// Espera de los disparos a mano: ausente = ya; 0 = el pattern; n = pasos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quant: Option<u16>,
}

/// Dónde vive el acompañante de un archivo de audio.
pub fn sidecar_path(audio: &Path) -> PathBuf {
    let mut name = audio.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".tele");
    audio.with_file_name(name)
}

/// Lee los slices guardados al lado del audio (vacío si no hay archivo).
pub fn load_sidecar(audio: &Path) -> Vec<Slice> {
    let Ok(text) = std::fs::read_to_string(sidecar_path(audio)) else { return Vec::new() };
    let Ok(f) = toml::from_str::<Sidecar>(&text) else { return Vec::new() };
    let frames = f.frames.max(1) as f64;
    let slice = |(i, s): (usize, &[u64; 2])| {
        // El loop, de muestras a fracción del slice.
        let at = f.loops.get(i).copied().filter(|&l| l >= s[0] as i64 && l < s[1] as i64);
        let l = at.map(|l| ((l - s[0] as i64) as f64 / (s[1] - s[0]) as f64) as f32);
        ((s[0] as f64 / frames) as f32, (s[1] as f64 / frames) as f32, l)
    };
    tidy(f.slices.iter().enumerate().map(slice).collect())
}

/// Tempo del sample guardado al lado del audio, si el usuario lo definió.
pub fn load_sidecar_tempo(audio: &Path) -> Option<f32> {
    let text = std::fs::read_to_string(sidecar_path(audio)).ok()?;
    toml::from_str::<Sidecar>(&text).ok()?.tempo.filter(|t| t.is_finite() && *t > 0.0)
}

/// El punto de loop del sample entero (fracción 0..1), si lo tiene.
pub fn load_sidecar_loop(audio: &Path) -> Option<f32> {
    let f = toml::from_str::<Sidecar>(&std::fs::read_to_string(sidecar_path(audio)).ok()?).ok()?;
    f.whole_loop.map(|l| (l as f64 / f.frames.max(1) as f64).clamp(0.0, LOOP_LAST as f64) as f32)
}

/// Espera de los disparos a mano guardada al lado del audio (`QUANT_*`).
pub fn load_sidecar_quant(audio: &Path) -> u8 {
    let quant = std::fs::read_to_string(sidecar_path(audio)).ok().and_then(|t| toml::from_str::<Sidecar>(&t).ok()).and_then(|f| f.quant);
    crate::model::quant_from_file(quant)
}

/// Guarda los slices, el tempo y la espera al lado del audio. Sin nada que
/// guardar, borra el archivo.
/// Encendido, no se escribe nada al lado de los archivos de audio (ni los
/// `.tele` ni las versiones estiradas): para las capturas de prueba, que
/// abren proyectos con samples de verdad.
pub static DRY_RUN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn save_sidecar(audio: &Path, frames: usize, slices: &[Slice], tempo: Option<f32>, quant: u8, whole: Option<f32>) -> std::io::Result<()> {
    if DRY_RUN.load(std::sync::atomic::Ordering::Relaxed) {
        return Ok(());
    }
    let path = sidecar_path(audio);
    let quant = crate::model::quant_to_file(quant);
    if slices.is_empty() && tempo.is_none() && quant.is_none() && whole.is_none() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let at = |x: f32| (x as f64 * frames as f64).round() as u64;
    let edges: Vec<[u64; 2]> = slices.iter().map(|s| [at(s.0), at(s.1)]).collect();
    let loops = if slices.iter().any(|s| s.2.is_some()) {
        let point = |(s, e): (&Slice, &[u64; 2])| s.2.map_or(-1, |l| (e[0] as f64 + (e[1] - e[0]) as f64 * l as f64).round() as i64);
        slices.iter().zip(&edges).map(point).collect()
    } else {
        Vec::new()
    };
    let f = Sidecar { version: 1, frames: frames as u64, slices: edges, loops, whole_loop: whole.map(at), tempo, quant };
    let text = toml::to_string(&f).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("tele.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)
}

#[cfg(test)]
mod zero_tests {
    use super::*;

    #[test]
    fn the_nearest_zero_crossing_is_found_on_either_side() {
        // Una senoidal de 100 cuadros por vuelta: cruza en 0, 50, 100...
        let data: Vec<f32> = (0..1000).map(|i| (i as f32 * std::f32::consts::TAU / 100.0 + 0.01).sin()).collect();
        let s = tele_dsp::Sample::from_mono("sin", 44_100.0, data);
        // Cerca de 150 cae en el cruce (donde la onda está más cerca de 0).
        let near = |at| zero_crossing(&s, at, 200).unwrap();
        for at in [140, 150, 160] {
            let z = near(at);
            assert!(z.abs_diff(150) <= 1, "{at} → {z}");
        }
        assert!(near(180).abs_diff(200) <= 1);
        // Al principio la onda arranca arriba: el primer cruce es el de 50.
        assert!(near(5).abs_diff(50) <= 1);
        // Con poco alcance, lejos de un cruce, no hay.
        assert_eq!(zero_crossing(&s, 125, 10), None);
        // El silencio cuenta como cero.
        let quiet = tele_dsp::Sample::from_mono("dc", 44_100.0, vec![0.5, 0.5, 0.0, 0.5]);
        assert_eq!(zero_crossing(&quiet, 0, 4), Some(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_covers_the_whole_sample() {
        let g = grid(16);
        assert_eq!(g.len(), 16);
        assert_eq!(g[0].0, 0.0);
        assert_eq!(g[15].1, 1.0);
        assert_eq!(grid(500).len(), MAX_SLICES);
    }

    #[test]
    fn a_new_tempo_moves_the_slices_in_proportion_from_the_start() {
        let four = grid(4);
        // A 120 los bordes caen en 0, 1/4, 1/2, 3/4; a 60 cada tiempo dura el doble.
        assert_eq!(retempo(&four, 120.0, 60.0), vec![(0.0, 0.5, None), (0.5, 1.0, None)], "lo que pasa del final sale");
        // Más rápido, se juntan hacia el principio.
        let faster = retempo(&four, 100.0, 125.0);
        let want = [(0.0, 0.2), (0.2, 0.4), (0.4, 0.6), (0.6, 0.8)];
        for (s, w) in faster.iter().zip(want) {
            assert!((s.0 - w.0).abs() < 1e-6 && (s.1 - w.1).abs() < 1e-6, "{faster:?}");
        }
        // Uno que queda a caballo del final se recorta.
        assert_eq!(retempo(&[(0.5, 0.7, Some(0.5))], 120.0, 80.0), vec![(0.75, 1.0, Some(0.5))]);
    }

    #[test]
    fn onsets_finds_each_burst() {
        // Cuatro golpes con cola, separados por silencio.
        let sr = 44_100.0;
        let mut data = vec![0.0f32; 44_100];
        let at = [2_000usize, 12_000, 25_000, 36_000];
        for &a in &at {
            for i in 0..3_000 {
                data[a + i] = (i as f32 * 0.3).sin() * (1.0 - i as f32 / 3_000.0);
            }
        }
        let found = onsets(&data, sr, 5);
        assert_eq!(found.len(), 4, "{found:?}");
        for (s, &a) in found.iter().zip(&at) {
            let frame = s * data.len() as f32;
            assert!((frame - a as f32).abs() < 600.0, "{frame} vs {a}");
        }
        // Silencio o muy poco audio: ninguno.
        assert!(onsets(&vec![0.0; 10_000], sr, 5).is_empty());
        assert!(onsets(&[0.5; 10], sr, 5).is_empty());
    }

    #[test]
    fn sidecar_round_trips_and_goes_away_when_empty() {
        let audio = std::env::temp_dir().join(format!("teletrack-sidecar-{}.wav", std::process::id()));
        assert!(load_sidecar(&audio).is_empty());
        let slices = vec![(0.0, 0.25, None), (0.3, 0.9, None)];
        save_sidecar(&audio, 48_000, &slices, None, 0, None).unwrap();
        assert!(sidecar_path(&audio).to_string_lossy().ends_with(".wav.tele"));
        assert!(!std::fs::read_to_string(sidecar_path(&audio)).unwrap().contains("loops"), "sin loops no se escribe nada de ellos");
        let back = load_sidecar(&audio);
        assert_eq!(back.len(), 2);
        assert!((back[1].0 - 0.3).abs() < 1e-4 && (back[1].1 - 0.9).abs() < 1e-4);
        assert_eq!((back[0].2, back[1].2), (None, None));
        // El punto de loop de cada slice va en muestras y vuelve como fracción del slice.
        let slices = vec![(0.0, 0.25, Some(0.5)), (0.3, 0.9, None), (0.9, 1.0, Some(0.0))];
        save_sidecar(&audio, 48_000, &slices, None, 0, None).unwrap();
        let text = std::fs::read_to_string(sidecar_path(&audio)).unwrap();
        assert!(text.contains("loops = [6000, -1, 43200]"), "{text}");
        let back = load_sidecar(&audio);
        assert_eq!((back[0].2, back[1].2, back[2].2), (Some(0.5), None, Some(0.0)));
        // El tempo definido a mano también se guarda, aun sin slices.
        save_sidecar(&audio, 48_000, &[], Some(93.5), 0, None).unwrap();
        assert_eq!((load_sidecar(&audio).len(), load_sidecar_tempo(&audio)), (0, Some(93.5)));
        save_sidecar(&audio, 48_000, &[], None, 0, None).unwrap();
        assert_eq!(load_sidecar_tempo(&audio), None);
        assert!(!sidecar_path(&audio).exists());
    }

    #[test]
    fn tidy_sorts_and_drops_bad_slices() {
        let t = tidy(vec![(0.5, 0.4, Some(0.25)), (0.2, 0.2, None), (-1.0, 0.1, None), (0.9, 2.0, Some(7.0))]);
        assert_eq!(t, vec![(0.0, 0.1, None), (0.4, 0.5, Some(0.25)), (0.9, 1.0, Some(LOOP_LAST))]);
    }

    #[test]
    fn the_loop_point_reads_as_a_fraction_of_the_slice() {
        assert_eq!(loop_start(&(0.25, 0.75, Some(0.5))), Some(0.5));
        assert_eq!(loop_start(&(0.25, 0.75, None)), None);
        let label = |l| loop_label(l);
        assert_eq!((label(None), label(Some(0.0)), label(Some(0.5)), label(Some(0.75))), ("—".into(), "START".into(), "1/2".into(), "3/4".into()));
        assert_eq!((label(Some(1.0 / 3.0)), label(Some(0.4))), ("1/3".into(), "40%".into()));
    }
}
