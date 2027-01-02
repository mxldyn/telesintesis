//! Piezas de una voz que comparten las máquinas que sintetizan: tiempos,
//! envolventes, filtros, LFO y saturación. Nada de esto pide memoria: se usa en
//! el hilo de audio.

use std::f32::consts::PI;
use std::sync::OnceLock;

/// Muestras de un bloque de control: lo lento (envolventes, LFO,
/// coeficientes) se calcula una vez por bloque.
pub const CONTROL: usize = 16;
/// MULT: doce factores con el tempo del host y los mismos doce a 120 BPM.
pub const LFO_MULTS: u8 = 24;

/// Segundos de una perilla de tiempo: 1 ms a `max`, exponencial.
pub fn env_secs(v: f32, max: f32) -> f32 {
    0.001 * (max * 1000.0).powf(v / 127.0)
}

/// Los tiempos de un Digitone: (valor, segundos). Elektron no los publica: los
/// del volumen son las mediciones que trae ChoralRoot FM-1 (GPL-3,
/// `tools/digitone`); los del filtro y los operadores, nuestras, grabando un
/// aparato con una nota por valor.
pub type Times = &'static [(f32, f32)];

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

/// Entre dos medidas, una recta con los dos ejes en logaritmo: son potencias.
pub fn time_of(list: Times, v: f32) -> f32 {
    let i = list.iter().position(|p| p.0 >= v).unwrap_or(list.len() - 1).max(1);
    let (a, b) = (list[i - 1], list[i]);
    let x = ((v + 1.0) / (a.0 + 1.0)).ln() / ((b.0 + 1.0) / (a.0 + 1.0)).ln();
    a.1 * (b.1 / a.1).powf(x.clamp(0.0, 1.0))
}

/// Una caída que en 127 no cae: se queda.
pub fn decay_of(list: Times, v: f32) -> f32 {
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

pub fn note_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

pub fn lfo_hz(speed: f32, mult: f32, tempo: f64) -> f32 {
    let m = (mult.round() as u8).min(LFO_MULTS - 1);
    let bpm = if m < 12 { tempo as f32 } else { 120.0 };
    (speed - 64.0) * (1u32 << (m % 12)) as f32 / 512.0 * bpm / 60.0
}

/// Puntos de cada curva de OVER, de 0 a 1.
pub const BEND: usize = 128;

/// Las curvas de OVER, una por valor. Medidas: con poco doblan de a poco
/// desde el principio y con mucho son casi una tangente hiperbólica. La mezcla
/// de los operadores, que es lo que les entra, no pasa de 1.
pub fn bends() -> &'static [[f32; BEND + 1]; 128] {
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
    pub phase: f32,
    pub lap: i32,
    pub last: f32,
    pub next: f32,
    pub held: f32,
    pub secs: f32,
    pub seed: u32,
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
    pub fn fade(&self, v: f32) -> f32 {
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
pub enum Stage {
    Delay,
    Attack,
    Hold,
    Decay,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum HoldFor {
    #[default]
    None,
    Secs(f32),
    /// Lo que dura la nota.
    Gate,
}

/// Los tiempos (en segundos) y niveles de una envolvente.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shape {
    pub delay: f32,
    pub attack: f32,
    pub hold: HoldFor,
    pub decay: f32,
    pub end: f32,
    /// `None` = no hace caso al final de la nota.
    pub release: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Env {
    pub level: f32,
    pub stage: Stage,
    pub secs: f32,
}

impl Env {
    pub const IDLE: Env = Env { level: 0.0, stage: Stage::Release, secs: 0.0 };

    pub fn start(&mut self, reset: bool) {
        *self = Env { level: if reset { 0.0 } else { self.level }, stage: Stage::Delay, secs: 0.0 };
    }

    /// Avanza `secs` y devuelve el nivel.
    pub fn step(&mut self, secs: f32, s: &Shape, gate: bool) -> f32 {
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
    pub fn finished(&self, s: &Shape) -> bool {
        self.level < 1e-4 && (self.stage == Stage::Release || (self.stage == Stage::Decay && s.end <= 0.0))
    }
}

// ---------- filtros ----------

#[derive(Clone, Copy, Default, Debug)]
pub struct Svf {
    pub ic1: f32,
    pub ic2: f32,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Coefs {
    pub a1: f32,
    pub a2: f32,
    pub a3: f32,
    pub k: f32,
}

impl Coefs {
    pub fn new(hz: f32, k: f32, sr: f32) -> Self {
        let g = (PI * hz.clamp(16.0, sr * 0.45) / sr).tan();
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a1, a2: g * a1, a3: g * g * a1, k }
    }
}

impl Svf {
    /// (pasabajos, pasabanda, pasaaltos)
    #[inline]
    pub fn tick(&mut self, x: f32, c: &Coefs) -> (f32, f32, f32) {
        let v3 = x - self.ic2;
        let v1 = c.a1 * self.ic1 + c.a2 * v3;
        let v2 = self.ic2 + c.a2 * self.ic1 + c.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, x - c.k * v1 - v2)
    }
}

/// De `from` a `to` en `n` muestras; la última ya es `to`.
#[inline]
pub fn ramp(from: f32, to: f32, n: usize) -> impl Iterator<Item = f32> {
    let step = (to - from) / n as f32;
    (1..=CONTROL).map(move |i| from + step * i as f32)
}
