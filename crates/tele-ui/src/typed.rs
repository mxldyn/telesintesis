//! Valores escritos a mano en una perilla: se los compara con las cifras que
//! la perilla puede mostrar.

use ratatui::crossterm::event::KeyCode;
use tele_gfx::Canvas;
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{Rect, text_c, text_w};

/// El campo donde se escribe el valor de una perilla. Arranca mostrando el
/// valor que tiene, seleccionado: lo primero que se escribe lo reemplaza,
/// `⌫` lo borra y `Enter` sin tocar nada lo deja como estaba.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    text: String,
    untouched: bool,
}

impl Default for Field {
    fn default() -> Self {
        Self { text: String::new(), untouched: true }
    }
}

impl Field {
    /// Lo escrito (vacío mientras sigue el valor de antes).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Todavía muestra el valor de antes, sin escribir nada.
    pub fn untouched(&self) -> bool {
        self.untouched
    }

    /// `⌫` o un carácter; las demás teclas no hacen nada acá.
    pub fn key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Backspace | KeyCode::Delete if self.untouched => self.untouched = false,
            KeyCode::Backspace => {
                self.text.pop();
            }
            KeyCode::Char(c) if !c.is_control() => {
                if self.untouched {
                    (self.text, self.untouched) = (String::new(), false);
                }
                if self.text.chars().count() < 12 {
                    self.text.push(c);
                }
            }
            _ => {}
        }
    }

    /// El campo centrado en `cx`, de `top` a `top + h` y a lo sumo `max_w` de
    /// ancho: un visor con el contorno del foco. Sin tocar, `shown` (el
    /// valor de antes) resaltado como selección.
    pub fn draw(&self, c: &mut Canvas, cx: i32, top: i32, h: i32, max_w: i32, shown: &str) {
        let inside = if self.untouched { shown.to_string() } else { format!("{}_", self.text) };
        let fw = (text_w(&inside) + 20).max(56).min(max_w);
        let r = Rect { x: cx - fw / 2, y: top, w: fw, h };
        skin::screen(c, r);
        skin::round_frame(c, r, 2, tok::focus());
        if self.untouched {
            let tw = text_w(shown) + 4;
            c.rect(cx - tw / 2, top + 2, tw, h - 4, skin::cur());
            text_c(c, cx, top + 2, shown, tok::lit());
        } else {
            c.text(cx - text_w(&inside) / 2, top + 2, &inside, tok::lit());
        }
    }
}

/// El número que muestra una cifra de perilla ("12.2ms" → 12.2, "6.04k" →
/// 6040, "-12" → -12, "L12" → -12, "C" → 0, "3/4" → 0.75), o `None` si no
/// muestra un número.
pub fn shown_number(s: &str) -> Option<f32> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("c") {
        return Some(0.0);
    }
    // El panorama: L a la izquierda (negativo), R a la derecha.
    let side = |rest: &str| rest.trim_start().starts_with(|c: char| c.is_ascii_digit());
    let (sign, s) = match s.as_bytes().first() {
        Some(b'L' | b'l') if side(&s[1..]) => (-1.0, s[1..].trim_start()),
        Some(b'R' | b'r') if side(&s[1..]) => (1.0, s[1..].trim_start()),
        _ => (1.0, s),
    };
    let start = s.find(|c: char| c.is_ascii_digit() || c == '-' || c == '+' || c == '.')?;
    let rest = &s[start..];
    let len = rest
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && (c == '-' || c == '+'))))
        .map_or(rest.len(), |(i, _)| i);
    let mut n: f32 = rest[..len].parse().ok()?;
    let after = &rest[len..];
    if let Some(den) = after.strip_prefix('/') {
        let dl = den.find(|c: char| !c.is_ascii_digit()).unwrap_or(den.len());
        n /= den[..dl].parse::<f32>().ok().filter(|&d| d != 0.0)?;
    } else if after.starts_with(['k', 'K']) {
        n *= 1000.0;
    }
    Some(sign * n)
}

/// El valor (de `values`) cuya cifra se parece más a lo escrito: un nombre
/// igual ("C#3", "FWD", "INF") gana; si no, el número más cercano.
pub fn closest_value(typed: &str, values: impl Iterator<Item = (u8, String)>) -> Option<u8> {
    let typed = typed.trim();
    let want = shown_number(typed);
    let mut best: Option<(u8, f32)> = None;
    for (v, shown) in values {
        if shown.trim().eq_ignore_ascii_case(typed) {
            return Some(v);
        }
        if let (Some(w), Some(n)) = (want, shown_number(&shown)) {
            let d = (n - w).abs();
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((v, d));
            }
        }
    }
    best.map(|(v, _)| v)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_starts_with_the_value_selected_and_typing_replaces_it() {
        let mut f = Field::default();
        assert!(f.untouched());
        f.key(KeyCode::Char('5'));
        assert_eq!((f.text(), f.untouched()), ("5", false), "lo primero reemplaza");
        f.key(KeyCode::Char('0'));
        f.key(KeyCode::Backspace);
        assert_eq!(f.text(), "5");
        // ⌫ con el valor seleccionado lo borra entero.
        let mut f = Field::default();
        f.key(KeyCode::Backspace);
        assert_eq!((f.text(), f.untouched()), ("", false));
    }

    #[test]
    fn reads_the_number_a_knob_shows() {
        assert_eq!(shown_number("12.2ms"), Some(12.2));
        assert_eq!(shown_number("6.04k"), Some(6040.0));
        assert_eq!(shown_number("-12"), Some(-12.0));
        assert_eq!(shown_number("L12"), Some(-12.0));
        assert_eq!(shown_number("L 50"), Some(-50.0));
        assert_eq!(shown_number("+3.5 dB"), Some(3.5));
        assert_eq!(shown_number("C"), Some(0.0));
        assert_eq!(shown_number("3/4"), Some(0.75));
        assert_eq!(shown_number("FWD"), None);
        assert_eq!(shown_number("-inf"), None);
    }

    #[test]
    fn a_typed_value_goes_to_the_closest_one_a_name_wins() {
        let shown = |v: u8| format!("{:.1}ms", v as f32 * 0.5);
        assert_eq!(closest_value("12.6", (0..=127).map(|v| (v, shown(v)))), Some(25));
        assert_eq!(closest_value("fwd", ["FWD", "REV"].iter().enumerate().map(|(v, s)| (v as u8, s.to_string()))), Some(0));
        assert_eq!(closest_value("hola", (0..=3).map(|v| (v, shown(v)))), None);
    }
}
