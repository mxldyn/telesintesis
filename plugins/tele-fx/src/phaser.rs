use crate::SilenceTracker;
use crate::modline::{Lfo, mix_gains};
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Etapas que puede tener (de a dos: cada par abre una muesca).
const STAGES: [usize; 5] = [2, 4, 6, 8, 10];
/// Cuánto barre el LFO a cada lado del centro, en octavas, con DEP al máximo.
const SWEEP_OCTAVES: f32 = 2.5;

/// Phaser estéreo de 2 a 10 etapas, como el del Octatrack: una cadena de
/// pasa-todos cuyo punto de giro barre alrededor de `CNTR`, con
/// realimentación. Con `MIX` en 0 no toca nada.
pub struct Phaser {
    sample_rate: f32,
    /// Estado de cada pasa-todo, por canal.
    state: [[f32; 10]; 2],
    /// Lo último que salió de la cadena, para realimentar.
    last: [f32; 2],
    lfo: Lfo,
    center: f32,
    center_now: f32,
    depth: f32,
    speed: f32,
    feedback: f32,
    width: f32,
    mix: f32,
    stages: usize,
    silence: SilenceTracker,
}

impl Plugin for Phaser {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.phaser".into(),
            name: "Phaser".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Phaser estéreo de 2 a 10 etapas, como el del Octatrack".into(),
            params: vec![
                ParamInfo::exp("cntr", "CNTR", "Centro del barrido", 80.0, 8_000.0, 800.0).unit(Unit::Hz),
                ParamInfo::linear("dep", "DEP", "Profundidad del barrido", 0.0, 100.0, 50.0).unit(Unit::Percent),
                ParamInfo::exp("spd", "SPD", "Velocidad del barrido", 0.02, 10.0, 0.3).unit(Unit::Hz),
                ParamInfo::linear("fb", "FB", "Realimentación (negativa: corre las muescas)", -98.0, 98.0, 0.0).unit(Unit::Percent),
                ParamInfo::linear("wid", "WID", "Ancho estéreo: corre la fase del barrido del canal derecho", 0.0, 100.0, 50.0).unit(Unit::Percent),
                ParamInfo::linear("mix", "MIX", "Mezcla entre el seco y el phaser", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::choice("num", "NUM", "Cantidad de etapas", &["2", "4", "6", "8", "10"], 1),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        Self { sample_rate, state: [[0.0; 10]; 2], last: [0.0; 2], lfo: Lfo::default(), center: 800.0, center_now: 800.0, depth: 0.5, speed: 0.3, feedback: 0.0, width: 0.5, mix: 0.0, stages: 4, silence: SilenceTracker::default() }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.center = value.clamp(80.0, 8_000.0),
            1 => self.depth = value / 100.0,
            2 => self.speed = value,
            3 => self.feedback = value / 100.0,
            4 => self.width = value / 100.0,
            5 => self.mix = value / 100.0,
            6 => self.stages = STAGES[(value.round().max(0.0) as usize).min(STAGES.len() - 1)],
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let step = self.speed / self.sample_rate;
        let offset = self.width * 0.5;
        let (dry, wet_gain) = mix_gains(self.mix);
        let top = self.sample_rate * 0.45;
        for (xl, xr) in left.iter_mut().zip(right.iter_mut()) {
            self.center_now += (self.center - self.center_now) * 0.001;
            let lfo = [self.lfo.at(0.0), self.lfo.at(offset)];
            self.lfo.advance(step);
            for (c, x) in [xl, xr].into_iter().enumerate() {
                let hz = (self.center_now * (self.depth * lfo[c] * SWEEP_OCTAVES).exp2()).clamp(20.0, top);
                // Pasa-todo de primer orden: gira 90° en `hz`.
                let t = (std::f32::consts::PI * hz / self.sample_rate).tan();
                let a = (t - 1.0) / (t + 1.0);
                let mut y = *x + (self.last[c] * self.feedback).tanh();
                for z in self.state[c][..self.stages].iter_mut() {
                    let out = a * y + *z;
                    *z = y - a * out;
                    y = out;
                }
                self.last[c] = y;
                *x = *x * dry + y * wet_gain;
            }
        }
        Status { silent: self.silence.update(input_quiet, left, right, (self.sample_rate * 0.5) as usize) }
    }

    fn reset(&mut self) {
        self.state = [[0.0; 10]; 2];
        self.last = [0.0; 2];
        self.center_now = self.center;
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    fn level(set: &[(usize, f32)], hz: f32) -> f32 {
        let mut fx = Phaser::new(48_000.0, 256);
        for &(i, v) in set {
            fx.set_param(i, v);
        }
        fx.reset();
        let mut sum = 0.0;
        for block in 0..80 {
            let mut l: Vec<f32> = (0..256).map(|f| (std::f32::consts::TAU * hz * (block * 256 + f) as f32 / 48_000.0).sin()).collect();
            let mut r = l.clone();
            fx.process(&mut l, &mut r, &T);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()));
            if block >= 40 {
                sum += l.iter().map(|x| x * x).sum::<f32>();
            }
        }
        (sum / (40.0 * 256.0)).sqrt()
    }

    #[test]
    fn closed_it_touches_nothing_and_open_it_carves_a_notch_at_the_center() {
        let dry = level(&[], 1000.0);
        assert!((dry - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3, "{dry}");
        // Sin barrido, dos etapas giran 180° en el centro: mitad y mitad se anulan.
        let still = [(0, 1000.0), (1, 0.0), (5, 50.0), (6, 0.0)];
        let (at, away) = (level(&still, 1000.0), level(&still, 100.0));
        assert!(at < 0.05 && away > 0.8, "en el centro {at}, lejos {away}");
    }

    #[test]
    fn more_stages_carve_more_notches_and_feedback_stays_bounded() {
        // Con cuatro etapas la muesca del centro pasa a los costados.
        let four = [(0, 1000.0), (1, 0.0), (5, 50.0), (6, 1.0)];
        assert!(level(&four, 1000.0) > 0.5);
        let notch = (1..40).map(|k| level(&four, 1000.0 * (k as f32 / 10.0))).fold(f32::MAX, f32::min);
        assert!(notch < 0.1, "{notch}");
        for fb in [-98.0, 98.0] {
            let loud = level(&[(1, 100.0), (2, 10.0), (3, fb), (5, 100.0), (6, 4.0)], 440.0);
            assert!(loud < 4.0, "{loud}");
        }
    }
}
