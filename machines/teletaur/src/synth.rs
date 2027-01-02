//! Voz monofónica de bajo: dos osciladores (sierra ↔ cuadrada) con PolyBLEP,
//! suboscilador, ruido y una entrada de afuera; filtro escalera de 24 o 12 dB
//! con saturación a la entrada, dos envolventes, LFO y glide.
//!
//! Al redisparar, las envolventes arrancan desde su valor actual (como un
//! sintetizador analógico): no hay clic aunque la nota anterior siga sonando.

use crate::model::*;
use std::f32::consts::TAU;

/// Bloque de control: corte, LFO y tonos se recalculan cada tantas muestras.
const CONTROL: u32 = 8;

pub fn env_secs(v: f32, max: f32) -> f32 {
    0.001 * (max / 0.001).powf(v / 127.0)
}

pub fn lfo_hz(v: f32) -> f32 {
    0.05 * 400f32.powf(v / 127.0)
}

pub fn cutoff_hz(v: f32) -> f32 {
    20.0 * 1000f32.powf(v / 127.0)
}

/// Cuántas octavas mueve al corte la envolvente, entera.
pub fn env_octaves(v: u8) -> f32 {
    (v as f32 - 64.0) / 63.0 * 6.0
}

/// La realimentación de la escalera: cerca de 4 empieza a silbar sola.
pub fn feedback(reso: u8) -> f32 {
    reso as f32 / 127.0 * 4.2
}

/// Cuánto deja pasar el filtro a `hz`, con el corte en `cut`: para dibujarlo.
pub fn filter_gain(two_poles: bool, reso: u8, cut: f32, hz: f32) -> f32 {
    let (k, w) = (feedback(reso).min(3.9), hz / cut);
    let mul = |a: (f32, f32), b: (f32, f32)| (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0);
    let two = mul((1.0, w), (1.0, w));
    let four = mul(two, two);
    let size = |c: (f32, f32)| (c.0 * c.0 + c.1 * c.1).sqrt();
    (1.0 + k * 0.35) * if two_poles { size(two) } else { 1.0 } / size((four.0 + k, four.1))
}

fn note_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

fn coef(secs: f32, sr: f32) -> f32 {
    (-4.6 / (secs.max(1e-4) * sr)).exp()
}

