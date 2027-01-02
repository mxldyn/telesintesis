//! Bloques de DSP: samples y voz de reproducción (los efectos son plugins: `plugins/tele-fx`).

pub mod complex;
pub mod parts;
pub mod sample;
pub mod sends;
pub mod voice;

pub use complex::Cplx;
pub use sample::Sample;
pub use voice::{Direction, Shape, Stretch, Voice, VoiceParams};
