//! Voz FM de cuatro operadores: C, A, B1 y B2.
//!
//! Los ocho algoritmos dicen quién modula a quién y qué sale por X y por Y.
//! Como ninguno tiene vueltas (la realimentación es de un operador consigo
//! mismo), cada operador se calcula de a un bloque entero, en el orden del
//! algoritmo. Después: reducción de bits, filtro, saturación y amplitud.
//!
//! Todo lo lento (envolventes, LFO, coeficientes) va por bloque de
//! [`CONTROL`] muestras, y lo que cambia el nivel se interpola adentro.

use crate::model::*;
use std::f32::consts::PI;
use std::sync::OnceLock;

/// Muestras de un bloque de control.
pub const CONTROL: usize = 16;

// ---------- ondas ----------

const TABLE_BITS: u32 = 10;
const TABLE_SIZE: usize = 1 << TABLE_BITS;
/// Posiciones de HARM para un lado (0 = seno).
const HARMS: usize = 65;
/// Armónicos de cada juego de tablas: el agudo usa el que no se pliega.
const PARTIALS: [usize; 4] = [11, 8, 5, 3];

/// Los armónicos de cada posición entera de HARM en un Digitone, medidos: el
/// `n` va siempre a 1/n. De la sierra a la cuadrada y de ahí a la campana.
const HARMONICS: [&[usize]; 27] = [
    &[1], &[1, 2], &[1, 2, 3], &[1, 2, 3, 4], &[1, 2, 3, 4, 5], &[1, 2, 3, 4, 5, 6], &[1, 2, 3, 4, 5, 6, 7], &[1, 2, 3, 4, 5, 6, 7, 8], &[1, 3, 4, 5, 6, 7, 8],
    &[1, 4, 5, 6, 7, 8], &[1, 5, 6, 7, 8], &[1, 6, 7, 8], &[1, 7, 8], &[1, 8], &[1, 3, 8], &[1, 3], &[1, 3, 5], &[1, 3, 5, 7], &[1, 3, 5, 7, 9],
    &[1, 3, 5, 7, 9, 11], &[1, 5, 7, 9, 11], &[1, 5], &[1, 5, 9], &[1, 5, 9, 11], &[1, 4], &[1, 4, 7], &[1, 4, 7, 10],
];

type Wave = [f32; TABLE_SIZE + 1];

/// Todas las ondas: por juego de armónicos y posición de HARM.
fn waves() -> &'static [Wave] {
    static WAVES: OnceLock<Vec<Wave>> = OnceLock::new();
    WAVES.get_or_init(|| {
        let sine: Vec<f32> = (0..TABLE_SIZE).map(|i| (i as f32 / TABLE_SIZE as f32 * 2.0 * PI).sin()).collect();
        let mut all = Vec::with_capacity(PARTIALS.len() * HARMS);
        for partials in PARTIALS {
            let pure: Vec<Wave> = HARMONICS
                .iter()
                .map(|list| {
                    let mut w = [0.0; TABLE_SIZE + 1];
                    for &n in list.iter().filter(|&&n| n <= partials) {
                        for (i, x) in w.iter_mut().enumerate() {
                            *x += sine[i * n % TABLE_SIZE] / n as f32;
                        }
                    }
                    let peak = w.iter().fold(0.0f32, |a, x| a.max(x.abs()));
                    w.map(|x| x / peak)
                })
                .collect();
            for k in 0..HARMS {
                // Entre dos posiciones se funden las ondas, ya emparejadas.
                let h = k as f32 * 26.0 / (HARMS - 1) as f32;
                let i = (h as usize).min(25);
                let f = h - i as f32;
                all.push(std::array::from_fn(|x| pure[i][x] * (1.0 - f) + pure[i + 1][x] * f));
            }
        }
        all
    })
}

/// Prepara las tablas: se llama antes de que suene nada, fuera del hilo de audio.
pub fn warm_up() {
    waves();
    bends();
}

#[inline]
fn lookup(w: &Wave, phase: u32) -> f32 {
    const REST: u32 = 32 - TABLE_BITS;
    let i = (phase >> REST) as usize;
    let f = (phase & ((1 << REST) - 1)) as f32 / (1u32 << REST) as f32;
    w[i] + (w[i + 1] - w[i]) * f
}

/// Una fase en ciclos (puede pasarse o ser negativa) como entero que da la vuelta solo.
#[inline]
fn cycles(x: f32) -> u32 {
    (x * 4_294_967_296.0) as i64 as u32
}

// ---------- algoritmos ----------

pub const OP_C: usize = 0;
pub const OP_A: usize = 1;
pub const OP_B1: usize = 2;
pub const OP_B2: usize = 3;
pub const OP_NAMES: [&str; 4] = ["c", "a", "b1", "b2"];

pub struct Algorithm {
    /// En qué orden se calculan: un modulador va antes que lo que modula.
    pub order: [usize; 4],
    /// Quién modula a cada operador (un bit por operador).
    pub mods: [u8; 4],
    pub feedback: usize,
    /// Lo que sale por X y por Y.
    pub x: u8,
    pub y: u8,
    /// Las salidas que pasan por la envolvente de su operador. LEV no las
    /// baja: es cuánto modula, no cuánto se oye.
    pub shaped: u8,
}

const C: u8 = 1;
const A: u8 = 2;
const B1: u8 = 4;
const B2: u8 = 8;

/// Los del manual del Digitone II (`mods` en el orden C, A, B1, B2).
pub const ALGOS: [Algorithm; ALGORITHMS as usize] = [
    Algorithm { order: [OP_A, OP_B2, OP_B1, OP_C], mods: [A | B1, 0, B2, 0], feedback: OP_A, x: C, y: B1, shaped: 0 },
    Algorithm { order: [OP_A, OP_B2, OP_B1, OP_C], mods: [A, 0, B2, 0], feedback: OP_B2, x: C, y: B1, shaped: 0 },
    Algorithm { order: [OP_A, OP_B2, OP_B1, OP_C], mods: [A, 0, A, A], feedback: OP_A, x: C | B2, y: B1, shaped: 0 },
    Algorithm { order: [OP_B2, OP_B1, OP_A, OP_C], mods: [A, B1, B2, 0], feedback: OP_B2, x: C, y: B1, shaped: 0 },
    Algorithm { order: [OP_B2, OP_B1, OP_A, OP_C], mods: [A, B1 | B2, B2, 0], feedback: OP_B1, x: C, y: A, shaped: 0 },
    Algorithm { order: [OP_A, OP_B2, OP_B1, OP_C], mods: [A | B2, 0, A | B2, 0], feedback: OP_A, x: C, y: B1, shaped: 0 },
    Algorithm { order: [OP_A, OP_B2, OP_B1, OP_C], mods: [A, 0, B2, 0], feedback: OP_A, x: C | A, y: B1 | B2, shaped: A | B1 | B2 },
    Algorithm { order: [OP_A, OP_B2, OP_B1, OP_C], mods: [A, 0, 0, 0], feedback: OP_B1, x: C | B2, y: B1, shaped: B1 | B2 },
];

// ---------- curvas ----------

/// Segundos de una perilla de tiempo: 1 ms a `max`, exponencial.
pub fn env_secs(v: f32, max: f32) -> f32 {
    0.001 * (max * 1000.0).powf(v / 127.0)
}

/// Los tiempos de un Digitone: (valor, segundos). Elektron no los publica: los
/// del volumen son las mediciones que trae ChoralRoot FM-1 (GPL-3,
/// `tools/digitone`); los del filtro y los operadores, nuestras, grabando un
/// aparato con una nota por valor.
pub(crate) type Times = &'static [(f32, f32)];

