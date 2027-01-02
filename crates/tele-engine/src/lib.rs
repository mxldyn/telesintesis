//! Motor de audio del telecomposer: dueño del transporte, procesa las máquinas
//! en orden, rutea MIDI entre máquinas y puertos externos, y mezcla.
//!
//! Nodos del router MIDI (ver [`Layout`]):
//! - fuentes: máquinas, el MIDI clock y los puertos de entrada externos;
//! - destinos: máquinas y puertos de salida externos.
//!
//! Entre máquinas el MIDI llega con un bloque de retardo (se conserva el frame
//! dentro del bloque), así el orden de proceso no importa y los ciclos valen.

pub mod clock;
pub mod metro;
pub mod midi;
pub mod mixer;
pub mod net;
pub mod session;

use clock::{ClockFollower, ClockSource, MachineClock};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use midi::{OutEvent, PortMsg};
use mixer::{CHANNELS, Dest, Mixer, OUT_PAIRS, Source, Stereo};
use rtrb::{Consumer, Producer, RingBuffer};
use std::error::Error;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tele_core::{AudioIn, BUSES, Machine, MidiBuffer, MidiMsg, ProcessContext, Transport};

/// Tamaño máximo del bloque interno; los buffers de cpal se parten en trozos.
pub const MAX_BLOCK: usize = 512;
/// Máximo de fuentes y de destinos del router.
pub const MAX_NODES: usize = 24;
/// Cuántas máquinas puede haber a la vez: lugares fijos del motor, cada uno
/// con una máquina o con [`Silent`].
pub const MACHINE_SLOTS: usize = 6;
/// Lugares de puertos MIDI del motor, de entrada y de salida: cada puerto
/// que se abre (al arrancar o después) ocupa uno hasta el final.
pub const MIDI_PORTS: usize = 8;
/// Salidas propias que una máquina puede sacar aparte de la principal (las
/// ocho pistas de audio de teletrack).
pub const SUB_OUTS: usize = 8;

/// El lugar de una máquina que no está: no suena ni toca nada.
pub struct Silent;

impl Machine for Silent {
    fn name(&self) -> &str {
        "—"
    }
    fn prepare(&mut self, _sample_rate: f32, _max_block: usize) {}
    fn process(&mut self, ctx: &mut ProcessContext) {
        ctx.out_l.fill(0.0);
        ctx.out_r.fill(0.0);
    }
}

/// Una máquina nueva para un lugar del motor (viaja aparte: es una caja).
pub struct MachineSwap {
    pub slot: usize,
    pub machine: Box<dyn Machine>,
}

/// Tempo más lento y más rápido que acepta el motor, en BPM.
pub const TEMPO_RANGE: (f64, f64) = (20.0, 300.0);
/// Lo más que se puede empujar el transporte (ver [`EngineCmd::Nudge`]).
pub const NUDGE_MAX: f64 = 0.1;
/// En cuánto tiempo (segundos) el empujón recorre casi dos tercios de lo
/// que le falta: entra rápido y se va asentando, y al soltarlo vuelve igual.
const NUDGE_EASE: f64 = 0.15;

/// Comandos del host hacia el motor.
#[derive(Debug, Clone, Copy)]
pub enum EngineCmd {
    Play,
    Stop,
    SetTempo(f64),
    /// A cuántos Hz va el la de referencia, para todas las máquinas.
    Tuning(f64),
    /// Empuja el transporte mientras dure: corre esa fracción más rápido
    /// (o, negativa, más lento) sin cambiar el tempo, para ponerlo a mano a
    /// la par de algo que suena afuera. 0 lo suelta. Siguiendo un clock de
    /// afuera o la sesión de la red no hace nada.
    Nudge(f64),
    /// El transporte sigue (o deja de seguir) a la sesión de tempo de la red
    /// (ver [`Engine::set_session`]).
    Link(bool),
    Route { src: usize, dst: usize, on: bool },
    /// Volumen 0..127 (100 = unidad) de un canal del mixer.
    Volume { channel: usize, value: u8 },
    Mute { channel: usize, on: bool },
    /// Pan 0..127 (64 = centro) de un canal del mixer.
    Pan { channel: usize, value: u8 },
    /// Banda del ecualizador del canal (0 = graves, 1 = medios, 2 = agudos):
    /// 0..127, 64 = no actúa (ver [`mixer::eq_gain`]).
    Eq { channel: usize, band: usize, value: u8 },
    /// Los cruces del ecualizador del canal (graves-medios y medios-agudos):
    /// 0..127, 64 = 250 Hz y 2,5 kHz (ver [`mixer::eq_cross_hz`]).
    EqCross { channel: usize, low: u8, high: u8 },
    /// Nivel 0..127 (100 = unidad) del envío `send` (0 = A, 1 = B).
    Send { channel: usize, send: usize, value: u8 },
    /// El envío `send` sale antes del fader (PRE) o después (POST).
    SendPre { channel: usize, send: usize, on: bool },
    /// Ganancia de entrada del canal, en dB (0 = no actúa). Ésta, `Output` y
    /// `FxParam` valen también para el principal, con [`mixer::MASTER`] como canal.
    Gain { channel: usize, db: f32 },
    /// De dónde toma audio el canal.
    Input { channel: usize, source: Source },
    /// A dónde sale el canal. Para el principal, su par de salidas físicas
    /// (`Dest::Out`).
    Output { channel: usize, dest: Dest },
    /// A dónde va el envío `send` del canal.
    SendDest { channel: usize, send: usize, dest: Dest },
    /// Parámetro (en unidades reales) de un efecto del canal.
    FxParam { channel: usize, slot: usize, param: usize, value: f32 },
    Master(u8),
    /// Salida de escucha (CUE): par físico (0 = principal) y nivel 0..127
    /// (100 = unidad).
    Cue { out: u8, level: u8 },
    /// El metrónomo: si suena, si sale por la escucha (CUE) o por el
    /// principal, y su nivel 0..127 (100 = unidad).
    Metronome { on: bool, cue: bool, level: u8 },
    /// El transporte sigue al clock que entra por un lugar de entrada
    /// (esclavo), o a su propio tempo con `None`. Siguiendo, play, stop y el
    /// tempo de acá no hacen nada.
    Sync(Option<u8>),
    /// De dónde toma el tiempo la máquina del lugar `slot`, y su tempo propio
    /// (para [`ClockSource::Internal`]).
    MachineClock { slot: usize, source: ClockSource, tempo: f64 },
    /// Qué salidas propias de la máquina del lugar `slot` se sacan aparte
    /// (bit `k` = la salida `k`): dejan de sonar por su salida principal y
    /// quedan como fuente del mixer ([`Layout::sub_source`]).
    Split { slot: usize, mask: u32 },
    /// Qué máquina (su lugar) trae el bus `bus` a las que escuchan a otras
    /// (ver [`AudioIn::buses`]); `None` = ninguna.
    Bus { bus: usize, slot: Option<u8> },
}

/// Cómo se numeran fuentes, destinos y canales del mixer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub machines: usize,
    pub ext_in: usize,
    pub ext_out: usize,
    /// Pares de entradas de audio externas (cada uno es un canal del mixer).
    pub audio_in: usize,
}

impl Layout {
    pub fn sources(&self) -> usize {
        self.machines + 1 + self.ext_in
    }
    pub fn destinations(&self) -> usize {
        self.machines + self.ext_out
    }
    pub fn clock_src(&self) -> usize {
        self.machines
    }
    pub fn ext_in_src(&self, k: usize) -> usize {
        self.machines + 1 + k
    }
    pub fn ext_out_dst(&self, k: usize) -> usize {
        self.machines + k
    }
    /// Fuentes de audio para el mixer: las máquinas y las entradas externas.
    pub fn audio_sources(&self) -> usize {
        self.machines + self.audio_in
    }
    /// La fuente del mixer que es la salida propia `out` de la máquina del
    /// lugar `slot` (ver [`EngineCmd::Split`]): van detrás de las principales.
    pub fn sub_source(&self, slot: usize, out: usize) -> Source {
        if slot >= self.machines || out >= SUB_OUTS {
            return Source::None;
        }
        Source::Machine((self.machines + slot * SUB_OUTS + out) as u8)
    }
}

pub struct EngineConfig {
    pub tempo: f64,
    pub machines: Vec<Box<dyn Machine>>,
    /// Una cola por puerto de entrada MIDI externo.
    pub midi_in: Vec<Consumer<PortMsg>>,
    /// Cola hacia el hilo de salida MIDI, y cuántos puertos tiene.
    pub midi_out: Option<Producer<OutEvent>>,
    pub midi_out_ports: usize,
    /// Pares de canales de entrada de la interfaz (0-based) para cada externa con audio.
    pub audio_inputs: Vec<[usize; 2]>,
}

/// Estado publicado por el motor para la UI (lectura sin locks).
pub struct Status {
    playing: AtomicBool,
    tempo: AtomicU64,
    beat: AtomicU64,
    peak: AtomicU64,
    callbacks: AtomicU64,
    /// Cortes (la interfaz se quedó sin audio a tiempo) desde que se miró.
    xruns: AtomicU64,
    /// La parte más alta del tiempo de un bloque que se fue en calcularlo,
    /// desde que se miró (1 = todo).
    load: AtomicU64,
    /// Lo mismo, para el medidor de la pantalla (que lo mira por su cuenta).
    load_shown: AtomicU64,
    /// Cuadros del último bloque que pidió la interfaz.
    block: AtomicU64,
    channels: AtomicU64,
    /// Por canal: izquierda, derecha.
    channel_peaks: Vec<[AtomicU64; 2]>,
    channel_in_peaks: Vec<[AtomicU64; 2]>,
    midi_in: AtomicU64,
    midi_out: AtomicU64,
    /// Pulsos de clock llegados por el puerto que se sigue.
    clock_in: AtomicU64,
    peers: AtomicU64,
    nudge: AtomicU64,
    /// Lo que ve cada máquina: suena, tempo, negra.
    machines: Vec<(AtomicBool, AtomicU64, AtomicU64)>,
}

