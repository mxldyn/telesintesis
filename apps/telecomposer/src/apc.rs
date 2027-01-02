//! El Akai APC40 mkII como superficie de control del composer y de la
//! máquina elegida. Se conecta solo cuando está enchufado (no hace falta
//! elegirlo en ningún lado) y se lo pone en su modo 1, en el que las luces
//! las maneja el programa.
//!
//! Del composer:
//! - los faders 1-8 y MASTER: el volumen de los canales 1-8 del mixer y el
//!   del principal;
//! - los botones 1-8 (ACTIVATOR) y SOLO: mute y solo de esos canales (el
//!   número encendido = el canal suena);
//! - DEVICE ← → (1 y 2): la máquina anterior y la siguiente; adentro de
//!   una máquina, lo que ella tenga al lado (teletrack: sus pistas) o, en
//!   su vista de conjunto, la de la máquina de al lado;
//! - DEV. ON/OFF (5): con el detalle abierto, los pads son los mutes de las
//!   dieciséis pistas de la máquina; otra vez, lo que eran;
//! - DEV. LOCK (6): ata el deslizador A-B al crossfader de la máquina
//!   elegida, aunque después se pase a otra;
//! - DETAIL VIEW (8): la vista siguiente del mixer, como Tab;
//! - CLIP/DEV. VIEW (7): con el detalle de una teletrack, los pads pasan de
//!   la secuencia a los slices, y al revés; afuera, entra al detalle;
//! - SESSION: la vista de conjunto de la máquina elegida (teletrack:
//!   PATTERNS), entrando a ella si hace falta, con los pads desde la fila
//!   de lo que suena; otra vez, vuelve;
//! - PLAY: play / stop; la perilla TEMPO: el tempo, de a 1 bpm (con SHIFT,
//!   de a 0,1); NUDGE − y +: mientras se aprietan, el transporte corre un
//!   poco más lento o más rápido (con SHIFT, menos);
//! - TRACK SELECTION 1-8: elige ese canal del mixer y la máquina que entra
//!   por él; el que ya está encendido entra a su detalle, y otra vez vuelve
//!   al composer;
//! - las ocho perillas de arriba: el canal elegido. 1, 2 y 3 son los graves,
//!   medios y agudos de su ecualizador; 4 el pan; 5 y 6 los envíos A y B.
//!   Adentro de una teletrack o una telefemme, el nivel de sus pistas: ← →
//!   pasan de las 1-8 a las 9-16.
//!
//! De la máquina elegida (lo que ella saque a una superficie; teletrack:
//! sus patterns, sus ocho perillas y su crossfader):
//! - la grilla de 8 × 5 pads, y las flechas de BANK SELECT para correrla.
//!   Con su detalle abierto (y no en la vista de conjunto), la grilla es la
//!   secuencia de la pista elegida: se ve y se edita;
//! - CLIP STOP 1-8: sus botones de disparo (teletrack: los slices de la
//!   pista elegida; ← → pasan a los ocho siguientes; con A|B, las scenes de
//!   ese lado del crossfader) y STOP ALL CLIPS, que
//!   detiene lo disparado;
//! - las ocho perillas de DEVICE CONTROL y las ocho de arriba (las dos
//!   filas mueven lo mismo), mientras no haya un canal elegido;
//! - el deslizador A-B.

use crate::home::{CHANNELS, Focus, MASTER, MixView};
use crate::{App, View};
use std::collections::HashMap;
use tele_engine::midi::{Controller, MidiMsg};
use tele_ui::i18n::t;
use tele_ui::{PadLight, SurfacePad};

/// Cómo se llama su puerto MIDI.
const PORT: &str = "APC40 mkII";
const COLS: usize = 8;
const ROWS: usize = 5;
const PADS: usize = COLS * ROWS;

