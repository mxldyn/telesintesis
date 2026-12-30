//! Los puertos MIDI abiertos y su lugar en el motor. Se abren cuando algo
//! los usa (una externa del proyecto, el clock de la configuración, el menú
//! MIDI de una máquina), también con el programa andando, y quedan abiertos
//! hasta salir.

use std::sync::mpsc::Sender;
use tele_engine::midi::{MidiInputs, MidiOutputs, PortMsg};
use tele_engine::{Engine, MIDI_PORTS};

pub(crate) struct Ports {
    /// Puertos de entrada, en el orden de sus lugares en el motor.
    pub ins: Vec<String>,
    /// Puertos de salida, ídem.
    pub outs: Vec<String>,
    inputs: MidiInputs,
    outputs: MidiOutputs,
    /// Adonde van también los mensajes de entrada (los CC, para la UI).
    ui: Sender<PortMsg>,
}

impl Ports {
    pub(crate) fn new(outputs: MidiOutputs, ui: Sender<PortMsg>) -> Self {
        Self { ins: Vec::new(), outs: Vec::new(), inputs: MidiInputs::default(), outputs, ui }
    }

    /// El lugar de entrada del puerto `name`, abriéndolo si hace falta.
    /// `None` si no está conectado o ya no quedan lugares.
    pub(crate) fn in_slot(&mut self, engine: &mut Engine, name: &str) -> Option<usize> {
        if let Some(k) = self.ins.iter().position(|n| n == name) {
            return Some(k);
        }
        let k = self.ins.len();
        if k >= MIDI_PORTS {
            return None;
        }
        let rx = self.inputs.open(k, name, self.ui.clone())?;
        if !engine.add_midi_in(k, rx) {
            return None;
        }
        self.ins.push(name.to_string());
        Some(k)
    }

    /// El lugar de salida del puerto `name`, abriéndolo si hace falta.
    pub(crate) fn out_slot(&mut self, name: &str) -> Option<usize> {
        if let Some(k) = self.outs.iter().position(|n| n == name) {
            return Some(k);
        }
        let k = self.outs.len();
        if k >= MIDI_PORTS || !self.outputs.open(k, name) {
            return None;
        }
        self.outs.push(name.to_string());
        Some(k)
    }
}