/// Si un mensaje cuenta como actividad MIDI: todos menos el clock y el
/// active sensing, que llegan sin parar y taparían lo demás.
fn is_activity(msg: &MidiMsg) -> bool {
    !matches!(msg.data[0], 0xF8 | 0xFE)
}

fn load_f64(a: &AtomicU64) -> f64 {
    f64::from_bits(a.load(Ordering::Relaxed))
}

fn store_f64(a: &AtomicU64, v: f64) {
    a.store(v.to_bits(), Ordering::Relaxed);
}

impl Status {
    fn new() -> Self {
        Self {
            playing: AtomicBool::new(false),
            tempo: AtomicU64::new(0),
            beat: AtomicU64::new(0),
            peak: AtomicU64::new(0),
            callbacks: AtomicU64::new(0),
            xruns: AtomicU64::new(0),
            load: AtomicU64::new(0),
            load_shown: AtomicU64::new(0),
            block: AtomicU64::new(0),
            channels: AtomicU64::new(0),
            channel_peaks: (0..=CHANNELS).map(|_| [AtomicU64::new(0), AtomicU64::new(0)]).collect(),
            channel_in_peaks: (0..=CHANNELS).map(|_| [AtomicU64::new(0), AtomicU64::new(0)]).collect(),
            midi_in: AtomicU64::new(0),
            midi_out: AtomicU64::new(0),
            clock_in: AtomicU64::new(0),
            peers: AtomicU64::new(0),
            nudge: AtomicU64::new(0.0f64.to_bits()),
            machines: (0..MACHINE_SLOTS).map(|_| (AtomicBool::new(false), AtomicU64::new(0), AtomicU64::new(0))).collect(),
        }
    }
    pub fn playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }
    pub fn tempo(&self) -> f64 {
        load_f64(&self.tempo)
    }
    pub fn beat(&self) -> f64 {
        load_f64(&self.beat)
    }
    /// Pico de la salida del principal en el último callback (lineal, después
    /// de su volumen y antes del clip).
    pub fn peak(&self) -> f64 {
        load_f64(&self.peak)
    }
    /// Pico de un canal del mixer (después del fader) en el último callback.
    /// Con [`mixer::MASTER`], el del principal.
    pub fn channel_peak(&self, ch: usize) -> f64 {
        let [l, r] = self.channel_peak_lr(ch);
        l.max(r)
    }
    /// El mismo pico, de cada lado (izquierda, derecha): ahí se ve el pan.
    pub fn channel_peak_lr(&self, ch: usize) -> [f64; 2] {
        self.channel_peaks.get(ch).map_or([0.0; 2], |a| [load_f64(&a[0]), load_f64(&a[1])])
    }
    /// Pico de lo que entra a la cadena de un canal (después de su ganancia
    /// de entrada) en el último callback.
    pub fn channel_in_peak(&self, ch: usize) -> f64 {
        let [l, r] = self.channel_in_peak_lr(ch);
        l.max(r)
    }
    /// El pico de entrada de cada lado (izquierda, derecha).
    pub fn channel_in_peak_lr(&self, ch: usize) -> [f64; 2] {
        self.channel_in_peaks.get(ch).map_or([0.0; 2], |a| [load_f64(&a[0]), load_f64(&a[1])])
    }
    /// Cortes de audio desde la última vez que se preguntó (y vuelve a 0).
    pub fn take_xruns(&self) -> u64 {
        self.xruns.swap(0, Ordering::Relaxed)
    }
    /// La carga más alta del hilo de audio desde la última vez (y vuelve a
    /// 0): lo que tardó en calcular un bloque sobre lo que dura (1 = 100 %).
    pub fn take_load(&self) -> f64 {
        f64::from_bits(self.load.swap(0, Ordering::Relaxed))
    }
    /// Como [`take_load`](Self::take_load), pero para el medidor de CPU de
    /// la pantalla: no le quita la medida al resumen de la consola.
    pub fn take_load_shown(&self) -> f64 {
        f64::from_bits(self.load_shown.swap(0, Ordering::Relaxed))
    }
    /// Cuadros por bloque que está pidiendo la interfaz.
    pub fn block(&self) -> u64 {
        self.block.load(Ordering::Relaxed)
    }
    /// Mensajes MIDI recibidos de los puertos externos desde el arranque
    /// (sin el clock ni el active sensing). Si cambió, entró algo.
    pub fn midi_in(&self) -> u64 {
        self.midi_in.load(Ordering::Relaxed)
    }
    /// Mensajes MIDI mandados a los puertos externos desde el arranque
    /// (sin el clock).
    pub fn midi_out(&self) -> u64 {
        self.midi_out.load(Ordering::Relaxed)
    }
    /// Pulsos de clock recibidos por el puerto que sigue el transporte. Si
    /// cambió, está llegando clock.
    pub fn clock_in(&self) -> u64 {
        self.clock_in.load(Ordering::Relaxed)
    }
    /// Lo que ve la máquina del lugar `slot` (con su reloj): suena, tempo y
    /// negra. Sin datos, lo del composer.
    pub fn machine(&self, slot: usize) -> (bool, f64, f64) {
        match self.machines.get(slot) {
            Some((p, t, b)) if load_f64(t) > 0.0 => (p.load(Ordering::Relaxed), load_f64(t), load_f64(b)),
            _ => (self.playing(), self.tempo(), self.beat()),
        }
    }
    /// Cuántos más hay en la sesión de tempo de la red.
    /// Cuánto se está empujando el transporte (ver [`EngineCmd::Nudge`]):
    /// corre a `tempo() * (1.0 + nudge())`. 0 si no se lo empuja, o si el
    /// tiempo lo marca otro.
    pub fn nudge(&self) -> f64 {
        load_f64(&self.nudge)
    }
    pub fn peers(&self) -> u64 {
        self.peers.load(Ordering::Relaxed)
    }
    /// Callbacks de audio recibidos desde el arranque.
    pub fn callbacks(&self) -> u64 {
        self.callbacks.load(Ordering::Relaxed)
    }
    /// Canales del dispositivo de salida.
    pub fn channels(&self) -> u64 {
        self.channels.load(Ordering::Relaxed)
    }
}

/// Qué dispositivos de audio abrir, por nombre. Sin salida (o si la pedida no
/// está) se usa la del sistema; sin entrada (o si no está) no se abre
/// ninguna; sin frecuencia (o si la salida no la acepta, o no es la pedida) va
/// la del dispositivo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioConfig {
    pub output: Option<String>,
    pub input: Option<String>,
    pub sample_rate: Option<u32>,
    /// Cuadros por bloque que se le piden a la interfaz (sin pedir: los que
    /// tenga). Más grande aguanta más carga, con más latencia.
    pub buffer: Option<u32>,
}

/// Tamaños de buffer que se ofrecen.
pub const BUFFER_SIZES: [u32; 5] = [128, 256, 512, 1024, 2048];

/// Los dispositivos de audio que hay en el sistema.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioDevices {
    pub outputs: Vec<String>,
    pub inputs: Vec<String>,
    pub default_output: Option<String>,
}

/// Frecuencias de muestreo que se ofrecen, si el dispositivo las acepta.
pub const SAMPLE_RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];

fn device_name(device: &cpal::Device) -> Option<String> {
    device.description().ok().map(|d| d.to_string())
}

/// Cómo se nombra cada dispositivo de una lista de (nombre, canales): con su
/// nombre, y si hay dos que se llaman igual (una mesa que es a la vez
/// interfaz USB y parlante Bluetooth), con sus canales para distinguirlos.
fn labels(devices: &[(String, u16)]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(devices.len());
    for (name, channels) in devices {
        let label = match devices.iter().filter(|d| d.0 == *name).count() {
            1 => name.clone(),
            _ => format!("{name} · {channels} ch"),
        };
        let twins = out.iter().filter(|l| **l == label || l.starts_with(&format!("{label} #"))).count();
        out.push(if twins == 0 { label } else { format!("{label} #{}", twins + 1) });
    }
    out
}

/// Cuál de una lista de (nombre, canales) es el que se pidió: el de ese
/// rótulo, o si se pidió un nombre que tienen varios (una configuración de
/// antes de distinguirlos), el de más canales.
fn pick(devices: &[(String, u16)], want: &str) -> Option<usize> {
    labels(devices)
        .iter()
        .position(|l| l == want)
        .or_else(|| (0..devices.len()).filter(|&i| devices[i].0 == want).max_by_key(|&i| (devices[i].1, std::cmp::Reverse(i))))
}

fn out_channels(device: &cpal::Device) -> u16 {
    device.supported_output_configs().into_iter().flatten().map(|c| c.channels()).max().unwrap_or(0)
}

fn in_channels(device: &cpal::Device) -> u16 {
    device.supported_input_configs().into_iter().flatten().map(|c| c.channels()).max().unwrap_or(0)
}

/// Los dispositivos con nombre, cada uno con sus canales.
fn listed(devices: Option<impl Iterator<Item = cpal::Device>>, channels: fn(&cpal::Device) -> u16) -> (Vec<cpal::Device>, Vec<(String, u16)>) {
    devices.into_iter().flatten().filter_map(|d| Some(((device_name(&d)?, channels(&d)), d))).map(|(n, d)| (d, n)).unzip()
}

fn outputs(host: &cpal::Host) -> (Vec<cpal::Device>, Vec<(String, u16)>) {
    listed(host.output_devices().ok(), out_channels)
}

fn inputs(host: &cpal::Host) -> (Vec<cpal::Device>, Vec<(String, u16)>) {
    listed(host.input_devices().ok(), in_channels)
}

fn output_named(host: &cpal::Host, name: &str) -> Option<cpal::Device> {
    let (mut devices, names) = outputs(host);
    pick(&names, name).map(|i| devices.swap_remove(i))
}

fn input_named(host: &cpal::Host, name: &str) -> Option<cpal::Device> {
    let (mut devices, names) = inputs(host);
    pick(&names, name).map(|i| devices.swap_remove(i))
}

