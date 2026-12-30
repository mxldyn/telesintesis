use crate::SilenceTracker;
use crate::modline::{Line, mix_or_send};
use crate::tank::{Diffuser, Svf, SvfCoef, Tank, narrow};
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Ganancia de la reverb, para que quede a la par del seco.
const WET_GAIN: f32 = 3.5;

/// Predelay máximo, en segundos.
const MAX_PRE: f32 = 0.3;

/// Largos de las líneas del tanque: largos, para una cola amplia y espaciosa.
const LINES_MS: [f32; 8] = [47.1, 53.9, 61.3, 68.9, 76.7, 83.9, 97.1, 109.3];
/// Difusión de la entrada, por canal.
const DIFFUSE_MS: [[f32; 4]; 2] = [[4.77, 3.59, 12.73, 9.30], [5.11, 3.97, 13.19, 8.71]];

/// La Dark Reverb del Octatrack: una reverb estéreo amplia, de colas largas.
/// La entrada pasa por HP y LP; adentro, un estante en SHVF apaga los agudos
/// más rápido cuanto más bajo está SHVG (al máximo, los agudos duran lo mismo
/// que los graves). Del setup del OT están PRE y MONO; BAL y MIXF no
/// entran (un efecto de teletrack tiene ocho perillas).
pub struct DarkReverb {
    sample_rate: f32,
    hp: [Svf; 2],
    lp: [Svf; 2],
    hp_coef: SvfCoef,
    lp_coef: SvfCoef,
    pre: [Line; 2],
    diffuse: [Vec<Diffuser>; 2],
    tank: Tank,
    time: f32,
    shvg: f32,
    shvf: f32,
    mix: f32,
    send: bool,
    pre_samples: f32,
    mono: f32,
    silence: SilenceTracker,
}

impl DarkReverb {
    fn retune(&mut self) {
        // SHVG en 0 deja a los agudos con una vigésima parte del tiempo.
        let treble = 0.02 + 0.98 * self.shvg * self.shvg;
        self.tank.set(self.time, treble, self.shvf);
    }
}

