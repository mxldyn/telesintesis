use crate::SilenceTracker;
use std::f32::consts::PI;
use teleplug::{Descriptor, Graph, ParamInfo, Plugin, Status, Transport, Unit};

/// Filtro de variable de estado TPT (Zavalishin/Cytomic), un canal.
#[derive(Default, Clone, Copy)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

#[derive(Clone, Copy)]
struct Coefs {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl Coefs {
    /// `k` es la amortiguación: `teleplug::damping(reso)` (reso 1 ≈ casi
    /// auto-oscilación) o `FLAT_DAMPING` para la segunda etapa.
    fn new(hz: f32, sample_rate: f32, k: f32) -> Self {
        let g = (PI * hz.min(sample_rate * 0.45) / sample_rate).tan();
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a1, a2: g * a1, a3: g * g * a1, k }
    }
}

impl Svf {
    /// Devuelve (pasa-bajos, pasa-altos).
    #[inline]
    fn tick(&mut self, c: &Coefs, x: f32) -> (f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, x - c.k * v1 - v2)
    }
}

const MIN_HZ: f32 = 20.0;
const MAX_HZ: f32 = 20_000.0;
/// Cada cuántos samples se recalculan los coeficientes.
const CHUNK: usize = 16;

/// Pasa-altos y pasa-bajos en serie con resonancia compartida, de 12 o 24 dB
/// por octava. HP al mínimo y LP al máximo = transparente.
pub struct Filter {
    sample_rate: f32,
    hp: [Svf; 2],
    lp: [Svf; 2],
    /// Segunda etapa de cada uno, para los 24 dB por octava.
    hp2: [Svf; 2],
    lp2: [Svf; 2],
    steep: bool,
    /// Cortes suavizados en escala logarítmica.
    hp_log: f32,
    lp_log: f32,
    target: [f32; 2],
    reso: f32,
    silence: SilenceTracker,
}

