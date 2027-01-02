//! Los efectos de envío: chorus, delay y reverb, con las leyes de los de un
//! Digitone, medidas perilla por perilla. El chorus puede ir al delay y a la
//! reverb, y el delay a la reverb. El chorus y el delay respetan el paneo de
//! cada pista; la reverb junta los dos lados.

use crate::parts::edge_hz;
use std::f32::consts::PI;

macro_rules! sends {
    ($($name:ident = $key:literal, $label:literal, $default:expr;)*) => {
        /// Los efectos de envío y el nivel del pattern.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Send { $($name),* }
        pub const SENDS: usize = [$($key),*].len();
        pub const ALL_SENDS: [Send; SENDS] = [$(Send::$name),*];
        impl Send {
            pub const fn key(self) -> &'static str { match self { $(Send::$name => $key),* } }
            pub const fn label(self) -> &'static str { match self { $(Send::$name => $label),* } }
            pub const fn default_value(self) -> u8 { match self { $(Send::$name => $default),* } }
        }
    };
}

sends! {
    DelTime = "d_time", "time", 100;
    DelPing = "d_ping", "ping", 0;
    DelWidth = "d_wdth", "wdth", 64;
    DelFdbk = "d_fdbk", "fdbk", 50;
    DelHp = "d_hp", "hpf", 20;
    DelLp = "d_lp", "lpf", 100;
    DelRev = "d_rev", "rev", 0;
    DelVol = "d_vol", "vol", 100;
    RevPre = "r_pre", "pre", 16;
    RevDec = "r_dec", "dec", 70;
    RevFreq = "r_freq", "freq", 64;
    RevDamp = "r_damp", "damp", 40;
    RevHp = "r_hp", "hpf", 20;
    RevLp = "r_lp", "lpf", 110;
    RevVol = "r_vol", "vol", 100;
    ChoDepth = "c_dpth", "dpth", 60;
    ChoSpd = "c_spd", "spd", 50;
    ChoHp = "c_hp", "hpf", 0;
    ChoWidth = "c_wdth", "wdth", 127;
    ChoDel = "c_del", "del", 0;
    ChoRev = "c_rev", "rev", 0;
    ChoVol = "c_vol", "vol", 100;
    Level = "level", "level", 100;
}

/// Tiempos del delay, en pasos: de 1/128 a una redonda.
pub const DELAY_TIMES: [f32; 15] = [0.125, 0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0, 0.75, 1.0, 4.0 / 3.0, 1.5, 2.0, 8.0 / 3.0, 3.0, 4.0, 6.0, 8.0];

/// El tiempo del delay del valor `v` (0..127), en pasos.
pub fn delay_steps(v: u8) -> f32 {
    DELAY_TIMES[(v as usize * (DELAY_TIMES.len() - 1) + 63) / 127]
}

/// Por debajo de esto no suena nada.
const QUIET: f32 = 1e-7;

fn pole(hz: f32, sr: f32) -> f32 {
    1.0 - (-2.0 * PI * hz / sr).exp()
}

fn gain(v: u8) -> f32 {
    let x = v as f32 / 100.0;
    x * x
}

/// El valor de una curva dada cada 32 pasos de la perilla; entre dos crece en
/// proporción.
fn curve(at: &[f32; 5], v: u8) -> f32 {
    let x = v as f32 / 32.0;
    let i = (x as usize).min(3);
    at[i] * (at[i + 1] / at[i]).powf(x - i as f32)
}

/// Segundos que tarda la reverb en caer 60 dB. Al tope queda colgada.
pub fn reverb_secs(v: u8) -> f32 {
    if v >= 127 { 120.0 } else { 0.485 * (v as f32 * 0.0245).exp() }
}

