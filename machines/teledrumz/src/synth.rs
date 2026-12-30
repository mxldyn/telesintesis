//! Voces de batería sintetizadas. Seis modelos, cuatro perillas cada uno
//! (TUNE, DECAY, TONE, PUNCH) con un significado propio por modelo.
//!
//! Todo se calcula al disparar (coeficientes de envolventes y filtros), así el
//! render por sample es barato y no reserva memoria.

use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Model {
    #[default]
    Kick,
    Snare,
    Clap,
    Hat,
    Tom,
    Metal,
}

impl Model {
    pub const ALL: [Model; 6] = [Model::Kick, Model::Snare, Model::Clap, Model::Hat, Model::Tom, Model::Metal];

    pub fn name(self) -> &'static str {
        match self {
            Model::Kick => "KICK",
            Model::Snare => "SNARE",
            Model::Clap => "CLAP",
            Model::Hat => "HAT",
            Model::Tom => "TOM",
            Model::Metal => "METAL",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Model::Kick => "kick",
            Model::Snare => "snare",
            Model::Clap => "clap",
            Model::Hat => "hat",
            Model::Tom => "tom",
            Model::Metal => "metal",
        }
    }

    pub fn from_key(key: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.key() == key)
    }

    pub fn next(self) -> Model {
        let i = Model::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Model::ALL[(i + 1) % Model::ALL.len()]
    }

    /// Frecuencia base para TUNE 0..1 (lo que se muestra en pantalla).
    pub fn base_hz(self, tune: f32) -> f32 {
        match self {
            Model::Kick => 30.0 + tune * 90.0,
            Model::Snare => 120.0 + tune * 200.0,
            Model::Clap => 700.0 + tune * 1800.0,
            Model::Hat => 250.0 + tune * 400.0,
            Model::Tom => 60.0 + tune * 240.0,
            Model::Metal => 300.0 + tune * 700.0,
        }
    }

    /// Constante de tiempo de la envolvente principal, en segundos.
    pub fn decay_secs(self, decay: f32) -> f32 {
        match self {
            Model::Kick => 0.05 + decay * decay * 0.6,
            Model::Snare => 0.04 + decay * 0.2,
            Model::Clap => 0.04 + decay * 0.5,
            Model::Hat => 0.015 + decay * decay * 0.8,
            Model::Tom => 0.08 + decay * 0.7,
            Model::Metal => 0.04 + decay * decay * 0.6,
        }
    }
}

/// Un golpe: modelo y perillas ya normalizadas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub model: Model,
    /// 0..1
    pub tune: f32,
    pub decay: f32,
    pub tone: f32,
    pub punch: f32,
    /// Ganancia lineal (acento y velocity incluidos).
    pub gain: f32,
    /// -1 (izquierda) .. 1 (derecha).
    pub pan: f32,
    /// 0..1, saturación.
    pub drive: f32,
}

/// Filtro de variable de estado TPT con coeficientes fijos por golpe.
#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl Svf {
    fn set(&mut self, hz: f32, q: f32, sr: f32) {
        let g = (PI * hz.min(sr * 0.45) / sr).tan();
        let k = 1.0 / q;
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
        self.k = k;
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }

    /// (pasa-bajos, pasa-banda, pasa-altos)
    #[inline]
    fn tick(&mut self, x: f32) -> (f32, f32, f32) {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        (v2, v1, x - self.k * v1 - v2)
    }
}

/// Razones de los seis osciladores del hat: inarmónicas, suenan "metálicas".
const HAT_RATIOS: [f32; 6] = [1.0, 1.342, 1.523, 1.751, 2.017, 2.643];
/// Fundido al cortar una voz (choke o redisparo), en segundos.
const FADE_SECS: f32 = 0.003;
/// Debajo de esto la voz se considera terminada (-80 dB).
const FLOOR: f32 = 1e-4;

