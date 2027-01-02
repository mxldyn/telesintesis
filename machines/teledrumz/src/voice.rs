//! Una voz: la síntesis del modelo y el sample del pad, sumados, y de ahí a
//! la saturación, el filtro, el volumen y los envíos. Todos los parámetros se
//! leen en cada bloque de [`CONTROL`] muestras, así una perilla, una scene o
//! el LFO se oyen también en lo que ya está sonando.

use crate::model::*;
use crate::models::{KNOBS, Model};
use crate::synth::{Ctx, Synth};
use std::f32::consts::{PI, SQRT_2};
use tele_dsp::Sample;
pub use tele_dsp::parts::CONTROL;
use tele_dsp::parts::{
    AMP_ATTACK, AMP_DECAY, Coefs, Env, FILTER_ATTACK, FILTER_DECAY, HoldFor, Lfo, Shape, Svf, cutoff_hz, damping, decay_of, edge_hz, hold_secs, lfo_hz, ramp, time_of,
};

/// Lo que tarda en apagarse una voz que se corta.
const CUT_SECS: f32 = 0.003;
/// Un sample en loop sin caída termina con la nota: en esto se va.
const LOOP_RELEASE: f32 = 0.03;

/// Lo que una voz suma: a la salida y a los envíos (delay y reverb).
pub struct Mix {
    pub main: [[f32; CONTROL]; 2],
    pub send: [[[f32; CONTROL]; 2]; 2],
}

impl Mix {
    pub const SILENT: Mix = Mix { main: [[0.0; CONTROL]; 2], send: [[[0.0; CONTROL]; 2]; 2] };
}

pub struct Block<'a> {
    pub tempo: f64,
    /// El nivel del kit.
    pub level: f32,
    pub a4: f32,
    pub pool: &'a [Option<std::sync::Arc<Sample>>],
}

/// Por dónde va el sample de la voz.
#[derive(Clone, Copy, Default)]
struct Player {
    /// El lugar del pool más uno; 0 = ninguno.
    slot: usize,
    pos: f64,
    /// Entre qué muestras suena. `to < from` = para atrás.
    from: f64,
    to: f64,
}

/// Un golpe.
#[derive(Clone, Copy)]
pub struct Hit {
    pub vel: f32,
    /// Cuánto dura la nota, en muestras.
    pub gate: u32,
    /// En qué orden sonó.
    pub age: u64,
}

#[derive(Clone, Copy)]
pub struct Voice {
    pub active: bool,
    pub kit: usize,
    pub pad: usize,
    pub age: u64,
    model: Model,
    /// Los valores del paso que la tocó.
    pub locks: Values,
    /// Los que rigen ahora, ya con las scenes.
    values: [f32; PARAMS],
    synth: Synth,
    /// El LFO quedó agarrado en el golpe (modo hold).
    held: bool,
    player: Player,
    lfo: Lfo,
    amp: Env,
    filter: Env,
    svf: [Svf; 2],
    vel: f32,
    gate: u32,
    /// Ganancias del bloque anterior: izquierda y derecha, y los dos envíos.
    gain: [f32; 2],
    send: [f32; 2],
    fresh: bool,
    cut: f32,
    cutting: bool,
    sr: f32,
    /// Lo más fuerte del último bloque, para la luz del pad.
    pub peak: f32,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            active: false,
            kit: 0,
            pad: 0,
            age: 0,
            model: Model::BdHard,
            locks: EMPTY_LOCKS,
            values: [0.0; PARAMS],
            synth: Synth::default(),
            held: false,
            player: Player::default(),
            lfo: Lfo::new(1),
            amp: Env::IDLE,
            filter: Env::IDLE,
            svf: [Svf::default(); 2],
            vel: 0.0,
            gate: 0,
            gain: [0.0; 2],
            send: [0.0; 2],
            fresh: false,
            cut: 1.0,
            cutting: false,
            sr: 48_000.0,
            peak: 0.0,
        }
    }
}

fn level_gain(v: f32) -> f32 {
    (v / 100.0).powi(2)
}

fn saturate(x: &mut [f32], drive: f32, old: bool) {
    if drive <= 0.001 {
        return;
    }
    let k = 1.0 + drive * 8.0;
    let top = k.tanh();
    // Entra de a poco: el salto de nada a algo se oiría al mover la perilla.
    // En los modelos de antes estaba, y se queda.
    let wet = if old { 1.0 } else { (drive * 8.0).min(1.0) };
    for x in x {
        *x += ((*x * k).tanh() / top - *x) * wet;
    }
}

