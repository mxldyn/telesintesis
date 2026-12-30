//! Comportamiento del secuenciador manejado offline: se arma el estado desde la
//! UI (como lo haría el usuario) y se corre la mitad RT bloque por bloque.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::Path;
use tele_core::{Machine, MidiBuffer, MidiEvent, MidiMsg, ProcessContext, Transport};
use tele_dsp::sample::builtin;
use tele_ui::MachineUi;
use teletrack::TeletrackUi;

const SR: f32 = 48_000.0;
const STEP_FRAMES: usize = 6_000; // 120 BPM, semicorchea = 0.125 s
const KICK_FRAMES: usize = (0.45 * SR) as usize;

fn key(ui: &mut TeletrackUi, c: char) {
    let mods = if c.is_ascii_uppercase() { KeyModifiers::SHIFT } else { KeyModifiers::NONE };
    ui.key(KeyEvent::new(KeyCode::Char(c), mods));
}

fn key_code(ui: &mut TeletrackUi, code: KeyCode) {
    ui.key(KeyEvent::from(code));
}

/// Kick en la pista 1 con los trigs dados (pattern actual).
fn plugins() -> std::sync::Arc<teleplug::Registry> {
    let mut reg = teleplug::Registry::default();
    tele_fx::register(&mut reg);
    std::sync::Arc::new(reg)
}

fn setup(trigs: &[usize]) -> (Box<dyn Machine>, TeletrackUi) {
    let (mut rt, mut ui) = teletrack::new(plugins());
    ui.audio_ready(SR, 512);
    let slot = ui.add_to_pool("builtin:kick", builtin::kick()).unwrap();
    ui.assign(0, slot);
    for &s in trigs {
        ui.set_trig(0, s, true);
    }
    rt.prepare(SR, 512);
    (rt, ui)
}

struct Runner {
    beat: f64,
    playing: bool,
    /// BPM del transporte (cambia entre una corrida y otra).
    tempo: f64,
    /// MIDI que salió, con frame absoluto.
    midi: Vec<(usize, MidiMsg)>,
}

impl Runner {
    fn new() -> Self {
        Self { beat: 0.0, playing: true, tempo: 120.0, midi: Vec::new() }
    }

    /// Corre `total` frames en bloques de `block` y devuelve el canal izquierdo.
    fn run(&mut self, rt: &mut dyn Machine, block: usize, total: usize) -> Vec<f32> {
        self.run_with(rt, block, total, &[])
    }

    /// Igual, inyectando MIDI de entrada en frames absolutos (desde este llamado).
    fn run_with(&mut self, rt: &mut dyn Machine, block: usize, total: usize, input: &[(usize, MidiMsg)]) -> Vec<f32> {
        let mut out = Vec::with_capacity(total);
        let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
        let mut midi_out = MidiBuffer::default();
        let bpf = if self.playing { self.tempo / 60.0 / SR as f64 } else { 0.0 };
        while out.len() < total {
            let start = out.len();
            let n = block.min(total - start);
            let events: Vec<MidiEvent> = input
                .iter()
                .filter(|(f, _)| (start..start + n).contains(f))
                .map(|&(f, msg)| MidiEvent { frame: (f - start) as u32, msg })
                .collect();
            let t = Transport { sample_rate: SR, tempo: self.tempo, playing: self.playing, beat: self.beat, beats_per_frame: bpf };
            midi_out.clear();
            rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE,
                transport: &t,
                out_l: &mut l[..n],
                out_r: &mut r[..n],
                midi_in: &events,
                midi_out: &mut midi_out,
            });
            // Como el motor: lo que sale de la máquina se ordena por frame.
            midi_out.sort();
            self.midi.extend(midi_out.as_slice().iter().map(|e| (start + e.frame as usize, e.msg)));
            out.extend_from_slice(&l[..n]);
            self.beat += bpf * n as f64;
        }
        out
    }
}

fn first_sound(buf: &[f32], from: usize) -> Option<usize> {
    buf[from..].iter().position(|x| x.abs() > 1e-6).map(|p| p + from)
}

fn silent(buf: &[f32]) -> bool {
    buf.iter().all(|x| x.abs() < 1e-6)
}

#[test]
fn retriggering_restarts_the_pattern_on_the_spot() {
    // Un trig al principio de 16 pasos: sin hacer nada, el próximo suena en el paso 17.
    let (mut rt, mut ui) = setup(&[0]);
    let mut run = Runner::new();
    let out = run.run(&mut *rt, 333, STEP_FRAMES * 8);
    assert_eq!(first_sound(&out, 0), Some(0));
    assert!(silent(&out[KICK_FRAMES + 64..]));
    ui.retrigger();
    let out = run.run(&mut *rt, 333, STEP_FRAMES * 4);
    assert_eq!(first_sound(&out, 0), Some(0), "el paso 1 vuelve a sonar enseguida");
    // Y sigue contando desde ahí: el trig siguiente tarda un pattern entero.
    let out = run.run(&mut *rt, 333, STEP_FRAMES * 11);
    assert!(silent(&out));
    let out = run.run(&mut *rt, 333, STEP_FRAMES * 2);
    assert_eq!(first_sound(&out, 0), Some(STEP_FRAMES));
}

#[test]
fn retrig_waits_for_the_mark_of_its_retrig_quant() {
    use teletrack::model::QUANT_STEPS;
    // RETRIG QUANT 4 (pasos): apretado en el paso 6 (ya terminó el golpe del
    // paso 1), el pattern vuelve a empezar recién en el paso 9.
    let (mut rt, mut ui) = setup(&[0]);
    let q = QUANT_STEPS.iter().position(|&n| n == 4).unwrap() as u8 + 2;
    ui.set_retrig_quant(0, q);
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 5 + 1_000);
    ui.retrigger();
    let out = run.run(&mut *rt, 333, STEP_FRAMES * 6);
    assert_eq!(first_sound(&out, 0), Some(STEP_FRAMES * 8 - (STEP_FRAMES * 5 + 1_000)), "en la marca de 4 pasos");
    // Con FREE, enseguida (en el próximo tick).
    let (mut rt, mut ui) = setup(&[0]);
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 5 + 1_000);
    ui.retrigger();
    let out = run.run(&mut *rt, 333, STEP_FRAMES * 2);
    assert!(first_sound(&out, 0).is_some_and(|f| f < 1_000), "{:?}", first_sound(&out, 0));
}

#[test]
fn triggers_land_on_exact_frames_for_any_block_size() {
    for block in [64, 333, 512] {
        let (mut rt, _ui) = setup(&[0, 4]);
        let out = Runner::new().run(&mut *rt, block, STEP_FRAMES * 6);
        assert_eq!(first_sound(&out, 0), Some(0), "bloque {block}: paso 1 no arrancó en el frame 0");
        assert!(silent(&out[KICK_FRAMES + 64..STEP_FRAMES * 4]), "bloque {block}: ruido entre pasos");
        assert_eq!(first_sound(&out, KICK_FRAMES + 64), Some(STEP_FRAMES * 4), "bloque {block}: paso 5 corrido");
    }
}

#[test]
fn muted_track_is_silent() {
    let (mut rt, mut ui) = setup(&[0, 4]);
    key(&mut ui, 'm');
    assert!(silent(&Runner::new().run(&mut *rt, 256, STEP_FRAMES * 8)));
}

#[test]
fn a_muted_audio_track_keeps_playing_underneath_and_unmuting_picks_up_where_it_is() {
    // Un sample largo (1,5 s) que sube de a poco: el nivel dice por dónde va.
    let render = |mute: bool| {
        let (mut rt, mut ui) = teletrack::new(plugins());
        ui.audio_ready(SR, 512);
        let n = (1.5 * SR) as usize;
        let ramp = tele_dsp::sample::Sample::from_mono("ramp", SR, (0..n).map(|i| 0.1 + 0.8 * i as f32 / n as f32).collect());
        let slot = ui.add_to_pool("ramp", ramp).unwrap();
        ui.assign(0, slot);
        ui.set_trig(0, 0, true);
        rt.prepare(SR, 512);
        let mut run = Runner::new();
        let mut out = run.run(&mut *rt, 256, STEP_FRAMES * 2);
        if mute {
            key(&mut ui, 'm');
        }
        let muted = run.run(&mut *rt, 256, STEP_FRAMES * 2);
        if mute {
            key(&mut ui, 'm');
        }
        out.extend(muted);
        out.extend(run.run(&mut *rt, 256, STEP_FRAMES * 2));
        out
    };
    let (plain, muted) = (render(false), render(true));
    // En mute no se oye (pasado el fundido corto)...
    let w = &muted[STEP_FRAMES * 2 + 4_000..STEP_FRAMES * 4];
    assert!(silent(w), "en mute no se oye: {:?} {:?}", w.iter().position(|x| x.abs() > 1e-6), w.iter().fold(0.0_f32, |m, x| m.max(x.abs())));
    // ...y al desmutear sigue por donde iba, como si nunca se hubiera muteado.
    let end = STEP_FRAMES * 6;
    for i in (STEP_FRAMES * 4 + 4_000..end).step_by(500) {
        assert!((plain[i] - muted[i]).abs() < 1e-3, "frame {i}: {} {}", plain[i], muted[i]);
    }
    assert!(muted[end - 1].abs() > 0.1, "sigue sonando: {}", muted[end - 1]);
}

#[test]
fn stop_cuts_the_sample_that_is_playing_on_the_track() {
    let (mut rt, mut ui) = teletrack::new(plugins());
    ui.audio_ready(SR, 512);
    let n = (1.5 * SR) as usize;
    let tone = tele_dsp::sample::Sample::from_mono("tone", SR, (0..n).map(|i| (i as f32 * 0.05).sin() * 0.5).collect());
    let slot = ui.add_to_pool("tone", tone).unwrap();
    ui.assign(0, slot);
    ui.set_trig(0, 0, true);
    rt.prepare(SR, 512);
    let mut run = Runner::new();
    assert!(!silent(&run.run(&mut *rt, 256, STEP_FRAMES)), "suena");
    ui.stop_track(0);
    let out = run.run(&mut *rt, 256, STEP_FRAMES * 2);
    assert!(silent(&out[2_000..]), "cortado: {:?}", first_sound(&out, 2_000));
}

#[test]
fn volume_plock_silences_only_its_step() {
    let (mut rt, mut ui) = setup(&[0, 4]);
    // Shift+T enfoca el paso 5; AMP es la página 2, VOL el sexto parámetro.
    key(&mut ui, 'T');
    key_code(&mut ui, KeyCode::Tab);
    for _ in 0..5 {
        key_code(&mut ui, KeyCode::Right);
    }
    for _ in 0..20 {
        key_code(&mut ui, KeyCode::PageDown);
    }
    let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 16);
    assert_eq!(first_sound(&out, 0), Some(0), "el paso 1 (sin lock) tiene que sonar");
    assert!(silent(&out[STEP_FRAMES * 4 + 2_000..STEP_FRAMES * 4 + KICK_FRAMES]), "el paso 5 lockeado a VOL 0 suena");
}

#[test]
fn queued_pattern_switches_at_pattern_end() {
    let (mut rt, mut ui) = setup(&[0]);
    let mut run = Runner::new();
    run.run(&mut *rt, 512, STEP_FRAMES * 2); // tocando el pattern 1
    // Pattern 2 vacío, encolado con p + w.
    key(&mut ui, 'p');
    key(&mut ui, 'w');
    let rest = run.run(&mut *rt, 512, STEP_FRAMES * 30);
    // El pattern 1 completa su vuelta: el siguiente paso 1 ya es del pattern 2, vacío.
    let second_loop = STEP_FRAMES * 16 - STEP_FRAMES * 2;
    assert!(silent(&rest[second_loop..]), "el pattern 2 está vacío pero sigue sonando el 1");
    assert!(silent(&rest[KICK_FRAMES..second_loop]), "cambió antes de terminar el pattern");
}

