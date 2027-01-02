//! Mitad de tiempo real: el secuenciador, el reparto de voces y los envíos.
//!
//! Cada pista cuenta sus pasos desde que arrancó el pattern (`start`, en
//! negras). Con eso cada nota tiene su momento exacto, con su microtiming, y
//! en cada bloque se juntan las que caen adentro, se ordenan y se tocan.

use crate::model::*;
use crate::sends::Sends;
use crate::synth::{BlockCtx, CONTROL, Lfo, Mix, NoteOn, Voice, lfo_hz, warm_up};
use crate::{Back, Cmd, Shared};
use rtrb::{Consumer, Producer};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_core::{Machine, MidiMsg, ProcessContext, Transport};
use tele_seq::cond_passes;

/// Voces robadas que todavía se están apagando.
const FADES: usize = VOICES;
/// Eventos que entran en un bloque.
const EVENTS: usize = 512;
/// Notas tocadas a mano que se pueden estar grabando a la vez.
const TAKES: usize = 16;
/// El largo que termina con la nota siguiente.
const UNTIL_NEXT: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Slot {
    voice: Voice,
    pattern: usize,
    /// Tocada a mano: la suelta su note off.
    live: bool,
    /// Del secuenciador y sin fin: la suelta el trig siguiente de la pista.
    endless: bool,
}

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
struct TrackState {
    /// El último paso con su condición ya resuelta, y si pasó (un bit por
    /// paso, el más nuevo abajo).
    decided: i64,
    passed: u64,
    /// La última condición: la miran PRE y la pista de al lado (NEI).
    pre: bool,
    retrig: Option<Retrig>,
    last_pitch: Option<f32>,
    lfos: [Lfo; LFOS],
}

#[derive(Clone, Copy)]
enum What {
    /// La nota `note` del paso `step`; `vel` ya con el fundido del retrig.
    Note { step: usize, note: usize, vel: f32, gate: u32, first: bool },
    Lock { step: usize },
    Midi(MidiMsg),
}

#[derive(Clone, Copy)]
struct Event {
    frame: usize,
    track: usize,
    what: What,
}

/// Una nota que se está grabando.
#[derive(Clone, Copy)]
struct Take {
    track: usize,
    note: u8,
    at: f64,
    /// El paso al que fue: si todavía no llegó, el secuenciador no la repite.
    k: i64,
    held: bool,
}

pub(crate) struct TelefemmeRt {
    cmds: Consumer<Cmd>,
    back: Producer<Back>,
    shared: Arc<Shared>,
    patterns: Vec<Arc<Pattern>>,
    slots: Box<[Slot; VOICES]>,
    fades: Box<[Voice; FADES]>,
    next_fade: usize,
    tracks: [TrackState; TRACKS],
    events: Vec<Event>,
    takes: [Option<Take>; TAKES],
    mutes: [bool; TRACKS],
    channels: Channels,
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
    age: u64,
    rng: u32,
    sr: f32,
    tempo: f64,
    a4: f32,
}

/// Cómo cuenta una pista: cuánto dura un paso, su largo y, si todas vuelven a
/// empezar juntas, cada cuánto.
#[derive(Clone, Copy)]
struct Clock {
    step: f64,
    len: usize,
    /// Negras de una vuelta entera y pasos que entran en ella.
    period: Option<(f64, i64)>,
}

impl Clock {
    fn of(p: &Pattern, t: usize) -> Self {
        let (len, speed) = p.track_clock(t);
        let step = step_beats(speed);
        let period = (p.per_track && p.length > 0).then(|| {
            let beats = p.length as f64 * step_beats(p.speed);
            (beats, ((beats / step - 1e-6).ceil() as i64).max(1))
        });
        Self { step, len, period }
    }

    /// Cuándo empieza el paso `k`, en negras desde el arranque.
    fn time(&self, k: i64) -> f64 {
        match self.period {
            Some((beats, steps)) => k.div_euclid(steps) as f64 * beats + k.rem_euclid(steps) as f64 * self.step,
            None => k as f64 * self.step,
        }
    }

    /// Por qué paso va a las `beat` negras, con su fracción.
    fn at(&self, beat: f64) -> (i64, f64) {
        let (base, rest) = match self.period {
            Some((beats, steps)) => {
                let lap = (beat / beats + 1e-9).floor();
                (lap as i64 * steps, beat - lap * beats)
            }
            None => (0, beat),
        };
        let x = rest / self.step;
        let k = (x + 1e-7).floor();
        (base + k as i64, (x - k).max(0.0))
    }

