//! La patchera (shift-tab): un panel por máquina, por externa y uno del
//! mixer, con sus jacks de audio y sus conectores MIDI, y los cables que van
//! de una salida a una entrada. Un cable se tiende arrastrando de un jack al
//! otro, y se saca tirando de la ficha que está en la entrada. A una entrada
//! MIDI pueden llegar varios.
//!
//! No guarda nada propio: los cables de audio son la entrada de cada canal
//! (`setup.channels[..].input`), los que entran a una pista de teletrack son las
//! entradas de esa pista en la part de ahora (las de su botón INPUT) y los de
//! MIDI las rutas (`setup.routes`).
//! Lo único suyo es el color de cada cable (`setup.cables`).

use crate::home::{CHANNELS, MASTER, Rect, kind, short, text};
use crate::setup::{self, Route};
use crate::{App, View};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::time::Instant;
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{col, small_c};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::HostView;
use tele_ui::i18n::t;

/// Los colores de los cables.
const PALETTE: [u32; 12] = [0xff4d3d, 0xff8a2a, 0xffc832, 0xb5e04c, 0x4fd58a, 0x35d9c8, 0x4ab8f5, 0x5b7bff, 0x9484ff, 0xe06bff, 0xff5a9a, 0xf2efe6];
/// Margen a los costados y separación entre paneles.
const M: i32 = 12;
const GAP: i32 = 8;
/// Ancho de la placa con el nombre, a la izquierda de un panel.
const PLATE: i32 = 116;
/// Separación entre jacks, como mucho.
const PITCH: i32 = 46;
/// Separación entre los jacks de una externa (sus leyendas son más largas).
const PITCH_IO: i32 = 54;
/// Alto de un panel y del mixer.
const PANEL_H: i32 = 84;
const MIXER_H: i32 = 150;
/// Lo que suma la segunda fila de jacks de un panel (las entradas de las pistas).
const ROW_H: i32 = 58;
/// A cuánto de un jack lo agarra el ratón.
const REACH: i32 = 15;
/// El resorte del cable: qué tan rápido vuelve a su lugar y cuánto se frena.
const SPRING: f32 = 90.0;
const DAMP: f32 = 5.0;

/// Un jack de la patchera, por el nombre con que el proyecto guarda lo que
/// tiene enchufado.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Jack {
    /// Una salida de audio: lo que puede entrar a un canal (una máquina, una
    /// pista suya, una externa o un par de entradas de la interfaz).
    AudioOut(String),
    /// La entrada de un canal del mixer.
    AudioIn(usize),
    /// La entrada de una pista de audio de una máquina (pista desde 1): de la
    /// interfaz o de la salida principal de otra máquina.
    TrackIn(String, usize),
    /// Una salida MIDI: el origen de una ruta.
    MidiOut(String),
    /// Una entrada MIDI: el destino de una ruta.
    MidiIn(String),
    /// La salida de un canal del mixer ([`MASTER`] = la del principal). Sin
    /// cable, un canal va al principal.
    ChanOut(usize),
    /// Un par de salidas de la interfaz de audio (0 = salidas 1/2).
    DeviceOut(usize),
    /// Un jack de una interfaz que no se está usando (o que el motor no
    /// alcanza): se ve, pero no lleva cables.
    Idle(String),
}

impl Jack {
    fn midi(&self) -> bool {
        matches!(self, Jack::MidiOut(_) | Jack::MidiIn(_))
    }

    fn output(&self) -> bool {
        matches!(self, Jack::AudioOut(_) | Jack::MidiOut(_) | Jack::ChanOut(_))
    }

    /// Entre qué jacks va un cable: los de MIDI, los que entran al mixer y
    /// los que salen de él. Uno que no se usa, con ninguno.
    fn class(&self) -> Option<u8> {
        match self {
            Jack::MidiOut(_) | Jack::MidiIn(_) => Some(0),
            Jack::AudioOut(_) | Jack::AudioIn(_) | Jack::TrackIn(..) => Some(1),
            Jack::ChanOut(_) | Jack::DeviceOut(_) => Some(2),
            Jack::Idle(_) => None,
        }
    }

    /// La máquina de un jack MIDI (el THRU es de la misma).
    fn owner(&self) -> Option<&str> {
        match self {
            Jack::MidiOut(n) => Some(setup::thru_of(n).unwrap_or(n)),
            Jack::MidiIn(n) => Some(n),
            _ => None,
        }
    }

    /// Se puede tender un cable entre los dos: del mismo tipo, de una salida
    /// a una entrada, y no de una máquina a sí misma.
    fn fits(&self, other: &Jack) -> bool {
        // A una pista no le entra su propia máquina, ni una pista suelta de otra.
        if let (Jack::TrackIn(m, _), Jack::AudioOut(n)) | (Jack::AudioOut(n), Jack::TrackIn(m, _)) = (self, other)
            && (n == m || setup::track_of(n).is_some())
        {
            return false;
        }
        self.class().is_some() && self.class() == other.class() && self.output() != other.output() && (!self.midi() || self.owner() != other.owner())
    }
}

/// Un panel que no es de una máquina: su nombre, su color y sus jacks con
/// sus leyendas.
type IoPanel = (String, u32, Vec<(Jack, String)>);

/// Dónde está un jack y qué dice su leyenda.
struct Spot {
    jack: Jack,
    x: i32,
    y: i32,
    label: String,
    /// Segunda leyenda, arriba de la primera (el nombre del canal).
    over: String,
}

struct Panel {
    r: Rect,
    title: String,
    color: u32,
    /// El nombre va en una placa a la izquierda (si no, arriba).
    plate: bool,
    /// Leyendas de los grupos de jacks: dónde van (la altura, desde arriba
    /// del panel) y qué dicen.
    groups: Vec<(i32, i32, String)>,
}

/// Todo lo que hay en la patchera, con su lugar.
struct Bay {
    panels: Vec<Panel>,
    spots: Vec<Spot>,
    /// Lo más bajo que puede colgar un cable.
    floor: f32,
}

impl Bay {
    fn spot(&self, jack: &Jack) -> Option<(f32, f32)> {
        self.spots.iter().find(|s| s.jack == *jack).map(|s| (s.x as f32, s.y as f32))
    }

    /// El jack que está bajo el ratón.
    fn at(&self, x: i32, y: i32) -> Option<&Spot> {
        let far = |s: &&Spot| (s.x - x).pow(2) + (s.y - y).pow(2);
        self.spots.iter().filter(|s| far(s) <= REACH * REACH).min_by_key(far)
    }
}

/// El punto del que cuelga un cable: lo que lo hace balancearse.
#[derive(Clone, Copy, Default, Debug)]
struct Bob {
    pos: (f32, f32),
    vel: (f32, f32),
}

impl Bob {
    fn at(pos: (f32, f32)) -> Self {
        Self { pos, vel: (0.0, 0.0) }
    }

    /// Avanza `dt` segundos hacia `rest`, como colgado de un resorte.
    fn step(&mut self, rest: (f32, f32), dt: f32) {
        let h = dt / 2.0;
        for _ in 0..2 {
            self.vel.0 += (SPRING * (rest.0 - self.pos.0) - DAMP * self.vel.0) * h;
            self.vel.1 += (SPRING * (rest.1 - self.pos.1) - DAMP * self.vel.1) * h;
            self.pos.0 += self.vel.0 * h;
            self.pos.1 += self.vel.1 * h;
        }
    }
}

