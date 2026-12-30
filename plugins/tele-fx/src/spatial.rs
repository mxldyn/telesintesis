use crate::SilenceTracker;
use crate::modline::Line;
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// El retardo más largo de la señal ensanchada.
const MAX_DELAY: f32 = 0.030;

/// Spatializer, como el del Octatrack: ensancha la imagen estéreo (o le
/// inventa una a un sample mono) sumando a un canal, y restando del otro,
/// una copia retardada y filtrada del centro. Sumados a mono, lo agregado
/// se cancela. `M/S` deja además pesar el centro y los costados.
pub struct Spatializer {
    sample_rate: f32,
    line: Line,
    /// Pasa-altos y pasa-bajos de la señal ensanchada.
    hp_state: f32,
    lp_state: f32,
    input: f32,
    depth: f32,
    width: f32,
    width_now: f32,
    hp: f32,
    lp: f32,
    send: f32,
    phase: usize,
    ms: bool,
    mid: f32,
    side: f32,
    silence: SilenceTracker,
}

impl Plugin for Spatializer {
    fn descriptor() -> Descriptor {
        let gain = |id: &str, label: &str, name: &str| ParamInfo::linear(id, label, name, 0.0, 200.0, 100.0).unit(Unit::Percent);
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.spatial".into(),
            name: "Spatializer".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Ensancha o angosta la imagen estéreo, como el Spatializer del Octatrack".into(),
            params: vec![
                ParamInfo::linear("inp", "INP", "Nivel de la señal seca", 0.0, 100.0, 100.0).unit(Unit::Percent),
                ParamInfo::linear("dpth", "DPTH", "Profundidad de la señal ensanchada (negativa: invertida)", -100.0, 100.0, 50.0).unit(Unit::Percent),
                ParamInfo::linear("wdth", "WDTH", "Cuánto se abre: el retardo de la señal ensanchada", 0.0, 100.0, 50.0).unit(Unit::Percent),
                ParamInfo::exp("hp", "HP", "Pasa-altos de la señal ensanchada", 20.0, 4_000.0, 20.0).unit(Unit::Hz),
                ParamInfo::exp("lp", "LP", "Pasa-bajos de la señal ensanchada", 500.0, 20_000.0, 20_000.0).unit(Unit::Hz),
                ParamInfo::linear("send", "SEND", "Nivel de la señal ensanchada", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::choice("phse", "PHSE", "Invierte la fase de la señal ensanchada en un canal, en el otro o en los dos", &["NONE", "L", "R", "L,R"], 0),
                ParamInfo::toggle("ms", "M/S", "Activa MG y SG", false),
                gain("mg", "MG", "Ganancia del centro (con M/S)"),
                gain("sg", "SG", "Ganancia de los costados (con M/S)"),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        Self {
            sample_rate,
            line: Line::new((sample_rate * MAX_DELAY) as usize + 8),
            hp_state: 0.0,
            lp_state: 0.0,
            input: 1.0,
            depth: 0.5,
            width: 0.5,
            width_now: 0.5,
            hp: 20.0,
            lp: 20_000.0,
            send: 0.0,
            phase: 0,
            ms: false,
            mid: 1.0,
            side: 1.0,
            silence: SilenceTracker::default(),
        }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.input = value / 100.0,
            1 => self.depth = value / 100.0,
            2 => self.width = value / 100.0,
            3 => self.hp = value.clamp(20.0, 4_000.0),
            4 => self.lp = value.clamp(500.0, 20_000.0),
            5 => self.send = value / 100.0,
            6 => self.phase = (value.round().max(0.0) as usize).min(3),
            7 => self.ms = value >= 0.5,
            8 => self.mid = value / 100.0,
            9 => self.side = value / 100.0,
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let pole = |hz: f32| 1.0 - (-std::f32::consts::TAU * hz.min(self.sample_rate * 0.45) / self.sample_rate).exp();
        let (kh, kl) = (pole(self.hp), pole(self.lp));
        let amount = self.depth * self.send;
        // PHSE: la copia entra con signos opuestos; invertir un canal la
        // deja igual en los dos (centrada), invertir los dos la da vuelta.
        let (sl, sr) = match self.phase {
            1 => (-1.0, -1.0),
            2 => (1.0, 1.0),
            3 => (-1.0, 1.0),
            _ => (1.0, -1.0),
        };
        let max = (self.line.len() - 3) as f32;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.width_now += (self.width - self.width_now) * 0.001;
            let (mut m, mut s) = ((*l + *r) * 0.5, (*l - *r) * 0.5);
            if self.ms {
                (m, s) = (m * self.mid, s * self.side);
            }
            let d = (1.0 + self.width_now * (self.sample_rate * MAX_DELAY - 1.0)).clamp(1.0, max);
            let wet = self.line.read(d);
            self.line.write(m);
            self.hp_state += (wet - self.hp_state) * kh;
            self.lp_state += (wet - self.hp_state - self.lp_state) * kl;
            let w = self.lp_state * amount;
            *l = (m + s) * self.input + w * sl;
            *r = (m - s) * self.input + w * sr;
        }
        Status { silent: self.silence.update(input_quiet, left, right, self.line.len()) }
    }

    fn reset(&mut self) {
        self.line.clear();
        (self.hp_state, self.lp_state) = (0.0, 0.0);
        self.width_now = self.width;
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    fn run(set: &[(usize, f32)], stereo: bool) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let mut fx = Spatializer::new(48_000.0, 256);
        for &(i, v) in set {
            fx.set_param(i, v);
        }
        fx.reset();
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
        };
        let input: Vec<f32> = (0..9600).map(|_| noise() * 0.5).collect();
        let mut l = input.clone();
        let mut r: Vec<f32> = if stereo { (0..9600).map(|_| noise() * 0.5).collect() } else { input.clone() };
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            fx.process(cl, cr, &T);
        }
        assert!(l.iter().chain(&r).all(|x| x.is_finite()));
        (input, l, r)
    }

    fn rms(x: impl Iterator<Item = f32>) -> f32 {
        let (mut sum, mut n) = (0.0, 0);
        for v in x {
            sum += v * v;
            n += 1;
        }
        (sum / n.max(1) as f32).sqrt()
    }

    #[test]
    fn closed_it_touches_nothing_and_open_it_spreads_a_mono_signal_without_hurting_the_mono_sum() {
        let (input, l, r) = run(&[], false);
        assert!(l.iter().zip(&input).all(|(a, b)| (a - b).abs() < 1e-6) && l == r);
        let (input, l, r) = run(&[(1, 100.0), (5, 100.0)], false);
        // Los canales dejan de ser iguales...
        assert!(rms(l.iter().zip(&r).map(|(a, b)| a - b)) > 0.3);
        // ...y la suma a mono es la entrada, tal cual.
        assert!(l.iter().zip(&r).zip(&input).all(|((a, b), x)| ((a + b) * 0.5 - x).abs() < 1e-5));
    }

    #[test]
    fn the_side_gain_narrows_to_mono_and_the_phase_switch_centers_the_spread() {
        // M/S con SG en 0: lo que era estéreo queda en el centro.
        let (_, l, r) = run(&[(7, 1.0), (9, 0.0)], true);
        assert!(l.iter().zip(&r).all(|(a, b)| (a - b).abs() < 1e-6));
        // Sin M/S, MG y SG no pesan.
        let (_, l, r) = run(&[(9, 0.0)], true);
        assert!(rms(l.iter().zip(&r).map(|(a, b)| a - b)) > 0.3);
        // PHSE en un canal: la copia entra igual en los dos, ya no abre.
        let (_, l, r) = run(&[(1, 100.0), (5, 100.0), (6, 1.0)], false);
        assert!(l.iter().zip(&r).all(|(a, b)| (a - b).abs() < 1e-6));
        // INP en 0 deja sólo la señal ensanchada.
        let (input, l, _) = run(&[(0, 0.0)], false);
        assert!(rms(l.into_iter()) < 1e-6 && rms(input.into_iter()) > 0.1);
    }
}
