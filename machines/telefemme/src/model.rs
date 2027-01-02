//! Modelo de telefemme: 128 patterns, cada uno con sus dieciséis pistas. Una
//! pista es su sonido (todos los parámetros de la voz) y su secuencia.
//!
//! Las pistas y los patterns se comparten con el hilo de audio por `Arc`, sin
//! modificarse: editar es hacer una copia y mandar el puntero. Así el hilo de
//! audio nunca ve algo a medio cambiar, y deshacer es volver a un puntero.

use std::sync::Arc;
pub use tele_seq::{DEFAULT_SPEED, SPEEDS, cond_name, cond_of_ratio, cond_ratio};

pub const TRACKS: usize = 16;
/// Pasos de una página, páginas de una pista y pasos en total.
pub const PAGE: usize = 16;
pub const MAX_PAGES: usize = 8;
pub const STEPS: usize = PAGE * MAX_PAGES;
/// Patterns de un banco, y en total (bancos A a H).
pub const BANK: usize = 16;
pub const PATTERNS: usize = 128;
/// Voces que comparten todas las pistas.
pub const VOICES: usize = 16;
/// Notas que puede tener un paso.
pub const NOTES: usize = 8;
pub const NO_LOCK: u8 = 255;

pub const ALGORITHMS: u8 = 8;
/// Relaciones de frecuencia del operador C (casi todas enteras: lleva la
/// nota), del A (más finas, para lo inarmónico) y de B1 y B2.
pub const RATIO_C: [f32; 18] = [0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0];
pub const RATIO_A: [f32; 32] = [
    0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0, 3.25, 3.5, 3.75, 4.0, 4.5, 5.0, 5.5, 6.0, 6.5, 7.0, 7.5, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0,
    14.0, 15.0, 16.0,
];
pub const RATIO_B: [f32; 19] = [0.25, 0.5, 0.75, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0];

/// TUNE: semitonos para cada lado.
pub const TUNE_MAX: u8 = 24;

/// El índice de la relación más parecida a `r`.
pub fn nearest(list: &[f32], r: f32) -> u8 {
    let far = |i: &usize| (list[*i].log2() - r.log2()).abs();
    (0..list.len()).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(0) as u8
}

pub const ON_OFF: [&str; 2] = ["off", "on"];
pub const PRE_POST: [&str; 2] = ["pre", "post"];
pub const PHASE_RESETS: [&str; 5] = ["off", "all", "c", "a+b", "a+b2"];
pub const FILTERS: [&str; 2] = ["multi", "lp4"];
pub const AMP_MODES: [&str; 2] = ["adsr", "ahd"];
/// El HOLD que dura lo que dura la nota.
pub const HOLD_NOTE: u8 = 127;
pub const LFO_WAVES: [&str; 7] = ["tri", "sin", "sqr", "saw", "exp", "rmp", "rnd"];
pub const LFO_MODES: [&str; 5] = ["free", "trig", "hold", "one", "half"];
/// MULT: doce factores con el tempo del host y los mismos doce a 120 BPM.
pub const LFO_MULTS: u8 = 24;
pub const PLAY_MODES: [&str; 3] = ["poly", "mono", "legato"];
pub const VEL_CURVES: [&str; 4] = ["off", "lin", "log", "exp"];
/// RETRIG: notas por redonda.
pub const RETRIG_RATES: [u16; 16] = [1, 2, 3, 4, 5, 6, 8, 12, 16, 20, 24, 32, 40, 48, 64, 80];

/// En qué página (y en qué parte de la ventana) va cada parámetro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Syn,
    Fltr,
    Amp,
    Fx,
    Mod,
    Trig,
    Track,
}

/// Cómo se lee el valor de un parámetro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 0 a 127.
    Plain,
    /// Del centro para los dos lados.
    Bipolar,
    /// Una lista de opciones con nombre.
    List(&'static [&'static str]),
    Algo,
    RatioC,
    RatioA,
    RatioB,
    /// HARM: ±26.
    Harm,
    /// Semitonos.
    Tune,
    /// Desplazamiento de una relación.
    Offset,
    Hold,
    Mult,
    Dest,
    Note,
    Length,
    Percent,
    Rate,
    Count,
    /// Las voces de la pista; 0 = las que haya.
    Own,
    Octave,
    Bits,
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
            pub const fn label(self) -> &'static str { match self { $(Param::$name => $label),* } }
            pub const fn group(self) -> Group { match self { $(Param::$name => Group::$group),* } }
            pub const fn kind(self) -> Kind { match self { $(Param::$name => $kind),* } }
            pub const fn max(self) -> u8 { match self { $(Param::$name => $max),* } }
            pub const fn default_value(self) -> u8 { match self { $(Param::$name => $default),* } }
        }
    };
}

