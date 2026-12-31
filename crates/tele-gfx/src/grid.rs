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
    pub fn bg() -> u32 {
        tok::back()
    }
    pub fn fg() -> u32 {
        tok::label()
    }
    pub fn bright() -> u32 {
        tok::ink()
    }
    pub fn black() -> u32 {
        tok::back()
    }
    pub fn red() -> u32 {
        tok::alert()
    }
    pub fn green() -> u32 {
        tok::go()
    }
    pub fn yellow() -> u32 {
        tok::lit()
    }
    pub fn blue() -> u32 {
        hue::blue()
    }
    pub fn magenta() -> u32 {
        hue::indigo()
    }
    pub fn cyan() -> u32 {
        hue::aqua()
    }
    pub fn gray() -> u32 {
        tok::label_dim()
    }
    pub fn dark_gray() -> u32 {
        tok::off()
    }
    pub fn light_red() -> u32 {
        hue::pink()
    }
    pub fn light_green() -> u32 {
        hue::leaf()
    }
    pub fn light_yellow() -> u32 {
        hue::sun()
    }
    pub fn light_blue() -> u32 {
        crate::skin::mix(hue::blue(), tok::ink(), 0.5)
    }
    pub fn light_magenta() -> u32 {
        crate::skin::mix(hue::indigo(), tok::ink(), 0.5)
    }
    pub fn light_cyan() -> u32 {
        crate::skin::mix(hue::aqua(), tok::ink(), 0.5)
    }
    pub fn border() -> u32 {
        tok::groove()
    }
}

fn rgb(c: Color, default: u32) -> u32 {
    use palette::*;
    match c {
        Color::Reset => default,
        Color::Black => black(),
        Color::Red => red(),
        Color::Green => green(),
        Color::Yellow => yellow(),
        Color::Blue => blue(),
        Color::Magenta => magenta(),
        Color::Cyan => cyan(),
        Color::Gray => gray(),
        Color::DarkGray => dark_gray(),
        Color::LightRed => light_red(),
        Color::LightGreen => light_green(),
        Color::LightYellow => light_yellow(),
        Color::LightBlue => light_blue(),
        Color::LightMagenta => light_magenta(),
        Color::LightCyan => light_cyan(),
        Color::White => bright(),
        Color::Rgb(r, g, b) => (r as u32) << 16 | (g as u32) << 8 | b as u32,
        Color::Indexed(i) => [black(), red(), green(), yellow(), blue(), magenta(), cyan(), gray()][i as usize % 8],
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
            canvas.fill(palette::bg());
        }
        let mut changed = 0;
        for (i, cell) in buf.content.iter().enumerate() {
            let m = cell.modifier;
            let mut fg = rgb(cell.fg, if m.contains(Modifier::BOLD) { palette::bright() } else { palette::fg() });
            let mut bg = rgb(cell.bg, palette::bg());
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
        assert!(canvas.px.contains(&palette::red()));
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
        assert!(canvas.px.iter().all(|p| *p == palette::green()));
    }
}
