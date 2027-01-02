use crate::model::*;
use crate::synth::{Mono, NoteOn};
use crate::{Cmd, Shared};
use rtrb::Consumer;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_core::{Machine, MidiMsg, ProcessContext};

const STEPS_PER_BEAT: f64 = 4.0;
/// Notas MIDI apretadas que se recuerdan (para volver a la anterior).
const HELD: usize = 8;

pub(crate) struct TeletaurRt {
    cmds: Consumer<Cmd>,
    shared: Arc<Shared>,
    bank: Box<Bank>,
    mono: Mono,
    pattern: usize,
    queued: Option<usize>,
    pos: usize,
    last_step: i64,
    /// El último trig tenía slide: la próxima nota se liga.
    slide_pending: bool,
    held: [u8; HELD],
    held_len: usize,
    sample_rate: f32,
    tempo: f64,
    a4: f32,
}

impl TeletaurRt {
    pub(crate) fn new(cmds: Consumer<Cmd>, shared: Arc<Shared>) -> Self {
        Self {
            cmds,
            shared,
            bank: Box::default(),
            mono: Mono::new(48_000.0),
            pattern: 0,
            queued: None,
            pos: 0,
            last_step: -1,
            slide_pending: false,
            held: [0; HELD],
            held_len: 0,
            sample_rate: 48_000.0,
            tempo: 120.0,
            a4: 440.0,
        }
    }

    fn step_frames(&self) -> f64 {
        60.0 / self.tempo / STEPS_PER_BEAT * self.sample_rate as f64
    }

    fn apply(&mut self, cmd: Cmd, playing: bool) {
        match cmd {
            Cmd::Trig { pattern, step, trig } => self.bank.patterns[pattern].trigs[step] = trig,
            Cmd::Length { pattern, length } => self.bank.patterns[pattern].length = length.clamp(1, STEPS as u8),
            Cmd::Patch(values) => self.bank.patch = values,
            Cmd::SelectPattern(p) if p < PATTERNS => {
                if playing {
                    self.queued = Some(p);
                } else {
                    self.pattern = p;
                    self.queued = None;
                }
            }
            Cmd::SelectPattern(_) => {}
            Cmd::Preview => {
                let patch = self.bank.patch;
                let gate = (self.step_frames() * 2.0) as u32;
                let note = patch[Param::Note as usize];
                let velocity = patch[Param::Vel as usize] as f32 / 127.0;
                self.mono.note_on(NoteOn { note, velocity, accent: false, legato: false, gate }, &patch);
            }
        }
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
        let trig = self.bank.patterns[self.pattern].trigs[self.pos];
        if !trig.on {
            // Un slide sin nota siguiente termina acá.
            if self.slide_pending {
                self.slide_pending = false;
                self.mono.release();
            }
            return;
        }
        let patch = &self.bank.patch;
        let values: Values = std::array::from_fn(|i| resolve(patch, &trig.locks, ALL_PARAMS[i]));
        let legato = self.slide_pending && self.mono.is_sounding();
        let gate = if trig.slide {
            u32::MAX
        } else {
            (values[Param::Len as usize].max(1) as f64 / 8.0 * self.step_frames()) as u32
        };
        self.slide_pending = trig.slide;
        let on = NoteOn {
            note: values[Param::Note as usize],
            velocity: values[Param::Vel as usize] as f32 / 127.0,
            accent: trig.accent,
            legato,
            gate,
        };
        self.mono.note_on(on, &values);
    }

    fn midi_in(&mut self, msg: MidiMsg) {
        if msg.channel() != Some(MIDI_CHANNEL) {
            return;
        }
        let [status, note, vel] = msg.data;
        let off = status & 0xF0 == 0x80 || (status & 0xF0 == 0x90 && vel == 0);
        let patch = self.bank.patch;
        if off {
            let Some(i) = self.held[..self.held_len].iter().position(|&n| n == note) else { return };
            self.held.copy_within(i + 1..self.held_len, i);
            self.held_len -= 1;
            if self.held_len == 0 {
                self.mono.release();
            } else if i == self.held_len {
                // Se soltó la que sonaba: vuelve a la anterior, ligada.
                let back = self.held[self.held_len - 1];
                let on = NoteOn { note: back, velocity: 1.0, accent: false, legato: true, gate: u32::MAX };
                self.mono.note_on(on, &patch);
            }
        } else if msg.is_note_on() {
            let legato = self.held_len > 0;
            if self.held_len == HELD {
                self.held.copy_within(1.., 0);
                self.held_len -= 1;
            }
            self.held[self.held_len] = note;
            self.held_len += 1;
            let on = NoteOn { note, velocity: vel as f32 / 127.0, accent: vel > 110, legato, gate: u32::MAX };
            self.mono.note_on(on, &patch);
        }
    }
}

impl Machine for TeletaurRt {
    fn name(&self) -> &str {
        "teletaur"
    }

    fn prepare(&mut self, sample_rate: f32, _max_block: usize) {
        self.sample_rate = sample_rate;
        self.mono = Mono::new(sample_rate);
        self.mono.tune(self.a4);
    }

    fn tuning(&mut self, a4: f32) {
        self.a4 = a4;
        self.mono.tune(a4);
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
            self.slide_pending = false;
            if self.held_len == 0 {
                self.mono.release();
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
            self.mono.render(&mut ctx.out_l[from..i], &mut ctx.out_r[from..i]);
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
        self.mono.render(&mut ctx.out_l[from..frames], &mut ctx.out_r[from..frames]);
        self.shared.pattern.store(self.pattern as i32, Ordering::Relaxed);
        self.shared.queued.store(self.queued.map_or(-1, |q| q as i32), Ordering::Relaxed);
        let note = if self.mono.is_gate_on() { self.mono.current_note() as i32 } else { -1 };
        self.shared.note.store(note, Ordering::Relaxed);
    }
}
