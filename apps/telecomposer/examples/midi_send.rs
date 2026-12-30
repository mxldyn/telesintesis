//! Diagnóstico: crea un puerto MIDI virtual "tele-probe", espera y manda los CC
//! pedidos. `cargo run -p telecomposer --example midi_send -- <espera_s> <cc>=<valor> ...`
use midir::MidiOutput;
use midir::os::unix::VirtualOutput;
use std::time::Duration;

fn main() {
    let mut args = std::env::args().skip(1);
    let wait: f64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(2.0);
    let mut conn = MidiOutput::new("tele-probe").unwrap().create_virtual("tele-probe").unwrap();
    std::thread::sleep(Duration::from_secs_f64(wait));
    for a in args {
        let (cc, v) = a.split_once('=').unwrap();
        conn.send(&[0xB0, cc.parse().unwrap(), v.parse().unwrap()]).unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_secs(2));
}
