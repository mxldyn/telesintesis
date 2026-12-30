use crate::SilenceTracker;
use crate::modline::{Line, mix_or_send};
use crate::tank::{Svf, SvfCoef};
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Largo de cada resorte (dos por lado), en milisegundos.
const SPRINGS_MS: [[f32; 2]; 2] = [[33.7, 41.3], [37.1, 45.9]];

/// Cuántos pasa-todos dispersan cada resorte y con qué coeficiente, para cada
/// TYPE: de casi transparente a bien «resortero».
const TYPES: [(usize, f32); 3] = [(6, 0.5), (14, 0.62), (28, 0.7)];
const MAX_STAGES: usize = 28;

/// Un resorte: una línea realimentada con una cadena de pasa-todos de primer
/// orden adentro. Los pasa-todos retrasan más los graves que los agudos
/// (dispersión): cada vuelta llega como un «chirp», el twang del resorte.
struct Spring {
    line: Line,
    len: f32,
    stages: [f32; MAX_STAGES],
    low: f32,
    gain: f32,
}

impl Spring {
    #[inline]
    fn tick(&mut self, x: f32, kind: (usize, f32), lowpass: f32) -> f32 {
        let (count, a) = kind;
        let mut v = self.line.read(self.len);
        for z in self.stages[..count].iter_mut() {
            let y = a * v + *z;
            *z = v - a * y;
            v = y;
        }
        // Un resorte de verdad pierde los agudos en cada vuelta.
        self.low += lowpass * (v - self.low);
        self.line.write(x + (self.low * self.gain).tanh());
        v
    }

    fn clear(&mut self) {
        self.line.clear();
        self.stages = [0.0; MAX_STAGES];
        self.low = 0.0;
    }
}

/// La Spring Reverb del Octatrack (aproximada): dos resortes por lado,
/// alimentados en mono como un tanque de verdad. TIME es lo que tardan en
/// apagarse, HP y LP filtran lo que sale, TYPE va de casi transparente a bien
/// resortero en tres pasos y BAL inclina la reverb a la izquierda o la derecha.
pub struct SpringReverb {
    sample_rate: f32,
    springs: [[Spring; 2]; 2],
    hp: [Svf; 2],
    lp: [Svf; 2],
    hp_coef: SvfCoef,
    lp_coef: SvfCoef,
    time: f32,
    mix: f32,
    send: bool,
    kind: usize,
    bal: f32,
    lowpass: f32,
    silence: SilenceTracker,
}

impl SpringReverb {
    fn retune(&mut self) {
        for s in self.springs.iter_mut().flatten() {
            s.gain = 10f32.powf(-3.0 * s.len / self.sample_rate / self.time.max(0.05));
        }
    }
}

impl Plugin for SpringReverb {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.spring".into(),
            name: "Spring Reverb".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Reverb de resortes, como la del Octatrack".into(),
            params: vec![
                ParamInfo::exp("time", "TIME", "Tiempo de decaimiento de los resortes", 0.2, 8.0, 2.0).unit(Unit::Seconds),
                ParamInfo::exp("hp", "HP", "Pasa-altos de los resortes", 20.0, 4_000.0, 100.0).unit(Unit::Hz),
                ParamInfo::exp("lp", "LP", "Pasa-bajos de los resortes", 500.0, 20_000.0, 6_000.0).unit(Unit::Hz),
                ParamInfo::linear("mix", "MIX", "Mezcla entre el seco y la reverb", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::toggle("send", "SEND", "MIX como envío (el MIXF = SEND del Octatrack): el seco pasa entero y, al cerrar MIX, la cola sigue sonando", false),
                ParamInfo::choice("type", "TYPE", "Tipo de resorte: de casi transparente a bien resortero", &["1", "2", "3"], 1),
                ParamInfo::linear("bal", "BAL", "Balance de la reverb entre izquierda y derecha", -100.0, 100.0, 0.0).unit(Unit::Percent),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        let spring = |ms: f32| {
            let len = ms * 0.001 * sample_rate;
            Spring { line: Line::new(len as usize + 8), len, stages: [0.0; MAX_STAGES], low: 0.0, gain: 0.0 }
        };
        let mut v = Self {
            sample_rate,
            springs: SPRINGS_MS.map(|side| side.map(spring)),
            hp: [Svf::default(); 2],
            lp: [Svf::default(); 2],
            hp_coef: SvfCoef::new(100.0, sample_rate),
            lp_coef: SvfCoef::new(6_000.0, sample_rate),
            time: 2.0,
            mix: 0.0,
            send: false,
            kind: 1,
            bal: 0.0,
            lowpass: 1.0 - (-std::f32::consts::TAU * 5_000.0 / sample_rate).exp(),
            silence: SilenceTracker::default(),
        };
        v.retune();
        v
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => {
                self.time = value;
                self.retune();
            }
            1 => self.hp_coef = SvfCoef::new(value, self.sample_rate),
            2 => self.lp_coef = SvfCoef::new(value, self.sample_rate),
            3 => self.mix = value / 100.0,
            4 => self.send = value >= 0.5,
            5 => self.kind = (value.round() as usize).min(TYPES.len() - 1),
            6 => self.bal = value / 100.0,
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let (dry, feed, wet) = mix_or_send(self.mix, self.send);
        let kind = TYPES[self.kind];
        let balance = [(1.0 - self.bal).min(1.0), (1.0 + self.bal).min(1.0)];
        for (xl, xr) in left.iter_mut().zip(right.iter_mut()) {
            let mono = (*xl + *xr) * 0.5 * feed;
            let mut out = [0.0f32; 2];
            for (c, o) in out.iter_mut().enumerate() {
                let v: f32 = self.springs[c].iter_mut().map(|s| s.tick(mono, kind, self.lowpass)).sum();
                let (_, high) = self.hp[c].tick(v, &self.hp_coef);
                let (low, _) = self.lp[c].tick(high, &self.lp_coef);
                *o = low * balance[c];
            }
            *xl = *xl * dry + out[0] * wet;
            *xr = *xr * dry + out[1] * wet;
        }
        let tail = (self.sample_rate * self.time * 1.5) as usize;
        Status { silent: self.silence.update(input_quiet, left, right, tail) }
    }

    fn reset(&mut self) {
        for s in self.springs.iter_mut().flatten() {
            s.clear();
        }
        self.hp = [Svf::default(); 2];
        self.lp = [Svf::default(); 2];
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_springs_ring_with_a_bounded_tail_and_bal_leans_it() {
        let t = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
        let run = |set: &[(usize, f32)]| {
            let mut v = SpringReverb::new(48_000.0, 512);
            v.set_param(3, 100.0);
            for &(i, x) in set {
                v.set_param(i, x);
            }
            let n = 96_000;
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            l[0] = 1.0;
            r[0] = 1.0;
            for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
                v.process(cl, cr, &t);
            }
            (l, r)
        };
        let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
        for kind in 0..3 {
            let (l, _) = run(&[(0, 8.0), (5, kind as f32)]);
            assert!(l.iter().all(|v| v.is_finite() && v.abs() < 2.0), "TYPE {kind} se dispara");
            assert!(energy(&l[48_000..]) > 1e-6, "TYPE {kind}: con TIME 8 s sigue sonando al segundo");
        }
        let (l, r) = run(&[(6, -100.0)]);
        assert!(energy(&r) < 1e-9 && energy(&l) > 1e-4, "BAL a la izquierda");
    }
}