/// Dónde descansa el punto del que cuelga un cable tendido de `a` a `b`:
/// más abajo cuanto más largo, sin pasar de `floor`.
fn rest(a: (f32, f32), b: (f32, f32), floor: f32) -> (f32, f32) {
    let long = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    let droop = (long * 0.16 + 22.0).clamp(26.0, 120.0);
    let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    // La curva no baja más que la mitad de camino entre su punta más baja
    // y este punto: cerca del piso cuelga menos, o nada.
    let y = (mid.1 + 2.0 * droop).min(2.0 * floor - a.1.max(b.1));
    (mid.0, y)
}

/// Un cable a medio tender: una punta en un jack y la otra en la mano.
struct Drag {
    fixed: Jack,
    color: u8,
    bob: Bob,
}

#[derive(Default)]
pub(crate) struct Patch {
    drag: Option<Drag>,
    /// De dónde cuelga cada cable tendido, por sus dos puntas.
    hangs: Vec<(String, Bob)>,
    mouse: (i32, i32),
    last: Option<Instant>,
    size: (i32, i32),
    /// Para elegir el color de un cable nuevo.
    rng: u32,
    /// Hasta dónde llega cada píxel de la línea que se está trazando.
    cover: Vec<f32>,
    /// Las interfaces de audio del sistema, como estaban al abrir la patchera.
    ports: Vec<tele_engine::AudioPort>,
}

/// El jack de un par de una interfaz que no está en uso.
fn idle(device: &str, input: bool, pair: usize) -> Jack {
    Jack::Idle(format!("{device}/{}/{pair}", if input { "in" } else { "out" }))
}

/// La interfaz, si es de sus entradas y el par (desde 1) de un jack sin uso.
fn idle_pair(id: &str) -> Option<(&str, bool, usize)> {
    let mut parts = id.rsplitn(3, '/');
    let (pair, side, device) = (parts.next()?.parse().ok()?, parts.next()?, parts.next()?);
    Some((device, side == "in", pair))
}

/// Cómo se guarda el color del cable de `from` a `to`. El de una interfaz
/// que no está se llama igual que cuando está: vuelve con su color.
fn cable_key(from: &Jack, to: &Jack) -> String {
    match (from, to) {
        (Jack::Idle(id), Jack::AudioIn(ch)) => match idle_pair(id) {
            Some((_, _, k)) => cable_key(&Jack::AudioOut(format!("in {k}")), &Jack::AudioIn(*ch)),
            None => String::new(),
        },
        (Jack::ChanOut(ch), Jack::Idle(id)) => match idle_pair(id) {
            Some((_, _, k)) => cable_key(&Jack::ChanOut(*ch), &Jack::DeviceOut(k - 1)),
            None => String::new(),
        },
        (Jack::AudioOut(a), Jack::AudioIn(ch)) => format!("a:{a}>ch {}", ch + 1),
        (Jack::AudioOut(a), Jack::TrackIn(m, k)) => format!("t:{a}>{}", setup::track_out(m, *k)),
        (Jack::MidiOut(a), Jack::MidiIn(b)) => format!("m:{a}>{b}"),
        (Jack::ChanOut(ch), Jack::DeviceOut(k)) => format!("o:{}>out {}", if *ch == MASTER { "main".to_string() } else { format!("ch {}", ch + 1) }, k + 1),
        _ => String::new(),
    }
}

/// Si siguiendo los cables `(de, a)` se llega de `from` a `to`.
fn reaches(feeds: &[(String, String)], from: &str, to: &str) -> bool {
    let mut seen = vec![from];
    let mut at = 0;
    while let Some(&now) = seen.get(at) {
        for (_, next) in feeds.iter().filter(|(a, _)| a == now) {
            if !seen.contains(&next.as_str()) {
                seen.push(next);
            }
        }
        at += 1;
    }
    seen[1..].contains(&to)
}

/// El bus por el que entra otra máquina a una pista, si es lo que le entra.
fn bus_of((l, _): (u8, u8)) -> Option<usize> {
    (l as usize).checked_sub(tele_core::BUS_CHANNEL + 1).map(|c| c / 2)
}

/// El bus de la máquina `name` (desde 0): el que ya tenía o uno nuevo. Con
/// todos tomados, el de una que ya no está.
fn take_bus(buses: &mut Vec<String>, name: &str, there: impl Fn(&str) -> bool) -> Option<usize> {
    if let Some(k) = buses.iter().position(|b| b == name) {
        return Some(k);
    }
    if buses.len() < tele_core::BUSES {
        buses.push(name.to_string());
        return Some(buses.len() - 1);
    }
    let k = buses.iter().position(|b| !there(b))?;
    buses[k] = name.to_string();
    Some(k)
}

/// De qué pares de la interfaz (desde 1) son las entradas de una pista.
fn pairs_of((l, r): (u8, u8)) -> Vec<usize> {
    let mut pairs: Vec<usize> = [l, r].into_iter().filter(|&c| c > 0).map(|c| (c as usize).div_ceil(2)).collect();
    pairs.dedup();
    pairs
}

/// Las entradas que le quedan a una pista al sacarle el par `k`: si queda
/// una sola, suena en mono.
fn unplug_pair(ins: (u8, u8), k: usize) -> (u8, u8) {
    let mut left = [ins.0, ins.1].into_iter().filter(|&c| c > 0 && (c as usize).div_ceil(2) != k);
    (left.next().unwrap_or(0), left.next().unwrap_or(0))
}

/// Suma la ruta MIDI de `from` a `to`, sin sacar las que ya llegan a `to`.
/// La que estaba queda última: es la que sale primero al tirar de la entrada.
fn plug_midi(routes: &mut Vec<Route>, from: &str, to: &str) {
    routes.retain(|r| !(r.from == from && r.to == to));
    routes.push(Route { from: from.into(), to: to.into() });
}

/// El color que le toca a un cable que no tiene uno guardado: siempre el mismo.
fn fallback_color(key: &str) -> u8 {
    (key.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619)) % PALETTE.len() as u32) as u8
}

/// Un disco suavizado.
fn disc(c: &mut Canvas, cx: f32, cy: f32, r: f32, color: u32, alpha: f32) {
    for y in (cy - r - 1.0).floor() as i32..=(cy + r + 1.0).ceil() as i32 {
        for x in (cx - r - 1.0).floor() as i32..=(cx + r + 1.0).ceil() as i32 {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            c.blend(x, y, color, (r + 0.5 - d).clamp(0.0, 1.0) * alpha);
        }
    }
}

/// Un aro suavizado de `width` de grosor.
fn ring(c: &mut Canvas, cx: f32, cy: f32, r: f32, width: f32, color: u32, alpha: f32) {
    for y in (cy - r - 1.0).floor() as i32..=(cy + r + 1.0).ceil() as i32 {
        for x in (cx - r - 1.0).floor() as i32..=(cx + r + 1.0).ceil() as i32 {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            c.blend(x, y, color, (width / 2.0 + 0.5 - (d - r + width / 2.0).abs()).clamp(0.0, 1.0) * alpha);
        }
    }
}

/// La curva de un cable de `a` a `b` que cuelga de `bob`.
fn curve(a: (f32, f32), bob: (f32, f32), b: (f32, f32)) -> Vec<(f32, f32)> {
    const N: usize = 40;
    (0..=N)
        .map(|i| {
            let t = i as f32 / N as f32;
            let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            (u * a.0 + v * bob.0 + w * b.0, u * a.1 + v * bob.1 + w * b.1)
        })
        .collect()
}

