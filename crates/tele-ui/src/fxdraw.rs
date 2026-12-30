//! Dibujos de los efectos que comparten las pantallas que los muestran (la
//! página FX de teletrack, el detalle de un canal del mixer): los iconos de
//! sus interruptores y opciones, la llave de sí o no y la curva de un filtro.

use tele_gfx::Canvas;
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{Rect, text, text_w};

/// Fondo de lo que está elegido o encendido.
pub const CURSOR_BG: u32 = tele_gfx::skin::CUR;

/// Dibujo de 12×10 para un interruptor o una opción de un efecto, por su
/// nombre (sin distinguir mayúsculas). Devuelve si lo conoce.
pub fn fx_icon(c: &mut Canvas, x: i32, y: i32, name: &str, color: u32) -> bool {
    let mut path = |points: &[(i32, i32)]| {
        for w in points.windows(2) {
            c.line(x + w[0].0, y + w[0].1, x + w[1].0, y + w[1].1, color);
        }
    };
    match name.to_ascii_lowercase().as_str() {
        // Dos eslabones.
        "sync" | "link" => {
            path(&[(1, 3), (6, 3), (6, 7), (1, 7), (1, 3)]);
            path(&[(5, 5), (11, 5)]);
            path(&[(8, 3), (11, 3), (11, 7), (8, 7)]);
        }
        // Rebote de lado a lado.
        "ping" | "pingpong" | "ping-pong" => path(&[(0, 9), (3, 1), (6, 9), (9, 1), (12, 9)]),
        // Sólo el eco: una gota.
        "wet" => path(&[(6, 0), (2, 6), (3, 9), (6, 10), (9, 9), (10, 6), (6, 0)]),
        // Envío: un golpe y la cola que deja.
        "send" => path(&[(1, 9), (1, 0), (3, 5), (6, 7), (12, 9)]),
        // Cinta: se desliza.
        "tape" => path(&[(0, 9), (3, 8), (5, 6), (7, 4), (9, 2), (12, 1)]),
        // Salto: un escalón.
        "jump" => path(&[(0, 9), (6, 9), (6, 1), (12, 1)]),
        // Fundido: uno baja y el otro sube.
        "fade" => {
            path(&[(0, 1), (12, 9)]);
            path(&[(0, 9), (12, 1)]);
        }
        _ => return false,
    }
    true
}

/// Llave de sí o no dentro de `b`: la perilla a la derecha y encendida con
/// el color `lit` si está puesta.
pub fn switch(c: &mut Canvas, b: Rect, on: bool, lit: u32) {
    tele_gfx::skin::switch(c, b, on, lit);
}

/// Respuesta en frecuencia de un filtro (20 Hz a 20 kHz, de +24 a -36 dB)
/// sobre un visor que ocupa `r`: pasa-altos y pasa-bajos en Hz (`None` = no
/// actúa), resonancia `q` de 0 a 1 y si la pendiente es la de 24 dB por octava.
pub fn filter_response(c: &mut Canvas, r: Rect, hp_hz: Option<f32>, lp_hz: Option<f32>, q: f32, steep: bool, color: u32) {
    // El filo de luz del vidrio cae en el último renglón de `r`, no afuera.
    skin::screen(c, Rect { h: r.h - 1, ..r });
    let glass = |alpha: f32| skin::mix(tok::SCREEN, tok::LIT, alpha);
    let (left, right, top, base) = (r.x + 1, r.x + r.w - 2, r.y + 2, r.y + r.h - 3);
    let (lo, hi, db_top, db_low) = (20.0f32, 20_000.0f32, 24.0f32, -36.0f32);
    let x_of = |hz: f32| left + ((hz / lo).ln() / (hi / lo).ln() * (right - left) as f32).round() as i32;
    let y_of = |db: f32| top + ((db_top - db.clamp(db_low, db_top)) / (db_top - db_low) * (base - top) as f32).round() as i32;
    let curve: Vec<i32> = (left..=right)
        .map(|x| {
            let hz = lo * (hi / lo).powf((x - left) as f32 / (right - left) as f32);
            y_of(20.0 * teleplug::filter_gain(hp_hz, lp_hz, q, steep, hz).max(1e-6).log10())
        })
        .collect();
    // Lo que pasa, sombreado; encima, la grilla y la curva.
    for (i, &y) in curve.iter().enumerate() {
        c.rect(left + i as i32, y, 1, base - y + 1, CURSOR_BG);
    }
    for (hz, label) in [(100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
        c.line(x_of(hz), top, x_of(hz), base, glass(0.2));
        // En un recuadro angosto, la etiqueta que no entra no se escribe.
        if x_of(hz) + 3 + text_w(label) <= right {
            text(c, x_of(hz) + 3, base - 15, label, glass(0.45));
        }
    }
    for x in (left..right).step_by(8) {
        c.rect(x, y_of(0.0), 4, 1, glass(0.45));
    }
    text(c, left + 3, y_of(0.0) - 16, "0db", glass(0.45));
    for (i, pair) in curve.windows(2).enumerate() {
        c.line(left + i as i32, pair[0], left + i as i32 + 1, pair[1], color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_known_icons_draw_and_the_unknown_ones_say_so() {
        let mut c = Canvas::new(16, 12);
        for name in ["sync", "PING", "wet", "Tape", "jump", "fade"] {
            c.fill(0);
            assert!(fx_icon(&mut c, 1, 1, name, 7) && c.px.contains(&7), "{name}");
        }
        assert!(!fx_icon(&mut c, 1, 1, "otra cosa", 7));
    }

    #[test]
    fn the_filter_curve_stays_inside_its_box() {
        let mut c = Canvas::new(240, 100);
        let r = Rect { x: 20, y: 10, w: 200, h: 80 };
        filter_response(&mut c, r, Some(200.0), Some(2_000.0), 0.9, true, 0x00ff00);
        let inside = |i: usize| r.contains((i % c.w) as i32, (i / c.w) as i32);
        assert!(c.px.iter().enumerate().all(|(i, p)| *p == 0 || inside(i)));
        assert!(c.px.contains(&0x00ff00));
    }
}