#[test]
fn pattern_length_wraps_early() {
    let (mut rt, mut ui) = setup(&[0]);
    key(&mut ui, 'l');
    key(&mut ui, 'i'); // largo 8
    let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 12);
    assert_eq!(first_sound(&out, KICK_FRAMES + 64), Some(STEP_FRAMES * 8));
}

#[test]
fn project_survives_save_and_load() {
    let (_rt, mut ui) = setup(&[0, 6]);
    key(&mut ui, 'U'); // p-lock en el paso 7
    key_code(&mut ui, KeyCode::Right); // PTCH
    key_code(&mut ui, KeyCode::Up);
    let saved = ui.save(Path::new("."));

    let (_rt2, mut ui2) = teletrack::new(plugins());
    ui2.load(&saved, Path::new(".")).unwrap();
    assert_eq!(ui2.save(Path::new(".")), saved);
    assert_eq!(ui2.pool_len(), 1);
    let text = toml::to_string(&saved).unwrap();
    assert!(text.contains("ptch = 65"), "{text}");
}

#[test]
fn crossfader_morphs_between_scenes() {
    // Scene B (2) con VOL 0 en la pista 1; el crossfader decide si suena.
    let (mut rt, mut ui) = setup(&[0, 4, 8, 12]);
    key(&mut ui, 'X'); // editar scene B
    key_code(&mut ui, KeyCode::Tab); // AMP
    for _ in 0..5 {
        key_code(&mut ui, KeyCode::Right); // VOL
    }
    for _ in 0..20 {
        key_code(&mut ui, KeyCode::PageDown);
    }
    key_code(&mut ui, KeyCode::Esc);

    let mut run = Runner::new();
    let at_a = run.run(&mut *rt, 512, STEP_FRAMES * 4);
    assert!(!silent(&at_a), "con el crossfader en A tiene que sonar");

    key(&mut ui, '>'); // crossfader a B
    let at_b = run.run(&mut *rt, 512, STEP_FRAMES * 8);
    assert!(silent(&at_b[STEP_FRAMES..]), "con el crossfader en B (VOL 0) no tiene que sonar");

    // A mitad de camino: suena, pero más bajo que en A.
    ui.midi_cc(0, teletrack::CC_XFADE, 64);
    let mid = run.run(&mut *rt, 512, STEP_FRAMES * 4);
    let peak = |b: &[f32]| b.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(peak(&mid) > 0.1 && peak(&mid) < peak(&at_a) * 0.7, "mitad: {} vs A: {}", peak(&mid), peak(&at_a));
}

#[test]
fn midi_track_sends_notes_with_note_off() {
    let (mut rt, mut ui) = setup(&[]);
    key(&mut ui, 'n'); // pistas MIDI: M1, canal 1
    key(&mut ui, 'q'); // paso 1
    key(&mut ui, 't'); // paso 5
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 8);
    // LEN 6 = seis ticks = un paso.
    assert_eq!(
        notes(&run),
        [(0, 0x90, 60), (STEP_FRAMES, 0x80, 60), (STEP_FRAMES * 4, 0x90, 60), (STEP_FRAMES * 5, 0x80, 60)],
        "{:?}",
        run.midi
    );
    // Los CC salen una sola vez (sólo cuando cambian).
    assert_eq!(run.midi.iter().filter(|(_, m)| m.kind() == 0xB0).count(), 2);
}

#[test]
fn stopping_releases_held_midi_notes() {
    let (mut rt, mut ui) = setup(&[]);
    key(&mut ui, 'n');
    key_code(&mut ui, KeyCode::Right);
    key_code(&mut ui, KeyCode::Right); // LEN
    key_code(&mut ui, KeyCode::PageUp); // nota larga
    key(&mut ui, 'q');
    let mut run = Runner::new();
    run.run(&mut *rt, 512, 1000);
    run.playing = false;
    run.run(&mut *rt, 512, 512);
    let last = run.midi.last().unwrap().1;
    assert_eq!((last.kind(), last.data[1]), (0x80, 60), "{:?}", run.midi);
}

#[test]
fn a_note_played_by_hand_sounds_until_released() {
    let (mut rt, mut ui) = setup(&[]);
    let mut run = Runner::new();
    run.playing = false;
    ui.play_note(0, Some(72));
    run.run(&mut *rt, 512, 48_000 * 3);
    assert_eq!(notes(&run), [(0, 0x90, 72)], "sigue sonando");
    // Como un trig, manda antes los CC de la pista.
    assert_eq!(run.midi.iter().filter(|(_, m)| m.kind() == 0xB0).count(), 2);
    // Otra tecla suelta la anterior; soltar manda el note off.
    ui.play_note(0, Some(74));
    run.run(&mut *rt, 512, 512);
    ui.play_note(0, None);
    run.run(&mut *rt, 512, 512);
    let got: Vec<(u8, u8)> = notes(&run).into_iter().map(|(_, kind, note)| (kind, note)).collect();
    assert_eq!(got, [(0x90, 72), (0x80, 72), (0x90, 74), (0x80, 74)]);
}

/// Notas que salieron: frame, tipo (0x90 o 0x80) y nota.
fn notes(run: &Runner) -> Vec<(usize, u8, u8)> {
    run.midi.iter().filter(|(_, m)| m.kind() & 0xE0 == 0x80).map(|&(f, m)| (f, m.kind(), m.data[1])).collect()
}

/// M1 lista para probar: la mitad RT, la UI y la pista (8) con trigs en `steps`.
fn midi_setup(steps: &[usize]) -> (Box<dyn Machine>, TeletrackUi) {
    let (rt, mut ui) = setup(&[]);
    for &s in steps {
        ui.set_trig(8, s, true);
    }
    (rt, ui)
}

#[test]
fn a_midi_trig_plays_its_chord_transposed_and_brought_into_the_scale() {
    use teletrack::model::Param;
    let (mut rt, mut ui) = midi_setup(&[0]);
    ui.set_param(8, Param::Not2, 64 + 4);
    ui.set_param(8, Param::Not3, 64 + 7);
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 2);
    // Las tres notas a la vez, y las tres se sueltan con LEN (0.75 pasos).
    assert_eq!(notes(&run), [(0, 0x90, 60), (0, 0x90, 64), (0, 0x90, 67), (STEP_FRAMES, 0x80, 60), (STEP_FRAMES, 0x80, 64), (STEP_FRAMES, 0x80, 67)]);

    // TRAN +1 las sube un semitono; en Do mayor, C#, F y G# no están todas:
    // C# baja a C, F queda y G# baja a G.
    let (mut rt, mut ui) = midi_setup(&[0]);
    for (p, v) in [(Param::Not2, 64 + 4), (Param::Not3, 64 + 7), (Param::Tran, 64 + 1), (Param::Key, 1), (Param::Scal, 0)] {
        ui.set_param(8, p, v);
    }
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES);
    let on: Vec<u8> = notes(&run).into_iter().filter(|n| n.1 == 0x90).map(|n| n.2).collect();
    assert_eq!(on, [60, 65, 67]);

    // Con LEN al máximo, la nota dura hasta el trig que sigue.
    let (mut rt, mut ui) = midi_setup(&[0, 8]);
    ui.set_param(8, Param::MLen, 127);
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 9);
    assert_eq!(notes(&run), [(0, 0x90, 60), (STEP_FRAMES * 8, 0x80, 60), (STEP_FRAMES * 8, 0x90, 60)]);
}

#[test]
fn the_arpeggiator_walks_the_chord_while_the_note_of_the_trig_lasts() {
    use teletrack::model::{ARP_CYCLE, ARP_DOWN, ARP_SHUFFLE, ARP_TRUE, ARP_UP, Param};
    // Acorde C4 G4 E4 (en ese orden), una nota del arpegio por paso, y la
    // nota del trig dura `len` pasos.
    let arp = |mode: u8, range: u8, len: usize| {
        let (mut rt, mut ui) = midi_setup(&[0]);
        let set = [
            (Param::Not2, 64 + 7),
            (Param::Not3, 64 + 4),
            (Param::MLen, len as u8 * 6),
            (Param::ArpNlen, 3),
            (Param::Arp, 1),
            (Param::ArpMode, mode),
            (Param::ArpRnge, range),
        ];
        for (p, v) in set {
            ui.set_param(8, p, v);
        }
        let mut run = Runner::new();
        run.run(&mut *rt, 333, STEP_FRAMES * 16);
        notes(&run)
    };
    let pitches = |all: &[(usize, u8, u8)]| all.iter().filter(|n| n.1 == 0x90).map(|n| n.2).collect::<Vec<_>>();
    // Hacia arriba: una por paso, cada una dura NLEN (3 ticks, medio paso), y
    // al terminar la nota del trig (4 pasos) no sale ninguna más.
    let up = arp(ARP_UP, 1, 4);
    let step = |i: usize| STEP_FRAMES * i;
    assert_eq!(
        up,
        [
            (0, 0x90, 60),
            (3000, 0x80, 60),
            (step(1), 0x90, 64),
            (step(1) + 3000, 0x80, 64),
            (step(2), 0x90, 67),
            (step(2) + 3000, 0x80, 67),
            (step(3), 0x90, 60),
            (step(3) + 3000, 0x80, 60),
        ]
    );
    assert_eq!(pitches(&arp(ARP_TRUE, 1, 4)), [60, 67, 64, 60], "como se cargaron");
    assert_eq!(pitches(&arp(ARP_DOWN, 1, 4)), [67, 64, 60, 67]);
    assert_eq!(pitches(&arp(ARP_CYCLE, 1, 6)), [60, 64, 67, 64, 60, 64], "sube y baja sin repetir las puntas");
    // Dos octavas: después de cada vuelta sube una, y vuelve a empezar.
    assert_eq!(pitches(&arp(ARP_UP, 2, 8)), [60, 64, 67, 72, 76, 79, 60, 64]);
    // Mezcladas: cada vuelta tiene las tres, en algún orden.
    let shuffled = pitches(&arp(ARP_SHUFFLE, 1, 6));
    for lap in shuffled.chunks(3) {
        let mut lap = lap.to_vec();
        lap.sort_unstable();
        assert_eq!(lap, [60, 64, 67], "{shuffled:?}");
    }
}

#[test]
fn the_arp_speed_knob_is_heard_at_once_unless_the_trig_that_sounds_locks_it() {
    use teletrack::model::Param;
    // Un trig en el paso 1 con la nota sostenida hasta el trig siguiente:
    // el arpegio corre toda la vuelta. Cada cuántos frames sale una nota,
    // antes y después de mover SPD de 6 a 12 ticks con el arpegio andando.
    let gaps = |lock: Option<u8>| {
        let (mut rt, mut ui) = midi_setup(&[0]);
        for (p, v) in [(Param::MLen, 127), (Param::Arp, 1), (Param::ArpNlen, 2)] {
            ui.set_param(8, p, v);
        }
        if let Some(v) = lock {
            ui.set_lock(8, 0, Param::ArpSpd, v);
        }
        // Cada corrida cuenta sus frames desde cero.
        let mut run = Runner::new();
        let mut gap = |rt: &mut dyn Machine| {
            run.midi.clear();
            run.run(rt, 333, STEP_FRAMES * 8);
            let ons: Vec<usize> = notes(&run).iter().filter(|n| n.1 == 0x90).map(|n| n.0).collect();
            ons.iter().zip(&ons[1..]).skip(1).map(|(a, b)| b - a).max()
        };
        let before = gap(&mut *rt);
        ui.set_param(8, Param::ArpSpd, 12);
        (before, gap(&mut *rt))
    };
    // Sin lock, la perilla manda: de una nota por paso a una cada dos.
    assert_eq!(gaps(None), (Some(STEP_FRAMES), Some(STEP_FRAMES * 2)));
    // Con SPD lockeado en el trig que suena, vale el lock (11 ticks) y la
    // perilla no se oye.
    let locked = STEP_FRAMES * 11 / 6;
    assert_eq!(gaps(Some(11)), (Some(locked), Some(locked)));
}

