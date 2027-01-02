//! Setup del telecomposer: máquinas externas, rutas MIDI y mixer.
//! Se guarda en `[composer]` del proyecto, todo referido por nombre.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tele_engine::Layout;
use tele_engine::mixer::{CHANNELS, Dest};

/// Máquina externa: puertos MIDI y, opcionalmente, un par de entradas de audio.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct External {
    pub name: String,
    /// Puerto del que recibimos MIDI (lo que la máquina manda).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_in: Option<String>,
    /// Puerto al que mandamos MIDI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_out: Option<String>,
    /// Entradas de la interfaz (1-based) por donde vuelve su audio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_in: Option<[usize; 2]>,
}

/// De dónde toma el tiempo una máquina: `composer` (lo de siempre),
/// `internal` (su propio tempo) o el nombre de un puerto MIDI de entrada por
/// donde llega un clock.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClockSetup {
    #[serde(default = "composer")]
    pub source: String,
    /// El tempo propio (se recuerda aunque la máquina siga a otro).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo: Option<f64>,
}

pub const COMPOSER: &str = "composer";
pub const INTERNAL: &str = "internal";

fn composer() -> String {
    COMPOSER.into()
}

impl Default for ClockSetup {
    fn default() -> Self {
        Self { source: composer(), tempo: None }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Route {
    pub from: String,
    pub to: String,
}

/// Volumen y mute por nombre: formato viejo del mixer, sólo para leer
/// proyectos guardados antes de los 16 canales.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub volume: u8,
    #[serde(default)]
    pub mute: bool,
    #[serde(default = "center")]
    pub pan: u8,
}

fn center() -> u8 {
    64
}
fn is_center(v: &u8) -> bool {
    *v == 64
}
fn unity() -> u8 {
    100
}
fn is_unity(v: &u8) -> bool {
    *v == 100
}
fn is_zero(v: &u8) -> bool {
    *v == 0
}
fn none() -> String {
    "none".into()
}
fn is_none(v: &String) -> bool {
    v == "none"
}
fn master() -> String {
    "master".into()
}
fn is_master(v: &String) -> bool {
    v == "master"
}

/// Un efecto en la cadena de un canal: el id del plugin y sus parámetros (en
/// unidades reales; los que faltan quedan en su valor por defecto).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct FxSetup {
    pub plugin: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, f32>,
    /// Si el efecto es un plugin VST (`plugin` es entonces `vst3:<id>` o
    /// `vst2:<id>`): dónde está y lo que el proyecto guarda de él.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vst: Option<VstSetup>,
}

/// Un plugin VST en una cadena de efectos.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct VstSetup {
    /// Cuál de los plugins cargados es: único en el proyecto, para que el
    /// plugin siga siendo el mismo aunque cambie de lugar en la cadena.
    pub key: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub vendor: String,
    /// El bundle del que se cargó.
    pub path: String,
    /// Las perillas del panel: qué parámetro del plugin mueve cada una.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub knobs: Vec<VstKnob>,
    /// El preset elegido por última vez ("" = ninguno).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub preset: String,
    /// El estado del plugin en base64, como estaba al guardar el proyecto.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
}

/// El estado no cuenta: lo tiene el plugin cargado y sólo se copia acá al
/// guardar (si contara, cada guardado sería un paso que deshacer).
impl PartialEq for VstSetup {
    fn eq(&self, o: &Self) -> bool {
        (self.key, &self.name, &self.vendor, &self.path, &self.knobs, &self.preset) == (o.key, &o.name, &o.vendor, &o.path, &o.knobs, &o.preset)
    }
}

/// Una perilla del panel de un VST: el número de parámetro y su nombre.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct VstKnob {
    pub param: u32,
    pub name: String,
}

/// Pares de entradas de la interfaz de audio que se pueden elegir directo
/// como entrada de un canal (`in 1` = entradas 1/2 … `in 12` = entradas 23/24).
pub const IN_PAIRS: usize = 12;

/// El par de entradas de la interfaz que nombra `in K` (desde 1), si es eso.
pub fn in_pair(input: &str) -> Option<usize> {
    input.strip_prefix("in ").and_then(|k| k.parse().ok()).filter(|k| (1..=IN_PAIRS).contains(k))
}

/// Cómo se nombra, como entrada de un canal, la pista `track` (desde 1) de
/// una máquina que saca sus pistas aparte: `teletrack:3`.
pub fn track_out(machine: &str, track: usize) -> String {
    format!("{machine}:{track}")
}

/// La máquina y la pista (desde 1) que nombra `teletrack:3`, si es eso.
pub fn track_of(input: &str) -> Option<(&str, usize)> {
    let (machine, track) = input.rsplit_once(':')?;
    let track = track.parse().ok().filter(|t| (1..=tele_engine::SUB_OUTS).contains(t))?;
    (crate::fleet::kind_of(machine) == "teletrack").then_some((machine, track))
}

