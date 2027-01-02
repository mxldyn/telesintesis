//! Mitad de tiempo real: el secuenciador, las teclas y la voz.
//!
//! Los pasos se cuentan desde que arrancó el pattern (`start`, en negras). Con
//! eso cada nota tiene su momento exacto, con su swing y su microtiming, y en
//! cada bloque se juntan las que caen adentro, se ordenan y se tocan.

use crate::model::*;
use crate::synth::{Block, Mono, NoteOn};
use crate::{Back, Cmd, Shared};
use rtrb::{Consumer, Producer};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_core::{AudioIn, Machine, MidiMsg, ProcessContext, Transport};

/// Eventos que entran en un bloque.
const EVENTS: usize = 256;
/// Teclas apretadas que se recuerdan (para volver a la anterior).
const HELD: usize = 16;
/// Notas tocadas a mano que se pueden estar grabando a la vez.
const TAKES: usize = 8;
/// Un note on con más velocity que esto lleva acento.
const ACCENT_VEL: u8 = 110;

/// Un trig que repite.
#[derive(Clone, Copy)]
struct Retrig {
    from: f64,
    every: f64,
    /// La repetición que sigue y cuántas son.
    next: u32,
    count: u32,
    step: usize,
}

#[derive(Clone, Copy)]
enum What {
    /// La nota del paso; `vel` ya con el fundido del retrig.
    Note { step: usize, vel: f32, gate: u32, repeat: bool },
    Lock { step: usize },
    /// Una nota que no pasó su condición: la que venía ligada termina acá.
    Cut,
    Midi(MidiMsg),
}

#[derive(Clone, Copy)]
struct Event {
    frame: usize,
    what: What,
}

/// Una nota que se está grabando.
#[derive(Clone, Copy)]
struct Take {
    note: u8,
    at: f64,
    /// El paso al que fue: si todavía no llegó, el secuenciador no la repite.
    k: i64,
    held: bool,
}

#[derive(Clone, Copy)]
struct Key {
    note: u8,
    vel: u8,
}

pub(crate) struct TeletaurRt {
    cmds: Consumer<Cmd>,
    back: Producer<Back>,
    shared: Arc<Shared>,
    patterns: Vec<Arc<Pattern>>,
    mono: Mono,
    events: Vec<Event>,
    takes: [Option<Take>; TAKES],
    /// Las teclas apretadas, en orden.
    held: [Key; HELD],
    held_len: usize,
    /// Lo que suena es del secuenciador.
    from_seq: bool,
    /// El último trig tenía slide: la próxima nota se liga.
    tied: bool,
    /// Lo que entra de afuera, en mono.
    ext: Vec<f32>,
    input: (u8, u8),
    channel: u8,
    mute: bool,
    pattern: usize,
    queued: Option<usize>,
    /// El último paso con su condición ya resuelta, y si pasó (un bit por
    /// paso, el más nuevo abajo).
    decided: i64,
    passed: u64,
    /// La última condición: la miran PRE y NEI.
    pre: bool,
    retrig: Option<Retrig>,
    /// Anda con el transporte del host.
    run: bool,
    recording: bool,
    fill: bool,
    /// Pidieron volver a empezar.
    restart: bool,
    /// La negra en la que arrancó el pattern (puede estar por venir).
    start: Option<f64>,
    last_beat: f64,
    rng: u32,
    sr: f32,
    a4: f32,
}

fn clock_of(p: &Pattern) -> Clock {
    Clock::new(p.len(), step_beats(p.speed), None)
}

/// Cada cuántas negras se puede pasar al pattern en cola.
fn change_beats(p: &Pattern) -> f64 {
    let step = step_beats(p.speed);
    match CHANGES[(p.change as usize).min(CHANGES.len() - 1)] {
        0 => p.len() as f64 * step,
        n => n as f64 * step,
    }
}

