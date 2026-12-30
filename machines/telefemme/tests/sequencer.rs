//! Comportamiento de telefemme manejado offline.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tele_core::{Machine, MidiBuffer, MidiEvent, MidiMsg, ProcessContext, Transport};
use tele_ui::MachineUi;
use telefemme::TelefemmeUi;
use telefemme::model::{Param, TRACKS};

const SR: f32 = 48_000.0;
const STEP_FRAMES: usize = 6_000; // 120 BPM

fn setup() -> (Box<dyn Machine>, TelefemmeUi) {
    let (mut rt, ui) = telefemme::new();
    rt.prepare(SR, 512);
    (rt, ui)
}

fn key(ui: &mut TelefemmeUi, c: char) {
    let mods = if c.is_ascii_uppercase() { KeyModifiers::SHIFT } else { KeyModifiers::NONE };
    ui.key(KeyEvent::new(KeyCode::Char(c), mods));
}

/// Corre `total` frames desde `start` (para encadenar llamadas) y devuelve el canal izquierdo.
fn run_from(rt: &mut dyn Machine, start_frame: usize, playing: bool, block: usize, total: usize, input: &[(usize, MidiMsg)]) -> Vec<f32> {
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
        let beat = (start_frame + start) as f64 * bpf;
        let t = Transport { sample_rate: SR, tempo: 120.0, playing, beat, beats_per_frame: bpf };
        rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l[..n], out_r: &mut r[..n], midi_in: &events, midi_out: &mut midi_out });
        out.extend_from_slice(&l[..n]);
    }
    out
}

fn run(rt: &mut dyn Machine, playing: bool, block: usize, total: usize, input: &[(usize, MidiMsg)]) -> Vec<f32> {
    run_from(rt, 0, playing, block, total, input)
}

fn first_sound(x: &[f32], from: usize) -> Option<usize> {
    x[from..].iter().position(|v| *v != 0.0).map(|p| p + from)
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

#[test]
fn notes_start_on_exact_frames_for_any_block_size() {
    for block in [64, 100, 512, 997] {
        let (mut rt, mut ui) = setup();
        ui.set_note(0, 5, 40);
        let out = run(&mut *rt, true, block, STEP_FRAMES * 7, &[]);
        assert_eq!(first_sound(&out, 0), Some(5 * STEP_FRAMES), "bloque {block}");
    }
}

#[test]
fn note_length_releases_the_voice() {
    // Release corto: la nota de un paso (LEN 8) se apaga poco después.
    let (mut rt, mut ui) = setup();
    ui.set_param(0, Param::Rel, 0);
    ui.set_param(0, Param::Sus, 127);
    ui.set_param(0, Param::Len, 8);
    ui.set_note(0, 0, 48);
    ui.set_param(1, Param::Vol, 0);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 3, &[]);
    assert!(rms(&out[..STEP_FRAMES]) > 0.01);
    assert!(rms(&out[STEP_FRAMES + 600..STEP_FRAMES * 2]) < 1e-4, "la nota no se soltó");
}

#[test]
fn one_of_two_condition_plays_every_other_loop() {
    let (mut rt, mut ui) = setup();
    for t in 1..4 {
        ui.set_param(t, Param::Vol, 0);
    }
    ui.set_param(0, Param::Rel, 0);
    ui.set_param(0, Param::Len, 4);
    ui.set_note(0, 0, 48);
    ui.set_lock(0, 0, Param::Cond, 6); // 1:2
    let bar = STEP_FRAMES * 16;
    let out = run(&mut *rt, true, 512, bar * 4, &[]);
    let loud: Vec<bool> = (0..4).map(|b| rms(&out[b * bar..b * bar + STEP_FRAMES]) > 0.01).collect();
    assert_eq!(loud, [true, false, true, false]);
}

#[test]
fn polyphony_is_capped_and_stealing_stays_clean() {
    // 16 pistas × 2 pasos seguidos con notas largas: más de 16 voces pedidas.
    let (mut rt, mut ui) = setup();
    for t in 0..TRACKS {
        ui.set_param(t, Param::Sus, 127);
        ui.set_param(t, Param::Len, 127);
        ui.set_note(t, 0, 40 + t as u8);
        ui.set_note(t, 1, 52 + t as u8);
    }
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 4, &[]);
    assert!(out.iter().all(|x| x.is_finite()));
    let jumps = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(jumps < 1.0, "salto de {jumps} (clic al robar voces)");
}

#[test]
fn midi_channel_11_plays_the_selected_track_until_note_off() {
    let (mut rt, mut ui) = setup();
    key(&mut ui, '3'); // campana
    ui.set_param(2, Param::Rel, 0);
    let input = [
        (1000, MidiMsg::note_on(0, 60, 100)), // canal 1: no
        (2000, MidiMsg::note_on(10, 60, 100)),
        (2000 + 24_000, MidiMsg::note_off(10, 60)),
    ];
    let out = run(&mut *rt, false, 512, 48_000, &input);
    assert_eq!(first_sound(&out, 0), Some(2000));
    assert!(rms(&out[26_000 + 1000..30_000]) < 1e-4, "no soltó con note off");
}

#[test]
fn save_and_load_round_trips() {
    let (_rt, mut ui) = setup();
    ui.demo();
    ui.set_param(5, Param::Algo, 3);
    let dir = std::path::Path::new(".");
    let saved = ui.save(dir);
    let (mut rt2, mut ui2) = setup();
    ui2.load(&saved, dir).unwrap();
    assert_eq!(ui2.patch(5)[Param::Algo as usize], 3);
    assert_eq!(ui2.save(dir), saved);
    assert!(rms(&run(&mut *rt2, true, 256, STEP_FRAMES * 16, &[])) > 0.005, "lo cargado no suena");
}