impl Plugin for DarkReverb {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.darkverb".into(),
            name: "Dark Reverb".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Reverb amplia y oscura, como la del Octatrack".into(),
            params: vec![
                ParamInfo::exp("time", "TIME", "Tiempo de decaimiento", 0.3, 30.0, 4.0).unit(Unit::Seconds),
                ParamInfo::linear("shvg", "SHVG", "Agudos de la cola: al máximo duran como los graves; más bajo, se apagan antes", 0.0, 100.0, 40.0).unit(Unit::Percent),
                ParamInfo::exp("shvf", "SHVF", "Frecuencia del estante que apaga los agudos", 200.0, 12_000.0, 2_000.0).unit(Unit::Hz),
                ParamInfo::exp("hp", "HP", "Pasa-altos de la entrada", 20.0, 4_000.0, 20.0).unit(Unit::Hz),
                ParamInfo::exp("lp", "LP", "Pasa-bajos de la entrada", 500.0, 20_000.0, 20_000.0).unit(Unit::Hz),
                ParamInfo::linear("mix", "MIX", "Mezcla entre el seco y la reverb", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::toggle("send", "SEND", "MIX como envío (el MIXF = SEND del Octatrack): el seco pasa entero y, al cerrar MIX, la cola sigue sonando", false),
                ParamInfo::linear("pre", "PRE", "Retardo antes de que la señal llegue a la reverb", 0.0, MAX_PRE * 1000.0, 20.0).unit(Unit::Ms),
                ParamInfo::linear("mono", "MONO", "Ancho de la reverb: de estéreo a mono", 0.0, 100.0, 0.0).unit(Unit::Percent),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        let pre_len = (sample_rate * MAX_PRE) as usize + 4;
        let mut v = Self {
            sample_rate,
            hp: [Svf::default(); 2],
            lp: [Svf::default(); 2],
            hp_coef: SvfCoef::new(20.0, sample_rate),
            lp_coef: SvfCoef::new(20_000.0, sample_rate),
            pre: [Line::new(pre_len), Line::new(pre_len)],
            diffuse: DIFFUSE_MS.map(|ch| ch.iter().map(|&ms| Diffuser::new(ms, 0.7, sample_rate)).collect()),
            tank: Tank::new(sample_rate, LINES_MS, 0.25),
            time: 4.0,
            shvg: 0.4,
            shvf: 2_000.0,
            mix: 0.0,
            send: false,
            pre_samples: 0.02 * sample_rate,
            mono: 0.0,
            silence: SilenceTracker::default(),
        };
        v.retune();
        v
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.time = value,
            1 => self.shvg = value / 100.0,
            2 => self.shvf = value,
            3 => self.hp_coef = SvfCoef::new(value, self.sample_rate),
            4 => self.lp_coef = SvfCoef::new(value, self.sample_rate),
            5 => self.mix = value / 100.0,
            6 => self.send = value >= 0.5,
            7 => self.pre_samples = value * 0.001 * self.sample_rate,
            8 => self.mono = value / 100.0,
            _ => {}
        }
        if matches!(index, 0..=2) {
            self.retune();
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let (dry, feed, wet) = mix_or_send(self.mix, self.send);
        let pre = self.pre_samples.max(1.0);
        for (xl, xr) in left.iter_mut().zip(right.iter_mut()) {
            let mut send = [*xl * feed, *xr * feed];
            for (c, s) in send.iter_mut().enumerate() {
                let (_, high) = self.hp[c].tick(*s, &self.hp_coef);
                let (low, _) = self.lp[c].tick(high, &self.lp_coef);
                self.pre[c].write(low);
                let mut v = self.pre[c].read(pre);
                for d in self.diffuse[c].iter_mut() {
                    v = d.tick(v);
                }
                *s = v;
            }
            let (l, r) = self.tank.tick(send[0], send[1]);
            // La cola oscura pierde energía en los agudos: se la levanta para
            // que con MIX al máximo suene parecido a lo que entra.
            let (l, r) = narrow(l * WET_GAIN, r * WET_GAIN, self.mono);
            *xl = *xl * dry + l * wet;
            *xr = *xr * dry + r * wet;
        }
        let tail = (self.sample_rate * (self.time * 1.5 + MAX_PRE)) as usize;
        Status { silent: self.silence.update(input_quiet, left, right, tail) }
    }

    fn reset(&mut self) {
        self.hp = [Svf::default(); 2];
        self.lp = [Svf::default(); 2];
        for l in self.pre.iter_mut() {
            l.clear();
        }
        for d in self.diffuse.iter_mut().flatten() {
            d.clear();
        }
        self.tank.clear();
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    /// La respuesta a un golpe, sólo la reverb.
    fn impulse(set: &[(usize, f32)], secs: f32) -> (Vec<f32>, Vec<f32>) {
        let mut v = DarkReverb::new(48_000.0, 512);
        v.set_param(5, 100.0);
        for &(i, x) in set {
            v.set_param(i, x);
        }
        let n = (48_000.0 * secs) as usize;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        l[0] = 1.0;
        r[0] = 1.0;
        for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            v.process(cl, cr, &T);
        }
        (l, r)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn time_sets_how_long_the_tail_lasts() {
        // Del primer medio segundo al siguiente, cuánto baja (en dB) con 2 s y con 10 s.
        let drop = |time: f32| {
            let (l, _) = impulse(&[(0, time), (1, 100.0)], 1.5);
            20.0 * (rms(&l[24_000..48_000]) / rms(&l[48_000..72_000])).log10()
        };
        let (short, long) = (drop(2.0), drop(10.0));
        // RT60 de 2 s: 60 dB en 2 s, o sea 15 dB en medio segundo.
        assert!((short - 15.0).abs() < 4.0, "TIME 2 s baja {short:.1} dB en medio segundo");
        assert!(long < 6.0, "TIME 10 s baja {long:.1} dB en medio segundo");
    }

    #[test]
    fn a_lower_shvg_makes_the_tail_darker() {
        // Lo agudo de la cola (la diferencia entre samples) respecto de todo.
        let bright = |shvg: f32| {
            let (l, _) = impulse(&[(0, 6.0), (1, shvg), (2, 1_000.0)], 2.0);
            let tail = &l[48_000..96_000];
            let diff: Vec<f32> = tail.windows(2).map(|w| w[1] - w[0]).collect();
            rms(&diff) / rms(tail)
        };
        let (open, dark) = (bright(100.0), bright(0.0));
        assert!(dark < open * 0.5, "SHVG 0 debería apagar los agudos: {dark:.3} contra {open:.3}");
    }

    #[test]
    fn the_tail_is_wide_and_mono_closes_it() {
        let corr = |mono: f32| {
            let (l, r) = impulse(&[(8, mono)], 1.0);
            let (l, r) = (&l[4_800..], &r[4_800..]);
            l.iter().zip(r).map(|(a, b)| a * b).sum::<f32>() / (rms(l) * rms(r) * l.len() as f32)
        };
        assert!(corr(0.0).abs() < 0.3, "en estéreo los dos lados son distintos ({:.2})", corr(0.0));
        assert!(corr(100.0) > 0.99, "MONO al máximo: iguales");
    }

    #[test]
    fn pre_delays_the_start_and_the_tail_stays_bounded() {
        let (l, _) = impulse(&[(7, 100.0)], 4.0);
        let first = l.iter().position(|v| v.abs() > 1e-4).unwrap();
        assert!(first >= 4_800, "con PRE 100 ms empieza a los {first} samples");
        assert!(l.iter().all(|v| v.is_finite() && v.abs() < 2.0));
        // Con TIME al máximo no se dispara.
        let (l, _) = impulse(&[(0, 30.0), (1, 100.0)], 4.0);
        assert!(l.iter().all(|v| v.is_finite() && v.abs() < 2.0));
    }
}