#[test]
fn the_arp_sequence_shifts_or_silences_each_of_its_notes() {
    use teletrack::model::Param;
    let (mut rt, mut ui) = midi_setup(&[0]);
    for (p, v) in [(Param::MLen, 8 * 6), (Param::Arp, 1), (Param::ArpSpd, 3), (Param::ArpNlen, 2), (Param::ArpLen, 4)] {
        ui.set_param(8, p, v);
    }
    // Cuatro pasos: la nota, una octava arriba, silencio y una quinta.
    ui.set_arp_sequence(8, &[Some(0), Some(12), None, Some(7)]);
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 4);
    // SPD 3 = dos notas por paso del secuenciador (fusas).
    let half = STEP_FRAMES / 2;
    let on: Vec<(usize, u8)> = notes(&run).into_iter().filter(|n| n.1 == 0x90).map(|n| (n.0, n.2)).collect();
    assert_eq!(on, [(0, 60), (half, 72), (half * 3, 67), (half * 4, 60), (half * 5, 72), (half * 7, 67)]);

    // La escala también alcanza a lo que corre la secuencia: en Do menor,
    // +4 (E) baja a D#.
    let (mut rt, mut ui) = midi_setup(&[0]);
    for (p, v) in [(Param::Arp, 1), (Param::ArpLen, 2), (Param::Key, 1), (Param::Scal, 1), (Param::MLen, 12)] {
        ui.set_param(8, p, v);
    }
    ui.set_arp_sequence(8, &[Some(0), Some(4)]);
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 3);
    let on: Vec<u8> = notes(&run).into_iter().filter(|n| n.1 == 0x90).map(|n| n.2).collect();
    assert_eq!(on, [60, 63]);
}

#[test]
fn legato_releases_the_old_note_after_the_new_one() {
    use teletrack::model::Param;
    // Dos trigs seguidos, el segundo con otra nota; cada uno dura dos pasos.
    let run_with = |legato: u8, arp: bool| {
        let (mut rt, mut ui) = midi_setup(&[0, 1]);
        ui.set_lock(8, 1, Param::Note, 62);
        ui.set_param(8, Param::MLen, 12);
        ui.set_param(8, Param::Leg, legato);
        if arp {
            // Una nota del arpegio por paso, que dura el paso entero.
            ui.set_trig(8, 1, false);
            for (p, v) in [(Param::Arp, 1), (Param::ArpNlen, 6), (Param::Not2, 64 + 2)] {
                ui.set_param(8, p, v);
            }
        }
        let mut run = Runner::new();
        run.run(&mut *rt, 333, STEP_FRAMES * 2 - 100);
        notes(&run)
    };
    let at = STEP_FRAMES;
    assert_eq!(run_with(0, false), [(0, 0x90, 60), (at, 0x80, 60), (at, 0x90, 62)], "sin legato, primero se suelta");
    assert_eq!(run_with(1, false), [(0, 0x90, 60), (at, 0x90, 62), (at, 0x80, 60)], "con legato, primero ataca la nueva");
    // Lo mismo entre las notas de un arpegio que se tocan.
    assert_eq!(run_with(0, true), [(0, 0x90, 60), (at, 0x80, 60), (at, 0x90, 62)]);
    assert_eq!(run_with(1, true), [(0, 0x90, 60), (at, 0x90, 62), (at, 0x80, 60)]);
}

#[test]
fn bank_and_program_go_out_when_set_and_again_with_another_part() {
    use teletrack::model::Param;
    // Cambios de banco (CC 0 y 32) y de programa que salieron, byte a byte.
    let programs = |run: &Runner| -> Vec<Vec<u8>> {
        run.midi
            .iter()
            .filter(|(_, m)| m.kind() == 0xC0 || (m.kind() == 0xB0 && matches!(m.data[1], 0 | 32)))
            .map(|(_, m)| m.bytes().to_vec())
            .collect()
    };
    let (mut rt, mut ui) = midi_setup(&[0]);
    let mut run = Runner::new();
    run.playing = false;
    run.run(&mut *rt, 256, 512);
    assert!(programs(&run).is_empty(), "de fábrica no se manda ninguno");
    // PROG 5 (en pantalla, como en el OT: de 0 a 127) sale al ponerlo, por
    // el canal de la pista, y una sola vez.
    ui.set_param(8, Param::Prog, 6);
    run.run(&mut *rt, 256, 1024);
    assert_eq!(programs(&run), [vec![0xC0, 5]]);
    // El banco sale con sus dos mitades y arrastra al programa, que es
    // quien lo hace valer.
    run.midi.clear();
    ui.set_param(8, Param::Bank, 3);
    ui.set_param(8, Param::Sbnk, 1);
    run.run(&mut *rt, 256, 512);
    assert_eq!(programs(&run), [vec![0xB0, 0, 2], vec![0xB0, 32, 0], vec![0xC0, 5]]);
    // Otro canal: todo de nuevo, por el nuevo.
    run.midi.clear();
    ui.set_param(8, Param::Chan, 3);
    run.run(&mut *rt, 256, 512);
    assert_eq!(programs(&run), [vec![0xB2, 0, 2], vec![0xB2, 32, 0], vec![0xC2, 5]]);
    // Un pattern con otra part manda el programa de esa part antes de su
    // primera nota; y al volver, el de la primera otra vez.
    run.midi.clear();
    ui.select_pattern(1);
    run.run(&mut *rt, 256, 256);
    ui.set_trig(8, 0, true);
    key(&mut ui, 'o');
    key(&mut ui, '2');
    ui.set_param(8, Param::Prog, 10);
    run.run(&mut *rt, 256, 256);
    assert_eq!(programs(&run), [vec![0xC0, 9]], "la part 2 sale por el canal 1, con su programa");
    run.midi.clear();
    ui.select_pattern(0);
    run.run(&mut *rt, 256, 256);
    assert_eq!(programs(&run), [vec![0xB2, 0, 2], vec![0xB2, 32, 0], vec![0xC2, 5]]);
    // Un p-lock de PROG lo cambia en su paso, antes de la nota.
    run.midi.clear();
    ui.set_lock(8, 0, Param::Prog, 21);
    run.playing = true;
    run.run(&mut *rt, 256, 256);
    let at = |kind: u8| run.midi.iter().position(|(_, m)| m.kind() == kind).unwrap();
    // Al arrancar sale el de la part; después el del lock, antes de la nota.
    assert_eq!(programs(&run), [vec![0xB2, 0, 2], vec![0xB2, 32, 0], vec![0xC2, 5], vec![0xC2, 20]]);
    assert!(at(0xC0) < at(0x90), "{:?}", run.midi);
}

#[test]
fn an_arpeggio_played_by_hand_keeps_the_tempo_with_the_transport_stopped() {
    use teletrack::model::Param;
    let (mut rt, mut ui) = midi_setup(&[]);
    ui.set_param(8, Param::Arp, 1);
    ui.set_param(8, Param::Not2, 64 + 7);
    let mut run = Runner::new();
    run.playing = false;
    // La tecla (D4) hace de NOTE: el acorde va con ella. Una nota cada
    // semicorchea (SPD 6) a 120 BPM = 6000 frames.
    ui.play_note(0, Some(62));
    run.run(&mut *rt, 256, STEP_FRAMES * 3 + 512);
    let on: Vec<(usize, u8)> = notes(&run).into_iter().filter(|n| n.1 == 0x90).map(|n| (n.0, n.2)).collect();
    assert_eq!(on.iter().map(|n| n.1).collect::<Vec<_>>(), [62, 69, 62, 69]);
    for (i, &(frame, _)) in on.iter().enumerate() {
        assert!(frame.abs_diff(STEP_FRAMES * i) <= 2, "{on:?}");
    }
    // Al soltar la tecla se corta, y no sale ninguna más.
    ui.play_note(0, None);
    run.run(&mut *rt, 256, STEP_FRAMES * 2);
    let all = notes(&run);
    assert_eq!(all.iter().filter(|n| n.1 == 0x90).count(), 4);
    assert_eq!(all.iter().filter(|n| n.1 == 0x80).count(), 4, "{all:?}");
    // Apagar el arpegiador con uno en marcha también lo corta.
    run.midi.clear();
    ui.play_note(0, Some(62));
    run.run(&mut *rt, 256, STEP_FRAMES + 512);
    ui.set_param(8, Param::Arp, 0);
    run.run(&mut *rt, 256, STEP_FRAMES * 3);
    let all = notes(&run);
    assert_eq!((all.len(), all.last().map(|n| n.1)), (4, Some(0x80)), "{all:?}");
}

#[test]
fn incoming_note_triggers_audio_track_at_its_frame() {
    let (mut rt, _ui) = setup(&[]);
    let mut run = Runner::new();
    run.playing = false;
    let out = run.run_with(&mut *rt, 512, 4096, &[(1000, MidiMsg::note_on(0, 60, 127))]);
    assert!(silent(&out[..1000]));
    assert_eq!(first_sound(&out, 0), Some(1000));
}

/// Pasa a otro pattern con el transporte detenido (el cambio es inmediato).
fn goto(rt: &mut dyn Machine, ui: &mut TeletrackUi, id: usize) {
    ui.select_pattern(id);
    let mut run = Runner::new();
    run.playing = false;
    run.run(rt, 64, 64);
}

#[test]
fn each_track_has_its_own_length_and_speed() {
    // Largo 8: el paso 1 vuelve a sonar a los 8 pasos.
    let (mut rt, mut ui) = setup(&[0]);
    ui.set_track_scale(0, 8, 4);
    let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 10);
    assert_eq!(first_sound(&out, KICK_FRAMES + 64), Some(STEP_FRAMES * 8));

    // Al doble de velocidad, el paso 9 cae en la segunda negra.
    let (mut rt, mut ui) = setup(&[8]);
    ui.set_track_scale(0, 16, 6);
    let out = Runner::new().run(&mut *rt, 333, STEP_FRAMES * 6);
    assert_eq!(first_sound(&out, 0), Some(STEP_FRAMES * 4));

    // A un cuarto de velocidad, el paso 2 tarda una negra entera.
    let (mut rt, mut ui) = setup(&[1]);
    ui.set_track_scale(0, 16, 1);
    let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 6);
    assert_eq!(first_sound(&out, 0), Some(STEP_FRAMES * 4));
}

#[test]
fn a_track_can_be_several_pages_long() {
    let (mut rt, mut ui) = setup(&[]);
    ui.set_track_scale(0, 128, 4);
    ui.set_trig(0, 100, true);
    let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 104);
    assert_eq!(first_sound(&out, 0), Some(STEP_FRAMES * 100));
    // El pattern dura lo que su pista más larga: la vuelta llega en el paso 129.
    let (mut rt, mut ui) = setup(&[0]);
    ui.set_track_scale(1, 128, 4);
    let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 34);
    // La pista 1 (16 pasos) repite sola mientras tanto.
    assert_eq!(first_sound(&out, KICK_FRAMES + 64), Some(STEP_FRAMES * 16));
}

/// Pattern A con un golpe en el paso 1 y pattern B con uno en el paso 3.
fn two_patterns() -> (Box<dyn Machine>, TeletrackUi) {
    let (mut rt, mut ui) = setup(&[0]);
    goto(&mut *rt, &mut ui, 1);
    ui.set_trig(0, 2, true);
    goto(&mut *rt, &mut ui, 0);
    (rt, ui)
}

