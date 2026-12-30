//! Comportamiento de teledrumz manejado offline: estado armado desde la UI y
//! la mitad RT corrida bloque por bloque.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tele_core::{Machine, MidiBuffer, MidiEvent, MidiMsg, ProcessContext, Transport};
use tele_ui::MachineUi;
use teledrumz::TeledrumzUi;

const SR: f32 = 48_000.0;
const STEP_FRAMES: usize = 6_000; // 120 BPM

fn setup() -> (Box<dyn Machine>, TeledrumzUi) {
    let (mut rt, ui) = teledrumz::new();
    rt.prepare(SR, 512);
    (rt, ui)
}

fn key(ui: &mut TeledrumzUi, c: char) {
    let mods = if c.is_ascii_uppercase() { KeyModifiers::SHIFT } else { KeyModifiers::NONE };
    ui.key(KeyEvent::new(KeyCode::Char(c), mods));
}

/// Corre `total` frames (tocando o no) y devuelve el canal izquierdo.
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
        rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE,
            transport: &t,
            out_l: &mut l[..n],
            out_r: &mut r[..n],
            midi_in: &events,
            midi_out: &mut midi_out,
        });
        out.extend_from_slice(&l[..n]);
    }
    out
}

fn first_sound(x: &[f32], from: usize) -> Option<usize> {
    x[from..].iter().position(|v| v.abs() > 1e-6).map(|p| p + from)
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |a, v| a.max(v.abs()))
}

#[test]
fn triggers_land_on_exact_frames_for_any_block_size() {
    for block in [64, 100, 512, 997] {
        let (mut rt, mut ui) = setup();
        ui.set_trig(0, 3, true);
        let out = run(&mut *rt, true, block, STEP_FRAMES * 5, &[]);
        assert_eq!(first_sound(&out, 0), Some(3 * STEP_FRAMES), "bloque {block}");
    }
}

#[test]
fn accent_is_louder() {
    let (mut rt, mut ui) = setup();
    ui.set_trig(1, 0, true);
    ui.set_accent(1, 8, true);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 16, &[]);
    let (normal, accented) = (peak(&out[..STEP_FRAMES * 2]), peak(&out[STEP_FRAMES * 8..STEP_FRAMES * 10]));
    assert!(accented > normal * 1.4, "acento {accented} vs normal {normal}");
}

#[test]
fn closed_hat_chokes_the_open_one() {
    // OH en el paso 1 y CH en el 2: después del CH sólo queda el CH (corto).
    let (mut rt, mut ui) = setup();
    ui.set_trig(4, 0, true);
    let alone = run(&mut *rt, true, 256, STEP_FRAMES * 4, &[]);
    let (mut rt, mut ui) = setup();
    ui.set_trig(4, 0, true);
    ui.set_trig(3, 1, true);
    let choked = run(&mut *rt, true, 256, STEP_FRAMES * 4, &[]);
    let tail = |x: &[f32]| peak(&x[STEP_FRAMES * 3..STEP_FRAMES * 4]);
    assert!(tail(&alone) > 1e-3, "el hat abierto debería seguir sonando");
    assert!(tail(&choked) < 1e-6, "el hat cerrado no cortó al abierto: {}", tail(&choked));
}

#[test]
fn midi_channel_10_plays_with_gm_notes_and_other_channels_do_not() {
    let (mut rt, _ui) = setup();
    let out = run(&mut *rt, false, 512, 4096, &[(1000, MidiMsg::note_on(0, 36, 127)), (1500, MidiMsg::note_on(9, 38, 100))]);
    assert_eq!(first_sound(&out, 0), Some(1500), "canal 1 no debería sonar; canal 10 en el frame 1500");
}

#[test]
fn pattern_change_waits_for_the_end_of_the_pattern() {
    let (mut rt, mut ui) = setup();
    // Pattern 1: largo 4, sin trigs. Pattern 2: kick en el paso 1.
    key(&mut ui, 'l');
    key(&mut ui, 'r');
    run(&mut *rt, false, 512, 512, &[]);
    key(&mut ui, 'p');
    key(&mut ui, 'w');
    run(&mut *rt, false, 512, 512, &[]); // detenido: cambia ya
    ui.set_trig(0, 0, true);
    key(&mut ui, 'p');
    key(&mut ui, 'q');
    run(&mut *rt, false, 512, 512, &[]);
    // Tocando desde el pattern 1, se encola el 2: suena al empezar el compás 2 (paso 4).
    key(&mut ui, 'p');
    key(&mut ui, 'w');
    let out = run(&mut *rt, true, 512, STEP_FRAMES * 6, &[]);
    assert_eq!(first_sound(&out, 0), Some(4 * STEP_FRAMES));
}

#[test]
fn muted_track_is_silent_and_preview_sounds_when_stopped() {
    let (mut rt, mut ui) = setup();
    ui.set_trig(0, 0, true);
    key(&mut ui, 'm');
    assert!(peak(&run(&mut *rt, true, 512, STEP_FRAMES * 2, &[])) == 0.0);
    key(&mut ui, '2');
    key(&mut ui, 'b');
    assert!(peak(&run(&mut *rt, false, 512, 4096, &[])) > 0.05, "b no hizo sonar la caja");
}

#[test]
fn save_and_load_round_trips() {
    let (_rt, mut ui) = setup();
    ui.demo();
    key(&mut ui, '3');
    ui.key(KeyEvent::from(KeyCode::Enter)); // CLAP → HAT
    let dir = std::path::Path::new(".");
    let saved = ui.save(dir);
    let (mut rt2, mut ui2) = setup();
    ui2.load(&saved, dir).unwrap();
    assert_eq!(ui2.model(2), teledrumz::synth::Model::Hat);
    assert_eq!(ui2.save(dir), saved);
    assert!(peak(&run(&mut *rt2, true, 256, STEP_FRAMES * 16, &[])) > 0.05, "lo cargado no suena");
}
