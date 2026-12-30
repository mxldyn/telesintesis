//! Ecualizador de tres bandas como el de un mixer de DJ: graves, medios y
//! agudos, cada banda desde desaparecer del todo hasta +6 dB. Lo usan los
//! canales del mixer y el efecto DJ EQ.

/// Dónde se cruzan las bandas si nadie dice otra cosa, en Hz.
pub const LOW_HZ: f32 = 250.0;
pub const HIGH_HZ: f32 = 2500.0;

/// Las ganancias suavizadas se dan por llegadas a esta distancia.
const SETTLED: f32 = 1e-5;

/// Ganancia de una banda para la posición de su perilla (0..1): en el medio
/// no actúa, al mínimo la banda desaparece y al máximo sube 6 dB.
pub fn gain(pos: f32) -> f32 {
    let p = pos.clamp(0.0, 1.0);
    if p < 0.5 { (2.0 * p).powf(2.5) } else { 10f32.powf(6.0 * (2.0 * p - 1.0) / 20.0) }
}

/// Un filtro de segundo orden (Butterworth) y su memoria.
#[derive(Clone, Copy)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
}

impl Biquad {
    /// Pasa-bajos (o pasa-altos, con `high`) en `hz`.
    fn new(hz: f32, rate: f32, high: bool) -> Self {
        let w = std::f32::consts::TAU * (hz / rate.max(1.0)).min(0.45);
        let (sin, cos) = w.sin_cos();
        let alpha = sin / std::f32::consts::SQRT_2;
        let a0 = 1.0 + alpha;
        let b = if high { [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0] } else { [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0] };
        Self { b: b.map(|v| v / a0), a: [-2.0 * cos / a0, (1.0 - alpha) / a0] }
    }

    /// Dos seguidos (24 dB por octava, Linkwitz-Riley): `z` es la memoria de ambos.
    #[inline]
    fn twice(&self, x: f32, z: &mut [f32]) -> f32 {
        let mut v = x;
        for s in z.as_chunks_mut::<2>().0 {
            let y = self.b[0] * v + s[0];
            s[0] = self.b[1] * v - self.a[0] * y + s[1];
            s[1] = self.b[2] * v - self.a[1] * y;
            v = y;
        }
        v
    }
}

/// Memoria de los filtros de un lado: seis pares.
type State = [f32; 24];

/// El ecualizador, estéreo.
#[derive(Clone)]
pub struct Eq3 {
    /// Ganancia pedida de graves, medios y agudos (1 = no actúa).
    pub target: [f32; 3],
    /// Por dónde va la ganancia suavizada.
    now: [f32; 3],
    state: [State; 2],
    /// Cuánto de lo ecualizado sale (0 = la señal pasa sin tocar): entra y
    /// sale fundiendo, sin chasquido.
    wet: f32,
}

impl Default for Eq3 {
    fn default() -> Self {
        Self { target: [1.0; 3], now: [1.0; 3], state: [[0.0; 24]; 2], wet: 0.0 }
    }
}

impl Eq3 {
    /// Sin señal: las ganancias saltan a lo pedido y los filtros se vacían.
    pub fn settle(&mut self) {
        (self.now, self.state) = (self.target, [[0.0; 24]; 2]);
        self.wet = if self.target == [1.0; 3] { 0.0 } else { 1.0 };
    }

    /// Ecualiza el bloque, con las bandas cruzándose en `low_hz` y `high_hz`.
    /// Con todo en el medio no hace nada.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], rate: f32, low_hz: f32, high_hz: f32) {
        let to = if self.target == [1.0; 3] && self.now == [1.0; 3] { 0.0 } else { 1.0 };
        if to == 0.0 && self.wet == 0.0 {
            return;
        }
        let (start, wet) = (self.now, (self.wet, to));
        side(left, &mut self.state[0], &mut self.now, self.target, wet, rate, (low_hz, high_hz));
        self.now = start;
        side(right, &mut self.state[1], &mut self.now, self.target, wet, rate, (low_hz, high_hz));
        self.wet = to;
        if to == 0.0 {
            self.state = [[0.0; 24]; 2];
        }
    }
}

/// Un lado: parte `buf` en graves, medios y agudos con cruces de 24 dB por
/// octava (en los Hz de `cross`) y los vuelve a juntar con las ganancias
/// `now`, que se van acercando a `target`. `wet` va de su primer valor al
/// segundo a lo largo del bloque.
fn side(buf: &mut [f32], z: &mut State, now: &mut [f32; 3], target: [f32; 3], wet: (f32, f32), rate: f32, cross: (f32, f32)) {
    let (low_hz, high_hz) = cross;
    let (lo_lp, lo_hp) = (Biquad::new(low_hz, rate, false), Biquad::new(low_hz, rate, true));
    let (hi_lp, hi_hp) = (Biquad::new(high_hz, rate, false), Biquad::new(high_hz, rate, true));
    let [mut gl, mut gm, mut gh] = *now;
    let (n, (from, to)) = (buf.len().max(1) as f32, wet);
    for (f, x) in buf.iter_mut().enumerate() {
        gl += (target[0] - gl) * 0.002;
        gm += (target[1] - gm) * 0.002;
        gh += (target[2] - gh) * 0.002;
        let low = lo_lp.twice(*x, &mut z[0..4]);
        let rest = lo_hp.twice(*x, &mut z[4..8]);
        let mid = hi_lp.twice(rest, &mut z[8..12]);
        let high = hi_hp.twice(rest, &mut z[12..16]);
        // Los graves pasan por el mismo giro de fase que el cruce de arriba
        // les da a los otros dos: así, con todo en el medio, la suma es pareja.
        let low = hi_lp.twice(low, &mut z[16..20]) + hi_hp.twice(low, &mut z[20..24]);
        let w = from + (to - from) * (f as f32 + 1.0) / n;
        *x += (low * gl + mid * gm + high * gh - *x) * w;
    }
    // Sin esto, números diminutos frenan los filtros cuando queda en silencio.
    for v in z.iter_mut() {
        if v.abs() < 1e-20 {
            *v = 0.0;
        }
    }
    for (g, t) in [&mut gl, &mut gm, &mut gh].into_iter().zip(target) {
        if (*g - t).abs() < SETTLED {
            *g = t;
        }
    }
    *now = [gl, gm, gh];
}

