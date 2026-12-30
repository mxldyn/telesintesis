//! Modelo de telefemme: 16 pistas de síntesis FM que comparten 16 voces.
//! Cada pista tiene un patch (41 parámetros 0..N) y cada trig puede
//! p-lockear cualquiera de ellos, incluida la nota y su condición.

pub const TRACKS: usize = 16;
pub const STEPS: usize = 16;
pub const PATTERNS: usize = 16;
/// Voces compartidas por todas las pistas.
pub const VOICES: usize = 16;
pub const NO_LOCK: u8 = 255;

/// Ratios de frecuencia de los operadores (índice = valor del parámetro).
pub const RATIOS: [f32; 22] =
    [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0];
/// Índice de la ratio 1.
pub const RATIO_1: u8 = 3;

pub const ALGORITHMS: u8 = 8;
pub const FILTER_TYPES: [&str; 3] = ["LP", "HP", "BP"];
pub const LFO_DESTS: [&str; 6] = ["OFF", "PITCH", "MOD", "FREQ", "VOL", "PAN"];
pub const LFO_WAVES: [&str; 5] = ["SIN", "TRI", "SAW", "SQR", "S&H"];
/// Condiciones de trig. Las `A:B` suenan en la pasada A de cada B del pattern.
pub const CONDITIONS: [&str; 15] =
    ["ALWAYS", "12%", "25%", "50%", "75%", "88%", "1:2", "2:2", "1:3", "2:3", "3:3", "1:4", "2:4", "3:4", "4:4"];

