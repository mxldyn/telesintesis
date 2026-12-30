//! CPU de teletaur: nota en cada paso con slide, resonancia, saturación y LFO.
//! `cargo run --release -p teletaur --example bench` (offline, no suena).

use std::time::Instant;
use tele_core::{MidiBuffer, ProcessContext, Transport};
use tele_ui::MachineUi;

fn main() {
    let (mut rt, mut ui) = teletaur::new();
    let mut text = String::from("[patch]\nreso = 110\nfdrv = 100\ndrv = 90\nlflt = 60\nlpit = 20\nsus = 127\n[[patterns]]\npattern = 1\nlength = 16\n");
    for s in 1..=16 {
        text += &format!("[[patterns.steps]]\nstep = {s}\nslide = {}\nlocks = {{ note = {} }}\n", s % 2 == 0, 30 + s);
    }
    ui.load(&text.parse().unwrap(), ".".as_ref()).unwrap();
    let (sr, block) = (48_000.0f32, 256usize);
    rt.prepare(sr, block);
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let mut midi = MidiBuffer::default();
    let seconds = 20.0;
    let blocks = (seconds * sr / block as f32) as usize;
    let bpf = 2.0 / sr as f64;
    let start = Instant::now();
    for b in 0..blocks {
        let t = Transport { sample_rate: sr, tempo: 120.0, playing: true, beat: (b * block) as f64 * bpf, beats_per_frame: bpf };
        rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
    }
    let took = start.elapsed().as_secs_f64();
    println!("{seconds} s de audio en {took:.3} s → {:.2}% de un núcleo ({:.1} µs por bloque de {block})",
        took / seconds as f64 * 100.0, took * 1e6 / blocks as f64);
}
