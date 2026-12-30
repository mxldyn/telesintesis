//! teleplug — estándar de plugins de audio de telesintesis (ver `docs/TELEPLUG.md`).
//!
//! Este crate es todo el estándar: lo usan los autores de plugins (trait
//! [`Plugin`], macro [`export_plugin!`]) y los hosts ([`Instance`],
//! [`Registry`]). No depende de nada del resto de la suite.

mod param;
mod registry;
pub mod eq3;
pub mod smooth;

pub use param::{ParamInfo, ParamKind, Snap, Unit};
pub use registry::{Factory, Faults, Registry};

use serde::{Deserialize, Serialize};

/// Versión del ABI binario (WebAssembly).
pub const ABI_VERSION: u32 = 1;

/// Descripción de un plugin: identidad y parámetros.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Descriptor {
    /// Único y estable: `autor.nombre`.
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    #[serde(default)]
    pub description: String,
    pub params: Vec<ParamInfo>,
    /// Gráfico que el host puede dibujar al lado de las perillas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<Graph>,
    /// Parámetros que se mueven juntos mientras un interruptor está puesto.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

/// Mientras el parámetro `toggle` está puesto, los `params` valen lo mismo:
/// el host, al mover uno, mueve los demás. El plugin igual tiene que usar el
/// primero para todos, por si un host no lo hace.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Link {
    pub toggle: String,
    pub params: Vec<String>,
}

/// Qué curva describe a un plugin, dicha con sus parámetros (por `id`): el
/// host la dibuja con los valores que tienen las perillas.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Graph {
    /// Respuesta en frecuencia de un pasa-altos y un pasa-bajos de 2 polos en
    /// serie: `hp` y `lp` son los cortes en Hz (el pasa-altos no actúa en el
    /// mínimo de su parámetro ni el pasa-bajos en su máximo) y `reso`, la
    /// resonancia de 0 a 100 (ver [`damping`]). `slope` es una opción: 0 = 12
    /// dB por octava y 1 = 24 (una segunda etapa igual, sin resonancia).
    Filter {
        #[serde(default)]
        slope: Option<String>,
        #[serde(default)]
        hp: Option<String>,
        #[serde(default)]
        lp: Option<String>,
        #[serde(default)]
        reso: Option<String>,
    },
}

/// Amortiguación (1/Q) de un filtro de 2 polos para una resonancia de 0 a 1:
/// 2 es sin pico y cerca de 0 auto-oscila.
pub fn damping(reso: f32) -> f32 {
    2.0 - 1.9 * reso.clamp(0.0, 1.0)
}

/// Amortiguación de la segunda etapa de un filtro de 24 dB por octava: plana
/// (Butterworth), para que la resonancia la ponga sólo la primera.
pub const FLAT_DAMPING: f32 = std::f32::consts::SQRT_2;

/// Ganancia en `hz` de la curva de [`Graph::Filter`]: pasa-altos y pasa-bajos
/// de 2 polos en serie (`None` = no actúa), con resonancia de 0 a 1; `steep`
/// es la pendiente de 24 dB por octava.
pub fn filter_gain(hp: Option<f32>, lp: Option<f32>, reso: f32, steep: bool, hz: f32) -> f32 {
    // |H|² de una etapa, con w = frecuencia relativa al corte.
    let stage = |cut: f32, high: bool, k: f32| {
        let w2 = (hz / cut.max(1e-3)).powi(2);
        (if high { w2 * w2 } else { 1.0 }) / ((1.0 - w2).powi(2) + k * k * w2)
    };
    let side = |cut: Option<f32>, high: bool| {
        cut.map_or(1.0, |c| stage(c, high, damping(reso)) * if steep { stage(c, high, FLAT_DAMPING) } else { 1.0 })
    };
    (side(hp, true) * side(lp, false)).sqrt()
}

impl Descriptor {
    /// Valida lo que el host necesita para confiar en el descriptor.
    pub fn validate(&self) -> Result<(), String> {
        let id_ok = !self.id.is_empty()
            && self.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'));
        if !id_ok {
            return Err(format!("id inválido: {:?} (minúsculas, dígitos, '.', '-', '_')", self.id));
        }
        for (i, p) in self.params.iter().enumerate() {
            p.validate().map_err(|e| format!("parámetro {i} ({}): {e}", p.id))?;
            if self.params[..i].iter().any(|q| q.id == p.id) {
                return Err(format!("parámetro repetido: {}", p.id));
            }
        }
        for id in self.links.iter().flat_map(|l| l.params.iter().chain([&l.toggle])) {
            if self.param_index(id).is_none() {
                return Err(format!("un enlace nombra un parámetro que no existe: {id}"));
            }
        }
        if let Some(Graph::Filter { hp, lp, reso, slope }) = &self.graph {
            for id in [hp, lp, reso, slope].into_iter().flatten() {
                if self.param_index(id).is_none() {
                    return Err(format!("el gráfico nombra un parámetro que no existe: {id}"));
                }
            }
        }
        Ok(())
    }

    pub fn param_index(&self, id: &str) -> Option<usize> {
        self.params.iter().position(|p| p.id == id)
    }
}

