//! Voz FM de 4 operadores.
//!
//! Los operadores modulan "hacia abajo" (el 4 puede modular al 3, 2 y 1; el 3
//! al 2 y 1; el 2 al 1), así se calculan en orden 4→1 en una sola pasada. El
//! operador 4 tiene realimentación. Cada voz tiene envolvente de amplitud
//! (ADSR), de moduladores (ataque, caída, nivel final) y de filtro (AD), un
//! filtro de variable de estado y saturación / reducción de bits / de
//! frecuencia de muestreo propias.

use crate::model::*;
use std::f32::consts::PI;
use std::sync::OnceLock;

/// Bloque de control: envolventes de filtro y LFOs se aplican cada tantos samples.
pub const CONTROL: usize = 16;

const TABLE_BITS: u32 = 12;
const TABLE_SIZE: usize = 1 << TABLE_BITS;

fn sine_table() -> &'static [f32] {
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    TABLE.get_or_init(|| (0..=TABLE_SIZE).map(|i| (i as f32 / TABLE_SIZE as f32 * 2.0 * PI).sin()).collect())
}

/// Seno de una fase en ciclos (cualquier valor real), por tabla interpolada.
#[inline]
fn sin_cycles(table: &[f32], phase: f32) -> f32 {
    let x = (phase - phase.floor()) * TABLE_SIZE as f32;
    // `phase - floor(phase)` puede dar 1.0 exacto por redondeo (fases
    // negativas diminutas): se acota para no salir de la tabla.
    let i = (x as usize).min(TABLE_SIZE - 1);
    let f = (x - i as f32).min(1.0);
    table[i] + (table[i + 1] - table[i]) * f
}

/// Para cada algoritmo: qué operadores modulan a cada uno (bits 0..3 =
/// operadores 1..4) y qué operadores salen al audio.
pub struct Algorithm {
    pub mods: [u8; 4],
    pub carriers: u8,
}

pub const ALGOS: [Algorithm; ALGORITHMS as usize] = [
    // 1: 4→3→2→1
    Algorithm { mods: [0b0010, 0b0100, 0b1000, 0], carriers: 0b0001 },
    // 2: (3 + 4)→2→1
    Algorithm { mods: [0b0010, 0b1100, 0, 0], carriers: 0b0001 },
    // 3: 4→3→1 y 2→1
    Algorithm { mods: [0b0110, 0, 0b1000, 0], carriers: 0b0001 },
    // 4: 2, 3 y 4 → 1
    Algorithm { mods: [0b1110, 0, 0, 0], carriers: 0b0001 },
    // 5: dos pares: 2→1 y 4→3
    Algorithm { mods: [0b0010, 0, 0b1000, 0], carriers: 0b0101 },
    // 6: 4 modula a 1, 2 y 3
    Algorithm { mods: [0b1000, 0b1000, 0b1000, 0], carriers: 0b0111 },
    // 7: 4→3, 1 y 2 solos
    Algorithm { mods: [0, 0, 0b1000, 0], carriers: 0b0111 },
    // 8: cuatro portadores (aditiva)
    Algorithm { mods: [0, 0, 0, 0], carriers: 0b1111 },
];

/// Diagrama corto de un algoritmo para la pantalla.
pub fn algo_diagram(a: u8) -> &'static str {
    ["4>3>2>1", "3+4>2>1", "4>3>1<2", "2+3+4>1", "2>1 4>3", "4>1,2,3", "4>3 1 2", "1 2 3 4"][a as usize % 8]
}

/// Tiempo de un parámetro de envolvente: 1 ms … `max` s, exponencial.
pub fn env_secs(v: u8, max: f32) -> f32 {
    0.001 * (max / 0.001).powf(v as f32 / 127.0)
}

pub fn lfo_hz(v: u8) -> f32 {
    0.05 * 400f32.powf(v as f32 / 127.0)
}

pub fn cutoff_hz(v: u8) -> f32 {
    20.0 * 1000f32.powf(v as f32 / 127.0)
}

pub fn note_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

