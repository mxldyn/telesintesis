//! Una secuencia en la grilla de pads de una superficie de control: las filas
//! de arriba son pasos y la última, los tramos en que se reparte la pista. Lo
//! usan las máquinas con secuenciador, para que en todas se lea igual.

use crate::{PadLight, SurfacePad};

/// Un paso que sólo tiene p-locks (amarillo de [`crate::PAD_COLORS`]).
const LOCKS: u8 = 2;
/// Por dónde va la secuencia (verde).
const HEAD: u8 = 4;
/// Los tramos (blanco).
const BLOCK: u8 = 11;

/// Lo que tiene un paso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepPad {
    Empty,
    /// Sólo p-locks, sin trig.
    Locks,
    Trig,
}

/// Qué hay bajo un pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepHit {
    Step(usize),
    /// Un tramo, por su primer paso.
    Block(usize),
}

/// Una grilla de mutes: una pista por pad, desde arriba a la izquierda. La que
/// suena, encendida de su color; la muteada, en rojo a media luz.
pub fn mute_pads(cols: usize, rows: usize, tracks: usize, track: impl Fn(usize) -> (u8, bool)) -> Vec<SurfacePad> {
    const MUTED: u8 = 1;
    (0..cols * rows)
        .map(|t| match (t < tracks).then(|| track(t)) {
            None => SurfacePad::default(),
            Some((_, true)) => SurfacePad { color: MUTED, light: PadLight::Dim },
            Some((color, false)) => SurfacePad { color, light: PadLight::On },
        })
        .collect()
}

/// Cuántos pasos entran en una grilla.
pub fn block_len(cols: usize, rows: usize) -> usize {
    (cols * rows.saturating_sub(1)).max(1)
}

/// El primer tramo que muestra la última fila: los de a `cols` donde está `first`.
fn blocks_from(first: usize, cols: usize, rows: usize) -> usize {
    let per = block_len(cols, rows);
    first / per / cols.max(1) * cols * per
}

/// Las luces de una pista de `len` pasos, desde el tramo que empieza en
/// `first`: los trigs de `color`, los que sólo tienen p-locks en amarillo, el
/// que suena (`head`) en verde, y nada en el resto.
pub fn step_pads(cols: usize, rows: usize, first: usize, len: usize, color: u8, head: Option<usize>, step: impl Fn(usize) -> StepPad) -> Vec<SurfacePad> {
    let per = block_len(cols, rows);
    let mut pads: Vec<SurfacePad> = (first..first + per)
        .map(|s| match step(s.min(len.saturating_sub(1))) {
            _ if s >= len => SurfacePad::default(),
            _ if head == Some(s) => SurfacePad { color: HEAD, light: PadLight::On },
            StepPad::Empty => SurfacePad::default(),
            StepPad::Locks => SurfacePad { color: LOCKS, light: PadLight::On },
            StepPad::Trig => SurfacePad { color, light: PadLight::On },
        })
        .collect();
    let from = blocks_from(first, cols, rows);
    pads.extend((0..cols).map(|i| {
        let block = from + i * per;
        let light = if block >= len {
            PadLight::Off
        } else if block == first {
            PadLight::On
        } else if head.is_some_and(|h| h / per * per == block) {
            PadLight::Playing
        } else {
            PadLight::Dim
        };
        SurfacePad { color: BLOCK, light }
    }));
    pads.resize(cols * rows, SurfacePad::default());
    pads
}

/// Lo que hay en esa columna y fila. `None` = pasado el final de la pista.
pub fn step_hit(col: usize, row: usize, cols: usize, rows: usize, first: usize, len: usize) -> Option<StepHit> {
    let (at, hit) = if row + 1 < rows {
        let s = first + row * cols + col;
        (s, StepHit::Step(s))
    } else {
        let b = blocks_from(first, cols, rows) + col * block_len(cols, rows);
        (b, StepHit::Block(b))
    };
    (at < len).then_some(hit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_tells_trigs_from_locks_and_shows_where_the_sequence_is() {
        let step = |s: usize| match s {
            0 | 4 => StepPad::Trig,
            1 => StepPad::Locks,
            _ => StepPad::Empty,
        };
        let pads = step_pads(8, 5, 0, 40, 7, Some(4), step);
        assert_eq!(pads.len(), 40);
        assert_eq!(pads[0], SurfacePad { color: 7, light: PadLight::On });
        assert_eq!(pads[1], SurfacePad { color: LOCKS, light: PadLight::On });
        assert_eq!(pads[2], SurfacePad::default());
        assert_eq!(pads[4], SurfacePad { color: HEAD, light: PadLight::On });
        // Dos tramos: el que se ve y el que sigue.
        assert_eq!([32, 33, 34].map(|i: usize| pads[i].light), [PadLight::On, PadLight::Dim, PadLight::Off]);
    }

    #[test]
    fn past_the_end_of_the_track_the_pads_are_dark_and_do_nothing() {
        let pads = step_pads(8, 5, 32, 40, 7, None, |_| StepPad::Trig);
        assert!(pads[..8].iter().all(|p| p.light == PadLight::On) && pads[8..32].iter().all(|p| p.light == PadLight::Off));
        assert_eq!(step_hit(7, 0, 8, 5, 32, 40), Some(StepHit::Step(39)));
        assert_eq!(step_hit(0, 1, 8, 5, 32, 40), None);
        assert_eq!(step_hit(0, 4, 8, 5, 32, 40), Some(StepHit::Block(0)));
        assert_eq!(step_hit(2, 4, 8, 5, 32, 40), None);
        // Con más de ocho tramos, la fila muestra los ocho donde está el que se ve.
        assert_eq!(step_hit(1, 4, 8, 5, 256, 512), Some(StepHit::Block(288)));
    }
}