// Notas de los botones.
const SOLO: u8 = 0x31;
const ACTIVATOR: u8 = 0x32;
const TRACK_SELECT: u8 = 0x33;
const CLIP_STOP: u8 = 0x34;
const CROSSFADE_AB: u8 = 0x42;
const STOP_ALL: u8 = 0x51;
const SHIFT: u8 = 0x62;
const NUDGE_MINUS: u8 = 0x64;
const NUDGE_PLUS: u8 = 0x65;
const DEVICE_LEFT: u8 = 0x3A;
const DEVICE_RIGHT: u8 = 0x3B;
const DEVICE_ON: u8 = 0x3E;
const DEVICE_LOCK: u8 = 0x3F;
const CLIP_DEVICE_VIEW: u8 = 0x40;
const DETAIL_VIEW: u8 = 0x41;
const PLAY: u8 = 0x5B;
const SESSION: u8 = 0x66;
const UP: u8 = 0x5E;
const DOWN: u8 = 0x5F;
const RIGHT: u8 = 0x60;
const LEFT: u8 = 0x61;
// Controles continuos.
const TRACK_FADER: u8 = 0x07;
const MASTER_FADER: u8 = 0x0E;
const CROSSFADER: u8 = 0x0F;
/// La perilla del tempo: relativa (1..63 sube, 127..64 baja).
const TEMPO: u8 = 0x0D;
const DEVICE_KNOB: u8 = 0x10;
const DEVICE_RING: u8 = 0x18;
const TRACK_KNOB: u8 = 0x30;
const TRACK_RING: u8 = 0x38;
const KNOBS: usize = 8;
/// El anillo de una perilla: apagado, o lleno hasta donde está.
const RING_OFF: u8 = 0;
const RING_VOLUME: u8 = 2;
/// Desde el centro hacia un lado.
const RING_PAN: u8 = 3;
/// Lo que mueve cada perilla con un canal elegido, como perilla del canal
/// (ver `Channel::knob_mut`): graves, medios, agudos, pan, envío A y envío B.
const STRIP: [usize; 6] = [4, 5, 6, 0, 1, 2];
// En qué canal se manda el segundo color de un pad para que lata o parpadee.
const PULSE: u8 = 9;
const BLINK: u8 = 13;

/// El color de un pad en la paleta del aparato (encendido, a media luz),
/// en el orden de `tele_ui::PAD_COLORS`.
const PALETTE: [(u8, u8); 12] = [(36, 38), (5, 6), (13, 14), (17, 18), (21, 22), (33, 34), (37, 38), (45, 46), (49, 50), (53, 54), (57, 58), (3, 1)];

/// El mensaje que lo pone en un modo: 0x40 el genérico (como arranca), 0x41
/// el que deja las luces al programa.
fn mode(id: u8) -> Vec<u8> {
    vec![0xF0, 0x47, 0x7F, 0x29, 0x60, 0x00, 0x04, id, 0x00, 0x01, 0x00, 0xF7]
}

/// La nota del pad de esa columna y fila (desde arriba): el aparato las
/// cuenta desde la fila de abajo.
fn pad_note(col: usize, row: usize) -> u8 {
    ((ROWS - 1 - row) * COLS + col) as u8
}

/// Cómo se le pide al aparato la luz de un pad: el color fijo y, si late o
/// parpadea, el canal y el color con el que alterna.
fn pad_light(pad: SurfacePad) -> (u8, u8, u8) {
    let (on, dim) = PALETTE[pad.color as usize % PALETTE.len()];
    match pad.light {
        PadLight::Off => (0, 0, 0),
        PadLight::Dim => (dim, 0, 0),
        PadLight::On => (on, 0, 0),
        PadLight::Playing => (dim, PULSE, on),
        PadLight::Queued => (0, BLINK, on),
    }
}

/// El canal elegido: el que se apretó, mientras la máquina siga siendo la de
/// ese momento, o el primero por el que entra ella (`sources`: la máquina de
/// cada canal).
fn chosen_channel(picked: Option<(usize, Option<usize>)>, machine: Option<usize>, sources: &[Option<usize>]) -> Option<usize> {
    let held = picked.filter(|&(_, with)| with == machine).map(|(ch, _)| ch);
    held.or_else(|| machine.and_then(|_| sources.iter().position(|&s| s == machine)))
}

/// Las luces que el aparato tiene que tener.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lights {
    /// Botones y anillos: (status, número) → valor.
    pub keys: Vec<([u8; 2], u8)>,
    /// Los pads, fila por fila desde arriba.
    pub pads: Vec<(u8, u8, u8)>,
}

