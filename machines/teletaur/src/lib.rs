//! teletaur — sintetizador analógico monofónico de bajos.
//!
//! Dos osciladores (sierra ↔ cuadrada) y suboscilador, filtro escalera de 4
//! polos con saturación, envolventes de filtro y amplitud, LFO y glide.
//! Secuenciador de 16 patterns con nota, acento, slide y p-locks por paso.
//! Recibe notas por el canal MIDI 12 (monofónico, prioridad a la última).

mod file;
pub mod model;
mod rt;
pub mod synth;
mod ui;

use model::{Trig, Values};
use std::sync::Arc;
use std::sync::atomic::AtomicI32;
use tele_core::Machine;
pub use ui::TeletaurUi;

pub(crate) enum Cmd {
    Trig { pattern: usize, step: usize, trig: Trig },
    Length { pattern: usize, length: u8 },
    Patch(Values),
    SelectPattern(usize),
    /// Toca la nota del patch ya (para escuchar mientras se edita).
    Preview,
}

pub(crate) struct Shared {
    pub step: AtomicI32,
    pub pattern: AtomicI32,
    pub queued: AtomicI32,
    /// Nota que suena (-1 = ninguna).
    pub note: AtomicI32,
}

pub fn new() -> (Box<dyn Machine>, TeletaurUi) {
    let (tx, rx) = rtrb::RingBuffer::new(2048);
    let shared = Arc::new(Shared {
        step: AtomicI32::new(-1),
        pattern: AtomicI32::new(0),
        queued: AtomicI32::new(-1),
        note: AtomicI32::new(-1),
    });
    let rt = rt::TeletaurRt::new(rx, Arc::clone(&shared));
    (Box::new(rt), TeletaurUi::new(tx, shared))
}
