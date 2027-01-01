//! Comportamiento de telefemme manejado offline.

use tele_core::{Machine, MidiBuffer, MidiEvent, MidiMsg, ProcessContext, Transport};
use tele_ui::MachineUi;
use telefemme::TelefemmeUi;
use telefemme::model::*;

const SR: f32 = 48_000.0;
const STEP_FRAMES: usize = 6_000; // 120 BPM

fn setup() -> (Box<dyn Machine>, TelefemmeUi) {
    let (mut rt, ui) = telefemme::new();
    rt.prepare(SR, 1024);
    (rt, ui)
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

/// Un sonido que corta justo al soltarse, para ver cuándo suena cada nota.
fn short(ui: &mut TelefemmeUi, t: usize) {
    for p in ALL_PARAMS {
        ui.set_param(t, p, p.default_value());
    }
    for (p, v) in [(Param::Dec, 0), (Param::Sus, 127), (Param::Rel, 0), (Param::Len, 4)] {
        ui.set_param(t, p, v);
    }
}

/// En qué pasos (de `n`) arranca algo.
fn hits(x: &[f32], n: usize) -> Vec<usize> {
    (0..n).filter(|s| rms(&x[s * STEP_FRAMES + 100..s * STEP_FRAMES + 2_000]) > 0.01).collect()
}

/// Pone las pistas en blanco y devuelve una lista con los pasos que suenan.
fn plays(steps: usize, set: impl FnOnce(&mut TelefemmeUi)) -> Vec<usize> {
    let (mut rt, mut ui) = setup();
    for t in 0..TRACKS {
        short(&mut ui, t);
    }
    set(&mut ui);
    hits(&run(&mut *rt, true, 480, STEP_FRAMES * steps, &[]), steps)
}

/// Un proyecto escrito a mano: la pista 1 con su propio texto y las demás en blanco.
fn load(ui: &mut TelefemmeUi, pattern: &str, track: &str) {
    let text = format!(
        "format = 2\n[[patterns]]\npattern = 1\n{pattern}\n[[patterns.tracks]]\ntrack = 1\n{track}\n"
    );
    ui.load(&text.parse().unwrap(), std::path::Path::new(".")).unwrap();
}

const SHORT: &str = "params = { dec = 0, sus = 127, rel = 0, len = 4 }";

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
fn the_sound_does_not_depend_on_the_block_size() {
    let sound = |block| {
        let (mut rt, mut ui) = setup();
        ui.demo();
        run(&mut *rt, true, block, STEP_FRAMES * 8, &[])
    };
    let (a, b) = (sound(64), sound(1024));
    let loud = rms(&a);
    let miss = rms(&a.iter().zip(&b).map(|(x, y)| x - y).collect::<Vec<_>>());
    assert!(loud > 0.02 && miss < loud * 0.1, "{loud} {miss}");
}

#[test]
fn note_length_releases_the_voice() {
    let (mut rt, mut ui) = setup();
    short(&mut ui, 0);
    ui.set_param(0, Param::Len, 8);
    ui.set_note(0, 0, 48);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 3, &[]);
    assert!(rms(&out[..STEP_FRAMES]) > 0.01);
    assert!(rms(&out[STEP_FRAMES + 600..STEP_FRAMES * 2]) < 1e-4, "la nota no se soltó");
}

#[test]
fn a_ratio_condition_plays_in_its_lap() {
    let steps = plays(64, |ui| {
        ui.set_note(0, 0, 48);
        ui.set_lock(0, 0, Param::Cond, cond_of_ratio(1, 2).unwrap());
        ui.set_note(1, 4, 48);
        ui.set_lock(1, 4, Param::Cond, cond_of_ratio(3, 4).unwrap());
    });
    assert_eq!(steps, [0, 32, 36]);
}

#[test]
fn pre_and_first_follow_the_conditions_before_them() {
    let steps = plays(48, |ui| {
        ui.set_note(0, 0, 48);
        ui.set_lock(0, 0, Param::Cond, 7); // 1ST
        ui.set_note(0, 4, 48);
        ui.set_lock(0, 4, Param::Cond, 3); // PRE
        ui.set_note(0, 8, 48);
        ui.set_lock(0, 8, Param::Cond, 4); // no PRE
    });
    assert_eq!(steps, [0, 4, 24, 40]);
}