/// Coeficiente de una exponencial que recorre ~99 % en `secs`.
fn coef(secs: f32, sr: f32) -> f32 {
    (-4.6 / (secs.max(1e-4) * sr)).exp()
}

/// Modulación de LFO que la pista le aplica a sus voces en un bloque de control.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mods {
    /// Semitonos.
    pub pitch: f32,
    /// Factor sobre los índices de modulación (0 = sin cambio).
    pub mod_depth: f32,
    /// Octavas de corte del filtro.
    pub freq: f32,
    /// Factor de volumen (0 = sin cambio, -1 = silencio).
    pub vol: f32,
    pub pan: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Attack,
    Decay,
    Release,
    Off,
}

#[derive(Clone, Copy, Default)]
struct Svf {
    ic1: f32,
    ic2: f32,
}

#[derive(Clone, Copy)]
pub struct Voice {
    pub active: bool,
    pub track: usize,
    pub note: u8,
    /// Edad (para robar la voz más vieja).
    pub age: u64,
    /// Samples hasta soltar la nota (`u32::MAX` = hasta un note off).
    pub gate: u32,
    sr: f32,
    base_hz: f32,
    ratio: [f32; 4],
    phase: [f32; 4],
    fb: [f32; 2],
    fb_amount: f32,
    level: [f32; 4],
    algo: u8,
    carrier_gain: f32,
    // Envolvente de amplitud.
    stage: Stage,
    amp: f32,
    atk_step: f32,
    dec_coef: f32,
    sus: f32,
    rel_coef: f32,
    // Envolvente de moduladores.
    menv: f32,
    menv_atk: f32,
    menv_coef: f32,
    menv_end: f32,
    menv_rising: bool,
    // Envolvente de filtro (AD) y filtro.
    fenv: f32,
    fenv_atk: f32,
    fenv_coef: f32,
    fenv_rising: bool,
    fenv_amount: f32,
    ftype: u8,
    cutoff: f32,
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    svf: Svf,
    // Salida.
    gain: f32,
    pan: f32,
    drive: f32,
    bits: f32,
    srr: u32,
    srr_count: u32,
    srr_hold: f32,
    /// Fundido para robar la voz sin clic.
    kill: f32,
    kill_step: f32,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            active: false,
            track: 0,
            note: 0,
            age: 0,
            gate: 0,
            sr: 48_000.0,
            base_hz: 440.0,
            ratio: [1.0; 4],
            phase: [0.0; 4],
            fb: [0.0; 2],
            fb_amount: 0.0,
            level: [0.0; 4],
            algo: 0,
            carrier_gain: 1.0,
            stage: Stage::Off,
            amp: 0.0,
            atk_step: 1.0,
            dec_coef: 0.0,
            sus: 0.0,
            rel_coef: 0.0,
            menv: 0.0,
            menv_atk: 1.0,
            menv_coef: 0.0,
            menv_end: 0.0,
            menv_rising: true,
            fenv: 0.0,
            fenv_atk: 1.0,
            fenv_coef: 0.0,
            fenv_rising: true,
            fenv_amount: 0.0,
            ftype: 0,
            cutoff: 20_000.0,
            k: 1.0,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            svf: Svf::default(),
            gain: 0.0,
            pan: 0.0,
            drive: 0.0,
            bits: 0.0,
            srr: 1,
            srr_count: 0,
            srr_hold: 0.0,
            kill: 1.0,
            kill_step: 0.0,
        }
    }
}

/// Una nota a disparar en una voz.
#[derive(Clone, Copy, Debug)]
pub struct NoteOn {
    pub track: usize,
    pub note: u8,
    /// 0..1
    pub velocity: f32,
    /// Samples hasta soltar (`u32::MAX` = hasta note off).
    pub gate: u32,
    pub age: u64,
}

