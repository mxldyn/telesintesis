//! Comportamiento de teletaur manejado offline.

use tele_core::{AudioIn, Machine, MidiBuffer, MidiEvent, MidiMsg, ProcessContext, Transport};
use tele_ui::MachineUi;
use teletaur::TeletaurUi;
use teletaur::model::*;

const SR: f32 = 48_000.0;
const STEP_FRAMES: usize = 6_000; // 120 BPM

fn setup() -> (Box<dyn Machine>, TeletaurUi) {
    let (mut rt, ui) = teletaur::new();
    rt.prepare(SR, 1024);
    (rt, ui)
}

/// Una corrida de `total` frames desde `start_frame`, con lo que entra de
/// afuera (estéreo intercalado), y el canal izquierdo de lo que sale.
struct Run<'a> {
    start: usize,
    playing: bool,
    block: usize,
    midi: &'a [(usize, MidiMsg)],
    audio: &'a [f32],
}

impl Run<'_> {
    fn go(&self, rt: &mut dyn Machine, total: usize) -> Vec<f32> {
        let mut out = Vec::new();
        let (mut l, mut r) = (vec![0.0; self.block], vec![0.0; self.block]);
        let mut midi_out = MidiBuffer::default();
        let bpf = if self.playing { 2.0 / SR as f64 } else { 0.0 };
        while out.len() < total {
            let start = out.len();
            let n = self.block.min(total - start);
            let events: Vec<MidiEvent> =
                self.midi.iter().filter(|(f, _)| (start..start + n).contains(f)).map(|&(f, msg)| MidiEvent { frame: (f - start) as u32, msg }).collect();
            let t = Transport { sample_rate: SR, tempo: 120.0, playing: self.playing, beat: (self.start + start) as f64 * bpf, beats_per_frame: bpf };
            let audio_in = if self.audio.is_empty() { AudioIn::NONE } else { AudioIn { data: &self.audio[start * 2..(start + n) * 2], channels: 2, buses: &[] } };
            rt.process(&mut ProcessContext { audio_in, transport: &t, out_l: &mut l[..n], out_r: &mut r[..n], midi_in: &events, midi_out: &mut midi_out });
            out.extend_from_slice(&l[..n]);
        }
        out
    }
}

fn run_from(rt: &mut dyn Machine, start: usize, total: usize) -> Vec<f32> {
    Run { start, playing: true, block: 480, midi: &[], audio: &[] }.go(rt, total)
}