#[test]
fn zero_probability_never_plays_and_a_hundred_always() {
    let steps = plays(32, |ui| {
        ui.set_note(0, 0, 48);
        ui.set_lock(0, 0, Param::Prob, 0);
        ui.set_note(0, 2, 48);
        ui.set_lock(0, 2, Param::Prob, 100);
    });
    assert_eq!(steps, [2, 18]);
}

#[test]
fn each_track_can_have_its_own_length_and_speed() {
    let (mut rt, mut ui) = setup();
    let trigs = "trigs = [{ step = 1, notes = [[60, 100, 4, 0]] }]";
    load(&mut ui, "per_track = true\nlength = 0", &format!("length = 3\nspeed = 6\n{SHORT}\n{trigs}"));
    // Tres pasos al doble: vuelve cada paso y medio.
    let out = run(&mut *rt, true, 480, STEP_FRAMES * 6, &[]);
    let starts: Vec<usize> = (0..12).filter(|i| rms(&out[i * 3000 + 100..i * 3000 + 1200]) > 0.01).collect();
    assert_eq!(starts, [0, 3, 6, 9]);
}

#[test]
fn the_master_length_brings_every_track_back_together() {
    let (mut rt, mut ui) = setup();
    let trigs = "trigs = [{ step = 1, notes = [[60, 100, 4, 0]] }]";
    load(&mut ui, "per_track = true\nlength = 8", &format!("length = 3\n{SHORT}\n{trigs}"));
    let out = run(&mut *rt, true, 480, STEP_FRAMES * 16, &[]);
    assert_eq!(hits(&out, 16), [0, 3, 6, 8, 11, 14]);
}

#[test]
fn a_pattern_can_have_128_steps() {
    let (mut rt, mut ui) = setup();
    load(&mut ui, "length = 128", &format!("{SHORT}\ntrigs = [{{ step = 128, notes = [[60, 100, 4, 0]] }}]"));
    let out = run(&mut *rt, true, 1000, STEP_FRAMES * 130, &[]);
    assert_eq!(hits(&out, 130), [127]);
}

#[test]
fn microtiming_moves_a_note_both_ways() {
    for (micro, frame) in [(-12, 3 * STEP_FRAMES - 3000), (6, 3 * STEP_FRAMES + 1500)] {
        for block in [64, 1000] {
            let (mut rt, mut ui) = setup();
            load(&mut ui, "", &format!("{SHORT}\ntrigs = [{{ step = 4, notes = [[60, 100, 4, {micro}]] }}]"));
            let out = run(&mut *rt, true, block, STEP_FRAMES * 5, &[]);
            assert_eq!(first_sound(&out, 0), Some(frame), "{micro}, bloque {block}");
        }
    }
}

#[test]
fn a_chord_plays_all_its_notes() {
    let (mut rt, mut ui) = setup();
    load(&mut ui, "", &format!("{SHORT}\ntrigs = [{{ step = 1, notes = [[48, 100, 32, 0], [55, 100, 32, 0], [63, 100, 32, 0]] }}]"));
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 2, &[]);
    for note in [48.0, 55.0, 63.0f32] {
        let hz = 440.0 * 2f32.powf((note - 69.0) / 12.0);
        let (mut c, mut s) = (0.0, 0.0);
        for (i, x) in out[1000..9000].iter().enumerate() {
            let a = std::f32::consts::TAU * hz * i as f32 / SR;
            (c, s) = (c + x * a.cos(), s + x * a.sin());
        }
        assert!((c * c + s * s).sqrt() / 4000.0 > 0.05, "nota {note}");
    }
}

#[test]
fn a_lock_trig_changes_the_sound_without_a_new_note() {
    let (mut rt, mut ui) = setup();
    short(&mut ui, 0);
    ui.set_param(0, Param::Len, 32);
    ui.set_note(0, 0, 60);
    ui.set_lock(0, 2, Param::Vol, 0);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 4, &[]);
    assert!(rms(&out[STEP_FRAMES..STEP_FRAMES * 2]) > 0.05);
    assert!(rms(&out[STEP_FRAMES * 2 + 200..STEP_FRAMES * 3]) < 1e-4);
}

