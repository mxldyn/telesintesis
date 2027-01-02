//! Lo que comparten los secuenciadores de las máquinas: condiciones de trig,
//! velocidades de pista y escalas. Son funciones puras: se pueden llamar del callback de
//! audio.

/// Condiciones de trig, con los números del Octatrack: 1 FILL, 2 no FILL,
/// 3 PRE, 4 no PRE, 5 NEI, 6 no NEI, 7 1ST, 8 no 1ST, 9..29 probabilidades
/// y 30..64 las A:B (la vuelta A de cada B).
pub const COND_MAX: u8 = 64;
pub const COND_PERCENT: [u8; 21] = [1, 2, 4, 6, 9, 13, 19, 25, 33, 41, 50, 59, 67, 75, 81, 87, 91, 94, 96, 98, 99];

/// Cuántas probabilidades hay (`COND_PERCENT`): la perilla de la página TRIG
/// va de 0 (ninguna) a esto.
pub const COND_STEPS: u8 = COND_PERCENT.len() as u8;

/// Lugar de una condición entre las probabilidades: 1..=21, o 0 si no es una.
pub fn cond_percent_step(code: u8) -> u8 {
    if (9..=29).contains(&code) { code - 8 } else { 0 }
}

/// La condición de la probabilidad número `step` (1..=21); 0 = siempre.
pub fn cond_from_percent_step(step: u8) -> u8 {
    if step == 0 { 0 } else { 8 + step.min(COND_STEPS) }
}

/// Condiciones A:B: (código, A, B) de todas, de 1:2 a 8:8.
pub fn cond_ratios() -> impl Iterator<Item = (u8, u32, u32)> {
    (30..=COND_MAX).filter_map(|code| cond_ratio(code).map(|(a, b)| (code, a, b)))
}

/// El código de la condición A:B (la vuelta A de cada B), si existe.
pub fn cond_of_ratio(a: u32, b: u32) -> Option<u8> {
    cond_ratios().find(|&(_, x, y)| x == a && y == b).map(|r| r.0)
}

/// (A, B) de una condición A:B.
pub fn cond_ratio(code: u8) -> Option<(u32, u32)> {
    let mut at = 30;
    for b in 2..=8u32 {
        if (code as u32) < at + b {
            return (code as u32 >= at).then(|| (code as u32 - at + 1, b));
        }
        at += b;
    }
    None
}

pub fn cond_name(code: u8) -> String {
    match code {
        0 => "ALWAYS".into(),
        1 => "FILL".into(),
        2 => "!FILL".into(),
        3 => "PRE".into(),
        4 => "!PRE".into(),
        5 => "NEI".into(),
        6 => "!NEI".into(),
        7 => "1ST".into(),
        8 => "!1ST".into(),
        9..=29 => format!("{}%", COND_PERCENT[code as usize - 9]),
        _ => cond_ratio(code).map_or_else(|| "?".into(), |(a, b)| format!("{a}:{b}")),
    }
}

/// ¿Dispara un trig con esta condición? `lap` = vueltas que lleva dadas la
/// pista (0 = la primera), `pre` = si pasó la última condición de la pista,
/// `nei` = la de la pista vecina de arriba, `chance` = un número al azar de
/// 0 a 99. No hay modo FILL: su condición nunca pasa.
pub fn cond_passes(code: u8, lap: u32, pre: bool, nei: bool, chance: u32) -> bool {
    match code {
        0 => true,
        1 => false,
        2 => true,
        3 => pre,
        4 => !pre,
        5 => nei,
        6 => !nei,
        7 => lap == 0,
        8 => lap != 0,
        9..=29 => chance < COND_PERCENT[code as usize - 9] as u32,
        _ => cond_ratio(code).is_none_or(|(a, b)| lap % b == a - 1),
    }
}

/// Velocidades de una pista: nombre y cuántos ticks dura un paso (24 ticks
/// por negra, así 1x = semicorcheas).
pub const SPEEDS: [(&str, u8); 7] = [("1/8", 48), ("1/4", 24), ("1/2", 12), ("3/4", 8), ("1x", 6), ("3/2", 4), ("2x", 3)];
pub const DEFAULT_SPEED: u8 = 4;
pub const TICKS_PER_BEAT: f64 = 24.0;

