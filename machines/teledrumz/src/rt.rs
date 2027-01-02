//! Mitad de tiempo real: el secuenciador, los pads y los envíos.
//!
//! Cada pad cuenta sus pasos desde que arrancó el pattern (`start`, en
//! negras). Con eso cada golpe tiene su momento exacto, con su swing y su
//! microtiming, y en cada bloque se juntan los que caen adentro, se ordenan y
//! se tocan.

use crate::model::*;
use crate::voice::{Block, CONTROL, Hit, Mix, Voice};
use crate::{Back, Cmd, Shared};
use rtrb::{Consumer, Producer};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_core::{Machine, MidiMsg, ProcessContext, Transport};
use tele_dsp::Sample;
use tele_dsp::parts::{Lfo, lfo_hz};
use tele_dsp::sends::Sends;

/// Eventos que entran en un bloque.
const EVENTS: usize = 512;
/// Un pad tocado a mano que repite y nadie suelta: cuántas negras.
const ROLL_BEATS: f64 = 1.0;

/// Un paso que repite.
#[derive(Clone, Copy)]
struct Retrig {
    from: f64,
    every: f64,
    /// La repetición que sigue y cuántas son.
    next: u32,
    count: u32,
    step: usize,
}

/// Un pad que repite mientras se lo aprieta.
#[derive(Clone, Copy)]
struct Roll {
    /// Muestras hasta la próxima, y cuántas quedan.
    wait: f64,
    left: u32,
    vel: f32,
    locks: Values,
}

struct Pad {
    /// La que suena y la que se está apagando.
    voices: [Voice; 2],
    now: usize,
    /// El último paso con su condición ya resuelta, y si pasó (un bit por
    /// paso, el más nuevo abajo).
    decided: i64,
    passed: u64,
    /// La última condición: la miran PRE y el pad de al lado (NEI).
    pre: bool,
    retrig: Option<Retrig>,
    roll: Option<Roll>,
    lfo: Lfo,
    /// El paso que se grabó recién: el secuenciador no lo repite.
    taken: Option<i64>,
    hits: u32,
    light: f32,
}

#[derive(Clone, Copy)]
enum What {
    Hit { step: usize, vel: f32, gate: u32 },
    Lock { step: usize },
    Roll,
    Midi(MidiMsg),
}

#[derive(Clone, Copy)]
struct Event {
    frame: usize,
    pad: usize,
    what: What,
}

/// El sample que se escucha desde el navegador.
struct Audition {
    sample: Arc<Sample>,
    pos: f64,
    /// Baja de 1 a 0 cuando se corta.
    fade: f32,
    stop: bool,
}

pub(crate) struct TeledrumzRt {
    cmds: Consumer<Cmd>,
    back: Producer<Back>,
    shared: Arc<Shared>,
    patterns: Vec<Arc<Pattern>>,
    kits: Vec<Arc<Kit>>,
    /// Los samples, por lugar; el último es el que se prueba.
    pool: Vec<Option<Arc<Sample>>>,
    pads: [Pad; TRACKS],
    events: Vec<Event>,
    mutes: [bool; TRACKS],
    xfade: u8,
    /// El crossfader se movió: lo que suena tiene que releerse.
    moved: bool,
    pattern: usize,
    queued: Option<usize>,
    /// Anda con el transporte del host.
    run: bool,
    recording: bool,
    fill: bool,
    /// Pidieron volver a empezar.
    restart: bool,
    /// La negra en la que arrancó el pattern (puede estar por venir).
    start: Option<f64>,
    last_beat: f64,
    sends: Option<Sends>,
    audition: Option<Audition>,
    age: u64,
    rng: u32,
    sr: f32,
    tempo: f64,
    a4: f32,
}

/// Cada cuántas negras se puede pasar al pattern en cola.
fn change_beats(p: &Pattern) -> f64 {
    let step = step_beats(p.speed);
    match CHANGES[(p.change as usize).min(CHANGES.len() - 1)] {
        0 if p.per_track && p.length == 0 => (0..TRACKS)
            .map(|t| {
                let (len, speed) = p.track_clock(t);
                len as f64 * step_beats(speed)
            })
            .fold(step, f64::max),
        0 => p.length.max(1) as f64 * step,
        n => n as f64 * step,
    }
}