use Kind::*;
params! {
    // SYN 1: los operadores.
    Algo = "algo", "algo", Syn, Kind::Algo, ALGORITHMS - 1, 0;
    RatC = "ratc", "c", Syn, RatioC, RATIO_C.len() as u8 - 1, 2;
    RatA = "rata", "a", Syn, RatioA, RATIO_A.len() as u8 - 1, 3;
    RatB1 = "ratb1", "b1", Syn, RatioB, RATIO_B.len() as u8 - 1, 3;
    RatB2 = "ratb2", "b2", Syn, RatioB, RATIO_B.len() as u8 - 1, 3;
    Harm = "harm", "harm", Syn, Kind::Harm, 127, 64;
    Dtun = "dtun", "dtun", Syn, Plain, 127, 0;
    Fdbk = "fdbk", "fdbk", Syn, Plain, 127, 0;
    Mix = "mix", "mix x-y", Syn, Bipolar, 127, 0;
    Tune = "tune", "tune", Syn, Kind::Tune, 2 * TUNE_MAX, TUNE_MAX;
    // SYN 2: las envolventes y los niveles de A y de B.
    AtkA = "atka", "atk", Syn, Plain, 127, 0;
    DecA = "deca", "dec", Syn, Plain, 127, 60;
    EndA = "enda", "end", Syn, Plain, 127, 32;
    LevA = "leva", "lev", Syn, Plain, 127, 0;
    AtkB = "atkb", "atk", Syn, Plain, 127, 0;
    DecB = "decb", "dec", Syn, Plain, 127, 60;
    EndB = "endb", "end", Syn, Plain, 127, 32;
    LevB = "levb", "lev", Syn, Plain, 127, 0;
    // SYN 3: cómo se portan las envolventes, y las fases.
    DelA = "dela", "del a", Syn, Plain, 127, 0;
    TrgA = "trga", "trig a", Syn, List(&ON_OFF), 1, 1;
    RstA = "rsta", "rset a", Syn, List(&ON_OFF), 1, 1;
    DelB = "delb", "del b", Syn, Plain, 127, 0;
    TrgB = "trgb", "trig b", Syn, List(&ON_OFF), 1, 1;
    RstB = "rstb", "rset b", Syn, List(&ON_OFF), 1, 1;
    Phrt = "phrt", "phase", Syn, List(&PHASE_RESETS), 4, 1;
    // SYN 4: desplazamiento de las relaciones y seguimiento del teclado.
    OfsC = "ofsc", "ofs c", Syn, Offset, 127, 64;
    OfsA = "ofsa", "ofs a", Syn, Offset, 127, 64;
    OfsB1 = "ofsb1", "ofs b1", Syn, Offset, 127, 64;
    OfsB2 = "ofsb2", "ofs b2", Syn, Offset, 127, 64;
    KeyA = "keya", "key a", Syn, Plain, 127, 0;
    KeyB1 = "keyb1", "key b1", Syn, Plain, 127, 0;
    KeyB2 = "keyb2", "key b2", Syn, Plain, 127, 0;
    // FLTR
    Filt = "filt", "filtro", Fltr, List(&FILTERS), 1, 0;
    Fatk = "fatk", "atk", Fltr, Plain, 127, 0;
    Fdec = "fdec", "dec", Fltr, Plain, 127, 50;
    Fsus = "fsus", "sus", Fltr, Plain, 127, 0;
    Frel = "frel", "rel", Fltr, Plain, 127, 40;
    Freq = "freq", "freq", Fltr, Plain, 127, 127;
    Reso = "reso", "reso", Fltr, Plain, 127, 0;
    Type = "type", "type", Fltr, Plain, 127, 0;
    Fenv = "fenv", "env", Fltr, Bipolar, 127, 64;
    Fdel = "fdel", "del", Fltr, Plain, 127, 0;
    Fkey = "fkey", "key", Fltr, Plain, 127, 0;
    Base = "base", "base", Fltr, Plain, 127, 0;
    Wdth = "wdth", "wdth", Fltr, Plain, 127, 127;
    Bwrt = "bwrt", "b-w", Fltr, List(&PRE_POST), 1, 0;
    Frst = "frst", "rset", Fltr, List(&ON_OFF), 1, 1;
    // AMP
    Atk = "atk", "atk", Amp, Plain, 127, 0;
    Hold = "hold", "hold", Amp, Kind::Hold, 127, HOLD_NOTE;
    Dec = "dec", "dec", Amp, Plain, 127, 60;
    Sus = "sus", "sus", Amp, Plain, 127, 90;
    Rel = "rel", "rel", Amp, Plain, 127, 30;
    Arst = "arst", "rset", Amp, List(&ON_OFF), 1, 1;
    Mode = "mode", "mode", Amp, List(&AMP_MODES), 1, 0;
    Pan = "pan", "pan", Amp, Bipolar, 127, 64;
    Vol = "vol", "vol", Amp, Plain, 127, 100;
    // FX
    Over = "over", "over", Fx, Plain, 127, 0;
    Odrt = "odrt", "over", Fx, List(&PRE_POST), 1, 0;
    Bits = "bits", "bits", Fx, Kind::Bits, 127, 0;
    Srr = "srr", "srr", Fx, Plain, 127, 0;
    Srrt = "srrt", "srr", Fx, List(&PRE_POST), 1, 0;
    SndD = "sndd", "delay", Fx, Plain, 127, 0;
    SndR = "sndr", "reverb", Fx, Plain, 127, 0;
    SndC = "sndc", "chorus", Fx, Plain, 127, 0;
    // MOD: tres LFO.
    Spd1 = "spd1", "spd", Mod, Bipolar, 127, 96;
    Mul1 = "mul1", "mult", Mod, Mult, LFO_MULTS - 1, 2;
    Fad1 = "fad1", "fade", Mod, Bipolar, 127, 64;
    Dst1 = "dst1", "dest", Mod, Dest, 254, 0;
    Wav1 = "wav1", "wave", Mod, List(&LFO_WAVES), 6, 0;
    Sph1 = "sph1", "phase", Mod, Plain, 127, 0;
    Mod1 = "mod1", "mode", Mod, List(&LFO_MODES), 4, 0;
    Dep1 = "dep1", "depth", Mod, Bipolar, 127, 64;
    Spd2 = "spd2", "spd", Mod, Bipolar, 127, 96;
    Mul2 = "mul2", "mult", Mod, Mult, LFO_MULTS - 1, 2;
    Fad2 = "fad2", "fade", Mod, Bipolar, 127, 64;
    Dst2 = "dst2", "dest", Mod, Dest, 254, 0;
    Wav2 = "wav2", "wave", Mod, List(&LFO_WAVES), 6, 0;
    Sph2 = "sph2", "phase", Mod, Plain, 127, 0;
    Mod2 = "mod2", "mode", Mod, List(&LFO_MODES), 4, 0;
    Dep2 = "dep2", "depth", Mod, Bipolar, 127, 64;
    Spd3 = "spd3", "spd", Mod, Bipolar, 127, 96;
    Mul3 = "mul3", "mult", Mod, Mult, LFO_MULTS - 1, 2;
    Fad3 = "fad3", "fade", Mod, Bipolar, 127, 64;
    Dst3 = "dst3", "dest", Mod, Dest, 254, 0;
    Wav3 = "wav3", "wave", Mod, List(&LFO_WAVES), 6, 0;
    Sph3 = "sph3", "phase", Mod, Plain, 127, 0;
    Mod3 = "mod3", "mode", Mod, List(&LFO_MODES), 4, 0;
    Dep3 = "dep3", "depth", Mod, Bipolar, 127, 64;
    // TRIG: lo que vale para los trigs que no dicen otra cosa.
    Note = "note", "note", Trig, Kind::Note, 127, 60;
    Vel = "vel", "vel", Trig, Plain, 127, 100;
    Len = "len", "len", Trig, Length, LEN_INF, 8;
    Prob = "prob", "prob", Trig, Percent, 100, 100;
    Cond = "cond", "cond", Trig, Plain, COND_MAX, 0;
    LfoT = "lfot", "lfo.t", Trig, List(&ON_OFF), 1, 1;
    FltT = "fltt", "flt.t", Trig, List(&ON_OFF), 1, 1;
    Rtrg = "rtrg", "retrig", Trig, List(&ON_OFF), 1, 0;
    Rate = "rate", "rate", Trig, Kind::Rate, RETRIG_RATES.len() as u8 - 1, 11;
    Rlen = "rlen", "r.len", Trig, Length, LEN_INF, 8;
    Vfad = "vfad", "fade", Trig, Bipolar, 127, 64;
    Port = "port", "port", Trig, List(&ON_OFF), 1, 0;
    Ptim = "ptim", "p.time", Trig, Plain, 127, 40;
    // De la pista: no se fijan por paso.
    Play = "play", "play", Track, List(&PLAY_MODES), 2, 0;
    Uni = "uni", "unison", Track, Count, 7, 0;
    Sprd = "sprd", "spread", Track, Plain, 127, 40;
    Oct = "oct", "octave", Track, Octave, 8, 4;
    Velo = "velo", "v.vol", Track, List(&VEL_CURVES), 3, 1;
    Vcs = "vcs", "voices", Track, Own, 16, 0;
}

