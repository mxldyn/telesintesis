//! Estirado espectral en tiempo real (CPLX): una sesión de `timestretch` que
//! le da a la voz el sample ya estirado, bloque a bloque, sin hacer ningún
//! archivo. Cambiar el tempo o el tono con la voz sonando es agendarle un
//! cambio a la sesión (llega con hasta ~0,25 s de demora).
//!
//! Las sesiones se arman fuera del hilo de audio (reservan ~10 MB cada una) y
//! se le pasan a la voz; en el hilo de audio no se reserva memoria.

use crate::Sample;
use std::time::Instant;
use timestretch::{Parameters, PitchRatio, PreparedSession, ProcessStatus, RatioConstraint, SessionConfig, SourceAccess, StreamSession, TempoRate};

/// Frames de salida que se piden por vez.
const OUT_FRAMES: usize = 256;
/// Frames de entrada que se entregan por vez, como mucho.
const SUPPLY_FRAMES: usize = 16_384;
/// Vueltas de `refill` que se le dan a la sesión para sacar un pedazo.
const PRIME_TRIES: usize = 64;
/// Entre dos cambios agendados pasan al menos estos frames de salida.
const MIN_GAP: usize = 4_800;

/// Lo que soporta el algoritmo (razón de tempo, y tono sobre tempo).
pub fn supported(tempo: f64, semitones: f64) -> bool {
    let pitch = 2f64.powf(semitones / 12.0);
    (0.032..=4.0).contains(&tempo) && (-24.0..=24.0).contains(&semitones) && (0.25..=32.0).contains(&(pitch / tempo))
}

pub struct Cplx {
    session: StreamSession,
    /// Frecuencias de la sesión: de los samples que acepta y de lo que sale.
    source_rate: u32,
    out_rate: u32,
    scratch: Vec<f32>,
    out: Vec<f32>,
    out_len: usize,
    out_at: usize,
    /// Tramo que suena, en frames del sample.
    start: u64,
    end: u64,
    /// Por dónde iba la sesión al empezar el bloque que suena.
    pub(crate) chunk_pos: f64,
    /// Lo que está aplicado y lo que se quiere.
    tempo: f64,
    semitones: f64,
    pub(crate) want_tempo: f64,
    pub(crate) want_semitones: f64,
    since_cmd: usize,
    cmd_id: u64,
    failed: bool,
    /// Preparada de antemano (ver [`Cplx::prime`]): para qué disparo, y si
    /// todavía le falta cebar.
    armed: Option<Armed>,
    priming: bool,
    /// Recién posicionada: todavía no dio su primer pedazo.
    starting: bool,
    /// Hasta cuándo puede trabajar en este bloque para dar ese primer pedazo
    /// (`None` = lo que haga falta).
    deadline: Option<Instant>,
    /// Le queda la vuelta que tiene asegurada en cada bloque, aunque el
    /// límite ya haya pasado (para que nunca se quede sin arrancar).
    granted: bool,
}

/// Cómo va la preparación de una sesión.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Prime {
    /// Lista: el disparo arranca sin costo.
    Ready,
    /// Avanzó un pedazo; falta (seguir en otro bloque).
    Pending,
    /// No se puede preparar (otro algoritmo, otra frecuencia, valores fuera de rango).
    No,
}

/// Un disparo para el que la sesión ya está posicionada y cebada.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Armed {
    /// Qué sample (la dirección de sus datos: sólo para comparar).
    pub sample: usize,
    pub start: u64,
    pub end: u64,
    /// Hace loop: al llegar a `end` vuelve a este frame.
    pub loop_from: Option<u64>,
    pub tempo: f64,
    pub semitones: f64,
}

impl Armed {
    pub(crate) fn matches(&self, other: &Armed) -> bool {
        self.sample == other.sample
            && self.start == other.start
            && self.end == other.end
            && self.loop_from == other.loop_from
            && (self.tempo / other.tempo - 1.0).abs() < 1e-9
            && (self.semitones - other.semitones).abs() < 1e-9
    }
}

impl Cplx {
    /// Una sesión para samples de `source_rate` que sale a `out_rate`.
    /// `None` si el algoritmo no acepta esas frecuencias.
    pub fn new(source_rate: u32, out_rate: u32) -> Option<Self> {
        let config = SessionConfig {
            source_sample_rate: source_rate,
            output_sample_rate: out_rate,
            channels: 2,
            source_access: SourceAccess::Seekable,
            ..SessionConfig::default()
        };
        let session = PreparedSession::new(config).ok()?.activate();
        Some(Self {
            session,
            source_rate,
            out_rate,
            scratch: Vec::with_capacity(SUPPLY_FRAMES * 2),
            out: vec![0.0; OUT_FRAMES * 2],
            out_len: 0,
            out_at: 0,
            start: 0,
            end: 0,
            chunk_pos: 0.0,
            tempo: 1.0,
            semitones: 0.0,
            want_tempo: 1.0,
            want_semitones: 0.0,
            since_cmd: 0,
            cmd_id: 0,
            failed: false,
            armed: None,
            priming: false,
            starting: false,
            deadline: None,
            granted: false,
        })
    }

