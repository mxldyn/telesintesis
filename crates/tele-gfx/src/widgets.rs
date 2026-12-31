//! Piezas de dibujo compartidas por el host y las máquinas: paleta, texto
//! alineado, perillas, marco de foco.

use crate::Canvas;

pub mod col {
    //! Los nombres de antes, con los colores de ahora (ver [`crate::skin::tok`]).
    use crate::skin::{hue, tok};
    pub fn bg() -> u32 {
        tok::back()
    }
    pub fn dot() -> u32 {
        tok::dot()
    }
    pub fn panel() -> u32 {
        tok::panel()
    }
    pub fn panel2() -> u32 {
        tok::panel_hi()
    }
    pub fn line() -> u32 {
        tok::edge()
    }
    pub fn dim() -> u32 {
        tok::off()
    }
    pub fn mid() -> u32 {
        tok::label_dim()
    }
    pub fn fg() -> u32 {
        tok::label()
    }
    pub fn bright() -> u32 {
        tok::ink()
    }
    /// El acento: lo elegido y lo encendido.
    pub fn acid() -> u32 {
        tok::lit()
    }
    pub fn black() -> u32 {
        tok::back()
    }
    pub fn red() -> u32 {
        tok::alert()
    }
    pub fn solo() -> u32 {
        hue::sun()
    }
    pub fn meter() -> [(u32, u32); 3] {
        [(tok::go(), tok::unlit()), (hue::sun(), tok::unlit()), (tok::alert(), tok::unlit())]
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn cx(&self) -> i32 {
        self.x + self.w / 2
    }
}

pub fn text(c: &mut Canvas, x: i32, y: i32, s: &str, color: u32) {
    c.text(x, y, s, color);
}
pub fn text_w(s: &str) -> i32 {
    s.chars().count() as i32 * 8
}
pub fn text_r(c: &mut Canvas, xr: i32, y: i32, s: &str, color: u32) {
    c.text(xr - text_w(s), y, s, color);
}
pub fn text_c(c: &mut Canvas, cx: i32, y: i32, s: &str, color: u32) {
    c.text(cx - text_w(s) / 2, y, s, color);
}
/// Lo que ocupa un texto con la fuente chica (6×12).
pub fn small_w(s: &str) -> i32 {
    s.chars().count() as i32 * crate::font::SMALL_W
}
/// Texto centrado con la fuente chica: para las leyendas de botones chicos.
pub fn small_c(c: &mut Canvas, cx: i32, y: i32, s: &str, color: u32) {
    c.text_small(cx - small_w(s) / 2, y, s, color);
}

/// Texto agrandado `scale` veces, con píxeles enteros. Devuelve la x donde terminó.
pub fn text_big(c: &mut Canvas, mut x: i32, y: i32, s: &str, scale: i32, color: u32) -> i32 {
    for ch in s.chars() {
        let g = crate::font::glyph(ch);
        let width = if g.wide { 16 } else { 8 };
        for (dy, row) in g.rows.iter().enumerate() {
            for dx in (0..width).filter(|dx| row >> (15 - dx) & 1 != 0) {
                c.rect(x + dx * scale, y + dy as i32 * scale, scale, scale, color);
            }
        }
        x += width * scale;
    }
    x
}

pub fn dashed(c: &mut Canvas, r: Rect, color: u32) {
    for i in (0..r.w).step_by(8) {
        c.rect(r.x + i, r.y, 4, 1, color);
        c.rect(r.x + i, r.y + r.h - 1, 4, 1, color);
    }
    for i in (0..r.h).step_by(8) {
        c.rect(r.x, r.y + i, 1, 4, color);
        c.rect(r.x + r.w - 1, r.y + i, 1, 4, color);
    }
}

/// El elemento en foco: un contorno fino.
pub fn focus_frame(c: &mut Canvas, r: Rect) {
    crate::skin::focus(c, r);
}

/// Perilla: `v` 0..1 con barrido de 270°. El aro y la aguja se dibujan con
/// los bordes suavizados: cada píxel se pinta según cuánto lo toca el trazo.
pub fn knob(c: &mut Canvas, cx: i32, cy: i32, r: i32, v: f32, ring: u32, pointer: u32) {
    for y in -r - 1..=r + 1 {
        for x in -r - 1..=r + 1 {
            let from_ring = (((x * x + y * y) as f32).sqrt() - r as f32).abs();
            c.blend(cx + x, cy + y, ring, STROKE - from_ring);
        }
    }
    let a = (135.0 + 270.0 * v).to_radians();
    let reach = (r - 1) as f32;
    let (ex, ey) = (reach * a.cos(), reach * a.sin());
    let (x0, x1) = (ex.min(0.0).floor() as i32 - 1, ex.max(0.0).ceil() as i32 + 1);
    let (y0, y1) = (ey.min(0.0).floor() as i32 - 1, ey.max(0.0).ceil() as i32 + 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            // Distancia al tramo que va del centro a la punta.
            let along = ((x as f32 * ex + y as f32 * ey) / (reach * reach).max(1.0)).clamp(0.0, 1.0);
            let (px, py) = (x as f32 - along * ex, y as f32 - along * ey);
            c.blend(cx + x, cy + y, pointer, STROKE - (px * px + py * py).sqrt());
        }
    }
}

/// Opacidad de un trazo suavizado justo en su eje: algo más de 1 para que el
/// centro quede lleno y el trazo no se vea más fino que una línea recta.
const STROKE: f32 = 1.2;