/// El primer parámetro de cada LFO; los demás siguen en este orden.
pub const LFOS: usize = 3;
pub const LFO_FIELDS: usize = 8;
pub const LFO_SPD: usize = 0;
pub const LFO_MULT: usize = 1;
pub const LFO_FADE: usize = 2;
pub const LFO_DEST: usize = 3;
pub const LFO_WAVE: usize = 4;
pub const LFO_PHASE: usize = 5;
pub const LFO_MODE: usize = 6;
pub const LFO_DEPTH: usize = 7;

/// El número del parámetro `field` del LFO `n`.
#[inline]
pub const fn lfo(n: usize, field: usize) -> usize {
    Param::Spd1 as usize + n * LFO_FIELDS + field
}

/// Condiciones: las del crate compartido (hasta 64) y dos más, que suene sólo
/// en la última vuelta antes de cambiar de pattern, y lo contrario.
pub const COND_FILL: u8 = 1;
pub const COND_NOT_FILL: u8 = 2;
pub const COND_LAST: u8 = 65;
pub const COND_NOT_LAST: u8 = 66;
pub const COND_MAX: u8 = COND_NOT_LAST;

pub fn cond_label(code: u8) -> String {
    match code {
        COND_LAST => "LST".into(),
        COND_NOT_LAST => "!LST".into(),
        _ => cond_name(code),
    }
}

