//! Mide cuánto tarda cada bloque de teletrack con un proyecto de verdad:
//! carga la sección `[teletrack]` (sólo lee el archivo), da play offline y
//! reporta los bloques más lentos con en qué paso del pattern cayeron.
//! Con `cada` (segundos) pide además pasar al pattern siguiente cada tanto.
//! `cargo run --release -p telecomposer --example blocks -- proyecto.teleproj [segundos] [buffer] [cada] [patterns]`
use std::path::Path;
use std::time::{Duration, Instant};
use tele_core::{MidiBuffer, ProcessContext, Transport};
use tele_ui::MachineUi;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = Path::new(args.get(1).expect("falta el proyecto"));
    let seconds: f64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let block: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(128);
    let every: f64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let cycle: usize = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(4);
    let text = std::fs::read_to_string(path).expect("no se pudo leer");
    let doc: toml::Table = text.parse().expect("toml");
    let tempo = doc.get("composer").and_then(|c| c.get("tempo")).and_then(|t| t.as_float()).unwrap_or(120.0);
    let section = doc.get("teletrack").and_then(|t| t.as_table()).expect("sin [teletrack]").clone();

    // Medir no deja rastros al lado de los samples (cortes, versiones estiradas).
    teletrack::slices::DRY_RUN.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut reg = teleplug::Registry::default();
    tele_fx::register(&mut reg);
    let (mut rt, mut ui) = teletrack::new(std::sync::Arc::new(reg));
    let sr = 48_000.0f32;
    rt.prepare(sr, block.max(512));
    // Como en vivo: lo que puede esperar un bloque, espera.
    rt.realtime(true);
    ui.audio_ready(sr, block);
    let t0 = Instant::now();
    ui.load(&section, path.parent().unwrap_or(Path::new("."))).expect("carga");
    println!("cargado en {:.1} s", t0.elapsed().as_secs_f64());
    // Que la UI arme lo que el hilo de audio necesita (sesiones CPLX, efectos, estirados).
    let settle = Instant::now();
    while settle.elapsed() < Duration::from_secs(3) {
        ui.tick(tempo);
        let t = Transport { sample_rate: sr, tempo, playing: false, beat: 0.0, beats_per_frame: 0.0 };
        let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
        let mut m = MidiBuffer::default();
        rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut m });
        std::thread::sleep(Duration::from_millis(5));
    }

    let (mut l, mut r) = (vec![0.0; block], vec![0.0; block]);
    let blocks = (seconds * sr as f64 / block as f64) as usize;
    let bpf = tempo / 60.0 / sr as f64;
    let budget = block as f64 / sr as f64;
    let mut beat = 0.0;
    let mut midi = MidiBuffer::default();
    let mut times: Vec<(f64, f64)> = Vec::with_capacity(blocks);
    let mut asked = 0usize;
    for i in 0..blocks {
        // El cambio de pattern se pide un rato antes, como a mano.
        let now = i as f64 * budget;
        if every > 0.0 && now >= (asked + 1) as f64 * every {
            asked += 1;
            ui.select_pattern(asked % cycle.max(1));
            println!("  pide pattern {} en beat {beat:.2}", asked % cycle.max(1) + 1);
        }
        let t = Transport { sample_rate: sr, tempo, playing: true, beat, beats_per_frame: bpf };
        midi.clear();
        let start = Instant::now();
        rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
        times.push((start.elapsed().as_secs_f64() / budget, beat));
        beat += bpf * block as f64;
        if i % 6 == 0 {
            ui.tick(tempo);
        }
    }
    let mean = times.iter().map(|t| t.0).sum::<f64>() / times.len() as f64;
    let over = times.iter().filter(|t| t.0 > 1.0).count();
    println!("{seconds} s · bloque {block} · tempo {tempo} · carga media {:.0}% · bloques pasados de tiempo: {over}", mean * 100.0);
    let mut worst = times.clone();
    worst.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (load, beat) in worst.iter().take(12) {
        println!("  {:>5.0}%  beat {:>8.3}  (paso {:.2})", load * 100.0, beat, beat * 4.0 % 64.0 + 1.0);
    }
}
