//! Modelo de teletaur: 128 patterns, cada uno con su sonido y su secuencia de
//! una sola voz (nota, acento, slide y p-locks por paso).
//!
//! Los patterns se comparten con el hilo de audio por `Arc`, sin modificarse:
//! editar es hacer una copia y mandar el puntero. Así el hilo de audio nunca
//! ve algo a medio cambiar, y deshacer es volver a un puntero.

pub use tele_seq::*;
use tele_ui::i18n::t;

/// Pasos de una página, páginas de un pattern y pasos en total.
pub const PAGE: usize = 16;
pub const MAX_PAGES: usize = 4;
pub const STEPS: usize = PAGE * MAX_PAGES;
/// Patterns de un banco, y en total (bancos A a H).
pub const BANK: usize = 16;
pub const PATTERNS: usize = 128;
pub const NO_LOCK: u8 = 255;

/// TUN2: semitonos para cada lado.
pub const TUNE_MAX: u8 = 24;
/// El rango más grande del pitch bend, en semitonos.
pub const BEND_MAX: u8 = 24;

pub const ON_OFF: [&str; 2] = ["off", "on"];
pub const SUB_WAVES: [&str; 2] = ["sine", "square"];
pub const SUB_OCTAVES: [&str; 2] = ["-1", "-2"];
/// Cómo llega el glide: a velocidad pareja, en un tiempo parejo, o rápido al
/// principio y lento al final.
pub const GLIDES: [&str; 3] = ["lcr", "lct", "exp"];
pub const POLES: [&str; 2] = ["24 db", "12 db"];
/// Cuándo vuelven a empezar las envolventes: sólo sin ligar, con cada nota, o
/// con cada nota y desde cero.
pub const TRIGGERS: [&str; 3] = ["legato", "each", "reset"];
pub const LFO_WAVES: [&str; 6] = ["tri", "sqr", "saw", "rmp", "s&h", "env"];
pub const LFO_SAMPLE: u8 = 4;
pub const LFO_ENV: u8 = 5;
/// Con varias teclas apretadas, cuál suena.
pub const PRIORITIES: [&str; 3] = ["low", "high", "last"];

/// Las vueltas del LFO cuando va al tempo: nombre y negras.
pub const DIVISIONS: [(&str, f32); 16] = [
    ("16/1", 64.0), ("8/1", 32.0), ("4/1", 16.0), ("2/1", 8.0), ("1/1", 4.0), ("1/2.", 3.0), ("1/2", 2.0), ("1/4.", 1.5),
    ("1/4", 1.0), ("1/8.", 0.75), ("1/4t", 2.0 / 3.0), ("1/8", 0.5), ("1/16.", 0.375), ("1/8t", 1.0 / 3.0), ("1/16", 0.25), ("1/32", 0.125),
];

/// La vuelta que toca con la perilla de ritmo en `rate`.
pub fn division(rate: u8) -> (&'static str, f32) {
    DIVISIONS[(rate as usize * DIVISIONS.len() / 128).min(DIVISIONS.len() - 1)]
}