    /// El paso del pattern y la vuelta de la pista.
    fn step_of(&self, k: i64) -> (usize, u32) {
        let len = self.len as i64;
        match self.period {
            Some((_, steps)) => {
                let (lap, at) = (k.div_euclid(steps), k.rem_euclid(steps));
                ((at % len) as usize, (lap * ((steps + len - 1) / len) + at / len) as u32)
            }
            None => (k.rem_euclid(len) as usize, k.div_euclid(len) as u32),
        }
    }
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

impl TelefemmeRt {
    pub(crate) fn new(cmds: Consumer<Cmd>, back: Producer<Back>, shared: Arc<Shared>, patterns: Vec<Arc<Pattern>>) -> Self {
        let slot = Slot { voice: Voice::default(), pattern: 0, live: false, endless: false };
        Self {
            cmds,
            back,
            shared,
            patterns,
            slots: Box::new([slot; VOICES]),
            fades: Box::new([Voice::default(); FADES]),
            next_fade: 0,
            tracks: std::array::from_fn(|t| TrackState {
                decided: -1,
                passed: 0,
                pre: false,
                retrig: None,
                last_pitch: None,
                lfos: std::array::from_fn(|n| Lfo::new(((t * LFOS + n + 1) as u32).wrapping_mul(0x9e37_79b1))),
            }),
            events: Vec::with_capacity(EVENTS),
            takes: [None; TAKES],
            mutes: [false; TRACKS],
            channels: default_channels(),
            pattern: 0,
            queued: None,
            run: true,
            recording: false,
            fill: false,
            restart: false,
            start: None,
            last_beat: -1.0,
            sends: None,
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

    // ---------- órdenes de la UI ----------

    fn apply(&mut self, cmd: Cmd, playing: bool) {
        match cmd {
            Cmd::Pattern(p, new) => {
                let old = std::mem::replace(&mut self.patterns[p], new);
                // Lo que está sonando sigue a las perillas.
                for s in self.slots.iter_mut().filter(|s| s.voice.active && s.pattern == p) {
                    let t = s.voice.track;
                    let (a, b) = (&old.tracks[t], &self.patterns[p].tracks[t]);
                    if !Arc::ptr_eq(a, b) && a.values != b.values {
                        s.voice.follow(&b.values);
                    }
                }
                // Hay lugar: se miró antes de sacar la orden de la cola.
                let _ = self.back.push(Back::Pattern(old));
            }
            Cmd::Mute { track, on } => {
                self.mutes[track] = on;
                if on {
                    self.release(track, |_| true);
                }
            }
            Cmd::SelectPattern(p) => {
                if playing && self.start.is_some() {
                    self.queued = (p != self.pattern).then_some(p);
                } else {
                    (self.pattern, self.queued) = (p, None);
                }
            }
            Cmd::Channel { track, channel } => {
                // El note off va a llegar por el canal de antes: se suelta acá.
                if self.channels[track] != channel {
                    self.release(track, |s| s.live);
                }
                self.channels[track] = channel;
            }
            Cmd::Run(on) => {
                self.run = on;
                if !on {
                    self.halt();
                }
            }
            Cmd::Record(on) => self.recording = on,
            Cmd::Fill(on) => self.fill = on,
            Cmd::Note { track, note, vel, locks } => {
                self.live_on(track, note, vel, &locks, 0.0);
                let _ = self.back.push(Back::Locks(locks));
            }
            Cmd::NoteOff { track, note } => self.live_off(track, note, 0.0),
            Cmd::Restart => self.restart = self.start.is_some(),
            Cmd::Panic => {
                self.halt();
                for t in 0..TRACKS {
                    self.release(t, |_| true);
                }
            }
        }
    }

    /// Las pistas vuelven a contar desde el principio.
    fn rewind(&mut self) {
        for st in &mut self.tracks {
            (st.decided, st.passed, st.pre, st.retrig) = (-1, 0, false, None);
        }
        self.takes = [None; TAKES];
    }

    /// El secuenciador para: se sueltan sus notas, no las tocadas a mano.
    fn halt(&mut self) {
        self.start = None;
        if let Some(next) = self.queued.take() {
            self.pattern = next;
        }
        for t in 0..TRACKS {
            self.tracks[t].retrig = None;
            self.release(t, |s| !s.live);
            self.shared.pos[t].store((-1.0f32).to_bits(), Ordering::Relaxed);
        }
    }

    fn release(&mut self, track: usize, which: impl Fn(&Slot) -> bool) {
        for s in self.slots.iter_mut().filter(|s| s.voice.active && s.voice.track == track) {
            if which(s) {
                s.voice.release();
            }
        }
    }

    // ---------- voces ----------

    /// Un lugar para una nota nueva: uno libre o, si no hay, el de la voz más
    /// baja de las que ya se soltaron, o la más vieja. La que estaba se apaga
    /// en 3 ms.
    fn allocate(&mut self) -> usize {
        if let Some(i) = self.slots.iter().position(|s| !s.voice.active) {
            return i;
        }
        let steal = (0..VOICES)
            .min_by(|&a, &b| {
                let key = |i: usize| {
                    let v = &self.slots[i].voice;
                    if v.is_releasing() { (0, v.loudness(), 0) } else { (1, 0.0, v.age) }
                };
                let (a, b) = (key(a), key(b));
                a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2))
            })
            .unwrap_or(0);
        self.fade_out(steal);
        steal
    }

