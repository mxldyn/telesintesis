//! Modelo de teledrumz: un kit de 8 sonidos y 16 patterns de 16 pasos.
//! Los parámetros se guardan como 0..127 (p-locks incluidos).

use crate::synth::{Hit, Model};

pub const TRACKS: usize = 8;
pub const STEPS: usize = 16;
pub const PATTERNS: usize = 16;
/// Valor de lock vacío.
pub const NO_LOCK: u8 = 255;
/// Grupos de choke: 0 = ninguno.
pub const CHOKE_GROUPS: u8 = 4;
/// Ganancia de un golpe sin acento (el acentuado es 1.0).
pub const UNACCENTED: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    Tune,
    Decay,
    Tone,
    Punch,
    Vol,
    Pan,
    Drive,
    Choke,
}

pub const PARAMS: usize = 8;
pub const ALL_PARAMS: [Param; PARAMS] =
    [Param::Tune, Param::Decay, Param::Tone, Param::Punch, Param::Vol, Param::Pan, Param::Drive, Param::Choke];

/// Páginas de la pantalla.
pub type Page = (&'static str, &'static [Param]);
pub const PAGES: [Page; 2] = [
    ("SYNTH", &[Param::Tune, Param::Decay, Param::Tone, Param::Punch]),
    ("AMP", &[Param::Vol, Param::Pan, Param::Drive, Param::Choke]),
];

impl Param {
    pub fn key(self) -> &'static str {
        match self {
            Param::Tune => "tune",
            Param::Decay => "decay",
            Param::Tone => "tone",
            Param::Punch => "punch",
            Param::Vol => "vol",
            Param::Pan => "pan",
            Param::Drive => "drive",
            Param::Choke => "choke",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Param::Tune => "TUNE",
            Param::Decay => "DEC",
            Param::Tone => "TONE",
            Param::Punch => "PNCH",
            Param::Vol => "VOL",
            Param::Pan => "PAN",
            Param::Drive => "DRV",
            Param::Choke => "CHOKE",
        }
    }

    pub fn from_key(key: &str) -> Option<Param> {
        ALL_PARAMS.into_iter().find(|p| p.key() == key)
    }

    pub fn max(self) -> u8 {
        if self == Param::Choke { CHOKE_GROUPS } else { 127 }
    }

    pub fn clamp(self, v: i32) -> u8 {
        v.clamp(0, self.max() as i32) as u8
    }
}

pub type Values = [u8; PARAMS];
pub const EMPTY_LOCKS: Values = [NO_LOCK; PARAMS];

/// Sonido de una pista del kit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    pub model: Model,
    pub params: Values,
}

impl Sound {
    /// Perillas de síntesis por defecto de un modelo; VOL/PAN/DRIVE/CHOKE neutros.
    pub fn new(model: Model) -> Self {
        let synth = match model {
            Model::Kick => [40, 60, 30, 80],
            Model::Snare => [50, 50, 70, 60],
            Model::Clap => [50, 50, 50, 50],
            Model::Hat => [64, 12, 70, 20],
            Model::Tom => [40, 60, 20, 50],
            Model::Metal => [60, 40, 60, 30],
        };
        Self { model, params: [synth[0], synth[1], synth[2], synth[3], 100, 64, 0, 0] }
    }

    /// Cambia de modelo: las perillas de síntesis vuelven a las del modelo nuevo.
    pub fn with_model(&self, model: Model) -> Self {
        let mut s = Sound::new(model);
        s.params[Param::Vol as usize..].copy_from_slice(&self.params[Param::Vol as usize..]);
        s
    }

    /// El golpe que suena con estos valores (y los locks del trig, si hay).
    pub fn hit(&self, locks: &Values, accent: bool, velocity: f32) -> Hit {
        let v = |p: Param| match locks[p as usize] {
            NO_LOCK => self.params[p as usize],
            l => l,
        } as f32;
        let vol = v(Param::Vol) / 100.0;
        Hit {
            model: self.model,
            tune: v(Param::Tune) / 127.0,
            decay: v(Param::Decay) / 127.0,
            tone: v(Param::Tone) / 127.0,
            punch: v(Param::Punch) / 127.0,
            gain: vol * vol * velocity * if accent { 1.0 } else { UNACCENTED },
            pan: ((v(Param::Pan) - 64.0) / 63.0).clamp(-1.0, 1.0),
            drive: v(Param::Drive) / 127.0,
        }
    }

    pub fn choke_group(&self, locks: &Values) -> u8 {
        match locks[Param::Choke as usize] {
            NO_LOCK => self.params[Param::Choke as usize],
            l => l,
        }
    }
}

/// Kit por defecto: BD SD CP CH OH LT HT CB. Los dos hats se cortan entre sí.
pub fn default_kit() -> [Sound; TRACKS] {
    let mut kit = [Model::Kick, Model::Snare, Model::Clap, Model::Hat, Model::Hat, Model::Tom, Model::Tom, Model::Metal]
        .map(Sound::new);
    kit[4].params[Param::Decay as usize] = 70; // hat abierto
    kit[3].params[Param::Choke as usize] = 1;
    kit[4].params[Param::Choke as usize] = 1;
    kit[5].params[Param::Tune as usize] = 25; // tom grave
    kit[6].params[Param::Tune as usize] = 70; // tom agudo
    kit[3].params[Param::Pan as usize] = 74;
    kit[4].params[Param::Pan as usize] = 74;
    kit[5].params[Param::Pan as usize] = 50;
    kit[6].params[Param::Pan as usize] = 78;
    kit
}

/// Nombre corto por defecto de cada pista.
pub const TRACK_NAMES: [&str; TRACKS] = ["BD", "SD", "CP", "CH", "OH", "LT", "HT", "CB"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trig {
    pub on: bool,
    pub accent: bool,
    pub locks: Values,
}

impl Default for Trig {
    fn default() -> Self {
        Self { on: false, accent: false, locks: EMPTY_LOCKS }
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
    pub kit: [Sound; TRACKS],
    pub patterns: [Pattern; PATTERNS],
}

impl Default for Bank {
    fn default() -> Self {
        Self { kit: default_kit(), patterns: [Pattern::default(); PATTERNS] }
    }
}

/// Pista que dispara una nota MIDI (mapa de batería General MIDI).
pub fn track_for_note(note: u8) -> Option<usize> {
    Some(match note {
        35 | 36 => 0,
        37 | 38 | 40 => 1,
        39 => 2,
        42 | 44 => 3,
        46 => 4,
        41 | 43 | 45 => 5,
        47 | 48 | 50 => 6,
        49 | 51 | 56 => 7,
        _ => return None,
    })
}

/// Canal MIDI (0-based) por el que teledrumz recibe notas: el 10, el de batería.
pub const MIDI_CHANNEL: u8 = 9;