impl Patch {
    /// Una línea gruesa y suavizada por `pts`. Cada píxel se pinta una sola
    /// vez, con lo más cerca que le pasa la línea: sin cuentas en las uniones.
    fn stroke(&mut self, c: &mut Canvas, pts: &[(f32, f32)], shift: (f32, f32), r: f32, color: u32, alpha: f32) {
        let (w, h) = (c.w, c.h);
        if self.cover.len() != w * h {
            self.cover = vec![0.0; w * h];
        }
        for paint in [false, true] {
            for s in pts.windows(2) {
                let (a, b) = ((s[0].0 + shift.0, s[0].1 + shift.1), (s[1].0 + shift.0, s[1].1 + shift.1));
                let clamp = |v: f32, max: usize| v.clamp(0.0, max as f32) as usize;
                let (x0, x1) = (clamp(a.0.min(b.0) - r - 1.0, w), clamp(a.0.max(b.0) + r + 2.0, w));
                let (y0, y1) = (clamp(a.1.min(b.1) - r - 1.0, h), clamp(a.1.max(b.1) + r + 2.0, h));
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len2 = (dx * dx + dy * dy).max(1e-6);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let cell = &mut self.cover[y * w + x];
                        if paint {
                            c.blend(x as i32, y as i32, color, std::mem::take(cell) * alpha);
                            continue;
                        }
                        let (px, py) = (x as f32 - a.0, y as f32 - a.1);
                        let t = ((px * dx + py * dy) / len2).clamp(0.0, 1.0);
                        let d = ((px - t * dx).powi(2) + (py - t * dy).powi(2)).sqrt();
                        *cell = cell.max((r + 0.5 - d).clamp(0.0, 1.0));
                    }
                }
            }
        }
    }

    /// Un cable: su sombra sobre los paneles, el contorno, el cuerpo y el brillo.
    fn cable(&mut self, c: &mut Canvas, pts: &[(f32, f32)], midi: bool, color: u32, shadow: bool) {
        let r = if midi { 2.2 } else { 3.0 };
        if shadow {
            self.stroke(c, pts, (3.0, 6.0), r + 1.5, 0x000000, 0.30);
            return;
        }
        self.stroke(c, pts, (0.0, 0.0), r + 1.0, skin::mix(color, 0x000000, 0.6), 1.0);
        self.stroke(c, pts, (0.0, 0.0), r, color, 1.0);
        self.stroke(c, pts, (-0.8, -0.9), r * 0.35, skin::mix(color, 0xffffff, 0.55), 0.85);
    }

    fn random(&mut self) -> u32 {
        if self.rng == 0 {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos());
            self.rng = nanos | 1;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }
}

/// El hueco de un conector: los jacks son de metal y plástico negro en
/// cualquier paleta.
const HOLE: u32 = 0x081015;

/// El jack de audio: la tuerca, el cuello y el agujero.
fn audio_jack(c: &mut Canvas, x: f32, y: f32) {
    disc(c, x, y + 1.0, 12.0, 0x000000, 0.5);
    disc(c, x, y, 11.0, 0x4a626c, 1.0);
    disc(c, x - 0.8, y - 0.8, 9.6, 0xa3b9bf, 1.0);
    disc(c, x, y, 8.0, 0x5b757d, 1.0);
    disc(c, x, y, 6.0, HOLE, 1.0);
    disc(c, x, y, 4.0, 0x000000, 1.0);
}

/// El conector MIDI: el aro, la cara negra, los cinco contactos y la muesca.
fn midi_jack(c: &mut Canvas, x: f32, y: f32) {
    disc(c, x, y + 1.0, 13.0, 0x000000, 0.5);
    disc(c, x, y, 12.0, 0x4a626c, 1.0);
    disc(c, x - 0.6, y - 0.6, 11.0, 0x8ba2a9, 1.0);
    disc(c, x, y, 9.8, HOLE, 1.0);
    for k in 0..5 {
        let a = std::f32::consts::PI * k as f32 / 4.0;
        disc(c, x + 6.0 * a.cos(), y + 6.0 * a.sin(), 1.3, 0x86a0a6, 1.0);
    }
    c.rect(x as i32 - 2, y as i32 - 10, 4, 3, 0x5b757d);
}

/// La ficha de un cable enchufada en un jack.
fn plug(c: &mut Canvas, x: f32, y: f32, midi: bool, color: u32) {
    if midi {
        disc(c, x + 1.0, y + 2.0, 11.0, 0x000000, 0.45);
        disc(c, x, y, 10.2, tok::frame(), 1.0);
        disc(c, x - 0.6, y - 0.6, 8.8, tok::key(), 1.0);
        ring(c, x, y, 7.0, 2.0, color, 1.0);
        disc(c, x, y, 2.6, color, 1.0);
    } else {
        disc(c, x + 1.0, y + 2.0, 9.5, 0x000000, 0.45);
        disc(c, x, y, 8.6, skin::mix(color, 0x000000, 0.6), 1.0);
        disc(c, x, y, 7.4, color, 1.0);
        disc(c, x - 2.4, y - 2.6, 2.4, 0xffffff, 0.4);
    }
}

impl App {
    /// Abre o cierra la patchera.
    pub(crate) fn toggle_patch(&mut self) {
        self.patch.drag = None;
        self.view = if self.view == View::Patch { View::Home } else { View::Patch };
    }

