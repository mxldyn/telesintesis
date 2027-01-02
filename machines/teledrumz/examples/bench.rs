//! CPU de teledrumz en el peor caso: los 16 pads disparando en todos los
//! pasos con caídas largas, filtro, LFO, drive, sample y los dos envíos.
//! `cargo run --release -p teledrumz --example bench` (offline, no suena).

use std::time::Instant;
use tele_core::{MidiBuffer, ProcessContext, Transport};
use teledrumz::TeledrumzUi;
use teledrumz::model::{Param, TRACKS};

/// Cuánto de un núcleo usa, y el bloque más caro contra lo que dura.
fn measure(name: &str, set: impl Fn(&mut TeledrumzUi)) {
    let (mut rt, mut ui) = teledrumz::new();
    set(&mut ui);
    let (sr, block) = (48_000.0f32, 256usize);
    rt.prepare(sr, block);
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let mut midi = MidiBuffer::default();
    let blocks = (10.0 * sr / block as f32) as usize;
    let bpf = 2.0 / sr as f64;
    let (mut worst, start) = (0.0f64, Instant::now());
    for b in 0..blocks {
        let t = Transport { sample_rate: sr, tempo: 120.0, playing: true, beat: (b * block) as f64 * bpf, beats_per_frame: bpf };
        let one = Instant::now();
        rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
        worst = worst.max(one.elapsed().as_secs_f64());
    }
    let took = start.elapsed().as_secs_f64();
    let lasts = block as f64 / sr as f64;
    println!("{name:<22} {:5.2}% de un núcleo · peor bloque {:5.1}% de su tiempo", took / (blocks as f64 * lasts) * 100.0, worst / lasts * 100.0);
}

fn main() {
    measure("parada, sin trigs", |_| {});
    measure("el kit de fábrica", |ui| ui.demo());
    measure("todo a la vez", |ui| {
        let wav = std::env::temp_dir().join(format!("teledrumz-bench-{}.wav", std::process::id()));
        let noise: Vec<f32> = (0..96_000).map(|i| ((i * 7919) % 1000) as f32 / 1000.0 - 0.5).collect();
        tele_dsp::sample::write_wav(&wav, 48_000.0, 1, &noise).unwrap();
        for pad in 0..TRACKS {
            ui.load_into(&wav, pad);
            for (p, v) in [(Param::S2, 120), (Param::Freq, 70), (Param::Reso, 60), (Param::Fenv, 90), (Param::Over, 60), (Param::SndD, 60), (Param::SndR, 60), (Param::Dst, 1), (Param::Dep, 90), (Param::Choke, 0)] {
                ui.set_param(pad, p, v);
            }
            for s in 0..16 {
                ui.set_trig(pad, s, true);
            }
        }
        let _ = std::fs::remove_file(&wav);
    });
}
