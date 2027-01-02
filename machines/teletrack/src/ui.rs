use crate::file::{self, Song, TeletrackFile, pattern_label};
use crate::patterns::Notice;
use crate::fx::{FxCatalog, FxRt};
use crate::model::*;
use crate::slices::{self, Slice};
use crate::{CHAIN_MAX, Cmd, PartFx, Shared, Trash};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use rtrb::{Consumer, Producer};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tele_dsp::Sample;
use tele_dsp::sample::builtin;
use tele_ui::{HostView, MachineUi};

/// Teclas de los 16 pasos: dos filas del teclado, como los 16 botones del OT.
/// En mayúscula (Shift) enfocan el paso para p-lockear.
const STEP_KEYS: [char; 16] =
    ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'a', 's', 'd', 'f', 'g', 'h', 'j', 'k'];

/// CC por defecto del crossfader y de los parámetros de la página actual.
pub const CC_XFADE: u8 = 1;
pub const CC_PARAMS: [u8; 8] = [70, 71, 72, 73, 74, 75, 76, 77];

/// Tecla de prefijo pendiente: la próxima tecla completa la acción.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Prefix {
    Pattern,
    Part,
    Length,
    SceneA,
    SceneB,
}

/// Dónde escriben las perillas.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Target {
    Part,
    /// p-lock del paso enfocado.
    Step(usize),
    /// Lock de una de las 16 scenes (0..16).
    Scene(usize),
}

pub(crate) struct PoolEntry {
    pub(crate) source: String,
    pub(crate) sample: Arc<Sample>,
    /// Slices del sample (se guardan al lado del audio).
    pub(crate) slices: Vec<Slice>,
    /// Tempo del sample definido por el usuario (`None` = se adivina).
    pub(crate) tempo: Option<f32>,
    /// Cuánto espera al dispararlo a mano (`QUANT_*`).
    pub(crate) quant: u8,
    /// Sin slices: dónde empieza el loop del sample entero (fracción 0..1).
    pub(crate) whole_loop: Option<f32>,
    /// Una toma recién grabada que todavía no se guardó (ni con el
    /// proyecto): se puede volver a grabar encima, y la nueva la reemplaza.
    pub(crate) fresh: std::cell::Cell<bool>,
    /// Golpes del sample para el estirado por golpes, una vez calculados (y
    /// ya mandados al hilo de audio).
    pub(crate) hits: Option<Arc<Vec<f32>>>,
    /// Los golpes del audio solo (sin los bordes de los slices): no cambian,
    /// así que se buscan una vez. En un sample largo leído del disco eso
    /// tarda; rehacer la tabla al mover los slices tiene que ser al instante.
    pub(crate) onsets: Option<Arc<Vec<f32>>>,
}

/// Lo que se deshace de un sample: slices, tempo, espera y el loop del sample entero.
type PoolSnap = (Vec<Slice>, Option<f32>, u8, Option<f32>);

/// Una foto del estado que se deshace: la canción (con sus patterns y parts
/// compartidos), los mutes y los slices y tempos de los samples.
pub(crate) struct UndoSnap {
    song: Song,
    mutes: [bool; ALL_TRACKS],
    pool: Vec<PoolSnap>,
}

/// Lo que se copia con un pattern: él, la part con que suena y de dónde
/// salió; y lo que hace falta para que suene igual en otra teletrack.
pub(crate) struct PatternClip {
    /// La máquina (con el proyecto que tenía): en la misma, los samples y
    /// los plugins ya están en su lugar.
    owner: u64,
    pattern: Box<Pattern>,
    part: Box<Part>,
    pub(crate) bank: usize,
    macros: Option<crate::file::Macros>,
    samples: Vec<(u8, ClipSample)>,
    vst: Vec<(u16, crate::vst::VstFile)>,
}

/// Lo que se copia con un banco: sus patterns y sus parts, con sus nombres,
/// y lo que hace falta para que suene igual en cualquier lado.
struct BankClip {
    owner: u64,
    patterns: Vec<Option<Arc<Pattern>>>,
    names: Vec<String>,
    colors: Vec<u8>,
    parts: Vec<Option<Arc<Part>>>,
    macros: Vec<Option<crate::file::Macros>>,
    name: String,
    samples: Vec<(u8, ClipSample)>,
    vst: Vec<(u16, crate::vst::VstFile)>,
}

enum Copied {
    Pattern(PatternClip),
    Bank(BankClip),
}

/// Cambia los plugins de una part por los que dice `to`.
fn remap_fx(part: &mut Part, to: &[(u16, u16)]) {
    for fx in part.tracks.iter_mut().flat_map(|t| t.fx.iter_mut()) {
        *fx = to.iter().find(|m| m.0 == *fx).map_or(*fx, |m| m.1);
    }
}

/// Un sample que viaja con un pattern, con lo que tenía puesto.
struct ClipSample {
    source: String,
    sample: Arc<Sample>,
    snap: PoolSnap,
}

thread_local! {
    /// El pattern o el banco copiado. Es uno para todas las teletrack (sus ventanas
    /// corren en el mismo hilo), así se pega también en otra.
    static COPIED: std::cell::RefCell<Option<Copied>> = const { std::cell::RefCell::new(None) };
}

/// Un número para cada máquina, y otro al abrir un proyecto en ella.
fn new_owner() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// En qué orden se buscan las parts de un banco: primero la preferida.
fn part_order(prefer: usize) -> impl Iterator<Item = usize> {
    std::iter::once(prefer.min(PARTS - 1)).chain(0..PARTS)
}