    /// Sirve para samples de esa frecuencia y sale a esa otra.
    pub fn fits(&self, source_rate: u32, out_rate: u32) -> bool {
        self.source_rate == source_rate && self.out_rate == out_rate
    }

    fn parameters(tempo: f64, semitones: f64) -> Option<Parameters> {
        // El algoritmo estira de a pasos de 1/512: algo tiene que ceder. Si
        // cede la duración (lo que hace por omisión), el sample corre hasta
        // un 0,2 % de más y un loop largo se va de la grilla (1,5 ms por
        // segundo). Acá cede el tono: el tempo es exacto y el sample suena,
        // como mucho, 3,4 cents abajo.
        let p = Parameters { tempo: TempoRate::new(tempo).ok()?, pitch: PitchRatio::from_semitones(semitones).ok()?, constraint: RatioConstraint::PreserveDuration };
        p.validate().ok()?;
        Some(p)
    }

    /// Arranca en el frame `start` del sample y suena hasta `end`; con
    /// `loop_from`, al llegar a `end` vuelve a ese frame y sigue dando
    /// vueltas. `false` si no pudo.
    pub fn begin(&mut self, start: u64, end: u64, loop_from: Option<u64>, tempo: f64, semitones: f64) -> bool {
        self.armed = None;
        self.priming = false;
        let Some(params) = Self::parameters(tempo, semitones) else { return false };
        self.failed = false;
        (self.start, self.end) = (start, end);
        let ok = (|| {
            if let Some(from) = loop_from.filter(|&from| end > from + 1 && start < end) {
                self.session.set_loop(Some((from, end)))?;
            } else if self.session.loop_region().is_some() {
                self.session.set_loop(None)?;
            }
            self.session.seek(start)?;
            self.cmd_id += 1;
            self.session.schedule(self.cmd_id, 0, params)
        })();
        if ok.is_err() {
            self.failed = true;
            return false;
        }
        (self.tempo, self.semitones) = (tempo, semitones);
        (self.want_tempo, self.want_semitones) = (tempo, semitones);
        self.starting = true;
        self.chunk_pos = start as f64;
        self.out_len = 0;
        self.out_at = 0;
        self.since_cmd = 0;
        true
    }

    /// Prepara la sesión para un disparo que todavía no llegó: se posiciona y
    /// va calculando el primer pedazo. Es lo caro de arrancar (el análisis
    /// espectral empieza de cero), así que se hace en bloques tranquilos, un
    /// poco por vez (llamar hasta que dé `Ready`), y el disparo, si coincide,
    /// arranca sin costo.
    pub fn prime(&mut self, s: &Sample, want: Armed) -> Prime {
        match self.armed {
            Some(a) if a.matches(&want) && !self.priming => return Prime::Ready,
            Some(a) if a.matches(&want) => {}
            _ => {
                // Posicionarse ya cuesta: es todo lo de esta vez.
                if !self.begin(want.start, want.end, want.loop_from, want.tempo, want.semitones) {
                    return Prime::No;
                }
                (self.armed, self.priming) = (Some(want), true);
                return Prime::Pending;
            }
        }
        // Una vuelta por vez: las mismas llamadas que haría el arranque en
        // frío, repartidas en varios bloques (suena igual).
        self.start_chunk();
        self.step(s);
        if self.failed {
            (self.armed, self.priming) = (None, false);
            return Prime::No;
        }
        if self.out_len > 0 {
            self.priming = false;
            return Prime::Ready;
        }
        Prime::Pending
    }

    /// Si la sesión se estaba preparando para este disparo, queda para
    /// sonar desde donde llegó (si le falta cebar, lo termina al sonar, igual
    /// que un arranque en frío) y devuelve `true`; si no, hay que arrancarla
    /// con `begin`.
    pub fn take_armed(&mut self, want: &Armed) -> bool {
        self.priming = false;
        self.armed.take().is_some_and(|a| a.matches(want))
    }

    /// Para qué disparo está preparada, si lo está.
    pub fn armed(&self) -> Option<Armed> {
        self.armed
    }

