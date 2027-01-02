//! Modelo de teledrumz: los kits del proyecto y 128 patterns. Un kit son sus
//! dieciséis sonidos, sus scenes y sus efectos; un pattern es una secuencia
//! que elige uno de los kits, y varios pueden compartirlo.
//!
//! Kits, patterns y pistas se comparten con el hilo de audio por `Arc`, sin
//! modificarse: editar es hacer una copia y mandar el puntero.

use crate::models::{KNOBS, Model};
use std::sync::Arc;
pub use tele_dsp::parts::LFO_MULTS;
pub use tele_dsp::sends::{ALL_SENDS, SENDS, Send, delay_steps};
pub use tele_seq::*;

pub const TRACKS: usize = 16;
pub const PAGE: usize = 16;
pub const MAX_PAGES: usize = 4;
pub const STEPS: usize = PAGE * MAX_PAGES;
pub const BANK: usize = 16;
pub const PATTERNS: usize = 128;
pub const KITS: usize = 128;
pub const SCENES: usize = 16;
/// Lugares del pool de samples. El valor de SMP es el número de lugar, y 0 es
/// ninguno.
pub const POOL: usize = 127;
/// El valor de SMP del sample que se está probando en el navegador.
pub const TRYING: u8 = 128;
pub const NO_LOCK: u8 = 255;
/// Grupos de choke: 0 = ninguno.
pub const CHOKE_GROUPS: u8 = 4;
pub const MICRO_MAX: i8 = 23;
/// TUN y NOTE: el centro, sin correr nada.
pub const CENTER: u8 = 64;

pub const ON_OFF: [&str; 2] = ["off", "on"];
pub const FILTERS: [&str; 7] = ["lp2", "lp1", "bp", "hp1", "hp2", "bs", "pk"];
pub const LFO_WAVES: [&str; 7] = ["tri", "sin", "sqr", "saw", "exp", "rmp", "rnd"];
pub const LFO_MODES: [&str; 5] = ["free", "trg", "hold", "one", "half"];
/// El HOLD que dura lo que dura el golpe, y el DEC que no cae.
pub const HOLD_NOTE: u8 = 127;
pub const DEC_INF: u8 = 127;

/// En qué panel va cada parámetro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Syn,
    Smp,
    Fltr,
    Amp,
    Lfo,
    /// Lo que sólo tiene un paso.
    Trig,
    Pad,
}

/// Cómo se lee el valor de un parámetro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    /// Del centro para los dos lados.
    Bipolar,
    List(&'static [&'static str]),
    Slot,
    Hold,
    Decay,
    Mult,
    Dest,
    Percent,
    Length,
    Rate,
    Cond,
    Group,
}