/// Cómo se nombra, como origen de una ruta, lo que sale por el THRU de una
/// máquina (todo lo que le llega): `teletrack:thru`.
pub fn thru(machine: &str) -> String {
    format!("{machine}:thru")
}

/// La máquina de la que `teletrack:thru` es el THRU, si es eso.
pub fn thru_of(from: &str) -> Option<&str> {
    from.strip_suffix(":thru")
}

/// Cómo se muestra el par de entradas `k`: `IN 3/4`.
pub fn in_label(k: usize) -> String {
    format!("IN {}/{}", k * 2 - 1, k * 2)
}

/// Cómo se muestra el par de salidas `k` (desde 1): `OUT 3/4`.
pub fn out_label(k: usize) -> String {
    format!("OUT {}/{}", k * 2 - 1, k * 2)
}

/// Ganancia de entrada de un canal en dB para su valor 0..127: 64 no actúa y
/// cada paso son 3/8 de dB (de -24 a +23,6).
pub fn gain_db(value: u8) -> f32 {
    (value.min(127) as f32 - 64.0) * 0.375
}

/// Un canal del mixer. Los destinos son texto: `master`, `none`, `ch 15`
/// (otro canal) u `out 2` (segundo par de salidas físicas: 3/4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Channel {
    /// Número de canal, desde 1 (el principal no lleva).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ch: u8,
    /// Nombre a mostrar; vacío = el de la entrada.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Máquina o externa que entra por este canal, o un par de entradas de
    /// la interfaz (`in 1`); vacío = ninguna.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub input: String,
    /// Ganancia de entrada: 0..127, 64 = 0 dB (ver [`gain_db`]).
    #[serde(default = "center", skip_serializing_if = "is_center")]
    pub gain: u8,
    #[serde(default = "unity", skip_serializing_if = "is_unity")]
    pub volume: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mute: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub solo: bool,
    /// 0..127, 64 = centro.
    #[serde(default = "center", skip_serializing_if = "is_center")]
    pub pan: u8,
    /// Ecualizador del canal (graves, medios, agudos): 0..127, 64 = no actúa.
    #[serde(default = "center", skip_serializing_if = "is_center")]
    pub eq_low: u8,
    #[serde(default = "center", skip_serializing_if = "is_center")]
    pub eq_mid: u8,
    #[serde(default = "center", skip_serializing_if = "is_center")]
    pub eq_high: u8,
    /// Dónde se cruzan las bandas del ecualizador: 0..127, 64 = 250 Hz
    /// (graves-medios) y 2,5 kHz (medios-agudos).
    #[serde(default = "center", skip_serializing_if = "is_center")]
    pub eq_xlo: u8,
    #[serde(default = "center", skip_serializing_if = "is_center")]
    pub eq_xhi: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub send_a: u8,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub send_b: u8,
    #[serde(default = "none", skip_serializing_if = "is_none")]
    pub send_a_to: String,
    #[serde(default = "none", skip_serializing_if = "is_none")]
    pub send_b_to: String,
    /// El envío sale antes del fader (PRE) en vez de después (POST).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub send_a_pre: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub send_b_pre: bool,
    #[serde(default = "master", skip_serializing_if = "is_master")]
    pub output: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<FxSetup>,
}

impl Channel {
    /// Canal sin nada: sin entrada, a unidad, saliendo al principal.
    pub fn empty(ch: u8) -> Self {
        Self {
            ch,
            name: String::new(),
            input: String::new(),
            gain: 64,
            volume: 100,
            mute: false,
            solo: false,
            pan: 64,
            eq_low: 64,
            eq_mid: 64,
            eq_high: 64,
            eq_xlo: 64,
            eq_xhi: 64,
            send_a: 0,
            send_b: 0,
            send_a_to: none(),
            send_b_to: none(),
            send_a_pre: false,
            send_b_pre: false,
            output: master(),
            fx: Vec::new(),
        }
    }

    pub fn send(&self, k: usize) -> u8 {
        if k == 0 { self.send_a } else { self.send_b }
    }
    /// Una perilla del canal por su número: 0 = pan, 1 y 2 = envíos A y B,
    /// 3 = ganancia de entrada, 4, 5 y 6 = graves, medios y agudos, 7 y 8 =
    /// los cruces del ecualizador (el de abajo y el de arriba).
    pub fn knob_mut(&mut self, knob: usize) -> &mut u8 {
        match knob {
            0 => &mut self.pan,
            1 => &mut self.send_a,
            2 => &mut self.send_b,
            3 => &mut self.gain,
            4 => &mut self.eq_low,
            5 => &mut self.eq_mid,
            6 => &mut self.eq_high,
            7 => &mut self.eq_xlo,
            _ => &mut self.eq_xhi,
        }
    }

