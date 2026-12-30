use serde::{Deserialize, Serialize};

/// Forma del rango de un parámetro.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ParamKind {
    Linear { min: f32, max: f32 },
    /// Exponencial (frecuencias, tiempos). `min > 0`.
    Exp { min: f32, max: f32 },
    /// Lista de opciones; el valor es el índice.
    Choice { options: Vec<String> },
    Toggle,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
    None,
    Hz,
    Ms,
    Seconds,
    Db,
    Percent,
    Semitones,
    /// Semicorcheas al tempo actual.
    Steps,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ParamInfo {
    pub id: String,
    /// Hasta 4 caracteres, para pantallas chicas.
    pub label: String,
    pub name: String,
    pub kind: ParamKind,
    #[serde(default)]
    pub unit: Unit,
    /// En unidades reales.
    pub default: f32,
    /// Valores con nombre a los que el control se pega (ver [`Snap`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snaps: Vec<Snap>,
}

/// Un valor al que el control se pega: cuando la perilla cae a menos de medio
/// paso de 7 bits de `value`, el parámetro vale exactamente `value` y se
/// muestra como `label` (por ejemplo, 5.333 pasos = "1/3").
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Snap {
    pub value: f32,
    pub label: String,
}

/// A qué distancia (en 0..1) de un [`Snap`] el control se pega a él.
const SNAP_REACH: f32 = 0.5 / 127.0 + 1e-6;

impl ParamInfo {
    fn new(id: &str, label: &str, name: &str, kind: ParamKind, default: f32) -> Self {
        Self { id: id.into(), label: label.into(), name: name.into(), kind, unit: Unit::None, default, snaps: Vec::new() }
    }

    pub fn linear(id: &str, label: &str, name: &str, min: f32, max: f32, default: f32) -> Self {
        Self::new(id, label, name, ParamKind::Linear { min, max }, default)
    }

    pub fn exp(id: &str, label: &str, name: &str, min: f32, max: f32, default: f32) -> Self {
        Self::new(id, label, name, ParamKind::Exp { min, max }, default)
    }

    pub fn choice(id: &str, label: &str, name: &str, options: &[&str], default: usize) -> Self {
        let options = options.iter().map(|s| s.to_string()).collect();
        Self::new(id, label, name, ParamKind::Choice { options }, default as f32)
    }

    pub fn toggle(id: &str, label: &str, name: &str, default: bool) -> Self {
        Self::new(id, label, name, ParamKind::Toggle, default as u8 as f32)
    }

    /// Valores con nombre a los que el control se pega.
    pub fn snaps(mut self, snaps: &[(f32, &str)]) -> Self {
        self.snaps = snaps.iter().map(|&(value, label)| Snap { value, label: label.into() }).collect();
        self
    }

    /// El [`Snap`] en el que está `plain`, si está en alguno.
    pub fn snap_at(&self, plain: f32) -> Option<&Snap> {
        self.snaps.iter().find(|s| (s.value - plain).abs() <= 1e-4 * (1.0 + plain.abs()))
    }

    pub fn unit(mut self, unit: Unit) -> Self {
        self.unit = unit;
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.is_empty() || self.label.is_empty() {
            return Err("id y label no pueden estar vacíos".into());
        }
        match &self.kind {
            ParamKind::Linear { min, max } if min.partial_cmp(max) != Some(std::cmp::Ordering::Less) => return Err("min >= max".into()),
            ParamKind::Exp { min, max } if !(*min > 0.0 && min < max) => return Err("exp necesita 0 < min < max".into()),
            ParamKind::Choice { options } if options.is_empty() => return Err("choice sin opciones".into()),
            _ => {}
        }
        let d = self.default;
        if (self.to_plain(self.to_norm(d)) - d).abs() > 1e-3 * (1.0 + d.abs()) {
            return Err(format!("default {d} fuera de rango"));
        }
        Ok(())
    }

    /// Cantidad de valores discretos, si los tiene.
    pub fn steps(&self) -> Option<usize> {
        match &self.kind {
            ParamKind::Choice { options } => Some(options.len()),
            ParamKind::Toggle => Some(2),
            _ => None,
        }
    }