#[test]
fn a_project_opens_on_the_pattern_it_was_saved_on() {
    // A01 golpea en el paso 1 y A02 en el 3. Se guarda parado en A02.
    let (mut rt, mut ui) = two_patterns();
    goto(&mut *rt, &mut ui, 1);
    let saved = ui.save(Path::new("."));
    assert_eq!(saved.get("last_pattern").and_then(|v| v.as_str()), Some("A02"));
    // Al abrirlo suena A02, y la ventana ya lo sabe antes de que corra el motor.
    let (mut rt2, mut ui2) = teletrack::new(plugins());
    ui2.audio_ready(SR, 512);
    rt2.prepare(SR, 512);
    ui2.load(&saved, Path::new(".")).unwrap();
    assert_eq!(ui2.save(Path::new(".")), saved);
    let out = Runner::new().run(&mut *rt2, 512, STEP_FRAMES * 8);
    assert_eq!(first_sound(&out, 0), Some(STEP_FRAMES * 2));
    assert_eq!(ui2.save(Path::new(".")), saved, "y sigue en A02");
    // Un proyecto de antes, que no lo dice, abre en A01.
    let mut old = saved.clone();
    old.remove("last_pattern");
    let (mut rt3, mut ui3) = teletrack::new(plugins());
    ui3.audio_ready(SR, 512);
    rt3.prepare(SR, 512);
    ui3.load(&old, Path::new(".")).unwrap();
    let out = Runner::new().run(&mut *rt3, 512, STEP_FRAMES * 8);
    assert_eq!(first_sound(&out, 0), Some(0));
    // Abrir otro proyecto encima deja el pattern de ese proyecto, no el que estaba.
    ui2.load(&old, Path::new(".")).unwrap();
    let mut stopped = Runner::new();
    stopped.playing = false;
    stopped.run(&mut *rt2, 64, 64);
    let out = Runner::new().run(&mut *rt2, 512, STEP_FRAMES * 8);
    assert_eq!(first_sound(&out, 0), Some(0));
}

#[test]
fn effects_moved_in_the_chain_sound_like_a_chain_made_in_that_order() {
    use teletrack::model::Param;
    // Filtro → delay, con el delay bien abierto: un solo golpe y su cola.
    let (mut rt, mut ui) = setup(&[0]);
    ui.set_track_scale(0, 64, 4);
    for (p, v) in [(Param::fx(0, 1), 70), (Param::fx(1, 3), 90), (Param::fx(1, 4), 100)] {
        ui.set_param(0, p, v);
    }
    let saved = ui.save(Path::new("."));
    let mut run = Runner::new();
    run.run(&mut *rt, 512, STEP_FRAMES * 6);
    // El kick ya terminó: lo que suena es la cola del delay. Al pasar el
    // delay adelante, su instancia va con él y la cola no se corta.
    ui.move_fx(1, 0);
    let after = run.run(&mut *rt, 512, 4096);
    assert!(!silent(&after[1024..]), "la instancia sigue con su cola");
    // Lo que queda en el motor al mover es lo mismo que al abrir un proyecto
    // guardado con la cadena en ese orden.
    let fresh = |saved: &toml::Table| {
        let (mut rt, mut ui) = teletrack::new(plugins());
        ui.audio_ready(SR, 512);
        rt.prepare(SR, 512);
        ui.load(saved, Path::new(".")).unwrap();
        (rt, ui)
    };
    let (mut moved, mut um) = fresh(&saved);
    um.move_fx(1, 0);
    let (mut opened, _uo) = fresh(&um.save(Path::new(".")));
    let out_moved = Runner::new().run(&mut *moved, 512, STEP_FRAMES * 8);
    let out_opened = Runner::new().run(&mut *opened, 512, STEP_FRAMES * 8);
    assert!(!silent(&out_moved[STEP_FRAMES * 6..]));
    assert!(out_moved == out_opened, "cada instancia quedó con sus perillas");
}

#[test]
fn a_pattern_pasted_in_another_bank_sounds_with_its_samples() {
    // A01: el kick en la pista 1, con un golpe en el paso 1.
    let (mut rt, mut ui) = setup(&[0]);
    let hit = |rt: &mut dyn Machine| first_sound(&Runner::new().run(rt, 512, STEP_FRAMES * 4), 0);
    key(&mut ui, 'c');
    // B01 es de otro banco: sus parts son otras, de fábrica y sin samples.
    goto(&mut *rt, &mut ui, 16);
    assert_eq!(hit(&mut *rt), None, "vacío");
    goto(&mut *rt, &mut ui, 16);
    key(&mut ui, 'v');
    goto(&mut *rt, &mut ui, 16);
    assert_eq!(hit(&mut *rt), Some(0), "la part viaja con el pattern");
    // El original sigue como estaba.
    goto(&mut *rt, &mut ui, 0);
    assert_eq!(hit(&mut *rt), Some(0));
}

#[test]
fn the_pattern_speed_moves_every_track_even_when_each_has_its_own() {
    // Golpes en los pasos 1 y 9: a 1x, el segundo cae a los 8 pasos.
    let (mut rt, mut ui) = setup(&[0, 8]);
    let second = |rt: &mut dyn Machine| first_sound(&Runner::new().run(rt, 512, STEP_FRAMES * 10), KICK_FRAMES + 64);
    assert_eq!(second(&mut *rt), Some(STEP_FRAMES * 8));
    // En la ventana, PATTERNS: 0 sube la velocidad del pattern (1x → 3/2 → 2x).
    // La escala es por pista, así que va a todas las pistas.
    let mut canvas = tele_gfx::Canvas::new(1200, 800);
    ui.draw(&mut canvas, 0, &tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 });
    key_code(&mut ui, KeyCode::Tab);
    key(&mut ui, '0');
    key(&mut ui, '0');
    goto(&mut *rt, &mut ui, 0);
    assert_eq!(second(&mut *rt), Some(STEP_FRAMES * 4), "al doble, el paso 9 cae a los 4 pasos");
}

#[test]
fn in_the_window_braces_go_to_the_previous_and_the_next_pattern() {
    // El primero tiene su golpe en el paso 1; el segundo, en el 3.
    let (mut rt, mut ui) = two_patterns();
    // En la ventana { y } son anterior y siguiente (q y w ya no).
    let mut canvas = tele_gfx::Canvas::new(1200, 800);
    ui.draw(&mut canvas, 0, &tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 });
    let settle = |rt: &mut dyn Machine| {
        let mut run = Runner::new();
        run.playing = false;
        run.run(rt, 64, 64);
    };
    let hit = |rt: &mut dyn Machine| first_sound(&Runner::new().run(rt, 512, STEP_FRAMES * 4), 0);
    key(&mut ui, 'w');
    settle(&mut *rt);
    assert_eq!(hit(&mut *rt), Some(0), "w ya no cambia de pattern");
    settle(&mut *rt);
    key(&mut ui, '}');
    settle(&mut *rt);
    assert_eq!(hit(&mut *rt), Some(STEP_FRAMES * 2), "}} pasa al segundo");
    settle(&mut *rt);
    key(&mut ui, '{');
    settle(&mut *rt);
    assert_eq!(hit(&mut *rt), Some(0), "{{ vuelve al primero");
    // En el primero no hay anterior: { no hace nada.
    settle(&mut *rt);
    key(&mut ui, '{');
    settle(&mut *rt);
    assert_eq!(hit(&mut *rt), Some(0));
    // Sonando, se encolan de a uno: dos veces } es dos patterns más adelante
    // (el tercero está vacío: silencio).
    settle(&mut *rt);
    let mut run = Runner::new();
    run.run(&mut *rt, 512, STEP_FRAMES);
    key(&mut ui, '}');
    run.run(&mut *rt, 512, 512);
    key(&mut ui, '}');
    run.run(&mut *rt, 512, STEP_FRAMES * 16);
    assert!(silent(&run.run(&mut *rt, 512, STEP_FRAMES * 16)), "quedó en el tercero");
}

#[test]
fn change_rules_decide_when_and_where_the_next_pattern_starts() {
    use teletrack::model::{CHANGE_BEAT, CHANGE_JUMP, CHANGE_NOW, START_FIRST, START_KEEP};
    // En la próxima negra, desde el paso 1: B arranca en el paso 5 y su golpe
    // (paso 3) suena dos pasos después.
    let (mut rt, mut ui) = two_patterns();
    ui.set_change_rule(0, CHANGE_BEAT, START_FIRST);
    let mut run = Runner::new();
    run.run(&mut *rt, 512, STEP_FRAMES + 3_000);
    ui.select_pattern(1);
    let rest = run.run(&mut *rt, 512, STEP_FRAMES * 8);
    let at = STEP_FRAMES * 6 - (STEP_FRAMES + 3_000);
    assert_eq!(first_sound(&rest, KICK_FRAMES), Some(at));

    // Conservando la posición: B sigue desde el paso 5, y su paso 3 recién
    // llega en la vuelta siguiente.
    let (mut rt, mut ui) = two_patterns();
    ui.set_change_rule(0, CHANGE_BEAT, START_KEEP);
    let mut run = Runner::new();
    run.run(&mut *rt, 512, STEP_FRAMES + 3_000);
    ui.select_pattern(1);
    let rest = run.run(&mut *rt, 512, STEP_FRAMES * 20);
    let at = STEP_FRAMES * 18 - (STEP_FRAMES + 3_000);
    assert_eq!(first_sound(&rest, KICK_FRAMES), Some(at));

    // JUMP: en la negra y sin volver al paso 1, diga lo que diga START. B
    // sigue desde el paso 5 y su paso 3 llega en la vuelta siguiente.
    let (mut rt, mut ui) = two_patterns();
    ui.set_change_rule(0, CHANGE_JUMP, START_FIRST);
    let mut run = Runner::new();
    run.run(&mut *rt, 512, STEP_FRAMES + 3_000);
    ui.select_pattern(1);
    let rest = run.run(&mut *rt, 512, STEP_FRAMES * 20);
    let at = STEP_FRAMES * 18 - (STEP_FRAMES + 3_000);
    assert_eq!(first_sound(&rest, KICK_FRAMES), Some(at));

    // JUMP a un pattern que no llega hasta ese paso (B de 4 pasos, y el cambio
    // cae en el 9): arranca desde el principio, y su paso 3 suena dos después.
    let (mut rt, mut ui) = two_patterns();
    goto(&mut *rt, &mut ui, 1);
    for t in 0..teletrack::model::ALL_TRACKS {
        ui.set_track_scale(t, 4, teletrack::model::DEFAULT_SPEED as usize);
    }
    goto(&mut *rt, &mut ui, 0);
    ui.set_change_rule(0, CHANGE_JUMP, START_KEEP);
    let mut run = Runner::new();
    run.run(&mut *rt, 512, STEP_FRAMES * 5 + 3_000);
    ui.select_pattern(1);
    let rest = run.run(&mut *rt, 512, STEP_FRAMES * 8);
    let at = STEP_FRAMES * 10 - (STEP_FRAMES * 5 + 3_000);
    assert_eq!(first_sound(&rest, 0), Some(at));

    // Ya mismo: cambia en el tick siguiente y arranca de cero.
    let (mut rt, mut ui) = two_patterns();
    ui.set_change_rule(0, CHANGE_NOW, START_FIRST);
    let mut run = Runner::new();
    run.run(&mut *rt, 500, STEP_FRAMES * 5);
    ui.select_pattern(1);
    let rest = run.run(&mut *rt, 500, STEP_FRAMES * 4);
    // El tick siguiente al cambio es el del paso 6 (1000 frames por tick).
    let at = first_sound(&rest, 0).unwrap();
    assert!((STEP_FRAMES * 2..STEP_FRAMES * 2 + 1_001).contains(&at), "{at}");
}

