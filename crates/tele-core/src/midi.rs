/// Mensaje MIDI de canal o de tiempo real (hasta 3 bytes; sysex se ignora).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MidiMsg {
    pub data: [u8; 3],
    pub len: u8,
}

impl MidiMsg {
    pub fn new(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || bytes.len() > 3 || bytes[0] < 0x80 || bytes[0] == 0xF0 {
            return None;
        }
        let mut data = [0; 3];
        data[..bytes.len()].copy_from_slice(bytes);
        Some(Self { data, len: bytes.len() as u8 })
    }

    pub const fn short(status: u8, a: u8, b: u8) -> Self {
        Self { data: [status, a, b], len: 3 }
    }

    pub const fn note_on(channel: u8, note: u8, velocity: u8) -> Self {
        Self::short(0x90 | (channel & 0x0F), note & 0x7F, velocity & 0x7F)
    }

    pub const fn note_off(channel: u8, note: u8) -> Self {
        Self::short(0x80 | (channel & 0x0F), note & 0x7F, 0)
    }

    pub const fn cc(channel: u8, cc: u8, value: u8) -> Self {
        Self::short(0xB0 | (channel & 0x0F), cc & 0x7F, value & 0x7F)
    }

    /// Cambio de programa (dos bytes).
    pub const fn program(channel: u8, program: u8) -> Self {
        Self { data: [0xC0 | (channel & 0x0F), program & 0x7F, 0], len: 2 }
    }

    pub const fn realtime(status: u8) -> Self {
        Self { data: [status, 0, 0], len: 1 }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data[..self.len as usize]
    }

    /// Canal 0..15 si es un mensaje de canal.
    pub fn channel(&self) -> Option<u8> {
        (self.data[0] < 0xF0).then_some(self.data[0] & 0x0F)
    }

    /// Tipo: 0x80, 0x90, 0xB0… para mensajes de canal; el status entero si no.
    pub fn kind(&self) -> u8 {
        if self.data[0] < 0xF0 { self.data[0] & 0xF0 } else { self.data[0] }
    }

    /// Note on con velocidad > 0 (un note on con velocidad 0 es un note off).
    pub fn is_note_on(&self) -> bool {
        self.kind() == 0x90 && self.data[2] > 0
    }
}

/// Mensaje con su posición dentro del bloque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MidiEvent {
    pub frame: u32,
    pub msg: MidiMsg,
}

/// Buffer de eventos de capacidad fija: se puede usar en el hilo de audio.
pub struct MidiBuffer {
    events: Box<[MidiEvent; Self::CAPACITY]>,
    len: usize,
}

impl Default for MidiBuffer {
    fn default() -> Self {
        Self { events: Box::new([MidiEvent::default(); Self::CAPACITY]), len: 0 }
    }
}

impl MidiBuffer {
    pub const CAPACITY: usize = 1024;

    /// Agrega un evento; devuelve `false` (y lo descarta) si está lleno.
    pub fn push(&mut self, frame: usize, msg: MidiMsg) -> bool {
        if self.len == Self::CAPACITY {
            return false;
        }
        self.events[self.len] = MidiEvent { frame: frame as u32, msg };
        self.len += 1;
        true
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Se queda con los primeros `len` eventos.
    pub fn truncate(&mut self, len: usize) {
        self.len = self.len.min(len);
    }

    pub fn as_slice(&self) -> &[MidiEvent] {
        &self.events[..self.len]
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Ordena por frame conservando el orden de llegada en empates
    /// (inserción: los buffers son chicos y casi siempre ya están ordenados).
    pub fn sort(&mut self) {
        let ev = &mut self.events[..self.len];
        for i in 1..ev.len() {
            let mut j = i;
            while j > 0 && ev[j - 1].frame > ev[j].frame {
                ev.swap(j - 1, j);
                j -= 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_channel_and_realtime_messages() {
        let m = MidiMsg::new(&[0x93, 60, 100]).unwrap();
        assert_eq!((m.kind(), m.channel()), (0x90, Some(3)));
        assert!(m.is_note_on());
        assert!(!MidiMsg::new(&[0x93, 60, 0]).unwrap().is_note_on());
        let clock = MidiMsg::new(&[0xF8]).unwrap();
        assert_eq!((clock.kind(), clock.channel()), (0xF8, None));
        assert!(MidiMsg::new(&[0xF0, 1, 2, 0xF7]).is_none());
        assert!(MidiMsg::new(&[60]).is_none());
    }

    #[test]
    fn buffer_sorts_stably_and_caps() {
        let mut b = MidiBuffer::default();
        b.push(5, MidiMsg::note_on(0, 1, 1));
        b.push(2, MidiMsg::note_on(0, 2, 1));
        b.push(5, MidiMsg::note_on(0, 3, 1));
        b.sort();
        let notes: Vec<u8> = b.as_slice().iter().map(|e| e.msg.data[1]).collect();
        assert_eq!(notes, [2, 1, 3]);
        for _ in 0..MidiBuffer::CAPACITY {
            b.push(0, MidiMsg::realtime(0xF8));
        }
        assert_eq!(b.len(), MidiBuffer::CAPACITY);
    }
}
