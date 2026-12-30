//! Ayudas para autores de plugins.

/// Valor suavizado con un filtro de un polo (evita "zipper" al mover perillas).
#[derive(Clone, Copy, Debug)]
pub struct Smoothed {
    current: f32,
    target: f32,
    coef: f32,
}

impl Smoothed {
    /// `time_ms`: tiempo hasta ~63% del salto.
    pub fn new(value: f32, sample_rate: f32, time_ms: f32) -> Self {
        let coef = 1.0 - (-1.0 / (time_ms.max(0.01) * 0.001 * sample_rate)).exp();
        Self { current: value, target: value, coef }
    }

    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    /// Salta al valor sin suavizar.
    pub fn reset(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }

    #[inline]
    pub fn tick(&mut self) -> f32 {
        self.current += (self.target - self.current) * self.coef;
        self.current
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn is_settled(&self) -> bool {
        (self.target - self.current).abs() < 1e-5
    }
}