    pub fn send_mut(&mut self, k: usize) -> &mut u8 {
        if k == 0 { &mut self.send_a } else { &mut self.send_b }
    }
    pub fn send_to(&self, k: usize) -> &str {
        if k == 0 { &self.send_a_to } else { &self.send_b_to }
    }
    pub fn send_to_mut(&mut self, k: usize) -> &mut String {
        if k == 0 { &mut self.send_a_to } else { &mut self.send_b_to }
    }
    pub fn send_pre(&self, k: usize) -> bool {
        if k == 0 { self.send_a_pre } else { self.send_b_pre }
    }
    pub fn send_pre_mut(&mut self, k: usize) -> &mut bool {
        if k == 0 { &mut self.send_a_pre } else { &mut self.send_b_pre }
    }
}

/// Canales que el solo deja callados: si hay alguno en solo, suenan sólo
/// ésos y los canales por los que pasa su señal (su salida y sus envíos,
/// p. ej. los retornos); el resto se calla.
pub fn solo_silenced(channels: &[Channel]) -> Vec<bool> {
    if !channels.iter().any(|c| c.solo) {
        return vec![false; channels.len()];
    }
    let mut audible: Vec<bool> = channels.iter().map(|c| c.solo).collect();
    let mut pending: Vec<usize> = (0..channels.len()).filter(|&i| audible[i]).collect();
    while let Some(i) = pending.pop() {
        let c = &channels[i];
        for dest in [c.output.as_str(), c.send_a_to.as_str(), c.send_b_to.as_str()] {
            if let Dest::Channel(n) = parse_dest(dest) {
                let n = n as usize;
                if n < audible.len() && !audible[n] {
                    audible[n] = true;
                    pending.push(n);
                }
            }
        }
    }
    audible.iter().map(|a| !a).collect()
}

pub fn parse_dest(s: &str) -> Dest {
    let number = |rest: &str| rest.trim().parse::<u8>().ok().filter(|n| *n >= 1).map(|n| n - 1);
    if s == "master" {
        Dest::Master
    } else if let Some(n) = s.strip_prefix("ch ").and_then(number) {
        Dest::Channel(n)
    } else if let Some(n) = s.strip_prefix("out ").and_then(number) {
        Dest::Out(n)
    } else {
        Dest::None
    }
}

#[cfg(test)]
pub fn dest_string(d: Dest) -> String {
    match d {
        Dest::None => none(),
        Dest::Master => master(),
        Dest::Channel(n) => format!("ch {}", n + 1),
        Dest::Out(n) => format!("out {}", n + 1),
    }
}

/// Los 16 canales de un proyecto nuevo: cada fuente por su canal, y los dos
/// últimos como retornos de los envíos A (reverb) y B (delay).
pub fn default_channels(sources: &[String]) -> Vec<Channel> {
    let (rev, del) = (CHANNELS as u8 - 1, CHANNELS as u8);
    let mut channels: Vec<Channel> = (1..=CHANNELS as u8).map(Channel::empty).collect();
    for (c, source) in channels.iter_mut().zip(sources.iter().take(CHANNELS - 2)) {
        c.input = source.clone();
    }
    for c in channels.iter_mut() {
        c.send_a_to = format!("ch {rev}");
        c.send_b_to = format!("ch {del}");
    }
    let wet = |plugin: &str| FxSetup { plugin: plugin.into(), params: [("mix".to_string(), 100.0), ("wet".to_string(), 1.0)].into(), vst: None };
    let r = &mut channels[rev as usize - 1];
    (r.name, r.send_a_to, r.fx) = ("REVERB".into(), none(), vec![wet("tele.reverb")]);
    let d = &mut channels[del as usize - 1];
    (d.name, d.send_b_to, d.fx) = ("DELAY".into(), none(), vec![wet("tele.delay")]);
    channels
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Setup {
    #[serde(default = "default_tempo")]
    pub tempo: f64,
    /// A cuántos Hz va el la de referencia: lo siguen las máquinas que
    /// sintetizan, y los VST a los que se les pida.
    #[serde(default = "default_a4", skip_serializing_if = "is_a4")]
    pub tuning: f64,
    /// Formato viejo: el volumen del principal suelto. Se lee y pasa a `main`.
    #[serde(default, skip_serializing)]
    pub master: Option<u8>,
    /// Las máquinas del proyecto, por id (`teletrack`, `teletrack-2`…). Sin
    /// esto (formato viejo) son las que tengan tabla en el archivo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machines: Option<Vec<String>>,
    #[serde(default)]
    pub external: Vec<External>,
    #[serde(default)]
    pub routes: Vec<Route>,
    /// Formato viejo (volumen por nombre): se lee y se convierte a `channels`.
    #[serde(default, skip_serializing)]
    pub mixer: BTreeMap<String, Strip>,
    /// Los 16 canales del mixer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<Channel>,
    /// El principal, como un canal más: su ganancia de entrada, sus efectos,
    /// su volumen y su salida (`master` = salidas 1/2, `out 2` = 3/4…). No
    /// tiene entrada propia ni envíos: le llega lo que los canales le mandan.
    #[serde(default = "default_main")]
    pub main: Channel,
    /// El reloj de las máquinas que no siguen al composer, por id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub clock: BTreeMap<String, ClockSetup>,
    /// Dónde está la miniatura de cada máquina en el lienzo (x, y), por id.
    /// Las que no figuran reciben el primer lugar libre.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tiles: BTreeMap<String, [i32; 2]>,
    /// El color de cada cable de la patchera (un número de la paleta), por
    /// sus dos puntas: `desde>hacia`. El que no figura recibe uno fijo.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cables: BTreeMap<String, u8>,
    /// De qué interfaz de audio son los cables que van a sus entradas
    /// (`in 3` como entrada de un canal) y a sus salidas (`out 2`); vacío =
    /// de la que esté.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub patch_in: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub patch_out: String,
    /// Los cables de las interfaces que ahora no están abiertas, por su
    /// nombre: se guardan hasta que vuelvan.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parked: BTreeMap<String, Parked>,
    /// Las máquinas que le entran a una pista de otra, cada una por su bus
    /// (el lugar en la lista). La pista guarda el número: por eso una que se
    /// saca conserva el suyo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buses: Vec<String>,
}

/// Los cables de una interfaz de audio que no está: vuelven con ella.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Parked {
    /// De un par de entradas a un canal: `[par, canal]`, desde 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ins: Vec<[usize; 2]>,
    /// De un canal (0 = el principal) a un par de salidas: `[canal, par]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outs: Vec<[usize; 2]>,
}

