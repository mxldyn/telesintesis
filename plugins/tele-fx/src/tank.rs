//! Lo que comparten las reverbs del Octatrack: filtros de estado variable,
//! pasa-todos de difusión y un tanque de 8 líneas realimentadas (FDN, con
//! matriz de Householder) que decae distinto en graves y agudos.
use crate::modline::Line;
use std::f32::consts::{PI, SQRT_2, TAU};

/// Coeficientes de un filtro de estado variable de 12 dB/oct (Q 0,707).
#[derive(Clone, Copy)]
pub(crate) struct SvfCoef {
    a1: f32,
    a2: f32,
    a3: f32,
}

impl SvfCoef {
    pub(crate) fn new(freq: f32, sample_rate: f32) -> Self {
        let g = (PI * (freq / sample_rate).clamp(1e-5, 0.49)).tan();
        let a1 = 1.0 / (1.0 + g * (g + SQRT_2));
        Self { a1, a2: g * a1, a3: g * g * a1 }
    }
}

/// Un filtro de estado variable (topología de Zavalishin): da a la vez el
/// pasa-bajos y el pasa-altos.
#[derive(Default, Clone, Copy)]
pub(crate) struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    /// (pasa-bajos, pasa-altos) de `x`.
    #[inline]
    pub(crate) fn tick(&mut self, x: f32, c: &SvfCoef) -> (f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, x - SQRT_2 * v1 - v2)
    }
}

/// Pasa-todos de Schroeder: desparrama un golpe en una nube sin colorearlo.
pub(crate) struct Diffuser {
    buf: Vec<f32>,
    pos: usize,
    coef: f32,
}

impl Diffuser {
    pub(crate) fn new(ms: f32, coef: f32, sample_rate: f32) -> Self {
        Self { buf: vec![0.0; ((ms * 0.001 * sample_rate) as usize).max(1)], pos: 0, coef }
    }

    #[inline]
    pub(crate) fn tick(&mut self, x: f32) -> f32 {
        let d = self.buf[self.pos];
        let v = x - self.coef * d;
        self.buf[self.pos] = v;
        self.pos = (self.pos + 1) % self.buf.len();
        d + self.coef * v
    }

    pub(crate) fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

/// Las líneas del tanque.
pub(crate) const LINES: usize = 8;

/// Por dónde sale cada canal: dos filas de Hadamard, ortogonales entre sí
/// (lo que sale por la izquierda no se parece a lo de la derecha).
const OUT_L: [f32; LINES] = [1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0];
const OUT_R: [f32; LINES] = [1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0];

/// Tanque de reverberación: 8 líneas de largos sin múltiplos comunes que se
/// realimentan entre sí sin perder energía (Householder); la pérdida la pone
/// un estante por línea que decide cuánto tardan en apagarse los graves
/// (TIME) y los agudos (TIME por `treble`). Un LFO lento por línea mueve un
/// poco cada largo, para que la cola no suene metálica.
pub(crate) struct Tank {
    sample_rate: f32,
    lines: Vec<Line>,
    lens: [f32; LINES],
    phase: [f32; LINES],
    rate: [f32; LINES],
    depth: f32,
    low: [f32; LINES],
    gain_low: [f32; LINES],
    gain_high: [f32; LINES],
    shelf: f32,
    /// Compensa que una cola larga junta más energía: así el nivel de la
    /// reverb no depende tanto de TIME.
    comp: f32,
}

impl Tank {
    /// `ms`: el largo de cada línea; `mod_ms`: cuánto los mueve el LFO.
    pub(crate) fn new(sample_rate: f32, ms: [f32; LINES], mod_ms: f32) -> Self {
        let lens = ms.map(|m| m * 0.001 * sample_rate);
        let depth = mod_ms * 0.001 * sample_rate;
        let mut tank = Self {
            sample_rate,
            lines: lens.iter().map(|&l| Line::new((l + depth) as usize + 8)).collect(),
            lens,
            phase: std::array::from_fn(|i| i as f32 / LINES as f32),
            // Velocidades distintas, entre 0,1 y 0,8 Hz.
            rate: std::array::from_fn(|i| (0.1 + 0.1 * i as f32) / sample_rate),
            depth,
            low: [0.0; LINES],
            gain_low: [0.0; LINES],
            gain_high: [0.0; LINES],
            shelf: 0.0,
            comp: 0.0,
        };
        tank.set(2.0, 1.0, 4000.0);
        tank
    }

    /// `rt60`: segundos que tardan los graves en bajar 60 dB; los agudos (por
    /// encima de `shelf_hz`) tardan `rt60 * treble`.
    pub(crate) fn set(&mut self, rt60: f32, treble: f32, shelf_hz: f32) {
        let rt = rt60.max(0.05);
        let rt_high = rt * treble.clamp(0.01, 1.0);
        let mut mean = 0.0;
        for i in 0..LINES {
            let t = self.lens[i] / self.sample_rate;
            self.gain_low[i] = 10f32.powf(-3.0 * t / rt);
            self.gain_high[i] = 10f32.powf(-3.0 * t / rt_high);
            mean += self.gain_low[i] / LINES as f32;
        }
        self.shelf = 1.0 - (-TAU * shelf_hz / self.sample_rate).exp();
        self.comp = (1.0 - mean * mean).sqrt();
    }

    /// Un sample: la izquierda entra por las líneas pares y la derecha por
    /// las impares; sale (izquierda, derecha).
    #[inline]
    pub(crate) fn tick(&mut self, left: f32, right: f32) -> (f32, f32) {
        let mut y = [0.0f32; LINES];
        for (i, out) in y.iter_mut().enumerate() {
            let wobble = self.depth * (TAU * self.phase[i]).sin();
            self.phase[i] = (self.phase[i] + self.rate[i]).fract();
            let o = self.lines[i].read(self.lens[i] + wobble);
            self.low[i] += self.shelf * (o - self.low[i]);
            *out = self.gain_low[i] * self.low[i] + self.gain_high[i] * (o - self.low[i]);
        }
        let sum = y.iter().sum::<f32>() * 2.0 / LINES as f32;
        let (mut l, mut r) = (0.0, 0.0);
        for i in 0..LINES {
            let input = if i % 2 == 0 { left } else { right };
            self.lines[i].write(y[i] - sum + input);
            l += y[i] * OUT_L[i];
            r += y[i] * OUT_R[i];
        }
        // Cuatro líneas por entrada y ocho a la salida: de vuelta al nivel
        // de lo que entró.
        let k = self.comp * 0.25;
        (l * k, r * k)
    }

    pub(crate) fn clear(&mut self) {
        for l in self.lines.iter_mut() {
            l.clear();
        }
        self.low = [0.0; LINES];
    }
}

/// Ancho estéreo: 0 deja el estéreo como está, 1 lo vuelve mono.
#[inline]
pub(crate) fn narrow(l: f32, r: f32, mono: f32) -> (f32, f32) {
    let mid = (l + r) * 0.5;
    let side = (l - r) * 0.5 * (1.0 - mono);
    (mid + side, mid - side)
}
