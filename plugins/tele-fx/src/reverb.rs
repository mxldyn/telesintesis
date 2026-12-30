use crate::SilenceTracker;
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Peine con amortiguación (Freeverb).
struct Comb {
    buf: Vec<f32>,
    pos: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(1)], pos: 0, store: 0.0 }
    }

    #[inline]
    fn tick(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.pos];
        self.store = out * (1.0 - damp) + self.store * damp;
        self.buf[self.pos] = x + self.store * feedback;
        self.pos = (self.pos + 1) % self.buf.len();
        out
    }
}

struct Allpass {
    buf: Vec<f32>,
    pos: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(1)], pos: 0 }
    }

    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let b = self.buf[self.pos];
        self.buf[self.pos] = x + b * 0.5;
        self.pos = (self.pos + 1) % self.buf.len();
        b - x
    }
}

const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASSES: [usize; 4] = [556, 441, 341, 225];
const STEREO_SPREAD: usize = 23;

/// Reverb estilo Freeverb (8 peines + 4 pasa-todos por canal). El seco pasa
/// siempre; MIX es el nivel de la reverb.
pub struct Reverb {
    sample_rate: f32,
    combs: [Vec<Comb>; 2],
    allpasses: [Vec<Allpass>; 2],
    size: f32,
    damp: f32,
    mix: f32,
    /// MIX es lo que entra a la reverb, no lo que sale de ella.
    send: bool,
    /// Cuánto del seco pasa: 1 normal, 0 sólo la reverb.
    dry: f32,
    silence: SilenceTracker,
}

impl Plugin for Reverb {
    fn descriptor() -> Descriptor {
        Descriptor {
            links: Vec::new(),
            graph: None,
            id: "tele.reverb".into(),
            name: "Reverb".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Reverb estilo Freeverb".into(),
            params: vec![
                ParamInfo::linear("size", "SIZE", "Tamaño", 0.0, 100.0, 50.0).unit(Unit::Percent),
                ParamInfo::linear("damp", "DAMP", "Amortiguación", 0.0, 100.0, 50.0).unit(Unit::Percent),
                ParamInfo::linear("mix", "MIX", "Nivel de la reverb", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::toggle("send", "SEND", "MIX como envío: dice cuánto entra a la reverb y, al cerrarlo, la cola sigue sonando", false),
                ParamInfo::toggle("wet", "WET", "Sólo la reverb, sin el seco (para canales de retorno)", false),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        let scale = sample_rate / 44_100.0;
        let len = |base: usize, ch: usize| ((base + ch * STEREO_SPREAD) as f32 * scale) as usize;
        Self {
            sample_rate,
            combs: [0, 1].map(|ch| COMBS.iter().map(|&b| Comb::new(len(b, ch))).collect()),
            allpasses: [0, 1].map(|ch| ALLPASSES.iter().map(|&b| Allpass::new(len(b, ch))).collect()),
            size: 0.5,
            damp: 0.5,
            mix: 0.0,
            send: false,
            dry: 1.0,
            silence: SilenceTracker::default(),
        }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.size = value / 100.0,
            1 => self.damp = value / 100.0,
            2 => self.mix = value / 100.0,
            3 => self.send = value >= 0.5,
            4 => self.dry = if value >= 0.5 { 0.0 } else { 1.0 },
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let feedback = 0.7 + 0.28 * self.size;
        let damp = 0.4 * self.damp;
        // Con SEND, MIX es cuánto entra a la reverb, y lo que sale va entero.
        let (feed, wet) = if self.send { (self.mix, 0.6) } else { (1.0, self.mix * 0.6) };
        for (xl, xr) in left.iter_mut().zip(right.iter_mut()) {
            let input = (*xl + *xr) * 0.015 * feed;
            let mut out = [0.0f32; 2];
            for (ch, o) in out.iter_mut().enumerate() {
                let mut acc = 0.0;
                for c in self.combs[ch].iter_mut() {
                    acc += c.tick(input, feedback, damp);
                }
                for a in self.allpasses[ch].iter_mut() {
                    acc = a.tick(acc);
                }
                *o = acc;
            }
            *xl = *xl * self.dry + out[0] * wet;
            *xr = *xr * self.dry + out[1] * wet;
        }
        // Con SIZE al máximo la cola dura varios segundos.
        let tail = (self.sample_rate * 8.0) as usize;
        Status { silent: self.silence.update(input_quiet, left, right, tail) }
    }

    fn reset(&mut self) {
        for c in self.combs.iter_mut().flatten() {
            c.buf.fill(0.0);
            c.store = 0.0;
        }
        for a in self.allpasses.iter_mut().flatten() {
            a.buf.fill(0.0);
        }
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_a_bounded_tail() {
        let t = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
        let mut v = Reverb::new(48_000.0, 512);
        v.set_param(0, 80.0);
        v.set_param(2, 100.0);
        let n = 48_000;
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        l[0] = 1.0;
        r[0] = 1.0;
        for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            v.process(cl, cr, &t);
        }
        let rms = (l[12_000..24_000].iter().map(|x| x * x).sum::<f32>() / 12_000.0).sqrt();
        assert!(rms > 1e-4, "sin cola de reverb");
        assert!(l.iter().all(|x| x.is_finite() && x.abs() < 2.0));
    }
}
