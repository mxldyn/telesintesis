//! Una superficie de control (el APC40): con el detalle abierto, los
//! dieciséis pads a la izquierda y, a la derecha, las fuerzas o los pasos del
//! elegido. La fila de arriba, si sobra, son modos de tocar.

use crate::model::*;
use crate::models::Family;
use crate::ui::{Holder, PadMode, TeledrumzUi};
use std::time::Instant;
use tele_ui::{PadLight, SurfacePad};

// Lugares en `tele_ui::PAD_COLORS`.
const RED: u8 = 1;
const YELLOW: u8 = 2;
const GREEN: u8 = 4;
const WHITE: u8 = 11;

/// El color de una familia en los pads de la superficie.
fn color(f: Family) -> u8 {
    match f {
        Family::Kick => RED,
        Family::Snare => YELLOW,
        Family::Tom => 6,
        Family::Cymbal => 8,
        Family::Other => 10,
    }
}

fn lit(color: u8, light: PadLight) -> SurfacePad {
    SurfacePad { color, light }
}

/// Qué hay en una columna y fila de la grilla.
enum Place {
    /// La fila de arriba: los modos de tocar.
    Top(usize),
    Pad(usize),
    /// Las dieciséis de la derecha, contadas desde arriba a la izquierda.
    Right(usize),
    None,
}

fn place(col: usize, row: usize, rows: usize) -> Place {
    // Los pads van en las cuatro filas de abajo.
    let Some(down) = (row + 4).checked_sub(rows) else { return if row == 0 { Place::Top(col) } else { Place::None } };
    match col {
        0..=3 => Place::Pad((3 - down) * 4 + col),
        4..=7 => Place::Right(down * 4 + col - 4),
        _ => Place::None,
    }
}

impl TeledrumzUi {
    /// Desde qué banco y pattern muestran los pads. El último banco puede
    /// quedar primero, con las filas que siguen apagadas.
    pub(crate) fn surface_window(&self, cols: usize) -> (usize, usize) {
        let (bank, col) = self.gui.surface_at;
        (bank.min(PATTERNS / BANK - 1), col.min(BANK.saturating_sub(cols)))
    }

    /// Los patterns en la grilla, un banco por fila.
    pub(crate) fn pattern_pads(&self, cols: usize, rows: usize) -> Vec<SurfacePad> {
        self.gui.surface_seen.set(Some((cols, rows, Instant::now())));
        let (bank0, col0) = self.surface_window(cols);
        let mut pads = vec![SurfacePad::default(); cols * rows];
        for (row, bank) in (bank0..PATTERNS / BANK).take(rows).enumerate() {
            for (col, n) in (col0..BANK).take(cols).enumerate() {
                let id = bank * BANK + n;
                let light = if id == self.pattern_index() {
                    if self.gui.playing && self.run { PadLight::Playing } else { PadLight::On }
                } else if self.queued() == Some(id) {
                    PadLight::Queued
                } else if !self.patterns[id].is_empty() {
                    PadLight::Dim
                } else {
                    PadLight::Off
                };
                pads[row * cols + col] = lit(0, light);
            }
        }
        pads
    }

    /// Cuáles de los ocho modos de arriba están puestos.
    fn top_on(&self, i: usize) -> bool {
        [self.roll == Some(0), self.roll == Some(1), self.roll == Some(2), self.triplet, self.accent, self.fill, self.select_only, self.fixed].get(i).copied().unwrap_or(false)
    }

    /// El primer paso de los dieciséis que se ven a la derecha.
    fn surface_from(&self) -> usize {
        let head = self.pos(self.pad).filter(|_| self.gui.follow && self.gui.playing);
        head.map_or(self.gui.page, |p| p as usize / PAGE) * PAGE
    }

    pub(crate) fn drum_pads(&self, cols: usize, rows: usize) -> Vec<SurfacePad> {
        if cols < 4 || rows < 4 {
            return Vec::new();
        }
        let on = |b: bool| if b { PadLight::On } else { PadLight::Dim };
        let scenes = self.pad_mode() == PadMode::Scene;
        let from = self.surface_from();
        let head = self.pos(self.pad).filter(|_| self.gui.playing).map(|p| p as usize);
        (0..cols * rows)
            .map(|i| match place(i % cols, i / cols, rows) {
                Place::Top(i) if i < 8 => lit(WHITE, on(self.top_on(i))),
                Place::Top(_) | Place::None => SurfacePad::default(),
                // A en amarillo y B en rojo, como sus botones.
                Place::Pad(n) if scenes => {
                    let [a, b] = self.kit().sides;
                    if a as usize == n {
                        lit(YELLOW, PadLight::On)
                    } else if b as usize == n {
                        lit(RED, PadLight::On)
                    } else if self.kit().scenes[n].is_empty() {
                        SurfacePad::default()
                    } else {
                        lit(WHITE, PadLight::Dim)
                    }
                }
                Place::Pad(n) if self.gui.surface_mutes || self.pad_mode() == PadMode::Mute => {
                    lit(color(self.model(n).family()), if self.silenced(n) { PadLight::Off } else { PadLight::On })
                }
                Place::Pad(n) => lit(color(self.model(n).family()), on(n == self.pad || self.light(n) > 0.08)),
                Place::Right(_) if scenes || self.gui.surface_mutes => SurfacePad::default(),
                Place::Right(i) if self.gui.surface_seq => {
                    let s = from + i;
                    if s >= self.length(self.pad) {
                        return SurfacePad::default();
                    }
                    match self.trig(self.pad, s).kind {
                        _ if head == Some(s) => lit(GREEN, PadLight::On),
                        TrigKind::Hit => lit(color(self.model(self.pad).family()), PadLight::On),
                        TrigKind::Lock => lit(YELLOW, PadLight::Dim),
                        TrigKind::Off => SurfacePad::default(),
                    }
                }
                // Más fuerte cuanto más arriba, como los pads.
                Place::Right(i) => lit(WHITE, on(level_of((3 - i / 4) * 4 + i % 4) == self.vel)),
            })
            .collect()
    }

    pub(crate) fn drum_pad(&mut self, col: usize, row: usize, cols: usize, rows: usize) {
        if cols < 4 || rows < 4 {
            return;
        }
        match place(col, row, rows) {
            Place::Top(i) => match i {
                0..=2 => self.roll = if self.roll == Some(i) { None } else { Some(i) },
                3 => self.triplet = !self.triplet,
                4 => self.accent = !self.accent,
                5 => self.set_fill(!self.fill),
                6 => self.select_only = !self.select_only,
                7 => self.fixed = !self.fixed,
                _ => {}
            },
            Place::Pad(n) if self.gui.surface_mutes && self.pad_mode() != PadMode::Scene => self.set_mute(n, !self.mutes[n]),
            Place::Pad(n) => {
                // La superficie no avisa al soltar: una repetición dura una negra.
                self.press(Holder::Key('\0'), n, self.vel);
                self.held.retain(|h| h.0 != Holder::Key('\0'));
            }
            Place::Right(_) if self.pad_mode() == PadMode::Scene || self.gui.surface_mutes => {}
            Place::Right(i) if self.gui.surface_seq => {
                let s = self.surface_from() + i;
                if s < self.length(self.pad) {
                    let on = self.trig(self.pad, s).kind != TrigKind::Hit;
                    self.set_trig(self.pad, s, on);
                    self.step = s;
                }
            }
            Place::Right(i) => self.vel = level_of((3 - i / 4) * 4 + i % 4),
            Place::None => {}
        }
    }
}