#[derive(Default)]
pub(crate) struct Apc {
    dev: Option<Controller>,
    /// La conexión a la que se le mandaron las luces (0 = a ninguna).
    epoch: u32,
    /// Lo que el aparato ya tiene.
    keys: HashMap<[u8; 2], u8>,
    pads: Vec<Option<(u8, u8, u8)>>,
    /// El último canal elegido con TRACK SELECTION, y la máquina que quedó
    /// elegida: vale hasta que se elija otra.
    picked: Option<(usize, Option<usize>)>,
    /// La página de pistas (de a ocho) de las perillas de arriba, adentro de
    /// una máquina.
    page: usize,
    /// DEV. LOCK: la máquina (por nombre) a la que quedó atado el A-B.
    fader: Option<String>,
    /// SHIFT está apretado.
    shift: bool,
    /// El último tempo que se pidió con la perilla, y cuándo: girándola
    /// rápido, el siguiente paso sale de ahí (el motor todavía no lo aplicó).
    tempo: Option<(f64, std::time::Instant)>,
}

impl Apc {
    /// Empieza a buscar el aparato.
    pub(crate) fn connect() -> Self {
        Self { dev: Some(Controller::open(PORT, mode(0x41), mode(0x40))), ..Self::default() }
    }

    /// El aparato toca por su cuenta la luz de lo que se aprieta y se suelta:
    /// ya no se sabe cómo quedó, y hay que mandarla aunque no haya cambiado.
    fn forget_light(&mut self, msg: &MidiMsg) {
        if !matches!(msg.kind(), 0x80 | 0x90) {
            return;
        }
        let note = msg.data[1];
        if (note as usize) < PADS {
            let at = (ROWS - 1 - note as usize / COLS) * COLS + note as usize % COLS;
            if let Some(pad) = self.pads.get_mut(at) {
                *pad = None;
            }
        } else {
            self.keys.remove(&[0x90 | (msg.data[0] & 0x0F), note]);
        }
    }

    pub(crate) fn unlock_fader(&mut self) {
        self.fader = None;
    }
}

impl App {
    /// En cada cuadro: atiende lo que mandó el aparato y le pone las luces
    /// que cambiaron.
    pub(crate) fn apc_tick(&mut self) {
        let Some(dev) = &self.apc.dev else { return };
        let (epoch, input): (u32, Vec<MidiMsg>) = (dev.epoch(), dev.rx.try_iter().collect());
        for msg in &input {
            self.apc.forget_light(msg);
        }
        if self.loading.is_none() {
            for msg in input {
                self.apc_input(msg);
            }
        }
        if epoch != self.apc.epoch {
            // Recién conectado: no se sabe qué tiene encendido.
            self.apc.epoch = epoch;
            self.apc.keys.clear();
            self.apc.pads = vec![None; PADS];
        }
        if epoch == 0 {
            return;
        }
        let want = self.apc_lights();
        let Some(dev) = &self.apc.dev else { return };
        for (key, value) in want.keys {
            if self.apc.keys.insert(key, value) != Some(value) {
                // Un botón se apaga con un note off.
                let status = if key[0] & 0xF0 == 0x90 && value == 0 { 0x80 | (key[0] & 0x0F) } else { key[0] };
                dev.send(&[status, key[1], value]);
            }
        }
        for (i, pad) in want.pads.into_iter().enumerate().take(PADS) {
            if self.apc.pads.get(i).copied().flatten() != Some(pad) {
                self.apc.pads.resize(PADS, None);
                self.apc.pads[i] = Some(pad);
                let note = pad_note(i % COLS, i / COLS);
                dev.send(&[0x90, note, pad.0]);
                if pad.1 != 0 {
                    dev.send(&[0x90 | pad.1, note, pad.2]);
                }
            }
        }
    }

    /// La máquina a la que van los pads, las perillas y el A-B: la que se ve
    /// o, en la pantalla principal, la elegida.
    fn apc_machine(&self) -> Option<usize> {
        match self.view {
            View::Machine => Some(self.focus).filter(|&i| i < self.machines.len()),
            _ => self.home_machine(),
        }
    }

    /// Si la grilla muestra la secuencia de la máquina: sólo en su detalle,
    /// y no en su vista de conjunto, donde los pads son sus patterns.
    fn apc_steps(&self) -> bool {
        let m = self.apc_machine().and_then(|i| self.machines.get(i));
        self.view == View::Machine && m.is_some_and(|m| !m.surface_overview_on() && !m.surface_steps(COLS, ROWS).is_empty())
    }