/// Lo que tarda en subir entero.
pub const AMP_ATTACK: Times = &[
    (0.0, 0.0027), (8.0, 0.0032), (16.0, 0.0093), (24.0, 0.0239), (32.0, 0.0476), (48.0, 0.1282), (64.0, 0.2605), (80.0, 0.4513), (96.0, 0.7083),
    (108.0, 0.9481), (112.0, 1.488), (114.0, 1.985), (116.0, 2.977), (118.0, 4.962), (120.0, 8.930), (122.0, 14.88), (124.0, 20.84), (127.0, 29.77),
];
/// Las caídas, hasta -60 dB.
pub const AMP_DECAY: Times = &[
    (0.0, 0.0046), (4.0, 0.0093), (8.0, 0.0392), (16.0, 0.1929), (24.0, 0.5058), (32.0, 1.013), (48.0, 2.720), (64.0, 5.513), (80.0, 9.562), (96.0, 15.0),
    (112.0, 21.97), (126.0, 29.47), (127.0, 30.0),
];
pub const FILTER_ATTACK: Times = &[(0.0, 0.001), (3.0, 0.01), (16.0, 0.26), (32.0, 1.52), (48.0, 4.3), (56.0, 6.5), (64.0, 9.0), (80.0, 15.0), (96.0, 23.0), (112.0, 40.0), (127.0, 80.0)];
pub const FILTER_DECAY: Times = &[(0.0, 0.03), (8.0, 0.06), (16.0, 0.105), (29.0, 0.33), (48.0, 0.82), (72.0, 2.6), (96.0, 7.5), (112.0, 15.0), (120.0, 22.0), (126.0, 30.0), (127.0, 31.0)];
pub const OP_ATTACK: Times = &[(0.0, 0.001), (8.0, 0.011), (16.0, 0.114), (24.0, 0.218), (32.0, 0.487), (40.0, 0.84), (48.0, 1.387), (64.0, 3.03), (80.0, 5.74), (96.0, 9.01), (112.0, 12.5), (127.0, 16.5)];
pub const OP_DECAY: Times = &[(0.0, 0.006), (8.0, 0.052), (16.0, 0.257), (24.0, 0.69), (32.0, 1.33), (44.0, 2.88), (56.0, 5.35), (72.0, 11.4), (96.0, 24.8), (112.0, 40.0), (127.0, 58.0)];

/// Entre dos medidas, una recta con los dos ejes en logaritmo: son potencias.
pub fn time_of(list: Times, v: f32) -> f32 {
    let i = list.iter().position(|p| p.0 >= v).unwrap_or(list.len() - 1).max(1);
    let (a, b) = (list[i - 1], list[i]);
    let x = ((v + 1.0) / (a.0 + 1.0)).ln() / ((b.0 + 1.0) / (a.0 + 1.0)).ln();
    a.1 * (b.1 / a.1).powf(x.clamp(0.0, 1.0))
}

/// Una caída que en 127 no cae: se queda.
fn decay_of(list: Times, v: f32) -> f32 {
    if v >= 127.0 { f32::INFINITY } else { time_of(list, v) }
}

/// DEL, la espera de una envolvente, va al tempo: 32 son una negra.
pub fn delay_secs(v: f32, tempo: f32) -> f32 {
    v / 32.0 * 60.0 / tempo.max(1.0)
}

/// HOLD: 0 es nada.
pub fn hold_secs(v: f32) -> f32 {
    if v <= 0.0 { 0.0 } else { env_secs(v, 4.0) }
}

/// FADE, `x` lejos del medio: se duplica cada cuatro.
pub fn fade_secs(x: f32) -> f32 {
    0.7776 * 2f32.powf((x.abs() - 32.0) / 4.0).max(0.049)
}

/// El corte de FREQ.
pub fn cutoff_hz(v: f32) -> f32 {
    331.0 * ((v - 64.0) * 0.06574).exp()
}

/// El de BASE y el de WDTH, que son de un polo y van por otra curva.
pub fn edge_hz(v: f32) -> f32 {
    4.95 * (v * 0.0709).exp()
}

/// Lo que frena el filtro de dos polos según RESO: 2 no resuena nada.
pub fn damping(reso: f32) -> f32 {
    2.0 * (-0.0295 * reso).exp()
}

/// El de cuatro polos es una escalera realimentada: sus polos se corren `a`.
/// Da las dos secciones de dos polos en las que se parte: (corte, freno).
pub fn ladder(reso: f32) -> [(f32, f32); 2] {
    const SHIFT: [f32; 9] = [0.0, 0.38, 0.5, 0.593, 0.684, 0.764, 0.838, 0.905, 0.963];
    let x = reso.clamp(0.0, 127.0) / 16.0;
    let i = (x as usize).min(7);
    let a = SHIFT[i] + (SHIFT[i + 1] - SHIFT[i]) * (x - i as f32);
    [1.0 - a, 1.0 + a].map(|b| {
        let w = (b * b + a * a).sqrt();
        (w, 2.0 * b / w)
    })
}

/// Cuántos ciclos mueve un modulador la fase, según dónde está su nivel (de 0
/// a 128). Medido: la envolvente corre el nivel, y la curva va después.
pub fn modulation(at: f32) -> f32 {
    const RADIANS: [f32; 17] = [0.0, 0.062, 0.126, 0.202, 0.296, 0.428, 0.618, 0.888, 1.27, 1.794, 2.502, 3.438, 4.65, 6.188, 8.108, 10.474, 13.346];
    let x = at.clamp(0.0, 128.0) / 8.0;
    let i = (x as usize).min(15);
    let (a, b, f) = (RADIANS[i], RADIANS[i + 1], x - i as f32);
    // Abajo es una recta; de ahí en más crece en proporción.
    let radians = if i < 2 { a + (b - a) * f } else { a * (b / a).powf(f) };
    radians / (2.0 * PI)
}

pub fn note_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

/// Cuánto sube DTUN la relación de A y la de B2, medido en un Digitone: casi
/// nada hasta la mitad, y desde 119 a saltos que terminan en intervalos justos
/// (en 127, la relación de A sube 0,5 y la de B2, 0,75).
pub fn detune(v: f32) -> (f32, f32) {
    const AT: [(f32, f32, f32); 20] = [
        (0.0, 0.0, 0.0), (8.0, 0.00022, 0.00022), (24.0, 0.00048, 0.00048), (40.0, 0.00104, 0.00103), (64.0, 0.0035, 0.0048), (80.0, 0.0075, 0.0128),
        (96.0, 0.0161, 0.0351), (104.0, 0.0242, 0.0583), (110.0, 0.0324, 0.0852), (114.0, 0.0393, 0.1093), (117.0, 0.0452, 0.1322), (119.0, 0.05, 0.15),
        (120.0, 0.075, 0.2), (121.0, 0.1, 0.25), (122.0, 0.125, 0.3), (123.0, 0.15, 0.4), (124.0, 0.25, 0.5), (125.0, 0.3, 0.6), (126.0, 0.4, 0.7),
        (127.0, 0.5, 0.75),
    ];
    let i = AT.iter().position(|p| p.0 >= v).unwrap_or(AT.len() - 1).max(1);
    let (a, b) = (AT[i - 1], AT[i]);
    let f = (v - a.0) / (b.0 - a.0);
    // Abajo crece en proporción; los saltos de arriba van derecho.
    let between = |x: f32, y: f32| if x > 0.0 && a.0 < 119.0 { x * (y / x).powf(f) } else { x + (y - x) * f };
    (between(a.1, b.1), between(a.2, b.2))
}

/// LEV de B mueve a B1 y a B2: primero sube B1, después entra B2 mientras B1
/// baja, y al final vuelve B1. Dónde queda el nivel de cada uno (0 a 128).
pub fn level_b(v: f32) -> (f32, f32) {
    let b1 = if v <= 48.0 {
        v * 8.0 / 3.0
    } else if v <= 96.0 {
        128.0 - (v - 48.0) * 7.0 / 3.0
    } else {
        16.0 + (v - 96.0) * 3.5
    };
    (b1, ((v - 48.0) * 8.0 / 3.0).clamp(0.0, 128.0))
}

pub fn lfo_hz(speed: f32, mult: f32, tempo: f64) -> f32 {
    let m = (mult.round() as u8).min(LFO_MULTS - 1);
    let bpm = if m < 12 { tempo as f32 } else { 120.0 };
    (speed - 64.0) * (1u32 << (m % 12)) as f32 / 512.0 * bpm / 60.0
}