/// Una toma en curso, del lado de la ventana.
pub(crate) struct TakeUi {
    pub(crate) track: usize,
    /// Part y pattern en los que arrancó: ahí queda lo grabado.
    part: usize,
    pattern: usize,
    pub(crate) quant: u8,
    /// El tempo del host al empezar: es el del sample que queda.
    tempo: f64,
    /// Sin espera se graba mientras el botón está apretado; con espera, un
    /// clic la arma y otro la termina.
    pub(crate) hold: bool,
    pub(crate) since: Instant,
    /// Cuántas tomas había terminado el hilo de audio al arrancar ésta.
    before: u32,
    /// Cuándo se pidió terminarla.
    stopping: Option<Instant>,
    /// De audio: el hilo que vacía la cinta entrega el archivo y el sample.
    tape: Option<std::sync::mpsc::Receiver<Result<(PathBuf, Sample), String>>>,
    /// Para que ese hilo abandone si el motor no contesta.
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

/// Muestras que entran en la cinta entre dos vaciadas.
const TAPE_ROOM: usize = 1 << 19;
/// Lo que se espera al motor para cerrar una toma antes de darla por perdida.
const TAKE_PATIENCE: Duration = Duration::from_secs(3);

/// El hilo de la cinta: junta lo que el hilo de audio va grabando hasta que
/// la toma termina, lo guarda como WAV y arma el sample.
#[allow(clippy::too_many_arguments)]
fn run_tape(mut tape: rtrb::Consumer<f32>, shared: Arc<Shared>, before: u32, cancel: Arc<std::sync::atomic::AtomicBool>, channels: usize, rate: f32, path: PathBuf, done: std::sync::mpsc::Sender<Result<(PathBuf, Sample), String>>) {
    let mut data: Vec<f32> = Vec::new();
    loop {
        // Primero se mira si terminó y después se vacía: así no queda nada.
        let finished = shared.rec_takes.load(Ordering::Relaxed) != before;
        while let Ok(x) = tape.pop() {
            data.push(x);
        }
        if finished {
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    data.truncate(data.len() / channels * channels);
    let result = (|| {
        if data.is_empty() {
            return Err(String::new());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        tele_dsp::sample::write_wav(&path, rate, channels, &data).map_err(|e| format!("{}: {e}", path.display()))?;
        let left: Vec<f32> = data.iter().step_by(channels).copied().collect();
        let right = if channels > 1 { data.iter().skip(1).step_by(channels).copied().collect() } else { left.clone() };
        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok((path.clone(), Sample { name, sample_rate: rate, left, right, disk: None }))
    })();
    let _ = done.send(result);
}

pub struct TeletrackUi {
    tx: Producer<Cmd>,
    /// Instancias de plugins que el RT ya no usa: se liberan acá.
    trash: Consumer<Trash>,
    pub(crate) shared: Arc<Shared>,
    plugins: Arc<teleplug::Registry>,
    pub(crate) catalog: FxCatalog,
    /// Cuántos efectos del catálogo son del registro: después van los VST.
    pub(crate) fx_native: usize,
    pub(crate) vsts: Vec<crate::vst::TtVst>,
    /// Frecuencia de muestreo y bloque máximo, cuando el audio arrancó: hasta
    /// entonces no se crean instancias de plugins.
    pub(crate) audio: Option<(f32, usize)>,
    /// Frecuencia (del sample) para la que cada pista de audio tiene sesiones de CPLX.
    cplx_for: [u32; ALL_TRACKS],
    pub(crate) pool: Vec<PoolEntry>,
    /// Samples de pools anteriores: se conservan para que el RT nunca suelte la
    /// última referencia (ver doc del crate).
    retired: Vec<Arc<Sample>>,
    pub(crate) song: Song,
    /// Parts que ya tienen sus instancias de plugins en el RT.
    pub(crate) fx_ready: Vec<bool>,
    /// Carpeta del proyecto, cuando se conoce.
    pub(crate) base_dir: Option<PathBuf>,
    /// Samples de la escucha previa que ya no se usan: se sueltan un rato
    /// después, cuando el RT seguro los dejó.
    graveyard: Vec<(Instant, Arc<Sample>)>,
    /// Tablas de golpes reemplazadas, hasta que el hilo de audio las suelte.
    old_hits: Vec<(Instant, Arc<Vec<f32>>)>,
    /// Versiones estiradas de los samples (modo CPLX).
    pub(crate) stretch: crate::stretch::Cache,
    /// Tempo del proyecto, como lo contó el host la última vez.
    pub(crate) host_tempo: f64,
    pub(crate) mutes: [bool; ALL_TRACKS],
    /// La salida MIDI de la máquina está cerrada: no sale ningún mensaje
    /// (notas, controles, bancos ni programas). Se guarda con el proyecto.
    pub(crate) midi_off: bool,
    /// Qué mueve cada perilla de la miniatura: pista y parámetro. Se guarda
    /// con el proyecto.
    pub(crate) macros: crate::file::PartMacros,
    /// Canales de entrada de la interfaz de audio abierta (0 = ninguna).
    pub(crate) input_channels: usize,
    /// De qué máquina es cada bus (ver [`tele_core::BUSES`]).
    pub(crate) input_machines: Vec<String>,
    /// La espera (`QUANT_*`) con que graba cada pista: cuándo empieza y
    /// termina una toma. Se guarda con el proyecto.
    pub(crate) rec_quant: [u8; ALL_TRACKS],
    /// La toma en curso.
    pub(crate) take: Option<TakeUi>,
    /// El transporte del host andaba la última vez que dibujó.
    pub(crate) host_playing: bool,
    /// Pistas en solo (⌘+clic en su mute). Con alguna, sólo suenan ésas; al
    /// sacar la última vuelven los mutes de antes. No se guarda.
    pub(crate) solos: [bool; ALL_TRACKS],
    /// Pista seleccionada 0..15 (8..15 = MIDI).
    pub(crate) track: usize,
    pub(crate) page: usize,
    pub(crate) param: usize,
    pub(crate) target: Target,
    pub(crate) prefix: Option<Prefix>,
    /// De quién es lo que se copia (ver `PatternClip`).
    owner: u64,
    pub(crate) message: String,
    pub(crate) gui: crate::gui::Gui,
}

impl TeletrackUi {
    pub(crate) fn new(
        tx: Producer<Cmd>,
        trash: Consumer<Trash>,
        shared: Arc<Shared>,
        plugins: Arc<teleplug::Registry>,
    ) -> Self {
        let catalog = FxCatalog::new(&plugins);
        let song = Song::new(&catalog.defaults());
        Self {
            tx,
            trash,
            shared,
            plugins,
            fx_native: catalog.entries.len(),
            vsts: Vec::new(),
            catalog,
            audio: None,
            cplx_for: [0; ALL_TRACKS],
            pool: Vec::new(),
            retired: Vec::new(),
            song,
            fx_ready: vec![false; MAX_PARTS],
            base_dir: None,
            graveyard: Vec::new(),
            old_hits: Vec::new(),
            stretch: Default::default(),
            host_tempo: 120.0,
            mutes: [false; ALL_TRACKS],
            midi_off: false,
            macros: Default::default(),
            solos: [false; ALL_TRACKS],
            input_channels: 0,
            input_machines: Vec::new(),
            rec_quant: [QUANT_DIRECT; ALL_TRACKS],
            take: None,
            host_playing: false,
            track: 0,
            page: 0,
            param: 0,
            target: Target::Part,
            prefix: None,
            owner: new_owner(),
            message: String::new(),
            gui: Default::default(),
        }
    }

    pub(crate) fn send(&mut self, cmd: Cmd) {
        if self.tx.push(cmd).is_err() {
            self.message = "cola al RT llena: cambio perdido".into();
        }
    }

    // ---------- API pública (host, tests) ----------

    /// Agrega un sample al pool y devuelve su slot.
    pub fn add_to_pool(&mut self, source: impl Into<String>, sample: Sample) -> Result<usize, String> {
        if self.pool.len() >= NO_SAMPLE as usize {
            return Err(format!("pool lleno ({NO_SAMPLE} samples)"));
        }
        let source = source.into();
        let sample = Arc::new(sample);
        let file = (!source.starts_with("builtin:")).then(|| Path::new(&source));
        let slices = file.map_or_else(Vec::new, slices::load_sidecar);
        let tempo = file.and_then(slices::load_sidecar_tempo);
        let quant = file.map_or(QUANT_DIRECT, slices::load_sidecar_quant);
        let whole_loop = file.and_then(slices::load_sidecar_loop);
        Ok(self.push_to_pool(PoolEntry { source, sample, slices, tempo, quant, whole_loop, fresh: Default::default(), hits: None, onsets: None }))
    }

    /// Suma una entrada al pool y se la manda al motor.
    fn push_to_pool(&mut self, e: PoolEntry) -> usize {
        let (slot, sample, quant) = (self.pool.len(), Arc::clone(&e.sample), e.quant);
        self.pool.push(e);
        self.send(Cmd::Pool { slot, sample: Some(sample) });
        self.send_slices(slot);
        self.send(Cmd::SampleTempo { slot, bpm: self.sample_bpm(slot) });
        self.send(Cmd::SampleQuant { slot, quant });
        slot
    }

    /// Carga un WAV al pool (o devuelve su slot, si ya estaba).
    pub fn load_wav(&mut self, path: &Path) -> Result<usize, String> {
        let source = path.to_string_lossy();
        if let Some(slot) = self.pool.iter().position(|e| e.source == source) {
            return Ok(slot);
        }
        let sample = Sample::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.add_to_pool(source, sample)
    }

    /// La perilla de la miniatura que mueve ese parámetro de esa pista.
    pub(crate) fn macro_of(&self, track: usize, p: Param) -> Option<usize> {
        self.macros().iter().position(|m| *m == Some((track, p)))
    }

    /// Lo que mueve cada perilla de la miniatura en la part que suena: cada
    /// part tiene sus asignaciones.
    pub(crate) fn macros(&self) -> crate::file::Macros {
        self.macros.get(&self.part_index()).copied().unwrap_or([None; MACROS])
    }

    /// Asigna la perilla `knob` de la miniatura (o la deja libre). Un
    /// parámetro va en una sola perilla: la que lo tenía lo suelta.
    pub(crate) fn assign_macro(&mut self, knob: usize, to: Option<(usize, Param)>) {
        let of_part = self.macros.entry(self.part_index()).or_insert([None; MACROS]);
        if to.is_some() {
            for m in of_part.iter_mut().filter(|m| **m == to) {
                *m = None;
            }
        }
        if let Some(m) = of_part.get_mut(knob) {
            *m = to;
        }
    }

    /// Cómo se llama lo que mueve la perilla `knob` de la miniatura (el
    /// nombre de un parámetro de efecto es el del plugin de esa pista).
    pub(crate) fn macro_label(&self, knob: usize) -> Option<String> {
        let (track, p) = self.macros().get(knob).copied().flatten()?;
        Some(match p.fx_slot() {
            Some((slot, n)) => self.catalog.get(self.part().tracks[track].fx[slot]).and_then(|e| e.params.get(n)).map_or_else(|| "—".into(), |pi| pi.label.clone()),
            None => p.label().into(),
        })
    }

    /// El valor de lo que mueve la perilla `knob`, en la part que suena.
    pub(crate) fn macro_value(&self, knob: usize) -> Option<u8> {
        let (track, p) = self.macros().get(knob).copied().flatten()?;
        Some(self.part().tracks[track].params[p as usize])
    }

    /// Mueve lo que tenga asignado la perilla `knob` de la miniatura.
    pub(crate) fn set_macro(&mut self, knob: usize, value: i32) {
        if let Some((track, p)) = self.macros().get(knob).copied().flatten() {
            self.set_param(track, p, p.clamp(value));
        }
    }

    /// Pone un parámetro de base de una pista, en la part del pattern actual.
    pub fn set_param(&mut self, track: usize, p: Param, value: u8) {
        let part = self.part_index();
        self.set_part_param(part, track, p, p.clamp(value as i32));
    }

    /// Por dónde va sonando el sample de la pista (0..1), si suena.
    pub fn playing_at(&self, track: usize) -> Option<f32> {
        let bits = self.shared.playing_at.get(track)?.load(Ordering::Relaxed);
        (bits != crate::NOT_PLAYING).then(|| f32::from_bits(bits))
    }

    /// Por dónde va la envolvente de la pista: tramo (0 ataque, 1 hold, 2
    /// caída, 3 sustain, 4 soltar) y cuánto lleva de él (0..1).
    pub fn envelope_at(&self, track: usize) -> Option<(u8, f32)> {
        let bits = self.shared.envelope_at.get(track)?.load(Ordering::Relaxed);
        (bits != crate::NOT_PLAYING).then(|| ((bits >> 24) as u8, (bits & 0xffff) as f32 / 65_535.0))
    }

    /// Lo de cada cuadro cuando la máquina no se está dibujando: atiende lo
    /// que devuelve el hilo de audio y las versiones estiradas en curso.
    pub fn tick(&mut self, tempo: f64) {
        self.host_tempo = tempo;
        self.housekeeping();
    }

    /// La pista ya tiene hecha la versión estirada que necesita (o no
    /// necesita ninguna).
    pub fn stretch_ready(&self, track: usize) -> bool {
        self.stretch_key(track).is_none_or(|key| self.stretch.has(key))
    }

    /// Asigna el slot a la pista en la part del pattern actual.
    pub fn assign(&mut self, track: usize, slot: usize) {
        let part = self.part_index();
        self.set_part_param(part, track, Param::Smpl, slot as u8);
    }

    /// Entradas de la interfaz que se mezclan con la pista: (izquierda,
    /// derecha), 0 = ninguna. Sólo la izquierda = mono.
    pub fn track_inputs(&self, track: usize) -> (u8, u8) {
        let params = &self.part().tracks[track].params;
        (params[Param::InL as usize], params[Param::InR as usize])
    }

    /// Prende o apaga la entrada `channel` (desde 1) en la pista: con una
    /// suena en mono y con dos en estéreo (la primera a la izquierda). Una
    /// tercera reemplaza a la más vieja.
    pub fn toggle_input(&mut self, track: usize, channel: u8) {
        // La de otra máquina no se mezcla con las de la interfaz: se va.
        let (l, r) = if self.machine_input(track).is_some() { (0, 0) } else { self.track_inputs(track) };
        let (l, r) = match channel {
            c if c == l => (r, 0),
            c if c == r => (l, 0),
            c if l == 0 => (c, 0),
            c if r == 0 => (l, c),
            c => (r, c),
        };
        self.set_inputs(track, l, r);
    }

    pub fn set_inputs(&mut self, track: usize, left: u8, right: u8) {
        let part = self.part_index();
        // Una pista MIDI escucha un canal (1..16) o todos: no hay derecha.
        if is_midi(track) {
            self.set_part_param(part, track, Param::InL, left.min(crate::MIDI_IN_ALL));
            return;
        }
        self.set_part_param(part, track, Param::InL, left.min(LAST_INPUT));
        self.set_part_param(part, track, Param::InR, right.min(LAST_INPUT));
    }

    /// La máquina que entra en la pista, si lo que entra es otra máquina
    /// («—» si ya no está).
    pub(crate) fn machine_input(&self, track: usize) -> Option<&str> {
        let l = self.track_inputs(track).0;
        if is_midi(track) {
            return None;
        }
        let bus = l.checked_sub(MAX_INPUTS + 1)? as usize / 2;
        Some(self.input_machines.get(bus).map_or("—", String::as_str))
    }

    /// Si la pista MIDI reenvía en vivo por su canal lo que le llega.
    pub fn track_thru(&self, track: usize) -> bool {
        self.part().tracks[track].params[Param::Thru as usize] != 0
    }

    pub fn set_thru(&mut self, track: usize, on: bool) {
        let part = self.part_index();
        self.set_part_param(part, track, Param::Thru, on as u8);
    }

    pub fn set_trig(&mut self, track: usize, step: usize, on: bool) {
        let pattern = self.pattern_index();
        self.pat_mut(pattern).tracks[track].trigs[step].on = on;
        self.send_trig(pattern, track, step);
    }

    /// Pone un p-lock en un paso del pattern actual.
    pub fn set_lock(&mut self, track: usize, step: usize, p: Param, value: u8) {
        let pattern = self.pattern_index();
        self.pat_mut(pattern).tracks[track].trigs[step].locks[p as usize] = p.clamp(value as i32);
        self.send_trig(pattern, track, step);
    }

    /// Largo y velocidad (índice en `SPEEDS`) de una pista del pattern actual.
    pub fn set_track_scale(&mut self, track: usize, length: usize, speed: usize) {
        let pattern = self.pattern_index();
        let seq = &mut self.pat_mut(pattern).tracks[track];
        seq.length = length.clamp(1, STEPS) as u16;
        seq.speed = speed.min(SPEEDS.len() - 1) as u8;
        let (length, speed) = (seq.length, seq.speed);
        self.send(Cmd::TrackMeta { pattern, track, length, speed });
    }

    /// El primer banco y la primera columna de patterns que muestra una
    /// grilla de pads de ese tamaño, sin salirse de lo que hay.
    /// Desde qué banco y pattern muestran los pads. El último banco puede
    /// quedar primero, con las filas que siguen apagadas.
    pub(crate) fn surface_window(&self, cols: usize) -> (usize, usize) {
        let (bank, col) = self.gui.surface_at;
        (bank.min(self.song.banks.saturating_sub(1)), col.min(PATTERNS.saturating_sub(cols)))
    }

    /// Pide pasar a un pattern (banco × 16 + número): ya mismo si está
    /// detenido; si suena, según la regla de cambio del que suena.
    pub fn select_pattern(&mut self, id: usize) {
        let id = id.min(MAX_PATTERNS - 1);
        self.ensure_fx(self.song.part_of(id));
        self.send(Cmd::SelectPattern { pattern: id });
        self.target = Target::Part;
    }

    /// Corta el sample que suena en la pista de audio `track`.
    pub fn stop_track(&mut self, track: usize) {
        if track < TRACKS {
            self.send(Cmd::StopTrack { track });
        }
    }

    /// La pista vuelve a como viene de fábrica en el pattern actual y su part:
    /// sin sample (las de audio), sin trigs, con los parámetros, efectos,
    /// arpegio y LFO dibujado iniciales y sin locks en las scenes. Se deshace
    /// con el deshacer general.
    pub fn reset_track(&mut self, track: usize) {
        let (id, part) = (self.pattern_index(), self.part_index());
        // Lo que suena se corta: el sample, o la nota de una pista MIDI.
        self.stop_track(track);
        if track >= TRACKS {
            self.send(Cmd::Mute { track, on: true });
            let on = self.silenced(track);
            self.send(Cmd::Mute { track, on });
        }
        let fresh = self.song.default_part.tracks[track];
        let p = self.part_mut(part);
        p.tracks[track] = fresh;
        for scene in p.scenes.iter_mut() {
            scene[track] = EMPTY_LOCKS;
        }
        let data = Some(Box::new(*self.song.part(part)));
        self.send(Cmd::Part { part, data });
        self.send(Cmd::PartFx { part, fx: None });
        self.fx_ready[part] = false;
        self.ensure_fx(part);
        self.pat_mut(id).tracks[track] = TrackSeq::default();
        self.send_pattern(id);
        if self.track == track {
            self.target = Target::Part;
        }
    }

    /// La pista `track` deja su sample: su slot queda libre (el sample sigue
    /// en el pool, por si otra pista lo usa).
    pub fn free_sample(&mut self, track: usize) {
        if track < TRACKS {
            self.stop_track(track);
            let part = self.part_index();
            self.set_part_param(part, track, Param::Smpl, NO_SAMPLE);
        }
    }

    /// Borra todos los trigs de la pista en el pattern actual (su largo y
    /// su velocidad quedan).
    pub fn clear_trigs(&mut self, track: usize) {
        let id = self.pattern_index();
        if self.pat().tracks[track].trigs.iter().all(|t| *t == Trig::default()) {
            return;
        }
        for trig in self.pat_mut(id).tracks[track].trigs.iter_mut() {
            *trig = Trig::default();
        }
        self.send_pattern(id);
    }

    /// Por qué no se puede grabar en la pista (la clave del mensaje), o
    /// `None` si se puede. Una pista de audio graba sólo con el slot libre;
    /// una MIDI, sólo sin trigs: nunca se graba encima de lo que hay. La
    /// excepción es una toma recién grabada y sin guardar: se puede repetir.
    pub(crate) fn rec_blocked(&self, track: usize) -> Option<&'static str> {
        if self.take.is_some() {
            return Some("tt.rec_busy");
        }
        if is_midi(track) {
            if self.pat().tracks[track].trigs.iter().any(|t| t.on) {
                return Some("tt.rec_has_trigs");
            }
            (self.track_inputs(track).0 == 0).then_some("tt.rec_no_midi_in")
        } else if self.track_slot(track).is_some_and(|slot| !self.pool[slot].fresh.get()) {
            Some("tt.rec_has_sample")
        } else if self.track_inputs(track).0 == 0 {
            Some("tt.rec_no_input")
        } else if self.track_slot(track).is_none() && self.pool.len() >= NO_SAMPLE as usize {
            Some("tt.rec_pool_full")
        } else {
            None
        }
    }

    /// La pista se puede grabar por lo que tiene adentro (el botón se ve
    /// habilitado), falte o no elegirle la entrada.
    pub(crate) fn rec_open(&self, track: usize) -> bool {
        !matches!(self.rec_blocked(track), Some("tt.rec_has_trigs" | "tt.rec_has_sample" | "tt.rec_busy"))
    }

    /// Dónde se guarda una toma nueva de la pista: `samples/` del proyecto
    /// o, sin proyecto, la carpeta de grabaciones del usuario.
    fn take_path(&self, track: usize) -> PathBuf {
        let dir = match &self.base_dir {
            Some(dir) => dir.join("samples"),
            None => std::env::var_os("HOME").map_or_else(std::env::temp_dir, PathBuf::from).join(".telesintesis").join("recordings"),
        };
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let name = format!("rec-{}-{stamp}", track_label(track).to_lowercase());
        (0..).map(|n| dir.join(if n == 0 { format!("{name}.wav") } else { format!("{name}-{n}.wav") })).find(|p| !p.exists()).expect("algún nombre libre")
    }

    /// Empieza una toma en la pista. `false` = no se puede (el mensaje dice por qué).
    pub fn rec_start(&mut self, track: usize) -> bool {
        if let Some(why) = self.rec_blocked(track) {
            self.message = format!("{} · {}", track_label(track), tele_ui::i18n::t(why));
            return false;
        }
        let quant = self.rec_quant[track];
        let ins = self.track_inputs(track);
        let before = self.shared.rec_takes.load(Ordering::Relaxed);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (tape, rx) = if is_midi(track) {
            (None, None)
        } else {
            let channels = if ins.1 > 0 { 2 } else { 1 };
            let rate = self.audio_rate();
            let (push, pop) = rtrb::RingBuffer::new(TAPE_ROOM);
            let (done, rx) = std::sync::mpsc::channel();
            let (shared, path, cancel) = (Arc::clone(&self.shared), self.take_path(track), Arc::clone(&cancel));
            std::thread::spawn(move || run_tape(pop, shared, before, cancel, channels, rate, path, done));
            (Some(Box::new(push)), Some(rx))
        };
        self.shared.rec_count.store(0, Ordering::Relaxed);
        self.shared.rec_lost.store(0, Ordering::Relaxed);
        self.send(Cmd::Rec { track, quant, ins, tape });
        let hold = quant == QUANT_DIRECT || !self.host_playing;
        self.take = Some(TakeUi { track, part: self.part_index(), pattern: self.pattern_index(), quant, tempo: self.host_tempo, hold, since: Instant::now(), before, stopping: None, tape: rx, cancel });
        self.message.clear();
        true
    }

    /// Pide terminar la toma: ya, o en la próxima marca de su espera.
    pub fn rec_stop(&mut self) {
        if let Some(take) = self.take.as_mut()
            && take.stopping.is_none()
        {
            take.stopping = Some(Instant::now());
            self.send(Cmd::RecStop);
        }
    }

    /// Frecuencia de muestreo del motor (48 kHz si todavía no arrancó).
    pub(crate) fn audio_rate(&self) -> f32 {
        self.audio.map_or(48_000.0, |a| a.0)
    }

    /// Cómo va la toma: `REC_*` (armada mientras el motor no contestó).
    pub(crate) fn rec_stage(&self) -> u8 {
        match &self.take {
            None => crate::REC_IDLE,
            Some(_) => match self.shared.rec.load(Ordering::Relaxed) {
                crate::REC_IDLE => crate::REC_ARMED,
                stage => stage,
            },
        }
    }

    /// Una nota que entró durante la toma MIDI: enciende el trig de su paso
    /// con esa nota y su velocity; si el paso ya tenía una, se suma al acorde.
    fn record_note(&mut self, track: usize, step: usize, note: u8, vel: u8) {
        let Some(id) = self.take.as_ref().filter(|t| t.track == track).map(|t| t.pattern) else { return };
        if !(TRACKS..ALL_TRACKS).contains(&track) || step >= STEPS {
            return;
        }
        let trig = &mut self.pat_mut(id).tracks[track].trigs[step];
        if !trig.on || trig.locks[Param::Note as usize] == NO_LOCK {
            trig.on = true;
            trig.locks[Param::Note as usize] = note;
            trig.locks[Param::Vel as usize] = vel.max(1);
            // Sólo lo que se tocó: sin las otras notas que tenga la part.
            for p in [Param::Not2, Param::Not3, Param::Not4] {
                trig.locks[p as usize] = 64;
            }
        } else {
            let offset = note as i32 - trig.locks[Param::Note as usize] as i32 + 64;
            let taken = [Param::Not2, Param::Not3, Param::Not4].iter().any(|&p| trig.locks[p as usize] as i32 == offset);
            let free = [Param::Not2, Param::Not3, Param::Not4].into_iter().find(|&p| matches!(trig.locks[p as usize], 64 | NO_LOCK));
            if let (false, false, Some(p), true) = (offset == 64, taken, free, (0..=127).contains(&offset)) {
                trig.locks[p as usize] = offset as u8;
            }
        }
        self.send_trig(id, track, step);
    }

    /// Y cuánto duró: el largo del trig es el de su nota más larga.
    fn record_len(&mut self, track: usize, step: usize, ticks: u8) {
        let Some(id) = self.take.as_ref().filter(|t| t.track == track).map(|t| t.pattern) else { return };
        if !(TRACKS..ALL_TRACKS).contains(&track) || step >= STEPS {
            return;
        }
        let trig = &mut self.pat_mut(id).tracks[track].trigs[step];
        if !trig.on {
            return;
        }
        let now = trig.locks[Param::MLen as usize];
        if now == NO_LOCK || now < ticks {
            trig.locks[Param::MLen as usize] = ticks;
            self.send_trig(id, track, step);
        }
    }

    /// La toma sin guardar del slot deja su lugar a otra: su archivo (y su
    /// acompañante) se borran, y el slot pasa a tener el sample nuevo, sin
    /// slices ni tempo.
    fn replace_take(&mut self, slot: usize, source: String, sample: Sample) -> usize {
        let old = PathBuf::from(&self.pool[slot].source);
        if old != Path::new(&source) {
            let _ = std::fs::remove_file(slices::sidecar_path(&old));
            let _ = std::fs::remove_file(&old);
        }
        let sample = Arc::new(sample);
        // El anterior se conserva: el hilo de audio nunca suelta el último.
        let before = std::mem::replace(&mut self.pool[slot], PoolEntry { source, sample: Arc::clone(&sample), slices: Vec::new(), tempo: None, quant: QUANT_DIRECT, whole_loop: None, fresh: Default::default(), hits: None, onsets: None });
        self.retired.push(before.sample);
        self.drop_stretched();
        self.send(Cmd::Pool { slot, sample: Some(sample) });
        self.send_slices(slot);
        self.send(Cmd::SampleTempo { slot, bpm: self.sample_bpm(slot) });
        self.send(Cmd::SampleQuant { slot, quant: QUANT_DIRECT });
        slot
    }

    /// Un nombre libre para proponer al guardar la toma del slot: «t1-take-01».
    pub(crate) fn take_name_idea(&self, slot: usize) -> String {
        let dir = Path::new(&self.pool[slot].source).parent().map(Path::to_path_buf).unwrap_or_default();
        let track = (0..TRACKS).find(|&t| self.track_slot(t) == Some(slot)).unwrap_or(self.track.min(TRACKS - 1));
        let label = track_label(track).to_lowercase();
        (1..).map(|n| format!("{label}-take-{n:02}")).find(|name| !dir.join(format!("{name}.wav")).exists()).expect("algún nombre libre")
    }

    /// Guarda con nombre la toma sin guardar del slot: su archivo pasa a
    /// llamarse `<nombre>.wav` (en la misma carpeta) y ya es un sample como
    /// cualquiera. No pisa un archivo que exista.
    pub fn save_take(&mut self, slot: usize, name: &str) -> Result<(), String> {
        use tele_ui::i18n::t;
        let Some(entry) = self.pool.get(slot).filter(|e| e.fresh.get()) else { return Ok(()) };
        let name = name.trim().trim_end_matches(".wav").trim();
        if name.is_empty() || name.contains(['/', '\\', ':']) || name.starts_with('.') {
            return Err(t("tt.take_bad_name").into());
        }
        let from = PathBuf::from(&entry.source);
        let to = from.with_file_name(format!("{name}.wav"));
        if to != from {
            if to.exists() {
                return Err(format!("{name}.wav · {}", t("tt.take_exists")));
            }
            std::fs::rename(&from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
            // Su acompañante (slices, tempo, espera) viaja con él.
            let _ = std::fs::rename(slices::sidecar_path(&from), slices::sidecar_path(&to));
        }
        // El sample lleva el nombre nuevo; el anterior se conserva para que
        // el hilo de audio nunca suelte el último.
        let old = Arc::clone(&self.pool[slot].sample);
        let sample = Arc::new(Sample { name: name.to_string(), sample_rate: old.sample_rate, left: old.left.clone(), right: old.right.clone(), disk: None });
        self.retired.push(old);
        let e = &mut self.pool[slot];
        (e.source, e.sample) = (to.to_string_lossy().into_owned(), Arc::clone(&sample));
        e.fresh.set(false);
        self.drop_stretched();
        self.send(Cmd::Pool { slot, sample: Some(sample) });
        self.message = format!("{name}.wav · {}", t("tt.take_saved"));
        Ok(())
    }

    /// En cada cuadro: si la toma terminó, lo grabado queda en la pista.
    fn take_housekeeping(&mut self) {
        let Some(take) = self.take.as_mut() else { return };
        let finished = self.shared.rec_takes.load(Ordering::Relaxed) != take.before;
        // El motor no contestó (no hay audio andando): se abandona.
        if !finished && take.stopping.is_some_and(|at| at.elapsed() > TAKE_PATIENCE) {
            take.cancel.store(true, Ordering::Relaxed);
            let track = take.track;
            self.take = None;
            self.message = format!("{} · {}", track_label(track), tele_ui::i18n::t("tt.rec_lost"));
            return;
        }
        if !finished {
            return;
        }
        let (track, part, quant, tempo) = (take.track, take.part, take.quant, take.tempo);
        let Some(tape) = take.tape.as_ref() else {
            // MIDI: las notas ya fueron llegando.
            let notes = self.shared.rec_count.load(Ordering::Relaxed);
            self.take = None;
            self.message = format!("{} · {notes} {}", track_label(track), tele_ui::i18n::t("tt.rec_notes"));
            return;
        };
        match tape.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.take = None,
            Ok(Err(why)) => {
                self.take = None;
                self.message = if why.is_empty() { format!("{} · {}", track_label(track), tele_ui::i18n::t("tt.rec_empty")) } else { why };
            }
            Ok(Ok((path, sample))) => {
                self.take = None;
                let secs = sample.len() as f32 / sample.sample_rate.max(1.0);
                // Si la pista tenía una toma sin guardar, la nueva ocupa su
                // lugar (y el archivo de la anterior se va).
                let retake = self.song.part(part).tracks[track].params[Param::Smpl as usize] as usize;
                let placed = if self.pool.get(retake).is_some_and(|e| e.fresh.get()) {
                    Ok(self.replace_take(retake, path.to_string_lossy().into_owned(), sample))
                } else {
                    self.add_to_pool(path.to_string_lossy(), sample)
                };
                match placed {
                    Ok(slot) => {
                        self.pool[slot].fresh.set(true);
                        // Su tempo es el del proyecto mientras se grabó.
                        self.set_sample_tempo(slot, Some(tempo as f32));
                        self.set_part_param(part, track, Param::Smpl, slot as u8);
                        // El sample hereda la espera con que se grabó.
                        if quant != QUANT_DIRECT {
                            self.set_sample_quant(slot, quant);
                        }
                        let lost = self.shared.rec_lost.load(Ordering::Relaxed);
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        self.message = format!("{} · {name} · {secs:.2} s{}", track_label(track), if lost > 0 { format!(" · {}", tele_ui::i18n::t("tt.rec_gaps")) } else { String::new() });
                    }
                    Err(e) => self.message = e,
                }
            }
        }
    }

    /// El transporte de la máquina: detiene su secuenciador, o lo arranca en
    /// el próximo compás del host.
    pub(crate) fn run(&mut self, on: bool) {
        self.send(Cmd::Run(on));
    }

    /// El pattern que suena vuelve a empezar ahora (si el transporte anda).
    pub fn retrigger(&mut self) {
        self.send(Cmd::Retrigger);
    }

    /// Cuándo cambia un pattern (`CHANGE_*`) y cómo arranca el siguiente (`START_*`).
    pub fn set_change_rule(&mut self, id: usize, change: u8, start: u8) {
        let p = self.pat_mut(id);
        (p.change, p.start) = (change.min(CHANGE_JUMP), start.min(START_KEEP));
        self.send_meta(id);
    }

    /// Cuánto espera RETRIG en el pattern `id` (`QUANT_*`).
    pub fn set_retrig_quant(&mut self, id: usize, quant: u8) {
        self.pat_mut(id).retrig_quant = quant.min(QUANT_COUNT as u8 - 1);
        self.send_meta(id);
    }

    /// Cadena de patterns con sus repeticiones.
    pub fn set_chain(&mut self, chain: &[(usize, u8)], on: bool) {
        self.song.chain = chain.iter().take(CHAIN_MAX).map(|&(id, n)| (id.min(MAX_PATTERNS - 1) as u16, n.max(1))).collect();
        self.song.chain_on = on && !self.song.chain.is_empty();
        self.send_chain();
    }

    /// Slices del sample de un slot, como fracciones (inicio, fin).
    pub fn set_slices(&mut self, slot: usize, slices: Vec<Slice>) {
        if let Some(e) = self.pool.get_mut(slot) {
            e.slices = slices::tidy(slices);
            let had_hits = e.hits.is_some();
            self.send_slices(slot);
            self.save_sidecar(slot);
            // Los slices son los golpes del modo BEAT: se rehacen.
            if had_hits {
                self.send_hits(slot);
            }
        }
    }

    /// Tempo original del sample: el que definió el usuario o, si no, el que
    /// se adivina por su duración.
    pub fn sample_bpm(&self, slot: usize) -> f32 {
        match self.pool.get(slot) {
            Some(e) => e.tempo.unwrap_or_else(|| crate::stretch::guess_tempo(e.sample.len() as f32 / e.sample.sample_rate.max(1.0))),
            None => 120.0,
        }
    }

    /// Cuánto espera el sample de un slot, disparado a mano, antes de sonar.
    pub fn set_sample_quant(&mut self, slot: usize, quant: u8) {
        let Some(e) = self.pool.get_mut(slot) else { return };
        e.quant = quant.min(QUANT_COUNT as u8 - 1);
        let quant = e.quant;
        self.send(Cmd::SampleQuant { slot, quant });
        self.save_sidecar(slot);
    }

    /// Define el tempo del sample (`None` = volver a adivinarlo). Se guarda al
    /// lado del audio.
    pub fn set_sample_tempo(&mut self, slot: usize, bpm: Option<f32>) {
        let Some(e) = self.pool.get_mut(slot) else { return };
        e.tempo = bpm.map(|b| (b.clamp(20.0, 400.0) * 10.0).round() / 10.0);
        self.send(Cmd::SampleTempo { slot, bpm: self.sample_bpm(slot) });
        self.save_sidecar(slot);
    }

    /// Versión estirada que necesita una pista en modo TSTR con sus
    /// parámetros de base (`None` si no hace falta ninguna).
    pub(crate) fn stretch_key(&self, track: usize) -> Option<crate::stretch::Key> {
        let params = &self.part().tracks[track].params;
        let slot = self.track_slot(track)?;
        let rate = (params[Param::Rate as usize] as f32 - 64.0) / 64.0;
        if params[Param::Mode as usize] != MODE_COMPLEX || rate == 0.0 {
            return None;
        }
        let (_, key) = crate::stretch::ratio(self.host_tempo, self.sample_bpm(slot), rate);
        let semis = params[Param::Ptch as usize] as i8 - 64;
        (key != 1000 || semis != 0).then_some((slot, key, semis))
    }

    fn want_stretch(&mut self, key: crate::stretch::Key) {
        if let Some(e) = self.pool.get(key.0) {
            // Las de un archivo de audio quedan guardadas a su lado.
            let audio = (!e.source.starts_with("builtin:")).then(|| Path::new(&e.source));
            self.stretch.request(key, &e.sample, audio);
        }
    }

    /// Lo que piden las pistas y el hilo de audio se encarga; lo que terminó
    /// de hacerse se le pasa al hilo de audio.
    /// Las pistas en CPLX necesitan una sesión por voz: se arman acá (reservan
    /// unos 10 MB cada una) y se mandan al hilo de audio.
    fn complex_housekeeping(&mut self) {
        let Some((out_rate, _)) = self.audio else { return };
        for track in 0..TRACKS {
            let want = (self.part().tracks[track].params[Param::Mode as usize] == MODE_COMPLEX)
                .then(|| self.track_slot(track).map(|s| self.pool[s].sample.sample_rate.round() as u32))
                .flatten()
                .unwrap_or(0);
            if want == 0 || self.cplx_for[track] == want {
                continue;
            }
            self.cplx_for[track] = want;
            for voice in 0..3 {
                match tele_dsp::Cplx::new(want, out_rate.round() as u32) {
                    Some(session) => self.send(Cmd::Complex { track, voice, session: Box::new(session) }),
                    None => break,
                }
            }
        }
    }

    fn stretch_housekeeping(&mut self) {
        for d in self.stretch.finished() {
            let Some(result) = d.result else { continue };
            // El slot cambió de sample mientras tanto: ya no sirve.
            if !self.pool.get(d.key.0).is_some_and(|e| Arc::ptr_eq(&e.sample, &d.source)) {
                continue;
            }
            let sample = Arc::new(result);
            let (index, old) = self.stretch.install(d.key, Arc::clone(&sample));
            self.graveyard.extend(old.map(|s| (Instant::now() + Duration::from_secs(600), s)));
            let entry = crate::Stretched { slot: d.key.0 as u8, ratio: d.key.1, semis: d.key.2, sample };
            self.send(Cmd::Stretched { index, entry: Some(entry) });
        }
        for track in 0..TRACKS {
            if let Some(key) = self.stretch_key(track) {
                self.want_stretch(key);
            }
            // Las pistas en modo BEAT necesitan los golpes de su sample.
            if self.part().tracks[track].params[Param::Mode as usize] == MODE_BEAT
                && let Some(slot) = self.track_slot(track)
                && self.pool[slot].hits.is_none()
            {
                self.send_hits(slot);
            }
        }
    }

    /// Calcula los golpes del sample y se los manda al hilo de audio: los
    /// que se detectan en el audio más los inicios de sus slices.
    fn send_hits(&mut self, slot: usize) {
        let Some(e) = self.pool.get_mut(slot) else { return };
        // Los golpes del audio y, además, los inicios de los slices: un slice
        // largo (de varios compases) no tiene un golpe en cada borde, y sin los
        // del audio el estirado no tendría a dónde saltar.
        let min = 0.02 * e.sample.sample_rate / e.sample.len().max(1) as f32;
        let edges: Vec<f32> = e.slices.iter().map(|s| s.0).collect();
        let audio = e.onsets.get_or_insert_with(|| Arc::new(slices::onsets(&e.sample.left_all(), e.sample.sample_rate, 5)));
        let mut starts = audio.to_vec();
        // Un golpe a menos de 20 ms de un borde de slice es el borde, que es más exacto.
        starts.retain(|h| edges.iter().all(|&b| (h - b).abs() >= min));
        starts.extend(edges);
        starts.sort_by(f32::total_cmp);
        let hits = Arc::new(starts);
        // La tabla anterior queda viva un rato: una voz puede estar usándola.
        if let Some(old) = e.hits.replace(Arc::clone(&hits)) {
            self.old_hits.push((Instant::now(), old));
        }
        self.send(Cmd::Hits { slot, hits: Some(hits) });
    }

    /// Saca del caché (y del hilo de audio) todas las versiones estiradas.
    fn drop_stretched(&mut self) {
        for (index, old) in self.stretch.drop_slot(None) {
            self.graveyard.push((Instant::now() + Duration::from_secs(600), old));
            self.send(Cmd::Stretched { index, entry: None });
        }
    }

    pub fn slices(&self, slot: usize) -> &[Slice] {
        self.pool.get(slot).map_or(&[], |e| &e.slices)
    }

    /// Proyecto de demo: kit sintetizado y un beat.
    pub fn demo(&mut self) {
        for (t, name) in builtin::NAMES.iter().enumerate() {
            if let Some(s) = builtin::by_name(name)
                && let Ok(slot) = self.add_to_pool(format!("builtin:{name}"), s)
            {
                self.assign(t, slot);
            }
        }
        for s in [0, 4, 8, 12] {
            self.set_trig(0, s, true);
        }
        for s in [4, 12] {
            self.set_trig(1, s, true);
        }
        for s in (2..16).step_by(4) {
            self.set_trig(2, s, true);
        }
    }

    // ---------- estado derivado ----------

    pub(crate) fn pattern_index(&self) -> usize {
        self.shared.pattern.load(Ordering::Relaxed).clamp(0, MAX_PATTERNS as i32 - 1) as usize
    }

    /// Part (global: banco × 4 + part) del pattern actual.
    pub(crate) fn part_index(&self) -> usize {
        self.song.part_of(self.pattern_index())
    }

    /// El pattern actual.
    pub(crate) fn pat(&self) -> &Pattern {
        self.song.pat(self.pattern_index())
    }

    /// La part actual.
    pub(crate) fn part(&self) -> &Part {
        self.song.part(self.part_index())
    }

    /// Un pattern para escribir: si estaba vacío lo crea, acá y en el RT.
    pub(crate) fn pat_mut(&mut self, id: usize) -> &mut Pattern {
        if self.song.patterns[id].is_none() {
            self.song.patterns[id] = Some(Arc::default());
            self.send(Cmd::Pattern { id, pattern: Some(Box::default()) });
        }
        // Si la historia de deshacer guarda este pattern, se copia antes de tocarlo.
        Arc::make_mut(self.song.patterns[id].as_mut().expect("recién creado"))
    }

    /// Una part para escribir: si era la de fábrica la crea, acá y en el RT.
    pub(crate) fn part_mut(&mut self, part: usize) -> &mut Part {
        if self.song.parts[part].is_none() {
            let data = Box::new(self.song.default_part);
            self.song.parts[part] = Some(Arc::new(*data));
            self.send(Cmd::Part { part, data: Some(data) });
        }
        Arc::make_mut(self.song.parts[part].as_mut().expect("recién creada"))
    }

    /// Slot del pool que usa la pista en la part actual.
    pub(crate) fn track_slot(&self, track: usize) -> Option<usize> {
        let slot = self.part().tracks[track].params[Param::Smpl as usize] as usize;
        (!is_midi(track) && slot < self.pool.len()).then_some(slot)
    }

    pub(crate) fn pages(&self) -> &'static [Page] {
        pages(self.track)
    }

    pub(crate) fn current_param(&self) -> Param {
        let params = self.visible_params();
        // Un slot vacío no tiene parámetros: se apunta al primero del slot (no hace nada).
        params.get(self.param.min(params.len().saturating_sub(1))).copied().unwrap_or(self.pages()[self.page].1[0])
    }

    /// Primera pista del grupo visible (0 = audio, 8 = MIDI).
    fn group(&self) -> usize {
        if is_midi(self.track) { TRACKS } else { 0 }
    }

    /// El slice que muestra la pista de audio `t`: el que suena o, si no
    /// suena ninguno, el de su SLIC (desde 1; 0 = el sample entero).
    pub(crate) fn shown_slice(&self, t: usize) -> usize {
        match self.shared.playing_slice[t].load(Ordering::Relaxed) {
            0 if self.playing_at(t).is_some() => 0,
            0 => self.part().tracks[t].params[Param::Slic as usize] as usize,
            n => n as usize,
        }
    }

    /// RETRIG está esperando su marca.
    pub(crate) fn retrig_pending(&self) -> bool {
        self.shared.retrig_pending.load(Ordering::Relaxed)
    }

    /// La pista de audio `t` tiene un slice tocado a mano esperando su QUANT.
    pub(crate) fn track_waiting(&self, t: usize) -> bool {
        t < TRACKS && self.shared.waiting.load(Ordering::Relaxed) & (1 << t) != 0
    }

    /// Cuánto lleva el pattern que suena de su largo (0..1), o `None` detenido.
    pub(crate) fn pattern_progress(&self) -> Option<f32> {
        let bits = self.shared.pattern_at.load(Ordering::Relaxed);
        (bits != crate::NOT_PLAYING).then(|| f32::from_bits(bits))
    }

    pub(crate) fn xfade(&self) -> u8 {
        self.shared.xfade.load(Ordering::Relaxed)
    }

    // ---------- edición ----------

    pub(crate) fn send_trig(&mut self, pattern: usize, track: usize, step: usize) {
        let trig = self.song.pat(pattern).tracks[track].trigs[step];
        self.send(Cmd::Trig { pattern, track, step, trig });
    }

    pub(crate) fn send_meta(&mut self, pattern: usize) {
        let p = self.song.pat(pattern);
        let cmd = Cmd::PatternMeta {
            pattern,
            part: p.part,
            length: p.length,
            speed: p.speed,
            per_track: p.per_track,
            change: p.change,
            start: p.start,
            retrig_quant: p.retrig_quant,
        };
        self.send(cmd);
    }

    /// Manda el pattern entero al RT (después de pegar o borrar).
    pub(crate) fn send_pattern(&mut self, id: usize) {
        let pattern = self.song.patterns[id].as_deref().map(|p| Box::new(p.clone()));
        self.send(Cmd::Pattern { id, pattern });
    }

    pub(crate) fn send_chain(&mut self) {
        let mut entries = [(0u16, 1u8); CHAIN_MAX];
        for (slot, &e) in entries.iter_mut().zip(&self.song.chain) {
            *slot = e;
        }
        let ids: Vec<usize> = self.song.chain.iter().map(|e| e.0 as usize).collect();
        for id in ids {
            self.ensure_fx(self.song.part_of(id));
        }
        let (len, on) = (self.song.chain.len().min(CHAIN_MAX) as u8, self.song.chain_on);
        self.send(Cmd::Chain { entries, len, on });
    }

    /// Los slices del slot como los usa el hilo de audio: bordes y puntos
    /// de loop, en fracciones del sample.
    pub(crate) fn slice_table(&self, slot: usize) -> SliceTable {
        let mut table = SliceTable::default();
        if let Some(e) = self.pool.get(slot) {
            table.count = e.slices.len().min(MAX_SLICES) as u8;
            for (i, s) in e.slices.iter().take(MAX_SLICES).enumerate() {
                table.slices[i] = (s.0, s.1);
                table.loops[i] = slices::loop_start(s).unwrap_or(-1.0);
            }
            // El del sample entero vale mientras no tenga slices.
            table.whole = e.whole_loop.filter(|_| e.slices.is_empty()).unwrap_or(-1.0);
        }
        table
    }

    fn send_slices(&mut self, slot: usize) {
        let table = Box::new(self.slice_table(slot));
        self.send(Cmd::Slices { slot, table });
    }

    /// Pone (o quita, con `None`) el punto de loop del slice `i` del slot, o
    /// de todos con `i = None`: una fracción 0..1 del slice, desde su inicio.
    pub fn set_slice_loop(&mut self, slot: usize, i: Option<usize>, at: Option<f32>) {
        let mut all = self.slices(slot).to_vec();
        for (n, s) in all.iter_mut().enumerate() {
            if i.is_none_or(|i| i == n) {
                s.2 = at;
            }
        }
        self.set_slices(slot, all);
    }

    /// El punto de loop del sample entero (fracción 0..1; `None` lo quita):
    /// el que vale cuando el sample no tiene slices.
    pub fn set_whole_loop(&mut self, slot: usize, at: Option<f32>) {
        let Some(e) = self.pool.get_mut(slot) else { return };
        e.whole_loop = at.filter(|l| l.is_finite()).map(|l| l.clamp(0.0, slices::LOOP_LAST));
        self.send_slices(slot);
        self.save_sidecar(slot);
    }

    /// Guarda los slices del slot al lado de su archivo de audio.
    pub(crate) fn save_sidecar(&mut self, slot: usize) {
        let Some(e) = self.pool.get(slot) else { return };
        if e.source.starts_with("builtin:") {
            return;
        }
        if let Err(err) = slices::save_sidecar(Path::new(&e.source), e.sample.len(), &e.slices, e.tempo, e.quant, e.whole_loop) {
            self.message = format!("{}: {err}", slices::sidecar_path(Path::new(&e.source)).display());
        }
    }

    /// Cambia los slices sin guardar todavía (mientras se arrastra).
    /// Hace sonar la pista de audio `track` ya mismo, con el slice dado
    /// (1.., 0 = el sample entero). Con un paso sostenido en esa pista suena
    /// con los p-locks del paso.
    pub fn fire_slice(&mut self, track: usize, slice: u8) {
        let mut locks = match self.target {
            Target::Step(s) if track == self.track => self.pat().tracks[track].trigs[s].locks,
            _ => [NO_LOCK; PARAMS],
        };
        locks[Param::Slic as usize] = slice;
        self.send(Cmd::Fire { track, locks });
    }

    /// Como `fire_slice`, pero la voz arranca en `from` (0..1 del sample).
    pub fn fire_slice_from(&mut self, track: usize, slice: u8, from: f32) {
        let mut locks = match self.target {
            Target::Step(s) if track == self.track => self.pat().tracks[track].trigs[s].locks,
            _ => [NO_LOCK; PARAMS],
        };
        locks[Param::Slic as usize] = slice;
        self.send(Cmd::FireFrom { track, locks, from });
    }

    /// Toca (o suelta, con `None`) una nota en la pista MIDI `midi_track`
    /// (0..8). Suena como un trig que tuviera esa NOTE: con su canal y
    /// velocity, las otras notas del acorde y el arpegio, si está encendido.
    /// Con un paso sostenido en esa pista, con los p-locks del paso.
    pub fn play_note(&mut self, midi_track: usize, note: Option<u8>) {
        let track = TRACKS + midi_track;
        let mut locks = match self.target {
            Target::Step(s) if track == self.track => self.pat().tracks[track].trigs[s].locks,
            _ => EMPTY_LOCKS,
        };
        if let Some(note) = note {
            locks[Param::Note as usize] = note;
        }
        self.send(Cmd::Play { track: midi_track, on: note.is_some(), locks });
    }

    // ---------- secuencia del arpegiador ----------

    /// La página del arpegiador de una pista MIDI está a la vista.
    pub(crate) fn arp_page(&self) -> bool {
        is_midi(self.track) && self.page == ARP_PAGE
    }

    /// Carga la secuencia del arpegiador de una pista MIDI (9..16 → 8..15)
    /// en la part del pattern actual: lo que corre la nota cada paso, en
    /// semitonos; `None` apaga el paso. Los pasos que no se nombran quedan
    /// como de fábrica.
    pub fn set_arp_sequence(&mut self, track: usize, steps: &[Option<i8>]) {
        self.edit_arp(track, |t| {
            (t.arp, t.arp_off) = ([0; ARP_STEPS], 0);
            for (i, step) in steps.iter().take(ARP_STEPS).enumerate() {
                match step {
                    Some(offset) => t.arp[i] = (*offset).clamp(-ARP_OFFSET, ARP_OFFSET),
                    None => t.arp_off |= 1 << i,
                }
            }
        });
    }

    /// Cambia la secuencia del arpegiador de una pista MIDI (en la part
    /// actual) y la manda al hilo de audio.
    fn edit_arp(&mut self, track: usize, change: impl FnOnce(&mut PartTrack)) {
        let part = self.part_index();
        if !is_midi(track) || track >= ALL_TRACKS {
            return;
        }
        let before = self.song.part(part).tracks[track];
        let mut after = before;
        change(&mut after);
        if (after.arp, after.arp_off) != (before.arp, before.arp_off) {
            self.part_mut(part).tracks[track] = after;
            self.send(Cmd::Arp { part, track, steps: after.arp, off: after.arp_off });
        }
    }

    /// Carga la onda dibujada de una pista (0..16) en la part del pattern
    /// actual: el valor de cada paso (-127..127) y, en `interp`, un bit por
    /// cada paso que va en rampa hacia el siguiente.
    pub fn set_lfo_design(&mut self, track: usize, steps: &[i8], interp: u16) {
        self.edit_design(track, |t| {
            (t.design, t.design_interp) = ([0; LFO_STEPS], interp);
            for (to, from) in t.design.iter_mut().zip(steps) {
                *to = (*from).max(-127);
            }
        });
    }

    pub(crate) fn edit_design(&mut self, track: usize, change: impl FnOnce(&mut PartTrack)) {
        let part = self.part_index();
        if track >= ALL_TRACKS {
            return;
        }
        let before = self.song.part(part).tracks[track];
        let mut after = before;
        change(&mut after);
        if (after.design, after.design_interp) != (before.design, before.design_interp) {
            self.part_mut(part).tracks[track] = after;
            self.send(Cmd::Design { part, track, steps: after.design, interp: after.design_interp });
        }
    }

    /// La página TRIG (condición y microtiming) está a la vista.
    pub(crate) fn trig_page(&self) -> bool {
        self.pages().get(self.page).is_some_and(|p| p.0 == "TRIG")
    }

    /// Por dónde va la onda del LFO `n` de la pista (0..1, en el recuadro de
    /// la onda ya corrida por PHS), si el transporte está andando.
    pub fn lfo_at(&self, track: usize, n: usize) -> Option<f32> {
        let bits = self.shared.lfo_at.get(track * LFOS + n)?.load(Ordering::Relaxed);
        (bits != crate::NOT_PLAYING).then(|| f32::from_bits(bits))
    }

    /// La página de los LFO está a la vista.
    pub(crate) fn lfo_page(&self) -> bool {
        self.pages().get(self.page).is_some_and(|p| p.0 == "LFO")
    }

    /// Cuánto corre la nota un paso de la secuencia, en semitonos.
    pub(crate) fn set_arp_offset(&mut self, step: usize, offset: i32) {
        let offset = offset.clamp(-(ARP_OFFSET as i32), ARP_OFFSET as i32) as i8;
        self.edit_arp(self.track, |t| t.arp[step.min(ARP_STEPS - 1)] = offset);
    }

    /// Enciende o apaga un paso de la secuencia (apagado, calla).
    pub(crate) fn toggle_arp_step(&mut self, step: usize) {
        self.edit_arp(self.track, |t| t.arp_off ^= 1 << step.min(ARP_STEPS - 1));
    }

    /// Gira la secuencia un paso (dentro de su largo), con sus apagados.
    pub(crate) fn rotate_arp(&mut self, right: bool) {
        let len = self.arp_len();
        self.edit_arp(self.track, |t| {
            let mut off: Vec<bool> = (0..len).map(|i| t.arp_off >> i & 1 != 0).collect();
            if right {
                t.arp[..len].rotate_right(1);
                off.rotate_right(1);
            } else {
                t.arp[..len].rotate_left(1);
                off.rotate_left(1);
            }
            for (i, o) in off.into_iter().enumerate() {
                t.arp_off = t.arp_off & !(1 << i) | (o as u16) << i;
            }
        });
    }

    /// Deja la secuencia como de fábrica: todos los pasos encendidos y en 0.
    pub(crate) fn clear_arp(&mut self) {
        self.edit_arp(self.track, |t| (t.arp, t.arp_off) = ([0; ARP_STEPS], 0));
    }

    /// Pasos que tiene la secuencia del arpegiador de la pista actual.
    pub(crate) fn arp_len(&self) -> usize {
        (self.part().tracks[self.track].params[Param::ArpLen as usize] as usize).clamp(1, ARP_STEPS)
    }

    pub(crate) fn set_slices_live(&mut self, slot: usize, slices: Vec<Slice>) {
        if let Some(e) = self.pool.get_mut(slot) {
            e.slices = slices;
            self.send_slices(slot);
        }
    }

    pub(crate) fn set_part_param(&mut self, part: usize, track: usize, p: Param, value: u8) {
        self.part_mut(part).tracks[track].params[p as usize] = value;
        self.send(Cmd::Param { part, track, param: p as usize, value });
    }

    /// Mueve el parámetro actual en `delta`, donde apunte el target. Si es de
    /// un efecto y está enlazado con otros (los dos tiempos de un delay con
    /// SYNC), los otros lo siguen; al poner el enlace, siguen al primero.
    pub(crate) fn edit(&mut self, p: Param, delta: i32) {
        self.edit_one(p, delta);
        let Some((slot, n)) = p.fx_slot() else { return };
        let Some(entry) = self.fx_entry(slot) else { return };
        let Some(group) = entry.linked(n, |k| self.target_value(Param::fx(slot, k))) else { return };
        let (group, leader) = (group.to_vec(), if group.contains(&n) { n } else { group[0] });
        let value = self.target_value(Param::fx(slot, leader)) as i32;
        for k in group.into_iter().filter(|&k| k != leader) {
            let q = Param::fx(slot, k);
            let current = self.target_value(q) as i32;
            if current != value || self.is_locked(q) != self.is_locked(Param::fx(slot, leader)) {
                self.edit_one(q, value - current);
            }
        }
    }

    fn edit_one(&mut self, p: Param, delta: i32) {
        let (pattern, part, track) = (self.pattern_index(), self.part_index(), self.track);
        let i = p as usize;
        let base = self.song.part(part).tracks[track].params[i];
        match self.target {
            Target::Part => self.set_part_param(part, track, p, p.clamp(base as i32 + delta)),
            Target::Step(step) => {
                let lock = &mut self.pat_mut(pattern).tracks[track].trigs[step].locks[i];
                let cur = if *lock == NO_LOCK { base } else { *lock };
                *lock = p.clamp(cur as i32 + delta);
                self.send_trig(pattern, track, step);
            }
            Target::Scene(scene) => {
                if p == Param::Smpl {
                    self.message = "las scenes no cambian el sample".into();
                    return;
                }
                let lock = &mut self.part_mut(part).scenes[scene][track][i];
                let cur = if *lock == NO_LOCK { base } else { *lock };
                *lock = p.clamp(cur as i32 + delta);
                let locks = self.song.part(part).scenes[scene][track];
                self.send(Cmd::SceneLocks { part, scene, track, locks });
            }
        }
    }

    /// Pone el parámetro en un valor absoluto (controlador MIDI).
    pub(crate) fn set_absolute(&mut self, p: Param, value: u8) {
        let current = self.target_value(p) as i32;
        self.edit(p, p.clamp(value as i32) as i32 - current);
    }

    fn target_lock(&self, p: Param) -> u8 {
        match self.target {
            Target::Part => NO_LOCK,
            Target::Step(s) => self.pat().tracks[self.track].trigs[s].locks[p as usize],
            Target::Scene(scene) => self.part().scenes[scene][self.track][p as usize],
        }
    }

    /// Valor que muestran las perillas para el target actual.
    pub(crate) fn target_value(&self, p: Param) -> u8 {
        match self.target_lock(p) {
            // Sin lock, lo que se oye: el valor de la part llevado por el crossfader
            // hacia las scenes A y B. Al editar una scene se ve el valor de la part.
            NO_LOCK if !matches!(self.target, Target::Scene(_)) => {
                resolve(self.part(), self.track, &EMPTY_LOCKS, self.xfade(), p)
            }
            NO_LOCK => self.part().tracks[self.track].params[p as usize],
            lock => lock,
        }
    }

    pub(crate) fn is_locked(&self, p: Param) -> bool {
        self.target_lock(p) != NO_LOCK
    }

    pub(crate) fn clear_lock(&mut self, all: bool) {
        let (pattern, part, track) = (self.pattern_index(), self.part_index(), self.track);
        let i = self.current_param() as usize;
        match self.target {
            Target::Part => {}
            Target::Step(step) => {
                let locks = &mut self.pat_mut(pattern).tracks[track].trigs[step].locks;
                if all { *locks = EMPTY_LOCKS } else { locks[i] = NO_LOCK }
                self.send_trig(pattern, track, step);
            }
            Target::Scene(scene) => {
                let locks = &mut self.part_mut(part).scenes[scene][track];
                if all { *locks = EMPTY_LOCKS } else { locks[i] = NO_LOCK }
                let locks = *locks;
                self.send(Cmd::SceneLocks { part, scene, track, locks });
            }
        }
    }

    /// Vuelve el parámetro a su valor inicial: en la part, el de fábrica (el
    /// del plugin, en los FX); en un paso o una scene, quita el lock.
    pub(crate) fn reset_param(&mut self, p: Param) {
        if self.target != Target::Part {
            return self.clear_lock(false);
        }
        let (part, track) = (self.part_index(), self.track);
        let value = match p.fx_slot() {
            Some((slot, n)) => match self.catalog.get(self.song.part(part).tracks[track].fx[slot]) {
                Some(entry) => entry.defaults[n],
                None => return,
            },
            // El sample no tiene "inicial": se queda el que está.
            None if p == Param::Smpl => return,
            None => PartTrack::new(track, &FxDefaults::NONE).params[p as usize],
        };
        self.set_part_param(part, track, p, value);
    }

    pub(crate) fn scene_index(&self, b: bool) -> usize {
        let part = self.part();
        (if b { part.scene_b } else { part.scene_a }) as usize
    }

    pub(crate) fn set_xfade(&mut self, v: i32) {
        self.shared.xfade.store(v.clamp(0, 127) as u8, Ordering::Relaxed);
    }

    /// Cambia la forma del crossfade de la part.
    pub(crate) fn set_xfade_curve(&mut self, curve: u8) {
        let part = self.part_index();
        let curve = curve.min(XFADE_CURVES.len() as u8 - 1);
        self.part_mut(part).xfade_curve = curve;
        self.send(Cmd::XfadeCurve { part, curve });
    }

    pub(crate) fn select_scene(&mut self, b: bool, scene: usize) {
        let part = self.part_index();
        let p = self.part_mut(part);
        if b { p.scene_b = scene as u8 } else { p.scene_a = scene as u8 }
        let (a, b) = (p.scene_a, p.scene_b);
        self.send(Cmd::SceneAb { part, a, b });
    }

    /// Part (1..4 del banco) que usa un pattern.
    pub(crate) fn set_pattern_part(&mut self, id: usize, part: usize) {
        self.pat_mut(id).part = part.min(PARTS - 1) as u8;
        self.send_meta(id);
        self.ensure_fx(self.song.part_of(id));
    }

    fn complete_prefix(&mut self, prefix: Prefix, key: &KeyEvent) {
        let KeyCode::Char(c) = key.code else { return };
        let step = STEP_KEYS.iter().position(|&k| k == c);
        let digit = c.to_digit(10).map(|d| d as usize);
        let pattern = self.pattern_index();
        match (prefix, step, digit) {
            (Prefix::Pattern, Some(n), _) => self.select_pattern(pattern / PATTERNS * PATTERNS + n),
            (Prefix::Part, _, Some(d @ 1..=PARTS)) => self.set_pattern_part(pattern, d - 1),
            (Prefix::Length, Some(n), _) => {
                // En la pantalla de texto el largo es de todo el pattern.
                let p = self.pat_mut(pattern);
                (p.per_track, p.length) = (false, n as u16 + 1);
                self.send_meta(pattern);
            }
            (Prefix::SceneA, Some(n), _) => self.select_scene(false, n),
            (Prefix::SceneB, Some(n), _) => self.select_scene(true, n),
            _ => self.message = "prefijo cancelado".into(),
        }
    }

    /// Manda al motor un banco entero: sus patterns y sus parts, con los
    /// efectos de las que estén en uso armados de nuevo.
    pub(crate) fn sync_bank(&mut self, bank: usize) {
        for id in (bank * PATTERNS..).take(PATTERNS) {
            self.send_pattern(id);
        }
        for part in (bank * PARTS..).take(PARTS) {
            let data = self.song.parts[part].as_deref().map(|p| Box::new(*p));
            self.send(Cmd::Part { part, data });
            self.send(Cmd::PartFx { part, fx: None });
            self.fx_ready[part] = false;
        }
        for part in self.parts_in_use() {
            self.ensure_fx(part);
        }
    }

    /// Parts que usa algún pattern con contenido (y la actual).
    fn parts_in_use(&self) -> Vec<usize> {
        let mut parts = vec![self.part_index()];
        for id in 0..MAX_PATTERNS {
            if self.song.patterns[id].is_some() {
                parts.push(self.song.part_of(id));
            }
        }
        parts.sort_unstable();
        parts.dedup();
        parts
    }

    pub(crate) fn sync_all(&mut self) {
        for slot in 0..POOL {
            let sample = self.pool.get(slot).map(|e| Arc::clone(&e.sample));
            self.send(Cmd::Pool { slot, sample });
            self.send_slices(slot);
            self.send(Cmd::SampleTempo { slot, bpm: self.sample_bpm(slot) });
            let quant = self.pool.get(slot).map_or(QUANT_DIRECT, |e| e.quant);
            self.send(Cmd::SampleQuant { slot, quant });
        }
        self.drop_stretched();
        for id in 0..MAX_PATTERNS {
            self.send_pattern(id);
        }
        self.send(Cmd::DefaultPart(Box::new(self.song.default_part)));
        for part in 0..MAX_PARTS {
            let data = self.song.parts[part].as_deref().map(|p| Box::new(*p));
            self.send(Cmd::Part { part, data });
            self.send(Cmd::PartFx { part, fx: None });
        }
        self.fx_ready.fill(false);
        for part in self.parts_in_use() {
            self.ensure_fx(part);
        }
        for track in 0..ALL_TRACKS {
            let on = self.silenced(track);
            self.send(Cmd::Mute { track, on });
        }
        self.send_chain();
    }

    /// Mantenimiento de cada cuadro: libera lo que devolvió el RT y deja
    /// listos los efectos de la part que suena y de la que viene.
    pub(crate) fn housekeeping(&mut self) {
        while let Ok(item) = self.trash.pop() {
            match item {
                Trash::Want { slot, ratio, semis } => self.want_stretch((slot as usize, ratio, semis)),
                Trash::Note { track, step, note, vel } => self.record_note(track as usize, step as usize, note, vel),
                Trash::NoteLen { track, step, ticks, .. } => self.record_len(track as usize, step as usize, ticks),
                _ => {}
            }
        }
        self.take_housekeeping();
        self.ot_poll(false);
        self.stretch_housekeeping();
        self.complex_housekeeping();
        let now = Instant::now();
        self.old_hits.retain(|(when, _)| now.saturating_duration_since(*when) < Duration::from_secs(600));
        self.graveyard.retain(|(when, _)| now.saturating_duration_since(*when) < Duration::from_secs(3));
        self.ensure_fx(self.part_index());
        let queued = self.shared.queued.load(Ordering::Relaxed);
        if queued >= 0 {
            self.ensure_fx(self.song.part_of(queued as usize));
        }
    }

    /// Escucha previa por la salida CUE (`None` = cortar).
    pub(crate) fn audition(&mut self, sample: Option<Arc<Sample>>) {
        self.audition_from(sample, 0.0);
    }

    /// Lo mismo, empezando en una fracción (0..1) del sample.
    pub(crate) fn audition_from(&mut self, sample: Option<Arc<Sample>>, start: f32) {
        if let Some(s) = &sample {
            // El RT nunca debe quedarse con la última referencia.
            self.graveyard.push((Instant::now() + Duration::from_secs(600), Arc::clone(s)));
        }
        self.send(Cmd::Audition(sample, start.clamp(0.0, 0.999)));
    }

    /// Ya no se va a escuchar este sample: se suelta en unos segundos.
    pub(crate) fn release_audition(&mut self) {
        self.send(Cmd::Audition(None, 0.0));
        let now = Instant::now();
        for (when, _) in self.graveyard.iter_mut() {
            *when = (*when).min(now);
        }
    }

    // ---------- dibujo ----------

    pub(crate) fn fmt_value(&self, p: Param, v: u8) -> String {
        match p {
            Param::Smpl if v == NO_SAMPLE => "—".into(),
            Param::InL | Param::InR if v == 0 => "—".into(),
            Param::InMx => format!("{}%", (v as u32 * 100 + 63) / 127),
            Param::Slic if v == 0 => "—".into(),
            Param::Smpl => match self.pool.get(v as usize) {
                Some(e) => format!("{:02} {:.8}", v + 1, e.sample.name),
                None => format!("{:02} —", v + 1),
            },
            Param::Ptch | Param::Rate => format!("{:+}", v as i32 - 64),
            Param::Dir => ["FWD", "REV", "PING"][v.min(2) as usize].into(),
            Param::Loop => LOOP_NAMES[(v as usize).min(2)].into(),
            Param::Len => len_label(v),
            Param::Rel if v >= 127 => "INF".into(),
            Param::AtkShape | Param::DecShape | Param::RelShape => SHAPE_NAMES[(v as usize).min(2)].into(),
            Param::Mode => MODE_NAMES[(v as usize).min(MODE_NAMES.len() - 1)].into(),
            Param::Pan => match v as i32 - 64 {
                0 => "C".into(),
                d if d < 0 => format!("L{}", -d),
                d => format!("R{d}"),
            },
            Param::Hold if v == 127 => "∞".into(),
            Param::Chan | Param::Bank | Param::Prog | Param::Sbnk | Param::Key if v == 0 => "OFF".into(),
            // Como en el OT: bancos y programas de 0 a 127.
            Param::Bank | Param::Prog | Param::Sbnk => (v - 1).to_string(),
            Param::Note => note_name(v),
            Param::MLen if v >= LEN_INF => "∞".into(),
            // En ticks, como en el OT: 6 = un paso (1/16).
            Param::MLen | Param::ArpNlen => format!("{:.2}", v as f32 / 6.0),
            Param::Cond => cond_name(v),
            Param::Cc1N | Param::Cc2N if v == 0 => "OFF".into(),
            _ if p.lfo_field().is_some_and(|(_, f)| f == LFO_DEST) => match lfo_target(self.track, v) {
                None => "—".into(),
                Some(q) => match q.fx_slot() {
                    Some((slot, _)) => format!("F{} {:.5}", slot + 1, self.label(q)),
                    None => self.label(q),
                },
            },
            _ if p.lfo_field().is_some_and(|(_, f)| f == LFO_PHASE) => format!("{}°", v as u32 * 360 / 128),
            _ if p.lfo_field().is_some_and(|(_, f)| f == LFO_WAVE) => LFO_WAVES[(v as usize).min(LFO_WAVES.len() - 1)].into(),
            _ if p.lfo_field().is_some_and(|(_, f)| f == LFO_MULT) => format!("x{}", LFO_MULTS[(v as usize).min(LFO_MULTS.len() - 1)]),
            _ if p.lfo_field().is_some_and(|(_, f)| f == LFO_TRIG) => LFO_TRIGS[(v as usize).min(LFO_TRIGS.len() - 1)].into(),
            Param::Rtrg if v == 0 => "OFF".into(),
            // En pasos: fracciones con nombre, o con decimales.
            Param::Rtim => match v as u32 + 1 {
                n if n % 16 == 0 => format!("{}", n / 16),
                n if 16 % n == 0 => format!("1/{}", 16 / n),
                n => format!("{:.2}", n as f32 / 16.0),
            },
            Param::Micr | Param::Fine if v == 64 => "0".into(),
            Param::Fine => format!("{:+}c", v as i32 - 64),
            Param::Micr => format!("{:+}/24", v as i32 - 64),
            Param::Not2 | Param::Not3 | Param::Not4 if v == 64 => "OFF".into(),
            Param::Not2 | Param::Not3 | Param::Not4 | Param::Tran => format!("{:+}", v as i32 - 64),
            Param::Leg | Param::Arp | Param::Thru => if v == 0 { "OFF" } else { "ON" }.into(),
            Param::ArpMode => ARP_MODES[(v as usize).min(ARP_MODES.len() - 1)].into(),
            // En ticks, como en el OT; con su figura cuando es una.
            Param::ArpSpd => match v {
                2 => "2 · 1/32T".into(),
                3 => "3 · 1/32".into(),
                4 => "4 · 1/16T".into(),
                6 => "6 · 1/16".into(),
                8 => "8 · 1/8T".into(),
                12 => "12 · 1/8".into(),
                16 => "16 · 1/4T".into(),
                24 => "24 · 1/4".into(),
                48 => "48 · 1/2".into(),
                96 => "96 · 1/1".into(),
                _ => v.to_string(),
            },
            Param::ArpRnge => format!("{v} OCT"),
            Param::Key => KEY_NAMES[(v as usize - 1).min(11)].into(),
            Param::Scal => SCALES[(v as usize).min(SCALES.len() - 1)].0.into(),
            _ => match p.fx_slot() {
                Some((slot, n)) => match self.vst_at(slot) {
                    Some(i) => self.vst_text(i, n, v),
                    None => self.fx_entry(slot).map_or_else(|| "—".into(), |e| e.format(n, v, self.host_tempo)),
                },
                None => v.to_string(),
            },
        }
    }

    pub(crate) fn label(&self, p: Param) -> String {
        match p.fx_slot() {
            Some((slot, n)) => {
                self.fx_entry(slot).and_then(|e| e.params.get(n)).map_or_else(|| "—".into(), |pi| pi.label.clone())
            }
            None => p.label().into(),
        }
    }

    /// Plugin del slot FX en la pista y part actuales.
    pub(crate) fn fx_entry(&self, slot: usize) -> Option<&crate::fx::FxEntry> {
        self.catalog.get(self.part().tracks[self.track].fx[slot])
    }

    /// Parámetros visibles de la página actual (los FX muestran sólo los del plugin).
    pub(crate) fn visible_params(&self) -> Vec<Param> {
        self.pages()[self.page]
            .1
            .iter()
            .copied()
            .filter(|p| match p.fx_slot() {
                Some((slot, n)) => self.fx_page() == Some(slot) && self.fx_entry(slot).is_some_and(|e| n < e.params.len()) && self.vst_at(slot).is_none_or(|i| self.vsts[i].knobs[n].is_some()),
                None => true,
            })
            .collect()
    }

    fn status_line(&self) -> Line<'static> {
        let pattern = self.pattern_index();
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let part = self.part();
        let xf = self.xfade();
        let cells = (xf as usize * 10 + 63) / 127;
        let mut spans = vec![
            Span::styled(format!(" PTN {} ", pattern_label(pattern)), Style::new().black().on_cyan()),
            Span::raw(if queued >= 0 { format!(" → {}", pattern_label(queued as usize)) } else { String::new() }),
            Span::raw(format!(
                "  PART {}  LEN {}   SCENE A{:02} ",
                self.part_index() % PARTS + 1,
                self.pat().track_len(self.track),
                part.scene_a + 1
            )),
            Span::styled(format!("{}{}", "█".repeat(cells), "·".repeat(10 - cells)), Style::new().fg(Color::Cyan)),
            Span::raw(format!(" B{:02}", part.scene_b + 1)),
        ];
        let mode = match (self.prefix, self.target) {
            (Some(p), _) => format!("  ⟨{p:?}: elegí⟩"),
            (None, Target::Step(s)) => format!("  ⟨p-lock paso {}⟩", s + 1),
            (None, Target::Scene(n)) => format!("  ⟨editando scene {}⟩", n + 1),
            _ => String::new(),
        };
        spans.push(Span::styled(mode, Style::new().fg(Color::Yellow).bold()));
        if !self.message.is_empty() {
            spans.push(Span::raw(format!("  {}", self.message)).dark_gray());
        }
        Line::from(spans)
    }

    fn params_line(&self) -> Line<'static> {
        let mut spans = vec![Span::styled(format!(" {} ", track_label(self.track)), Style::new().black().on_yellow())];
        for (i, (name, _)) in self.pages().iter().enumerate() {
            let style = if i == self.page { Style::new().bold().underlined() } else { Style::new().dark_gray() };
            spans.push(Span::raw(" "));
            spans.push(Span::styled(*name, style));
        }
        if let Some(slot) = self.fx_page() {
            let name = self.fx_entry(slot).map_or("vacío", |e| e.name.as_str());
            spans.push(Span::styled(format!(" [{name}]"), Style::new().fg(Color::Green)));
        }
        spans.push(Span::raw("  │"));
        let lock_color = match self.target {
            Target::Scene(_) => Color::Cyan,
            _ => Color::Magenta,
        };
        for (i, p) in self.visible_params().into_iter().enumerate() {
            let mut style = if self.is_locked(p) { Style::new().fg(lock_color).bold() } else { Style::new() };
            if i == self.param {
                style = style.add_modifier(Modifier::REVERSED);
            }
            spans.push(Span::raw(" "));
            spans.push(Span::styled(format!("{} {}", self.label(p), self.fmt_value(p, self.target_value(p))), style));
        }
        Line::from(spans)
    }

