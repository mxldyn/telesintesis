use std::f32::consts::TAU;
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Formas de la onda: las de los amplis de los 60.
const WAVES: [&str; 4] = ["SINE", "TRI", "SQR", "OPTO"];
const SINE: usize = 0;
const TRI: usize = 1;
const SQR: usize = 2;
const OPTO: usize = 3;

/// Divisiones de SYNC, en negras por vuelta (FREE: va por RATE).
const SYNCS: [(&str, f64); 9] =
    [("FREE", 0.0), ("1/1", 4.0), ("1/2", 2.0), ("1/4", 1.0), ("1/8", 0.5), ("1/16", 0.25), ("1/4T", 2.0 / 3.0), ("1/8T", 1.0 / 3.0), ("1/16T", 1.0 / 6.0)];

/// Trémolo vintage: el volumen sube y baja con un LFO.
///
/// - `SINE` y `TRI` son los de los trémolos de válvula de polarización (bias),
///   suaves y redondos.
/// - `SQR` es el picado (con los bordes apenas redondeados, sin clics).
/// - `OPTO` imita el trémolo óptico de los Fender: el LFO prende una lámpara y
///   una fotocelda la sigue rápido al encenderse y lenta al apagarse, así el
///   pulso «respira», asimétrico, y se pega a lo alto.
///
/// `WID` corre la fase del canal derecho (al 100 %, a contrafase: un trémolo
/// que va de lado a lado). `WARM` agrega la saturación suave y el brillo
/// apagado de una etapa de válvula, y `MIX` mezcla el seco con el trémolo.
/// Con `DEP` y `WARM` en 0 no toca nada.
pub struct Tremolo {
    sample_rate: f32,
    rate: f32,
    depth: f32,
    wave: usize,
    sync: usize,
    width: f32,
    warm: f32,
    mix: f32,
    /// Fase del LFO libre (0..1), lo que sigue a la onda en cada canal (la
    /// fotocelda, o el redondeo de la cuadrada) y el tono de la válvula.
    phase: f32,
    cell: [f32; 2],
    tone: [f32; 2],
}