/// El largo que no termina hasta la nota siguiente de la pista.
pub const LEN_INF: u8 = 105;

/// Cuántos pasos dura el largo `v`: fino al principio y grueso al final, de
/// un octavo de paso a 128. `None` = sin fin.
pub fn len_steps(v: u8) -> Option<f32> {
    let v = v.max(1);
    let f = |from: f32, at: u8, per: f32| Some(from + (v - at) as f32 * per);
    match v {
        ..=16 => Some(v as f32 / 8.0),
        17..=40 => f(2.0, 16, 0.25),
        41..=56 => f(8.0, 40, 0.5),
        57..=72 => f(16.0, 56, 1.0),
        73..=88 => f(32.0, 72, 2.0),
        89..=104 => f(64.0, 88, 4.0),
        _ => None,
    }
}

/// El largo que más se parece a `steps` pasos.
pub fn len_from_steps(steps: f32) -> u8 {
    let far = |v: &u8| (len_steps(*v).unwrap_or(f32::MAX) - steps).abs();
    (1..LEN_INF).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(8)
}

pub type Values = [u8; PARAMS];
pub const EMPTY_LOCKS: Values = [NO_LOCK; PARAMS];

impl Param {
    pub fn from_key(key: &str) -> Option<Param> {
        ALL_PARAMS.into_iter().find(|p| p.key() == key)
    }

    pub fn clamp(self, v: i32) -> u8 {
        v.clamp(0, self.max() as i32) as u8
    }