#[test]
fn a_chain_repeats_each_pattern_and_moves_on() {
    let (mut rt, mut ui) = two_patterns();
    ui.set_chain(&[(0, 2), (1, 1)], true);
    let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 52);
    let lap = STEP_FRAMES * 16;
    // A dos veces…
    assert_eq!(first_sound(&out, 0), Some(0));
    assert_eq!(first_sound(&out, KICK_FRAMES + 64), Some(lap));
    // …B una (su golpe está en el paso 3)…
    assert_eq!(first_sound(&out, lap + KICK_FRAMES + 64), Some(lap * 2 + STEP_FRAMES * 2));
    // …y de vuelta A.
    assert_eq!(first_sound(&out, lap * 2 + STEP_FRAMES * 2 + KICK_FRAMES + 64), Some(lap * 3));
}

#[test]
fn a_pattern_picked_by_hand_moves_the_chain_to_it() {
    // Cadena A, B. Sonando B se elige A: después de A sigue B, no A otra vez.
    let (mut rt, mut ui) = two_patterns();
    ui.set_chain(&[(0, 1), (1, 1)], true);
    let lap = STEP_FRAMES * 16;
    let mut run = Runner::new();
    let mut out = run.run(&mut *rt, 512, lap + STEP_FRAMES * 4);
    ui.select_pattern(0);
    out.extend(run.run(&mut *rt, 512, lap * 3 - out.len() + STEP_FRAMES * 4));
    assert_eq!(first_sound(&out, lap + 64), Some(lap + STEP_FRAMES * 2), "B");
    assert_eq!(first_sound(&out, lap + STEP_FRAMES * 2 + KICK_FRAMES + 64), Some(lap * 2), "A, elegido a mano");
    assert_eq!(first_sound(&out, lap * 2 + KICK_FRAMES + 64), Some(lap * 3 + STEP_FRAMES * 2), "y la cadena sigue con B");
}

#[test]
fn slices_choose_what_part_of_the_sample_plays() {
    use teletrack::model::Param;
    // Primera mitad en silencio, segunda con señal: dos slices.
    let (mut rt, mut ui) = teletrack::new(plugins());
    ui.audio_ready(SR, 512);
    let n = 4_000;
    let data: Vec<f32> = (0..n).map(|i| if i < n / 2 { 0.0 } else { 0.5 }).collect();
    let sample = tele_dsp::Sample { name: "halves".into(), sample_rate: SR, left: data.clone(), right: data, disk: None };
    let slot = ui.add_to_pool("builtin:halves", sample).unwrap();
    ui.assign(0, slot);
    ui.set_slices(slot, teletrack::slices::grid(2));
    ui.set_trig(0, 0, true);
    ui.set_trig(0, 4, true);
    // El paso 5 dispara el slice 2; el paso 1, el sample entero.
    ui.set_lock(0, 4, Param::Slic, 2);
    rt.prepare(SR, 512);
    let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 6);
    assert_eq!(first_sound(&out, 0), Some(n / 2), "sin slice suena entero: la señal llega a la mitad");
    assert_eq!(first_sound(&out, STEP_FRAMES * 2), Some(STEP_FRAMES * 4), "el slice 2 arranca con la señal");
    assert!(silent(&out[STEP_FRAMES * 4 + n / 2 + 200..STEP_FRAMES * 5]), "el slice termina donde termina");
}

#[test]
fn len_counts_slices_and_a_slice_with_a_loop_point_keeps_going_round() {
    use teletrack::model::{LOOP_AUTO, LOOP_OFF, LOOP_ON, Param};
    // Cuatro slices de 2000 frames, cada uno más fuerte que el anterior.
    let n = 8_000;
    let data: Vec<f32> = (0..n).map(|i| 0.1 * (i / 2_000 + 1) as f32).collect();
    let play = |len: u8, looping: u8, lap: Option<f32>| {
        let (mut rt, mut ui) = teletrack::new(plugins());
        ui.audio_ready(SR, 512);
        let sample = tele_dsp::Sample { name: "steps".into(), sample_rate: SR, left: data.clone(), right: data.clone(), disk: None };
        let slot = ui.add_to_pool("builtin:steps", sample).unwrap();
        ui.assign(0, slot);
        ui.set_slices(slot, teletrack::slices::grid(4));
        // El loop, en el slice 2.
        ui.set_slice_loop(slot, Some(1), lap);
        ui.set_param(0, Param::Slic, 1);
        ui.set_param(0, Param::Len, len);
        ui.set_param(0, Param::Loop, looping);
        ui.set_trig(0, 0, true);
        rt.prepare(SR, 512);
        Runner::new().run(&mut *rt, 512, 40_000)
    };
    // Qué slice suena en un frame: 1..4 por su nivel (0 = silencio).
    let which = |out: &[f32], at: usize| (out[at].abs() / out[1_000].abs()).round() as usize;
    // LEN 1: el slice y nada más. LEN 2 y 3: los que siguen, de corrido.
    let one = play(64, LOOP_AUTO, None);
    assert!(which(&one, 1_500) == 1 && silent(&one[2_300..]));
    let two = play(65, LOOP_AUTO, None);
    assert!(which(&two, 3_000) == 2 && silent(&two[4_300..]));
    let three = play(66, LOOP_AUTO, None);
    assert!(which(&three, 5_000) == 3 && silent(&three[6_300..]));
    // Con loop en el slice 2 desde su mitad y LEN 2: suenan el 1 y el 2 y se queda en el 2.
    let held = play(65, LOOP_AUTO, Some(0.5));
    assert_eq!((which(&held, 1_500), which(&held, 3_000)), (1, 2));
    assert!((4_100..40_000).step_by(250).all(|at| which(&held, at) == 2), "sigue dando vueltas en el slice 2");
    // Con LEN 3 el loop del 2 no cuenta: pasa de largo, llega al 3 (sin loop) y termina.
    let past = play(66, LOOP_AUTO, Some(0.5));
    assert!(which(&past, 3_500) == 2 && which(&past, 5_000) == 3 && silent(&past[6_300..]));
    // Si LEN no llega hasta el slice con loop, termina.
    assert!(silent(&play(64, LOOP_AUTO, Some(0.5))[2_300..]));
    // LOOP OFF pasa de largo. LOOP ON da vueltas siempre: en el loop del último slice si lo
    // tiene; si no, repite el tramo entero.
    let off = play(66, LOOP_OFF, Some(0.5));
    assert!(which(&off, 5_000) == 3 && silent(&off[6_300..]));
    let on = play(65, LOOP_ON, Some(0.5));
    assert!((4_100..40_000).step_by(250).all(|at| which(&on, at) == 2));
    let on = play(66, LOOP_ON, None);
    assert_eq!((which(&on, 5_000), which(&on, 6_500), which(&on, 9_000), which(&on, 13_000)), (3, 1, 2, 1));
}

#[test]
fn a_slice_can_be_fired_by_hand_with_the_transport_stopped() {
    let (mut rt, mut ui) = teletrack::new(plugins());
    ui.audio_ready(SR, 512);
    let n = 4_000;
    let data: Vec<f32> = (0..n).map(|i| if i < n / 2 { 0.0 } else { 0.5 }).collect();
    let sample = tele_dsp::Sample { name: "halves".into(), sample_rate: SR, left: data.clone(), right: data, disk: None };
    let slot = ui.add_to_pool("builtin:halves", sample).unwrap();
    ui.assign(0, slot);
    ui.set_slices(slot, teletrack::slices::grid(2));
    rt.prepare(SR, 512);
    let mut run = Runner::new();
    run.playing = false;
    assert!(silent(&run.run(&mut *rt, 512, 2048)));
    // El slice 2 es la mitad con señal: suena desde el primer frame.
    ui.fire_slice(0, 2);
    let out = run.run(&mut *rt, 512, 8192);
    assert_eq!(first_sound(&out, 0), Some(0));
    assert!(silent(&out[n / 2 + 400..]), "y termina con el slice");
    // El slice 1 es silencio.
    ui.fire_slice(0, 1);
    assert!(silent(&run.run(&mut *rt, 512, 1500)));
}

#[test]
fn a_sample_can_be_fired_by_hand_from_a_point_of_the_wave() {
    let (mut rt, mut ui) = teletrack::new(plugins());
    ui.audio_ready(SR, 512);
    let n = 4_000;
    // Silencio en la primera mitad y señal en la segunda.
    let data: Vec<f32> = (0..n).map(|i| if i < n / 2 { 0.0 } else { 0.5 }).collect();
    let sample = tele_dsp::Sample { name: "halves".into(), sample_rate: SR, left: data.clone(), right: data, disk: None };
    let slot = ui.add_to_pool("builtin:halves", sample).unwrap();
    ui.assign(0, slot);
    rt.prepare(SR, 512);
    let mut run = Runner::new();
    run.playing = false;
    // Sin slices, desde el principio hay silencio antes de la señal.
    ui.fire_slice(0, 0);
    let out = run.run(&mut *rt, 512, 8192);
    assert!(first_sound(&out, 0).is_some_and(|f| f >= n / 2 - 2), "{:?}", first_sound(&out, 0));
    // Desde un cuarto, la señal llega antes; desde tres cuartos, suena de entrada.
    ui.fire_slice_from(0, 0, 0.75);
    let out = run.run(&mut *rt, 512, 8192);
    assert_eq!(first_sound(&out, 0), Some(0));
    assert!(silent(&out[n / 4 + 400..]), "y termina con el sample");
}

/// Un disparo a mano con el transporte andando espera la marca que pide su sample.
#[test]
fn a_hand_trigger_waits_for_the_mark_its_sample_asks_for() {
    use teletrack::model::{QUANT_DIRECT, QUANT_PATTERN, QUANT_STEPS};
    let bar = QUANT_STEPS.iter().position(|&n| n == 16).unwrap() as u8 + 2;
    let beat = QUANT_STEPS.iter().position(|&n| n == 4).unwrap() as u8 + 2;
    // (espera, frames hasta que suena desde un disparo a 1,5 tiempos)
    for (quant, expect) in [(QUANT_DIRECT, 0), (beat, 12_000), (bar, 60_000), (QUANT_PATTERN, 60_000)] {
        let (mut rt, mut ui) = setup(&[]);
        ui.set_sample_quant(0, quant);
        let mut run = Runner::new();
        run.run(&mut *rt, 512, 36_000);
        ui.fire_slice(0, 0);
        let out = run.run(&mut *rt, 512, 100_000);
        let at = first_sound(&out, 0).expect("suena");
        assert!(at.abs_diff(expect) <= 8, "espera {quant}: sonó en {at}, se esperaba {expect}");
        // Disparado desde un punto de la onda espera igual.
        let (mut rt, mut ui) = setup(&[]);
        ui.set_sample_quant(0, quant);
        let mut run = Runner::new();
        run.run(&mut *rt, 512, 36_000);
        ui.fire_slice_from(0, 0, 0.25);
        let out = run.run(&mut *rt, 512, 100_000);
        let at = first_sound(&out, 0).expect("suena");
        assert!(at.abs_diff(expect) <= 8, "desde un punto, espera {quant}: sonó en {at}, se esperaba {expect}");
    }
}

/// Con el transporte detenido no hay marcas: suena ya.
#[test]
fn a_hand_trigger_with_the_transport_stopped_ignores_the_wait() {
    let (mut rt, mut ui) = setup(&[]);
    ui.set_sample_quant(0, teletrack::model::QUANT_PATTERN);
    let mut run = Runner::new();
    run.playing = false;
    ui.fire_slice(0, 0);
    let out = run.run(&mut *rt, 512, 4_096);
    assert_eq!(first_sound(&out, 0), Some(0));
}

