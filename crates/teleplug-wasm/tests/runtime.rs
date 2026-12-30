//! El runtime WASM hace cumplir las reglas del estándar.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use teleplug::{Faults, Instance, Plugin, Transport};
use teleplug_wasm::{WasmPlugin, check};

const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

/// Compila el bitcrusher de ejemplo a wasm (si hace falta) y devuelve la ruta.
fn bitcrush_wasm() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let status = std::process::Command::new(env!("CARGO"))
        .args(["build", "-q", "-p", "tele-bitcrush", "--release", "--target", "wasm32-unknown-unknown"])
        .current_dir(&root)
        .status()
        .expect("cargo");
    assert!(status.success(), "no compiló el plugin de ejemplo (¿falta `rustup target add wasm32-unknown-unknown`?)");
    root.join("target/wasm32-unknown-unknown/release/tele_bitcrush.wasm")
}

fn noise(n: usize, seed: u32) -> Vec<f32> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 8) as f32 / (1 << 23) as f32 - 1.0
        })
        .collect()
}

#[test]
fn wasm_plugin_matches_its_native_build() {
    let wasm = WasmPlugin::from_file(&bitcrush_wasm()).unwrap();
    assert_eq!(wasm.descriptor, tele_bitcrush::Bitcrush::descriptor());
    check(&wasm).unwrap();

    let faults = Faults::default();
    let mut a: Box<dyn Instance> = Box::new(wasm.instantiate(48_000.0, 256, &faults).unwrap());
    let mut b: Box<dyn Instance> = Box::new(tele_bitcrush::Bitcrush::new(48_000.0, 256));
    for inst in [&mut a, &mut b] {
        inst.set_param(0, 4.0);
        inst.set_param(1, 6.0);
    }
    let (mut al, mut ar) = (noise(1000, 1), noise(1000, 2));
    let (mut bl, mut br) = (al.clone(), ar.clone());
    // Bloques desparejos: 256 + 256 + 256 + 232.
    for (s, e) in [(0, 256), (256, 512), (512, 768), (768, 1000)] {
        a.process(&mut al[s..e], &mut ar[s..e], &T);
        b.process(&mut bl[s..e], &mut br[s..e], &T);
    }
    assert_eq!(al, bl);
    assert_eq!(ar, br);
    assert_eq!(faults.load(Ordering::Relaxed), 0);
}

/// Plugin mínimo en WAT: copia el audio salvo lo que haga `body` en tp_process.
fn wat_plugin(abi: i32, extra: &str, body: &str) -> Vec<u8> {
    let desc = r#"{"id":"test.wat","name":"Wat","version":"1.0.0","author":"t","description":"","params":[]}"#;
    let len = desc.len();
    let data = desc.replace('"', "\\22");
    let text = format!(
        r#"(module
          {extra}
          (memory (export "memory") 1)
          (data (i32.const 64) "{data}")
          (func (export "tp_abi") (result i32) i32.const {abi})
          (func (export "tp_descriptor") (result i32) i32.const 64)
          (func (export "tp_descriptor_len") (result i32) i32.const {len})
          (func (export "tp_new") (param f32 i32) (result i32) i32.const 8)
          (func (export "tp_buffer") (param i32 i32) (result i32)
            (i32.add (i32.const 1024) (i32.mul (local.get 1) (i32.const 16384))))
          (func (export "tp_set_param") (param i32 i32 f32))
          (func (export "tp_process") (param i32 i32 f64 f64 i32) (result i32) {body} i32.const 0)
          (func (export "tp_reset") (param i32)))"#
    );
    wat::parse_str(text).unwrap()
}

fn run_once(bytes: &[u8]) -> (Vec<f32>, Faults, bool) {
    let p = WasmPlugin::from_bytes(bytes).unwrap();
    let faults = Faults::default();
    let mut fx = p.instantiate(48_000.0, 256, &faults).unwrap();
    let (mut l, mut r) = (vec![0.5; 256], vec![0.5; 256]);
    fx.process(&mut l, &mut r, &T);
    // Segunda pasada: si quedó en bypass, el audio pasa seco.
    let (mut l2, mut r2) = (vec![0.25; 256], vec![0.25; 256]);
    fx.process(&mut l2, &mut r2, &T);
    assert_eq!(l2, vec![0.25; 256]);
    (l, faults, fx.bypassed())
}

#[test]
fn well_behaved_wat_plugin_passes_audio() {
    let (out, faults, bypassed) = run_once(&wat_plugin(1, "", ""));
    assert_eq!(out, vec![0.5; 256]);
    assert!(!bypassed && faults.load(Ordering::Relaxed) == 0);
}

#[test]
fn endless_loop_is_cut_by_the_budget() {
    let start = std::time::Instant::now();
    let (out, faults, bypassed) = run_once(&wat_plugin(1, "", "(loop br 0)"));
    assert!(bypassed && faults.load(Ordering::Relaxed) == 1);
    assert_eq!(out, vec![0.0; 256], "el bloque que falló sale en silencio");
    assert!(start.elapsed().as_millis() < 200, "tardó {:?}", start.elapsed());
}

#[test]
fn memory_cannot_grow_while_processing() {
    // memory.grow devuelve -1 si el host lo niega; el plugin entonces trapea.
    let body = "(if (i32.eq (memory.grow (i32.const 1)) (i32.const -1)) (then unreachable))";
    let (_, faults, bypassed) = run_once(&wat_plugin(1, "", body));
    assert!(bypassed && faults.load(Ordering::Relaxed) == 1);
}

#[test]
fn rejects_imports_and_other_abis() {
    let imports = wat_plugin(1, r#"(import "env" "now" (func))"#, "");
    assert!(WasmPlugin::from_bytes(&imports).unwrap_err().contains("import"));
    let abi = wat_plugin(2, "", "");
    assert!(WasmPlugin::from_bytes(&abi).unwrap_err().contains("ABI"));
}
