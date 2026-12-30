//! teletrack — sampler/secuenciador de 8 pistas (inspiración: Octatrack).
//!
//! Las dos mitades:
//! - [`TeletrackUi`]: dueña del modelo y del pool de samples (los "slots" del
//!   OT). El pool nunca suelta un sample durante la sesión, así el hilo de audio
//!   jamás libera memoria al soltar un `Arc`.
//! - `TeletrackRt`: secuenciador y voces, corre en el callback de audio. Guarda
//!   su propia copia del banco y recibe cambios puntuales por un canal.

mod bank;
mod file;
pub mod fx;
mod browser;
mod gui;
mod ot;
mod ot_out;
mod otview;
mod patterns;
pub mod model;
mod rt;
pub mod slices;
pub mod stretch;
mod ui;
mod vst;

pub use model::{PARTS, PATTERNS, STEPS, TRACKS};
pub use gui::TILE_SIZE;
pub use ui::{CC_PARAMS, CC_XFADE, TeletrackUi};

use fx::FxRt;
use model::{ALL_TRACKS, Locks, POOL, Part, Pattern, SliceTable, Trig};
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU8, AtomicU64};
use tele_core::Machine;
use tele_dsp::{Cplx, Sample};

/// Patterns que entran en una cadena.
pub(crate) const CHAIN_MAX: usize = 16;

/// Instancias de plugins de una part: una por pista de audio y slot.
pub(crate) type PartFx = [[Option<Box<FxRt>>; model::FX_SLOTS]; TRACKS];

