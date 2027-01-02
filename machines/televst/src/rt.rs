use crate::Cmd;
use rtrb::{Consumer, Producer};
use tele_core::{Machine, ProcessContext};
use tele_ui::Follow;
use tele_vst::Synth;

/// El pitch bend en el medio.
const CENTER: i32 = 8192;

pub(crate) struct VstRt {
    cmds: Consumer<Cmd>,
    /// Los instrumentos reemplazados vuelven a la interfaz: se liberan allá.
    trash: Producer<Box<dyn Synth>>,
    /// Los program change que llegan: la interfaz carga el preset (cargar
    /// un estado no es cosa de este hilo).
    programs: Producer<u8>,
    synth: Option<Box<dyn Synth>>,
    channel: u8,
    midi_off: bool,
    /// Notas apretadas por canal, para soltarlas si se calla el MIDI.
    held: Box<[[bool; 128]; 16]>,
    /// Cuántos semitonos está corrida la afinación del proyecto de la de 440,
    /// y cómo la sigue el plugin.
    semis: f32,
    follow: Follow,
    /// El pitch bend que llegó por cada canal, y el que se le mandó al
    /// plugin: ése más lo que corre la afinación.
    bend_in: [i32; 16],
    bend_out: [i32; 16],
}

impl VstRt {
    pub(crate) fn new(cmds: Consumer<Cmd>, trash: Producer<Box<dyn Synth>>, programs: Producer<u8>) -> Self {
        Self { cmds, trash, programs, synth: None, channel: 0, midi_off: false, held: Box::new([[false; 128]; 16]), semis: 0.0, follow: Follow::Off, bend_in: [CENTER; 16], bend_out: [CENTER; 16] }
    }

    /// El pitch bend que tiene que tener un canal.
    fn bend(&self, channel: usize) -> i32 {
        let tuned = match self.follow {
            Follow::Bend(range) => (self.semis / range.max(1) as f32 * CENTER as f32).round() as i32,
            _ => 0,
        };
        (self.bend_in[channel] + tuned).clamp(0, 16_383)
    }

    /// Le manda el pitch bend de un canal al plugin, si no es el que tiene.
    fn send_bend(&mut self, channel: usize, frame: u32) {
        let bend = self.bend(channel);
        if let Some(s) = self.synth.as_mut().filter(|_| bend != self.bend_out[channel]) {
            s.midi(frame, [0xE0 | channel as u8, (bend & 127) as u8, (bend >> 7) as u8]);
            self.bend_out[channel] = bend;
        }
    }

    /// Cambió la afinación o cómo se la sigue. Los canales que no se usaron
    /// la reciben con su primera nota: a un plugin MPE, mandarla por todos
    /// se la sumaría dos veces.
    fn retune(&mut self) {
        for channel in 0..16 {
            if self.bend_out[channel] != CENTER || self.held[channel].contains(&true) {
                self.send_bend(channel, 0);
            }
        }
        let cents = if self.follow == Follow::Note { self.semis * 100.0 } else { 0.0 };
        if let Some(s) = self.synth.as_mut() {
            s.detune(cents);
        }
    }

    /// Suelta todo lo que estaba apretado.
    fn release_all(&mut self) {
        for (channel, notes) in self.held.iter_mut().enumerate() {
            for (note, on) in notes.iter_mut().enumerate().filter(|(_, on)| **on) {
                *on = false;
                if let Some(s) = self.synth.as_mut() {
                    s.midi(0, [0x80 | channel as u8, note as u8, 0]);
                }
            }
        }
    }
}

impl Machine for VstRt {
    fn name(&self) -> &str {
        "vst"
    }

    fn prepare(&mut self, _sample_rate: f32, _max_block: usize) {}

    fn tuning(&mut self, a4: f32) {
        self.semis = 12.0 * (a4 / 440.0).log2();
        self.retune();
    }