impl Voice {
    /// Vuelve a leer el kit: cambió una perilla, una scene o el crossfader.
    pub fn follow(&mut self, kit: &Kit, xfade: u8) {
        for p in ALL_PARAMS {
            self.values[p as usize] = resolve(kit, self.pad, &self.locks, xfade, p);
        }
        // Otro modelo en el pad se oye desde el próximo golpe.
        if kit.sounds[self.pad].model != self.model {
            for p in block(Group::Syn) {
                self.values[p as usize] = self.values[p as usize].min(p.max(self.model) as f32);
            }
        }
    }

    /// `track`: el LFO del pad, que anda siempre. Si el paso no dispara
    /// alguna parte, esa sigue como estaba.
    #[allow(clippy::too_many_arguments)]
    pub fn start(&mut self, kit_index: usize, kit: &Kit, pad: usize, hit: &Hit, locks: &Values, xfade: u8, track: &Lfo, b: &Block, sr: f32) {
        let again = self.active;
        (self.active, self.kit, self.pad, self.age, self.sr) = (true, kit_index, pad, hit.age, sr);
        (self.vel, self.gate, self.locks) = (hit.vel, hit.gate.max(1), *locks);
        (self.cut, self.cutting) = (1.0, false);
        let plays = |p: Param| !matches!(locks[p as usize], 0);
        if plays(Param::Tsyn) {
            self.model = kit.sounds[pad].model;
        }
        self.follow(kit, xfade);
        if plays(Param::Tlfo) || !again {
            self.lfo = *track;
            let mode = self.at(Param::Mod) as u8;
            self.lfo.secs = 0.0;
            if matches!(mode, 1 | 3 | 4) {
                (self.lfo.phase, self.lfo.lap) = (0.0, 0);
            }
            self.held = mode == 2;
            if self.held {
                self.lfo.held = self.lfo.shape(self.at(Param::Wav) as u8, self.at(Param::Sph), 0);
            }
        }
        let v = self.moved(b.tempo);
        if plays(Param::Tsyn) {
            let c = self.ctx(&v, b.a4);
            self.synth.start(self.model, &c);
        } else if !again {
            self.synth.active = false;
        }
        if plays(Param::Tsmp) {
            self.player = Self::player(&v, b.pool);
        } else if !again {
            self.player.slot = 0;
        }
        if plays(Param::Tflt) || !again {
            self.filter.start(true);
            self.svf = [Svf::default(); 2];
        }
        self.amp.start(true);
        self.fresh = !again;
    }

    fn at(&self, p: Param) -> f32 {
        self.values[p as usize]
    }

    fn player(v: &[f32; PARAMS], pool: &[Option<std::sync::Arc<Sample>>]) -> Player {
        let slot = v[Param::Smp as usize] as usize;
        let Some(s) = slot.checked_sub(1).and_then(|i| pool.get(i)?.as_ref()).filter(|s| !s.is_empty()) else { return Player::default() };
        let at = |p: Param| (v[p as usize] / 127.0).clamp(0.0, 1.0) as f64 * (s.len() - 1) as f64;
        let (from, to) = (at(Param::Ssta), at(Param::Send));
        Player { slot, pos: from, from, to }
    }

    /// Cambió lo que hay en un lugar del pool.
    pub fn forget(&mut self, slot: usize) {
        if self.player.slot == slot + 1 {
            self.player.slot = 0;
        }
    }

    /// Se corta, en 3 ms.
    pub fn cut(&mut self) {
        self.cutting = true;
    }

    /// Terminó la nota.
    pub fn release(&mut self) {
        self.gate = 0;
    }

    /// Los valores con el LFO sumado.
    fn moved(&self, _tempo: f64) -> [f32; PARAMS] {
        let mut v = self.values;
        let depth = (self.at(Param::Dep) - 64.0) * 2.0;
        if depth != 0.0
            && let Some(p) = lfo_target(self.model, self.at(Param::Dst) as u8)
        {
            let wave = if self.held { self.lfo.held } else { self.lfo.shape(self.at(Param::Wav) as u8, self.at(Param::Sph), self.at(Param::Mod) as u8) };
            let x = &mut v[p as usize];
            *x = (*x + wave * depth * self.lfo.fade(self.at(Param::Fad))).clamp(0.0, p.max(self.model) as f32);
        }
        v
    }