/// El rótulo de un dispositivo entre los de su lista.
fn label_of(device: &cpal::Device, (devices, names): &(Vec<cpal::Device>, Vec<(String, u16)>)) -> Option<String> {
    let id = device.id().ok()?;
    let i = devices.iter().position(|d| d.id().ok().as_ref() == Some(&id))?;
    labels(names).into_iter().nth(i)
}

/// Lista los dispositivos de entrada y de salida, cada uno con su rótulo.
pub fn audio_devices() -> AudioDevices {
    let host = cpal::default_host();
    let (outs, ins) = (outputs(&host), inputs(&host));
    AudioDevices {
        default_output: host.default_output_device().and_then(|d| label_of(&d, &outs)),
        outputs: labels(&outs.1),
        inputs: labels(&ins.1),
    }
}

/// Una interfaz de audio del sistema: su rótulo y cuántos canales tiene de
/// entrada y de salida (0 = no tiene de ésos).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioPort {
    pub name: String,
    pub ins: u16,
    pub outs: u16,
}

/// Todas las interfaces de audio que hay, se usen o no. Sólo las mira: no
/// abre ninguna ni les cambia nada.
pub fn audio_ports() -> Vec<AudioPort> {
    let host = cpal::default_host();
    let (outs, ins) = (outputs(&host).1, inputs(&host).1);
    let mut ports: Vec<AudioPort> = labels(&ins).into_iter().zip(&ins).map(|(name, d)| AudioPort { name, ins: d.1, outs: 0 }).collect();
    for (name, d) in labels(&outs).into_iter().zip(&outs) {
        match ports.iter_mut().find(|p| p.name == name) {
            Some(p) => p.outs = d.1,
            None => ports.push(AudioPort { name, ins: 0, outs: d.1 }),
        }
    }
    ports
}

/// Las frecuencias de [`SAMPLE_RATES`] que acepta un dispositivo de salida.
pub fn sample_rates(output: &str) -> Vec<u32> {
    let Some(device) = output_named(&cpal::default_host(), output) else { return Vec::new() };
    let ranges: Vec<_> = device.supported_output_configs().into_iter().flatten().filter(|c| c.sample_format() == cpal::SampleFormat::F32).collect();
    SAMPLE_RATES.into_iter().filter(|r| ranges.iter().any(|c| c.contains_rate(*r))).collect()
}

/// La configuración de salida: a la frecuencia pedida si el dispositivo la
/// acepta (con los canales de siempre, si se puede), o la suya.
fn output_config(device: &cpal::Device, rate: Option<u32>) -> Result<cpal::StreamConfig, Box<dyn Error>> {
    let default = device.default_output_config()?;
    if default.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!("formato de salida no soportado: {:?}", default.sample_format()).into());
    }
    if let Some(rate) = rate.filter(|r| *r != default.sample_rate()) {
        let fits = device.supported_output_configs()?.filter(|c| c.sample_format() == cpal::SampleFormat::F32 && c.contains_rate(rate));
        if let Some(range) = fits.max_by_key(|c| (c.channels() == default.channels(), c.channels())) {
            return Ok(range.with_sample_rate(rate).config());
        }
    }
    Ok(default.config())
}

pub struct Engine {
    /// Sin interfaz: el audio se pide con [`Engine::render`].
    offline: bool,
    /// Salida y entrada abiertas.
    streams: Option<(cpal::Stream, Option<cpal::Stream>)>,
    /// El estado de tiempo real. Lo usa el callback de audio; desde acá sólo
    /// se toca con los dispositivos cerrados, al cambiarlos.
    rt: Arc<Mutex<Rt>>,
    audio_inputs: Vec<[usize; 2]>,
    cmds: Producer<EngineCmd>,
    fx: Producer<FxSet>,
    trash: Consumer<Box<dyn teleplug::Instance>>,
    swaps: Producer<MachineSwap>,
    old_machines: Consumer<Box<dyn Machine>>,
    ports: Producer<NewPort>,
    status: Arc<Status>,
    pub layout: Layout,
    pub sample_rate: f32,
    pub device_name: String,
    /// Canales de la entrada abierta (0 = sin entrada).
    pub in_channels: usize,
    /// Lo que quedó abierto: la salida, la entrada elegida (si está) y la frecuencia.
    pub audio: AudioConfig,
    /// Por qué no se abrió la entrada de audio, si se pidió y falló.
    pub input_error: Option<String>,
    /// Por qué no se pudo abrir lo que se pidió la última vez (y se abrió la
    /// salida del sistema en su lugar).
    pub audio_error: Option<String>,
}

impl Engine {
    /// Abre los dispositivos de `audio` y empieza a procesar.
    pub fn start(cfg: EngineConfig, audio: &AudioConfig) -> Result<Self, Box<dyn Error>> {
        let mut engine = Self::closed(cfg)?;
        engine.reopen(audio)?;
        Ok(engine)
    }

    /// Un motor que no abre ninguna interfaz: el audio se pide a mano con
    /// [`Engine::render`], a 48 kHz. Muestra una salida de mentira, `device`.
    pub fn start_offline(cfg: EngineConfig, device: &str) -> Result<Self, Box<dyn Error>> {
        let mut engine = Self::closed(cfg)?;
        engine.offline = true;
        engine.device_name = device.to_string();
        engine.audio.output = Some(device.to_string());
        engine.status.channels.store(2, Ordering::Relaxed);
        Ok(engine)
    }

    /// Calcula lo que sigue en `data` (intercalado, `channels` canales). Sólo
    /// para un motor sin interfaz; con una abierta no hace nada.
    pub fn render(&mut self, data: &mut [f32], channels: usize) {
        data.fill(0.0);
        if self.offline {
            self.rt.lock().unwrap_or_else(|e| e.into_inner()).render(data, channels);
        }
    }

    /// Las interfaces que se muestran: las del sistema, o sin interfaz
    /// abierta (ver [`Engine::start_offline`]) sólo la de mentira.
    pub fn ports(&self) -> Vec<AudioPort> {
        if self.offline {
            return vec![AudioPort { name: self.device_name.clone(), ins: 0, outs: 2 }];
        }
        audio_ports()
    }

    fn closed(cfg: EngineConfig) -> Result<Self, Box<dyn Error>> {
        let layout = Layout {
            machines: cfg.machines.len(),
            ext_in: MIDI_PORTS.max(cfg.midi_in.len()),
            ext_out: MIDI_PORTS.max(cfg.midi_out_ports),
            audio_in: cfg.audio_inputs.len(),
        };
        if layout.sources() > MAX_NODES || layout.destinations() > MAX_NODES {
            return Err(format!("demasiados nodos MIDI (máximo {MAX_NODES})").into());
        }
        let audio_inputs = cfg.audio_inputs.clone();
        // La frecuencia de verdad se sabe al abrir la salida.
        let sample_rate = 48_000.0;
        let mut rt = Rt::new(cfg, layout, sample_rate, None, 0);
        let status = Arc::clone(&rt.status);
        let (cmds, cmd_rx) = RingBuffer::new(1024);
        rt.cmds = Some(cmd_rx);
        // Lugar para rearmar dos veces todos los efectos: los de los canales y los del principal.
        let (fx, fx_rx) = RingBuffer::new((CHANNELS + 1) * mixer::FX_SLOTS * 2);
        let (trash_tx, trash) = RingBuffer::new((CHANNELS + 1) * mixer::FX_SLOTS * 2);
        rt.fx = Some((fx_rx, trash_tx));
        let (swaps, swaps_rx) = RingBuffer::new(MACHINE_SLOTS * 2);
        let (old_tx, old_machines) = RingBuffer::new(MACHINE_SLOTS * 2);
        rt.swaps = Some((swaps_rx, old_tx));
        let (ports, ports_rx) = RingBuffer::new(MIDI_PORTS * 2);
        rt.new_ports = Some(ports_rx);
        Ok(Self {
            offline: false,
            streams: None,
            rt: Arc::new(Mutex::new(rt)),
            audio_inputs,
            cmds,
            fx,
            trash,
            swaps,
            old_machines,
            ports,
            status,
            layout,
            sample_rate,
            device_name: String::new(),
            in_channels: 0,
            audio: AudioConfig::default(),
            input_error: None,
            audio_error: None,
        })
    }

    /// Cierra los dispositivos y abre los de `audio`, sin perder el estado de
    /// las máquinas ni del mixer. Si no se puede, abre la salida del sistema y
    /// deja el motivo en `audio_error`; el error es que ni ésa abrió.
    pub fn reopen(&mut self, audio: &AudioConfig) -> Result<(), Box<dyn Error>> {
        if self.offline {
            return Ok(());
        }
        self.streams = None;
        self.audio_error = None;
        let Err(e) = self.open(audio) else { return Ok(()) };
        if *audio == AudioConfig::default() {
            return Err(e);
        }
        self.streams = None;
        self.open(&AudioConfig::default())?;
        self.audio_error = Some(e.to_string());
        Ok(())
    }

