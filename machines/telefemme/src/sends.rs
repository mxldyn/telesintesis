//! Los efectos de envío: chorus, delay y reverb, con los de fábrica del host.
//! El chorus puede ir al delay y a la reverb, y el delay a la reverb.

use crate::model::{ALL_SENDS, SENDS, Send, delay_steps};
use tele_fx::{Chorus, Delay, PlateReverb};
use teleplug::{Instance, Plugin, Transport};

/// Un pasaaltos y un pasabajos de un polo, para el retorno del delay.
#[derive(Clone, Copy, Default)]
struct Tone {
    low: f32,
    high: f32,
}

fn pole(hz: f32, sr: f32) -> f32 {
    1.0 - (-2.0 * std::f32::consts::PI * hz / sr).exp()
}

fn exp_range(v: u8, lo: f32, hi: f32) -> f32 {
    lo * (hi / lo).powf(v as f32 / 127.0)
}

fn percent(v: u8) -> f32 {
    v as f32 * 100.0 / 127.0
}

fn gain(v: u8) -> f32 {
    let x = v as f32 / 100.0;
    x * x
}

/// El estéreo de un envío, del largo del bloque más grande.
struct Bus([Vec<f32>; 2]);

impl Bus {
    fn new(n: usize) -> Self {
        Self([vec![0.0; n], vec![0.0; n]])
    }

    fn silent(&self, n: usize) -> bool {
        self.0.iter().all(|c| c[..n].iter().all(|x| x.abs() < 1e-7))
    }

    fn add(&mut self, from: &Bus, gain: f32, n: usize) {
        for (to, from) in self.0.iter_mut().zip(&from.0) {
            for (t, f) in to[..n].iter_mut().zip(&from[..n]) {
                *t += f * gain;
            }
        }
    }
}

pub(crate) struct Sends {
    sr: f32,
    /// En el orden de la voz: delay, reverb, chorus.
    buses: [Bus; 3],
    fx: [Box<dyn Instance>; 3],
    /// Ya no suena nada: no hace falta calcularlo.
    asleep: [bool; 3],
    values: Option<[u8; SENDS]>,
    tone: [Tone; 2],
}

const DELAY: usize = 0;
const REVERB: usize = 1;
const CHORUS: usize = 2;

impl Sends {
    pub fn new(sr: f32, max_block: usize) -> Self {
        let n = max_block.max(1);
        let mut delay = Delay::new(sr, n);
        Plugin::set_param(&mut delay, 4, 100.0);
        // Sólo el eco.
        Plugin::set_param(&mut delay, 8, 1.0);
        let mut reverb = PlateReverb::new(sr, n);
        Plugin::set_param(&mut reverb, 5, 100.0);
        let mut chorus = Chorus::new(sr, n);
        Plugin::set_param(&mut chorus, 5, 100.0);
        Self {
            sr,
            buses: [Bus::new(n), Bus::new(n), Bus::new(n)],
            fx: [Box::new(delay), Box::new(reverb), Box::new(chorus)],
            asleep: [true; 3],
            values: None,
            tone: [Tone::default(); 2],
        }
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

    /// Manda a los efectos lo que cambió.
    fn tune(&mut self, values: &[u8; SENDS]) {
        if self.values.as_ref() == Some(values) {
            return;
        }
        let old = self.values.replace(*values);
        for s in ALL_SENDS {
            let v = values[s as usize];
            if old.is_some_and(|o| o[s as usize] == v) {
                continue;
            }
            let (fx, index, value) = match s {
                Send::DelTime => (DELAY, 0, delay_steps(v)),
                Send::DelPing => (DELAY, 7, (v >= 64) as u8 as f32),
                Send::DelFdbk => (DELAY, 3, percent(v).min(98.0)),
                Send::RevDec => (REVERB, 0, exp_range(v, 0.2, 10.0)),
                Send::RevDamp => (REVERB, 1, percent(v)),
                Send::RevHp => (REVERB, 3, exp_range(v, 20.0, 4_000.0)),
                Send::RevLp => (REVERB, 4, exp_range(v, 500.0, 20_000.0)),
                Send::ChoDepth => (CHORUS, 1, percent(v)),
                Send::ChoSpd => (CHORUS, 2, exp_range(v, 0.02, 10.0)),
                Send::ChoWidth => (CHORUS, 4, percent(v)),
                _ => continue,
            };
            self.fx[fx].set_param(index, value);
        }
    }

    fn run(&mut self, k: usize, n: usize, t: &Transport) -> bool {
        if self.asleep[k] && self.buses[k].silent(n) {
            return false;
        }
        let [l, r] = &mut self.buses[k].0;
        self.asleep[k] = self.fx[k].process(&mut l[..n], &mut r[..n], t).silent;
        true
    }

    /// Procesa lo que juntaron los envíos y lo suma a la salida.
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], values: &[u8; SENDS], t: &Transport) {
        let n = l.len();
        self.tune(values);
        let v = |s: Send| values[s as usize];
        if self.run(CHORUS, n, t) {
            let [delay, reverb, chorus] = &mut self.buses;
            delay.add(chorus, gain(v(Send::ChoDel)), n);
            reverb.add(chorus, gain(v(Send::ChoRev)), n);
        }
        if self.run(DELAY, n, t) {
            let (hp, lp) = (pole(exp_range(v(Send::DelHp), 20.0, 4_000.0), self.sr), pole(exp_range(v(Send::DelLp), 500.0, 20_000.0), self.sr));
            for (c, tone) in self.buses[DELAY].0.iter_mut().zip(&mut self.tone) {
                for x in &mut c[..n] {
                    tone.low += (*x - tone.low) * hp;
                    tone.high += (*x - tone.low - tone.high) * lp;
                    *x = tone.high;
                }
            }
            let [delay, reverb, _] = &mut self.buses;
            reverb.add(delay, gain(v(Send::DelRev)), n);
        }
        self.run(REVERB, n, t);
        for (k, s) in [(DELAY, Send::DelVol), (REVERB, Send::RevVol), (CHORUS, Send::ChoVol)] {
            let g = gain(v(s));
            for (o, x) in l.iter_mut().zip(&self.buses[k].0[0]) {
                *o += x * g;
            }
            for (o, x) in r.iter_mut().zip(&self.buses[k].0[1]) {
                *o += x * g;
            }
        }
    }
}