    fn grid_line(&self, track: usize) -> Line<'static> {
        let pattern = self.pat();
        let playhead = self.shared.pos[track].load(Ordering::Relaxed);
        let selected = track == self.track;
        let mut name_style = Style::new();
        if selected {
            name_style = name_style.fg(Color::Yellow).add_modifier(Modifier::BOLD);
        }
        if self.mutes[track] {
            name_style = name_style.add_modifier(Modifier::DIM | Modifier::CROSSED_OUT);
        }
        let params = &self.part().tracks[track].params;
        let name = if is_midi(track) {
            match params[Param::Chan as usize] {
                0 => "ch OFF".to_string(),
                c => format!("ch{c} {}", note_name(params[Param::Note as usize])),
            }
        } else {
            let slot = params[Param::Smpl as usize] as usize;
            self.pool.get(slot).map_or("—".to_string(), |e| e.sample.name.clone())
        };
        let mut spans = vec![
            Span::styled(format!("{} {} ", if selected { '▸' } else { ' ' }, track_label(track)), name_style),
            Span::styled(format!("{name:<12.12}"), name_style),
        ];
        for step in 0..STEP_KEYS.len() {
            if step % 4 == 0 {
                spans.push(Span::raw("  "));
            }
            let trig = pattern.tracks[track].trigs[step];
            let (glyph, mut style) = match (trig.on, trig.has_locks()) {
                (true, true) => (" ◆", Style::new().fg(Color::LightMagenta)),
                (true, false) => (" ■", Style::new().fg(Color::LightRed)),
                _ => (" ·", Style::new().dark_gray()),
            };
            if step >= pattern.track_len(track) {
                style = style.add_modifier(Modifier::DIM);
            }
            if self.mutes[track] {
                style = style.add_modifier(Modifier::DIM);
            }
            if step as i32 == playhead {
                style = style.add_modifier(Modifier::REVERSED);
            }
            if selected && self.target == Target::Step(step) {
                style = style.bg(Color::Yellow).fg(Color::Black);
            }
            spans.push(Span::styled(glyph, style));
        }
        Line::from(spans)
    }

    fn patterns_line(&self) -> Line<'static> {
        let current = self.pattern_index() as i32;
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let mut spans = vec![Span::raw(format!("{:17}", "  patterns")).dark_gray()];
        let bank = self.pattern_index() / PATTERNS * PATTERNS;
        let (current, queued) = (current - bank as i32, if queued >= 0 { queued - bank as i32 } else { -1 });
        for i in 0..PATTERNS {
            let p = self.song.pat(bank + i);
            if i % 4 == 0 {
                spans.push(Span::raw("  "));
            }
            let mut style = if p.is_empty() { Style::new().dark_gray() } else { Style::new().fg(Color::Cyan) };
            if i as i32 == queued {
                style = style.add_modifier(Modifier::SLOW_BLINK | Modifier::UNDERLINED);
            }
            if i as i32 == current {
                style = style.add_modifier(Modifier::REVERSED);
            }
            spans.push(Span::styled(if p.is_empty() { " ○" } else { " ●" }, style));
        }
        Line::from(spans)
    }
}

