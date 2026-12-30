//! Fuente bitmap de 8×16 (subconjunto de GNU Unifont) y una chica de 6×12
//! (Spleen), para las leyendas de los botones chicos. Ver `font/LICENSE.md`.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    /// 16 píxeles de ancho en vez de 8.
    pub wide: bool,
    /// Una fila por elemento; el bit 15 es el píxel de la izquierda.
    pub rows: [u16; 16],
}

static FONT: OnceLock<Vec<(u32, Glyph)>> = OnceLock::new();

fn parse() -> Vec<(u32, Glyph)> {
    let mut out = Vec::with_capacity(2048);
    for line in include_str!("../font/unifont-subset.hex").lines() {
        let Some((code, hex)) = line.split_once(':') else { continue };
        let Ok(code) = u32::from_str_radix(code, 16) else { continue };
        let wide = hex.len() == 64;
        let digits = if wide { 4 } else { 2 };
        let mut rows = [0u16; 16];
        for (i, row) in rows.iter_mut().enumerate() {
            let v = u16::from_str_radix(&hex[i * digits..(i + 1) * digits], 16).unwrap_or(0);
            *row = if wide { v } else { v << 8 };
        }
        out.push((code, Glyph { wide, rows }));
    }
    out.sort_by_key(|g| g.0);
    out
}

/// El glifo de `c`, o el de `?` si la fuente no lo tiene.
pub fn glyph(c: char) -> &'static Glyph {
    let font = FONT.get_or_init(parse);
    let find = |c: char| font.binary_search_by_key(&(c as u32), |g| g.0).ok().map(|i| &font[i].1);
    find(c).or_else(|| find('?')).expect("la fuente trae '?'")
}

/// Ancho y alto de una letra de la fuente chica.
pub const SMALL_W: i32 = 6;
pub const SMALL_H: i32 = 12;

static SMALL: OnceLock<Vec<(u32, [u8; 12])>> = OnceLock::new();

fn parse_small() -> Vec<(u32, [u8; 12])> {
    let mut out = Vec::with_capacity(600);
    for line in include_str!("../font/spleen-6x12.hex").lines() {
        let Some((code, hex)) = line.split_once(':') else { continue };
        let (Ok(code), true) = (u32::from_str_radix(code, 16), hex.len() == 24) else { continue };
        out.push((code, std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0))));
    }
    out.sort_by_key(|g| g.0);
    out
}

/// El glifo chico de `c` (una fila por elemento; el bit 7 es el píxel de la
/// izquierda), o el de `?` si la fuente no lo tiene.
pub fn small_glyph(c: char) -> &'static [u8; 12] {
    let font = SMALL.get_or_init(parse_small);
    let find = |c: char| font.binary_search_by_key(&(c as u32), |g| g.0).ok().map(|i| &font[i].1);
    find(c).or_else(|| find('?')).expect("la fuente chica trae '?'")
}

impl Glyph {
    /// El glifo en 8 columnas: los anchos se comprimen juntando de a dos.
    pub fn narrow(&self) -> [u8; 16] {
        self.rows.map(|row| {
            if !self.wide {
                return (row >> 8) as u8;
            }
            (0..8).fold(0u8, |acc, i| acc << 1 | (row >> (14 - 2 * i) & 3 != 0) as u8)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_what_the_screens_use() {
        let fallback = *glyph('?');
        for c in "AaZz09 áéíóúñÑ¿¡ │─┌┐└┘█▲⌒●○◇♪■▶·→←↑↓⌫⟨⟩".chars() {
            assert!(c == '?' || *glyph(c) != fallback, "falta {c:?}");
        }
    }

    #[test]
    fn wide_glyphs_fit_in_a_cell() {
        let g = glyph('⚠');
        assert!(g.wide);
        assert!(g.narrow().iter().any(|r| *r != 0));
    }
}

#[cfg(test)]
mod small_tests {
    use super::*;

    #[test]
    fn the_small_font_has_the_letters_and_fits_six_columns() {
        for c in "abcdefghijklmnopqrstuvwxyz0123456789<>?".chars() {
            let g = small_glyph(c);
            assert!(g.iter().any(|r| *r != 0) && g.iter().all(|r| r & 0x03 == 0), "{c}");
        }
        assert_ne!(small_glyph('a'), small_glyph('b'));
    }
}