    fn fade_out(&mut self, slot: usize) {
        let mut old = self.slots[slot].voice;
        if old.active {
            old.kill();
            self.fades[self.next_fade] = old;
            self.next_fade = (self.next_fade + 1) % FADES;
        }
    }

    fn play(&mut self, track: usize, note: u8, vel: f32, locks: &Values, gate: u32, live: bool) {
        if self.mutes[track] {
            return;
        }
        let pattern = Arc::clone(&self.patterns[self.pattern]);
        let values = &pattern.tracks[track].values;
        let v = |p: Param| crate::synth::resolve(values, locks, p);
        let mode = v(Param::Play);
        // Las voces que tiene la pista: el unísono no puede usar más, y una
        // nota de más corta la más vieja.
        let own = match v(Param::Vcs) as usize {
            0 => VOICES,
            n => n,
        };
        let voices = (v(Param::Uni) as usize + 1).min(own);
        // Medido en un Digitone: abre con el cuadrado, hasta medio semitono.
        let spread = (v(Param::Sprd) as f32 / 127.0).powi(2);
        let glide = (v(Param::Port) != 0).then_some(self.tracks[track].last_pitch).flatten();
        self.tracks[track].last_pitch = Some(note as f32);
        self.shared.last_note[track].store(note as u32, Ordering::Relaxed);
        self.age += 1;

        let prev = self.slots.iter().filter(|s| s.voice.active && s.voice.track == track).max_by_key(|s| s.voice.age).map(|s| s.voice);
        let mine = |s: &Slot| s.voice.active && s.voice.track == track;
        let tied = mode == 2 && self.slots.iter().any(|s| mine(s) && !s.voice.is_releasing());
        for u in 0..voices {
            let place = if voices == 1 { 0.0 } else { u as f32 / (voices - 1) as f32 * 2.0 - 1.0 };
            let on = NoteOn {
                track,
                note,
                velocity: vel,
                gate,
                age: self.age,
                glide_from: glide,
                detune: place * spread * 0.5,
                pan: place * spread,
                gain: 1.0 / (voices as f32).sqrt(),
            };
            // Mono: la pista usa siempre las mismas voces.
            let mut earlier = self.slots.iter().enumerate().filter(|(_, s)| mine(s) && s.voice.age < self.age);
            let old = if mode != 0 {
                earlier.next().map(|(i, _)| i)
            } else if self.slots.iter().filter(|s| mine(s)).count() >= own {
                earlier.min_by_key(|(_, s)| s.voice.age).map(|(i, _)| i)
            } else {
                None
            };
            let i = match old {
                Some(i) if tied => {
                    let s = &mut self.slots[i];
                    s.voice.slide_to(&on, values, locks);
                    (s.pattern, s.live, s.endless) = (self.pattern, live, gate == UNTIL_NEXT && !live);
                    continue;
                }
                Some(i) => {
                    if v(Param::Arst) != 0 {
                        self.fade_out(i);
                    }
                    i
                }
                None => self.allocate(),
            };
            let s = &mut self.slots[i];
            s.voice.start(&on, values, locks, &self.tracks[track].lfos, prev.as_ref(), self.sr);
            (s.pattern, s.live, s.endless) = (self.pattern, live, gate == UNTIL_NEXT && !live);
        }
    }

    // ---------- en vivo ----------