/// Cruces por cero hacia arriba en un tramo: mide el tono.
fn cycles(buf: &[f32]) -> usize {
    buf.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
}

/// Una pista con un tono de 480 Hz de un segundo y un trig en el paso 1.
fn tone_track() -> (Box<dyn Machine>, TeletrackUi) {
    let (mut rt, mut ui) = teletrack::new(plugins());
    ui.audio_ready(SR, 512);
    let data: Vec<f32> = (0..SR as usize).map(|i| (i as f32 * 480.0 / SR * std::f32::consts::TAU).sin() * 0.5).collect();
    let sample = tele_dsp::Sample { name: "tone".into(), sample_rate: SR, left: data.clone(), right: data, disk: None };
    let slot = ui.add_to_pool("builtin:tone", sample).unwrap();
    ui.assign(0, slot);
    ui.set_trig(0, 0, true);
    rt.prepare(SR, 512);
    (rt, ui)
}

#[test]
fn rate_changes_speed_and_pitch_and_is_followed_while_playing() {
    use teletrack::model::Param;
    let (mut rt, mut ui) = tone_track();
    ui.set_param(0, Param::Rate, 96); // +32: media velocidad, una octava abajo
    let mut run = Runner::new();
    let out = run.run(&mut *rt, 512, 24_000);
    assert!((cycles(&out[4_800..24_000]) as i32 - 96).abs() <= 2, "{}", cycles(&out[4_800..24_000]));
    // Con la voz sonando, RATE a +64: vuelve al tono original.
    ui.set_param(0, Param::Rate, 128);
    let out = run.run(&mut *rt, 512, 24_000);
    assert!((cycles(&out[4_800..24_000]) as i32 - 192).abs() <= 2, "{}", cycles(&out[4_800..24_000]));
}

#[test]
fn timestretch_follows_the_tempo_without_changing_the_pitch() {
    use teletrack::model::Param;
    let (mut rt, mut ui) = tone_track();
    // El sample es de 150 BPM y el proyecto va a 120: tiene que durar un 25 % más.
    assert_eq!(ui.sample_bpm(0), 120.0, "un segundo: se adivina 120");
    ui.set_sample_tempo(0, Some(150.0));
    ui.set_param(0, Param::Mode, 1);
    let mut run = Runner::new();
    // La primera vez todavía no hay versión estirada: suena como cinta
    // (480 Hz × 0,8), con la duración correcta.
    let out = run.run(&mut *rt, 512, STEP_FRAMES * 16);
    assert!((cycles(&out[4_800..43_200]) as i32 - 307).abs() <= 3, "{}", cycles(&out[4_800..43_200]));
    assert!(first_sound(&out, 60_500).is_none() && !silent(&out[57_000..59_000]), "dura 1,25 s");
    // El hilo de audio la pidió; la UI la hace aparte y se la manda.
    for _ in 0..400 {
        ui.tick(120.0);
        if ui.stretch_ready(0) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(ui.stretch_ready(0));
    // En la vuelta siguiente suena estirada: mismo tono, misma duración.
    let out = run.run(&mut *rt, 512, STEP_FRAMES * 16);
    assert!((cycles(&out[4_800..43_200]) as i32 - 384).abs() <= 6, "{}", cycles(&out[4_800..43_200]));
    assert!(first_sound(&out, 60_500).is_none() && !silent(&out[57_000..59_000]), "sigue durando 1,25 s");
}

#[test]
fn a_sample_that_is_playing_follows_a_tempo_change_in_the_stretch_modes() {
    use teletrack::model::{MODE_BEAT, MODE_TEXTURE, MODE_TONE, Param};
    for mode in [MODE_TONE, MODE_TEXTURE, MODE_BEAT] {
        let (mut rt, mut ui) = tone_track();
        ui.set_sample_tempo(0, Some(120.0));
        ui.set_param(0, Param::Mode, mode);
        let mut run = Runner::new();
        // A 120 el sample dura 1 s; a los 0,25 s el proyecto baja a 60: lo que
        // queda (0,75 s) dura el doble, y termina hacia los 1,75 s.
        let mut out = run.run(&mut *rt, 512, 12_000);
        run.tempo = 60.0;
        out.extend(run.run(&mut *rt, 512, 96_000));
        let end = out.iter().rposition(|x| x.abs() > 1e-3).unwrap_or(0);
        // Por golpes el estirado es de a saltos: no cae justo, pero se nota que sigue el cambio.
        let range = if mode == MODE_BEAT { 70_000..=90_000 } else { 82_000..=86_500 };
        assert!(range.contains(&end), "modo {mode}: termina en {end}");
        if mode != MODE_BEAT {
            let n = cycles(&out[24_000..60_000]) as i32;
            assert!((n - 360).abs() <= 40, "modo {mode}: el tono se mantiene, {n} ciclos");
        }
    }
    // PTCH no tiene que ver con el tempo: dura lo mismo.
    let (mut rt, mut ui) = tone_track();
    ui.set_sample_tempo(0, Some(120.0));
    let mut run = Runner::new();
    let mut out = run.run(&mut *rt, 512, 12_000);
    run.tempo = 60.0;
    out.extend(run.run(&mut *rt, 512, 96_000));
    let end = out.iter().rposition(|x| x.abs() > 1e-3).unwrap_or(0);
    assert!((47_000..=49_000).contains(&end), "PTCH: termina en {end}");
}

#[test]
fn realtime_stretch_modes_follow_the_tempo_from_the_first_hit() {
    use teletrack::model::{MODE_BEAT, MODE_TEXTURE, MODE_TONE, Param};
    // Granulares: el tono de 480 Hz (sample de 150 BPM, proyecto a 120) dura
    // 1,25 s y conserva el tono, sin esperar ninguna versión.
    for (mode, slack) in [(MODE_TONE, 8), (MODE_TEXTURE, 40)] {
        let (mut rt, mut ui) = tone_track();
        ui.set_sample_tempo(0, Some(150.0));
        ui.set_param(0, Param::Mode, mode);
        let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 16);
        let n = cycles(&out[4_800..43_200]) as i32;
        assert!((n - 384).abs() <= slack, "modo {mode}: {n}");
        assert!(first_sound(&out, 60_500).is_none() && !silent(&out[55_000..57_000]), "modo {mode}: dura 1,25 s");
    }
    // Por golpes: cuatro golpes cada 0,25 s; a 0,8 de tempo caen cada 0,3125 s.
    let (mut rt, mut ui) = teletrack::new(plugins());
    ui.audio_ready(SR, 512);
    let mut data = vec![0.0f32; SR as usize];
    for hit in 0..4 {
        for i in 0..3_000 {
            data[hit * 12_000 + i] = 0.8 * (1.0 - i as f32 / 3_000.0) * if i % 2 == 0 { 1.0 } else { -1.0 };
        }
    }
    let sample = tele_dsp::Sample { name: "hits".into(), sample_rate: SR, left: data.clone(), right: data, disk: None };
    let slot = ui.add_to_pool("builtin:hits", sample).unwrap();
    ui.assign(0, slot);
    ui.set_slices(slot, teletrack::slices::grid(4));
    ui.set_sample_tempo(slot, Some(150.0));
    ui.set_param(0, Param::Mode, MODE_BEAT);
    ui.set_trig(0, 0, true);
    ui.tick(120.0); // manda los golpes (los inicios de los slices)
    rt.prepare(SR, 512);
    let out = Runner::new().run(&mut *rt, 512, STEP_FRAMES * 16);
    for hit in 1..4 {
        let want = hit * 15_000;
        assert!(silent(&out[want - 2_000..want - 300]), "silencio antes del golpe {hit}");
        let at = first_sound(&out, want - 300).unwrap();
        assert!(at.abs_diff(want) < 100, "golpe {hit} en {at}, no en {want}");
    }
}

#[test]
fn the_mode_can_be_changed_while_the_sample_plays() {
    use teletrack::model::{MODE_BEAT, MODE_PITCH, MODE_TONE, Param};
    // Un tono de 1 s con el sample a 150 BPM y el proyecto a 120. En PTCH dura 1 s.
    let (mut rt, mut ui) = tone_track();
    ui.set_sample_tempo(0, Some(150.0));
    ui.set_param(0, Param::Mode, MODE_PITCH);
    let mut run = Runner::new();
    let out = run.run(&mut *rt, 512, SR as usize * 2);
    let end = out.iter().rposition(|x| x.abs() > 1e-3).unwrap_or(0);
    assert!((47_000..=49_000).contains(&end), "PTCH: termina en {end}");
    // Pasando a TONE a los 0,3 s, lo que queda se estira (0,7 s × 1,25) y no cambia el tono.
    let (mut rt, mut ui) = tone_track();
    ui.set_sample_tempo(0, Some(150.0));
    ui.set_param(0, Param::Mode, MODE_PITCH);
    let mut run = Runner::new();
    let mut out = run.run(&mut *rt, 512, 14_400);
    ui.set_param(0, Param::Mode, MODE_TONE);
    out.extend(run.run(&mut *rt, 512, SR as usize * 2 - 14_400));
    let end = out.iter().rposition(|x| x.abs() > 1e-3).unwrap_or(0);
    assert!((55_000..=58_000).contains(&end), "PTCH → TONE: termina en {end}");
    let hz = cycles(&out[20_000..50_000]) as f32 / (30_000.0 / SR);
    assert!((hz - 480.0).abs() < 12.0, "el tono sigue en 480 Hz: {hz}");
    // Y de vuelta a PTCH a mitad de camino: el resto suena a velocidad normal otra vez.
    let (mut rt, mut ui) = tone_track();
    ui.set_sample_tempo(0, Some(150.0));
    ui.set_param(0, Param::Mode, MODE_BEAT);
    let mut run = Runner::new();
    let mut out = run.run(&mut *rt, 512, 14_400);
    ui.set_param(0, Param::Mode, MODE_PITCH);
    out.extend(run.run(&mut *rt, 512, SR as usize * 2 - 14_400));
    let end = out.iter().rposition(|x| x.abs() > 1e-3).unwrap_or(0);
    // En BEAT iba al 0,8: a los 0,3 s llevaba 0,24 s del sample, y los 0,76 s que quedan suenan normales.
    assert!((50_000..=51_500).contains(&end), "BEAT → PTCH: termina en {end}");
}

#[test]
fn complex_stretches_live_with_no_file_and_keeps_the_pitch() {
    use teletrack::model::{MODE_COMPLEX, Param};
    // Sample de 150 BPM con el proyecto a 120: dura 1,25 s y sigue en 480 Hz.
    let (mut rt, mut ui) = tone_track();
    ui.set_sample_tempo(0, Some(150.0));
    ui.set_param(0, Param::Mode, MODE_COMPLEX);
    ui.tick(120.0); // arma las sesiones y las manda
    let out = Runner::new().run(&mut *rt, 512, SR as usize * 2);
    let end = out.iter().rposition(|x| x.abs() > 1e-3).unwrap_or(0);
    assert!((56_000..=64_000).contains(&end), "CPLX: termina en {end}");
    let hz = cycles(&out[12_000..48_000]) as f32 / 0.75;
    assert!((hz - 480.0).abs() < 10.0, "{hz} Hz");
}