macro_rules! params {
    ($($name:ident = $key:literal, $label:literal, $group:ident, $kind:expr, $max:expr, $default:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Param { $($name),* }
        pub const PARAMS: usize = [$($key),*].len();
        pub const ALL_PARAMS: [Param; PARAMS] = [$(Param::$name),*];
        impl Param {
            /// La clave con la que se guarda: no cambia nunca.
            pub const fn key(self) -> &'static str { match self { $(Param::$name => $key),* } }
            const fn own_label(self) -> &'static str { match self { $(Param::$name => $label),* } }
            pub const fn group(self) -> Group { match self { $(Param::$name => Group::$group),* } }
            const fn own_kind(self) -> Kind { match self { $(Param::$name => $kind),* } }
            const fn own_max(self) -> u8 { match self { $(Param::$name => $max),* } }
            /// El valor de fábrica; el de las perillas del modelo lo dice el modelo.
            pub const fn default_value(self) -> u8 { match self { $(Param::$name => $default),* } }
        }
    };
}

use Kind::{Bipolar, List, Plain};
params! {
    // Las ocho del modelo: cada uno les da su nombre (ver `models`).
    S1 = "s1", "", Syn, Plain, 127, 64;
    S2 = "s2", "", Syn, Plain, 127, 64;
    S3 = "s3", "", Syn, Plain, 127, 0;
    S4 = "s4", "", Syn, Plain, 127, 0;
    S5 = "s5", "", Syn, Plain, 127, 0;
    S6 = "s6", "", Syn, Plain, 127, 0;
    S7 = "s7", "", Syn, Plain, 127, 0;
    S8 = "s8", "lev", Syn, Plain, 127, 100;
    Stun = "stun", "tun", Smp, Bipolar, 127, CENTER;
    Sfin = "sfin", "fin", Smp, Bipolar, 127, CENTER;
    Sbr = "sbr", "br", Smp, Plain, 127, 0;
    Smp = "smp", "smp", Smp, Kind::Slot, POOL as u8, 0;
    Ssta = "ssta", "sta", Smp, Plain, 127, 0;
    Send = "send", "end", Smp, Plain, 127, 127;
    Slop = "slop", "lop", Smp, List(&ON_OFF), 1, 0;
    Slev = "slev", "lev", Smp, Plain, 127, 100;
    Fatk = "fatk", "atk", Fltr, Plain, 127, 0;
    Fdec = "fdec", "dec", Fltr, Plain, 127, 50;
    Fsus = "fsus", "sus", Fltr, Plain, 127, 0;
    Frel = "frel", "rel", Fltr, Plain, 127, 40;
    Freq = "freq", "frq", Fltr, Plain, 127, 127;
    Reso = "reso", "res", Fltr, Plain, 127, 0;
    Type = "type", "typ", Fltr, List(&FILTERS), 6, 0;
    Fenv = "fenv", "env", Fltr, Bipolar, 127, CENTER;
    Atk = "atk", "atk", Amp, Plain, 127, 0;
    Hold = "hold", "hld", Amp, Kind::Hold, 127, 0;
    Dec = "dec", "dec", Amp, Kind::Decay, 127, DEC_INF;
    Over = "over", "ovr", Amp, Plain, 127, 0;
    SndD = "sndd", "del", Amp, Plain, 127, 0;
    SndR = "sndr", "rev", Amp, Plain, 127, 0;
    Pan = "pan", "pan", Amp, Bipolar, 127, CENTER;
    Vol = "vol", "vol", Amp, Plain, 127, 100;
    Spd = "spd", "spd", Lfo, Bipolar, 127, 96;
    Mul = "mul", "mul", Lfo, Kind::Mult, LFO_MULTS - 1, 2;
    Fad = "fad", "fad", Lfo, Bipolar, 127, CENTER;
    Dst = "dst", "dst", Lfo, Kind::Dest, LFO_DESTS as u8, 0;
    Wav = "wav", "wav", Lfo, List(&LFO_WAVES), 6, 0;
    Sph = "sph", "sph", Lfo, Plain, 127, 0;
    Mod = "mod", "mod", Lfo, List(&LFO_MODES), 4, 1;
    Dep = "dep", "dep", Lfo, Bipolar, 127, CENTER;
    Note = "note", "nota", Trig, Bipolar, 127, CENTER;
    Vel = "vel", "vel", Trig, Plain, 127, 100;
    Len = "len", "largo", Trig, Kind::Length, LEN_INF, 8;
    Prob = "prob", "prob", Trig, Kind::Percent, 100, 100;
    Cond = "cond", "cond", Trig, Kind::Cond, COND_TOP, 0;
    Tsyn = "tsyn", "syn", Trig, List(&ON_OFF), 1, 1;
    Tsmp = "tsmp", "sample", Trig, List(&ON_OFF), 1, 1;
    Tflt = "tflt", "filtro", Trig, List(&ON_OFF), 1, 1;
    Tlfo = "tlfo", "lfo", Trig, List(&ON_OFF), 1, 1;
    // 0 = no repite; las demás, `RETRIG_RATES` desde la primera.
    Rate = "rate", "retrig", Trig, Kind::Rate, RETRIG_RATES.len() as u8, 0;
    Rlen = "rlen", "r.len", Trig, Kind::Length, LEN_INF, 8;
    Vfad = "vfad", "fade", Trig, Bipolar, 127, CENTER;
    Choke = "choke", "choke", Pad, Kind::Group, CHOKE_GROUPS, 0;
}

/// Lo que puede mover el LFO: los parámetros de sonido antes que los del LFO.
pub const LFO_DESTS: usize = Param::Spd as usize;

pub type Values = [u8; PARAMS];
pub const EMPTY_LOCKS: Values = [NO_LOCK; PARAMS];

/// Las ocho de cada panel, en su orden.
pub fn block(g: Group) -> [Param; 8] {
    let first = ALL_PARAMS.iter().position(|p| p.group() == g).unwrap_or(0);
    std::array::from_fn(|i| ALL_PARAMS[first + i])
}

impl Param {
    pub fn from_key(key: &str) -> Option<Param> {
        ALL_PARAMS.into_iter().find(|p| p.key() == key)
    }

    /// Qué perilla del modelo es, si es una de las ocho.
    fn knob(self, m: Model) -> Option<&'static crate::models::Knob> {
        ((self as usize) < KNOBS).then(|| &m.info().knobs[self as usize])
    }

    pub fn label(self, m: Model) -> &'static str {
        self.knob(m).map_or(self.own_label(), |k| k.label)
    }

    /// Si el modelo la usa (las demás siempre).
    pub fn used(self, m: Model) -> bool {
        !self.label(m).is_empty()
    }

    pub fn kind(self, m: Model) -> Kind {
        self.knob(m).map_or(self.own_kind(), |k| k.kind)
    }

    pub fn max(self, m: Model) -> u8 {
        match self.kind(m) {
            List(names) => names.len() as u8 - 1,
            _ => self.own_max(),
        }
    }

    pub fn default_for(self, m: Model) -> u8 {
        self.knob(m).map_or(self.default_value(), |k| k.default)
    }

    pub fn clamp(self, m: Model, v: i32) -> u8 {
        v.clamp(0, self.max(m) as i32) as u8
    }

    /// Si una scene lo puede tener: todo lo que es sonido.
    pub fn in_scene(self) -> bool {
        !matches!(self.group(), Group::Trig | Group::Pad)
    }

    /// Lo que es una opción no se mezcla: cambia a mitad de camino.
    pub fn jumps(self, m: Model) -> bool {
        matches!(self.kind(m), List(_) | Kind::Slot | Kind::Dest | Kind::Mult)
    }

    /// Si el LFO lo puede mover.
    pub fn modulable(self, m: Model) -> bool {
        (self as usize) < LFO_DESTS && self.used(m) && self != Param::Smp && !matches!(self, Param::Slop | Param::Type)
    }

    /// El nombre con su panel (`amp · rev`).
    pub fn full_label(self, m: Model) -> String {
        let page = match self.group() {
            Group::Syn => "syn",
            Group::Smp => "sample",
            Group::Fltr => "filtro",
            Group::Amp => "amp",
            Group::Lfo => "lfo",
            Group::Trig => "trig",
            Group::Pad => "pad",
        };
        let page = if page == "filtro" { tele_ui::i18n::t("tf.filter") } else { page };
        format!("{page} · {}", self.shown_label(m))
    }

    /// El nombre en el idioma elegido: casi todos son siglas.
    pub fn shown_label(self, m: Model) -> &'static str {
        match self {
            Param::Note => tele_ui::i18n::t("tf.note"),
            Param::Len => tele_ui::i18n::t("tf.len"),
            Param::Tflt => tele_ui::i18n::t("tf.filter"),
            _ => self.label(m),
        }
    }

    /// El valor, como se muestra.
    pub fn show(self, m: Model, v: u8) -> String {
        match self.kind(m) {
            Plain => v.to_string(),
            Bipolar => signed(v as i32 - CENTER as i32),
            List(names) => names[(v as usize).min(names.len() - 1)].to_string(),
            Kind::Slot if v == 0 => "off".into(),
            Kind::Slot => v.to_string(),
            Kind::Hold if v >= HOLD_NOTE => "note".into(),
            Kind::Decay if v >= DEC_INF => "inf".into(),
            Kind::Hold | Kind::Decay => v.to_string(),
            // Con el signo: los de la derecha no siguen al tempo.
            Kind::Mult => {
                let n = 1u32 << (v % 12);
                let n = if n >= 1024 { format!("{}k", n / 1024) } else { n.to_string() };
                if v < 12 { n } else { format!("{n}=") }
            }
            Kind::Dest => lfo_target(m, v).map_or_else(|| "off".into(), |p| p.label(m).to_string()),
            Kind::Percent => format!("{v}%"),
            Kind::Length => len_steps(v).map_or_else(|| "inf".into(), |s| if s < 1.0 { format!("{s:.2}") } else { format!("{s}") }),
            Kind::Rate if v == 0 => "off".into(),
            Kind::Rate => format!("1/{}", RETRIG_RATES[(v as usize - 1).min(RETRIG_RATES.len() - 1)]),
            Kind::Cond => cond_label(v).to_lowercase(),
            Kind::Group if v == 0 => "off".into(),
            Kind::Group => v.to_string(),
        }
    }
}