    fn ctx(&self, v: &[f32; PARAMS], a4: f32) -> Ctx {
        Ctx { knobs: std::array::from_fn::<f32, KNOBS, _>(|i| v[i]), ratio: 2f32.powf((v[Param::Note as usize] - 64.0) / 12.0) * a4 / 440.0, sr: self.sr }
    }

    /// Suma el sample en `l` y `r`. Dice si queda algo por sonar.
    fn play(&mut self, l: &mut [f32], r: &mut [f32], v: &[f32; PARAMS], pool: &[Option<std::sync::Arc<Sample>>]) -> bool {
        let p = &mut self.player;
        let Some(s) = p.slot.checked_sub(1).and_then(|i| pool.get(i)?.as_ref()) else { return false };
        let at = |p: Param| v[p as usize];
        let semis = at(Param::Stun) - 64.0 + (at(Param::Sfin) - 64.0) / 64.0 + at(Param::Note) - 64.0;
        let back = p.to < p.from;
        let speed = s.sample_rate as f64 / self.sr as f64 * 2f64.powf(semis as f64 / 12.0) * if back { -1.0 } else { 1.0 };
        let level = level_gain(at(Param::Slev));
        let looped = at(Param::Slop) >= 0.5 && (p.to - p.from).abs() >= 1.0;
        // BR: cada vez menos escalones.
        let br = at(Param::Sbr) / 127.0;
        let steps = (br > 0.0).then(|| 2f32.powf(15.0 - 14.0 * br.sqrt()));
        let crush = |x: f32| steps.map_or(x, |q| (x * q).round() / q);
        let last = s.len() - 1;
        // Donde se recorta un sample queda un salto: la última milésima se va.
        let edge = 0.001 * s.sample_rate as f64;
        for (l, r) in l.iter_mut().zip(r) {
            let left = if back { p.pos - p.to } else { p.to - p.pos };
            if left < 0.0 {
                if !looped {
                    p.slot = 0;
                    return false;
                }
                // Lo que se pasó, desde el principio.
                let span = (p.to - p.from).abs();
                let over = (-left) % span;
                p.pos = if back { p.from - over } else { p.from + over };
            }
            let i = (p.pos.max(0.0) as usize).min(last);
            let f = (p.pos - i as f64) as f32;
            let (a, b) = (s.frame(i), s.frame((i + 1).min(last)));
            let g = level * if looped { 1.0 } else { (left.max(0.0) / edge).min(1.0) as f32 };
            *l += crush(a.0 + (b.0 - a.0) * f) * g;
            *r += crush(a.1 + (b.1 - a.1) * f) * g;
            p.pos += speed;
        }
        true
    }

