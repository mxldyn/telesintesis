//! Piezas de los efectos de modulación (flanger y chorus): una línea de
//! retardo que se lee en cualquier punto y un LFO senoidal.

/// Línea de retardo circular con lectura interpolada.
pub(crate) struct Line {
    buf: Vec<f32>,
    write: usize,
}

impl Line {
    pub(crate) fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(4)], write: 0 }
    }

    pub(crate) fn len(&self) -> usize {
        self.buf.len()
    }

    /// Lo que entró hace `delay` samples (1 = el último escrito), con
    /// interpolación cúbica (Hermite) entre cuatro samples: la lineal apaga
    /// los agudos cuando el retardo se mueve.
    #[inline]
    pub(crate) fn read(&self, delay: f32) -> f32 {
        let n = self.buf.len();
        let pos = self.write as f32 + 2.0 * n as f32 - delay;
        let i = pos as usize;
        let f = pos - i as f32;
        let at = |k: usize| self.buf[(i + n + k - 1) % n];
        let (y0, y1, y2, y3) = (at(0), at(1), at(2), at(3));
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * f + c2) * f + c1) * f + y1
    }

    #[inline]
    pub(crate) fn write(&mut self, x: f32) {
        self.buf[self.write] = x;
        self.write = (self.write + 1) % self.buf.len();
    }

    pub(crate) fn clear(&mut self) {
        self.buf.fill(0.0);
    }
}

/// Cuánto del seco y cuánto del procesado para un MIX (0..1): potencia
/// constante (coseno y seno), así el nivel no cae en el medio del recorrido
/// como con una mezcla lineal (que a la mitad baja 3 dB).
pub(crate) fn mix_gains(mix: f32) -> (f32, f32) {
    let angle = mix.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    (angle.cos(), angle.sin())
}

/// Lo mismo con la llave SEND a la vista: (seco, lo que entra al efecto, lo
/// que sale de él). Sin SEND es la mezcla de siempre. Con SEND, MIX es el
/// envío de una consola: el seco pasa entero, MIX dice cuánto entra al
/// efecto y lo que sale va entero; al cerrarlo, lo que ya entró sigue
/// sonando hasta apagarse solo.
pub(crate) fn mix_or_send(mix: f32, send: bool) -> (f32, f32, f32) {
    if send {
        (1.0, mix.clamp(0.0, 1.0), 1.0)
    } else {
        let (dry, wet) = mix_gains(mix);
        (dry, 1.0, wet)
    }
}

/// LFO senoidal; la fase va de 0 a 1.
#[derive(Default)]
pub(crate) struct Lfo {
    phase: f32,
}

impl Lfo {
    /// El valor (-1..1) corrido `offset` vueltas.
    #[inline]
    pub(crate) fn at(&self, offset: f32) -> f32 {
        ((self.phase + offset) * std::f32::consts::TAU).sin()
    }

    #[inline]
    pub(crate) fn advance(&mut self, step: f32) {
        self.phase = (self.phase + step).fract();
    }
}
