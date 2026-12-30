//! Costo del sandbox: el mismo plugin nativo y en WebAssembly.
//! `cargo run --release -p teleplug-wasm --example bench -- <plugin.wasm>`
//! (sin argumento usa el bitcrusher de ejemplo ya compilado).

use std::time::Instant;
use teleplug::{Faults, Instance, Plugin, Transport};

fn time(inst: &mut dyn Instance) -> f64 {
    let t = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
    inst.set_param(0, 6.0);
    inst.set_param(1, 4.0);
    let (mut l, mut r) = (vec![0.3f32; 256], vec![-0.3f32; 256]);
    let blocks = 20_000;
    let start = Instant::now();
    for i in 0..blocks {
        l[i % 256] = (i as f32 * 0.01).sin();
        inst.process(&mut l, &mut r, &t);
    }
    start.elapsed().as_secs_f64() * 1e6 / blocks as f64
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or("target/wasm32-unknown-unknown/release/tele_bitcrush.wasm".into());
    let wasm = teleplug_wasm::WasmPlugin::from_file(path.as_ref()).expect("plugin");
    let mut w = wasm.instantiate(48_000.0, 256, &Faults::default()).unwrap();
    let mut n = tele_bitcrush::Bitcrush::new(48_000.0, 256);
    let (tn, tw) = (time(&mut n), time(&mut w));
    println!("bloque de 256: nativo {tn:.2} µs · wasm {tw:.2} µs · ×{:.1}", tw / tn);
}
