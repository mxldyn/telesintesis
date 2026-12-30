use teleplug::eq3::{self, Eq3};
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

/// Ecualizador de DJ: tres bandas (graves, medios, agudos), cada una desde
/// desaparecer del todo (0 %) hasta +6 dB (100 %); en 50 % no actúa. Es el
/// mismo de los canales del mixer, con los cruces a elección (`XLO`, `XHI`).
/// Con las tres en 50 % no toca nada.
pub struct DjEq {
    sample_rate: f32,
    eq: Eq3,
    low_hz: f32,
    high_hz: f32,
}

impl Plugin for DjEq {
    fn descriptor() -> Descriptor {
        let band = |id: &str, label: &str, name: &str| ParamInfo::linear(id, label, name, 0.0, 100.0, 50.0).unit(Unit::Percent).snaps(&[(0.0, "KILL"), (50.0, "FLAT")]);
        Descriptor {
            graph: None,
            links: vec![],
            id: "tele.djeq".into(),
            name: "DJ EQ".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Ecualizador de mixer de DJ: tres bandas que llegan a cortar del todo".into(),
            params: vec![
                band("low", "LOW", "Graves: 0 % los saca, 50 % no actúa, 100 % +6 dB"),
                band("mid", "MID", "Medios: 0 % los saca, 50 % no actúa, 100 % +6 dB"),
                band("high", "HIGH", "Agudos: 0 % los saca, 50 % no actúa, 100 % +6 dB"),
                ParamInfo::exp("xlo", "XLO", "Dónde se cruzan graves y medios", 80.0, 800.0, eq3::LOW_HZ).unit(Unit::Hz),
                ParamInfo::exp("xhi", "XHI", "Dónde se cruzan medios y agudos", 1000.0, 8000.0, eq3::HIGH_HZ).unit(Unit::Hz),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        Self { sample_rate, eq: Eq3::default(), low_hz: eq3::LOW_HZ, high_hz: eq3::HIGH_HZ }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            // El medio exacto es «no actúa».
            0..=2 => self.eq.target[index] = if (value - 50.0).abs() < 0.05 { 1.0 } else { eq3::gain(value / 100.0) },
            3 => self.low_hz = value.clamp(80.0, 800.0),
            4 => self.high_hz = value.clamp(1000.0, 8000.0),
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], _t: &Transport) -> Status {
        self.eq.process(left, right, self.sample_rate, self.low_hz, self.high_hz);
        Status { silent: false }
    }

    fn reset(&mut self) {
        self.eq.settle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: false };

    fn energy(fx: &mut DjEq, hz: f32) -> f32 {
        let mut sum = 0.0;
        for block in 0..60 {
            let mut l: Vec<f32> = (0..256).map(|f| (std::f32::consts::TAU * hz * (block * 256 + f) as f32 / 48_000.0).sin()).collect();
            let mut r = l.clone();
            fx.process(&mut l, &mut r, &T);
            if block >= 30 {
                sum += l.iter().chain(&r).map(|x| x * x).sum::<f32>();
            }
        }
        sum
    }

    #[test]
    fn each_band_can_be_killed_and_flat_touches_nothing() {
        let flat = energy(&mut DjEq::new(48_000.0, 256), 60.0);
        // Graves en 0 %: el bajo desaparece y los agudos quedan.
        let mut fx = DjEq::new(48_000.0, 256);
        fx.set_param(0, 0.0);
        assert!(energy(&mut fx, 60.0) < flat * 0.001);
        assert!(energy(&mut fx, 9000.0) > flat * 0.9);
        // Todo en 50 %: sale exactamente lo que entra.
        let mut fx = DjEq::new(48_000.0, 256);
        let (mut l, mut r) = ([0.3f32; 64], [-0.2f32; 64]);
        fx.process(&mut l, &mut r, &T);
        assert!(l == [0.3; 64] && r == [-0.2; 64]);
        // Agudos en 100 %: +6 dB (el doble de amplitud, cuatro veces la energía).
        let mut fx = DjEq::new(48_000.0, 256);
        fx.set_param(2, 100.0);
        let got = energy(&mut fx, 12_000.0) / flat;
        assert!((got - 4.0).abs() < 0.4, "{got}");
    }
}