    /// Los paneles y los jacks para una ventana de `w` × `h`.
    fn bay(&self, w: i32, h: i32) -> Bay {
        let (top, bottom) = (25 + 10, h - 22 - 8);
        // Lo que no es una máquina: la interfaz de audio, el clock y las
        // externas, en fila sobre el mixer.
        let mut io: Vec<IoPanel> = Vec::new();
        // Las interfaces de audio, todas: la que está abierta lleva cables;
        // las demás se ven apagadas.
        let in_name = self.engine.audio.input.clone().filter(|_| self.engine.in_channels > 0);
        let out_name = self.engine.audio.output.clone().unwrap_or_else(|| self.engine.device_name.clone());
        let mut ports = self.patch.ports.clone();
        for name in in_name.iter().chain([&out_name]).chain(self.setup.parked.keys()) {
            if !ports.iter().any(|p| p.name == *name) {
                ports.push(tele_engine::AudioPort { name: name.clone(), ins: 0, outs: 0 });
            }
        }
        for p in &ports {
            let (ins_on, outs_on) = (in_name.as_ref() == Some(&p.name), out_name == p.name);
            // De la abierta se sabe cuántos canales dio de verdad.
            let ins = if ins_on { self.engine.in_channels } else { p.ins as usize }.div_ceil(2).min(16);
            let outs = if outs_on { self.out_pairs() } else { (p.outs as usize).div_ceil(2).min(tele_engine::mixer::OUT_PAIRS) };
            // Con cables guardados, que estén los jacks donde iban.
            let parked = self.setup.parked.get(&p.name);
            let ins = ins.max(parked.and_then(|k| k.ins.iter().map(|c| c[0]).max()).unwrap_or(0));
            let outs = outs.max(parked.and_then(|k| k.outs.iter().map(|c| c[1]).max()).unwrap_or(0));
            let mut jacks = Vec::new();
            for k in 1..=ins {
                let jack = if ins_on && k <= setup::IN_PAIRS && k <= self.engine.in_channels.div_ceil(2) { Jack::AudioOut(format!("in {k}")) } else { idle(&p.name, true, k) };
                jacks.push((jack, setup::in_label(k)));
            }
            for k in 1..=outs {
                let jack = if outs_on && k <= self.out_pairs() { Jack::DeviceOut(k - 1) } else { idle(&p.name, false, k) };
                jacks.push((jack, setup::out_label(k)));
            }
            if !jacks.is_empty() {
                let live = jacks.iter().any(|(j, _)| !matches!(j, Jack::Idle(_)));
                io.push((p.name.chars().take(28).collect::<String>().to_uppercase(), if live { tok::lit() } else { tok::off() }, jacks));
            }
        }
        io.push(("CLOCK".into(), tok::lit(), vec![(Jack::MidiOut(setup::CLOCK.into()), "MIDI OUT".into())]));
        for e in &self.setup.external {
            let mut jacks = Vec::new();
            if e.audio_in.is_some() {
                jacks.push((Jack::AudioOut(e.name.clone()), "AUDIO".to_string()));
            }
            // Lo que le mandamos entra por su MIDI IN; lo que manda sale por su OUT.
            if e.midi_out.is_some() {
                jacks.push((Jack::MidiIn(e.name.clone()), "MIDI IN".to_string()));
            }
            if e.midi_in.is_some() {
                jacks.push((Jack::MidiOut(e.name.clone()), "MIDI OUT".to_string()));
            }
            if !jacks.is_empty() {
                io.push((e.name.chars().take(22).collect::<String>().to_uppercase(), col::fg(), jacks));
            }
        }
        let width = |p: &IoPanel| (p.2.len() as i32 * PITCH_IO + 20).max(skin::spaced_w(&p.0, 1) + 24 + 18);
        // En qué fila cae cada uno.
        let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
        let mut x = M;
        for (i, p) in io.iter().enumerate() {
            if x + width(p) > w - M && x > M {
                rows.push(Vec::new());
                x = M;
            }
            rows.last_mut().expect("hay una fila").push(i);
            x += width(p) + GAP;
        }
        // Las máquinas van de a dos por fila; la fila que tiene entradas de
        // pista es más alta.
        let ins: Vec<usize> = (0..self.instances.len()).map(|i| self.machines.get(i).map_or(0, |m| m.audio_ins().len())).collect();
        let tall: Vec<i32> = ins.chunks(2).map(|row| if row.iter().any(|&n| n > 0) { ROW_H } else { 0 }).collect();
        let stacked = (tall.len() + rows.len()) as i32;
        // Si no entra todo, los paneles se achican.
        let ph = PANEL_H.min((bottom - top - MIXER_H - stacked * GAP - tall.iter().sum::<i32>()) / stacked.max(1)).max(58);

        let mut panels = Vec::new();
        let mut spots = Vec::new();
        let half = (w - 2 * M - GAP) / 2;
        for (i, m) in self.instances.iter().enumerate() {
            let r = Rect { x: M + (i as i32 % 2) * (half + GAP), y: top + (i as i32 / 2) * (ph + GAP) + tall[..i / 2].iter().sum::<i32>(), w: half, h: ph + if ins[i] > 0 { ROW_H } else { 0 } };
            let tracks = if crate::fleet::kind_of(&m.id) == "teletrack" { tele_engine::SUB_OUTS } else { 0 };
            let mut audio: Vec<(Jack, String)> = (1..=tracks).map(|k| (Jack::AudioOut(setup::track_out(&m.id, k)), format!("T{k}"))).collect();
            audio.push((Jack::AudioOut(m.id.clone()), if tracks > 0 { "MAIN".into() } else { "OUT".into() }));
            let midi = [(Jack::MidiIn(m.id.clone()), "IN"), (Jack::MidiOut(m.id.clone()), "OUT"), (Jack::MidiOut(setup::thru(&m.id)), "THRU")];
            let (x0, x1) = (r.x + PLATE, r.x + r.w - 12);
            let pitch = PITCH.min((x1 - x0 - 20) / (audio.len() + midi.len()) as i32);
            // Con entradas de pista, arriba van ellas y abajo las salidas.
            let cy = r.y + ph - 26;
            let out_y = cy + if ins[i] > 0 { ROW_H } else { 0 };
            let midi_x = x1 - midi.len() as i32 * pitch;
            for (k, (jack, label)) in audio.into_iter().enumerate() {
                spots.push(Spot { jack, x: x0 + pitch / 2 + k as i32 * pitch, y: out_y, label, over: String::new() });
            }
            for (k, (jack, label)) in midi.into_iter().enumerate() {
                spots.push(Spot { jack, x: midi_x + pitch / 2 + k as i32 * pitch, y: cy, label: label.into(), over: String::new() });
            }
            let low = ph - 26 + ROW_H - 42;
            let mut groups = vec![(x0 + 4, if ins[i] > 0 { low } else { 6 }, "AUDIO OUT".to_string()), (midi_x + 4, 6, "MIDI".to_string())];
            // Arriba de la salida de cada pista, su entrada.
            for k in 1..=ins[i] {
                spots.push(Spot { jack: Jack::TrackIn(m.id.clone(), k), x: x0 + pitch / 2 + (k as i32 - 1) * pitch, y: cy, label: if ins[i] > 1 { format!("T{k}") } else { "IN".into() }, over: String::new() });
            }
            if ins[i] > 0 {
                groups.push((x0 + 4, 6, format!("AUDIO IN · {}", self.machines[i].audio_ins_of())));
            }
            panels.push(Panel { r, title: short(&m.id, 12), color: kind(&m.id).2, plate: true, groups });
        }

        let mixer = Rect { x: M, y: bottom - MIXER_H, w: w - 2 * M, h: MIXER_H };
        for (k, row) in rows.iter().enumerate() {
            let y = mixer.y - (rows.len() - k) as i32 * (ph + GAP);
            let mut x = M;
            for &i in row {
                let p = &io[i];
                let r = Rect { x, y, w: width(p), h: ph };
                for (j, (jack, label)) in p.2.iter().enumerate() {
                    spots.push(Spot { jack: jack.clone(), x: r.x + 10 + PITCH_IO / 2 + j as i32 * PITCH_IO, y: r.y + r.h - 26, label: label.clone(), over: String::new() });
                }
                panels.push(Panel { r, title: p.0.clone(), color: p.1, plate: false, groups: Vec::new() });
                x += r.w + GAP;
            }
        }

        // El mixer: arriba la entrada de cada canal, abajo su salida, y al
        // final la del principal.
        let x0 = mixer.x + PLATE;
        let pitch = (mixer.x + mixer.w - 12 - x0) / (CHANNELS as i32 + 1);
        let (in_y, out_y) = (mixer.y + 64, mixer.y + mixer.h - 22);
        for ch in 0..CHANNELS {
            let x = x0 + pitch / 2 + ch as i32 * pitch;
            let over = self.channel_label(ch, (pitch / 6 - 1).max(2) as usize);
            spots.push(Spot { jack: Jack::AudioIn(ch), x, y: in_y, label: format!("{:02}", ch + 1), over });
            spots.push(Spot { jack: Jack::ChanOut(ch), x, y: out_y, label: format!("{:02}", ch + 1), over: String::new() });
        }
        spots.push(Spot { jack: Jack::ChanOut(MASTER), x: x0 + pitch / 2 + CHANNELS as i32 * pitch, y: out_y, label: "MAIN".into(), over: String::new() });
        panels.push(Panel { r: mixer, title: "MIXER".into(), color: tok::ink(), plate: true, groups: vec![(x0 + 4, 6, "CHANNEL INPUTS".into()), (x0 + 4, out_y - mixer.y - 42, "OUTPUTS".into())] });
        Bay { panels, spots, floor: (h - 28) as f32 }
    }