    fn live_on(&mut self, track: usize, note: u8, vel: u8, locks: &Values, ahead: f64) {
        self.play(track, note, vel as f32 / 127.0, locks, UNTIL_NEXT, true);
        let Some(start) = self.start.filter(|_| self.recording) else { return };
        let beat = self.last_beat + ahead - start;
        if beat < 0.0 {
            return;
        }
        let clock = Clock::of(&self.patterns[self.pattern], track);
        let (k, part) = clock.at(beat);
        let (k, part) = if part > 0.5 { (k + 1, part - 1.0) } else { (k, part) };
        let take = Take { track, note, at: beat, k, held: true };
        let free = self.takes.iter().position(|t| t.is_none_or(|t| !t.held && t.k < k)).unwrap_or(0);
        self.takes[free] = Some(take);
        let micro = ((part * 24.0).round() as i8).clamp(-MICRO_MAX, MICRO_MAX);
        let _ = self.back.push(Back::On { pattern: self.pattern, track, step: clock.step_of(k).0, micro, note, vel });
    }

    fn live_off(&mut self, track: usize, note: u8, ahead: f64) {
        self.release(track, |s| s.live && s.voice.note == note);
        let (start, now) = (self.start, self.last_beat + ahead);
        let step = Clock::of(&self.patterns[self.pattern], track).step;
        for t in self.takes.iter_mut().flatten().filter(|t| t.held && t.track == track && t.note == note) {
            t.held = false;
            if let Some(start) = start {
                let _ = self.back.push(Back::Off { track, note, steps: ((now - start - t.at) / step) as f32 });
            }
        }
    }

    fn midi_in(&mut self, msg: MidiMsg, ahead: f64) {
        let Some(channel) = msg.channel() else { return };
        let [_, note, vel] = msg.data;
        match msg.kind() {
            kind @ (0x80 | 0x90) => {
                // Dos pistas con el mismo canal suenan juntas.
                for t in 0..TRACKS {
                    if self.channels[t] != channel + 1 {
                        continue;
                    }
                    if kind == 0x90 && vel > 0 {
                        self.live_on(t, note, vel, &EMPTY_LOCKS, ahead);
                    } else {
                        self.live_off(t, note, ahead);
                    }
                }
            }
            0xC0 if channel == PROGRAM_CHANNEL && (note as usize) < PATTERNS => self.apply(Cmd::SelectPattern(note as usize), true),
            _ => {}
        }
    }

    // ---------- secuencia ----------

    /// Resuelve la condición de los pasos de la pista hasta `k`, en orden.
    fn decide(&mut self, pattern: &Pattern, t: usize, clock: &Clock, k: i64, change: Option<f64>) -> bool {
        // Cambió el largo, la velocidad o el lugar del transporte: desde acá.
        let st = &mut self.tracks[t];
        if k > st.decided + 4 || k < st.decided - 60 {
            (st.decided, st.passed) = (k - 1, 0);
        }
        while self.tracks[t].decided < k {
            let at = self.tracks[t].decided + 1;
            let (step, lap) = clock.step_of(at);
            let trig = &pattern.tracks[t].trigs[step];
            let pass = trig.kind != TrigKind::Off && {
                let v = |p: Param| crate::synth::resolve(&pattern.tracks[t].values, &trig.locks, p);
                let (prob, cond) = (v(Param::Prob) as u32, v(Param::Cond));
                let chance = self.random(100);
                let nei = t > 0 && self.tracks[t - 1].pre;
                let last = change.is_some_and(|c| c - clock.time(at) <= clock.len as f64 * clock.step + 1e-6);
                let met = match cond {
                    COND_FILL => self.fill,
                    COND_NOT_FILL => !self.fill,
                    COND_LAST => last,
                    COND_NOT_LAST => !last,
                    c => cond_passes(c, lap, self.tracks[t].pre, nei, chance),
                };
                if cond != 0 {
                    // PRE y su contraria no cuentan: repiten lo de antes.
                    if !matches!(cond, 3 | 4) {
                        self.tracks[t].pre = met;
                    }
                }
                met && self.random(100) < prob
            };
            let st = &mut self.tracks[t];
            st.passed = st.passed << 1 | pass as u64;
            st.decided = at;
        }
        self.tracks[t].passed >> (self.tracks[t].decided - k) & 1 != 0
    }

    fn push(&mut self, frame: usize, track: usize, what: What) {
        if self.events.len() < EVENTS {
            self.events.push(Event { frame, track, what });
        }
    }