impl TeletaurRt {
    pub(crate) fn new(cmds: Consumer<Cmd>, back: Producer<Back>, shared: Arc<Shared>, patterns: Vec<Arc<Pattern>>) -> Self {
        Self {
            cmds,
            back,
            shared,
            patterns,
            mono: Mono::new(48_000.0),
            events: Vec::with_capacity(EVENTS),
            takes: [None; TAKES],
            held: [Key { note: 0, vel: 0 }; HELD],
            held_len: 0,
            from_seq: false,
            tied: false,
            ext: Vec::new(),
            input: (0, 0),
            channel: DEFAULT_CHANNEL,
            mute: false,
            pattern: 0,
            queued: None,
            decided: -1,
            passed: 0,
            pre: false,
            retrig: None,
            run: true,
            recording: false,
            fill: false,
            restart: false,
            start: None,
            last_beat: -1.0,
            rng: 0x9e37_79b9,
            sr: 48_000.0,
            a4: 440.0,
        }
    }

    fn random(&mut self, below: u32) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) % below
    }

    // ---------- órdenes de la UI ----------

    fn apply(&mut self, cmd: Cmd, playing: bool) {
        match cmd {
            Cmd::Pattern(p, new) => {
                let old = std::mem::replace(&mut self.patterns[p], new);
                // Lo que está sonando sigue a las perillas.
                if p == self.pattern && old.values != self.patterns[p].values {
                    self.mono.follow(&self.patterns[p].values);
                }
                // Hay lugar: se miró antes de sacar la orden de la cola.
                let _ = self.back.push(Back::Pattern(old));
            }
            Cmd::SelectPattern(p) => {
                if playing && self.start.is_some() {
                    self.queued = (p != self.pattern).then_some(p);
                } else {
                    (self.pattern, self.queued) = (p, None);
                }
            }
            Cmd::Input(l, r) => self.input = (l, r),
            Cmd::Channel(channel) => {
                // El note off va a llegar por el canal de antes: se suelta acá.
                if self.channel != channel {
                    self.drop_keys();
                }
                self.channel = channel;
            }
            Cmd::Mute(on) => {
                self.mute = on;
                if on {
                    (self.tied, self.retrig) = (false, None);
                    self.mono.release();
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
            Cmd::Note { note, vel, accent, locks } => self.live_on(note, vel, accent, &locks, 0.0),
            Cmd::NoteOff(note) => self.live_off(note, 0.0),
            Cmd::Restart => self.restart = self.start.is_some(),
            Cmd::Panic => {
                self.halt();
                self.drop_keys();
                self.mono.release();
            }
        }
    }

    /// Los pasos vuelven a contar desde el principio.
    fn rewind(&mut self) {
        (self.decided, self.passed, self.pre, self.retrig) = (-1, 0, false, None);
        self.takes = [None; TAKES];
        // Un slide sólo sigue si el primer paso lo recibe.
        if self.tied && !self.patterns[self.pattern].trigs[0].is_note() {
            self.cut();
        }
    }

    /// El secuenciador para: se suelta su nota, no la tocada a mano.
    fn halt(&mut self) {
        self.start = None;
        if let Some(next) = self.queued.take() {
            self.pattern = next;
        }
        self.retrig = None;
        self.cut();
        if self.from_seq {
            self.mono.release();
        }
        self.shared.pos.store((-1.0f32).to_bits(), Ordering::Relaxed);
    }

    /// Termina una nota que esperaba ligarse.
    fn cut(&mut self) {
        if std::mem::take(&mut self.tied) && self.from_seq {
            self.mono.release();
        }
    }

    // ---------- en vivo ----------

    fn drop_keys(&mut self) {
        if std::mem::take(&mut self.held_len) > 0 && !self.from_seq {
            self.mono.release();
        }
    }

    /// Cuál de las teclas apretadas suena.
    fn chosen(&self) -> Option<Key> {
        let keys = &self.held[..self.held_len];
        match self.patterns[self.pattern].values[Param::Prio as usize] {
            0 => keys.iter().min_by_key(|k| k.note),
            1 => keys.iter().max_by_key(|k| k.note),
            _ => keys.last(),
        }
        .copied()
    }

    fn live_on(&mut self, note: u8, vel: u8, accent: bool, locks: &Values, ahead: f64) {
        let before = self.chosen().filter(|_| !self.from_seq);
        if let Some(i) = self.held[..self.held_len].iter().position(|k| k.note == note) {
            self.held.copy_within(i + 1..self.held_len, i);
            self.held_len -= 1;
        } else if self.held_len == HELD {
            self.held.copy_within(1.., 0);
            self.held_len -= 1;
        }
        self.held[self.held_len] = Key { note, vel };
        self.held_len += 1;
        if self.chosen().is_some_and(|k| k.note == note) && !self.mute {
            let pattern = Arc::clone(&self.patterns[self.pattern]);
            let on = NoteOn { note, velocity: vel as f32 / 127.0, accent: amount(&pattern, accent), legato: before.is_some(), gate: u32::MAX };
            self.mono.note_on(on, &pattern.values, locks);
            (self.from_seq, self.tied) = (false, false);
        }
        self.take(note, vel, accent, before.is_some(), ahead);
    }

    fn live_off(&mut self, note: u8, ahead: f64) {
        if let Some(i) = self.held[..self.held_len].iter().position(|k| k.note == note) {
            let before = self.chosen();
            self.held.copy_within(i + 1..self.held_len, i);
            self.held_len -= 1;
            match self.chosen() {
                _ if self.from_seq => {}
                None => self.mono.release(),
                // Se soltó la que sonaba: vuelve a otra de las apretadas, ligada.
                Some(k) if before.is_some_and(|b| b.note == note) && !self.mute => {
                    let pattern = Arc::clone(&self.patterns[self.pattern]);
                    let on = NoteOn { note: k.note, velocity: k.vel as f32 / 127.0, accent: 0.0, legato: true, gate: u32::MAX };
                    self.mono.note_on(on, &pattern.values, &EMPTY_LOCKS);
                }
                Some(_) => {}
            }
        }
        let (start, now) = (self.start, self.last_beat + ahead);
        let step = step_beats(self.patterns[self.pattern].speed);
        for t in self.takes.iter_mut().flatten().filter(|t| t.held && t.note == note) {
            t.held = false;
            if let Some(start) = start {
                let _ = self.back.push(Back::Off { note, steps: ((now - start - t.at) / step) as f32 });
            }
        }
    }

    /// Anota una nota tocada a mano, si se está grabando.
    fn take(&mut self, note: u8, vel: u8, accent: bool, tied: bool, ahead: f64) {
        let Some(start) = self.start.filter(|_| self.recording) else { return };
        let beat = self.last_beat + ahead - start;
        if beat < 0.0 {
            return;
        }
        let pattern = Arc::clone(&self.patterns[self.pattern]);
        let clock = clock_of(&pattern);
        // El paso que le queda más cerca, contando el swing.
        let at = clock.at(beat).0;
        let far = |k: i64| beat - clock.time(k) - pattern.swing_of(clock.step_of(k).0) * clock.step;
        let k = [at, at + 1].into_iter().min_by(|a, b| far(*a).abs().total_cmp(&far(*b).abs())).unwrap_or(at);
        let free = self.takes.iter().position(|t| t.is_none_or(|t| !t.held && t.k < k)).unwrap_or(0);
        self.takes[free] = Some(Take { note, at: beat, k, held: true });
        let micro = ((far(k) / clock.step * 24.0).round() as i8).clamp(-MICRO_MAX, MICRO_MAX);
        let _ = self.back.push(Back::On { pattern: self.pattern, step: clock.step_of(k).0, micro, note, vel, accent, tied });
    }

    fn midi_in(&mut self, msg: MidiMsg, ahead: f64) {
        let Some(channel) = msg.channel() else { return };
        let [_, a, b] = msg.data;
        if msg.kind() == 0xC0 && channel == PROGRAM_CHANNEL && (a as usize) < PATTERNS {
            self.apply(Cmd::SelectPattern(a as usize), true);
        }
        if channel + 1 != self.channel {
            return;
        }
        match msg.kind() {
            0x90 if b > 0 => self.live_on(a, b, b > ACCENT_VEL, &EMPTY_LOCKS, ahead),
            0x80 | 0x90 => self.live_off(a, ahead),
            0xE0 => {
                let x = (a as i32 | (b as i32) << 7) - 8192;
                self.mono.set_bend(x as f32 / if x < 0 { 8192.0 } else { 8191.0 });
            }
            _ => {}
        }
    }

    // ---------- secuencia ----------

    /// Resuelve la condición de los pasos hasta `k`, en orden.
    fn decide(&mut self, pattern: &Pattern, clock: &Clock, k: i64, change: Option<f64>) -> bool {
        // Cambió el largo, la velocidad o el lugar del transporte: desde acá.
        if k > self.decided + 4 || k < self.decided - 60 {
            (self.decided, self.passed) = (k - 1, 0);
        }
        while self.decided < k {
            let at = self.decided + 1;
            let (step, lap) = clock.step_of(at);
            let trig = &pattern.trigs[step];
            let pass = trig.kind != TrigKind::Off && {
                let (prob, cond) = (trig.get(Param::Prob) as u32, trig.get(Param::Cond));
                let chance = self.random(100);
                let last = change.is_some_and(|c| c - clock.time(at) <= clock.len as f64 * clock.step + 1e-6);
                // Sin pista de al lado, NEI es lo contrario de PRE: el otro camino.
                let met = match cond {
                    COND_FILL => self.fill,
                    COND_NOT_FILL => !self.fill,
                    COND_LAST => last,
                    COND_NOT_LAST => !last,
                    c => cond_passes(c, lap, self.pre, !self.pre, chance),
                };
                // PRE, NEI y sus contrarias no cuentan: repiten lo de antes.
                if cond != 0 && !(3..=6).contains(&cond) {
                    self.pre = met;
                }
                met && self.random(100) < prob
            };
            self.passed = self.passed << 1 | pass as u64;
            self.decided = at;
        }
        self.passed >> (self.decided - k) & 1 != 0
    }

    fn push(&mut self, frame: usize, what: What) {
        if self.events.len() < EVENTS {
            self.events.push(Event { frame, what });
        }
    }

    /// Junta lo que el pattern toca entre `from` y `to` (muestras del bloque).
    fn collect(&mut self, pattern: &Pattern, tr: &Transport, start: f64, from: usize, to: usize, change: Option<f64>) {
        let bpf = tr.beats_per_frame;
        let frame_of = |beat: f64| ((start + beat - tr.beat) / bpf - 1e-3).ceil();
        let inside = |f: f64| f >= from as f64 && f < to as f64;
        let clock = clock_of(pattern);
        let frames = clock.step / bpf;
        let first = clock.at((tr.beat_at(from) - start).max(0.0)).0;
        let last = clock.at((tr.beat_at(to) - start).max(0.0)).0 + 1;
        // Con swing y microtiming un paso puede caer casi dos más adelante.
        for k in (first - 2).max(0)..=last {
            let (step, _) = clock.step_of(k);
            let trig = &pattern.trigs[step];
            let passed = self.decide(pattern, &clock, k, change);
            if trig.kind == TrigKind::Off {
                continue;
            }
            let late = |t: &Trig, step: usize| pattern.swing_of(step) + if t.is_note() { t.micro as f64 / 24.0 } else { 0.0 };
            let at = clock.time(k) + late(trig, step) * clock.step;
            // Lo adelantado del primer paso no tiene antes: va en el arranque.
            let f = frame_of(at.max(0.0));
            if !inside(f) {
                continue;
            }
            let f = f as usize;
            if trig.kind == TrigKind::Lock {
                if passed {
                    self.push(f, What::Lock { step });
                }
                continue;
            }
            if !passed {
                self.push(f, What::Cut);
                continue;
            }
            if self.takes.iter().flatten().any(|t| t.note == trig.note && t.k == k) {
                continue;
            }
            let vel = trig.vel as f32 / 127.0;
            let rate = trig.get(Param::Rtrg) as usize;
            if rate > 0 {
                let every = 4.0 / RETRIG_RATES[(rate - 1).min(RETRIG_RATES.len() - 1)] as f64;
                let count = len_steps(trig.get(Param::Rlen)).map_or(u32::MAX, |s| ((s as f64 * clock.step / every - 1e-6).ceil() as u32).max(1));
                self.retrig = Some(Retrig { from: at.max(0.0), every, next: 0, count, step });
            } else {
                self.retrig = None;
                let gate = if trig.slide { u32::MAX } else { len_steps(trig.len).map_or(u32::MAX, |s| ((s as f64 * frames) as u32).max(1)) };
                self.push(f, What::Note { step, vel, gate, repeat: false });
            }
        }
        while let Some(r) = self.retrig {
            let f = frame_of(r.from + r.next as f64 * r.every);
            if f >= to as f64 {
                break;
            }
            if r.next >= r.count {
                self.retrig = None;
                break;
            }
            self.retrig = Some(Retrig { next: r.next + 1, ..r });
            if f < from as f64 {
                continue;
            }
            let trig = &pattern.trigs[r.step];
            // El fundido: entra o se va a lo largo de las repeticiones.
            let fade = (trig.get(Param::Vfad) as f32 - 64.0) / 64.0;
            let along = if r.count > 1 && r.count < u32::MAX { r.next as f32 / (r.count - 1) as f32 } else { 0.0 };
            let level = if fade < 0.0 { 1.0 + fade * along } else { 1.0 - fade * (1.0 - along) };
            // La última de un paso con slide también liga.
            let gate = if trig.slide && r.next + 1 == r.count { u32::MAX } else { ((r.every / bpf * 0.9) as u32).max(1) };
            self.push(f as usize, What::Note { step: r.step, vel: trig.vel as f32 / 127.0 * level.clamp(0.0, 1.0), gate, repeat: r.next > 0 });
        }
    }

    fn fire(&mut self, e: &Event, tr: &Transport) {
        let pattern = Arc::clone(&self.patterns[self.pattern]);
        match e.what {
            What::Note { step, vel, gate, repeat } => {
                if self.mute {
                    return;
                }
                let trig = &pattern.trigs[step];
                let legato = self.tied && !repeat;
                let on = NoteOn { note: trig.note, velocity: vel, accent: amount(&pattern, trig.accent), legato, gate };
                self.mono.note_on(on, &pattern.values, &trig.locks);
                (self.from_seq, self.tied) = (true, trig.slide && gate == u32::MAX);
            }
            What::Lock { step } => self.mono.lock(&pattern.values, &pattern.trigs[step].locks),
            What::Cut => self.cut(),
            What::Midi(msg) => self.midi_in(msg, e.frame as f64 * tr.beats_per_frame),
        }
    }

    // ---------- audio ----------

    fn render(&mut self, ctx: &mut ProcessContext, from: usize, to: usize) {
        if from >= to {
            return;
        }
        let tr = ctx.transport;
        let b = Block {
            tempo: tr.tempo as f32,
            beat: (tr.playing && tr.beats_per_frame > 0.0).then(|| (tr.beat_at(from), tr.beats_per_frame)),
            ext: self.ext.get(from..to).unwrap_or(&[]),
        };
        self.mono.render(&mut ctx.out_l[from..to], &mut ctx.out_r[from..to], &b);
    }

    /// Un tramo del bloque en el que no cambia el pattern.
    fn stretch(&mut self, ctx: &mut ProcessContext, from: usize, to: usize) {
        let tr = *ctx.transport;
        self.events.clear();
        if let Some(start) = self.start {
            let pattern = Arc::clone(&self.patterns[self.pattern]);
            let change = self.queued.map(|_| {
                let every = change_beats(&pattern);
                (((tr.beat_at(from) - start) / every + 1e-9).floor() + 1.0) * every
            });
            self.collect(&pattern, &tr, start, from, to, change);
        }
        for e in ctx.midi_in {
            let frame = (e.frame as usize).min(ctx.out_l.len().saturating_sub(1));
            if (from..to).contains(&frame) {
                self.push(frame, What::Midi(e.msg));
            }
        }
        // Estable y sin pedir memoria.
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
            self.render(ctx, at, e.frame);
            at = e.frame;
            self.fire(e, &tr);
        }
        self.render(ctx, at, to);
        self.events = events;
    }

    /// Lo que entra de afuera, en mono. Sin nada conectado, vacío.
    fn listen(&mut self, input: &AudioIn, frames: usize) {
        self.ext.clear();
        let (l, r) = self.input;
        let on = |c: u8| (c as usize).checked_sub(1).filter(|&c| input.has(c));
        if frames > self.ext.capacity() {
            return;
        }
        match (on(l), on(r)) {
            (Some(l), Some(r)) => self.ext.extend((0..frames).map(|i| (input.sample(l, i) + input.sample(r, i)) * 0.5)),
            (Some(c), None) | (None, Some(c)) => self.ext.extend((0..frames).map(|i| input.sample(c, i))),
            _ => {}
        }
    }

    fn publish(&self, tr: &Transport, frames: usize) {
        let sh = &self.shared;
        let now = tr.beat_at(frames);
        let pos = self.start.filter(|&s| s <= now).map_or(-1.0, |s| {
            let clock = clock_of(&self.patterns[self.pattern]);
            let (k, part) = clock.at(now - s);
            clock.step_of(k).0 as f32 + part as f32
        });
        sh.pos.store(pos.to_bits(), Ordering::Relaxed);
        sh.pattern.store(self.pattern as i32, Ordering::Relaxed);
        sh.queued.store(self.queued.map_or(-1, |q| q as i32), Ordering::Relaxed);
        sh.note.store(if self.mono.is_gate_on() { self.mono.current_note() as i32 } else { -1 }, Ordering::Relaxed);
        let cutoff = if self.mono.is_sounding() { self.mono.cutoff_now() } else { 0.0 };
        sh.cutoff.store(cutoff.to_bits(), Ordering::Relaxed);
    }
}