impl Voice {
    /// Dispara una nota con el patch ya resuelto (locks aplicados).
    pub fn start(&mut self, on: NoteOn, v: &Values, sr: f32) {
        let NoteOn { track, note, velocity, gate, age } = on;
        let p = |q: Param| v[q as usize];
        let n = |q: Param| p(q) as f32 / 127.0;
        let algo = p(Param::Algo).min(ALGORITHMS - 1);
        let detune = n(Param::Dtun) * 0.03; // hasta ±30 cents en 2 y 4
        let carriers = ALGOS[algo as usize].carriers.count_ones() as f32;
        let vel_mod = 0.5 + 0.5 * velocity;
        let mut level = [0.0; 4];
        for (i, q) in [Param::Lev1, Param::Lev2, Param::Lev3, Param::Lev4].into_iter().enumerate() {
            let x = n(q);
            level[i] = if ALGOS[algo as usize].carriers & (1 << i) != 0 { x } else { x * x * 1.5 * vel_mod };
        }
        *self = Self {
            active: true,
            track,
            note,
            age,
            gate,
            sr,
            base_hz: note_hz(note as f32),
            ratio: [
                RATIOS[p(Param::Rat1) as usize % RATIOS.len()],
                RATIOS[p(Param::Rat2) as usize % RATIOS.len()] * (1.0 + detune),
                RATIOS[p(Param::Rat3) as usize % RATIOS.len()],
                RATIOS[p(Param::Rat4) as usize % RATIOS.len()] * (1.0 - detune),
            ],
            fb_amount: n(Param::Fdbk) * n(Param::Fdbk) * 0.4,
            level,
            algo,
            carrier_gain: 1.0 / carriers.sqrt(),
            stage: Stage::Attack,
            amp: 0.0,
            atk_step: 1.0 / (env_secs(p(Param::Atk), 4.0) * sr),
            dec_coef: coef(env_secs(p(Param::Dec), 8.0), sr),
            sus: n(Param::Sus),
            rel_coef: coef(env_secs(p(Param::Rel), 8.0), sr),
            menv: 0.0,
            menv_atk: 1.0 / (env_secs(p(Param::Matk), 4.0) * sr),
            menv_coef: coef(env_secs(p(Param::Mdec), 8.0), sr),
            menv_end: n(Param::Mend),
            menv_rising: true,
            fenv: 0.0,
            fenv_atk: 1.0 / (env_secs(p(Param::Fatk), 4.0) * sr),
            fenv_coef: coef(env_secs(p(Param::Fdec), 8.0), sr),
            fenv_rising: true,
            fenv_amount: (p(Param::Fenv) as f32 - 64.0) / 63.0 * 6.0, // ± 6 octavas
            ftype: p(Param::Ftyp),
            cutoff: cutoff_hz(p(Param::Freq)),
            k: 2.0 - 1.95 * n(Param::Reso),
            gain: { let vol = n(Param::Vol); vol * vol * velocity * 0.5 },
            pan: (p(Param::Pan) as f32 - 64.0) / 63.0,
            drive: n(Param::Drv),
            bits: n(Param::Bits),
            srr: 1 + (n(Param::Srr) * 31.0) as u32,
            ..Self::default()
        };
    }

    pub fn release(&mut self) {
        if self.active && self.stage != Stage::Release {
            self.stage = Stage::Release;
        }
        self.gate = 0;
    }

    /// Corta la voz con un fundido de 3 ms (para robarla).
    pub fn kill(&mut self) {
        if self.active && self.kill_step == 0.0 {
            self.kill_step = 1.0 / (0.003 * self.sr);
        }
    }

    pub fn is_releasing(&self) -> bool {
        self.stage == Stage::Release || self.kill_step > 0.0
    }