/// Mensajes UI → tiempo real. Todo lo grande viaja en un `Box` armado en la
/// UI; lo que el RT reemplaza vuelve por la cola de basura para liberarse allá.
enum Cmd {
    Pool { slot: usize, sample: Option<Arc<Sample>> },
    /// Mandar otra vez bancos y programas de las pistas MIDI (se conectó una salida).
    ResendPrograms,
    /// Una sesión de CPLX (se arman fuera del hilo de audio) para esa voz de esa pista.
    Complex { track: usize, voice: usize, session: Box<Cplx> },
    Slices { slot: usize, table: Box<SliceTable> },
    /// Pone (o vacía) un pattern entero.
    Pattern { id: usize, pattern: Option<Box<Pattern>> },
    Trig { pattern: usize, track: usize, step: usize, trig: Trig },
    PatternMeta { pattern: usize, part: u8, length: u16, speed: u8, per_track: bool, change: u8, start: u8, retrig_quant: u8 },
    TrackMeta { pattern: usize, track: usize, length: u16, speed: u8 },
    /// La part que usan las parts que nadie tocó.
    DefaultPart(Box<Part>),
    Part { part: usize, data: Option<Box<Part>> },
    Param { part: usize, track: usize, param: usize, value: u8 },
    /// Todas las instancias de plugins de una part.
    PartFx { part: usize, fx: Option<Box<PartFx>> },
    /// Plugin de un slot FX y su instancia ya creada (o `None` si el slot
    /// queda vacío o la part todavía no tiene instancias).
    Fx { part: usize, track: usize, slot: usize, plugin: u16, values: [u8; model::FX_PARAMS], rt: Option<Box<FxRt>> },
    /// Los efectos de una pista cambian de lugar: el slot `k` se queda con la
    /// instancia que estaba en `order[k]` (`u8::MAX`: queda vacío).
    FxOrder { part: usize, track: usize, order: [u8; model::FX_SLOTS] },
    SceneLocks { part: usize, scene: usize, track: usize, locks: Locks },
    SceneAb { part: usize, a: u8, b: u8 },
    XfadeCurve { part: usize, curve: u8 },
    Mute { track: usize, on: bool },
    /// La salida MIDI de la máquina, cerrada (`on`) o abierta.
    MidiOff { on: bool },
    SelectPattern { pattern: usize },
    /// El banco `from` pasa al lugar `to` (los del medio se corren): con
    /// sus patterns, sus parts y sus efectos. Lo que suena sigue sonando.
    MoveBank { from: usize, to: usize },
    /// El pattern que suena vuelve a empezar ya (si el transporte anda).
    Retrigger,
    /// El transporte de la máquina: `false` detiene su secuenciador (el del
    /// host sigue); `true` lo arranca en el próximo compás del host.
    Run(bool),
    /// Empieza una toma en la pista `track` (0..16), con la espera `quant`
    /// (`QUANT_*`). De audio: `ins` son las entradas de la interfaz (desde
    /// 1; la derecha en 0 = mono) y lo grabado sale, intercalado, por
    /// `tape`. MIDI: `ins.0` es el canal que escucha (`MIDI_IN_ALL` = todos).
    Rec { track: usize, quant: u8, ins: (u8, u8), tape: Option<Box<rtrb::Producer<f32>>> },
    /// Termina la toma: ya, o en la próxima marca de su espera.
    RecStop,
    /// Corta lo que suena en una pista de audio (y lo que esperaba su QUANT).
    StopTrack { track: usize },
    /// Cadena de patterns (id, repeticiones) y si está en marcha.
    Chain { entries: [(u16, u8); CHAIN_MAX], len: u8, on: bool },
    /// Tempo original del sample de un slot (para el timestretch).
    SampleTempo { slot: usize, bpm: f32 },
    /// Cuánto espera el sample de un slot, disparado a mano, para sonar (`QUANT_*`).
    SampleQuant { slot: usize, quant: u8 },
    /// Golpes del sample de un slot (para el estirado por golpes).
    Hits { slot: usize, hits: Option<Arc<Vec<f32>>> },
    /// Pone (o saca) una versión estirada en el lugar `index`.
    Stretched { index: usize, entry: Option<Stretched> },
    /// Dispara a mano la pista de audio `track` con estos locks.
    Fire { track: usize, locks: Locks },
    /// Lo mismo, pero arrancando en `from` (0..1 del sample entero).
    FireFrom { track: usize, locks: Locks, from: f32 },
    /// Toca a mano la pista MIDI `track` (0..8) con estos locks, hasta que
    /// la suelten (`on` en falso): suena como un trig, con su acorde y su
    /// arpegio.
    Play { track: usize, on: bool, locks: Locks },
    /// Secuencia del arpegiador de una pista MIDI.
    Arp { part: usize, track: usize, steps: [i8; model::ARP_STEPS], off: u16 },
    /// Los efectos apagados de la cadena de una pista (un bit por slot).
    FxOff { part: usize, track: usize, off: u8 },
    /// La onda dibujada de una pista, para sus LFO.
    Design { part: usize, track: usize, steps: [i8; model::LFO_STEPS], interp: u16 },
    /// Escucha previa de un sample por la salida CUE (`None` = cortar).
    /// Escucha previa (`None` = cortar), desde una fracción del sample.
    Audition(Option<Arc<Sample>>, f32),
}

/// Versión estirada de un sample del pool: tempo × 1000 y semitonos.
pub(crate) struct Stretched {
    pub(crate) slot: u8,
    pub(crate) ratio: u32,
    pub(crate) semis: i8,
    pub(crate) sample: Arc<Sample>,
}

/// Lo que el RT devuelve para que se libere en la UI (sólo se suelta).
#[allow(dead_code)]
pub(crate) enum Trash {
    Fx(Box<FxRt>),
    Pattern(Box<Pattern>),
    Part(Box<Part>),
    PartFx(Box<PartFx>),
    Slices(Box<SliceTable>),
    Sample(Arc<Sample>),
    Complex(Box<Cplx>),
    /// No es basura: el RT pide una versión estirada que no tiene.
    Want { slot: u8, ratio: u32, semis: i8 },
    /// La cinta de una toma que terminó.
    Tape(Box<rtrb::Producer<f32>>),
    /// No es basura: una nota que entró durante una toma MIDI, en qué paso.
    Note { track: u8, step: u16, note: u8, vel: u8 },
    /// Y cuánto duró (en ticks), cuando la soltaron.
    NoteLen { track: u8, step: u16, note: u8, ticks: u8 },
}

