use crate::SilenceTracker;
use crate::modline::mix_or_send;
use crate::tank::{Diffuser, Svf, SvfCoef, Tank, narrow};
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Líneas cortas y apretadas: la densidad de una placa.
const LINES_MS: [f32; 8] = [19.7, 23.3, 27.1, 31.9, 35.3, 41.9, 45.7, 53.3];
const DIFFUSE_MS: [[f32; 4]; 2] = [[2.31, 1.73, 6.11, 4.43], [2.53, 1.91, 6.37, 4.19]];
/// GATE en su máximo: sin compuerta.
const GATE_OFF: f32 = 5_000.0;

/// La Gatebox Plate Reverb del Octatrack (aproximada): una placa densa con
/// compuerta. DAMP son las «paredes blandas»: cuanto más alto, antes se apaga
/// (sobre todo lo agudo). Cuando la entrada queda por debajo de GVOL durante
/// GATE, la reverb se corta; GATE al máximo (INF) la deja sonar entera. HP y
/// LP filtran la reverb. Del setup entran GVOL, MONO y MIXF (la llave SEND);
/// BAL no.
pub struct PlateReverb {
    sample_rate: f32,
    diffuse: [Vec<Diffuser>; 2],
    tank: Tank,
    hp: [Svf; 2],
    lp: [Svf; 2],
    hp_coef: SvfCoef,
    lp_coef: SvfCoef,
    time: f32,
    damp: f32,
    gate_ms: f32,
    mix: f32,
    send: bool,
    gate_level: f32,
    mono: f32,
    /// Lo que sigue al nivel de la entrada, cuánto lleva por debajo de GVOL
    /// y la ganancia de la compuerta (que se abre y se cierra sin clics).
    env: f32,
    below: f32,
    gate: f32,
    silence: SilenceTracker,
}

impl PlateReverb {
    fn retune(&mut self) {
        self.tank.set(self.time * (1.0 - 0.5 * self.damp), 1.0 - 0.95 * self.damp, 3_000.0);
    }
}