    /// Si cambió la interfaz de audio abierta, los cables de la de antes se
    /// guardan y los de ésta vuelven (ver [`setup::Setup::follow_interface`]).
    pub(crate) fn patch_follow_interfaces(&mut self) {
        let input = self.engine.audio.input.clone().filter(|_| self.engine.in_channels > 0).unwrap_or_default();
        let output = self.engine.audio.output.clone().unwrap_or_else(|| self.engine.device_name.clone());
        let moved = [self.setup.follow_interface(true, &input), self.setup.follow_interface(false, &output)];
        if moved != [false, false] {
            self.prune_colors();
            for ch in 0..=CHANNELS {
                self.push_routing(ch);
                self.push_levels(ch);
            }
        }
    }

    /// De dónde viene lo que entra por esas dos entradas de una pista: otra
    /// máquina, o los pares de la interfaz.
    fn feeding(&self, ins: (u8, u8)) -> Vec<String> {
        match bus_of(ins) {
            Some(bus) => self.setup.buses.get(bus).filter(|n| self.instances.iter().any(|i| i.id == **n)).cloned().into_iter().collect(),
            None => pairs_of(ins).into_iter().map(|k| format!("in {k}")).collect(),
        }
    }

    /// En cada cuadro: a las máquinas que eligen en su ventana qué les entra
    /// (teletaur) se les dice qué hay, y se tiende el cable que pidan.
    pub(crate) fn audio_sources_tick(&mut self) {
        for i in 0..self.machines.len() {
            if !self.machines[i].wants_audio_sources() {
                continue;
            }
            let id = self.instances[i].id.clone();
            let inp = Jack::TrackIn(id.clone(), 1);
            if let Some(name) = self.machines[i].audio_request() {
                if name.is_empty() {
                    for from in self.machines[i].audio_ins().first().map_or(Vec::new(), |&ins| self.feeding(ins)) {
                        self.patch_disconnect(&Jack::AudioOut(from), &inp);
                    }
                    self.prune_colors();
                } else {
                    let color = self.fresh_color();
                    self.patch_connect(&Jack::AudioOut(name), &inp, color);
                }
            }
            let now = self.machines[i].audio_ins().first().map_or(Vec::new(), |&ins| self.feeding(ins));
            let machines = self.instances.iter().filter(|m| m.id != id).map(|m| m.id.clone());
            let inputs = (1..=self.engine.in_channels.div_ceil(2)).map(|k| format!("in {k}"));
            let sources = machines.chain(inputs).map(|n| (n.clone(), now.contains(&n))).collect();
            self.machines[i].audio_sources(sources);
        }
    }

    /// Los cables que hay tendidos: de qué salida a qué entrada.
    fn patch_cables(&self) -> Vec<(Jack, Jack)> {
        let audio = self.setup.channels.iter().enumerate().filter(|(_, c)| !c.input.is_empty()).map(|(ch, c)| (Jack::AudioOut(c.input.clone()), Jack::AudioIn(ch)));
        let midi = self.setup.routes.iter().map(|r| (Jack::MidiOut(r.from.clone()), Jack::MidiIn(r.to.clone())));
        // Lo que entra a las pistas: un cable por par de la interfaz, o el de
        // la otra máquina.
        let tracks = self.instances.iter().zip(&self.machines).flat_map(|(i, m)| {
            m.audio_ins().into_iter().enumerate().flat_map(move |(t, ins)| {
                self.feeding(ins).into_iter().map(move |n| (Jack::AudioOut(n), Jack::TrackIn(i.id.clone(), t + 1)))
            })
        });
        // Lo que sale del mixer: el principal, siempre, y los canales que
        // van directo a un par de la interfaz.
        let pair = |output: &str| match setup::parse_dest(output) {
            tele_engine::mixer::Dest::Out(k) => Some(k as usize),
            _ => None,
        };
        let outs = self.setup.channels.iter().enumerate().filter_map(|(ch, c)| Some((Jack::ChanOut(ch), Jack::DeviceOut(pair(&c.output)?))));
        let main = (Jack::ChanOut(MASTER), Jack::DeviceOut(self.main_pair() - 1));
        let mut cables: Vec<(Jack, Jack)> = audio.chain(tracks).chain(midi).chain(outs).chain([main]).collect();
        // Los de las interfaces que no están: guardados hasta que vuelvan.
        for (device, park) in &self.setup.parked {
            cables.extend(park.ins.iter().filter(|c| c[1] >= 1).map(|&[k, ch]| (idle(device, true, k), Jack::AudioIn(ch - 1))));
            cables.extend(park.outs.iter().map(|&[ch, k]| (Jack::ChanOut(if ch == 0 { MASTER } else { ch - 1 }), idle(device, false, k))));
        }
        cables
    }

    fn cable_color(&self, key: &str) -> u8 {
        self.setup.cables.get(key).copied().unwrap_or_else(|| fallback_color(key)) % PALETTE.len() as u8
    }

    /// Un color al azar para un cable nuevo, de los que menos se usan.
    fn fresh_color(&mut self) -> u8 {
        let mut used = [0usize; PALETTE.len()];
        for (from, to) in self.patch_cables() {
            used[self.cable_color(&cable_key(&from, &to)) as usize] += 1;
        }
        let least = used.iter().copied().min().unwrap_or(0);
        let free: Vec<u8> = (0..PALETTE.len() as u8).filter(|&k| used[k as usize] == least).collect();
        free[self.patch.random() as usize % free.len()]
    }

    /// Los colores de los cables que ya no están no se guardan.
    fn prune_colors(&mut self) {
        let keys: Vec<String> = self.patch_cables().iter().map(|(a, b)| cable_key(a, b)).collect();
        // Los de las pistas son de cada part: los de otra siguen guardados.
        let ids: Vec<String> = self.instances.iter().map(|i| format!(">{}:", i.id)).collect();
        self.setup.cables.retain(|k, _| keys.contains(k) || (k.starts_with("t:") && ids.iter().any(|i| k.contains(i.as_str()))));
    }

    /// Las entradas de la pista `track` (desde 1) de la máquina `id`, y su lugar.
    fn track_ins(&self, id: &str, track: usize) -> Option<(usize, (u8, u8))> {
        let i = self.instances.iter().position(|m| m.id == id)?;
        Some((i, *self.machines.get(i)?.audio_ins().get(track.checked_sub(1)?)?))
    }

    /// Si a la máquina `who` le llega el audio de `from`, directo o a través
    /// de otras, por las entradas de sus pistas.
    fn hears(&self, who: &str, from: &str) -> bool {
        let feeds: Vec<(String, String)> = self.patch_cables().into_iter().filter_map(|(a, b)| if let (Jack::AudioOut(a), Jack::TrackIn(b, _)) = (a, b) { Some((a, b)) } else { None }).collect();
        reaches(&feeds, from, who)
    }

