//! CPU del mixer en el peor caso: los 16 canales con señal, un filtro en cada
//! uno, los dos envíos abiertos hacia una reverb y un delay, y el delay
//! mandando a la reverb. `cargo run --release -p tele-engine --example bench`
//! (offline, no suena).

use std::time::Instant;
use tele_engine::MAX_BLOCK;
use tele_engine::mixer::{CHANNELS, Dest, Mixer, Source, Stereo};
use teleplug::{Registry, Transport};

fn main() {
    let mut reg = Registry::default();
    tele_fx::register(&mut reg);
    let sr = 48_000.0f32;
    let make = |id: &str, params: &[(usize, f32)]| {
        let mut fx = reg.get(reg.find(id).unwrap()).unwrap().instantiate(sr, MAX_BLOCK).unwrap();
        for &(i, v) in params {
            fx.set_param(i, v);
        }
        fx
    };
    let mut m = Mixer::new();
    for ch in 0..CHANNELS - 2 {
        m.set_source(ch, Source::Machine(ch as u8));
        m.set_send_dest(ch, 0, Dest::Channel(14));
        m.set_send_dest(ch, 1, Dest::Channel(15));
        m.set_send(ch, 0, 0.5);
        m.set_send(ch, 1, 0.5);
        m.set_pan(ch, ch as f32 / 13.0);
        m.set_fx(ch, 0, Some(make("tele.filter", &[(1, 4000.0), (2, 40.0)])));
    }
    m.set_fx(14, 0, Some(make("tele.reverb", &[(2, 100.0), (3, 1.0)])));
    m.set_fx(15, 0, Some(make("tele.delay", &[(4, 100.0), (7, 1.0)])));
    m.set_send_dest(15, 0, Dest::Channel(14));
    m.set_send(15, 0, 0.3);

    // Una fuente distinta por canal (ruido determinista).
    let mut seed = 0x1234_5678u32;
    let sources: Vec<Stereo> = (0..CHANNELS - 2)
        .map(|_| {
            let mut s = [[0.0f32; MAX_BLOCK]; 2];
            for x in s.iter_mut().flatten() {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *x = (seed >> 9) as f32 / (1 << 23) as f32 - 1.0;
            }
            s
        })
        .collect();

    for (label, block) in [("256", 256usize), ("512", 512)] {
        let seconds = 20.0f64;
        let blocks = (seconds * sr as f64 / block as f64) as usize;
        let t = Transport { sample_rate: sr, tempo: 126.0, beat: 0.0, playing: true };
        let start = Instant::now();
        for _ in 0..blocks {
            m.process(block, &sources, &[], &t);
        }
        let took = start.elapsed().as_secs_f64();
        let peak = m.out(0).0[..block].iter().fold(0.0f32, |p, x| p.max(x.abs()));
        println!(
            "bloque {label}: {seconds} s de audio en {took:.3} s → {:.2}% de un núcleo ({:.1} µs por bloque; pico {peak:.2})",
            took / seconds * 100.0,
            took * 1e6 / blocks as f64
        );
    }

    // Sólo el mixer, sin efectos: cuánto cuesta el ruteo en sí.
    let mut bare = Mixer::new();
    for ch in 0..CHANNELS - 2 {
        bare.set_source(ch, Source::Machine(ch as u8));
        bare.set_send_dest(ch, 0, Dest::Channel(14));
        bare.set_send_dest(ch, 1, Dest::Channel(15));
        bare.set_send(ch, 0, 0.5);
        bare.set_send(ch, 1, 0.5);
    }
    let t = Transport { sample_rate: sr, tempo: 126.0, beat: 0.0, playing: true };
    let blocks = (20.0 * sr as f64 / 256.0) as usize;
    let start = Instant::now();
    for _ in 0..blocks {
        bare.process(256, &sources, &[], &t);
    }
    let took = start.elapsed().as_secs_f64();
    println!("sin efectos (16 canales, envíos abiertos): {:.3}% de un núcleo ({:.2} µs por bloque de 256)", took / 20.0 * 100.0, took * 1e6 / blocks as f64);
}
