use crate::Sample;
use std::sync::Arc;

/// Rampa mínima de entrada/salida en frames para evitar clicks.
const MIN_RAMP: f32 = 64.0;

/// Cómo se dispara una voz.
#[derive(Clone, Copy, Debug)]
pub struct VoiceParams {
    /// Semitonos.
    pub pitch: f32,
    /// Inicio y largo como fracción del sample (0..1).
    pub start: f32,
    pub length: f32,
    /// Envolvente en segundos; `hold = None` sostiene hasta el final y
    /// `release` infinito no suelta nunca.
    pub attack: f32,
    pub hold: Option<f32>,
    pub release: f32,
    /// Caída después de HOLD, en segundos de pleno a cero: baja hasta el
    /// nivel de sustain a esa velocidad.
    pub decay: f32,
    /// Nivel (0..1) al que cae la envolvente después de HOLD, a la velocidad
    /// de `decay`. Desde ahí suelta hasta cero en el tiempo de `release`;
    /// con `release` infinito se queda en ese nivel. 0 = se apaga tras HOLD.
    pub sustain: f32,
    /// Ganancia lineal (p. ej. velocity).
    pub gain: f32,
    /// Velocidad de reproducción: 1 = normal, negativa = hacia atrás. Sin
    /// estirado cambia el tono junto con la velocidad. Con 0 la voz no suena.
    pub speed: f32,
    pub direction: Direction,
    /// Al llegar al borde del tramo vuelve a empezar (hasta que la envolvente
    /// o un corte la terminen).
    pub looping: bool,
    /// Con `looping`: el pedazo del tramo (inicio y fin, fracciones del
    /// sample) en el que se queda dando vueltas una vez que llega a un borde.
    /// `None` = el tramo entero. Así un tramo suena desde su inicio y, al
    /// llegar al final, repite sólo desde su punto de loop.
    pub loop_span: Option<(f32, f32)>,
    /// Estirado en tiempo real: el tiempo avanza a `tempo × speed` y el tono
    /// lo da sólo `pitch`.
    pub stretch: Stretch,
    /// Forma de las pendientes: ataque, caída y soltar.
    pub shapes: [Shape; 3],
    /// Razón de tempo a velocidad 1 (sólo con estirado).
    pub tempo: f32,
    /// Con `Stretch::Beat` y sin tabla de golpes: cada cuánto hay uno, como
    /// fracción del sample (0 = ninguno).
    pub grid: f32,
}

/// Cómo recorre la voz su tramo del sample.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Direction {
    #[default]
    Forward,
    Reverse,
    /// Ida y vuelta: sin loop, una vez cada una.
    PingPong,
}

/// Forma de una pendiente de la envolvente.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Shape {
    #[default]
    Linear,
    /// Exponencial: al caer baja rápido y deja una cola larga; al subir
    /// arranca despacio y acelera.
    Exp,
    /// Logarítmica: al caer se queda arriba y baja al final; al subir sube
    /// rápido y llega despacio.
    Log,
}

impl Shape {
    /// Curva sobre un nivel 0..1 (0 → 0, 1 → 1).
    #[inline]
    pub fn apply(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self {
            Shape::Linear => x,
            Shape::Exp => x * x * x,
            Shape::Log => 1.0 - (1.0 - x) * (1.0 - x) * (1.0 - x),
        }
    }
}

/// Algoritmo de estirado en tiempo real.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stretch {
    #[default]
    Off,
    /// Por golpes: el ataque de cada golpe suena tal cual, en su nuevo lugar, y
    /// lo que sigue se estira con granos hasta el golpe siguiente. Para
    /// baterías y percusión.
    Beat,
    /// Granos alineados por parecido (WSOLA). Para voces, bajos y líneas con
    /// tono claro.
    Tone,
    /// Granos largos con algo de desorden. Para pads, ambientes y ruido;
    /// aguanta estirar mucho y congelar.
    Texture,
    /// Espectral (una sesión de `timestretch` que la voz tiene instalada), para
    /// loops y mezclas completas. Sólo hacia adelante.
    Complex,
}

impl Default for VoiceParams {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            start: 0.0,
            length: 1.0,
            attack: 0.0,
            hold: None,
            release: 0.0,
            decay: 0.0,
            sustain: 0.0,
            gain: 1.0,
            speed: 1.0,
            direction: Direction::Forward,
            looping: false,
            loop_span: None,
            stretch: Stretch::Off,
            shapes: [Shape::Linear; 3],
            tempo: 1.0,
            grid: 0.0,
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Debug)]
enum Stage {
    #[default]
    Attack,
    Hold,
    Release,
    Sustain,
}

/// Un grano del estirado granular.
#[derive(Default, Clone, Copy)]
struct Grain {
    pos: f64,
    age: u32,
    on: bool,
}

/// Voz de reproducción de un sample con interpolación lineal y envolvente AHR.
///
/// Nunca suelta el último `Arc<Sample>` dentro del hilo de audio: el dueño
/// (la UI) mantiene siempre su propia referencia mientras la voz suena.
#[derive(Default)]
pub struct Voice {
    sample: Option<Arc<Sample>>,
    /// Puntero de tiempo: por dónde va la voz en el sample.
    pos: f64,
    /// Tramo que recorre: `[start, end]`, en frames.
    start: f64,
    end: f64,
    /// Avance del puntero de tiempo por frame de salida; el signo es el
    /// sentido actual.
    rate: f64,
    /// Avance a velocidad 1, sin signo; y el sentido (±1), que cambia con
    /// REV y con cada vuelta del ida y vuelta.
    unit: f64,
    /// Razón entre la frecuencia del sample y la de salida, de este disparo.
    sr_ratio: f64,
    flip: f64,
    speed: f32,
    ping_pong: bool,
    looping: bool,
    /// El pedazo en el que se queda dando vueltas (en frames), hasta que
    /// llega por primera vez a un borde: ahí pasa a ser su tramo.
    loop_span: Option<(f64, f64)>,
    /// Al volver al principio de un loop el audio pega un salto: lo que
    /// falta sumarle (izquierda y derecha) para que no haga clic, los frames
    /// que le quedan y su total; y lo último que leyó del sample.
    step: (f32, f32),
    step_left: u32,
    step_len: u32,
    last: (f32, f32),
    /// En ida y vuelta sin loop: ya dio la vuelta.
    turned: bool,
    stage: Stage,
    env: f32,
    attack_step: f32,
    hold_left: Option<u64>,
    release_step: f32,
    decay_step: f32,
    sustain: f32,
    gain: f32,
    /// Para mostrar por dónde va la envolvente: duración de HOLD, nivel de
    /// sustain pedido, y si ya soltó.
    hold_total: u64,
    hold_elapsed: u64,
    choked: bool,
    sustain_level: f32,
    released: bool,

    // Estirado en tiempo real.
    stretch: Stretch,
    shapes: [Shape; 3],
    /// Avance de lectura (tono), sin signo; y el del disparo, sobre el que
    /// se aplican los cambios de tono en vivo.
    pitch_rate: f64,
    base_pitch_rate: f64,
    transposed: f32,
    grains: [Grain; 2],
    /// CPLX: la sesión instalada y el tono (semitonos) con que se disparó la voz.
    cplx: Option<Box<crate::Cplx>>,
    semis0: f32,
    next_grain: usize,
    /// Largo de un grano y frames que faltan para el próximo.
    grain_len: u32,
    hop_left: u32,
    /// Granular: cuánto se busca (TONE) o se desordena (TEXT) el arranque de
    /// cada grano, y con cuántas muestras se compara; en frames del sample.
    reach: f64,
    compare: usize,
    seed: u32,
    /// Por golpes: los granos de antes del último golpe (que se apagan), hasta
    /// dónde leen (el golpe), frames de apagado que quedan y su total, próximo
    /// golpe y sentido con que se buscó.
    old_grains: [Grain; 2],
    old_read: f64,
    out_rate: f32,
    xfade: u32,
    xfade_len: u32,
    next_hit: f64,
    hit_dir: f64,
    /// Golpes del sample (fracciones 0..1, ordenadas), o cada cuánto suponerlos.
    hits: Option<Arc<Vec<f32>>>,
    grid: f64,
    /// Para buscar el empalme de cada grano sin releer el sample.
    splice: Splice,
}

/// Lugar para las dos ventanas que compara la búsqueda de empalme (se
/// reserva al crear la voz, nunca en el hilo de audio).
struct Splice {
    cont: Vec<f32>,
    region: Vec<f32>,
}

/// Muestras de la zona de búsqueda que entran en `Splice` (TONE a 192 kHz
/// necesita unas 5400).
const SPLICE_REGION: usize = 8192;
const SPLICE_CONT: usize = 1024;

impl Default for Splice {
    fn default() -> Self {
        Self { cont: vec![0.0; SPLICE_CONT], region: vec![0.0; SPLICE_REGION] }
    }
}

/// Lo que le pide a su sesión CPLX un disparo con `p`: tramo, loop, tempo y
/// tono (lo mismo que calcula `trigger`). `None` si no va hacia adelante o
/// no tiene nada que tocar.
fn complex_plan(sample: &Arc<Sample>, out_rate: f32, p: &VoiceParams) -> Option<crate::complex::Armed> {
    let len = sample.len() as f64;
    let start = (p.start.clamp(0.0, 1.0) as f64 * len).floor();
    let end = (start + p.length.clamp(0.0, 1.0) as f64 * len).min(len - 1.0);
    let sr_ratio = (sample.sample_rate / out_rate) as f64;
    let rate = sr_ratio * p.tempo.max(0.0) as f64 * p.speed as f64;
    let forward = rate > 0.0 && rate.is_finite() && p.direction == Direction::Forward && end > start;
    // Dónde vuelve al llegar al final: al punto de loop, o al principio.
    let (from, end) = match loop_frames(len, start, end, p) {
        Some((a, b)) => (Some(a as u64), b),
        None => (p.looping.then_some(start as u64), end),
    };
    forward.then(|| crate::complex::Armed {
        sample: Arc::as_ptr(sample) as usize,
        start: start as u64,
        end: end as u64,
        loop_from: from,
        tempo: p.tempo as f64 * p.speed.abs() as f64,
        semitones: p.pitch as f64,
    })
}

