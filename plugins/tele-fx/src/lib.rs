//! Efectos de fábrica de telesintesis, escritos como plugins teleplug.
//!
//! Son plugins comunes: el host no los trata distinto de uno de la comunidad.
//! Compilan nativos (dentro del host) y también a WebAssembly.

mod chorus;
mod comb;
mod comp;
mod darkverb;
mod delay;
mod djeq;
mod filter;
mod flanger;
mod modline;
mod phaser;
mod plate;
mod reverb;
mod spatial;
mod spring;
mod tank;
mod tremolo;

pub use chorus::Chorus;
pub use comb::Comb;
pub use comp::Compressor;
pub use darkverb::DarkReverb;
pub use delay::Delay;
pub use djeq::DjEq;
pub use filter::Filter;
pub use phaser::Phaser;
pub use flanger::Flanger;
pub use plate::PlateReverb;
pub use reverb::Reverb;
pub use spatial::Spatializer;
pub use spring::SpringReverb;
pub use tremolo::Tremolo;

use teleplug::Registry;

/// Registra los efectos de fábrica.
pub fn register(reg: &mut Registry) {
    // Sólo falla si el id se repite: imposible con un registro vacío.
    let _ = reg.add_native::<Filter>();
    let _ = reg.add_native::<Delay>();
    let _ = reg.add_native::<Reverb>();
    let _ = reg.add_native::<Chorus>();
    let _ = reg.add_native::<Flanger>();
    let _ = reg.add_native::<DarkReverb>();
    let _ = reg.add_native::<PlateReverb>();
    let _ = reg.add_native::<SpringReverb>();
    let _ = reg.add_native::<Tremolo>();
    let _ = reg.add_native::<DjEq>();
    let _ = reg.add_native::<Phaser>();
    let _ = reg.add_native::<Comb>();
    let _ = reg.add_native::<Spatializer>();
    let _ = reg.add_native::<Compressor>();
}

/// Cuenta frames seguidos de silencio en entrada y salida para decidir
/// cuándo un efecto con cola puede reportar `silent`.
#[derive(Default)]
pub(crate) struct SilenceTracker {
    quiet: usize,
}

impl SilenceTracker {
    const THRESHOLD: f32 = 1e-6;

    /// `input_quiet`: la entrada del bloque era silencio. Devuelve `true` si
    /// hubo silencio al menos `tail` frames seguidos.
    pub(crate) fn update(&mut self, input_quiet: bool, l: &[f32], r: &[f32], tail: usize) -> bool {
        let out_quiet = l.iter().chain(r).all(|x| x.abs() < Self::THRESHOLD);
        if input_quiet && out_quiet {
            self.quiet = self.quiet.saturating_add(l.len());
        } else {
            self.quiet = 0;
        }
        self.quiet >= tail
    }

    pub(crate) fn quiet(l: &[f32], r: &[f32]) -> bool {
        l.iter().chain(r).all(|x| x.abs() < Self::THRESHOLD)
    }

    pub(crate) fn reset(&mut self) {
        self.quiet = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teleplug::Transport;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
    const WITH_SEND: [&str; 5] = ["tele.delay", "tele.reverb", "tele.plate", "tele.spring", "tele.darkverb"];

    /// Medio segundo de ruido por el efecto con MIX al máximo y, de golpe,
    /// MIX cerrado y la entrada en silencio. Devuelve lo que entró, lo que
    /// salió mientras había señal y lo que salió en el segundo que sigue.
    fn close_the_mix(id: &str, send: bool) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
        let mut reg = Registry::default();
        register(&mut reg);
        let f = reg.get(reg.find(id).unwrap()).unwrap();
        let at = |name: &str| f.descriptor.param_index(name).unwrap();
        assert_eq!(at("send"), at("mix") + 1, "{id}: la llave va al lado de MIX");
        let mut fx = f.instantiate(48_000.0, 512).unwrap();
        fx.set_param(at("mix"), 100.0);
        fx.set_param(at("send"), send as u8 as f32);
        let mut seed = 1u32;
        let input: Vec<f32> = (0..24_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << 23) as f32 * 0.5 - 0.25
            })
            .collect();
        let (mut l, mut r) = (input.clone(), input.clone());
        for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            fx.process(cl, cr, &T);
        }
        fx.set_param(at("mix"), 0.0);
        let (mut tl, mut tr) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        for (cl, cr) in tl.chunks_mut(512).zip(tr.chunks_mut(512)) {
            fx.process(cl, cr, &T);
        }
        (input, l, tl)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn with_send_closing_the_mix_lets_the_tail_ring_and_without_it_cuts() {
        for id in WITH_SEND {
            let (_, _, tail) = close_the_mix(id, false);
            assert!(tail.iter().all(|x| x.abs() < 1e-6), "{id}: sin SEND, cerrar MIX corta la cola");
            let (_, _, tail) = close_the_mix(id, true);
            assert!(rms(&tail[..12_000]) > 1e-3, "{id}: con SEND la cola sigue sonando ({})", rms(&tail[..12_000]));
            assert!(tail.iter().all(|x| x.is_finite()));
        }
    }

    #[test]
    fn with_send_the_dry_passes_whole_and_the_effect_sounds_as_loud_as_at_full_mix() {
        // En las que MIX funde seco con reverb, al máximo no queda seco: con
        // SEND sale lo mismo más el seco entero.
        for id in ["tele.plate", "tele.spring", "tele.darkverb"] {
            let ((input, send, _), (_, mix, _)) = (close_the_mix(id, true), close_the_mix(id, false));
            let off = input.iter().zip(&send).zip(&mix).map(|((x, s), m)| (s - m - x).abs()).fold(0.0, f32::max);
            assert!(off < 1e-4, "{id}: con SEND sale el seco entero más la reverb ({off})");
        }
        // En las que el seco pasa siempre, al máximo suenan igual.
        for id in ["tele.delay", "tele.reverb"] {
            let ((_, send, _), (_, mix, _)) = (close_the_mix(id, true), close_the_mix(id, false));
            assert_eq!(send, mix, "{id}");
        }
    }

    #[test]
    fn with_send_and_the_mix_closed_nothing_enters_the_effect() {
        let mut reg = Registry::default();
        register(&mut reg);
        for id in WITH_SEND {
            let f = reg.get(reg.find(id).unwrap()).unwrap();
            let mut fx = f.instantiate(48_000.0, 512).unwrap();
            fx.set_param(f.descriptor.param_index("send").unwrap(), 1.0);
            let input: Vec<f32> = (0..512).map(|i| (i as f32 * 0.1).sin() * 0.5).collect();
            let (mut l, mut r) = (input.clone(), input.clone());
            fx.process(&mut l, &mut r, &T);
            assert_eq!((&l, &r), (&input, &input), "{id}: sólo el seco");
            let (mut l, mut r) = (vec![0.0; 512], vec![0.0; 512]);
            fx.process(&mut l, &mut r, &T);
            assert!(l.iter().chain(&r).all(|x| *x == 0.0), "{id}: no quedó nada adentro");
        }
    }
}
