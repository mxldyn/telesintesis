use crate::SilenceTracker;
use crate::modline::{Line, Lfo, mix_gains};
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Retardo máximo de la línea, en segundos (DEL 40 ms, el tap más largo y
/// DEP al 100 %).
const MAX_DELAY: f32 = 0.1;
/// El tap más corto y el más largo, como fracciones de DEL.
const TAP_SPREAD: (f32, f32) = (0.6, 1.4);
/// Lo más que DEP hace moverse a un tap, como fracción de su retardo.
const SWING: f32 = 0.5;

/// Chorus estéreo de 2 a 10 taps, como el del Octatrack. Cada tap lee la
/// línea en un retardo distinto alrededor de DEL y lo barre su propio LFO
/// (todos a SPD, con las fases repartidas, y DEP de profundidad). WID los
/// reparte de izquierda a derecha; FB devuelve los taps a la línea pasando
/// por un pasa-bajos (FBLP, del setup) y MIX mezcla el seco con el chorus.
pub struct Chorus {
    sample_rate: f32,
    /// Una línea por canal: el chorus conserva el estéreo de lo que entra.
    lines: [Line; 2],
    lfo: Lfo,
    delay: f32,
    delay_now: f32,
    depth: f32,
    speed: f32,
    feedback: f32,
    width: f32,
    mix: f32,
    taps: usize,
    /// Coeficiente del pasa-bajos de la realimentación y su estado.
    lp: f32,
    lp_state: [f32; 2],
    silence: SilenceTracker,
}

/// Cuántos taps puede tener: TAPS elige entre estos.
const TAP_COUNTS: [&str; 9] = ["2", "3", "4", "5", "6", "7", "8", "9", "10"];

impl Chorus {
    fn set_lowpass(&mut self, hz: f32) {
        self.lp = 1.0 - (-std::f32::consts::TAU * hz / self.sample_rate).exp();
    }
}

impl Plugin for Chorus {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.chorus".into(),
            name: "Chorus".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Chorus estéreo de 2 a 10 taps, como el del Octatrack".into(),
            params: vec![
                ParamInfo::exp("del", "DEL", "Retardo de los taps", 1.0, 40.0, 12.0).unit(Unit::Ms),
                ParamInfo::linear("dep", "DEP", "Profundidad de la modulación de los taps", 0.0, 100.0, 40.0).unit(Unit::Percent),
                ParamInfo::exp("spd", "SPD", "Velocidad de la modulación", 0.02, 10.0, 0.5).unit(Unit::Hz),
                ParamInfo::linear("fb", "FB", "Realimentación de los taps", 0.0, 95.0, 0.0).unit(Unit::Percent),
                ParamInfo::linear("wid", "WID", "Ancho estéreo: reparte los taps de izquierda a derecha", 0.0, 100.0, 100.0).unit(Unit::Percent),
                ParamInfo::linear("mix", "MIX", "Mezcla entre el seco y el chorus", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::choice("taps", "TAPS", "Cuántos taps suenan", &TAP_COUNTS, 2),
                ParamInfo::exp("fblp", "FBLP", "Pasa-bajos de la realimentación", 200.0, 20_000.0, 6_000.0).unit(Unit::Hz),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        let delay = sample_rate * 0.012;
        let mut c = Self {
            sample_rate,
            lines: [Line::new((sample_rate * MAX_DELAY) as usize + 4), Line::new((sample_rate * MAX_DELAY) as usize + 4)],
            lfo: Lfo::default(),
            delay,
            delay_now: delay,
            depth: 0.4,
            speed: 0.5,
            feedback: 0.0,
            width: 1.0,
            mix: 0.0,
            taps: 4,
            lp: 1.0,
            lp_state: [0.0; 2],
            silence: SilenceTracker::default(),
        };
        c.set_lowpass(6_000.0);
        c
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.delay = value / 1000.0 * self.sample_rate,
            1 => self.depth = value / 100.0,
            2 => self.speed = value,
            3 => self.feedback = value / 100.0,
            4 => self.width = value / 100.0,
            5 => self.mix = value / 100.0,
            6 => self.taps = (value.round() as usize).min(TAP_COUNTS.len() - 1) + 2,
            7 => self.set_lowpass(value),
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let max = (self.lines[0].len() - 3) as f32;
        let step = self.speed / self.sample_rate;
        let taps = self.taps;
        // Cada tap: su retardo (fracción de DEL), su fase y su lugar en el
        // estéreo, de izquierda a derecha según WID.
        let spot = |k: usize| k as f32 / (taps - 1) as f32;
        // La suma de muchos taps no sube tanto: va como la raíz. Y el
        // panorama de potencia constante pone √2 en el centro.
        let gain = std::f32::consts::SQRT_2 / (taps as f32).sqrt();
        let mut pans = [(0.0, 0.0); TAP_COUNTS.len() + 1];
        for (k, p) in pans[..taps].iter_mut().enumerate() {
            let angle = (0.5 + (spot(k) - 0.5) * self.width) * std::f32::consts::FRAC_PI_2;
            *p = (angle.cos() * gain, angle.sin() * gain);
        }
        let pans = &pans[..taps];
        let (dry, wet_gain) = mix_gains(self.mix);
        for (xl, xr) in left.iter_mut().zip(right.iter_mut()) {
            self.delay_now += (self.delay - self.delay_now) * 0.001;
            let (mut wl, mut wr, mut sum) = (0.0, 0.0, [0.0f32; 2]);
            for (k, &(gl, gr)) in pans.iter().enumerate() {
                let base = self.delay_now * (TAP_SPREAD.0 + (TAP_SPREAD.1 - TAP_SPREAD.0) * spot(k));
                let d = (base * (1.0 + SWING * self.depth * self.lfo.at(k as f32 / taps as f32))).clamp(1.0, max);
                // Cada canal lee su línea en el mismo punto; el panorama
                // decide cuánto de cada tap va a cada lado.
                let (yl, yr) = (self.lines[0].read(d), self.lines[1].read(d));
                wl += yl * gl;
                wr += yr * gr;
                sum[0] += yl;
                sum[1] += yr;
            }
            self.lfo.advance(step);
            for c in 0..2 {
                self.lp_state[c] += (sum[c] / taps as f32 - self.lp_state[c]) * self.lp;
            }
            self.lines[0].write(*xl + (self.lp_state[0] * self.feedback).tanh());
            self.lines[1].write(*xr + (self.lp_state[1] * self.feedback).tanh());
            *xl = *xl * dry + wl * wet_gain;
            *xr = *xr * dry + wr * wet_gain;
        }
        Status { silent: self.silence.update(input_quiet, left, right, self.lines[0].len()) }
    }

    fn reset(&mut self) {
        for l in self.lines.iter_mut() {
            l.clear();
        }
        self.lp_state = [0.0; 2];
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    /// Un chorus que deja sólo lo procesado y sin modulación.
    fn chorus(set: &[(usize, f32)]) -> Chorus {
        let mut c = Chorus::new(48_000.0, 512);
        for &(i, v) in [(1, 0.0), (5, 100.0)].iter().chain(set) {
            c.set_param(i, v);
        }
        c.delay_now = c.delay;
        c
    }

    fn run(c: &mut Chorus, l: &mut [f32], r: &mut [f32]) {
        for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            c.process(cl, cr, &T);
        }
    }

    fn click(n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut x = vec![0.0; n];
        x[0] = 1.0;
        (x.clone(), x)
    }

    /// Los golpes que salen de un impulso: dónde hay algo, sumando los canales.
    fn echoes(l: &[f32], r: &[f32]) -> Vec<usize> {
        let x: Vec<f32> = l.iter().zip(r).map(|(a, b)| a.abs() + b.abs()).collect();
        let mut at: Vec<usize> = Vec::new();
        for (i, &v) in x.iter().enumerate() {
            // La interpolación cúbica reparte un golpe en unas muestras vecinas.
            if v > 0.01 && at.last().is_none_or(|&p| i > p + 5) {
                at.push(i);
            }
        }
        at
    }

    #[test]
    fn taps_says_how_many_repeats_come_out_around_del() {
        // DEL 10 ms = 480 samples: los taps van de 288 a 672.
        for (choice, n) in [(0.0, 2), (2.0, 4), (8.0, 10)] {
            let mut c = chorus(&[(0, 10.0), (6, choice)]);
            let (mut l, mut r) = click(2_000);
            run(&mut c, &mut l, &mut r);
            let at = echoes(&l, &r);
            assert_eq!(at.len(), n, "TAPS {n}: {at:?}");
            assert!(at[0] >= 287 && *at.last().unwrap() <= 673, "{at:?}");
        }
    }

    #[test]
    fn width_spreads_the_taps_from_left_to_right() {
        let mut c = chorus(&[(0, 10.0), (6, 0.0), (4, 0.0)]);
        let (mut l, mut r) = click(2_000);
        run(&mut c, &mut l, &mut r);
        assert!(l.iter().zip(&r).all(|(a, b)| (a - b).abs() < 1e-6), "sin ancho, en el centro");
        let mut c = chorus(&[(0, 10.0), (6, 0.0), (4, 100.0)]);
        let (mut l, mut r) = click(2_000);
        run(&mut c, &mut l, &mut r);
        // El tap corto, a la izquierda; el largo, a la derecha.
        assert!(l[288] > 0.5 && r[288].abs() < 1e-3, "{} {}", l[288], r[288]);
        assert!(r[672] > 0.5 && l[672].abs() < 1e-3, "{} {}", l[672], r[672]);
    }

    #[test]
    fn feedback_repeats_the_taps_and_fblp_darkens_the_repeats() {
        let energy_after = |fblp: f32| {
            let mut c = chorus(&[(0, 10.0), (6, 0.0), (3, 90.0), (7, fblp)]);
            let (mut l, mut r) = click(4_000);
            run(&mut c, &mut l, &mut r);
            l[700..].iter().chain(&r[700..]).map(|v| v * v).sum::<f32>()
        };
        let none = {
            let mut c = chorus(&[(0, 10.0), (6, 0.0)]);
            let (mut l, mut r) = click(4_000);
            run(&mut c, &mut l, &mut r);
            l[700..].iter().chain(&r[700..]).map(|v| v * v).sum::<f32>()
        };
        let (bright, dark) = (energy_after(20_000.0), energy_after(300.0));
        assert!(none < 1e-9, "sin FB no hay más después de los taps: {none}");
        assert!(bright > 1e-3 && dark < bright * 0.5, "{bright} {dark}");
    }

    #[test]
    fn the_modulation_bends_the_pitch_of_a_tone() {
        let tone = |i: usize| (i as f32 * std::f32::consts::TAU * 440.0 / 48_000.0).sin() * 0.5;
        let mut c = chorus(&[(1, 100.0), (2, 2.0), (6, 0.0), (4, 0.0)]);
        let (mut l, mut r): (Vec<f32>, Vec<f32>) = ((0..48_000).map(tone).collect(), (0..48_000).map(tone).collect());
        run(&mut c, &mut l, &mut r);
        // Lo que sale ya no es el tono puro: cambia de nivel al batir los taps.
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let levels: Vec<f32> = l[4_800..].chunks(1_200).map(rms).collect();
        let (lo, hi) = levels.iter().fold((f32::MAX, 0.0_f32), |(lo, hi), &v| (lo.min(v), hi.max(v)));
        assert!(hi - lo > 0.05, "{lo} {hi}");
    }
}