impl TeletrackUi {
    /// Las dos opciones apuntan al mismo dato (o las dos a nada).
    fn same_arc<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    fn undo_pool(&self) -> Vec<PoolSnap> {
        self.pool.iter().map(|e| (e.slices.clone(), e.tempo, e.quant, e.whole_loop)).collect()
    }
}

impl MachineUi for TeletrackUi {
    fn midi_connected(&mut self) {
        self.send(Cmd::ResendPrograms);
    }

    fn midi_chip(&self) -> Option<tele_gfx::widgets::Rect> {
        Some(self.gui.midi_chip).filter(|r| r.w > 0)
    }
    fn undo_snapshot(&self) -> Option<Box<dyn std::any::Any>> {
        Some(Box::new(UndoSnap { song: self.song.clone(), mutes: self.mutes, pool: self.undo_pool() }))
    }

    fn undo_changed(&self, snapshot: &dyn std::any::Any) -> bool {
        let Some(snap) = snapshot.downcast_ref::<UndoSnap>() else { return false };
        let (a, b) = (&self.song, &snap.song);
        self.mutes != snap.mutes
            || a.default_part != b.default_part
            || a.names != b.names
            || (a.banks, a.chain_on) != (b.banks, b.chain_on)
            || a.chain != b.chain
            || !a.patterns.iter().zip(&b.patterns).all(|(x, y)| Self::same_arc(x, y))
            || !a.parts.iter().zip(&b.parts).all(|(x, y)| Self::same_arc(x, y))
            || self.pool.len() != snap.pool.len()
            || self.pool.iter().zip(&snap.pool).any(|(e, (slices, tempo, quant, lap))| e.slices != *slices || e.tempo != *tempo || e.quant != *quant || e.whole_loop != *lap)
    }

