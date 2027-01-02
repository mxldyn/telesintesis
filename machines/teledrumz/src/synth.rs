//! Cómo suena cada modelo. Un modelo son osciladores, ruido, filtros y caídas
//! exponenciales: todo lo que pide su perilla se lee una vez por bloque de
//! [`CONTROL`] muestras, así lo que se mueve mientras suena se oye.

use crate::legacy;
use crate::models::{KNOBS, Model};
use std::f32::consts::TAU;
use tele_dsp::parts::{CONTROL, Coefs, Svf, cutoff_hz, damping};

/// Por debajo de esto un sonido terminó (-80 dB).
const FLOOR: f32 = 1e-4;

/// Segundos hasta caer 60 dB: de 15 ms a 8 s.
pub fn decay_secs(v: f32) -> f32 {
    0.015 * 533.0f32.powf(v / 127.0)
}

/// Lo que dura un barrido de altura o un chasquido: de 2 a 400 ms.
fn short_secs(v: f32) -> f32 {
    0.002 * 200.0f32.powf(v / 127.0)
}

/// Por cuánto se multiplica en una muestra lo que cae 60 dB en `secs`.
fn fall(secs: f32, sr: f32) -> f32 {
    (-6.908 / (secs * sr)).exp()
}

fn semitones(x: f32) -> f32 {
    2f32.powf(x / 12.0)
}

/// Del centro de una perilla, en semitonos.
fn off(v: f32) -> f32 {
    semitones(v - 64.0)
}

fn unit(v: f32) -> f32 {
    v / 127.0
}

#[inline]
fn sine(p: f32) -> f32 {
    (p * TAU).sin()
}

/// La onda de un parche: seno, torcido o triángulo.
#[inline]
fn body(kind: u8, p: f32) -> f32 {
    match kind {
        0 => sine(p),
        1 => (p * TAU + 0.6 * sine(p)).sin() * 0.95 + 0.12 * sine(2.0 * p),
        _ => tri(p),
    }
}

#[inline]
fn tri(p: f32) -> f32 {
    let x = (p + 0.25).fract();
    1.0 - 4.0 * (x - 0.5).abs()
}