    /// Si un paso puede tener su propio valor. NOTE, VEL y LEN no van acá:
    /// los tiene cada nota del paso.
    pub fn lockable(self) -> bool {
        self.group() != Group::Track && !matches!(self, Param::Note | Param::Vel | Param::Len)
    }

    /// Si un LFO lo puede mover.
    pub fn modulable(self) -> bool {
        match self.group() {
            Group::Syn => !matches!(self, Param::TrgA | Param::TrgB | Param::RstA | Param::RstB | Param::Phrt),
            Group::Fltr => !matches!(self, Param::Filt | Param::Bwrt | Param::Frst),
            Group::Amp => !matches!(self, Param::Mode | Param::Arst),
            Group::Fx => true,
            // Sólo un LFO de número más alto (ver `lfo_target`).
            Group::Mod => matches!((self as usize - Param::Spd1 as usize) % LFO_FIELDS, LFO_SPD | LFO_MULT | LFO_FADE | LFO_WAVE | LFO_PHASE | LFO_DEPTH),
            Group::Trig | Group::Track => false,
        }
    }

    /// El nombre con su página, para las listas (`fltr · freq`).
    pub fn full_label(self) -> String {
        let i = self as usize;
        let page = match self.group() {
            Group::Mod => return format!("lfo {} · {}", (i - Param::Spd1 as usize) / LFO_FIELDS + 1, self.label()),
            Group::Syn if (Param::AtkA as usize..=Param::LevA as usize).contains(&i) => "env a",
            Group::Syn if (Param::AtkB as usize..=Param::LevB as usize).contains(&i) => "env b",
            Group::Syn if (Param::RatC as usize..=Param::RatB2 as usize).contains(&i) => "ratio",
            Group::Syn => "syn",
            Group::Fltr => "fltr",
            Group::Amp => "amp",
            Group::Fx => "fx",
            Group::Trig => "trig",
            Group::Track => "track",
        };
        format!("{page} · {}", self.label())
    }

    /// El valor, como se muestra.
    pub fn show(self, v: u8) -> String {
        let signed = |x: i32| if x == 0 { "0".to_string() } else { format!("{x:+}") };
        match self.kind() {
            Plain => v.to_string(),
            Bipolar => signed(v as i32 - 64),
            List(names) => names[(v as usize).min(names.len() - 1)].to_string(),
            Kind::Algo => (v + 1).to_string(),
            RatioC => format!("{:.2}", RATIO_C[(v as usize).min(RATIO_C.len() - 1)]),
            RatioA => format!("{:.2}", RATIO_A[(v as usize).min(RATIO_A.len() - 1)]),
            RatioB => format!("{:.2}", RATIO_B[(v as usize).min(RATIO_B.len() - 1)]),
            Kind::Harm if v == 64 => "0".into(),
            Kind::Harm => format!("{:+.1}", harm_position(v as f32)),
            Kind::Tune => signed(v as i32 - TUNE_MAX as i32),
            Offset => format!("{:+.2}", (v as f32 - 64.0) / 64.0),
            Kind::Hold if v >= HOLD_NOTE => "note".into(),
            Kind::Hold => v.to_string(),
            Mult => format!("{}{}", if v < 12 { "bpm " } else { "120 " }, short_number(1 << (v % 12))),
            Dest => lfo_target_any(v).map_or_else(|| "—".into(), Param::full_label),
            Kind::Note => note_name(v),
            Length => len_steps(v).map_or_else(|| "inf".into(), |s| if s < 1.0 { format!("{s:.3}") } else { format!("{s}") }),
            Percent => format!("{v}%"),
            Kind::Rate => format!("1/{}", RETRIG_RATES[(v as usize).min(RETRIG_RATES.len() - 1)]),
            Count => (v + 1).to_string(),
            Own if v == 0 => "all".into(),
            Own => v.to_string(),
            Octave => signed(v as i32 - 4),
            Kind::Bits => format!("{:.0}", bit_depth(v as f32)),
        }
    }
}

fn short_number(n: u32) -> String {
    if n >= 1024 { format!("{}k", n / 1024) } else { n.to_string() }
}

/// HARM en su escala, de -26 a 26.
pub fn harm_position(v: f32) -> f32 {
    let x = v - 64.0;
    x * 26.0 / if x < 0.0 { 64.0 } else { 63.0 }
}

