use crate::font;
use std::path::Path;

/// Framebuffer 0x00RRGGBB. Las coordenadas se recortan al lienzo.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![0; w * h] }
    }

    /// Cambia el tamaño (y borra el contenido) si es distinto del actual.
    pub fn resize(&mut self, w: usize, h: usize) {
        if (w, h) != (self.w, self.h) {
            *self = Self::new(w, h);
        }
    }

    pub fn fill(&mut self, color: u32) {
        self.px.fill(color);
    }

    #[inline]
    pub fn pixel(&mut self, x: i32, y: i32, color: u32) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.px[y as usize * self.w + x as usize] = color;
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let (x0, y0) = (x.clamp(0, self.w as i32) as usize, y.clamp(0, self.h as i32) as usize);
        let (x1, y1) = ((x + w).clamp(0, self.w as i32) as usize, (y + h).clamp(0, self.h as i32) as usize);
        for row in y0..y1 {
            self.px[row * self.w + x0..row * self.w + x1].fill(color);
        }
    }

    /// Borde de un píxel.
    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        self.rect(x, y, w, 1, color);
        self.rect(x, y + h - 1, w, 1, color);
        self.rect(x, y, 1, h, color);
        self.rect(x + w - 1, y, 1, h, color);
    }

    /// Mezcla `color` sobre lo que hay, con opacidad `alpha` de 0 a 1: para
    /// los bordes suavizados de lo que no cae justo en la grilla.
    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, color: u32, alpha: f32) {
        if alpha <= 0.0 || x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return;
        }
        let p = &mut self.px[y as usize * self.w + x as usize];
        let a = (alpha.min(1.0) * 256.0) as u32;
        let under = *p;
        let mix = |shift: u32| {
            let (from, to) = ((under >> shift) & 0xff, (color >> shift) & 0xff);
            ((from * (256 - a) + to * a) >> 8) << shift
        };
        *p = mix(16) | mix(8) | mix(0);
    }

    /// Línea de un píxel de ancho. Las horizontales, las verticales y las
    /// diagonales exactas caen en la grilla; las demás reparten cada paso
    /// entre los dos píxeles que tocan, así no se ven en escalera.
    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u32) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let steep = dy.abs() > dx.abs();
        // Se avanza de a un píxel por el eje largo; el otro va con decimales.
        let (long, short) = if steep { (dy, dx) } else { (dx, dy) };
        let slope = if long == 0 { 0.0 } else { short as f32 / long.abs() as f32 };
        for i in 0..=long.abs() {
            let along = (if steep { y0 } else { x0 }) + i * long.signum();
            let across = (if steep { x0 } else { y0 }) as f32 + slope * i as f32;
            let (near, part) = (across.floor(), across - across.floor());
            for (k, alpha) in [(near as i32, 1.0 - part), (near as i32 + 1, part)] {
                if steep {
                    self.blend(k, along, color, alpha);
                } else {
                    self.blend(along, k, color, alpha);
                }
            }
        }
    }

    /// Dibuja `c` (sin fondo) y devuelve su ancho en píxeles.
    pub fn glyph(&mut self, x: i32, y: i32, c: char, color: u32) -> i32 {
        let g = font::glyph(c);
        let width = if g.wide { 16 } else { 8 };
        for (dy, row) in g.rows.iter().enumerate() {
            for dx in 0..width {
                if row >> (15 - dx) & 1 != 0 {
                    self.pixel(x + dx, y + dy as i32, color);
                }
            }
        }
        width
    }

    /// Dibuja texto (sin fondo) y devuelve la x donde terminó.
    pub fn text(&mut self, mut x: i32, y: i32, text: &str, color: u32) -> i32 {
        for c in text.chars() {
            x += self.glyph(x, y, c, color);
        }
        x
    }

    /// Texto con la fuente chica (6×12); devuelve la x donde terminó.
    pub fn text_small(&mut self, mut x: i32, y: i32, text: &str, color: u32) -> i32 {
        for ch in text.chars() {
            for (dy, row) in font::small_glyph(ch).iter().enumerate() {
                for dx in (0..font::SMALL_W).filter(|dx| row >> (7 - dx) & 1 != 0) {
                    self.pixel(x + dx, y + dy as i32, color);
                }
            }
            x += font::SMALL_W;
        }
        x
    }

    pub fn save_png(&self, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let bytes: Vec<u8> = self.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        enc.write_header()?.write_image_data(&bytes)?;
        Ok(())
    }
}