/// El salto de una sierra o una cuadrada, redondeado para que no se pliegue.
#[inline]
fn blep(p: f32, dt: f32) -> f32 {
    if p < dt {
        let x = p / dt;
        x + x - x * x - 1.0
    } else if p > 1.0 - dt {
        let x = (p - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

#[inline]
fn wave(kind: u8, p: f32, dt: f32) -> f32 {
    let pulse = |w: f32| {
        let x = if p < w { 1.0 } else { -1.0 };
        x + blep(p, dt) - blep((p + 1.0 - w).fract(), dt)
    };
    match kind {
        0 => sine(p),
        1 => tri(p),
        2 => 2.0 * p - 1.0 - blep(p, dt),
        3 => pulse(0.5),
        _ => pulse(0.2),
    }
}

/// Los seis osciladores de un platillo: relaciones que no son armónicas.
const METAL: [f32; 6] = [1.0, 1.483, 1.800, 2.546, 2.630, 3.897];
const RIDE: [[f32; 6]; 4] = [
    [1.0, 1.342, 1.523, 2.017, 2.643, 3.361],
    [1.0, 1.414, 1.732, 2.236, 2.646, 3.317],
    [1.0, 1.191, 1.682, 2.381, 2.828, 4.000],
    [1.0, 1.618, 1.871, 2.090, 3.146, 3.742],
];

/// Lo que mira el sintetizador en cada bloque.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    /// Las ocho perillas, con el LFO ya sumado.
    pub knobs: [f32; KNOBS],
    /// La nota del paso y la afinación del proyecto, como factor.
    pub ratio: f32,
    pub sr: f32,
}

#[derive(Clone, Copy)]
pub struct Synth {
    model: Model,
    pub active: bool,
    /// Muestras desde el golpe.
    t: u32,
    phase: [f32; 6],
    env: [f32; 4],
    svf: [Svf; 3],
    last: f32,
    rng: u32,
    /// Palmadas que van, y en cuántas muestras viene la siguiente.
    claps: u32,
    until: f32,
    old: legacy::Voice,
}

impl Default for Synth {
    fn default() -> Self {
        Self {
            model: Model::BdHard,
            active: false,
            t: 0,
            phase: [0.0; 6],
            env: [0.0; 4],
            svf: [Svf::default(); 3],
            last: 0.0,
            rng: 0x1234_5678,
            claps: 0,
            until: 0.0,
            old: legacy::Voice::default(),
        }
    }
}

impl Synth {
    pub fn start(&mut self, model: Model, c: &Ctx) {
        let (rng, phase, old) = (self.rng, self.phase, self.old);
        *self = Self { model, active: true, env: [1.0; 4], rng, old, ..Self::default() };
        if let Some(m) = model.legacy() {
            let [tune, decay, tone, punch] = [0, 1, 2, 3].map(|i| unit(c.knobs[i]));
            self.old.trigger(legacy::Hit { model: m, tune, decay, tone, punch }, c.sr);
        }
        // Los osciladores de un platillo no paran: cada golpe los agarra en
        // otro lado. Con RST, siempre en el mismo.
        if matches!(model, Model::HhBasic if c.knobs[4] < 0.5) {
            self.phase = phase;
        }
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1 << 23) as f32 - 1.0
    }

    /// Avanza el oscilador `i` y devuelve dónde está.
    #[inline]
    fn turn(&mut self, i: usize, dt: f32) -> f32 {
        let p = self.phase[i];
        self.phase[i] = (p + dt.clamp(0.0, 0.49)).fract();
        p
    }

    /// Un parche golpeado: la base de bombos, tambores y toms.
    #[allow(clippy::too_many_arguments)]
    fn skin(&mut self, out: &mut [f32], c: &Ctx, hz: f32, kind: u8, depth: f32, sweep: f32, hold: f32, decay: f32) {
        let (down, drop) = (fall(decay_secs(decay), c.sr), fall(short_secs(sweep), c.sr));
        let hold = (unit(hold).powi(2) * 0.3 * c.sr) as u32;
        for (i, o) in out.iter_mut().enumerate() {
            let dt = hz * (1.0 + depth * self.env[1]) / c.sr;
            let p = self.turn(0, dt);
            *o += body(kind, p) * self.env[0];
            self.env[1] *= drop;
            if self.t + i as u32 >= hold {
                self.env[0] *= down;
            }
        }
    }

    /// El chasquido del arranque: un golpe de ruido de un par de milésimas.
    fn tick(&mut self, out: &mut [f32], c: &Ctx, level: f32, bright: f32) {
        if level <= 0.0 || self.env[2] < FLOOR {
            return;
        }
        let drop = fall(0.012, c.sr);
        let f = Coefs::new(bright, 1.2, c.sr);
        for o in out {
            let n = self.noise() * 0.7 + if self.env[2] > 0.5 { 0.6 } else { 0.0 };
            *o += self.svf[2].tick(n, &f).1 * self.env[2] * level * 1.6;
            self.env[2] *= drop;
        }
    }

    /// Ruido filtrado, con su caída en `env[3]`.
    #[allow(clippy::too_many_arguments)]
    fn hiss(&mut self, out: &mut [f32], c: &Ctx, low: f32, high: f32, reso: f32, decay: f32, level: f32) {
        let down = fall(decay_secs(decay), c.sr);
        let (lp, hp) = (Coefs::new(high, damping(reso), c.sr), Coefs::new(low, 1.4, c.sr));
        for o in out {
            let n = self.noise();
            let x = self.svf[0].tick(n, &lp).0;
            *o += self.svf[1].tick(x, &hp).2 * self.env[3] * level;
            self.env[3] *= down;
        }
    }

    /// Seis cuadradas juntas, sin caída: la base de platillos y hats.
    fn metal(&mut self, out: &mut [f32], sr: f32, hz: [f32; 6]) {
        let dt = hz.map(|h| h / sr);
        for o in out {
            let mut sum = 0.0;
            for (i, dt) in dt.iter().enumerate() {
                sum += if self.turn(i, *dt) < 0.5 { 1.0 } else { -1.0 };
            }
            *o = sum / 6.0;
        }
    }

    /// Escribe el bloque en `out`.
    pub fn render(&mut self, out: &mut [f32], c: &Ctx) {
        out.fill(0.0);
        if !self.active {
            return;
        }
        let v = c.knobs;
        let list = |i: usize| v[i].round() as u8;
        let hz = |base: f32, knob: usize| base * off(v[knob]) * c.ratio;
        let n = out.len() as u32;
        match self.model {
            Model::BdHard | Model::BdSharp | Model::BdClassic => {
                let (base, span, push) = match self.model {
                    Model::BdHard => (49.0, 9.0, 1.8),
                    Model::BdSharp => (55.0, 16.0, 2.4),
                    _ => (46.2, 5.0, 1.0),
                };
                self.skin(out, c, hz(base, 0), list(5), unit(v[4]).powi(2) * span, v[3], v[2], v[1]);
                if push > 1.0 {
                    out.iter_mut().for_each(|x| *x = (*x * push).tanh() / push.tanh());
                }
                self.tick(out, c, unit(v[6]), if self.model == Model::BdSharp { 5_200.0 } else { 3_000.0 });
            }
            Model::BdSilky => {
                self.skin(out, c, hz(49.0, 0), 0, unit(v[2]).powi(2) * 7.0, v[3], v[4], v[1]);
                self.tick(out, c, unit(v[5]), 1_800.0);
                // El polvo cae con el cuerpo.
                let dust = unit(v[6]).powi(2) * 0.35;
                let f = Coefs::new(5_000.0, 1.0, c.sr);
                let env = self.env[0];
                for o in out.iter_mut() {
                    let n = self.noise();
                    *o += self.svf[0].tick(n, &f).1 * env * dust;
                }
            }
            Model::BdFm => {
                let (base, fm) = (hz(49.0, 0), off(v[6]) * 2.0);
                let (down, drop) = (fall(decay_secs(v[1]), c.sr), fall(short_secs(v[3]), c.sr));
                let mod_down = fall(short_secs(v[5]) * 3.0, c.sr);
                let amount = unit(v[2]).powi(2) * 1.6;
                let bend = unit(v[4]) * 3.0;
                for o in out.iter_mut() {
                    let f = base * (1.0 + 3.0 * self.env[1]);
                    let m = self.turn(1, f * fm * (1.0 + bend * self.env[1]) / c.sr);
                    let p = self.turn(0, f / c.sr);
                    *o = sine(p + amount * self.env[3] * sine(m)) * self.env[0];
                    self.env[0] *= down;
                    self.env[1] *= drop;
                    self.env[3] *= mod_down;
                }
            }
            Model::BdAcoustic => {
                self.skin(out, c, hz(58.0, 0), list(6), unit(v[2]).powi(2) * 4.0, v[3], v[4], v[1]);
                self.hiss(out, c, 180.0, 1_600.0, 0.0, 12.0, unit(v[5]) * 1.4);
                self.tick(out, c, unit(v[5]) * 0.6, 2_400.0);
            }
            Model::BtClassic => {
                self.skin(out, c, hz(82.0, 0), 0, unit(v[2]).powi(2) * 3.0, 50.0, 0.0, v[1]);
                self.hiss(out, c, 150.0, 2_500.0, 0.0, 26.0, unit(v[3]) * 0.8);
                let snap = list(4);
                if snap > 0 {
                    self.tick(out, c, 0.7, [1_200.0, 2_600.0, 5_500.0][snap as usize - 1]);
                }
            }
            Model::XtClassic => {
                self.skin(out, c, hz(110.0, 0), 0, unit(v[2]).powi(2) * 3.0, v[3], 0.0, v[1]);
                let top = cutoff_hz(30.0 + v[6] * 0.7);
                self.hiss(out, c, top * 0.25, top, 20.0, v[4], unit(v[5]) * 0.9);
            }
            Model::SdNatural => {
                let (base, bal) = (hz(185.0, 0), unit(v[4]));
                let down = fall(decay_secs(v[1]), c.sr);
                for o in out.iter_mut() {
                    let a = self.turn(0, base * (1.0 + 0.6 * self.env[1]) / c.sr);
                    let b = self.turn(1, base * 1.78 / c.sr);
                    *o = (sine(a) + 0.5 * sine(b)) * self.env[0] * (1.0 - bal) * 1.1;
                    self.env[0] *= down;
                    self.env[1] *= 0.997;
                }
                self.hiss(out, c, cutoff_hz(v[6]), cutoff_hz(v[3]), v[5], v[2], bal * 1.1);
            }
            Model::SdHard | Model::SdAcoustic => {
                let hard = self.model == Model::SdHard;
                let (depth, sweep, hold, nd, nl, tick) = if hard { (v[2], v[6], 0.0, v[4], v[5], v[3]) } else { (v[6], 30.0, v[3], v[2], v[4], v[5]) };
                self.skin(out, c, hz(if hard { 190.0 } else { 172.0 }, 0), if hard { 1 } else { 0 }, unit(depth).powi(2) * 4.0, sweep, hold, v[1]);
                if !hard {
                    // Un parche de verdad tiene más de un modo.
                    let env = self.env[0];
                    let dt = hz(172.0, 0) * 1.593 / c.sr;
                    for o in out.iter_mut() {
                        *o = *o * 0.7 + 0.35 * sine(self.turn(1, dt)) * env;
                    }
                }
                out.iter_mut().for_each(|x| *x *= 0.75);
                self.hiss(out, c, if hard { 1_200.0 } else { 700.0 }, if hard { 12_000.0 } else { 8_500.0 }, 0.0, nd, unit(nl) * 1.1);
                self.tick(out, c, unit(tick), if hard { 4_500.0 } else { 2_600.0 });
                if hard {
                    out.iter_mut().for_each(|x| *x = (*x * 1.5).tanh());
                }
            }
            Model::SdClassic => {
                let (base, bal) = (hz(180.0, 0), unit(v[6]));
                let other = base * (1.3 + unit(v[2]) * 0.8);
                let down = fall(decay_secs(v[1]), c.sr);
                let snap = unit(v[3]).powi(2) * 3.0;
                let drop = fall(0.02, c.sr);
                for o in out.iter_mut() {
                    let a = self.turn(0, base * (1.0 + snap * self.env[1]) / c.sr);
                    let b = self.turn(1, other * (1.0 + snap * self.env[1]) / c.sr);
                    *o = (sine(a) * (1.0 - bal) + sine(b) * bal) * self.env[0] * 0.9;
                    self.env[0] *= down;
                    self.env[1] *= drop;
                }
                self.hiss(out, c, 1_500.0, 11_000.0, 0.0, v[4], unit(v[5]));
            }
            Model::SdFm => {
                let (base, fm) = (hz(185.0, 0), off(v[2]) * 1.5);
                let (down, mod_down) = (fall(decay_secs(v[1]), c.sr), fall(short_secs(v[3]) * 3.0, c.sr));
                let amount = unit(v[6]).powi(2) * 1.8;
                for o in out.iter_mut() {
                    let m = self.turn(1, base * fm / c.sr);
                    let p = self.turn(0, base / c.sr);
                    *o = sine(p + amount * self.env[1] * sine(m)) * self.env[0] * 0.8;
                    self.env[0] *= down;
                    self.env[1] *= mod_down;
                }
                self.hiss(out, c, 1_200.0, 11_000.0, 0.0, v[4], unit(v[5]));
            }
            Model::RsHard | Model::RsClassic => {
                let hard = self.model == Model::RsHard;
                let (one, two, bal, sym, nl, tick) =
                    if hard { (hz(480.0, 0), hz(480.0, 0) * 2.31, 0.35, v[5], v[4], v[3]) } else { (hz(455.0, 0), hz(1_667.0, 3), unit(v[2]), v[4], v[5], v[6]) };
                let (depth, drop) = if hard { (unit(v[2]).powi(2) * 3.0, fall(short_secs(v[6]), c.sr)) } else { (0.0, 0.5) };
                let down = fall(decay_secs(v[1]), c.sr);
                // SYM corre la onda: más torcida, más opaco o más nasal.
                let skew = (unit(sym) - 0.5) * 1.6;
                for o in out.iter_mut() {
                    let up = 1.0 + depth * self.env[1];
                    let (a, b) = (self.turn(0, one * up / c.sr), self.turn(1, two * up / c.sr));
                    let x = sine(a) * (1.0 - bal) + sine(b) * bal;
                    *o = ((x + skew).tanh() - skew.tanh()) * self.env[0] * 1.3;
                    self.env[0] *= down;
                    self.env[1] *= drop;
                }
                self.hiss(out, c, 2_000.0, 10_000.0, 0.0, v[1], unit(nl) * 0.7);
                self.tick(out, c, unit(tick), 3_800.0);
            }
            Model::CpClassic => self.clap(out, c),
            Model::ChClassic | Model::OhClassic | Model::CyClassic => {
                let cymbal = self.model == Model::CyClassic;
                let base = hz(if cymbal { 180.0 } else { 205.0 }, 0);
                self.metal(out, c.sr, METAL.map(|r| r * base));
                // COL va del cuerpo al brillo; en el platillo, TON suma lo grave.
                let band = Coefs::new(cutoff_hz(88.0 + v[2] * 0.2), 0.5, c.sr);
                let hp = Coefs::new(if cymbal { 1_500.0 + 60.0 * v[2] } else { 5_200.0 + 30.0 * v[2] }, 1.0, c.sr);
                let body = if cymbal { unit(v[3]) * 0.6 } else { 0.0 };
                let (down, fast) = (fall(decay_secs(v[1]), c.sr), fall(decay_secs(v[1]) * 0.35, c.sr));
                for o in out.iter_mut() {
                    let b = self.svf[0].tick(*o, &band).1;
                    let h = self.svf[1].tick(*o, &hp).2;
                    let x = if cymbal { h * 0.9 * self.env[0] + b * body * self.env[1] } else { (h * 1.1 + b * 0.4) * self.env[0] };
                    *o = x * 1.7;
                    self.env[0] *= down;
                    self.env[1] *= fast;
                }
            }
            Model::ChMetallic | Model::OhMetallic | Model::HhBasic | Model::HhLab | Model::CyMetallic => {
                let f = match self.model {
                    // Cada oscilador con su perilla; DEC está en la segunda.
                    Model::HhLab => std::array::from_fn(|i| hz(317.0 * METAL[i], if i == 0 { 0 } else { i + 1 })),
                    Model::CyMetallic => METAL.map(|r| r * hz(262.0, 0)),
                    _ => METAL.map(|r| r * hz(317.0, 0)),
                };
                self.metal(out, c.sr, f);
                let (tone, attack) = match self.model {
                    Model::HhBasic => (v[2], Some(v[3])),
                    Model::CyMetallic => (v[2], Some(v[3])),
                    _ => (70.0, None),
                };
                let hp = Coefs::new(cutoff_hz(84.0 + tone * 0.27), 0.8, c.sr);
                let hiss = Coefs::new(7_500.0, 1.0, c.sr);
                let down = fall(decay_secs(v[1]), c.sr);
                let snap = attack.map(|a| fall(short_secs(a) * 2.0, c.sr));
                for o in out.iter_mut() {
                    let n = self.noise();
                    // Un anillo entre dos pares lo hace más áspero que el clásico.
                    let x = *o * (1.0 + 0.8 * self.last) + n * 0.25;
                    self.last = *o;
                    let y = self.svf[0].tick(x, &hp).2 * self.env[0];
                    let hit = snap.map_or(0.0, |d| {
                        let e = self.env[3];
                        self.env[3] *= d;
                        e
                    });
                    *o = (y + self.svf[1].tick(n, &hiss).2 * hit * 0.5) * 1.5;
                    self.env[0] *= down;
                }
            }
            Model::CyRide => {
                let set = RIDE[(list(3) as usize).min(3)];
                self.metal(out, c.sr, set.map(|r| r * hz(390.0, 0)));
                let bands = [1_900.0, 4_300.0].map(|f| Coefs::new(f * off(v[0]).sqrt(), 0.35, c.sr));
                let hp = Coefs::new(7_000.0, 1.0, c.sr);
                let [c1, c2, c3] = [4, 5, 6].map(|i| unit(v[i]));
                let (tail, hit) = (fall(decay_secs(v[1]), c.sr), fall(decay_secs(v[2]), c.sr));
                let bell = hz(390.0, 0) * 2.09;
                for o in out.iter_mut() {
                    let x = *o;
                    let bands = self.svf[0].tick(x, &bands[0]).1 * c1 + self.svf[1].tick(x, &bands[1]).1 * c2;
                    let high = self.svf[2].tick(x, &hp).2 * c3;
                    // La campana de la baqueta, sobre la cola.
                    let p = self.turn(0, bell / c.sr * 0.01);
                    let ping = sine(p * 100.0) * 0.12 * c1;
                    *o = (bands * 0.8 + high * 0.9) * (0.45 * self.env[0] + 0.75 * self.env[1]) * 1.5 + ping * self.env[1];
                    self.env[0] *= tail;
                    self.env[1] *= hit;
                }
            }
            Model::CbClassic | Model::CbMetallic => {
                let (base, metallic) = (hz(540.0, 0), self.model == Model::CbMetallic);
                let other = base * (1.35 + 0.262 * unit(v[2]));
                let band = Coefs::new(base * if metallic { 2.9 } else { 1.9 }, if metallic { 0.25 } else { 0.55 }, c.sr);
                // Un golpe seco y una cola más suave.
                let (down, hit) = (fall(decay_secs(v[1]), c.sr), fall(0.045, c.sr));
                let (da, db) = (base / c.sr, other / c.sr);
                for o in out.iter_mut() {
                    let (a, b) = (self.turn(0, da), self.turn(1, db));
                    let x = if metallic { wave(3, a, da) * wave(3, b, db) * 0.7 + wave(3, a, da) * 0.3 } else { (wave(3, a, da) + wave(3, b, db)) * 0.5 };
                    *o = self.svf[0].tick(x, &band).1 * (0.55 * self.env[0] + 0.65 * self.env[1]) * if metallic { 0.5 } else { 0.9 };
                    self.env[0] *= down;
                    self.env[1] *= hit;
                }
            }
            Model::SyDual => {
                let (one, two, bal) = (hz(110.0, 0), hz(110.0, 0) * off(v[3]), unit(v[2]));
                let (d1, d2) = (fall(decay_secs(v[1]), c.sr), fall(decay_secs(v[5]), c.sr));
                let drop = fall(0.12, c.sr);
                let bend = v[6] - 64.0;
                let config = list(4);
                for (i, o) in out.iter_mut().enumerate() {
                    // BND: la altura arranca corrida y llega a la suya.
                    let up = if bend == 0.0 { 1.0 } else { semitones(bend * self.env[2]) };
                    let (fa, fb) = (one * up / c.sr, two * up / c.sr);
                    let b = self.turn(1, fb);
                    let a = self.turn(0, fa);
                    if config == 3 && self.phase[0] < a {
                        self.phase[1] = self.phase[0] * (fb / fa.max(1e-6));
                        self.phase[1] = self.phase[1].fract();
                    }
                    let (ea, eb) = (self.env[0], self.env[1]);
                    *o = match config {
                        0 => sine(a) * ea * (1.0 - bal) + sine(b) * eb * bal,
                        1 => sine(a + bal * 1.5 * eb * sine(b)) * ea * 0.7,
                        2 => sine(a) * ea * (1.0 - bal) + sine(a) * sine(b) * eb * bal * 1.4,
                        _ => tri(a) * ea * (1.0 - bal) + (2.0 * b - 1.0) * eb * bal * 0.6,
                    };
                    self.env[0] *= d1;
                    self.env[1] *= d2;
                    let _ = i;
                    self.env[2] *= drop;
                }
            }
            Model::SyChip => {
                // Cuatro notas que se alternan tan rápido que hacen un acorde.
                let every = (c.sr / (4.0 * 60f32.powf(unit(v[3])))) as u32;
                let steps = [64.0, v[4], v[5], v[6]];
                let down = fall(decay_secs(v[1]), c.sr);
                let base = hz(220.0, 0);
                for (i, o) in out.iter_mut().enumerate() {
                    let at = (self.t + i as u32) / every.max(1) % 4;
                    let dt = (base * off(steps[at as usize]) / c.sr).min(0.45);
                    let p = self.turn(0, dt);
                    *o = wave(list(2), p, dt) * self.env[0] * 0.6;
                    self.env[0] *= down;
                }
            }
            Model::SyRaw => {
                let (one, bal) = (hz(110.0, 0), unit(v[6]));
                let (da, db) = ((one / c.sr).min(0.45), (one * off(v[3]) * 1.003 / c.sr).min(0.45));
                let down = fall(decay_secs(v[1]), c.sr);
                let hiss = unit(v[2]).powi(2) * 0.8;
                for o in out.iter_mut() {
                    let (a, b) = (self.turn(0, da), self.turn(1, db));
                    let x = wave(list(4), a, da) * (1.0 - bal) + wave(list(5), b, db) * bal;
                    *o = (x * 0.7 + self.noise() * hiss) * self.env[0];
                    self.env[0] *= down;
                }
            }
            Model::UtNoise => {
                let attack = if v[6] <= 0.0 { 1.0 } else { 1.0 / (short_secs(v[6]) * 2.0 * c.sr) };
                let drop = fall(short_secs(v[3]) * 3.0, c.sr).powi(n as i32);
                let down = fall(decay_secs(v[1]), c.sr);
                let top = cutoff_hz((v[0] + (v[2] - 64.0) * 1.5 * self.env[1]).clamp(0.0, 127.0));
                self.env[1] *= drop;
                let (lp, hp) = (Coefs::new(top, damping(v[4]), c.sr), Coefs::new(cutoff_hz(v[5]), 1.4, c.sr));
                for o in out.iter_mut() {
                    let x = self.noise();
                    let x = self.svf[0].tick(x, &lp).0;
                    self.last = (self.last + attack).min(1.0);
                    *o = self.svf[1].tick(x, &hp).2 * self.last * self.env[0] * 0.8;
                    if self.last >= 1.0 {
                        self.env[0] *= down;
                    }
                }
            }
            Model::UtImpulse => {
                let attack = if v[0] <= 0.0 { 1.0 } else { 1.0 / (short_secs(v[0]) * c.sr) };
                let down = fall(short_secs(v[1]) * 2.0, c.sr);
                let sign = if list(2) == 0 { 1.0 } else { -1.0 };
                for o in out.iter_mut() {
                    self.last = (self.last + attack).min(1.0);
                    *o = sign * self.last * self.env[0];
                    if self.last >= 1.0 {
                        self.env[0] *= down;
                    }
                }
            }
            Model::OldKick | Model::OldSnare | Model::OldClap | Model::OldHat | Model::OldTom | Model::OldMetal => {
                self.old.follow(unit(v[0]), unit(v[1]), c.ratio);
                self.old.render(out);
                self.active = self.old.is_active();
            }
        }
        self.t = self.t.saturating_add(n);
        if self.model.legacy().is_none() {
            self.active = self.sounding();
        }
        // LEV, como VOL: 100 es lo suyo.
        let level = (v[7] / 100.0).powi(2);
        if level != 1.0 {
            out.iter_mut().for_each(|x| *x *= level);
        }
    }

    /// Palmadas que se pisan y después la cola.
    fn clap(&mut self, out: &mut [f32], c: &Ctx) {
        let v = c.knobs;
        // NUM: de una a ocho palmadas; RAT, cada cuánto: de 30 a 4 ms.
        let count = 1 + (v[2] / 128.0 * 8.0) as u32;
        let every = 0.030 * 0.133f32.powf(unit(v[3])) * c.sr;
        let loose = unit(v[5]);
        let band = Coefs::new(cutoff_hz(66.0 + v[0] * 0.38) * c.ratio, 0.55, c.sr);
        let hp = Coefs::new(600.0, 1.4, c.sr);
        let (one, tail) = (fall(short_secs(v[6]) * 2.0, c.sr), fall(decay_secs(v[1]), c.sr));
        let level = unit(v[4]);
        for o in out {
            if self.claps < count && self.until <= 0.0 {
                self.env[0] = 1.0;
                self.claps += 1;
                let shift = self.noise() * loose * 0.6;
                self.until = every * (1.0 + shift);
            }
            self.until -= 1.0;
            let n = self.noise();
            let x = self.svf[0].tick(n, &band).1;
            let x = self.svf[1].tick(x, &hp).2;
            // La cola empieza con la última palmada.
            let over = self.claps >= count;
            let e = self.env[0].max(if over { self.env[3] * level * 0.7 } else { 0.0 });
            *o = x * e * 2.0;
            self.env[0] *= one;
            if over {
                self.env[3] *= tail;
            }
        }
    }

    /// Si a alguna de sus caídas le queda algo que se oiga.
    fn sounding(&self) -> bool {
        let [a, b, c, d] = self.env.map(|e| e > FLOOR);
        match self.model {
            Model::BdHard | Model::BdClassic | Model::BdSharp | Model::BdSilky => a || c && self.t < 9_600,
            Model::BdAcoustic | Model::BtClassic | Model::XtClassic | Model::SdNatural | Model::SdHard | Model::SdClassic | Model::SdFm | Model::SdAcoustic | Model::CpClassic => a || d,
            Model::RsHard | Model::RsClassic => a || d,
            Model::CyRide | Model::CbClassic | Model::CbMetallic => a || b,
            Model::SyDual => a || b,
            _ => a,
        }
    }
}

/// El principio de un golpe, para dibujarlo: la onda que da el sintetizador
/// con estas perillas, de `secs` segundos.
pub fn picture(model: Model, knobs: [f32; KNOBS], secs: f32) -> Vec<f32> {
    let c = Ctx { knobs, ratio: 1.0, sr: 24_000.0 };
    let mut s = Synth::default();
    s.start(model, &c);
    let mut all = vec![0.0; (secs * c.sr) as usize / CONTROL * CONTROL];
    for block in all.chunks_mut(CONTROL) {
        s.render(block, &c);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knobs(m: Model) -> [f32; KNOBS] {
        m.info().knobs.map(|k| k.default as f32)
    }

    fn play(m: Model, knobs: [f32; KNOBS], ratio: f32, secs: f32) -> (Vec<f32>, bool) {
        let c = Ctx { knobs, ratio, sr: 48_000.0 };
        let mut s = Synth::default();
        s.start(m, &c);
        let mut out = vec![0.0; (secs * 48_000.0) as usize / CONTROL * CONTROL];
        out.chunks_mut(CONTROL).for_each(|b| s.render(b, &c));
        (out, s.active)
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0, |a, v| a.max(v.abs()))
    }

    #[test]
    fn every_model_sounds_at_a_similar_level_and_ends() {
        for &m in Model::ALL {
            let (x, on) = play(m, knobs(m), 1.0, 10.0);
            let p = peak(&x);
            println!("{:<12} pico {p:.2}", m.name());
            // Los del primer teledrumz quedan como eran, también de fuertes.
            let top = if m.legacy().is_some() { 3.2 } else { 1.9 };
            assert!(p > 0.3 && p < top, "{}: pico {p}", m.name());
            assert!(!on, "{} no termina", m.name());
        }
    }

    #[test]
    fn no_knob_of_any_model_breaks_the_sound() {
        for &m in Model::ALL {
            for i in 0..KNOBS {
                for at in [0.0, 1.0] {
                    let mut k = knobs(m);
                    k[i] = at * crate::model::ALL_PARAMS[i].max(m) as f32;
                    for ratio in [0.1, 1.0, 12.0] {
                        let (x, _) = play(m, k, ratio, 0.1);
                        let p = peak(&x);
                        assert!(x.iter().all(|v| v.is_finite()) && p < 6.0, "{} perilla {i} en {at}: pico {p}", m.name());
                    }
                }
            }
        }
    }

    #[test]
    fn tune_counts_semitones() {
        // Un seno sin barrido: se cuentan las vueltas de medio segundo.
        let mut k = knobs(Model::BdClassic);
        (k[1], k[4], k[6]) = (127.0, 0.0, 0.0);
        let turns = |k| play(Model::BdClassic, k, 1.0, 0.5).0.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        let low = turns(k);
        k[0] += 24.0;
        assert!((turns(k) as i32 - low as i32 * 4).abs() <= 4, "{low} y {}", turns(k));
    }
}