impl Tremolo {
    /// La onda en 0..1 (1 = volumen pleno) en la fase `p`.
    #[inline]
    fn wave_at(&self, p: f32) -> f32 {
        let p = p.rem_euclid(1.0);
        match self.wave {
            TRI => 1.0 - (2.0 * p - 1.0).abs(),
            SQR | OPTO => {
                if p < 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
            _ => 0.5 + 0.5 * (TAU * p).cos(),
        }
    }
}

impl Plugin for Tremolo {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.tremolo".into(),
            name: "Tremolo".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Trémolo vintage: de válvula, picado u óptico".into(),
            params: vec![
                ParamInfo::exp("rate", "RATE", "Velocidad (con SYNC en FREE)", 0.5, 15.0, 5.0).unit(Unit::Hz),
                ParamInfo::linear("dep", "DEP", "Profundidad: cuánto baja el volumen", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::choice("wave", "WAVE", "Forma: SINE y TRI de válvula, SQR picado, OPTO el óptico de los Fender", &WAVES, SINE),
                ParamInfo::choice("sync", "SYNC", "Una vuelta por cada tanto del tempo (FREE: va por RATE)", &SYNCS.map(|s| s.0), 0),
                ParamInfo::linear("wid", "WID", "Corre la fase del canal derecho (100 %: de lado a lado)", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::linear("warm", "WARM", "Saturación suave y agudos apagados, como una válvula", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::linear("mix", "MIX", "Mezcla entre el seco y el trémolo", 0.0, 100.0, 100.0).unit(Unit::Percent),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        Self { sample_rate, rate: 5.0, depth: 0.0, wave: SINE, sync: 0, width: 0.0, warm: 0.0, mix: 1.0, phase: 0.0, cell: [1.0; 2], tone: [0.0; 2] }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.rate = value,
            1 => self.depth = value / 100.0,
            2 => self.wave = (value.round() as usize).min(WAVES.len() - 1),
            3 => self.sync = (value.round() as usize).min(SYNCS.len() - 1),
            4 => self.width = value / 100.0,
            5 => self.warm = value / 100.0,
            6 => self.mix = value / 100.0,
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], t: &Transport) -> Status {
        if (self.depth <= 0.0 && self.warm <= 0.0) || self.mix <= 0.0 {
            return Status { silent: false };
        }
        let sr = self.sample_rate;
        let beats = SYNCS[self.sync].1;
        // Con SYNC y el transporte andando, la fase sale del compás: cae a
        // tiempo siempre. Si no, corre libre.
        let beat_step = t.tempo / 60.0 / sr as f64;
        let synced = beats > 0.0;
        let step = if synced { (beat_step / beats) as f32 } else { self.rate / sr };
        // La fotocelda: sube en ~4 ms y baja en ~60 ms. La cuadrada, 1,5 ms.
        let coef = |ms: f32| 1.0 - (-1.0 / (ms * 0.001 * sr)).exp();
        let (rise, fall) = if self.wave == OPTO { (coef(4.0), coef(60.0)) } else { (coef(1.5), coef(1.5)) };
        let follow = matches!(self.wave, SQR | OPTO);
        let offset = self.width * 0.5;
        // La válvula: de unidad en señales chicas, aplana los picos.
        let drive = 1.0 + 5.0 * self.warm;
        let tone = coef(1000.0 / (TAU * (20_000.0 - 14_000.0 * self.warm)));
        for (i, (xl, xr)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            let p = if synced && t.playing { ((t.beat + beat_step * i as f64) / beats).fract() as f32 } else { self.phase };
            self.phase = (self.phase + step).fract();
            for (c, x) in [xl, xr].into_iter().enumerate() {
                let mut w = self.wave_at(p - offset * c as f32);
                if follow {
                    let k = if w > self.cell[c] { rise } else { fall };
                    self.cell[c] += (w - self.cell[c]) * k;
                    w = self.cell[c];
                }
                // El óptico se pega a lo alto: la celda conduce de golpe.
                if self.wave == OPTO {
                    w = w.sqrt();
                }
                let mut y = *x * (1.0 - self.depth * (1.0 - w));
                if self.warm > 0.0 {
                    y = (y * drive).tanh() / drive;
                    self.tone[c] += (y - self.tone[c]) * tone;
                    y = self.tone[c];
                }
                // Lineal: el seco y el trémolo son la misma señal con otro
                // volumen, así que sumados no se cancelan ni se refuerzan.
                *x += (y - *x) * self.mix;
            }
        }
        Status { silent: false }
    }

    fn reset(&mut self) {
        (self.phase, self.cell, self.tone) = (0.0, [1.0; 2], [0.0; 2]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    /// El volumen (pico por tramos de 1 ms) de una señal constante.
    fn envelope(set: &[(usize, f32)], t: &Transport, n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut v = Tremolo::new(48_000.0, 512);
        for &(i, x) in set {
            v.set_param(i, x);
        }
        let (mut l, mut r) = (vec![0.5; n], vec![0.5; n]);
        let mut beat = t.beat;
        for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            v.process(cl, cr, &Transport { beat, ..*t });
            beat += cl.len() as f64 * t.tempo / 60.0 / 48_000.0;
        }
        (l, r)
    }

    #[test]
    fn depth_sets_how_far_the_volume_drops_at_the_rate() {
        // 5 Hz al 100 %: baja a cero y vuelve cinco veces por segundo.
        let (l, _) = envelope(&[(0, 5.0), (1, 100.0)], &T, 48_000);
        let lows = l.windows(2).filter(|w| w[0] > 0.25 && w[1] <= 0.25).count();
        assert_eq!(lows, 5, "cinco bajadas en un segundo");
        assert!(l.iter().cloned().fold(1.0, f32::min) < 0.01);
        // Al 50 % no baja de la mitad.
        let (l, _) = envelope(&[(1, 50.0)], &T, 48_000);
        assert!(l.iter().cloned().fold(1.0, f32::min) > 0.249);
    }

    #[test]
    fn mix_brings_back_part_of_the_dry_signal() {
        // DEP 100 y MIX 50: el pulso baja sólo hasta la mitad.
        let (l, _) = envelope(&[(1, 100.0), (6, 50.0)], &T, 48_000);
        let low = l.iter().cloned().fold(1.0, f32::min);
        assert!((low - 0.25).abs() < 0.01, "baja a {low}");
        let (l, _) = envelope(&[(1, 100.0), (6, 0.0)], &T, 4_800);
        assert!(l.iter().all(|&v| v == 0.5), "con MIX en 0, el seco tal cual");
    }

    #[test]
    fn sync_locks_the_pulse_to_the_tempo_and_wid_puts_the_sides_against_each_other() {
        // 1/4 a 120 BPM: dos vueltas por segundo, la primera arriba en el tiempo 1.
        let (l, r) = envelope(&[(1, 100.0), (3, 3.0), (4, 100.0)], &T, 48_000);
        let lows = l.windows(2).filter(|w| w[0] > 0.25 && w[1] <= 0.25).count();
        assert_eq!(lows, 2);
        assert!(l[0] > 0.49 && r[0] < 0.01, "a contrafase: uno arriba y el otro abajo");
    }

    #[test]
    fn the_opto_wave_rises_fast_and_falls_slow_without_clicks() {
        let (l, _) = envelope(&[(0, 2.0), (1, 100.0), (2, OPTO as f32)], &T, 48_000);
        let jump = l.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.05, "sin saltos (clics): {jump}");
        // Con SQR también, y más alto que la cuadrada cruda en la bajada.
        let (s, _) = envelope(&[(0, 2.0), (1, 100.0), (2, SQR as f32)], &T, 48_000);
        assert!(s.windows(2).all(|w| (w[1] - w[0]).abs() < 0.2));
        let (fall_opto, fall_sqr) = (l[12_000 + 960], s[12_000 + 960]);
        assert!(fall_opto > fall_sqr, "20 ms después de bajar, la fotocelda todavía conduce");
    }
}