/// Lo que suma un LFO a pleno a su destino, en valores de la perilla. TUNE va
/// al cuadrado, para que un vibrato chico se pueda elegir.
fn lfo_reach(p: Param, depth: f32) -> f32 {
    if p == Param::Tune { depth * depth.abs() * TUNE_MAX as f32 } else { depth * p.max() as f32 }
}

/// Puntos de cada curva de OVER, de 0 a 1.
const BEND: usize = 128;

/// Las curvas de OVER, una por valor. Medidas: con poco doblan de a poco
/// desde el principio y con mucho son casi una tangente hiperbólica. La mezcla
/// de los operadores, que es lo que les entra, no pasa de 1.
fn bends() -> &'static [[f32; BEND + 1]; 128] {
    static BENDS: OnceLock<Box<[[f32; BEND + 1]; 128]>> = OnceLock::new();
    BENDS.get_or_init(|| {
        // Cada 16: cuánto empuja, cuán en seco dobla y con qué nivel sale.
        const AT: [[f32; 3]; 9] = [
            [0.80, 1.195, 1.505], [0.896, 1.213, 1.474], [1.163, 1.273, 1.392], [1.629, 1.38, 1.287], [2.288, 1.552, 1.186],
            [3.085, 1.806, 1.109], [3.928, 2.156, 1.059], [4.761, 2.592, 1.032], [5.61, 3.06, 1.02],
        ];
        let mut all = Box::new([[0.0; BEND + 1]; 128]);
        for (d, curve) in all.iter_mut().enumerate() {
            let f = (d % 16) as f32 / 16.0;
            let [push, knee, out]: [f32; 3] = std::array::from_fn(|k| AT[d / 16][k] * (1.0 - f) + AT[d / 16 + 1][k] * f);
            for (i, y) in curve.iter_mut().enumerate() {
                let x = push * i as f32 / BEND as f32;
                *y = out * x / (1.0 + x.powf(knee)).powf(1.0 / knee);
            }
        }
        all
    })
}

// ---------- LFO ----------

/// Por dónde va un LFO. `phase` no da la vuelta: `one` y `half` necesitan
/// saber cuánto anduvo.
#[derive(Clone, Copy, Debug)]
pub struct Lfo {
    phase: f32,
    lap: i32,
    last: f32,
    next: f32,
    held: f32,
    secs: f32,
    seed: u32,
}

impl Lfo {
    pub fn new(seed: u32) -> Self {
        let mut l = Self { phase: 0.0, lap: 0, last: 0.0, next: 0.0, held: 0.0, secs: 0.0, seed: seed | 1 };
        l.roll();
        l
    }

    fn roll(&mut self) {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.last = self.next;
        self.next = (self.seed >> 8) as f32 / (1 << 23) as f32 - 1.0;
    }

    pub fn advance(&mut self, hz: f32, secs: f32) {
        self.secs += secs;
        self.phase += hz * secs;
        let whole = self.phase.floor();
        if whole != 0.0 {
            self.phase -= whole;
            self.lap = self.lap.saturating_add(whole as i32);
            self.roll();
        }
    }

    /// La onda `wave`, de -1 a 1 (`exp` y `rmp`, de 0 a 1).
    pub fn shape(&self, wave: u8, shift: f32, mode: u8) -> f32 {
        // Cuánto anduvo, para los que paran: a la vuelta o a la mitad.
        let gone = (self.lap as f32 + self.phase).abs();
        let own = match mode {
            3 if gone >= 1.0 => 1.0,
            4 if gone >= 0.5 => 0.5,
            _ => self.phase,
        };
        if wave == 6 {
            let slew = shift / 127.0;
            return if own >= slew { self.next } else { self.last + (self.next - self.last) * own / slew };
        }
        let shifted = own + shift / 128.0;
        let ph = if shifted > 1.0 { shifted - 1.0 } else { shifted };
        match wave {
            0 if ph < 0.25 => 4.0 * ph,
            0 if ph < 0.75 => 2.0 - 4.0 * ph,
            0 => 4.0 * ph - 4.0,
            1 => (ph * 2.0 * PI).sin(),
            2 => if ph < 0.5 { 1.0 } else { -1.0 },
            3 => 1.0 - 2.0 * ph,
            4 => (1.0 - ph).powi(3),
            _ => ph,
        }
    }

    /// FADE: para la izquierda entra de a poco; para la derecha, se va.
    fn fade(&self, v: f32) -> f32 {
        let x = v - 64.0;
        if x.abs() < 0.5 {
            return 1.0;
        }
        let done = (self.secs / fade_secs(x)).min(1.0);
        if x < 0.0 { done } else { 1.0 - done }
    }
}

// ---------- envolventes ----------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Delay,
    Attack,
    Hold,
    Decay,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum HoldFor {
    #[default]
    None,
    Secs(f32),
    /// Lo que dura la nota.
    Gate,
}

/// Los tiempos (en segundos) y niveles de una envolvente.
#[derive(Clone, Copy, Debug, Default)]
struct Shape {
    delay: f32,
    attack: f32,
    hold: HoldFor,
    decay: f32,
    end: f32,
    /// `None` = no hace caso al final de la nota.
    release: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
struct Env {
    level: f32,
    stage: Stage,
    secs: f32,
}

impl Env {
    const IDLE: Env = Env { level: 0.0, stage: Stage::Release, secs: 0.0 };

    fn start(&mut self, reset: bool) {
        *self = Env { level: if reset { 0.0 } else { self.level }, stage: Stage::Delay, secs: 0.0 };
    }