impl TeledrumzRt {
    pub(crate) fn new(cmds: Consumer<Cmd>, back: Producer<Back>, shared: Arc<Shared>, patterns: Vec<Arc<Pattern>>, kits: Vec<Arc<Kit>>) -> Self {
        Self {
            cmds,
            back,
            shared,
            patterns,
            kits,
            pool: (0..=POOL).map(|_| None).collect(),
            pads: std::array::from_fn(|t| Pad {
                voices: [Voice::default(); 2],
                now: 0,
                decided: -1,
                passed: 0,
                pre: false,
                retrig: None,
                roll: None,
                lfo: Lfo::new((t as u32 + 1).wrapping_mul(0x9e37_79b1)),
                taken: None,
                hits: 0,
                light: 0.0,
            }),
            events: Vec::with_capacity(EVENTS),
            mutes: [false; TRACKS],
            xfade: 0,
            moved: false,
            pattern: 0,
            queued: None,
            run: true,
            recording: false,
            fill: false,
            restart: false,
            start: None,
            last_beat: -1.0,
            sends: None,
            audition: None,
            age: 0,
            rng: 0x9e37_79b9,
            sr: 48_000.0,
            tempo: 120.0,
            a4: 440.0,
        }
    }

    fn random(&mut self, below: u32) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) % below
    }

    fn kit_index(&self) -> usize {
        (self.patterns[self.pattern].kit as usize).min(KITS - 1)
    }

    // ---------- órdenes de la UI ----------

    fn apply(&mut self, cmd: Cmd, playing: bool) {
        match cmd {
            // Siempre hay lugar para devolver: se miró antes de sacar la orden.
            Cmd::Pattern(p, new) => {
                let old = std::mem::replace(&mut self.patterns[p], new);
                let _ = self.back.push(Back::Pattern(old));
            }
            Cmd::Kit(k, new) => {
                let old = std::mem::replace(&mut self.kits[k], new);
                let (kit, xfade) = (&self.kits[k], self.xfade);
                for v in self.pads.iter_mut().flat_map(|p| &mut p.voices).filter(|v| v.active && v.kit == k) {
                    v.follow(kit, xfade);
                }
                let _ = self.back.push(Back::Kit(old));
            }
            Cmd::Sample(slot, new) => {
                if let Some(old) = std::mem::replace(&mut self.pool[slot], new) {
                    self.pads.iter_mut().flat_map(|p| &mut p.voices).for_each(|v| v.forget(slot));
                    let _ = self.back.push(Back::Sample(old));
                }
            }
            Cmd::Audition(sample) => match sample {
                Some(sample) => {
                    if let Some(old) = self.audition.replace(Audition { sample, pos: 0.0, fade: 1.0, stop: false }) {
                        let _ = self.back.push(Back::Sample(old.sample));
                    }
                }
                None => self.audition.iter_mut().for_each(|a| a.stop = true),
            },
            Cmd::Mute { pad, on } => self.mutes[pad] = on,
            Cmd::SelectPattern(p) => {
                if playing && self.start.is_some() {
                    self.queued = (p != self.pattern).then_some(p);
                } else {
                    (self.pattern, self.queued) = (p, None);
                }
            }
            Cmd::Run(on) => {
                self.run = on;
                if !on {
                    self.halt();
                }
            }
            Cmd::Record(on) => self.recording = on,
            Cmd::Fill(on) => self.fill = on,
            Cmd::Xfade(x) => {
                self.moved |= self.xfade != x;
                self.xfade = x;
            }
            Cmd::Hit { pad, vel, locks } => {
                self.live_hit(pad, vel as f32 / 127.0, &locks, 0.0);
                let _ = self.back.push(Back::Locks(locks));
            }
            Cmd::Lift(pad) => self.pads[pad].roll = None,
            Cmd::Turn { pad, param, value } => {
                let (k, xfade) = (self.kit_index(), self.xfade);
                let kit = &self.kits[k];
                let p = &mut self.pads[pad];
                let v = &mut p.voices[p.now];
                if v.active && v.kit == k {
                    v.locks[param as usize] = value;
                    v.follow(kit, xfade);
                }
            }
            Cmd::Restart => self.restart = self.start.is_some(),
            Cmd::Panic => {
                self.halt();
                for p in &mut self.pads {
                    p.roll = None;
                    p.voices.iter_mut().for_each(Voice::cut);
                }
            }
        }
    }

    /// Los pads vuelven a contar desde el principio.
    fn rewind(&mut self) {
        for p in &mut self.pads {
            (p.decided, p.passed, p.pre, p.retrig, p.taken) = (-1, 0, false, None, None);
        }
    }

    /// El secuenciador para. Lo que suena termina solo.
    fn halt(&mut self) {
        self.start = None;
        if let Some(next) = self.queued.take() {
            self.pattern = next;
        }
        for (p, pos) in self.pads.iter_mut().zip(&self.shared.pos) {
            p.retrig = None;
            p.voices.iter_mut().for_each(Voice::release);
            pos.store((-1.0f32).to_bits(), Ordering::Relaxed);
        }
    }

    // ---------- golpes ----------

    fn hit(&mut self, pad: usize, vel: f32, locks: &Values, gate: u32) {
        if self.mutes[pad] {
            return;
        }
        let k = self.kit_index();
        let kit = Arc::clone(&self.kits[k]);
        let group = |pad: usize, locks: &Values| resolve(&kit, pad, locks, 0, Param::Choke) as u8;
        let mine = group(pad, locks);
        if mine > 0 {
            for other in (0..TRACKS).filter(|&o| o != pad && group(o, &EMPTY_LOCKS) == mine) {
                self.pads[other].voices.iter_mut().for_each(Voice::cut);
            }
        }
        self.age += 1;
        let block = Block { tempo: self.tempo, level: 1.0, a4: self.a4, pool: &self.pool };
        let p = &mut self.pads[pad];
        // Si el paso dispara todo, es una voz nueva y la de antes se corta. Si
        // no, sigue la misma.
        let whole = [Param::Tsyn, Param::Tsmp, Param::Tflt].iter().all(|&t| locks[t as usize] != 0);
        if whole || !p.voices[p.now].active {
            p.voices[p.now].cut();
            p.now ^= 1;
            p.voices[p.now].active = false;
        }
        let (lfo, now) = (p.lfo, p.now);
        p.voices[now].start(k, &kit, pad, &Hit { vel, gate, age: self.age }, locks, self.xfade, &lfo, &block, self.sr);
        p.hits = p.hits.wrapping_add(1);
        self.shared.hits[pad].store(p.hits, Ordering::Relaxed);
    }

    /// Lo que dura la nota de un paso, en muestras.
    fn gate(&self, locks: &Values, step: f64) -> u32 {
        let len = match locks[Param::Len as usize] {
            NO_LOCK => Param::Len.default_value(),
            v => v,
        };
        let beats = self.tempo / 60.0 / self.sr as f64;
        len_steps(len).map_or(u32::MAX, |s| ((s as f64 * step / beats) as u32).max(1))
    }

    /// Un golpe a mano. `ahead`: en cuántas negras, desde el principio del bloque.
    fn live_hit(&mut self, pad: usize, vel: f32, locks: &Values, ahead: f64) {
        let clock = self.patterns[self.pattern].clock(pad);
        let gate = self.gate(locks, clock.step);
        self.hit(pad, vel, locks, gate);
        let rate = locks[Param::Rate as usize];
        let roll = (rate != NO_LOCK && rate > 0).then(|| 4.0 / RETRIG_RATES[(rate as usize - 1).min(RETRIG_RATES.len() - 1)] as f64);
        self.pads[pad].roll = roll.map(|every| Roll {
            wait: every * 60.0 / self.tempo.max(1.0) * self.sr as f64,
            left: ((ROLL_BEATS / every) as u32).max(1),
            vel,
            locks: *locks,
        });
        let Some(start) = self.start.filter(|_| self.recording) else { return };
        let beat = self.last_beat + ahead - start;
        if beat < 0.0 {
            return;
        }
        let pattern = &self.patterns[self.pattern];
        let (k, _) = clock.at(beat);
        // El paso que le queda más cerca, contando el swing.
        let far = |k: i64| beat - clock.time(k) - pattern.swing_of(clock.step_of(k).0) * clock.step;
        let k = if far(k).abs() <= far(k + 1).abs() { k } else { k + 1 };
        let micro = ((far(k) / clock.step * 24.0).round() as i8).clamp(-MICRO_MAX, MICRO_MAX);
        self.pads[pad].taken = Some(k);
        let level = (vel * 127.0).round() as u8;
        let _ = self.back.push(Back::Hit { pattern: self.pattern, pad, step: clock.step_of(k).0, micro, vel: level, note: locks[Param::Note as usize], rate });
    }

    fn midi_in(&mut self, msg: MidiMsg, ahead: f64) {
        let [_, note, vel] = msg.data;
        if msg.is_note_on() && msg.channel() == Some(MIDI_CHANNEL) {
            if let Some(pad) = pad_for_note(note) {
                self.live_hit(pad, vel as f32 / 127.0, &EMPTY_LOCKS, ahead);
            }
        } else if msg.kind() == 0xC0 && msg.channel() == Some(PROGRAM_CHANNEL) && (note as usize) < PATTERNS {
            self.apply(Cmd::SelectPattern(note as usize), true);
        }
    }

    // ---------- secuencia ----------

    /// Resuelve la condición de los pasos del pad hasta `k`, en orden.
    fn decide(&mut self, pattern: &Pattern, t: usize, clock: &Clock, k: i64, change: Option<f64>) -> bool {
        // Cambió el largo, la velocidad o el lugar del transporte: desde acá.
        let st = &mut self.pads[t];
        if k > st.decided + 4 || k < st.decided - 60 {
            (st.decided, st.passed) = (k - 1, 0);
        }
        while self.pads[t].decided < k {
            let at = self.pads[t].decided + 1;
            let (step, lap) = clock.step_of(at);
            let trig = &pattern.tracks[t].trigs[step];
            let pass = trig.kind != TrigKind::Off && {
                let (prob, cond) = (trig.get(Param::Prob) as u32, trig.get(Param::Cond));
                let chance = self.random(100);
                let nei = t > 0 && self.pads[t - 1].pre;
                let last = change.is_some_and(|c| c - clock.time(at) <= clock.len as f64 * clock.step + 1e-6);
                let met = match cond {
                    COND_FILL => self.fill,
                    COND_NOT_FILL => !self.fill,
                    COND_LAST => last,
                    COND_NOT_LAST => !last,
                    c => cond_passes(c, lap, self.pads[t].pre, nei, chance),
                };
                // PRE y su contraria no cuentan: repiten lo de antes.
                if cond != 0 && !matches!(cond, 3 | 4) {
                    self.pads[t].pre = met;
                }
                met && self.random(100) < prob
            };
            let st = &mut self.pads[t];
            st.passed = st.passed << 1 | pass as u64;
            st.decided = at;
        }
        self.pads[t].passed >> (self.pads[t].decided - k) & 1 != 0
    }

    fn push(&mut self, frame: usize, pad: usize, what: What) {
        if self.events.len() < EVENTS {
            self.events.push(Event { frame, pad, what });
        }
    }

    /// Junta lo que el pad `t` toca entre `from` y `to` (muestras del bloque).
    #[allow(clippy::too_many_arguments)]
    fn collect(&mut self, pattern: &Pattern, t: usize, tr: &Transport, start: f64, from: usize, to: usize, change: Option<f64>) {
        let bpf = tr.beats_per_frame;
        let frame_of = |beat: f64| ((start + beat - tr.beat) / bpf - 1e-3).ceil();
        let inside = |f: f64| f >= from as f64 && f < to as f64;
        let clock = pattern.clock(t);
        let track = &pattern.tracks[t];
        let first = clock.at((tr.beat_at(from) - start).max(0.0)).0;
        let last = clock.at((tr.beat_at(to) - start).max(0.0)).0 + 1;
        // Con swing y microtiming un paso puede caer casi dos más adelante.
        for k in (first - 2).max(0)..=last {
            let (step, _) = clock.step_of(k);
            let trig = &track.trigs[step];
            if !self.decide(pattern, t, &clock, k, change) {
                continue;
            }
            let late = pattern.swing_of(step) + if trig.kind == TrigKind::Hit { trig.micro as f64 / 24.0 } else { 0.0 };
            // Lo adelantado del primer paso no tiene antes: va en el arranque.
            let at = (clock.time(k) + late * clock.step).max(0.0);
            let f = frame_of(at);
            if !inside(f) {
                continue;
            }
            if trig.kind == TrigKind::Lock {
                self.push(f as usize, t, What::Lock { step });
                continue;
            }
            if self.pads[t].taken == Some(k) {
                continue;
            }
            let rate = trig.get(Param::Rate);
            if rate > 0 {
                let every = 4.0 / RETRIG_RATES[(rate as usize - 1).min(RETRIG_RATES.len() - 1)] as f64;
                let count = len_steps(trig.get(Param::Rlen)).map_or(u32::MAX, |s| ((s as f64 * clock.step / every - 1e-6).ceil() as u32).max(1));
                self.pads[t].retrig = Some(Retrig { from: at, every, next: 0, count, step });
            } else {
                self.pads[t].retrig = None;
                let gate = self.gate(&trig.locks, clock.step);
                self.push(f as usize, t, What::Hit { step, vel: trig.strength(pattern.accent), gate });
            }
        }
        while let Some(r) = self.pads[t].retrig {
            let f = frame_of(r.from + r.next as f64 * r.every);
            if f >= to as f64 {
                break;
            }
            if r.next >= r.count {
                self.pads[t].retrig = None;
                break;
            }
            self.pads[t].retrig = Some(Retrig { next: r.next + 1, ..r });
            if f < from as f64 {
                continue;
            }
            let trig = &track.trigs[r.step];
            // El fundido: entra o se va a lo largo de las repeticiones.
            let fade = (trig.get(Param::Vfad) as f32 - 64.0) / 64.0;
            let along = if r.count > 1 && r.count < u32::MAX { r.next as f32 / (r.count - 1) as f32 } else { 0.0 };
            let level = if fade < 0.0 { 1.0 + fade * along } else { 1.0 - fade * (1.0 - along) };
            let gate = ((r.every / bpf * 0.9) as u32).max(1);
            self.push(f as usize, t, What::Hit { step: r.step, vel: trig.strength(pattern.accent) * level.clamp(0.0, 1.0), gate });
        }
    }

    /// Las repeticiones de los pads apretados que caen entre `from` y `to`.
    fn rolls(&mut self, from: usize, to: usize) {
        for t in 0..TRACKS {
            let Some(mut r) = self.pads[t].roll else { continue };
            // Recién ahora se suelta la que terminó: su último golpe lee sus valores.
            if r.left == 0 {
                self.pads[t].roll = None;
                continue;
            }
            while r.left > 0 && r.wait < (to - from) as f64 {
                self.push(from + r.wait.max(0.0) as usize, t, What::Roll);
                let rate = RETRIG_RATES[(r.locks[Param::Rate as usize] as usize - 1).min(RETRIG_RATES.len() - 1)] as f64;
                r.wait += 4.0 / rate * 60.0 / self.tempo.max(1.0) * self.sr as f64;
                r.left -= 1;
            }
            r.wait -= (to - from) as f64;
            self.pads[t].roll = Some(r);
        }
    }

    fn fire(&mut self, e: &Event, tr: &Transport) {
        match e.what {
            What::Hit { step, vel, gate } => {
                let locks = self.patterns[self.pattern].tracks[e.pad].trigs[step].locks;
                self.hit(e.pad, vel, &locks, gate);
            }
            What::Lock { step } => {
                let locks = self.patterns[self.pattern].tracks[e.pad].trigs[step].locks;
                let k = self.kit_index();
                let (kit, xfade) = (&self.kits[k], self.xfade);
                let p = &mut self.pads[e.pad];
                let v = &mut p.voices[p.now];
                if v.active && v.kit == k {
                    v.locks = locks;
                    v.follow(kit, xfade);
                }
            }
            What::Roll => {
                if let Some(r) = self.pads[e.pad].roll {
                    let gate = self.gate(&r.locks, 0.25);
                    self.hit(e.pad, r.vel, &r.locks, gate);
                }
            }
            What::Midi(msg) => self.midi_in(msg, e.frame as f64 * tr.beats_per_frame),
        }
    }

    // ---------- audio ----------

    fn render(&mut self, l: &mut [f32], r: &mut [f32], from: usize, to: usize) {
        if from >= to {
            return;
        }
        let k = self.kit_index();
        // Los LFO libres andan siempre: su fase no depende de si algo suena.
        let secs = (to - from) as f32 / self.sr;
        for (p, s) in self.pads.iter_mut().zip(&self.kits[k].sounds) {
            p.lfo.advance(lfo_hz(s.values[Param::Spd as usize] as f32, s.values[Param::Mul as usize] as f32, self.tempo), secs);
        }
        let Some(sends) = &mut self.sends else { return };
        let mut at = from;
        while at < to {
            let n = CONTROL.min(to - at);
            let mut mix = Mix::SILENT;
            let mut any = false;
            for p in &mut self.pads {
                let mut peak = 0.0f32;
                for v in p.voices.iter_mut().filter(|v| v.active) {
                    any = true;
                    let level = (self.kits[v.kit].sends[Send::Level as usize] as f32 / 100.0).powi(2);
                    v.render(&mut mix, n, &Block { tempo: self.tempo, level, a4: self.a4, pool: &self.pool });
                    peak = peak.max(v.peak);
                }
                p.light = p.light.max(peak);
            }
            if any {
                for (side, out) in [&mut *l, &mut *r].into_iter().enumerate() {
                    for (o, x) in out[at..at + n].iter_mut().zip(&mix.main[side]) {
                        *o += x;
                    }
                    for (bus, send) in mix.send.iter().enumerate() {
                        sends.bus(bus, side)[at..at + n].copy_from_slice(&send[side][..n]);
                    }
                }
            }
            at += n;
        }
    }

    /// Un tramo del bloque en el que no cambia el pattern.
    fn stretch(&mut self, ctx: &mut ProcessContext, from: usize, to: usize) {
        let tr = *ctx.transport;
        self.events.clear();
        for e in ctx.midi_in {
            let frame = (e.frame as usize).min(ctx.out_l.len().saturating_sub(1));
            if (from..to).contains(&frame) {
                self.push(frame, 0, What::Midi(e.msg));
            }
        }
        if let Some(start) = self.start {
            let pattern = Arc::clone(&self.patterns[self.pattern]);
            let change = self.queued.map(|_| {
                let every = change_beats(&pattern);
                (((tr.beat_at(from) - start) / every + 1e-9).floor() + 1.0) * every
            });
            for t in 0..TRACKS {
                self.collect(&pattern, t, &tr, start, from, to, change);
            }
        }
        self.rolls(from, to);
        // Estable y sin pedir memoria: los de un mismo momento, en orden de pad.
        let mut events = std::mem::take(&mut self.events);
        for i in 1..events.len() {
            let mut j = i;
            while j > 0 && events[j - 1].frame > events[j].frame {
                events.swap(j - 1, j);
                j -= 1;
            }
        }
        let mut at = from;
        for e in &events {
            self.render(ctx.out_l, ctx.out_r, at, e.frame);
            at = e.frame;
            self.fire(e, &tr);
        }
        self.render(ctx.out_l, ctx.out_r, at, to);
        self.events = events;
    }

    fn publish(&mut self, tr: &Transport, frames: usize) {
        let sh = &self.shared;
        let now = tr.beat_at(frames);
        let pattern = &self.patterns[self.pattern];
        // La luz de un pad baja a la mitad en unos 60 ms.
        let fall = (-(frames as f32) / self.sr * 11.5).exp();
        let mut voices = 0;
        for (t, p) in self.pads.iter_mut().enumerate() {
            voices += p.voices.iter().filter(|v| v.active).count();
            sh.lights[t].store(p.light.to_bits(), Ordering::Relaxed);
            p.light *= fall;
            let pos = self.start.filter(|&s| s <= now).map_or(-1.0, |s| {
                let clock = pattern.clock(t);
                let (k, part) = clock.at(now - s);
                clock.step_of(k).0 as f32 + part as f32
            });
            sh.pos[t].store(pos.to_bits(), Ordering::Relaxed);
        }
        sh.voices.store(voices as i32, Ordering::Relaxed);
        sh.pattern.store(self.pattern as i32, Ordering::Relaxed);
        sh.queued.store(self.queued.map_or(-1, |q| q as i32), Ordering::Relaxed);
        sh.armed.store(self.start.is_some_and(|s| s > now), Ordering::Relaxed);
        sh.listening.store(self.audition.is_some(), Ordering::Relaxed);
    }
}