    fn open(&mut self, want: &AudioConfig) -> Result<(), Box<dyn Error>> {
        let host = cpal::default_host();
        let named = want.output.as_deref().and_then(|name| output_named(&host, name));
        // La frecuencia pedida es para la salida pedida: si no está, la del
        // sistema queda a la frecuencia que tenga.
        let rate = want.sample_rate.filter(|_| named.is_some() || want.output.is_none());
        let device = named.or_else(|| host.default_output_device()).ok_or("no hay dispositivo de salida de audio")?;
        let mut config = output_config(&device, rate)?;
        config.buffer_size = buffer_size(&device, want.buffer);
        let sample_rate = config.sample_rate as f32;
        let channels = config.channels as usize;

        // Entrada de audio: sólo si se eligió una, está conectada y hay
        // pares de entradas que alguien pueda usar.
        let input_device = want.input.as_deref().and_then(|name| input_named(&host, name));
        let input_name = input_device.as_ref().and_then(|d| label_of(d, &inputs(&host)));
        let mut input = None;
        let mut audio_rx = None;
        let mut in_channels = 0;
        self.input_error = None;
        let out_id = device.id().ok();
        if let Some(device) = input_device.filter(|_| !self.audio_inputs.is_empty()) {
            // Con la misma interfaz, sus cortes ya los cuenta la salida (CoreAudio
            // avisa la sobrecarga del dispositivo entero, a las dos).
            let status = (device.id().ok() != out_id).then(|| Arc::clone(&self.status));
            match open_input(&device, sample_rate, config.buffer_size, status) {
                Ok((stream, rx, ch)) => {
                    input = Some(stream);
                    audio_rx = Some(rx);
                    in_channels = ch;
                }
                Err(e) => self.input_error = Some(e),
            }
        }

        // Los dispositivos de antes ya se cerraron: nadie más tiene el estado.
        self.rt.lock().unwrap_or_else(|e| e.into_inner()).set_audio(sample_rate, audio_rx, in_channels);
        self.status.channels.store(channels as u64, Ordering::Relaxed);
        let rt = Arc::clone(&self.rt);
        let (status, errors) = (Arc::clone(&self.status), Arc::clone(&self.status));
        let stream = device.build_output_stream(
            config,
            move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                // Cuánto del tiempo del bloque se va en calcularlo.
                let start = Instant::now();
                // Cuánto falta para que suene lo que se calcula ahora.
                let stamp = info.timestamp();
                let delay = Some(stamp.playback.duration_since(stamp.callback).as_secs_f64()).filter(|d| *d > 0.0);
                match rt.try_lock() {
                    Ok(mut rt) => {
                        rt.out_delay = delay;
                        rt.render(data, channels)
                    }
                    Err(_) => data.fill(0.0),
                }
                let frames = data.len() / channels.max(1);
                let load = start.elapsed().as_secs_f64() * sample_rate as f64 / frames.max(1) as f64;
                status.block.store(frames as u64, Ordering::Relaxed);
                for peak in [&status.load, &status.load_shown] {
                    if load > load_f64(peak) {
                        store_f64(peak, load);
                    }
                }
            },
            move |err| count_error(&errors, "error de audio", err),
            None,
        )?;
        stream.play()?;
        self.streams = Some((stream, input));
        self.sample_rate = sample_rate;
        self.in_channels = in_channels;
        self.device_name = label_of(&device, &outputs(&host)).or_else(|| device_name(&device)).unwrap_or_default();
        let buffer = match config.buffer_size {
            cpal::BufferSize::Fixed(n) => Some(n),
            cpal::BufferSize::Default => None,
        };
        self.audio = AudioConfig { output: Some(self.device_name.clone()), input: input_name, sample_rate: Some(config.sample_rate), buffer };
        Ok(())
    }

    /// Pone (o saca, con `None`) un efecto en un canal. La instancia se crea
    /// acá afuera; el hilo de audio sólo la recibe.
    pub fn set_fx(&mut self, channel: usize, slot: usize, instance: Option<Box<dyn teleplug::Instance>>) {
        let _ = self.fx.push(FxSet { channel, slot, instance });
    }

    /// Libera los efectos que el hilo de audio reemplazó. Llamar cada tanto
    /// desde la UI.
    pub fn collect_trash(&mut self) {
        while self.trash.pop().is_ok() {}
        while self.old_machines.pop().is_ok() {}
    }

    /// Pone otra máquina en el lugar `slot` (con [`Silent`] lo deja vacío). La
    /// máquina viene lista (`prepare` hecho); la anterior se libera acá, no en
    /// el hilo de audio. `false` si el lugar no existe o la cola está llena.
    pub fn set_machine(&mut self, slot: usize, machine: Box<dyn Machine>) -> bool {
        slot < self.layout.machines && self.swaps.push(MachineSwap { slot, machine }).is_ok()
    }

    /// La sesión de tempo de la red que el transporte puede seguir (con
    /// [`EngineCmd::Link`]). Se pone una vez, al arrancar.
    pub fn set_session(&mut self, session: Box<dyn session::Session>) {
        self.rt.lock().unwrap_or_else(|e| e.into_inner()).session = Some(session);
    }

    pub fn send(&mut self, cmd: EngineCmd) {
        let _ = self.cmds.push(cmd);
    }

    /// Pone a escuchar el lugar de entrada `slot` (que tiene que estar libre:
    /// un puerto recién abierto). `false` si no existe o la cola está llena.
    pub fn add_midi_in(&mut self, slot: usize, rx: Consumer<PortMsg>) -> bool {
        slot < self.layout.ext_in && self.ports.push(NewPort { slot, rx }).is_ok()
    }

    pub fn status(&self) -> &Status {
        &self.status
    }
}

type InputStream = (cpal::Stream, Consumer<f32>, usize);

/// Un corte se cuenta (lo informa la UI, de a un resumen); lo demás se
/// escribe. No se escribe nada por corte: eso pasa en el hilo de audio.
fn count_error(status: &Status, what: &str, err: cpal::Error) {
    if err.kind() == cpal::ErrorKind::Xrun {
        status.xruns.fetch_add(1, Ordering::Relaxed);
    } else {
        eprintln!("{what}: {err}");
    }
}

/// El tamaño de bloque a pedir: el elegido, dentro de lo que acepta la
/// interfaz; sin elegir, el que tenga.
fn buffer_size(device: &cpal::Device, want: Option<u32>) -> cpal::BufferSize {
    let Some(n) = want else { return cpal::BufferSize::Default };
    match device.default_output_config().map(|c| *c.buffer_size()) {
        Ok(cpal::SupportedBufferSize::Range { min, max }) => cpal::BufferSize::Fixed(n.clamp(min, max)),
        _ => cpal::BufferSize::Fixed(n),
    }
}

fn open_input(device: &cpal::Device, rate: f32, buffer: cpal::BufferSize, status: Option<Arc<Status>>) -> Result<InputStream, String> {
    let supported = device.default_input_config().map_err(|e| e.to_string())?;
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!("formato de entrada no soportado: {:?}", supported.sample_format()));
    }
    let mut config = supported.config();
    config.sample_rate = rate as u32;
    config.buffer_size = buffer;
    let ch = config.channels as usize;
    // Un segundo de colchón; el lado de salida descarta lo que sobre.
    let (mut tx, rx) = RingBuffer::<f32>::new(rate as usize * ch);
    let stream = device
        .build_input_stream(
            config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                for &x in data {
                    if tx.push(x).is_err() {
                        break;
                    }
                }
            },
            move |err| match &status {
                Some(s) => count_error(s, "error de entrada de audio", err),
                None if err.kind() == cpal::ErrorKind::Xrun => {}
                None => eprintln!("error de entrada de audio: {err}"),
            },
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rx, ch))
}

/// Recorte suave del master: lineal hasta 0.9, luego satura hacia 1.0.
#[inline]
fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.9;
    let a = x.abs();
    if a <= KNEE { x } else { x.signum() * (KNEE + (1.0 - KNEE) * ((a - KNEE) / (1.0 - KNEE)).tanh()) }
}

/// Cambio de efecto en un canal (viaja aparte: lleva una instancia).
pub struct FxSet {
    pub channel: usize,
    pub slot: usize,
    pub instance: Option<Box<dyn teleplug::Instance>>,
}

/// Un puerto de entrada recién abierto, para un lugar libre del motor.
pub struct NewPort {
    pub slot: usize,
    pub rx: Consumer<PortMsg>,
}

type FxQueues = (Consumer<FxSet>, Producer<Box<dyn teleplug::Instance>>);
type SwapQueues = (Consumer<MachineSwap>, Producer<Box<dyn Machine>>);

/// Estado que vive dentro del callback de audio. También se puede manejar
/// offline (tests) con [`Rt::process_block`].
pub struct Rt {
    machines: Vec<Box<dyn Machine>>,
    cmds: Option<Consumer<EngineCmd>>,
    status: Arc<Status>,
    layout: Layout,
    transport: Transport,
    prev_playing: bool,
    last_tick: i64,
    mixer: Mixer,
    /// Salida de cada máquina en el bloque actual y, detrás, sus salidas
    /// propias (`SUB_OUTS` por máquina; en silencio las que no se apartaron).
    machine_audio: Vec<Stereo>,
    /// Qué salidas propias tiene apartadas cada máquina.
    splits: Vec<u32>,
    /// Qué máquina trae cada bus, y su audio de este bloque (ver [`EngineCmd::Bus`]).
    buses: [Option<usize>; BUSES],
    bus_audio: Vec<Stereo>,
    /// Escucha previa de las máquinas: se suma a un par físico.
    cue: Box<Stereo>,
    cue_out: usize,
    cue_level: f32,
    metro: metro::Metronome,
    metro_buf: Vec<f32>,
    ext_audio: Vec<Stereo>,
    fx: Option<FxQueues>,
    swaps: Option<SwapQueues>,
    midi_in: Vec<Option<Consumer<PortMsg>>>,
    new_ports: Option<Consumer<NewPort>>,
    /// El clock que llega por cada lugar de entrada.
    followers: Vec<ClockFollower>,
    /// Lo que cada seguidor da para el bloque actual.
    port_clock: Vec<Transport>,
    /// El lugar de entrada cuyo clock sigue el transporte.
    sync: Option<usize>,
    /// Cuánto se empuja el transporte (ver [`EngineCmd::Nudge`]).
    nudge: f64,
    /// Lo que se lo empuja ahora: va hacia `nudge` de a poco.
    nudge_now: f64,
    /// La afinación del proyecto: la recibe también la máquina que llega después.
    a4: f32,
    /// La sesión de tempo de la red, si el transporte la sigue (`link`), lo
    /// que se le va a pedir y por dónde va en este callback.
    session: Option<Box<dyn session::Session>>,
    link: bool,
    want: session::Want,
    follower: session::Follower,
    block_offset: usize,
    /// Cuánto falta para que suene lo de este callback, si la interfaz lo dice.
    out_delay: Option<f64>,
    /// El reloj de cada máquina y el transporte que le toca en este bloque.
    clocks: Vec<MachineClock>,
    machine_transport: Vec<Transport>,
    ext_in: Vec<MidiBuffer>,
    clock: MidiBuffer,
    inbuf: MidiBuffer,
    machine_out: Vec<MidiBuffer>,
    machine_prev: Vec<MidiBuffer>,
    midi_out: Option<Producer<OutEvent>>,
    routes: [[bool; MAX_NODES]; MAX_NODES],
    audio_rx: Option<Consumer<f32>>,
    in_channels: usize,
    audio_inputs: Vec<[usize; 2]>,
    in_scratch: Vec<f32>,
    /// Suena por una interfaz (no offline).
    realtime: bool,
}