impl Plugin for PlateReverb {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.plate".into(),
            name: "Plate Reverb".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Placa con compuerta, como la Gatebox del Octatrack".into(),
            params: vec![
                ParamInfo::exp("time", "TIME", "Tiempo de decaimiento", 0.2, 10.0, 2.0).unit(Unit::Seconds),
                ParamInfo::linear("damp", "DAMP", "Paredes blandas: más alto, se apaga antes", 0.0, 100.0, 30.0).unit(Unit::Percent),
                ParamInfo::exp("gate", "GATE", "Tiempo hasta que la compuerta corta la reverb (INF: sin compuerta)", 20.0, GATE_OFF, GATE_OFF).unit(Unit::Ms).snaps(&[(GATE_OFF, "INF")]),
                ParamInfo::exp("hp", "HP", "Pasa-altos de la reverb", 20.0, 4_000.0, 20.0).unit(Unit::Hz),
                ParamInfo::exp("lp", "LP", "Pasa-bajos de la reverb", 500.0, 20_000.0, 20_000.0).unit(Unit::Hz),
                ParamInfo::linear("mix", "MIX", "Mezcla entre el seco y la reverb", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::toggle("send", "SEND", "MIX como envío (el MIXF = SEND del Octatrack): el seco pasa entero y, al cerrar MIX, la cola sigue sonando", false),
                ParamInfo::linear("gvol", "GVOL", "Nivel de la entrada por debajo del cual cuenta la compuerta", -60.0, 0.0, -40.0).unit(Unit::Db),
                ParamInfo::linear("mono", "MONO", "Ancho de la reverb: de estéreo a mono", 0.0, 100.0, 0.0).unit(Unit::Percent),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        let mut v = Self {
            sample_rate,
            diffuse: DIFFUSE_MS.map(|ch| ch.iter().map(|&ms| Diffuser::new(ms, 0.75, sample_rate)).collect()),
            tank: Tank::new(sample_rate, LINES_MS, 0.08),
            hp: [Svf::default(); 2],
            lp: [Svf::default(); 2],
            hp_coef: SvfCoef::new(20.0, sample_rate),
            lp_coef: SvfCoef::new(20_000.0, sample_rate),
            time: 2.0,
            damp: 0.3,
            gate_ms: GATE_OFF,
            mix: 0.0,
            send: false,
            gate_level: 0.01,
            mono: 0.0,
            env: 0.0,
            below: 0.0,
            gate: 1.0,
            silence: SilenceTracker::default(),
        };
        v.retune();
        v
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.time = value,
            1 => self.damp = value / 100.0,
            2 => self.gate_ms = value,
            3 => self.hp_coef = SvfCoef::new(value, self.sample_rate),
            4 => self.lp_coef = SvfCoef::new(value, self.sample_rate),
            5 => self.mix = value / 100.0,
            6 => self.send = value >= 0.5,
            7 => self.gate_level = 10f32.powf(value / 20.0),
            8 => self.mono = value / 100.0,
            _ => {}
        }
        if matches!(index, 0 | 1) {
            self.retune();
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let (dry, feed, wet) = mix_or_send(self.mix, self.send);
        let gated = self.gate_ms < GATE_OFF - 1.0;
        let hold = self.gate_ms * 0.001 * self.sample_rate;
        // El seguidor cae en 50 ms; la compuerta se cierra en 10 ms y se abre en 1.
        let release = (-1.0 / (0.05 * self.sample_rate)).exp();
        let (close, open) = (1.0 - (-1.0 / (0.01 * self.sample_rate)).exp(), 1.0 - (-1.0 / (0.001 * self.sample_rate)).exp());
        for (xl, xr) in left.iter_mut().zip(right.iter_mut()) {
            let peak = xl.abs().max(xr.abs());
            self.env = peak.max(self.env * release);
            self.below = if self.env < self.gate_level { self.below + 1.0 } else { 0.0 };
            let target = if gated && self.below > hold { 0.0 } else { 1.0 };
            self.gate += (target - self.gate) * if target > self.gate { open } else { close };
            let mut send = [*xl * feed, *xr * feed];
            for (c, s) in send.iter_mut().enumerate() {
                for d in self.diffuse[c].iter_mut() {
                    *s = d.tick(*s);
                }
            }
            let (l, r) = self.tank.tick(send[0], send[1]);
            let mut out = [l, r];
            for (c, o) in out.iter_mut().enumerate() {
                let (_, high) = self.hp[c].tick(*o, &self.hp_coef);
                let (low, _) = self.lp[c].tick(high, &self.lp_coef);
                *o = low * self.gate * 2.2;
            }
            let (l, r) = narrow(out[0], out[1], self.mono);
            *xl = *xl * dry + l * wet;
            *xr = *xr * dry + r * wet;
        }
        let tail = (self.sample_rate * self.time * 1.5) as usize;
        Status { silent: self.silence.update(input_quiet, left, right, tail) }
    }

    fn reset(&mut self) {
        for d in self.diffuse.iter_mut().flatten() {
            d.clear();
        }
        self.tank.clear();
        self.hp = [Svf::default(); 2];
        self.lp = [Svf::default(); 2];
        (self.env, self.below, self.gate) = (0.0, 0.0, 1.0);
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_cuts_the_tail_once_the_input_stays_quiet() {
        let t = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
        let tail = |gate: f32| {
            let mut v = PlateReverb::new(48_000.0, 512);
            v.set_param(0, 8.0);
            v.set_param(5, 100.0);
            v.set_param(2, gate);
            // Un golpe de 50 ms de ruido y después silencio.
            let n = 48_000;
            let mut seed = 1u32;
            let (mut l, mut r): (Vec<f32>, Vec<f32>) = (0..n)
                .map(|i| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let x = if i < 2_400 { (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5 } else { 0.0 };
                    (x, x)
                })
                .unzip();
            for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
                v.process(cl, cr, &t);
            }
            // El seguidor tarda unos 200 ms en bajar de GVOL, más los 200 de GATE.
            l[36_000..].iter().map(|x| x.abs()).fold(0.0, f32::max)
        };
        assert!(tail(GATE_OFF) > 1e-3, "con GATE en INF la cola sigue");
        assert!(tail(200.0) < 1e-5, "con GATE 200 ms la cola se corta");
    }
}
