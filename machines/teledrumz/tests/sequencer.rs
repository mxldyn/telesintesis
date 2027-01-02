//! Comportamiento de teledrumz manejado offline: estado armado desde la UI y
//! la mitad RT corrida bloque por bloque.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tele_core::{Machine, MidiBuffer, MidiEvent, MidiMsg, ProcessContext, Transport};
use tele_ui::MachineUi;
use teledrumz::TeledrumzUi;
use teledrumz::model::Param;

const SR: f32 = 48_000.0;
const STEP_FRAMES: usize = 6_000; // 120 BPM

fn setup() -> (Box<dyn Machine>, TeledrumzUi) {
    let (mut rt, mut ui) = teledrumz::new();
    rt.prepare(SR, 1024);
    // Sin envíos: después de cada golpe no queda nada que no sea de él.
    for pad in 0..16 {
        ui.set_param(pad, Param::SndR, 0);
        ui.set_param(pad, Param::SndD, 0);
    }
    (rt, ui)
}

fn key(ui: &mut TeledrumzUi, c: char) {
    let mods = if c.is_ascii_uppercase() { KeyModifiers::SHIFT } else { KeyModifiers::NONE };
    ui.key(KeyEvent::new(KeyCode::Char(c), mods));
}

/// Corre `total` frames (tocando o no) y devuelve el canal izquierdo.
fn run(rt: &mut dyn Machine, playing: bool, block: usize, total: usize, input: &[(usize, MidiMsg)]) -> Vec<f32> {
    run_from(rt, playing, block, 0, total, input)
}