impl Rt {
    /// Arma el estado RT (reserva todo acá, fuera del hilo de audio).
    pub fn new(
        cfg: EngineConfig,
        layout: Layout,
        sample_rate: f32,
        audio_rx: Option<Consumer<f32>>,
        in_channels: usize,
    ) -> Self {
        let mut machines = cfg.machines;
        for m in machines.iter_mut() {
            m.prepare(sample_rate, MAX_BLOCK);
        }
        let n = machines.len();
        let status = Arc::new(Status::new());
        // Por defecto cada fuente entra por su canal, en orden.
        let mut mixer = Mixer::new();
        for ch in 0..layout.audio_sources().min(CHANNELS) {
            let source = if ch < n { Source::Machine(ch as u8) } else { Source::ExtIn((ch - n) as u8) };
            mixer.set_source(ch, source);
        }
        store_f64(&status.tempo, cfg.tempo);
        let transport = Transport { sample_rate, tempo: cfg.tempo, playing: false, beat: 0.0, beats_per_frame: 0.0 };
        let mut midi_in: Vec<Option<Consumer<PortMsg>>> = cfg.midi_in.into_iter().map(Some).collect();
        midi_in.resize_with(layout.ext_in.max(midi_in.len()), || None);
        Self {
            machines,
            cmds: None,
            status,
            layout,
            transport,
            prev_playing: false,
            last_tick: -1,
            mixer,
            machine_audio: vec![[[0.0; MAX_BLOCK]; 2]; n * (1 + SUB_OUTS)],
            splits: vec![0; n],
            buses: [None; BUSES],
            bus_audio: vec![[[0.0; MAX_BLOCK]; 2]; BUSES],
            cue: Box::new([[0.0; MAX_BLOCK]; 2]),
            cue_out: 0,
            cue_level: 1.0,
            metro: metro::Metronome::default(),
            metro_buf: vec![0.0; MAX_BLOCK],
            ext_audio: vec![[[0.0; MAX_BLOCK]; 2]; layout.audio_in],
            fx: None,
            swaps: None,
            followers: vec![ClockFollower::default(); midi_in.len()],
            port_clock: vec![transport; midi_in.len()],
            ext_in: (0..midi_in.len()).map(|_| MidiBuffer::default()).collect(),
            midi_in,
            new_ports: None,
            sync: None,
            session: None,
            link: false,
            nudge: 0.0,
            nudge_now: 0.0,
            a4: tele_core::A4 as f32,
            want: session::Want::default(),
            follower: session::Follower::default(),
            block_offset: 0,
            out_delay: None,
            clocks: vec![MachineClock::default(); n],
            machine_transport: vec![transport; n],
            clock: MidiBuffer::default(),
            inbuf: MidiBuffer::default(),
            machine_out: (0..n).map(|_| MidiBuffer::default()).collect(),
            machine_prev: (0..n).map(|_| MidiBuffer::default()).collect(),
            midi_out: cfg.midi_out,
            routes: [[false; MAX_NODES]; MAX_NODES],
            audio_rx,
            in_channels,
            audio_inputs: cfg.audio_inputs,
            in_scratch: vec![0.0; MAX_BLOCK * in_channels.max(1)],
            realtime: false,
        }
    }

    /// Cambian los dispositivos: la frecuencia de muestreo y la cola por la
    /// que llega la entrada de audio (con cuántos canales).
    pub fn set_audio(&mut self, sample_rate: f32, audio_rx: Option<Consumer<f32>>, in_channels: usize) {
        if sample_rate != self.transport.sample_rate {
            self.transport.sample_rate = sample_rate;
            for m in self.machines.iter_mut() {
                m.prepare(sample_rate, MAX_BLOCK);
            }
        }
        // Se abrió una interfaz: de acá en más se suena en vivo.
        self.realtime = true;
        for m in self.machines.iter_mut() {
            m.realtime(true);
        }
        if let Some(session) = self.session.as_mut() {
            session.reset();
        }
        self.audio_rx = audio_rx;
        self.in_channels = in_channels;
        self.in_scratch = vec![0.0; MAX_BLOCK * in_channels.max(1)];
        // Lo último que entró por la interfaz de antes no se repite.
        for buf in self.ext_audio.iter_mut() {
            *buf = [[0.0; MAX_BLOCK]; 2];
        }
    }

    /// El transporte sigue a la sesión de tempo de la red.
    fn following(&self) -> bool {
        self.link && self.session.is_some() && self.sync.is_none()
    }

    pub fn apply(&mut self, cmd: EngineCmd) {
        match cmd {
            // Siguiendo un clock de afuera, el transporte lo maneja él.
            EngineCmd::Play | EngineCmd::Stop | EngineCmd::SetTempo(_) if self.sync.is_some() => {}
            // En una sesión de la red, se le piden a ella: valen para todos.
            EngineCmd::Play if self.following() => self.want.play = Some(true),
            EngineCmd::Stop if self.following() => self.want.play = Some(false),
            EngineCmd::SetTempo(t) if self.following() => self.want.tempo = Some(t.clamp(TEMPO_RANGE.0, TEMPO_RANGE.1)),
            EngineCmd::Link(on) => {
                self.link = on;
                self.follower = session::Follower::default();
                // Al sumarse, el tempo de acá es el que se propone; no se
                // arranca ni se para a nadie.
                self.want = session::Want { play: None, tempo: on.then_some(self.transport.tempo) };
                self.status.peers.store(0, Ordering::Relaxed);
            }
            EngineCmd::Play => {
                self.transport.playing = true;
                self.transport.beat = 0.0;
            }
            EngineCmd::Stop => self.transport.playing = false,
            EngineCmd::SetTempo(t) => self.transport.tempo = t.clamp(TEMPO_RANGE.0, TEMPO_RANGE.1),
            EngineCmd::Tuning(a4) => {
                let (low, high) = tele_core::A4_RANGE;
                self.a4 = if a4.is_finite() { a4.clamp(low, high) as f32 } else { tele_core::A4 as f32 };
                for m in self.machines.iter_mut() {
                    m.tuning(self.a4);
                }
            }
            EngineCmd::Nudge(by) => self.nudge = if by.is_finite() { by.clamp(-NUDGE_MAX, NUDGE_MAX) } else { 0.0 },
            EngineCmd::Sync(port) => self.sync = port.map(usize::from).filter(|&k| k < self.followers.len()),
            EngineCmd::MachineClock { slot, source, tempo } => {
                if let Some(clock) = self.clocks.get_mut(slot) {
                    let now = self.machine_transport.get(slot).copied().unwrap_or(self.transport);
                    clock.set(source, tempo, &now);
                }
            }
            EngineCmd::Split { slot, mask } => {
                if let Some(m) = self.machines.get_mut(slot) {
                    let n = self.layout.machines;
                    // Lo que deja de apartarse no se queda sonando en el canal.
                    for k in (0..SUB_OUTS).filter(|k| (self.splits[slot] & !mask) >> k & 1 != 0) {
                        self.machine_audio[n + slot * SUB_OUTS + k] = [[0.0; MAX_BLOCK]; 2];
                    }
                    self.splits[slot] = mask;
                    m.split(mask);
                }
            }
            EngineCmd::Bus { bus, slot } => {
                if let Some(b) = self.buses.get_mut(bus) {
                    *b = slot.map(usize::from).filter(|&s| s < self.layout.machines);
                }
            }
            EngineCmd::Route { src, dst, on } => {
                if src < MAX_NODES && dst < MAX_NODES {
                    self.routes[src][dst] = on;
                }
            }
            EngineCmd::Volume { channel, value } => self.mixer.set_volume(channel, value as f32 / 100.0),
            EngineCmd::Mute { channel, on } => self.mixer.set_mute(channel, on),
            EngineCmd::Pan { channel, value } => {
                let pan = if value == 64 { 0.5 } else { value.min(127) as f32 / 127.0 };
                self.mixer.set_pan(channel, pan);
            }
            EngineCmd::Eq { channel, band, value } => self.mixer.set_eq(channel, band, mixer::eq_gain(value)),
            EngineCmd::EqCross { channel, low, high } => {
                self.mixer.set_eq_cross(channel, mixer::eq_cross_hz(low, teleplug::eq3::LOW_HZ), mixer::eq_cross_hz(high, teleplug::eq3::HIGH_HZ));
            }
            EngineCmd::Send { channel, send, value } => self.mixer.set_send(channel, send, value as f32 / 100.0),
            EngineCmd::SendPre { channel, send, on } => self.mixer.set_send_pre(channel, send, on),
            EngineCmd::Gain { channel, db } => self.mixer.set_gain(channel, 10f32.powf(db.clamp(-96.0, 48.0) / 20.0)),
            EngineCmd::Input { channel, source } => self.mixer.set_source(channel, source),
            EngineCmd::Output { channel, dest } => self.mixer.set_output(channel, dest),
            EngineCmd::SendDest { channel, send, dest } => self.mixer.set_send_dest(channel, send, dest),
            EngineCmd::FxParam { channel, slot, param, value } => self.mixer.set_fx_param(channel, slot, param, value),
            EngineCmd::Master(v) => self.mixer.set_master(v as f32 / 100.0),
            EngineCmd::Cue { out, level } => {
                self.cue_out = out as usize;
                self.cue_level = level.min(127) as f32 / 100.0;
            }
            EngineCmd::Metronome { on, cue, level } => {
                (self.metro.on, self.metro.cue, self.metro.level) = (on, cue, level.min(127) as f32 / 100.0);
            }
        }
    }