    /// Avanza `secs` y devuelve el nivel.
    fn step(&mut self, secs: f32, s: &Shape, gate: bool) -> f32 {
        if !gate && s.release.is_some() {
            self.stage = Stage::Release;
        }
        self.secs += secs;
        if self.stage == Stage::Delay && self.secs > s.delay {
            (self.stage, self.secs) = (Stage::Attack, secs);
        }
        let fall = |level: f32, end: f32, time: f32| end + (level - end) * (-6.908 * secs / time).exp();
        match self.stage {
            Stage::Delay => {}
            Stage::Attack => {
                self.level += secs / s.attack;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    (self.stage, self.secs) = (if s.hold == HoldFor::None { Stage::Decay } else { Stage::Hold }, 0.0);
                }
            }
            Stage::Hold => {
                let over = match s.hold {
                    HoldFor::None => true,
                    HoldFor::Secs(h) => self.secs >= h,
                    HoldFor::Gate => !gate,
                };
                if over {
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => self.level = fall(self.level, s.end, s.decay),
            Stage::Release => self.level = fall(self.level, 0.0, s.release.unwrap_or(s.decay)),
        }
        self.level
    }

    /// Ya no va a sonar más.
    fn finished(&self, s: &Shape) -> bool {
        self.level < 1e-4 && (self.stage == Stage::Release || (self.stage == Stage::Decay && s.end <= 0.0))
    }
}

// ---------- filtros ----------

#[derive(Clone, Copy, Default, Debug)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

#[derive(Clone, Copy, Default, Debug)]
struct Coefs {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl Coefs {
    fn new(hz: f32, k: f32, sr: f32) -> Self {
        let g = (PI * hz.clamp(16.0, sr * 0.45) / sr).tan();
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a1, a2: g * a1, a3: g * g * a1, k }
    }
}

impl Svf {
    /// (pasabajos, pasabanda, pasaaltos)
    #[inline]
    fn tick(&mut self, x: f32, c: &Coefs) -> (f32, f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, x - c.k * v1 - v2)
    }
}

// ---------- la voz ----------

/// Una nota a disparar.
#[derive(Clone, Copy, Debug)]
pub struct NoteOn {
    pub track: usize,
    pub note: u8,
    /// 0..1
    pub velocity: f32,
    /// Samples hasta soltarla (`u32::MAX` = hasta un note off).
    pub gate: u32,
    pub age: u64,
    /// La nota desde la que se desliza.
    pub glide_from: Option<f32>,
    /// Unison: semitonos, lugar en el estéreo (-1..1) y nivel.
    pub detune: f32,
    pub pan: f32,
    pub gain: f32,
}

impl NoteOn {
    pub fn new(track: usize, note: u8, velocity: f32, gate: u32) -> Self {
        Self { track, note, velocity, gate, age: 0, glide_from: None, detune: 0.0, pan: 0.0, gain: 1.0 }
    }
}

/// Lo que es igual para todas las voces de una pista en un bloque.
#[derive(Clone, Copy, Debug)]
pub struct BlockCtx {
    pub tempo: f64,
    /// Nivel de la pista en la mezcla.
    pub level: f32,
    /// A cuántos Hz va el la de referencia.
    pub a4: f32,
}

/// Envíos: delay, reverb y chorus.
pub const BUSES: usize = 3;
pub type Stereo = [[f32; CONTROL]; 2];

/// Donde suman las voces: la salida y los tres envíos.
pub struct Mix {
    pub main: Stereo,
    pub send: [Stereo; BUSES],
}

impl Mix {
    pub const SILENT: Mix = Mix { main: [[0.0; CONTROL]; 2], send: [[[0.0; CONTROL]; 2]; BUSES] };
}

#[derive(Clone, Copy)]
pub struct Voice {
    pub active: bool,
    pub track: usize,
    pub note: u8,
    pub age: u64,
    pub gate: u32,
    /// Los valores que el paso fijó: lo demás sigue a la pista.
    pub locks: Values,
    sr: f32,
    tempo: f32,
    /// La afinación del proyecto, respecto de 440 Hz.
    tuning: f32,
    held: bool,
    /// Los valores de la perilla, y con los LFO sumados.
    base: [f32; PARAMS],
    now: [f32; PARAMS],
    /// Lo que los LFO movieron en el bloque anterior.
    moved: [Option<Param>; LFOS],
    lfos: [Lfo; LFOS],
    // Altura, en semitonos.
    pitch: f32,
    target: f32,
    glide: f32,
    detune: f32,
    spread: f32,
    velocity: f32,
    unison: f32,
    // Operadores.
    phase: [u32; 4],
    fb: [f32; 2],
    ratio: [f32; 4],
    wave: [usize; 2],
    /// Dónde está el nivel de cada operador, y cuánto le saca KEY.
    place: [f32; 4],
    key: [f32; 4],
    /// Cuánto modula cada operador al final del bloque anterior.
    depth: [f32; 4],
    /// Lo mismo, sólo con la envolvente: lo que se oye de él.
    heard: [f32; 4],
    shape_a: Shape,
    shape_b: Shape,
    env_a: Env,
    env_b: Env,
    // Filtro.
    shape_f: Shape,
    env_f: Env,
    svf: [Svf; 2],
    bw: [f32; 2],
    // Amplitud.
    shape_amp: Shape,
    env_amp: Env,
    gain: [f32; 2],
    fresh: bool,
    // Reducción de muestreo.
    srr_phase: f32,
    srr_hold: f32,
    /// Fundido para robarla sin clic.
    kill: f32,
    killing: bool,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            active: false,
            track: 0,
            note: 0,
            age: 0,
            gate: 0,
            locks: EMPTY_LOCKS,
            sr: 48_000.0,
            tempo: 120.0,
            tuning: 1.0,
            held: false,
            base: [0.0; PARAMS],
            now: [0.0; PARAMS],
            moved: [None; LFOS],
            lfos: [Lfo::new(1); LFOS],
            pitch: 60.0,
            target: 60.0,
            glide: 0.0,
            detune: 0.0,
            spread: 0.0,
            velocity: 1.0,
            unison: 1.0,
            phase: [0; 4],
            fb: [0.0; 2],
            ratio: [1.0; 4],
            wave: [0; 2],
            place: [0.0; 4],
            key: [1.0; 4],
            depth: [0.0; 4],
            heard: [0.0; 4],
            shape_a: Shape::default(),
            shape_b: Shape::default(),
            env_a: Env::IDLE,
            env_b: Env::IDLE,
            shape_f: Shape::default(),
            env_f: Env::IDLE,
            svf: [Svf::default(); 2],
            bw: [0.0; 2],
            shape_amp: Shape::default(),
            env_amp: Env::IDLE,
            gain: [0.0; 2],
            fresh: true,
            srr_phase: 0.0,
            srr_hold: 0.0,
            kill: 1.0,
            killing: false,
        }
    }
}

/// El valor que rige: el del paso o, si no dice nada, el de la pista.
#[inline]
pub fn resolve(values: &Values, locks: &Values, p: Param) -> u8 {
    let l = locks[p as usize];
    if l == NO_LOCK { values[p as usize] } else { l }
}

impl Voice {
    #[inline]
    fn at(&self, p: Param) -> f32 {
        self.now[p as usize]
    }

    fn on(&self, p: Param) -> bool {
        self.base[p as usize] >= 0.5
    }

    /// Dispara una nota. `free` son los LFO libres de la pista y `prev`, su
    /// última voz: lo que el trig no vuelve a empezar (LFO.T, FLT.T) sigue
    /// desde ahí. Las fases y niveles que no se reinician son los que la voz
    /// ya traía.
    pub fn start(&mut self, on: &NoteOn, values: &Values, locks: &Values, free: &[Lfo; LFOS], prev: Option<&Voice>, sr: f32) {
        (self.active, self.held, self.fresh, self.sr) = (true, true, true, sr);
        (self.track, self.note, self.age, self.gate) = (on.track, on.note, on.age, on.gate);
        (self.velocity, self.detune, self.spread, self.unison) = (on.velocity, on.detune, on.pan, on.gain);
        (self.kill, self.killing) = (1.0, false);
        self.locks = *locks;
        self.target = on.note as f32;
        self.follow(values);

        let trig = |p: Param| resolve(values, locks, p) != 0;
        let from = prev.filter(|_| !trig(Param::LfoT)).map(|p| p.lfos);
        for n in 0..LFOS {
            let field = |f: usize| self.base[lfo(n, f)];
            let mode = field(LFO_MODE) as u8;
            let mut l = free[n];
            match mode {
                0 => l.secs = 0.0,
                2 => {
                    l.held = l.shape(field(LFO_WAVE) as u8, field(LFO_PHASE), 0);
                    l.secs = 0.0;
                }
                _ => {
                    l = Lfo::new(free[n].seed ^ (on.age as u32).wrapping_mul(0x9e37_79b9));
                }
            }
            self.lfos[n] = from.map_or(l, |old| old[n]);
        }

        let reset = self.base[Param::Phrt as usize] as u8;
        let which: &[usize] = match reset {
            1 => &[OP_C, OP_A, OP_B1, OP_B2],
            2 => &[OP_C],
            3 => &[OP_A, OP_B1, OP_B2],
            4 => &[OP_A, OP_B2],
            _ => &[],
        };
        for &op in which {
            self.phase[op] = 0;
        }
        if reset == 1 {
            self.fb = [0.0; 2];
        }
        self.env_a.start(self.on(Param::RstA));
        self.env_b.start(self.on(Param::RstB));
        match prev.filter(|_| !trig(Param::FltT)) {
            Some(p) => self.env_f = p.env_f,
            None => self.env_f.start(self.on(Param::Frst)),
        }
        self.env_amp.start(self.on(Param::Arst));
        if self.on(Param::Arst) {
            (self.svf, self.bw, self.gain) = ([Svf::default(); 2], [0.0; 2], [0.0; 2]);
            (self.srr_phase, self.srr_hold) = (1.0, 0.0);
        }
        self.pitch = self.target;
        self.glide_from(on.glide_from);
    }

    fn glide_from(&mut self, from: Option<f32>) {
        let Some(from) = from else { return };
        self.pitch = from;
        self.glide = (self.target - from) / env_secs(self.base[Param::Ptim as usize], 4.0);
    }

    /// Legato: pasa a otra nota sin volver a atacar.
    pub fn slide_to(&mut self, on: &NoteOn, values: &Values, locks: &Values) {
        (self.note, self.gate, self.age, self.held, self.velocity) = (on.note, on.gate, on.age, true, on.velocity);
        self.target = on.note as f32;
        self.locks = *locks;
        self.follow(values);
        match on.glide_from {
            Some(_) => self.glide_from(Some(self.pitch)),
            None => self.pitch = self.target,
        }
    }