/// Escalas: nombre y, para cada distancia a la tónica (0..11), cuánto se
/// corre la nota para caer en la escala. Son las doce de octamax, con su
/// misma tabla: las de siete notas bajan a la de abajo; BLU, OCT y HIR van
/// a la más cercana.
pub const SCALES: [(&str, [i8; 12]); 12] = [
    ("MAJ", [0, -1, 0, -1, 0, 0, -1, 0, -1, 0, -1, 0]),
    ("MIN", [0, -1, 0, 0, -1, 0, -1, 0, 0, -1, 0, -1]),
    ("DOR", [0, -1, 0, 0, -1, 0, -1, 0, -1, 0, 0, -1]),
    ("PHR", [0, 0, -1, 0, -1, 0, -1, 0, 0, -1, 0, -1]),
    ("LYD", [0, -1, 0, -1, 0, -1, 0, 0, -1, 0, -1, 0]),
    ("MIX", [0, -1, 0, -1, 0, 0, -1, 0, -1, 0, 0, -1]),
    ("LOC", [0, 0, -1, 0, -1, 0, 0, -1, 0, -1, 0, -1]),
    ("BLU", [0, -1, 1, 0, -1, 0, 0, 0, -1, 1, 0, -1]),
    ("PHD", [0, 0, -1, -2, 0, 0, -1, 0, 0, -1, 0, -1]),
    ("MEL", [0, -1, 0, 0, -1, 0, -1, 0, -1, 0, -1, 0]),
    ("OCT", [0, -1, 0, 0, -1, 0, 0, -1, 0, 0, -1, 0]),
    ("HIR", [0, -1, 0, 0, -1, -2, 1, 0, 0, -1, -2, 1]),
];
pub const KEY_NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// La nota llevada a la escala (`key` 0 = sin escala: queda como está).
#[inline]
pub fn quantize(note: i32, key: u8, scale: u8) -> i32 {
    if key == 0 {
        return note;
    }
    let degree = (note - (key as i32 - 1)).rem_euclid(12) as usize;
    note + SCALES[(scale as usize).min(SCALES.len() - 1)].1[degree] as i32
}

// ---------- pasos, largos y repeticiones ----------

/// RETRIG: notas por redonda.
pub const RETRIG_RATES: [u16; 16] = [1, 2, 3, 4, 5, 6, 8, 12, 16, 20, 24, 32, 40, 48, 64, 80];

/// Condiciones: las del crate compartido (hasta 64) y dos más, que suene sólo
/// en la última vuelta antes de cambiar de pattern, y lo contrario.
pub const COND_FILL: u8 = 1;
pub const COND_NOT_FILL: u8 = 2;
pub const COND_LAST: u8 = 65;
pub const COND_NOT_LAST: u8 = 66;
/// La última, contando esas dos.
pub const COND_TOP: u8 = COND_NOT_LAST;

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

pub fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = ["c", "c#", "d", "d#", "e", "f", "f#", "g", "g#", "a", "a#", "b"];
    format!("{}{}", NAMES[n as usize % 12], n as i32 / 12 - 1)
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

/// Cuándo se pasa al pattern en cola: al final, o cada tantos pasos.
pub const CHANGES: [u16; 6] = [0, 4, 8, 16, 32, 64];

/// Lo que dura en negras un paso a la velocidad `speed`.
pub fn step_beats(speed: u8) -> f64 {
    SPEEDS[(speed as usize).min(SPEEDS.len() - 1)].1 as f64 / TICKS_PER_BEAT
}

/// Cómo cuenta una pista: cuánto dura un paso, su largo y, si todas vuelven a
/// empezar juntas, cada cuánto.
#[derive(Clone, Copy)]
pub struct Clock {
    pub step: f64,
    pub len: usize,
    /// Negras de una vuelta entera y pasos que entran en ella.
    pub period: Option<(f64, i64)>,
}

impl Clock {
    /// Una pista de `len` pasos de `step` negras. `master`: las negras de la
    /// vuelta con la que todas vuelven a empezar, si las hay.
    pub fn new(len: usize, step: f64, master: Option<f64>) -> Self {
        let period = master.map(|beats| (beats, ((beats / step - 1e-6).ceil() as i64).max(1)));
        Self { step, len: len.max(1), period }
    }

    /// Cuándo empieza el paso `k`, en negras desde el arranque.
    pub fn time(&self, k: i64) -> f64 {
        match self.period {
            Some((beats, steps)) => k.div_euclid(steps) as f64 * beats + k.rem_euclid(steps) as f64 * self.step,
            None => k as f64 * self.step,
        }
    }

    /// Por qué paso va a las `beat` negras, con su fracción.
    pub fn at(&self, beat: f64) -> (i64, f64) {
        let (base, rest) = match self.period {
            Some((beats, steps)) => {
                let lap = (beat / beats + 1e-9).floor();
                (lap as i64 * steps, beat - lap * beats)
            }
            None => (0, beat),
        };
        let x = rest / self.step;
        let k = (x + 1e-7).floor();
        (base + k as i64, (x - k).max(0.0))
    }

    /// El paso del pattern y la vuelta de la pista.
    pub fn step_of(&self, k: i64) -> (usize, u32) {
        let len = self.len as i64;
        match self.period {
            Some((_, steps)) => {
                let (lap, at) = (k.div_euclid(steps), k.rem_euclid(steps));
                ((at % len) as usize, (lap * ((steps + len - 1) / len) + at / len) as u32)
            }
            None => (k.rem_euclid(len) as usize, k.div_euclid(len) as u32),
        }
    }
}

