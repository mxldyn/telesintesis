//! Prueba a mano: `probe scan <bundle>` · `probe load <bundle> [n]` ·
//! `probe all <carpeta>` (escanea cada bundle en un proceso aparte).
use std::path::Path;
use std::time::Duration;
use tele_vst::{Plugin, scan};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(scan::SCAN_FLAG) {
        scan::child_main(Path::new(&args[2]));
    }
    match args.get(1).map(String::as_str) {
        Some("scan") => println!("{:#?}", scan::scan_file(Path::new(&args[2]))),
        Some("all") => {
            let exe = std::env::current_exe().unwrap();
            for b in scan::find_bundles(&[args[2].clone().into()]) {
                let t = std::time::Instant::now();
                match scan::scan_in_child(&exe, &b, Duration::from_secs(20)) {
                    Ok(v) => println!("{:5.1}s {} → {}", t.elapsed().as_secs_f32(), b.display(), v.iter().map(|p| format!("{} [{}]{}", p.name, p.vendor, if p.instrument { " (inst)" } else { "" })).collect::<Vec<_>>().join(" · ")),
                    Err(e) => println!("{:5.1}s {} ✗ {e}", t.elapsed().as_secs_f32(), b.display()),
                }
            }
        }
        Some("load") => {
            let found = scan::scan_file(Path::new(&args[2])).expect("scan");
            let info = &found[args.get(3).and_then(|n| n.parse().ok()).unwrap_or(0)];
            println!("{} [{}] {}", info.name, info.vendor, info.id());
            let mut p = Plugin::load(info, 48_000.0, 512).expect("load");
            let usable = p.params().iter().filter(|p| p.usable).count();
            println!("params {} ({} usable), editor {}", p.params().len(), usable, p.has_editor());
            for i in 0..p.params().len().min(6) {
                println!("  {i}: {} = {:.3} «{}»", p.params()[i].name, p.get(i), p.text(i));
            }
            let mut inst = p.instance();
            let t = teleplug::Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
            let (mut inp, mut out) = (0.0f64, 0.0f64);
            for b in 0..100 {
                let mut l: Vec<f32> = (0..512).map(|i| ((b * 512 + i) as f32 * 0.05).sin() * 0.5).collect();
                let mut r = l.clone();
                inp += l.iter().map(|s| (*s as f64).powi(2)).sum::<f64>();
                inst.process(&mut l, &mut r, &t);
                out += l.iter().chain(&r).map(|s| (*s as f64).powi(2)).sum::<f64>() / 2.0;
            }
            println!("rms in {:.4} out {:.4}", (inp / 51200.0).sqrt(), (out / 51200.0).sqrt());
            let state = p.state();
            println!("state {} bytes", state.len());
            if !p.params().is_empty() {
                let k = (0..p.params().len()).find(|&i| p.params()[i].usable).unwrap_or(0);
                let before = p.get(k);
                p.set(k, if before > 0.5 { 0.1 } else { 0.9 });
                let mut l = vec![0.0; 512];
                let mut r = vec![0.0; 512];
                inst.process(&mut l, &mut r, &t);
                let moved = p.get(k);
                println!("set {k}: {before:.3} → {moved:.3}; restore: {:?} → {:.3}", p.set_state(&state), p.get(k));
            }
            drop(inst);
            drop(p);
            println!("closed");
        }
        _ => eprintln!("probe scan|load|all …"),
    }
}
