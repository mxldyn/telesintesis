//! Diagnóstico: crea un puerto MIDI virtual "tele-sink" e imprime lo que recibe
//! durante N segundos, con el tiempo relativo al primer mensaje.
//! `cargo run -p telecomposer --example midi_sink -- <segundos>`
use midir::MidiInput;
use midir::os::unix::VirtualInput;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Log = Arc<Mutex<Vec<(Instant, Vec<u8>)>>>;

fn main() {
    let secs: f64 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(5.0);
    let log: Log = Arc::default();
    let sink = Arc::clone(&log);
    let _conn = MidiInput::new("tele-sink")
        .unwrap()
        .create_virtual("tele-sink", move |_, bytes, _| sink.lock().unwrap().push((Instant::now(), bytes.to_vec())), ())
        .unwrap();
    std::thread::sleep(Duration::from_secs_f64(secs));
    let log = log.lock().unwrap();
    let Some(t0) = log.first().map(|e| e.0) else {
        println!("no llegó nada");
        return;
    };
    let notes: Vec<_> = log.iter().filter(|(_, b)| b[0] & 0xF0 == 0x90).collect();
    for (t, b) in log.iter().filter(|(_, b)| b[0] != 0xF8).take(12) {
        println!("{:>8.1} ms  {:02X?}", (*t - t0).as_secs_f64() * 1000.0, b);
    }
    let gaps: Vec<f64> = notes.windows(2).map(|w| (w[1].0 - w[0].0).as_secs_f64() * 1000.0).collect();
    println!("note ons: {} · intervalos (ms): {:.1?}", notes.len(), gaps);
}