#[test]
fn complex_can_be_entered_and_left_while_the_sample_plays() {
    use teletrack::model::{MODE_COMPLEX, MODE_PITCH, Param};
    let (mut rt, mut ui) = tone_track();
    ui.set_sample_tempo(0, Some(150.0));
    ui.set_param(0, Param::Mode, MODE_COMPLEX);
    ui.tick(120.0);
    let mut run = Runner::new();
    let a = run.run(&mut *rt, 512, 12_000);
    // De CPLX a PTCH: sigue sonando, a velocidad original (480 Hz, sin el 0,8 del tempo).
    ui.set_param(0, Param::Mode, MODE_PITCH);
    let b = run.run(&mut *rt, 512, 12_000);
    // Y de vuelta a CPLX.
    ui.set_param(0, Param::Mode, MODE_COMPLEX);
    let c = run.run(&mut *rt, 512, 12_000);
    for (name, x) in [("a", &a), ("b", &b), ("c", &c)] {
        let hz = cycles(&x[3_000..9_000]) as f32 / (6_000.0 / SR);
        assert!((hz - 480.0).abs() < 12.0, "{name}: {hz} Hz");
        assert!(x[3_000..9_000].iter().any(|v| v.abs() > 0.2), "{name} suena");
    }
}

#[test]
fn tape_follows_the_tempo_like_a_record_player() {
    use teletrack::model::{MODE_TAPE, Param};
    // Tono de 480 Hz y 1 s, sample de 150 BPM, proyecto a 120: suena a 0,8, o sea 1,25 s y 384 Hz.
    let (mut rt, mut ui) = tone_track();
    ui.set_sample_tempo(0, Some(150.0));
    ui.set_param(0, Param::Mode, MODE_TAPE);
    let out = Runner::new().run(&mut *rt, 512, SR as usize * 2);
    let end = out.iter().rposition(|x| x.abs() > 1e-3).unwrap_or(0);
    assert!((59_000..=61_000).contains(&end), "TAPE: termina en {end}");
    let hz = cycles(&out[4_800..43_200]) as f32 / 0.8;
    assert!((hz - 384.0).abs() < 6.0, "{hz} Hz");
    // Si el proyecto sube a 150 a mitad de camino, desde ahí suena a velocidad original.
    let (mut rt, mut ui) = tone_track();
    ui.set_sample_tempo(0, Some(150.0));
    ui.set_param(0, Param::Mode, MODE_TAPE);
    let mut run = Runner::new();
    let a = run.run(&mut *rt, 512, 12_000);
    run.tempo = 150.0;
    let b = run.run(&mut *rt, 512, 12_000);
    let (ha, hb) = (cycles(&a[2_000..10_000]) as f32 / (8_000.0 / SR), cycles(&b[2_000..10_000]) as f32 / (8_000.0 / SR));
    assert!((ha - 384.0).abs() < 12.0 && (hb - 480.0).abs() < 12.0, "{ha} {hb}");
}

#[test]
fn pitch_is_followed_while_the_sample_plays() {
    use teletrack::model::{MODE_TONE, Param};
    // Cinta: a mitad de camino sube una octava; lo que queda suena al doble.
    let (mut rt, mut ui) = tone_track();
    let mut run = Runner::new();
    let before = run.run(&mut *rt, 512, 12_000);
    ui.set_param(0, Param::Ptch, 76);
    let after = run.run(&mut *rt, 512, 12_000);
    let (a, b) = (cycles(&before[2_000..10_000]) as i32, cycles(&after[2_000..10_000]) as i32);
    assert!((a - 80).abs() <= 2 && (b - 160).abs() <= 3, "{a} {b}");
    // Con timestretch en tiempo real cambia el tono y no la duración.
    let (mut rt, mut ui) = tone_track();
    ui.set_param(0, Param::Mode, MODE_TONE);
    let mut run = Runner::new();
    run.run(&mut *rt, 512, 12_000);
    ui.set_param(0, Param::Ptch, 76);
    let after = run.run(&mut *rt, 512, 40_000);
    let b = cycles(&after[4_000..20_000]) as i32;
    assert!((b - 320).abs() <= 12, "{b}");
    assert!(!silent(&after[30_000..34_000]), "sigue sonando: dura lo mismo");
}

#[test]
fn each_slope_of_the_envelope_has_its_shape() {
    use teletrack::model::Param;
    // Caída larga a cero: en el mismo instante, la exponencial ya bajó mucho más
    // que la recta y la logarítmica mucho menos.
    let run = |shape: u8| {
        let (mut rt, mut ui) = tone_track();
        for (p, v) in [(Param::Hold, 0), (Param::Dec, 80), (Param::DecShape, shape)] {
            ui.set_param(0, p, v);
        }
        Runner::new().run(&mut *rt, 512, SR as usize * 2)
    };
    let linear = run(0);
    let half = linear.iter().rposition(|v| v.abs() > 1e-4).unwrap() / 2;
    let peak = |out: &[f32]| out[half - 500..half + 500].iter().fold(0f32, |m, v| m.max(v.abs()));
    let (lin, exp, log) = (peak(&linear), peak(&run(1)), peak(&run(2)));
    assert!(exp < lin * 0.6 && log > lin * 1.3, "{lin} {exp} {log}");
}

#[test]
fn the_envelope_knobs_act_on_the_sounding_voice() {
    use teletrack::model::Param;
    // El tono suena entero (HOLD al máximo); a mitad de camino se acorta
    // HOLD y, sin sustain, se apaga enseguida en vez de seguir hasta el final.
    let (mut rt, mut ui) = tone_track();
    let mut run = Runner::new();
    assert!(!silent(&run.run(&mut *rt, 512, 12_000)));
    ui.set_param(0, Param::Hold, 10);
    ui.set_param(0, Param::Dec, 10);
    let after = run.run(&mut *rt, 512, 12_000);
    assert!(silent(&after[4_000..]), "se apagó con la envolvente nueva");
}

#[test]
fn release_sets_how_long_the_sustain_lasts() {
    use teletrack::model::Param;
    // HOLD corto, caída rápida a medio nivel; REL dice cuánto sigue.
    let last = |rel: u8| {
        let (mut rt, mut ui) = tone_track();
        for (p, v) in [(Param::Hold, 10), (Param::Dec, 10), (Param::Sus, 64), (Param::Rel, rel)] {
            ui.set_param(0, p, v);
        }
        let out = Runner::new().run(&mut *rt, 512, SR as usize);
        out.iter().rposition(|v| v.abs() > 1e-3).unwrap_or(0)
    };
    let (cut, some, forever) = (last(0), last(40), last(127));
    assert!(cut < 3_000, "en 0 no queda sustain: {cut}");
    assert!(some > cut + 5_000 && some < 30_000, "en el medio se va apagando: {some}");
    assert!(forever > 47_000, "al máximo se sostiene hasta el final: {forever}");
}

#[test]
fn a_length_of_zero_plays_nothing() {
    use teletrack::model::Param;
    let (mut rt, mut ui) = tone_track();
    ui.set_param(0, Param::Len, 0);
    assert!(silent(&Runner::new().run(&mut *rt, 512, STEP_FRAMES * 8)));
    // La mitad del largo suena medio segundo.
    let (mut rt, mut ui) = tone_track();
    ui.set_param(0, Param::Len, 32);
    let out = Runner::new().run(&mut *rt, 512, SR as usize);
    assert!(!silent(&out[20_000..23_000]) && silent(&out[25_000..]));
}

#[test]
fn the_ui_can_see_where_the_sample_is_playing() {
    let (mut rt, ui) = tone_track();
    assert_eq!(ui.playing_at(0), None);
    // El tono dura un segundo: a los 0,25 s va por un cuarto.
    let mut run = Runner::new();
    run.run(&mut *rt, 512, SR as usize / 4);
    let at = ui.playing_at(0).expect("está sonando");
    assert!((at - 0.25).abs() < 0.02, "{at}");
    // Y la envolvente: HOLD al máximo sostiene todo el sample, va por un cuarto.
    let (stage, done) = ui.envelope_at(0).expect("está sonando");
    assert!(stage == 1 && (done - 0.25).abs() < 0.02, "{stage} {done}");
    run.run(&mut *rt, 512, SR as usize);
    assert_eq!(ui.playing_at(0), None, "terminó");
    assert_eq!(ui.envelope_at(0), None);
}

#[test]
fn banks_and_chains_survive_save_and_load() {
    let (mut rt, mut ui) = two_patterns();
    goto(&mut *rt, &mut ui, 16 * 3 + 5); // D06
    ui.set_trig(9, 300, true);
    ui.set_track_scale(9, 400, 2);
    ui.set_chain(&[(0, 2), (53, 4)], true);
    let saved = ui.save(Path::new("."));
    let text = toml::to_string(&saved).unwrap();
    assert!(text.contains("pattern = \"D06\"") && text.contains("step = 301"), "{text}");
    let (_rt2, mut ui2) = teletrack::new(plugins());
    ui2.load(&saved, Path::new(".")).unwrap();
    assert_eq!(ui2.save(Path::new(".")), saved);
}

#[test]
fn microtiming_moves_a_trig_off_the_grid_either_way() {
    use teletrack::model::Param;
    // Trigs en los pasos 1, 5 y 9: el segundo atrasado medio paso, el tercero
    // adelantado un cuarto.
    let (mut rt, mut ui) = midi_setup(&[0, 4, 8]);
    ui.set_lock(8, 4, Param::Micr, 64 + 12);
    ui.set_lock(8, 8, Param::Micr, 64 - 6);
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 10);
    let on: Vec<usize> = notes(&run).into_iter().filter(|n| n.1 == 0x90).map(|n| n.0).collect();
    assert_eq!(on.len(), 3, "{on:?}");
    assert_eq!(on[0], 0);
    assert!(on[1].abs_diff(STEP_FRAMES * 4 + STEP_FRAMES / 2) <= 1, "{on:?}");
    assert!(on[2].abs_diff(STEP_FRAMES * 8 - STEP_FRAMES / 4) <= 1, "{on:?}");

    // Adelantado en el primer paso: sale al dar play y, en las vueltas que
    // siguen, un poco antes de que el pattern vuelva a empezar; nunca dos veces.
    let (mut rt, mut ui) = midi_setup(&[0]);
    ui.set_lock(8, 0, Param::Micr, 64 - 12);
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 33);
    let on: Vec<usize> = notes(&run).into_iter().filter(|n| n.1 == 0x90).map(|n| n.0).collect();
    assert_eq!(on.len(), 3, "{on:?}");
    assert!(on[0] == 0 && on[1].abs_diff(STEP_FRAMES * 16 - STEP_FRAMES / 2) <= 1 && on[2].abs_diff(STEP_FRAMES * 32 - STEP_FRAMES / 2) <= 1, "{on:?}");
}

#[test]
fn a_trig_condition_decides_on_which_laps_it_plays() {
    use teletrack::model::Param;
    // Un pattern de 4 pasos: el primero sólo la primera vuelta (1ST), el
    // segundo en la segunda de cada dos (2:2), el tercero siempre.
    let (mut rt, mut ui) = midi_setup(&[0, 1, 2]);
    ui.set_track_scale(8, 4, 4);
    ui.set_lock(8, 0, Param::Cond, 7);
    ui.set_lock(8, 1, Param::Cond, 31);
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 16);
    let on: Vec<usize> = notes(&run).into_iter().filter(|n| n.1 == 0x90).map(|n| n.0 / STEP_FRAMES).collect();
    assert_eq!(on, [0, 2, 5, 6, 10, 13, 14]);
}