pub fn signed(x: i32) -> String {
    if x == 0 { "0".into() } else { format!("{x:+}") }
}

/// El parámetro al que apunta el destino `v` del LFO (0 = ninguno).
pub fn lfo_target(m: Model, v: u8) -> Option<Param> {
    ALL_PARAMS.get((v as usize).checked_sub(1)?).copied().filter(|p| p.modulable(m))
}

/// Todos los destinos que puede tener el LFO.
pub fn lfo_dests(m: Model) -> impl Iterator<Item = u8> {
    std::iter::once(0).chain((1..=LFO_DESTS as u8).filter(move |&v| lfo_target(m, v).is_some()))
}

// ---------- kits ----------

/// El sonido de un pad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    pub name: Name,
    pub model: Model,
    pub values: Values,
}

impl Sound {
    /// El modelo como sale de fábrica, sin sample.
    pub fn new(model: Model) -> Self {
        Self { name: Name::default(), model, values: ALL_PARAMS.map(|p| p.default_for(model)) }
    }

    /// El mismo pad con otro modelo: las perillas de síntesis pasan a las de él.
    pub fn with_model(mut self, model: Model) -> Self {
        for p in block(Group::Syn) {
            self.values[p as usize] = p.default_for(model);
        }
        self.model = model;
        // El LFO puede apuntar a una perilla que este no tiene.
        if lfo_target(model, self.values[Param::Dst as usize]).is_none() {
            self.values[Param::Dst as usize] = 0;
        }
        self
    }
}

