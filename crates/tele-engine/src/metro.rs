//! El metrónomo: un clic corto en cada negra del transporte, más agudo y más
//! fuerte en la primera de cada compás (de cuatro tiempos, como lo cuenta la
//! barra de arriba). No pasa por el mixer: el motor lo suma directo a la
//! salida de escucha (CUE) o a la del principal.

use tele_core::Transport;

/// Tiempos por compás.
const BAR: i64 = 4;
/// Nota y nivel del clic del primer tiempo y de los demás.
const ACCENT: (f32, f32) = (1760.0, 0.6);
const BEAT: (f32, f32) = (880.0, 0.3);
/// Cuánto dura un clic y en cuánto cae a un tercio.
const LENGTH: f32 = 0.05;
const DECAY: f32 = 0.008;

pub struct Metronome {
    pub on: bool,
    /// Sale por la escucha (CUE) en vez de por el principal.
    pub cue: bool,
    /// Nivel lineal (1 = unidad).
    pub level: f32,
    /// La última negra que ya sonó.
    last: i64,
    /// Dónde debería estar el transporte en el bloque que sigue: si no está
    /// ahí, saltó.
    next: f64,
    // El clic que está sonando.
    left: usize,
    phase: f32,
    step: f32,
    amp: f32,
    fall: f32,
}

impl Default for Metronome {
    fn default() -> Self {
        Self { on: false, cue: true, level: 1.0, last: i64::MIN, next: 0.0, left: 0, phase: 0.0, step: 0.0, amp: 0.0, fall: 0.0 }
    }
}

impl Metronome {
    /// Escribe en `out` los clics de este bloque del transporte `t`. Dice si
    /// hay algo que sumar.
    pub fn render(&mut self, t: &Transport, out: &mut [f32]) -> bool {
        if !self.on {
            (self.left, self.last) = (0, i64::MIN);
            return false;
        }
        out.fill(0.0);
        let (frames, bpf) = (out.len(), t.beats_per_frame);
        let mut from = 0;
        if t.playing && bpf > 0.0 {
            // Media vuelta atrás: una negra que cayó justo entre dos bloques
            // (por el redondeo) no se pierde, y `last` evita que suene dos veces.
            let first = (t.beat - 0.5 * bpf).ceil() as i64;
            if (t.beat - self.next).abs() > 0.25 {
                self.last = first - 1;
            }
            self.next = t.beat + bpf * frames as f64;
            for n in first.. {
                let frame = ((n as f64 - t.beat) / bpf).ceil().max(0.0) as usize;
                if frame >= frames {
                    break;
                }
                if n > self.last {
                    self.ring(&mut out[from..frame]);
                    from = frame;
                    self.strike(n.rem_euclid(BAR) == 0, t.sample_rate);
                    self.last = n;
                }
            }
        } else {
            // Detenido: el primer tiempo vuelve a sonar al arrancar.
            self.last = i64::MIN;
        }
        self.ring(&mut out[from..]);
        from > 0 || self.left > 0 || out.iter().any(|x| *x != 0.0)
    }

    fn strike(&mut self, accent: bool, sample_rate: f32) {
        let (freq, amp) = if accent { ACCENT } else { BEAT };
        self.left = (LENGTH * sample_rate) as usize;
        self.phase = 0.0;
        self.step = std::f32::consts::TAU * freq / sample_rate;
        self.amp = amp;
        self.fall = (-1.0 / (DECAY * sample_rate)).exp();
    }