/// En qué parte de la ventana va cada parámetro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Osc,
    Glide,
    Mix,
    Fltr,
    Fenv,
    Aenv,
    Lfo,
    Out,
    /// De cada paso: no es del sonido.
    Trig,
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
    /// De sierra a cuadrada.
    Wave,
    /// Semitonos.
    Tune,
    Cutoff,
    /// 127 es el cien por ciento: llega al doble.
    Key,
    Percent,
    Semitones,
    Octave,
    /// La vuelta del LFO, libre (en Hz) o al tempo.
    Rate,
    Retrig,
    Length,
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
    // Osciladores: cada uno va de sierra (0) a cuadrada (127) sin saltos.
    Wav1 = "wav1", "wave 1", Osc, Wave, 127, 0;
    Wav2 = "wav2", "wave 2", Osc, Wave, 127, 0;
    Tun2 = "tun2", "freq 2", Osc, Tune, 2 * TUNE_MAX, TUNE_MAX;
    Fin2 = "fin2", "beat", Osc, Bipolar, 127, 69;
    Subw = "subw", "sub wave", Osc, List(&SUB_WAVES), 1, 1;
    Subo = "subo", "sub oct", Osc, List(&SUB_OCTAVES), 1, 0;
    Hsyn = "hsyn", "hard sync", Osc, List(&ON_OFF), 1, 0;
    Nsyn = "nsyn", "note sync", Osc, List(&ON_OFF), 1, 1;
    Oct = "oct", "octave", Osc, Octave, 4, 2;
    Bndd = "bndd", "bend down", Osc, Semitones, BEND_MAX, 2;
    Bndu = "bndu", "bend up", Osc, Semitones, BEND_MAX, 2;
    Glid = "glid", "glide", Glide, Plain, 127, 0;
    Gtyp = "gtyp", "type", Glide, List(&GLIDES), 2, 2;
    Gleg = "gleg", "legato", Glide, List(&ON_OFF), 1, 1;
    // Mezcla: lo que entra al filtro.
    Vco1 = "vco1", "vco 1", Mix, Plain, 127, 90;
    Vco2 = "vco2", "vco 2", Mix, Plain, 127, 70;
    Sub = "sub", "sub", Mix, Plain, 127, 40;
    Nois = "nois", "noise", Mix, Plain, 127, 0;
    Ext = "ext", "ext", Mix, Plain, 127, 0;
    // Filtro: la escalera.
    Pole = "pole", "slope", Fltr, List(&POLES), 1, 0;
    Freq = "freq", "cutoff", Fltr, Cutoff, 127, 51;
    Reso = "reso", "reso", Fltr, Plain, 127, 40;
    Fenv = "fenv", "env", Fltr, Bipolar, 127, 90;
    Ktrk = "ktrk", "key", Fltr, Key, 254, 40;
    Fvel = "fvel", "vel", Fltr, Percent, 100, 50;
    Fdrv = "fdrv", "drive", Fltr, Plain, 127, 30;
    // Envolventes.
    Trig = "trig", "trigger", Aenv, List(&TRIGGERS), 2, 0;
    Fatk = "fatk", "atk", Fenv, Plain, 127, 0;
    Fdec = "fdec", "dec", Fenv, Plain, 127, 55;
    Fsus = "fsus", "sus", Fenv, Plain, 127, 0;
    Frel = "frel", "rel", Fenv, Plain, 127, 40;
    Atk = "atk", "atk", Aenv, Plain, 127, 0;
    Dec = "dec", "dec", Aenv, Plain, 127, 70;
    Sus = "sus", "sus", Aenv, Plain, 127, 100;
    Rel = "rel", "rel", Aenv, Plain, 127, 25;
    // LFO.
    Wave = "wave", "wave", Lfo, List(&LFO_WAVES), 5, 0;
    Rate = "rate", "rate", Lfo, Kind::Rate, 127, 64;
    Lsyn = "lsyn", "sync", Lfo, List(&ON_OFF), 1, 1;
    Lpit = "lpit", "pitch", Lfo, Plain, 127, 0;
    Lflt = "lflt", "filter", Lfo, Plain, 127, 0;
    Lvc2 = "lvc2", "vco 2 only", Lfo, List(&ON_OFF), 1, 0;
    Lkey = "lkey", "key trig", Lfo, List(&ON_OFF), 1, 1;
    // Salida.
    Vol = "vol", "vol", Out, Plain, 127, 100;
    Vvel = "vvel", "vel", Out, Percent, 100, 65;
    Drv = "drv", "satur", Out, Plain, 127, 20;
    Prio = "prio", "priority", Out, List(&PRIORITIES), 2, 2;
    // De cada paso.
    Prob = "prob", "prob", Trig, Percent, 100, 100;
    Cond = "cond", "cond", Trig, Plain, COND_TOP, 0;
    Rtrg = "rtrg", "retrig", Trig, Retrig, RETRIG_RATES.len() as u8, 0;
    Rlen = "rlen", "r.len", Trig, Length, LEN_INF, 8;
    Vfad = "vfad", "fade", Trig, Bipolar, 127, 64;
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

    /// Si es del sonido (y va en un preset) o de cada paso.
    pub fn is_sound(self) -> bool {
        self.group() != Group::Trig
    }

    /// Si un paso puede tener su propio valor. El rango del bend y la
    /// prioridad son de cómo se toca a mano.
    pub fn lockable(self) -> bool {
        !matches!(self, Param::Bndd | Param::Bndu | Param::Prio)
    }

    /// El nombre en el idioma elegido: los que no son siglas del oficio.
    pub fn name(self) -> &'static str {
        match self {
            Param::Wav1 => t("ta.p.wav1"),
            Param::Wav2 => t("ta.p.wav2"),
            Param::Subw => t("ta.p.subw"),
            Param::Subo => t("ta.p.subo"),
            Param::Oct => t("td.octave"),
            Param::Bndd => t("ta.p.bndd"),
            Param::Bndu => t("ta.p.bndu"),
            Param::Glid => t("ta.p.glid"),
            Param::Gtyp => t("ta.p.gtyp"),
            Param::Nois => t("ta.p.nois"),
            Param::Pole => t("ta.p.pole"),
            Param::Trig => t("ta.p.trig"),
            Param::Wave => t("ta.p.wave"),
            Param::Rate => t("ta.p.rate"),
            Param::Lpit => t("ta.p.lpit"),
            Param::Lflt => t("tf.filter"),
            Param::Lvc2 => t("ta.p.lvc2"),
            Param::Lkey => t("ta.p.lkey"),
            Param::Drv => t("ta.p.drv"),
            Param::Prio => t("ta.p.prio"),
            _ => self.label(),
        }
    }

    /// El nombre con la parte de la que es, para las listas (`filtro · cutoff`).
    pub fn full_label(self) -> String {
        let group = match self.group() {
            Group::Osc => "osc",
            Group::Glide => "glide",
            Group::Mix => t("ta.mix"),
            Group::Fltr => t("tf.filter"),
            Group::Fenv => t("ta.g.fenv"),
            Group::Aenv => t("ta.g.aenv"),
            Group::Lfo => "lfo",
            Group::Out => t("ta.out"),
            Group::Trig => t("tf.step"),
        };
        format!("{group} · {}", self.name())
    }

    /// El valor, como se muestra. `synced`: el LFO va al tempo.
    pub fn show(self, v: u8, synced: bool) -> String {
        let signed = |x: i32| if x == 0 { "0".to_string() } else { format!("{x:+}") };
        let round = |x: f32| x.round() as i32;
        match self.kind() {
            Plain | Semitones => v.to_string(),
            Bipolar => signed(v as i32 - 64),
            List(names) => option_name(names[(v as usize).min(names.len() - 1)]).to_string(),
            Kind::Wave if v == 0 => "saw".into(),
            Kind::Wave if v == 127 => "sqr".into(),
            Kind::Wave => format!("{}%", round(v as f32 / 1.27).clamp(1, 99)),
            Tune => signed(v as i32 - TUNE_MAX as i32),
            Cutoff => hz_text(crate::synth::cutoff_hz(v as f32)),
            Key => format!("{}%", round(v as f32 / 1.27)),
            Percent => format!("{v}%"),
            Octave => signed(v as i32 - 2),
            Kind::Rate if synced => division(v).0.into(),
            Kind::Rate => {
                let hz = crate::synth::lfo_hz(v as f32);
                if hz < 10.0 { format!("{hz:.1}hz") } else { format!("{hz:.0}hz") }
            }
            Retrig if v == 0 => "off".into(),
            Retrig => format!("1/{}", RETRIG_RATES[(v as usize - 1).min(RETRIG_RATES.len() - 1)]),
            Length => len_text(v),
        }
    }
}

