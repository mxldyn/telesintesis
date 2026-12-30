use crate::SilenceTracker;
use crate::modline::{Line, mix_gains};
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// La nota más grave a la que se afina (un do de 32,7 Hz).
const LOW_NOTE: f32 = 24.0;

/// Filtro peine, como el del Octatrack: un retardo corto realimentado que
/// le agrega a lo que entra una resonancia metálica afinada en `PTCH`.
/// Con `MIX` en 0 no toca nada.
pub struct Comb {
    sample_rate: f32,
    lines: [Line; 2],
    /// El pasa-bajos del lazo, por canal.
    lp: [f32; 2],
    note: f32,
    tune: f32,
    delay_now: f32,
    cutoff: f32,
    feedback: f32,
    mix: f32,
    silence: SilenceTracker,
}

impl Comb {
    fn delay(&self) -> f32 {
        let hz = 440.0 * ((self.note + self.tune - 69.0) / 12.0).exp2();
        self.sample_rate / hz
    }
}

impl Plugin for Comb {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.comb".into(),
            name: "Comb Filter".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Filtro peine afinado, como el del Octatrack".into(),
            params: vec![
                ParamInfo::linear("ptch", "PTCH", "Nota en la que resuena", LOW_NOTE, LOW_NOTE + 84.0, 60.0),
                ParamInfo::linear("tune", "TUNE", "Afinación fina: hasta dos semitonos arriba o abajo", -2.0, 2.0, 0.0),
                ParamInfo::exp("lp", "LP", "Pasa-bajos de la realimentación: más bajo, la resonancia se apaga antes", 200.0, 20_000.0, 20_000.0).unit(Unit::Hz),
                ParamInfo::linear("fb", "FB", "Realimentación (negativa: resuena una octava abajo, sólo armónicos impares)", -98.0, 98.0, 0.0).unit(Unit::Percent),
                ParamInfo::linear("mix", "MIX", "Mezcla entre el seco y el filtrado", 0.0, 100.0, 0.0).unit(Unit::Percent),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        // El retardo más largo: la nota más grave, dos semitonos abajo.
        let n = (sample_rate / (440.0 * ((LOW_NOTE - 2.0 - 69.0) / 12.0f32).exp2())) as usize + 8;
        let mut fx = Self { sample_rate, lines: [Line::new(n), Line::new(n)], lp: [0.0; 2], note: 60.0, tune: 0.0, delay_now: 0.0, cutoff: 20_000.0, feedback: 0.0, mix: 0.0, silence: SilenceTracker::default() };
        fx.delay_now = fx.delay();
        fx
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.note = value.clamp(LOW_NOTE, LOW_NOTE + 84.0),
            1 => self.tune = value.clamp(-2.0, 2.0),
            2 => self.cutoff = value.clamp(200.0, 20_000.0),
            3 => self.feedback = value / 100.0,
            4 => self.mix = value / 100.0,
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let max = (self.lines[0].len() - 3) as f32;
        let target = self.delay();
        let k = 1.0 - (-std::f32::consts::TAU * self.cutoff.min(self.sample_rate * 0.45) / self.sample_rate).exp();
        let (dry, wet_gain) = mix_gains(self.mix);
        for (xl, xr) in left.iter_mut().zip(right.iter_mut()) {
            // La afinación llega de a poco: girar PTCH no cruje.
            self.delay_now += (target - self.delay_now) * 0.002;
            let d = self.delay_now.clamp(2.0, max);
            for (c, x) in [xl, xr].into_iter().enumerate() {
                let back = self.lines[c].read(d);
                self.lp[c] += (back - self.lp[c]) * k;
                let y = *x + (self.lp[c] * self.feedback).tanh();
                self.lines[c].write(y);
                *x = *x * dry + y * wet_gain;
            }
        }
        Status { silent: self.silence.update(input_quiet, left, right, self.sample_rate as usize * 2) }
    }

    fn reset(&mut self) {
        for l in self.lines.iter_mut() {
            l.clear();
        }
        self.lp = [0.0; 2];
        self.delay_now = self.delay();
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    fn level(set: &[(usize, f32)], hz: f32) -> f32 {
        let mut fx = Comb::new(48_000.0, 256);
        for &(i, v) in set {
            fx.set_param(i, v);
        }
        fx.reset();
        let mut sum = 0.0;
        for block in 0..120 {
            let mut l: Vec<f32> = (0..256).map(|f| 0.1 * (std::f32::consts::TAU * hz * (block * 256 + f) as f32 / 48_000.0).sin()).collect();
            let mut r = l.clone();
            fx.process(&mut l, &mut r, &T);
            assert!(l.iter().chain(&r).all(|x| x.is_finite()));
            if block >= 60 {
                sum += l.iter().map(|x| x * x).sum::<f32>();
            }
        }
        (sum / (60.0 * 256.0)).sqrt() / 0.1
    }

    #[test]
    fn it_rings_at_the_note_and_its_harmonics_and_dips_between_them() {
        // La 440 (nota 69): resuena ahí y en 880; a mitad de camino, se hunde.
        let on = [(0, 69.0), (3, 80.0), (4, 100.0)];
        let (at, twice, between) = (level(&on, 440.0), level(&on, 880.0), level(&on, 660.0));
        assert!(at > 2.0 && twice > 2.0, "{at} {twice}");
        assert!(between < 0.5, "{between}");
        // TUNE la corre: dos semitonos arriba resuena en 493,9 Hz.
        assert!(level(&[(0, 69.0), (1, 2.0), (3, 80.0), (4, 100.0)], 493.88) > 2.0);
        // Realimentación negativa: una octava abajo, y en la nota se hunde.
        let neg = [(0, 69.0), (3, -80.0), (4, 100.0)];
        assert!(level(&neg, 220.0) > 2.0 && level(&neg, 440.0) < 0.5);
    }

    #[test]
    fn closed_it_touches_nothing_and_the_low_pass_tames_the_high_harmonics() {
        assert!((level(&[(3, 90.0)], 440.0) - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
        let open = level(&[(0, 69.0), (3, 90.0), (4, 100.0)], 3520.0);
        let dark = level(&[(0, 69.0), (2, 500.0), (3, 90.0), (4, 100.0)], 3520.0);
        assert!(open > 2.0 && dark < open * 0.5, "{open} {dark}");
    }
}