/// Lo que una scene cambia de cada pad.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub name: Name,
    pub locks: [Values; TRACKS],
}

impl Default for Scene {
    fn default() -> Self {
        Self { name: Name::default(), locks: [EMPTY_LOCKS; TRACKS] }
    }
}

impl Scene {
    pub fn count(&self) -> usize {
        self.locks.iter().flatten().filter(|&&v| v != NO_LOCK).count()
    }

    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }
}

/// Perillas de la miniatura, que se asignan a parámetros de los pads.
pub const MACROS: usize = 8;
pub type Macros = [Option<(usize, Param)>; MACROS];

/// La letra de una perilla de la miniatura: a…h.
pub fn macro_name(knob: usize) -> char {
    (b'a' + knob.min(MACROS - 1) as u8) as char
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kit {
    pub name: Name,
    pub sounds: [Sound; TRACKS],
    pub scenes: [Arc<Scene>; SCENES],
    /// Las scenes de las dos puntas del crossfader.
    pub sides: [u8; 2],
    /// Los efectos de envío y el nivel.
    pub sends: [u8; SENDS],
    pub macros: Macros,
}

/// El valor que rige en un pad: el del paso o el del sonido, y de ahí a las
/// scenes de A y de B según dónde está el crossfader. El lado que no lo toca
/// vale lo de siempre.
#[inline]
pub fn resolve(kit: &Kit, pad: usize, locks: &Values, xfade: u8, p: Param) -> f32 {
    let i = p as usize;
    let model = kit.sounds[pad].model;
    let base = if locks[i] == NO_LOCK { kit.sounds[pad].values[i] } else { locks[i] };
    // El sample que se prueba se pasa del último lugar: no se recorta.
    let top = if base == TRYING { TRYING } else { p.max(model) };
    if !p.in_scene() {
        return base.min(top) as f32;
    }
    let [a, b] = kit.sides.map(|s| match kit.scenes[s as usize % SCENES].locks[pad][i] {
        NO_LOCK => base,
        v => v,
    });
    if a == b {
        a.min(top) as f32
    } else if p.jumps(model) {
        (if xfade < 64 { a } else { b }).min(top) as f32
    } else {
        a.min(top) as f32 + (b.min(top) as f32 - a.min(top) as f32) * xfade as f32 / 127.0
    }
}

// ---------- secuencia ----------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrigKind {
    #[default]
    Off,
    /// Un golpe.
    Hit,
    /// Sólo cambia parámetros, sin tocar.
    Lock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trig {
    pub kind: TrigKind,
    pub accent: bool,
    /// 24avos de paso, de -23 a 23.
    pub micro: i8,
    pub locks: Values,
}

impl Default for Trig {
    fn default() -> Self {
        Self { kind: TrigKind::Off, accent: false, micro: 0, locks: EMPTY_LOCKS }
    }
}

impl Trig {
    pub const HIT: Trig = Trig { kind: TrigKind::Hit, accent: false, micro: 0, locks: EMPTY_LOCKS };

    /// Lo que vale en este paso uno de los parámetros que sólo tiene un paso.
    pub fn get(&self, p: Param) -> u8 {
        let v = self.locks[p as usize];
        if v == NO_LOCK { p.default_value() } else { v }
    }

    /// Si cambia algo del sonido, no sólo del paso.
    pub fn has_locks(&self) -> bool {
        ALL_PARAMS.iter().any(|&p| p.group() != Group::Trig && self.locks[p as usize] != NO_LOCK)
    }

    /// Con qué fuerza suena, de 0 a 1. El acento la acerca al tope.
    pub fn strength(&self, accent: u8) -> f32 {
        let v = self.get(Param::Vel) as f32 / 127.0;
        if self.accent { v + (1.0 - v) * accent as f32 / 127.0 } else { v }
    }
}

/// La secuencia de un pad.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Su largo y velocidad, si el pattern va por pista.
    pub length: u8,
    pub speed: u8,
    pub trigs: [Trig; STEPS],
}