/// Estado que el RT publica para la UI.
pub(crate) struct Shared {
    /// Paso actual de cada pista (-1 = detenido).
    pub(crate) pos: [AtomicI32; ALL_TRACKS],
    /// Pattern que está sonando (o seleccionado, si está detenido).
    pub(crate) pattern: AtomicI32,
    /// Pattern en cola (-1 = ninguno).
    pub(crate) queued: AtomicI32,
    /// Lugar de la cadena que suena (-1 = sin cadena).
    pub(crate) chain_pos: AtomicI32,
    /// Cuánto lleva el pattern de su largo total: los bits de un `f32` 0..1
    /// (llega a 1 en el último tick), o `NOT_PLAYING` detenido.
    pub(crate) pattern_at: std::sync::atomic::AtomicU32,
    /// RETRIG apretado, esperando su marca (RETRIG QUANT).
    pub(crate) retrig_pending: std::sync::atomic::AtomicBool,
    /// Pistas de audio con un slice tocado a mano esperando su QUANT, un bit
    /// por pista.
    pub(crate) waiting: std::sync::atomic::AtomicU32,
    /// Posición del crossfader 0..127.
    pub(crate) xfade: AtomicU8,
    /// La escucha previa está sonando.
    pub(crate) auditioning: std::sync::atomic::AtomicBool,
    /// El secuenciador de la máquina: `RUN_OFF`, `RUN_ARMED` (espera el
    /// próximo compás del host) o `RUN_ON`.
    pub(crate) run: AtomicU8,
    /// La toma en curso: `REC_*`, cuántos cuadros (de audio) o notas (MIDI)
    /// lleva, y cuántas tomas terminaron desde que arrancó la máquina.
    pub(crate) rec: AtomicU8,
    pub(crate) rec_count: AtomicU64,
    pub(crate) rec_takes: std::sync::atomic::AtomicU32,
    /// Muestras de una toma que no entraron en la cinta (nadie la vaciaba).
    pub(crate) rec_lost: AtomicU64,
    /// Por dónde va sonando el sample de cada pista de audio: los bits de un
    /// `f32` 0..1, o `NOT_PLAYING`.
    pub(crate) playing_at: [std::sync::atomic::AtomicU32; TRACKS],
    /// El slice que suena en cada pista de audio (desde 1; 0 = nada o el
    /// sample entero).
    pub(crate) playing_slice: [AtomicU8; TRACKS],
    /// Pico de la entrada de la interfaz que se mezcla en cada pista de
    /// audio desde que la ventana lo leyó (bits de un `f32`; ella lo vuelve a 0).
    pub(crate) input_peak: [std::sync::atomic::AtomicU32; TRACKS],
    /// Por dónde va la envolvente de cada pista: el tramo en el byte alto y
    /// cuánto lleva de él (0..65535) abajo, o `NOT_PLAYING`.
    pub(crate) envelope_at: [std::sync::atomic::AtomicU32; TRACKS],
    /// Por dónde va la onda de cada LFO de cada pista (`pista * LFOS + n`),
    /// como el punto del recuadro de la página LFO: los bits de un `f32`
    /// 0..1, o `NOT_PLAYING`.
    pub(crate) lfo_at: [std::sync::atomic::AtomicU32; ALL_TRACKS * model::LFOS],
    /// Paso de la secuencia del arpegio que sonó último en cada pista MIDI
    /// (-1 = no hay arpegio en marcha).
    pub(crate) arp_at: [AtomicI32; model::MIDI_TRACKS],
    /// Notas que están sonando en cada pista MIDI, una por bit (0..127).
    pub(crate) sounding: [[AtomicU64; 2]; model::MIDI_TRACKS],
    /// Notas atacadas desde que la UI miró por última vez (las muy cortas
    /// pueden empezar y terminar entre dos dibujos): la UI las vacía.
    pub(crate) struck: [[AtomicU64; 2]; model::MIDI_TRACKS],
}