/// La profundidad en bits del parámetro BITS: de 16 a 1.
pub fn bit_depth(v: f32) -> f32 {
    16.0 - v * 15.0 / 127.0
}

/// El parámetro al que apunta el destino `v` de un LFO, sin mirar de cuál.
fn lfo_target_any(v: u8) -> Option<Param> {
    ALL_PARAMS.get((v as usize).checked_sub(1)?).copied().filter(|p| p.modulable())
}

/// El parámetro que mueve el LFO `n` con el destino `v` (0 = ninguno). Un LFO
/// sólo mueve a los de número más bajo.
pub fn lfo_target(n: usize, v: u8) -> Option<Param> {
    lfo_target_any(v).filter(|p| p.group() != Group::Mod || (*p as usize) < lfo(n, 0))
}

/// Todos los destinos que puede tener el LFO `n`.
pub fn lfo_dests(n: usize) -> impl Iterator<Item = u8> {
    std::iter::once(0).chain((1..=PARAMS as u8).filter(move |&v| lfo_target(n, v).is_some()))
}

pub fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
    format!("{}{}", NAMES[n as usize % 12], n as i32 / 12 - 1)
}

// ---------- secuencia ----------

/// Una nota de un paso. `NO_LOCK` en nota, velocity o largo = el valor de la
/// página TRIG de la pista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteEv {
    pub note: u8,
    pub vel: u8,
    pub len: u8,
    /// 24avos de paso, de -23 a 23.
    pub micro: i8,
}

pub const MICRO_MAX: i8 = 23;

impl NoteEv {
    /// Una nota que sigue en todo a la pista.
    pub const FOLLOW: NoteEv = NoteEv { note: NO_LOCK, vel: NO_LOCK, len: NO_LOCK, micro: 0 };

    pub fn new(note: u8) -> Self {
        Self { note: note.min(127), ..Self::FOLLOW }
    }
}

/// Qué hay en un paso.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrigKind {
    #[default]
    Off,
    Note,
    /// Sólo cambia parámetros, sin tocar nota.
    Lock,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trig {
    pub kind: TrigKind,
    /// Cuántas de `notes` valen (en un trig de nota, al menos una).
    pub count: u8,
    pub notes: [NoteEv; NOTES],
    pub locks: Values,
}

impl Default for Trig {
    fn default() -> Self {
        Self { kind: TrigKind::Off, count: 0, notes: [NoteEv::FOLLOW; NOTES], locks: EMPTY_LOCKS }
    }
}

impl Trig {
    pub fn note(ev: NoteEv) -> Self {
        let mut t = Self { kind: TrigKind::Note, count: 1, ..Self::default() };
        t.notes[0] = ev;
        t
    }

    pub fn notes(&self) -> &[NoteEv] {
        if self.kind == TrigKind::Note { &self.notes[..(self.count as usize).min(NOTES)] } else { &[] }
    }

    pub fn has_locks(&self) -> bool {
        self.locks.iter().any(|&l| l != NO_LOCK)
    }

    /// Suma una nota; si ya está, le cambia el resto. `false` = no entra.
    pub fn add(&mut self, ev: NoteEv) -> bool {
        if self.kind != TrigKind::Note {
            (self.kind, self.count) = (TrigKind::Note, 0);
        }
        let n = self.count as usize;
        if let Some(old) = self.notes[..n].iter_mut().find(|o| o.note == ev.note) {
            *old = ev;
            return true;
        }
        if n == NOTES {
            return false;
        }
        self.notes[n] = ev;
        self.count += 1;
        true
    }

    /// Saca la nota `i`; sin ninguna, el paso queda como lock (si tenía) o vacío.
    pub fn remove(&mut self, i: usize) {
        let n = self.count as usize;
        if i >= n || self.kind != TrigKind::Note {
            return;
        }
        self.notes.copy_within(i + 1..n, i);
        self.notes[n - 1] = NoteEv::FOLLOW;
        self.count -= 1;
        if self.count == 0 {
            self.kind = if self.has_locks() { TrigKind::Lock } else { TrigKind::Off };
        }
    }
}

/// Un nombre corto, sin memoria propia (viaja al hilo de audio).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Name([u8; 16]);

