//! Puente texto → píxeles: pinta un buffer de ratatui como grilla de celdas.

use crate::canvas::Canvas;
use crate::font;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

pub const CELL_W: usize = 8;
pub const CELL_H: usize = 16;

/// Paleta de la suite (no depende de la terminal de nadie): los dieciséis
/// colores de las pantallas de texto, con los de [`crate::skin`].
pub mod palette {
    use crate::skin::{hue, tok};
    pub const BG: u32 = tok::BACK;
    pub const FG: u32 = tok::LABEL;
    pub const BRIGHT: u32 = tok::INK;
    pub const BLACK: u32 = tok::BACK;
    pub const RED: u32 = tok::ALERT;
    pub const GREEN: u32 = tok::GO;
    pub const YELLOW: u32 = tok::LIT;
    pub const BLUE: u32 = hue::BLUE;
    pub const MAGENTA: u32 = hue::INDIGO;
    pub const CYAN: u32 = hue::AQUA;
    pub const GRAY: u32 = tok::LABEL_DIM;
    pub const DARK_GRAY: u32 = tok::OFF;
    pub const LIGHT_RED: u32 = hue::PINK;
    pub const LIGHT_GREEN: u32 = hue::LEAF;
    pub const LIGHT_YELLOW: u32 = hue::SUN;
    pub const LIGHT_BLUE: u32 = 0x9ec6ff;
    pub const LIGHT_MAGENTA: u32 = 0xc3c9ff;
    pub const LIGHT_CYAN: u32 = 0x9be2f4;
    pub const BORDER: u32 = tok::GROOVE;
}

fn rgb(c: Color, default: u32) -> u32 {
    use palette::*;
    match c {
        Color::Reset => default,
        Color::Black => BLACK,
        Color::Red => RED,
        Color::Green => GREEN,
        Color::Yellow => YELLOW,
        Color::Blue => BLUE,
        Color::Magenta => MAGENTA,
        Color::Cyan => CYAN,
        Color::Gray => GRAY,
        Color::DarkGray => DARK_GRAY,
        Color::LightRed => LIGHT_RED,
        Color::LightGreen => LIGHT_GREEN,
        Color::LightYellow => LIGHT_YELLOW,
        Color::LightBlue => LIGHT_BLUE,
        Color::LightMagenta => LIGHT_MAGENTA,
        Color::LightCyan => LIGHT_CYAN,
        Color::White => BRIGHT,
        Color::Rgb(r, g, b) => (r as u32) << 16 | (g as u32) << 8 | b as u32,
        Color::Indexed(i) => [BLACK, RED, GREEN, YELLOW, BLUE, MAGENTA, CYAN, GRAY][i as usize % 8],
    }
}

fn mix(a: u32, b: u32) -> u32 {
    ((a >> 1) & 0x7f_7f_7f) + ((b >> 1) & 0x7f_7f_7f)
}

/// Lo que se ve de una celda; si no cambió no se redibuja.
#[derive(Clone, Copy, PartialEq, Default)]
struct Look {
    c: char,
    fg: u32,
    bg: u32,
    underline: bool,
}

#[derive(Default)]
pub struct Grid {
    prev: Vec<Look>,
    cols: u16,
}

impl Grid {
    /// Olvida lo dibujado: el próximo `draw` pinta todo (usar cuando otro
    /// dibujó sobre el lienzo).
    pub fn reset(&mut self) {
        self.prev.clear();
    }

    /// Pinta `buf` en `canvas`. `blink` es la fase del parpadeo. Devuelve
    /// cuántas celdas cambiaron (0 = no hace falta mostrar nada nuevo).
    pub fn draw(&mut self, buf: &Buffer, canvas: &mut Canvas, blink: bool) -> usize {
        let area = buf.area;
        let cells = area.width as usize * area.height as usize;
        if self.prev.len() != cells || self.cols != area.width {
            // Primera vez o cambió el tamaño: todo de nuevo.
            self.prev = vec![Look { c: '\0', ..Look::default() }; cells];
            self.cols = area.width;
            canvas.fill(palette::BG);
        }
        let mut changed = 0;
        for (i, cell) in buf.content.iter().enumerate() {
            let m = cell.modifier;
            let mut fg = rgb(cell.fg, if m.contains(Modifier::BOLD) { palette::BRIGHT } else { palette::FG });
            let mut bg = rgb(cell.bg, palette::BG);
            if m.contains(Modifier::REVERSED) {
                (fg, bg) = (bg, fg);
            }
            if m.contains(Modifier::DIM) {
                fg = mix(fg, bg);
            }
            if m.intersects(Modifier::SLOW_BLINK | Modifier::RAPID_BLINK) && blink {
                fg = mix(mix(fg, bg), bg);
            }
            let c = cell.symbol().chars().next().unwrap_or(' ');
            let look = Look { c, fg, bg, underline: m.contains(Modifier::UNDERLINED) };
            if self.prev[i] == look {
                continue;
            }
            self.prev[i] = look;
            changed += 1;
            let (x, y) = ((i % area.width as usize * CELL_W) as i32, (i / area.width as usize * CELL_H) as i32);
            canvas.rect(x, y, CELL_W as i32, CELL_H as i32, bg);
            if c != ' ' {
                for (dy, row) in font::glyph(c).narrow().iter().enumerate() {
                    for dx in 0..8 {
                        if row >> (7 - dx) & 1 != 0 {
                            canvas.pixel(x + dx, y + dy as i32, fg);
                        }
                    }
                }
            }
            if look.underline {
                canvas.rect(x, y + CELL_H as i32 - 1, CELL_W as i32, 1, fg);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;
    use ratatui::style::Style;

    #[test]
    fn only_changed_cells_are_redrawn() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 2));
        let mut canvas = Canvas::new(80, 32);
        let mut grid = Grid::default();
        buf.set_string(0, 0, "hola", Style::new().fg(Color::Red));
        assert_eq!(grid.draw(&buf, &mut canvas, false), 20);
        assert!(canvas.px.contains(&palette::RED));
        assert_eq!(grid.draw(&buf, &mut canvas, false), 0);
        buf.set_string(3, 1, "x", Style::new());
        assert_eq!(grid.draw(&buf, &mut canvas, false), 1);
    }

    #[test]
    fn reversed_swaps_colours() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 1, 1));
        buf.set_string(0, 0, " ", Style::new().fg(Color::Green).add_modifier(Modifier::REVERSED));
        let mut canvas = Canvas::new(8, 16);
        Grid::default().draw(&buf, &mut canvas, false);
        assert!(canvas.px.iter().all(|p| *p == palette::GREEN));
    }
}
