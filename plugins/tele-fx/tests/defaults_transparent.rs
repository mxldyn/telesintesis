//! Con sus valores por defecto (pasados por la cuantización 0..127 de un host
//! como teletrack), los efectos de fábrica no tocan la señal seca.
use teleplug::{Instance, Registry, Transport};

#[test]
fn factory_effects_are_transparent_at_defaults() {
    let mut reg = Registry::default();
    tele_fx::register(&mut reg);
    let t = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
    for f in reg.iter() {
        let mut inst: Box<dyn Instance> = f.instantiate(48_000.0, 512).unwrap();
        for (i, p) in f.descriptor.params.iter().enumerate() {
            let v = (p.to_norm(p.default) * 127.0).round() / 127.0;
            inst.set_param(i, p.to_plain(v));
        }
        let x: Vec<f32> = (0..512).map(|i| ((i * 7919) % 1000) as f32 / 1000.0 - 0.5).collect();
        let (mut l, mut r) = (x.clone(), x.clone());
        inst.process(&mut l, &mut r, &t);
        let err = l.iter().zip(&x).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(err < 1e-6, "{} altera la señal seca (error máx {err})", f.descriptor.id);
    }
}