fn run(rt: &mut dyn Machine, playing: bool, block: usize, total: usize, midi: &[(usize, MidiMsg)]) -> Vec<f32> {
    Run { start: 0, playing, block, midi, audio: &[] }.go(rt, total)
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// Cruces por cero hacia arriba por segundo (≈ frecuencia con el filtro abierto).
fn pitch(x: &[f32]) -> f32 {
    x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 * SR / x.len() as f32
}

/// Un sonido para medir: una sierra sola con el filtro abierto, que empieza y
/// corta en el acto.
fn clean(ui: &mut TeletaurUi) {
    for p in ALL_PARAMS {
        ui.set_param(p, p.default_value());
    }
    for (p, v) in [
        (Param::Freq, 127), (Param::Fenv, 64), (Param::Ktrk, 0), (Param::Reso, 0), (Param::Fdrv, 0), (Param::Fvel, 0), (Param::Wav1, 0), (Param::Vco1, 100), (Param::Vco2, 0),
        (Param::Sub, 0), (Param::Nois, 0), (Param::Ext, 0), (Param::Atk, 0), (Param::Dec, 0), (Param::Sus, 127), (Param::Rel, 0), (Param::Glid, 0), (Param::Drv, 0),
        (Param::Lpit, 0), (Param::Lflt, 0),
    ] {
        ui.set_param(p, v);
    }
}

/// Abre un proyecto de un solo pattern escrito a mano, con el sonido limpio.
fn steps(ui: &mut TeletaurUi, pattern: &str, steps: &str) {
    let text = format!("format = 2\n[[patterns]]\npattern = 1\n{pattern}\nsteps = [{steps}]\n");
    ui.load(&text.parse().unwrap(), ".".as_ref()).unwrap();
    clean(ui);
}

/// En qué pasos (de `n`) arranca algo.
fn hits(x: &[f32], n: usize) -> Vec<usize> {
    (0..n).filter(|s| rms(&x[s * STEP_FRAMES + 100..s * STEP_FRAMES + 2_000]) > 0.01).collect()
}

fn plays(n: usize, set: impl FnOnce(&mut TeletaurUi)) -> Vec<usize> {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    set(&mut ui);
    hits(&run(&mut *rt, true, 480, STEP_FRAMES * n, &[]), n)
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
fn a_project_of_the_first_teletaur_keeps_its_levels() {
    // El nivel de cada paso, medido con el motor de entonces.
    const B: &str = "[patch]\nwav1 = 127\nwav2 = 60\ntun2 = 31\nmix = 64\nktrk = 127\nfatk = 40\nfsus = 60\natk = 30\nsus = 80\nrel = 70\ndrv = 90\nfdrv = 110\nfreq = 60\n\
        [[patterns]]\npattern = 1\nlength = 12\nsteps = [{step=1},{step=3,locks={note=48,len=12}},{step=6,accent=true,locks={note=55}},{step=9,locks={note=41,len=16}}]\n";
    const D: &str = "[[patterns]]\npattern = 1\nlength = 16\nsteps = [{step=1},{step=5},{step=9},{step=13}]\n";
    let b = [0.3287, 0.0397, 0.3587, 0.2465, 0.0144, 0.4618, 0.0558, 0.001, 0.3649, 0.3174, 0.1117, 0.002, 0.3409, 0.042, 0.3619, 0.2491];
    let d = [0.2218, 0.0, 0.0, 0.0, 0.2206, 0.0, 0.0, 0.0, 0.2266, 0.0, 0.0, 0.0, 0.2179, 0.0, 0.0, 0.0];
    for (text, levels) in [(B, b), (D, d)] {
        let (mut rt, mut ui) = setup();
        ui.load(&text.parse().unwrap(), ".".as_ref()).unwrap();
        let out = run(&mut *rt, true, 256, STEP_FRAMES * 16, &[]);
        for (i, (x, was)) in out.chunks(STEP_FRAMES).zip(levels).enumerate() {
            assert!((rms(x) - was).abs() <= was * 0.03 + 1e-4, "paso {}: {} y era {was}", i + 1, rms(x));
        }
    }
}

#[test]
fn slide_ties_notes_and_glides_to_the_next_pitch() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    ui.set_param(Param::Glid, 40);
    ui.set_note(0, 45, false, true);
    ui.set_note(2, 57, false, false);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 4, &[]);
    let quiet = out[1000..STEP_FRAMES * 2 + 2000].chunks(480).map(rms).fold(f32::MAX, f32::min);
    assert!(quiet > 0.01, "la nota ligada se cortó (rms mín {quiet})");
    let end = pitch(&out[STEP_FRAMES * 2 + 2500..STEP_FRAMES * 2 + 4000]);
    assert!((end - 220.0).abs() < 35.0, "no llegó a A3: {end} Hz");
}

#[test]
fn slide_without_a_next_note_releases() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    ui.set_note(0, 45, false, true);
    ui.set_mute(false);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 15, &[]);
    // Dura a lo sumo hasta volver a empezar, y al parar se suelta.
    let tail = run(&mut *rt, false, 256, 12_000, &[]);
    assert!(rms(&out[..STEP_FRAMES / 2]) > 0.01 && rms(&tail[4_800..]) < 1e-4, "quedó colgada");
}

#[test]
fn accent_is_louder_and_its_amount_is_of_the_pattern() {
    let ratio = |accent: u8| {
        let (mut rt, mut ui) = setup();
        steps(&mut ui, &format!("accent = {accent}"), "{step=1,note=[36,90,8,0]},{step=9,accent=true,note=[36,90,8,0]}");
        let out = run(&mut *rt, true, 256, STEP_FRAMES * 16, &[]);
        rms(&out[STEP_FRAMES * 8..STEP_FRAMES * 9]) / rms(&out[..STEP_FRAMES])
    };
    let (none, full) = (ratio(0), ratio(100));
    assert!((none - 1.0).abs() < 0.05 && full > 1.15, "{none} {full}");
}

#[test]
fn midi_is_mono_and_the_priority_says_which_note_sounds() {
    // Do2 y encima uno más agudo; se suelta el segundo y después el primero.
    let heard = |priority: u8| {
        let (mut rt, mut ui) = setup();
        clean(&mut ui);
        ui.set_param(Param::Prio, priority);
        let input = [
            (100, MidiMsg::note_on(0, 60, 100)),
            (1000, MidiMsg::note_on(11, 45, 100)),
            (12_000, MidiMsg::note_on(11, 57, 100)),
            (24_000, MidiMsg::note_off(11, 57)),
            (36_000, MidiMsg::note_off(11, 45)),
        ];
        let out = run(&mut *rt, false, 512, 48_000, &input);
        assert!(out[..1000].iter().all(|v| *v == 0.0), "el canal 1 sonó");
        assert!(rms(&out[40_000..]) < 1e-4, "quedó colgada");
        [4000, 16_000, 28_000].map(|f| (pitch(&out[f..f + 8_000]) / 110.0).round() as i32)
    };
    assert_eq!([heard(0), heard(1), heard(2)], [[1, 1, 1], [1, 2, 1], [1, 2, 1]]);
}

