//! Seguir una sesión de tempo que se comparte con otros programas por la red
//! (Ableton Link): todos acuerdan un tempo y en qué negra cae cada instante,
//! y cada uno corre con su propio reloj de audio. El motor sólo conoce
//! [`Session`]; quien habla con la red la implementa.

use tele_core::Transport;

/// Lo que se le pide a la sesión desde acá (play, stop, otro tempo): vale
/// para todos los que están en ella.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Want {
    pub play: Option<bool>,
    pub tempo: Option<f64>,
}

/// Dónde está la sesión cuando suena el primer cuadro de un callback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timeline {
    pub tempo: f64,
    pub playing: bool,
    /// En negras desde el arranque. Negativa: falta eso para arrancar (se
    /// espera al compás de los demás).
    pub beat: f64,
    /// Cuántos más hay en la sesión.
    pub peers: u64,
}

pub trait Session: Send {
    /// Empieza un callback de `frames` cuadros, que van a sonar dentro de
    /// `delay` segundos. Se llama en el hilo de audio: no puede esperar.
    fn begin(&mut self, frames: usize, sample_rate: f32, delay: f64, want: Want) -> Timeline;
    /// Se abrió otra interfaz: lo que se sabía de sus tiempos ya no vale.
    fn reset(&mut self) {}
}

/// Con un error mayor que esto (en negras) se salta a donde dice la sesión
/// en vez de alcanzarla de a poco.
const SNAP: f64 = 0.25;
/// Lo que falta para arrancar y es menos que esto ya es arrancar.
const EPS: f64 = 1e-9;

/// El transporte de cada bloque de un callback, según la sesión. Nunca va
/// para atrás salvo que el error sea grande: así un paso no se dispara dos
/// veces.
#[derive(Clone, Copy, Debug, Default)]
pub struct Follower {
    line: Option<Timeline>,
    /// Negras por cuadro de la sesión en este callback.
    rate: f64,
    /// Dónde va el que sigue, en negras.
    beat: f64,
    playing: bool,
}

impl Follower {
    pub fn begin(&mut self, line: Timeline, sample_rate: f32) {
        self.rate = line.tempo / 60.0 / sample_rate as f64;
        self.line = Some(line);
    }

    /// Dónde dice la sesión que cae el cuadro `offset` del callback.
    fn target(&self, offset: usize) -> Option<f64> {
        let line = self.line.filter(|l| l.playing)?;
        let beat = line.beat + self.rate * offset as f64;
        Some(if beat > -EPS { beat.max(0.0) } else { beat })
    }

    /// Cuadros desde `offset` hasta el arranque, si se lo está esperando: el
    /// bloque se corta ahí para arrancar en el cuadro justo.
    pub fn until_start(&self, offset: usize) -> Option<usize> {
        let beat = self.target(offset).filter(|b| *b < 0.0)?;
        Some(((-beat / self.rate).ceil() as usize).max(1))
    }

    /// El transporte del bloque de `frames` cuadros que empieza en `offset`
    /// (o `None` si todavía no empezó ningún callback).
    pub fn block(&mut self, offset: usize, frames: usize, sample_rate: f32) -> Option<Transport> {
        let line = self.line?;
        let mut t = Transport { sample_rate, tempo: line.tempo, playing: false, beat: self.beat, beats_per_frame: 0.0 };
        let Some(target) = self.target(offset).filter(|b| *b >= 0.0) else {
            self.playing = false;
            return Some(t);
        };
        if !self.playing || (target - self.beat).abs() > SNAP {
            self.beat = target;
        }
        self.playing = true;
        let frames_f = frames.max(1) as f64;
        let end = target + self.rate * frames_f;
        t.playing = true;
        t.beat = self.beat;
        t.beats_per_frame = ((end - self.beat) / frames_f).clamp(0.0, 2.0 * self.rate);
        self.beat += t.beats_per_frame * frames_f;
        Some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(beat: f64, playing: bool) -> Timeline {
        Timeline { tempo: 120.0, playing, beat, peers: 1 }
    }

    #[test]
    fn it_waits_for_the_bar_of_the_others_and_starts_on_the_exact_frame() {
        // 120 BPM a 48 kHz: 24000 cuadros por negra.
        let (sr, per_beat) = (48_000.0, 24_000.0);
        let mut f = Follower::default();
        assert!(f.block(0, 64, sr).is_none());
        // Faltan 100 cuadros para la negra 0.
        f.begin(line(-100.0 / per_beat, true), sr);
        assert_eq!(f.until_start(0), Some(100));
        let t = f.block(0, 100, sr).unwrap();
        assert!(!t.playing && t.beats_per_frame == 0.0);
        // En el cuadro 100 arranca, desde cero.
        assert_eq!(f.until_start(100), None);
        let t = f.block(100, 156, sr).unwrap();
        assert!(t.playing && t.beat == 0.0 && (t.beats_per_frame - 1.0 / per_beat).abs() < 1e-12);
        // El callback que sigue continúa donde quedó.
        f.begin(line(156.0 / per_beat, true), sr);
        let t = f.block(0, 256, sr).unwrap();
        assert!(t.playing && (t.beat - 156.0 / per_beat).abs() < 1e-9);
    }

    #[test]
    fn it_catches_up_little_by_little_and_jumps_only_when_far() {
        let sr = 48_000.0;
        let mut f = Follower::default();
        f.begin(line(1.0, true), sr);
        let a = f.block(0, 480, sr).unwrap();
        assert_eq!(a.beat, 1.0);
        // La sesión dice un poco menos de lo que se avanzó: se frena, no vuelve.
        f.begin(line(1.015, true), sr);
        let b = f.block(0, 480, sr).unwrap();
        assert!(b.beat == 1.02 && b.beats_per_frame > 0.0 && b.beats_per_frame < a.beats_per_frame);
        // Muy lejos (otro se sumó y corrió la fase): salta.
        f.begin(line(3.5, true), sr);
        assert_eq!(f.block(0, 480, sr).unwrap().beat, 3.5);
        // Stop de cualquiera: se queda donde estaba.
        f.begin(line(3.6, false), sr);
        let t = f.block(0, 480, sr).unwrap();
        assert!(!t.playing && f.until_start(0).is_none());
    }
}