/// El pedazo en que la voz se queda dando vueltas, en frames. Termina dentro
/// de su tramo `[start, end]`, pero puede empezar antes (una voz que arranca
/// pasado su punto de loop vuelve igual a él). `None` si no hace loop o si
/// es el tramo entero.
fn loop_frames(len: f64, start: f64, end: f64, p: &VoiceParams) -> Option<(f64, f64)> {
    let (a, b) = p.loop_span.filter(|_| p.looping)?;
    let a = (a.clamp(0.0, 1.0) as f64 * len).floor().min(end);
    let b = (b.clamp(0.0, 1.0) as f64 * len).min(len - 1.0).clamp(start, end);
    (b > a + 1.0 && (a, b) != (start, end)).then_some((a, b))
}

/// Lee el sample en una posición fraccionaria; fuera de `[lo, hi]` es silencio.
fn read_at(s: &Sample, p: f64, lo: f64, hi: f64) -> (f32, f32) {
    if !(p >= lo && p <= hi) {
        return (0.0, 0.0);
    }
    let i = p as usize;
    let j = (i + 1).min(s.len() - 1);
    let frac = (p - i as f64) as f32;
    let ((la, ra), (lb, rb)) = (s.frame(i), s.frame(j));
    (la + (lb - la) * frac, ra + (rb - ra) * frac)
}

/// WSOLA: dónde arrancar el grano nuevo, cerca de `target`, para que se
/// parezca lo más posible a lo que viene sonando (`cont`). Lee una sola vez
/// las dos ventanas que compara (antes releía el sample por cada candidato:
/// varios cientos de miles de lecturas por grano, todas las pistas a la vez
/// cuando arrancan juntas). Da exactamente lo mismo que `align_slow`.
fn align(s: &Sample, target: f64, cont: f64, dir: f64, reach: f64, compare: usize, buf: &mut Splice) -> f64 {
    let n = s.len();
    let get = |p: i64| if p >= 0 && (p as usize) < n { s.frame(p as usize).0 } else { 0.0 };
    let step = dir as i64;
    let (t, c) = (target as i64, cont as i64);
    let reach = reach as i64;
    let points = compare.div_ceil(2);
    // Lo que se lee de la zona: de t - reach a t + reach, más la ventana hacia `dir`.
    let span = compare as i64;
    let (lo, hi) = if step >= 0 { (t - reach, t + reach + span) } else { (t - reach - span, t + reach) };
    let width = (hi - lo + 1) as usize;
    if points > buf.cont.len() || width > buf.region.len() || step.abs() != 1 {
        return align_slow(s, target, cont, dir, reach as f64, compare);
    }
    for (j, x) in buf.cont[..points].iter_mut().enumerate() {
        *x = get(c + step * 2 * j as i64);
    }
    for (j, x) in buf.region[..width].iter_mut().enumerate() {
        *x = get(lo + j as i64);
    }
    let (cw, region) = (&buf.cont[..points], &buf.region[..width]);
    let score = |from: i64| {
        let (mut dot, mut energy) = (0.0f32, 1e-9f32);
        let base = from - lo;
        for (j, b) in cw.iter().enumerate() {
            let a = region[(base + step * 2 * j as i64) as usize];
            dot += a * b;
            energy += a * a;
        }
        dot / energy.sqrt()
    };
    let mut best = (f32::MIN, target);
    if (c - t).abs() <= reach {
        let (mut dot, mut energy) = (0.0f32, 1e-9f32);
        for a in cw {
            dot += a * a;
            energy += a * a;
        }
        best = (dot / energy.sqrt(), cont);
    }
    for off in (-reach..=reach).step_by(3) {
        let v = score(t + off);
        if v > best.0 {
            best = (v, (t + off) as f64);
        }
    }
    best.1
}

/// La búsqueda de empalme leyendo el sample directo (la de referencia).
fn align_slow(s: &Sample, target: f64, cont: f64, dir: f64, reach: f64, compare: usize) -> f64 {
    let n = s.len();
    let get = |p: i64| if p >= 0 && (p as usize) < n { s.frame(p as usize).0 } else { 0.0 };
    let step = dir as i64;
    let (t, c) = (target as i64, cont as i64);
    let reach = reach as i64;
    let score = |from: i64| {
        let (mut dot, mut energy) = (0.0f32, 1e-9f32);
        for k in (0..compare as i64).step_by(2) {
            let a = get(from + step * k);
            dot += a * get(c + step * k);
            energy += a * a;
        }
        dot / energy.sqrt()
    };
    // La continuación exacta va primera: sin estirar, la voz pasa tal cual.
    let mut best = (f32::MIN, target);
    if (c - t).abs() <= reach {
        best = (score(c), cont);
    }
    for off in (-reach..=reach).step_by(3) {
        let v = score(t + off);
        if v > best.0 {
            best = (v, (t + off) as f64);
        }
    }
    best.1
}

impl Voice {
    pub fn is_active(&self) -> bool {
        self.sample.is_some()
    }

    /// Por dónde va sonando, como fracción (0..1) del sample; `None` si no suena.
    pub fn position(&self) -> Option<f32> {
        let len = self.sample.as_ref()?.len().max(1) as f64;
        let at = self.pos;
        Some((at / len).clamp(0.0, 1.0) as f32)
    }

    /// Por dónde va la envolvente: el tramo (0 ataque, 1 hold, 2 caída al
    /// sustain, 3 sustain, 4 soltar) y cuánto de él lleva (0..1).
    pub fn envelope(&self) -> Option<(u8, f32)> {
        self.sample.as_ref()?;
        let tramo = |from: f64, to: f64, at: f64| ((at - from) / (to - from).max(1e-9)).clamp(0.0, 1.0) as f32;
        let (stage, done) = match self.stage {
            Stage::Attack => (0, self.env),
            Stage::Hold => match self.hold_left {
                Some(left) => (1, 1.0 - left as f32 / self.hold_total.max(1) as f32),
                // Sostiene todo el tramo: avanza con la reproducción.
                None if self.rate < 0.0 => (1, tramo(self.end, self.start, self.pos)),
                None => (1, tramo(self.start, self.end, self.pos)),
            },
            Stage::Release if self.released => (4, 1.0 - self.env / self.sustain_level.max(1e-6)),
            Stage::Release => (2, (1.0 - self.env) / (1.0 - self.sustain_level).max(1e-6)),
            // Soltar infinito: avanza con la reproducción.
            Stage::Sustain if self.rate < 0.0 => (4, tramo(self.end, self.start, self.pos)),
            Stage::Sustain => (4, tramo(self.start, self.end, self.pos)),
        };
        Some((stage, done.clamp(0.0, 1.0)))
    }

    /// Golpes del sample que va a tocar (para `Stretch::Beat`). Hay que
    /// ponerlos antes de disparar; quien los pasa conserva su referencia.
    pub fn set_hits(&mut self, hits: Option<Arc<Vec<f32>>>) {
        self.hits = hits;
    }

    pub fn trigger(&mut self, sample: &Arc<Sample>, out_rate: f32, p: VoiceParams) {
        let len = sample.len() as f64;
        let start = (p.start.clamp(0.0, 1.0) as f64 * len).floor();
        self.start = start;
        self.end = (start + p.length.clamp(0.0, 1.0) as f64 * len).min(len - 1.0);
        let sr_ratio = (sample.sample_rate / out_rate) as f64;
        self.pitch_rate = sr_ratio * 2f64.powf(p.pitch as f64 / 12.0);
        self.base_pitch_rate = self.pitch_rate;
        self.transposed = 0.0;
        self.stretch = p.stretch;
        self.shapes = p.shapes;
        self.sr_ratio = sr_ratio;
        self.unit = if p.stretch == Stretch::Off { self.pitch_rate } else { sr_ratio * p.tempo.max(0.0) as f64 };
        self.flip = if p.direction == Direction::Reverse { -1.0 } else { 1.0 };
        self.speed = p.speed;
        let rate = self.unit * p.speed as f64 * self.flip;
        if rate == 0.0 || !rate.is_finite() || self.end <= start {
            self.sample = None;
            return;
        }
        self.sample = Some(Arc::clone(sample));
        // Hacia atrás arranca desde el final del tramo.
        self.pos = if rate > 0.0 { start } else { self.end };
        self.rate = rate;
        if p.stretch == Stretch::Complex {
            // Si la sesión ya se preparó para este disparo (ver `arm`), arranca sin costo.
            let fits = self.cplx.as_ref().is_some_and(|c| c.fits(sample.sample_rate.round() as u32, out_rate.round() as u32));
            let ok = fits
                && complex_plan(sample, out_rate, &p).is_some_and(|want| {
                    let c = self.cplx.as_mut().expect("fits");
                    c.take_armed(&want) || c.begin(want.start, want.end, want.loop_from, want.tempo, want.semitones)
                });
            if !ok {
                self.sample = None;
                return;
            }
            // El tiempo lo lleva la sesión.
            self.rate = 0.0;
        }
        self.ping_pong = p.direction == Direction::PingPong;
        self.looping = p.looping;
        self.loop_span = loop_frames(len, start, self.end, &p);
        (self.step, self.step_left, self.last) = ((0.0, 0.0), 0, (0.0, 0.0));
        self.turned = false;
        self.stage = Stage::Attack;
        self.env = 0.0;
        self.attack_step = 1.0 / (p.attack * out_rate).max(MIN_RAMP);
        self.hold_left = p.hold.map(|h| (h * out_rate) as u64);
        self.hold_total = self.hold_left.unwrap_or(0);
        self.hold_elapsed = 0;
        self.choked = false;
        self.sustain_level = p.sustain.clamp(0.0, 1.0);
        self.released = false;
        self.release_step = Self::release_step(p.release, out_rate);
        self.decay_step = 1.0 / (p.decay * out_rate).max(MIN_RAMP);
        self.sustain = p.sustain.clamp(0.0, 1.0);
        self.gain = p.gain;

        // Granos: cortos y alineados para TONE, largos y desordenados para TEXT.
        self.out_rate = out_rate;
        self.semis0 = p.pitch;
        self.setup_grains(p.stretch, sample.sample_rate);
        self.grains = [Grain::default(); 2];
        self.next_grain = 0;
        self.hop_left = 0;
        self.seed = 0x9e37_79b9 ^ (start as u32).wrapping_mul(2_654_435_761);
        // Golpes.
        self.old_grains = [Grain::default(); 2];
        self.xfade = 0;
        self.xfade_len = ((0.003 * out_rate) as u32).max(8);
        self.hit_dir = 0.0;
        self.grid = p.grid.max(0.0) as f64 * len;
    }