    /// Cambia la máquina de un lugar: lo que quedaba sonando o por mandar de
    /// la anterior se corta, y ella se va por la cola para liberarse afuera.
    pub fn swap_machine(&mut self, swap: MachineSwap) {
        let Some(slot) = self.machines.get_mut(swap.slot) else { return };
        let mut machine = swap.machine;
        machine.realtime(self.realtime);
        machine.split(self.splits[swap.slot]);
        machine.tuning(self.a4);
        let old = std::mem::replace(slot, machine);
        self.machine_out[swap.slot].clear();
        self.machine_prev[swap.slot].clear();
        if let Some((_, trash)) = self.swaps.as_mut() {
            let _ = trash.push(old);
        }
    }

    /// Pone un efecto en un canal y devuelve el que estaba.
    pub fn set_fx(&mut self, set: FxSet) -> Option<Box<dyn teleplug::Instance>> {
        self.mixer.set_fx(set.channel, set.slot, set.instance)
    }

    fn render(&mut self, data: &mut [f32], channels: usize) {
        while let Some(cmd) = self.cmds.as_mut().and_then(|c| c.pop().ok()) {
            self.apply(cmd);
        }
        while let Some(swap) = self.swaps.as_mut().and_then(|(rx, _)| rx.pop().ok()) {
            self.swap_machine(swap);
        }
        while let Some(port) = self.new_ports.as_mut().and_then(|rx| rx.pop().ok()) {
            self.add_port(port);
        }
        while let Some(set) = self.fx.as_mut().and_then(|(rx, _)| rx.pop().ok()) {
            if let Some(old) = self.set_fx(set)
                && let Some((_, trash)) = self.fx.as_mut()
            {
                // Se libera en la UI; si la cola está llena se pierde acá (raro).
                let _ = trash.push(old);
            }
        }

        let total_frames = data.len() / channels.max(1);
        let sr = self.transport.sample_rate as f64;
        // El MIDI externo sale con un buffer de retardo: así nunca llega tarde
        // y queda alineado con el audio, que también sale un buffer después.
        let base = Instant::now() + Duration::from_secs_f64(total_frames as f64 / sr);
        self.mixer.clear_peaks();
        if self.following() {
            let delay = self.out_delay.unwrap_or(total_frames as f64 / sr);
            let want = std::mem::take(&mut self.want);
            if let Some(session) = self.session.as_mut() {
                let line = session.begin(total_frames, sr as f32, delay, want);
                self.follower.begin(line, sr as f32);
                self.status.peers.store(line.peers, Ordering::Relaxed);
            }
        }
        let mut offset = 0;
        while offset < total_frames {
            let mut frames = (total_frames - offset).min(MAX_BLOCK);
            if self.following() {
                // Esperando el compás de los demás, se arranca en el cuadro justo.
                frames = frames.min(self.follower.until_start(offset).unwrap_or(frames));
            }
            self.block_offset = offset;
            self.process_block(frames, base + Duration::from_secs_f64(offset as f64 / sr));
            let chunk = &mut data[offset * channels..(offset + frames) * channels];
            // Cada par de salidas físicas que el dispositivo tenga.
            let pairs = channels.div_ceil(2).min(OUT_PAIRS);
            for (i, frame) in chunk.chunks_exact_mut(channels).enumerate() {
                frame.fill(0.0);
                for pair in 0..pairs {
                    let (l, r) = self.mixer.out(pair);
                    frame[pair * 2] = soft_clip(l[i]);
                    if pair * 2 + 1 < channels {
                        frame[pair * 2 + 1] = soft_clip(r[i]);
                    }
                }
            }
            offset += frames;
        }

        let s = &self.status;
        store_f64(&s.peak, self.mixer.peak(mixer::MASTER) as f64);
        for (ch, a) in s.channel_peaks.iter().enumerate() {
            let peaks = self.mixer.peaks(ch);
            store_f64(&a[0], peaks[0] as f64);
            store_f64(&a[1], peaks[1] as f64);
        }
        for (ch, a) in s.channel_in_peaks.iter().enumerate() {
            let peaks = self.mixer.in_peaks(ch);
            store_f64(&a[0], peaks[0] as f64);
            store_f64(&a[1], peaks[1] as f64);
        }
        s.callbacks.fetch_add(1, Ordering::Relaxed);
        s.playing.store(self.transport.playing, Ordering::Relaxed);
        store_f64(&s.tempo, self.transport.tempo);
        store_f64(&s.nudge, if self.sync.is_none() && !self.following() { self.nudge_now } else { 0.0 });
        store_f64(&s.beat, self.transport.beat);
        for ((playing, tempo, beat), t) in s.machines.iter().zip(&self.machine_transport) {
            playing.store(t.playing, Ordering::Relaxed);
            store_f64(tempo, t.tempo);
            store_f64(beat, t.beat);
        }
        if let Some(k) = self.sync {
            s.clock_in.store(self.followers[k].seen(), Ordering::Relaxed);
        }
    }

    /// Un puerto de entrada recién abierto. Sólo va a un lugar libre: el
    /// que estaba no se suelta en el hilo de audio.
    pub fn add_port(&mut self, port: NewPort) {
        if let Some(slot @ None) = self.midi_in.get_mut(port.slot) {
            *slot = Some(port.rx);
        }
    }

    /// Lo que entró por los puertos, el clock de cada uno, el transporte (si
    /// sigue a uno) y el MIDI clock que sale.
    fn gather_midi(&mut self, frames: usize, now: Instant, nudge: f64) {
        let mut received = 0;
        for ((buf, rx), follower) in self.ext_in.iter_mut().zip(self.midi_in.iter_mut()).zip(self.followers.iter_mut()) {
            buf.clear();
            let Some(rx) = rx else { continue };
            while let Ok(m) = rx.pop() {
                buf.push(0, m.msg);
                follower.message(&m.msg, m.at);
                received += is_activity(&m.msg) as u64;
            }
        }
        if received > 0 {
            self.status.midi_in.fetch_add(received, Ordering::Relaxed);
        }
        let (sr, tempo) = (self.transport.sample_rate, self.transport.tempo);
        for (follower, out) in self.followers.iter_mut().zip(self.port_clock.iter_mut()) {
            *out = follower.block(frames, sr, now, tempo);
        }
        if let Some(k) = self.sync {
            self.transport = self.port_clock[k];
        } else if self.following()
            && let Some(t) = self.follower.block(self.block_offset, frames, sr)
        {
            self.transport = t;
        }
        // MIDI clock: 24 pulsos por negra, con start/stop.
        let t = &self.transport;
        self.clock.clear();
        if t.playing && !self.prev_playing {
            self.clock.push(0, MidiMsg::realtime(0xFA));
            self.last_tick = -1;
        } else if !t.playing && self.prev_playing {
            self.clock.push(0, MidiMsg::realtime(0xFC));
        }
        self.prev_playing = t.playing;
        if t.playing {
            for i in 0..frames {
                let tick = (t.beat_at(i) * 24.0 + 1e-7).floor() as i64;
                if tick != self.last_tick {
                    self.last_tick = tick;
                    self.clock.push(i, MidiMsg::realtime(0xF8));
                }
            }
        }
        // El tiempo de cada máquina.
        let host = self.transport;
        for (clock, out) in self.clocks.iter_mut().zip(self.machine_transport.iter_mut()) {
            *out = match clock.source {
                ClockSource::Host => host,
                ClockSource::Internal => clock.internal(&host, frames, nudge),
                ClockSource::Port(k) => self.port_clock.get(k as usize).copied().unwrap_or(host),
            };
        }
    }

    fn read_audio_input(&mut self, frames: usize) {
        let Some(rx) = self.audio_rx.as_mut() else { return };
        let ch = self.in_channels;
        let want = frames * ch;
        // Si se acumularon más de 4 bloques, se descarta lo viejo (latencia baja).
        let excess = rx.slots().saturating_sub(want * 4);
        for _ in 0..excess - excess % ch {
            let _ = rx.pop();
        }
        let scratch = &mut self.in_scratch[..want];
        if rx.slots() >= want {
            for x in scratch.iter_mut() {
                *x = rx.pop().unwrap_or(0.0);
            }
        } else {
            scratch.fill(0.0); // falta audio: silencio en vez de basura
        }
    }