/// Los dos polos de HP y LP en el delay y en la reverb, que son como BASE y
/// WDTH: LP se cuenta desde HP, y los dos juntos en el tope no filtran nada.
fn edges(hp: u8, lp: u8, sr: f32) -> (f32, f32) {
    let (low, high) = (hp as f32, hp as f32 + lp as f32);
    (pole(edge_hz(low), sr), if high >= 127.0 { 1.0 } else { pole(edge_hz(high), sr) })
}

fn chorus_hp(v: u8) -> f32 {
    curve(&[18.0, 75.0, 275.0, 590.0, 1_270.0], v)
}

pub fn chorus_hz(v: u8) -> f32 {
    0.293 + 0.02193 * v as f32
}

/// Cuánto vuelve de cada eco: desde 64, más de lo que salió.
pub fn feedback(v: u8) -> f32 {
    v as f32 / 64.0
}

/// Una línea de retardo que se lee en cualquier punto.
struct Line {
    buf: Vec<f32>,
    at: usize,
}

impl Line {
    fn new(secs: f32, sr: f32) -> Self {
        Self { buf: vec![0.0; (secs * sr) as usize + 4], at: 0 }
    }

    /// Lo que entró hace `delay` muestras (1 es lo último).
    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let n = self.buf.len();
        let delay = delay.clamp(1.0, (n - 2) as f32);
        let whole = delay as usize;
        let back = |k: usize| self.buf[(self.at + n - k) % n];
        let a = back(whole);
        a + (back(whole + 1) - a) * (delay - whole as f32)
    }

    #[inline]
    fn write(&mut self, x: f32) {
        self.buf[self.at] = x;
        self.at = (self.at + 1) % self.buf.len();
    }
}

/// Un pasaaltos y un pasabajos de un polo.
#[derive(Clone, Copy, Default)]
struct Tone {
    low: f32,
    high: f32,
}

impl Tone {
    #[inline]
    fn tick(&mut self, x: f32, hp: f32, lp: f32) -> f32 {
        self.low += (x - self.low) * hp;
        self.high += (x - self.low - self.high) * lp;
        self.high
    }
}

type Side<'a> = &'a mut [f32];

// ---------- chorus ----------

/// Una sola línea por lado, movida por un triángulo.
struct Chorus {
    lines: [Line; 2],
    input: [f32; 2],
    output: [f32; 2],
    phase: f32,
}

impl Chorus {
    fn new(sr: f32) -> Self {
        Self { lines: [Line::new(0.01, sr), Line::new(0.01, sr)], input: [0.0; 2], output: [0.0; 2], phase: 0.0 }
    }

    fn process(&mut self, sides: [Side; 2], v: impl Fn(Send) -> u8, sr: f32) {
        // 6,5 ms y hasta 1,2 para cada lado.
        let depth = v(Send::ChoDepth) as f32 * 0.00955e-3 * sr;
        let center = 6.5e-3 * sr;
        let step = chorus_hz(v(Send::ChoSpd)) / sr;
        // WDTH corre la onda de la derecha: al tope van al revés.
        let apart = v(Send::ChoWidth) as f32 / 254.0;
        let (hp, lp) = (pole(chorus_hp(v(Send::ChoHp)), sr), pole(9_000.0, sr));
        let triangle = |p: f32| 1.0 - 4.0 * (p.fract() - 0.5).abs();
        let [l, r] = sides;
        for (l, r) in l.iter_mut().zip(r) {
            for (c, x) in [l, r].into_iter().enumerate() {
                self.input[c] += (*x - self.input[c]) * hp;
                self.lines[c].write(*x - self.input[c]);
                let y = self.lines[c].read(center + depth * triangle(self.phase + c as f32 * apart));
                self.output[c] += (y - self.output[c]) * lp;
                *x = self.output[c] * 1.22;
            }
            self.phase = (self.phase + step).fract();
        }
    }
}

// ---------- delay ----------

/// Los ecos salen algo más fuertes de lo que entraron.
const ECHO: f32 = 1.25;
/// El largo de la línea: una redonda a 30 BPM.
const LONGEST: f32 = 8.0;

