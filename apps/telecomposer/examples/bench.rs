//! Mide cuánto CPU usa teletrack: procesa 20 s de audio offline con las 8
//! pistas sonando y todos los efectos activos.
//! `cargo run --release -p telecomposer --example bench`
use std::path::Path;
use tele_ui::MachineUi;
use std::time::Instant;
use tele_core::{MidiBuffer, ProcessContext, Transport};

fn main() {
    let mut reg = teleplug::Registry::default();
    tele_fx::register(&mut reg);
    let (mut rt, mut ui) = teletrack::new(std::sync::Arc::new(reg));
    ui.demo();
    // Todas las pistas tocando todos los pasos, con filtro y reverb/delay alternados.
    let mut text = String::from("[[parts]]\npart = 1\nscene_a = 1\nscene_b = 2\n");
    for t in 1..=8 {
        let fx2 = if t % 2 == 0 { "reverb" } else { "delay" };
        text += &format!("[[parts.tracks]]\ntrack = {t}\nfx2 = \"tele.{fx2}\"\nparams = {{ smpl = {}, fx1_hp = 20, fx1_lp = 90, fx1_reso = 60, fx2_mix = 80 }}\n", (t - 1) % 3);
    }
    text += "[[patterns]]\npattern = 1\npart = 1\nlength = 16\n";
    for t in 1..=8 {
        for s in 1..=16 {
            text += &format!("[[patterns.trigs]]\ntrack = {t}\nstep = {s}\n");
        }
    }
    let pool = "pool = [\"builtin:kick\", \"builtin:snare\", \"builtin:hat\"]\n";
    ui.load_str(&format!("{pool}{text}"), Path::new(".")).unwrap();

    let (sr, block) = (48_000.0f32, 256usize);
    rt.prepare(sr, block);
    ui.audio_ready(sr, block);
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let seconds = 20.0;
    let blocks = (seconds * sr as f64 / block as f64) as usize;
    let bpf = 120.0 / 60.0 / sr as f64;
    let mut beat = 0.0;
    let mut midi_out = MidiBuffer::default();
    let mut peak = 0.0f32;
    let start = Instant::now();
    for _ in 0..blocks {
        let t = Transport { sample_rate: sr, tempo: 120.0, playing: true, beat, beats_per_frame: bpf };
        midi_out.clear();
        rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi_out });
        beat += bpf * block as f64;
        peak = l.iter().chain(r.iter()).fold(peak, |m, x| if x.is_finite() { m.max(x.abs()) } else { f32::INFINITY });
    }
    let took = start.elapsed().as_secs_f64();
    println!("{seconds} s de audio en {took:.3} s → {:.1}% de un núcleo · pico {peak:.2}", took / seconds * 100.0);
    assert!(peak.is_finite() && peak > 0.01, "salida inválida: pico {peak}");
}