#[derive(Clone, Copy)]
pub struct Voice {
    active: bool,
    hit: Hit,
    sr: f32,
    /// Samples desde el disparo.
    t: u32,
    amp: f32,
    amp_coef: f32,
    noise_amp: f32,
    noise_coef: f32,
    pitch_env: f32,
    pitch_coef: f32,
    base: f32,
    phase: [f32; 6],
    rng: u32,
    f1: Svf,
    /// Clap: separación entre palmadas, en samples.
    burst: u32,
    burst_coef: f32,
    burst_env: f32,
    fade: f32,
    fade_step: f32,
    gl: f32,
    gr: f32,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            active: false,
            hit: Hit { model: Model::Kick, tune: 0.5, decay: 0.5, tone: 0.5, punch: 0.5, gain: 0.0, pan: 0.0, drive: 0.0 },
            sr: 48_000.0,
            t: 0,
            amp: 0.0,
            amp_coef: 0.0,
            noise_amp: 0.0,
            noise_coef: 0.0,
            pitch_env: 0.0,
            pitch_coef: 0.0,
            base: 0.0,
            phase: [0.0; 6],
            rng: 0x1234_5678,
            f1: Svf::default(),
            burst: 1,
            burst_coef: 0.0,
            burst_env: 0.0,
            fade: 1.0,
            fade_step: 0.0,
            gl: 0.0,
            gr: 0.0,
        }
    }
}

/// Coeficiente por sample de una exponencial con constante de tiempo `tau` s.
fn coef(tau: f32, sr: f32) -> f32 {
    (-1.0 / (tau.max(1e-4) * sr)).exp()
}

impl Voice {
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn trigger(&mut self, hit: Hit, sr: f32) {
        let m = hit.model;
        let base = m.base_hz(hit.tune);
        let decay = m.decay_secs(hit.decay);
        let seed = self.rng;
        *self = Self { rng: seed, ..Self::default() };
        self.active = true;
        self.hit = hit;
        self.sr = sr;
        self.base = base;
        self.amp = 1.0;
        self.amp_coef = coef(decay, sr);
        self.noise_amp = 1.0;
        self.pitch_env = 1.0;
        let angle = (hit.pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
        let g = hit.gain * std::f32::consts::SQRT_2;
        (self.gl, self.gr) = (angle.cos() * g, angle.sin() * g);
        match m {
            Model::Kick => {
                self.pitch_coef = coef(0.025, sr);
                self.noise_coef = coef(0.004, sr);
            }
            Model::Snare => {
                self.noise_coef = coef(0.05 + hit.decay * 0.35, sr);
                self.f1.set(1200.0 + hit.punch * 5000.0, 0.7, sr);
            }
            Model::Clap => {
                self.f1.set(base, 1.0 + hit.tone * 4.0, sr);
                self.burst = ((0.008 + (1.0 - hit.punch) * 0.008) * sr) as u32;
                self.burst_coef = coef(0.0025, sr);
                self.burst_env = 1.0;
            }
            Model::Hat => {
                self.f1.set(5000.0 + hit.tone * 7000.0, 0.8, sr);
            }
            Model::Tom => {
                self.pitch_coef = coef(0.05, sr);
                self.noise_coef = coef(0.01, sr);
            }
            Model::Metal => {
                self.f1.set(base * 1.5 * (1.0 + hit.tone * 3.0), 2.5, sr);
                self.noise_coef = coef(0.002, sr);
            }
        }
    }

    /// Corta la voz con un fundido corto (choke o redisparo).
    pub fn choke(&mut self) {
        if self.active && self.fade_step == 0.0 {
            self.fade_step = 1.0 / (FADE_SECS * self.sr);
        }
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1 << 23) as f32 - 1.0
    }

    #[inline]
    fn sine(&mut self, i: usize, hz: f32) -> f32 {
        self.phase[i] = (self.phase[i] + hz / self.sr).fract();
        (TAU * self.phase[i]).sin()
    }

    #[inline]
    fn square(&mut self, i: usize, hz: f32) -> f32 {
        self.phase[i] = (self.phase[i] + hz / self.sr).fract();
        if self.phase[i] < 0.5 { 1.0 } else { -1.0 }
    }