    fn undo_cost(&self, snapshot: &dyn std::any::Any) -> usize {
        let Some(snap) = snapshot.downcast_ref::<UndoSnap>() else { return 0 };
        // Lo que sólo la foto tiene: copias viejas de lo que se editó después.
        let patterns = snap.song.patterns.iter().flatten().filter(|p| Arc::strong_count(p) == 1).count();
        let parts = snap.song.parts.iter().flatten().filter(|p| Arc::strong_count(p) == 1).count();
        patterns * std::mem::size_of::<Pattern>() + parts * std::mem::size_of::<Part>() + 4096
    }

    fn undo_restore(&mut self, snapshot: Box<dyn std::any::Any>) {
        let Ok(snap) = snapshot.downcast::<UndoSnap>() else { return };
        let UndoSnap { song, mutes, pool } = *snap;
        let old = std::mem::replace(&mut self.song, song);
        // Sólo se le manda al hilo de audio lo que cambió.
        for id in 0..MAX_PATTERNS {
            if !Self::same_arc(&old.patterns[id], &self.song.patterns[id]) {
                self.send_pattern(id);
            }
        }
        if old.default_part != self.song.default_part {
            self.send(Cmd::DefaultPart(Box::new(self.song.default_part)));
        }
        for part in 0..MAX_PARTS {
            if !Self::same_arc(&old.parts[part], &self.song.parts[part]) {
                let data = self.song.parts[part].as_deref().map(|p| Box::new(*p));
                self.send(Cmd::Part { part, data });
                self.send(Cmd::PartFx { part, fx: None });
                self.fx_ready[part] = false;
            }
        }
        for part in self.parts_in_use() {
            self.ensure_fx(part);
        }
        let before = self.silenced_all();
        self.mutes = mutes;
        self.send_silenced(before);
        if old.chain != self.song.chain || old.chain_on != self.song.chain_on {
            self.send_chain();
        }
        for (slot, (slices, tempo, quant, lap)) in pool.into_iter().enumerate().take(self.pool.len()) {
            if self.pool[slot].slices != slices || self.pool[slot].tempo != tempo || self.pool[slot].quant != quant || self.pool[slot].whole_loop != lap {
                self.pool[slot].whole_loop = lap;
                self.pool[slot].slices = slices;
                self.pool[slot].tempo = tempo;
                self.pool[slot].quant = quant;
                self.send(Cmd::SampleQuant { slot, quant });
                self.send_slices(slot);
                self.send(Cmd::SampleTempo { slot, bpm: self.sample_bpm(slot) });
                self.save_sidecar(slot);
            }
        }
        // Lo que se estaba escribiendo en un paso o una scene ya no es el mismo dato.
        self.target = Target::Part;
        self.clamp_cursor();
    }

