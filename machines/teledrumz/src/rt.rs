use crate::model::{Bank, EMPTY_LOCKS, MIDI_CHANNEL, PATTERNS, STEPS, TRACKS, UNACCENTED, Values, track_for_note};
use crate::synth::Voice;
use crate::{Cmd, Shared};
use rtrb::Consumer;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_core::{Machine, MidiMsg, ProcessContext};

const STEPS_PER_BEAT: f64 = 4.0;

/// Dos voces por pista: el golpe nuevo entra en una mientras la anterior se
/// apaga con un fundido corto (sin clics al redisparar).
#[derive(Default)]
struct Track {
    voices: [Voice; 2],
    next: usize,
}

impl Track {
    fn choke(&mut self) {
        for v in self.voices.iter_mut() {
            v.choke();
        }
    }
}

pub(crate) struct TeledrumzRt {
    cmds: Consumer<Cmd>,
    shared: Arc<Shared>,
    bank: Box<Bank>,
    tracks: [Track; TRACKS],
    mutes: [bool; TRACKS],
    pattern: usize,
    queued: Option<usize>,
    pos: usize,
    last_step: i64,
    sample_rate: f32,
}

impl TeledrumzRt {
    pub(crate) fn new(cmds: Consumer<Cmd>, shared: Arc<Shared>) -> Self {
        Self {
            cmds,
            shared,
            bank: Box::default(),
            tracks: Default::default(),
            mutes: [false; TRACKS],
            pattern: 0,
            queued: None,
            pos: 0,
            last_step: -1,
            sample_rate: 48_000.0,
        }
    }

    fn apply(&mut self, cmd: Cmd, playing: bool) {
        match cmd {
            Cmd::Trig { pattern, track, step, trig } => self.bank.patterns[pattern].trigs[track][step] = trig,
            Cmd::Length { pattern, length } => self.bank.patterns[pattern].length = length.clamp(1, STEPS as u8),
            Cmd::Sound { track, sound } => self.bank.kit[track] = sound,
            Cmd::Mute { track, on } => self.mutes[track] = on,
            Cmd::SelectPattern(p) if p < PATTERNS => {
                // Detenido cambia ya; tocando, al terminar el pattern actual.
                if playing {
                    self.queued = Some(p);
                } else {
                    self.pattern = p;
                    self.queued = None;
                }
            }
            Cmd::SelectPattern(_) => {}
            Cmd::Preview(track) => self.trigger(track, &EMPTY_LOCKS, true, 1.0),
        }
    }

    fn trigger(&mut self, t: usize, locks: &Values, accent: bool, velocity: f32) {
        if t >= TRACKS || self.mutes[t] {
            return;
        }
        let sound = self.bank.kit[t];
        let group = sound.choke_group(locks);
        if group > 0 {
            for (o, other) in self.tracks.iter_mut().enumerate() {
                if o != t && self.bank.kit[o].choke_group(&EMPTY_LOCKS) == group {
                    other.choke();
                }
            }
        }
        let track = &mut self.tracks[t];
        track.choke();
        let slot = track.next;
        track.next ^= 1;
        track.voices[slot].trigger(sound.hit(locks, accent, velocity), self.sample_rate);
    }

    fn fire_step(&mut self, first: bool) {
        if first {
            self.pos = 0;
        } else {
            self.pos += 1;
        }
        let length = self.bank.patterns[self.pattern].length.clamp(1, STEPS as u8) as usize;
        if self.pos >= length {
            self.pos = 0;
            if let Some(next) = self.queued.take() {
                self.pattern = next;
            }
        }
        self.shared.step.store(self.pos as i32, Ordering::Relaxed);
        for t in 0..TRACKS {
            let trig = self.bank.patterns[self.pattern].trigs[t][self.pos];
            if trig.on {
                self.trigger(t, &trig.locks, trig.accent, 1.0);
            }
        }
    }

    fn midi_in(&mut self, msg: MidiMsg) {
        if !msg.is_note_on() || msg.channel() != Some(MIDI_CHANNEL) {
            return;
        }
        let [_, note, vel] = msg.data;
        if let Some(t) = track_for_note(note) {
            // Ganancia final = velocity / 127; arriba de 100 además suena acentuado.
            let accent = vel > 100;
            let scale = if accent { 1.0 } else { UNACCENTED };
            self.trigger(t, &EMPTY_LOCKS, accent, vel as f32 / 127.0 / scale);
        }
    }

    fn render(&mut self, ctx: &mut ProcessContext, from: usize, to: usize) {
        if from >= to {
            return;
        }
        let (l, r) = (&mut ctx.out_l[from..to], &mut ctx.out_r[from..to]);
        for track in self.tracks.iter_mut() {
            for v in track.voices.iter_mut() {
                v.render(l, r);
            }
        }
    }
}

impl Machine for TeledrumzRt {
    fn name(&self) -> &str {
        "teledrumz"
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sample_rate = sample_rate;
    }

    fn process(&mut self, ctx: &mut ProcessContext) {
        let transport = *ctx.transport;
        while let Ok(cmd) = self.cmds.pop() {
            self.apply(cmd, transport.playing);
        }
        ctx.out_l.fill(0.0);
        ctx.out_r.fill(0.0);

        if !transport.playing && self.last_step >= 0 {
            self.last_step = -1;
            self.shared.step.store(-1, Ordering::Relaxed);
            if let Some(next) = self.queued.take() {
                self.pattern = next;
            }
        }

        let frames = ctx.frames();
        let midi_in = ctx.midi_in;
        let mut next_event = 0;
        let mut from = 0;
        for i in 0..frames {
            let step = if transport.playing {
                let abs = transport.step_at(i, STEPS_PER_BEAT);
                (abs != self.last_step).then_some(abs)
            } else {
                None
            };
            let has_event = midi_in.get(next_event).is_some_and(|e| e.frame as usize <= i);
            if step.is_none() && !has_event {
                continue;
            }
            self.render(ctx, from, i);
            from = i;
            if let Some(abs) = step {
                let first = self.last_step < 0;
                self.last_step = abs;
                self.fire_step(first);
            }
            while let Some(e) = midi_in.get(next_event).filter(|e| e.frame as usize <= i) {
                self.midi_in(e.msg);
                next_event += 1;
            }
        }
        self.render(ctx, from, frames);
        self.shared.pattern.store(self.pattern as i32, Ordering::Relaxed);
        self.shared.queued.store(self.queued.map_or(-1, |q| q as i32), Ordering::Relaxed);
    }
}