    /// Procesa un bloque de `frames` (≤ `MAX_BLOCK`). El MIDI hacia afuera se
    /// estampa a partir de `due`. Deja la mezcla en el mixer (ver [`Rt::mix`]).
    pub fn process_block(&mut self, frames: usize, due: Instant) {
        // Empujado, el bloque corre a otro tempo; el del proyecto no cambia.
        let tempo = self.transport.tempo;
        // El empujón no entra de golpe: en cada bloque recorre una parte de
        // lo que le falta.
        let sr = self.transport.sample_rate as f64;
        self.nudge_now += (self.nudge - self.nudge_now) * (1.0 - (-(frames as f64) / (NUDGE_EASE * sr)).exp());
        if (self.nudge - self.nudge_now).abs() < 1e-5 {
            self.nudge_now = self.nudge;
        }
        let nudge = if self.sync.is_none() && !self.following() { self.nudge_now } else { 0.0 };
        let t = &mut self.transport;
        t.tempo = tempo * (1.0 + nudge);
        t.beats_per_frame = if t.playing { t.tempo / 60.0 / t.sample_rate as f64 } else { 0.0 };
        self.gather_midi(frames, Instant::now(), nudge);
        self.read_audio_input(frames);

        let layout = self.layout;
        // Primero las que no escuchan a otras: así las que sí las oyen en
        // este mismo bloque. Entre dos que escuchan puede haber uno de retardo.
        let n = self.machines.len();
        for (i, second) in (0..n).map(|i| (i, false)).chain((0..n).map(|i| (i, true))) {
            let m = &mut self.machines[i];
            if m.listens() != second {
                continue;
            }
            // MIDI de entrada de esta máquina, ordenado por frame.
            let inbuf = &mut self.inbuf;
            inbuf.clear();
            for (k, ext) in self.ext_in.iter().enumerate() {
                if self.routes[layout.ext_in_src(k)][i] {
                    for e in ext.as_slice() {
                        inbuf.push(e.frame as usize, e.msg);
                    }
                }
            }
            if self.routes[layout.clock_src()][i] {
                for e in self.clock.as_slice() {
                    inbuf.push(e.frame as usize, e.msg);
                }
            }
            for (j, prev) in self.machine_prev.iter().enumerate() {
                if self.routes[j][i] {
                    for e in prev.as_slice() {
                        inbuf.push((e.frame as usize).min(frames - 1), e.msg);
                    }
                }
            }
            inbuf.sort();

            let out = &mut self.machine_out[i];
            out.clear();
            // Lo que traen los buses. El de ella misma, no: se realimentaría.
            let here = |bus: Option<usize>| second && bus.is_some_and(|s| s != i);
            for (buf, slot) in self.bus_audio.iter_mut().zip(self.buses) {
                if let Some(s) = slot
                    && here(slot)
                {
                    for (to, from) in buf.iter_mut().zip(&self.machine_audio[s]) {
                        to[..frames].copy_from_slice(&from[..frames]);
                    }
                }
            }
            let mut buses: [[&[f32]; 2]; BUSES] = [[&[], &[]]; BUSES];
            for (bus, (buf, slot)) in buses.iter_mut().zip(self.bus_audio.iter().zip(self.buses)) {
                if here(slot) {
                    *bus = [&buf[0][..frames], &buf[1][..frames]];
                }
            }
            let [buf_l, buf_r] = &mut self.machine_audio[i];
            let (data, channels) = if self.audio_rx.is_some() { (&self.in_scratch[..frames * self.in_channels], self.in_channels) } else { (&[][..], 0) };
            let audio_in = AudioIn { data, channels, buses: &buses };
            let mut ctx = ProcessContext {
                audio_in,
                transport: &self.machine_transport[i],
                out_l: &mut buf_l[..frames],
                out_r: &mut buf_r[..frames],
                midi_in: inbuf.as_slice(),
                midi_out: out,
            };
            m.process(&mut ctx);
            out.sort();
            // Sus salidas apartadas, cada una a su lugar.
            let mask = self.splits[i];
            for k in (0..SUB_OUTS).filter(|k| mask >> k & 1 != 0) {
                let [l, r] = &mut self.machine_audio[layout.machines + i * SUB_OUTS + k];
                m.render_output(k, &mut l[..frames], &mut r[..frames]);
            }
        }

        // Audio que entra por la interfaz (máquinas externas y entradas
        // directas). Un par que la interfaz no tiene queda en silencio; si
        // sólo le falta el canal derecho, el izquierdo va a los dos lados.
        if self.audio_rx.is_some() {
            let ch = self.in_channels;
            for (buf, pair) in self.ext_audio.iter_mut().zip(self.audio_inputs.iter()) {
                let (l, r) = (pair[0], if pair[1] < ch { pair[1] } else { pair[0] });
                if l >= ch {
                    buf[0][..frames].fill(0.0);
                    buf[1][..frames].fill(0.0);
                    continue;
                }
                for f in 0..frames {
                    buf[0][f] = self.in_scratch[f * ch + l];
                    buf[1][f] = self.in_scratch[f * ch + r];
                }
            }
        }
        let t = &self.transport;
        let fx_transport = teleplug::Transport { sample_rate: t.sample_rate, tempo: t.tempo, beat: t.beat, playing: t.playing };
        self.mixer.process(frames, &self.machine_audio, &self.ext_audio, &fx_transport);

        // Escucha previa (CUE): va directo a su salida, sin pasar por el mixer.
        let [cue_l, cue_r] = &mut *self.cue;
        cue_l[..frames].fill(0.0);
        cue_r[..frames].fill(0.0);
        for m in self.machines.iter_mut() {
            m.render_cue(&mut cue_l[..frames], &mut cue_r[..frames]);
        }
        self.mixer.add_to_out(self.cue_out, &cue_l[..frames], &cue_r[..frames], self.cue_level);

        // El metrónomo: por la escucha (con su nivel) o por donde sale el principal.
        let click = &mut self.metro_buf[..frames];
        if self.metro.render(&self.transport, click) {
            let (pair, gain) = if self.metro.cue { (self.cue_out, self.metro.level * self.cue_level) } else { (self.mixer.master_out(), self.metro.level) };
            self.mixer.add_to_out(pair, click, click, gain);
        }

        // MIDI hacia los puertos externos.
        if let Some(tx) = self.midi_out.as_mut() {
            let sr = self.transport.sample_rate as f64;
            let mut sent = 0;
            for k in 0..layout.ext_out {
                let dst = layout.ext_out_dst(k);
                let machines = (0..layout.machines).filter(|&j| self.routes[j][dst]).map(|j| &self.machine_out[j]);
                let clock = self.routes[layout.clock_src()][dst].then_some(&self.clock);
                let ext = (0..layout.ext_in).filter(|&e| self.routes[layout.ext_in_src(e)][dst]).map(|e| &self.ext_in[e]);
                for buf in machines.chain(clock).chain(ext) {
                    for e in buf.as_slice() {
                        let at = due + Duration::from_secs_f64(e.frame as f64 / sr);
                        let _ = tx.push(OutEvent { port: k, msg: e.msg, due: at });
                        sent += is_activity(&e.msg) as u64;
                    }
                }
            }
            if sent > 0 {
                self.status.midi_out.fetch_add(sent, Ordering::Relaxed);
            }
        }

        std::mem::swap(&mut self.machine_out, &mut self.machine_prev);
        self.transport.beat += self.transport.beats_per_frame * frames as f64;
        if nudge != 0.0 {
            self.transport.tempo = tempo;
        }
    }

    /// Lo que el motor publica para la UI.
    pub fn status(&self) -> &Status {
        &self.status
    }

    /// Salida principal del último bloque procesado.
    pub fn mix(&self) -> (&[f32], &[f32]) {
        self.mixer.out(0)
    }

    /// Salida de un par físico (0 = principal) del último bloque procesado.
    pub fn out(&self, pair: usize) -> (&[f32], &[f32]) {
        self.mixer.out(pair)
    }

    pub fn channel_peak(&self, ch: usize) -> f32 {
        self.mixer.peak(ch)
    }