    /// La máquina que entra por un canal del mixer, entera o una pista suya.
    fn apc_source(&self, channel: usize) -> Option<usize> {
        let input = self.setup.channels[channel].input.as_str();
        let name = crate::setup::track_of(input).map_or(input, |(machine, _)| machine);
        self.instances.iter().position(|i| i.id == name)
    }

    /// El canal de las perillas de arriba.
    fn apc_channel(&self) -> Option<usize> {
        let sources: Vec<_> = (0..CHANNELS).map(|ch| self.apc_source(ch)).collect();
        chosen_channel(self.apc.picked, self.apc_machine(), &sources)
    }

    /// Entra al detalle de la máquina elegida, o sale al composer.
    fn apc_detail(&mut self) {
        match (self.view, self.apc_machine()) {
            (View::Machine, _) if self.windowed => {
                self.home.focus = Focus::Machine(self.focus);
                self.view = View::Home;
            }
            (View::Machine, _) => {}
            // Las que no tienen pantalla propia no se abren.
            (_, Some(i)) if self.machines[i].has_detail() => {
                self.focus = i;
                self.view = View::Machine;
            }
            _ => {}
        }
    }

    /// TRACK SELECTION: ese canal y, si le entra una, su máquina. El que ya
    /// está elegido entra al detalle de ella y, adentro, vuelve al composer.
    fn apc_select(&mut self, channel: usize) {
        let source = self.apc_source(channel);
        if source.is_some() && source == self.apc_machine() && self.apc_channel() == Some(channel) {
            self.apc_detail();
            self.apc.picked = Some((channel, self.apc_machine()));
        } else {
            self.apc_pick(channel);
        }
    }

    /// Elige un canal y su máquina, sin entrar ni salir del detalle.
    fn apc_pick(&mut self, channel: usize) {
        if let Some(i) = self.apc_source(channel) {
            self.focus = i;
            self.home.focus = Focus::Machine(i);
            self.home.reveal = true;
            // Con un detalle abierto se pasa al de ella, si tiene.
            if self.view == View::Machine && !self.machines[i].has_detail() {
                self.view = View::Home;
            }
        }
        self.apc.picked = Some((channel, self.apc_machine()));
    }

    /// Los niveles de las pistas que mueven las perillas de arriba: sólo con el
    /// detalle de una máquina que los tenga. Vacío = son del canal elegido.
    fn apc_levels(&self) -> Vec<u8> {
        if self.view != View::Machine {
            return Vec::new();
        }
        self.machines.get(self.focus).map(|m| m.surface_levels()).unwrap_or_default()
    }

    /// La página de pistas a la vista en esas perillas.
    fn apc_page(&self, levels: &[u8]) -> usize {
        self.apc.page.min(levels.len().saturating_sub(1) / KNOBS)
    }

    /// La máquina a la que DEV. LOCK ató el deslizador A-B, si sigue estando.
    fn apc_locked(&self) -> Option<usize> {
        let id = self.apc.fader.as_ref()?;
        self.instances.iter().position(|i| i.id == *id)
    }

    /// DEV. LOCK: ata el A-B al crossfader de la máquina elegida, aunque
    /// después se pase a otra; otra vez, lo suelta. En una sin crossfader no
    /// hace nada.
    fn apc_lock(&mut self) {
        if self.apc_locked().is_some() {
            self.apc.unlock_fader();
            self.message = t("apc.unlock").into();
        } else if let Some(i) = self.apc_machine().filter(|&i| self.machines[i].surface_has_fader()) {
            self.message = t("apc.lock").replace("{id}", &self.instances[i].id);
            self.apc.fader = Some(self.instances[i].id.clone());
        }
    }

    /// A|B de un canal: el lado del crossfader de su máquina al que van las
    /// scenes de CLIP STOP. Si no era la elegida, la elige, y un lado que
    /// tuviera apretado sigue.
    fn apc_side(&mut self, channel: usize) {
        let Some(i) = self.apc_source(channel) else { return };
        let same = self.apc_machine() == Some(i);
        self.apc_pick(channel);
        let m = &mut self.machines[i];
        if same || m.surface_side().is_none() {
            m.surface_next_side();
        }
    }