    /// 0..1 → unidades reales.
    pub fn to_plain(&self, norm: f32) -> f32 {
        let n = norm.clamp(0.0, 1.0);
        if let Some(s) = self.snaps.iter().find(|s| (self.to_norm(s.value) - n).abs() <= SNAP_REACH) {
            return s.value;
        }
        match &self.kind {
            ParamKind::Linear { min, max } => min + (max - min) * n,
            ParamKind::Exp { min, max } => min * (max / min).powf(n),
            ParamKind::Choice { options } => (n * (options.len() - 1) as f32).round(),
            ParamKind::Toggle => n.round(),
        }
    }

    /// Unidades reales → 0..1.
    pub fn to_norm(&self, plain: f32) -> f32 {
        let n = match &self.kind {
            ParamKind::Linear { min, max } => (plain - min) / (max - min),
            ParamKind::Exp { min, max } => (plain.max(*min) / min).ln() / (max / min).ln(),
            ParamKind::Choice { options } => plain / (options.len().max(2) - 1) as f32,
            ParamKind::Toggle => plain,
        };
        n.clamp(0.0, 1.0)
    }

    /// Texto corto del valor, con unidad.
    pub fn format(&self, plain: f32) -> String {
        if let Some(s) = self.snap_at(plain) {
            return s.label.clone();
        }
        if let ParamKind::Choice { options } = &self.kind {
            return options.get(plain as usize).cloned().unwrap_or_default();
        }
        if let ParamKind::Toggle = self.kind {
            return if plain >= 0.5 { "ON" } else { "OFF" }.into();
        }
        let num = |v: f32| {
            if v.abs() >= 100.0 {
                format!("{v:.0}")
            } else if v.abs() >= 10.0 {
                format!("{v:.1}")
            } else {
                format!("{v:.2}")
            }
        };
        match self.unit {
            Unit::None => num(plain),
            Unit::Hz if plain >= 1000.0 => format!("{}k", num(plain / 1000.0)),
            Unit::Hz => format!("{}Hz", num(plain)),
            Unit::Ms => format!("{}ms", num(plain)),
            Unit::Seconds => format!("{}s", num(plain)),
            Unit::Db => format!("{}dB", num(plain)),
            Unit::Percent => format!("{plain:.0}%"),
            Unit::Semitones => format!("{plain:+.0}st"),
            // 3 → "3/16", 0.125 → "0.125/16": pasos musicales, sin ceros de más.
            Unit::Steps => {
                let v = format!("{plain:.3}");
                format!("{}/16", v.trim_end_matches('0').trim_end_matches('.'))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mappings_round_trip() {
        let p = ParamInfo::exp("f", "FREQ", "Frecuencia", 20.0, 20_000.0, 1000.0).unit(Unit::Hz);
        assert!((p.to_plain(0.0) - 20.0).abs() < 1e-3 && (p.to_plain(1.0) - 20_000.0).abs() < 1.0);
        assert!((p.to_plain(p.to_norm(1000.0)) - 1000.0).abs() < 0.1);
        assert_eq!(p.format(2500.0), "2.50k");
        let t = ParamInfo::linear("t", "TIME", "Tiempo", 0.125, 16.0, 3.0).unit(Unit::Steps);
        assert_eq!((t.format(3.0), t.format(0.125)), ("3/16".into(), "0.125/16".into()));
        // Con valores a los que pegarse: la perilla que cae al lado de un
        // tercio vale el tercio exacto y lleva su nombre.
        let t = t.snaps(&[(4.0, "1/4"), (16.0 / 3.0, "1/3")]);
        assert_eq!(t.to_plain(42.0 / 127.0), 16.0 / 3.0);
        assert_eq!((t.format(t.to_plain(42.0 / 127.0)), t.format(t.to_plain(31.0 / 127.0))), ("1/3".into(), "1/4".into()));
        assert_eq!(t.format(t.to_plain(40.0 / 127.0)), "5.125/16");
        assert_eq!((t.to_norm(16.0 / 3.0) * 127.0).round(), 42.0);
        let c = ParamInfo::choice("m", "MODE", "Modo", &["a", "b", "c"], 1);
        assert_eq!((c.to_plain(0.49), c.to_plain(0.51), c.format(2.0)), (1.0, 1.0, "c".into()));
        assert!(c.validate().is_ok());
    }

    #[test]
    fn rejects_bad_ranges() {
        assert!(ParamInfo::linear("x", "X", "X", 1.0, 0.0, 0.5).validate().is_err());
        assert!(ParamInfo::exp("x", "X", "X", 0.0, 10.0, 1.0).validate().is_err());
        assert!(ParamInfo::linear("x", "X", "X", 0.0, 1.0, 3.0).validate().is_err());
    }
}