/// Una opción de una lista, en el idioma elegido.
pub fn option_name(name: &'static str) -> &'static str {
    match name {
        "sine" => t("ta.o.sine"),
        "square" => t("ta.o.square"),
        "each" => t("ta.o.each"),
        "reset" => t("ta.o.reset"),
        "low" => t("ta.o.low"),
        "high" => t("ta.o.high"),
        "last" => t("ta.o.last"),
        _ => name,
    }
}

/// Una frecuencia, corta: `320 hz`, `1.2k`.
pub fn hz_text(hz: f32) -> String {
    if hz < 1000.0 { format!("{hz:.0} hz") } else { format!("{:.1}k", hz / 1000.0) }
}

pub fn len_text(v: u8) -> String {
    len_steps(v).map_or_else(|| "inf".into(), |s| if s < 1.0 { format!("{s:.3}") } else { format!("{s}") })
}

/// El valor con el que suena: el del paso si lo fija, o el del sonido.
#[inline]
pub fn resolve(values: &Values, locks: &Values, p: Param) -> u8 {
    match locks[p as usize] {
        NO_LOCK => values[p as usize],
        v => v,
    }
}

pub fn default_patch() -> Values {
    ALL_PARAMS.map(Param::default_value)
}

// ---------- secuencia ----------

/// Qué hay en un paso.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrigKind {
    #[default]
    Off,
    Note,
    /// Sólo cambia parámetros, sin tocar nota.
    Lock,
}