#[test]
fn retrig_repeats_the_note_at_its_rate() {
    let (mut rt, mut ui) = setup();
    short(&mut ui, 0);
    ui.set_note(0, 0, 60);
    for (p, v) in [(Param::Rtrg, 1), (Param::Rate, 11), (Param::Rlen, 16), (Param::Dec, 0), (Param::Sus, 0)] {
        ui.set_lock(0, 0, p, v);
    }
    // 1/32 durante dos pasos: cuatro golpes, cada 3000 muestras.
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 4, &[]);
    let on: Vec<usize> = (0..8).filter(|i| out[i * 3000..i * 3000 + 400].iter().any(|x| x.abs() > 0.001)).collect();
    assert_eq!(on, [0, 1, 2, 3]);
}

#[test]
fn a_queued_pattern_starts_when_the_current_one_ends() {
    let (mut rt, mut ui) = setup();
    for t in 0..TRACKS {
        short(&mut ui, t);
    }
    ui.set_note(0, 15, 60);
    ui.select_pattern(1);
    run(&mut *rt, false, 256, 512, &[]);
    for t in 0..TRACKS {
        short(&mut ui, t);
    }
    // Ya en el segundo: una nota en su primer paso.
    let mut text = ui.save(std::path::Path::new("."));
    text.insert("current".into(), toml::Value::Integer(1));
    ui.select_pattern(0);
    run(&mut *rt, false, 256, 512, &[]);
    let head = run_from(&mut *rt, 0, true, 256, STEP_FRAMES * 4, &[]);
    assert!(hits(&head, 4).is_empty());
    ui.select_pattern(1);
    let tail = run_from(&mut *rt, STEP_FRAMES * 4, true, 256, STEP_FRAMES * 28, &[]);
    assert_eq!(hits(&tail, 28), [11], "termina el primero y no vuelve");
}

#[test]
fn polyphony_is_capped_and_stealing_stays_clean() {
    // 16 pistas × 2 pasos seguidos con notas largas: más de 16 voces pedidas.
    let (mut rt, mut ui) = setup();
    for t in 0..TRACKS {
        short(&mut ui, t);
        ui.set_param(t, Param::Atk, 30);
        ui.set_param(t, Param::Len, 60);
        ui.set_note(t, 0, 40 + t as u8);
        ui.set_note(t, 1, 52 + t as u8);
    }
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 4, &[]);
    assert!(out.iter().all(|x| x.is_finite()));
    let jumps = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(jumps < 0.3, "salto de {jumps} (clic al robar voces)");
}

#[test]
fn each_track_plays_from_its_midi_channel_until_note_off() {
    // De fábrica, el de su número, sin importar qué pista está elegida.
    for (track, channel) in [(0, 1), (4, 5), (15, 16)] {
        let (mut rt, mut ui) = setup();
        for t in 0..TRACKS {
            short(&mut ui, t);
            ui.set_mute(t, t != track);
        }
        let other = channel % 16;
        let input = [
            (1000, MidiMsg::note_on(other, 60, 100)),
            (2000, MidiMsg::note_on(channel - 1, 60, 100)),
            (2000 + 24_000, MidiMsg::note_off(channel - 1, 60)),
        ];
        let out = run(&mut *rt, false, 512, 48_000, &input);
        assert_eq!(first_sound(&out, 0), Some(2000), "pista {track}");
        assert!(rms(&out[26_000 + 1000..30_000]) < 1e-4, "no soltó con note off");
    }
}

#[test]
fn a_track_can_listen_to_another_channel_or_to_none() {
    let heard = |channels: &[(usize, i32)], channel: u8| {
        let (mut rt, mut ui) = setup();
        (0..TRACKS).for_each(|t| short(&mut ui, t));
        channels.iter().for_each(|&(t, c)| ui.set_channel(t, c));
        rms(&run(&mut *rt, false, 512, 12_000, &[(0, MidiMsg::note_on(channel - 1, 60, 100))]))
    };
    let one = heard(&[], 3);
    assert!(one > 0.01 && heard(&[(2, 0)], 3) == 0.0, "apagada no suena");
    assert!(heard(&[(2, 11), (10, 0)], 11) > 0.01 && heard(&[(2, 11)], 3) == 0.0, "se mudó");
    assert!(heard(&[(5, 3)], 3) > 1.5 * one, "dos pistas en un canal suenan juntas");
}

#[test]
fn changing_the_channel_releases_what_it_was_holding() {
    let (mut rt, mut ui) = setup();
    short(&mut ui, 0);
    assert!(rms(&run(&mut *rt, false, 512, 12_000, &[(0, MidiMsg::note_on(0, 60, 100))])) > 0.01);
    ui.set_channel(0, 9);
    assert!(rms(&run(&mut *rt, false, 512, 12_000, &[])[2_000..]) < 1e-4);
}