    /// Un mensaje del aparato.
    pub(crate) fn apc_input(&mut self, msg: MidiMsg) {
        let [_, number, value] = msg.data;
        let channel = msg.channel().unwrap_or(0) as usize;
        let machine = self.apc_machine();
        let steps = self.apc_steps();
        if number == SHIFT && matches!(msg.kind(), 0x80 | 0x90) {
            self.apc.shift = msg.is_note_on();
        } else if matches!(number, NUDGE_MINUS | NUDGE_PLUS) && matches!(msg.kind(), 0x80 | 0x90) {
            // Empuja mientras está apretado; soltar el otro no lo suelta.
            let dir = if number == NUDGE_MINUS { -1 } else { 1 };
            if msg.is_note_on() {
                self.set_nudge(dir, self.apc.shift);
            } else if self.nudge == dir {
                self.set_nudge(0, false);
            }
        } else if msg.is_note_on() {
            // Cada botón es una acción aparte para deshacer.
            self.history_input(true);
            match number {
                TRACK_SELECT if channel < CHANNELS.min(COLS) => self.apc_select(channel),
                CLIP_STOP if channel < COLS => {
                    if let Some(m) = machine.and_then(|i| self.machines.get_mut(i)) {
                        m.surface_trigger(channel, COLS);
                    }
                }
                CROSSFADE_AB if channel < CHANNELS.min(COLS) => self.apc_side(channel),
                STOP_ALL => {
                    if let Some(m) = machine.and_then(|i| self.machines.get_mut(i)) {
                        m.surface_stop();
                    }
                }
                DEVICE_LEFT | DEVICE_RIGHT if !self.machines.is_empty() => {
                    let by = if number == DEVICE_LEFT { -1 } else { 1 };
                    if self.view == View::Machine {
                        // Adentro de una máquina es de ella (sus pistas); si
                        // no lo usa, pasa a la otra máquina.
                        if self.machines.get(self.focus).is_some_and(|m| m.surface_overview_on()) {
                            // En la vista de conjunto: a la de la máquina
                            // de al lado que tenga una (las otras se saltean).
                            for i in self.machines_from(self.focus, by) {
                                let m = &mut self.machines[i];
                                if m.surface_overview_on() || m.surface_overview() {
                                    m.surface_locate(COLS, ROWS);
                                    self.focus = i;
                                    break;
                                }
                            }
                        } else if !self.machines.get_mut(self.focus).is_some_and(|m| m.surface_step(by)) {
                            self.focus = self.detail_from(self.focus, by).unwrap_or(self.focus);
                        }
                    } else {
                        self.home_step_machine(by);
                    }
                }
                key @ (DEVICE_ON | CLIP_DEVICE_VIEW) if steps => {
                    if let Some(m) = machine.and_then(|i| self.machines.get_mut(i)) {
                        if key == DEVICE_ON { m.surface_next_mutes() } else { m.surface_next_mode() }
                    }
                }
                DEVICE_LOCK => self.apc_lock(),
                DETAIL_VIEW => self.next_mix_view(),
                // Afuera entra al detalle; para salir, TRACK SELECTION.
                CLIP_DEVICE_VIEW if self.view != View::Machine => self.apc_detail(),
                ACTIVATOR if channel < CHANNELS.min(COLS) => {
                    let c = &mut self.setup.channels[channel];
                    c.mute = !c.mute;
                    self.push_levels(channel);
                }
                SOLO if channel < CHANNELS.min(COLS) => self.toggle_solo(channel),
                PLAY => self.toggle_play(),
                SESSION => {
                    // La vista de conjunto de la máquina elegida, entrando a
                    // ella si hace falta; adentro y con esa vista, vuelve.
                    let inside = self.view == View::Machine;
                    if let Some(i) = machine
                        && let Some(m) = self.machines.get_mut(i)
                        && ((!inside && m.surface_overview_on()) || m.surface_overview())
                    {
                        if m.surface_overview_on() {
                            m.surface_locate(COLS, ROWS);
                        }
                        self.focus = i;
                        self.view = View::Machine;
                    }
                }
                UP | DOWN | LEFT | RIGHT => {
                    let (dx, dy) = match number {
                        UP => (0, -1),
                        DOWN => (0, 1),
                        LEFT => (-1, 0),
                        _ => (1, 0),
                    };
                    let levels = self.apc_levels();
                    let pages = levels.len().div_ceil(KNOBS);
                    let page = (self.apc_page(&levels) as i32 + dx).clamp(0, pages.saturating_sub(1) as i32) as usize;
                    if let Some(m) = machine.and_then(|i| self.machines.get_mut(i)) {
                        // En el detalle, ← → son las páginas de pistas (y de
                        // scenes, con A|B); con SHIFT, lo de los botones de
                        // disparo.
                        if steps && dx != 0 && pages > 0 && !self.apc.shift {
                            self.apc.page = page;
                            if m.surface_side().is_some() {
                                m.surface_steps_scroll(dx, 0, COLS, ROWS);
                            }
                            m.surface_levels_at(page * KNOBS, KNOBS);
                            return;
                        }
                        if steps { m.surface_steps_scroll(dx, dy, COLS, ROWS) } else { m.surface_scroll(dx, dy, COLS, ROWS) }
                    }
                }
                note if (note as usize) < PADS => {
                    let (col, row) = (note as usize % COLS, ROWS - 1 - note as usize / COLS);
                    if let Some(m) = machine.and_then(|i| self.machines.get_mut(i)) {
                        if steps { m.surface_steps_pad(col, row, COLS, ROWS) } else { m.surface_pad(col, row, COLS, ROWS) }
                    }
                }
                _ => {}
            }
        } else if msg.kind() == 0xB0 {
            // Mover un control sigue en la misma acción.
            self.history_input(false);
            match number {
                TRACK_FADER if channel < CHANNELS.min(COLS) => {
                    self.setup.channels[channel].volume = value;
                    self.push_levels(channel);
                }
                MASTER_FADER => {
                    self.setup.main.volume = value;
                    self.push_levels(MASTER);
                }
                CROSSFADER => {
                    if let Some(m) = self.apc_locked().or(machine).and_then(|i| self.machines.get_mut(i)) {
                        m.surface_fader(value);
                    }
                }
                TEMPO if value != 0 => {
                    let ticks = if value < 64 { value as f64 } else { value as f64 - 128.0 };
                    let from = self.apc.tempo.filter(|(_, when)| when.elapsed().as_millis() < 300).map_or(self.host_view().tempo, |(tempo, _)| tempo);
                    let (low, high) = tele_engine::TEMPO_RANGE;
                    let tempo = ((from + ticks * if self.apc.shift { 0.1 } else { 1.0 }) * 10.0).round() / 10.0;
                    let tempo = tempo.clamp(low, high);
                    self.apc.tempo = Some((tempo, std::time::Instant::now()));
                    self.engine.send(tele_engine::EngineCmd::SetTempo(tempo));
                }
                cc if (TRACK_KNOB..TRACK_KNOB + KNOBS as u8).contains(&cc) => {
                    let levels = self.apc_levels();
                    if !levels.is_empty() {
                        let track = self.apc_page(&levels) * KNOBS + (cc - TRACK_KNOB) as usize;
                        if let Some(m) = self.machines.get_mut(self.focus).filter(|_| track < levels.len()) {
                            m.set_surface_level(track, value);
                            self.apc.keys.insert([0xB0, cc], value);
                        }
                        return;
                    }
                    // El canal elegido: su ecualizador, su pan y sus envíos.
                    if let (Some(ch), Some(&knob)) = (self.apc_channel(), STRIP.get((cc - TRACK_KNOB) as usize)) {
                        // El ecualizador y el pan se pegan al centro.
                        let value = if !matches!(knob, 1 | 2) && (value as i32 - 64).abs() <= 2 { 64 } else { value };
                        *self.setup.channels[ch].knob_mut(knob) = value;
                        self.push_levels(ch);
                        self.apc.keys.insert([0xB0, cc], value);
                    }
                }
                cc if (DEVICE_KNOB..DEVICE_KNOB + KNOBS as u8).contains(&cc) => {
                    let k = (cc - DEVICE_KNOB) as usize;
                    if let Some(m) = machine.and_then(|i| self.machines.get_mut(i)) {
                        m.set_surface_knob(k, value);
                        // La perilla que se movió ya está donde se la dejó:
                        // no se le manda de vuelta el valor redondeado.
                        if let Some(at) = m.surface_knob(k) {
                            self.apc.keys.insert([0xB0, cc], at);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Las luces que corresponden a como está todo ahora.
    pub(crate) fn apc_lights(&self) -> Lights {
        let mut keys = Vec::new();
        let mut button = |channel: usize, note: u8, on: bool| keys.push(([0x90 | channel as u8, note], on as u8));
        for ch in 0..CHANNELS.min(COLS) {
            let c = &self.setup.channels[ch];
            button(ch, ACTIVATOR, !c.mute && self.channel_live(ch));
            button(ch, SOLO, c.solo);
        }
        let several = self.machines.len() > 1 || self.view == View::Machine;
        button(0, DEVICE_LEFT, several);
        button(0, DEVICE_RIGHT, several);
        let open = self.machines.get(self.focus).filter(|_| self.apc_steps());
        button(0, CLIP_DEVICE_VIEW, open.is_some_and(|m| m.surface_mode_on()));
        button(0, DEVICE_ON, open.is_some_and(|m| m.surface_mutes_on()));
        button(0, DEVICE_LOCK, self.apc_locked().is_some());
        button(0, DETAIL_VIEW, self.home.mix != MixView::Full);
        button(0, PLAY, self.engine.status().playing());
        let selected = self.apc_channel();
        for ch in 0..CHANNELS.min(COLS) {
            button(ch, TRACK_SELECT, selected == Some(ch));
        }
        for ch in 0..CHANNELS.min(COLS) {
            // 1 = A (amarillo), 2 = B (naranja).
            let side = self.apc_source(ch).and_then(|i| self.machines.get(i)?.surface_side());
            keys.push(([0x90 | ch as u8, CROSSFADE_AB], side.map_or(0, |b| 1 + b as u8)));
        }
        let machine = self.apc_machine().and_then(|i| self.machines.get(i));
        let mut button = |channel: usize, note: u8, on: bool| keys.push(([0x90 | channel as u8, note], on as u8));
        button(0, SESSION, self.view == View::Machine && machine.is_some_and(|m| m.surface_overview_on()));
        // Los botones de disparo: 1 encendido, 2 parpadea (lo que suena).
        let mut triggers = machine.map(|m| m.surface_triggers(COLS)).unwrap_or_default();
        triggers.resize(COLS, PadLight::Off);
        for (i, light) in triggers.into_iter().enumerate() {
            let value = match light {
                PadLight::Off => 0,
                PadLight::Playing | PadLight::Queued => 2,
                _ => 1,
            };
            keys.push(([0x90 | i as u8, CLIP_STOP], value));
        }
        let levels = self.apc_levels();
        let first = self.apc_page(&levels) * KNOBS;
        for k in 0..KNOBS {
            // A la derecha las de la máquina; arriba, sus pistas o, afuera del
            // detalle, el canal elegido.
            let knob = STRIP.get(k).copied();
            let strip = selected.zip(knob).map(|(ch, knob)| {
                let c = &self.setup.channels[ch];
                match knob {
                    0 => c.pan,
                    1 => c.send_a,
                    2 => c.send_b,
                    4 => c.eq_low,
                    5 => c.eq_mid,
                    _ => c.eq_high,
                }
            });
            let strip = if levels.is_empty() { strip } else { levels.get(first + k).copied() };
            let strip_style = if !levels.is_empty() || matches!(knob, Some(1 | 2)) { RING_VOLUME } else { RING_PAN };
            let own = machine.and_then(|m| m.surface_knob(k));
            for (ring, knob, at, style) in [(DEVICE_RING, DEVICE_KNOB, own, RING_VOLUME), (TRACK_RING, TRACK_KNOB, strip, strip_style)] {
                keys.push(([0xB0, ring + k as u8], if at.is_some() { style } else { RING_OFF }));
                if let Some(at) = at {
                    keys.push(([0xB0, knob + k as u8], at));
                }
            }
        }
        let steps = self.apc_steps();
        let mut pads = machine.map(|m| if steps { m.surface_steps(COLS, ROWS) } else { m.surface_pads(COLS, ROWS) }).unwrap_or_default();
        pads.resize(PADS, SurfacePad::default());
        Lights { keys, pads: pads.into_iter().map(pad_light).collect() }
    }

    /// Las luces, en texto: para probar el mapa sin el aparato.
    pub(crate) fn apc_report(&self) -> String {
        let lights = self.apc_lights();
        let lit: Vec<String> = lights.keys.iter().filter(|(_, v)| *v != 0).map(|(k, v)| format!("{:02X}.{:02X}={v}", k[0], k[1])).collect();
        let rows: Vec<String> = lights.pads.chunks(COLS).map(|row| row.iter().map(|p| if p.1 == 0 { format!("{:>3}", p.0) } else { format!("{:>2}{}", p.2, if p.1 == PULSE { '~' } else { '!' }) }).collect::<Vec<_>>().join(" ")).collect();
        format!("keys: {}\npads:\n{}", lit.join(" "), rows.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_left_pad_is_the_first_note_of_the_top_row_of_the_device() {
        // El aparato numera desde abajo a la izquierda: 0x00 abajo, 0x20 arriba.
        assert_eq!((pad_note(0, 0), pad_note(7, 0), pad_note(0, 4), pad_note(7, 4)), (0x20, 0x27, 0x00, 0x07));
    }

    #[test]
    fn what_is_pressed_or_released_gets_its_light_again() {
        let lit = Some((5, 0, 0));
        let mut apc = Apc { pads: vec![lit; PADS], keys: HashMap::from([([0x90, SESSION], 1), ([0x92, SOLO], 1)]), ..Apc::default() };
        // El de abajo a la izquierda, al soltarlo, y el de arriba, al tocarlo.
        for data in [[0x80, pad_note(0, ROWS - 1), 0], [0x90, pad_note(3, 0), 127], [0x92, SOLO, 127], [0xB0, 7, 9]] {
            apc.forget_light(&MidiMsg { data, ..MidiMsg::default() });
        }
        let gone: Vec<usize> = (0..PADS).filter(|&i| apc.pads[i].is_none()).collect();
        assert_eq!(gone, [3, (ROWS - 1) * COLS]);
        assert_eq!(apc.keys.into_keys().collect::<Vec<_>>(), [[0x90, SESSION]]);
    }

    #[test]
    fn a_pad_shows_its_colour_dim_lit_pulsing_or_blinking() {
        let pad = |color, light| pad_light(SurfacePad { color, light });
        assert_eq!(pad(1, PadLight::Off), (0, 0, 0));
        assert_eq!((pad(1, PadLight::Dim), pad(1, PadLight::On)), ((6, 0, 0), (5, 0, 0)));
        assert_eq!((pad(0, PadLight::Playing), pad(6, PadLight::Queued)), ((38, PULSE, 36), (0, BLINK, 37)));
        assert_eq!(PALETTE.len(), tele_ui::PAD_COLORS.len());
    }

    #[test]
    fn the_chosen_channel_is_the_pressed_one_until_another_machine_is_chosen() {
        // La máquina 0 entra por los canales 1 y 3; la 1, por el 2; el 4, nada.
        let sources = [Some(0), Some(1), Some(0), None];
        assert_eq!(chosen_channel(None, Some(0), &sources), Some(0));
        assert_eq!(chosen_channel(Some((2, Some(0))), Some(0), &sources), Some(2));
        // Uno sin máquina se elige igual, y la máquina sigue siendo la que era.
        assert_eq!(chosen_channel(Some((3, Some(0))), Some(0), &sources), Some(3));
        // Elegida otra máquina de otro modo, lo que se apretó ya no cuenta.
        assert_eq!(chosen_channel(Some((2, Some(0))), Some(1), &sources), Some(1));
        assert_eq!((chosen_channel(None, None, &sources), chosen_channel(None, Some(7), &sources)), (None, None));
    }

    #[test]
    fn the_device_buttons_are_the_ones_of_the_device() {
        // 1 y 2 en el aparato, con la flecha a la izquierda y a la derecha.
        assert_eq!((DEVICE_LEFT, DEVICE_RIGHT), (58, 59));
    }

    #[test]
    fn the_mode_message_is_the_introduction_of_the_protocol() {
        assert_eq!(mode(0x41), [0xF0, 0x47, 0x7F, 0x29, 0x60, 0x00, 0x04, 0x41, 0x00, 0x01, 0x00, 0xF7]);
    }
}
