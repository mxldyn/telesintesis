//! Modelo de teletaur: un sintetizador monofónico de bajos con un patch y
//! 16 patterns de 16 pasos (nota, acento, slide y p-locks por paso).

pub const STEPS: usize = 16;
pub const PATTERNS: usize = 16;
pub const NO_LOCK: u8 = 255;

pub const LFO_WAVES: [&str; 4] = ["TRI", "SQR", "SAW", "S&H"];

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
    // OSC: forma de cada oscilador (0 = sierra … 127 = cuadrada), afinación del
    // 2 (semitonos, 24 = unísono) y fina, mezcla 1↔2, suboscilador y glide.
    Wav1 = "wav1", "WAV1", 127, 0;
    Wav2 = "wav2", "WAV2", 127, 0;
    Tun2 = "tun2", "TUN2", 48, 24;
    Fin2 = "fin2", "FIN2", 127, 70;
    Mix = "mix", "MIX", 127, 50;
    Sub = "sub", "SUB", 127, 40;
    Glid = "glid", "GLID", 127, 0;
    // FILT: filtro escalera de 4 polos.
    Freq = "freq", "FREQ", 127, 45;
    Reso = "reso", "RESO", 127, 40;
    Fenv = "fenv", "FENV", 127, 90;
    Ktrk = "ktrk", "KTRK", 127, 40;
    Fdrv = "fdrv", "FDRV", 127, 30;
    // FENV / AENV: envolventes de filtro y de amplitud.
    Fatk = "fatk", "FATK", 127, 0;
    Fdec = "fdec", "FDEC", 127, 55;
    Fsus = "fsus", "FSUS", 127, 0;
    Frel = "frel", "FREL", 127, 40;
    Atk = "atk", "ATK", 127, 0;
    Dec = "dec", "DEC", 127, 70;
    Sus = "sus", "SUS", 127, 100;
    Rel = "rel", "REL", 127, 25;
    // LFO: velocidad, forma y profundidad al tono y al filtro.
    Rate = "rate", "RATE", 127, 50;
    Wave = "wave", "WAVE", LFO_WAVES.len() as u8 - 1, 0;
    Lpit = "lpit", "PTCH", 127, 0;
    Lflt = "lflt", "FILT", 127, 0;
    // NOTE: nota, velocity, largo (octavos de paso); OUT: volumen y saturación.
    Note = "note", "NOTE", 127, 36;
    Vel = "vel", "VEL", 127, 100;
    Len = "len", "LEN", 127, 6;
    Vol = "vol", "VOL", 127, 100;
    Drv = "drv", "DRV", 127, 20;
}

pub type Page = (&'static str, &'static [Param]);
pub const PAGES: [Page; 6] = [
    ("OSC", &[Param::Wav1, Param::Wav2, Param::Tun2, Param::Fin2, Param::Mix, Param::Sub, Param::Glid]),
    ("FILT", &[Param::Freq, Param::Reso, Param::Fenv, Param::Ktrk, Param::Fdrv]),
    ("FENV", &[Param::Fatk, Param::Fdec, Param::Fsus, Param::Frel]),
    ("AENV", &[Param::Atk, Param::Dec, Param::Sus, Param::Rel]),
    ("LFO", &[Param::Rate, Param::Wave, Param::Lpit, Param::Lflt]),
    ("NOTE", &[Param::Note, Param::Vel, Param::Len, Param::Vol, Param::Drv]),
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

#[inline]
pub fn resolve(patch: &Values, locks: &Values, p: Param) -> u8 {
    match locks[p as usize] {
        NO_LOCK => patch[p as usize],
        l => l,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trig {
    pub on: bool,
    pub accent: bool,
    /// Liga con la próxima nota: no se suelta y el tono se desliza.
    pub slide: bool,
    pub locks: Values,
}

impl Default for Trig {
    fn default() -> Self {
        Self { on: false, accent: false, slide: false, locks: EMPTY_LOCKS }
    }
}

impl Trig {
    pub fn has_locks(&self) -> bool {
        self.locks.iter().any(|&l| l != NO_LOCK)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pattern {
    pub trigs: [Trig; STEPS],
    pub length: u8,
}

impl Default for Pattern {
    fn default() -> Self {
        Self { trigs: [Trig::default(); STEPS], length: STEPS as u8 }
    }
}

impl Pattern {
    pub fn is_empty(&self) -> bool {
        self.trigs.iter().all(|t| !t.on)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bank {
    pub patch: Values,
    pub patterns: [Pattern; PATTERNS],
}

impl Default for Bank {
    fn default() -> Self {
        Self { patch: default_patch(), patterns: [Pattern::default(); PATTERNS] }
    }
}

/// Canal MIDI (0-based) de teletaur: el 12.
pub const MIDI_CHANNEL: u8 = 11;

pub fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[n as usize % 12], n as i32 / 12 - 1)
}