    /// Toma los valores de la pista, con los suyos fijados encima.
    pub fn follow(&mut self, values: &Values) {
        for p in ALL_PARAMS {
            self.base[p as usize] = resolve(values, &self.locks, p) as f32;
        }
        self.now = self.base;
        self.moved = [None; LFOS];
        self.refresh(None);
    }

    pub fn release(&mut self) {
        self.held = false;
        self.gate = 0;
    }

    /// Corta la voz con un fundido de 3 ms.
    pub fn kill(&mut self) {
        self.killing = true;
    }

    pub fn is_releasing(&self) -> bool {
        !self.held || self.killing
    }

    /// Lo que está sonando, para elegir cuál robar.
    pub fn loudness(&self) -> f32 {
        self.env_amp.level
    }

    pub fn current_pitch(&self) -> f32 {
        self.pitch
    }

    /// Rehace lo que sale de los valores: todo, o sólo lo del grupo que un LFO movió.
    fn refresh(&mut self, only: Option<Group>) {
        let v = |p: Param| self.now[p as usize];
        let on = |p: Param| self.base[p as usize] >= 0.5;
        if only.is_none_or(|g| g == Group::Syn) {
            let pick = |list: &[f32], p: Param| list[(v(p).round() as usize).min(list.len() - 1)];
            let offset = |p: Param| (v(p) - 64.0) / 64.0;
            let (up_a, up_b) = detune(v(Param::Dtun));
            self.ratio = [
                pick(&RATIO_C, Param::RatC) + offset(Param::OfsC),
                pick(&RATIO_A, Param::RatA) + offset(Param::OfsA) + up_a,
                pick(&RATIO_B, Param::RatB1) + offset(Param::OfsB1),
                pick(&RATIO_B, Param::RatB2) + offset(Param::OfsB2) + up_b,
            ]
            .map(|r| r.max(0.0));
            let h = v(Param::Harm) - 64.0;
            let table = |x: f32| (x.round() as usize).min(HARMS - 1);
            self.wave = [table(-h), table(h * 64.0 / 63.0)];
            let (b1, b2) = level_b(v(Param::LevB));
            // Más agudo, menos modulación: hasta 6 dB por octava.
            let key = |p: Param| 2f32.powf(-v(p) / 127.0 * (self.target - 60.0) / 12.0).min(2.0);
            self.place = [0.0, v(Param::LevA), b1, b2];
            self.key = [1.0, key(Param::KeyA), key(Param::KeyB1), key(Param::KeyB2)];
            let op = |del, atk, dec, end, trig| Shape {
                delay: delay_secs(v(del), self.tempo),
                attack: time_of(OP_ATTACK, v(atk)),
                hold: if on(trig) { HoldFor::None } else { HoldFor::Gate },
                decay: decay_of(OP_DECAY, v(dec)),
                end: v(end) / 127.0,
                release: None,
            };
            self.shape_a = op(Param::DelA, Param::AtkA, Param::DecA, Param::EndA, Param::TrgA);
            self.shape_b = op(Param::DelB, Param::AtkB, Param::DecB, Param::EndB, Param::TrgB);
        }
        if only.is_none_or(|g| g == Group::Fltr) {
            self.shape_f = Shape {
                delay: delay_secs(v(Param::Fdel), self.tempo),
                attack: time_of(FILTER_ATTACK, v(Param::Fatk)),
                hold: HoldFor::None,
                decay: decay_of(FILTER_DECAY, v(Param::Fdec)),
                end: v(Param::Fsus) / 127.0,
                release: Some(time_of(FILTER_DECAY, v(Param::Frel))),
            };
        }
        if only.is_none_or(|g| g == Group::Amp) {
            let ahd = on(Param::Mode);
            let hold = v(Param::Hold);
            self.shape_amp = Shape {
                delay: 0.0,
                attack: time_of(AMP_ATTACK, v(Param::Atk)),
                hold: match ahd {
                    false => HoldFor::None,
                    true if hold >= HOLD_NOTE as f32 => HoldFor::Gate,
                    true => HoldFor::Secs(hold_secs(hold)),
                },
                // Una AHD que no cae no soltaría nunca la voz.
                decay: if ahd { time_of(AMP_DECAY, v(Param::Dec)) } else { decay_of(AMP_DECAY, v(Param::Dec)) },
                end: if ahd { 0.0 } else { v(Param::Sus) / 127.0 },
                release: (!ahd).then(|| time_of(AMP_DECAY, v(Param::Rel))),
            };
        }
    }

    /// Los LFO de este bloque, del 3 al 1: cada uno puede mover a los de
    /// número más bajo.
    fn run_lfos(&mut self, secs: f32, tempo: f64) {
        let old = self.moved;
        for p in old.into_iter().flatten() {
            self.now[p as usize] = self.base[p as usize];
        }
        self.moved = [None; LFOS];
        for n in (0..LFOS).rev() {
            let f = |k: usize| self.now[lfo(n, k)];
            let mode = self.base[lfo(n, LFO_MODE)] as u8;
            if let Some(target) = lfo_target(n, self.base[lfo(n, LFO_DEST)] as u8) {
                let depth = (f(LFO_DEPTH) - 64.0) / 64.0;
                let wave = f(LFO_WAVE).round() as u8;
                let x = if mode == 2 { self.lfos[n].held } else { self.lfos[n].shape(wave, f(LFO_PHASE), mode) };
                // Un LFO libre no empieza con la nota: FADE no lo toca.
                let fade = if mode == 0 { 1.0 } else { self.lfos[n].fade(f(LFO_FADE)) };
                let add = x * lfo_reach(target, depth) * fade;
                let i = target as usize;
                self.now[i] = (self.now[i] + add).clamp(0.0, target.max() as f32);
                self.moved[n] = Some(target);
            }
            let hz = lfo_hz(self.now[lfo(n, LFO_SPD)], self.now[lfo(n, LFO_MULT)], tempo);
            self.lfos[n].advance(hz, secs);
        }
        let new = self.moved;
        let touched = |g: Group| old.iter().chain(&new).flatten().any(|p| p.group() == g);
        for g in [Group::Syn, Group::Fltr, Group::Amp] {
            if touched(g) {
                self.refresh(Some(g));
            }
        }
    }

    /// Los cuatro operadores: deja en `out` la mezcla de X e Y. `heard` es la
    /// envolvente de cada uno, y `depth`, cuántos ciclos modula.
    fn operators(&mut self, out: &mut [f32], depth: [f32; 4], heard: [f32; 4]) {
        let n = out.len();
        let algo = &ALGOS[(self.at(Param::Algo).round() as usize).min(ALGOS.len() - 1)];
        let tune = self.at(Param::Tune) - TUNE_MAX as f32 + self.detune + (self.base[Param::Oct as usize] - 4.0) * 12.0;
        let hz = note_hz(self.pitch + tune) * self.tuning;
        // Hasta unos 4 radianes, derecho.
        let fdbk = self.at(Param::Fdbk) * 0.0313 / (2.0 * PI);
        let mix = self.at(Param::Mix) / 127.0;
        let waves = waves();
        let mut plain = [[0.0f32; CONTROL]; 4];
        for op in algo.order {
            let mut pm = [0.0f32; CONTROL];
            for (m, source) in plain.iter().enumerate() {
                if algo.mods[op] >> m & 1 != 0 {
                    for ((p, s), e) in pm.iter_mut().zip(source).zip(ramp(self.depth[m], depth[m], n)) {
                        *p += s * e;
                    }
                }
            }
            let f = hz * self.ratio[op] / self.sr;
            let inc = cycles(f.min(0.5));
            let harm = match op {
                OP_C => self.wave[0],
                OP_A | OP_B1 => self.wave[1],
                _ => 0,
            };
            let set = PARTIALS.iter().position(|&p| f * p as f32 <= 0.45).unwrap_or(PARTIALS.len() - 1);
            let wave = &waves[set * HARMS + harm];
            let mut phase = self.phase[op];
            if op == algo.feedback && fdbk > 0.0 {
                let mut fb = self.fb;
                for (o, p) in plain[op][..n].iter_mut().zip(&pm) {
                    phase = phase.wrapping_add(inc);
                    *o = lookup(wave, phase.wrapping_add(cycles(p + fb[1] * fdbk)));
                    fb = [fb[1], *o];
                }
                self.fb = fb;
            } else {
                for (o, p) in plain[op][..n].iter_mut().zip(&pm) {
                    phase = phase.wrapping_add(inc);
                    *o = lookup(wave, phase.wrapping_add(cycles(*p)));
                }
            }
            self.phase[op] = phase;
        }
        self.depth = depth;
        let from = std::mem::replace(&mut self.heard, heard);
        let mut side = |set: u8, gain: f32| {
            if gain <= 0.0 {
                return;
            }
            // Dos operadores en una salida van a la mitad cada uno.
            let gain = gain / set.count_ones() as f32;
            for op in 0..4 {
                if set >> op & 1 != 0 {
                    if algo.shaped >> op & 1 != 0 {
                        for ((o, s), e) in out.iter_mut().zip(&plain[op]).zip(ramp(from[op], heard[op], n)) {
                            *o += s * e * gain;
                        }
                    } else {
                        for (o, s) in out.iter_mut().zip(&plain[op]) {
                            *o += s * gain;
                        }
                    }
                }
            }
        };
        side(algo.x, 1.0 - mix);
        side(algo.y, mix);
    }

