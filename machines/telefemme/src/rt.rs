use crate::model::*;
use crate::synth::{CONTROL, Mods, NoteOn, Voice, lfo_hz};
use crate::{Cmd, Shared};
use rtrb::Consumer;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_core::{Machine, MidiMsg, ProcessContext};

const STEPS_PER_BEAT: f64 = 4.0;
/// Voces robadas que todavía se están apagando.
const FADES: usize = 4;

/// LFOs de una pista (corren libres, en Hz).
#[derive(Clone, Copy, Default)]
struct Lfo {
    phase: [f32; 2],
    hold: [f32; 2],
}

pub(crate) struct TelefemmeRt {
    cmds: Consumer<Cmd>,
    shared: Arc<Shared>,
    bank: Box<Bank>,
    voices: [Voice; VOICES],
    fades: [Voice; FADES],
    next_fade: usize,
    lfos: [Lfo; TRACKS],
    mutes: [bool; TRACKS],
    focus: usize,
    pattern: usize,
    queued: Option<usize>,
    pos: usize,
    /// Pasada del pattern desde el play (para las condiciones A:B).
    pass: u32,
    last_step: i64,
    age: u64,
    rng: u32,
    sample_rate: f32,
    tempo: f64,
}

impl TelefemmeRt {
    pub(crate) fn new(cmds: Consumer<Cmd>, shared: Arc<Shared>) -> Self {
        Self {
            cmds,
            shared,
            bank: Box::default(),
            voices: [Voice::default(); VOICES],
            fades: [Voice::default(); FADES],
            next_fade: 0,
            lfos: [Lfo::default(); TRACKS],
            mutes: [false; TRACKS],
            focus: 0,
            pattern: 0,
            queued: None,
            pos: 0,
            pass: 0,
            last_step: -1,
            age: 0,
            rng: 0x9e37_79b9,
            sample_rate: 48_000.0,
            tempo: 120.0,
        }
    }

    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1 << 24) as f32
    }

    fn apply(&mut self, cmd: Cmd, playing: bool) {
        match cmd {
            Cmd::Trig { pattern, track, step, trig } => self.bank.patterns[pattern].trigs[track][step] = trig,
            Cmd::Length { pattern, length } => self.bank.patterns[pattern].length = length.clamp(1, STEPS as u8),
            Cmd::Patch { track, values } => self.bank.patches[track] = values,
            Cmd::Mute { track, on } => {
                self.mutes[track] = on;
                if on {
                    self.release_track(track);
                }
            }
            Cmd::SelectPattern(p) if p < PATTERNS => {
                if playing {
                    self.queued = Some(p);
                } else {
                    self.pattern = p;
                    self.queued = None;
                }
            }
            Cmd::SelectPattern(_) => {}
            Cmd::Preview(track) => {
                let gate = self.step_frames() as u32 * 2;
                self.play(track, &EMPTY_LOCKS, None, None, gate);
            }
            Cmd::Focus(track) => self.focus = track.min(TRACKS - 1),
        }
    }

    fn step_frames(&self) -> f64 {
        60.0 / self.tempo / STEPS_PER_BEAT * self.sample_rate as f64
    }

    fn release_track(&mut self, track: usize) {
        for v in self.voices.iter_mut().filter(|v| v.active && v.track == track) {
            v.release();
        }
    }

    /// Voz para una nota nueva: una libre o, si no hay, la más vieja (mejor
    /// si ya está soltando), que se pasa a un slot de fundido.
    fn allocate(&mut self) -> usize {
        if let Some(i) = self.voices.iter().position(|v| !v.active) {
            return i;
        }
        let steal = (0..VOICES)
            .min_by_key(|&i| (!self.voices[i].is_releasing(), self.voices[i].age))
            .unwrap_or(0);
        let mut old = self.voices[steal];
        old.kill();
        self.fades[self.next_fade] = old;
        self.next_fade = (self.next_fade + 1) % FADES;
        steal
    }

    /// Toca la pista con los locks dados. `note`/`velocity` pisan los del
    /// patch (MIDI); `gate` en samples (`u32::MAX` = hasta note off).
    fn play(&mut self, track: usize, locks: &Values, note: Option<u8>, velocity: Option<f32>, gate: u32) {
        if self.mutes[track] {
            return;
        }
        let patch = &self.bank.patches[track];
        let values: Values = std::array::from_fn(|i| resolve(patch, locks, ALL_PARAMS[i]));
        let note = note.unwrap_or(values[Param::Note as usize]);
        let velocity = velocity.unwrap_or(values[Param::Vel as usize] as f32 / 127.0);
        let slot = self.allocate();
        self.age += 1;
        let on = NoteOn { track, note, velocity, gate, age: self.age };
        self.voices[slot].start(on, &values, self.sample_rate);
    }

    fn fire_step(&mut self, first: bool) {
        if first {
            self.pos = 0;
            self.pass = 0;
        } else {
            self.pos += 1;
        }
        let length = self.bank.patterns[self.pattern].length.clamp(1, STEPS as u8) as usize;
        if self.pos >= length {
            self.pos = 0;
            self.pass = self.pass.wrapping_add(1);
            if let Some(next) = self.queued.take() {
                self.pattern = next;
                self.pass = 0;
            }
        }
        self.shared.step.store(self.pos as i32, Ordering::Relaxed);
        let step_frames = self.step_frames();
        for t in 0..TRACKS {
            let trig = self.bank.patterns[self.pattern].trigs[t][self.pos];
            if !trig.on {
                continue;
            }
            let patch = &self.bank.patches[t];
            let cond = resolve(patch, &trig.locks, Param::Cond);
            let len = resolve(patch, &trig.locks, Param::Len);
            let r = self.random();
            if condition_passes(cond, self.pass, r) {
                // LEN en octavos de paso: 8 = una semicorchea.
                let gate = (len.max(1) as f64 / 8.0 * step_frames) as u32;
                self.play(t, &trig.locks, None, None, gate);
            }
        }
    }

    fn midi_in(&mut self, msg: MidiMsg) {
        if msg.channel() != Some(MIDI_CHANNEL) {
            return;
        }
        let [status, note, vel] = msg.data;
        let off = status & 0xF0 == 0x80 || (status & 0xF0 == 0x90 && vel == 0);
        if off {
            let focus = self.focus;
            for v in self.voices.iter_mut().filter(|v| v.active && v.track == focus && v.note == note && v.gate == u32::MAX) {
                v.release();
            }
        } else if msg.is_note_on() {
            self.play(self.focus, &EMPTY_LOCKS, Some(note), Some(vel as f32 / 127.0), u32::MAX);
        }
    }

    /// Modulación de los LFOs de la pista para un bloque de `n` frames.
    fn lfo_mods(&mut self, track: usize, n: usize) -> Mods {
        let patch = self.bank.patches[track];
        let mut m = Mods::default();
        let params = [
            (Param::L1sp, Param::L1dp, Param::L1ds, Param::L1wv),
            (Param::L2sp, Param::L2dp, Param::L2ds, Param::L2wv),
        ];
        for (k, (sp, dp, ds, wv)) in params.into_iter().enumerate() {
            let depth = patch[dp as usize] as f32 / 127.0;
            let dest = patch[ds as usize];
            let phase = self.lfos[track].phase[k];
            let next = phase + lfo_hz(patch[sp as usize]) * n as f32 / self.sample_rate;
            if next >= 1.0 && patch[wv as usize] == 4 {
                self.lfos[track].hold[k] = self.random() * 2.0 - 1.0;
            }
            self.lfos[track].phase[k] = next.fract();
            if depth == 0.0 || dest == 0 {
                continue;
            }
            let x = match patch[wv as usize] {
                1 => 1.0 - 4.0 * (phase - 0.5).abs(),
                2 => 2.0 * phase - 1.0,
                3 => if phase < 0.5 { 1.0 } else { -1.0 },
                4 => self.lfos[track].hold[k],
                _ => (phase * std::f32::consts::TAU).sin(),
            } * depth;
            match dest {
                1 => m.pitch += x * 12.0,
                2 => m.mod_depth += x,
                3 => m.freq += x * 4.0,
                4 => m.vol += x * 0.5 - 0.5 * depth,
                5 => m.pan += x,
                _ => {}
            }
        }
        m
    }

    fn render(&mut self, ctx: &mut ProcessContext, from: usize, to: usize) {
        let mut start = from;
        while start < to {
            let end = (start + CONTROL).min(to);
            let n = end - start;
            let mut mods = [Mods::default(); TRACKS];
            let mut used = [false; TRACKS];
            for v in self.voices.iter().chain(self.fades.iter()).filter(|v| v.active) {
                used[v.track] = true;
            }
            for (t, m) in mods.iter_mut().enumerate() {
                // Los LFOs avanzan siempre, así su fase no depende de si hay voces.
                let lm = self.lfo_mods(t, n);
                if used[t] {
                    *m = lm;
                }
            }
            let (l, r) = (&mut ctx.out_l[start..end], &mut ctx.out_r[start..end]);
            for v in self.voices.iter_mut().chain(self.fades.iter_mut()) {
                let m = mods[v.track];
                v.render(l, r, &m);
            }
            start = end;
        }
    }
}

impl Machine for TelefemmeRt {
    fn name(&self) -> &str {
        "telefemme"
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sample_rate = sample_rate;
    }

    fn process(&mut self, ctx: &mut ProcessContext) {
        let transport = *ctx.transport;
        self.tempo = transport.tempo;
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
            // Al parar se sueltan las notas del secuenciador (no las tocadas por MIDI).
            for v in self.voices.iter_mut().filter(|v| v.active && v.gate != u32::MAX) {
                v.release();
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
        self.shared.voices.store(self.voices.iter().filter(|v| v.active).count() as i32, Ordering::Relaxed);
    }
}