    /// Prepara la sesión CPLX de esta voz (que no está sonando) para el
    /// disparo `p`, que todavía no llegó: cuando llegue, si es el mismo,
    /// arranca sin el costo de posicionar y cebar el estirado. Avanza un
    /// pedazo por llamada (ver [`crate::complex::Prime`]).
    pub fn arm(&mut self, sample: &Arc<Sample>, out_rate: f32, p: &VoiceParams) -> crate::complex::Prime {
        use crate::complex::Prime;
        if self.is_active() || p.stretch != Stretch::Complex {
            return Prime::No;
        }
        let Some(want) = complex_plan(sample, out_rate, p) else { return Prime::No };
        match self.cplx.as_mut() {
            Some(c) if c.fits(sample.sample_rate.round() as u32, out_rate.round() as u32) => c.prime(sample, want),
            _ => Prime::No,
        }
    }

    /// La sesión CPLX de la voz está preparada (o preparándose) para el disparo `p`.
    pub fn armed_for(&self, sample: &Arc<Sample>, out_rate: f32, p: &VoiceParams) -> bool {
        p.stretch == Stretch::Complex
            && self.cplx.as_ref().and_then(|c| c.armed()).is_some_and(|a| complex_plan(sample, out_rate, p).is_some_and(|want| a.matches(&want)))
    }

    /// La sesión CPLX de la voz está preparada para algún disparo.
    pub fn is_armed(&self) -> bool {
        self.cplx.as_ref().is_some_and(|c| c.armed().is_some())
    }

    /// Hasta cuándo puede trabajar en este bloque una voz CPLX que arranca
    /// sin preparar (ver [`crate::Cplx::waiting`]). `None`: sin límite.
    pub fn set_start_deadline(&mut self, deadline: Option<std::time::Instant>) {
        if let Some(c) = self.cplx.as_mut() {
            c.set_deadline(deadline);
        }
    }

    /// Tamaño de los granos y cuánto se busca el mejor punto de unión: cortos
    /// y alineados para TONE, largos y desordenados para TEXT.
    fn setup_grains(&mut self, stretch: Stretch, sample_rate: f32) {
        let (grain, reach, compare) = match stretch {
            Stretch::Texture => (0.110, 0.030, 0.0),
            // Con golpes se busca poco: los granos no corren un golpe de su lugar.
            Stretch::Beat => (0.044, 0.002, 0.004),
            _ => (0.044, 0.010, 0.008),
        };
        self.grain_len = (((grain * self.out_rate) as u32) & !1).max(32);
        self.reach = reach * sample_rate as f64;
        self.compare = (compare * sample_rate) as usize;
    }

    /// Le instala a la voz una sesión de CPLX (devuelve la que tenía).
    pub fn install_complex(&mut self, c: Box<crate::Cplx>) -> Option<Box<crate::Cplx>> {
        self.cplx.replace(c)
    }

    /// Tiene una sesión de CPLX para samples de `source_rate` que sale a `out_rate`.
    pub fn has_complex(&self, source_rate: u32, out_rate: u32) -> bool {
        self.cplx.as_ref().is_some_and(|c| c.fits(source_rate, out_rate))
    }

    /// CPLX: el tempo y el tono que quiere la voz, para que la sesión los alcance.
    fn complex_wants(&mut self) {
        if self.stretch != Stretch::Complex {
            return;
        }
        // El tiempo lo lleva la sesión, no el puntero.
        self.rate = 0.0;
        let ratio = self.unit / self.sr_ratio.max(1e-9);
        if let Some(c) = self.cplx.as_mut() {
            c.want_tempo = (ratio * self.speed.abs() as f64).clamp(0.032, 4.0);
            c.want_semitones = (self.semis0 as f64 + self.transposed as f64).clamp(-24.0, 24.0);
        }
    }

    /// Cambia el algoritmo de estirado con la voz sonando, sin moverla de
    /// donde va. `tempo` es la razón de tempo, `grid` la separación supuesta
    /// entre golpes (fracción del sample) y `hits` sus golpes; se ignoran
    /// los que el nuevo algoritmo no usa.
    pub fn set_stretch(&mut self, stretch: Stretch, tempo: f32, grid: f32, hits: Option<Arc<Vec<f32>>>) -> bool {
        let Some(sample) = self.sample.clone() else { return false };
        if stretch == self.stretch {
            return true;
        }
        if stretch == Stretch::Complex {
            // Sólo hacia adelante y con sesión; si no, sigue como estaba.
            let tempo_now = tempo as f64 * self.speed.abs() as f64;
            let semis = self.semis0 as f64 + self.transposed as f64;
            // Si le falta llegar a su punto de loop, sigue hasta ahí.
            let (from, end) = match self.loop_span.filter(|&(_, b)| self.pos < b) {
                Some((a, b)) => (Some(a as u64), b),
                None => (self.looping.then_some(self.start as u64), self.end),
            };
            let ok = self.flip > 0.0 && !self.ping_pong && self.rate >= 0.0 && self.cplx.as_mut().is_some_and(|c| c.begin(self.pos as u64, end as u64, from, tempo_now, semis));
            if !ok {
                return false;
            }
        }
        self.stretch = stretch;
        self.hits = hits;
        self.grid = grid.max(0.0) as f64 * sample.len() as f64;
        self.unit = if stretch == Stretch::Off { self.pitch_rate } else { self.sr_ratio * tempo.max(0.0) as f64 };
        self.rate = self.unit * self.speed as f64 * self.flip;
        self.complex_wants();
        self.setup_grains(stretch, sample.sample_rate);
        // Los granos arrancan de nuevo donde va el puntero de tiempo.
        self.grains = [Grain::default(); 2];
        self.next_grain = 0;
        self.hop_left = 0;
        self.xfade = 0;
        self.hit_dir = 0.0;
        true
    }

    /// Cambia la velocidad con la voz sonando (0 la deja quieta donde está;
    /// un cambio de signo la da vuelta).
    pub fn set_speed(&mut self, speed: f32) {
        if speed != self.speed && speed.is_finite() {
            self.speed = speed;
            self.rate = self.unit * speed as f64 * self.flip;
            self.complex_wants();
        }
    }

    /// Cambia la razón de tempo con la voz sonando (sólo con estirado: la
    /// voz sigue al tempo sin cambiar el tono). Sin estirado no hace nada.
    pub fn set_tempo(&mut self, tempo: f32) {
        if self.stretch != Stretch::Off && tempo.is_finite() {
            self.unit = self.sr_ratio * tempo.max(0.0) as f64;
            self.rate = self.unit * self.speed as f64 * self.flip;
            self.complex_wants();
        }
    }

    /// Cambia el tono con la voz sonando: `semis` semitonos sobre el tono con
    /// que se disparó. Sin estirado cambia también la velocidad, como una cinta.
    pub fn transpose(&mut self, semis: f32) {
        if semis != self.transposed && semis.is_finite() {
            self.transposed = semis;
            self.pitch_rate = self.base_pitch_rate * 2f64.powf(semis as f64 / 12.0);
            if self.stretch == Stretch::Off {
                self.unit = self.pitch_rate;
                self.rate = self.unit * self.speed as f64 * self.flip;
            }
            self.complex_wants();
        }
    }

    /// Cambia la envolvente con la voz sonando: tiempos en segundos (como en
    /// `VoiceParams`) y nivel de sustain. Lo que ya pasó no se rehace: un
    /// HOLD más corto que lo que lleva sostenido pasa a la caída enseguida.
    pub fn set_envelope(&mut self, out_rate: f32, attack: f32, hold: Option<f32>, decay: f32, sustain: f32, release: f32) {
        if self.sample.is_none() {
            return;
        }
        self.attack_step = 1.0 / (attack * out_rate).max(MIN_RAMP);
        self.decay_step = 1.0 / (decay * out_rate).max(MIN_RAMP);
        self.hold_total = hold.map_or(0, |h| (h * out_rate) as u64);
        self.hold_left = hold.map(|_| self.hold_total.saturating_sub(self.hold_elapsed));
        // Una voz que ya está soltando (o cortada) termina como iba.
        if !self.released {
            self.sustain = sustain.clamp(0.0, 1.0);
            self.sustain_level = self.sustain;
        }
        // El release se sigue siempre: de infinito a un tiempo, empieza a soltar.
        if self.stage != Stage::Release || self.released_by_envelope() {
            self.release_step = Self::release_step(release, out_rate);
        }
    }

    /// Cambia la forma de las pendientes (ataque, caída, soltar) con la voz
    /// sonando.
    pub fn set_shapes(&mut self, shapes: [Shape; 3]) {
        self.shapes = shapes;
    }

