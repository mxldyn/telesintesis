//! Carga un plugin, lo hace procesar y lo cierra, tres veces: para ver que
//! cerrar no rompe nada. `dropit <bundle> <nombre> [x]` (con `x`, la
//! instancia de audio es lo último que se suelta).
use std::path::Path;
use tele_vst::{Plugin, scan};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let found = scan::scan_file(Path::new(&a[1])).expect("escanea");
    let info = found.iter().find(|p| p.name == a[2]).expect("está");
    let last = a.get(3).is_some();
    for round in 0..3 {
        let mut plugin = Plugin::load(info, 48_000.0, 256).expect("carga");
        let state = plugin.state();
        plugin.set_state(&state).expect("estado");
        let mut instance = plugin.instance();
        let t = teleplug::Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
        for _ in 0..20 {
            instance.process(&mut [0.1; 256], &mut [0.1; 256], &t);
        }
        if last {
            drop(plugin);
            drop(instance);
        } else {
            drop(instance);
            drop(plugin);
        }
        eprintln!("vuelta {round}: cerrado");
    }
}
