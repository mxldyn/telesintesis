//! teletaur — sintetizador analógico monofónico de bajos.
//!
//! Dos osciladores (sierra ↔ cuadrada) con sync, suboscilador, ruido y una
//! entrada de otra máquina o de la interfaz; filtro escalera de 24 o 12 dB con
//! saturación, dos envolventes, LFO y glide. 128 patterns, cada uno con su
//! sonido y hasta 64 pasos con nota, acento, slide y p-locks. Lo toca un canal
//! MIDI (de fábrica el 12).
//!
//! Como las otras máquinas: mitad RT en el callback de audio, mitad UI dueña
//! del modelo, unidas por un ring buffer.

mod draw;
mod file;
mod gui;
pub mod model;
mod old;
pub mod presets;
mod rt;
mod seq;
mod surface;
pub mod synth;
mod tile;
mod ui;

use model::{Pattern, Values};
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU32};
use tele_core::Machine;
pub use tile::TILE_SIZE;
pub use ui::TeletaurUi;

pub(crate) enum Cmd {
    /// Un pattern cambió: el hilo de audio pasa a leer este.
    Pattern(usize, Arc<Pattern>),
    SelectPattern(usize),
    /// Las entradas que van al filtro, desde 1; 0 = ninguna.
    Input(u8, u8),
    /// El canal MIDI que la toca, de 1 a 16 (0 = ninguno).
    Channel(u8),
    Mute(bool),
    /// El secuenciador de la máquina anda con el transporte del host, o no.
    Run(bool),
    /// Las notas tocadas a mano se avisan, para escribirlas.
    Record(bool),
    Fill(bool),
    /// Tocar una nota a mano. `locks`: con los valores de un paso.
    Note { note: u8, vel: u8, accent: bool, locks: Values },
    NoteOff(u8),
    /// Volver a empezar el pattern, en el próximo paso.
    Restart,
    /// Soltar todo.
    Panic,
}

/// Lo que el hilo de audio le devuelve a la UI.
pub(crate) enum Back {
    /// Memoria para liberar.
    Pattern(#[allow(dead_code)] Arc<Pattern>),
    /// Una nota tocada a mano mientras se graba: dónde cayó, con el resto
    /// hasta el paso en 24avos, y si la anterior seguía apretada.
    On { pattern: usize, step: usize, micro: i8, note: u8, vel: u8, accent: bool, tied: bool },
    /// Y cuánto duró, en pasos.
    Off { note: u8, steps: f32 },
}

/// Lo que el hilo de audio publica para dibujar.
pub(crate) struct Shared {
    /// El paso con su fracción (bits de un `f32`; negativo = parada).
    pub pos: AtomicU32,
    pub pattern: AtomicI32,
    pub queued: AtomicI32,
    /// Nota que suena (-1 = ninguna).
    pub note: AtomicI32,
    /// El corte que se oye, en Hz (bits de un `f32`; 0 = no suena nada).
    pub cutoff: AtomicU32,
}

impl Shared {
    fn new() -> Self {
        Self { pos: AtomicU32::new((-1.0f32).to_bits()), pattern: AtomicI32::new(0), queued: AtomicI32::new(-1), note: AtomicI32::new(-1), cutoff: AtomicU32::new(0) }
    }
}

pub fn new() -> (Box<dyn Machine>, TeletaurUi) {
    let (tx, rx) = rtrb::RingBuffer::new(4096);
    let (back_tx, back_rx) = rtrb::RingBuffer::new(4096);
    let shared = Arc::new(Shared::new());
    let ui = TeletaurUi::new(tx, back_rx, Arc::clone(&shared));
    let rt = rt::TeletaurRt::new(rx, back_tx, shared, ui.patterns());
    (Box::new(rt), ui)
}
