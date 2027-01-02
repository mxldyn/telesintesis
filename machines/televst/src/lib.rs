//! televst — una máquina que es un instrumento VST (2 o 3).
//!
//! No tiene pantalla propia: todo está en su miniatura. Los botones abren la
//! ventana del plugin, asignan perillas (hasta 9) a los controles que se
//! tocan ahí, y guardan y eligen presets. Con A o B apretada las perillas
//! fijan lo que valen de ese lado, y el crossfader las lleva de uno a otro. Recibe notas
//! por MIDI (de todos los canales o de uno) y suena por su canal del mixer;
//! un program change elige el preset de ese número.

mod rt;
mod ui;

use tele_core::Machine;
pub use ui::{TILE_SIZE, VstUi};

/// Mensajes de la interfaz al hilo de audio.
pub(crate) enum Cmd {
    /// El instrumento (o ninguno).
    Synth(Option<Box<dyn tele_vst::Synth>>),
    /// El canal MIDI que escucha (0 = todos, 1..16).
    Channel(u8),
    /// El MIDI que entra, callado.
    MidiOff(bool),
    /// Cómo sigue la afinación del proyecto.
    Follow(tele_ui::Follow),
}

/// Una máquina VST. Con `info`, arranca con ese instrumento (y abre su
/// ventana cuando el audio está listo); sin él, espera el de un proyecto.
pub fn new(info: Option<tele_vst::PluginInfo>) -> (Box<dyn Machine>, VstUi) {
    let (tx, rx) = rtrb::RingBuffer::new(64);
    let (trash_tx, trash_rx) = rtrb::RingBuffer::new(16);
    let (prog_tx, prog_rx) = rtrb::RingBuffer::new(32);
    (Box::new(rt::VstRt::new(rx, trash_tx, prog_tx)), VstUi::new(tx, trash_rx, prog_rx, info))
}