#[test]
fn an_lfo_moves_its_target_in_time_with_the_tempo() {
    use teletrack::model::{LFO_RETRIG, Param, lfo_dest};
    // Audio: una onda cuadrada de una vuelta por compás (SPD 32 × 4) sobre
    // VOL: la primera mitad del compás suena, la segunda calla.
    let (mut rt, mut ui) = setup(&[2, 10]);
    for (p, v) in [(Param::Vol, 0), (Param::Lfo1Dest, lfo_dest(0, Param::Vol)), (Param::Lfo1Wave, 2), (Param::Lfo1Mult, 2), (Param::Lfo1Dep, 127)] {
        ui.set_param(0, p, v);
    }
    let out = Runner::new().run(&mut *rt, 333, STEP_FRAMES * 16);
    assert_eq!(first_sound(&out, 0), Some(STEP_FRAMES * 2));
    assert!(silent(&out[STEP_FRAMES * 9..]), "la segunda mitad del compás suena");

    // MIDI: lo mismo sobre VEL; cada trig sale con la velocity del momento.
    let vels = |set: &[(Param, u8)]| {
        let (mut rt, mut ui) = midi_setup(&[2, 10]);
        for &(p, v) in [(Param::Vel, 64), (Param::Lfo1Dest, lfo_dest(8, Param::Vel)), (Param::Lfo1Mult, 2), (Param::Lfo1Dep, 32)].iter().chain(set) {
            ui.set_param(8, p, v);
        }
        let mut run = Runner::new();
        run.run(&mut *rt, 333, STEP_FRAMES * 16);
        run.midi.iter().filter(|(_, m)| m.data[0] == 0x90).map(|(_, m)| m.data[2]).collect::<Vec<u8>>()
    };
    assert_eq!(vels(&[(Param::Lfo1Wave, 2)]), [96, 32]);
    // Sin profundidad no mueve nada; con TRIG, cada trig la vuelve a
    // empezar: los dos caen en el arranque de la sierra.
    assert_eq!(vels(&[(Param::Lfo1Wave, 2), (Param::Lfo1Dep, 0)]), [64, 64]);
    assert_eq!(vels(&[(Param::Lfo1Wave, 1), (Param::Lfo1Trig, LFO_RETRIG)]), [96, 96]);
    // El LFO 2 mueve la profundidad del 1: con su cuadrada arriba la deja
    // en el doble, abajo en nada.
    let deep = vels(&[(Param::Lfo1Wave, 2), (Param::Lfo1Mult, 3), (Param::Lfo2Dest, lfo_dest(8, Param::Lfo1Dep)), (Param::Lfo2Wave, 2), (Param::Lfo2Mult, 2), (Param::Lfo2Dep, 32)]);
    assert_eq!(deep, [127, 64]);
}

#[test]
fn the_ui_can_see_where_each_lfo_is_in_its_wave() {
    use teletrack::model::Param;
    let (mut rt, mut ui) = setup(&[0]);
    // Una vuelta por compás (SPD 32 × x4): a un cuarto del compás, un cuarto de la onda.
    for (p, v) in [(Param::Lfo1Mult, 2), (Param::Lfo2Mult, 2), (Param::Lfo2Phase, 32)] {
        ui.set_param(0, p, v);
    }
    assert_eq!(ui.lfo_at(0, 0), None, "parado no hay punto");
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 4);
    let near = |a: Option<f32>, b: f32| a.is_some_and(|a| (a - b).abs() < 0.02);
    assert!(near(ui.lfo_at(0, 0), 0.25), "{:?}", ui.lfo_at(0, 0));
    // PHS 32 = un cuarto: la onda del recuadro ya va corrida, y el punto con ella.
    assert!(near(ui.lfo_at(0, 1), 0.0), "{:?}", ui.lfo_at(0, 1));
}

#[test]
fn an_lfo_on_a_cc_keeps_sending_it_between_trigs() {
    use teletrack::model::{Param, lfo_dest};
    let (mut rt, mut ui) = midi_setup(&[0]);
    for (p, v) in [(Param::Cc1V, 64), (Param::Lfo1Dest, lfo_dest(8, Param::Cc1V)), (Param::Lfo1Mult, 2), (Param::Lfo1Dep, 63)] {
        ui.set_param(8, p, v);
    }
    let mut run = Runner::new();
    run.run(&mut *rt, 333, STEP_FRAMES * 16);
    let ccs: Vec<u8> = run.midi.iter().filter(|(_, m)| m.data[0] == 0xB0 && m.data[1] == 1).map(|(_, m)| m.data[2]).collect();
    // Un triángulo de una vuelta por compás: sube hasta arriba, baja hasta abajo y vuelve.
    assert!(ccs.len() > 60, "{}", ccs.len());
    assert!(ccs.iter().max() >= Some(&125) && ccs.iter().min() <= Some(&3), "{ccs:?}");
    assert!(ccs.windows(2).all(|w| w[0].abs_diff(w[1]) <= 8), "{ccs:?}");
}

#[test]
fn bank_and_program_go_out_again_when_the_transport_starts_and_when_an_output_is_connected() {
    use teletrack::model::Param;
    use tele_ui::MachineUi;
    let programs = |run: &Runner| -> Vec<Vec<u8>> {
        run.midi.iter().filter(|(_, m)| m.kind() == 0xC0 || (m.kind() == 0xB0 && m.data[1] == 0)).map(|(_, m)| m.bytes().to_vec()).collect()
    };
    // Canal 11, banco 0, programa 72 (como en el proyecto de la Digitone).
    let (mut rt, mut ui) = midi_setup(&[0]);
    ui.set_param(8, Param::Chan, 11);
    ui.set_param(8, Param::Bank, 1);
    ui.set_param(8, Param::Prog, 73);
    let mut run = Runner::new();
    run.playing = false;
    run.run(&mut *rt, 256, 512);
    assert_eq!(programs(&run), [vec![0xBA, 0, 0], vec![0xCA, 72]], "al ponerlos");
    // Al darle play salen otra vez, antes de la primera nota.
    run.midi.clear();
    run.playing = true;
    run.run(&mut *rt, 256, 512);
    assert_eq!(programs(&run), [vec![0xBA, 0, 0], vec![0xCA, 72]]);
    let at = |kind: u8| run.midi.iter().position(|(_, m)| m.kind() == kind).unwrap();
    assert!(at(0xC0) < at(0x90), "{:?}", run.midi);
    // Sonando, no se repiten solos.
    run.midi.clear();
    run.run(&mut *rt, 256, 2048);
    assert!(programs(&run).is_empty());
    // El host conecta una salida: salen otra vez, aunque no esté sonando.
    run.playing = false;
    run.run(&mut *rt, 256, 256);
    run.midi.clear();
    ui.midi_connected();
    run.run(&mut *rt, 256, 256);
    assert_eq!(programs(&run), [vec![0xBA, 0, 0], vec![0xCA, 72]]);
}

#[test]
fn changing_bank_cuts_the_audio_tracks_and_changing_pattern_does_not() {
    use teletrack::model::{CHANGE_NOW, START_FIRST};
    // El corte es una rampa corta que se apaga sola en unos milisegundos:
    // se escucha lo que queda pasado ese rato (el kick sin cortar sigue a
    // más de 0,05).
    let heard = |out: &[f32]| out[4_000..].iter().any(|x| x.abs() > 1e-3);
    // Un kick en el paso 1 de A01, que dura más de tres pasos; a los dos
    // pasos se pide otro pattern, vacío, que entra ya.
    let sounding_after = |next: usize| {
        let (mut rt, mut ui) = setup(&[0]);
        ui.set_change_rule(0, CHANGE_NOW, START_FIRST);
        let mut run = Runner::new();
        run.run(&mut *rt, 500, STEP_FRAMES * 2);
        ui.select_pattern(next);
        let out = run.run(&mut *rt, 500, STEP_FRAMES);
        heard(&out)
    };
    assert!(sounding_after(1), "A02 es del mismo banco: el kick termina de sonar");
    assert!(!sounding_after(16), "B01 es de otro banco: el kick se corta");

    // Detenido también: un slice tocado a mano se corta al pasar a otro banco.
    let by_hand_after = |next: usize| {
        let (mut rt, mut ui) = setup(&[]);
        let mut run = Runner::new();
        run.playing = false;
        run.run(&mut *rt, 500, 500);
        ui.fire_slice(0, 0);
        run.run(&mut *rt, 500, STEP_FRAMES);
        ui.select_pattern(next);
        heard(&run.run(&mut *rt, 500, STEP_FRAMES))
    };
    assert!(by_hand_after(1) && !by_hand_after(16));
}

#[test]
fn with_send_on_closing_the_mix_of_the_delay_lets_the_echoes_ring() {
    use teletrack::model::Param;
    // El delay de la pista (segundo efecto): TM, TM, SYNC, FB, MIX, SEND, MODE, PING, WET.
    let (fb, mix, send, wet) = (Param::fx(1, 3), Param::fx(1, 4), Param::fx(1, 5), Param::fx(1, 8));
    // Un kick en el paso 1 con el eco abierto; a los dos pasos se cierra MIX
    // y se espera a que el kick termine: lo que quede sonando son ecos.
    let echoes_after_closing = |with_send: bool| {
        let (mut rt, mut ui) = setup(&[0]);
        ui.set_track_scale(0, 64, 4);
        for (p, v) in [(fb, 90), (mix, 127), (send, if with_send { 127 } else { 0 })] {
            ui.set_param(0, p, v);
        }
        let mut run = Runner::new();
        run.run(&mut *rt, 512, STEP_FRAMES * 2);
        ui.set_param(0, mix, 0);
        run.run(&mut *rt, 512, STEP_FRAMES * 6);
        !silent(&run.run(&mut *rt, 512, STEP_FRAMES * 6))
    };
    assert!(!echoes_after_closing(false), "sin SEND, cerrar MIX corta los ecos");
    assert!(echoes_after_closing(true), "con SEND, lo que ya entró sigue rebotando");

    // La llave y el noveno control del efecto (WET) se guardan por nombre.
    let (_rt, mut ui) = setup(&[0]);
    ui.set_param(0, send, 127);
    ui.set_param(0, wet, 127);
    let saved = ui.save(Path::new("."));
    let text = saved.to_string();
    assert!(text.contains("fx2_send = 127") && text.contains("fx2_wet = 127"), "{text}");
    let (_rt2, mut ui2) = teletrack::new(plugins());
    ui2.load(&saved, Path::new(".")).unwrap();
    let again = ui2.save(Path::new(".")).to_string();
    assert!(again.contains("fx2_send = 127") && again.contains("fx2_wet = 127"), "{again}");
}

/// Las condiciones cuentan desde que se entra al pattern, aunque el cambio
/// no vuelva al paso 1 (JUMP): un trig 1ST del pattern nuevo suena la
/// primera vez que el secuenciador pasa por su paso, y sólo esa.
#[test]
fn trig_conditions_count_again_after_a_change_that_keeps_the_position() {
    use teletrack::model::{CHANGE_JUMP, Param, START_FIRST};
    let (mut rt, mut ui) = two_patterns();
    // B: el paso 1 y el 13, los dos sólo la primera vez (1ST).
    goto(&mut *rt, &mut ui, 1);
    ui.set_trig(0, 2, false);
    for step in [0, 12] {
        ui.set_trig(0, step, true);
        ui.set_lock(0, step, Param::Cond, 7);
    }
    goto(&mut *rt, &mut ui, 0);
    // A lleva varias vueltas cuando se pide B, a mitad del paso 6 de la tercera.
    ui.set_change_rule(0, CHANGE_JUMP, START_FIRST);
    let mut run = Runner::new();
    let asked = STEP_FRAMES * 37 + 3_000;
    run.run(&mut *rt, 512, asked);
    ui.select_pattern(1);
    let rest = run.run(&mut *rt, 512, STEP_FRAMES * 80);
    // Cambia en la negra (paso 41 = el 9 de B): suenan el 13 de esa pasada y
    // el 1 de la vuelta siguiente, y después ninguno de los dos.
    let hits: Vec<usize> = (0..rest.len() - 1).filter(|&i| rest[i] == 0.0 && rest[i + 1] != 0.0 && silent(&rest[i.saturating_sub(64)..i])).map(|i| (i + 1 + asked) / STEP_FRAMES).collect();
    assert_eq!(hits, [44, 48]);
}