    /// Nivel que suena: la envolvente (que avanza pareja en el tiempo) pasada
    /// por la forma de su pendiente.
    #[inline]
    fn level(&self) -> f32 {
        match self.stage {
            Stage::Attack => self.shapes[0].apply(self.env),
            Stage::Release if self.choked => self.env,
            Stage::Release if self.released => self.sustain_level * self.shapes[2].apply(self.env / self.sustain_level.max(1e-6)),
            Stage::Release => {
                let floor = self.sustain.min(self.env);
                floor + (1.0 - floor) * self.shapes[1].apply((self.env - floor) / (1.0 - floor).max(1e-6))
            }
            Stage::Hold | Stage::Sustain => self.env,
        }
    }

    /// Paso por frame del release; infinito = no baja nunca.
    fn release_step(seconds: f32, out_rate: f32) -> f32 {
        if seconds.is_finite() { 1.0 / (seconds * out_rate).max(MIN_RAMP) } else { 0.0 }
    }

    /// Está soltando por la envolvente (y no cortada por un mute o un trig).
    fn released_by_envelope(&self) -> bool {
        self.released && !self.choked
    }

    /// Fundido rápido de salida (para retrigger, mute o stop).
    pub fn choke(&mut self) {
        if self.sample.is_some() {
            // El corte es recto, desde el nivel que estaba sonando.
            self.env = self.level();
            self.choked = true;
            self.stage = Stage::Release;
            self.sustain = 0.0;
            self.released = true;
            self.release_step = 1.0 / MIN_RAMP;
        }
    }

    /// El golpe que sigue a `from` yendo en el sentido `dir` (±infinito si no
    /// hay más dentro del tramo).
    fn hit_after(&self, len: f64, from: f64, dir: f64) -> f64 {
        let none = dir * f64::INFINITY;
        let inside = |p: f64| p > self.start && p < self.end && (p - from) * dir > 1.0;
        match &self.hits {
            Some(hits) => {
                let frames = hits.iter().map(|&h| h as f64 * len).filter(|&p| inside(p));
                if dir > 0.0 { frames.fold(none, f64::min) } else { frames.fold(none, f64::max) }
            }
            None if self.grid >= 1.0 => {
                let k = (from - self.start) / self.grid;
                let p = self.start + self.grid * if dir > 0.0 { (k + 1e-6).floor() + 1.0 } else { (k - 1e-6).ceil() - 1.0 };
                if inside(p) { p } else { none }
            }
            None => none,
        }
    }

