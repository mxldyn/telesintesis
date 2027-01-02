use crate::Cmd;
use rtrb::{Consumer, Producer};
use tele_core::{Machine, ProcessContext};
use tele_vst::Synth;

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
}

impl VstRt {
    pub(crate) fn new(cmds: Consumer<Cmd>, trash: Producer<Box<dyn Synth>>, programs: Producer<u8>) -> Self {
        Self { cmds, trash, programs, synth: None, channel: 0, midi_off: false, held: Box::new([[false; 128]; 16]) }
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
                }
                Cmd::Channel(channel) => {
                    self.release_all();
                    self.channel = channel;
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
        let Some(synth) = self.synth.as_mut() else { return };
        if !self.midi_off {
            for e in ctx.midi_in {
                let Some(channel) = e.msg.channel() else { continue };
                if self.channel != 0 && channel + 1 != self.channel {
                    continue;
                }
                let d = e.msg.data;
                match e.msg.kind() {
                    0x90 if d[2] > 0 => self.held[channel as usize][d[1] as usize & 127] = true,
                    0x80 | 0x90 => self.held[channel as usize][d[1] as usize & 127] = false,
                    // El programa es el preset de la miniatura, no del plugin.
                    0xC0 => {
                        let _ = self.programs.push(d[1] & 127);
                        continue;
                    }
                    _ => {}
                }
                synth.midi(e.frame, d);
            }
        }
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
        assert_eq!(*seen.lock().unwrap(), vec![[0x92, 60, 100]]);
    }
}
