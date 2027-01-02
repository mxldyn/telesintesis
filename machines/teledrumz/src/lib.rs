//! teledrumz — caja de ritmos de telesintesis.
//!
//! Dieciséis pads, cada uno con un modelo de síntesis y un sample, y un
//! secuenciador de hasta 64 pasos por pad. Los sonidos van en kits que los
//! patterns comparten, y un crossfader pasa de una scene del kit a otra.
//! Recibe notas por el canal MIDI 10, con el mapa de batería General MIDI.
//!
//! Como las otras máquinas: mitad RT en el callback de audio, mitad UI dueña
//! del modelo, unidas por un ring buffer.

mod browser;
mod draw;
mod file;
mod gui;
mod legacy;
pub mod model;
pub mod models;
mod old;
pub mod presets;
mod rt;
mod seq;
mod surface;
pub mod synth;
mod tile;
mod ui;
pub mod voice;

use model::{Kit, Param, Pattern, TRACKS, Values};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32};
use tele_core::Machine;
use tele_dsp::Sample;
pub use tile::TILE_SIZE;
pub use ui::TeledrumzUi;

pub(crate) enum Cmd {
    /// Cambió un pattern o un kit: el hilo de audio pasa a leer este.
    Pattern(usize, Arc<Pattern>),
    Kit(usize, Arc<Kit>),
    /// Lo que hay en un lugar del pool.
    Sample(usize, Option<Arc<Sample>>),
    /// Escuchar un sample por CUE, o dejar de escucharlo.
    Audition(Option<Arc<Sample>>),
    Mute { pad: usize, on: bool },
    SelectPattern(usize),
    /// El secuenciador de la máquina anda con el transporte del host, o no.
    Run(bool),
    /// Los golpes a mano se avisan, para escribirlos.
    Record(bool),
    Fill(bool),
    Xfade(u8),
    /// Tocar un pad a mano, con los valores de `locks`. Con RATE repite hasta
    /// que lo suelten.
    Hit { pad: usize, vel: u8, locks: Box<Values> },
    Lift(usize),
    /// Una perilla movida mientras se graba: la voz que suena la sigue.
    Turn { pad: usize, param: Param, value: u8 },
    /// Volver a empezar el pattern, en el próximo paso.
    Restart,
    /// Cortar todo.
    Panic,
}

/// Lo que el hilo de audio le devuelve a la UI.
pub(crate) enum Back {
    /// Memoria para liberar.
    Pattern(#[allow(dead_code)] Arc<Pattern>),
    Kit(#[allow(dead_code)] Arc<Kit>),
    Sample(#[allow(dead_code)] Arc<Sample>),
    Locks(#[allow(dead_code)] Box<Values>),
    /// Un golpe a mano mientras se graba: dónde cayó, con el resto hasta el
    /// paso en 24avos.
    Hit { pattern: usize, pad: usize, step: usize, micro: i8, vel: u8, note: u8, rate: u8 },
}

/// Lo que el hilo de audio publica para dibujar.
pub(crate) struct Shared {
    /// El paso de cada pad con su fracción (bits de un `f32`; negativo = parado).
    pub pos: [AtomicU32; TRACKS],
    pub pattern: AtomicI32,
    pub queued: AtomicI32,
    pub voices: AtomicI32,
    /// Cuántas veces sonó cada pad y con qué fuerza está sonando (`f32`).
    pub hits: [AtomicU32; TRACKS],
    pub lights: [AtomicU32; TRACKS],
    /// Está esperando el compás.
    pub armed: AtomicBool,
    pub listening: AtomicBool,
}

impl Shared {
    fn new() -> Self {
        Self {
            pos: std::array::from_fn(|_| AtomicU32::new((-1.0f32).to_bits())),
            pattern: AtomicI32::new(0),
            queued: AtomicI32::new(-1),
            voices: AtomicI32::new(0),
            hits: std::array::from_fn(|_| AtomicU32::new(0)),
            lights: std::array::from_fn(|_| AtomicU32::new(0)),
            armed: AtomicBool::new(false),
            listening: AtomicBool::new(false),
        }
    }
}

pub fn new() -> (Box<dyn Machine>, TeledrumzUi) {
    let (tx, rx) = rtrb::RingBuffer::new(4096);
    let (back_tx, back_rx) = rtrb::RingBuffer::new(4096);
    let shared = Arc::new(Shared::new());
    let ui = TeledrumzUi::new(tx, back_rx, Arc::clone(&shared));
    let rt = rt::TeledrumzRt::new(rx, back_tx, shared, ui.patterns(), ui.kits());
    (Box::new(rt), ui)
}
