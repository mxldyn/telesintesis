//! El tempo del proyecto: un clic en el BPM de la barra de arriba abre una
//! ventanita con el número en grande. La rueda lo mueve (despacio de a
//! décimas, rápido de a BPM enteros) y con doble clic, o tecleando, se escribe.
//! Abajo, dos teclas que empujan el transporte mientras se las aprieta
//! (nudge), para ponerlo a mano a la par de algo que suena afuera.

use crate::App;
use crate::home::{Rect, text, text_r};
use crate::save::{key_label, sheet};
use ratatui::crossterm::event::KeyEvent;
use std::time::Instant;
use tele_engine::{EngineCmd, TEMPO_RANGE};
use tele_gfx::skin::{self, tok};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::bpm::{BpmField, Key, Spot};
use tele_ui::i18n::t;

/// Cuánto se agranda la fuente del número.
const SCALE: i32 = 4;
/// Lo que ocupan, a su derecha, el cursor y la etiqueta `BPM`.
const LABEL_W: i32 = 40;

/// Cuánto empujan el transporte las teclas de nudge, y cuánto empujando fino.
const NUDGE: f64 = 0.03;
const NUDGE_FINE: f64 = 0.01;

/// Lo que ocupa el transporte: play, tempo, los indicadores MIDI y la posición.
const TRANSPORT_W: i32 = 328;

/// Dónde arranca el transporte en la barra de arriba: hacia el medio, sin
/// meterse debajo de los botones (`buttons` = x del primero).
pub(crate) fn transport_x(w: i32, buttons: i32) -> i32 {
    (w * 2 / 5).min(buttons - 8 - TRANSPORT_W) / 8 * 8
}

/// El botón de play / stop de la barra de arriba.
pub(crate) fn play_zone(transport_x: i32) -> Rect {
    Rect { x: transport_x, y: 2, w: 64, h: 20 }
}

/// El botón del metrónomo, a la izquierda del de play / stop.
pub(crate) fn metro_zone(transport_x: i32) -> Rect {
    let w = crate::home::text_w("CLICK") + 10;
    Rect { x: transport_x - w - 8, y: 4, w, h: 16 }
}

/// El BPM de la barra de arriba: donde se hace clic.
pub(crate) fn zone(transport_x: i32) -> Rect {
    Rect { x: transport_x + 74, y: 2, w: 84, h: 20 }
}

/// La ventanita, colgada del BPM.
fn popup(zone: Rect, w: i32) -> Rect {
    let pw = 256;
    Rect { x: (zone.cx() - pw / 2).clamp(8, (w - 8 - pw).max(8)), y: 28, w: pw, h: 152 }
}

/// El renglón del número dentro de la ventanita: ahí valen la rueda y el doble clic.
fn number(popup: Rect) -> Rect {
    Rect { x: popup.x + 1, y: popup.y + 22, w: popup.w - 2, h: 16 * SCALE + 12 }
}

/// Las dos teclas de nudge (− y +), debajo del número.
fn nudge_keys(popup: Rect) -> [Rect; 2] {
    let (w, y) = ((popup.w - 32) / 2, popup.y + 104);
    [Rect { x: popup.x + 12, y, w, h: 22 }, Rect { x: popup.x + popup.w - 12 - w, y, w, h: 22 }]
}

/// La ventanita del tempo del proyecto.
pub(crate) type TempoDialog = BpmField;

impl App {
    /// x del transporte en la barra de arriba.
    pub(crate) fn transport_x(&self, w: i32) -> i32 {
        transport_x(w, crate::save::header_zones(w).0.x)
    }

    pub(crate) fn open_tempo(&mut self, tempo: f64) {
        self.tempo_dialog = Some(BpmField::new(tempo, TEMPO_RANGE, Instant::now()));
    }

    /// Empuja el transporte hacia atrás (-1) o hacia adelante (1) hasta que
    /// se lo suelte (0): corre un poco más lento o más rápido, sin cambiar
    /// el tempo. `fine` empuja menos.
    pub(crate) fn set_nudge(&mut self, dir: i8, fine: bool) {
        self.nudge = dir.signum();
        self.engine.send(EngineCmd::Nudge(self.nudge as f64 * if fine { NUDGE_FINE } else { NUDGE }));
    }

    /// Una tecla con la ventanita abierta. Las de escribir entran a escribir.
    pub(crate) fn tempo_key(&mut self, key: KeyEvent) {
        let Some(d) = self.tempo_dialog.as_mut() else { return };
        match d.key(key.code, Instant::now()) {
            Key::Stay => {}
            Key::Cancel => self.tempo_dialog = None,
            Key::Confirm(typed) => {
                if let Some(v) = typed {
                    self.engine.send(EngineCmd::SetTempo(v));
                }
                self.tempo_dialog = None;
            }
        }
    }