impl Name {
    pub fn new(s: &str) -> Self {
        let mut out = [0; 16];
        let mut n = 0;
        for c in s.chars().filter(|c| !c.is_control()) {
            if n + c.len_utf8() > out.len() {
                break;
            }
            c.encode_utf8(&mut out[n..]);
            n += c.len_utf8();
        }
        Self(out)
    }

    pub fn as_str(&self) -> &str {
        let n = self.0.iter().position(|&b| b == 0).unwrap_or(self.0.len());
        std::str::from_utf8(&self.0[..n]).unwrap_or("")
    }
}

/// Una pista de un pattern: su sonido y su secuencia.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub name: Name,
    pub values: Values,
    /// Nivel en la mezcla (LEV): no se fija por paso ni va en el preset.
    pub level: u8,
    /// Su largo y velocidad, si el pattern va por pista.
    pub length: u8,
    pub speed: u8,
    pub trigs: [Trig; STEPS],
}

pub const DEFAULT_LEVEL: u8 = 100;

impl Default for Track {
    fn default() -> Self {
        Self {
            name: Name::default(),
            values: default_patch(),
            level: DEFAULT_LEVEL,
            length: PAGE as u8,
            speed: DEFAULT_SPEED,
            trigs: [Trig::default(); STEPS],
        }
    }
}

impl Track {
    pub fn is_silent(&self) -> bool {
        self.trigs.iter().all(|t| t.kind == TrigKind::Off)
    }
}

macro_rules! sends {
    ($($name:ident = $key:literal, $label:literal, $default:expr;)*) => {
        /// Los efectos de envío y el nivel del pattern.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Send { $($name),* }
        pub const SENDS: usize = [$($key),*].len();
        pub const ALL_SENDS: [Send; SENDS] = [$(Send::$name),*];
        impl Send {
            pub const fn key(self) -> &'static str { match self { $(Send::$name => $key),* } }
            pub const fn label(self) -> &'static str { match self { $(Send::$name => $label),* } }
            pub const fn default_value(self) -> u8 { match self { $(Send::$name => $default),* } }
        }
    };
}

sends! {
    DelTime = "d_time", "time", 100;
    DelPing = "d_ping", "ping", 0;
    DelWidth = "d_wdth", "wdth", 64;
    DelFdbk = "d_fdbk", "fdbk", 50;
    DelHp = "d_hp", "hpf", 20;
    DelLp = "d_lp", "lpf", 100;
    DelRev = "d_rev", "rev", 0;
    DelVol = "d_vol", "vol", 100;
    RevPre = "r_pre", "pre", 16;
    RevDec = "r_dec", "dec", 70;
    RevFreq = "r_freq", "freq", 64;
    RevDamp = "r_damp", "damp", 40;
    RevHp = "r_hp", "hpf", 20;
    RevLp = "r_lp", "lpf", 110;
    RevVol = "r_vol", "vol", 100;
    ChoDepth = "c_dpth", "dpth", 60;
    ChoSpd = "c_spd", "spd", 50;
    ChoHp = "c_hp", "hpf", 0;
    ChoWidth = "c_wdth", "wdth", 127;
    ChoDel = "c_del", "del", 0;
    ChoRev = "c_rev", "rev", 0;
    ChoVol = "c_vol", "vol", 100;
    Level = "level", "level", 100;
}

/// Tiempos del delay, en pasos: de 1/128 a una redonda.
pub const DELAY_TIMES: [f32; 15] = [0.125, 0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0, 0.75, 1.0, 4.0 / 3.0, 1.5, 2.0, 8.0 / 3.0, 3.0, 4.0, 6.0, 8.0];

/// El tiempo del delay del valor `v` (0..127), en pasos.
pub fn delay_steps(v: u8) -> f32 {
    DELAY_TIMES[(v as usize * (DELAY_TIMES.len() - 1) + 63) / 127]
}

/// Cuándo se pasa al pattern en cola: al final, o cada tantos pasos.
pub const CHANGES: [u16; 6] = [0, 4, 8, 16, 32, 64];

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub name: Name,
    /// Largo y velocidad del pattern. Por pista, el largo es cada cuánto
    /// vuelven todas a empezar (0 = nunca).
    pub length: u8,
    pub speed: u8,
    pub per_track: bool,
    /// Índice en [`CHANGES`].
    pub change: u8,
    pub sends: [u8; SENDS],
    /// A qué está asignada cada perilla de la miniatura.
    pub macros: Macros,
    pub tracks: [Arc<Track>; TRACKS],
}