    fn name(&self) -> &str {
        "teletrack"
    }

    fn render(&mut self, frame: &mut Frame, area: Rect, host: &HostView) {
        self.host_tempo = host.tempo;
        self.gui.active = false;
        self.housekeeping();
        let block = Block::bordered().title(" teletrack ");
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let [status, params, _, grid, _, patterns] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(TRACKS as u16 + 1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        frame.render_widget(Paragraph::new(self.status_line()), status);
        frame.render_widget(Paragraph::new(self.params_line()), params);

        let mut header = " ".repeat(17);
        for (step, k) in STEP_KEYS.iter().enumerate() {
            if step % 4 == 0 {
                header.push_str("  ");
            }
            header.push(' ');
            header.push(*k);
        }
        let mut lines = vec![Line::from(Span::raw(header).dark_gray())];
        let group = self.group();
        lines.extend((group..group + TRACKS).map(|t| self.grid_line(t)));
        frame.render_widget(Paragraph::new(lines), grid);
        frame.render_widget(Paragraph::new(self.patterns_line()), patterns);
    }

    fn draw(&mut self, canvas: &mut tele_gfx::Canvas, top: i32, host: &HostView) -> bool {
        self.host_tempo = host.tempo;
        self.host_playing = host.playing;
        self.housekeeping();
        self.gui.active = true;
        self.draw_gui(canvas, top, host);
        true
    }

    fn mouse(&mut self, event: tele_gfx::MouseEvent) {
        self.gui_mouse(event);
    }

    fn draw_tile(&mut self, canvas: &mut tele_gfx::Canvas, body: tele_gfx::widgets::Rect, host: &HostView, io: &tele_ui::TileIo) -> bool {
        self.host_tempo = host.tempo;
        self.host_playing = host.playing;
        // También acá: con la miniatura a la vista nadie más atiende lo que
        // devuelve el hilo de audio (ni cierra una toma).
        self.housekeeping();
        self.draw_tile_body(canvas, body, host, io);
        true
    }

    fn tile_mouse(&mut self, body: tele_gfx::widgets::Rect, event: tele_gfx::MouseEvent) -> bool {
        self.tile_click(body, event)
    }

    fn scroll(&mut self, x: i32, y: i32, px: f32) -> bool {
        self.gui_scroll(x, y, px)
    }

    fn tile_scroll(&mut self, body: tele_gfx::widgets::Rect, x: i32, y: i32, px: f32) -> bool {
        TeletrackUi::tile_scroll(self, body, x, y, px)
    }

    /// Sólo la pantalla abre la máquina: el resto del frente no.
    fn tile_opens(&self, body: tele_gfx::widgets::Rect, x: i32, y: i32) -> bool {
        crate::gui::tile_screen(body).contains(x, y)
    }

    fn midi_muted(&self) -> Option<bool> {
        Some(self.midi_off)
    }

    fn set_midi_muted(&mut self, muted: bool) {
        self.set_midi_off(muted);
    }

    fn tile_key(&mut self, key: KeyEvent) -> bool {
        self.gui_tile_key(key)
    }

    fn drop_file(&mut self, path: &Path) {
        self.gui_drop(path);
    }

    fn captures_keys(&self) -> bool {
        self.gui.active && (matches!(self.gui.view, crate::gui::View::Browser | crate::gui::View::Ot) || self.gui.patterns.rename.is_some() || self.gui.patterns.bank_rename.is_some() || self.gui.menu_open() || self.gui.vst_naming.is_some())
    }

    fn key(&mut self, key: KeyEvent) -> bool {
        // Soltar una tecla sólo corta lo que tocó el teclado (y en macOS es
        // la otra mitad de Bloq Mayús).
        if key.kind == ratatui::crossterm::event::KeyEventKind::Release {
            return self.gui.active && self.gui_key_release(key);
        }
        if let Some(prefix) = self.prefix.take() {
            self.complete_prefix(prefix, &key);
            return true;
        }
        self.message.clear();
        if self.gui.active {
            return self.gui_key(key);
        }
        let p = self.current_param();
        match key.code {
            KeyCode::Tab => self.page = (self.page + 1) % self.pages().len(),
            KeyCode::BackTab => self.page = (self.page + self.pages().len() - 1) % self.pages().len(),
            KeyCode::Left => self.param = self.param.saturating_sub(1),
            KeyCode::Right => self.param += 1,
            KeyCode::Up => self.edit(p, 1),
            KeyCode::Down => self.edit(p, -1),
            KeyCode::PageUp => self.edit(p, 8),
            KeyCode::PageDown => self.edit(p, -8),
            KeyCode::Backspace => self.clear_lock(false),
            KeyCode::Delete => self.clear_lock(true),
            KeyCode::Enter if self.fx_page().is_some() => {
                if let Some(slot) = self.fx_page() {
                    self.cycle_plugin(slot);
                }
            }
            KeyCode::Esc => {
                if self.target == Target::Part {
                    return false;
                }
                self.target = Target::Part;
            }
            KeyCode::Char(c) => return self.key_char(c),
            _ => return false,
        }
        self.clamp_cursor();
        true
    }

    fn help(&self) -> Vec<String> {
        vec![
            "1-8 pista · n audio/MIDI · q..k paso · Q..K p-lock · tab página · ←→ param · ↑↓ PgUp/PgDn valor · ⌫ borrar lock · m mute".into(),
            "p+paso pattern · o+1-4 part · l+paso largo · c/v copiar/pegar · z/x+paso scene A/B · Z/X editar scene · , . < > xfade".into(),
        ]
    }

    // Una superficie de control: los patterns en la grilla (una fila por
    // banco), las perillas de la miniatura y el crossfader.
    fn surface_pads(&self, cols: usize, rows: usize) -> Vec<tele_ui::SurfacePad> {
        use tele_ui::{PadLight, SurfacePad};
        self.gui.surface_seen.set(Some((cols, rows, Instant::now())));
        let (bank0, col0) = self.surface_window(cols);
        let (current, queued) = (self.pattern_index(), self.shared.queued.load(Ordering::Relaxed));
        let mut pads = vec![SurfacePad::default(); cols * rows];
        for (row, bank) in (bank0..self.song.banks).take(rows).enumerate() {
            for (col, n) in (col0..PATTERNS).take(cols).enumerate() {
                let id = bank * PATTERNS + n;
                let color = self.song.colors[id];
                let light = if id == current {
                    if self.host_playing { PadLight::Playing } else { PadLight::On }
                } else if queued == id as i32 {
                    PadLight::Queued
                } else if !self.song.pat(id).is_empty() || color != 0 || !self.song.names[id].is_empty() {
                    PadLight::Dim
                } else {
                    PadLight::Off
                };
                pads[row * cols + col] = SurfacePad { color, light };
            }
        }
        pads
    }

    fn surface_pad(&mut self, col: usize, row: usize, cols: usize, _rows: usize) {
        let (bank0, col0) = self.surface_window(cols);
        let (bank, n) = (bank0 + row, col0 + col);
        if bank < self.song.banks && n < PATTERNS {
            self.select_pattern(bank * PATTERNS + n);
        }
    }

    fn surface_steps(&self, cols: usize, rows: usize) -> Vec<tele_ui::SurfacePad> {
        if self.gui.pads_mutes {
            // Azul las de audio y violeta las MIDI, como en la secuencia.
            tele_ui::steps::mute_pads(cols, rows, ALL_TRACKS, |t| (if is_midi(t) { 8 } else { 7 }, self.silenced(t)))
        } else if self.gui.pads_slices {
            self.slice_pads(cols, rows)
        } else {
            self.step_pads(cols, rows)
        }
    }

    fn surface_steps_pad(&mut self, col: usize, row: usize, cols: usize, rows: usize) {
        if self.gui.pads_mutes {
            let track = row * cols + col;
            if track < ALL_TRACKS {
                self.toggle_mute(track);
            }
        } else if self.gui.pads_slices {
            self.press_slice_pad(col, row, cols, rows);
        } else {
            self.press_step_pad(col, row, cols, rows);
        }
    }

    fn surface_next_mode(&mut self) {
        // Desde los mutes se va a los slices.
        self.gui.pads_slices = self.gui.pads_mutes || !self.gui.pads_slices;
        self.gui.pads_mutes = false;
        self.say_pads();
    }

    fn surface_next_mutes(&mut self) {
        self.gui.pads_mutes = !self.gui.pads_mutes;
        self.say_pads();
    }

    fn surface_mutes_on(&self) -> bool {
        self.gui.pads_mutes
    }

    fn surface_mode_on(&self) -> bool {
        self.gui.pads_slices && !self.gui.pads_mutes
    }

    fn surface_steps_scroll(&mut self, dx: i32, dy: i32, cols: usize, rows: usize) {
        // De costado, los slices (o las scenes) de los botones de disparo; arriba y abajo, la secuencia.
        if dx != 0 {
            self.scroll_triggers(dx, cols);
        }
        if dy != 0 && !self.gui.pads_mutes {
            if self.gui.pads_slices {
                self.scroll_slice_pads(dy, cols, rows);
            } else {
                self.scroll_step_pads(dy, cols, rows);
            }
        }
    }

    fn surface_overview(&mut self) -> bool {
        if self.gui.view == crate::gui::View::Patterns {
            self.gui.patterns.drawer = false;
            self.gui.view = crate::gui::View::Main;
        } else {
            self.open_patterns();
        }
        true
    }

    fn surface_overview_on(&self) -> bool {
        self.gui.view == crate::gui::View::Patterns
    }

    fn surface_locate(&mut self, cols: usize, _rows: usize) {
        let now = self.pattern_index();
        let bank = now / PATTERNS;
        self.gui.surface_at = (bank, now % PATTERNS / cols.max(1) * cols);
        self.gui.patterns.cursor = now;
        // En la ventana, con un banco de más arriba a la vista.
        self.gui.patterns.scroll = bank.saturating_sub(1);
    }

    fn surface_step(&mut self, by: i32) -> bool {
        // Por las dieciséis: las de audio y, después, las MIDI; da la vuelta.
        self.select_track((self.track as i32 + by).rem_euclid(ALL_TRACKS as i32) as usize);
        true
    }

    fn surface_triggers(&self, n: usize) -> Vec<tele_ui::PadLight> {
        match self.gui.scene_arm {
            Some(side) => self.scene_lights(side, n),
            None => self.slice_lights(n),
        }
    }

    fn surface_trigger(&mut self, i: usize, n: usize) {
        let Some(side) = self.gui.scene_arm else { return self.fire_slice_button(i, n) };
        let scene = self.scene_page(n) * n + i;
        if scene < SCENES {
            self.select_scene(side, scene);
        }
    }

    fn surface_side(&self) -> Option<bool> {
        self.gui.scene_arm
    }

    fn surface_next_side(&mut self) {
        let next = match self.gui.scene_arm {
            None => Some(false),
            Some(false) => Some(true),
            Some(true) => None,
        };
        // Es el A o B de la miniatura: suelta lo otro que hubiera apretado.
        self.tile_release();
        self.gui.scene_arm = next;
    }

    fn surface_stop(&mut self) {
        self.stop_track(self.track);
    }

    fn surface_scroll(&mut self, dx: i32, dy: i32, cols: usize, _rows: usize) {
        // Con A o B apretado, de costado son las páginas de scenes; en la
        // vista de patterns, los patterns.
        if dx != 0 && self.gui.scene_arm.is_some() && !self.surface_overview_on() {
            self.scroll_triggers(dx, cols);
            return;
        }
        // De costado, también la página de slices de los botones de disparo.
        self.scroll_slices(dx, cols);
        let (bank0, col0) = self.surface_window(cols);
        let step = |at: usize, d: i32, by: usize, max: usize| (at as i32 + d * by as i32).clamp(0, max as i32) as usize;
        self.gui.surface_at = (step(bank0, dy, 1, self.song.banks.saturating_sub(1)), step(col0, dx, cols, PATTERNS.saturating_sub(cols)));
        let (bank, col) = self.gui.surface_at;
        let first = self.gui.surface_slices * cols;
        self.message = format!("pads · bank {} · {}-{} · slices {}-{}", crate::file::bank_label(bank), col + 1, (col + cols).min(PATTERNS), first + 1, first + cols);
    }

    fn surface_knob(&self, k: usize) -> Option<u8> {
        let (_, p) = self.macros().get(k).copied().flatten()?;
        let (min, max) = (p.info().min as i32, p.info().max as i32);
        let value = self.macro_value(k)? as i32;
        Some(((value - min) * 127 / (max - min).max(1)).clamp(0, 127) as u8)
    }

    fn set_surface_knob(&mut self, k: usize, position: u8) {
        if let Some((_, p)) = self.macros().get(k).copied().flatten() {
            let (min, max) = (p.info().min as i32, p.info().max as i32);
            self.set_macro(k, min + (position as i32 * (max - min) + 63) / 127);
        }
    }

    fn surface_levels(&self) -> Vec<u8> {
        (0..ALL_TRACKS).map(|t| self.level(t)).collect()
    }

    fn set_surface_level(&mut self, track: usize, level: u8) {
        if track < ALL_TRACKS {
            self.mix_level(track, level);
        }
    }

    fn surface_levels_at(&mut self, first: usize, n: usize) {
        let last = (first + n).min(ALL_TRACKS) - 1;
        self.message = format!("{} {}-{}", tele_ui::i18n::t("surface.levels"), track_label(first), track_label(last));
    }

    fn surface_has_fader(&self) -> bool {
        true
    }

    fn surface_fader(&mut self, position: u8) -> bool {
        self.set_xfade(position as i32);
        true
    }

    fn midi_cc(&mut self, _channel: u8, cc: u8, value: u8) {
        if cc == CC_XFADE {
            self.set_xfade(value as i32);
        } else if let Some(i) = CC_PARAMS.iter().position(|&c| c == cc)
            && let Some(&p) = self.visible_params().get(i)
        {
            // SMPL recorre sólo los slots cargados.
            let v = if p == Param::Smpl {
                (value as usize * self.pool.len().max(1) / 128) as u8
            } else {
                value
            };
            self.set_absolute(p, v);
        }
    }

    fn input_channels(&mut self, channels: usize) {
        self.input_channels = channels;
        // El host llama acá en cada cuadro: los VST hacen lo suyo.
        self.vst_tick();
    }

    fn input_machines(&mut self, names: &[String]) {
        if self.input_machines != names {
            self.input_machines = names.to_vec();
        }
    }

    fn audio_ins(&self) -> Vec<(u8, u8)> {
        (0..crate::model::TRACKS).map(|t| self.track_inputs(t)).collect()
    }

    fn set_audio_in(&mut self, track: usize, left: u8, right: u8) {
        if track < crate::model::TRACKS {
            self.set_inputs(track, left, right);
        }
    }

    fn audio_ins_of(&self) -> String {
        format!("PART {}", self.part_index() % crate::model::PARTS + 1)
    }

    fn audio_ready(&mut self, sample_rate: f32, max_block: usize) {
        self.audio = Some((sample_rate, max_block));
        self.vst_rate(sample_rate);
        for part in 0..MAX_PARTS {
            if self.fx_ready[part] {
                self.send(Cmd::PartFx { part, fx: None });
            }
        }
        self.fx_ready.fill(false);
        for part in self.parts_in_use() {
            self.ensure_fx(part);
        }
    }

    fn save(&self, base_dir: &Path) -> toml::Table {
        let pool: Vec<String> = self.pool.iter().map(|e| relative_source(&e.source, base_dir)).collect();
        // Guardado el proyecto, sus tomas quedan guardadas con él.
        for e in &self.pool {
            e.fresh.set(false);
        }
        let mut f = file::to_file(&self.song, &pool, &self.mutes, self.midi_off, self.pattern_index(), &self.macros, &self.catalog);
        if self.rec_quant.iter().any(|&q| q != QUANT_DIRECT) {
            f.rec_quant = self.rec_quant.iter().map(|&q| quant_to_file(q).map_or(-1, i32::from)).collect();
        }
        f.vst = self.vst_files();
        toml::Table::try_from(f).unwrap_or_default()
    }

    fn load(&mut self, table: &toml::Table, base_dir: &Path) -> Result<(), String> {
        let f: TeletrackFile = table.clone().try_into().map_err(|e| format!("teletrack: {e}"))?;
        let before = self.vst_from_files(&f.vst);
        let loaded = match file::from_file(&f, &self.catalog) {
            Ok(loaded) => loaded,
            Err(e) => {
                self.vst_loaded(before, false);
                return Err(e);
            }
        };
        let mut pool = Vec::new();
        let mut missing = Vec::new();
        let mut moved = 0;
        for source in &f.pool {
            let (source, sample, slices, tempo, quant, whole_loop) = match source.strip_prefix("builtin:") {
                Some(name) => {
                    let s = builtin::by_name(name).ok_or_else(|| format!("builtin desconocido: {name}"))?;
                    (source.clone(), s, Vec::new(), None, QUANT_DIRECT, None)
                }
                None => {
                    let mut path = base_dir.join(source);
                    if !path.is_file()
                        && let Some(found) = find_moved(&path, base_dir)
                    {
                        path = found;
                        moved += 1;
                    }
                    // Un archivo que falta no impide abrir el proyecto: su
                    // lugar queda en silencio, y se avisa.
                    let s = Sample::load(&path).unwrap_or_else(|e| {
                        missing.push(format!("{}: {e}", path.display()));
                        let name = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        Sample::from_mono(name, 48_000.0, vec![0.0; 2])
                    });
                    let slices = slices::load_sidecar(&path);
                    (path.to_string_lossy().into_owned(), s, slices, slices::load_sidecar_tempo(&path), slices::load_sidecar_quant(&path), slices::load_sidecar_loop(&path))
                }
            };
            pool.push(PoolEntry { source, sample: Arc::new(sample), slices, tempo, quant, whole_loop, fresh: Default::default(), hits: None, onsets: None });
        }
        self.retired.extend(self.pool.drain(..).map(|e| e.sample));
        self.pool = pool;
        // Lo copiado del proyecto anterior se pega como si viniera de otra.
        self.owner = new_owner();
        self.vst_loaded(before, true);
        self.song = loaded.song;
        self.mutes = loaded.mutes;
        self.solos = [false; ALL_TRACKS];
        // Antes que nada: un proyecto guardado con el MIDI cerrado no manda
        // ni los programas del principio.
        self.midi_off = loaded.midi_off;
        self.macros = loaded.macros;
        self.rec_quant = std::array::from_fn(|t| f.rec_quant.get(t).map_or(QUANT_DIRECT, |&q| quant_from_file(u16::try_from(q).ok())));
        self.send(Cmd::MidiOff { on: self.midi_off });
        self.target = Target::Part;
        self.base_dir = Some(base_dir.to_path_buf());
        // Se retoma en el pattern en el que se guardó. Va antes que la cadena:
        // si está en ella, sigue desde ahí. La ventana lo muestra ya, sin
        // esperar a que el motor lo confirme.
        self.send(Cmd::SelectPattern { pattern: loaded.last_pattern });
        self.shared.pattern.store(loaded.last_pattern as i32, Ordering::Relaxed);
        self.sync_all();
        if moved > 0 {
            missing.insert(0, tele_ui::i18n::t("tt.moved").replace("{n}", &moved.to_string()));
        }
        missing.extend(loaded.warnings);
        if !missing.is_empty() {
            self.message = missing.join(" · ");
        }
        Ok(())
    }

    fn collect_samples(&mut self, project_dir: &Path) -> Result<usize, String> {
        let dir = &project_dir.join("samples");
        let mut copied = 0;
        for slot in 0..self.pool.len() {
            let source = self.pool[slot].source.clone();
            if source.starts_with("builtin:") {
                continue;
            }
            let from = PathBuf::from(&source);
            // Lo que ya está en la carpeta del proyecto se queda donde está.
            let inside = match (std::fs::canonicalize(&from), std::fs::canonicalize(project_dir)) {
                (Ok(f), Ok(d)) => f.starts_with(d),
                _ => false,
            };
            if inside {
                continue;
            }
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let to = free_name(dir, &from);
            if !to.exists() {
                std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
                copied += 1;
            }
            self.pool[slot].source = to.to_string_lossy().into_owned();
            // El acompañante viaja con la copia.
            self.save_sidecar(slot);
        }
        Ok(copied)
    }
}

impl TeletrackUi {
    pub(crate) fn key_char(&mut self, c: char) -> bool {
        if let Some(d) = c.to_digit(10).filter(|d| (1..=TRACKS as u32).contains(d)) {
            self.track = self.group() + d as usize - 1;
            return true;
        }
        if let Some(step) = STEP_KEYS.iter().position(|&k| k == c) {
            let pattern = self.pattern_index();
            let on = !self.song.pat(pattern).tracks[self.track].trigs[step].on;
            self.set_trig(self.track, step, on);
            return true;
        }
        if let Some(step) = STEP_KEYS.iter().position(|&k| k.to_ascii_uppercase() == c) {
            if self.target == Target::Step(step) {
                self.target = Target::Part;
            } else {
                let pattern = self.pattern_index();
                if !self.song.pat(pattern).tracks[self.track].trigs[step].on {
                    self.set_trig(self.track, step, true);
                }
                self.target = Target::Step(step);
            }
            return true;
        }
        match c {
            'n' => {
                // Alterna entre pistas de audio y MIDI conservando el número.
                self.track = (self.track + TRACKS) % ALL_TRACKS;
                self.target = Target::Part;
                self.clamp_cursor();
            }
            'm' => self.toggle_mute(self.track),
            'p' => self.prefix = Some(Prefix::Pattern),
            'o' => self.prefix = Some(Prefix::Part),
            'l' => self.prefix = Some(Prefix::Length),
            'z' => self.prefix = Some(Prefix::SceneA),
            'x' => self.prefix = Some(Prefix::SceneB),
            'Z' | 'X' => {
                let scene = self.scene_index(c == 'X');
                self.target = if self.target == Target::Scene(scene) { Target::Part } else { Target::Scene(scene) };
            }
            ',' => self.set_xfade(self.xfade() as i32 - 8),
            '.' => self.set_xfade(self.xfade() as i32 + 8),
            '<' => self.set_xfade(0),
            '>' => self.set_xfade(127),
            'c' => self.copy_pattern(self.pattern_index()),
            'v' => self.paste_pattern(self.pattern_index()),
            _ => return false,
        }
        true
    }