pub const MICRO_MAX: i8 = 23;
/// La nota con la que nace un paso: un do grave.
pub const FIRST_NOTE: u8 = 36;
/// Tres cuartos de paso.
pub const FIRST_LEN: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trig {
    pub kind: TrigKind,
    pub note: u8,
    pub vel: u8,
    /// En la escala de [`len_steps`]. Con slide no cuenta: dura hasta la que sigue.
    pub len: u8,
    /// 24avos de paso, de -23 a 23.
    pub micro: i8,
    pub accent: bool,
    /// Liga con la próxima nota: no se suelta y el tono se desliza.
    pub slide: bool,
    pub locks: Values,
}

impl Default for Trig {
    fn default() -> Self {
        Self { kind: TrigKind::Off, note: FIRST_NOTE, vel: 100, len: FIRST_LEN, micro: 0, accent: false, slide: false, locks: EMPTY_LOCKS }
    }
}

impl Trig {
    pub fn note(note: u8) -> Self {
        Self { kind: TrigKind::Note, note: note.min(127), ..Self::default() }
    }

    pub fn is_note(&self) -> bool {
        self.kind == TrigKind::Note
    }

    pub fn has_locks(&self) -> bool {
        self.locks.iter().any(|&l| l != NO_LOCK)
    }

    /// El valor de un parámetro de los pasos.
    pub fn get(&self, p: Param) -> u8 {
        match self.locks[p as usize] {
            NO_LOCK => p.default_value(),
            v => v,
        }
    }
}

/// Perillas de la miniatura, que se asignan a parámetros del sonido.
pub const MACROS: usize = 8;
pub type Macros = [Option<Param>; MACROS];
pub const DEFAULT_MACROS: Macros =
    [Some(Param::Reso), Some(Param::Fenv), Some(Param::Fin2), Some(Param::Sub), Some(Param::Fdec), Some(Param::Glid), Some(Param::Fdrv), Some(Param::Lpit)];

/// La letra de una perilla de la miniatura: a…h.
pub fn macro_name(knob: usize) -> char {
    (b'a' + knob.min(MACROS - 1) as u8) as char
}