fn default_a4() -> f64 {
    tele_core::A4
}
fn is_a4(v: &f64) -> bool {
    *v == tele_core::A4
}

fn default_tempo() -> f64 {
    120.0
}

/// El principal de un proyecto nuevo: 80 de volumen, por las salidas 1/2.
fn default_main() -> Channel {
    Channel { volume: 80, ..Channel::empty(0) }
}

pub const CLOCK: &str = "clock";

impl Setup {
    /// Setup sin proyecto: una externa por puerto MIDI del sistema; cada
    /// máquina manda a todas y escucha a todas, cada una por sus canales
    /// (teletrack 1-8, teledrumz 10, telefemme 1-16, teletaur 12). Los que
    /// telefemme comparte con otra suenan en las dos, hasta que se saque el
    /// cable o se cambie el canal de la pista.
    pub fn default_for(machines: &[&str], inputs: &[String], outputs: &[String]) -> Self {
        // El puerto de la red local no entra solo: lo agrega quien lo quiera usar.
        let mut names: Vec<&String> = inputs.iter().chain(outputs).filter(|n| *n != tele_engine::net::PORT).collect();
        names.sort();
        names.dedup();
        let external: Vec<External> = names
            .into_iter()
            .map(|n| External {
                name: n.clone(),
                midi_in: inputs.contains(n).then(|| n.clone()),
                midi_out: outputs.contains(n).then(|| n.clone()),
                audio_in: None,
            })
            .collect();
        let mut routes = Vec::new();
        for machine in machines {
            for e in &external {
                if e.midi_out.is_some() {
                    routes.push(Route { from: machine.to_string(), to: e.name.clone() });
                }
                if e.midi_in.is_some() {
                    routes.push(Route { from: e.name.clone(), to: machine.to_string() });
                }
            }
        }
        Self { tempo: 120.0, tuning: default_a4(), master: None, machines: None, external, routes, mixer: BTreeMap::new(), channels: Vec::new(), main: default_main(), clock: BTreeMap::new(), tiles: BTreeMap::new(), cables: BTreeMap::new(), patch_in: String::new(), patch_out: String::new(), parked: BTreeMap::new(), buses: Vec::new() }
    }

    /// Deja `channels` con los 16 canales en orden. Un proyecto sin canales
    /// (nuevo o del formato viejo) recibe los de fábrica, conservando volumen,
    /// mute y pan viejos.
    pub fn normalize(&mut self, sources: &[String]) {
        let (low, high) = tele_core::A4_RANGE;
        self.tuning = if self.tuning.is_finite() { self.tuning.clamp(low, high) } else { default_a4() };
        if self.channels.is_empty() {
            self.channels = default_channels(sources);
            for c in self.channels.iter_mut() {
                if let Some(old) = self.mixer.get(&c.input) {
                    (c.volume, c.mute, c.pan) = (old.volume, old.mute, old.pan);
                }
            }
        } else {
            let given = std::mem::take(&mut self.channels);
            self.channels = (1..=CHANNELS as u8).map(|n| given.iter().find(|c| c.ch == n).cloned().unwrap_or(Channel::empty(n))).collect();
        }
        self.mixer.clear();
        if let Some(volume) = self.master.take() {
            self.main.volume = volume;
        }
    }