    pub(crate) fn clamp_cursor(&mut self) {
        self.page = self.page.min(self.pages().len() - 1);
        self.param = self.param.min(self.visible_params().len().saturating_sub(1));
    }

    /// Efecto elegido de la cadena (su slot), si está a la vista la página FX.
    pub(crate) fn fx_page(&self) -> Option<usize> {
        (!is_midi(self.track) && self.page == 2).then_some(self.gui.fx_node.min(FX_SLOTS - 1))
    }

    /// Slots con efecto de la pista actual, en el orden en que suenan.
    pub(crate) fn fx_chain(&self) -> Vec<usize> {
        let fx = self.part().tracks[self.track].fx;
        (0..FX_SLOTS).filter(|&s| fx[s] != NO_FX).collect()
    }

    /// Pone el plugin `plugin` en un slot de la pista actual, con sus valores
    /// iniciales.
    pub(crate) fn set_fx(&mut self, slot: usize, plugin: u16) {
        let values = self.catalog.get(plugin).map_or([0; FX_PARAMS], |e| e.defaults);
        self.put_fx(slot, plugin, values);
    }

    /// El efecto del slot `slot` de la pista actual está apagado.
    pub fn fx_is_off(&self, slot: usize) -> bool {
        self.part().tracks[self.track].fx_off >> slot & 1 != 0
    }

    /// Prende o apaga el efecto de un slot de la pista actual: apagado, el
    /// sonido pasa de largo y el efecto queda en la cadena con sus perillas.
    pub fn set_fx_off(&mut self, slot: usize, off: bool) {
        let (part, track) = (self.part_index(), self.track);
        let before = self.song.part(part).tracks[track].fx_off;
        let after = before & !(1 << slot) | (off as u8) << slot;
        if slot < FX_SLOTS && !is_midi(track) && after != before {
            self.part_mut(part).tracks[track].fx_off = after;
            self.send(Cmd::FxOff { part, track, off: after });
        }
    }

    fn put_fx(&mut self, slot: usize, plugin: u16, values: [u8; FX_PARAMS]) {
        let (part, track) = (self.part_index(), self.track);
        // En un lugar vacío (o al vaciarlo) el efecto entra prendido.
        if plugin == NO_FX || self.song.part(part).tracks[track].fx[slot] == NO_FX {
            self.set_fx_off(slot, false);
        }
        self.part_mut(part).tracks[track].fx[slot] = plugin;
        for (i, v) in values.into_iter().enumerate() {
            self.set_part_param(part, track, Param::fx(slot, i), v);
        }
        self.send_fx(part, track, slot);
        self.clamp_cursor();
    }

    /// Agrega un efecto al final de la cadena de la pista actual. Devuelve su
    /// slot, o `None` si la cadena está llena.
    pub(crate) fn add_fx(&mut self, plugin: u16) -> Option<usize> {
        let values = self.catalog.get(plugin).map_or([0; FX_PARAMS], |e| e.defaults);
        self.add_fx_with(plugin, values)
    }

    /// Lo mismo, con las perillas en `values`: un efecto copiado de otra pista.
    pub(crate) fn add_fx_with(&mut self, plugin: u16, values: [u8; FX_PARAMS]) -> Option<usize> {
        let fx = self.part().tracks[self.track].fx;
        let slot = (0..FX_SLOTS).rev().take_while(|&s| fx[s] == NO_FX).last().or_else(|| fx.iter().position(|&p| p == NO_FX))?;
        self.put_fx(slot, plugin, values);
        self.gui.fx_node = slot;
        Some(slot)
    }

    /// Reordena los efectos de la pista actual: el slot `k` se queda con lo
    /// que estaba en `order[k]` (`None`: queda vacío). Cada efecto se lleva
    /// sus perillas, sus p-locks, sus locks de scene, los LFO que lo mueven y
    /// su instancia, que sigue sonando sin cortarse.
    fn arrange_fx(&mut self, order: [Option<usize>; FX_SLOTS]) {
        if order == std::array::from_fn(Some) {
            return;
        }
        let (part, track) = (self.part_index(), self.track);
        let moved = |values: &Locks, empty: u8| {
            let mut out = *values;
            for (k, from) in order.into_iter().enumerate() {
                for n in 0..FX_PARAMS {
                    out[Param::fx(k, n) as usize] = from.map_or(empty, |f| values[Param::fx(f, n) as usize]);
                }
            }
            for dest in [Param::Lfo1Dest, Param::Lfo2Dest, Param::Lfo3Dest] {
                let v = values[dest as usize];
                if let Some((from, n)) = Some(v).filter(|&v| v != NO_LOCK).and_then(|v| lfo_target(track, v)).and_then(Param::fx_slot) {
                    out[dest as usize] = order.iter().position(|&o| o == Some(from)).map_or(empty, |k| lfo_dest(track, Param::fx(k, n)));
                }
            }
            out
        };
        let p = self.part_mut(part);
        let pt = &mut p.tracks[track];
        let before = pt.fx;
        pt.fx = order.map(|o| o.map_or(NO_FX, |f| before[f]));
        // Apagado o prendido, también se lo lleva.
        let off = pt.fx_off;
        pt.fx_off = order.iter().enumerate().fold(0, |bits, (k, o)| bits | o.map_or(0, |f| off >> f & 1) << k);
        pt.params = moved(&pt.params, 0);
        for scene in p.scenes.iter_mut() {
            scene[track] = moved(&scene[track], NO_LOCK);
        }
        // La part entera de una vez: el motor no ve la cadena a medio mover.
        let data = Some(Box::new(*self.song.part(part)));
        self.send(Cmd::Part { part, data });
        self.send(Cmd::FxOrder { part, track, order: order.map(|o| o.map_or(u8::MAX, |f| f as u8)) });
        for id in 0..self.song.patterns.len() {
            if self.song.patterns[id].is_none() || self.song.part_of(id) != part {
                continue;
            }
            let mut changed = false;
            for trig in self.pat_mut(id).tracks[track].trigs.iter_mut() {
                let after = moved(&trig.locks, NO_LOCK);
                changed |= after != trig.locks;
                trig.locks = after;
            }
            if changed {
                self.send_pattern(id);
            }
        }
    }

    /// Quita el efecto de un slot de la pista actual: los que le siguen se
    /// corren un lugar.
    pub(crate) fn remove_fx(&mut self, slot: usize) {
        self.arrange_fx(std::array::from_fn(|k| if k < slot { Some(k) } else { Some(k + 1).filter(|&f| f < FX_SLOTS) }));
        let chain = self.fx_chain();
        self.gui.fx_node = chain.iter().copied().rfind(|&s| s <= slot).or(chain.first().copied()).unwrap_or(0);
        self.clamp_cursor();
    }

    /// Agrega un efecto justo después del que está en el slot `after`: los
    /// que le siguen se corren un lugar. Sin `after` (o si es el último), va
    /// al final. Devuelve su slot, o `None` si la cadena está llena.
    pub(crate) fn insert_fx(&mut self, after: Option<usize>, plugin: u16, values: [u8; FX_PARAMS]) -> Option<usize> {
        let chain = self.fx_chain();
        let at = after.and_then(|s| chain.iter().position(|&c| c == s)).map(|i| i + 1).filter(|&at| at < chain.len());
        let (Some(at), true) = (at, chain.len() < FX_SLOTS) else {
            return self.add_fx_with(plugin, values);
        };
        let mut order = [None; FX_SLOTS];
        for (i, &slot) in chain.iter().enumerate() {
            order[if i < at { i } else { i + 1 }] = Some(slot);
        }
        self.arrange_fx(order);
        self.put_fx(at, plugin, values);
        self.gui.fx_node = at;
        Some(at)
    }

    /// Lleva el efecto del slot `slot` de la pista actual al lugar `to` de la
    /// cadena (0 es el primero); los demás se acomodan.
    pub fn move_fx(&mut self, slot: usize, to: usize) {
        let mut chain = self.fx_chain();
        let Some(from) = chain.iter().position(|&c| c == slot) else { return };
        let to = to.min(chain.len() - 1);
        let moving = chain.remove(from);
        chain.insert(to, moving);
        let mut order = [None; FX_SLOTS];
        for (k, &s) in chain.iter().enumerate() {
            order[k] = Some(s);
        }
        self.arrange_fx(order);
        self.gui.fx_node = to;
        self.clamp_cursor();
    }

    /// Dice qué son los pads de la superficie.
    fn say_pads(&mut self) {
        self.message = tele_ui::i18n::t(if self.gui.pads_mutes { "tt.pads_mutes" } else if self.gui.pads_slices { "tt.pads_slices" } else { "tt.pads_steps" }).into();
    }

    /// Copia un pattern con su part: los samples, los efectos y las scenes
    /// con que suena.
    pub(crate) fn copy_pattern(&mut self, id: usize) {
        let at = self.song.part_of(id);
        let (pattern, part) = (Box::new(self.song.pat(id).clone()), Box::new(*self.song.part(at)));
        let mut used = Default::default();
        crate::bank::used_in_part(&part, &mut used);
        crate::bank::used_in_pattern(&pattern, &mut used);
        let samples = self.clip_samples(used);
        let clip = PatternClip { owner: self.owner, bank: id / PATTERNS, macros: self.macros.get(&at).copied(), samples, vst: self.vst_of_parts([&*part]), pattern, part };
        COPIED.set(Some(Copied::Pattern(clip)));
        self.message = tele_ui::i18n::t("tt.copied").replace("{p}", &pattern_label(id));
        self.gui.patterns.notify(id, Notice::Copied);
    }

    fn clip_samples(&self, used: std::collections::BTreeSet<u8>) -> Vec<(u8, ClipSample)> {
        used.into_iter()
            .filter_map(|slot| {
                let e = self.pool.get(slot as usize)?;
                Some((slot, ClipSample { source: e.source.clone(), sample: Arc::clone(&e.sample), snap: (e.slices.clone(), e.tempo, e.quant, e.whole_loop) }))
            })
            .collect()
    }

