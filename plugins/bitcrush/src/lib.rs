//! Bitcrusher: plugin teleplug de ejemplo para autores.
//!
//! Es todo lo que hace falta: describir los parámetros, procesar audio en el
//! lugar y exportarlo. Se compila a WebAssembly con
//!
//! ```sh
//! cargo build -p tele-bitcrush --release --target wasm32-unknown-unknown
//! ```
//!
//! y el `.wasm` va en `~/.telesintesis/plugins/`.

use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

pub struct Bitcrush {
    /// Escalones por unidad de amplitud (2^(bits-1)).
    levels: f32,
    /// Cada cuántos samples se toma uno nuevo (reducción de frecuencia).
    rate: f32,
    mix: f32,
    /// Fase del reductor y último valor tomado, por canal.
    phase: f32,
    hold: [f32; 2],
}

impl Plugin for Bitcrush {
    fn descriptor() -> Descriptor {
        Descriptor {
            links: Vec::new(),
            graph: None,
            id: "tele.bitcrush".into(),
            name: "Bitcrush".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Reducción de bits y de frecuencia de muestreo".into(),
            params: vec![
                ParamInfo::linear("bits", "BITS", "Resolución", 1.0, 16.0, 16.0),
                ParamInfo::exp("rate", "RATE", "Reducción de frecuencia", 1.0, 64.0, 1.0),
                ParamInfo::linear("mix", "MIX", "Mezcla", 0.0, 100.0, 100.0).unit(Unit::Percent),
            ],
        }
    }

    // Toda la memoria se reserva acá: después el host no deja crecer más.
    fn new(_sample_rate: f32, _max_block: usize) -> Self {
        Self { levels: 32_768.0, rate: 1.0, mix: 1.0, phase: 0.0, hold: [0.0; 2] }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.levels = 2f32.powf(value.round() - 1.0),
            1 => self.rate = value.max(1.0),
            2 => self.mix = value / 100.0,
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        let mut quiet = true;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            self.phase += 1.0;
            if self.phase >= self.rate {
                self.phase -= self.rate;
                self.hold = [*l, *r].map(|x| (x * self.levels).round() / self.levels);
            }
            *l += (self.hold[0] - *l) * self.mix;
            *r += (self.hold[1] - *r) * self.mix;
            quiet &= *l == 0.0 && *r == 0.0;
        }
        Status { silent: quiet }
    }

    fn reset(&mut self) {
        self.phase = 0.0;
        self.hold = [0.0; 2];
    }
}

teleplug::export_plugin!(Bitcrush);