    fn overdrive(&self, x: &mut [f32]) {
        let d = self.at(Param::Over).round() as usize;
        if d == 0 {
            return;
        }
        let curve = &bends()[d.min(127)];
        for s in x {
            let at = s.abs().min(1.0) * BEND as f32;
            let i = (at as usize).min(BEND - 1);
            *s = (curve[i] + (curve[i + 1] - curve[i]) * (at - i as f32)).copysign(*s);
        }
    }

    fn rate_reduction(&mut self, x: &mut [f32]) {
        let v = self.at(Param::Srr) / 127.0;
        if v > 0.0 {
            // De la frecuencia entera a unos 400 Hz.
            let step = (400.0 / self.sr).powf(v);
            for s in x {
                self.srr_phase += step;
                if self.srr_phase >= 1.0 {
                    self.srr_phase -= 1.0;
                    self.srr_hold = *s;
                }
                *s = self.srr_hold;
            }
        }
    }

    /// El filtro base-width: un pasaaltos en BASE y un pasabajos WDTH más
    /// arriba, los dos de un polo.
    fn base_width(&mut self, x: &mut [f32]) {
        let (base, width) = (self.at(Param::Base), self.at(Param::Wdth));
        let pole = |v: f32, sr: f32| 1.0 - (-2.0 * PI * edge_hz(v) / sr).exp();
        if base > 0.0 {
            let g = pole(base, self.sr);
            for s in x.iter_mut() {
                self.bw[0] += (*s - self.bw[0]) * g;
                *s -= self.bw[0];
            }
        }
        if width < 127.0 {
            let g = pole((base + width).min(127.0), self.sr);
            for s in x {
                self.bw[1] += (*s - self.bw[1]) * g;
                *s = self.bw[1];
            }
        }
    }

    fn filter(&mut self, x: &mut [f32], env: f32) {
        // ENV mueve FREQ dos por cada uno.
        let amount = (self.at(Param::Fenv) - 64.0) * 2.0;
        let key = self.at(Param::Fkey) / 127.0 * (self.pitch - 60.0) / 12.0;
        let freq = (self.at(Param::Freq) + amount * env).clamp(0.0, 127.0);
        let reso = self.at(Param::Reso);
        let kind = self.at(Param::Type) / 127.0;
        let four = self.on(Param::Filt);
        // Del todo abierto y sin resonancia no hace nada.
        if freq + key * 12.7 >= 127.0 && reso <= 0.0 && (four || kind <= 0.0) {
            return;
        }
        let hz = cutoff_hz(freq) * 2f32.powf(key);
        if four {
            let [a, b] = ladder(reso).map(|(w, k)| Coefs::new(hz * w, k, self.sr));
            for s in x {
                let y = self.svf[0].tick(*s, &a).0;
                *s = self.svf[1].tick(y, &b).0;
            }
            return;
        }
        let c = Coefs::new(hz, damping(reso), self.sr);
        let low = (1.0 - kind * 2.0).max(0.0);
        let high = (kind * 2.0 - 1.0).max(0.0);
        let band = 1.0 - low - high;
        for s in x {
            let (l, b, _) = self.svf[0].tick(*s, &c);
            // El pasaaltos es lo que el pasabajos deja afuera.
            *s = l * low + b * band + (*s - l) * high;
        }
    }

    /// Suma hasta [`CONTROL`] muestras en `mix`.
    pub fn render(&mut self, mix: &mut Mix, n: usize, ctx: &BlockCtx) {
        if !self.active {
            return;
        }
        let secs = n as f32 / self.sr;
        if self.gate != u32::MAX {
            self.gate = self.gate.saturating_sub(n as u32);
            if self.gate == 0 {
                self.held = false;
            }
        }
        if self.tempo != ctx.tempo as f32 {
            self.tempo = ctx.tempo as f32;
            self.refresh(None);
        }
        self.tuning = ctx.a4 / 440.0;
        self.run_lfos(secs, ctx.tempo);
        if self.pitch != self.target {
            let next = self.pitch + self.glide * secs;
            let arrived = (self.glide > 0.0) == (next >= self.target);
            self.pitch = if arrived || self.glide == 0.0 { self.target } else { next };
        }

        let a = self.env_a.step(secs, &self.shape_a, self.held);
        let b = self.env_b.step(secs, &self.shape_b, self.held);
let gate = [0.0, a, b, b];
        let depth = std::array::from_fn(|op| modulation(self.place[op] * gate[op]) * self.key[op]);
        let mut buf = [0.0f32; CONTROL];
        let x = &mut buf[..n];
        self.operators(x, depth, [1.0, a, b, b]);

        let bits = self.at(Param::Bits);
        if bits > 0.0 {
            let steps = 2f32.powf(bit_depth(bits) - 1.0);
            x.iter_mut().for_each(|s| *s = (*s * steps).round() / steps);
        }
        let env = self.env_f.step(secs, &self.shape_f, self.held);
        for post in [false, true] {
            if self.on(Param::Odrt) == post {
                self.overdrive(x);
            }
            if self.on(Param::Srrt) == post {
                self.rate_reduction(x);
            }
            if self.on(Param::Bwrt) == post {
                self.base_width(x);
            }
            if !post {
                self.filter(x, env);
            }
        }

        let amp = self.env_amp.step(secs, &self.shape_amp, self.held);
        let vol = self.at(Param::Vol) / 127.0;
        let vel = match self.base[Param::Velo as usize] as u8 {
            0 => 1.0,
            1 => self.velocity,
            2 => self.velocity.sqrt(),
            _ => self.velocity * self.velocity,
        };
        if self.killing {
            self.kill = (self.kill - secs / 0.003).max(0.0);
        }
        let g = amp * vol * vol * vel * self.unison * self.kill * ctx.level * 0.5;
        let pan = ((self.at(Param::Pan) - 64.0) / 63.0 + self.spread).clamp(-1.0, 1.0);
        // El paneo de un Digitone: cada lado cae con el cuadrado.
        let to = (pan + 1.0) / 2.0;
        let gain = [1.0 - to * to, 1.0 - (1.0 - to) * (1.0 - to)].map(|side| side * g / 0.75);
        let sends = [Param::SndD, Param::SndR, Param::SndC].map(|p| {
            let s = self.at(p) / 127.0;
            s * s
        });
        for side in 0..2 {
            let from = if self.fresh && self.env_amp.level > 0.0 && self.on(Param::Arst) { 0.0 } else { self.gain[side] };
            let mut out = [0.0f32; CONTROL];
            for ((o, s), g) in out.iter_mut().zip(x.iter()).zip(ramp(from, gain[side], n)) {
                *o = s * g;
            }
            for (o, s) in mix.main[side].iter_mut().zip(&out) {
                *o += s;
            }
            for (bus, &send) in mix.send.iter_mut().zip(&sends) {
                if send > 0.0 {
                    for (o, s) in bus[side].iter_mut().zip(&out) {
                        *o += s * send;
                    }
                }
            }
        }
        self.gain = gain;
        self.fresh = false;
        if (self.killing && self.kill <= 0.0) || (self.env_amp.finished(&self.shape_amp)) {
            self.active = false;
        }
    }
}

