//! telefemme — sintetizador FM de telesintesis.
//!
//! Dieciséis pistas de síntesis FM de cuatro operadores que comparten
//! dieciséis voces, con un secuenciador de hasta 128 pasos por pista, tres LFO
//! por voz y envíos a delay, reverb y chorus. Cada pattern lleva su kit. El
//! canal MIDI de cada pista la toca desde afuera.
//!
//! Como las otras máquinas: mitad RT en el callback de audio, mitad UI dueña
//! del modelo, unidas por un ring buffer.

mod digitone;
mod dnview;
mod draw;
mod file;
mod gui;
pub mod model;
mod old;
pub mod presets;
mod rt;
mod sends;
mod seq;
pub mod synth;
mod tile;
mod ui;

use model::{NO_LOCK, Pattern, TRACKS, Values};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32};
use tele_core::Machine;
pub use tile::TILE_SIZE;
pub use ui::TelefemmeUi;

pub(crate) enum Cmd {
    /// Un pattern cambió: el hilo de audio pasa a leer este.
    Pattern(usize, Arc<Pattern>),
    Mute { track: usize, on: bool },
    SelectPattern(usize),
    /// El canal MIDI que toca una pista (0 = ninguno).
    Channel { track: usize, channel: u8 },
    /// El secuenciador de la máquina anda con el transporte del host, o no.
    Run(bool),
    /// Las notas tocadas a mano se avisan, para escribirlas.
    Record(bool),
    Fill(bool),
    /// Tocar una nota a mano. `locks`: con los valores de un paso.
    Note { track: usize, note: u8, vel: u8, locks: Box<Values> },
    NoteOff { track: usize, note: u8 },
    /// Volver a empezar el pattern, en el próximo paso.
    Restart,
    /// Soltar todo.
    Panic,
}

/// Lo que el hilo de audio le devuelve a la UI.
pub(crate) enum Back {
    /// Memoria para liberar.
    Pattern(#[allow(dead_code)] Arc<Pattern>),
    Locks(#[allow(dead_code)] Box<Values>),
    /// Una nota tocada a mano mientras se graba: dónde cayó, con el resto
    /// hasta el paso en 24avos.
    On { pattern: usize, track: usize, step: usize, micro: i8, note: u8, vel: u8 },
    /// Y cuánto duró, en pasos.
    Off { track: usize, note: u8, steps: f32 },
}

/// Lo que el hilo de audio publica para dibujar.
pub(crate) struct Shared {
    /// El paso de cada pista con su fracción (bits de un `f32`; negativo = parada).
    pub pos: [AtomicU32; TRACKS],
    pub pattern: AtomicI32,
    pub queued: AtomicI32,
    /// Voces sonando, en total y por pista.
    pub voices: AtomicI32,
    pub track_voices: [AtomicI32; TRACKS],
    /// La nota más nueva de cada pista (`NO_LOCK` = ninguna).
    pub last_note: [AtomicU32; TRACKS],
    /// Está corriendo (o esperando el compás).
    pub running: AtomicBool,
    pub armed: AtomicBool,
}

impl Shared {
    fn new() -> Self {
        Self {
            pos: std::array::from_fn(|_| AtomicU32::new((-1.0f32).to_bits())),
            pattern: AtomicI32::new(0),
            queued: AtomicI32::new(-1),
            voices: AtomicI32::new(0),
            track_voices: std::array::from_fn(|_| AtomicI32::new(0)),
            last_note: std::array::from_fn(|_| AtomicU32::new(NO_LOCK as u32)),
            running: AtomicBool::new(false),
            armed: AtomicBool::new(false),
        }
    }
}

pub fn new() -> (Box<dyn Machine>, TelefemmeUi) {
    let (tx, rx) = rtrb::RingBuffer::new(4096);
    let (back_tx, back_rx) = rtrb::RingBuffer::new(4096);
    let shared = Arc::new(Shared::new());
    let ui = TelefemmeUi::new(tx, back_rx, Arc::clone(&shared));
    let rt = rt::TelefemmeRt::new(rx, back_tx, shared, ui.patterns());
    (Box::new(rt), ui)
}