    /// Suma `n` muestras de la voz a `mix`.
    pub fn render(&mut self, mix: &mut Mix, n: usize, b: &Block) {
        if !self.active {
            return;
        }
        let secs = n as f32 / self.sr;
        let gate = self.gate > 0;
        self.gate = self.gate.saturating_sub(n as u32);
        let v = self.moved(b.tempo);
        let at = |p: Param| v[p as usize];
        let (mut l, mut r) = ([0.0; CONTROL], [0.0; CONTROL]);

        // Las dos fuentes.
        if self.synth.active {
            let c = self.ctx(&v, b.a4);
            self.synth.render(&mut l[..n], &c);
            r = l;
        }
        let stereo = self.play(&mut l[..n], &mut r[..n], &v, b.pool);
        let over = !self.synth.active && !stereo;

        let old = self.model.legacy().is_some();
        let drive = at(Param::Over) / 127.0;
        saturate(&mut l[..n], drive, old);

        // El filtro. Abierto del todo no toca nada.
        let amount = (at(Param::Fenv) - 64.0) * 2.0;
        let shape = Shape {
            delay: 0.0,
            attack: time_of(FILTER_ATTACK, at(Param::Fatk)),
            hold: HoldFor::None,
            decay: decay_of(FILTER_DECAY, at(Param::Fdec)),
            end: at(Param::Fsus) / 127.0,
            release: Some(decay_of(FILTER_DECAY, at(Param::Frel))),
        };
        let env = self.filter.step(secs, &shape, gate);
        let (freq, reso) = ((at(Param::Freq) + env * amount).clamp(0.0, 127.0), at(Param::Reso));
        let kind = at(Param::Type) as u8;
        let idle = reso <= 0.0 && ((kind <= 1 && freq >= 127.0) || (matches!(kind, 3 | 4) && freq <= 0.0));
        let coefs = (!idle).then(|| {
            // Los de un polo van con la curva más suave del mismo corte.
            let hz = cutoff_hz(freq).max(edge_hz(0.0));
            (Coefs::new(hz, damping(reso), self.sr), (PI * hz.min(self.sr * 0.45) / self.sr).tan())
        });
        let filter = |x: &mut [f32], s: &mut Svf| {
            let Some((c, g)) = coefs else { return };
            let one = g / (1.0 + g);
            let peak = c.k * (reso / 127.0) * 8.0;
            for x in x {
                let input = *x;
                *x = if matches!(kind, 1 | 3) {
                    let step = (input - s.ic1) * one;
                    let low = s.ic1 + step;
                    s.ic1 = low + step;
                    if kind == 1 { low } else { input - low }
                } else {
                    let (low, band, high) = s.tick(input, &c);
                    match kind {
                        0 => low,
                        2 => band * c.k.max(0.35),
                        4 => high,
                        5 => input - c.k * band,
                        _ => input + peak * band,
                    }
                };
            }
        };
        filter(&mut l[..n], &mut self.svf[0]);
        if stereo {
            saturate(&mut r[..n], drive, old);
            filter(&mut r[..n], &mut self.svf[1]);
        } else {
            (r, self.svf[1]) = (l, self.svf[0]);
        }

        // El volumen.
        let (atk, hold, dec) = (at(Param::Atk), at(Param::Hold), decay_of(AMP_DECAY, at(Param::Dec)));
        let looped = at(Param::Slop) >= 0.5 && self.player.slot != 0;
        let shape = Shape {
            delay: 0.0,
            attack: if atk <= 0.0 { 1e-6 } else { time_of(AMP_ATTACK, atk) },
            hold: match hold {
                h if h >= HOLD_NOTE as f32 => HoldFor::Gate,
                h if h <= 0.0 => HoldFor::None,
                h => HoldFor::Secs(hold_secs(h)),
            },
            decay: dec,
            end: 0.0,
            release: (looped && dec.is_infinite()).then_some(LOOP_RELEASE),
        };
        let level = self.amp.step(secs, &shape, gate) * level_gain(at(Param::Vol)) * self.vel * b.level;
        let angle = (((at(Param::Pan) - 64.0) / 63.0).clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
        let gain = [angle.cos(), angle.sin()].map(|x| x * level * SQRT_2);
        let send = [Param::SndD, Param::SndR].map(|p| (at(p) / 127.0).powi(2));
        if std::mem::take(&mut self.fresh) {
            // Un golpe sin ataque arranca de una.
            self.gain = if atk <= 0.0 { gain } else { [0.0; 2] };
            self.send = send;
        }
        let fall = 1.0 / (CUT_SECS * self.sr);
        let mut cut = [1.0; CONTROL];
        if self.cutting {
            for c in &mut cut[..n] {
                *c = self.cut;
                self.cut = (self.cut - fall).max(0.0);
            }
        }
        let mut peak = 0.0f32;
        for (side, x) in [&mut l, &mut r].into_iter().enumerate() {
            for ((x, g), c) in x[..n].iter_mut().zip(ramp(self.gain[side], gain[side], n)).zip(&cut) {
                *x *= g * c;
                peak = peak.max(x.abs());
            }
            for (o, x) in mix.main[side].iter_mut().zip(&x[..n]) {
                *o += x;
            }
            for (bus, s) in send.iter().enumerate() {
                if *s > 0.0 || self.send[bus] > 0.0 {
                    for ((o, x), g) in mix.send[bus][side].iter_mut().zip(&x[..n]).zip(ramp(self.send[bus], *s, n)) {
                        *o += x * g;
                    }
                }
            }
        }
        (self.gain, self.send, self.peak) = (gain, send, peak);
        self.lfo.advance(lfo_hz(self.at(Param::Spd), self.at(Param::Mul), b.tempo), secs);
        if over || (self.cutting && self.cut <= 0.0) || self.amp.finished(&shape) {
            (self.active, self.peak) = (false, 0.0);
        }
    }
}