    pub fn ext_inputs(&self) -> Vec<&External> {
        self.external.iter().filter(|e| e.midi_in.is_some()).collect()
    }

    pub fn ext_outputs(&self) -> Vec<&External> {
        self.external.iter().filter(|e| e.midi_out.is_some()).collect()
    }

    pub fn ext_audio(&self) -> Vec<&External> {
        self.external.iter().filter(|e| e.audio_in.is_some()).collect()
    }

    /// La externa que usa el puerto `port` para recibir (`input`) o para
    /// mandar; si no hay, la agrega (con el nombre del puerto). Devuelve su nombre.
    pub fn external_for(&mut self, port: &str, input: bool) -> String {
        let side = |e: &External| if input { e.midi_in.clone() } else { e.midi_out.clone() };
        if let Some(e) = self.external.iter().find(|e| side(e).as_deref() == Some(port)) {
            return e.name.clone();
        }
        let e = match self.external.iter().position(|e| e.name == port && side(e).is_none()) {
            Some(i) => &mut self.external[i],
            None => {
                self.external.push(External { name: port.to_string(), midi_in: None, midi_out: None, audio_in: None });
                self.external.last_mut().expect("recién agregada")
            }
        };
        if input {
            e.midi_in = Some(port.to_string());
        } else {
            e.midi_out = Some(port.to_string());
        }
        e.name.clone()
    }

    /// La interfaz de audio que da las entradas (`input`) o las salidas pasó
    /// a ser `now` ("" = ninguna): los cables que iban a la de antes se
    /// guardan con su nombre, y los que había guardados de ésta vuelven a
    /// los lugares que sigan libres. Devuelve si cambió algo.
    pub fn follow_interface(&mut self, input: bool, now: &str) -> bool {
        let tag = if input { &mut self.patch_in } else { &mut self.patch_out };
        if tag == now {
            return false;
        }
        let old = std::mem::replace(tag, now.to_string());
        // Sin nombre anotado (un proyecto de antes) los cables son de la que esté.
        if !old.is_empty() {
            let park = self.parked.entry(old.clone()).or_default();
            if input {
                for (i, c) in self.channels.iter_mut().enumerate() {
                    if let Some(k) = in_pair(&c.input) {
                        park.ins.push([k, i + 1]);
                        c.input.clear();
                    }
                }
            } else {
                for (i, c) in std::iter::once(&mut self.main).chain(self.channels.iter_mut()).enumerate() {
                    if let Dest::Out(k) = parse_dest(&c.output) {
                        park.outs.push([i, k as usize + 1]);
                        c.output = master();
                    }
                }
            }
        }
        if let Some(park) = self.parked.get_mut(now).filter(|_| !now.is_empty()) {
            if input {
                for [k, ch] in std::mem::take(&mut park.ins) {
                    match self.channels.get_mut(ch.wrapping_sub(1)) {
                        Some(c) if c.input.is_empty() => c.input = format!("in {k}"),
                        _ => {}
                    }
                }
            } else {
                for [ch, k] in std::mem::take(&mut park.outs) {
                    let c = if ch == 0 { Some(&mut self.main) } else { self.channels.get_mut(ch - 1) };
                    match c {
                        Some(c) if c.output == "master" => c.output = format!("out {k}"),
                        _ => {}
                    }
                }
            }
        }
        self.parked.retain(|_, p| !p.ins.is_empty() || !p.outs.is_empty());
        true
    }

    /// El reloj de una máquina (el de fábrica si no tiene).
    pub fn clock_of(&self, id: &str) -> ClockSetup {
        self.clock.get(id).cloned().unwrap_or_default()
    }

    /// Cambia el reloj de una máquina; el de fábrica sin tempo no se guarda.
    pub fn set_clock(&mut self, id: &str, clock: ClockSetup) {
        if clock == ClockSetup::default() {
            self.clock.remove(id);
        } else {
            self.clock.insert(id.to_string(), clock);
        }
    }
}

/// Nombres de nodos y canales, y en qué nodo del motor cae cada uno.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// Las máquinas (todos los lugares), el clock y las externas que mandan MIDI.
    pub sources: Vec<String>,
    /// Las máquinas y las externas que reciben MIDI.
    pub destinations: Vec<String>,
    /// Lo que puede entrar a un canal: las máquinas, las externas con audio
    /// y, al final, los [`IN_PAIRS`] pares de entradas de la interfaz.
    pub channels: Vec<String>,
    /// Nodo del motor de cada fuente y de cada destino: una externa cae en el
    /// lugar de su puerto, y no tiene si el puerto no abrió.
    src_nodes: Vec<Option<usize>>,
    dst_nodes: Vec<Option<usize>>,
}