struct Delay {
    lines: [Line; 2],
    tone: [Tone; 2],
    /// El retardo en muestras; va hacia el que se pide sin saltar.
    time: f32,
}

impl Delay {
    fn new(sr: f32) -> Self {
        Self { lines: [Line::new(LONGEST, sr), Line::new(LONGEST, sr)], tone: [Tone::default(); 2], time: 0.0 }
    }

    fn process(&mut self, sides: [Side; 2], v: impl Fn(Send) -> u8, sr: f32, tempo: f64) {
        // Los pasos son semicorcheas.
        let target = (delay_steps(v(Send::DelTime)) * 15.0 / tempo.max(1.0) as f32).min(LONGEST) * sr;
        if self.time == 0.0 {
            self.time = target;
        }
        let glide = pole(4.0, sr);
        let back = feedback(v(Send::DelFdbk));
        let (hp, lp) = edges(v(Send::DelHp), v(Send::DelLp), sr);
        let ping = v(Send::DelPing) >= 64;
        let width = (v(Send::DelWidth) as f32 - 64.0) / if v(Send::DelWidth) < 64 { 64.0 } else { 63.0 };
        // Con más del ciento por ciento el eco crece: que no pase de 2.
        let hold = |x: f32| if x.abs() > 1.0 { (2.0 - 1.0 / x.abs()).copysign(x) } else { x };
        let [l, r] = sides;
        for (l, r) in l.iter_mut().zip(r) {
            self.time += (target - self.time) * glide;
            let [a, b]: [f32; 2] = std::array::from_fn(|c| self.tone[c].tick(self.lines[c].read(self.time), hp, lp));
            if ping {
                // Un eco por línea: WDTH dice cuánto se van a los lados.
                self.lines[0].write(hold((*l + *r) * 0.5 + b * back));
                self.lines[1].write(hold(a * back));
                *l = (a * (1.0 - width) + b * (1.0 + width)) * ECHO;
                *r = (a * (1.0 + width) + b * (1.0 - width)) * ECHO;
            } else {
                self.lines[0].write(hold(*l + a * back));
                self.lines[1].write(hold(*r + b * back));
                *l = a * (1.0 - width).min(1.0) * ECHO;
                *r = b * (1.0 + width).min(1.0) * ECHO;
            }
        }
    }
}

// ---------- reverb ----------

const LINES: usize = 8;
const LINES_MS: [f32; LINES] = [29.3, 34.1, 39.7, 43.9, 49.1, 55.3, 61.7, 68.3];
const SPREAD_MS: [f32; 4] = [2.31, 3.73, 6.11, 8.43];
/// Por dónde sale cada lado: no se parecen entre sí.
const OUT: [[f32; LINES]; 2] = [[1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0], [1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0]];

/// Ocho líneas que se realimentan entre sí; lo que se pierde en cada vuelta
/// lo ponen DEC y, en los agudos, FREQ y DAMP.
struct Reverb {
    before: Line,
    tone: Tone,
    spread: [Line; 4],
    lines: [Line; LINES],
    lens: [f32; LINES],
    shelf: [[f32; LINES]; 2],
    low: [f32; LINES],
    high: [f32; LINES],
    cut: [f32; 2],
    level: f32,
    time: f32,
    tuned: Option<[u8; 3]>,
}

impl Reverb {
    fn new(sr: f32) -> Self {
        Self {
            before: Line::new(0.34, sr),
            tone: Tone::default(),
            spread: SPREAD_MS.map(|ms| Line::new(ms / 1000.0, sr)),
            lines: LINES_MS.map(|ms| Line::new(ms / 1000.0, sr)),
            lens: LINES_MS.map(|ms| (ms / 1000.0 * sr).round()),
            shelf: [[0.0; LINES]; 2],
            low: [0.0; LINES],
            high: [0.0; LINES],
            cut: [0.0; 2],
            level: 0.0,
            time: 0.0,
            tuned: None,
        }
    }

