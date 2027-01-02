use crate::model::*;
use crate::stretch::{self, STRETCH_SLOTS};
use crate::{CHAIN_MAX, Cmd, PartFx, Shared, Stretched, Trash};
use rtrb::{Consumer, Producer};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_core::{Machine, MidiBuffer, MidiMsg, ProcessContext, Transport};
use std::time::{Duration, Instant};
use tele_dsp::complex::Prime;
use tele_dsp::complex;
use tele_dsp::{Direction, Sample, Shape, Stretch, Voice, VoiceParams};

/// Suavizado de ganancia por sample (evita "zipper" al mover VOL/PAN).
const GAIN_SMOOTH: f32 = 0.002;
/// Ticks de un compás de 4/4 y de una negra.
const BAR_TICKS: i64 = 96;
/// Ticks de un paso (una semicorchea) para las esperas de los disparos a mano.
const STEP_TICKS: i64 = 6;
/// El control del pedal de sustain.
const SUSTAIN: u8 = 64;
/// Disparos a mano que pueden esperar a la vez.
const WAITING_MAX: usize = 32;

/// Por dónde va una toma.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// Espera su marca para empezar.
    Armed,
    Rolling,
    /// Espera su marca para terminar.
    Closing,
    /// Terminó en este bloque: falta devolver la cinta.
    Done,
}

/// Una toma: lo que entra por la interfaz (pista de audio) o las notas que
/// llegan por MIDI (pista MIDI), entre dos marcas de su espera.
struct Take {
    track: usize,
    quant: u8,
    ins: (u8, u8),
    tape: Option<Box<Producer<f32>>>,
    stage: Stage,
    /// Último tick visto mientras espera una marca (`i64::MIN` = ninguno:
    /// el primero que vea ya había empezado).
    seen: i64,
    /// Qué cuadros del bloque entran en la toma.
    from: usize,
    to: usize,
    /// Cuadros grabados, o notas.
    count: u64,
    /// Cuándo empezó a grabar, en el reloj de cuadros.
    began: u64,
    /// De cada nota apretada: en qué paso cayó (`NO_STEP` = no se está
    /// grabando) y cuándo.
    down: [u16; 128],
    down_at: [u64; 128],
}

/// Un disparo a mano esperando su marca.
struct Waiting {
    track: usize,
    locks: Locks,
    from: Option<f32>,
    quant: u8,
}
const BEAT_TICKS: i64 = 24;

/// Parámetros de la envolvente de volumen, en el orden de `Track::live_env`.
const ENVELOPE: [Param; 8] =
    [Param::Atk, Param::Hold, Param::Dec, Param::Sus, Param::Rel, Param::AtkShape, Param::DecShape, Param::RelShape];

fn shape(v: u8) -> Shape {
    match v {
        1 => Shape::Exp,
        2 => Shape::Log,
        _ => Shape::Linear,
    }
}

/// REL en segundos: al máximo no suelta nunca.
fn release_secs(v: u8) -> f32 {
    if v >= 127 { f32::INFINITY } else { curve(v, 8.0) }
}

#[inline]
fn curve(v: u8, max_secs: f32) -> f32 {
    let x = v as f32 / 127.0;
    x * x * max_secs
}

struct Track {
    /// Tres voces, para fundir las anteriores al redisparar.
    voices: [Voice; 3],
    current: usize,
    /// Locks del último trig disparado: valen hasta el próximo trig.
    locks: Locks,
    gain: [f32; 2],
    /// Para seguir a RATE con la voz sonando: velocidad con la que se disparó
    /// la voz y valor de RATE (−1..1) de ese momento.
    live: (f32, f32),
    /// Para seguir a PTCH: su valor al disparar (`None` = esta voz no lo
    /// sigue: es una versión estirada hecha para ese tono).
    live_pitch: Option<f32>,
    /// Cómo sigue la voz a los cambios de tempo del proyecto.
    live_tempo: Follow,
    /// Envolvente (ATK, HOLD, DEC, SUS, REL) que tiene puesta la voz.
    live_env: [u8; 8],
    /// MODE con que suena la voz (si cambia, se cambia en caliente).
    live_mode: u8,
    /// La voz suena con CPLX en tiempo real (y puede cambiar de modo en caliente).
    live_cplx: bool,
    /// La pista estaba en silencio al disparar: la ganancia salta al objetivo.
    snap_gain: bool,
    /// Cuánto de la pista y cuánto de la entrada de audio (InL/InR) van a
    /// sus efectos, siguiendo a INP sin saltos.
    in_gain: [f32; 2],
    /// El slice que suena (desde 1; 0 = el sample entero).
    live_slice: u8,
    buf: [Vec<f32>; 2],
}

/// Qué hace una voz cuando cambia el tempo mientras suena.
#[derive(Clone, Copy, PartialEq)]
enum Follow {
    /// Nada: MODE PTCH no tiene relación con el tempo.
    No,
    /// BEAT, TONE y TEXT: estira al tempo, con el tempo del sample (BPM).
    Stretch(f32),
    /// CPLX: la versión estirada ya está hecha para el tempo del disparo; sin
    /// otra, la voz sigue al cambio como una cinta (cambia también el tono).
    Tape(f64),
    /// TAPE: la velocidad es siempre la del tempo del proyecto sobre el BPM
    /// del sample (cambia también el tono).
    Ratio(f32),
}

impl Default for Track {
    fn default() -> Self {
        Self { voices: Default::default(), current: 0, locks: EMPTY_LOCKS, gain: [0.0; 2], live: (1.0, 1.0), live_pitch: None, live_tempo: Follow::No, live_env: [0; 8], live_mode: 0, live_cplx: false, snap_gain: false, in_gain: [1.0, 0.0], live_slice: 0, buf: Default::default() }
    }
}

impl Track {
    fn choke(&mut self) {
        for v in self.voices.iter_mut() {
            v.choke();
        }
    }
}

/// Notas que una pista MIDI tiene sonando.
#[derive(Clone, Copy)]
struct Held {
    channel: u8,
    notes: [u8; CHORD],
    count: u8,
    /// Frames que faltan para el note off, contados desde el inicio del
    /// bloque (`u64::MAX` = hasta que algo las corte).
    off_in: u64,
}

impl Held {
    fn notes(&self) -> &[u8] {
        &self.notes[..self.count as usize]
    }
}

/// Acorde que el arpegiador de una pista está recorriendo.
#[derive(Clone, Copy)]
struct Arp {
    channel: u8,
    vel: u8,
    notes: [u8; CHORD],
    count: u8,
    /// Frames hasta que se corta (lo que dura la nota del trig), contados
    /// como `Held::off_in`.
    gate_in: u64,
    /// Ticks desde su última nota y notas que lleva tocadas.
    sub: u32,
    played: u32,
    /// Nació en este tick: recién el próximo cuenta.
    fresh: bool,
    /// Orden de la vuelta, en el modo SHFL.
    order: [u8; CHORD],
}

struct MidiTrack {
    held: Option<Held>,
    arp: Option<Arp>,
    /// Locks del último trig disparado: valen hasta el próximo trig.
    locks: Locks,
    /// Último valor enviado de cada CC (para no repetir).
    last_cc: [Option<(u8, u8)>; 2],
    /// Canal, banco, sub-banco y programa como se mandaron la última vez.
    last_prog: Option<[u8; 4]>,
    /// Paso de la secuencia del arpegio que sonó último (-1 = ninguno).
    arp_at: i8,
    /// Para los modos al azar.
    rng: u32,
    /// Lo reenviado en vivo que sigue apretado (notas y pedal), y por dónde
    /// entró y salió: (canal que escucha, canal de salida).
    thru: [u64; 2],
    thru_pedal: bool,
    thru_route: (u8, u8),
}

impl Default for MidiTrack {
    fn default() -> Self {
        Self { held: None, arp: None, locks: EMPTY_LOCKS, last_cc: [None; 2], last_prog: None, arp_at: -1, rng: 0x9e37_79b9, thru: [0; 2], thru_pedal: false, thru_route: (0, 0) }
    }
}

/// Un LFO de una pista: por dónde va (en vueltas desde que arrancó), su
/// número al azar de esta vuelta y el valor en que quedó fijo (HOLD).
#[derive(Clone, Copy)]
struct Lfo {
    phase: f64,
    rnd: f32,
    held: f32,
}

/// Lo que los LFO de una pista le suman a sus parámetros ahora: a cuál
/// (`NO_LOCK` = a ninguno) y cuánto, en unidades de perilla.
type Mods = [(u8, f32); LFOS];
const NO_MODS: Mods = [(NO_LOCK, 0.0); LFOS];

/// El valor `base` del parámetro `p` con lo que le suman los LFO.
fn modulated(base: u8, p: Param, mods: &Mods) -> f32 {
    let mut x = base as f32;
    let mut moved = false;
    for (target, offset) in mods {
        if *target == p as u8 {
            x += offset;
            moved = true;
        }
    }
    if !moved {
        return x;
    }
    let i = p.info();
    x.clamp(i.min as f32, i.max as f32)
}

fn modulated_u8(base: u8, p: Param, mods: &Mods) -> u8 {
    modulated(base, p, mods).round() as u8
}

/// Por dónde va la onda de un LFO: da vueltas, o se queda al final de la
/// primera (ONE) o en su mitad (HALF).
fn lfo_phase(mode: u8, phase: f64) -> f32 {
    match mode {
        LFO_ONE | LFO_SYNC_ONE => phase.min(1.0) as f32,
        LFO_HALF | LFO_SYNC_HALF => phase.min(0.5) as f32,
        _ => phase.fract() as f32,
    }
}

/// Un número al azar (xorshift): sin allocations ni estado global.
fn random(state: &mut u32) -> u32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

const NO_STEP: u16 = u16::MAX;
const NO_DUE: (u64, u16) = (u64::MAX, 0);

/// Lo que decide un disparo de una pista de audio (ver `audio_plan`).
struct AudioPlan {
    sample: Arc<Sample>,
    slot: usize,
    slice: u8,
    tuning: f32,
    rate: f32,
    speed: f32,
    mode: u8,
    live_cplx: bool,
    stretch: Stretch,
    params: VoiceParams,
    env: [u8; 8],
    /// La versión estirada que falta pedirle a la UI.
    want: Option<Trash>,
}

pub(crate) struct TeletrackRt {
    cmds: Consumer<Cmd>,
    trash: Producer<Trash>,
    transport: Transport,
    shared: Arc<Shared>,
    pool: [Option<Arc<Sample>>; POOL],
    slices: [Option<Box<SliceTable>>; POOL],
    /// Tempo original de cada sample y versiones estiradas a mano.
    sample_bpm: [f32; POOL],
    /// Espera de cada sample disparado a mano (`QUANT_*`).
    sample_quant: [u8; POOL],
    /// Disparos a mano que esperan su marca: pista, p-locks, desde dónde y la espera.
    waiting: Vec<Waiting>,
    hits: [Option<Arc<Vec<f32>>>; POOL],
    stretched: [Option<Stretched>; STRETCH_SLOTS],
    /// `MAX_PATTERNS` lugares; `None` = pattern vacío.
    patterns: Vec<Option<Box<Pattern>>>,
    empty: Box<Pattern>,
    /// `MAX_PARTS` lugares; `None` = la part de fábrica.
    parts: Vec<Option<Box<Part>>>,
    default_part: Box<Part>,
    /// Instancias de plugins por part (las crea la UI cuando hacen falta).
    fx: Vec<Option<Box<PartFx>>>,
    tracks: [Track; TRACKS],
    midi_tracks: [MidiTrack; MIDI_TRACKS],
    mutes: [bool; ALL_TRACKS],
    /// Mientras se dispara a mano desde un punto: dónde arranca la voz.
    start_at: Option<f32>,
    sample_rate: f32,
    tempo: f64,
    pattern: usize,
    queued: Option<usize>,
    /// Pidieron volver a empezar el pattern: pasa en el próximo tick.
    retrigger: bool,
    /// El secuenciador de la máquina anda (con el transporte del host).
    seq_on: bool,
    /// Detenido, le dieron play con el host andando: arranca en el próximo
    /// compás. El último tick que vio mientras espera (`i64::MIN` = ninguno).
    armed: Option<i64>,
    /// La toma en curso.
    take: Option<Take>,
    chain: [(u16, u8); CHAIN_MAX],
    chain_len: usize,
    chain_on: bool,
    /// Lugar de la cadena que suena y vueltas que lleva.
    chain_pos: usize,
    chain_reps: u8,
    /// Ticks desde que arrancó el pattern (o su última vuelta).
    master: u32,
    /// Paso de cada pista y ticks que lleva en él.
    pos: [u16; ALL_TRACKS],
    sub: [u32; ALL_TRACKS],
    /// Último tick absoluto procesado (-1 = detenido).
    last_tick: i64,
    /// Detenido, los arpegios tocados a mano siguen el tempo con este reloj:
    /// la fracción de tick que lleva.
    idle: f64,
    /// Part con la que se mandaron los programas (otra los manda de nuevo).
    prog_part: usize,
    /// Frames procesados desde que arrancó: el reloj de los trigs corridos.
    clock: u64,
    /// Trigs con microtiming que esperan su momento, dos por pista (el
    /// atrasado del paso actual y el adelantado del que sigue): cuándo y
    /// qué paso. `u64::MAX` = ninguno.
    due: [[(u64, u16); 2]; ALL_TRACKS],
    /// Retrigs pendientes de cada pista de audio: cuándo es el próximo,
    /// cada cuánto (en muestras) y cuántos faltan; y los locks del trig.
    retrig: [(u64, u64, u8); TRACKS],
    retrig_locks: [Locks; TRACKS],
    due_min: u64,
    /// Paso que ya se disparó adelantado (`NO_STEP` = ninguno).
    early: [u16; ALL_TRACKS],
    /// Vueltas que lleva cada pista y si pasó su última condición.
    laps: [u32; ALL_TRACKS],
    /// El paso en que la pista entró al pattern, si fue por la mitad (un
    /// cambio que no vuelve al paso 1). Los pasos anteriores llevan una
    /// vuelta menos: cada uno cuenta las veces que sonó desde el cambio.
    joined: [u16; ALL_TRACKS],
    passed: [bool; ALL_TRACKS],
    rng: u32,
    lfos: [[Lfo; LFOS]; ALL_TRACKS],
    /// El próximo paso de cada pista de audio, para prepararle de antemano
    /// la sesión CPLX (`NO_STEP` = nada que preparar), y por cuál pista
    /// sigue la ronda.
    arm_next: [u16; TRACKS],
    arm_cursor: usize,
    /// Pistas a las que les falta preparar el primer trig del pattern que
    /// viene, y para cuál se marcaron.
    arm_up: [bool; TRACKS],
    arm_up_for: Option<usize>,
    /// La salida MIDI está cerrada: no sale ningún mensaje de la máquina. Y
    /// cuántos eventos del bloque en que se cerró pasan igual (los note off
    /// de lo que estaba sonando).
    midi_off: bool,
    midi_keep: usize,
    /// Suena en vivo: un arranque en frío de CPLX se reparte en varios
    /// bloques en vez de pasarse del tiempo de uno.
    realtime: bool,
    /// En este bloque arrancó alguna voz CPLX (entonces no se prepara nada más).
    cplx_started: bool,
    /// Escucha previa: va a la salida CUE.
    audition: Voice,
    cue: [Vec<f32>; 2],
    /// Las pistas que se sacan aparte (bit por pista): no se suman a la
    /// salida de la máquina y quedan en `outs` para quien las pida.
    split: u32,
    outs: Vec<[Vec<f32>; 2]>,
}

