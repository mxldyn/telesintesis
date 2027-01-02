//! CPU de teletaur: nota en cada paso con slide, los tres osciladores, ruido,
//! resonancia, saturación y LFO.
//! `cargo run --release -p teletaur --example bench` (offline, no suena).

use std::time::Instant;
use tele_core::{MidiBuffer, ProcessContext, Transport};
use teletaur::model::Param;

fn main() {
    let (mut rt, mut ui) = teletaur::new();
    for (p, v) in [
        (Param::Vco1, 100), (Param::Vco2, 100), (Param::Sub, 90), (Param::Nois, 30), (Param::Reso, 110), (Param::Fdrv, 100), (Param::Drv, 90), (Param::Lflt, 60), (Param::Lpit, 20),
        (Param::Sus, 127), (Param::Hsyn, 1), (Param::Glid, 40),
    ] {
        ui.set_param(p, v);
    }
    for s in 0..16 {
        ui.set_note(s, 30 + s as u8, s % 4 == 0, s % 2 == 0);
    }
    let (sr, block) = (48_000.0f32, 256usize);
    rt.prepare(sr, block);
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let mut midi = MidiBuffer::default();
    let seconds = 20.0;
    let blocks = (seconds * sr / block as f32) as usize;
    let bpf = 2.0 / sr as f64;
    let (start, mut peak) = (Instant::now(), 0.0f32);
    for b in 0..blocks {
        let t = Transport { sample_rate: sr, tempo: 120.0, playing: true, beat: (b * block) as f64 * bpf, beats_per_frame: bpf };
        rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
        peak = l.iter().fold(peak, |a, x| a.max(x.abs()));
    }
    let took = start.elapsed().as_secs_f64();
    println!("{seconds} s de audio en {took:.3} s → {:.2}% de un núcleo ({:.1} µs por bloque de {block}), pico {peak:.2}", took / seconds as f64 * 100.0, took * 1e6 / blocks as f64);
}