    fn tune(&mut self, v: &impl Fn(Send) -> u8, sr: f32) {
        let now = [v(Send::RevDec), v(Send::RevFreq), v(Send::RevDamp)];
        if self.tuned == Some(now) {
            return;
        }
        self.tuned = Some(now);
        let secs = reverb_secs(now[0]);
        // Lo que pierden de más los agudos, en dB por segundo, en dos
        // estantes separados: uno solo cae demasiado en seco.
        let extra = 113.7 * (1.0 - ((127 - now[2].min(127)) as f32 / 127.0).powf(1.894));
        let hz = 11_970.0 * ((now[1] as f32 - 64.0) * 0.0234).exp();
        self.cut = [hz / 1.864, hz * 1.864].map(|hz| {
            let g = (PI * hz.min(sr * 0.45) / sr).tan();
            g / (1.0 + g)
        });
        for (i, len) in self.lens.iter().enumerate() {
            let t = len / sr;
            self.low[i] = 10f32.powf(-3.0 * t / secs);
            self.high[i] = 10f32.powf(-extra * 0.5 * t / 20.0);
        }
        self.level = LEVEL * secs.min(12.0).powf(-LOUDER);
    }

    fn process(&mut self, sides: [Side; 2], v: impl Fn(Send) -> u8, sr: f32) {
        self.tune(&v, sr);
        let (hp, lp) = edges(v(Send::RevHp), v(Send::RevLp), sr);
        let pre = v(Send::RevPre) as f32 / 127.0;
        let target = 1.0 + 0.335 * pre * pre * sr;
        if self.time == 0.0 {
            self.time = target;
        }
        let glide = pole(4.0, sr);
        let [l, r] = sides;
        for (l, r) in l.iter_mut().zip(r) {
            self.time += (target - self.time) * glide;
            self.before.write(self.tone.tick(*l + *r, hp, lp));
            let mut x = self.before.read(self.time);
            for (line, ms) in self.spread.iter_mut().zip(SPREAD_MS) {
                let old = line.read((ms / 1000.0 * sr).round());
                let new = x - 0.7 * old;
                line.write(new);
                x = old + 0.7 * new;
            }
            let mut y = [0.0f32; LINES];
            for (i, y) in y.iter_mut().enumerate() {
                let mut s = self.lines[i].read(self.lens[i]);
                for (state, cut) in self.shelf.iter_mut().zip(self.cut) {
                    let step = (s - state[i]) * cut;
                    let low = state[i] + step;
                    state[i] = low + step;
                    s = low + (s - low) * self.high[i];
                }
                *y = s * self.low[i];
            }
            let all = y.iter().sum::<f32>() * 2.0 / LINES as f32;
            for (i, line) in self.lines.iter_mut().enumerate() {
                line.write(y[i] - all + if i % 2 == 0 { x } else { -x });
            }
            let out = OUT.map(|o| o.iter().zip(&y).map(|(a, b)| a * b).sum::<f32>() * self.level);
            (*l, *r) = (out[0], out[1]);
        }
    }
}

const LEVEL: f32 = 0.076;
/// Una cola larga junta más, pero no del todo.
const LOUDER: f32 = 0.25;

// ---------- los tres ----------

/// El estéreo de un envío, del largo del bloque más grande.
struct Bus([Vec<f32>; 2]);

impl Bus {
    fn new(n: usize) -> Self {
        Self([vec![0.0; n], vec![0.0; n]])
    }

    fn silent(&self, n: usize) -> bool {
        self.0.iter().all(|c| c[..n].iter().all(|x| x.abs() < QUIET))
    }

    fn sides(&mut self, n: usize) -> [Side<'_>; 2] {
        let [l, r] = &mut self.0;
        [&mut l[..n], &mut r[..n]]
    }

