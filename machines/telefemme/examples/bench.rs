//! CPU de telefemme en el peor caso: 16 voces sonando siempre (16 pistas con
//! notas largas en cada paso), con realimentación, tres LFO, filtro de 24 dB,
//! base-width, saturación, bits, reducción de muestreo y los tres envíos.
//! `cargo run --release -p telefemme --example bench` (offline, no suena).

use std::time::Instant;
use tele_core::{Machine, MidiBuffer, ProcessContext, Transport};
use tele_ui::MachineUi;

/// Segundos que tarda en hacer `seconds` de audio con ese proyecto.
fn run(params: &str, seconds: f32) -> f64 {
    let (mut rt, mut ui) = telefemme::new();
    let mut text = String::from("format = 2\n[[patterns]]\npattern = 1\n");
    for t in 0..16 {
        text += &format!("[[patterns.tracks]]\ntrack = {}\nparams = {{ algo = {}, {params} }}\ntrigs = [", t + 1, t % 8);
        for s in 1..=16 {
            text += &format!("{{ step = {s}, notes = [[{}, 100, 24, 0]] }},", 36 + t * 2 + s % 5);
        }
        text += "]\n";
    }
    ui.load(&text.parse().unwrap(), ".".as_ref()).unwrap();
    let (sr, block) = (48_000.0f32, 256usize);
    rt.prepare(sr, block);
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let mut midi = MidiBuffer::default();
    let bpf = 2.0 / sr as f64;
    let start = Instant::now();
    for b in 0..(seconds * sr / block as f32) as usize {
        let t = Transport { sample_rate: sr, tempo: 120.0, playing: true, beat: (b * block) as f64 * bpf, beats_per_frame: bpf };
        let mut ctx = ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi };
        Machine::process(&mut *rt, &mut ctx);
    }
    assert!(l.iter().any(|x| *x != 0.0) && l.iter().all(|x| x.is_finite()));
    start.elapsed().as_secs_f64()
}

fn main() {
    let plain = "leva = 70, levb = 70, enda = 100, endb = 100, sus = 127, freq = 90, reso = 40";
    let full = format!(
        "{plain}, fdbk = 90, harm = 90, filt = 1, base = 20, wdth = 90, over = 50, bits = 20, srr = 10, sndd = 40, sndr = 40, sndc = 40, \
         dst1 = 1, dep1 = 66, dst2 = 16, dep2 = 90, dst3 = {}, dep3 = 90",
        telefemme::model::Param::Freq as u8 + 1
    );
    let seconds = 20.0;
    for (name, params) in [("16 voces", plain), ("16 voces con todo", &full)] {
        let took = run(params, seconds);
        println!("{name}: {seconds} s de audio en {took:.3} s → {:.1}% de un núcleo", took / seconds as f64 * 100.0);
    }
}