/// Copia `src` a una superficie de `dw`×`dh` con escala entera (píxeles
/// nítidos), centrado; lo que sobra se pinta de `border`.
pub fn blit_scaled(src: &Canvas, dst: &mut [u32], dw: usize, dh: usize, border: u32) {
    let scale = (dw / src.w).min(dh / src.h).max(1);
    let (ow, oh) = ((src.w * scale).min(dw), (src.h * scale).min(dh));
    let (ox, oy) = ((dw - ow) / 2, (dh - oh) / 2);
    if ow < dw || oh < dh {
        dst.fill(border);
    }
    for y in 0..oh {
        let row = &src.px[(y / scale) * src.w..][..src.w];
        let out = &mut dst[(oy + y) * dw + ox..][..ow];
        if y % scale != 0 {
            // Fila repetida: se copia la anterior ya escalada.
            let (prev, cur) = dst.split_at_mut((oy + y) * dw);
            cur[ox..ox + ow].copy_from_slice(&prev[(oy + y - 1) * dw + ox..][..ow]);
            continue;
        }
        for (x, o) in out.iter_mut().enumerate() {
            *o = row[x / scale];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primitives_clip_instead_of_panicking() {
        let mut c = Canvas::new(32, 16);
        c.rect(-10, -10, 100, 100, 1);
        assert!(c.px.iter().all(|p| *p == 1));
        c.line(-50, -50, 90, 40, 2);
        c.text(28, 8, "Hola ⚠", 3);
        c.frame(-1, -1, 40, 20, 4);
        c.blend(-1, 99, 5, 1.0);
    }

    #[test]
    fn straight_lines_land_on_the_grid_and_slanted_ones_fade_at_the_edges() {
        let white = 0xffffff;
        let lit = |c: &Canvas| c.px.iter().filter(|p| **p != 0).count();
        // Horizontal, vertical y diagonal exacta: píxeles enteros, uno por paso.
        for (x1, y1) in [(7, 0), (0, 7), (7, 7)] {
            let mut c = Canvas::new(8, 8);
            c.line(0, 0, x1, y1, white);
            assert!(c.px.iter().all(|p| *p == 0 || *p == white) && lit(&c) == 8, "{x1},{y1}");
        }
        // Inclinada: los extremos enteros y, en el medio, dos píxeles por paso
        // que entre los dos suman uno entero.
        let mut c = Canvas::new(8, 8);
        c.line(0, 0, 6, 3, white);
        assert_eq!((c.px[0], c.px[3 * 8 + 6]), (white, white));
        let (up, down) = (c.px[8 + 3] & 0xff, c.px[2 * 8 + 3] & 0xff);
        assert!(up > 0x60 && down > 0x60 && (up + down).abs_diff(0xff) <= 2, "{up:x} {down:x}");
        // De derecha a izquierda es la misma línea.
        let mut back = Canvas::new(8, 8);
        back.line(6, 3, 0, 0, white);
        assert_eq!(back.px, c.px);
    }

    #[test]
    fn blending_mixes_with_what_is_underneath() {
        let mut c = Canvas::new(2, 1);
        c.px = vec![0x000000, 0x202020];
        c.blend(0, 0, 0xff8000, 0.5);
        c.blend(1, 0, 0xffffff, 1.0);
        c.blend(1, 0, 0x000000, 0.0);
        assert_eq!(c.px, [0x7f4000, 0xffffff]);
    }

    #[test]
    fn text_draws_pixels_and_advances() {
        let mut c = Canvas::new(64, 16);
        assert_eq!(c.text(0, 0, "ab", 7), 16);
        assert!(c.px.contains(&7));
    }

    #[test]
    fn blit_scales_by_whole_pixels_and_centers() {
        let mut src = Canvas::new(2, 2);
        src.px = vec![1, 2, 3, 4];
        // 5×4: escala 2, una columna de borde repartida (0 a la izquierda, 1 a la derecha).
        let mut dst = vec![0; 20];
        blit_scaled(&src, &mut dst, 5, 4, 9);
        assert_eq!(dst, [1, 1, 2, 2, 9, 1, 1, 2, 2, 9, 3, 3, 4, 4, 9, 3, 3, 4, 4, 9]);
        // Superficie más chica que el lienzo: recorta sin romperse.
        let mut small = vec![0; 1];
        blit_scaled(&src, &mut small, 1, 1, 9);
        assert_eq!(small, [1]);
    }
}
