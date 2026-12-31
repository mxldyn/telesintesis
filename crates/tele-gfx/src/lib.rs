//! tele-gfx — la pantalla de la suite: un lienzo de píxeles que dibujamos
//! nosotros (sin GPU) y una ventana que lo muestra con escala entera.
//!
//! - [`Canvas`]: framebuffer 0RGB con primitivas (rectángulos, líneas, texto).
//! - [`font`]: fuente bitmap de 8×16 embebida.
//! - [`Grid`]: puente que pinta un buffer de ratatui como grilla de celdas,
//!   redibujando sólo las que cambiaron. Deja correr las pantallas de texto
//!   en la ventana mientras se rediseñan con gráficos.
//! - [`run`]: ventana (winit + softbuffer) con teclas apretar/soltar.

mod canvas;
pub mod font;
mod grid;
mod keys;
pub mod palettes;
pub mod skin;
pub mod widgets;
mod window;

pub use canvas::{Canvas, blit_scaled};
pub use grid::{CELL_H, CELL_W, Grid, palette};
pub use window::{Flow, MouseEvent, MouseKind, Screen, run, turn};

/// Tamaño mínimo del lienzo. La ventana lo agranda: el lienzo mide lo que la
/// ventana dividido por una escala entera, así que siempre la llena.
pub const WIDTH: usize = 1200;
pub const HEIGHT: usize = 800;
