use crate::SilenceTracker;
use crate::modline::{Line, Lfo, mix_gains};
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Retardo máximo de la línea, en segundos (DEL 10 ms con DEP al 100 % llega
/// a 20 ms).
const MAX_DELAY: f32 = 0.025;

/// Flanger estéreo como el del Octatrack: un retardo corto que barre un LFO
/// (DEL, DEP, SPD), realimentado (FB, que con signo negativo da el flanger
/// hueco), con el LFO del canal derecho corrido de fase (WID) y MIX entre el
/// seco y el procesado. Como en el OT, no tiene parámetros de setup.
pub struct Flanger {
    sample_rate: f32,
    lines: [Line; 2],
    lfo: Lfo,
    /// Retardo base en samples: el pedido y el que va siguiendo (sin saltos).
    delay: f32,
    delay_now: f32,
    depth: f32,
    speed: f32,
    feedback: f32,
    width: f32,
    mix: f32,
    silence: SilenceTracker,
}

impl Plugin for Flanger {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.flanger".into(),
            name: "Flanger".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Flanger estéreo, como el del Octatrack".into(),
            params: vec![
                ParamInfo::exp("del", "DEL", "Retardo de la señal flangeada", 0.1, 10.0, 2.0).unit(Unit::Ms),
                ParamInfo::linear("dep", "DEP", "Profundidad del barrido", 0.0, 100.0, 50.0).unit(Unit::Percent),
                ParamInfo::exp("spd", "SPD", "Velocidad del barrido", 0.02, 10.0, 0.3).unit(Unit::Hz),
                ParamInfo::linear("fb", "FB", "Realimentación (negativa: flanger hueco)", -98.0, 98.0, 50.0).unit(Unit::Percent),
                ParamInfo::linear("wid", "WID", "Ancho estéreo: corre la fase del barrido del canal derecho", 0.0, 100.0, 50.0).unit(Unit::Percent),
                ParamInfo::linear("mix", "MIX", "Mezcla entre el seco y el flangeado", 0.0, 100.0, 0.0).unit(Unit::Percent),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        let n = (sample_rate * MAX_DELAY) as usize + 4;
        let delay = sample_rate * 0.002;
        Self {
            sample_rate,
            lines: [Line::new(n), Line::new(n)],
            lfo: Lfo::default(),
            delay,
            delay_now: delay,
            depth: 0.5,
            speed: 0.3,
            feedback: 0.5,
            width: 0.5,
            mix: 0.0,
            silence: SilenceTracker::default(),
        }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.delay = value / 1000.0 * self.sample_rate,
            1 => self.depth = value / 100.0,
            2 => self.speed = value,
            3 => self.feedback = value / 100.0,
            4 => self.width = value / 100.0,
            5 => self.mix = value / 100.0,
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let max = (self.lines[0].len() - 3) as f32;
        let step = self.speed / self.sample_rate;
        let offset = self.width * 0.5;
        let (dry, wet_gain) = mix_gains(self.mix);
        for (xl, xr) in left.iter_mut().zip(right.iter_mut()) {
            // El retardo base sigue al pedido de a poco: girar DEL no cruje.
            self.delay_now += (self.delay - self.delay_now) * 0.001;
            let lfo = [self.lfo.at(0.0), self.lfo.at(offset)];
            self.lfo.advance(step);
            for (c, x) in [xl, xr].into_iter().enumerate() {
                let d = (self.delay_now * (1.0 + self.depth * lfo[c])).clamp(1.0, max);
                let wet = self.lines[c].read(d);
                // La realimentación pasa por una saturación suave: nunca se dispara.
                self.lines[c].write(*x + (wet * self.feedback).tanh());
                *x = *x * dry + wet * wet_gain;
            }
        }
        Status { silent: self.silence.update(input_quiet, left, right, self.lines[0].len()) }
    }

    fn reset(&mut self) {
        for l in self.lines.iter_mut() {
            l.clear();
        }
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    fn flanger(set: &[(usize, f32)]) -> Flanger {
        let mut f = Flanger::new(48_000.0, 512);
        for &(i, v) in set {
            f.set_param(i, v);
        }
        f.delay_now = f.delay;
        f
    }

    fn run(f: &mut Flanger, l: &mut [f32], r: &mut [f32]) {
        for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            f.process(cl, cr, &T);
        }
    }

    fn click(n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut x = vec![0.0; n];
        x[0] = 1.0;
        (x.clone(), x)
    }

    #[test]
    fn without_sweep_it_is_a_short_delay_that_repeats_with_feedback() {
        // DEL 1 ms = 48 samples; sólo lo procesado; FB 50 %.
        let mut f = flanger(&[(0, 1.0), (1, 0.0), (3, 50.0), (5, 100.0)]);
        let (mut l, mut r) = click(1_000);
        run(&mut f, &mut l, &mut r);
        assert!(l[0].abs() < 1e-6, "sin seco");
        assert!((l[48] - 1.0).abs() < 1e-3, "{}", l[48]);
        assert!(l[96] > 0.3 && l[96] < l[48], "la realimentación repite: {}", l[96]);
        assert!(l[144] > 0.1 && l[144] < l[96]);
        // Con FB negativo, las repeticiones cambian de signo.
        let mut f = flanger(&[(0, 1.0), (1, 0.0), (3, -50.0), (5, 100.0)]);
        let (mut l, mut r) = click(1_000);
        run(&mut f, &mut l, &mut r);
        assert!(l[48] > 0.5 && l[96] < -0.3, "{} {}", l[48], l[96]);
    }

    #[test]
    fn the_sweep_moves_the_delay_and_width_puts_the_channels_apart() {
        let tone = |i: usize| (i as f32 * 2.0 * std::f32::consts::PI * 1_000.0 / 48_000.0).sin() * 0.5;
        let render = |set: &[(usize, f32)]| {
            let mut f = flanger(set);
            f.set_param(5, 50.0);
            let (mut l, mut r): (Vec<f32>, Vec<f32>) = ((0..48_000).map(tone).collect(), (0..48_000).map(tone).collect());
            run(&mut f, &mut l, &mut r);
            (l, r)
        };
        // Sin ancho, los dos canales son iguales; con WID 100 no.
        let (l, r) = render(&[(2, 2.0), (4, 0.0)]);
        assert!(l.iter().zip(&r).all(|(a, b)| (a - b).abs() < 1e-6));
        let (l, r) = render(&[(2, 2.0), (4, 100.0)]);
        let diff = l.iter().zip(&r).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(diff > 0.2, "{diff}");
        // El barrido hace subir y bajar el nivel (los peines se mueven).
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let levels: Vec<f32> = l.chunks(2_400).map(rms).collect();
        let (lo, hi) = levels.iter().fold((f32::MAX, 0.0_f32), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        assert!(hi - lo > 0.1, "{lo} {hi}");
    }
}