macro_rules! params {
    ($($name:ident = $key:literal, $label:literal, $max:expr, $default:expr;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Param { $($name),* }
        pub const ALL_PARAMS: [Param; PARAMS] = [$(Param::$name),*];
        pub const PARAMS: usize = [$($key),*].len();
        impl Param {
            pub fn key(self) -> &'static str { match self { $(Param::$name => $key),* } }
            pub fn label(self) -> &'static str { match self { $(Param::$name => $label),* } }
            pub fn max(self) -> u8 { match self { $(Param::$name => $max),* } }
            pub fn default_value(self) -> u8 { match self { $(Param::$name => $default),* } }
        }
    };
}

params! {
    // OSC: algoritmo, ratios de los 4 operadores, desafinación y realimentación (op 4).
    Algo = "algo", "ALGO", ALGORITHMS - 1, 0;
    Rat1 = "rat1", "RAT1", RATIOS.len() as u8 - 1, RATIO_1;
    Rat2 = "rat2", "RAT2", RATIOS.len() as u8 - 1, RATIO_1;
    Rat3 = "rat3", "RAT3", RATIOS.len() as u8 - 1, 5;
    Rat4 = "rat4", "RAT4", RATIOS.len() as u8 - 1, RATIO_1;
    Dtun = "dtun", "DTUN", 127, 0;
    Fdbk = "fdbk", "FDBK", 127, 0;
    // MOD: niveles (índice de modulación, o volumen si el operador es portador)
    // y envolvente de los moduladores (ataque, caída, nivel final).
    Lev1 = "lev1", "LEV1", 127, 100;
    Lev2 = "lev2", "LEV2", 127, 60;
    Lev3 = "lev3", "LEV3", 127, 30;
    Lev4 = "lev4", "LEV4", 127, 20;
    Matk = "matk", "MATK", 127, 0;
    Mdec = "mdec", "MDEC", 127, 50;
    Mend = "mend", "MEND", 127, 40;
    // FILT
    Ftyp = "ftyp", "TYPE", FILTER_TYPES.len() as u8 - 1, 0;
    Freq = "freq", "FREQ", 127, 100;
    Reso = "reso", "RESO", 127, 10;
    Fenv = "fenv", "FENV", 127, 64;
    Fatk = "fatk", "FATK", 127, 0;
    Fdec = "fdec", "FDEC", 127, 50;
    // AMP
    Atk = "atk", "ATK", 127, 0;
    Dec = "dec", "DEC", 127, 60;
    Sus = "sus", "SUS", 127, 80;
    Rel = "rel", "REL", 127, 30;
    Vol = "vol", "VOL", 127, 100;
    Pan = "pan", "PAN", 127, 64;
    // LFO 1 y 2: velocidad, profundidad, destino, forma.
    L1sp = "l1sp", "SPD1", 127, 48;
    L1dp = "l1dp", "DEP1", 127, 0;
    L1ds = "l1ds", "DST1", LFO_DESTS.len() as u8 - 1, 0;
    L1wv = "l1wv", "WAV1", LFO_WAVES.len() as u8 - 1, 0;
    L2sp = "l2sp", "SPD2", 127, 30;
    L2dp = "l2dp", "DEP2", 127, 0;
    L2ds = "l2ds", "DST2", LFO_DESTS.len() as u8 - 1, 0;
    L2wv = "l2wv", "WAV2", LFO_WAVES.len() as u8 - 1, 0;
    // NOTE: nota, velocity, largo (octavos de paso) y condición del trig.
    Note = "note", "NOTE", 127, 48;
    Vel = "vel", "VEL", 127, 100;
    Len = "len", "LEN", 127, 6;
    Cond = "cond", "COND", CONDITIONS.len() as u8 - 1, 0;
    // FX por voz: saturación, reducción de bits y de frecuencia de muestreo.
    Drv = "drv", "DRV", 127, 0;
    Bits = "bits", "BITS", 127, 0;
    Srr = "srr", "SRR", 127, 0;
}

pub type Page = (&'static str, &'static [Param]);
pub const PAGES: [Page; 7] = [
    ("OSC", &[Param::Algo, Param::Rat1, Param::Rat2, Param::Rat3, Param::Rat4, Param::Dtun, Param::Fdbk]),
    ("MOD", &[Param::Lev1, Param::Lev2, Param::Lev3, Param::Lev4, Param::Matk, Param::Mdec, Param::Mend]),
    ("FILT", &[Param::Ftyp, Param::Freq, Param::Reso, Param::Fenv, Param::Fatk, Param::Fdec]),
    ("AMP", &[Param::Atk, Param::Dec, Param::Sus, Param::Rel, Param::Vol, Param::Pan]),
    ("LFO", &[Param::L1sp, Param::L1dp, Param::L1ds, Param::L1wv, Param::L2sp, Param::L2dp, Param::L2ds, Param::L2wv]),
    ("NOTE", &[Param::Note, Param::Vel, Param::Len, Param::Cond]),
    ("FX", &[Param::Drv, Param::Bits, Param::Srr]),
];

impl Param {
    pub fn from_key(key: &str) -> Option<Param> {
        ALL_PARAMS.into_iter().find(|p| p.key() == key)
    }

    pub fn clamp(self, v: i32) -> u8 {
        v.clamp(0, self.max() as i32) as u8
    }
}

pub type Values = [u8; PARAMS];
pub const EMPTY_LOCKS: Values = [NO_LOCK; PARAMS];

pub fn default_patch() -> Values {
    ALL_PARAMS.map(Param::default_value)
}

/// Valor efectivo: lock del trig si hay, si no el del patch.
#[inline]
pub fn resolve(patch: &Values, locks: &Values, p: Param) -> u8 {
    match locks[p as usize] {
        NO_LOCK => patch[p as usize],
        l => l,
    }
}

/// Patches de arranque para las primeras pistas (bajo, piano eléctrico,
/// campana, pad); el resto usa el patch por defecto.
pub fn default_patches() -> [Values; TRACKS] {
    let mut patches = [default_patch(); TRACKS];
    let set = |v: &mut Values, pairs: &[(Param, u8)]| {
        for &(p, x) in pairs {
            v[p as usize] = x;
        }
    };
    // Bajo: cadena serie, moduladores cortos.
    set(&mut patches[0], &[
        (Param::Algo, 0), (Param::Rat2, RATIO_1), (Param::Rat3, RATIO_1), (Param::Lev2, 70), (Param::Lev3, 40),
        (Param::Mdec, 30), (Param::Mend, 10), (Param::Freq, 80), (Param::Dec, 40), (Param::Sus, 50),
        (Param::Rel, 15), (Param::Note, 36), (Param::Len, 4),
    ]);
    // Piano eléctrico: dos pares portador/modulador (1:1 y 1:14 suave).
    set(&mut patches[1], &[
        (Param::Algo, 4), (Param::Rat2, RATIO_1), (Param::Rat4, 19), (Param::Lev2, 55), (Param::Lev3, 70),
        (Param::Lev4, 25), (Param::Mdec, 45), (Param::Mend, 20), (Param::Dec, 70), (Param::Sus, 40),
        (Param::Rel, 45), (Param::Note, 60), (Param::Len, 10), (Param::Pan, 54),
    ]);
    // Campana: ratio 3.5 inarmónica, caída larga.
    set(&mut patches[2], &[
        (Param::Algo, 0), (Param::Rat2, 8), (Param::Lev2, 70), (Param::Lev3, 0), (Param::Lev4, 0),
        (Param::Mdec, 90), (Param::Mend, 0), (Param::Dec, 100), (Param::Sus, 0), (Param::Rel, 90),
        (Param::Note, 72), (Param::Len, 2), (Param::Pan, 76),
    ]);
    // Pad: cuatro portadores desafinados, ataque lento y LFO al filtro.
    set(&mut patches[3], &[
        (Param::Algo, 7), (Param::Rat2, RATIO_1), (Param::Rat3, 5), (Param::Rat4, 1), (Param::Lev1, 90),
        (Param::Lev2, 70), (Param::Lev3, 40), (Param::Lev4, 50), (Param::Dtun, 40), (Param::Atk, 80),
        (Param::Sus, 110), (Param::Rel, 90), (Param::Freq, 70), (Param::L1dp, 40), (Param::L1ds, 3),
        (Param::L1sp, 20), (Param::Note, 60), (Param::Len, 64), (Param::Vol, 80),
    ]);
    patches
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trig {
    pub on: bool,
    pub locks: Values,
}

impl Default for Trig {
    fn default() -> Self {
        Self { on: false, locks: EMPTY_LOCKS }
    }
}

impl Trig {
    pub fn has_locks(&self) -> bool {
        self.locks.iter().any(|&l| l != NO_LOCK)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pattern {
    pub trigs: [[Trig; STEPS]; TRACKS],
    pub length: u8,
}

impl Default for Pattern {
    fn default() -> Self {
        Self { trigs: [[Trig::default(); STEPS]; TRACKS], length: STEPS as u8 }
    }
}

impl Pattern {
    pub fn is_empty(&self) -> bool {
        self.trigs.iter().flatten().all(|t| !t.on)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bank {
    pub patches: [Values; TRACKS],
    pub patterns: [Pattern; PATTERNS],
}

impl Default for Bank {
    fn default() -> Self {
        Self { patches: default_patches(), patterns: [Pattern::default(); PATTERNS] }
    }
}

/// ¿Suena el trig con esta condición en la pasada `pass` (0 = primera)?
/// `random` es un número uniforme en 0..1.
pub fn condition_passes(cond: u8, pass: u32, random: f32) -> bool {
    let prob = |p: f32| random < p;
    let ab = |a: u32, b: u32| pass % b == a - 1;
    match cond {
        1 => prob(0.12),
        2 => prob(0.25),
        3 => prob(0.5),
        4 => prob(0.75),
        5 => prob(0.88),
        6 => ab(1, 2),
        7 => ab(2, 2),
        8 => ab(1, 3),
        9 => ab(2, 3),
        10 => ab(3, 3),
        11 => ab(1, 4),
        12 => ab(2, 4),
        13 => ab(3, 4),
        14 => ab(4, 4),
        _ => true,
    }
}

/// Canal MIDI (0-based) que toca la pista seleccionada: el 11.
pub const MIDI_CHANNEL: u8 = 10;

pub fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[n as usize % 12], n as i32 / 12 - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ab_conditions_cycle() {
        let plays: Vec<bool> = (0..6).map(|pass| condition_passes(9, pass, 0.0)).collect(); // 2:3
        assert_eq!(plays, [false, true, false, false, true, false]);
        assert!(condition_passes(0, 7, 0.99));
    }

    #[test]
    fn params_have_unique_keys_and_valid_defaults() {
        for (i, a) in ALL_PARAMS.iter().enumerate() {
            assert!(a.default_value() <= a.max(), "{a:?}");
            assert!(ALL_PARAMS[i + 1..].iter().all(|b| b.key() != a.key()), "{a:?}");
        }
        assert_eq!(PAGES.iter().map(|p| p.1.len()).sum::<usize>(), PARAMS);
    }
}