/// Hasta dónde llega el swing, en porciento: 50 es derecho.
pub const SWING: (u8, u8) = (50, 80);
/// La cantidad de acento con la que suena como siempre.
pub const DEFAULT_ACCENT: u8 = 100;

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub name: Name,
    /// El nombre del preset del que salió el sonido.
    pub sound: Name,
    pub values: Values,
    pub length: u8,
    pub speed: u8,
    pub swing: u8,
    /// Cuánto más fuerte y abierto suena un paso con acento.
    pub accent: u8,
    /// Índice en [`CHANGES`].
    pub change: u8,
    /// A qué está asignada cada perilla de la miniatura.
    pub macros: Macros,
    pub trigs: [Trig; STEPS],
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            name: Name::default(),
            sound: Name::new("init"),
            values: default_patch(),
            length: PAGE as u8,
            speed: DEFAULT_SPEED,
            swing: SWING.0,
            accent: DEFAULT_ACCENT,
            change: 0,
            macros: DEFAULT_MACROS,
            trigs: [Trig::default(); STEPS],
        }
    }
}

impl Pattern {
    pub fn is_empty(&self) -> bool {
        self.trigs.iter().all(|t| t.kind == TrigKind::Off)
    }

    pub fn len(&self) -> usize {
        (self.length as usize).clamp(1, STEPS)
    }

    /// Lo que se atrasa un paso por el swing, en pasos.
    pub fn swing_of(&self, step: usize) -> f64 {
        if step % 2 == 1 { (self.swing.clamp(SWING.0, SWING.1) - SWING.0) as f64 / 50.0 } else { 0.0 }
    }

    /// Cuántos pasos después de `step` está la próxima nota (dando la vuelta;
    /// una sola se encuentra a sí misma). `None` = no hay notas.
    pub fn gap(&self, step: usize) -> Option<usize> {
        let len = self.len();
        (1..=len).find(|d| self.trigs[(step + d) % len].is_note())
    }

    /// Lo que dura una nota, en pasos: con slide, o si es más larga, hasta la
    /// que sigue.
    pub fn note_steps(&self, step: usize) -> f32 {
        let gap = self.gap(step).unwrap_or(STEPS) as f32;
        let t = &self.trigs[step];
        if t.slide { gap } else { len_steps(t.len).unwrap_or(f32::MAX).min(gap) }
    }
}

pub fn pattern_name(p: usize) -> String {
    format!("{}{:02}", (b'a' + (p / BANK) as u8) as char, p % BANK + 1)
}

/// El canal MIDI de fábrica, de 1 a 16 (0 = ninguno).
pub const DEFAULT_CHANNEL: u8 = 12;
pub const CHANNELS: u8 = 16;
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
            assert!(a.default_value() <= a.max() && a.max() < NO_LOCK, "{a:?}");
            assert!(ALL_PARAMS[i + 1..].iter().all(|b| b.key() != a.key()), "{a:?}");
            assert!(!a.show(a.default_value(), true).is_empty() && !a.show(a.max(), false).is_empty());
        }
    }

    #[test]
    fn a_note_lasts_until_the_next_one_at_most_and_a_slide_exactly_that() {
        let mut p = Pattern::default();
        p.trigs[2] = Trig { len: LEN_INF, ..Trig::note(40) };
        p.trigs[6] = Trig::note(40);
        p.trigs[10] = Trig { slide: true, ..Trig::note(40) };
        assert_eq!((p.note_steps(2), p.note_steps(6), p.note_steps(10)), (4.0, 0.75, 8.0));
        assert_eq!(Pattern::default().gap(3), None);
    }

    #[test]
    fn the_rate_knob_goes_through_every_division() {
        let mut seen: Vec<&str> = (0..128).map(|v| division(v).0).collect();
        seen.dedup();
        assert_eq!(seen, DIVISIONS.map(|d| d.0));
        assert_eq!(division(64).0, "1/4");
    }
}
