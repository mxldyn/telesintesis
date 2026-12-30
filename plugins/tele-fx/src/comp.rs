use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Ancho de la rodilla, en dB: la compresión entra de a poco alrededor del umbral.
const KNEE_DB: f32 = 6.0;
/// Ventana con la que se mide la energía (con `RMS` arriba).
const RMS_SECONDS: f32 = 0.010;

/// Compresor, como el Dynamix del Octatrack: los dos canales se miden
/// juntos (por picos, por energía, o una mezcla de las dos cosas con
/// `RMS`) y bajan lo mismo. Con `THRS` en 0 dB y `GAIN` en 0 no toca nada.
pub struct Compressor {
    sample_rate: f32,
    /// Energía media reciente.
    power: f32,
    /// Cuánto se está bajando, en dB (positivo).
    reduction: f32,
    attack: f32,
    release: f32,
    threshold: f32,
    ratio: f32,
    gain: f32,
    gain_now: f32,
    mix: f32,
    rms: f32,
}

impl Compressor {
    /// Cuánto hay que bajar un nivel (en dB) según umbral, razón y rodilla.
    fn curve(&self, level: f32) -> f32 {
        let over = level - self.threshold;
        let slope = 1.0 - 1.0 / self.ratio.max(1.0);
        if over <= -KNEE_DB / 2.0 {
            0.0
        } else if over >= KNEE_DB / 2.0 {
            over * slope
        } else {
            let x = over + KNEE_DB / 2.0;
            slope * x * x / (2.0 * KNEE_DB)
        }
    }
}

impl Plugin for Compressor {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.comp".into(),
            name: "Compressor".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Compresor estéreo, como el Dynamix del Octatrack".into(),
            params: vec![
                ParamInfo::exp("atk", "ATK", "Tiempo de ataque", 0.5, 100.0, 10.0).unit(Unit::Ms),
                ParamInfo::exp("rel", "REL", "Tiempo de relajación", 50.0, 5_000.0, 200.0).unit(Unit::Ms),
                ParamInfo::linear("thrs", "THRS", "Umbral: por encima se comprime", -60.0, 0.0, 0.0).unit(Unit::Db),
                ParamInfo::exp("rat", "RAT", "Razón de compresión, de 1:1 a 1:255", 1.0, 255.0, 4.0),
                ParamInfo::linear("gain", "GAIN", "Nivel de salida de lo comprimido", 0.0, 24.0, 0.0).unit(Unit::Db),
                ParamInfo::linear("mix", "MIX", "Mezcla entre el seco y el comprimido", 0.0, 100.0, 100.0).unit(Unit::Percent),
                ParamInfo::linear("rms", "RMS", "Qué mira: 0 % los picos, 100 % la energía", 0.0, 100.0, 0.0).unit(Unit::Percent),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        Self { sample_rate, power: 0.0, reduction: 0.0, attack: 0.010, release: 0.2, threshold: 0.0, ratio: 4.0, gain: 1.0, gain_now: 1.0, mix: 1.0, rms: 0.0 }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.attack = value.clamp(0.5, 100.0) / 1000.0,
            1 => self.release = value.clamp(50.0, 5_000.0) / 1000.0,
            2 => self.threshold = value.clamp(-60.0, 0.0),
            3 => self.ratio = value.clamp(1.0, 255.0),
            4 => self.gain = 10f32.powf(value.clamp(0.0, 24.0) / 20.0),
            5 => self.mix = value / 100.0,
            6 => self.rms = value / 100.0,
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let pole = |seconds: f32| 1.0 - (-1.0 / (seconds * self.sample_rate)).exp();
        let (ka, kr, kp) = (pole(self.attack), pole(self.release), pole(RMS_SECONDS));
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let peak = l.abs().max(r.abs());
            self.power += ((*l * *l + *r * *r) * 0.5 - self.power) * kp;
            // Una senoide a fondo mide lo mismo de las dos maneras.
            let energy = (self.power * 2.0).sqrt();
            let level = 20.0 * (peak + (energy - peak) * self.rms).max(1e-6).log10();
            let want = self.curve(level);
            self.reduction += (want - self.reduction) * if want > self.reduction { ka } else { kr };
            self.gain_now += (self.gain - self.gain_now) * 0.001;
            let wet = 10f32.powf(-self.reduction / 20.0) * self.gain_now;
            let g = 1.0 + (wet - 1.0) * self.mix;
            *l *= g;
            *r *= g;
        }
        Status { silent: false }
    }

    fn reset(&mut self) {
        (self.power, self.reduction) = (0.0, 0.0);
        self.gain_now = self.gain;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    /// Nivel de salida (pico, en dB) de una senoide que entra a `db`, ya asentado.
    fn out(set: &[(usize, f32)], db: f32) -> f32 {
        let mut fx = Compressor::new(48_000.0, 256);
        for &(i, v) in set {
            fx.set_param(i, v);
        }
        fx.reset();
        let amp = 10f32.powf(db / 20.0);
        let mut peak = 0.0f32;
        for block in 0..400 {
            let mut l: Vec<f32> = (0..256).map(|f| amp * (std::f32::consts::TAU * 1000.0 * (block * 256 + f) as f32 / 48_000.0).sin()).collect();
            let mut r = l.clone();
            fx.process(&mut l, &mut r, &T);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()));
            if block >= 300 {
                peak = l.iter().fold(peak, |m, x| m.max(x.abs()));
            }
        }
        20.0 * peak.log10()
    }

    #[test]
    fn below_the_threshold_it_passes_and_above_it_follows_the_ratio() {
        // De fábrica (umbral en 0 dB) no toca.
        assert!((out(&[], -6.0) + 6.0).abs() < 0.3);
        let set = [(0, 1.0), (2, -30.0), (3, 4.0)];
        assert!((out(&set, -40.0) + 40.0).abs() < 0.3, "por debajo pasa: {}", out(&set, -40.0));
        // 20 dB por encima, a 4:1, salen 5: −25 dB.
        assert!((out(&set, -10.0) + 25.0).abs() < 1.5, "{}", out(&set, -10.0));
        // A 255:1 es un limitador: casi nada pasa del umbral.
        assert!((out(&[(0, 1.0), (2, -30.0), (3, 255.0)], -10.0) + 30.0).abs() < 1.5);
        // GAIN sube lo comprimido; MIX en 0 deja el seco.
        assert!((out(&[(0, 1.0), (2, -30.0), (3, 4.0), (4, 12.0)], -10.0) + 13.0).abs() < 1.5);
        assert!((out(&[(2, -30.0), (3, 4.0), (5, 0.0)], -10.0) + 10.0).abs() < 0.3);
    }

    #[test]
    fn the_attack_lets_the_first_instant_through_and_rms_reads_the_same_steady_tone() {
        let mut fx = Compressor::new(48_000.0, 256);
        for (i, v) in [(0, 50.0), (2, -30.0), (3, 10.0)] {
            fx.set_param(i, v);
        }
        let mut l: Vec<f32> = (0..48_000).map(|f| (std::f32::consts::TAU * 1000.0 * f as f32 / 48_000.0).sin()).collect();
        let mut r = l.clone();
        fx.process(&mut l, &mut r, &T);
        let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak(&l[..480]) > 0.7 && peak(&l[24_000..]) < 0.2, "{} {}", peak(&l[..480]), peak(&l[24_000..]));
        let (by_peak, by_rms) = (out(&[(2, -30.0), (3, 4.0)], -10.0), out(&[(2, -30.0), (3, 4.0), (6, 100.0)], -10.0));
        assert!((by_peak - by_rms).abs() < 1.0, "{by_peak} {by_rms}");
    }
}