    /// Un frame del estirado por golpes: el estirado granular de TONE (todo el
    /// sample avanza parejo al tempo, así lo que no es un golpe detectado cae
    /// en su lugar) con una diferencia: cuando el tiempo llega a un golpe, los
    /// granos arrancan ahí a pleno y los de antes se apagan en 3 ms. El ataque
    /// no pasa por la rampa de entrada de un grano y no se mancha con el
    /// grano anterior.
    fn beat_frame(&mut self, s: &Sample, jumped: bool) -> (f32, f32) {
        let dir = if self.rate < 0.0 { -1.0 } else { 1.0 };
        let len = s.len() as f64;
        if jumped {
            // El puntero de tiempo saltó (loop, ida y vuelta): todo vuelve a empezar ahí.
            self.restart_grains(self.pos);
        }
        if jumped || dir != self.hit_dir {
            self.hit_dir = dir;
            self.next_hit = self.hit_after(len, self.pos, dir);
        }
        if (self.pos - self.next_hit) * dir >= 0.0 {
            self.restart_grains(self.next_hit);
            self.next_hit = self.hit_after(len, self.next_hit, dir);
        }
        let (mut l, mut r) = self.grain_frame(s, self.pos);
        if self.xfade > 0 {
            // Los granos de antes, hasta donde llegaban (el golpe), apagándose.
            let k = self.xfade as f32 / self.xfade_len as f32;
            let n = self.grain_len;
            let (lo, hi) = if dir > 0.0 { (self.start, self.old_read) } else { (self.old_read, self.end) };
            for g in self.old_grains.iter_mut().filter(|g| g.on) {
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * (g.age as f32 + 0.5) / n as f32).cos();
                let (gl, gr) = read_at(s, g.pos, lo, hi);
                (l, r) = (l + gl * w * k, r + gr * w * k);
                g.pos += self.pitch_rate * dir;
                g.age += 1;
                g.on = g.age < n;
            }
            self.xfade -= 1;
        }
        (l, r)
    }

    /// Los granos arrancan en `at` (a pleno, uno a mitad de su ventana y otro
    /// entrando por debajo, como al disparar) y los que sonaban quedan
    /// apagándose.
    fn restart_grains(&mut self, at: f64) {
        self.old_grains = self.grains;
        self.old_read = at;
        self.xfade = self.xfade_len;
        let n = self.grain_len;
        self.grains = [Grain { pos: at, age: n / 2, on: true }, Grain { pos: at, age: 0, on: true }];
        self.next_grain = 0;
        self.hop_left = n / 2;
    }

    /// Un frame del estirado granular: dos granos solapados que arrancan
    /// donde va el puntero de tiempo y leen a velocidad de tono.
    fn grain_frame(&mut self, s: &Sample, anchor: f64) -> (f32, f32) {
        let dir = if self.rate < 0.0 { -1.0 } else { 1.0 };
        let n = self.grain_len;
        if self.hop_left == 0 {
            if !self.grains[0].on && !self.grains[1].on {
                // Arranque: un grano ya a pleno (a mitad de su ventana), para no
                // comerse el ataque, y otro que entra por debajo en el mismo lugar.
                self.grains = [Grain { pos: anchor, age: n / 2, on: true }, Grain { pos: anchor, age: 0, on: true }];
                self.next_grain = 0;
            } else {
                // El que terminó deja su lugar; el otro va por la mitad.
                let i = self.next_grain;
                let other = self.grains[i ^ 1];
                let mut at = anchor;
                if self.stretch == Stretch::Texture {
                    self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    at += ((self.seed >> 8) as f64 / (1u32 << 24) as f64 * 2.0 - 1.0) * self.reach;
                } else if other.on {
                    at = align(s, anchor, other.pos, dir, self.reach, self.compare, &mut self.splice);
                }
                // Que el grano entre en el tramo: cerca del final repite lo último
                // en vez de quedarse sin audio.
                // Con golpes, un grano no llega al ataque del golpe que viene.
                let need = n as f64 * self.pitch_rate;
                let (lo, hi) = match self.stretch {
                    Stretch::Beat if dir > 0.0 => (self.start, self.end.min(self.next_hit)),
                    Stretch::Beat => (self.start.max(self.next_hit), self.end),
                    _ => (self.start, self.end),
                };
                at = if dir > 0.0 { at.min(hi - need).max(lo) } else { at.max(lo + need).min(hi) };
                self.grains[i] = Grain { pos: at, age: 0, on: true };
                self.next_grain ^= 1;
            }
            self.hop_left = n / 2;
        }
        self.hop_left -= 1;
        let (mut l, mut r) = (0.0, 0.0);
        for g in self.grains.iter_mut().filter(|g| g.on) {
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * (g.age as f32 + 0.5) / n as f32).cos();
            let (gl, gr) = read_at(s, g.pos, self.start, self.end);
            (l, r) = (l + gl * w, r + gr * w);
            g.pos += self.pitch_rate * dir;
            g.age += 1;
            g.on = g.age < n;
        }
        (l, r)
    }

    /// Un frame del estirado espectral; `pos` sigue a la sesión, así el fin
    /// del tramo lo detecta el bucle de `render`.
    fn complex_frame(&mut self, s: &Sample) -> (f32, f32) {
        let Some(c) = self.cplx.as_mut() else { return (0.0, 0.0) };
        let out = c.frame(s);
        self.pos = if c.failed() { f64::INFINITY } else { c.chunk_pos };
        out
    }

    /// Sin estirado, la vuelta de un loop salta de un punto del sample a
    /// otro: la diferencia entre lo último que sonó y lo primero de después
    /// se va sumando cada vez menos (hasta 3 ms, o un cuarto del loop si es
    /// más corto), así el salto no hace clic aunque los puntos no caigan en
    /// un cruce por cero. Con los dos en cero no cambia nada.
    fn declick(&mut self, l: f32, r: f32, wrapped: bool) -> (f32, f32) {
        if wrapped {
            let lap = ((self.end - self.start) / self.rate.abs().max(1e-9) / 4.0) as u32;
            self.step_len = self.xfade_len.min(lap);
            self.step_left = self.step_len;
            self.step = (self.last.0 - l, self.last.1 - r);
        }
        self.last = (l, r);
        if self.step_left == 0 {
            return (l, r);
        }
        self.step_left -= 1;
        let w = self.step_left as f32 / self.step_len as f32;
        (l + self.step.0 * w, r + self.step.1 * w)
    }

    /// Suma la voz en los buffers de salida.
    pub fn render(&mut self, out_l: &mut [f32], out_r: &mut [f32]) {
        // Se saca el sample mientras se renderiza y se devuelve si sigue sonando.
        let Some(sample) = self.sample.take() else { return };
        for (l, r) in out_l.iter_mut().zip(out_r.iter_mut()) {
            // CPLX que arrancó sin preparar y todavía no tiene nada que dar:
            // espera sin gastar su envolvente.
            if self.stretch == Stretch::Complex && self.cplx.as_mut().is_some_and(|c| c.waiting(&sample)) {
                continue;
            }
            let (mut jumped, mut wrapped_around) = (false, false);
            if self.pos > self.end || self.pos < self.start {
                // Llegó a un borde del tramo: da la vuelta, vuelve a empezar o termina.
                let over = if self.rate > 0.0 { self.pos - self.end } else { self.start - self.pos };
                // Desde acá se queda en su pedazo de loop, si tiene uno.
                if let Some((a, b)) = self.loop_span.take().filter(|_| self.looping) {
                    (self.start, self.end) = (a, b);
                }
                let span = self.end - self.start;
                if self.ping_pong && (self.looping || !self.turned) {
                    self.turned = true;
                    self.flip = -self.flip;
                    self.rate = -self.rate;
                    let back = over.min(span);
                    self.pos = if self.rate > 0.0 { self.start + back } else { self.end - back };
                } else if self.looping {
                    let wrapped = over % span;
                    self.pos = if self.rate > 0.0 { self.start + wrapped } else { self.end - wrapped };
                    wrapped_around = true;
                } else {
                    return;
                }
                jumped = true;
            }
            match self.stage {
                Stage::Attack => {
                    self.env += self.attack_step;
                    if self.env >= 1.0 {
                        self.env = 1.0;
                        self.stage = Stage::Hold;
                    }
                }
                Stage::Hold => {
                    self.hold_elapsed += 1;
                    if let Some(left) = self.hold_left.as_mut() {
                        if *left == 0 {
                            self.stage = Stage::Release;
                        } else {
                            *left -= 1;
                        }
                    }
                }
                Stage::Release => {
                    // Antes de soltar, es la caída hacia el sustain.
                    self.env -= if self.released { self.release_step } else { self.decay_step };
                    if !self.released && self.env <= self.sustain && self.sustain > 0.0 {
                        // Llegó al sustain: desde ahí suelta (o se queda, con
                        // el release infinito).
                        self.stage = Stage::Sustain;
                    } else if self.env <= 0.0 {
                        return;
                    }
                }
                Stage::Sustain => {
                    if self.release_step > 0.0 {
                        self.released = true;
                        self.sustain_level = self.env.max(1e-6);
                        self.stage = Stage::Release;
                    } else if self.env != self.sustain {
                        // Release infinito: sigue al nivel de sustain si lo mueven.
                        let step = self.decay_step.min((self.sustain - self.env).abs());
                        self.env += if self.sustain > self.env { step } else { -step };
                    }
                }
            }
            let (sl, sr) = match self.stretch {
                Stretch::Off => read_at(&sample, self.pos, 0.0, f64::MAX),
                Stretch::Beat => self.beat_frame(&sample, jumped),
                Stretch::Tone | Stretch::Texture => self.grain_frame(&sample, self.pos),
                Stretch::Complex => self.complex_frame(&sample),
            };
            let (sl, sr) = if self.stretch == Stretch::Off { self.declick(sl, sr, wrapped_around) } else { (sl, sr) };
            let g = self.level() * self.gain;
            *l += sl * g;
            *r += sr * g;
            self.pos += self.rate;
        }
        self.sample = Some(sample);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Posición que sonó en cada frame de salida (`None` = silencio). El canal
    /// izquierdo es una rampa (cada frame vale su posición) y el derecho vale
    /// 1: el cociente da la posición sin que importe la envolvente.
    fn play(p: VoiceParams, frames: usize) -> Vec<Option<i32>> {
        let n = 100;
        let sample = Arc::new(Sample { name: "ramp".into(), sample_rate: 48_000.0, left: (0..n).map(|i| i as f32).collect(), right: vec![1.0; n], disk: None });
        let mut v = Voice::default();
        v.trigger(&sample, 48_000.0, p);
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        v.render(&mut l, &mut r);
        l.iter().zip(&r).map(|(l, r)| (*r != 0.0).then(|| (l / r).round() as i32)).collect()
    }

    /// Tramo 20..50 de la rampa.
    fn region() -> VoiceParams {
        VoiceParams { start: 0.2, length: 0.3, ..Default::default() }
    }

    #[test]
    fn the_buffered_splice_search_finds_exactly_what_the_direct_one_does() {
        // Ruido con algo de tono, para que la búsqueda tenga qué elegir.
        let mut seed = 1u32;
        let data: Vec<f32> = (0..30_000)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (i as f32 * 0.031).sin() * 0.6 + ((seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.4
            })
            .collect();
        let s = Sample::from_mono("n", 44_100.0, data);
        let mut buf = Splice::default();
        let mut checked = 0;
        for (reach, compare) in [(441.0, 352), (88.0, 176), (441.0, 353)] {
            for dir in [1.0, -1.0] {
                // Incluye los bordes, donde la ventana sale del sample.
                for target in [0.0, 50.0, 300.0, 5_000.0, 12_345.0, 29_700.0, 29_999.0] {
                    for cont in [target - 30.0, target + 200.0, target + 5_000.0] {
                        let fast = align(&s, target, cont, dir, reach, compare, &mut buf);
                        let slow = align_slow(&s, target, cont, dir, reach, compare);
                        assert_eq!(fast, slow, "reach {reach} compare {compare} dir {dir} target {target} cont {cont}");
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 126);
    }

    #[test]
    fn forward_plays_the_region_once() {
        let out = play(region(), 200);
        assert_eq!((out[0], out[29], out[30]), (Some(20), Some(49), Some(50)));
        assert!(out[31..].iter().all(Option::is_none), "termina con el tramo");
    }

    #[test]
    fn reverse_and_negative_speed_start_from_the_end() {
        for p in [VoiceParams { direction: Direction::Reverse, ..region() }, VoiceParams { speed: -1.0, ..region() }] {
            let out = play(p, 200);
            assert_eq!((out[0], out[29], out[30]), (Some(50), Some(21), Some(20)), "{p:?}");
            assert!(out[31..].iter().all(Option::is_none));
        }
        // Dos veces al revés es hacia adelante.
        let out = play(VoiceParams { speed: -1.0, direction: Direction::Reverse, ..Default::default() }, 50);
        assert_eq!(out[30], Some(30));
    }

    #[test]
    fn speed_scales_the_rate_and_zero_does_not_play() {
        let half = play(VoiceParams { speed: 0.5, ..Default::default() }, 100);
        assert_eq!(half[80], Some(40));
        let double = play(VoiceParams { speed: 2.0, ..Default::default() }, 100);
        assert_eq!(double[40], Some(80));
        assert!(double[50..].iter().all(Option::is_none));
        assert!(play(VoiceParams { speed: 0.0, ..Default::default() }, 100).iter().all(Option::is_none));
    }

    #[test]
    fn speed_can_change_while_the_voice_plays() {
        let n = 100;
        let sample = Arc::new(Sample { name: "ramp".into(), sample_rate: 48_000.0, left: (0..n).map(|i| i as f32).collect(), right: vec![1.0; n], disk: None });
        let mut v = Voice::default();
        v.trigger(&sample, 48_000.0, VoiceParams::default());
        let mut pos = Vec::new();
        for speed in [1.0, 0.0, -1.0, 2.0] {
            v.set_speed(speed);
            let (mut l, mut r) = (vec![0.0; 10], vec![0.0; 10]);
            v.render(&mut l, &mut r);
            pos.push((l[9] / r[9]).round() as i32);
        }
        // 10 frames adelante, 10 quieta, 10 hacia atrás, 10 al doble.
        assert_eq!(pos, [9, 10, 1, 18]);
    }

    /// Renderiza una voz entera (hasta `frames`) sobre un sample dado.
    fn run(sample: Sample, hits: Option<Vec<f32>>, p: VoiceParams, frames: usize) -> Vec<f32> {
        let mut v = Voice::default();
        v.set_hits(hits.map(Arc::new));
        v.trigger(&Arc::new(sample), 48_000.0, p);
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            v.render(cl, cr);
        }
        l
    }

    fn tone(hz: f32, frames: usize) -> Sample {
        let data: Vec<f32> = (0..frames).map(|i| (i as f32 * hz / 48_000.0 * std::f32::consts::TAU).sin() * 0.5).collect();
        Sample { name: "tone".into(), sample_rate: 48_000.0, left: data.clone(), right: data, disk: None }
    }

    fn cycles(buf: &[f32]) -> usize {
        buf.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count()
    }

    fn last_sound(buf: &[f32]) -> usize {
        buf.iter().rposition(|v| v.abs() > 1e-4).unwrap_or(0)
    }

    #[test]
    fn granular_stretch_changes_the_length_and_keeps_the_pitch() {
        for stretch in [Stretch::Tone, Stretch::Texture] {
            // Medio segundo de 440 Hz a mitad de tempo: dura un segundo, mismo tono.
            let out = run(tone(440.0, 24_000), None, VoiceParams { stretch, tempo: 0.5, ..Default::default() }, 60_000);
            let end = last_sound(&out);
            assert!((47_000..=48_100).contains(&end), "{stretch:?}: termina en {end}");
            let hz = cycles(&out[4_800..43_200]) as f32 / 0.8;
            let slack = if stretch == Stretch::Tone { 6.0 } else { 40.0 };
            assert!((hz - 440.0).abs() < slack, "{stretch:?}: {hz} Hz");
            // Sin huecos: el nivel se sostiene.
            let quiet = out[4_800..43_200].chunks(480).filter(|c| c.iter().all(|v| v.abs() < 0.1)).count();
            assert_eq!(quiet, 0, "{stretch:?}");
            // El tono sube una octava sin cambiar la duración.
            let up = run(tone(440.0, 24_000), None, VoiceParams { stretch, tempo: 0.5, pitch: 12.0, ..Default::default() }, 60_000);
            assert!((47_000..=48_100).contains(&last_sound(&up)));
            let hz = cycles(&up[4_800..43_200]) as f32 / 0.8;
            assert!((hz - 880.0).abs() < slack * 2.0, "{stretch:?}: {hz} Hz");
        }
        // Sin estirar (tempo 1), TONE deja pasar la señal tal cual.
        let src = tone(440.0, 24_000);
        let out = run(tone(440.0, 24_000), None, VoiceParams { stretch: Stretch::Tone, ..Default::default() }, 24_000);
        let worst = out[4_800..20_000].iter().zip(&src.left[4_800..20_000]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 1e-3, "{worst}");
    }

    #[test]
    fn a_stretched_voice_follows_a_tempo_change_while_it_plays() {
        for stretch in [Stretch::Tone, Stretch::Texture] {
            let mut v = Voice::default();
            v.trigger(&Arc::new(tone(440.0, 24_000)), 48_000.0, VoiceParams { stretch, ..Default::default() });
            let mut out = Vec::new();
            for block in 0..235 {
                // A los 0,25 s el tempo baja a la mitad: lo que queda dura el doble.
                if block == 47 {
                    v.set_tempo(0.5);
                }
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                v.render(&mut l, &mut r);
                out.extend(l);
            }
            let end = last_sound(&out);
            assert!((35_000..=37_500).contains(&end), "{stretch:?}: termina en {end}");
            let hz = cycles(&out[20_000..32_000]) as f32 / 0.25;
            assert!((hz - 440.0).abs() < 40.0, "{stretch:?}: el tono no cambia, {hz} Hz");
        }
        // Sin estirado la voz no sigue al tempo.
        let mut v = Voice::default();
        v.trigger(&Arc::new(tone(440.0, 24_000)), 48_000.0, VoiceParams::default());
        v.set_tempo(0.5);
        let (mut l, mut r) = (vec![0.0; 30_000], vec![0.0; 30_000]);
        v.render(&mut l, &mut r);
        assert!(last_sound(&l) < 24_100);
    }

    #[test]
    fn beat_stretch_moves_the_hits_and_leaves_them_untouched() {
        // Cuatro golpes (una rampa corta que decae) cada 6000 frames.
        let n = 24_000;
        let mut data = vec![0.0f32; n];
        for hit in 0..4 {
            for i in 0..2_000 {
                data[hit * 6_000 + i] = 0.8 * (1.0 - i as f32 / 2_000.0);
            }
        }
        let sample = || Sample { name: "hits".into(), sample_rate: 48_000.0, left: data.clone(), right: data.clone(), disk: None };
        let hits = Some(vec![0.0, 0.25, 0.5, 0.75]);
        let onset = |out: &[f32], near: usize| (near - 600..near + 600).find(|&i| out[i] > 0.4 && out[i - 40] < 0.2);
        // A mitad de tempo, los golpes caen al doble de distancia, con su forma intacta.
        let p = VoiceParams { stretch: Stretch::Beat, tempo: 0.5, ..Default::default() };
        let out = run(sample(), hits.clone(), p, 60_000);
        for hit in 1..4 {
            let at = onset(&out, hit * 12_000).unwrap_or_else(|| panic!("falta el golpe {hit}"));
            assert!((at as i32 - hit as i32 * 12_000).abs() < 200, "golpe {hit} en {at}");
            assert!((out[at + 1_000] - 0.4).abs() < 0.05, "el golpe {hit} decae a su velocidad: {}", out[at + 1_000]);
        }
        assert!(out[8_000..11_000].iter().all(|v| v.abs() < 1e-3), "entre golpes, silencio");
        // Al doble de tempo, cada 3000 frames.
        let out = run(sample(), hits.clone(), VoiceParams { tempo: 2.0, ..p }, 20_000);
        for hit in 1..4 {
            assert!(onset(&out, hit * 3_000).is_some(), "falta el golpe {hit}");
        }
        assert!(last_sound(&out) < 12_100);
        // Sin tabla de golpes, se suponen cada `grid`.
        let out = run(sample(), None, VoiceParams { grid: 0.25, ..p }, 60_000);
        assert!(onset(&out, 24_000).is_some() && onset(&out, 36_000).is_some());
    }

    #[test]
    fn beat_stretch_keeps_the_attack_and_fills_the_gap_to_the_next_hit() {
        // Cuatro golpes cada 6000 frames: un tono que decae despacio hasta el siguiente.
        let mut data = vec![0.0f32; 24_000];
        for hit in 0..4 {
            for i in 0..6_000 {
                data[hit * 6_000 + i] = (i as f32 * 0.1).sin() * (0.8 - 0.5 * i as f32 / 6_000.0);
            }
        }
        let sample = || Sample { name: "hits".into(), sample_rate: 48_000.0, left: data.clone(), right: data.clone(), disk: None };
        let hits = Some(vec![0.0, 0.25, 0.5, 0.75]);
        // A mitad de tempo, los golpes caen cada 12000 frames.
        let p = VoiceParams { stretch: Stretch::Beat, tempo: 0.5, ..Default::default() };
        let out = run(sample(), hits.clone(), p, 48_000);
        let rms = |a: usize, b: usize| (out[a..b].iter().map(|x| x * x).sum::<f32>() / (b - a) as f32).sqrt();
        for hit in 1..4 {
            // El ataque (los primeros 20 ms) es el del sample, sin tocar.
            let at = hit * 12_000;
            let worst = (300..1_000).map(|i| (out[at + i] - data[hit * 6_000 + i]).abs()).fold(0.0, f32::max);
            assert!(worst < 0.02, "golpe {hit}: el ataque cambió {worst}");
        }
        // Y entre golpes no hay baches: siempre suena algo.
        for w in (1_000..46_000).step_by(480) {
            assert!(rms(w, w + 480) > 0.05, "bache en {w}");
        }
        // Al doble de tempo cada golpe llega a su hora y corta al anterior.
        let out = run(sample(), hits, VoiceParams { tempo: 2.0, ..p }, 12_000);
        for hit in 1..4 {
            let at = hit * 3_000;
            let worst = (300..1_000).map(|i| (out[at + i] - data[hit * 6_000 + i]).abs()).fold(0.0, f32::max);
            assert!(worst < 0.02, "golpe {hit} al doble: {worst}");
        }
    }

    #[test]
    fn beat_stretch_keeps_everything_on_the_grid_even_what_is_not_a_known_hit() {
        // Ráfagas cada 6000 frames, pero la tabla sólo conoce la primera: las
        // otras tienen que caer donde las pone el tempo, no antes ni después.
        let mut data = vec![0.0f32; 36_000];
        for burst in 0..6 {
            for i in 0..600 {
                data[burst * 6_000 + 100 + i] = 0.8 * (1.0 - i as f32 / 600.0) * if i % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
        let sample = || Sample { name: "bursts".into(), sample_rate: 48_000.0, left: data.clone(), right: data.clone(), disk: None };
        for tempo in [0.92f32, 0.97, 1.06] {
            let out = run(sample(), Some(vec![0.0]), VoiceParams { stretch: Stretch::Beat, tempo, ..Default::default() }, (36_000.0 / tempo) as usize);
            for burst in 1..5 {
                let want = ((burst * 6_000 + 100) as f32 / tempo) as usize;
                let near = want.saturating_sub(250)..want + 250;
                let at = near.clone().find(|&i| out[i].abs() > 0.3).unwrap_or_else(|| panic!("tempo {tempo}: falta la ráfaga {burst}"));
                assert!(at.abs_diff(want) < 200, "tempo {tempo}: ráfaga {burst} en {at}, no en {want}");
            }
        }
    }

    /// Una voz con sesión de CPLX instalada, disparada y renderizada `frames`.
    fn run_complex(sample: Sample, p: VoiceParams, frames: usize, change: Option<(usize, f32)>) -> Vec<f32> {
        let mut v = Voice::default();
        v.install_complex(Box::new(crate::Cplx::new(48_000, 48_000).expect("sesión")));
        v.trigger(&Arc::new(sample), 48_000.0, p);
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        let mut at = 0;
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            if let Some((when, tempo)) = change
                && at >= when
            {
                v.set_tempo(tempo);
            }
            v.render(cl, cr);
            at += 256;
        }
        l
    }

    #[test]
    fn complex_started_past_the_beginning_keeps_sounding() {
        // Recién posicionada, la sesión reporta un punto anterior al tramo y
        // la voz se apagaba a las ~90 muestras (con STRT, slices o desde un punto).
        let sample = Arc::new(tone(330.0, 96_000));
        for (start, pitch, tempo) in [(0.0, 0.0, 0.8), (0.25, 0.0, 0.8), (0.0, 2.0, 0.8), (0.25, 2.0, 0.8), (0.25, 2.0, 0.5)] {
            let p = VoiceParams { stretch: Stretch::Complex, tempo, start, pitch, ..Default::default() };
            let mut v = Voice::default();
            v.install_complex(Box::new(crate::Cplx::new(48_000, 48_000).expect("sesión")));
            v.trigger(&sample, 48_000.0, p);
            let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
            for (cl, cr) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
                v.render(cl, cr);
            }
            let zeros = l.iter().filter(|x| **x == 0.0).count();
            assert!(zeros == 0 && v.is_active(), "STRT {start} PTCH {pitch} tempo {tempo}: {zeros} ceros, sonando {}", v.is_active());
        }
    }

    #[test]
    fn a_complex_voice_armed_ahead_sounds_exactly_like_one_triggered_cold_and_starts_cheap() {
        let sample = Arc::new(tone(330.0, 96_000));
        let p = VoiceParams { stretch: Stretch::Complex, tempo: 0.8, start: 0.25, pitch: 2.0, ..Default::default() };
        let voice = || {
            let mut v = Voice::default();
            v.install_complex(Box::new(crate::Cplx::new(48_000, 48_000).expect("sesión")));
            v
        };
        let render = |v: &mut Voice| {
            let (mut l, mut r) = (vec![0.0; 48_000], vec![0.0; 48_000]);
            for (cl, cr) in l.chunks_mut(128).zip(r.chunks_mut(128)) {
                v.render(cl, cr);
            }
            l
        };
        use crate::complex::Prime;
        let arm = |v: &mut Voice, p: &VoiceParams| {
            let mut steps = 0;
            loop {
                steps += 1;
                match v.arm(&sample, 48_000.0, p) {
                    Prime::Ready => return steps,
                    Prime::Pending => assert!(steps < 64, "no termina de prepararse"),
                    Prime::No => panic!("no se pudo preparar"),
                }
            }
        };
        let (mut cold, mut warm) = (voice(), voice());
        cold.trigger(&sample, 48_000.0, p);
        assert!(arm(&mut warm, &p) > 1, "se prepara de a pedazos");
        assert_eq!(warm.arm(&sample, 48_000.0, &p), Prime::Ready, "ya lista, no hace nada más");
        assert!(!warm.is_active(), "preparar no la hace sonar");
        // Lo caro ya pasó: disparar la preparada cuesta mucho menos que en frío.
        let timed = |v: &mut Voice| {
            let t = std::time::Instant::now();
            v.trigger(&sample, 48_000.0, p);
            let (mut l, mut r) = ([0.0; 128], [0.0; 128]);
            v.render(&mut l, &mut r);
            t.elapsed()
        };
        let mut cold2 = voice();
        let (warm_t, cold_t) = (timed(&mut warm), timed(&mut cold2));
        assert!(warm_t * 4 < cold_t, "preparada {warm_t:?} contra en frío {cold_t:?}");
        // Y suenan igual, muestra por muestra.
        let (mut a, mut b, mut half) = (voice(), voice(), voice());
        a.trigger(&sample, 48_000.0, p);
        arm(&mut b, &p);
        b.trigger(&sample, 48_000.0, p);
        // A medio preparar también: termina al sonar.
        assert_eq!(half.arm(&sample, 48_000.0, &p), Prime::Pending);
        half.trigger(&sample, 48_000.0, p);
        let reference = render(&mut a);
        assert_eq!(reference, render(&mut b));
        assert_eq!(reference, render(&mut half));
        // Preparada para otro punto: arranca por el camino de siempre (la
        // sesión arrastra algo de su posición anterior, como cualquier voz que
        // se vuelve a disparar): mismo nivel y sin huecos.
        let mut c = voice();
        arm(&mut c, &VoiceParams { start: 0.5, ..p });
        c.trigger(&sample, 48_000.0, p);
        let (got, want) = (render(&mut c), render(&mut cold));
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        assert!((rms(&got) / rms(&want) - 1.0).abs() < 0.05, "{} contra {}", rms(&got), rms(&want));
        for out in [&got, &want] {
            assert!(out.windows(16).all(|w| w.iter().any(|x| *x != 0.0)), "sin huecos");
        }
    }

    #[test]
    fn a_cold_complex_start_past_its_deadline_waits_and_then_sounds_the_same_only_later() {
        let sample = Arc::new(tone(330.0, 96_000));
        let p = VoiceParams { stretch: Stretch::Complex, tempo: 0.8, start: 0.5, attack: 0.01, ..Default::default() };
        let voice = || {
            let mut v = Voice::default();
            v.install_complex(Box::new(crate::Cplx::new(48_000, 48_000).expect("sesión")));
            v
        };
        let (mut free, mut late) = (voice(), voice());
        free.trigger(&sample, 48_000.0, p);
        late.trigger(&sample, 48_000.0, p);
        let mut reference = vec![0.0; 8_192];
        free.render(&mut reference, &mut vec![0.0; 8_192]);
        assert!(reference[..64].iter().any(|x| *x != 0.0), "sin límite arranca en el acto");
        // Con el límite ya vencido no puede trabajar: tres bloques en silencio.
        let mut out = vec![0.0; 3 * 128 + 8_192];
        let mut right = vec![0.0; out.len()];
        late.set_start_deadline(Some(std::time::Instant::now()));
        let (waited, rest) = out.split_at_mut(3 * 128);
        for (cl, cr) in waited.chunks_mut(128).zip(right.chunks_mut(128)) {
            late.render(cl, cr);
        }
        assert!(waited.iter().all(|x| *x == 0.0) && late.is_active(), "espera, sin apagarse");
        // Cuando puede, arranca: lo mismo que la otra (ataque incluido), 384 muestras después.
        late.set_start_deadline(None);
        late.render(rest, &mut right[3 * 128..]);
        assert_eq!(rest, &reference[..]);
    }

    #[test]
    fn complex_stretch_changes_the_length_and_keeps_the_pitch_without_any_file() {
        let p = VoiceParams { stretch: Stretch::Complex, tempo: 0.5, ..Default::default() };
        // Medio segundo de 440 Hz a mitad de tempo: un segundo, mismo tono.
        let out = run_complex(tone(440.0, 24_000), p, 80_000, None);
        let end = last_sound(&out);
        assert!((46_000..=50_500).contains(&end), "termina en {end}");
        let hz = cycles(&out[9_600..38_400]) as f32 / 0.6;
        assert!((hz - 440.0).abs() < 10.0, "{hz} Hz");
        // Sin huecos mientras dura.
        assert_eq!(out[9_600..38_400].chunks(480).filter(|c| c.iter().all(|v| v.abs() < 0.05)).count(), 0);
        // El tono sube una octava sin cambiar la duración.
        let up = run_complex(tone(440.0, 24_000), VoiceParams { pitch: 12.0, ..p }, 80_000, None);
        let hz = cycles(&up[9_600..38_400]) as f32 / 0.6;
        assert!((hz - 880.0).abs() < 20.0 && (46_000..=50_500).contains(&last_sound(&up)), "{hz} Hz, termina en {}", last_sound(&up));
    }

    #[test]
    fn complex_stretch_keeps_a_long_loop_on_the_grid() {
        // Un golpe cada 12000 frames, en loop, a razones de tempo que el
        // algoritmo no puede dar justas (estira de a pasos de 1/512): cada
        // golpe tiene que caer donde lo pone el tempo, también después de
        // varias vueltas. Antes se adelantaba hasta 1,5 ms por segundo.
        let mut data: Vec<f32> = (0..96_000).map(|i| 0.02 * (i as f32 * 0.03).sin()).collect();
        for hit in 0..8 {
            for i in 0..400 {
                data[hit * 12_000 + i] += 0.8 * (1.0 - i as f32 / 400.0) * if i % 2 == 0 { 1.0 } else { -1.0 };
            }
        }
        for tempo in [1.2f32, 120.0 / 116.9922] {
            let p = VoiceParams { stretch: Stretch::Complex, tempo, looping: true, ..Default::default() };
            let out = run_complex(Sample::from_mono("hits", 48_000.0, data.clone()), p, 600_000, None);
            let every = 12_000.0 / tempo as f64;
            for hit in [1usize, 30, (590_000.0 / every) as usize] {
                let want = (hit as f64 * every) as usize;
                let at = (want - 2_000..want + 2_000).max_by(|&a, &b| out[a].abs().total_cmp(&out[b].abs())).unwrap();
                assert!(out[at].abs() > 0.3 && at.abs_diff(want) < 100, "tempo {tempo}: golpe {hit} en {at}, no en {want}");
            }
        }
    }

    #[test]
    fn complex_stretch_follows_a_tempo_change_while_it_plays() {
        // Un segundo de tono a tempo 1; a los 0,2 s pasa a 0,5: termina mucho después.
        let p = VoiceParams { stretch: Stretch::Complex, tempo: 1.0, ..Default::default() };
        let fixed = last_sound(&run_complex(tone(440.0, 48_000), p, 120_000, None));
        let slowed = last_sound(&run_complex(tone(440.0, 48_000), p, 120_000, Some((9_600, 0.5))));
        assert!(fixed < 51_000, "{fixed}");
        assert!(slowed > fixed + 25_000, "{slowed} contra {fixed}");
    }

    #[test]
    fn complex_stretch_loops_and_a_voice_without_a_session_does_not_play() {
        let p = VoiceParams { stretch: Stretch::Complex, tempo: 1.0, looping: true, ..Default::default() };
        let out = run_complex(tone(440.0, 24_000), p, 96_000, None);
        assert!(last_sound(&out) > 95_000, "sigue dando vueltas");
        let mut v = Voice::default();
        v.trigger(&Arc::new(tone(440.0, 24_000)), 48_000.0, p);
        assert!(!v.is_active());
    }

    #[test]
    fn complex_stretch_plays_up_to_its_loop_point_and_then_repeats_from_there() {
        // Medio segundo grave y medio agudo; el loop es la mitad aguda.
        let (low, high) = (tone(220.0, 24_000), tone(880.0, 24_000));
        let sample = Sample::from_mono("two", 48_000.0, low.left.iter().chain(&high.left).copied().collect());
        let p = VoiceParams { stretch: Stretch::Complex, tempo: 1.0, looping: true, loop_span: Some((0.5, 1.0)), ..Default::default() };
        let out = run_complex(sample, p, 192_000, None);
        assert!(last_sound(&out) > 190_000, "sigue dando vueltas");
        // Al principio suena la parte grave (220 Hz: 55 vueltas en un cuarto de segundo)...
        let first = cycles(&out[6_000..18_000]);
        assert!((50..=60).contains(&first), "{first}");
        // ...y después sólo la aguda (220 vueltas), sin volver a la grave.
        for at in (60_000..180_000).step_by(12_000) {
            let n = cycles(&out[at..at + 12_000]);
            assert!((205..=235).contains(&n), "en {at}: {n}");
        }
    }

    #[test]
    fn the_envelope_holds_decays_to_the_sustain_and_releases_from_there() {
        let ones = || Sample { name: "ones".into(), sample_rate: 48_000.0, left: vec![1.0; 48_000], right: vec![1.0; 48_000], disk: None };
        let forever = f32::INFINITY;
        let block = |v: &mut Voice, n: usize| {
            let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
            v.render(&mut l, &mut r);
            l
        };
        // Release infinito: cae al sustain y ahí se queda hasta el final.
        let p = VoiceParams { hold: Some(0.1), decay: 0.1, release: forever, sustain: 0.5, ..Default::default() };
        let out = run(ones(), None, p, 48_000);
        assert!((out[2_400] - 1.0).abs() < 1e-3, "sostiene a pleno durante HOLD");
        assert!(out[6_000] < 0.9 && out[6_000] > 0.6, "cae: {}", out[6_000]);
        assert!((out[12_000] - 0.5).abs() < 1e-3 && (out[47_000] - 0.5).abs() < 1e-3, "se queda en el nivel");
        // Release 0: llega al sustain y se corta enseguida.
        let out = run(ones(), None, VoiceParams { release: 0.0, ..p }, 48_000);
        assert!(out[7_000] > 0.5 && out[7_500..].iter().all(|v| *v == 0.0));
        // En el medio: desde el sustain suelta en ese tiempo (0,5 s para todo
        // el recorrido: desde 0,5 llega a cero en 0,25 s).
        let out = run(ones(), None, VoiceParams { release: 0.5, ..p }, 48_000);
        assert!((out[7_300 + 6_000] - 0.25).abs() < 0.02, "{}", out[13_300]);
        assert!(out[20_000..].iter().all(|v| *v == 0.0));
        // Cada pendiente tiene su forma: a mitad de la caída (de 1 a 0,5),
        // la exponencial ya bajó casi todo y la logarítmica casi nada.
        let mid = |shape| run(ones(), None, VoiceParams { shapes: [Shape::Linear, shape, Shape::Linear], ..p }, 48_000)[4_800 + 1_200];
        let (lin, exp, log) = (mid(Shape::Linear), mid(Shape::Exp), mid(Shape::Log));
        assert!((lin - 0.75).abs() < 0.02 && exp < 0.6 && log > 0.9, "{lin} {exp} {log}");
        // Llegan igual al sustain, sin saltos.
        let out = run(ones(), None, VoiceParams { shapes: [Shape::Exp, Shape::Log, Shape::Exp], attack: 0.05, release: 0.2, ..p }, 48_000);
        assert!(out.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        // Sin sustain se apaga con la caída.
        let out = run(ones(), None, VoiceParams { sustain: 0.0, ..p }, 48_000);
        assert!(out[12_000..].iter().all(|v| *v == 0.0));
        // La envolvente se puede seguir: tramo y cuánto lleva.
        let mut v = Voice::default();
        v.trigger(&Arc::new(ones()), 48_000.0, VoiceParams { release: 0.5, ..p });
        let mut stages = Vec::new();
        for _ in 0..48_000 / 480 {
            block(&mut v, 480);
            if let Some((stage, done)) = v.envelope() {
                assert!((0.0..=1.0).contains(&done));
                if stages.last() != Some(&stage) {
                    stages.push(stage);
                }
            }
        }
        assert_eq!(stages, [1, 2, 4]);
        // Un corte la apaga aunque esté sostenida.
        let mut v = Voice::default();
        v.trigger(&Arc::new(ones()), 48_000.0, p);
        block(&mut v, 20_000);
        v.choke();
        block(&mut v, 20_000);
        assert!(!v.is_active());
        // La envolvente se puede cambiar con la voz sonando.
        let mut v = Voice::default();
        v.trigger(&Arc::new(ones()), 48_000.0, VoiceParams { sustain: 0.5, release: forever, ..Default::default() }); // HOLD entero
        assert!((block(&mut v, 9_600)[9_000] - 1.0).abs() < 1e-3, "sostiene a pleno");
        // HOLD pasa a 0,1 s (ya pasaron 0,2): cae enseguida al sustain.
        v.set_envelope(48_000.0, 0.0, Some(0.1), 0.05, 0.5, forever);
        assert!((block(&mut v, 9_600)[9_000] - 0.5).abs() < 1e-3);
        // El nivel de sustain se sigue, sin saltos.
        v.set_envelope(48_000.0, 0.0, Some(0.1), 0.05, 0.25, forever);
        let out = block(&mut v, 9_600);
        assert!(out[0] > 0.49 && (out[9_000] - 0.25).abs() < 1e-3);
        assert!(out.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        // Y al bajar el release de infinito, empieza a soltar.
        v.set_envelope(48_000.0, 0.0, Some(0.1), 0.05, 0.25, 0.1);
        block(&mut v, 4_800);
        assert!(!v.is_active());
    }

    /// Costo de cada modo: `cargo test --release -p tele-dsp -- --ignored --nocapture cost`.
    #[test]
    #[ignore]
    fn cost_of_each_stretch_mode() {
        for stretch in [Stretch::Off, Stretch::Beat, Stretch::Tone, Stretch::Texture] {
            let sample = Arc::new(tone(220.0, 48_000 * 4));
            let mut voices: Vec<Voice> = (0..8).map(|_| Voice::default()).collect();
            for v in voices.iter_mut() {
                v.trigger(&sample, 48_000.0, VoiceParams { stretch, tempo: 0.8, looping: true, grid: 0.03, ..Default::default() });
            }
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let started = std::time::Instant::now();
            let blocks = 48_000 * 10 / 256;
            for _ in 0..blocks {
                for v in voices.iter_mut() {
                    v.render(&mut l, &mut r);
                }
            }
            println!("{stretch:?}: 8 voces usan {:.2} % de un núcleo", started.elapsed().as_secs_f64() / 10.0 * 100.0);
        }
    }

    #[test]
    fn a_loop_span_plays_the_region_from_its_start_and_then_repeats_only_the_span() {
        // Tramo 20..50 con el loop en 40..50: suena entero y se queda en el final.
        let p = VoiceParams { looping: true, loop_span: Some((0.4, 0.5)), ..region() };
        let out = play(p, 200);
        assert_eq!((out[0], out[19], out[30]), (Some(20), Some(39), Some(50)));
        // Cada vuelta dura 10 frames; el primero lleva el empalme.
        for lap in 0..10 {
            let at = 31 + lap * 10;
            assert_eq!((out[at + 2], out[at + 9]), (Some(43), Some(50)), "vuelta {lap}");
        }
        assert!(out[31..].iter().all(|v| v.is_some_and(|p| (40..=50).contains(&p))), "no vuelve a salir del loop");
        // Hacia atrás arranca del final del tramo y se queda en el pedazo de loop
        // que encuentra primero: acá 20..30, al principio.
        let out = play(VoiceParams { direction: Direction::Reverse, loop_span: Some((0.2, 0.3)), ..p }, 200);
        assert_eq!((out[0], out[30]), (Some(50), Some(20)));
        assert!(out[31..].iter().all(|v| v.is_some_and(|p| (20..=30).contains(&p))));
        assert_eq!(out[33], Some(27));
        // Ida y vuelta: llega al final y va y viene dentro del loop.
        let out = play(VoiceParams { direction: Direction::PingPong, ..p }, 200);
        assert_eq!((out[30], out[31], out[40], out[41], out[50]), (Some(50), Some(49), Some(40), Some(41), Some(50)));
        // Arrancando pasado el punto de loop, igual vuelve a él: 50..75 y después 25..75.
        let late = VoiceParams { start: 0.5, length: 0.25, looping: true, loop_span: Some((0.25, 0.75)), ..Default::default() };
        let out = play(late, 200);
        assert_eq!((out[0], out[25], out[40], out[75], out[90]), (Some(50), Some(75), Some(40), Some(75), Some(40)));
        // Sin `looping`, el pedazo no cuenta: suena una vez y termina.
        let out = play(VoiceParams { looping: false, ..p }, 200);
        assert!(out[30].is_some() && out[31..].iter().all(Option::is_none));
    }

    #[test]
    fn the_jump_back_of_a_loop_does_not_click() {
        // Un escalón: +1 al principio del tramo y −1 al final. La vuelta salta 2.
        let n = 4_000;
        let data: Vec<f32> = (0..n).map(|i| if i < n / 2 { 1.0 } else { -1.0 }).collect();
        let sample = Arc::new(Sample::from_mono("step", 48_000.0, data));
        let mut v = Voice::default();
        v.trigger(&sample, 48_000.0, VoiceParams { start: 0.25, length: 0.5, looping: true, ..Default::default() });
        let (mut l, mut r) = (vec![0.0; 6_000], vec![0.0; 6_000]);
        v.render(&mut l, &mut r);
        // El escalón del propio audio (a mitad del tramo) queda como es; el de la
        // vuelta (cada 2000 frames, la primera en el 2001) se reparte en 3 ms.
        let jump = |at: usize| (l[at] - l[at - 1]).abs();
        assert!(jump(1_000) > 1.5, "el audio no se toca: {}", jump(1_000));
        for at in [2_001, 4_001] {
            let worst = (at - 3..at + 200).map(jump).fold(0.0f32, f32::max);
            assert!(worst < 0.05, "la vuelta salta {worst}");
            assert!((l[at + 200] - 1.0).abs() < 1e-3, "y después suena como es");
        }
    }

    #[test]
    fn looping_wraps_and_ping_pong_turns_around() {
        let inside = |out: &[Option<i32>]| out.iter().all(|v| v.is_some_and(|p| (20..=50).contains(&p)));
        // Loop: al pasar el final vuelve al principio y no termina.
        // (Los primeros frames de cada vuelta llevan el empalme: se mira después.)
        let out = play(VoiceParams { looping: true, ..region() }, 200);
        assert_eq!((out[30], out[38], out[39]), (Some(50), Some(28), Some(29)));
        assert!(inside(&out));
        // Loop hacia atrás.
        let out = play(VoiceParams { looping: true, direction: Direction::Reverse, ..region() }, 200);
        assert_eq!((out[30], out[38]), (Some(20), Some(42)));
        assert!(inside(&out));
        // Ida y vuelta sin loop: una vez cada una y termina.
        let out = play(VoiceParams { direction: Direction::PingPong, ..region() }, 200);
        assert_eq!((out[30], out[31], out[60]), (Some(50), Some(49), Some(20)));
        assert!(out[61..].iter().all(Option::is_none));
        // Con loop sigue yendo y viniendo.
        let out = play(VoiceParams { direction: Direction::PingPong, looping: true, ..region() }, 400);
        assert_eq!((out[60], out[61], out[62]), (Some(20), Some(21), Some(22)));
        assert!(inside(&out));
    }
}
