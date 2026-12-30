//! Comportamiento de teletaur manejado offline.

use tele_core::{Machine, MidiBuffer, MidiEvent, MidiMsg, ProcessContext, Transport};
use tele_ui::MachineUi;
use teletaur::TeletaurUi;
use teletaur::model::Param;

const SR: f32 = 48_000.0;
const STEP_FRAMES: usize = 6_000; // 120 BPM

fn setup() -> (Box<dyn Machine>, TeletaurUi) {
    let (mut rt, ui) = teletaur::new();
    rt.prepare(SR, 512);
    (rt, ui)
}

fn run(rt: &mut dyn Machine, playing: bool, block: usize, total: usize, input: &[(usize, MidiMsg)]) -> Vec<f32> {
    let mut out = Vec::new();
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let mut midi_out = MidiBuffer::default();
    let bpf = if playing { 2.0 / SR as f64 } else { 0.0 };
    while out.len() < total {
        let start = out.len();
        let n = block.min(total - start);
        let events: Vec<MidiEvent> = input
            .iter()
            .filter(|(f, _)| (start..start + n).contains(f))
            .map(|&(f, msg)| MidiEvent { frame: (f - start) as u32, msg })
            .collect();
        let t = Transport { sample_rate: SR, tempo: 120.0, playing, beat: start as f64 * bpf, beats_per_frame: bpf };
        rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l[..n], out_r: &mut r[..n], midi_in: &events, midi_out: &mut midi_out });
        out.extend_from_slice(&l[..n]);
    }
    out
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// Cruces por cero hacia arriba por segundo en un tramo (≈ frecuencia con el filtro abierto).
fn pitch(x: &[f32]) -> f32 {
    x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 * SR / x.len() as f32
}

/// Patch "limpio" para medir: sierra sola, filtro abierto, sin sub, sustain pleno, release corto.
fn clean(ui: &mut TeletaurUi) {
    for (p, v) in [(Param::Freq, 127), (Param::Fenv, 64), (Param::Sub, 0), (Param::Mix, 0), (Param::Reso, 0),
                   (Param::Sus, 127), (Param::Rel, 0), (Param::Drv, 0), (Param::Fdrv, 0), (Param::Ktrk, 0)] {
        ui.set_param(p, v);
    }
}

#[test]
fn notes_start_on_exact_frames_for_any_block_size() {
    for block in [64, 100, 512, 997] {
        let (mut rt, mut ui) = setup();
        ui.set_note(6, 36, false, false);
        let out = run(&mut *rt, true, block, STEP_FRAMES * 8, &[]);
        // En la fase 0 los osciladores valen exactamente 0: hasta 2 frames de margen.
        let onset = out.iter().position(|v| *v != 0.0).unwrap();
        assert!((6 * STEP_FRAMES..6 * STEP_FRAMES + 2).contains(&onset), "bloque {block}: {onset}");
    }
}

#[test]
fn slide_ties_notes_and_glides_to_the_next_pitch() {
    // Paso 1: A2 con slide → paso 2: A3. Sin hueco entre ambos y el tono termina en A3.
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    ui.set_param(Param::Len, 16); // la segunda nota dura dos pasos
    ui.set_note(0, 45, false, true);
    ui.set_note(1, 57, false, false);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 2, &[]);
    let quiet = out[1000..STEP_FRAMES + 2000].chunks(240).map(rms).fold(f32::MAX, f32::min);
    assert!(quiet > 0.01, "la nota ligada se cortó (rms mín {quiet})");
    let end = pitch(&out[STEP_FRAMES + 3000..STEP_FRAMES * 2]);
    assert!((end - 220.0).abs() < 15.0, "no llegó a A3: {end} Hz");
}

#[test]
fn slide_without_a_next_note_releases() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    ui.set_note(0, 45, false, true);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 3, &[]);
    assert!(rms(&out[STEP_FRAMES * 2..STEP_FRAMES * 3]) < 1e-4, "quedó colgada");
}

#[test]
fn accent_is_louder() {
    let (mut rt, mut ui) = setup();
    ui.set_note(0, 36, false, false);
    ui.set_note(8, 36, true, false);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 16, &[]);
    let (normal, accent) = (rms(&out[..STEP_FRAMES]), rms(&out[STEP_FRAMES * 8..STEP_FRAMES * 9]));
    assert!(accent > normal * 1.2, "acento {accent} vs normal {normal}");
}

#[test]
fn midi_is_mono_with_last_note_priority() {
    // A2, luego A3 encima; soltar A3 vuelve a A2; soltar A2 calla. Canal 1 se ignora.
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    let input = [
        (100, MidiMsg::note_on(0, 60, 100)),
        (1000, MidiMsg::note_on(11, 45, 100)),
        (12_000, MidiMsg::note_on(11, 57, 100)),
        (24_000, MidiMsg::note_off(11, 57)),
        (36_000, MidiMsg::note_off(11, 45)),
    ];
    let out = run(&mut *rt, false, 512, 48_000, &input);
    assert!(out[..1000].iter().all(|v| *v == 0.0), "el canal 1 sonó");
    let (a, b, c) = (pitch(&out[4000..12_000]), pitch(&out[16_000..24_000]), pitch(&out[28_000..36_000]));
    assert!((a - 110.0).abs() < 8.0 && (b - 220.0).abs() < 12.0 && (c - 110.0).abs() < 8.0, "{a} {b} {c}");
    assert!(rms(&out[38_000..]) < 1e-4);
}

#[test]
fn save_and_load_round_trips() {
    let (_rt, mut ui) = setup();
    ui.demo();
    ui.set_param(Param::Reso, 100);
    let dir = std::path::Path::new(".");
    let saved = ui.save(dir);
    let (mut rt2, mut ui2) = setup();
    ui2.load(&saved, dir).unwrap();
    assert_eq!(ui2.patch()[Param::Reso as usize], 100);
    assert_eq!(ui2.save(dir), saved);
    assert!(rms(&run(&mut *rt2, true, 256, STEP_FRAMES * 16, &[])) > 0.01, "lo cargado no suena");
}