impl Default for Pattern {
    fn default() -> Self {
        let track = Arc::new(Track::default());
        Self {
            name: Name::default(),
            length: PAGE as u8,
            speed: DEFAULT_SPEED,
            per_track: false,
            change: 0,
            sends: ALL_SENDS.map(Send::default_value),
            macros: [None; MACROS],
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
}

/// Lo que dura en negras un paso a la velocidad `speed`.
pub fn step_beats(speed: u8) -> f64 {
    SPEEDS[(speed as usize).min(SPEEDS.len() - 1)].1 as f64 / tele_seq::TICKS_PER_BEAT
}

pub fn pattern_name(p: usize) -> String {
    format!("{}{:02}", (b'a' + (p / BANK) as u8) as char, p % BANK + 1)
}

pub fn default_patch() -> Values {
    ALL_PARAMS.map(Param::default_value)
}

/// Perillas de la miniatura, que se asignan a parámetros de las pistas.
pub const MACROS: usize = 8;
/// Qué mueve cada una: la pista y el parámetro.
pub type Macros = [Option<(usize, Param)>; MACROS];

/// La letra de una perilla de la miniatura: a…h.
pub fn macro_name(knob: usize) -> char {
    (b'a' + knob.min(MACROS - 1) as u8) as char
}

/// Canal MIDI que toca cada pista, de 1 a 16; 0 = ninguno. De fábrica, el de
/// su número.
pub type Channels = [u8; TRACKS];
pub const CHANNELS: u8 = 16;

pub fn default_channels() -> Channels {
    std::array::from_fn(|t| t as u8 + 1)
}

/// Canal MIDI (desde 0) por el que un cambio de programa elige el pattern: el 11.
pub const PROGRAM_CHANNEL: u8 = 10;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_have_unique_keys_and_valid_defaults() {
        assert!(PARAMS < NO_LOCK as usize);
        for (i, a) in ALL_PARAMS.iter().enumerate() {
            assert_eq!(*a as usize, i);
            assert!(a.default_value() <= a.max(), "{a:?}");
            assert!(ALL_PARAMS[i + 1..].iter().all(|b| b.key() != a.key()), "{a:?}");
            assert!(!a.show(a.default_value()).is_empty() && !a.show(a.max()).is_empty());
        }
    }

    #[test]
    fn an_lfo_only_moves_the_ones_before_it() {
        let speed = |n: usize| lfo(n, LFO_SPD) as u8 + 1;
        assert_eq!(lfo_target(0, speed(0)), None);
        assert_eq!(lfo_target(0, speed(1)), None);
        assert_eq!(lfo_target(2, speed(0)), Some(Param::Spd1));
        assert_eq!(lfo_target(1, 0), None);
        assert!(lfo_dests(0).all(|v| v == 0 || lfo_target(0, v).is_some()));
    }

    #[test]
    fn lengths_grow_and_survive_the_round_trip() {
        for v in 1..LEN_INF {
            assert!(len_steps(v + 1).is_none_or(|n| n > len_steps(v).unwrap()), "{v}");
            assert_eq!(len_from_steps(len_steps(v).unwrap()), v);
        }
        assert_eq!(len_steps(8), Some(1.0));
        assert_eq!(len_steps(LEN_INF - 1), Some(128.0));
    }

    #[test]
    fn a_step_holds_up_to_eight_notes_without_repeating() {
        let mut t = Trig::default();
        for n in 0..NOTES as u8 {
            assert!(t.add(NoteEv::new(40 + n)));
        }
        assert!(t.add(NoteEv { vel: 9, ..NoteEv::new(40) }), "la misma nota se cambia");
        assert!(!t.add(NoteEv::new(90)));
        assert_eq!((t.notes().len(), t.notes()[0].vel), (NOTES, 9));
        for _ in 0..NOTES {
            t.remove(0);
        }
        assert_eq!(t, Trig::default());
    }

    #[test]
    fn names_are_cut_at_a_whole_letter() {
        assert_eq!(Name::new("bass 01").as_str(), "bass 01");
        assert_eq!(Name::new("ñandúes cantores").as_str(), "ñandúes cantor");
    }
}