impl TeletrackRt {
    pub(crate) fn new(cmds: Consumer<Cmd>, trash: Producer<Trash>, shared: Arc<Shared>) -> Self {
        let mut tracks: [Track; TRACKS] = Default::default();
        for t in tracks.iter_mut() {
            t.locks = EMPTY_LOCKS;
        }
        Self {
            cmds,
            trash,
            transport: Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 },
            shared,
            pool: std::array::from_fn(|_| None),
            slices: std::array::from_fn(|_| None),
            sample_bpm: [120.0; POOL],
            sample_quant: [0; POOL],
            waiting: Vec::with_capacity(WAITING_MAX),
            hits: std::array::from_fn(|_| None),
            stretched: std::array::from_fn(|_| None),
            patterns: (0..MAX_PATTERNS).map(|_| None).collect(),
            empty: Box::default(),
            parts: (0..MAX_PARTS).map(|_| None).collect(),
            default_part: Box::default(),
            fx: (0..MAX_PARTS).map(|_| None).collect(),
            tracks,
            midi_tracks: Default::default(),
            mutes: [false; ALL_TRACKS],
            start_at: None,
            sample_rate: 48_000.0,
            tempo: 120.0,
            pattern: 0,
            queued: None,
            retrigger: false,
            seq_on: true,
            armed: None,
            take: None,
            chain: [(0, 1); CHAIN_MAX],
            chain_len: 0,
            chain_on: false,
            chain_pos: 0,
            chain_reps: 0,
            master: 0,
            pos: [0; ALL_TRACKS],
            sub: [0; ALL_TRACKS],
            last_tick: -1,
            idle: 0.0,
            prog_part: usize::MAX,
            clock: 0,
            due: [[NO_DUE; 2]; ALL_TRACKS],
            retrig: [(0, 0, 0); TRACKS],
            retrig_locks: [[NO_LOCK; PARAMS]; TRACKS],
            due_min: u64::MAX,
            early: [NO_STEP; ALL_TRACKS],
            laps: [0; ALL_TRACKS],
            joined: [0; ALL_TRACKS],
            passed: [false; ALL_TRACKS],
            rng: 0x1234_5678,
            lfos: [[Lfo { phase: 0.0, rnd: 0.0, held: 0.0 }; LFOS]; ALL_TRACKS],
            arm_next: [NO_STEP; TRACKS],
            arm_cursor: 0,
            arm_up: [false; TRACKS],
            arm_up_for: None,
            midi_off: false,
            midi_keep: 0,
            realtime: false,
            cplx_started: false,
            audition: Voice::default(),
            cue: [Vec::new(), Vec::new()],
            split: 0,
            outs: Vec::new(),
        }
    }

    #[inline]
    fn pat(&self) -> &Pattern {
        self.patterns[self.pattern].as_deref().unwrap_or(&self.empty)
    }

    /// Part (global) del pattern que suena.
    #[inline]
    fn part_index(&self) -> usize {
        self.pattern / PATTERNS * PARTS + (self.pat().part as usize).min(PARTS - 1)
    }

    fn part(&self) -> &Part {
        self.parts[self.part_index()].as_deref().unwrap_or(&self.default_part)
    }

    /// Manda algo a liberar a la UI. Con la cola llena es mejor perder la
    /// memoria que liberarla en el hilo de audio.
    fn discard(&mut self, t: Trash) {
        if let Err(rtrb::PushError::Full(t)) = self.trash.push(t) {
            std::mem::forget(t);
        }
    }

    fn apply(&mut self, cmd: Cmd, out: &mut MidiBuffer) {
        match cmd {
            // El `Arc` reemplazado se suelta acá, pero el pool de la UI conserva
            // otra referencia: es sólo un decremento, no una liberación.
            Cmd::Pool { slot, sample } => self.pool[slot] = sample,
            Cmd::ResendPrograms => self.forget_programs(),
            Cmd::Slices { slot, table } => {
                if let Some(old) = self.slices[slot].replace(table) {
                    self.discard(Trash::Slices(old));
                }
            }
            Cmd::Pattern { id, pattern } => {
                if let Some(old) = std::mem::replace(&mut self.patterns[id], pattern) {
                    self.discard(Trash::Pattern(old));
                }
            }
            Cmd::Trig { pattern, track, step, trig } => {
                if let Some(p) = self.patterns[pattern].as_deref_mut() {
                    p.tracks[track].trigs[step] = trig;
                }
            }
            Cmd::PatternMeta { pattern, part, length, speed, per_track, change, start, retrig_quant } => {
                if let Some(p) = self.patterns[pattern].as_deref_mut() {
                    (p.part, p.length, p.speed, p.per_track, p.change, p.start) = (part, length, speed, per_track, change, start);
                    p.retrig_quant = retrig_quant;
                }
            }
            Cmd::TrackMeta { pattern, track, length, speed } => {
                if let Some(p) = self.patterns[pattern].as_deref_mut() {
                    (p.tracks[track].length, p.tracks[track].speed) = (length, speed);
                }
            }
            Cmd::DefaultPart(part) => {
                let old = std::mem::replace(&mut self.default_part, part);
                self.discard(Trash::Part(old));
            }
            Cmd::Part { part, data } => {
                if let Some(old) = std::mem::replace(&mut self.parts[part], data) {
                    self.discard(Trash::Part(old));
                }
            }
            Cmd::Param { part, track, param, value } => {
                if let Some(p) = self.parts[part].as_deref_mut() {
                    p.tracks[track].params[param] = value;
                }
            }
            Cmd::PartFx { part, fx } => {
                if let Some(old) = std::mem::replace(&mut self.fx[part], fx) {
                    self.discard(Trash::PartFx(old));
                }
            }
            Cmd::Fx { part, track, slot, plugin, values, rt } => {
                if let Some(p) = self.parts[part].as_deref_mut() {
                    let pt = &mut p.tracks[track];
                    pt.fx[slot] = plugin;
                    for (n, v) in values.into_iter().enumerate() {
                        pt.params[Param::fx(slot, n) as usize] = v;
                    }
                }
                let old = match self.fx[part].as_deref_mut() {
                    Some(fx) if track < TRACKS => std::mem::replace(&mut fx[track][slot], rt),
                    _ => rt,
                };
                if let Some(old) = old {
                    self.discard(Trash::Fx(old));
                }
            }
            Cmd::FxOrder { part, track, order } => {
                // Las instancias siguen a sus efectos sin cortarse; la que no
                // quedó en ningún lugar se devuelve.
                let mut old: [Option<Box<crate::FxRt>>; FX_SLOTS] = Default::default();
                if let Some(fx) = self.fx[part].as_deref_mut().filter(|_| track < TRACKS) {
                    std::mem::swap(&mut old, &mut fx[track]);
                    for (place, from) in fx[track].iter_mut().zip(order) {
                        *place = old.get_mut(from as usize).and_then(Option::take);
                    }
                }
                for rt in old.into_iter().flatten() {
                    self.discard(Trash::Fx(rt));
                }
            }
            Cmd::SceneLocks { part, scene, track, locks } => {
                if let Some(p) = self.parts[part].as_deref_mut() {
                    p.scenes[scene][track] = locks;
                }
            }
            Cmd::SceneAb { part, a, b } => {
                if let Some(p) = self.parts[part].as_deref_mut() {
                    (p.scene_a, p.scene_b) = (a, b);
                }
            }
            Cmd::XfadeCurve { part, curve } => {
                if let Some(p) = self.parts[part].as_deref_mut() {
                    p.xfade_curve = curve;
                }
            }
            Cmd::Mute { track, on } => {
                self.mutes[track] = on;
                // Una pista de audio muteada sigue sonando por debajo (sólo se
                // cierra su salida): al desmutearla sigue por donde iba.
                if on && track >= TRACKS {
                    self.release_note(track - TRACKS, 0, out);
                }
            }
            Cmd::MidiOff { on: true } => {
                // Lo que estaba sonando se corta (sus note off salen) y de ahí
                // en más no sale nada.
                for m in 0..MIDI_TRACKS {
                    self.release_note(m, 0, out);
                    self.release_thru(m, 0, out);
                    (self.midi_tracks[m].arp, self.midi_tracks[m].arp_at) = (None, -1);
                }
                self.midi_off = true;
                self.midi_keep = out.len();
            }
            Cmd::MidiOff { on: false } => {
                // Los aparatos no se enteraron de nada mientras tanto: bancos,
                // programas y controles salen de nuevo.
                self.midi_off = false;
                self.forget_programs();
                for mt in self.midi_tracks.iter_mut() {
                    mt.last_cc = [None; 2];
                }
            }
            Cmd::MoveBank { from, to } => {
                use crate::bank::{moved, shift};
                shift(&mut self.patterns, PATTERNS, from, to);
                shift(&mut self.parts, PARTS, from, to);
                shift(&mut self.fx, PARTS, from, to);
                let place = |id: usize| moved(id / PATTERNS, from, to) * PATTERNS + id % PATTERNS;
                self.pattern = place(self.pattern);
                self.queued = self.queued.map(place);
                // La misma part en otro lugar: los programas MIDI no se mandan de nuevo.
                if self.prog_part < MAX_PARTS {
                    self.prog_part = moved(self.prog_part / PARTS, from, to) * PARTS + self.prog_part % PARTS;
                }
                for entry in self.chain.iter_mut().take(self.chain_len) {
                    entry.0 = place(entry.0 as usize) as u16;
                }
                self.shared.pattern.store(self.pattern as i32, Ordering::Relaxed);
            }
            Cmd::SelectPattern { pattern } => {
                if self.last_tick < 0 {
                    self.leave_bank(pattern);
                    self.pattern = pattern;
                    self.queued = None;
                } else {
                    self.queued = Some(pattern);
                }
            }
            // Con el próximo tick, que es donde el secuenciador puede arrancar.
            Cmd::Retrigger => self.retrigger = self.last_tick >= 0,
            Cmd::Rec { track, quant, ins, tape } => {
                // Una toma a la vez: la que llega con otra en curso se descarta.
                if self.take.is_some() {
                    if let Some(tape) = tape {
                        self.discard(Trash::Tape(tape));
                    }
                } else {
                    // Con una espera y el transporte andando arranca en su
                    // marca; si no, ya.
                    let clocked = quant != QUANT_DIRECT && self.transport.playing;
                    let stage = if clocked { Stage::Armed } else { Stage::Rolling };
                    self.take = Some(Take {
                        track,
                        quant,
                        ins,
                        tape,
                        stage,
                        seen: i64::MIN,
                        from: 0,
                        to: 0,
                        count: 0,
                        began: self.clock,
                        down: [NO_STEP; 128],
                        down_at: [0; 128],
                    });
                }
            }
            Cmd::RecStop => {
                let clocked = self.transport.playing;
                if let Some(t) = self.take.as_mut() {
                    match t.stage {
                        // Todavía no había empezado: no queda nada.
                        Stage::Armed => t.stage = Stage::Done,
                        Stage::Rolling if clocked && t.quant != QUANT_DIRECT => (t.stage, t.seen) = (Stage::Closing, i64::MIN),
                        Stage::Rolling => t.stage = Stage::Done,
                        Stage::Closing | Stage::Done => {}
                    }
                }
            }
            Cmd::Run(false) => (self.seq_on, self.armed) = (false, None),
            // Con el host detenido no hay compás que esperar: arranca con él.
            Cmd::Run(true) if !self.seq_on => {
                if self.transport.playing {
                    self.armed = Some(i64::MIN);
                } else {
                    self.seq_on = true;
                }
            }
            Cmd::Run(true) => {}
            Cmd::StopTrack { track } => {
                if let Some(t) = self.tracks.get_mut(track) {
                    t.choke();
                }
                self.waiting.retain(|w| w.track != track);
            }
            Cmd::Chain { entries, len, on } => {
                (self.chain, self.chain_len) = (entries, (len as usize).min(CHAIN_MAX));
                self.chain_on = on && self.chain_len > 0;
                // Si lo que suena está en la cadena, sigue desde ahí.
                self.chain_pos = (0..self.chain_len).find(|&i| self.chain[i].0 as usize == self.pattern).unwrap_or(0);
                self.chain_reps = 0;
                if self.chain_on && self.last_tick < 0 {
                    self.pattern = self.chain[self.chain_pos].0 as usize;
                }
            }
            Cmd::Audition(sample, start) => match sample {
                Some(s) => {
                    let p = VoiceParams { release: 0.02, start, ..Default::default() };
                    self.audition.trigger(&s, self.sample_rate, p);
                }
                None => self.audition.choke(),
            },
            Cmd::Complex { track, voice, session } => {
                if let Some(old) = self.tracks[track].voices[voice].install_complex(session) {
                    self.discard(Trash::Complex(old));
                }
            }
            Cmd::SampleTempo { slot, bpm } => self.sample_bpm[slot] = bpm,
            Cmd::SampleQuant { slot, quant } => self.sample_quant[slot] = quant,
            // La UI conserva su referencia: acá sólo baja la cuenta.
            Cmd::Hits { slot, hits } => self.hits[slot] = hits,
            Cmd::Stretched { index, entry } => {
                if let Some(old) = std::mem::replace(&mut self.stretched[index], entry) {
                    self.discard(Trash::Sample(old.sample));
                }
            }
            Cmd::Fire { track, locks } => self.fire_by_hand(track, locks, None),
            Cmd::FireFrom { track, locks, from } => self.fire_by_hand(track, locks, Some(from)),
            // Suena hasta que la suelten (o la pise un trig de la pista). Su
            // arpegio, detenido, arranca con un tick entero por delante.
            Cmd::Play { track, on: true, locks } => {
                self.idle = 0.0;
                self.trigger_midi(track, &locks, None, 0, out);
            }
            Cmd::Play { track, .. } => self.release_note(track, 0, out),
            Cmd::Design { part, track, steps, interp } => {
                if let Some(p) = self.parts[part].as_deref_mut() {
                    (p.tracks[track].design, p.tracks[track].design_interp) = (steps, interp);
                }
            }
            Cmd::Arp { part, track, steps, off } => {
                if let Some(p) = self.parts[part].as_deref_mut() {
                    (p.tracks[track].arp, p.tracks[track].arp_off) = (steps, off);
                }
            }
            Cmd::FxOff { part, track, off } => {
                if let Some(p) = self.parts[part].as_deref_mut() {
                    p.tracks[track].fx_off = off;
                }
            }
        }
    }

    /// Un disparo a mano: suena ya o, si el sample pide esperar y el
    /// transporte anda, queda esperando su marca.
    fn fire_by_hand(&mut self, track: usize, locks: Locks, from: Option<f32>) {
        let quant = if self.transport.playing && self.last_tick >= 0 {
            let part = *self.part();
            let xfade = self.shared.xfade.load(Ordering::Relaxed);
            let slot = resolve(&part, track, &locks, xfade, Param::Smpl) as usize;
            self.sample_quant.get(slot).copied().unwrap_or(QUANT_DIRECT)
        } else {
            QUANT_DIRECT
        };
        if quant == QUANT_DIRECT {
            return self.sound_by_hand(track, &locks, from);
        }
        // Con la cola llena, suena ya antes que perderse.
        if self.waiting.len() >= WAITING_MAX {
            return self.sound_by_hand(track, &locks, from);
        }
        self.waiting.push(Waiting { track, locks, from, quant });
    }

    fn sound_by_hand(&mut self, track: usize, locks: &Locks, from: Option<f32>) {
        self.start_at = from;
        self.trigger_audio(track, locks, 0, 1.0);
        self.start_at = None;
    }

    /// En cada tick, suenan los disparos cuya marca llegó: múltiplos de N
    /// pasos del reloj, o el principio del pattern.
    fn fire_waiting(&mut self, abs: i64) {
        let mut i = 0;
        while i < self.waiting.len() {
            let due = match quant_steps(self.waiting[i].quant) {
                Some(n) => abs % (n as i64 * STEP_TICKS) == 0,
                None => self.master == 0,
            };
            if due {
                let w = self.waiting.swap_remove(i);
                self.sound_by_hand(w.track, &w.locks, w.from);
            } else {
                i += 1;
            }
        }
    }

    /// Frames que dura un tick del reloj al tempo actual.
    fn tick_frames(&self) -> f64 {
        60.0 / self.tempo.max(1.0) / TICKS_PER_BEAT * self.sample_rate as f64
    }

    /// Corta lo que suena en la pista MIDI `m`, y su arpegio.
    fn release_note(&mut self, m: usize, frame: usize, out: &mut MidiBuffer) {
        let mt = &mut self.midi_tracks[m];
        mt.arp = None;
        mt.arp_at = -1;
        if let Some(h) = mt.held.take() {
            let at = h.off_in.min(frame as u64) as usize;
            for &n in h.notes() {
                out.push(at, MidiMsg::note_off(h.channel, n));
            }
        }
    }

    /// Hace sonar las notas de `new` en la pista MIDI `m`. Lo que sonaba se
    /// suelta antes; con `legato`, si todavía sonaba, después de atacar las
    /// nuevas (un sinte monofónico las liga). La nota que se repite se
    /// suelta antes igual: si no, su note off apagaría a la nueva.
    fn sound(&mut self, m: usize, new: Held, vel: u8, legato: bool, frame: usize, out: &mut MidiBuffer) {
        // Dos notas que se tocan (una termina justo donde empieza la otra)
        // cuentan como encimadas: el redondeo no decide si hay legato.
        let slack = (self.sample_rate / 500.0) as u64;
        let mt = &mut self.midi_tracks[m];
        let old = mt.held.take();
        let tied = legato && old.is_some_and(|h| h.channel == new.channel && h.off_in.saturating_add(slack) >= frame as u64);
        if let Some(h) = old {
            let at = h.off_in.min(frame as u64) as usize;
            for &n in h.notes().iter().filter(|n| !tied || new.notes().contains(n)) {
                out.push(at, MidiMsg::note_off(h.channel, n));
            }
        }
        let struck = &self.shared.struck[m];
        for &n in new.notes() {
            out.push(frame, MidiMsg::note_on(new.channel, n, vel));
            struck[(n >> 6) as usize & 1].fetch_or(1 << (n & 63), Ordering::Relaxed);
        }
        if let Some(h) = old.filter(|_| tied) {
            for &n in h.notes().iter().filter(|n| !new.notes().contains(n)) {
                out.push(frame, MidiMsg::note_off(h.channel, n));
            }
        }
        mt.held = (new.count > 0).then_some(new);
    }

    /// Manda el banco y el programa de la pista MIDI `m`, si cambiaron desde
    /// la última vez (o cambió el canal).
    fn send_program(&mut self, m: usize, frame: usize, out: &mut MidiBuffer) {
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        let index = self.part_index();
        let part: &Part = self.parts[index].as_deref().unwrap_or(&self.default_part);
        let mt = &mut self.midi_tracks[m];
        let now = [Param::Chan, Param::Bank, Param::Sbnk, Param::Prog].map(|p| resolve(part, TRACKS + m, &mt.locks, xfade, p));
        if mt.last_prog == Some(now) {
            return;
        }
        let before = mt.last_prog.replace(now).unwrap_or([0; 4]);
        let [chan, bank, sbnk, prog] = now;
        if chan == 0 {
            return;
        }
        let moved = chan != before[0];
        if bank != 0 && (moved || bank != before[1]) {
            out.push(frame, MidiMsg::cc(chan - 1, 0, bank - 1));
        }
        if sbnk != 0 && (moved || sbnk != before[2]) {
            out.push(frame, MidiMsg::cc(chan - 1, 32, sbnk - 1));
        }
        // Un banco recién vale con el cambio de programa que le sigue.
        if prog != 0 {
            out.push(frame, MidiMsg::program(chan - 1, prog - 1));
        }
    }

    /// Olvida lo que se mandó: el próximo `sync_programs` manda todo de nuevo.
    fn forget_programs(&mut self) {
        for mt in self.midi_tracks.iter_mut() {
            mt.last_prog = None;
        }
    }

    /// Bancos y programas de todas las pistas MIDI, al día: salen cuando se
    /// los cambia, cada vez que entra un pattern con otra part, al arrancar
    /// el transporte y cuando el host conecta una salida MIDI de la máquina.
    fn sync_programs(&mut self, frame: usize, out: &mut MidiBuffer) {
        let part = self.part_index();
        if part != self.prog_part {
            self.prog_part = part;
            for mt in self.midi_tracks.iter_mut() {
                mt.last_prog = None;
            }
        }
        for m in 0..MIDI_TRACKS {
            self.send_program(m, frame, out);
        }
    }

    /// Los locks del último trig de la pista (audio o MIDI).
    fn track_locks(&self, t: usize) -> Locks {
        if t < TRACKS { self.tracks[t].locks } else { self.midi_tracks[t - TRACKS].locks }
    }

    /// Lo que los LFO de la pista `t` le suman a sus parámetros en este
    /// momento. Del 3 al 1: un LFO puede mover la velocidad y la
    /// profundidad de los de número más bajo.
    fn lfo_mods(&self, t: usize, locks: &Locks) -> Mods {
        let part = self.part();
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        let mut mods = NO_MODS;
        for n in (0..LFOS).rev() {
            let raw = |field| resolve(part, t, locks, xfade, Param::lfo(n, field));
            let Some(target) = lfo_target(t, raw(LFO_DEST)) else { continue };
            if target.lfo_field().is_some_and(|(other, _)| other >= n) {
                continue;
            }
            let depth = modulated(raw(LFO_DEP), Param::lfo(n, LFO_DEP), &mods);
            if depth <= 0.0 {
                continue;
            }
            let lfo = self.lfos[t][n];
            let value = match raw(LFO_TRIG) {
                LFO_HOLD => lfo.held,
                mode => lfo_shape(part, t >= TRACKS, raw(LFO_WAVE), lfo_shift(lfo_phase(mode, lfo.phase), raw(LFO_PHASE)), lfo.rnd),
            };
            let i = target.info();
            mods[n] = (target as u8, value * depth / 127.0 * (i.max - i.min) as f32);
        }
        mods
    }

    /// Los LFO avanzan `frames`: SPD × MULT / 128 vueltas por compás.
    fn advance_lfos(&mut self, frames: usize) {
        let bar = 96.0 * self.tick_frames();
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        for t in 0..ALL_TRACKS {
            let locks = self.track_locks(t);
            let mods = self.lfo_mods(t, &locks);
            let part = self.part();
            let speeds: [f64; LFOS] = std::array::from_fn(|n| {
                let v = |field| resolve(part, t, &locks, xfade, Param::lfo(n, field));
                let mult = LFO_MULTS[(v(LFO_MULT) as usize).min(LFO_MULTS.len() - 1)];
                modulated(v(LFO_SPD), Param::lfo(n, LFO_SPD), &mods) as f64 * mult as f64 / 128.0
            });
            for (n, speed) in speeds.into_iter().enumerate() {
                let lfo = &mut self.lfos[t][n];
                let before = lfo.phase as u64;
                lfo.phase += frames as f64 * speed / bar;
                if lfo.phase as u64 != before {
                    lfo.rnd = random(&mut self.rng) as f32 / u32::MAX as f32 * 2.0 - 1.0;
                }
            }
        }
    }

    /// Un trig suena en la pista `t`: sus LFO vuelven a empezar o quedan
    /// fijos, según su TRIG.
    fn lfo_trig(&mut self, t: usize, locks: &Locks) {
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        for n in 0..LFOS {
            let part = self.part();
            let raw = |field| resolve(part, t, locks, xfade, Param::lfo(n, field));
            match raw(LFO_TRIG) {
                LFO_RETRIG | LFO_ONE | LFO_HALF => {
                    let rnd = random(&mut self.rng) as f32 / u32::MAX as f32 * 2.0 - 1.0;
                    (self.lfos[t][n].phase, self.lfos[t][n].rnd) = (0.0, rnd);
                }
                LFO_HOLD => {
                    let lfo = self.lfos[t][n];
                    self.lfos[t][n].held = lfo_shape(part, t >= TRACKS, raw(LFO_WAVE), lfo_shift(lfo.phase.fract() as f32, raw(LFO_PHASE)), lfo.rnd);
                }
                _ => {}
            }
        }
    }

    /// El pattern arranca (`fresh`) o da otra vuelta: los LFO que van con
    /// él vuelven a empezar.
    fn lfo_sync(&mut self, fresh: bool) {
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        for t in 0..ALL_TRACKS {
            let locks = self.track_locks(t);
            for n in 0..LFOS {
                let mode = resolve(self.part(), t, &locks, xfade, Param::lfo(n, LFO_TRIG));
                if mode == LFO_SYNC_TRIG || (fresh && matches!(mode, LFO_SYNC_ONE | LFO_SYNC_HALF)) {
                    self.lfos[t][n].phase = 0.0;
                }
            }
        }
    }

    /// Un CC movido por un LFO sale cada vez que cambia, no sólo con el trig.
    fn lfo_ccs(&mut self, frame: usize, out: &mut MidiBuffer) {
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        for m in 0..MIDI_TRACKS {
            let t = TRACKS + m;
            let locks = self.midi_tracks[m].locks;
            let mods = self.lfo_mods(t, &locks);
            if self.mutes[t] || !mods.iter().any(|(p, _)| *p == Param::Cc1V as u8 || *p == Param::Cc2V as u8) {
                continue;
            }
            let part = self.part();
            let v = |p| resolve(part, t, &locks, xfade, p);
            let chan = v(Param::Chan);
            if chan == 0 {
                continue;
            }
            let ccs = [(Param::Cc1N, Param::Cc1V), (Param::Cc2N, Param::Cc2V)].map(|(n, val)| (v(n), modulated_u8(v(val), val, &mods)));
            for (last, (n, val)) in self.midi_tracks[m].last_cc.iter_mut().zip(ccs) {
                if n != 0 && *last != Some((n, val)) {
                    out.push(frame, MidiMsg::cc(chan - 1, n, val));
                    *last = Some((n, val));
                }
            }
        }
    }

    /// Dispara la pista de audio `t` con los locks dados, `transpose`
    /// semitonos extra y ganancia `gain` (velocity de una nota entrante).
    fn trigger_audio(&mut self, t: usize, locks: &Locks, transpose: i32, gain: f32) {
        self.lfo_trig(t, locks);
        let mods = self.lfo_mods(t, locks);
        let part = *self.part();
        let Some(plan) = self.audio_plan(&part, t, locks, transpose, gain, &mods, self.start_at) else { return };
        // Sus voces cambian de lugar: lo del pattern que viene se revisa.
        self.arm_up[t] = true;
        if let Some(want) = plan.want {
            self.discard(want);
        }
        if plan.stretch == Stretch::Complex {
            self.cplx_started = true;
        }
        let slot = plan.slot;
        let track = &mut self.tracks[t];
        track.live_slice = plan.slice;
        track.locks = *locks;
        track.live = (plan.speed, plan.rate);
        track.live_pitch = (plan.mode != MODE_COMPLEX || plan.live_cplx).then_some(plan.tuning);
        track.live_tempo = match (plan.stretch, plan.mode) {
            (Stretch::Off, MODE_COMPLEX) if plan.rate != 0.0 => Follow::Tape(self.tempo),
            (Stretch::Off, MODE_TAPE) => Follow::Ratio(self.sample_bpm[slot].max(1.0)),
            (Stretch::Off, _) => Follow::No,
            _ => Follow::Stretch(self.sample_bpm[slot].max(1.0)),
        };
        track.live_env = plan.env;
        track.live_mode = plan.mode;
        track.live_cplx = plan.live_cplx;
        track.snap_gain = !track.voices.iter().any(Voice::is_active);
        // El trig nuevo corta al anterior con un fundido corto y suena en otra
        // de las tres voces: la que se preparó para él, si hay; si no, una
        // libre, y mejor una que no esté guardada para otro disparo.
        let cur = track.current;
        let (sample, params, sr) = (&plan.sample, &plan.params, self.sample_rate);
        let score = |v: &Voice| match () {
            _ if v.is_active() => 0,
            _ if v.armed_for(sample, sr, params) => 3,
            _ if !v.is_armed() => 2,
            _ => 1,
        };
        let (a, b) = ((cur + 1) % 3, (cur + 2) % 3);
        let pick = if score(&track.voices[b]) > score(&track.voices[a]) { b } else { a };
        track.voices[cur].choke();
        track.current = pick;
        let voice = &mut track.voices[track.current];
        voice.set_hits(if plan.stretch == Stretch::Beat { self.hits[slot].clone() } else { None });
        voice.trigger(&plan.sample, self.sample_rate, plan.params);
    }

    /// El primer paso desde `from` (dando la vuelta) con un trig que suena.
    fn next_trig(&self, t: usize, from: usize, len: usize) -> Option<usize> {
        let trigs = &self.pat().tracks[t].trigs;
        (0..len).map(|k| (from + k) % len).find(|&s| trigs[s.min(STEPS - 1)].on)
    }

    /// El pattern al que se está por pasar volviendo al paso 1 (el pedido, el
    /// próximo de la cadena en su última vuelta, o el mismo con RETRIG).
    fn upcoming(&self) -> Option<usize> {
        if self.retrigger {
            return Some(self.pattern);
        }
        let p = self.pat();
        if let Some(next) = self.queued {
            // Con START KEEP sigue desde donde iba, salvo que cambie al final.
            // JUMP sigue siempre, si el que viene llega hasta ese paso.
            let restarts = match p.change {
                CHANGE_JUMP => self.master >= self.patterns[next].as_deref().unwrap_or(&self.empty).master_ticks(),
                CHANGE_BAR | CHANGE_BEAT | CHANGE_NOW => p.start != START_KEEP,
                _ => true,
            };
            return restarts.then_some(next);
        }
        if self.chain_on && self.chain_len > 0 && self.chain_reps + 1 >= self.chain[self.chain_pos].1.max(1) {
            let next = self.chain[(self.chain_pos + 1) % self.chain_len].0 as usize;
            return (next != self.pattern).then_some(next);
        }
        None
    }

    /// El disparo CPLX del próximo trig de la pista en el pattern que suena.
    fn want_current(&self, t: usize) -> Option<AudioPlan> {
        let step = self.arm_next[t];
        if step == NO_STEP {
            return None;
        }
        let trig = self.pat().tracks[t].trigs[(step as usize).min(STEPS - 1)];
        if !trig.on {
            return None;
        }
        let mods = self.lfo_mods(t, &trig.locks);
        self.audio_plan(self.part(), t, &trig.locks, 0, 1.0, &mods, None).filter(|p| p.stretch == Stretch::Complex)
    }

    /// El disparo CPLX del primer paso de la pista en el pattern `up`, con su part.
    fn want_upcoming(&self, t: usize, up: usize) -> Option<AudioPlan> {
        let pat = self.patterns.get(up)?.as_deref().unwrap_or(&self.empty);
        let trig = pat.tracks[t].trigs[0];
        if !trig.on {
            return None;
        }
        let part = up / PATTERNS * PARTS + (pat.part as usize).min(PARTS - 1);
        let part = self.parts[part].as_deref().unwrap_or(&self.default_part);
        let mods = self.lfo_mods(t, &trig.locks);
        self.audio_plan(part, t, &trig.locks, 0, 1.0, &mods, None).filter(|p| p.stretch == Stretch::Complex)
    }

    /// Avanza un poco la preparación de `plan` en una voz libre de la pista:
    /// la que ya se estaba preparando para él o, si no, una que no esté
    /// guardada para `other` (el otro disparo que la pista espera).
    fn arm_want(&mut self, t: usize, plan: &AudioPlan, other: Option<&AudioPlan>) -> Prime {
        let sr = self.sample_rate;
        let track = &mut self.tracks[t];
        let free = [(track.current + 1) % 3, (track.current + 2) % 3];
        let fits = |v: &Voice, p: &AudioPlan| v.armed_for(&p.sample, sr, &p.params);
        let pick = free.into_iter().find(|&i| fits(&track.voices[i], plan)).or_else(|| {
            free.into_iter()
                .filter(|&i| !track.voices[i].is_active() && !other.is_some_and(|o| fits(&track.voices[i], o)))
                .min_by_key(|&i| track.voices[i].is_armed())
        });
        match pick {
            Some(i) => track.voices[i].arm(&plan.sample, sr, &plan.params),
            None => Prime::No,
        }
    }

    /// Prepara de antemano las sesiones CPLX de lo que cada pista está por
    /// disparar: su próximo trig en el pattern que suena y, si se está por
    /// pasar a otro pattern, su primer trig ahí (cada uno en una voz libre).
    /// Arrancar una voz CPLX es caro (varios milisegundos si empieza lejos
    /// del principio del sample) y, si varias pistas lo hacían en el mismo
    /// bloque (todas al volver al paso 1, o al cambiar de pattern), el
    /// bloque no llegaba a tiempo. Se hace de a poco, mientras quede tiempo
    /// del bloque (`until`). Si al llegar el trig no coincide (un LFO, otro
    /// tempo), la voz arranca como siempre.
    fn arm_ahead(&mut self, until: Instant) {
        let up = self.upcoming();
        if up != self.arm_up_for {
            self.arm_up_for = up;
            self.arm_up = [up.is_some(); TRACKS];
        }
        loop {
            let mut pending = false;
            for k in 0..TRACKS {
                let t = (self.arm_cursor + k) % TRACKS;
                if self.arm_next[t] == NO_STEP && !self.arm_up[t] {
                    continue;
                }
                let now = self.want_current(t);
                let next = up.filter(|_| self.arm_up[t]).and_then(|p| self.want_upcoming(t, p));
                let mut left = [false; 2];
                for (i, (plan, other)) in [(&now, &next), (&next, &now)].into_iter().enumerate() {
                    let Some(plan) = plan else { continue };
                    left[i] = self.arm_want(t, plan, other.as_ref()) == Prime::Pending;
                    if left[i] && Instant::now() >= until {
                        // Se acabó el tiempo de este bloque: sigue en el próximo, desde acá.
                        self.arm_cursor = t;
                        return;
                    }
                }
                // Lo que quedó listo (o no se puede preparar) no se vuelve a mirar.
                if !left[0] {
                    self.arm_next[t] = NO_STEP;
                }
                if !left[1] {
                    self.arm_up[t] = false;
                }
                pending |= left[0] || left[1];
            }
            if !pending {
                return;
            }
        }
    }

    /// Todo lo que decide un disparo de la pista de audio `t`, sin tocar
    /// nada: sirve para dispararla y para preparar de antemano el próximo.
    #[allow(clippy::too_many_arguments)]
    fn audio_plan(&self, part: &Part, t: usize, locks: &Locks, transpose: i32, gain: f32, mods: &Mods, start_at: Option<f32>) -> Option<AudioPlan> {
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        let v = |p| modulated_u8(resolve(part, t, locks, xfade, p), p, mods);
        // PTCH y FINE juntos, en semitonos, con lo que les sumen los LFO.
        let tune = |p| modulated(resolve(part, t, locks, xfade, p), p, mods);
        let tuning = tune(Param::Ptch) - 64.0 + (tune(Param::Fine) - 64.0) / 100.0;
        let slot = v(Param::Smpl) as usize;
        // Con un slice elegido, STRT se mueve dentro de él y LEN cuenta slices.
        let table = self.slices[slot].as_deref();
        let slice = match (v(Param::Slic), table) {
            (n @ 1.., Some(table)) if n <= table.count => n,
            _ => 0,
        };
        let mut sample = self.pool[slot].clone()?;
        let rate = (v(Param::Rate) as f32 - 64.0) / 64.0;
        let semis = v(Param::Ptch) as i32 - 64 + transpose;
        let (mut pitch, mut speed) = (tuning + transpose as f32, rate);
        let mode = v(Param::Mode);
        // Estirado en tiempo real: la voz avanza al tempo del proyecto y RATE
        // sólo cambia la velocidad.
        // CPLX en tiempo real: si la próxima voz tiene su sesión y los valores
        // entran; si no, la versión estirada de siempre.
        let live_cplx = mode == MODE_COMPLEX && rate > 0.0 && v(Param::Dir) == 0 && {
            let ratio = self.tempo / self.sample_bpm[slot].max(1.0) as f64 * rate as f64;
            let (from, to) = (sample.sample_rate.round() as u32, self.sample_rate.round() as u32);
            self.tracks[t].voices.iter().all(|v| v.has_complex(from, to)) && complex::supported(ratio, pitch as f64)
        };
        let (stretch, tempo, grid) = match mode {
            MODE_COMPLEX if live_cplx => (Stretch::Complex, (self.tempo / self.sample_bpm[slot].max(1.0) as f64) as f32, 0.0),
            MODE_BEAT | MODE_TONE | MODE_TEXTURE => {
                let bpm = self.sample_bpm[slot].max(1.0);
                let kind = [Stretch::Beat, Stretch::Tone, Stretch::Texture][(mode - MODE_BEAT) as usize];
                // Sin golpes detectados, se suponen cada semicorchea del sample.
                let sixteenth = sample.sample_rate * 15.0 / bpm / sample.len().max(1) as f32;
                (kind, (self.tempo / bpm as f64) as f32, sixteenth)
            }
            _ => (Stretch::Off, 1.0, 0.0),
        };
        let mut want = None;
        if mode == MODE_COMPLEX && rate != 0.0 && !live_cplx {
            // Timestretch: el sample sigue el tempo y RATE no toca el tono.
            let (ratio, key) = stretch::ratio(self.tempo, self.sample_bpm[slot], rate);
            pitch = 0.0;
            speed = rate.signum() * ratio as f32;
            if key != 1000 || semis != 0 {
                let found = self.stretched.iter().flatten().find(|e| e.slot as usize == slot && e.ratio == key && e.semis as i32 == semis);
                match found {
                    Some(e) => {
                        // La versión estirada, a la velocidad que la hace durar justo.
                        speed = rate.signum() * (e.sample.len() as f64 * ratio / sample.len().max(1) as f64) as f32;
                        sample = Arc::clone(&e.sample);
                    }
                    // Todavía no está: suena como cinta, con la duración correcta, y se pide.
                    None => want = Some(Trash::Want { slot: slot as u8, ratio: key, semis: semis.clamp(-128, 127) as i8 }),
                }
            }
        }
        // Por dónde pasa: el slice (o varios seguidos, según LEN) y su loop.
        // Disparado desde un punto, arranca ahí.
        let backward = (v(Param::Dir) == 1) != (speed < 0.0);
        let span = span_of(table, slice, v(Param::Strt), v(Param::Len), v(Param::Loop), backward, start_at);
        let params = VoiceParams {
            pitch,
            start: span.start,
            // LEN 0 no toca nada.
            length: span.end - span.start,
            attack: curve(v(Param::Atk), 2.0),
            hold: match v(Param::Hold) {
                127 => None,
                h => Some(curve(h, 2.0)),
            },
            release: release_secs(v(Param::Rel)),
            decay: curve(v(Param::Dec), 4.0),
            shapes: [Param::AtkShape, Param::DecShape, Param::RelShape].map(|p| shape(v(p))),
            sustain: v(Param::Sus) as f32 / 127.0,
            gain,
            speed,
            stretch,
            tempo,
            grid,
            direction: match v(Param::Dir) {
                0 => Direction::Forward,
                1 => Direction::Reverse,
                _ => Direction::PingPong,
            },
            looping: span.lap.is_some(),
            loop_span: span.lap,
        };
        Some(AudioPlan { sample, slot, slice, tuning, rate, speed, mode, live_cplx, stretch, params, env: ENVELOPE.map(v), want })
    }

    /// Dispara la pista MIDI `m` (M1..M8) en el frame `frame`: su acorde, o
    /// el arpegio que lo recorre. `ticks` es lo que dura un paso de la
    /// pista; tocada a mano (`None`) suena hasta que la suelten, aun en mute.
    fn trigger_midi(&mut self, m: usize, locks: &Locks, ticks: Option<u32>, frame: usize, out: &mut MidiBuffer) {
        let t = TRACKS + m;
        if ticks.is_some() && self.mutes[t] {
            return;
        }
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        self.lfo_trig(t, locks);
        let mods = self.lfo_mods(t, locks);
        let part = *self.part();
        let v = |p| modulated_u8(resolve(&part, t, locks, xfade, p), p, &mods);
        let chan = v(Param::Chan);
        if chan == 0 {
            return self.release_note(m, frame, out); // canal OFF
        }
        let channel = chan - 1;
        // El programa (también puede ir con lock) sale antes que la nota.
        self.midi_tracks[m].locks = *locks;
        self.send_program(m, frame, out);
        let ccs = [(v(Param::Cc1N), v(Param::Cc1V)), (v(Param::Cc2N), v(Param::Cc2V))];
        let mt = &mut self.midi_tracks[m];
        for (last, (n, val)) in mt.last_cc.iter_mut().zip(ccs) {
            // El número 0 es OFF: ese control no se manda (el banco, que
            // es el CC 0, va por BANK).
            if n != 0 && *last != Some((n, val)) {
                out.push(frame, MidiMsg::cc(channel, n, val));
                *last = Some((n, val));
            }
        }
        let (notes, count) = chord(v);
        let vel = v(Param::Vel);
        // LEN en ticks, como en el OT (6 = una semicorchea, sea cual sea la
        // velocidad de la pista); al máximo, dura hasta el trig que sigue.
        let off_in = match (ticks, v(Param::MLen)) {
            (None, _) | (_, LEN_INF) => u64::MAX,
            (Some(_), len) => frame as u64 + (len as f64 * self.tick_frames()).max(1.0) as u64,
        };
        if v(Param::Arp) != 0 {
            // El arpegio dura lo que la nota; su primera nota sale ya.
            let arp = Arp { channel, vel, notes, count: count as u8, gate_in: off_in, sub: 0, played: 0, fresh: ticks.is_some(), order: [0, 1, 2, 3] };
            self.midi_tracks[m].arp = Some(arp);
            return self.arp_step(m, frame, out);
        }
        let mt = &mut self.midi_tracks[m];
        (mt.arp, mt.arp_at) = (None, -1);
        let (tran, key, scale) = (v(Param::Tran), v(Param::Key), v(Param::Scal));
        let mut new = Held { channel, notes: [0; CHORD], count: 0, off_in };
        for &n in &notes[..count] {
            // Dos notas que la escala junta en una suenan una sola vez.
            if let Some(n) = sounding(n as i32, tran, key, scale).filter(|n| !new.notes().contains(n)) {
                new.notes[new.count as usize] = n;
                new.count += 1;
            }
        }
        self.sound(m, new, vel, v(Param::Leg) != 0, frame, out);
    }

    /// La nota siguiente del arpegio de la pista MIDI `m`: cuál del acorde
    /// (según MODE), en qué octava (RNGE) y corrida lo que diga el paso de
    /// la secuencia; un paso apagado es un silencio.
    fn arp_step(&mut self, m: usize, frame: usize, out: &mut MidiBuffer) {
        let t = TRACKS + m;
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        let tick_frames = self.tick_frames();
        let mods = self.lfo_mods(t, &self.midi_tracks[m].locks);
        let index = self.part_index();
        let part: &Part = self.parts[index].as_deref().unwrap_or(&self.default_part);
        let mt = &mut self.midi_tracks[m];
        let Some(arp) = mt.arp.as_mut() else { return };
        // La nota del trig ya terminó en este bloque: el arpegio también
        // (se lo quita al cerrar el bloque).
        if arp.gate_in <= frame as u64 {
            return;
        }
        let locks = mt.locks;
        let v = |p| modulated_u8(resolve(part, t, &locks, xfade, p), p, &mods);
        let count = (arp.count as usize).clamp(1, CHORD);
        let mode = v(Param::ArpMode);
        // Subir y bajar no repite las puntas.
        let cycle = if mode == ARP_CYCLE { count.max(2 * count - 2) } else { count };
        let played = arp.played as usize;
        let (at, octave) = (played % cycle, played / cycle % v(Param::ArpRnge).max(1) as usize);
        let mut sorted = arp.notes;
        sorted[..count].sort_unstable();
        let note = match mode {
            ARP_UP => sorted[at],
            ARP_DOWN => sorted[count - 1 - at],
            ARP_CYCLE => sorted[if at < count { at } else { cycle - at }],
            ARP_SHUFFLE => {
                // Cada vuelta, un orden nuevo: ninguna se repite antes de
                // que hayan sonado todas.
                if at == 0 {
                    arp.order = [0, 1, 2, 3];
                    for i in (1..count).rev() {
                        arp.order.swap(i, random(&mut mt.rng) as usize % (i + 1));
                    }
                }
                arp.notes[arp.order[at] as usize]
            }
            ARP_RANDOM => arp.notes[random(&mut mt.rng) as usize % count],
            _ => arp.notes[at],
        };
        let step = played % v(Param::ArpLen).clamp(1, ARP_STEPS as u8) as usize;
        let seq = &part.tracks[t];
        let silent = seq.arp_off >> step & 1 != 0;
        let pitch = note as i32 + 12 * octave as i32 + seq.arp[step] as i32;
        let pitch = if silent { None } else { sounding(pitch, v(Param::Tran), v(Param::Key), v(Param::Scal)) };
        let first = arp.played == 0;
        arp.played += 1;
        arp.sub = 0;
        mt.arp_at = step as i8;
        // NLEN en ticks, como LEN; nunca más allá del trig.
        let length = (v(Param::ArpNlen) as f64 * tick_frames).max(1.0) as u64;
        let mut new = Held { channel: arp.channel, notes: [0; CHORD], count: 0, off_in: (frame as u64 + length).min(arp.gate_in) };
        let (vel, legato) = (arp.vel, v(Param::Leg) != 0);
        match pitch {
            Some(n) => (new.notes[0], new.count) = (n, 1),
            // Un silencio deja terminar lo que venía sonando; el primero
            // del arpegio corta lo del trig anterior.
            None if !first => return,
            None => {}
        }
        self.sound(m, new, vel, legato, frame, out);
    }

    /// Un tick del reloj para los arpegios en marcha: cada SPD ticks, una nota.
    fn arp_tick(&mut self, frame: usize, out: &mut MidiBuffer) {
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        for m in 0..MIDI_TRACKS {
            let index = self.part_index();
            let part: &Part = self.parts[index].as_deref().unwrap_or(&self.default_part);
            let mt = &mut self.midi_tracks[m];
            let Some(arp) = mt.arp.as_mut() else { continue };
            // Apagaron el arpegiador con uno en marcha: se corta ahí.
            if resolve(part, TRACKS + m, &mt.locks, xfade, Param::Arp) == 0 {
                self.release_note(m, frame, out);
                continue;
            }
            if std::mem::take(&mut arp.fresh) {
                continue;
            }
            arp.sub += 1;
            if arp.sub >= resolve(part, TRACKS + m, &mt.locks, xfade, Param::ArpSpd).max(1) as u32 {
                self.arp_step(m, frame, out);
            }
        }
    }


    /// Dispara el paso `step` de la pista `t`, si tiene trig y pasa su
    /// condición. `lap` = vueltas que lleva la pista.
    fn fire(&mut self, t: usize, step: usize, lap: u32, frame: usize, out: &mut MidiBuffer) {
        // Mientras se graba una pista MIDI suena lo que tocan, no lo que ya
        // quedó escrito (si no, cada nota sonaría dos veces).
        if self.take.as_ref().is_some_and(|k| k.track == t && t >= TRACKS && matches!(k.stage, Stage::Rolling | Stage::Closing)) {
            return;
        }
        let trig = self.pat().tracks[t].trigs[step.min(STEPS - 1)];
        if !trig.on && !trig.has_locks() {
            return;
        }
        let cond = match trig.locks[Param::Cond as usize] {
            NO_LOCK => self.part().tracks[t].params[Param::Cond as usize],
            v => v,
        };
        if cond != 0 {
            // La vecina es la pista de arriba, entre las de su clase.
            let nei = t != 0 && t != TRACKS && self.passed[t - 1];
            let chance = random(&mut self.rng) % 100;
            self.passed[t] = cond_passes(cond, lap, self.passed[t], nei, chance);
            if !self.passed[t] {
                return;
            }
        }
        if !trig.on {
            // Sólo locks: lo que se sigue con la voz sonando toma sus valores.
            if t < TRACKS {
                self.tracks[t].locks = trig.locks;
            }
            return;
        }
        if t < TRACKS {
            self.trigger_audio(t, &trig.locks, 0, 1.0);
            self.retrig_from(t, &trig.locks, frame);
        } else {
            self.trigger_midi(t - TRACKS, &trig.locks, Some(0), frame, out);
        }
    }

    /// Deja programados los retrigs del trig que acaba de sonar (RTRG veces,
    /// cada RTIM); un trig sin retrig corta los que quedaban del anterior.
    fn retrig_from(&mut self, t: usize, locks: &Locks, frame: usize) {
        let value = |p: Param| match locks[p as usize] {
            NO_LOCK => self.part().tracks[t].params[p as usize],
            v => v,
        };
        let count = value(Param::Rtrg);
        if count == 0 {
            self.retrig[t].2 = 0;
            return;
        }
        // RTIM en 16avos de paso (de los de 1x), al tempo del momento.
        let steps = (value(Param::Rtim) as f64 + 1.0) / 16.0;
        let period = (steps * 6.0 * self.tick_frames()).max(32.0) as u64;
        let at = self.clock + frame as u64 + period;
        self.retrig[t] = (at, period, count);
        self.retrig_locks[t] = *locks;
        self.due_min = self.due_min.min(at);
    }

    /// Microtiming del paso, en 24avos de paso (0 si no tiene nada).
    fn micro(&self, t: usize, step: usize) -> i64 {
        let trig = &self.pat().tracks[t].trigs[step.min(STEPS - 1)];
        if !trig.on && !trig.has_locks() {
            return 0;
        }
        let v = match trig.locks[Param::Micr as usize] {
            NO_LOCK => self.part().tracks[t].params[Param::Micr as usize],
            v => v,
        };
        (v as i64 - 64).clamp(-(MICRO_MAX as i64), MICRO_MAX as i64)
    }

    fn schedule(&mut self, t: usize, slot: usize, step: usize, at: u64) {
        self.due[t][slot] = (at, step as u16);
        self.due_min = self.due_min.min(at);
    }

    /// La pista `t` llega al paso `step`: lo dispara (ahora, o más tarde si
    /// está corrido hacia atrás) y, si el que sigue está adelantado, lo deja
    /// esperando su momento.
    fn arrive(&mut self, t: usize, step: usize, frame: usize, out: &mut MidiBuffer) {
        let (ticks, len) = {
            let p = self.pat();
            (p.track_ticks(t), p.track_len(t))
        };
        let now = self.clock + frame as u64;
        let step_frames = ticks as f64 * self.tick_frames();
        let frames = |m: i64| (m as f64 / 24.0 * step_frames).max(1.0) as u64;
        let was_early = std::mem::replace(&mut self.early[t], NO_STEP) == step as u16;
        match self.micro(t, step) {
            m if m < 0 && was_early => {}
            m if m <= 0 => self.fire(t, step, self.lap_of(t, step, false), frame, out),
            m => {
                let at = now + frames(m);
                self.schedule(t, 0, step, at);
            }
        }
        let next = (step + 1) % len.max(1);
        if t < TRACKS {
            self.arm_next[t] = self.next_trig(t, next, len).map_or(NO_STEP, |s| s as u16);
            self.arm_up[t] = self.arm_up_for.is_some();
        }
        let m = self.micro(t, next);
        if m < 0 && next != step {
            let at = now + frames(24 + m);
            self.schedule(t, 1, next, at);
            self.early[t] = next as u16;
        }
    }

    /// Dispara los trigs corridos a los que les llegó la hora.
    fn fire_due(&mut self, frame: usize, out: &mut MidiBuffer) {
        let now = self.clock + frame as u64;
        self.due_min = u64::MAX;
        for t in 0..ALL_TRACKS {
            for slot in 0..2 {
                let (at, step) = self.due[t][slot];
                if at <= now {
                    self.due[t][slot] = NO_DUE;
                    // El adelantado del primer paso ya es de la vuelta que viene.
                    let lap = self.lap_of(t, step as usize, slot == 1 && step == 0);
                    self.fire(t, step as usize, lap, frame, out);
                } else {
                    self.due_min = self.due_min.min(at);
                }
            }
        }
        for t in 0..TRACKS {
            let (at, period, left) = self.retrig[t];
            if left == 0 {
                continue;
            }
            if at <= now {
                let locks = self.retrig_locks[t];
                self.retrig[t] = (at + period, period, left - 1);
                self.trigger_audio(t, &locks, 0, 1.0);
            }
            if self.retrig[t].2 > 0 {
                self.due_min = self.due_min.min(self.retrig[t].0);
            }
        }
    }

    fn clear_due(&mut self) {
        self.due = [[NO_DUE; 2]; ALL_TRACKS];
        self.retrig = [(0, 0, 0); TRACKS];
        self.due_min = u64::MAX;
        self.early = [NO_STEP; ALL_TRACKS];
    }

    /// Todas las pistas vuelven al paso 1 y lo disparan. `fresh` = arranca
    /// de cero (play, o un pattern que entra); si no, es otra vuelta.
    /// La vuelta en que suena el paso `step` de la pista `t`, para las
    /// condiciones de los trigs: las veces que ya pasó por ahí desde que
    /// empezó el pattern (o desde que se entró a él por la mitad). `ahead`:
    /// el paso se adelantó a la vuelta que viene.
    fn lap_of(&self, t: usize, step: usize, ahead: bool) -> u32 {
        (self.laps[t] + ahead as u32).saturating_sub((step < self.joined[t] as usize) as u32)
    }

    fn restart(&mut self, fresh: bool, frame: usize, out: &mut MidiBuffer) {
        self.master = 0;
        self.pos = [0; ALL_TRACKS];
        self.sub = [0; ALL_TRACKS];
        if fresh {
            self.clear_due();
            self.laps = [0; ALL_TRACKS];
            self.joined = [0; ALL_TRACKS];
            self.passed = [false; ALL_TRACKS];
        }
        self.lfo_sync(fresh);
        for t in 0..ALL_TRACKS {
            if !fresh {
                self.laps[t] += 1;
            }
            self.arrive(t, 0, frame, out);
        }
    }

    /// Antes de pasar al pattern `next`: si es de otro banco, las pistas de
    /// audio dejan de sonar. Las parts son del banco, así que lo que sigue
    /// sonando es de samples y ajustes que ya no están a la vista.
    fn leave_bank(&mut self, next: usize) {
        if next / PATTERNS != self.pattern / PATTERNS {
            for t in self.tracks.iter_mut() {
                t.choke();
            }
        }
    }

    /// Pasa al pattern `next`.
    fn switch(&mut self, next: usize) {
        let next = next.min(MAX_PATTERNS - 1);
        self.leave_bank(next);
        self.pattern = next;
        self.queued = None;
        self.clear_due();
        // Los locks del pattern anterior ya no corresponden.
        for t in self.tracks.iter_mut() {
            t.locks = EMPTY_LOCKS;
        }
        for t in self.midi_tracks.iter_mut() {
            t.locks = EMPTY_LOCKS;
        }
    }

    /// Un tick del reloj (24 por negra) en el frame `frame`. `first` = primer
    /// tick tras dar play. Primero el secuenciador y después los arpegios
    /// que venían de antes: un trig que cae en el tick le gana a la nota
    /// del arpegio que iba a salir ahí.
    fn tick(&mut self, first: bool, abs: i64, frame: usize, out: &mut MidiBuffer) {
        self.seq_tick(first, abs, frame, out);
        self.fire_waiting(abs);
        self.arp_tick(frame, out);
        self.lfo_ccs(frame, out);
    }

    fn seq_tick(&mut self, first: bool, abs: i64, frame: usize, out: &mut MidiBuffer) {
        if first {
            if self.chain_on {
                self.chain_pos = 0;
                self.chain_reps = 0;
                self.switch(self.chain[0].0 as usize);
                self.sync_programs(frame, out);
            }
            return self.restart(true, frame, out);
        }
        // RETRIG espera su marca (RETRIG QUANT del pattern), como un slice
        // tocado a mano: FREE en el próximo tick, PLEN al terminar el pattern.
        if self.retrigger {
            let p = self.pat();
            let due = match quant_steps(p.retrig_quant) {
                Some(n) => abs % (n as i64 * STEP_TICKS) == 0,
                None if p.retrig_quant == QUANT_PATTERN => self.master + 1 >= p.master_ticks(),
                None => true,
            };
            if due {
                self.retrigger = false;
                self.switch(self.pattern);
                return self.restart(true, frame, out);
            }
        }
        self.master += 1;
        let (end, rule, start) = {
            let p = self.pat();
            (self.master >= p.master_ticks(), p.change, p.start)
        };
        // La cadena avanza sola al terminar las vueltas de su pattern.
        if end && self.chain_on && self.queued.is_none() {
            self.chain_reps += 1;
            if self.chain_reps >= self.chain[self.chain_pos].1.max(1) {
                self.chain_pos = (self.chain_pos + 1) % self.chain_len;
                self.chain_reps = 0;
                let next = self.chain[self.chain_pos].0 as usize;
                if next != self.pattern {
                    self.queued = Some(next);
                }
            }
        }
        let change = self.queued.is_some()
            && match rule {
                CHANGE_BAR => abs % BAR_TICKS == 0,
                CHANGE_BEAT | CHANGE_JUMP => abs % BEAT_TICKS == 0,
                CHANGE_NOW => true,
                _ => end,
            };
        if change {
            let next = self.queued.unwrap_or(self.pattern);
            // Uno elegido a mano que está en la cadena: la cadena sigue desde él.
            if self.chain_on
                && self.chain[self.chain_pos].0 as usize != next
                && let Some(i) = (0..self.chain_len).find(|&i| self.chain[i].0 as usize == next)
            {
                (self.chain_pos, self.chain_reps) = (i, 0);
            }
            self.switch(next);
            // Con otra part, los programas salen antes que sus primeras notas.
            self.sync_programs(frame, out);
            // JUMP sigue por donde venía si el pattern nuevo llega hasta ahí.
            let keeps = if rule == CHANGE_JUMP { self.master < self.pat().master_ticks() } else { start == START_KEEP && !end };
            if !keeps {
                return self.restart(true, frame, out);
            }
            // Las condiciones de los trigs cuentan de nuevo: lo que queda de
            // esta pasada y la vuelta que sigue son la primera del pattern.
            self.laps = [0; ALL_TRACKS];
            // Sigue desde donde iba, acomodado a los largos del nuevo.
            let p = self.pat();
            let lens: [usize; ALL_TRACKS] = std::array::from_fn(|t| p.track_len(t));
            self.master %= p.master_ticks();
            for t in 0..ALL_TRACKS {
                self.pos[t] = (self.pos[t] as usize % lens[t]) as u16;
                // El paso que viene es el primero que suena del pattern nuevo.
                self.joined[t] = self.pos[t] + 1;
            }
        } else if end {
            return self.restart(false, frame, out);
        }
        for t in 0..ALL_TRACKS {
            self.sub[t] += 1;
            let (ticks, len) = {
                let p = self.pat();
                (p.track_ticks(t), p.track_len(t))
            };
            if self.sub[t] >= ticks {
                self.sub[t] = 0;
                self.pos[t] = ((self.pos[t] as usize + 1) % len) as u16;
                if self.pos[t] == 0 {
                    self.laps[t] += 1;
                }
                self.arrive(t, self.pos[t] as usize, frame, out);
            }
        }
    }

    /// Una marca de la espera de la toma llegó en el tick `abs`: empieza a
    /// grabar o termina.
    fn take_edge(&mut self, abs: i64, frame: usize) {
        let (running, at_start) = (self.last_tick >= 0, self.master == 0);
        let clock = self.clock;
        let Some(t) = self.take.as_mut() else { return };
        let due = match quant_steps(t.quant) {
            Some(n) => abs % (n as i64 * STEP_TICKS) == 0,
            // PLEN: el principio del pattern (sin secuenciador, ya).
            None if t.quant == QUANT_PATTERN && running => at_start,
            None => true,
        };
        if !due {
            return;
        }
        match t.stage {
            Stage::Armed => (t.stage, t.from, t.began) = (Stage::Rolling, frame, clock + frame as u64),
            Stage::Closing => (t.stage, t.to) = (Stage::Done, frame),
            _ => {}
        }
    }

    /// El paso de la pista `track` en el que cae lo que llega ahora: el más
    /// cercano del secuenciador o, detenido, contando desde que empezó la toma.
    fn take_step(&self, track: usize, began: u64, frame: usize) -> u16 {
        let p = self.pat();
        let (ticks, len) = (p.track_ticks(track), p.track_len(track));
        if self.last_tick >= 0 {
            let late = self.sub[track] * 2 >= ticks;
            return ((self.pos[track] as usize + late as usize) % len) as u16;
        }
        let elapsed = (self.clock + frame as u64).saturating_sub(began) as f64;
        ((elapsed / (self.tick_frames() * ticks as f64)).round() as usize % len) as u16
    }

    /// Un mensaje MIDI que entra con una toma MIDI en curso. Si es una nota
    /// del canal que escucha la pista, grabando, queda anotada (de que se oiga
    /// se ocupa `thru_midi`). `true` = era suya.
    fn take_midi(&mut self, msg: MidiMsg, frame: usize) -> bool {
        let Some(t) = self.take.as_ref() else { return false };
        let track = t.track;
        let (kind, Some(ch)) = (msg.kind(), msg.channel()) else { return false };
        if track < TRACKS || !(kind == 0x90 || kind == 0x80) || !(t.ins.0 == crate::MIDI_IN_ALL || t.ins.0 == ch + 1) {
            return false;
        }
        let (note, vel, on) = (msg.data[1] & 0x7F, msg.data[2] & 0x7F, msg.is_note_on());
        let (stage, began) = (t.stage, t.began);
        let recording = matches!(stage, Stage::Rolling | Stage::Closing);
        let step = self.take_step(track, began, frame);
        let now = self.clock + frame as u64;
        let tick_frames = self.tick_frames();
        let mut report = None;
        let t = self.take.as_mut().expect("recién vista");
        if on {
            if recording {
                (t.down[note as usize], t.down_at[note as usize]) = (step, now);
                t.count += 1;
                report = Some(Trash::Note { track: track as u8, step, note, vel });
            }
        } else {
            let step = std::mem::replace(&mut t.down[note as usize], NO_STEP);
            if step != NO_STEP {
                let ticks = ((now.saturating_sub(t.down_at[note as usize])) as f64 / tick_frames).round().clamp(1.0, (LEN_INF - 1) as f64) as u8;
                report = Some(Trash::NoteLen { track: track as u8, step, note, ticks });
            }
        }
        if let Some(r) = report {
            self.discard(r);
        }
        true
    }

    /// Por dónde reenvía en vivo la pista MIDI `m`: (canal que escucha, canal
    /// de salida). `None` = no reenvía (THRU, la entrada o el canal en OFF, o
    /// la salida MIDI cerrada).
    fn thru_route(&self, m: usize) -> Option<(u8, u8)> {
        let params = &self.part().tracks[TRACKS + m].params;
        let [on, input, chan] = [Param::Thru, Param::InL, Param::Chan].map(|p| params[p as usize]);
        (on != 0 && input != 0 && chan != 0 && !self.midi_off).then(|| (input, chan - 1))
    }

    /// Suelta lo que la pista MIDI `m` reenvió y sigue apretado.
    fn release_thru(&mut self, m: usize, frame: usize, out: &mut MidiBuffer) {
        let mt = &mut self.midi_tracks[m];
        let channel = mt.thru_route.1;
        for (word, bits) in mt.thru.iter_mut().enumerate() {
            while *bits != 0 {
                out.push(frame, MidiMsg::note_off(channel, (word * 64) as u8 + bits.trailing_zeros() as u8));
                *bits &= *bits - 1;
            }
        }
        if std::mem::take(&mut mt.thru_pedal) {
            out.push(frame, MidiMsg::cc(channel, SUSTAIN, 0));
        }
    }

    /// Si cambió por dónde reenvía una pista (su canal, su entrada, THRU, la
    /// part), lo apretado se suelta por donde salió: no queda nada colgado.
    fn sync_thru(&mut self, frame: usize, out: &mut MidiBuffer) {
        for m in 0..MIDI_TRACKS {
            let route = self.thru_route(m);
            if route != Some(self.midi_tracks[m].thru_route) {
                self.release_thru(m, frame, out);
                self.midi_tracks[m].thru_route = route.unwrap_or_default();
            }
        }
    }

    /// Reenvía un mensaje de canal (notas, controles, pitch bend…) por las
    /// pistas MIDI que lo escuchan. `true` = alguna lo reenvió.
    fn thru_midi(&mut self, msg: MidiMsg, frame: usize, out: &mut MidiBuffer) -> bool {
        let Some(ch) = msg.channel() else { return false };
        self.sync_thru(frame, out);
        let mut sent = false;
        for m in 0..MIDI_TRACKS {
            let Some((input, channel)) = self.thru_route(m) else { continue };
            if input != crate::MIDI_IN_ALL && input != ch + 1 {
                continue;
            }
            sent = true;
            let mt = &mut self.midi_tracks[m];
            let note = msg.data[1] & 0x7F;
            let (word, bit) = ((note >> 6) as usize, 1u64 << (note & 63));
            match msg.kind() {
                0x80 | 0x90 => {
                    // Se suelta (también antes de atacar otra vez la misma).
                    if mt.thru[word] & bit != 0 {
                        mt.thru[word] &= !bit;
                        out.push(frame, MidiMsg::note_off(channel, note));
                    }
                    if msg.is_note_on() {
                        mt.thru[word] |= bit;
                        out.push(frame, MidiMsg::note_on(channel, note, msg.data[2]));
                        self.shared.struck[m][word].fetch_or(bit, Ordering::Relaxed);
                    }
                }
                kind => {
                    if kind == 0xB0 && note == SUSTAIN {
                        mt.thru_pedal = msg.data[2] >= 64;
                    }
                    let mut msg = msg;
                    msg.data[0] = kind | channel;
                    out.push(frame, msg);
                }
            }
        }
        sent
    }

    /// Al final del bloque: lo que entró por la interfaz en el tramo que
    /// graba va a la cinta; y la toma que terminó se cierra.
    fn roll_take(&mut self, ctx: &mut ProcessContext) {
        let Some(t) = self.take.as_mut() else { return };
        let (from, to) = (t.from, t.to.max(t.from));
        if t.track < TRACKS && matches!(t.stage, Stage::Rolling | Stage::Closing | Stage::Done) && to > from {
            let (a, b) = (t.ins.0 as usize, t.ins.1 as usize);
            let mut lost = 0u64;
            if let Some(tape) = t.tape.as_deref_mut() {
                for i in from..to {
                    // Un canal que la interfaz no tiene queda en silencio.
                    let l = if a > 0 { ctx.audio_in.sample(a - 1, i) } else { 0.0 };
                    lost += tape.push(l).is_err() as u64;
                    if b > 0 {
                        lost += tape.push(ctx.audio_in.sample(b - 1, i)).is_err() as u64;
                    }
                }
            }
            t.count += (to - from) as u64;
            if lost > 0 {
                self.shared.rec_lost.fetch_add(lost, Ordering::Relaxed);
            }
        }
        if t.stage != Stage::Done {
            return;
        }
        // Terminó: lo que seguía apretado se suelta y se anota hasta acá.
        let Some(mut t) = self.take.take() else { return };
        let now = self.clock + t.to.min(ctx.frames()) as u64;
        let tick_frames = self.tick_frames();
        for note in 0..128u8 {
            let step = t.down[note as usize];
            if step != NO_STEP {
                let ticks = (now.saturating_sub(t.down_at[note as usize]) as f64 / tick_frames).round().clamp(1.0, (LEN_INF - 1) as f64) as u8;
                self.discard(Trash::NoteLen { track: t.track as u8, step, note, ticks });
            }
        }
        if let Some(tape) = t.tape.take() {
            self.discard(Trash::Tape(tape));
        }
        self.shared.rec_count.store(t.count, Ordering::Relaxed);
        self.shared.rec_takes.fetch_add(1, Ordering::Relaxed);
    }

    /// Nota entrante: canales 1..8 disparan las pistas de audio 1..8, con la
    /// nota relativa a C4 (60) como transposición y la velocity como ganancia.
    fn midi_in(&mut self, msg: MidiMsg) {
        if !msg.is_note_on() {
            return;
        }
        let Some(ch) = msg.channel() else { return };
        if (ch as usize) < TRACKS {
            let transpose = msg.data[1] as i32 - 60;
            let gain = msg.data[2] as f32 / 127.0;
            self.trigger_audio(ch as usize, &EMPTY_LOCKS, transpose, gain);
        }
    }

    /// Renderiza las pistas en `[from, to)` con los parámetros vigentes.
    fn render_range(&mut self, ctx: &mut ProcessContext, from: usize, to: usize) {
        if from >= to {
            return;
        }
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        self.advance_lfos(to - from);
        let mods: [Mods; TRACKS] = std::array::from_fn(|t| self.lfo_mods(t, &self.tracks[t].locks));
        let tempo = self.tempo;
        let part_idx = self.part_index();
        let part = *self.part();
        let mut no_fx: PartFx = Default::default();
        let part_fx = self.fx[part_idx].as_deref_mut().unwrap_or(&mut no_fx);
        let mutes = self.mutes;
        let split = self.split;
        for (t, track) in self.tracks.iter_mut().enumerate() {
            let smooth = |p| modulated(resolve(&part, t, &track.locks, xfade, p), p, &mods[t]);
            let v = |p| smooth(p).round() as u8;
            let vol = smooth(Param::Vol) / 100.0;
            let pan = (smooth(Param::Pan) - 64.0) / 63.0;
            let angle = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
            // En mute la salida se cierra con el mismo suavizado (sin clic).
            let vol = if mutes[t] { 0.0 } else { vol };
            let target = [vol * angle.cos() * std::f32::consts::SQRT_2, vol * angle.sin() * std::f32::consts::SQRT_2];
            if std::mem::take(&mut track.snap_gain) {
                track.gain = target;
            }
            let [bl, br] = &mut track.buf;
            let (bl, br) = (&mut bl[..to - from], &mut br[..to - from]);
            bl.fill(0.0);
            br.fill(0.0);
            // RATE se sigue con la voz sonando (perilla, scenes, crossfader).
            let rate = (v(Param::Rate) as f32 - 64.0) / 64.0;
            let follow = match track.live_tempo {
                Follow::Tape(at) => (tempo / at.max(1.0)) as f32,
                Follow::Ratio(bpm) => (tempo / bpm as f64) as f32,
                _ => 1.0,
            };
            if track.live.1 != 0.0 {
                track.voices[track.current].set_speed(track.live.0 * rate / track.live.1 * follow);
            }
            // MODE se cambia con la voz sonando.
            let mode = v(Param::Mode);
            // CPLX entra y sale en caliente si la voz tiene su sesión (la versión
            // pre-estirada de respaldo se oye en el trig siguiente).
            let from_ok = track.live_mode != MODE_COMPLEX || track.live_cplx;
            if mode != track.live_mode && from_ok && track.voices[track.current].is_active() {
                let slot = resolve(&part, t, &track.locks, xfade, Param::Smpl) as usize;
                let bpm = self.sample_bpm[slot].max(1.0);
                let kind = match mode {
                    MODE_BEAT => Stretch::Beat,
                    MODE_TONE => Stretch::Tone,
                    MODE_TEXTURE => Stretch::Texture,
                    _ => Stretch::Off,
                };
                let sixteenth = self.pool[slot].as_ref().map_or(0.0, |sm| sm.sample_rate * 15.0 / bpm / sm.len().max(1) as f32);
                let hits = if kind == Stretch::Beat { self.hits[slot].clone() } else { None };
                let kind = if mode == MODE_COMPLEX { Stretch::Complex } else { kind };
                if track.voices[track.current].set_stretch(kind, (tempo / bpm as f64) as f32, sixteenth, hits) {
                    track.live_mode = mode;
                    track.live_cplx = kind == Stretch::Complex;
                    track.live_tempo = match (kind, mode) {
                        (Stretch::Off, MODE_TAPE) => Follow::Ratio(bpm),
                        (Stretch::Off, _) => Follow::No,
                        _ => Follow::Stretch(bpm),
                    };
                }
            }
            // BEAT, TONE y TEXT siguen el tempo con la voz sonando.
            if let Follow::Stretch(bpm) = track.live_tempo {
                track.voices[track.current].set_tempo((tempo / bpm as f64) as f32);
            }
            // La envolvente también se puede mover con la voz sonando.
            let env = ENVELOPE.map(v);
            if env != track.live_env {
                track.live_env = env;
                let hold = (env[1] != 127).then(|| curve(env[1], 2.0));
                let (attack, decay, release) = (curve(env[0], 2.0), curve(env[2], 4.0), release_secs(env[4]));
                let voice = &mut track.voices[track.current];
                voice.set_envelope(self.sample_rate, attack, hold, decay, env[3] as f32 / 127.0, release);
                voice.set_shapes([shape(env[5]), shape(env[6]), shape(env[7])]);
            }
            // Y PTCH también.
            if let Some(at_trigger) = track.live_pitch {
                let tuning = smooth(Param::Ptch) - 64.0 + (smooth(Param::Fine) - 64.0) / 100.0;
                track.voices[track.current].transpose(tuning - at_trigger);
            }
            for v in track.voices.iter_mut() {
                v.render(bl, br);
            }
            // La entrada elegida (InL, y en estéreo InR), de la interfaz o de
            // otra máquina, se
            // mezcla con la pista antes de sus efectos: INP de potencia
            // constante, para que el nivel no caiga a mitad de camino.
            let (in_l, in_r) = (v(Param::InL) as usize, v(Param::InR) as usize);
            let there = |c: usize| c > 0 && ctx.audio_in.has(c - 1);
            if there(in_l) {
                let (a, b) = (in_l - 1, if there(in_r) { in_r - 1 } else { in_l - 1 });
                let angle = smooth(Param::InMx) / 127.0 * std::f32::consts::FRAC_PI_2;
                let goal = [angle.cos(), angle.sin()];
                // El nivel de lo que entra (antes de INP), para el medidor de la ficha.
                let mut peak = 0.0f32;
                for i in 0..to - from {
                    peak = peak.max(ctx.audio_in.sample(a, from + i).abs()).max(ctx.audio_in.sample(b, from + i).abs());
                    track.in_gain[0] += (goal[0] - track.in_gain[0]) * GAIN_SMOOTH;
                    track.in_gain[1] += (goal[1] - track.in_gain[1]) * GAIN_SMOOTH;
                    let [keep, take] = track.in_gain;
                    bl[i] = bl[i] * keep + ctx.audio_in.sample(a, from + i) * take;
                    br[i] = br[i] * keep + ctx.audio_in.sample(b, from + i) * take;
                }
                let cell = &self.shared.input_peak[t];
                if peak > f32::from_bits(cell.load(Ordering::Relaxed)) {
                    cell.store(peak.to_bits(), Ordering::Relaxed);
                }
            } else {
                track.in_gain = [1.0, 0.0];
            }
            let transport = teleplug::Transport {
                sample_rate: self.transport.sample_rate,
                tempo: self.transport.tempo,
                beat: self.transport.beat_at(from),
                playing: self.transport.playing,
            };
            for (slot, fx) in part_fx[t].iter_mut().enumerate() {
                let Some(fx) = fx.as_deref_mut() else { continue };
                // Apagado: el sonido pasa de largo. Se vacía una vez, para
                // que al prenderlo no vuelva la cola de antes.
                if part.tracks[t].fx_off >> slot & 1 != 0 {
                    if !fx.bypassed {
                        fx.instance.reset();
                        (fx.bypassed, fx.silent) = (true, true);
                    }
                    continue;
                }
                fx.bypassed = false;
                for n in 0..fx.nparams {
                    let value = v(Param::fx(slot, n));
                    if value != fx.last[n] {
                        fx.instance.set_param(n, fx.tables[n][value.min(127) as usize]);
                        fx.last[n] = value;
                        fx.silent = false;
                    }
                }
                // Plugin en silencio + entrada en silencio = nada que hacer.
                if fx.silent && bl.iter().chain(br.iter()).all(|x| *x == 0.0) {
                    continue;
                }
                fx.silent = fx.instance.process(bl, br, &transport).silent;
            }
            // Apartada, la pista va a su salida y no a la de la máquina.
            let apart = (split >> t & 1 != 0).then(|| self.outs.get_mut(t)).flatten().filter(|o| o[0].len() >= to);
            if let Some([ol, or]) = apart {
                for i in 0..to - from {
                    track.gain[0] += (target[0] - track.gain[0]) * GAIN_SMOOTH;
                    track.gain[1] += (target[1] - track.gain[1]) * GAIN_SMOOTH;
                    ol[from + i] = bl[i] * track.gain[0];
                    or[from + i] = br[i] * track.gain[1];
                }
            } else {
                for i in 0..to - from {
                    track.gain[0] += (target[0] - track.gain[0]) * GAIN_SMOOTH;
                    track.gain[1] += (target[1] - track.gain[1]) * GAIN_SMOOTH;
                    ctx.out_l[from + i] += bl[i] * track.gain[0];
                    ctx.out_r[from + i] += br[i] * track.gain[1];
                }
            }
            // Cerrada del todo (mute, VOL 0), que sea silencio de verdad.
            for (g, t) in track.gain.iter_mut().zip(target) {
                if t == 0.0 && g.abs() < 1e-3 {
                    *g = 0.0;
                }
            }
        }
    }

    /// Note offs que vencen en este bloque, y arpegios que terminan con la
    /// nota de su trig (su última nota ya tiene el corte en ese punto).
    fn expire_notes(&mut self, frames: usize, out: &mut MidiBuffer) {
        for mt in self.midi_tracks.iter_mut() {
            match mt.arp.as_mut() {
                Some(a) if a.gate_in < frames as u64 => (mt.arp, mt.arp_at) = (None, -1),
                Some(a) if a.gate_in != u64::MAX => a.gate_in -= frames as u64,
                _ => {}
            }
            if let Some(h) = mt.held.as_mut().filter(|h| h.off_in != u64::MAX) {
                if h.off_in < frames as u64 {
                    for &n in h.notes() {
                        out.push(h.off_in as usize, MidiMsg::note_off(h.channel, n));
                    }
                    mt.held = None;
                } else {
                    h.off_in -= frames as u64;
                }
            }
        }
    }


    fn publish(&self) {
        self.shared.pattern.store(self.pattern as i32, Ordering::Relaxed);
        self.shared.queued.store(self.queued.map_or(-1, |q| q as i32), Ordering::Relaxed);
        self.shared.chain_pos.store(if self.chain_on { self.chain_pos as i32 } else { -1 }, Ordering::Relaxed);
        self.shared.run.store(if self.seq_on { crate::RUN_ON } else if self.armed.is_some() { crate::RUN_ARMED } else { crate::RUN_OFF }, Ordering::Relaxed);
        let (stage, count) = match self.take.as_ref() {
            None => (crate::REC_IDLE, None),
            Some(t) => (
                match t.stage {
                    Stage::Armed => crate::REC_ARMED,
                    Stage::Closing => crate::REC_CLOSING,
                    Stage::Rolling | Stage::Done => crate::REC_ROLLING,
                },
                Some(t.count),
            ),
        };
        self.shared.rec.store(stage, Ordering::Relaxed);
        if let Some(count) = count {
            self.shared.rec_count.store(count, Ordering::Relaxed);
        }
        let playing = self.last_tick >= 0;
        let at = if playing { ((self.master + 1) as f32 / self.pat().master_ticks().max(1) as f32).min(1.0).to_bits() } else { crate::NOT_PLAYING };
        self.shared.pattern_at.store(at, Ordering::Relaxed);
        self.shared.retrig_pending.store(playing && self.retrigger, Ordering::Relaxed);
        let waiting = self.waiting.iter().fold(0u32, |m, w| m | 1 << w.track);
        self.shared.waiting.store(waiting, Ordering::Relaxed);
        for (t, pos) in self.shared.pos.iter().enumerate() {
            pos.store(if playing { self.pos[t] as i32 } else { -1 }, Ordering::Relaxed);
        }
        self.shared.auditioning.store(self.audition.is_active(), Ordering::Relaxed);
        for (track, at) in self.midi_tracks.iter().zip(&self.shared.arp_at) {
            at.store(track.arp_at as i32, Ordering::Relaxed);
        }
        for (track, sounding) in self.midi_tracks.iter().zip(&self.shared.sounding) {
            let mut bits = track.thru;
            for &n in track.held.as_ref().map_or(&[][..], Held::notes) {
                bits[(n >> 6) as usize & 1] |= 1 << (n & 63);
            }
            sounding[0].store(bits[0], Ordering::Relaxed);
            sounding[1].store(bits[1], Ordering::Relaxed);
        }
        for (t, (track, at)) in self.tracks.iter().zip(&self.shared.playing_at).enumerate() {
            let position = track.voices[track.current].position();
            at.store(position.map_or(crate::NOT_PLAYING, f32::to_bits), Ordering::Relaxed);
            self.shared.playing_slice[t].store(if position.is_some() { track.live_slice } else { 0 }, Ordering::Relaxed);
        }
        let xfade = self.shared.xfade.load(Ordering::Relaxed);
        for t in 0..ALL_TRACKS {
            let locks = self.track_locks(t);
            for n in 0..LFOS {
                let raw = |field| resolve(self.part(), t, &locks, xfade, Param::lfo(n, field));
                let bits = if playing {
                    // Donde cae en el recuadro de la onda, que ya va corrida por PHS.
                    let shift = raw(LFO_PHASE) as f32 / 128.0;
                    let at = lfo_phase(raw(LFO_TRIG), self.lfos[t][n].phase) - shift;
                    (if at < 0.0 { at + 1.0 } else { at }).to_bits()
                } else {
                    crate::NOT_PLAYING
                };
                self.shared.lfo_at[t * LFOS + n].store(bits, Ordering::Relaxed);
            }
        }
        for (track, at) in self.tracks.iter().zip(&self.shared.envelope_at) {
            let voice = &track.voices[track.current];
            let bits = voice.envelope().map_or(crate::NOT_PLAYING, |(stage, done)| (stage as u32) << 24 | (done * 65_535.0) as u32);
            at.store(bits, Ordering::Relaxed);
        }
    }
}