#[test]
fn the_channel_can_be_changed_and_releases_what_it_held() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    let on = [(0, MidiMsg::note_on(11, 45, 100))];
    assert!(rms(&run(&mut *rt, false, 256, 4_800, &on)) > 0.01);
    ui.set_channel(3);
    run(&mut *rt, false, 256, 4_800, &[]);
    assert!(rms(&run(&mut *rt, false, 256, 4_800, &on)) < 1e-4, "sigue en el 12");
    assert!(rms(&run(&mut *rt, false, 256, 4_800, &[(0, MidiMsg::note_on(2, 45, 100))])) > 0.01);
}

#[test]
fn a_program_change_picks_the_pattern() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    ui.select_pattern(3);
    clean(&mut ui);
    ui.set_note(0, 45, false, false);
    ui.select_pattern(0);
    let pc = [(0, MidiMsg { data: [0xCA, 3, 0], len: 2 })];
    run(&mut *rt, false, 256, 2_048, &pc);
    assert!(rms(&run(&mut *rt, true, 256, STEP_FRAMES, &[])) > 0.01);
}

#[test]
fn what_comes_in_goes_through_the_filter_and_needs_a_note() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    for (p, v) in [(Param::Vco1, 0), (Param::Ext, 100)] {
        ui.set_param(p, v);
    }
    ui.set_audio_in(0, 1, 2);
    // Un tono de 2 kHz en las dos entradas.
    let audio: Vec<f32> = (0..24_000).flat_map(|i| [(i as f32 * 2_000.0 / SR * std::f32::consts::TAU).sin() * 0.3; 2]).collect();
    let note = [(6_000, MidiMsg::note_on(11, 45, 100))];
    let mut level = |ui: &mut TeletaurUi, cut: u8| {
        ui.set_param(Param::Freq, cut);
        let out = Run { start: 0, playing: false, block: 256, midi: &note, audio: &audio }.go(&mut *rt, 24_000);
        let end = [(0, MidiMsg::note_off(11, 45))];
        run(&mut *rt, false, 256, 12_000, &end);
        (rms(&out[..5_000]), rms(&out[10_000..]))
    };
    let (before, open) = level(&mut ui, 127);
    let (_, closed) = level(&mut ui, 30);
    assert!(before < 1e-4 && open > 0.03, "{before} {open}");
    assert!(closed < open * 0.05, "el filtro no la toca: {closed} de {open}");
}

#[test]
fn conditions_and_probability_choose_the_laps() {
    let lap = |cond: Option<u8>, prob: u8| {
        plays(64, |ui| {
            ui.set_note(4, 45, false, false);
            if let Some(c) = cond {
                ui.set_lock(4, Param::Cond, c);
            }
            ui.set_lock(4, Param::Prob, prob);
        })
    };
    assert_eq!(lap(cond_of_ratio(2, 3), 100), [20]);
    assert_eq!(lap(None, 100), [4, 20, 36, 52]);
    assert!(lap(None, 0).is_empty());
}

#[test]
fn retrig_repeats_the_note_at_its_rate() {
    // Notas de un cuarto de paso, a 1/32 (dos por paso), durante dos pasos.
    let (mut rt, mut ui) = setup();
    let rate = RETRIG_RATES.iter().position(|&r| r == 32).unwrap() + 1;
    steps(&mut ui, "", &format!("{{step=1,note=[57,100,2,0],locks={{rtrg={rate},rlen=16}}}}"));
    let out = run(&mut *rt, true, 480, STEP_FRAMES * 4, &[]);
    let on: Vec<bool> = out.chunks(300).map(|x| rms(x) > 0.01).collect();
    let starts = (0..on.len()).filter(|&i| on[i] && (i == 0 || !on[i - 1])).count();
    assert!((4..=5).contains(&starts), "{starts} notas");
}