pub(crate) const NOT_PLAYING: u32 = u32::MAX;
pub(crate) const RUN_OFF: u8 = 0;
pub(crate) const RUN_ARMED: u8 = 1;
pub(crate) const RUN_ON: u8 = 2;
/// Sin toma; esperando su marca para empezar; grabando; esperando su marca
/// para terminar.
pub(crate) const REC_IDLE: u8 = 0;
pub(crate) const REC_ARMED: u8 = 1;
pub(crate) const REC_ROLLING: u8 = 2;
pub(crate) const REC_CLOSING: u8 = 3;
/// Canal de entrada de una pista MIDI que escucha todos.
pub(crate) const MIDI_IN_ALL: u8 = 17;

/// Crea una instancia: la mitad RT va al motor, la mitad UI a la TUI.
/// `plugins` son los efectos que se pueden cargar en los slots FX.
pub fn new(plugins: Arc<teleplug::Registry>) -> (Box<dyn Machine>, TeletrackUi) {
    let (tx, rx) = rtrb::RingBuffer::new(16_384);
    let (trash_tx, trash_rx) = rtrb::RingBuffer::new(1024);
    let shared = Arc::new(Shared {
        pos: std::array::from_fn(|_| AtomicI32::new(-1)),
        pattern: AtomicI32::new(0),
        queued: AtomicI32::new(-1),
        chain_pos: AtomicI32::new(-1),
        pattern_at: std::sync::atomic::AtomicU32::new(NOT_PLAYING),
        retrig_pending: std::sync::atomic::AtomicBool::new(false),
        waiting: std::sync::atomic::AtomicU32::new(0),
        xfade: AtomicU8::new(0),
        auditioning: std::sync::atomic::AtomicBool::new(false),
        run: AtomicU8::new(RUN_ON),
        rec: AtomicU8::new(REC_IDLE),
        rec_count: AtomicU64::new(0),
        rec_takes: std::sync::atomic::AtomicU32::new(0),
        rec_lost: AtomicU64::new(0),
        playing_at: std::array::from_fn(|_| std::sync::atomic::AtomicU32::new(NOT_PLAYING)),
        playing_slice: std::array::from_fn(|_| AtomicU8::new(0)),
        input_peak: std::array::from_fn(|_| std::sync::atomic::AtomicU32::new(0)),
        envelope_at: std::array::from_fn(|_| std::sync::atomic::AtomicU32::new(NOT_PLAYING)),
        lfo_at: std::array::from_fn(|_| std::sync::atomic::AtomicU32::new(NOT_PLAYING)),
        arp_at: std::array::from_fn(|_| AtomicI32::new(-1)),
        sounding: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU64::new(0))),
        struck: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU64::new(0))),
    });
    let rt = rt::TeletrackRt::new(rx, trash_tx, Arc::clone(&shared));
    (Box::new(rt), TeletrackUi::new(tx, trash_rx, shared, plugins))
}

const _: () = assert!(POOL <= 255, "SMPL es un byte, y 255 es \"sin lock\"");

/// Los archivos de audio que pide la tabla de un proyecto (sin los de fábrica),
/// con la ruta con que se van a leer. Sirve para leerlos antes, con avance.
pub fn pool_paths(table: &toml::Table, base_dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Some(toml::Value::Array(pool)) = table.get("pool") else { return Vec::new() };
    pool.iter()
        .filter_map(|v| v.as_str())
        .filter(|s| !s.starts_with("builtin:"))
        .map(|s| base_dir.join(s))
        .collect()
}