    /// Junta lo que la pista `t` toca entre `from` y `to` (muestras del bloque).
    #[allow(clippy::too_many_arguments)]
    fn collect(&mut self, pattern: &Pattern, t: usize, tr: &Transport, start: f64, from: usize, to: usize, change: Option<f64>) {
        let bpf = tr.beats_per_frame;
        let frame_of = |beat: f64| ((start + beat - tr.beat) / bpf - 1e-3).ceil();
        let inside = |f: f64| f >= from as f64 && f < to as f64;
        let clock = Clock::of(pattern, t);
        let track = &pattern.tracks[t];
        let frames = clock.step / bpf;
        let first = clock.at((tr.beat_at(from) - start).max(0.0)).0;
        let last = clock.at((tr.beat_at(to) - start).max(0.0)).0 + 1;
        for k in (first - 1).max(0)..=last {
            let (step, _) = clock.step_of(k);
            let trig = &track.trigs[step];
            let passed = self.decide(pattern, t, &clock, k, change);
            if !passed {
                continue;
            }
            let v = |p: Param| crate::synth::resolve(&track.values, &trig.locks, p);
            if trig.kind == TrigKind::Lock {
                let f = frame_of(clock.time(k));
                if inside(f) {
                    self.push(f as usize, t, What::Lock { step });
                }
                continue;
            }
            let mut head = true;
            for (i, ev) in trig.notes().iter().enumerate() {
                let at = clock.time(k) + ev.micro as f64 / 24.0 * clock.step;
                // Lo adelantado del primer paso no tiene antes: va en el arranque.
                let f = frame_of(at.max(0.0));
                if !inside(f) {
                    continue;
                }
                let note = if ev.note == NO_LOCK { track.values[Param::Note as usize] } else { ev.note };
                if self.takes.iter().flatten().any(|take| take.track == t && take.note == note && take.k == k) {
                    continue;
                }
                let vel = if ev.vel == NO_LOCK { track.values[Param::Vel as usize] } else { ev.vel } as f32 / 127.0;
                let len = if ev.len == NO_LOCK { track.values[Param::Len as usize] } else { ev.len };
                let gate = len_steps(len).map_or(UNTIL_NEXT, |s| ((s as f64 * frames) as u32).max(1));
                if v(Param::Rtrg) != 0 {
                    // Las repeticiones van solas, desde la primera nota.
                    if head {
                        let every = 4.0 / RETRIG_RATES[(v(Param::Rate) as usize).min(RETRIG_RATES.len() - 1)] as f64;
                        let count = len_steps(v(Param::Rlen)).map_or(u32::MAX, |s| ((s as f64 * clock.step / every - 1e-6).ceil() as u32).max(1));
                        self.tracks[t].retrig = Some(Retrig { from: at.max(0.0), every, next: 0, count, step });
                    }
                } else {
                    self.tracks[t].retrig = None;
                    self.push(f as usize, t, What::Note { step, note: i, vel, gate, first: head });
                }
                head = false;
            }
        }
        while let Some(r) = self.tracks[t].retrig {
            let f = frame_of(r.from + r.next as f64 * r.every);
            if f >= to as f64 {
                break;
            }
            if r.next >= r.count {
                self.tracks[t].retrig = None;
                break;
            }
            self.tracks[t].retrig = Some(Retrig { next: r.next + 1, ..r });
            if f < from as f64 {
                continue;
            }
            let trig = &track.trigs[r.step];
            // El fundido: entra o se va a lo largo de las repeticiones.
            let fade = (crate::synth::resolve(&track.values, &trig.locks, Param::Vfad) as f32 - 64.0) / 64.0;
            let along = if r.count > 1 && r.count < u32::MAX { r.next as f32 / (r.count - 1) as f32 } else { 0.0 };
            let level = if fade < 0.0 { 1.0 + fade * along } else { 1.0 - fade * (1.0 - along) };
            for (i, ev) in trig.notes().iter().enumerate() {
                let vel = if ev.vel == NO_LOCK { track.values[Param::Vel as usize] } else { ev.vel } as f32 / 127.0;
                let gate = ((r.every / bpf * 0.9) as u32).max(1);
                self.push(f as usize, t, What::Note { step: r.step, note: i, vel: vel * level.clamp(0.0, 1.0), gate, first: i == 0 });
            }
        }
    }