    /// El ratón con la ventanita abierta: la rueda sobre el número lo mueve
    /// (y suena en el momento), el doble clic entra a escribir, y un clic
    /// afuera la cierra.
    pub(crate) fn tempo_mouse(&mut self, e: MouseEvent, w: i32) {
        let z = zone(self.transport_x(w));
        let r = popup(z, w);
        // Las teclas de nudge empujan mientras el botón está apretado.
        match e.kind {
            MouseKind::Up if self.nudge != 0 => return self.set_nudge(0, false),
            MouseKind::Down => {
                if let Some(i) = nudge_keys(r).iter().position(|k| k.contains(e.x, e.y)) {
                    return self.set_nudge(if i == 0 { -1 } else { 1 }, e.command);
                }
            }
            _ => {}
        }
        let Some(d) = self.tempo_dialog.as_mut() else { return };
        let spot = if number(r).contains(e.x, e.y) {
            Some(Spot::Number)
        } else if z.contains(e.x, e.y) {
            Some(Spot::Opener)
        } else {
            None
        };
        let now = Instant::now();
        match (e.kind, spot) {
            (MouseKind::Wheel(lines), Some(_)) => {
                if let Some(v) = d.wheel(tele_gfx::turn(lines), e.command, now) {
                    self.engine.send(EngineCmd::SetTempo(v));
                }
            }
            (MouseKind::Down, Some(spot)) => {
                // Un clic suelto en el BPM de la barra cierra, como abrió.
                if !d.click(spot, now) && spot == Spot::Opener {
                    self.tempo_dialog = None;
                }
            }
            (MouseKind::Down, None) if !r.contains(e.x, e.y) => self.tempo_dialog = None,
            _ => {}
        }
    }

    pub(crate) fn draw_tempo(&self, c: &mut Canvas) {
        let Some(d) = &self.tempo_dialog else { return };
        let w = c.w as i32;
        let z = zone(self.transport_x(w));
        let r = popup(z, w);
        // El BPM de la barra queda con el contorno del foco mientras la
        // ventanita está abierta.
        skin::round_frame(c, z, 3, tok::focus());
        sheet(c, r, t("tempo.title"));
        // El rango, en rojo si lo escrito se sale (al confirmar se recorta).
        let range = format!("{:.0}–{:.0}", TEMPO_RANGE.0, TEMPO_RANGE.1);
        text_r(c, r.x + r.w - 12, r.y + 4, &range, if d.out_of_range() { tok::alert() } else { tok::label_dim() });
        // El número en grande, en su visor, alineado a la derecha de su lugar.
        let field = BpmField::width(SCALE);
        let (fx, fy) = (r.x + (r.w - field - LABEL_W) / 2, r.y + 28);
        // Empujado, muestra a cuánto corre mientras dura.
        let nudge = self.engine.status().nudge();
        if nudge != 0.0 && !d.typing() {
            BpmField::new(d.bpm() * (1.0 + nudge), (0.0, f64::MAX), Instant::now()).draw(c, fx, fy, SCALE);
        } else {
            d.draw(c, fx, fy, SCALE);
        }
        text(c, fx + field + 18, fy + 16 * SCALE - 26, "bpm", tok::label());
        for (k, (label, dir)) in nudge_keys(r).into_iter().zip([("nudge −", -1), ("nudge +", 1)]) {
            key_label(c, k, label, self.nudge == dir, tok::focus());
        }
        let hint = if d.typing() { "tempo.hint" } else { "tempo.hint_wheel" };
        text(c, r.x + 12, r.y + r.h - 22, t(hint), tok::label_dim());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_popup_hangs_from_the_bpm_and_stays_on_screen() {
        for w in [1200, 1920, 640] {
            let z = zone(transport_x(w, w - 500));
            let r = popup(z, w);
            assert!(r.x >= 8 && r.y >= z.y + z.h, "{w}: {r:?}");
            assert!(BpmField::width(SCALE) + LABEL_W <= r.w - 24);
            let n = number(r);
            let keys = nudge_keys(r);
            assert!(keys[0].y >= n.y + n.h && keys[0].y + keys[0].h <= r.y + r.h - 22);
            assert!(keys[0].x + keys[0].w < keys[1].x && keys[1].x + keys[1].w <= r.x + r.w - 12);
        }
    }
}