/// Lo mismo, con el transporte en el frame `from`.
fn run_from(rt: &mut dyn Machine, playing: bool, block: usize, from: usize, total: usize, input: &[(usize, MidiMsg)]) -> Vec<f32> {
    let mut out = Vec::new();
    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let mut midi_out = MidiBuffer::default();
    let bpf = if playing { 2.0 / SR as f64 } else { 0.0 };
    while out.len() < total {
        let start = out.len();
        let n = block.min(total - start);
        let events: Vec<MidiEvent> =
            input.iter().filter(|(f, _)| (start..start + n).contains(f)).map(|&(f, msg)| MidiEvent { frame: (f - start) as u32, msg }).collect();
        let t = Transport { sample_rate: SR, tempo: 120.0, playing, beat: (from + start) as f64 * bpf, beats_per_frame: bpf };
        rt.process(&mut ProcessContext {
            audio_in: tele_core::AudioIn::NONE,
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

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn triggers_land_on_exact_frames_for_any_block_size() {
    let mut sounds = Vec::new();
    for block in [64, 100, 512, 997] {
        let (mut rt, mut ui) = setup();
        // El LFO en reposo y una onda sin ruido: se puede comparar entera.
        ui.set_trig(0, 3, true);
        let out = run(&mut *rt, true, block, STEP_FRAMES * 5, &[]);
        let at = first_sound(&out, 0).expect("no sonó");
        // El ataque arranca de cero: lo primero que se oye llega en 1 ms.
        assert!((3 * STEP_FRAMES..3 * STEP_FRAMES + 48).contains(&at), "bloque {block}: {at}");
        sounds.push((at, out));
    }
    for (at, out) in &sounds {
        assert_eq!(*at, sounds[0].0);
        let far = out.iter().zip(&sounds[0].1).fold(0.0f32, |a, (x, y)| a.max((x - y).abs()));
        assert!(far < 1e-4, "según el bloque, distinto: {far}");
    }
}

#[test]
fn a_harder_step_is_louder() {
    let (mut rt, mut ui) = setup();
    ui.set_trig(0, 0, true);
    ui.set_trig(0, 8, true);
    ui.set_lock(0, 0, Param::Vel, 60);
    ui.set_lock(0, 8, Param::Vel, 120);
    let out = run(&mut *rt, true, 256, STEP_FRAMES * 16, &[]);
    let (soft, hard) = (peak(&out[..STEP_FRAMES * 2]), peak(&out[STEP_FRAMES * 8..STEP_FRAMES * 10]));
    assert!(hard > soft * 1.4, "fuerte {hard}, suave {soft}");
}

#[test]
fn closed_hat_chokes_the_open_one() {
    let tail = |closed: bool| {
        let (mut rt, mut ui) = setup();
        ui.set_param(9, Param::S2, 110);
        ui.set_trig(9, 0, true);
        ui.set_trig(8, 1, closed);
        peak(&run(&mut *rt, true, 256, STEP_FRAMES * 4, &[])[STEP_FRAMES * 3..])
    };
    let (alone, choked) = (tail(false), tail(true));
    assert!(alone > 0.02, "el hat abierto debería seguir sonando: {alone}");
    assert!(choked < alone / 10.0, "el hat cerrado no cortó al abierto: {choked} de {alone}");
}

#[test]
fn midi_channel_10_plays_with_gm_notes_and_other_channels_do_not() {
    let (mut rt, _ui) = setup();
    let out = run(&mut *rt, false, 512, 4096, &[(1000, MidiMsg::note_on(0, 36, 127)), (1500, MidiMsg::note_on(9, 38, 100))]);
    let at = first_sound(&out, 0).expect("no sonó");
    assert!((1500..1548).contains(&at), "el canal 1 no debería sonar y el 10 sí: {at}");
}

#[test]
fn pattern_change_waits_for_the_end_of_the_pattern() {
    let (mut rt, mut ui) = setup();
    ui.select_pattern(1);
    run(&mut *rt, false, 512, 512, &[]); // detenido: cambia ya
    ui.set_trig(0, 0, true);
    ui.select_pattern(0);
    run(&mut *rt, false, 512, 512, &[]);
    // Tocando el primero, el segundo entra cuando termina (paso 17).
    run_from(&mut *rt, true, 512, 0, 512, &[]);
    ui.select_pattern(1);
    let out = run_from(&mut *rt, true, 512, 512, STEP_FRAMES * 18, &[]);
    let at = first_sound(&out, 0).expect("no cambió") + 512;
    assert!((16 * STEP_FRAMES..16 * STEP_FRAMES + 48).contains(&at), "{at}");
}

#[test]
fn muted_pad_is_silent_and_a_pad_sounds_when_stopped() {
    let (mut rt, mut ui) = setup();
    ui.set_trig(0, 0, true);
    key(&mut ui, 'm');
    assert_eq!(peak(&run(&mut *rt, true, 512, STEP_FRAMES * 2, &[])), 0.0);
    // El 1 es el pad de arriba a la izquierda.
    key(&mut ui, '1');
    assert!(peak(&run(&mut *rt, false, 512, 8192, &[])) > 0.02);
}

#[test]
fn the_crossfader_takes_the_sound_from_one_scene_to_the_other() {
    let level = |x: i32| {
        let (mut rt, mut ui) = setup();
        // La scene 2 en B deja al bombo mudo.
        ui.load_str(&format!("format = 2\nxfade = {x}\n{}", MUTE_SCENE)).unwrap();
        peak(&run(&mut *rt, true, 256, STEP_FRAMES * 2, &[]))
    };
    let (a, half, b) = (level(0), level(64), level(127));
    assert!(a > 0.3 && half < a * 0.8 && half > 0.01 && b < 1e-4, "{a} {half} {b}");
}

/// Un bombo en el primer paso; en B, la scene 2 le saca el volumen.
const MUTE_SCENE: &str = r#"
[[kits]]
kit = 1
sides = [1, 2]
[[kits.scenes]]
scene = 2
[[kits.scenes.pads]]
pad = 1
locks = { vol = 0 }
[[patterns]]
pattern = 1
[[patterns.tracks]]
pad = 1
[[patterns.tracks.trigs]]
step = 1
"#;

#[test]
fn live_hits_are_written_where_they_sounded() {
    let (mut rt, mut ui) = setup();
    ui.set_rec(true);
    run_from(&mut *rt, true, 500, 0, STEP_FRAMES * 4, &[]);
    ui.hit(2, 90, None);
    run_from(&mut *rt, true, 500, STEP_FRAMES * 4, STEP_FRAMES, &[]);
    // La UI lo escribe al mirar lo que mandó el hilo de audio.
    ui.set_rec(false);
    let saved = ui.save(std::path::Path::new("."));
    let text = toml::to_string(&saved).unwrap();
    assert!(text.contains("pad = 3") && text.contains("step = 5") && text.contains("vel = 90"), "{text}");
}

#[test]
fn save_and_load_round_trips() {
    let (_rt, mut ui) = setup();
    ui.demo();
    let dir = std::path::Path::new(".");
    let saved = ui.save(dir);
    let (mut rt2, mut ui2) = setup();
    ui2.load(&saved, dir).unwrap();
    assert_eq!(ui2.save(dir), saved);
    assert!(peak(&run(&mut *rt2, true, 256, STEP_FRAMES * 16, &[])) > 0.05, "lo cargado no suena");
}

/// Un proyecto del primer teledrumz, pista por pista, contra el nivel que
/// daba aquella versión en los dos primeros segundos.
#[test]
fn a_project_of_the_first_version_sounds_the_same() {
    const WAS: [f32; 8] = [0.45795, 0.13079, 0.14071, 0.01930, 0.03644, 0.13730, 0.16366, 0.15142];
    let all = include_str!("first-version.toml");
    let (kit, trigs) = all.split_once("[[patterns.trigs]]").unwrap();
    for (t, was) in WAS.iter().enumerate() {
        let mine = trigs.split("[[patterns.trigs]]").filter(|x| x.contains(&format!("\ntrack = {}\n", t + 1)));
        let text = mine.fold(kit.to_string(), |a, x| a + "[[patterns.trigs]]" + x);
        let (mut rt, mut ui) = teledrumz::new();
        rt.prepare(SR, 256);
        ui.load_str(&text).unwrap();
        // El de referencia son los dos canales juntos.
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        let (mut all, mut midi) = (Vec::new(), MidiBuffer::default());
        for b in 0..375 {
            let bpf = 2.0 / SR as f64;
            let tr = Transport { sample_rate: SR, tempo: 120.0, playing: true, beat: (b * 256) as f64 * bpf, beats_per_frame: bpf };
            rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &tr, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
            all.extend_from_slice(&l);
            all.extend_from_slice(&r);
        }
        let now = rms(&all);
        // El ruido nunca sale dos veces igual: un 3% de diferencia.
        assert!((now / was - 1.0).abs() < 0.03, "pista {}: {now} y era {was}", t + 1);
    }
}