    /// Tiende un cable de `out` a `inp`. Una entrada de audio tiene lugar
    /// para un solo cable: el que estaba se va. A una de MIDI pueden llegar
    /// varios, y lo que traen se mezcla.
    fn patch_connect(&mut self, out: &Jack, inp: &Jack, color: u8) {
        let out_jack = out;
        // Lo que estaba guardado para esa entrada (o esa salida del mixer)
        // deja su lugar al cable nuevo.
        for park in self.setup.parked.values_mut() {
            match (out, inp) {
                (_, Jack::AudioIn(ch)) => park.ins.retain(|c| c[1] != ch + 1),
                (Jack::ChanOut(ch), _) => park.outs.retain(|c| c[0] != if *ch == MASTER { 0 } else { ch + 1 }),
                _ => {}
            }
        }
        self.setup.parked.retain(|_, p| !p.ins.is_empty() || !p.outs.is_empty());
        match (out, inp) {
            (Jack::AudioOut(name), Jack::AudioIn(ch)) => {
                self.setup.channels[*ch].input = name.clone();
                self.setup.cables.insert(cable_key(out, inp), color);
                self.prune_colors();
                self.push_routing(*ch);
            }
            (Jack::AudioOut(name), Jack::TrackIn(id, track)) => {
                let Some((i, _)) = self.track_ins(id, *track) else { return };
                let (l, r) = if let Some(k) = setup::in_pair(name) {
                    // Si a la interfaz le falta la derecha del par, va en mono.
                    (k as u8 * 2 - 1, if k * 2 <= self.engine.in_channels { k as u8 * 2 } else { 0 })
                } else if self.instances.iter().any(|m| m.id == *name) {
                    // Dos que se escuchan en ronda se realimentarían.
                    if self.hears(name, id) {
                        self.toast = Some((Instant::now(), t("patch.loop").to_string()));
                        return;
                    }
                    let Some(bus) = take_bus(&mut self.setup.buses, name, |b| self.instances.iter().any(|m| m.id == b)) else { return };
                    self.push_buses();
                    let l = (tele_core::BUS_CHANNEL + 2 * bus + 1) as u8;
                    (l, l + 1)
                } else if let Some([a, b]) = self.setup.external.iter().find(|e| e.name == *name).and_then(|e| e.audio_in) {
                    // Una externa: las entradas por las que suena.
                    (a as u8, b as u8)
                } else {
                    return;
                };
                self.machines[i].set_audio_in(track - 1, l, r);
                self.setup.cables.insert(cable_key(out, inp), color);
                self.prune_colors();
            }
            (Jack::MidiOut(from), Jack::MidiIn(to)) => {
                plug_midi(&mut self.setup.routes, from, to);
                self.setup.cables.insert(cable_key(out, inp), color);
                self.prune_colors();
                self.sync_routes();
            }
            (Jack::ChanOut(ch), Jack::DeviceOut(k)) => {
                let out = format!("out {}", k + 1);
                // El par del principal es suyo: un canal no entra ahí.
                if *ch != MASTER && self.main_pair() == k + 1 {
                    self.toast = Some((Instant::now(), t("patch.main_pair").to_string()));
                    return;
                }
                // Los que salían por ese par vuelven al principal.
                for c in self.setup.channels.iter_mut().filter(|c| c.output == out) {
                    c.output = "master".into();
                }
                if *ch == MASTER {
                    self.setup.main.output = if *k == 0 { "master".into() } else { out };
                } else {
                    self.setup.channels[*ch].output = out;
                }
                self.setup.cables.insert(cable_key(out_jack, inp), color);
                self.prune_colors();
                for ch in 0..=CHANNELS {
                    self.push_routing(ch);
                    self.push_levels(ch);
                }
            }
            _ => {}
        }
    }

    fn patch_disconnect(&mut self, out: &Jack, inp: &Jack) {
        match (out, inp) {
            (Jack::AudioOut(_), Jack::AudioIn(ch)) => {
                self.setup.channels[*ch].input.clear();
                self.push_routing(*ch);
            }
            (Jack::AudioOut(name), Jack::TrackIn(id, track)) => {
                if let Some((i, ins)) = self.track_ins(id, *track) {
                    let (l, r) = setup::in_pair(name).map_or((0, 0), |k| unplug_pair(ins, k));
                    self.machines[i].set_audio_in(track - 1, l, r);
                }
            }
            (Jack::MidiOut(from), Jack::MidiIn(to)) => {
                self.setup.routes.retain(|r| !(r.from == *from && r.to == *to));
                self.sync_routes();
            }
            // Uno guardado de una interfaz que no está: deja de esperarla.
            (Jack::Idle(id), Jack::AudioIn(ch)) | (Jack::ChanOut(ch), Jack::Idle(id)) => {
                if let Some((device, input, k)) = idle_pair(id)
                    && let Some(park) = self.setup.parked.get_mut(device)
                {
                    if input {
                        park.ins.retain(|c| *c != [k, ch + 1]);
                    } else {
                        park.outs.retain(|c| *c != [if *ch == MASTER { 0 } else { ch + 1 }, k]);
                    }
                }
                self.setup.parked.retain(|_, p| !p.ins.is_empty() || !p.outs.is_empty());
            }
            // Desenchufado, un canal vuelve al principal; el principal no
            // se queda sin salida: sigue donde estaba.
            (Jack::ChanOut(ch), Jack::DeviceOut(_)) if *ch != MASTER => {
                self.setup.channels[*ch].output = "master".into();
                self.push_routing(*ch);
                self.push_levels(*ch);
            }
            _ => {}
        }
        self.prune_colors();
    }

    pub(crate) fn patch_mouse(&mut self, e: MouseEvent) {
        let (w, h) = self.patch.size;
        let bay = self.bay(w, h);
        self.patch.mouse = (e.x, e.y);
        match e.kind {
            MouseKind::Down => {
                let Some(spot) = bay.at(e.x, e.y) else { return };
                let (jack, at) = (spot.jack.clone(), (spot.x as f32, spot.y as f32));
                // De una entrada con un cable se saca la ficha: el cable
                // sigue en su salida y la otra punta queda en la mano.
                let plugged = self.patch_cables().into_iter().rev().find(|(_, to)| !jack.output() && *to == jack);
                self.patch.drag = Some(match plugged {
                    Some((from, to)) => {
                        let key = cable_key(&from, &to);
                        let color = self.cable_color(&key);
                        let bob = self.patch.hangs.iter().find(|(k, _)| *k == key).map_or(Bob::at(at), |(_, b)| *b);
                        self.patch_disconnect(&from, &to);
                        Drag { fixed: from, color, bob }
                    }
                    // De un jack sin uso no sale un cable nuevo.
                    None if jack.class().is_none() => return,
                    None => Drag { fixed: jack, color: self.fresh_color(), bob: Bob::at(at) },
                });
            }
            MouseKind::Up => {
                let Some(drag) = self.patch.drag.take() else { return };
                let Some(spot) = bay.at(e.x, e.y).filter(|s| s.jack.fits(&drag.fixed)) else { return };
                let (out, inp) = if drag.fixed.output() { (drag.fixed, spot.jack.clone()) } else { (spot.jack.clone(), drag.fixed) };
                // El cable queda balanceándose de como venía.
                let mut bob = drag.bob;
                bob.vel.1 += 260.0;
                let key = cable_key(&out, &inp);
                self.patch.hangs.retain(|(k, _)| *k != key);
                self.patch.hangs.push((key, bob));
                self.patch_connect(&out, &inp, drag.color);
            }
            _ => {}
        }
    }

    pub(crate) fn patch_key(&mut self, key: KeyEvent) {
        // ⌫ sobre un jack le saca todos los cables.
        if matches!(key.code, KeyCode::Backspace | KeyCode::Delete) && self.patch.drag.is_none() {
            let (w, h) = self.patch.size;
            let (x, y) = self.patch.mouse;
            let Some(jack) = self.bay(w, h).at(x, y).map(|s| s.jack.clone()) else { return };
            for (from, to) in self.patch_cables().into_iter().filter(|(a, b)| *a == jack || *b == jack) {
                self.patch_disconnect(&from, &to);
            }
        }
    }