impl Default for Track {
    fn default() -> Self {
        Self { length: PAGE as u8, speed: DEFAULT_SPEED, trigs: [Trig::default(); STEPS] }
    }
}

impl Track {
    pub fn is_silent(&self) -> bool {
        self.trigs.iter().all(|t| t.kind == TrigKind::Off)
    }
}

/// SWING: dónde cae el segundo de cada par de pasos, en centésimos del par.
pub const SWING: (u8, u8) = (50, 80);
pub const DEFAULT_ACCENT: u8 = 127;

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub name: Name,
    /// Cuál de los kits del proyecto usa.
    pub kit: u8,
    /// Largo y velocidad. Por pista, el largo es cada cuánto vuelven todas a
    /// empezar (0 = nunca).
    pub length: u8,
    pub speed: u8,
    pub per_track: bool,
    /// Índice en [`CHANGES`].
    pub change: u8,
    pub swing: u8,
    /// Cuánto sube un paso acentuado: 127 = al tope.
    pub accent: u8,
    pub tracks: [Arc<Track>; TRACKS],
}

impl Default for Pattern {
    fn default() -> Self {
        let track = Arc::new(Track::default());
        Self {
            name: Name::default(),
            kit: 0,
            length: PAGE as u8,
            speed: DEFAULT_SPEED,
            per_track: false,
            change: 0,
            swing: SWING.0,
            accent: DEFAULT_ACCENT,
            tracks: std::array::from_fn(|_| Arc::clone(&track)),
        }
    }
}

impl Pattern {
    pub fn is_empty(&self) -> bool {
        self.tracks.iter().all(|t| t.is_silent())
    }

    /// Largo (en pasos) y velocidad con que corre una pista.
    pub fn track_clock(&self, t: usize) -> (usize, u8) {
        let (len, speed) = if self.per_track { (self.tracks[t].length, self.tracks[t].speed) } else { (self.length, self.speed) };
        ((len as usize).clamp(1, STEPS), speed.min(SPEEDS.len() as u8 - 1))
    }

    pub fn clock(&self, t: usize) -> Clock {
        let (len, speed) = self.track_clock(t);
        Clock::new(len, step_beats(speed), (self.per_track && self.length > 0).then(|| self.length as f64 * step_beats(self.speed)))
    }

    /// Cuánto se atrasa el paso `step`, en pasos.
    pub fn swing_of(&self, step: usize) -> f64 {
        if step % 2 == 1 { (self.swing.clamp(SWING.0, SWING.1) - SWING.0) as f64 / 50.0 } else { 0.0 }
    }
}

pub fn pattern_name(p: usize) -> String {
    format!("{}{:02}", (b'a' + (p / BANK) as u8) as char, p % BANK + 1)
}

/// `n` golpes repartidos lo más parejo posible en `len` pasos: el primero
/// siempre suena.
pub fn euclid(n: usize, len: usize) -> impl Fn(usize) -> bool {
    move |step| len > 0 && step < len && (step * n) % len < n.min(len)
}

