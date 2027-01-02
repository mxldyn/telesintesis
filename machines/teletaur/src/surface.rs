//! Una superficie de control (el APC40): los patterns en la grilla, un banco
//! por fila, o los pasos con la ventana abierta.

use crate::model::*;
use crate::ui::TeletaurUi;
use tele_ui::steps::{StepHit, StepPad, step_hit, step_pads};
use tele_ui::{PadLight, SurfacePad};

/// El más parecido al coral entre los colores de los pads: el rojo. No tiene
/// pistas que callar, así que no se confunde con un mute.
const CORAL: u8 = 1;

impl TeletaurUi {
    /// Desde qué banco y pattern muestran los pads. El último banco puede
    /// quedar primero, con las filas que siguen apagadas.
    pub(crate) fn surface_window(&self, cols: usize) -> (usize, usize) {
        let (bank, col) = self.gui.surface_at;
        (bank.min(PATTERNS / BANK - 1), col.min(BANK.saturating_sub(cols)))
    }

    pub(crate) fn pads(&self, cols: usize, rows: usize) -> Vec<SurfacePad> {
        self.gui.surface_seen.set(Some((cols, rows, std::time::Instant::now())));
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
                pads[row * cols + col] = SurfacePad { color: 0, light };
            }
        }
        pads
    }

    pub(crate) fn pads_scroll(&mut self, dx: i32, dy: i32, cols: usize) {
        let (bank, col) = self.surface_window(cols);
        let step = |at: usize, by: i32, max: usize| (at as i32 + by).clamp(0, max as i32) as usize;
        self.gui.surface_at = (step(bank, dy, PATTERNS / BANK - 1), step(col, dx * cols as i32, BANK.saturating_sub(cols)));
    }

    pub(crate) fn pads_steps(&self, cols: usize, rows: usize, first: usize) -> Vec<SurfacePad> {
        let head = self.pos().filter(|_| self.gui.playing).map(|p| p as usize);
        step_pads(cols, rows, first, self.length(), CORAL, head, |s| match self.trig(s).kind {
            TrigKind::Note => StepPad::Trig,
            TrigKind::Lock => StepPad::Locks,
            TrigKind::Off => StepPad::Empty,
        })
    }

    pub(crate) fn pads_step_hit(&mut self, col: usize, row: usize, cols: usize, rows: usize, first: usize) {
        match step_hit(col, row, cols, rows, first, self.length()) {
            Some(StepHit::Step(step)) => {
                self.set_trig(step, !self.trig(step).is_note());
                self.step = step;
                if !self.gui.follow {
                    self.gui.page = step / PAGE;
                }
            }
            Some(StepHit::Block(from)) => (self.gui.page, self.gui.follow) = (from / PAGE, false),
            None => {}
        }
    }
}
