//! teledrumz — caja de ritmos sintetizada de telesintesis.
//!
//! 8 pistas con voces sintetizadas (kick, snare, clap, hat, tom, metal),
//! 16 patterns de 16 pasos con acentos y p-locks. Recibe notas por el canal
//! MIDI 10 con el mapa de batería General MIDI.
//!
//! Como teletrack, se parte en dos: la mitad RT corre en el callback de audio
//! y la mitad UI es dueña del modelo y le manda los cambios por un ring buffer.

mod file;
pub mod model;
mod rt;
pub mod synth;
mod ui;

use model::{Sound, Trig};
use std::sync::Arc;
use std::sync::atomic::AtomicI32;
use tele_core::Machine;
pub use ui::TeledrumzUi;

pub(crate) enum Cmd {
    Trig { pattern: usize, track: usize, step: usize, trig: Trig },
    Length { pattern: usize, length: u8 },
    Sound { track: usize, sound: Sound },
    Mute { track: usize, on: bool },
    SelectPattern(usize),
    /// Dispara el sonido de la pista ya (para escucharlo mientras se edita).
    Preview(usize),
}

/// Estado que la UI lee del RT.
pub(crate) struct Shared {
    /// Paso que suena (-1 = detenido).
    pub step: AtomicI32,
    pub pattern: AtomicI32,
    /// Pattern en cola (-1 = ninguno).
    pub queued: AtomicI32,
}

pub fn new() -> (Box<dyn Machine>, TeledrumzUi) {
    let (tx, rx) = rtrb::RingBuffer::new(4096);
    let shared = Arc::new(Shared { step: AtomicI32::new(-1), pattern: AtomicI32::new(0), queued: AtomicI32::new(-1) });
    let rt = rt::TeledrumzRt::new(rx, Arc::clone(&shared));
    (Box::new(rt), TeledrumzUi::new(tx, shared))
}