impl Names {
    /// `ins` y `outs` son los puertos abiertos, en el orden de sus lugares en el motor.
    pub fn new(machines: &[&str], setup: &Setup, ins: &[String], outs: &[String]) -> Self {
        let n = machines.len();
        let m = machines.iter().map(|s| s.to_string());
        let (ext_in, ext_out) = (setup.ext_inputs(), setup.ext_outputs());
        let sources = m.clone().chain([CLOCK.to_string()]).chain(ext_in.iter().map(|e| e.name.clone())).collect();
        let destinations = m.clone().chain(ext_out.iter().map(|e| e.name.clone())).collect();
        let slot = |ports: &[String], port: &Option<String>| ports.iter().position(|p| Some(p) == port.as_ref());
        let src_nodes = (0..=n).map(Some).chain(ext_in.iter().map(|e| slot(ins, &e.midi_in).map(|k| n + 1 + k))).collect();
        let dst_nodes = (0..n).map(Some).chain(ext_out.iter().map(|e| slot(outs, &e.midi_out).map(|k| n + k))).collect();
        let direct = (1..=IN_PAIRS).map(|k| format!("in {k}"));
        let channels = m.chain(setup.ext_audio().iter().map(|e| e.name.clone())).chain(direct).collect();
        Self { sources, destinations, channels, src_nodes, dst_nodes }
    }

    /// Las fuentes propias del proyecto (máquinas y externas con audio): las
    /// que un proyecto nuevo reparte por los canales.
    pub fn project_sources(&self) -> Vec<String> {
        let own = &self.channels[..self.channels.len().saturating_sub(IN_PAIRS)];
        own.iter().filter(|n| !n.starts_with(crate::fleet::FREE)).cloned().collect()
    }

    pub fn check(&self, layout: &Layout) -> bool {
        self.src_nodes.iter().flatten().all(|&s| s < layout.sources())
            && self.dst_nodes.iter().flatten().all(|&d| d < layout.destinations())
            && self.channels.len() == layout.audio_sources()
    }