    fn update_filter(&mut self, octaves: f32) {
        let hz = (self.cutoff * 2f32.powf(octaves + self.fenv * self.fenv_amount)).clamp(20.0, self.sr * 0.45);
        let g = (PI * hz / self.sr).tan();
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    /// Suma `l.len()` (≤ CONTROL) frames en `l`/`r` con la modulación `m`.
    pub fn render(&mut self, l: &mut [f32], r: &mut [f32], m: &Mods) {
        if !self.active {
            return;
        }
        let table = sine_table();
        let n = l.len();
        // Gate: soltar la nota cuando se cumple su largo.
        if self.gate != u32::MAX {
            if self.gate as usize <= n {
                self.gate = 0;
                if self.stage != Stage::Release {
                    self.stage = Stage::Release;
                }
            } else {
                self.gate -= n as u32;
            }
        }
        // Control: filtro, envolvente de filtro (por bloque) y LFO.
        self.update_filter(m.freq);
        let step = |env: &mut f32, rising: &mut bool, atk: f32, coef: f32, end: f32| {
            for _ in 0..n {
                if *rising {
                    *env += atk;
                    if *env >= 1.0 {
                        *env = 1.0;
                        *rising = false;
                    }
                } else {
                    *env = end + (*env - end) * coef;
                }
            }
        };
        step(&mut self.fenv, &mut self.fenv_rising, self.fenv_atk, self.fenv_coef, 0.0);
        let inc = self.base_hz * 2f32.powf(m.pitch / 12.0) / self.sr;
        let depth = (1.0 + m.mod_depth).max(0.0);
        let vol = (1.0 + m.vol).max(0.0) * self.gain * self.carrier_gain;
        let angle = ((self.pan + m.pan).clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
        let (gl, gr) = (angle.cos() * std::f32::consts::SQRT_2, angle.sin() * std::f32::consts::SQRT_2);
        let algo = &ALGOS[self.algo as usize];
        let levels = std::array::from_fn::<f32, 4, _>(|i| {
            if algo.carriers & (1 << i) != 0 { self.level[i] } else { self.level[i] * depth }
        });
        let bits_levels = if self.bits > 0.0 { 2f32.powf(16.0 - self.bits * 14.0) } else { 0.0 };

        for (ol, or) in l.iter_mut().zip(r.iter_mut()) {
            // Envolventes por sample.
            match self.stage {
                Stage::Attack => {
                    self.amp += self.atk_step;
                    if self.amp >= 1.0 {
                        self.amp = 1.0;
                        self.stage = Stage::Decay;
                    }
                }
                Stage::Decay => self.amp = self.sus + (self.amp - self.sus) * self.dec_coef,
                Stage::Release => self.amp *= self.rel_coef,
                Stage::Off => {}
            }
            if self.menv_rising {
                self.menv += self.menv_atk;
                if self.menv >= 1.0 {
                    self.menv = 1.0;
                    self.menv_rising = false;
                }
            } else {
                self.menv = self.menv_end + (self.menv - self.menv_end) * self.menv_coef;
            }

            // Operadores de 4 a 1.
            let mut out = [0.0f32; 4];
            for op in (0..4).rev() {
                let mut pm = 0.0;
                let mut mods = algo.mods[op];
                while mods != 0 {
                    let j = mods.trailing_zeros() as usize;
                    pm += out[j];
                    mods &= mods - 1;
                }
                if op == 3 {
                    pm += (self.fb[0] + self.fb[1]) * 0.5 * self.fb_amount;
                }
                self.phase[op] = (self.phase[op] + inc * self.ratio[op]).fract();
                let s = sin_cycles(table, self.phase[op] + pm);
                let carrier = algo.carriers & (1 << op) != 0;
                out[op] = s * levels[op] * if carrier { 1.0 } else { self.menv };
                if op == 3 {
                    self.fb = [self.fb[1], s];
                }
            }
            let mut x = 0.0;
            for (op, o) in out.iter().enumerate() {
                if algo.carriers & (1 << op) != 0 {
                    x += o;
                }
            }

            // Filtro.
            let v3 = x - self.svf.ic2;
            let v1 = self.a1 * self.svf.ic1 + self.a2 * v3;
            let v2 = self.svf.ic2 + self.a2 * self.svf.ic1 + self.a3 * v3;
            self.svf.ic1 = 2.0 * v1 - self.svf.ic1;
            self.svf.ic2 = 2.0 * v2 - self.svf.ic2;
            let mut y = match self.ftype {
                1 => x - self.k * v1 - v2,
                2 => v1,
                _ => v2,
            };

            // FX de la voz.
            if self.drive > 0.0 {
                let k = 1.0 + self.drive * 10.0;
                y = (y * k).tanh() / k.tanh();
            }
            if bits_levels > 0.0 {
                y = (y * bits_levels).round() / bits_levels;
            }
            if self.srr > 1 {
                if self.srr_count == 0 {
                    self.srr_hold = y;
                }
                self.srr_count = (self.srr_count + 1) % self.srr;
                y = self.srr_hold;
            }

            let s = y * self.amp * vol * self.kill;
            *ol += s * gl;
            *or += s * gr;

            if self.kill_step > 0.0 {
                self.kill -= self.kill_step;
                if self.kill <= 0.0 {
                    self.active = false;
                    return;
                }
            }
        }
        if self.stage == Stage::Release && self.amp < 1e-4 {
            self.active = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(v: &mut Voice, frames: usize) -> Vec<f32> {
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        for (cl, cr) in l.chunks_mut(CONTROL).zip(r.chunks_mut(CONTROL)) {
            v.render(cl, cr, &Mods::default());
        }
        l
    }

    #[test]
    fn sine_table_is_accurate() {
        let t = sine_table();
        for i in 0..1000 {
            let x = i as f32 * 0.0137 - 3.0;
            assert!((sin_cycles(t, x) - (x * 2.0 * PI).sin()).abs() < 1e-5);
        }
    }

    #[test]
    fn sine_table_survives_phases_that_round_to_one() {
        let t = sine_table();
        for x in [-1e-9f32, -1e-12, -0.0, 1.0 - 1e-8, f32::MIN_POSITIVE, -3.0 - 1e-7] {
            assert!(sin_cycles(t, x).abs() < 1e-3, "{x}");
        }
    }

    #[test]
    fn plain_carrier_plays_the_note_frequency() {
        // Algoritmo 8 con sólo el operador 1: un seno a la frecuencia de la nota.
        let mut patch = default_patch();
        for (q, x) in [(Param::Algo, 7), (Param::Lev1, 127), (Param::Lev2, 0), (Param::Lev3, 0), (Param::Lev4, 0),
                       (Param::Freq, 127), (Param::Sus, 127)] {
            patch[q as usize] = x;
        }
        let mut v = Voice::default();
        v.start(NoteOn { track: 0, note: 69, velocity: 1.0, gate: u32::MAX, age: 0 }, &patch, 48_000.0);
        let out = render(&mut v, 48_000);
        let crossings = out[4800..].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((crossings as f32 - 440.0 * 0.9).abs() < 3.0, "{crossings}");
    }

    #[test]
    fn every_algorithm_is_finite_bounded_and_releases() {
        for algo in 0..ALGORITHMS {
            let mut patch = default_patch();
            patch[Param::Algo as usize] = algo;
            patch[Param::Fdbk as usize] = 127;
            patch[Param::Drv as usize] = 80;
            patch[Param::Reso as usize] = 127;
            let mut v = Voice::default();
            v.start(NoteOn { track: 0, note: 48, velocity: 1.0, gate: 4800, age: 0 }, &patch, 48_000.0);
            let out = render(&mut v, 48_000 * 10);
            let peak = out.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!(out.iter().all(|x| x.is_finite()), "algo {algo}");
            assert!(peak > 0.01 && peak < 4.0, "algo {algo}: pico {peak}");
            assert!(!v.active, "algo {algo} no terminó");
        }
    }

    #[test]
    fn modulation_adds_harmonics() {
        // Más índice de modulación = más energía en altas frecuencias.
        let hf = |lev2: u8| {
            let mut patch = default_patch();
            for (q, x) in [(Param::Algo, 0), (Param::Lev2, lev2), (Param::Lev3, 0), (Param::Freq, 127), (Param::Mend, 127)] {
                patch[q as usize] = x;
            }
            let mut v = Voice::default();
            v.start(NoteOn { track: 0, note: 48, velocity: 1.0, gate: u32::MAX, age: 0 }, &patch, 48_000.0);
            let out = render(&mut v, 9600);
            out[4800..].windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>()
        };
        assert!(hf(100) > hf(0) * 4.0);
    }
}