    #[inline]
    fn sample(&mut self) -> f32 {
        let h = self.hit;
        let base = self.base;
        let x = match h.model {
            Model::Kick => {
                let hz = base * (1.0 + h.punch * 7.0 * self.pitch_env);
                let body = self.sine(0, hz) * self.amp;
                let click = self.noise() * self.noise_amp * h.tone * 0.6;
                body + click
            }
            Model::Snare => {
                let body = (self.sine(0, base) + 0.5 * self.sine(1, base * 1.62)) * self.amp * (1.0 - h.tone * 0.5);
                let n = self.noise();
                let (_, _, hp) = self.f1.tick(n);
                body * 0.7 + hp * self.noise_amp * h.tone * 1.2
            }
            Model::Clap => {
                // Tres palmadas rápidas y después la cola.
                let env = if self.t < self.burst * 3 {
                    if self.t.is_multiple_of(self.burst) {
                        self.burst_env = 1.0;
                    }
                    self.burst_env *= self.burst_coef;
                    self.burst_env
                } else {
                    self.amp
                };
                let n = self.noise();
                let (_, bp, hp) = self.f1.tick(n);
                (bp * 2.0 + hp * 0.3) * env
            }
            Model::Hat => {
                let mut sum = 0.0;
                for (i, r) in HAT_RATIOS.iter().enumerate() {
                    sum += self.square(i, base * r);
                }
                let n = self.noise();
                let mix = sum / 6.0 * (1.0 - h.punch * 0.7) + n * h.punch * 0.7;
                let (_, _, hp) = self.f1.tick(mix);
                hp * self.amp * 1.4
            }
            Model::Tom => {
                let hz = base * (1.0 + h.punch * 1.5 * self.pitch_env);
                self.sine(0, hz) * self.amp + self.noise() * self.noise_amp * h.tone * 0.3
            }
            Model::Metal => {
                let sq = self.square(0, base) + self.square(1, base * 1.48);
                let (_, bp, _) = self.f1.tick(sq);
                bp * self.amp * 1.2 + self.noise() * self.noise_amp * h.punch * 0.8
            }
        };
        // Envolventes (la del clap espera a que terminen las palmadas).
        if h.model != Model::Clap || self.t >= self.burst * 3 {
            self.amp *= self.amp_coef;
        }
        self.noise_amp *= self.noise_coef;
        self.pitch_env *= self.pitch_coef;
        self.t = self.t.saturating_add(1);
        if h.drive > 0.001 {
            let k = 1.0 + h.drive * 8.0;
            (x * k).tanh() / k.tanh()
        } else {
            x
        }
    }

    /// Suma la voz en `l`/`r`.
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.active {
            return;
        }
        for (ol, or) in l.iter_mut().zip(r.iter_mut()) {
            let s = self.sample() * self.fade;
            *ol += s * self.gl;
            *or += s * self.gr;
            if self.fade_step > 0.0 {
                self.fade -= self.fade_step;
                if self.fade <= 0.0 {
                    self.active = false;
                    return;
                }
            }
        }
        let clap_waiting = self.hit.model == Model::Clap && self.t < self.burst * 3;
        if !clap_waiting && self.amp < FLOOR && self.noise_amp < FLOOR {
            self.active = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(model: Model) -> Hit {
        Hit { model, tune: 0.5, decay: 0.5, tone: 0.5, punch: 0.5, gain: 1.0, pan: 0.0, drive: 0.0 }
    }

    #[test]
    fn every_model_sounds_stays_bounded_and_ends() {
        for m in Model::ALL {
            let mut v = Voice::default();
            v.trigger(Hit { decay: 1.0, drive: 0.5, ..hit(m) }, 48_000.0);
            let (mut l, mut r) = (vec![0.0; 48_000 * 8], vec![0.0; 48_000 * 8]);
            v.render(&mut l, &mut r);
            let peak = l.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(peak > 0.05 && peak < 4.0, "{m:?}: pico {peak}");
            assert!(l.iter().all(|x| x.is_finite()), "{m:?}");
            assert!(!v.is_active(), "{m:?} no termina en 8 s");
        }
    }

    #[test]
    fn choke_silences_within_the_fade() {
        let mut v = Voice::default();
        v.trigger(Hit { decay: 1.0, ..hit(Model::Hat) }, 48_000.0);
        let (mut l, mut r) = (vec![0.0; 1000], vec![0.0; 1000]);
        v.render(&mut l, &mut r);
        v.choke();
        let (mut l, mut r) = (vec![0.0; 1000], vec![0.0; 1000]);
        v.render(&mut l, &mut r);
        assert!(!v.is_active());
        assert!(l[200..].iter().all(|x| *x == 0.0), "suena después del fundido de 3 ms");
    }

    #[test]
    fn kick_tune_sets_its_pitch() {
        // Sin barrido de tono: cruces por cero ≈ 2 × frecuencia.
        let mut v = Voice::default();
        v.trigger(Hit { punch: 0.0, tone: 0.0, decay: 1.0, ..hit(Model::Kick) }, 48_000.0);
        let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        v.render(&mut l, &mut r);
        let crossings = l.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        let hz = Model::Kick.base_hz(0.5);
        assert!((crossings as f32 - hz).abs() < 2.0, "{crossings} vs {hz}");
    }
}