/// Transporte del host en cada llamada a `process`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transport {
    pub sample_rate: f32,
    /// BPM.
    pub tempo: f64,
    /// Negras desde el play.
    pub beat: f64,
    pub playing: bool,
}

impl Transport {
    /// Segundos que dura `steps` semicorcheas al tempo actual.
    pub fn steps_to_secs(&self, steps: f32) -> f32 {
        steps * 15.0 / self.tempo.max(1.0) as f32
    }
}

/// Resultado de `process`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// La salida es silencio y lo seguirá siendo mientras la entrada lo sea.
    pub silent: bool,
}

/// Lo que implementa un autor de plugins.
///
/// Reglas de tiempo real: `new` puede reservar memoria; `set_param`, `process`
/// y `reset` no (ni bloquear, ni hacer I/O).
pub trait Plugin: Send + 'static {
    fn descriptor() -> Descriptor
    where
        Self: Sized;

    fn new(sample_rate: f32, max_block: usize) -> Self
    where
        Self: Sized;

    /// Valor en unidades reales, dentro del rango declarado. Rige desde el
    /// primer sample del próximo `process`.
    fn set_param(&mut self, index: usize, value: f32);

    /// Procesa en el lugar. `left.len() == right.len() <= max_block`.
    fn process(&mut self, left: &mut [f32], right: &mut [f32], transport: &Transport) -> Status;

    /// Borra el estado interno (colas de delay, reverb…).
    fn reset(&mut self) {}
}

/// Instancia vista desde el host (objeto: nativo o WebAssembly).
pub trait Instance: Send {
    fn set_param(&mut self, index: usize, value: f32);
    fn process(&mut self, left: &mut [f32], right: &mut [f32], transport: &Transport) -> Status;
    fn reset(&mut self);
}

impl<P: Plugin> Instance for P {
    fn set_param(&mut self, index: usize, value: f32) {
        Plugin::set_param(self, index, value);
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32], transport: &Transport) -> Status {
        Plugin::process(self, left, right, transport)
    }
    fn reset(&mut self) {
        Plugin::reset(self);
    }
}

/// Serializa un descriptor (lo usa `export_plugin!`).
pub fn to_json(d: &Descriptor) -> String {
    serde_json::to_string(d).unwrap_or_default()
}

pub fn from_json(s: &str) -> Result<Descriptor, String> {
    serde_json::from_str(s).map_err(|e| e.to_string())
}

/// Exporta un [`Plugin`] con el ABI binario de teleplug (sólo en `wasm32`).
///
/// ```ignore
/// struct Bitcrush { .. }
/// impl teleplug::Plugin for Bitcrush { .. }
/// teleplug::export_plugin!(Bitcrush);
/// ```
#[macro_export]
macro_rules! export_plugin {
    ($t:ty) => {
        #[cfg(target_arch = "wasm32")]
        mod __teleplug_export {
            use super::*;
            use $crate::Plugin as _;

            struct Inst {
                plugin: $t,
                bufs: [::std::vec::Vec<f32>; 2],
                max_block: usize,
                sample_rate: f32,
            }

            static DESC: ::std::sync::OnceLock<::std::string::String> = ::std::sync::OnceLock::new();

            fn desc() -> &'static str {
                DESC.get_or_init(|| $crate::to_json(&<$t>::descriptor()))
            }

            fn inst(p: i32) -> &'static mut Inst {
                // SAFETY: el host sólo pasa punteros devueltos por `tp_new`.
                unsafe { &mut *(p as usize as *mut Inst) }
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn tp_abi() -> i32 {
                $crate::ABI_VERSION as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn tp_descriptor() -> i32 {
                desc().as_ptr() as usize as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn tp_descriptor_len() -> i32 {
                desc().len() as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn tp_new(sample_rate: f32, max_block: i32) -> i32 {
                let mb = max_block.max(1) as usize;
                let i = ::std::boxed::Box::new(Inst {
                    plugin: <$t>::new(sample_rate, mb),
                    bufs: [::std::vec![0.0; mb], ::std::vec![0.0; mb]],
                    max_block: mb,
                    sample_rate,
                });
                ::std::boxed::Box::into_raw(i) as usize as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn tp_buffer(p: i32, channel: i32) -> i32 {
                inst(p).bufs[(channel & 1) as usize].as_mut_ptr() as usize as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn tp_set_param(p: i32, index: i32, value: f32) {
                inst(p).plugin.set_param(index.max(0) as usize, value);
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn tp_process(p: i32, frames: i32, tempo: f64, beat: f64, playing: i32) -> i32 {
                let i = inst(p);
                let n = (frames.max(0) as usize).min(i.max_block);
                let t = $crate::Transport { sample_rate: i.sample_rate, tempo, beat, playing: playing != 0 };
                let [l, r] = &mut i.bufs;
                let s = i.plugin.process(&mut l[..n], &mut r[..n], &t);
                s.silent as i32
            }

            #[unsafe(no_mangle)]
            pub extern "C" fn tp_reset(p: i32) {
                inst(p).plugin.reset();
            }
        }
    };
}