/// De `from` a `to` en `n` muestras; la última ya es `to`.
#[inline]
fn ramp(from: f32, to: f32, n: usize) -> impl Iterator<Item = f32> {
    let step = (to - from) / n as f32;
    (1..=CONTROL).map(move |i| from + step * i as f32)
}

/// El nivel del filtro a una frecuencia, para dibujar su curva.
pub fn filter_gain(four: bool, kind: f32, freq: f32, reso: f32, hz: f32) -> f32 {
    let w = hz / cutoff_hz(freq);
    let bottom = |w: f32, k: f32| ((1.0 - w * w).powi(2) + (k * w).powi(2)).sqrt();
    if four {
        return ladder(reso).map(|(at, k)| 1.0 / bottom(w / at, k)).iter().product();
    }
    let (k, t) = (damping(reso), kind / 127.0);
    let low = (1.0 - t * 2.0).max(0.0);
    let high = (t * 2.0 - 1.0).max(0.0);
    let band = 1.0 - low - high;
    // (low - high·w²) + i·(band + high·k)·w, sobre el mismo denominador.
    ((low - high * w * w).powi(2) + ((band + high * k) * w).powi(2)).sqrt() / bottom(w, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;
    const CTX: BlockCtx = BlockCtx { tempo: 120.0, level: 1.0, a4: 440.0 };

    fn patch(set: &[(Param, u8)]) -> Values {
        let mut v = default_patch();
        for &(p, x) in [(Param::Sus, 127), (Param::Vol, 127)].iter().chain(set) {
            v[p as usize] = x;
        }
        v
    }

    fn voice(set: &[(Param, u8)], note: u8, gate: u32) -> Voice {
        let mut v = Voice::default();
        v.start(&NoteOn::new(0, note, 1.0, gate), &patch(set), &EMPTY_LOCKS, &[Lfo::new(7); LFOS], None, SR);
        v
    }

    fn stereo(v: &mut Voice, frames: usize) -> [Vec<f32>; 2] {
        let mut out = [Vec::new(), Vec::new()];
        while out[0].len() < frames {
            let mut mix = Mix::SILENT;
            let n = CONTROL.min(frames - out[0].len());
            v.render(&mut mix, n, &CTX);
            for (o, m) in out.iter_mut().zip(&mix.main) {
                o.extend_from_slice(&m[..n]);
            }
        }
        out
    }

    fn render(v: &mut Voice, frames: usize) -> Vec<f32> {
        let [l, _] = stereo(v, frames);
        l
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    /// Cuánto hay de la frecuencia `hz` en `x`.
    fn tone(x: &[f32], hz: f32) -> f32 {
        let (mut c, mut s) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let a = 2.0 * std::f64::consts::PI * hz as f64 * i as f64 / SR as f64;
            // Ventana de Hann, para que lo de al lado no se cuele.
            let w = 1.0 - (2.0 * std::f64::consts::PI * i as f64 / x.len() as f64).cos();
            c += *v as f64 * a.cos() * w;
            s += *v as f64 * a.sin() * w;
        }
        (2.0 * (c * c + s * s).sqrt() / x.len() as f64) as f32
    }

    /// Lo que suena entre 0,2 y 0,4 segundos.
    fn steady(set: &[(Param, u8)], note: u8) -> Vec<f32> {
        render(&mut voice(set, note, u32::MAX), 19_200)[9_600..].to_vec()
    }

    #[test]
    fn a_plain_carrier_plays_the_note_and_nothing_else() {
        let x = steady(&[], 69);
        assert!((tone(&x, 440.0) - 0.5).abs() < 0.01, "{}", tone(&x, 440.0));
        assert!((2..10).all(|n| tone(&x, 440.0 * n as f32) < 1e-3));
    }

    #[test]
    fn the_projects_tuning_moves_every_note() {
        let mut v = voice(&[], 69, u32::MAX);
        let mut x = Vec::new();
        for _ in 0..4_800 {
            let mut mix = Mix::SILENT;
            v.render(&mut mix, CONTROL, &BlockCtx { a4: 432.0, ..CTX });
            x.extend_from_slice(&mix.main[0]);
        }
        let x = &x[x.len() / 2..];
        assert!(tone(x, 432.0) > 0.45 && tone(x, 440.0) < 0.1, "{} {}", tone(x, 432.0), tone(x, 440.0));
    }

    #[test]
    fn tune_and_octave_move_the_pitch() {
        assert!(tone(&steady(&[(Param::Tune, TUNE_MAX + 12)], 57), 440.0) > 0.45);
        assert!(tone(&steady(&[(Param::Oct, 5)], 57), 440.0) > 0.45);
        assert!(tone(&steady(&[(Param::RatC, 3)], 57), 440.0) > 0.45);
    }

    #[test]
    fn every_algorithm_is_finite_bounded_and_ends() {
        for algo in 0..ALGORITHMS {
            for mix in [0, 64, 127] {
                let set = [
                    (Param::Algo, algo), (Param::Mix, mix), (Param::Fdbk, 127), (Param::LevA, 127), (Param::LevB, 127), (Param::Harm, 127), (Param::EndA, 127),
                    (Param::EndB, 127), (Param::Reso, 127), (Param::Freq, 90), (Param::Over, 127), (Param::Bits, 60), (Param::Srr, 40), (Param::Base, 10), (Param::Wdth, 90), (Param::Rel, 12),
                ];
                let mut v = voice(&set, 48, 4800);
                let x = render(&mut v, 48_000);
                let peak = x.iter().fold(0.0f32, |a, x| a.max(x.abs()));
                assert!(x.iter().all(|x| x.is_finite()), "algoritmo {algo}");
                assert!(peak > 0.05 && peak < 8.0, "algoritmo {algo}, mix {mix}: pico {peak}");
                assert!(!v.active, "algoritmo {algo} no terminó");
            }
        }
    }

    #[test]
    fn x_and_y_bring_out_the_operators_of_each_algorithm() {
        // C en 1, A en 2, B1 en 3 y B2 en 4 veces la nota, sin modularse: se
        // ve qué operador sale por cada lado. Los que pasan por su
        // envolvente se callan con ella, pero no con su nivel, que está en 0.
        for (i, algo) in ALGOS.iter().enumerate() {
            for (mix, side) in [(0, algo.x), (127, algo.y)] {
                for end in [0, 127] {
                    let set = [
                        (Param::RatA, 7), (Param::RatB1, 5), (Param::RatB2, 6), (Param::Algo, i as u8), (Param::Mix, mix),
                        (Param::DecA, 10), (Param::DecB, 10), (Param::EndA, end), (Param::EndB, end),
                    ];
                    let x = steady(&set, 57);
                    for (op, name) in OP_NAMES.into_iter().enumerate() {
                        let heard = tone(&x, 220.0 * (op + 1) as f32) > 0.05;
                        let expected = side & if end == 0 { !algo.shaped } else { 15 } & 1 << op != 0;
                        assert_eq!(heard, expected, "algoritmo {}, mix {mix}, end {end}, operador {name}", i + 1);
                    }
                }
            }
        }
    }

    #[test]
    fn levels_bring_in_modulation() {
        let hold = [(Param::EndA, 127), (Param::EndB, 127)];
        for (level, others) in [(Param::LevA, 0), (Param::LevB, 0)] {
            let mut set = hold.to_vec();
            set.push((level, others));
            let quiet = tone(&steady(&set, 57), 440.0);
            set.push((level, 60));
            let bright = tone(&steady(&set, 57), 440.0);
            assert!(quiet < 1e-3 && bright > 0.05, "{level:?}: {quiet} {bright}");
        }
    }

    #[test]
    fn harm_goes_to_the_carrier_or_to_the_modulators() {
        let third = |harm| tone(&steady(&[(Param::Harm, harm)], 57), 660.0);
        assert!(third(64) < 1e-3);
        assert!(third(54) > 0.05, "a la izquierda, C tiene armónicos");
        assert!(third(100) < 1e-3, "a la derecha, C sigue siendo un seno");
        let lit = |harm| {
            let x = steady(&[(Param::Harm, harm), (Param::Algo, 1), (Param::Mix, 127)], 57);
            tone(&x, 660.0)
        };
        assert!(lit(100) > 0.05 && lit(40) < 1e-3, "B1 los tiene a la derecha");
    }

    #[test]
    fn harmonics_do_not_fold_back() {
        // Nota 100 (2637 Hz) con la onda más rica: nada por debajo de la nota.
        let x = steady(&[(Param::Harm, 52)], 100);
        for hz in [300.0, 777.0, 1500.0, 2000.0] {
            assert!(tone(&x, hz) < 2e-3, "{hz} Hz: {}", tone(&x, hz));
        }
    }

    #[test]
    fn a_gated_envelope_waits_for_the_note_to_end() {
        let bright = |trig: u8, from: usize| {
            let set = [(Param::LevA, 64), (Param::EndA, 0), (Param::DecA, 18), (Param::TrgA, trig), (Param::Rel, 127)];
            let x = render(&mut voice(&set, 57, 24_000), 48_000);
            tone(&x[from..from + 4800], 440.0)
        };
        assert!(bright(1, 18_000) < 0.02, "con trig ya cayó");
        assert!(bright(0, 18_000) > 0.1, "sostenida sigue arriba");
        assert!(bright(0, 42_000) < 0.02, "y cae al soltar");
    }

    #[test]
    fn filters_cut_what_they_say() {
        // La nota es 1760 Hz y el corte, unos 200.
        let level = |set: &[(Param, u8)]| tone(&steady(set, 93), 1760.0);
        let open = level(&[]);
        let low = level(&[(Param::Freq, 43)]);
        let four = level(&[(Param::Freq, 43), (Param::Filt, 1)]);
        let high = level(&[(Param::Freq, 43), (Param::Type, 127)]);
        assert!(low < open * 0.03 && four < low * 0.2, "{open} {low} {four}");
        assert!(high > open * 0.9);
        assert!(level(&[(Param::Base, 110)]) < open * 0.2, "base corta los graves");
        assert!(level(&[(Param::Wdth, 43)]) < open * 0.08, "width, los agudos");
        let opened = level(&[(Param::Freq, 43), (Param::Fenv, 127), (Param::Fsus, 127)]);
        assert!(opened > open * 0.9, "la envolvente lo abre");
    }

    #[test]
    fn the_drawn_filter_is_the_one_that_sounds() {
        for (four, kind) in [(false, 0), (false, 64), (false, 100), (false, 127), (true, 0)] {
            for note in [69u8, 81, 93] {
                let set = [(Param::Freq, 70), (Param::Type, kind), (Param::Filt, four as u8), (Param::Vol, 40)];
                let heard = tone(&steady(&set, note), note_hz(note as f32)) / tone(&steady(&[(Param::Vol, 40)], note), note_hz(note as f32));
                let drawn = filter_gain(four, kind as f32, 70.0, 0.0, note_hz(note as f32));
                assert!((heard - drawn).abs() < 0.06, "{four} {kind} {note}: {heard} {drawn}");
            }
        }
    }

    #[test]
    fn the_amp_falls_in_the_time_of_a_digitone() {
        // DEC 32 son 1,01 s hasta -60 dB: a los 0,5 s, unos 30 menos.
        let x = render(&mut voice(&[(Param::Dec, 32), (Param::Sus, 0)], 69, u32::MAX), 48_000);
        let db = |at: usize| 20.0 * (rms(&x[at..at + 480]) / rms(&x[480..960])).log10();
        assert!((db(24_480) + 29.6).abs() < 1.5, "{}", db(24_480));
        // Y entre dos medidas, sin saltos ni vueltas atrás.
        for list in [AMP_ATTACK, AMP_DECAY, FILTER_ATTACK, FILTER_DECAY, OP_ATTACK, OP_DECAY] {
            assert!((0..127).all(|v| time_of(list, v as f32) < time_of(list, v as f32 + 1.0)));
        }
        assert_eq!(delay_secs(32.0, 120.0), 0.5);
        assert!((fade_secs(-48.0) - 12.43).abs() < 0.1);
    }

    #[test]
    fn a_held_ahd_lasts_what_its_hold_says() {
        let alive = |hold: u8| {
            let mut v = voice(&[(Param::Mode, 1), (Param::Hold, hold), (Param::Dec, 7)], 60, 12_000);
            render(&mut v, 11_000);
            let during = v.active;
            render(&mut v, 24_000);
            (during, v.active)
        };
        assert_eq!(alive(HOLD_NOTE), (true, false));
        assert_eq!(alive(40), (false, false), "termina antes que la nota");
    }

    #[test]
    fn a_glide_goes_from_one_note_to_the_other() {
        let mut v = Voice::default();
        let on = NoteOn { glide_from: Some(57.0), ..NoteOn::new(0, 69, 1.0, u32::MAX) };
        v.start(&on, &patch(&[(Param::Ptim, 90)]), &EMPTY_LOCKS, &[Lfo::new(7); LFOS], None, SR);
        render(&mut v, 4800);
        assert!(v.current_pitch() > 57.5 && v.current_pitch() < 68.0, "{}", v.current_pitch());
        render(&mut v, 96_000);
        assert_eq!(v.current_pitch(), 69.0);
    }

    #[test]
    fn an_lfo_moves_its_target_and_lets_it_go() {
        // Una cuadrada sobre el volumen: medio ciclo suena y medio no.
        let set = [(Param::Dst1, Param::Vol as u8 + 1), (Param::Wav1, 2), (Param::Mod1, 1), (Param::Dep1, 0), (Param::Spd1, 96), (Param::Mul1, 4)];
        let x = render(&mut voice(&set, 60, u32::MAX), 24_000);
        // SPD 32 × 16 a 120 BPM: una vuelta por negra (24000 muestras).
        assert!(rms(&x[2_000..11_000]) < 1e-3, "{}", rms(&x[2_000..11_000]));
        assert!(rms(&x[13_000..23_000]) > 0.3);
    }

    #[test]
    fn a_free_lfo_does_not_fade() {
        let level = |mode| {
            let set = [(Param::Dst1, Param::Vol as u8 + 1), (Param::Wav1, 2), (Param::Mod1, mode), (Param::Dep1, 0), (Param::Spd1, 65), (Param::Mul1, 0), (Param::Fad1, 65)];
            rms(&render(&mut voice(&set, 60, u32::MAX), 24_000)[12_000..])
        };
        assert!(level(0) < 1e-3 && level(1) > 0.3, "{} {}", level(0), level(1));
    }

    #[test]
    fn a_one_shot_lfo_stops_where_its_wave_ends() {
        let mut l = Lfo::new(3);
        for _ in 0..100 {
            l.advance(1.0, 0.0301);
        }
        assert_eq!(l.shape(5, 0.0, 3), 1.0);
        assert_eq!(l.shape(5, 0.0, 4), 0.5);
        assert!(l.shape(5, 0.0, 0) < 0.1);
    }

    #[test]
    fn killing_a_voice_leaves_no_click() {
        let mut v = voice(&[], 45, u32::MAX);
        let mut x = render(&mut v, 4800);
        v.kill();
        x.extend(render(&mut v, 480));
        assert!(!v.active);
        let jump = x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(jump < 0.03, "salto de {jump}");
    }

    #[test]
    fn detune_at_the_top_lands_on_just_intervals() {
        assert_eq!(detune(0.0), (0.0, 0.0));
        assert_eq!(detune(127.0), (0.5, 0.75));
        let (a, b) = detune(126.5);
        assert!((a - 0.45).abs() < 1e-3 && (b - 0.725).abs() < 1e-3);
        let all: Vec<_> = (0..=127).map(|v| detune(v as f32)).collect();
        assert!(all.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
    }

    #[test]
    fn pan_and_unison_spread_move_the_sound_to_a_side() {
        let [l, r] = stereo(&mut voice(&[(Param::Pan, 127)], 60, u32::MAX), 9600);
        assert!(rms(&l) < 1e-4 && rms(&r) > 0.3);
    }
}