impl Plugin for Filter {
    fn descriptor() -> Descriptor {
        Descriptor {
            links: Vec::new(),
            graph: Some(Graph::Filter { hp: Some("hp".into()), lp: Some("lp".into()), reso: Some("reso".into()), slope: Some("slope".into()) }),
            id: "tele.filter".into(),
            name: "Filter".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Pasa-altos y pasa-bajos en serie (SVF) con resonancia".into(),
            params: vec![
                ParamInfo::exp("hp", "HP", "Pasa-altos", MIN_HZ, MAX_HZ, MIN_HZ).unit(Unit::Hz),
                ParamInfo::exp("lp", "LP", "Pasa-bajos", MIN_HZ, MAX_HZ, MAX_HZ).unit(Unit::Hz),
                ParamInfo::linear("reso", "RESO", "Resonancia", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::choice("slope", "SLOP", "Pendiente", &["12dB", "24dB"], 1),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        Self {
            sample_rate,
            hp: Default::default(),
            lp: Default::default(),
            hp2: Default::default(),
            lp2: Default::default(),
            steep: true,
            hp_log: MIN_HZ.ln(),
            lp_log: MAX_HZ.ln(),
            target: [MIN_HZ.ln(), MAX_HZ.ln()],
            reso: 0.0,
            silence: SilenceTracker::default(),
        }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.target[0] = value.clamp(MIN_HZ, MAX_HZ).ln(),
            1 => self.target[1] = value.clamp(MIN_HZ, MAX_HZ).ln(),
            2 => self.reso = value / 100.0,
            3 => {
                let steep = value >= 0.5;
                if steep && !self.steep {
                    // La segunda etapa entra limpia.
                    self.hp2 = Default::default();
                    self.lp2 = Default::default();
                }
                self.steep = steep;
            }
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        for (cl, cr) in left.chunks_mut(CHUNK).zip(right.chunks_mut(CHUNK)) {
            self.hp_log += (self.target[0] - self.hp_log) * 0.15;
            self.lp_log += (self.target[1] - self.lp_log) * 0.15;
            let (hp, lp) = (self.hp_log.exp(), self.lp_log.exp());
            let use_hp = hp > MIN_HZ * 1.01;
            let use_lp = lp < MAX_HZ * 0.99;
            if !use_hp && !use_lp {
                continue;
            }
            let k = teleplug::damping(self.reso);
            let hc = Coefs::new(hp, self.sample_rate, k);
            let lc = Coefs::new(lp, self.sample_rate, k);
            let hc2 = Coefs::new(hp, self.sample_rate, teleplug::FLAT_DAMPING);
            let lc2 = Coefs::new(lp, self.sample_rate, teleplug::FLAT_DAMPING);
            let steep = self.steep;
            for (ch, buf) in [&mut *cl, &mut *cr].into_iter().enumerate() {
                for x in buf.iter_mut() {
                    if use_hp {
                        *x = self.hp[ch].tick(&hc, *x).1;
                        if steep {
                            *x = self.hp2[ch].tick(&hc2, *x).1;
                        }
                    }
                    if use_lp {
                        *x = self.lp[ch].tick(&lc, *x).0;
                        if steep {
                            *x = self.lp2[ch].tick(&lc2, *x).0;
                        }
                    }
                }
            }
        }
        // Con resonancia alta el filtro "suena" un rato: medio segundo de margen.
        let tail = (self.sample_rate * 0.5) as usize;
        Status { silent: self.silence.update(input_quiet, left, right, tail) }
    }

    fn reset(&mut self) {
        self.hp = Default::default();
        self.lp = Default::default();
        self.hp2 = Default::default();
        self.lp2 = Default::default();
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn sine(hz: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2.0 * PI * hz * i as f32 / 48_000.0).sin()).collect()
    }

    fn run(hp: f32, lp: f32, hz: f32) -> Vec<f32> {
        let mut f = Filter::new(48_000.0, 512);
        f.set_param(0, hp);
        f.set_param(1, lp);
        let (mut l, mut r) = (sine(hz, 9600), sine(hz, 9600));
        for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            f.process(cl, cr, &T);
        }
        l
    }

    /// La curva que el host dibuja es la del filtro: se mide con senos.
    #[test]
    fn the_graph_follows_what_the_filter_does() {
        let measure = |hp: f32, lp: f32, reso: f32, steep: bool, hz: f32| {
            let mut f = Filter::new(48_000.0, 512);
            f.set_param(0, hp);
            f.set_param(1, lp);
            f.set_param(2, reso);
            f.set_param(3, steep as u8 as f32);
            let (mut l, mut r) = (sine(hz, 19200), sine(hz, 19200));
            for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
                f.process(cl, cr, &T);
            }
            rms(&l[9600..]) / rms(&sine(hz, 9600))
        };
        for steep in [false, true] {
            for (hp, lp, reso, hz) in [(MIN_HZ, 1000.0, 0.0, 1000.0), (MIN_HZ, 1000.0, 80.0, 1000.0), (MIN_HZ, 500.0, 50.0, 2000.0), (800.0, MAX_HZ, 60.0, 200.0), (300.0, 3000.0, 90.0, 300.0), (300.0, 3000.0, 30.0, 1000.0)] {
                let drawn = teleplug::filter_gain((hp > MIN_HZ).then_some(hp), (lp < MAX_HZ).then_some(lp), reso / 100.0, steep, hz);
                let real = measure(hp, lp, reso, steep, hz);
                assert!((drawn / real).log10().abs() * 20.0 < 1.0, "hp {hp} lp {lp} reso {reso} steep {steep} a {hz} Hz: dibuja {drawn}, mide {real}");
            }
        }
        // 24 dB por octava: dos octavas arriba del corte cae el doble (en dB).
        let (soft, hard) = (measure(MIN_HZ, 500.0, 0.0, false, 2000.0), measure(MIN_HZ, 500.0, 0.0, true, 2000.0));
        assert!(soft.log10() * 20.0 < -22.0 && hard.log10() * 20.0 < -46.0, "{soft} {hard}");
    }

    #[test]
    fn transparent_at_defaults() {
        assert_eq!(run(MIN_HZ, MAX_HZ, 1000.0), sine(1000.0, 9600));
    }

    #[test]
    fn lowpass_and_highpass_cut() {
        assert!(rms(&run(MIN_HZ, 175.0, 5000.0)[4800..]) < 0.05);
        assert!(rms(&run(3000.0, MAX_HZ, 60.0)[4800..]) < 0.05);
    }

    #[test]
    fn reports_silence_after_its_tail() {
        let mut f = Filter::new(48_000.0, 512);
        let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
        let mut last = Status::default();
        for _ in 0..60 {
            last = f.process(&mut l, &mut r, &T);
        }
        assert!(last.silent);
    }
}