    fn fire(&mut self, e: &Event, tr: &Transport) {
        let pattern = Arc::clone(&self.patterns[self.pattern]);
        let track = &pattern.tracks[e.track];
        match e.what {
            What::Note { step, note, vel, gate, first } => {
                let trig = &track.trigs[step];
                let Some(ev) = trig.notes().get(note) else { return };
                let n = if ev.note == NO_LOCK { track.values[Param::Note as usize] } else { ev.note };
                if first {
                    self.release(e.track, |s| s.endless);
                }
                self.play(e.track, n, vel, &trig.locks, gate, false);
            }
            What::Lock { step } => {
                let locks = &track.trigs[step].locks;
                for s in self.slots.iter_mut().filter(|s| s.voice.active && s.voice.track == e.track) {
                    s.voice.locks = *locks;
                    s.voice.follow(&track.values);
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
        let pattern = Arc::clone(&self.patterns[self.pattern]);
        // Los LFO libres andan siempre: su fase no depende de si algo suena.
        let secs = (to - from) as f32 / self.sr;
        for (st, track) in self.tracks.iter_mut().zip(&pattern.tracks) {
            for (n, l) in st.lfos.iter_mut().enumerate() {
                let v = |f: usize| track.values[lfo(n, f)] as f32;
                l.advance(lfo_hz(v(LFO_SPD), v(LFO_MULT), self.tempo), secs);
            }
        }
        let gain = |v: u8| (v as f32 / 100.0).powi(2);
        let Some(sends) = &mut self.sends else { return };
        let mut at = from;
        while at < to {
            let n = CONTROL.min(to - at);
            let mut mix = Mix::SILENT;
            let mut any = false;
            let patterns = &self.patterns;
            let mut voice = |v: &mut Voice, p: usize| {
                if v.active {
                    any = true;
                    let level = gain(patterns[p].tracks[v.track].level) * gain(patterns[p].sends[Send::Level as usize]);
                    v.render(&mut mix, n, &BlockCtx { tempo: self.tempo, level, a4: self.a4 });
                }
            };
            for s in self.slots.iter_mut() {
                voice(&mut s.voice, s.pattern);
            }
            for v in self.fades.iter_mut() {
                voice(v, self.pattern);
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
        // Estable y sin pedir memoria: los de un mismo momento, en orden de pista.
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

    fn publish(&self, tr: &Transport, frames: usize) {
        let sh = &self.shared;
        let active = || self.slots.iter().filter(|s| s.voice.active);
        sh.voices.store(active().count() as i32, Ordering::Relaxed);
        let now = tr.beat_at(frames);
        for t in 0..TRACKS {
            sh.track_voices[t].store(active().filter(|s| s.voice.track == t && !s.voice.is_releasing()).count() as i32, Ordering::Relaxed);
            let pos = self.start.filter(|&s| s <= now).map_or(-1.0, |s| {
                let clock = Clock::of(&self.patterns[self.pattern], t);
                let (k, part) = clock.at(now - s);
                clock.step_of(k).0 as f32 + part as f32
            });
            sh.pos[t].store(pos.to_bits(), Ordering::Relaxed);
        }
        sh.pattern.store(self.pattern as i32, Ordering::Relaxed);
        sh.queued.store(self.queued.map_or(-1, |q| q as i32), Ordering::Relaxed);
        sh.running.store(self.run, Ordering::Relaxed);
        sh.armed.store(self.start.is_some_and(|s| s > now), Ordering::Relaxed);
    }
}

impl Machine for TelefemmeRt {
    fn name(&self) -> &str {
        "telefemme"
    }

    fn prepare(&mut self, sample_rate: f32, max_block: usize) {
        self.sr = sample_rate;
        self.sends = Some(Sends::new(sample_rate, max_block));
        warm_up();
    }

    fn tuning(&mut self, a4: f32) {
        self.a4 = a4;
    }

    fn process(&mut self, ctx: &mut ProcessContext) {
        let tr = *ctx.transport;
        self.tempo = tr.tempo;
        // Cada orden puede devolver memoria y varios avisos: sin lugar para
        // eso, las órdenes esperan.
        while self.back.slots() > 64 {
            let Ok(cmd) = self.cmds.pop() else { break };
            self.apply(cmd, tr.playing);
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

        let t = teleplug::Transport { sample_rate: self.sr, tempo: tr.tempo, beat: tr.beat, playing: tr.playing };
        let values = self.patterns[self.pattern].sends;
        if let Some(s) = &mut self.sends {
            s.process(ctx.out_l, ctx.out_r, &values, &t);
        }
        self.publish(&tr, frames);
    }
}