    /// Fuente y destino del motor de una ruta, si los dos existen y abrieron.
    pub fn route_index(&self, r: &Route) -> Option<(usize, usize)> {
        let s = self.sources.iter().position(|n| *n == r.from)?;
        let d = self.destinations.iter().position(|n| *n == r.to)?;
        Some((self.src_nodes[s]?, self.dst_nodes[d]?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tuning_is_kept_in_the_project_and_an_old_one_is_at_440() {
        let mut setup = Setup::default_for(&["teletrack"], &[], &[]);
        assert!(!toml::to_string(&setup).unwrap().contains("tuning"), "en 440 no se escribe");
        setup.tuning = 432.5;
        let text = toml::to_string(&setup).unwrap();
        assert_eq!(toml::from_str::<Setup>(&text).unwrap().tuning, 432.5);
        assert_eq!(toml::from_str::<Setup>("tempo = 120.0").unwrap().tuning, 440.0);
        // Un archivo tocado a mano, fuera de rango, queda en el borde.
        setup.tuning = 9000.0;
        setup.normalize(&[]);
        assert_eq!(setup.tuning, 480.0);
    }

    #[test]
    fn default_setup_routes_machine_to_every_port() {
        let ins = vec!["Scarlett".to_string(), "Keys".to_string()];
        let outs = vec!["Scarlett".to_string()];
        let s = Setup::default_for(&["teletrack"], &ins, &outs);
        assert_eq!(s.external.len(), 2);
        // Los lugares del motor en el orden en que se abren: el de las externas.
        let names = Names::new(&["teletrack"], &s, &["Keys".into(), "Scarlett".into()], &outs);
        assert_eq!(names.sources, ["teletrack", "clock", "Keys", "Scarlett"]);
        assert_eq!(names.destinations, ["teletrack", "Scarlett"]);
        let idx: Vec<_> = s.routes.iter().filter_map(|r| names.route_index(r)).collect();
        assert!(idx.contains(&(0, 1)), "teletrack → Scarlett");
        assert!(idx.contains(&(2, 0)), "Keys → teletrack");
        assert!(!idx.iter().any(|&(s, _)| s == 1), "el clock arranca sin rutas");
    }

    #[test]
    fn setup_round_trips_through_toml() {
        let mut s = Setup::default_for(&["teletrack"], &["A".into()], &["A".into()]);
        s.external[0].audio_in = Some([1, 2]);
        s.normalize(&["teletrack".into(), "A".into()]);
        s.channels[1].volume = 90;
        s.channels[1].send_a = 40;
        s.channels[3].output = "out 2".into();
        (s.channels[2].input, s.channels[2].gain, s.channels[2].send_b_pre) = ("in 2".into(), 80, true);
        let text = toml::to_string(&s).unwrap();
        assert!(text.contains("send_a = 40") && text.contains("output = \"out 2\""), "{text}");
        // La ganancia en 0 dB y los envíos POST son lo normal: no se escriben.
        assert!(text.matches("gain = ").count() == 1 && text.matches("_pre = ").count() == 1, "{text}");
        let mut loaded: Setup = toml::from_str(&text).unwrap();
        loaded.normalize(&[]);
        assert_eq!(loaded, s);
    }

    #[test]
    fn new_projects_get_sources_in_order_and_two_returns() {
        let mut s = Setup::default_for(&["teletrack", "teledrumz"], &[], &[]);
        s.normalize(&["teletrack".into(), "teledrumz".into()]);
        assert_eq!(s.channels.len(), CHANNELS);
        assert_eq!((s.channels[0].input.as_str(), s.channels[1].input.as_str(), s.channels[2].input.as_str()), ("teletrack", "teledrumz", ""));
        assert_eq!((s.channels[0].send_a_to.as_str(), s.channels[0].send_b_to.as_str()), ("ch 15", "ch 16"));
        let (rev, del) = (&s.channels[14], &s.channels[15]);
        assert_eq!((rev.fx[0].plugin.as_str(), del.fx[0].plugin.as_str()), ("tele.reverb", "tele.delay"));
        // Un retorno no se manda a sí mismo, pero el delay puede ir a la reverb.
        assert_eq!((rev.send_a_to.as_str(), del.send_a_to.as_str()), ("none", "ch 15"));
    }

    #[test]
    fn old_projects_keep_their_volumes() {
        let text = "tempo = 126.0\n[mixer.teledrumz]\nvolume = 70\nmute = true\n";
        let mut s: Setup = toml::from_str(text).unwrap();
        s.normalize(&["teletrack".into(), "teledrumz".into()]);
        assert_eq!((s.channels[1].volume, s.channels[1].mute, s.channels[1].pan), (70, true, 64));
        assert_eq!(s.channels[0].volume, 100);
    }

    #[test]
    fn the_interface_inputs_are_sources_but_new_projects_do_not_use_them() {
        let s = Setup::default_for(&["teletrack", "teledrumz"], &[], &[]);
        let names = Names::new(&["teletrack", "teledrumz"], &s, &[], &[]);
        let pairs: Vec<String> = (1..=IN_PAIRS).map(|k| format!("in {k}")).collect();
        assert_eq!(names.channels[..2], ["teletrack", "teledrumz"]);
        assert_eq!(names.channels[2..], pairs[..]);
        assert_eq!(names.project_sources(), ["teletrack", "teledrumz"]);
        assert_eq!((gain_db(64), gain_db(0), gain_db(127)), (0.0, -24.0, 23.625));
        assert_eq!((in_pair("in 2"), in_pair("in 13"), in_pair("teletrack")), (Some(2), None, None));
        assert_eq!(in_label(2), "IN 3/4");
    }

    #[test]
    fn the_master_is_saved_as_one_more_channel_and_old_volumes_still_load() {
        // Formato viejo: el volumen suelto.
        let mut old: Setup = toml::from_str("tempo = 126.0\nmaster = 70\n").unwrap();
        old.normalize(&["teletrack".into()]);
        assert_eq!((old.main.volume, old.main.gain, old.main.output.as_str()), (70, 64, "master"));
        // Sin nada dicho: 80, como siempre.
        let mut new: Setup = toml::from_str("tempo = 126.0\n").unwrap();
        new.normalize(&["teletrack".into()]);
        assert_eq!(new.main.volume, 80);
        // Con efectos, ganancia y otra salida, va y vuelve entero.
        new.main.fx.push(FxSetup { plugin: "tele.filter".into(), params: [("lp".to_string(), 8000.0)].into(), vst: None });
        (new.main.gain, new.main.output, new.main.volume) = (70, "out 2".into(), 100);
        let text = toml::to_string(&new).unwrap();
        assert!(text.contains("[main]") && !text.contains("master =") && !text.contains("ch = 0"), "{text}");
        let mut loaded: Setup = toml::from_str(&text).unwrap();
        loaded.normalize(&[]);
        assert_eq!(loaded.main, new.main);
    }

    #[test]
    fn solo_keeps_the_soloed_channels_and_what_they_feed() {
        let mut ch = default_channels(&["a".into(), "b".into(), "c".into()]);
        assert!(solo_silenced(&ch).iter().all(|s| !s), "sin solos no se calla nada");
        ch[1].solo = true;
        let s = solo_silenced(&ch);
        // Suena el 2 y sus retornos (15 reverb, 16 delay); el resto no.
        let audible: Vec<usize> = (0..ch.len()).filter(|&i| !s[i]).map(|i| i + 1).collect();
        assert_eq!(audible, vec![2, 15, 16]);
        // Dos solos a la vez.
        ch[0].solo = true;
        assert!(!solo_silenced(&ch)[0] && solo_silenced(&ch)[2]);
    }

    #[test]
    fn routes_land_on_the_slot_of_their_port_and_unopened_ports_have_none() {
        let mut s = Setup::default_for(&["teletrack"], &[], &[]);
        let a = s.external_for("A", true);
        let b = s.external_for("B", true);
        s.external_for("A", false);
        assert_eq!((a.as_str(), b.as_str(), s.external.len()), ("A", "B", 2));
        assert_eq!(s.external_for("A", true), "A", "la misma externa, no otra");
        // B abrió primero (lugar 0), A después (lugar 1); A no abrió de salida.
        let names = Names::new(&["teletrack"], &s, &["B".into(), "A".into()], &[]);
        let route = |from: &str, to: &str| names.route_index(&Route { from: from.into(), to: to.into() });
        assert_eq!(route("A", "teletrack"), Some((2 + 1, 0)));
        assert_eq!(route("B", "teletrack"), Some((2, 0)));
        assert_eq!(route("teletrack", "A"), None);
    }

    #[test]
    fn a_machine_clock_is_saved_only_when_it_is_not_the_default() {
        let mut s = Setup::default_for(&["teletrack"], &[], &[]);
        s.set_clock("teletrack", ClockSetup { source: INTERNAL.into(), tempo: Some(128.0) });
        let text = toml::to_string(&s).unwrap();
        assert!(text.contains("[clock.teletrack]") && text.contains("source = \"internal\""), "{text}");
        let loaded: Setup = toml::from_str(&text).unwrap();
        assert_eq!(loaded.clock_of("teletrack").tempo, Some(128.0));
        assert_eq!(loaded.clock_of("teledrumz"), ClockSetup::default());
        s.set_clock("teletrack", ClockSetup::default());
        assert!(!toml::to_string(&s).unwrap().contains("clock"));
    }

    #[test]
    fn a_track_of_a_teletrack_and_a_thru_have_their_own_names() {
        assert_eq!(track_out("teletrack-2", 3), "teletrack-2:3");
        assert_eq!(track_of("teletrack-2:3"), Some(("teletrack-2", 3)));
        // Ni una pista que no hay, ni otra máquina, ni un puerto con dos puntos.
        assert_eq!((track_of("teletrack:9"), track_of("vst:1"), track_of("IAC: Bus 1"), track_of("teletrack")), (None, None, None, None));
        assert_eq!((thru_of(&thru("vst")), thru_of("vst")), (Some("vst"), None));
    }

    #[test]
    fn the_cables_of_an_interface_wait_for_it_and_come_back_with_it() {
        let mut s = Setup::default_for(&["teletrack"], &[], &[]);
        s.normalize(&["teletrack".into()]);
        // Un proyecto de antes: sus cables son de la interfaz que esté.
        (s.channels[2].input, s.channels[3].output, s.main.output) = ("in 2".into(), "out 3".into(), "out 2".into());
        assert!(s.follow_interface(true, "Mesa") && s.follow_interface(false, "Mesa") && !s.follow_interface(true, "Mesa"));
        assert_eq!((s.channels[2].input.as_str(), s.channels[3].output.as_str(), s.parked.len()), ("in 2", "out 3", 0));
        // La mesa se va: quedan guardados, y nada suena por la otra.
        s.follow_interface(true, "");
        s.follow_interface(false, "Parlantes");
        assert_eq!((s.channels[2].input.as_str(), s.channels[3].output.as_str(), s.main.output.as_str()), ("", "master", "master"));
        assert_eq!(s.parked["Mesa"], Parked { ins: vec![[2, 3]], outs: vec![[0, 2], [4, 3]] });
        // Va y vuelve por el archivo.
        let mut loaded: Setup = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        loaded.normalize(&[]);
        assert_eq!(loaded, s);
        // Mientras tanto el canal 4 se enchufó a otra cosa: ése se queda como está.
        s.channels[3].output = "out 1".into();
        s.follow_interface(true, "Mesa");
        s.follow_interface(false, "Mesa");
        assert_eq!((s.channels[2].input.as_str(), s.main.output.as_str()), ("in 2", "out 2"));
        assert_eq!(s.parked["Parlantes"].outs, [[4, 1]]);
        assert!(!s.parked.contains_key("Mesa"));
    }

    #[test]
    fn destinations_parse_and_print() {
        for d in [Dest::None, Dest::Master, Dest::Channel(14), Dest::Out(1)] {
            assert_eq!(parse_dest(&dest_string(d)), d);
        }
        assert_eq!(parse_dest("ch 0"), Dest::None);
        assert_eq!(parse_dest("cualquier cosa"), Dest::None);
    }
}