    fn add(&mut self, from: &Bus, gain: f32, n: usize) {
        for (to, from) in self.0.iter_mut().zip(&from.0) {
            for (t, f) in to[..n].iter_mut().zip(&from[..n]) {
                *t += f * gain;
            }
        }
    }
}

pub struct Sends {
    sr: f32,
    /// En el orden de la voz: delay, reverb, chorus.
    buses: [Bus; 3],
    delay: Delay,
    reverb: Reverb,
    chorus: Chorus,
    /// Muestras que le quedan por calcular a cada uno sin que suene nada.
    awake: [usize; 3],
}

const DELAY: usize = 0;
const REVERB: usize = 1;
const CHORUS: usize = 2;

impl Sends {
    pub fn new(sr: f32, max_block: usize) -> Self {
        let n = max_block.max(1);
        Self { sr, buses: [Bus::new(n), Bus::new(n), Bus::new(n)], delay: Delay::new(sr), reverb: Reverb::new(sr), chorus: Chorus::new(sr), awake: [0; 3] }
    }

    /// Cuántas muestras entran de una vez.
    pub fn room(&self) -> usize {
        self.buses[0].0[0].len()
    }

    pub fn clear(&mut self, n: usize) {
        for b in &mut self.buses {
            b.0.iter_mut().for_each(|c| c[..n].fill(0.0));
        }
    }

    pub fn bus(&mut self, bus: usize, side: usize) -> &mut [f32] {
        &mut self.buses[bus].0[side]
    }

    /// Corre un efecto; dice si sonó.
    fn run(&mut self, k: usize, n: usize, values: &[u8; SENDS], tempo: f64) -> bool {
        // Lo que puede quedar guardado adentro sin que salga todavía.
        let inside = (self.sr * [LONGEST, 0.5, 0.01][k]) as usize;
        if !self.buses[k].silent(n) {
            self.awake[k] = inside;
        } else if self.awake[k] == 0 {
            return false;
        }
        let v = |s: Send| values[s as usize];
        let sides = self.buses[k].sides(n);
        match k {
            DELAY => self.delay.process(sides, v, self.sr, tempo),
            REVERB => self.reverb.process(sides, v, self.sr),
            _ => self.chorus.process(sides, v, self.sr),
        }
        self.awake[k] = if self.buses[k].silent(n) { self.awake[k].saturating_sub(n) } else { inside };
        true
    }