/// Cuánto acento lleva una nota del pattern.
fn amount(p: &Pattern, accent: bool) -> f32 {
    if accent { p.accent as f32 / DEFAULT_ACCENT as f32 } else { 0.0 }
}

impl Machine for TeletaurRt {
    fn name(&self) -> &str {
        "teletaur"
    }

    fn listens(&self) -> bool {
        true
    }

    fn prepare(&mut self, sample_rate: f32, max_block: usize) {
        self.sr = sample_rate;
        self.mono = Mono::new(sample_rate);
        self.mono.tune(self.a4);
        self.ext = Vec::with_capacity(max_block);
    }

    fn tuning(&mut self, a4: f32) {
        self.a4 = a4;
        self.mono.tune(a4);
    }

    fn process(&mut self, ctx: &mut ProcessContext) {
        let tr = *ctx.transport;
        // Cada orden puede devolver memoria y varios avisos: sin lugar para
        // eso, las órdenes esperan.
        while self.back.slots() > 32 {
            let Ok(cmd) = self.cmds.pop() else { break };
            self.apply(cmd, tr.playing);
        }
        ctx.out_l.fill(0.0);
        ctx.out_r.fill(0.0);
        let frames = ctx.frames();
        let input = ctx.audio_in;
        self.listen(&input, frames);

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
        self.publish(&tr, frames);
    }
}