    fn process(&mut self, ctx: &mut ProcessContext) {
        while let Ok(cmd) = self.cmds.pop() {
            match cmd {
                Cmd::Synth(synth) => {
                    self.held.iter_mut().for_each(|n| n.fill(false));
                    if let Some(old) = std::mem::replace(&mut self.synth, synth)
                        && let Err(rtrb::PushError::Full(old)) = self.trash.push(old)
                    {
                        // Sin lugar: mejor perderlo que liberarlo en este hilo.
                        std::mem::forget(old);
                    }
                    (self.bend_in, self.bend_out) = ([CENTER; 16], [CENTER; 16]);
                    self.retune();
                }
                Cmd::Channel(channel) => {
                    self.release_all();
                    self.channel = channel;
                }
                Cmd::Follow(follow) => {
                    self.follow = follow;
                    self.retune();
                }
                Cmd::MidiOff(off) => {
                    if off {
                        self.release_all();
                    }
                    self.midi_off = off;
                }
            }
        }
        ctx.out_l.fill(0.0);
        ctx.out_r.fill(0.0);
        if self.synth.is_none() {
            return;
        }
        if !self.midi_off {
            for e in ctx.midi_in {
                let Some(channel) = e.msg.channel() else { continue };
                if self.channel != 0 && channel + 1 != self.channel {
                    continue;
                }
                let d = e.msg.data;
                match e.msg.kind() {
                    0x90 if d[2] > 0 => {
                        self.held[channel as usize][d[1] as usize & 127] = true;
                        self.send_bend(channel as usize, e.frame);
                    }
                    0x80 | 0x90 => self.held[channel as usize][d[1] as usize & 127] = false,
                    // El programa es el preset de la miniatura, no del plugin.
                    0xC0 => {
                        let _ = self.programs.push(d[1] & 127);
                        continue;
                    }
                    0xE0 if matches!(self.follow, Follow::Bend(_)) => {
                        self.bend_in[channel as usize] = (d[2] as i32) << 7 | d[1] as i32;
                        self.send_bend(channel as usize, e.frame);
                        continue;
                    }
                    0xE0 => {
                        let bend = (d[2] as i32) << 7 | d[1] as i32;
                        (self.bend_in[channel as usize], self.bend_out[channel as usize]) = (bend, bend);
                    }
                    _ => {}
                }
                if let Some(s) = self.synth.as_mut() {
                    s.midi(e.frame, d);
                }
            }
        }
        let Some(synth) = self.synth.as_mut() else { return };
        let t = ctx.transport;
        let transport = teleplug::Transport { sample_rate: t.sample_rate, tempo: t.tempo as _, beat: t.beat as _, playing: t.playing };
        synth.process(ctx.out_l, ctx.out_r, &transport);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tele_core::{AudioIn, MidiBuffer, MidiEvent, MidiMsg, Transport};

    /// Un instrumento que sólo anota el MIDI que le llega.
    struct Spy(Arc<Mutex<Vec<[u8; 3]>>>);

    impl teleplug::Instance for Spy {
        fn set_param(&mut self, _index: usize, _value: f32) {}
        fn process(&mut self, _left: &mut [f32], _right: &mut [f32], _t: &teleplug::Transport) -> teleplug::Status {
            teleplug::Status::default()
        }
        fn reset(&mut self) {}
    }

    impl Synth for Spy {
        fn midi(&mut self, _frame: u32, bytes: [u8; 3]) {
            self.0.lock().unwrap().push(bytes);
        }

        fn detune(&mut self, cents: f32) {
            self.0.lock().unwrap().push([1, cents.round() as i8 as u8, 0]);
        }
    }

    #[test]
    fn a_program_change_on_the_listened_channel_goes_to_the_interface_not_to_the_plugin() {
        let (mut tx, rx) = rtrb::RingBuffer::new(8);
        let (trash_tx, _trash) = rtrb::RingBuffer::new(8);
        let (prog_tx, mut programs) = rtrb::RingBuffer::new(8);
        let mut rt = VstRt::new(rx, trash_tx, prog_tx);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let _ = tx.push(Cmd::Synth(Some(Box::new(Spy(seen.clone())))));
        let _ = tx.push(Cmd::Channel(3));
        let ev = |bytes: &[u8]| MidiEvent { frame: 0, msg: MidiMsg::new(bytes).unwrap() };
        // Programa 5 por el canal 3, otro por el canal 4 (no es el suyo) y una nota.
        let midi = [ev(&[0xC2, 4]), ev(&[0xC3, 9]), ev(&[0x92, 60, 100])];
        let transport = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
        let (mut l, mut r, mut out) = ([0.0; 16], [0.0; 16], MidiBuffer::default());
        rt.process(&mut ProcessContext { transport: &transport, out_l: &mut l, out_r: &mut r, midi_in: &midi, midi_out: &mut out, audio_in: AudioIn { data: &[], channels: 0, buses: &[] } });
        assert_eq!(programs.pop(), Ok(4));
        assert!(programs.pop().is_err());
        assert_eq!(*seen.lock().unwrap(), vec![[1, 0, 0], [0x92, 60, 100]]);
    }

    #[test]
    fn the_plugin_follows_the_projects_tuning_by_note_or_by_bend() {
        let (mut tx, rx) = rtrb::RingBuffer::new(8);
        let (trash_tx, _trash) = rtrb::RingBuffer::new(8);
        let (prog_tx, _programs) = rtrb::RingBuffer::new(8);
        let mut rt = VstRt::new(rx, trash_tx, prog_tx);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let transport = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
        let run = |rt: &mut VstRt, midi: &[[u8; 3]]| {
            let midi: Vec<MidiEvent> = midi.iter().map(|b| MidiEvent { frame: 0, msg: MidiMsg::new(b).unwrap() }).collect();
            let (mut l, mut r, mut out) = ([0.0; 16], [0.0; 16], MidiBuffer::default());
            rt.process(&mut ProcessContext { transport: &transport, out_l: &mut l, out_r: &mut r, midi_in: &midi, midi_out: &mut out, audio_in: AudioIn { data: &[], channels: 0, buses: &[] } });
            std::mem::take(&mut *seen.lock().unwrap())
        };
        let _ = tx.push(Cmd::Synth(Some(Box::new(Spy(seen.clone())))));
        run(&mut rt, &[]);
        // Sin pedirlo, la afinación no le llega.
        rt.tuning(432.0);
        assert_eq!(run(&mut rt, &[[0x90, 69, 100]]), [[1, 0, 0], [0x90, 69, 100]]);
        // Por nota: 432 son 32 centésimos menos.
        let _ = tx.push(Cmd::Follow(Follow::Note));
        assert_eq!(run(&mut rt, &[]), [[1, -32i8 as u8, 0]]);
        // Por pitch bend de ±2: lo que suena se corre ya, y los otros canales, con su primera nota.
        let _ = tx.push(Cmd::Follow(Follow::Bend(2)));
        let bend = |value: i32, channel: u8| [0xE0 | channel, (value & 127) as u8, (value >> 7) as u8];
        let low = CENTER - 1301;
        assert_eq!(run(&mut rt, &[]), [bend(low, 0), [1, 0, 0]]);
        assert_eq!(run(&mut rt, &[[0x93, 60, 100], [0x93, 64, 100]]), [bend(low, 3), [0x93, 60, 100], [0x93, 64, 100]]);
        // El que toca la persona se suma, y al dejar de seguirla queda el suyo.
        assert_eq!(run(&mut rt, &[bend(CENTER + 4000, 0)]), [bend(low + 4000, 0)]);
        let _ = tx.push(Cmd::Follow(Follow::Off));
        assert_eq!(run(&mut rt, &[]), [bend(CENTER + 4000, 0), bend(CENTER, 3), [1, 0, 0]]);
    }
}
