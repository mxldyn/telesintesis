//! Diagnóstico sin TUI: arranca el motor con el beat de demo, da play y reporta
//! callbacks, pico de salida y posición. `cargo run -p telecomposer --example probe`
use std::time::Duration;
use tele_dsp::sample::builtin;
use tele_engine::{Engine, EngineCmd, EngineConfig};

fn main() {
    let mut reg = teleplug::Registry::default();
    tele_fx::register(&mut reg);
    let (machine, mut ui) = teletrack::new(std::sync::Arc::new(reg));
    let kick = ui.add_to_pool("builtin:kick", builtin::kick()).unwrap();
    ui.assign(0, kick);
    for s in [0, 4, 8, 12] {
        ui.set_trig(0, s, true);
    }
    let config = EngineConfig { tempo: 120.0, machines: vec![machine], midi_in: vec![], midi_out: None, midi_out_ports: 0, audio_inputs: vec![] };
    let mut engine = Engine::start(config, &tele_engine::AudioConfig::default()).expect("motor");
    println!("dispositivo: {} · {} Hz · {} canales", engine.device_name, engine.sample_rate, engine.status().channels());
    engine.send(EngineCmd::Play);
    let mut max_peak = 0.0f64;
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(100));
        max_peak = max_peak.max(engine.status().peak());
    }
    let s = engine.status();
    println!("callbacks {} · playing {} · beat {:.2} · pico máx {:.3}", s.callbacks(), s.playing(), s.beat(), max_peak);
}
