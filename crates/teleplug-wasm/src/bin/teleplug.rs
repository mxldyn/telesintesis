//! Herramienta para autores de plugins.
//!
//! ```text
//! teleplug check   plugin.wasm   valida y mide (lo mismo que hace el host al cargarlo)
//! teleplug install plugin.wasm   valida y copia a ~/.telesintesis/plugins/
//! teleplug list                  plugins instalados
//! ```

use std::path::Path;
use std::process::ExitCode;
use teleplug::ParamKind;
use teleplug_wasm::{BUDGET_MS, CHECK_BLOCK, WasmPlugin, check, user_dir};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["check", path] => run_check(Path::new(path)).map(|_| ()),
        ["install", path] => install(Path::new(path)),
        ["list"] => list(),
        _ => Err("uso: teleplug check|install <plugin.wasm> · teleplug list".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("✗ {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_check(path: &Path) -> Result<WasmPlugin, String> {
    let p = WasmPlugin::from_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let d = &p.descriptor;
    println!("{} — {} {} ({})", d.id, d.name, d.version, d.author);
    if !d.description.is_empty() {
        println!("  {}", d.description);
    }
    for (i, info) in d.params.iter().enumerate() {
        let range = match &info.kind {
            ParamKind::Linear { min, max } => format!("lineal {} … {}", info.format(*min), info.format(*max)),
            ParamKind::Exp { min, max } => format!("exp {} … {}", info.format(*min), info.format(*max)),
            ParamKind::Choice { options } => options.join(" | "),
            ParamKind::Toggle => "on/off".into(),
        };
        let page = if i < 6 { "" } else { "  (fuera de la página de 6)" };
        println!("  {:>2} {:<6} {:<24} {range}  · por defecto {}{page}", i, info.label, info.name, info.format(info.default));
    }
    let r = check(&p)?;
    // Duración real del bloque a 48 kHz, en µs.
    let block_us = CHECK_BLOCK as f64 / 48_000.0 * 1e6;
    println!(
        "✓ pasa: bloque de {CHECK_BLOCK} frames en {:.1} µs promedio, {:.1} µs peor ({:.2}% del tiempo real; tope {BUDGET_MS} ms)",
        r.mean_us,
        r.worst_us,
        r.mean_us / block_us * 100.0
    );
    Ok(p)
}

fn install(path: &Path) -> Result<(), String> {
    let p = run_check(path)?;
    let dir = user_dir().ok_or("no encuentro $HOME")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(format!("{}.wasm", p.descriptor.id));
    std::fs::copy(path, &dest).map_err(|e| e.to_string())?;
    println!("instalado en {}", dest.display());
    Ok(())
}

fn list() -> Result<(), String> {
    let dir = user_dir().ok_or("no encuentro $HOME")?;
    let mut reg = teleplug::Registry::default();
    let failed = teleplug_wasm::load_dir(&dir, &mut reg);
    println!("{}", dir.display());
    for f in reg.iter() {
        println!("  ✓ {} — {} {}", f.descriptor.id, f.descriptor.name, f.descriptor.version);
    }
    for (path, e) in failed {
        println!("  ✗ {}: {e}", path.display());
    }
    Ok(())
}