    /// Lo que queda del clic que está sonando.
    fn ring(&mut self, out: &mut [f32]) {
        for x in out.iter_mut() {
            if self.left == 0 {
                break;
            }
            *x = self.phase.sin() * self.amp;
            self.phase += self.step;
            self.amp *= self.fall;
            self.left -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// Corre `blocks` bloques de `frames` a 120 BPM y devuelve todo junto.
    fn run(m: &mut Metronome, t: &mut Transport, frames: usize, blocks: usize) -> Vec<f32> {
        let mut all = Vec::new();
        let mut buf = vec![0.0; frames];
        for _ in 0..blocks {
            t.beats_per_frame = if t.playing { t.tempo / 60.0 / t.sample_rate as f64 } else { 0.0 };
            if !m.render(t, &mut buf) {
                buf.fill(0.0);
            }
            all.extend_from_slice(&buf);
            t.beat += t.beats_per_frame * frames as f64;
        }
        all
    }

    fn playing() -> Transport {
        Transport { sample_rate: SR, tempo: 120.0, beat: 0.0, playing: true, beats_per_frame: 0.0 }
    }

    /// Los cuadros donde arranca un clic (después de un rato de silencio) y su pico.
    fn clicks(out: &[f32]) -> Vec<(usize, f32)> {
        let mut found = Vec::new();
        let mut quiet = 1000;
        for (i, x) in out.iter().enumerate() {
            if x.abs() > 1e-4 {
                if quiet >= 1000 {
                    let peak = out[i..(i + 2000).min(out.len())].iter().fold(0.0f32, |a, b| a.max(b.abs()));
                    found.push((i, peak));
                }
                quiet = 0;
            } else {
                quiet += 1;
            }
        }
        found
    }

    #[test]
    fn it_clicks_on_every_beat_and_the_first_of_the_bar_is_louder_and_higher() {
        let mut m = Metronome { on: true, ..Default::default() };
        // 120 BPM: una negra cada 24 000 cuadros. Dos compases y un poco más.
        let out = run(&mut m, &mut playing(), 512, 24_000 * 9 / 512);
        let found = clicks(&out);
        assert_eq!(found.len(), 9, "{found:?}");
        for (k, (at, peak)) in found.iter().enumerate() {
            // El seno arranca en cero: el primer cuadro audible es el siguiente.
            assert!(at.abs_diff(k * 24_000) <= 2, "{k}: {at}");
            let accent = k % 4 == 0;
            assert!(if accent { *peak > 0.45 } else { *peak < 0.32 && *peak > 0.15 }, "{k}: {peak}");
        }
        // El acento es más agudo: cruza por cero el doble de veces en su primer milisegundo y medio.
        let crossings = |at: usize| out[at..at + 72].windows(2).filter(|w| w[0].signum() != w[1].signum()).count();
        assert!(crossings(found[0].0) > crossings(found[1].0), "{} {}", crossings(found[0].0), crossings(found[1].0));
        // Cada clic es corto: a mitad de camino entre dos negras hay silencio.
        assert!(out[12_000..23_000].iter().all(|x| *x == 0.0));
    }

    #[test]
    fn the_block_size_does_not_move_or_lose_a_click() {
        for frames in [64, 128, 441, 500, 512] {
            let mut m = Metronome { on: true, ..Default::default() };
            let mut t = playing();
            t.tempo = 133.7;
            let out = run(&mut m, &mut t, frames, 48_000 * 20 / frames);
            let found = clicks(&out);
            let beat = 60.0 / 133.7 * SR as f64;
            assert_eq!(found.len(), (out.len() as f64 / beat).ceil() as usize, "{frames}");
            for (k, (at, _)) in found.iter().enumerate() {
                assert!((*at as f64 - k as f64 * beat).abs() <= 2.5, "{frames} {k}: {at}");
            }
        }
    }

    #[test]
    fn off_or_stopped_it_is_silent_and_starting_again_accents_the_first_beat() {
        let mut m = Metronome::default();
        let mut t = playing();
        assert!(run(&mut m, &mut t, 512, 100).iter().all(|x| *x == 0.0), "apagado");
        m.on = true;
        t.playing = false;
        assert!(run(&mut m, &mut t, 512, 100).iter().all(|x| *x == 0.0), "detenido");
        // Play: desde el tiempo 0, con su acento. Se detiene y vuelve a arrancar: otra vez.
        for _ in 0..2 {
            (t.playing, t.beat) = (true, 0.0);
            let found = clicks(&run(&mut m, &mut t, 512, 60));
            assert_eq!(found.len(), 2);
            assert!(found[0].0 <= 2 && found[0].1 > 0.45 && found[1].1 < 0.32, "{found:?}");
            t.playing = false;
            run(&mut m, &mut t, 512, 10);
        }
        // Un salto del transporte mientras suena (play otra vez): el tiempo 0 vuelve a sonar.
        (t.playing, t.beat) = (true, 0.0);
        run(&mut m, &mut t, 512, 100);
        t.beat = 0.0;
        let found = clicks(&run(&mut m, &mut t, 512, 30));
        assert!(found.first().is_some_and(|f| f.0 <= 2 && f.1 > 0.45), "{found:?}");
    }
}
