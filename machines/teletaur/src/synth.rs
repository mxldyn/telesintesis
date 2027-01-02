//! Voz monofónica de bajo: dos osciladores (sierra ↔ cuadrada) con PolyBLEP,
//! suboscilador una octava abajo, filtro escalera de 4 polos con saturación a
//! la entrada, envolventes de filtro y amplitud, LFO y glide.
//!
//! Al redisparar, las envolventes arrancan desde su valor actual (como un
//! sintetizador analógico): no hay clic aunque la nota anterior siga sonando.

use crate::model::*;
use std::f32::consts::TAU;

/// Bloque de control: corte del filtro y LFO se recalculan cada tantos samples.
const CONTROL: u32 = 8;

pub fn env_secs(v: u8, max: f32) -> f32 {
    0.001 * (max / 0.001).powf(v as f32 / 127.0)
}

pub fn lfo_hz(v: u8) -> f32 {
    0.05 * 400f32.powf(v as f32 / 127.0)
}

pub fn cutoff_hz(v: u8) -> f32 {
    20.0 * 1000f32.powf(v as f32 / 127.0)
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

    fn set(&mut self, a: u8, d: u8, s: u8, r: u8, sr: f32) {
        self.atk_step = 1.0 / (env_secs(a, 4.0) * sr);
        self.dec_coef = coef(env_secs(d, 8.0), sr);
        self.sus = s as f32 / 127.0;
        self.rel_coef = coef(env_secs(r, 8.0), sr);
    }

    fn trigger(&mut self) {
        self.stage = Stage::Attack;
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
    pub accent: bool,
    /// Ligada a la anterior: el tono se desliza y las envolventes no redisparan.
    pub legato: bool,
    /// Samples hasta soltar (`u32::MAX` = hasta note off o la próxima nota).
    pub gate: u32,
}

pub struct Mono {
    sr: f32,
    /// La afinación del proyecto, respecto de 440 Hz.
    tuning: f32,
    v: Values,
    note: f32,
    target: f32,
    glide: f32,
    phase: [f32; 3],
    aenv: Env,
    fenv: Env,
    stage_y: [f32; 4],
    g: f32,
    k: f32,
    cutoff_oct: f32,
    lfo_phase: f32,
    lfo_hold: f32,
    lfo_pitch: f32,
    rng: u32,
    counter: u32,
    gate: u32,
    velocity: f32,
    accent: bool,
}

/// Glide mínimo de un slide, en segundos.
const SLIDE_SECS: f32 = 0.06;

impl Mono {
    pub fn new(sr: f32) -> Self {
        Self {
            sr,
            tuning: 1.0,
            v: default_patch(),
            note: 36.0,
            target: 36.0,
            glide: 0.0,
            phase: [0.0; 3],
            aenv: Env::OFF,
            fenv: Env::OFF,
            stage_y: [0.0; 4],
            g: 0.0,
            k: 0.0,
            cutoff_oct: 0.0,
            lfo_phase: 0.0,
            lfo_hold: 0.0,
            lfo_pitch: 0.0,
            rng: 0x2545_f491,
            counter: 0,
            gate: 0,
            velocity: 1.0,
            accent: false,
        }
    }

    /// A cuántos Hz va el la de referencia.
    pub fn tune(&mut self, a4: f32) {
        self.tuning = a4 / 440.0;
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

    /// Toca una nota con el patch ya resuelto (locks aplicados).
    pub fn note_on(&mut self, on: NoteOn, v: &Values) {
        self.v = *v;
        let p = |q: Param| v[q as usize];
        self.aenv.set(p(Param::Atk), p(Param::Dec), p(Param::Sus), p(Param::Rel), self.sr);
        self.fenv.set(p(Param::Fatk), p(Param::Fdec), p(Param::Fsus), p(Param::Frel), self.sr);
        self.target = on.note as f32;
        let glide = if p(Param::Glid) > 0 { env_secs(p(Param::Glid), 2.0) } else { 0.0 };
        let glide = if on.legato { glide.max(SLIDE_SECS) } else { glide };
        if glide > 0.0 && self.is_sounding() {
            self.glide = coef(glide, self.sr);
        } else {
            self.glide = 0.0;
            self.note = self.target;
        }
        if !on.legato || !self.is_sounding() {
            self.aenv.trigger();
            self.fenv.trigger();
            self.velocity = on.velocity;
            self.accent = on.accent;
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

    /// Bloque de control: LFO y coeficientes del filtro.
    fn control(&mut self) {
        let v = self.v;
        let p = |q: Param| v[q as usize];
        let n = |q: Param| p(q) as f32 / 127.0;
        let dt = lfo_hz(p(Param::Rate)) * CONTROL as f32 / self.sr;
        let next = self.lfo_phase + dt;
        if next >= 1.0 && p(Param::Wave) == 3 {
            self.lfo_hold = self.random();
        }
        self.lfo_phase = next.fract();
        let ph = self.lfo_phase;
        let lfo = match p(Param::Wave) {
            1 => if ph < 0.5 { 1.0 } else { -1.0 },
            2 => 2.0 * ph - 1.0,
            3 => self.lfo_hold,
            _ => 1.0 - 4.0 * (ph - 0.5).abs(),
        };
        self.lfo_pitch = lfo * n(Param::Lpit) * n(Param::Lpit) * 12.0;
        let env_amt = (p(Param::Fenv) as f32 - 64.0) / 63.0 * 6.0 * (0.5 + 0.5 * self.velocity);
        let env_amt = if self.accent { env_amt * 1.5 } else { env_amt };
        self.cutoff_oct = self.fenv.value * env_amt
            + n(Param::Ktrk) * (self.note - 48.0) / 12.0
            + lfo * n(Param::Lflt) * 3.0;
        let hz = (cutoff_hz(p(Param::Freq)) * 2f32.powf(self.cutoff_oct)).clamp(20.0, self.sr * 0.42);
        self.g = 1.0 - (-TAU * hz / self.sr).exp();
        self.k = n(Param::Reso) * 4.2;
    }

    /// Suma la voz (mono, centrada) en `l` y `r`.
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.is_sounding() {
            return;
        }
        let v = self.v;
        let p = |q: Param| v[q as usize];
        let n = |q: Param| p(q) as f32 / 127.0;
        let (shape1, shape2, mix, sub) = (n(Param::Wav1), n(Param::Wav2), n(Param::Mix), n(Param::Sub));
        let detune = p(Param::Tun2) as f32 - 24.0 + (p(Param::Fin2) as f32 - 64.0) / 63.0 * 0.5;
        let fdrive = 1.0 + n(Param::Fdrv) * 4.0;
        let out_drive = 1.0 + n(Param::Drv) * 6.0;
        let out_norm = 1.0 / soft(out_drive.min(3.0)).max(0.1);
        let vol = n(Param::Vol) * n(Param::Vol) * (0.35 + 0.65 * self.velocity) * if self.accent { 1.35 } else { 1.0 };

        for (ol, or) in l.iter_mut().zip(r.iter_mut()) {
            if self.gate != u32::MAX && self.gate > 0 {
                self.gate -= 1;
                if self.gate == 0 {
                    self.aenv.release();
                    self.fenv.release();
                }
            }
            if self.counter == 0 {
                self.control();
            }
            self.counter = (self.counter + 1) % CONTROL;
            self.note = self.target + (self.note - self.target) * self.glide;

            let base = self.note + self.lfo_pitch;
            let f1 = note_hz(base) * self.tuning / self.sr;
            let f2 = note_hz(base + detune) * self.tuning / self.sr;
            let fs = f1 * 0.5;
            let o1 = osc(self.phase[0], f1, shape1);
            let o2 = osc(self.phase[1], f2, shape2);
            let s = osc(self.phase[2], fs, 1.0);
            self.phase[0] = (self.phase[0] + f1).fract();
            self.phase[1] = (self.phase[1] + f2).fract();
            self.phase[2] = (self.phase[2] + fs).fract();
            let x = (o1 * (1.0 - mix) + o2 * mix + s * sub * 0.8) * 0.5;

            // Escalera de 4 polos: saturación a la entrada, realimentación
            // desde la salida (resonancia; ~4 = auto-oscilación).
            let u = soft(x * fdrive - self.k * self.stage_y[3]);
            self.stage_y[0] += self.g * (u - self.stage_y[0]);
            self.stage_y[1] += self.g * (self.stage_y[0] - self.stage_y[1]);
            self.stage_y[2] += self.g * (self.stage_y[1] - self.stage_y[2]);
            self.stage_y[3] += self.g * (self.stage_y[2] - self.stage_y[3]);
            // La resonancia se come graves: se compensa un poco.
            let y = self.stage_y[3] * (1.0 + self.k * 0.35);

            self.fenv.tick();
            let amp = self.aenv.tick();
            let out = soft(y * out_drive) * out_norm * amp * vol;
            *ol += out;
            *or += out;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(m: &mut Mono, frames: usize) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        m.render(&mut l, &mut r);
        l
    }

    fn on(note: u8) -> NoteOn {
        NoteOn { note, velocity: 1.0, accent: false, legato: false, gate: u32::MAX }
    }

    #[test]
    fn open_filter_plays_the_note_frequency() {
        let mut v = default_patch();
        for (q, x) in [(Param::Freq, 127), (Param::Fenv, 64), (Param::Sub, 0), (Param::Mix, 0), (Param::Reso, 0),
                       (Param::Wav1, 127), (Param::Sus, 127), (Param::Drv, 0), (Param::Fdrv, 0)] {
            v[q as usize] = x;
        }
        let mut m = Mono::new(48_000.0);
        m.note_on(on(45), &v); // A2 = 110 Hz
        let out = render(&mut m, 48_000);
        let crossings = out[4800..].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((crossings as f32 - 110.0 * 0.9).abs() < 2.0, "{crossings}");
        // Con el la en 480 Hz, la misma nota es un la de 120.
        m.tune(480.0);
        let out = render(&mut m, 48_000);
        let crossings = out.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((crossings as f32 - 120.0).abs() < 2.0, "{crossings}");
    }

    #[test]
    fn stays_bounded_at_full_resonance_and_drive() {
        let mut v = default_patch();
        for (q, x) in [(Param::Reso, 127), (Param::Fdrv, 127), (Param::Drv, 127), (Param::Freq, 127), (Param::Fenv, 127),
                       (Param::Lflt, 127), (Param::Lpit, 127)] {
            v[q as usize] = x;
        }
        let mut m = Mono::new(48_000.0);
        for note in [24u8, 36, 60, 96] {
            m.note_on(on(note), &v);
            let out = render(&mut m, 24_000);
            assert!(out.iter().all(|x| x.is_finite() && x.abs() < 2.0), "nota {note}");
        }
    }

    #[test]
    fn slide_glides_without_retriggering() {
        // Nota ligada: la envolvente no vuelve a atacar y el tono llega a destino.
        let mut v = default_patch();
        v[Param::Sus as usize] = 127;
        let mut m = Mono::new(48_000.0);
        m.note_on(on(36), &v);
        render(&mut m, 4800);
        let before = m.aenv.value;
        m.note_on(NoteOn { legato: true, ..on(48) }, &v);
        assert_eq!(m.aenv.stage, Stage::Decay, "redisparó la envolvente");
        assert!(m.aenv.value >= before * 0.99);
        render(&mut m, 4800);
        assert!((m.note - 48.0).abs() < 0.05, "no llegó: {}", m.note);
    }

    #[test]
    fn release_ends_the_voice() {
        let mut m = Mono::new(48_000.0);
        m.note_on(NoteOn { gate: 4800, ..on(36) }, &default_patch());
        render(&mut m, 48_000 * 4);
        assert!(!m.is_sounding());
    }
}