#[test]
fn a_lock_changes_the_sound_of_its_step_only() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    for s in [0, 4, 8] {
        ui.set_note(s, 45, false, false);
    }
    ui.set_lock(4, Param::Freq, 20);
    let out = run(&mut *rt, true, 480, STEP_FRAMES * 12, &[]);
    let at = |s: usize| rms(&out[s * STEP_FRAMES + 1_000..s * STEP_FRAMES + 4_000]);
    assert!(at(4) < at(0) * 0.6 && (at(8) / at(0) - 1.0).abs() < 0.05, "{} {} {}", at(0), at(4), at(8));
}

#[test]
fn microtiming_moves_a_note_both_ways() {
    for (micro, frame) in [(12, STEP_FRAMES * 5 / 2), (-12, STEP_FRAMES * 3 / 2), (0, STEP_FRAMES * 2)] {
        let (mut rt, mut ui) = setup();
        steps(&mut ui, "", &format!("{{step=3,note=[45,100,6,{micro}]}}"));
        let out = run(&mut *rt, true, 480, STEP_FRAMES * 4, &[]);
        let onset = out.iter().position(|v| *v != 0.0).unwrap();
        assert!((frame..frame + 3).contains(&onset), "micro {micro}: {onset} y era {frame}");
    }
}

#[test]
fn a_queued_pattern_starts_when_the_current_one_ends() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    ui.set_note(0, 45, false, false);
    ui.select_pattern(1);
    clean(&mut ui);
    ui.set_note(4, 45, false, false);
    ui.select_pattern(0);
    let a = run_from(&mut *rt, 0, STEP_FRAMES * 8);
    ui.select_pattern(1);
    let b = run_from(&mut *rt, STEP_FRAMES * 8, STEP_FRAMES * 24);
    assert_eq!((hits(&a, 8), hits(&b, 24)), (vec![0], vec![12]));
}

#[test]
fn a_pattern_can_have_sixty_four_steps() {
    let (mut rt, mut ui) = setup();
    steps(&mut ui, "length = 64", "{step=1,note=[45,100,6,0]},{step=64,note=[45,100,6,0]}");
    let out = run(&mut *rt, true, 480, STEP_FRAMES * 66, &[]);
    assert_eq!(hits(&out, 66), [0, 63, 64]);
}

#[test]
fn the_sound_does_not_depend_on_the_block_size() {
    let render = |block: usize| {
        let (mut rt, mut ui) = setup();
        ui.demo();
        run(&mut *rt, true, block, STEP_FRAMES * 16, &[])
    };
    let (a, b) = (render(64), render(997));
    let off = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
    assert!(off < 2e-2, "difieren en {off}");
}

#[test]
fn stopping_releases_and_starting_again_goes_from_the_top() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    ui.set_note(0, 45, false, false);
    assert_eq!(hits(&run_from(&mut *rt, 0, STEP_FRAMES * 6), 6), [0]);
    let quiet = run(&mut *rt, false, 480, 12_000, &[]);
    assert!(rms(&quiet[2_000..]) < 1e-4);
    assert_eq!(hits(&run_from(&mut *rt, 0, STEP_FRAMES * 6), 6), [0]);
}

#[test]
fn the_tuning_of_the_project_moves_every_note() {
    let (mut rt, mut ui) = setup();
    clean(&mut ui);
    rt.tuning(432.0);
    let out = run(&mut *rt, false, 256, 96_000, &[(0, MidiMsg::note_on(11, 69, 100))]);
    let hz = pitch(&out);
    assert!((hz - 432.0).abs() < 1.5, "{hz}");
}

#[test]
fn save_and_load_round_trips() {
    let (_rt, mut ui) = setup();
    ui.demo();
    ui.set_param(Param::Reso, 100);
    ui.set_channel(5);
    ui.set_input(1, 2);
    let dir = std::path::Path::new(".");
    let saved = ui.save(dir);
    let (mut rt2, mut ui2) = setup();
    ui2.load(&saved, dir).unwrap();
    assert_eq!((ui2.value(Param::Reso), ui2.audio_ins()), (100, vec![(1, 2)]));
    assert_eq!(ui2.save(dir), saved);
    assert!(rms(&run(&mut *rt2, true, 256, STEP_FRAMES * 16, &[])) > 0.01, "lo cargado no suena");
}

#[test]
fn undo_goes_back_to_the_exact_state() {
    let (_rt, mut ui) = setup();
    ui.demo();
    let dir = std::path::Path::new(".");
    let (was, snap) = (ui.save(dir), ui.undo_snapshot().unwrap());
    assert!(!ui.undo_changed(&*snap));
    ui.set_note(1, 40, true, true);
    ui.set_param(Param::Freq, 99);
    assert!(ui.undo_changed(&*snap));
    ui.undo_restore(snap);
    assert_eq!(ui.save(dir), was);
}
