//! CPU de telefemme en el peor caso: 16 voces sonando siempre (16 pistas con
//! notas largas en cada paso), realimentación, filtro, 2 LFOs y FX por voz.
//! `cargo run --release -p telefemme --example bench` (offline, no suena).

use std::time::Instant;
use tele_core::{MidiBuffer, ProcessContext, Transport};
use tele_ui::MachineUi;

fn main() {
    let (mut rt, mut ui) = telefemme::new();
    let mut text = String::new();
    for t in 1..=16 {
        text += &format!(
            "[[patches]]\ntrack = {t}\nparams = {{ algo = {}, fdbk = 90, sus = 127, len = 127, reso = 90, l1dp = 60, l1ds = 3, l2dp = 30, l2ds = 1, drv = 50, bits = 20, srr = 10 }}\n",
            (t - 1) % 8
        );
    }
    text += "[[patterns]]\npattern = 1\nlength = 16\n";
    for t in 1..=16 {
        for s in 1..=16 {
            text += &format!("[[patterns.trigs]]\ntrack = {t}\nstep = {s}\n");
        }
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
    println!(
        "{seconds} s de audio en {took:.3} s → {:.1}% de un núcleo ({:.1} µs por bloque de {block}, 16 voces)",
        took / seconds as f64 * 100.0,
        took * 1e6 / blocks as f64
    );
}