    /// Cómo se nombra un jack en la ayuda de abajo.
    fn jack_name(&self, jack: &Jack) -> String {
        match jack {
            Jack::AudioOut(n) => match (setup::track_of(n), setup::in_pair(n)) {
                (Some((m, k)), _) => format!("{} · track {k}", short(m, 16)),
                (_, Some(k)) => setup::in_label(k),
                _ => short(n, 22),
            },
            Jack::AudioIn(ch) => format!("CH {:02} {}", ch + 1, self.channel_label(*ch, 12)).trim_end().to_string(),
            Jack::TrackIn(m, k) => {
                // De un par, una pista puede tomar un solo lado.
                let side = match self.track_ins(m, *k) {
                    Some((_, (l, 0))) if l > 0 => format!(" · {}", t(if l % 2 == 1 { "patch.left_only" } else { "patch.right_only" })),
                    _ => String::new(),
                };
                format!("{} · track {k} in{side}", short(m, 16))
            }
            Jack::MidiOut(n) => match setup::thru_of(n) {
                Some(m) => format!("{} · midi thru", short(m, 16)),
                None if n == setup::CLOCK => "MIDI CLOCK".into(),
                None => format!("{} · midi out", short(n, 22)),
            },
            Jack::MidiIn(n) => format!("{} · midi in", short(n, 22)),
            Jack::ChanOut(ch) if *ch == MASTER => "MAIN · out".into(),
            Jack::ChanOut(ch) => format!("CH {:02} · out", ch + 1),
            Jack::DeviceOut(k) => setup::out_label(k + 1),
            Jack::Idle(id) => match idle_pair(id) {
                Some((device, input, k)) => format!("{device} {}", if input { setup::in_label(k) } else { setup::out_label(k) }),
                None => String::new(),
            },
        }
    }

    pub(crate) fn draw_patch(&mut self, c: &mut Canvas, host: &HostView) {
        let (w, h) = (c.w as i32, c.h as i32);
        self.patch.size = (w, h);
        let now = Instant::now();
        // El tiempo que pasó, acotado: ni saltos ni cuadros que no avanzan.
        let dt = self.patch.last.map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32()).clamp(1.0 / 120.0, 1.0 / 30.0);
        // Recién abierta: qué interfaces de audio hay.
        if self.patch.last.is_none_or(|t| now.duration_since(t).as_millis() > 500) {
            self.patch.ports = self.engine.ports();
        }
        self.patch.last = Some(now);
        let bay = self.bay(w, h);
        let (mx, my) = self.patch.mouse;
        let hover = bay.at(mx, my).map(|s| s.jack.clone());