impl Machine for TeledrumzRt {
    fn name(&self) -> &str {
        "teledrumz"
    }

    fn prepare(&mut self, sample_rate: f32, max_block: usize) {
        self.sr = sample_rate;
        self.sends = Some(Sends::new(sample_rate, max_block));
    }

    fn tuning(&mut self, a4: f32) {
        self.a4 = a4;
    }

    fn process(&mut self, ctx: &mut ProcessContext) {
        let tr = *ctx.transport;
        self.tempo = tr.tempo;
        // Cada orden puede devolver memoria y un aviso: sin lugar para eso,
        // las órdenes esperan.
        while self.back.slots() > 64 {
            let Ok(cmd) = self.cmds.pop() else { break };
            self.apply(cmd, tr.playing);
        }
        if std::mem::take(&mut self.moved) {
            for v in self.pads.iter_mut().flat_map(|p| &mut p.voices).filter(|v| v.active) {
                v.follow(&self.kits[v.kit], self.xfade);
            }
        }
        ctx.out_l.fill(0.0);
        ctx.out_r.fill(0.0);
        let frames = ctx.frames();
        if self.sends.as_ref().is_none_or(|s| s.room() < frames) {
            return;
        }
        if let Some(s) = &mut self.sends {
            s.clear(frames);
        }

        if tr.playing && self.run && tr.beats_per_frame > 0.0 {
            if self.start.is_none() || tr.beat < self.last_beat - 1e-6 {
                // Arranca con el compás: el que empieza o, si ya empezó, el
                // que sigue. Con el transporte recién puesto, ya.
                let bar = tr.beat / 4.0;
                let fresh = self.last_beat < 0.0 || tr.beat < self.last_beat - 1e-6;
                self.start = Some(if fresh { (bar + 1e-9).floor() * 4.0 } else { (bar - 1e-9).ceil() * 4.0 });
                self.rewind();
            }
            if std::mem::take(&mut self.restart) {
                self.start = Some((tr.beat * 4.0 - 1e-6).ceil() / 4.0);
                self.rewind();
            }
        } else if self.start.is_some() {
            self.halt();
        }
        self.last_beat = if tr.playing { tr.beat } else { -1.0 };

        let mut from = 0;
        while let (Some(start), Some(next)) = (self.start, self.queued) {
            // El pattern en cola entra en la próxima marca que caiga adentro.
            let every = change_beats(&self.patterns[self.pattern]);
            let laps = ((tr.beat_at(from) - start) / every - 1e-6).ceil().max(1.0);
            let f = ((start + laps * every - tr.beat) / tr.beats_per_frame - 1e-3).ceil();
            if f >= frames as f64 {
                break;
            }
            let at = (f.max(0.0) as usize).max(from);
            self.stretch(ctx, from, at);
            (self.pattern, self.queued, self.start) = (next, None, Some(start + laps * every));
            self.rewind();
            from = at;
        }
        self.stretch(ctx, from, frames);

        let values = self.kits[self.kit_index()].sends;
        if let Some(s) = &mut self.sends {
            s.process(ctx.out_l, ctx.out_r, &values, tr.tempo);
        }
        self.publish(&tr, frames);
    }

    fn render_cue(&mut self, l: &mut [f32], r: &mut [f32]) {
        let Some(a) = &mut self.audition else { return };
        let speed = a.sample.sample_rate as f64 / self.sr as f64;
        let fall = 1.0 / (0.003 * self.sr);
        for (l, r) in l.iter_mut().zip(r) {
            let i = a.pos as usize;
            if i >= a.sample.len() || a.fade <= 0.0 {
                // Si no hay lugar para devolverlo, espera callado: no se libera acá.
                if self.back.slots() > 0
                    && let Some(old) = self.audition.take()
                {
                    let _ = self.back.push(Back::Sample(old.sample));
                }
                return;
            }
            let (x, y) = a.sample.frame(i);
            *l += x * a.fade;
            *r += y * a.fade;
            a.pos += speed;
            if a.stop {
                a.fade -= fall;
            }
        }
    }
}