    /// Copia un banco entero.
    pub(crate) fn copy_bank(&mut self, bank: usize) {
        let label = crate::file::bank_label(bank);
        if crate::bank::is_empty(&self.song, bank) {
            self.message = tele_ui::i18n::t("tt.bank.empty").replace("{bank}", &label);
            return;
        }
        let (ids, parts) = (bank * PATTERNS..(bank + 1) * PATTERNS, bank * PARTS..(bank + 1) * PARTS);
        let clip = BankClip {
            owner: self.owner,
            patterns: self.song.patterns[ids.clone()].to_vec(),
            names: self.song.names[ids.clone()].to_vec(),
            colors: self.song.colors[ids].to_vec(),
            parts: self.song.parts[parts.clone()].to_vec(),
            macros: parts.clone().map(|p| self.macros.get(&p).copied()).collect(),
            name: self.song.bank_names[bank].clone(),
            samples: self.clip_samples(crate::bank::used(&self.song, bank)),
            vst: self.vst_of_parts(self.song.parts[parts].iter().flatten().map(|p| &**p)),
        };
        COPIED.set(Some(Copied::Bank(clip)));
        self.message = tele_ui::i18n::t("tt.bank.copied").replace("{bank}", &label);
        self.gui.patterns.notify_bank(bank, Notice::Copied);
    }

    /// Pega el banco copiado en el lugar de `bank`. Si ahí hay algo, hay que
    /// pedirlo dos veces seguidas. Sus VST son siempre otros, con el mismo
    /// estado: así los de un banco no mueven los del otro.
    fn paste_bank(&mut self, bank: usize, clip: &BankClip) {
        let (t, label) = (tele_ui::i18n::t, crate::file::bank_label(bank));
        if !crate::bank::is_empty(&self.song, bank) && !self.gui.patterns.may_replace(bank) {
            self.message = t("tt.bank.replace").replace("{bank}", &label).replace("{cmd}", tele_ui::COMMAND_LABEL);
            self.gui.patterns.notify_bank(bank, Notice::Again);
            return;
        }
        let slots = if clip.owner == self.owner { None } else { Some(self.bring_samples(&clip.samples)) };
        if matches!(slots, Some(None)) {
            self.gui.patterns.notify_bank(bank, Notice::NoRoom);
            return;
        }
        let plugins = self.vst_bring(&clip.vst);
        for (i, part) in clip.parts.iter().enumerate() {
            let at = bank * PARTS + i;
            self.song.parts[at] = part.as_deref().map(|p| {
                let mut part = *p;
                remap_fx(&mut part, &plugins);
                Arc::new(part)
            });
            match clip.macros[i] {
                Some(m) => self.macros.insert(at, m),
                None => self.macros.remove(&at),
            };
        }
        for i in 0..PATTERNS {
            let id = bank * PATTERNS + i;
            self.song.patterns[id] = clip.patterns[i].clone();
            self.song.names[id] = clip.names[i].clone();
            self.song.colors[id] = clip.colors[i];
        }
        self.song.bank_names[bank] = clip.name.clone();
        if let Some(Some(slots)) = slots {
            crate::bank::remap(&mut self.song, bank, &|v| slots.iter().find(|s| s.0 == v).map_or(NO_SAMPLE, |s| s.1));
        }
        self.sync_bank(bank);
        self.clamp_cursor();
        self.gui.patterns.pick_bank(bank);
        self.gui.patterns.notify_bank(bank, Notice::Pasted);
        let patterns = clip.patterns.iter().flatten().count();
        self.message = t("tt.bank.pasted").replace("{bank}", &label).replace("{patterns}", &patterns.to_string()).replace("{samples}", &clip.samples.len().to_string());
    }

    /// El banco `from` pasó al lugar `to`: lo copiado de acá lo sigue.
    pub(crate) fn clip_follows_bank(&mut self, from: usize, to: usize) {
        COPIED.with_borrow_mut(|clip| {
            if let Some(Copied::Pattern(clip)) = clip
                && clip.owner == self.owner
            {
                clip.bank = crate::bank::moved(clip.bank, from, to);
            }
        });
    }

    /// Pega lo copiado: un banco entero va en lugar del banco de `id`.
    ///
    /// Un pattern, en su mismo banco sigue con la misma part; en
    /// otro, la part viaja con él (las parts son de cada banco). En otra
    /// teletrack viajan también sus samples y sus VST.
    pub(crate) fn paste_pattern(&mut self, id: usize) {
        // Se saca mientras se pega y se devuelve: puede ser grande.
        let Some(clip) = COPIED.take() else {
            self.message = tele_ui::i18n::t("tt.paste_none").into();
            return;
        };
        match &clip {
            Copied::Bank(clip) => self.paste_bank(id / PATTERNS, clip),
            // Con la letra de un banco elegida no se sabe en cuál de sus
            // lugares va un pattern solo.
            Copied::Pattern(_) if self.gui.patterns.bank_sel.is_some() => self.message = tele_ui::i18n::t("tt.paste_pick").into(),
            Copied::Pattern(clip) => self.paste_clip(id, clip),
        }
        COPIED.set(Some(clip));
    }

    fn paste_clip(&mut self, id: usize, clip: &PatternClip) {
        let (bank, mut pattern, mut part) = (id / PATTERNS, clip.pattern.clone(), clip.part.clone());
        let away = clip.owner != self.owner;
        let t = tele_ui::i18n::t;
        self.message = t("tt.pasted").replace("{p}", &pattern_label(id));
        let mut notice = Notice::Pasted;
        if away {
            let Some(slots) = self.bring_samples(&clip.samples) else {
                self.gui.patterns.notify(id, Notice::NoRoom);
                return;
            };
            let to = |v: u8| slots.iter().find(|s| s.0 == v).map_or(NO_SAMPLE, |s| s.1);
            crate::bank::remap_pattern(&mut pattern, &to);
            crate::bank::remap_part(&mut part, &to);
        }
        if away || bank != clip.bank {
            let prefer = pattern.part as usize;
            let placed = if away { self.place_part_from_afar(id, part, prefer, clip) } else { self.place_part(id, &part, prefer) };
            match placed {
                Some(n) => {
                    pattern.part = n as u8;
                    self.message = t("tt.pasted_part").replace("{p}", &pattern_label(id)).replace("{n}", &(n + 1).to_string());
                }
                None => {
                    notice = Notice::NoPart;
                    self.message = t("tt.pasted_no_part").replace("{p}", &pattern_label(id)).replace("{n}", &PARTS.to_string()).replace("{bank}", &crate::file::bank_label(bank));
                }
            }
        }
        self.song.patterns[id] = Some(Arc::from(pattern));
        self.send_pattern(id);
        self.ensure_fx(self.song.part_of(id));
        self.gui.patterns.notify(id, notice);
    }

    /// Los samples de un pattern de otra teletrack, en el pool de ésta: el
    /// lugar que tenían y el que tienen acá. Los que ya estaban no se
    /// repiten, y siguen con sus slices. `None` si no entran todos: no se
    /// agrega ninguno.
    fn bring_samples(&mut self, samples: &[(u8, ClipSample)]) -> Option<Vec<(u8, u8)>> {
        let here = |pool: &[PoolEntry], s: &ClipSample| pool.iter().position(|e| e.source == s.source);
        let fresh = samples.iter().filter(|(_, s)| here(&self.pool, s).is_none()).count();
        if self.pool.len() + fresh > NO_SAMPLE as usize {
            self.message = tele_ui::i18n::t("tt.paste_pool_full").replace("{n}", &fresh.to_string());
            return None;
        }
        samples
            .iter()
            .map(|(from, s)| {
                let slot = match here(&self.pool, s) {
                    Some(slot) => slot,
                    None => {
                        let (slices, tempo, quant, whole_loop) = s.snap.clone();
                        self.push_to_pool(PoolEntry { source: s.source.clone(), sample: Arc::clone(&s.sample), slices, tempo, quant, whole_loop, fresh: Default::default(), hits: None, onsets: None })
                    }
                };
                Some((*from, slot as u8))
            })
            .collect()
    }

    /// Como `place_part`, con una part de otra teletrack: sus VST se agregan
    /// a los de ésta, salvo que el banco ya tenga una part igual (otro
    /// pattern que se trajo con la misma).
    fn place_part_from_afar(&mut self, id: usize, mut part: Box<Part>, prefer: usize, clip: &PatternClip) -> Option<usize> {
        let with = |part: &Part, to: &[(u16, u16)]| {
            let mut part = Box::new(*part);
            remap_fx(&mut part, to);
            part
        };
        if let Some(same) = self.vst_same(&clip.vst)
            && let Some(n) = self.same_part(id, &with(&part, &same), prefer)
        {
            return Some(n);
        }
        let n = self.free_part(id, prefer)?;
        let plugins = self.vst_bring(&clip.vst);
        part = with(&part, &plugins);
        self.put_part(id / PATTERNS * PARTS + n, &part);
        match clip.macros {
            Some(m) => self.macros.insert(id / PATTERNS * PARTS + n, m),
            None => self.macros.remove(&(id / PATTERNS * PARTS + n)),
        };
        Some(n)
    }

    /// Deja una part copiada en el banco del pattern `id` y dice en cuál de
    /// sus cuatro lugares quedó. Si el banco ya tiene una igual, es ésa; si
    /// no, va a un lugar que no use ningún otro pattern (de preferencia, el
    /// mismo número que tenía). `None` si los cuatro están en uso: no se pisa
    /// la part de otros patterns.
    fn place_part(&mut self, id: usize, part: &Part, prefer: usize) -> Option<usize> {
        if let Some(n) = self.same_part(id, part, prefer) {
            return Some(n);
        }
        let n = self.free_part(id, prefer)?;
        self.put_part(id / PATTERNS * PARTS + n, part);
        Some(n)
    }

    /// El lugar del banco del pattern `id` que ya tiene una part igual.
    fn same_part(&self, id: usize, part: &Part, prefer: usize) -> Option<usize> {
        let first = id / PATTERNS * PARTS;
        part_order(prefer).find(|&n| self.song.part(first + n) == part)
    }

    /// Un lugar de ese banco que no use ningún otro pattern. Primero los que
    /// están sin tocar (o eran de este pattern): en otro puede haber un kit
    /// cargado que todavía no tiene trigs.
    fn free_part(&self, id: usize, prefer: usize) -> Option<usize> {
        let first = id / PATTERNS * PARTS;
        let used = |n: usize| {
            (id / PATTERNS * PATTERNS..).take(PATTERNS).any(|other| other != id && self.song.patterns[other].is_some() && self.song.part_of(other) == first + n)
        };
        let own = |n: usize| self.song.patterns[id].is_some() && self.song.part_of(id) == first + n;
        let blank = |n: usize| self.song.parts[first + n].is_none() || own(n);
        part_order(prefer).find(|&n| !used(n) && blank(n)).or_else(|| part_order(prefer).find(|&n| !used(n)))
    }

    fn put_part(&mut self, at: usize, part: &Part) {
        self.song.parts[at] = Some(Arc::new(*part));
        self.send(Cmd::Part { part: at, data: Some(Box::new(*part)) });
        // Sus efectos se arman de nuevo: los que hubiera eran de la part anterior.
        self.send(Cmd::PartFx { part: at, fx: None });
        self.fx_ready[at] = false;
    }

    /// Vacía un pattern.
    pub(crate) fn clear_pattern(&mut self, id: usize) {
        self.song.patterns[id] = None;
        self.song.names[id].clear();
        self.song.colors[id] = 0;
        self.send_pattern(id);
    }

    fn instantiate(&mut self, plugin: u16) -> Option<Box<FxRt>> {
        if let Some(i) = self.vst_of(plugin) {
            return self.vst_instance(i);
        }
        let (sr, mb) = self.audio?;
        let (entry, factory) = (self.catalog.get(plugin)?, self.plugins.get(plugin as usize)?);
        match factory.instantiate(sr, mb) {
            Ok(instance) => Some(Box::new(FxRt::new(instance, entry))),
            Err(e) => {
                self.message = format!("{}: {e}", entry.id);
                None
            }
        }
    }

    /// Crea las instancias de plugins de una part y se las manda al RT (una
    /// sola vez, y sólo cuando el audio ya arrancó).
    pub(crate) fn ensure_fx(&mut self, part: usize) {
        if self.audio.is_none() || self.fx_ready[part] {
            return;
        }
        self.fx_ready[part] = true;
        let mut fx: Box<PartFx> = Box::default();
        for (track, slots) in fx.iter_mut().enumerate() {
            for (slot, place) in slots.iter_mut().enumerate() {
                let plugin = self.song.part(part).tracks[track].fx[slot];
                *place = self.instantiate(plugin);
                self.vst_prime(part, track, slot);
            }
        }
        self.send(Cmd::PartFx { part, fx: Some(fx) });
    }

    /// Cambió el plugin de un slot: avisa al RT con su instancia nueva.
    fn send_fx(&mut self, part: usize, track: usize, slot: usize) {
        let plugin = self.song.part(part).tracks[track].fx[slot];
        let rt = if self.fx_ready[part] && track < TRACKS { self.instantiate(plugin) } else { None };
        self.vst_prime(part, track, slot);
        let params = &self.song.part(part).tracks[track].params;
        let values = std::array::from_fn(|n| params[Param::fx(slot, n) as usize]);
        self.send(Cmd::Fx { part, track, slot, plugin, values, rt });
    }

    /// Enter en una página FX: siguiente plugin del registro (y "vacío").
    pub(crate) fn cycle_plugin(&mut self, slot: usize) {
        let (part, track) = (self.part_index(), self.track);
        let current = self.song.part(part).tracks[track].fx[slot];
        // Un VST no se cambia por el siguiente: enter abre su ventana.
        if let Some(i) = self.vst_of(current) {
            return self.vst_open(i, false);
        }
        let n = self.fx_native as u16;
        let next = match current {
            NO_FX if n > 0 => 0,
            c if c + 1 < n => c + 1,
            _ => NO_FX,
        };
        let _ = (part, track);
        self.set_fx(slot, next);
    }

    /// Para tests y host: carga un proyecto desde texto TOML.
    pub fn load_str(&mut self, text: &str, base_dir: &Path) -> Result<(), String> {
        let table: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
        self.load(&table, base_dir)
    }

    /// Cuántos samples hay en el pool.
    pub fn pool_len(&self) -> usize {
        self.pool.len()
    }
}

pub(crate) fn track_label(track: usize) -> String {
    if is_midi(track) { format!("M{}", track - TRACKS + 1) } else { format!("T{}", track + 1) }
}

pub(crate) fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[n as usize % 12], n as i32 / 12 - 1)
}

/// Ruta del sample relativa al directorio del proyecto, si se puede.
/// Cómo se nombra un sample en el archivo: relativo a la carpeta del
/// proyecto, también cuando está en una carpeta vecina (`../AUDIO/x.wav`),
/// para que el proyecto se pueda mover con lo que usa. Lo que queda lejos
/// (otro disco, otra rama del árbol) va con la ruta entera.
pub(crate) fn relative_source(source: &str, base_dir: &Path) -> String {
    /// Cuántas carpetas se sube, como mucho, para llegar al sample.
    const UP: usize = 3;
    if source.starts_with("builtin:") {
        return source.to_string();
    }
    let path = PathBuf::from(source);
    // Un archivo que falta se nombra por su carpeta, que sí puede estar.
    let abs = std::fs::canonicalize(&path).unwrap_or_else(|_| match (path.parent().and_then(|d| std::fs::canonicalize(d).ok()), path.file_name()) {
        (Some(dir), Some(name)) => dir.join(name),
        _ => path.clone(),
    });
    let base = std::fs::canonicalize(base_dir).unwrap_or_else(|_| base_dir.to_path_buf());
    if let Ok(inside) = abs.strip_prefix(&base) {
        return inside.to_string_lossy().into_owned();
    }
    let common = abs.components().zip(base.components()).take_while(|(a, b)| a == b).count();
    let up = base.components().count() - common;
    // Compartir sólo la raíz no es estar cerca.
    if abs.is_absolute() && common > 1 && up <= UP {
        let mut out: PathBuf = std::iter::repeat_n("..", up).collect();
        out.extend(abs.components().skip(common));
        return out.to_string_lossy().into_owned();
    }
    abs.to_string_lossy().into_owned()
}

/// Un sample que no está donde dice el proyecto (se movió o se renombró
/// una carpeta): se busca por su nombre en la carpeta del proyecto, en la
/// de arriba y en las que tienen adentro.
pub(crate) fn find_moved(path: &Path, base_dir: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    let subdirs = |dir: &Path| {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        found.sort();
        found
    };
    let mut dirs = vec![base_dir.join("samples"), base_dir.to_path_buf()];
    dirs.extend(subdirs(base_dir));
    if let Some(parent) = base_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        dirs.push(parent.to_path_buf());
        dirs.extend(subdirs(parent));
    }
    dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file())
}

/// Nombre libre en `dir` para copiar `from`: el mismo si no existe o si ya es
/// una copia igual; si no, con un número.
pub(crate) fn free_name(dir: &Path, from: &Path) -> PathBuf {
    let name = from.file_name().unwrap_or_default();
    let size = std::fs::metadata(from).map(|m| m.len()).ok();
    let (stem, ext) = (
        from.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        from.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default(),
    );
    let mut to = dir.join(name);
    let mut n = 2;
    while to.exists() && std::fs::metadata(&to).map(|m| m.len()).ok() != size {
        to = dir.join(format!("{stem}-{n}{ext}"));
        n += 1;
    }
    to
}