        c.fill(col::bg());
        for y in (40..h - 24).step_by(16) {
            for x in (16..w - 8).step_by(16) {
                c.pixel(x, y, col::dot());
            }
        }
        for p in &bay.panels {
            let r = p.r;
            skin::frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 });
            skin::panel(c, r);
            // Los tornillos del rack.
            for (sx, sy) in [(r.x + 7, r.y + 7), (r.x + r.w - 8, r.y + 7), (r.x + 7, r.y + r.h - 8), (r.x + r.w - 8, r.y + r.h - 8)] {
                disc(c, sx as f32, sy as f32, 3.2, tok::groove(), 1.0);
                disc(c, sx as f32, sy as f32, 2.4, tok::key(), 1.0);
                c.rect(sx - 2, sy, 5, 1, tok::groove());
            }
            if p.plate {
                c.rect(r.x + 16, r.y + 14, 3, r.h - 28, p.color);
                skin::spaced(c, r.x + 26, r.y + r.h / 2 - 8, &p.title, 1, tok::ink());
                c.rect(r.x + PLATE - 8, r.y + 10, 1, r.h - 20, skin::rule());
            } else {
                c.rect(r.x + 16, r.y + 8, 3, 12, p.color);
                skin::spaced(c, r.x + 24, r.y + 6, &p.title, 1, if p.color == tok::off() { tok::off() } else { tok::ink() });
            }
            for (x, dy, legend) in &p.groups {
                c.text_small(*x, r.y + dy, legend, tok::off());
            }
        }
        let dragging = self.patch.drag.as_ref().map(|d| d.fixed.clone());
        for s in &bay.spots {
            let (x, y) = (s.x as f32, s.y as f32);
            // Dónde puede ir la punta que está en la mano.
            let target = dragging.as_ref().is_some_and(|d| d.fits(&s.jack));
            if target {
                ring(c, x, y, 15.0, 2.0, tok::lit(), if hover.as_ref() == Some(&s.jack) { 1.0 } else { 0.35 });
            } else if dragging.is_none() && hover.as_ref() == Some(&s.jack) {
                ring(c, x, y, 15.0, 2.0, tok::ink(), 0.7);
            }
            if s.jack.midi() { midi_jack(c, x, y) } else { audio_jack(c, x, y) }
            let idle = s.jack.class().is_none();
            if idle {
                disc(c, x, y, 13.0, tok::panel(), 0.6);
            }
            small_c(c, s.x, s.y - 28, &s.label, if idle || (dragging.is_some() && !target) { tok::off() } else { tok::label() });
            if !s.over.is_empty() {
                small_c(c, s.x, s.y - 41, &s.over, tok::label_dim());
            }
        }

        // Los cables tendidos: cada uno cuelga de su punto, que se balancea.
        let cables = self.patch_cables();
        let mut hangs = std::mem::take(&mut self.patch.hangs);
        let mut lines = Vec::new();
        for (from, to) in &cables {
            let (Some(a), Some(b)) = (bay.spot(from), bay.spot(to)) else { continue };
            // El del principal, mientras se lo lleva a otro par, está en la mano.
            if *from == Jack::ChanOut(MASTER) && dragging.as_ref() == Some(from) {
                continue;
            }
            let key = cable_key(from, to);
            let home = rest(a, b, bay.floor);
            let mut bob = hangs.iter().find(|(k, _)| *k == key).map_or(Bob::at(home), |(_, b)| *b);
            bob.step(home, dt);
            // Los guardados, siempre apagados: no llevan nada.
            let waiting = from.class().is_none() || to.class().is_none();
            let lit = !waiting && hover.as_ref().is_none_or(|j| dragging.is_some() || j == from || j == to);
            lines.push((key, bob, a, b, from.midi(), PALETTE[self.cable_color(&cable_key(from, to)) as usize], lit));
        }
        hangs.clear();
        hangs.extend(lines.iter().map(|l| (l.0.clone(), l.1)));
        self.patch.hangs = hangs;
        // El que está en la mano: una punta en su jack, la otra en el ratón
        // (o en el jack donde caería).
        let mut held = None;
        if let Some(d) = self.patch.drag.as_mut()
            && let Some(a) = bay.spot(&d.fixed)
        {
            let over = bay.at(mx, my).filter(|s| s.jack.fits(&d.fixed)).map(|s| (s.x as f32, s.y as f32));
            let b = over.unwrap_or((mx as f32, my as f32));
            d.bob.step(rest(a, b, bay.floor), dt);
            held = Some((d.bob, a, b, d.fixed.midi(), PALETTE[d.color as usize % PALETTE.len()], over.is_some()));
        }
        let patch = &mut self.patch;
        for (_, bob, a, b, midi, color, _) in &lines {
            patch.cable(c, &curve(*a, bob.pos, *b), *midi, *color, true);
        }
        // Los que no son del jack que se mira quedan atrás, apagados.
        for pass in [false, true] {
            for (_, bob, a, b, midi, color, lit) in lines.iter().filter(|l| l.6 == pass) {
                let color = if *lit { *color } else { skin::mix(*color, col::bg(), 0.72) };
                patch.cable(c, &curve(*a, bob.pos, *b), *midi, color, false);
                plug(c, a.0, a.1, *midi, color);
                plug(c, b.0, b.1, *midi, color);
            }
        }
        if let Some((bob, a, b, midi, color, landed)) = held {
            let pts = curve(a, bob.pos, b);
            patch.cable(c, &pts, midi, color, true);
            patch.cable(c, &pts, midi, color, false);
            plug(c, a.0, a.1, midi, color);
            // En el aire la ficha se ve de costado: más chica.
            if landed {
                plug(c, b.0, b.1, midi, color);
            } else {
                disc(c, b.0 + 1.0, b.1 + 3.0, 7.0, 0x000000, 0.35);
                disc(c, b.0, b.1, 6.0, skin::mix(color, 0x000000, 0.6), 1.0);
                disc(c, b.0, b.1, 4.8, color, 1.0);
            }
        }

        self.draw_header(c, host);
        skin::footer(c, Rect { x: 4, y: h - 19, w: w - 8, h: 17 });
        let hint = match &hover {
            Some(jack) if dragging.is_none() => {
                let others: Vec<String> = cables.iter().filter_map(|(a, b)| if a == jack { Some(self.jack_name(b)) } else if b == jack { Some(self.jack_name(a)) } else { None }).collect();
                let arrow = if jack.output() { "→" } else { "←" };
                let mut line = self.jack_name(jack);
                if !others.is_empty() {
                    line = format!("{line}  {arrow}  {}", others.join(", "));
                    if matches!(jack, Jack::AudioOut(n) if setup::track_of(n).is_some()) {
                        line = format!("{line}  ·  {}", t("patch.apart"));
                    }
                } else if matches!(jack, Jack::ChanOut(ch) if *ch != MASTER) {
                    line = format!("{line}  →  main");
                }
                if jack.class().is_none() {
                    line = format!("{line}  ·  {}", t(if others.is_empty() { "patch.idle" } else { "patch.waiting" }));
                }
                line.to_lowercase()
            }
            _ => t("hint.patch").to_string(),
        };
        text(c, 12, h - 18, &hint, if hover.is_some() && dragging.is_none() { tok::label() } else { tok::label_dim() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cable_goes_from_an_output_to_an_input_of_its_kind_and_not_back_into_the_same_machine() {
        let (out, thru, inp) = (Jack::MidiOut("teletrack".into()), Jack::MidiOut(setup::thru("teletrack")), Jack::MidiIn("teletrack".into()));
        let other = Jack::MidiIn("vst".into());
        assert!(out.fits(&other) && other.fits(&out) && thru.fits(&other));
        assert!(!out.fits(&inp) && !thru.fits(&inp), "una máquina no se enchufa a sí misma");
        let (audio, ch) = (Jack::AudioOut("teletrack:3".into()), Jack::AudioIn(2));
        assert!(audio.fits(&ch) && !audio.fits(&other) && !audio.fits(&Jack::AudioOut("vst".into())) && !ch.fits(&Jack::AudioIn(3)));
        assert_eq!((cable_key(&audio, &ch).as_str(), cable_key(&out, &other).as_str()), ("a:teletrack:3>ch 3", "m:teletrack>vst"));
    }

    #[test]
    fn a_track_input_takes_a_pair_of_the_interface_or_another_machine() {
        let (track, pair) = (Jack::TrackIn("teletrack-2".into(), 7), Jack::AudioOut("in 1".into()));
        assert!(pair.fits(&track) && track.fits(&pair) && pair.fits(&Jack::AudioIn(0)));
        let machine = Jack::AudioOut("telefemme".into());
        assert!(machine.fits(&track) && track.fits(&machine) && Jack::AudioOut("teletrack".into()).fits(&track));
        for no in [Jack::AudioOut("teletrack-2".into()), Jack::AudioOut("teletrack:3".into()), Jack::AudioIn(0), Jack::MidiOut("vst".into()), Jack::ChanOut(1), track.clone()] {
            assert!(!no.fits(&track) && !track.fits(&no), "{no:?}");
        }
        assert_eq!(cable_key(&pair, &track), "t:in 1>teletrack-2:7");
    }

    #[test]
    fn a_machine_keeps_its_bus_and_a_ring_is_noticed() {
        let mut buses = Vec::new();
        let take = |b: &mut Vec<String>, n: &str| take_bus(b, n, |m| m == "vst-3");
        assert_eq!((take(&mut buses, "telefemme"), take(&mut buses, "vst"), take(&mut buses, "telefemme")), (Some(0), Some(1), Some(0)));
        assert_eq!((bus_of((65, 66)), bus_of((67, 68)), bus_of((64, 0)), bus_of((0, 0))), (Some(0), Some(1), None, None));
        // Con todos tomados, entra en el de una que ya no está.
        buses = vec!["vst-3".into(); tele_core::BUSES];
        assert_eq!(take(&mut buses, "vst"), None);
        buses[5] = "ya-no".into();
        assert_eq!(take(&mut buses, "vst"), Some(5));
        let feeds: Vec<(String, String)> = [("a", "b"), ("b", "c"), ("c", "b")].map(|(a, b)| (a.into(), b.into())).into();
        assert!(reaches(&feeds, "a", "c") && !reaches(&feeds, "c", "a") && !reaches(&feeds, "a", "a"));
    }

    #[test]
    fn the_cables_of_a_track_are_the_pairs_of_its_inputs() {
        assert_eq!((pairs_of((0, 0)), pairs_of((1, 2)), pairs_of((4, 0)), pairs_of((2, 3))), (vec![], vec![1], vec![2], vec![1, 2]));
        // Sacar un par deja lo del otro, en mono.
        assert_eq!((unplug_pair((1, 2), 1), unplug_pair((2, 3), 1), unplug_pair((2, 3), 2), unplug_pair((1, 2), 2)), ((0, 0), (3, 0), (2, 0), (1, 2)));
    }

    #[test]
    fn a_midi_input_takes_several_cables_and_the_same_one_only_once() {
        let mut routes = Vec::new();
        for from in ["teletrack", "teletrack-2", "teletrack"] {
            plug_midi(&mut routes, from, "Scarlett");
        }
        plug_midi(&mut routes, "teletrack", "vst");
        let got: Vec<_> = routes.iter().map(|r| (r.from.as_str(), r.to.as_str())).collect();
        assert_eq!(got, [("teletrack-2", "Scarlett"), ("teletrack", "Scarlett"), ("teletrack", "vst")]);
    }

    #[test]
    fn a_cable_hangs_lower_the_longer_it_is_swings_and_comes_to_rest() {
        let (a, b) = ((100.0, 100.0), (500.0, 100.0));
        let home = rest(a, b, 800.0);
        assert!(home.0 == 300.0 && home.1 > 100.0 && rest(a, (1300.0, 100.0), 800.0).1 > home.1);
        // Cerca del piso no cuelga más allá.
        assert!(rest((100.0, 780.0), (500.0, 780.0), 800.0).1 <= 820.0);
        // Soltado desde una punta, pasa de largo y vuelve hasta quedarse.
        let mut bob = Bob::at(a);
        let mut furthest = 0.0f32;
        for _ in 0..600 {
            bob.step(home, 1.0 / 60.0);
            furthest = furthest.max(bob.pos.0);
        }
        assert!(furthest > home.0 + 5.0, "se balancea: {furthest}");
        assert!((bob.pos.0 - home.0).abs() < 0.5 && (bob.pos.1 - home.1).abs() < 0.5 && bob.vel.0.abs() < 1.0);
    }
}
