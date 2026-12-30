//! telefemme — sintetizador FM de telesintesis.
//!
//! 16 pistas de síntesis FM de 4 operadores (8 algoritmos) que comparten 16
//! voces, con filtro multimodo, 2 LFOs por pista y saturación / reducción de
//! bits / de frecuencia de muestreo por voz. Secuenciador de 16 patterns con
//! notas, p-locks y condiciones por trig. El canal MIDI 11 toca la pista
//! seleccionada.
//!
//! Como las otras máquinas: mitad RT en el callback de audio, mitad UI dueña
//! del modelo, unidas por un ring buffer.

mod file;
pub mod model;
mod rt;
pub mod synth;
mod ui;

use model::{Trig, Values};
use std::sync::Arc;
use std::sync::atomic::AtomicI32;
use tele_core::Machine;
pub use ui::TelefemmeUi;

pub(crate) enum Cmd {
    Trig { pattern: usize, track: usize, step: usize, trig: Trig },
    Length { pattern: usize, length: u8 },
    Patch { track: usize, values: Values },
    Mute { track: usize, on: bool },
    SelectPattern(usize),
    /// Toca la nota de la pista ya (para escucharla mientras se edita).
    Preview(usize),
    /// Pista que toca el canal MIDI 11.
    Focus(usize),
}

pub(crate) struct Shared {
    pub step: AtomicI32,
    pub pattern: AtomicI32,
    pub queued: AtomicI32,
    /// Voces sonando (de las 16).
    pub voices: AtomicI32,
}

pub fn new() -> (Box<dyn Machine>, TelefemmeUi) {
    let (tx, rx) = rtrb::RingBuffer::new(8192);
    let shared = Arc::new(Shared {
        step: AtomicI32::new(-1),
        pattern: AtomicI32::new(0),
        queued: AtomicI32::new(-1),
        voices: AtomicI32::new(0),
    });
    let rt = rt::TelefemmeRt::new(rx, Arc::clone(&shared));
    (Box::new(rt), TelefemmeUi::new(tx, shared))
}