    pub fn channel_in_peak(&self, ch: usize) -> f32 {
        self.mixer.in_peak(ch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soft_clip_is_linear_below_knee_and_bounded() {
        assert_eq!(soft_clip(0.5), 0.5);
        assert_eq!(soft_clip(-0.9), -0.9);
        assert!(soft_clip(6.0) <= 1.0 && soft_clip(6.0) > 0.99);
        assert!(soft_clip(-6.0) >= -1.0);
    }

    #[test]
    fn devices_with_the_same_name_are_told_apart_by_their_channels() {
        let d = |n: &str, ch| (n.to_string(), ch);
        // La mesa que es a la vez parlante Bluetooth (2) e interfaz USB (22).
        let list = [d("Model 24", 2), d("Parlantes", 2), d("Model 24", 22)];
        assert_eq!(labels(&list), ["Model 24 · 2 ch", "Parlantes", "Model 24 · 22 ch"]);
        assert_eq!((pick(&list, "Model 24 · 22 ch"), pick(&list, "Model 24 · 2 ch"), pick(&list, "Parlantes")), (Some(2), Some(0), Some(1)));
        // Guardado antes de distinguirlos: el de más canales.
        assert_eq!((pick(&list, "Model 24"), pick(&list, "Otro")), (Some(2), None));
        // Iguales hasta en los canales: numerados, y cada rótulo abre el suyo.
        let twins = [d("X", 2), d("X", 2), d("X", 2)];
        assert_eq!(labels(&twins), ["X · 2 ch", "X · 2 ch #2", "X · 2 ch #3"]);
        assert_eq!((pick(&twins, "X · 2 ch #3"), pick(&twins, "X")), (Some(2), Some(0)));
    }

    #[test]
    fn an_output_taken_apart_leaves_the_main_one_and_feeds_its_own_channel() {
        /// Dos salidas propias que suenan a 0,25 cada una; la principal
        /// lleva las que no se apartaron.
        struct Two(u32);
        impl Machine for Two {
            fn name(&self) -> &str {
                "two"
            }
            fn prepare(&mut self, _: f32, _: usize) {}
            fn process(&mut self, ctx: &mut ProcessContext) {
                let level = 0.25 * (2 - (self.0 & 3).count_ones()) as f32;
                ctx.out_l.fill(level);
                ctx.out_r.fill(level);
            }
            fn split(&mut self, mask: u32) {
                self.0 = mask;
            }
            fn render_output(&mut self, _: usize, l: &mut [f32], r: &mut [f32]) {
                l.fill(0.25);
                r.fill(0.25);
            }
        }
        let cfg = EngineConfig { tempo: 120.0, machines: vec![Box::new(Two(0)), Box::new(Silent)], midi_in: vec![], midi_out: None, midi_out_ports: 0, audio_inputs: vec![] };
        let layout = Layout { machines: 2, ext_in: 0, ext_out: 0, audio_in: 0 };
        let mut rt = Rt::new(cfg, layout, 48_000.0, None, 0);
        // La salida 1 de la máquina, por el canal 5.
        rt.apply(EngineCmd::Input { channel: 4, source: layout.sub_source(0, 1) });
        let peaks = |rt: &mut Rt| {
            for _ in 0..40 {
                rt.process_block(256, Instant::now());
            }
            (rt.channel_in_peak(0), rt.channel_in_peak(4))
        };
        // Sin apartarla suena toda por la principal y por el canal 5 no entra nada.
        assert_eq!(peaks(&mut rt), (0.5, 0.0));
        rt.apply(EngineCmd::Split { slot: 0, mask: 0b10 });
        rt.mixer.clear_peaks();
        assert_eq!(peaks(&mut rt), (0.25, 0.25));
        // Al volver, el canal 5 no se queda con lo último que sonó.
        rt.apply(EngineCmd::Split { slot: 0, mask: 0 });
        rt.mixer.clear_peaks();
        assert_eq!(peaks(&mut rt), (0.5, 0.0));
        assert_eq!((layout.sub_source(2, 0), layout.sub_source(0, SUB_OUTS)), (Source::None, Source::None));
    }

    #[test]
    fn a_machine_that_listens_hears_another_in_the_same_block_whatever_their_places() {
        /// Suena a un nivel que cambia en cada bloque.
        struct Count(f32);
        impl Machine for Count {
            fn name(&self) -> &str {
                "count"
            }
            fn prepare(&mut self, _: f32, _: usize) {}
            fn process(&mut self, ctx: &mut ProcessContext) {
                self.0 += 0.001;
                ctx.out_l.fill(self.0);
                ctx.out_r.fill(-self.0);
            }
        }
        /// Repite el bus 3.
        struct Ear;
        impl Machine for Ear {
            fn name(&self) -> &str {
                "ear"
            }
            fn prepare(&mut self, _: f32, _: usize) {}
            fn listens(&self) -> bool {
                true
            }
            fn process(&mut self, ctx: &mut ProcessContext) {
                for i in 0..ctx.out_l.len() {
                    ctx.out_l[i] = ctx.audio_in.sample(tele_core::BUS_CHANNEL + 6, i);
                    ctx.out_r[i] = ctx.audio_in.sample(tele_core::BUS_CHANNEL + 7, i);
                }
            }
        }
        let layout = Layout { machines: 2, ext_in: 0, ext_out: 0, audio_in: 0 };
        let machines: [Vec<Box<dyn Machine>>; 2] = [vec![Box::new(Ear), Box::new(Count(0.0))], vec![Box::new(Count(0.0)), Box::new(Ear)]];
        for (ear, machines) in machines.into_iter().enumerate() {
            let cfg = EngineConfig { tempo: 120.0, machines, midi_in: vec![], midi_out: None, midi_out_ports: 0, audio_inputs: vec![] };
            let mut rt = Rt::new(cfg, layout, 48_000.0, None, 0);
            let heard = |rt: &mut Rt| {
                rt.process_block(64, Instant::now());
                (rt.machine_audio[ear][0][63], rt.machine_audio[ear][1][63], rt.machine_audio[1 - ear][0][63])
            };
            assert_eq!(heard(&mut rt).0, 0.0, "sin bus no oye nada");
            rt.apply(EngineCmd::Bus { bus: 3, slot: Some(1 - ear as u8) });
            for _ in 0..3 {
                let (l, r, now) = heard(&mut rt);
                assert!(now > 0.0 && (l, r) == (now, -now), "{l} {r} {now}");
            }
            // A ella misma no se oye.
            rt.apply(EngineCmd::Bus { bus: 3, slot: Some(ear as u8) });
            assert_eq!(heard(&mut rt).0, 0.0);
        }
    }

    #[test]
    fn the_tuning_reaches_every_machine_and_the_ones_that_come_later() {
        struct Tuned(Arc<Mutex<Vec<f32>>>);
        impl Machine for Tuned {
            fn name(&self) -> &str {
                "tuned"
            }
            fn prepare(&mut self, _sample_rate: f32, _max_block: usize) {}
            fn process(&mut self, _ctx: &mut ProcessContext) {}
            fn tuning(&mut self, a4: f32) {
                self.0.lock().unwrap().push(a4);
            }
        }
        use std::sync::Mutex;
        let seen = Arc::new(Mutex::new(Vec::new()));
        let cfg = EngineConfig { tempo: 120.0, machines: vec![Box::new(Tuned(seen.clone()))], midi_in: vec![], midi_out: None, midi_out_ports: 0, audio_inputs: vec![] };
        let mut rt = Rt::new(cfg, Layout { machines: 1, ext_in: 0, ext_out: 0, audio_in: 0 }, 48_000.0, None, 0);
        rt.apply(EngineCmd::Tuning(432.0));
        rt.swap_machine(MachineSwap { slot: 0, machine: Box::new(Tuned(seen.clone())) });
        // Lo que se va de rango queda en el borde, y lo que no es un número, en 440.
        rt.apply(EngineCmd::Tuning(1000.0));
        rt.apply(EngineCmd::Tuning(f64::NAN));
        assert_eq!(*seen.lock().unwrap(), [432.0, 432.0, 480.0, 440.0]);
    }

    #[test]
    fn a_nudge_pushes_the_transport_while_it_lasts_and_leaves_the_tempo_alone() {
        let cfg = EngineConfig { tempo: 120.0, machines: vec![], midi_in: vec![], midi_out: None, midi_out_ports: 0, audio_inputs: vec![] };
        let mut rt = Rt::new(cfg, Layout { machines: 0, ext_in: 0, ext_out: 0, audio_in: 0 }, 48_000.0, None, 0);
        rt.apply(EngineCmd::Play);
        // Lo que avanza en `blocks` bloques de 10 ms.
        let run = |rt: &mut Rt, blocks: usize| {
            let from = rt.transport.beat;
            for _ in 0..blocks {
                rt.process_block(480, Instant::now());
            }
            rt.transport.beat - from
        };
        // Un segundo a 120 son dos negras.
        assert!((run(&mut rt, 100) - 2.0).abs() < 1e-9);
        // Empujado un 3 %, no entra de golpe: primero rápido, después se
        // asienta, y queda un 3 % más rápido.
        rt.apply(EngineCmd::Nudge(0.03));
        let (first, second) = (run(&mut rt, 10) - 0.2, run(&mut rt, 10) - 0.2);
        assert!(first > 0.0 && first < 0.006 * 0.5 && second > first && second < 0.006, "{first} {second}");
        run(&mut rt, 300);
        assert!((run(&mut rt, 100) - 2.06).abs() < 1e-9);
        assert_eq!(rt.transport.tempo, 120.0);
        // Lo publica para que se vea a cuánto corre.
        rt.render(&mut [0.0; 128], 2);
        assert!(rt.status.nudge() == 0.03 && rt.status.tempo() == 120.0);
        // Para el otro lado, y al soltarlo vuelve igual, de a poco.
        rt.apply(EngineCmd::Nudge(-0.03));
        run(&mut rt, 300);
        assert!((run(&mut rt, 100) - 1.94).abs() < 1e-9);
        rt.apply(EngineCmd::Nudge(0.0));
        let back = run(&mut rt, 10);
        assert!(back > 0.194 && back < 0.2, "{back}");
        run(&mut rt, 300);
        assert!((run(&mut rt, 100) - 2.0).abs() < 1e-9);
        assert_eq!(rt.transport.tempo, 120.0);
    }

    #[test]
    fn the_transport_follows_the_session_of_the_network_and_asks_it_for_play_and_tempo() {
        use session::{Session, Timeline, Want};
        /// Una sesión que dice lo que se le prepara y anota lo que se le pide.
        struct Fake(Arc<Mutex<(Vec<Timeline>, Vec<Want>)>>);
        impl Session for Fake {
            fn begin(&mut self, _: usize, _: f32, _: f64, want: Want) -> Timeline {
                let mut s = self.0.lock().unwrap();
                s.1.push(want);
                s.0.remove(0)
            }
        }
        let shared = Arc::new(Mutex::new((Vec::new(), Vec::new())));
        let cfg = EngineConfig { tempo: 100.0, machines: vec![], midi_in: vec![], midi_out: None, midi_out_ports: 0, audio_inputs: vec![] };
        let layout = Layout { machines: 0, ext_in: MIDI_PORTS, ext_out: MIDI_PORTS, audio_in: 0 };
        let mut rt = Rt::new(cfg, layout, 48_000.0, None, 0);
        rt.session = Some(Box::new(Fake(Arc::clone(&shared))));
        let mut data = [0.0f32; 512];
        let mut callback = |rt: &mut Rt, line: Timeline| {
            shared.lock().unwrap().0.push(line);
            rt.render(&mut data, 2);
            shared.lock().unwrap().1.pop().unwrap()
        };
        // 120 BPM a 48 kHz: 24000 cuadros por negra.
        let line = |beat_frames: f64, playing| Timeline { tempo: 120.0, playing, beat: beat_frames / 24_000.0, peers: 3 };

        // Al sumarse propone su tempo, y toma el de la sesión.
        rt.apply(EngineCmd::Link(true));
        assert_eq!(callback(&mut rt, line(0.0, false)), Want { play: None, tempo: Some(100.0) });
        assert!(!rt.transport.playing && rt.transport.tempo == 120.0 && rt.status.peers() == 3);
        // Play se le pide a la sesión: arranca en el compás de los demás,
        // 100 cuadros adentro de este callback de 256.
        rt.apply(EngineCmd::Play);
        assert_eq!(callback(&mut rt, line(-100.0, true)), Want { play: Some(true), tempo: None });
        assert!(rt.transport.playing && (rt.transport.beat - 156.0 / 24_000.0).abs() < 1e-9, "{:?}", rt.transport);
        // El tempo y el stop, también; y el stop de otro para acá.
        rt.apply(EngineCmd::SetTempo(90.0));
        rt.apply(EngineCmd::Stop);
        assert_eq!(callback(&mut rt, line(412.0, false)), Want { play: Some(false), tempo: Some(90.0) });
        assert!(!rt.transport.playing);
        // Fuera de la sesión, el transporte vuelve a ser de acá.
        rt.apply(EngineCmd::Link(false));
        rt.apply(EngineCmd::Play);
        rt.render(&mut data, 2);
        assert!(rt.transport.playing && shared.lock().unwrap().1.is_empty());
    }

    #[test]
    fn layout_numbers_nodes() {
        let l = Layout { machines: 2, ext_in: 3, ext_out: 2, audio_in: 1 };
        assert_eq!((l.clock_src(), l.ext_in_src(0), l.sources()), (2, 3, 6));
        assert_eq!((l.ext_out_dst(1), l.destinations(), l.audio_sources()), (3, 4, 3));
    }
}