impl Machine for TeletrackRt {
    fn listens(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        "teletrack"
    }

    fn prepare(&mut self, sample_rate: f32, max_block: usize) {
        self.sample_rate = sample_rate;
        self.transport.sample_rate = sample_rate;
        for t in self.tracks.iter_mut() {
            t.buf = [vec![0.0; max_block], vec![0.0; max_block]];
        }
        self.cue = [vec![0.0; max_block], vec![0.0; max_block]];
        self.outs = (0..TRACKS).map(|_| [vec![0.0; max_block], vec![0.0; max_block]]).collect();
    }

    fn process(&mut self, ctx: &mut ProcessContext) {
        while let Ok(cmd) = self.cmds.pop() {
            self.apply(cmd, ctx.midi_out);
        }
        ctx.out_l.fill(0.0);
        ctx.out_r.fill(0.0);

        // En vivo, una voz CPLX que arranca sin preparar trabaja hasta la
        // mitad del tiempo del bloque y sigue en el próximo; y lo que se
        // prepara de antemano usa sólo lo que sobre del primer cuarto.
        let began = Instant::now();
        let block = Duration::from_secs_f64(ctx.frames() as f64 / self.sample_rate.max(1.0) as f64);
        let cold_until = self.realtime.then(|| began + block / 2);
        for track in self.tracks.iter_mut() {
            for v in track.voices.iter_mut() {
                v.set_start_deadline(cold_until);
            }
        }

        let transport = *ctx.transport;
        self.transport = transport;
        self.tempo = transport.tempo;
        let frames = ctx.frames();

        // Si el host se detiene mientras la máquina esperaba su compás, queda
        // lista para arrancar con él.
        if !transport.playing && self.armed.take().is_some() {
            self.seq_on = true;
        }
        // El secuenciador anda con el transporte del host y el de la máquina.
        let playing = transport.playing && self.seq_on;
        if !playing && self.last_tick >= 0 {
            self.last_tick = -1;
            self.waiting.clear();
            self.clear_due();
            if let Some(next) = self.queued.take() {
                self.pattern = next;
            }
            for t in self.tracks.iter_mut() {
                t.choke();
            }
            for m in 0..MIDI_TRACKS {
                self.release_note(m, 0, ctx.midi_out);
                self.midi_tracks[m].locks = EMPTY_LOCKS;
            }
        }
        // Al arrancar, antes de la primera nota, los aparatos reciben otra vez
        // su banco y su programa (pudieron cambiar a mano, o encenderse tarde).
        if playing && self.last_tick < 0 {
            self.forget_programs();
        }
        self.sync_programs(0, ctx.midi_out);
        self.sync_thru(0, ctx.midi_out);
        // Detenido, un arpegio tocado a mano sigue el tempo con su reloj.
        let idle_arp = !playing && self.midi_tracks.iter().any(|t| t.arp.is_some());
        let idle_rate = if idle_arp { 1.0 / self.tick_frames() } else { 0.0 };

        // La toma: qué tramo del bloque graba. Sin transporte no hay marcas
        // que esperar: empieza (o termina) ya.
        if let Some(t) = self.take.as_mut() {
            if !transport.playing {
                match t.stage {
                    Stage::Armed => (t.stage, t.began) = (Stage::Rolling, self.clock),
                    Stage::Closing => t.stage = Stage::Done,
                    _ => {}
                }
            }
            (t.from, t.to) = match t.stage {
                Stage::Rolling | Stage::Closing => (0, frames),
                Stage::Armed => (frames, frames),
                Stage::Done => (0, 0),
            };
        }
        // Disparos con precisión de sample: se renderiza por tramos entre
        // ticks del secuenciador y notas entrantes.
        let midi_in = ctx.midi_in;
        let mut next_event = 0;
        let mut from = 0;
        for i in 0..frames {
            let tick = if transport.playing && self.seq_on {
                let abs = transport.step_at(i, TICKS_PER_BEAT);
                (abs != self.last_tick).then_some(abs)
            } else if let (true, Some(seen)) = (transport.playing, self.armed) {
                // Esperando el compás: arranca en el primer tick que lo empieza.
                let abs = transport.step_at(i, TICKS_PER_BEAT);
                if seen != i64::MIN && abs != seen && abs % BAR_TICKS == 0 {
                    (self.seq_on, self.armed) = (true, None);
                    self.forget_programs();
                    Some(abs)
                } else {
                    self.armed = Some(abs);
                    None
                }
            } else {
                None
            };
            self.idle += idle_rate;
            let idle_tick = self.idle >= 1.0;
            let has_event = midi_in.get(next_event).is_some_and(|e| e.frame as usize <= i);
            let due = self.clock + i as u64 >= self.due_min;
            // Una toma que espera su marca mira cada tick del host.
            let take_tick = match self.take.as_mut() {
                Some(t) if transport.playing && matches!(t.stage, Stage::Armed | Stage::Closing) => {
                    let abs = transport.step_at(i, TICKS_PER_BEAT);
                    let fresh = abs != t.seen && t.seen != i64::MIN;
                    t.seen = abs;
                    fresh.then_some(abs)
                }
                _ => None,
            };
            if tick.is_none() && !has_event && !idle_tick && !due && take_tick.is_none() {
                continue;
            }
            self.render_range(ctx, from, i);
            from = i;
            if let Some(abs) = tick {
                let first = self.last_tick < 0;
                self.last_tick = abs;
                self.tick(first, abs, i, ctx.midi_out);
            }
            if let Some(abs) = take_tick {
                self.take_edge(abs, i);
            }
            if self.clock + i as u64 >= self.due_min {
                self.fire_due(i, ctx.midi_out);
            }
            if idle_tick {
                self.idle -= 1.0;
                self.arp_tick(i, ctx.midi_out);
            }
            while let Some(e) = midi_in.get(next_event).filter(|e| e.frame as usize <= i) {
                let taken = self.take_midi(e.msg, i);
                // Lo que toca una pista MIDI no dispara además una de audio.
                if !self.thru_midi(e.msg, i, ctx.midi_out) && !taken {
                    self.midi_in(e.msg);
                }
                next_event += 1;
            }
        }
        self.render_range(ctx, from, frames);
        self.roll_take(ctx);
        // Detenido, se deja preparado el primer trig de cada pista para cuando
        // den play (cada tanto, por si cambian el pattern, el sample o el tempo).
        if !(transport.playing && self.seq_on) && self.clock % (frames as u64 * 32) < frames as u64 && self.arm_next.iter().all(|&s| s == NO_STEP) {
            for t in 0..TRACKS {
                let len = self.pat().track_len(t);
                self.arm_next[t] = self.next_trig(t, 0, len).map_or(NO_STEP, |s| s as u16);
            }
        }
        // Lo caro de arrancar una voz CPLX, de antemano y en un bloque tranquilo.
        if !std::mem::take(&mut self.cplx_started) {
            self.arm_ahead(began + block / 4);
        }
        self.clock += frames as u64;
        self.expire_notes(frames, ctx.midi_out);
        // Con la salida MIDI cerrada no sale nada, venga de donde venga
        // (secuencia, teclado, programas, controles).
        if self.midi_off {
            ctx.midi_out.truncate(std::mem::take(&mut self.midi_keep));
        }
        self.publish();
    }