    /// Procesa lo que juntaron los envíos y lo suma a la salida.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], values: &[u8; SENDS], tempo: f64) {
        let n = l.len();
        let v = |s: Send| values[s as usize];
        if self.run(CHORUS, n, values, tempo) {
            let [delay, reverb, chorus] = &mut self.buses;
            delay.add(chorus, gain(v(Send::ChoDel)), n);
            reverb.add(chorus, gain(v(Send::ChoRev)), n);
        }
        if self.run(DELAY, n, values, tempo) {
            let [delay, reverb, _] = &mut self.buses;
            reverb.add(delay, gain(v(Send::DelRev)), n);
        }
        self.run(REVERB, n, values, tempo);
        for (k, s) in [(DELAY, Send::DelVol), (REVERB, Send::RevVol), (CHORUS, Send::ChoVol)] {
            let g = gain(v(s));
            for (out, bus) in [&mut *l, &mut *r].into_iter().zip(&self.buses[k].0) {
                for (o, x) in out.iter_mut().zip(bus) {
                    *o += x * g;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Lo que sale de un envío con un golpe de `hit` muestras a la izquierda y a la derecha.
    fn play(bus: usize, set: &[(Send, u8)], hit: [f32; 2], secs: f32) -> [Vec<f32>; 2] {
        let mut values = ALL_SENDS.map(Send::default_value);
        for s in [Send::DelVol, Send::RevVol, Send::ChoVol] {
            values[s as usize] = 100;
        }
        set.iter().for_each(|&(s, v)| values[s as usize] = v);
        let mut sends = Sends::new(SR, 256);
        let mut out = [Vec::new(), Vec::new()];
        for block in 0..(secs * SR) as usize / 256 {
            sends.clear(256);
            if block == 0 {
                hit.iter().enumerate().for_each(|(side, x)| sends.bus(bus, side)[..48].fill(*x));
            }
            let (mut l, mut r) = ([0.0; 256], [0.0; 256]);
            sends.process(&mut l, &mut r, &values, 120.0);
            out[0].extend(l);
            out[1].extend(r);
        }
        out
    }

    fn energy(x: &[f32]) -> f32 {
        x.iter().map(|x| x * x).sum::<f32>()
    }

    /// La energía de cada eco de una corchea, por lado.
    fn echoes(set: &[(Send, u8)], hit: [f32; 2]) -> [[f32; 2]; 3] {
        let eighth = [(Send::DelTime, 82), (Send::DelHp, 0), (Send::DelLp, 127), (Send::DelFdbk, 48)];
        let x = play(DELAY, &[&eighth[..], set].concat(), hit, 0.9);
        std::array::from_fn(|k| std::array::from_fn(|side| energy(&x[side][(k + 1) * 12_000 - 200..][..1_000])))
    }

    #[test]
    fn the_low_pass_of_an_effect_counts_from_its_high_pass() {
        assert_eq!(edges(45, 20, SR), (pole(edge_hz(45.0), SR), pole(edge_hz(65.0), SR)));
        // Juntos llegan al tope: queda abierto. El mismo LP solo, no.
        assert_eq!(edges(45, 82, SR).1, 1.0);
        assert!(edges(0, 82, SR).1 < 0.3);
    }

    #[test]
    fn echoes_keep_their_side_and_fall_with_the_feedback() {
        let e = echoes(&[], [0.5, 0.0]);
        assert!(e[0][0] > 1.0 && e[0][1] == 0.0, "{e:?}");
        let fall = (e[1][0] / e[0][0]).sqrt();
        assert!((fall - 0.75).abs() < 0.01, "{fall}");
    }

    #[test]
    fn ping_goes_from_side_to_side_starting_on_the_right() {
        let e = echoes(&[(Send::DelPing, 127), (Send::DelWidth, 127)], [0.5, 0.5]);
        assert!(e[0][1] > 100.0 * e[0][0] && e[1][0] > 100.0 * e[1][1] && e[2][1] > 100.0 * e[2][0], "{e:?}");
    }

    #[test]
    fn the_reverb_falls_in_the_time_of_its_knob_and_ends() {
        for dec in [30, 64] {
            let x = play(REVERB, &[(Send::RevDec, dec), (Send::RevDamp, 0)], [0.5, 0.5], 4.0);
            let db = |t: f32| 10.0 * energy(&x[0][(t * SR) as usize..][..4_800]).log10();
            let secs = 60.0 / (db(0.2) - db(0.7)) * 0.5;
            assert!((secs / reverb_secs(dec) - 1.0).abs() < 0.2, "{dec}: {secs}");
        }
    }

    #[test]
    fn too_much_feedback_stays_bounded() {
        for (bus, set) in [(DELAY, (Send::DelFdbk, 127)), (REVERB, (Send::RevDec, 127))] {
            let x = play(bus, &[(Send::DelTime, 0), (Send::DelPing, 127), set], [1.0, 1.0], 8.0);
            assert!(x.iter().flatten().all(|x| x.abs() < 8.0));
        }
    }

    #[test]
    fn nothing_sounds_once_everything_ended() {
        for bus in [DELAY, REVERB, CHORUS] {
            let x = play(bus, &[(Send::DelFdbk, 0), (Send::RevDec, 10)], [0.5, 0.5], 12.0);
            assert!(energy(&x[0]) > 0.0 && x[0][11 * 48_000..].iter().all(|x| *x == 0.0), "{bus}");
        }
    }
}