// ---------- pads ----------

/// Cómo se llama cada pad, abajo de su sonido. El 1 va abajo a la izquierda.
pub const PAD_NAMES: [&str; TRACKS] = ["bd", "sd", "rs", "cp", "bt", "lt", "mt", "ht", "ch", "oh", "cy", "cb", "sh", "cl", "sy", "sm"];

/// Columna y fila (desde arriba) de un pad en la grilla de 4×4.
pub fn pad_place(pad: usize) -> (i32, i32) {
    (pad as i32 % 4, 3 - pad as i32 / 4)
}

/// La fuerza del nivel `n` (0 a 15) del modo 16 vel.
pub fn level_of(n: usize) -> u8 {
    ((n + 1) * 127 / 16) as u8
}

/// Canal MIDI (desde 0) por el que se tocan los pads: el 10, el de batería.
pub const MIDI_CHANNEL: u8 = 9;
/// Canal (desde 0) por el que se eligen los patterns: el mismo que en las
/// otras máquinas.
pub const PROGRAM_CHANNEL: u8 = 10;

/// El pad que toca una nota (mapa de batería General MIDI).
pub fn pad_for_note(note: u8) -> Option<usize> {
    Some(match note {
        35 | 36 => 0,
        38 | 40 => 1,
        37 => 2,
        39 => 3,
        41 => 4,
        43 | 45 => 5,
        47 | 48 => 6,
        50 => 7,
        42 | 44 => 8,
        46 => 9,
        49 | 51 | 52 | 53 | 55 | 57 | 59 => 10,
        56 => 11,
        54 | 69 | 70 | 82 => 12,
        75..=77 => 13,
        80 | 81 => 14,
        58 | 73 | 74 => 15,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::default_kit;

    #[test]
    fn every_panel_has_its_eight_knobs_and_the_keys_are_unique() {
        for g in [Group::Syn, Group::Smp, Group::Fltr, Group::Amp, Group::Lfo] {
            assert!(block(g).iter().all(|p| p.group() == g), "{g:?}");
        }
        for (i, p) in ALL_PARAMS.iter().enumerate() {
            assert_eq!(ALL_PARAMS.iter().position(|q| q.key() == p.key()), Some(i), "{}", p.key());
        }
    }

    #[test]
    fn the_crossfader_goes_from_one_scene_to_the_other_and_options_change_half_way() {
        let mut kit = default_kit();
        let mut b = Scene::default();
        b.locks[0][Param::Freq as usize] = 27;
        b.locks[0][Param::Type as usize] = 3;
        kit.scenes[1] = Arc::new(b);
        kit.sides = [0, 1];
        kit.sounds[0].values[Param::Freq as usize] = 127;
        let at = |x, p| resolve(&kit, 0, &EMPTY_LOCKS, x, p);
        assert_eq!((at(0, Param::Freq), at(127, Param::Freq)), (127.0, 27.0));
        assert!((at(64, Param::Freq) - 77.0).abs() < 1.0);
        assert_eq!((at(63, Param::Type), at(64, Param::Type)), (0.0, 3.0));
        // Un p-lock reemplaza al valor de siempre, no al de la scene.
        let mut locks = EMPTY_LOCKS;
        locks[Param::Freq as usize] = 50;
        assert_eq!((resolve(&kit, 0, &locks, 0, Param::Freq), resolve(&kit, 0, &locks, 127, Param::Freq)), (50.0, 27.0));
    }

    #[test]
    fn an_euclidean_rhythm_spreads_its_hits() {
        let hits = |n, len| (0..len).filter(|&s| euclid(n, len)(s)).collect::<Vec<_>>();
        assert_eq!(hits(4, 16), [0, 4, 8, 12]);
        assert_eq!(hits(3, 8), [0, 3, 6]);
        assert_eq!((hits(0, 16).len(), hits(5, 16).len(), hits(16, 16).len()), (0, 5, 16));
    }

    #[test]
    fn the_accent_takes_a_hit_towards_the_top() {
        let mut t = Trig::HIT;
        t.locks[Param::Vel as usize] = 76;
        assert!((t.strength(127) - 0.6).abs() < 0.005);
        t.accent = true;
        assert_eq!((t.strength(127), t.strength(0)), (1.0, 76.0 / 127.0));
    }
}