/// tanh racional: exacta en los extremos (±1) y barata.
#[inline]
fn soft(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// Corrección PolyBLEP para una discontinuidad en la fase `t` (ciclos).
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

/// Sierra y cuadrada sin aliasing audible, mezcladas por `shape` (0..1).
#[inline]
fn osc(phase: f32, dt: f32, shape: f32) -> f32 {
    let saw = 2.0 * phase - 1.0 - blep(phase, dt);
    let mut sq = if phase < 0.5 { 1.0 } else { -1.0 };
    sq += blep(phase, dt) - blep((phase + 0.5).fract(), dt);
    saw + (sq - saw) * shape
}

/// La misma onda sin corregir: para dibujarla y para el hard sync.
#[inline]
pub fn plain_osc(phase: f32, shape: f32) -> f32 {
    let saw = 2.0 * phase - 1.0;
    let sq = if phase < 0.5 { 1.0 } else { -1.0 };
    saw + (sq - saw) * shape
}

/// El oscilador 2 cuando el 1 lo hace volver a empezar. Un salto puede caer en
/// cualquier lugar entre dos muestras y hay que corregir también la de antes:
/// sale una muestra más tarde.
#[derive(Clone, Copy, Default)]
struct Synced {
    held: f32,
}

impl Synced {
    /// `reset`: hace cuánto (en muestras, 0..1) dio la vuelta el 1.
    #[inline]
    fn tick(&mut self, phase: &mut f32, dt: f32, shape: f32, reset: Option<f32>) -> f32 {
        let (mut before, mut after) = (0.0, 0.0);
        // Un salto de alto `jump` que pasó hace `t` de muestra.
        let mut jump = |jump: f32, t: f32| {
            before += jump * t * t * 0.5;
            after -= jump * (1.0 - t) * (1.0 - t) * 0.5;
        };
        let advance = |from: f32, by: f32, left: f32, jump: &mut dyn FnMut(f32, f32)| {
            // `left`: cuánto falta de la muestra al terminar este tramo.
            let to = from + by;
            if from < 0.5 && to >= 0.5 {
                jump(-2.0 * shape, left + (to - 0.5) / dt);
            }
            if to >= 1.0 {
                jump(-2.0 * (1.0 - shape) + 2.0 * shape, left + (to - 1.0) / dt);
            }
            to.fract()
        };
        *phase = match reset {
            None => advance(*phase, dt, 0.0, &mut jump),
            Some(t) => {
                let at = advance(*phase, dt * (1.0 - t), t, &mut jump);
                jump(plain_osc(0.0, shape) - plain_osc(at, shape), t);
                dt * t
            }
        };
        let out = self.held + before;
        self.held = plain_osc(*phase, shape) + after;
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Attack,
    Decay,
    Release,
    Off,
}

#[derive(Clone, Copy)]
struct Env {
    stage: Stage,
    value: f32,
    atk_step: f32,
    dec_coef: f32,
    sus: f32,
    rel_coef: f32,
}

impl Env {
    const OFF: Env = Env { stage: Stage::Off, value: 0.0, atk_step: 1.0, dec_coef: 0.0, sus: 0.0, rel_coef: 0.0 };

    fn set(&mut self, [a, d, s, r]: [u8; 4], sr: f32) {
        self.atk_step = 1.0 / (env_secs(a as f32, 4.0) * sr);
        self.dec_coef = coef(env_secs(d as f32, 8.0), sr);
        self.sus = s as f32 / 127.0;
        self.rel_coef = coef(env_secs(r as f32, 8.0), sr);
    }

    fn trigger(&mut self, zero: bool) {
        self.stage = Stage::Attack;
        if zero {
            self.value = 0.0;
        }
    }

    fn release(&mut self) {
        if self.stage != Stage::Off {
            self.stage = Stage::Release;
        }
    }

    #[inline]
    fn tick(&mut self) -> f32 {
        match self.stage {
            Stage::Attack => {
                self.value += self.atk_step;
                if self.value >= 1.0 {
                    self.value = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => self.value = self.sus + (self.value - self.sus) * self.dec_coef,
            Stage::Release => {
                self.value *= self.rel_coef;
                if self.value < 1e-5 {
                    self.value = 0.0;
                    self.stage = Stage::Off;
                }
            }
            Stage::Off => {}
        }
        self.value
    }
}

/// Lo que dispara una nota.
#[derive(Clone, Copy, Debug)]
pub struct NoteOn {
    pub note: u8,
    /// 0..1
    pub velocity: f32,
    /// Cuánto acento lleva: 0 = ninguno, 1 = el de siempre.
    pub accent: f32,
    /// Ligada a la anterior: el tono se desliza.
    pub legato: bool,
    /// Muestras hasta soltar (`u32::MAX` = hasta que la suelten o la próxima nota).
    pub gate: u32,
}

/// Lo que la voz necesita saber de cada tramo.
pub struct Block<'a> {
    pub tempo: f32,
    /// La negra en la que empieza el tramo y las que avanza cada muestra. Sin
    /// transporte, el LFO al tempo anda solo.
    pub beat: Option<(f64, f64)>,
    /// La entrada de afuera, del largo del tramo. Vacía = no hay.
    pub ext: &'a [f32],
}

impl Block<'_> {
    pub const FREE: Block<'static> = Block { tempo: 120.0, beat: None, ext: &[] };
}

pub struct Mono {
    sr: f32,
    /// La afinación del proyecto, respecto de 440 Hz.
    tuning: f32,
    /// El sonido con lo que fija el paso, y eso que fija.
    v: Values,
    locks: Values,
    note: f32,
    target: f32,
    /// Semitonos por bloque de control (0 = ya llegó), o lo que queda de la
    /// distancia en el exponencial.
    glide: f32,
    linear: bool,
    phase: [f32; 3],
    /// Lo que avanza cada oscilador por muestra.
    dt: [f32; 3],
    synced: Synced,
    /// La fase del 1 dio la vuelta hace esta fracción de muestra.
    wrapped: Option<f32>,
    aenv: Env,
    fenv: Env,
    /// Lo que le queda por apagar a la nota que una desde cero cortó.
    tail: f32,
    stage_y: [f32; 4],
    g: f32,
    k: f32,
    lfo_phase: f32,
    lfo_hold: f32,
    /// Lo que corre el LFO al tono, en semitonos.
    sway: f32,
    /// -1..1
    bend: f32,
    rng: u32,
    counter: u32,
    gate: u32,
    velocity: f32,
    /// El acento de la nota y el que suena, que lo alcanza de a poco.
    accent: (f32, f32),
    /// El corte y el volumen que suenan: siguen a sus perillas sin escalones.
    freq: f32,
    vol: f32,
}

/// Glide mínimo de un slide, en segundos.
const SLIDE_SECS: f32 = 0.06;
/// Lo que tarda en apagarse lo que corta una envolvente desde cero.
const TAIL_SECS: f32 = 0.004;

impl Mono {
    pub fn new(sr: f32) -> Self {
        let v = default_patch();
        Self {
            sr,
            tuning: 1.0,
            v,
            locks: EMPTY_LOCKS,
            note: 36.0,
            target: 36.0,
            glide: 0.0,
            linear: false,
            phase: [0.0; 3],
            dt: [0.0; 3],
            synced: Synced::default(),
            wrapped: None,
            aenv: Env::OFF,
            fenv: Env::OFF,
            tail: 0.0,
            stage_y: [0.0; 4],
            g: 0.0,
            k: 0.0,
            lfo_phase: 0.0,
            lfo_hold: 0.0,
            sway: 0.0,
            bend: 0.0,
            rng: 0x2545_f491,
            counter: 0,
            gate: 0,
            velocity: 1.0,
            accent: (0.0, 0.0),
            freq: v[Param::Freq as usize] as f32,
            vol: 0.0,
        }
    }

    /// A cuántos Hz va el la de referencia.
    pub fn tune(&mut self, a4: f32) {
        self.tuning = a4 / 440.0;
    }

    /// La rueda de pitch bend, de -1 a 1.
    pub fn set_bend(&mut self, x: f32) {
        self.bend = x.clamp(-1.0, 1.0);
    }

    pub fn is_sounding(&self) -> bool {
        self.aenv.stage != Stage::Off
    }

    pub fn is_gate_on(&self) -> bool {
        self.gate > 0 && matches!(self.aenv.stage, Stage::Attack | Stage::Decay)
    }

    pub fn current_note(&self) -> u8 {
        self.target as u8
    }

    /// El corte que se oye ahora, en Hz.
    pub fn cutoff_now(&self) -> f32 {
        -(1.0 - self.g).ln() * self.sr / TAU
    }

    fn p(&self, p: Param) -> u8 {
        self.v[p as usize]
    }

    fn n(&self, p: Param) -> f32 {
        self.v[p as usize] as f32 / 127.0
    }

    fn take(&mut self, values: &Values, locks: &Values) {
        self.locks = *locks;
        self.v = std::array::from_fn(|i| if locks[i] == NO_LOCK { values[i] } else { locks[i] });
        let env = |ps: [Param; 4]| ps.map(|p| self.v[p as usize]);
        let (a, f) = (env([Param::Atk, Param::Dec, Param::Sus, Param::Rel]), env([Param::Fatk, Param::Fdec, Param::Fsus, Param::Frel]));
        self.aenv.set(a, self.sr);
        self.fenv.set(f, self.sr);
    }

    /// Las perillas se movieron con la nota sonando: lo que fija su paso queda.
    pub fn follow(&mut self, values: &Values) {
        let locks = self.locks;
        self.take(values, &locks);
    }

    /// Un paso que sólo cambia valores.
    pub fn lock(&mut self, values: &Values, locks: &Values) {
        self.take(values, locks);
    }

    pub fn note_on(&mut self, on: NoteOn, values: &Values, locks: &Values) {
        self.take(values, locks);
        let sounding = self.is_sounding();
        self.target = on.note as f32 + (self.p(Param::Oct) as f32 - 2.0) * 12.0;
        let wanted = self.p(Param::Glid) > 0 && (on.legato || self.p(Param::Gleg) == 0);
        let secs = if wanted { env_secs(self.p(Param::Glid) as f32, 2.0) } else { 0.0 };
        let secs = if on.legato { secs.max(SLIDE_SECS) } else { secs };
        if secs > 0.0 && sounding {
            let blocks = (secs * self.sr / CONTROL as f32).max(1.0);
            self.linear = self.p(Param::Gtyp) != 2;
            self.glide = match self.p(Param::Gtyp) {
                // El tiempo de la perilla es el de una octava.
                0 => 12.0 / blocks,
                1 => ((self.target - self.note).abs() / blocks).max(1e-4),
                _ => coef(secs, self.sr).powi(CONTROL as i32),
            };
        } else {
            self.glide = 0.0;
            self.linear = false;
            self.note = self.target;
        }
        let tied = on.legato && sounding;
        self.accent.0 = on.accent;
        if !tied {
            self.velocity = on.velocity;
            self.accent.1 = on.accent;
            (self.freq, self.vol) = (self.p(Param::Freq) as f32, self.volume());
            if self.p(Param::Nsyn) != 0 {
                self.phase = [0.0; 3];
            }
            if self.p(Param::Lkey) != 0 {
                self.lfo_phase = 0.0;
                if self.p(Param::Wave) == LFO_SAMPLE {
                    self.lfo_hold = self.random();
                }
            }
        }
        self.pitches();
        let trigger = self.p(Param::Trig);
        if !tied || trigger != 0 {
            let zero = trigger == 2;
            if zero {
                self.tail += self.aenv.value;
            }
            self.aenv.trigger(zero);
            self.fenv.trigger(zero);
        }
        self.gate = on.gate;
    }

    pub fn release(&mut self) {
        self.gate = 0;
        self.aenv.release();
        self.fenv.release();
    }

    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1 << 23) as f32 - 1.0
    }

    fn volume(&self) -> f32 {
        let s = self.p(Param::Vvel) as f32 / 100.0;
        self.n(Param::Vol) * self.n(Param::Vol) * (1.0 - s + s * self.velocity)
    }

    /// Avanza el LFO `frames` muestras.
    fn advance_lfo(&mut self, frames: u32, tempo: f32, beat: Option<f64>) {
        let synced = self.p(Param::Lsyn) != 0;
        let div = division(self.p(Param::Rate)).1;
        let next = match beat {
            // Con el transporte, siempre en el mismo lugar del compás.
            Some(b) if synced && self.p(Param::Lkey) == 0 => (b / div as f64).fract() as f32,
            _ => {
                let hz = if synced { tempo / 60.0 / div } else { lfo_hz(self.p(Param::Rate) as f32) };
                (self.lfo_phase + hz * frames as f32 / self.sr).fract()
            }
        };
        if next < self.lfo_phase && self.p(Param::Wave) == LFO_SAMPLE {
            self.lfo_hold = self.random();
        }
        self.lfo_phase = next;
    }

    /// Lo que avanza cada oscilador, con el bend y el vibrato de ahora.
    fn pitches(&mut self) {
        let bend = self.bend * self.p(if self.bend < 0.0 { Param::Bndd } else { Param::Bndu }) as f32;
        let sway = self.sway;
        let base = self.note + bend;
        let detune = self.p(Param::Tun2) as f32 - TUNE_MAX as f32 + (self.p(Param::Fin2) as f32 - 64.0) / 63.0 * 0.5;
        let hz = |note: f32| (note_hz(note) * self.tuning / self.sr).min(0.45);
        let first = hz(if self.p(Param::Lvc2) != 0 { base } else { base + sway });
        self.dt = [first, hz(base + sway + detune), first * if self.p(Param::Subo) == 0 { 0.5 } else { 0.25 }];
    }

    /// Bloque de control: tono, LFO y coeficientes del filtro.
    fn control(&mut self, tempo: f32, beat: Option<f64>) {
        self.advance_lfo(CONTROL, tempo, beat);
        let ph = self.lfo_phase;
        let lfo = match self.p(Param::Wave) {
            0 => 1.0 - 4.0 * (ph - 0.5).abs(),
            1 => if ph < 0.5 { 1.0 } else { -1.0 },
            2 => 1.0 - 2.0 * ph,
            3 => 2.0 * ph - 1.0,
            LFO_SAMPLE => self.lfo_hold,
            _ => self.fenv.value,
        };
        let near = |now: f32, to: f32| if (to - now).abs() < 1e-3 { to } else { now + (to - now) * 0.05 };
        self.freq = near(self.freq, self.p(Param::Freq) as f32);
        self.vol += (self.volume() - self.vol) * 0.05;
        self.accent.1 = near(self.accent.1, self.accent.0);

        let away = self.target - self.note;
        self.note = if self.linear {
            if away.abs() <= self.glide { self.target } else { self.note + self.glide.copysign(away) }
        } else {
            self.target - away * self.glide
        };
        self.sway = lfo * self.n(Param::Lpit) * self.n(Param::Lpit) * 12.0;
        self.pitches();

        let s = self.p(Param::Fvel) as f32 / 100.0;
        let env = env_octaves(self.p(Param::Fenv)) * (1.0 - s + s * self.velocity) * (1.0 + 0.5 * self.accent.1);
        let octaves = self.fenv.value * env + self.n(Param::Ktrk) * (self.note - 48.0) / 12.0 + lfo * self.n(Param::Lflt) * 3.0;
        let hz = (cutoff_hz(self.freq) * 2f32.powf(octaves)).clamp(20.0, self.sr * 0.42);
        self.g = 1.0 - (-TAU * hz / self.sr).exp();
        self.k = feedback(self.p(Param::Reso));
    }

    /// Suma la voz (mono, centrada) en `l` y `r`.
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32], b: &Block) {
        if !self.is_sounding() {
            // El LFO anda siempre: su lugar no depende de si algo suena.
            self.advance_lfo(l.len() as u32, b.tempo, b.beat.map(|(at, per)| at + per * l.len() as f64));
            return;
        }
        let [shape1, shape2] = [Param::Wav1, Param::Wav2].map(|p| self.n(p));
        let [vco1, vco2, sub, noise, ext] = [Param::Vco1, Param::Vco2, Param::Sub, Param::Nois, Param::Ext].map(|p| self.n(p));
        let fdrive = 1.0 + self.n(Param::Fdrv) * 4.0;
        let out_drive = 1.0 + self.n(Param::Drv) * 6.0;
        let out_norm = 1.0 / soft(out_drive.min(3.0)).max(0.1);
        let (sine, sync, two_poles) = (self.p(Param::Subw) == 0, self.p(Param::Hsyn) != 0, self.p(Param::Pole) != 0);
        let tail = coef(TAIL_SECS, self.sr);
        let frames = l.len();

        for (i, (ol, or)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
            if self.gate != u32::MAX && self.gate > 0 {
                self.gate -= 1;
                if self.gate == 0 {
                    self.aenv.release();
                    self.fenv.release();
                }
            }
            if self.counter == 0 {
                self.control(b.tempo, b.beat.map(|(at, per)| at + per * i as f64));
            }
            self.counter = (self.counter + 1) % CONTROL;

            let [f1, f2, fs] = self.dt;
            let o1 = osc(self.phase[0], f1, shape1);
            let o2 = if sync { self.synced.tick(&mut self.phase[1], f2, shape2, self.wrapped.take()) } else { osc(self.phase[1], f2, shape2) };
            let s = if sine { (self.phase[2] * TAU).sin() } else { osc(self.phase[2], fs, 1.0) };
            let next = self.phase[0] + f1;
            if next >= 1.0 {
                self.wrapped = Some(((next - 1.0) / f1).clamp(0.0, 1.0));
            }
            self.phase[0] = next.fract();
            if !sync {
                self.phase[1] = (self.phase[1] + f2).fract();
            }
            self.phase[2] = (self.phase[2] + fs).fract();
            let mut x = o1 * vco1 + o2 * vco2 + s * sub * 0.8;
            if noise > 0.0 {
                x += self.random() * noise * 0.8;
            }
            if ext > 0.0
                && let Some(e) = b.ext.get(i)
            {
                x += e * ext * 2.0;
            }

            // Escalera de 4 polos: saturación a la entrada, realimentación
            // desde la salida (resonancia; ~4 = auto-oscilación).
            let u = soft(x * 0.5 * fdrive - self.k * self.stage_y[3]);
            self.stage_y[0] += self.g * (u - self.stage_y[0]);
            self.stage_y[1] += self.g * (self.stage_y[0] - self.stage_y[1]);
            self.stage_y[2] += self.g * (self.stage_y[1] - self.stage_y[2]);
            self.stage_y[3] += self.g * (self.stage_y[2] - self.stage_y[3]);
            // La resonancia se come graves: se compensa un poco.
            let y = self.stage_y[if two_poles { 1 } else { 3 }] * (1.0 + self.k * 0.35);

            self.fenv.tick();
            self.tail *= tail;
            let amp = self.aenv.tick() + self.tail;
            let out = soft(y * out_drive) * out_norm * amp * self.vol * (1.0 + 0.35 * self.accent.1);
            *ol += out;
            *or += out;
            // Se apaga en su muestra y no al final del bloque: los osciladores
            // quedan en el mismo lugar con cualquier tamaño de bloque.
            if !self.is_sounding() {
                let left = frames - i - 1;
                self.advance_lfo(left as u32, b.tempo, b.beat.map(|(at, per)| at + per * frames as f64));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(m: &mut Mono, frames: usize) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        m.render(&mut l, &mut r, &Block::FREE);
        l
    }

    fn on(note: u8) -> NoteOn {
        NoteOn { note, velocity: 1.0, accent: 0.0, legato: false, gate: u32::MAX }
    }

    fn with(set: &[(Param, u8)]) -> Values {
        let mut v = default_patch();
        for &(p, x) in set {
            v[p as usize] = x;
        }
        v
    }

    /// Un oscilador solo, con el filtro abierto.
    fn open(more: &[(Param, u8)]) -> Values {
        use Param::*;
        let mut v = with(&[(Freq, 127), (Fenv, 64), (Ktrk, 0), (Vco1, 127), (Vco2, 0), (Sub, 0), (Reso, 0), (Wav1, 127), (Sus, 127), (Drv, 0), (Fdrv, 0)]);
        for &(p, x) in more {
            v[p as usize] = x;
        }
        v
    }

    fn start(v: &Values, note: u8) -> Mono {
        let mut m = Mono::new(48_000.0);
        m.note_on(on(note), v, &EMPTY_LOCKS);
        m
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn pitch(x: &[f32]) -> f32 {
        x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 * 48_000.0 / x.len() as f32
    }

    /// Cuánto hay en una frecuencia.
    fn level_at(x: &[f32], hz: f32) -> f32 {
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let w = i as f64 * hz as f64 / 48_000.0 * std::f64::consts::TAU;
            a += *v as f64 * w.cos();
            b += *v as f64 * w.sin();
        }
        (2.0 * (a * a + b * b).sqrt() / x.len() as f64) as f32
    }

    #[test]
    fn open_filter_plays_the_note_frequency() {
        let mut m = start(&open(&[]), 45);
        assert!((pitch(&render(&mut m, 48_000)) - 110.0).abs() < 2.0);
        // Con el la en 480 Hz, la misma nota es un la de 120.
        m.tune(480.0);
        assert!((pitch(&render(&mut m, 48_000)) - 120.0).abs() < 2.0);
    }

    #[test]
    fn the_sub_goes_one_or_two_octaves_below_and_the_octave_moves_everything() {
        use Param::*;
        for (set, hz) in [(vec![(Vco1, 0), (Sub, 127)], 55.0), (vec![(Vco1, 0), (Sub, 127), (Subo, 1), (Subw, 0)], 27.5), (vec![(Oct, 3)], 220.0)] {
            let out = render(&mut start(&open(&set), 45), 96_000);
            assert!((pitch(&out[9600..]) - hz).abs() < 1.5, "{set:?}: {}", pitch(&out[9600..]));
        }
    }

    #[test]
    fn stays_bounded_at_full_resonance_and_drive() {
        use Param::*;
        for extra in [vec![], vec![(Hsyn, 1), (Tun2, 41), (Nois, 127)], vec![(Pole, 1), (Trig, 2)]] {
            let mut v = with(&[(Reso, 127), (Fdrv, 127), (Drv, 127), (Freq, 127), (Fenv, 127), (Lflt, 127), (Lpit, 127), (Ktrk, 254)]);
            extra.iter().for_each(|&(p, x)| v[p as usize] = x);
            let mut m = Mono::new(48_000.0);
            for note in [0u8, 24, 36, 60, 96, 127] {
                m.note_on(NoteOn { accent: 1.27, ..on(note) }, &v, &EMPTY_LOCKS);
                let out = render(&mut m, 12_000);
                assert!(out.iter().all(|x| x.is_finite() && x.abs() < 2.2), "nota {note}");
            }
        }
    }

    #[test]
    fn slide_glides_without_retriggering() {
        for kind in 0..3 {
            let v = with(&[(Param::Sus, 127), (Param::Gtyp, kind)]);
            let mut m = start(&v, 36);
            render(&mut m, 4800);
            let before = m.aenv.value;
            m.note_on(NoteOn { legato: true, ..on(48) }, &v, &EMPTY_LOCKS);
            assert_eq!(m.aenv.stage, Stage::Decay, "redisparó la envolvente");
            assert!(m.aenv.value >= before * 0.99);
            render(&mut m, 480);
            assert!(m.note > 36.5 && m.note < 47.9, "{kind}: no se deslizó: {}", m.note);
            render(&mut m, 4800);
            assert!((m.note - 48.0).abs() < 0.05, "{kind}: no llegó: {}", m.note);
        }
    }

    #[test]
    fn a_constant_rate_takes_longer_for_a_wider_jump_and_a_constant_time_does_not() {
        let took = |kind: u8, to: u8| {
            let v = with(&[(Param::Glid, 80), (Param::Gtyp, kind), (Param::Gleg, 0), (Param::Sus, 127)]);
            let mut m = start(&v, 36);
            render(&mut m, 480);
            m.note_on(on(to), &v, &EMPTY_LOCKS);
            (1..).find(|_| { render(&mut m, 48); (m.note - to as f32).abs() < 0.01 }).unwrap() as f32
        };
        assert!((took(0, 60) / took(0, 48) - 2.0).abs() < 0.1);
        assert!((took(1, 60) / took(1, 48) - 1.0).abs() < 0.05);
    }

    #[test]
    fn glide_only_with_legato_leaves_loose_notes_alone() {
        let v = with(&[(Param::Glid, 90), (Param::Gleg, 1)]);
        let mut m = start(&v, 36);
        render(&mut m, 480);
        m.note_on(on(48), &v, &EMPTY_LOCKS);
        assert_eq!(m.note, 48.0);
    }

    #[test]
    fn each_retriggers_a_tied_note_and_reset_starts_it_from_nothing_without_a_click() {
        for (kind, from) in [(1, 0.5), (2, 0.0)] {
            let v = with(&[(Param::Atk, 60), (Param::Trig, kind), (Param::Sus, 127), (Param::Vco1, 0), (Param::Vco2, 0), (Param::Sub, 127), (Param::Subw, 0)]);
            let mut m = start(&v, 36);
            let first = render(&mut m, 24_000);
            m.note_on(NoteOn { legato: true, ..on(36) }, &v, &EMPTY_LOCKS);
            assert!(m.aenv.stage == Stage::Attack && m.aenv.value >= from && (kind == 1 || m.aenv.value == 0.0));
            let next = render(&mut m, 240);
            assert!((next[0] - first[23_999]).abs() < 0.03, "{kind}: salta de {} a {}", first[23_999], next[0]);
        }
    }

    #[test]
    fn release_ends_the_voice() {
        let mut m = Mono::new(48_000.0);
        m.note_on(NoteOn { gate: 4800, ..on(36) }, &default_patch(), &EMPTY_LOCKS);
        render(&mut m, 48_000 * 4);
        assert!(!m.is_sounding());
    }

    #[test]
    fn twelve_db_lets_more_treble_through_than_twenty_four() {
        use Param::*;
        let bright = |pole: u8| {
            let out = render(&mut start(&open(&[(Freq, 60), (Pole, pole), (Wav1, 0)]), 45), 24_000);
            level_at(&out[4800..], 3300.0)
        };
        assert!(bright(1) > bright(0) * 8.0, "{} {}", bright(1), bright(0));
        // Y la curva que se dibuja dice lo mismo.
        assert!(filter_gain(true, 0, 400.0, 3300.0) > filter_gain(false, 0, 400.0, 3300.0) * 8.0);
    }

    #[test]
    fn hard_sync_keeps_the_pitch_of_the_first_and_does_not_add_what_is_not_there() {
        use Param::*;
        let v = open(&[(Vco1, 0), (Vco2, 127), (Wav2, 0), (Tun2, 31), (Fin2, 64), (Hsyn, 1)]);
        let out = render(&mut start(&v, 81), 48_000);
        let (root, harmonic) = (level_at(&out[4800..], 880.0), level_at(&out[4800..], 1760.0));
        assert!(root > 0.05 && harmonic > 0.05, "{root} {harmonic}");
        // Lo que se dobla por encima de la mitad del muestreo cae entre los armónicos.
        let between = (0..20).map(|k| level_at(&out[4800..], 440.0 + 880.0 * k as f32 + 37.0)).fold(0.0, f32::max);
        assert!(between < root * 0.03, "{between} contra {root}");
    }

    #[test]
    fn the_outside_sound_goes_through_the_filter_and_the_envelope() {
        let v = open(&[(Param::Vco1, 0), (Param::Ext, 127)]);
        let wave: Vec<f32> = (0..9600).map(|i| (i as f32 * 0.02).sin() * 0.3).collect();
        let play = |v: &Values, sounding: bool| {
            let mut m = Mono::new(48_000.0);
            if sounding {
                m.note_on(on(45), v, &EMPTY_LOCKS);
            }
            let (mut l, mut r) = (vec![0.0; 9600], vec![0.0; 9600]);
            m.render(&mut l, &mut r, &Block { ext: &wave, ..Block::FREE });
            rms(&l)
        };
        assert!(play(&v, true) > 0.05);
        assert_eq!(play(&v, false), 0.0);
        let mut closed = v;
        closed[Param::Freq as usize] = 10;
        assert!(play(&closed, true) < play(&v, true) * 0.2);
    }

    #[test]
    fn a_tempo_lfo_is_always_at_the_same_place_of_the_bar() {
        let v = with(&[(Param::Lkey, 0), (Param::Rate, 64), (Param::Wave, 3)]);
        for from in [0.0, 7.25] {
            let mut m = start(&v, 36);
            let (mut l, mut r) = (vec![0.0; 2400], vec![0.0; 2400]);
            m.render(&mut l, &mut r, &Block { beat: Some((from, 2.0 / 48_000.0)), ..Block::FREE });
            let want = (from + 2400.0 * 2.0 / 48_000.0).fract() as f32;
            assert!((m.lfo_phase - want).abs() < 0.001, "{} {want}", m.lfo_phase);
        }
    }

    #[test]
    fn an_accent_is_louder_and_brighter_and_its_amount_says_how_much() {
        let v = with(&[(Param::Freq, 40), (Param::Fenv, 90), (Param::Fsus, 127)]);
        let play = |accent: f32| {
            let mut m = Mono::new(48_000.0);
            m.note_on(NoteOn { accent, velocity: 0.8, ..on(36) }, &v, &EMPTY_LOCKS);
            let x = render(&mut m, 2400);
            // Lo que cambia de muestra a muestra: los agudos.
            (rms(&x), rms(&x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()) / rms(&x))
        };
        let (none, some, full) = (play(0.0), play(0.5), play(1.0));
        assert!(none.0 < some.0 && some.0 < full.0 && full.0 > none.0 * 1.2, "{none:?} {some:?} {full:?}");
        assert!(full.1 > none.1 * 1.2, "{none:?} {full:?}");
    }
}