    fn realtime(&mut self, on: bool) {
        self.realtime = on;
    }

    fn split(&mut self, mask: u32) {
        self.split = mask;
    }

    fn render_output(&mut self, out: usize, l: &mut [f32], r: &mut [f32]) {
        match self.outs.get(out) {
            Some([ol, or]) if ol.len() >= l.len() && self.split >> out & 1 != 0 => {
                l.copy_from_slice(&ol[..l.len()]);
                r.copy_from_slice(&or[..r.len()]);
            }
            _ => {
                l.fill(0.0);
                r.fill(0.0);
            }
        }
    }

    fn render_cue(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.audition.is_active() {
            return;
        }
        let n = l.len().min(self.cue[0].len());
        let [cl, cr] = &mut self.cue;
        cl[..n].fill(0.0);
        cr[..n].fill(0.0);
        self.audition.render(&mut cl[..n], &mut cr[..n]);
        for i in 0..n {
            l[i] += cl[i];
            r[i] += cr[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use tele_core::{MidiBuffer, ProcessContext, Transport};
    use tele_dsp::Sample;

    #[test]
    fn a_track_taken_apart_sounds_on_its_own_output_and_not_on_the_main_one() {
        use tele_core::Machine;
        let dir = std::env::temp_dir().join(format!("teletrack-split-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tone.wav");
        tele_dsp::sample::write_wav(&file, 48_000.0, 1, &vec![0.5; 4800]).unwrap();
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        for track in [0, 1] {
            ui.load_into(&file, track);
            ui.set_trig(track, 0, true);
        }
        // Lo más fuerte que sale por la principal y por la salida de cada pista.
        let run = |rt: &mut dyn Machine| {
            let mut midi = MidiBuffer::default();
            let per_frame = 120.0 / 60.0 / 48_000.0;
            let mut peaks = [0.0f32; 3];
            for block in 0..8 {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: true, beat: block as f64 * 256.0 * per_frame, beats_per_frame: per_frame };
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                let audio_in = tele_core::AudioIn { data: &[], channels: 0, buses: &[] };
                rt.process(&mut ProcessContext { audio_in, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                peaks[0] = l.iter().fold(peaks[0], |p, x| p.max(x.abs()));
                for out in 0..2 {
                    rt.render_output(out, &mut l, &mut r);
                    peaks[1 + out] = l.iter().fold(peaks[1 + out], |p, x| p.max(x.abs()));
                }
            }
            peaks
        };
        let [main, a, b] = run(&mut *rt);
        assert!(main > 0.5 && a == 0.0 && b == 0.0, "{main} {a} {b}");
        // La pista 1 aparte: la principal queda con la 2 sola.
        rt.split(0b01);
        let [alone, a, b] = run(&mut *rt);
        assert!(a > 0.2 && b == 0.0 && alone > 0.2 && alone < main * 0.7, "{alone} {a} {b} (antes {main})");
        std::fs::remove_file(&file).ok();
        std::fs::remove_dir(&dir).ok();
    }

    #[test]
    fn a_trig_with_rtrg_sounds_again_every_rtim_and_the_lock_wins_over_the_part() {
        use crate::model::*;
        let dir = std::env::temp_dir().join(format!("teletrack-retrig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("click.wav");
        let click: Vec<f32> = (0..480).map(|f| if f < 48 { 0.8 } else { 0.0 }).collect();
        tele_dsp::sample::write_wav(&file, 48_000.0, 1, &click).unwrap();
        // Los golpes que salen en `frames` muestras tocando desde el principio.
        let hits = |set: &dyn Fn(&mut crate::ui::TeletrackUi), frames: usize| {
            let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
            rt.prepare(48_000.0, 256);
            ui.load_into(&file, 0);
            ui.set_trig(0, 0, true);
            set(&mut ui);
            let mut midi = MidiBuffer::default();
            let per_frame = 120.0 / 60.0 / 48_000.0;
            let (mut out, mut beat) = (Vec::new(), 0.0f64);
            while out.len() < frames {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: true, beat, beats_per_frame: per_frame };
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                let audio_in = tele_core::AudioIn { data: &[], channels: 0, buses: &[] };
                rt.process(&mut ProcessContext { audio_in, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                out.extend(l);
                beat += 256.0 * per_frame;
            }
            // Un golpe: sonido después de un rato de silencio.
            let mut found = Vec::new();
            let mut quiet = 1000;
            for (i, x) in out.iter().enumerate() {
                if x.abs() > 0.05 {
                    if quiet > 200 {
                        found.push(i);
                    }
                    quiet = 0;
                } else {
                    quiet += 1;
                }
            }
            found
        };
        let near = |found: &[usize], want: &[usize]| found.len() == want.len() && found.iter().zip(want).all(|(a, b)| a.abs_diff(*b) < 300);
        // A 120 BPM un paso son 6000 muestras. Sin retrig: un golpe solo.
        let plain = hits(&|_| {}, 40_000);
        assert_eq!(plain.len(), 1, "{plain:?}");
        // RTRG 3 cada un paso (RTIM 15): el trig y tres más, y ahí termina.
        let part = |ui: &mut crate::ui::TeletrackUi, p: Param, v: u8| {
            let i = ui.part_index();
            ui.set_part_param(i, 0, p, v);
        };
        let four = hits(&|ui| part(ui, Param::Rtrg, 3), 40_000);
        assert!(near(&four, &[plain[0], plain[0] + 6000, plain[0] + 12_000, plain[0] + 18_000]), "{four:?}");
        // RTIM a medio paso (7): el doble de seguido.
        let fast = hits(
            &|ui| {
                part(ui, Param::Rtrg, 2);
                part(ui, Param::Rtim, 7);
            },
            40_000,
        );
        assert!(near(&fast, &[plain[0], plain[0] + 3000, plain[0] + 6000]), "{fast:?}");
        // El lock del trig manda sobre la part.
        let locked = hits(
            &|ui| {
                part(ui, Param::Rtrg, 3);
                ui.set_lock(0, 0, Param::Rtrg, 1);
            },
            40_000,
        );
        assert!(near(&locked, &[plain[0], plain[0] + 6000]), "{locked:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_machine_comes_into_a_track_by_its_bus_even_without_an_interface() {
        use crate::model::*;
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
        let (left, right) = ([0.25; 256], [-0.1; 256]);
        let buses: [[&[f32]; 2]; 2] = [[&[], &[]], [&left, &right]];
        let part = ui.part_index();
        ui.set_part_param(part, 2, Param::InMx, 127);
        let mut run = |bus: u8, ui: &mut crate::ui::TeletrackUi| {
            let first = tele_core::BUS_CHANNEL as u8 + 2 * bus + 1;
            ui.set_inputs(2, first, first + 1);
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            for _ in 0..40 {
                let audio_in = tele_core::AudioIn { data: &[], channels: 0, buses: &buses };
                rt.process(&mut ProcessContext { audio_in, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut MidiBuffer::default() });
            }
            (l[255], r[255])
        };
        let (l, r) = run(1, &mut ui);
        assert!((l - 0.25).abs() < 1e-3 && (r + 0.1).abs() < 1e-3, "{l} {r}");
        // Uno que no trae nada, y uno que no hay: silencio.
        assert!(run(0, &mut ui).0.abs() < 1e-3 && run(5, &mut ui).0.abs() < 1e-3);
    }

    #[test]
    fn the_chosen_interface_input_is_mixed_into_the_track_with_inp() {
        use crate::model::*;
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
        // Una interfaz de cuatro entradas: la 3 en 0,25 y la 4 en -0,1.
        let input: Vec<f32> = (0..256).flat_map(|_| [0.0, 0.0, 0.25, -0.1]).collect();
        let mut midi = MidiBuffer::default();
        let mut run = |rt: &mut Box<dyn tele_core::Machine>, blocks: usize| {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            for _ in 0..blocks {
                let audio_in = tele_core::AudioIn { data: &input, channels: 4, buses: &[] };
                rt.process(&mut ProcessContext { audio_in, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
            }
            (l[255], r[255])
        };
        // Sin entrada elegida: nada.
        assert_eq!(run(&mut rt, 4), (0.0, 0.0));
        // La 3 en mono, con INP al máximo: sólo la entrada, a los dos lados.
        let part = ui.part_index();
        ui.set_part_param(part, 2, Param::InMx, 127);
        ui.set_inputs(2, 3, 0);
        let (l, r) = run(&mut rt, 40);
        assert!((l - 0.25).abs() < 1e-3 && (r - 0.25).abs() < 1e-3, "mono: {l} {r}");
        // La 3 y la 4: estéreo.
        ui.toggle_input(2, 4);
        assert_eq!(ui.track_inputs(2), (3, 4));
        let (l, r) = run(&mut rt, 40);
        assert!((l - 0.25).abs() < 1e-3 && (r + 0.1).abs() < 1e-3, "estéreo: {l} {r}");
        // INP a la mitad: potencia constante (seno de 45°, no la mitad).
        ui.set_part_param(part, 2, Param::InMx, 64);
        let (l, _) = run(&mut rt, 40);
        let expect = 0.25 * (64.0 / 127.0 * std::f32::consts::FRAC_PI_2).sin();
        assert!((l - expect).abs() < 1e-3, "{l} contra {expect}");
        // El solo de otra pista la calla; el suyo la deja sonar.
        ui.toggle_solo(5);
        assert!(run(&mut rt, 40).0.abs() < 1e-3, "con el solo en otra, la entrada se calla");
        ui.toggle_solo(2);
        assert!((run(&mut rt, 40).0 - expect).abs() < 1e-3, "en el grupo de solo, suena");
        ui.toggle_solo(5);
        assert!((run(&mut rt, 40).0 - expect).abs() < 1e-3, "sola en solo, suena");
        ui.toggle_solo(2);
        // Una entrada que la interfaz no tiene: silencio, sin romper nada.
        ui.set_inputs(2, 9, 0);
        assert!(run(&mut rt, 40).0.abs() < 1e-3);
    }

    #[test]
    fn with_the_midi_output_closed_no_message_leaves_the_machine() {
        use crate::model::*;
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        // M1 en el canal 1, programa 5, con una nota larga en el paso 1 y otra en el 5.
        let (part, m1) = (ui.part_index(), TRACKS);
        ui.set_part_param(part, m1, Param::Chan, 1);
        ui.set_part_param(part, m1, Param::Prog, 5);
        ui.set_part_param(part, m1, Param::Len, 127);
        ui.set_trig(m1, 0, true);
        ui.set_trig(m1, 4, true);
        let bpf = 120.0 / 60.0 / 48_000.0;
        let mut beat = 0.0;
        let mut run = |rt: &mut Box<dyn tele_core::Machine>, blocks: usize| {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut seen: Vec<tele_core::MidiMsg> = Vec::new();
            for _ in 0..blocks {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: true, beat, beats_per_frame: bpf };
                let mut midi = MidiBuffer::default();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                seen.extend(midi.as_slice().iter().map(|e| e.msg));
                beat += bpf * 256.0;
            }
            seen
        };
        let kind = |m: &tele_core::MidiMsg| m.bytes()[0] & 0xf0;
        // Abierta: el programa y la nota salen.
        let open = run(&mut rt, 4);
        assert!(open.iter().any(|m| kind(m) == 0xc0) && open.iter().any(|m| m.is_note_on()), "{open:?}");
        // Al cerrarla, la nota que sonaba se corta en ese bloque y nada más.
        ui.set_midi_off(true);
        let closing = run(&mut rt, 1);
        assert!(!closing.is_empty() && closing.iter().all(|m| kind(m) == 0x80 || (kind(m) == 0x90 && m.bytes()[2] == 0)), "sólo note off: {closing:?}");
        // Cerrada no sale nada: ni la secuencia, ni un programa cambiado, ni lo tocado a mano.
        ui.set_part_param(part, m1, Param::Prog, 9);
        ui.select_track(m1);
        ui.play_note(0, Some(60));
        let closed = run(&mut rt, 400);
        assert!(closed.is_empty(), "salió algo con el MIDI cerrado: {closed:?}");
        assert!(ui.silenced(m1) && !ui.mutes[m1], "las pistas MIDI se ven calladas, sin tocar sus mutes");
        // Al abrirla, el programa (el nuevo) sale otra vez antes que las notas.
        ui.set_midi_off(false);
        let again = run(&mut rt, 400);
        let program = again.iter().position(|m| kind(m) == 0xc0).expect("el programa sale de nuevo");
        assert_eq!(again[program].bytes()[1], 8, "PROG 9 → programa 8");
        let note = again.iter().position(|m| m.is_note_on()).expect("vuelven las notas");
        assert!(program < note);
    }

    #[test]
    fn a_midi_track_forwards_live_what_it_listens_to_by_its_own_channel() {
        use crate::model::*;
        use tele_core::{MidiEvent, MidiMsg};
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        let (part, m1) = (ui.part_index(), TRACKS);
        ui.set_part_param(part, m1, Param::Chan, 16);
        // Detenido y sin grabar: un bloque con estos mensajes.
        let run = |rt: &mut Box<dyn tele_core::Machine>, msgs: &[MidiMsg]| {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let events: Vec<MidiEvent> = msgs.iter().map(|&msg| MidiEvent { frame: 0, msg }).collect();
            let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
            let mut midi = MidiBuffer::default();
            rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &events, midi_out: &mut midi });
            midi.as_slice().iter().map(|e| e.msg).collect::<Vec<_>>()
        };
        let (on, off) = (MidiMsg::note_on(0, 60, 90), MidiMsg::note_off(0, 60));
        assert!(run(&mut rt, &[on, off]).is_empty(), "sin entrada elegida no reenvía");
        ui.set_inputs(m1, crate::MIDI_IN_ALL, 0);
        assert!(ui.track_thru(m1), "THRU viene encendido");
        let bend = MidiMsg::short(0xE0, 1, 70);
        assert_eq!(run(&mut rt, &[on, bend, off]), [MidiMsg::note_on(15, 60, 90), MidiMsg::short(0xEF, 1, 70), MidiMsg::note_off(15, 60)]);
        // Sólo el canal que escucha.
        ui.set_inputs(m1, 2, 0);
        assert!(run(&mut rt, &[on, off]).is_empty());
        ui.set_inputs(m1, 1, 0);
        // Cambiar el canal con una nota y el pedal apretados los suelta por el de antes.
        run(&mut rt, &[on, MidiMsg::cc(0, 64, 127)]);
        ui.set_part_param(part, m1, Param::Chan, 3);
        assert_eq!(run(&mut rt, &[]), [MidiMsg::note_off(15, 60), MidiMsg::cc(15, 64, 0)]);
        assert!(run(&mut rt, &[off]).is_empty());
        // Lo mismo al apagar THRU o cerrar la salida MIDI; apagado no sale nada.
        run(&mut rt, &[on]);
        ui.set_thru(m1, false);
        assert_eq!(run(&mut rt, &[on]), [MidiMsg::note_off(2, 60)]);
        ui.set_thru(m1, true);
        run(&mut rt, &[on]);
        ui.set_midi_off(true);
        assert_eq!(run(&mut rt, &[on]), [MidiMsg::note_off(2, 60)]);
        assert!(run(&mut rt, &[on]).is_empty());
    }

    #[test]
    fn audition_goes_only_to_the_cue_output() {
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        let sample = Arc::new(Sample { name: "dc".into(), sample_rate: 48_000.0, left: vec![0.5; 2_000], right: vec![0.5; 2_000], disk: None });
        ui.audition(Some(sample));
        let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        let (mut cl, mut cr) = (vec![0.0; 256], vec![0.0; 256]);
        let mut midi = MidiBuffer::default();
        let mut heard = 0.0f32;
        for block in 0..12 {
            rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
            assert!(l.iter().all(|&x| x == 0.0), "la escucha no va a la salida de la máquina");
            cl.fill(0.0);
            cr.fill(0.0);
            rt.render_cue(&mut cl, &mut cr);
            heard = heard.max(cl.iter().fold(0.0, |m, x| m.max(x.abs())));
            if block == 2 {
                // Cortar: se apaga enseguida.
                ui.audition(None);
            }
            if block > 4 {
                assert!(cl.iter().all(|&x| x.abs() < 1e-4), "siguió sonando después de cortar");
            }
        }
        assert!(heard > 0.4, "{heard}");
    }

    /// Espera a que la ventana cierre la toma (el hilo de la cinta entrega el sample).
    fn settle(ui: &mut crate::TeletrackUi) {
        for _ in 0..600 {
            ui.housekeeping();
            if ui.take.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("la toma no terminó");
    }

    fn take_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("teletrack-take-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn rec_without_a_wait_tapes_the_input_from_press_to_release_into_the_free_slot() {
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        ui.base_dir = Some(take_dir("free"));
        rt.realtime(true);
        tele_ui::MachineUi::audio_ready(&mut ui, 48_000.0, 256);
        let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
        // Dos entradas: una rampa que sigue de bloque en bloque, y su opuesta.
        let mut n = 0u32;
        let mut run = |rt: &mut Box<dyn tele_core::Machine>, blocks: usize| {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut midi = MidiBuffer::default();
            for _ in 0..blocks {
                let input: Vec<f32> = (0..256).flat_map(|i| { let x = (n + i) as f32 / 100_000.0; [x, -x] }).collect();
                n += 256;
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn { data: &input, channels: 2, buses: &[] }, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
            }
        };
        // Sin entrada elegida no graba, y dice por qué.
        assert!(!ui.rec_start(0) && ui.take.is_none() && !ui.message.is_empty());
        assert!(ui.rec_open(0), "pero el botón está habilitado: la pista está vacía");
        ui.set_inputs(0, 1, 2);
        run(&mut rt, 3);
        assert!(ui.rec_start(0));
        assert!(ui.take.as_ref().unwrap().hold, "sin espera: mientras está apretado");
        run(&mut rt, 10);
        assert_eq!(ui.rec_stage(), crate::REC_ROLLING);
        ui.rec_stop();
        run(&mut rt, 2);
        settle(&mut ui);
        // Diez bloques, estéreo, desde donde iba la rampa al apretar.
        let slot = ui.track_slot(0).expect("el slot libre quedó con la toma");
        let sample = Arc::clone(&ui.pool[slot].sample);
        assert_eq!(sample.len(), 2560);
        let (l, r) = sample.frame(0);
        assert!((l - 768.0 / 100_000.0).abs() < 1e-6 && (r + l).abs() < 1e-6, "{l} {r}");
        assert!((sample.frame(2559).0 - (768.0 + 2559.0) / 100_000.0).abs() < 1e-6);
        // El archivo quedó en samples/ del proyecto y se puede volver a leer.
        let file = std::path::PathBuf::from(&ui.pool[slot].source);
        assert!(file.starts_with(ui.base_dir.as_ref().unwrap().join("samples")), "{}", file.display());
        assert_eq!(Sample::load(&file).unwrap().len(), 2560);
        assert_eq!(ui.pool[slot].tempo, Some(120.0), "su tempo es el del host al grabar");
        // Y suena al tocarla.
        ui.fire_slice(0, 0);
        let heard = {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut midi = MidiBuffer::default();
            let silence = vec![0.0; 512];
            let mut peak = 0.0f32;
            for _ in 0..4 {
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn { data: &silence, channels: 2, buses: &[] }, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                peak = l.iter().fold(peak, |p, x| p.max(x.abs()));
            }
            peak
        };
        assert!(heard > 1e-4, "la toma suena: {heard}");
        // Una toma sin guardar se puede repetir: la nueva ocupa su slot y el
        // archivo de la anterior se va.
        assert!(ui.pool[slot].fresh.get() && ui.rec_open(0));
        let pool = ui.pool_len();
        assert!(ui.rec_start(0));
        run(&mut rt, 4);
        ui.rec_stop();
        run(&mut rt, 2);
        settle(&mut ui);
        assert_eq!((ui.track_slot(0), ui.pool_len()), (Some(slot), pool), "el mismo slot, sin sumar al pool");
        assert_eq!(ui.pool[slot].sample.len(), 1024);
        let again = std::path::PathBuf::from(&ui.pool[slot].source);
        assert!(again.exists() && (again == file || !file.exists()), "la toma anterior no queda en el disco");
        // Guardado el proyecto, la toma ya es un sample como cualquiera: no
        // se graba encima hasta liberar el slot.
        let dir = ui.base_dir.clone().unwrap();
        let _ = tele_ui::MachineUi::save(&ui, &dir);
        assert!(!ui.rec_open(0) && !ui.rec_start(0));
        ui.free_sample(0);
        assert!(ui.track_slot(0).is_none() && ui.rec_open(0));
        let _ = std::fs::remove_dir_all(ui.base_dir.as_ref().unwrap());
    }

    #[test]
    fn rec_with_a_wait_starts_and_ends_on_its_marks() {
        use crate::model::*;
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        rt.realtime(true);
        ui.base_dir = Some(take_dir("quant"));
        ui.set_inputs(3, 1, 0);
        // Un compás (16 pasos): a 120 bpm son 96.000 cuadros.
        ui.rec_quant[3] = QUANT_STEPS.iter().position(|&q| q == 16).unwrap() as u8 + 2;
        ui.host_playing = true;
        let bpf = 120.0 / 60.0 / 48_000.0;
        let mut frame = 0u64;
        // La entrada vale el número de cuadro (en miles), para saber qué se grabó.
        let mut run = |rt: &mut Box<dyn tele_core::Machine>, until_beat: f64| {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut midi = MidiBuffer::default();
            while (frame as f64) * bpf < until_beat {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: true, beat: frame as f64 * bpf, beats_per_frame: bpf };
                let input: Vec<f32> = (0..256).map(|i| (frame + i) as f32 / 1000.0).collect();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn { data: &input, channels: 1, buses: &[] }, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                frame += 256;
            }
        };
        run(&mut rt, 1.5);
        // Apretado en medio del primer compás: espera al segundo.
        assert!(ui.rec_start(3));
        assert!(!ui.take.as_ref().unwrap().hold, "con espera: un clic arma y otro termina");
        run(&mut rt, 3.5);
        assert_eq!(ui.rec_stage(), crate::REC_ARMED);
        run(&mut rt, 5.0);
        assert_eq!(ui.rec_stage(), crate::REC_ROLLING);
        // Otro clic en medio del tercer compás: sigue hasta que termina.
        run(&mut rt, 9.0);
        ui.rec_stop();
        run(&mut rt, 10.0);
        assert_eq!(ui.rec_stage(), crate::REC_CLOSING);
        run(&mut rt, 12.5);
        settle(&mut ui);
        let slot = ui.track_slot(3).expect("la toma quedó en la pista");
        let sample = Arc::clone(&ui.pool[slot].sample);
        // Del compás 2 al fin del 3: exactamente dos compases, desde el cuadro 96.000.
        assert_eq!(sample.len(), 192_000);
        assert!((sample.frame(0).0 - 96.0).abs() < 1e-3, "{}", sample.frame(0).0);
        // El sample hereda la espera.
        assert_eq!(ui.pool[slot].quant, ui.rec_quant[3]);
        // Tocada a mano con el transporte andando, suena (en su marca).
        ui.fire_slice(3, 0);
        let mut peak = 0.0f32;
        {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut midi = MidiBuffer::default();
            let silence = vec![0.0; 256];
            for _ in 0..800 {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: true, beat: frame as f64 * bpf, beats_per_frame: bpf };
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn { data: &silence, channels: 1, buses: &[] }, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                frame += 256;
                peak = l.iter().fold(peak, |p, x| p.max(x.abs()));
            }
        }
        assert!(peak > 1.0, "la toma suena: {peak}");
        let _ = std::fs::remove_dir_all(ui.base_dir.as_ref().unwrap());
    }

    #[test]
    fn rec_on_a_midi_track_writes_the_notes_of_its_input_channel_as_trigs() {
        use crate::model::*;
        use tele_core::{MidiEvent, MidiMsg};
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        let (part, m1) = (ui.part_index(), TRACKS);
        ui.set_part_param(part, m1, Param::Chan, 5);
        // Escucha el canal 2.
        ui.set_inputs(m1, 2, 0);
        assert_eq!(ui.track_inputs(m1), (2, 0));
        ui.host_playing = true;
        let bpf = 120.0 / 60.0 / 48_000.0;
        let mut frame = 0u64;
        let mut out: Vec<MidiMsg> = Vec::new();
        // Corre hasta la negra `until`; los mensajes entran en el primer bloque.
        let mut run = |rt: &mut Box<dyn tele_core::Machine>, until: f64, msgs: &[MidiMsg], out: &mut Vec<MidiMsg>| {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut events: Vec<MidiEvent> = msgs.iter().map(|&msg| MidiEvent { frame: 0, msg }).collect();
            while (frame as f64) * bpf < until {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: true, beat: frame as f64 * bpf, beats_per_frame: bpf };
                let mut midi = MidiBuffer::default();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &events, midi_out: &mut midi });
                out.extend(midi.as_slice().iter().map(|e| e.msg));
                events.clear();
                frame += 256;
            }
        };
        run(&mut rt, 0.5, &[], &mut out);
        assert!(ui.rec_start(m1));
        run(&mut rt, 1.0, &[], &mut out);
        assert_eq!(ui.rec_stage(), crate::REC_ROLLING);
        // En la negra 1 (paso 5), un acorde por el canal 2; otra nota por el 3 no cuenta.
        run(&mut rt, 1.5, &[MidiMsg::note_on(1, 64, 90), MidiMsg::note_on(1, 67, 90), MidiMsg::note_on(2, 40, 90)], &mut out);
        // Media negra después (12 ticks) las suelta.
        run(&mut rt, 2.0, &[MidiMsg::note_off(1, 64), MidiMsg::note_off(1, 67)], &mut out);
        ui.rec_stop();
        run(&mut rt, 2.2, &[], &mut out);
        settle(&mut ui);
        let trig = ui.pat().tracks[m1].trigs[4];
        assert!(trig.on, "el trig quedó en el paso donde entró la nota");
        assert_eq!((trig.locks[Param::Note as usize], trig.locks[Param::Vel as usize]), (64, 90));
        assert_eq!(trig.locks[Param::Not2 as usize], 64 + 3, "la segunda nota, en el acorde");
        assert!((11..=13).contains(&trig.locks[Param::MLen as usize]), "largo {}", trig.locks[Param::MLen as usize]);
        assert_eq!(ui.pat().tracks[m1].trigs.iter().filter(|t| t.on).count(), 1);
        // Lo tocado salió por el canal de la pista (5), para oírlo.
        assert!(out.contains(&MidiMsg::note_on(4, 64, 90)) && out.contains(&MidiMsg::note_off(4, 64)));
        assert!(!out.iter().any(|m| m.is_note_on() && m.bytes()[1] == 40));
        // Con trigs ya no se graba; CLEAR del secuenciador los borra.
        assert!(!ui.rec_open(m1) && !ui.rec_start(m1));
        ui.clear_trigs(m1);
        assert!(ui.rec_open(m1) && ui.pat().tracks[m1].trigs.iter().all(|t| !t.on));
    }

    #[test]
    fn the_transport_of_the_machine_stops_its_sequencer_and_starts_it_on_the_next_bar() {
        use crate::model::*;
        use std::sync::atomic::Ordering;
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        let (part, m1) = (ui.part_index(), TRACKS);
        ui.set_part_param(part, m1, Param::Chan, 1);
        ui.set_trig(m1, 0, true);
        let bpf = 120.0 / 60.0 / 48_000.0;
        let mut beat = 0.0;
        // Las negras en las que salió una nota, corriendo hasta la negra `until`.
        let mut run = |rt: &mut Box<dyn tele_core::Machine>, until: f64| {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut notes: Vec<f64> = Vec::new();
            while beat < until {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: true, beat, beats_per_frame: bpf };
                let mut midi = MidiBuffer::default();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                notes.extend(midi.as_slice().iter().filter(|e| e.msg.is_note_on() && e.msg.bytes()[2] > 0).map(|e| beat + e.frame as f64 * bpf));
                beat += bpf * 256.0;
            }
            notes
        };
        // Andando: la nota del paso 1 sale en cada vuelta (un compás).
        assert_eq!(run(&mut rt, 7.9).len(), 2);
        // Stop: el host sigue, la máquina no toca más.
        ui.run(false);
        assert!(run(&mut rt, 17.0).is_empty());
        assert_eq!(ui.shared.run.load(Ordering::Relaxed), crate::RUN_OFF);
        // Play en medio de un compás: espera, y arranca desde el paso 1 justo
        // donde empieza el siguiente (la negra 20).
        ui.run(true);
        let waiting = run(&mut rt, 19.5);
        assert!(waiting.is_empty() && ui.shared.run.load(Ordering::Relaxed) == crate::RUN_ARMED, "{waiting:?}");
        let started = run(&mut rt, 23.9);
        assert!(started.len() == 1 && (started[0] - 20.0).abs() < 0.01, "{started:?}");
        assert_eq!(ui.shared.run.load(Ordering::Relaxed), crate::RUN_ON);
    }
}