    /// Hasta cuándo puede trabajar la sesión en este bloque para arrancar
    /// (ver [`Cplx::waiting`]). `None`: sin límite.
    /// Se llama una vez por bloque.
    pub fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.deadline = deadline;
        self.granted = true;
    }

    /// Arrancar lejos del principio del sample es caro (la sesión procesa
    /// miles de cuadros anteriores antes de dar la primera muestra: varios
    /// milisegundos). Si no llegó preparada, ese trabajo se hace acá, hasta
    /// el límite del bloque; `true` = todavía no tiene nada que dar y la voz
    /// espera (entra unos milisegundos tarde, pero el bloque llega a tiempo y
    /// no se corta el audio de todo lo demás). Sin límite, termina acá.
    pub fn waiting(&mut self, s: &Sample) -> bool {
        if !self.starting || self.failed {
            return false;
        }
        self.start_chunk();
        for _ in 0..PRIME_TRIES * 16 {
            if !std::mem::take(&mut self.granted) && self.deadline.is_some_and(|d| Instant::now() >= d) {
                return true;
            }
            if self.step(s) {
                return false;
            }
        }
        false
    }

    /// Un frame del sample estirado.
    #[inline]
    pub fn frame(&mut self, s: &Sample) -> (f32, f32) {
        if self.out_at >= self.out_len {
            self.fill(s);
            if self.out_len == 0 {
                return (0.0, 0.0);
            }
        }
        let i = self.out_at * 2;
        self.out_at += 1;
        (self.out[i], self.out[i + 1])
    }

    /// El estirado falló: la voz tiene que terminar.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Pide el pedazo siguiente hasta que salga (después de posicionarse el
    /// análisis necesita juntar varias ventanas antes de dar audio). Antes
    /// se pedía una sola vez y, sin salida, la voz daba silencio en esa
    /// muestra y volvía a pedir en la próxima: huecos al arrancar, y el
    /// trabajo caro repetido muestra por muestra.
    fn fill(&mut self, s: &Sample) {
        for _ in 0..PRIME_TRIES {
            self.refill(s);
            if self.out_len > 0 || self.failed {
                return;
            }
        }
    }

    fn refill(&mut self, s: &Sample) {
        self.start_chunk();
        for _ in 0..16 {
            if self.step(s) {
                return;
            }
        }
    }

    /// Empieza a pedir un pedazo de salida.
    fn start_chunk(&mut self) {
        self.out_len = 0;
        self.out_at = 0;
        // Recién posicionada, la sesión descuenta su latencia de análisis y
        // reporta un punto anterior al inicio del tramo: la voz creía que se
        // había salido y terminaba (arrancando en 0 no se notaba).
        self.chunk_pos = self.session.position().max(self.start as f64);
        self.apply_wants();
    }

    /// Una vuelta: la sesión avanza, se le da lo que pide del sample y se lee
    /// lo que salió. `true` si salió algo (o falló): el pedazo está.
    fn step(&mut self, s: &Sample) -> bool {
        match self.session.advance(4).status {
            ProcessStatus::Fault => {
                self.failed = true;
                return true;
            }
            ProcessStatus::NeedSource if !self.feed(s) => {
                self.failed = true;
                return true;
            }
            _ => {}
        }
        let Ok(stamp) = self.session.read_output(&mut self.out) else {
            self.failed = true;
            return true;
        };
        if let Ok(receipt) = stamp.consumed(stamp.frames) {
            let _ = self.session.acknowledge(receipt);
        }
        if stamp.frames > 0 {
            self.starting = false;
            self.out_len = stamp.frames;
            self.since_cmd += stamp.frames;
            return true;
        }
        false
    }

    /// Le da a la sesión lo que pide del sample (silencio más allá del tramo).
    fn feed(&mut self, s: &Sample) -> bool {
        let Some(req) = self.session.source_request() else { return true };
        let n = req.frames.min(SUPPLY_FRAMES);
        self.scratch.clear();
        let limit = self.end.min(s.len() as u64);
        for i in 0..n as u64 {
            let at = req.start_frame + i;
            let (l, r) = if at < limit { s.frame(at as usize) } else { (0.0, 0.0) };
            self.scratch.push(l);
            self.scratch.push(r);
        }
        self.session.supply(req, &self.scratch).is_ok()
    }

    /// Agenda el tempo y el tono que se quieren si cambiaron de verdad.
    fn apply_wants(&mut self) {
        if self.since_cmd < MIN_GAP {
            return;
        }
        let moved = (self.want_tempo / self.tempo - 1.0).abs() > 0.002 || (self.want_semitones - self.semitones).abs() > 0.01;
        if !moved {
            return;
        }
        if let Some(p) = Self::parameters(self.want_tempo, self.want_semitones) {
            self.cmd_id += 1;
            if self.session.schedule(self.cmd_id, self.session.commit_horizon(), p).is_ok() {
                (self.tempo, self.semitones) = (self.want_tempo, self.want_semitones);
                self.since_cmd = 0;
            }
        }
    }
}