#[test]
fn stopping_releases_the_sequencer_and_starting_again_goes_from_the_top() {
    let (mut rt, mut ui) = setup();
    short(&mut ui, 0);
    ui.set_param(0, Param::Len, LEN_INF);
    ui.set_note(0, 2, 60);
    assert!(rms(&run(&mut *rt, true, 256, STEP_FRAMES * 4, &[])[STEP_FRAMES * 3..]) > 0.05);
    assert!(rms(&run(&mut *rt, false, 256, STEP_FRAMES, &[])[2000..]) < 1e-4);
    assert_eq!(first_sound(&run(&mut *rt, true, 256, STEP_FRAMES * 4, &[]), 0), Some(2 * STEP_FRAMES));
}

#[test]
fn the_sends_keep_sounding_after_the_note() {
    let tail = |p: Param| {
        let (mut rt, mut ui) = setup();
        short(&mut ui, 0);
        ui.set_note(0, 0, 60);
        ui.set_param(0, p, 127);
        rms(&run(&mut *rt, true, 256, STEP_FRAMES * 8, &[])[STEP_FRAMES * 3..])
    };
    let dry = tail(Param::Sprd);
    assert!(dry < 1e-4, "{dry}");
    for p in [Param::SndD, Param::SndR] {
        assert!(tail(p) > 1e-3, "{p:?}: {}", tail(p));
    }
}

#[test]
fn save_and_load_round_trips() {
    let (_rt, mut ui) = setup();
    ui.demo();
    ui.set_param(5, Param::Algo, 3);
    ui.set_mute(4, true);
    let dir = std::path::Path::new(".");
    let saved = ui.save(dir);
    let (mut rt2, mut ui2) = setup();
    ui2.load(&saved, dir).unwrap();
    assert_eq!(ui2.save(dir), saved);
    assert!(rms(&run(&mut *rt2, true, 256, STEP_FRAMES * 16, &[])) > 0.005, "lo cargado no suena");
}

#[test]
fn undo_goes_back_to_the_exact_state() {
    let (_rt, mut ui) = setup();
    let dir = std::path::Path::new(".");
    let (before, snap) = (ui.save(dir), ui.undo_snapshot().unwrap());
    assert!(!ui.undo_changed(&*snap));
    ui.demo();
    ui.set_mute(2, true);
    assert!(ui.undo_changed(&*snap) && ui.undo_cost(&*snap) > 0);
    ui.undo_restore(snap);
    assert_eq!(ui.save(dir), before);
}

#[test]
fn a_project_of_the_first_telefemme_still_plays() {
    let (mut rt, mut ui) = setup();
    let old = "[[patterns]]\npattern = 1\nlength = 16\ntrigs = [{ track = 1, step = 3 }, { track = 2, step = 9, locks = { note = 65 } }]";
    ui.load(&old.parse().unwrap(), std::path::Path::new(".")).unwrap();
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 16, &[]);
    assert_eq!(first_sound(&out, 0), Some(2 * STEP_FRAMES));
    assert!(rms(&out[8 * STEP_FRAMES..9 * STEP_FRAMES]) > 0.01);
}

#[test]
fn the_demo_sounds() {
    let (mut rt, mut ui) = setup();
    ui.demo();
    let out = run_from(&mut *rt, 0, true, 256, STEP_FRAMES, &[]);
    assert!(out.iter().any(|x| x.abs() > 0.05));
}

#[test]
fn a_track_with_its_own_voices_cuts_its_oldest_note() {
    let level = |voices: i32, notes: &[u8]| {
        let (mut rt, mut ui) = setup();
        ui.set_param(0, Param::Vcs, voices as u8);
        let input: Vec<_> = notes.iter().enumerate().map(|(i, &n)| (i * 100, MidiMsg::note_on(0, n, 100))).collect();
        rms(&run(&mut *rt, false, 512, 24_000, &input)[6_000..])
    };
    let one = level(0, &[64]);
    assert!((level(1, &[60, 64]) / one - 1.0).abs() < 0.02, "con una voz queda la última");
    assert!(level(0, &[60, 64]) > 1.2 * one && level(2, &[60, 64]) > 1.2 * one, "con dos suenan las dos");
    let three = level(2, &[55, 60, 64]) / level(0, &[60, 64]);
    assert!((three - 1.0).abs() < 0.05, "la tercera saca a la primera: {three}");
}
