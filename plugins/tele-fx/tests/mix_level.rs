//! El MIX de chorus y flanger no hace caer el nivel: con la mezcla de
//! potencia constante, lo que sale suena tan fuerte como lo que entra en todo
//! el recorrido (con una mezcla lineal, a la mitad bajaba unos 3 dB).
use teleplug::{Instance, Registry, Transport};

/// Nivel de salida respecto de la entrada, en dB, con ruido blanco estéreo.
fn level_db(id: &str, set: &[(&str, f32)], mono: bool) -> f32 {
    let mut reg = Registry::default();
    tele_fx::register(&mut reg);
    let f = reg.get(reg.find(id).unwrap()).unwrap();
    let mut inst: Box<dyn Instance> = f.instantiate(48_000.0, 512).unwrap();
    for &(name, v) in set {
        inst.set_param(f.descriptor.param_index(name).unwrap(), v);
    }
    let t = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
    // Ruido de un generador congruencial: siempre el mismo.
    let mut seed = 12_345u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    };
    let (mut pin, mut pout) = (0.0f64, 0.0f64);
    for block in 0..400 {
        let x: Vec<f32> = (0..512).map(|_| noise() * 0.5).collect();
        let y: Vec<f32> = if mono { x.clone() } else { (0..512).map(|_| noise() * 0.5).collect() };
        let (mut l, mut r) = (x.clone(), y.clone());
        inst.process(&mut l, &mut r, &t);
        // El primer medio segundo, mientras se llenan las líneas, no cuenta.
        if block >= 50 {
            pin += x.iter().chain(&y).map(|v| (*v as f64).powi(2)).sum::<f64>();
            pout += l.iter().chain(&r).map(|v| (*v as f64).powi(2)).sum::<f64>();
        }
    }
    10.0 * (pout / pin).log10() as f32
}

#[test]
fn chorus_and_flanger_keep_the_level_all_along_the_mix() {
    // Los ajustes con que se notaba la caída.
    let chorus = [("del", 20.5), ("dep", 10.0), ("spd", 3.58), ("fb", 0.0), ("wid", 100.0), ("taps", 2.0), ("fblp", 6040.0)];
    let flanger = [("del", 2.03), ("dep", 16.0), ("spd", 3.76), ("fb", 22.0), ("wid", 44.0)];
    for (id, set) in [("tele.chorus", &chorus[..]), ("tele.flanger", &flanger[..])] {
        for mix in [0.0, 25.0, 50.0, 80.0, 100.0] {
            let mut all = set.to_vec();
            all.push(("mix", mix));
            // Estéreo (los dos canales distintos) y mono (iguales).
            for mono in [false, true] {
                let db = level_db(id, &all, mono);
                if std::env::var("SHOW").is_ok() {
                    eprintln!("{id} MIX {mix} mono {mono}: {db:+.2} dB");
                }
                assert!(db.abs() < 1.0 || std::env::var("SHOW").is_ok(), "{id} con MIX {mix} (mono {mono}): {db:+.2} dB");
            }
        }
    }
}
