//! Un sonido del Digitone, con los números de parámetro del II, y cómo se
//! vuelve uno de telefemme.

use super::{Gen, name};
use crate::model::*;

pub(super) const MAGIC: [u8; 4] = [0xBE, 0xEF, 0xBA, 0xCE];
const END: [u8; 4] = [0xBA, 0xCE, 0xF0, 0x0C];
/// Parámetros con número propio en el Digitone II.
const IDS: usize = 107;
/// El parámetro `n` está en `28 + 2n`: el entero y su fracción.
const PARAMS_AT: usize = 28;

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Raw {
    v: [[u8; 2]; IDS],
    machine: u8,
    filter: u8,
    /// En semitonos.
    octave: i8,
    curve: u8,
    pub arp: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Sound {
    pub gene: Gen,
    pub name: String,
    pub raw: Raw,
}

// Los números que hacen falta por nombre.
const ALGO: usize = 33;
const HARM: usize = 37;
const PITCH: u8 = 58;
const TYPE: usize = 73;
const DEST: std::ops::RangeInclusive<usize> = 13..=15;

const FM: u8 = 0;
const MULTI: u8 = 0;
const LP4: u8 = 1;
const LEGACY: u8 = 4;

/// El número del II de un parámetro del primer Digitone. La lista es la misma
/// para los destinos de los LFO y para los p-locks.
fn from_one(id: usize) -> Option<usize> {
    Some(match id {
        1 | 2 => id,
        3 | 4 => id + 2,
        5 | 6 => id + 4,
        7 | 8 => id + 6,
        9 | 10 => id + 8,
        11 | 12 => id + 10,
        13 | 14 => id + 12,
        15 | 16 => id + 14,
        17..=25 | 27..=40 | 42..=49 => id + 16,
        50 => TYPE,
        51..=53 => id + 23,
        54..=57 => id + 24,
        58 | 59 => id + 25,
        60 => 87,
        61..=63 => id + 28,
        64 => 104,
        65 | 66 => id + 30,
        67 => 94,
        68 => 93,
        69 => 92,
        70..=72 => id + 28,
        73..=76 => id - 7,
        77 => 77,
        _ => return None,
    })
}

impl Default for Raw {
    /// Lo que no está en el archivo, como lo deja el aparato.
    fn default() -> Self {
        let mut v = [[0; 2]; IDS];
        // Los que tienen el cero al medio, y los que de fábrica van al tope.
        for id in [1, 2, 3, 9, 10, 11, 29, 30, 31, 40, 66, 67, 68, 69, 76, 95] {
            v[id][0] = 64;
        }
        for (id, x) in [(HARM, 63), (84, 127), (88, 127), (97, 1), (98, 1)] {
            v[id][0] = x;
        }
        Self { v, machine: FM, filter: MULTI, octave: 0, curve: 2, arp: false }
    }
}

pub(super) fn parse(d: &[u8]) -> Option<Sound> {
    // En un archivo suelto el registro viene después de su versión.
    let at = d.windows(4).take(16).position(|w| w == MAGIC)?;
    let d = &d[at..];
    let end = d.windows(4).take(400).position(|w| w == END)?;
    // El largo dice de quién es: el del II es más largo.
    let gene = if end >= 340 { Gen::Two } else { Gen::One };
    if end < 270 {
        return None;
    }
    let mut raw = Raw::default();
    match gene {
        Gen::Two => {
            for (id, v) in raw.v.iter_mut().enumerate() {
                v.copy_from_slice(&d[PARAMS_AT + 2 * id..][..2]);
            }
            (raw.machine, raw.filter, raw.curve, raw.octave, raw.arp) = (d[244], d[245], d[246], d[251] as i8, d[331] != 0);
        }
        Gen::One => {
            // El formato creció dos veces: lo del final se cuenta desde la cola.
            let old = d[7] < 2;
            for id in 1..=if old { 72 } else { 77 } {
                raw.set(Gen::One, id, [d[PARAMS_AT + 2 * id], d[PARAMS_AT + 2 * id + 1]]);
            }
            if old && d[128] == 4 {
                raw.filter = LP4;
            }
            let tail = if old { 2 } else { 0 };
            for (i, id) in [70, 71, 72, 82].into_iter().enumerate() {
                raw.v[id] = [d[end - 24 + tail + i], 0];
            }
            raw.octave = d[end - 18 + tail] as i8;
            raw.arp = d[end - 48 + tail] != 0;
            raw.curve = d[if old { 190 } else { 188 }];
        }
    }
    Some(Sound { gene, name: name(&d[12..28]), raw })
}

/// El índice de una relación y lo que hay que sumarle para que dé justo: las
/// listas de los dos no son iguales, y el desplazamiento cubre la diferencia.
fn ratio(list: &[f32], r: f32, offset: f32) -> (u8, u8) {
    let spare = |i: &u8| ((r - list[*i as usize]) * 64.0 + offset - 64.0).abs();
    let i = (0..list.len() as u8).filter(|i| spare(i) <= 64.0).min_by(|a, b| (r - list[*a as usize]).abs().total_cmp(&(r - list[*b as usize]).abs())).unwrap_or_else(|| nearest(list, r));
    (i, ((r - list[i as usize]) * 64.0 + offset).round().clamp(0.0, 127.0) as u8)
}

/// Las relaciones de A en el Digitone: de a cuartos hasta 5, de a medios
/// hasta 10 y enteras hasta 16.
fn ratio_a(i: u8) -> f32 {
    match i.min(35) {
        i @ ..=19 => (i + 1) as f32 / 4.0,
        i @ 20..=29 => 5.0 + (i - 19) as f32 / 2.0,
        i => i as f32 - 19.0,
    }
}

/// El parámetro de telefemme que es el mismo que el `id` del II.
fn same(id: usize) -> Option<Param> {
    use Param::*;
    Some(match id {
        1..=32 => {
            let (slot, n) = (id / 4, id % 4);
            return (1..=3).contains(&n).then(|| ALL_PARAMS[lfo(n - 1, slot)]);
        }
        ALGO => Algo,
        34 => RatC,
        35 => RatA,
        // Un solo control mueve los dos; el rápido es B2.
        36 => RatB2,
        HARM => Harm,
        38 => Dtun,
        39 => Fdbk,
        40 => Mix,
        41 => Phrt,
        43 => AtkA,
        44 => DecA,
        45 => EndA,
        46 => LevA,
        47 => AtkB,
        48 => DecB,
        49 => EndB,
        50 => LevB,
        51 => DelA,
        52 => TrgA,
        53 => RstA,
        54 => DelB,
        55 => TrgB,
        56 => RstB,
        58 => Tune,
        66 => OfsC,
        67 => OfsA,
        68 => OfsB1,
        69 => OfsB2,
        70 => KeyA,
        71 => KeyB1,
        72 => KeyB2,
        TYPE => Type,
        74 => Freq,
        75 => Reso,
        76 => Fenv,
        77 => Fdel,
        78 => Fatk,
        79 => Fdec,
        80 => Fsus,
        81 => Frel,
        82 => Fkey,
        83 => Base,
        84 => Wdth,
        85 => Frst,
        87 => Atk,
        88 => Hold,
        89 => Dec,
        90 => Sus,
        91 => Rel,
        92 => SndC,
        93 => SndD,
        94 => SndR,
        95 => Pan,
        96 => Vol,
        97 => Mode,
        98 => Arst,
        99 => Port,
        100 => Ptim,
        101 => Bits,
        102 => Srr,
        103 => Srrt,
        104 => Over,
        105 => Bwrt,
        106 => Odrt,
        _ => return None,
    })
}

impl Raw {
    /// Cambia un parámetro con el número que tiene en `gene`; `false` = no es
    /// uno que telefemme tenga.
    pub fn set(&mut self, gene: Gen, id: usize, v: [u8; 2]) -> bool {
        let two = if gene == Gen::One { from_one(id) } else { Some(id) };
        let Some(two) = two.filter(|&i| i < IDS) else { return false };
        self.v[two] = v;
        if gene == Gen::One && DEST.contains(&two) {
            self.v[two][0] = from_one(v[0] as usize).unwrap_or(0) as u8;
        }
        if gene == Gen::One && two == TYPE {
            // OFF, LP2, HP2 y LP4: el II los repartió en dos filtros.
            (self.filter, self.v[TYPE][0]) = match v[0] {
                0 => (LEGACY, 2),
                1 => (LEGACY, 0),
                2 => (LEGACY, 1),
                _ => (LP4, 0),
            };
        }
        same(two).is_some()
    }

    /// Otra máquina que no es FM TONE: su sonido no se puede traer.
    pub fn other_machine(&self) -> Option<&'static str> {
        match self.machine {
            FM => None,
            1 => Some("WAVETONE"),
            2 => Some("FM DRUM"),
            3 => Some("SWARMER"),
            4 => Some("MIDI"),
            _ => Some("?"),
        }
    }

    pub fn is_midi(&self) -> bool {
        self.machine == 4
    }

    pub fn other_filter(&self) -> Option<&'static str> {
        match self.filter {
            MULTI | LP4 | LEGACY => None,
            2 => Some("EQUALIZER"),
            3 => Some("COMB-"),
            5 => Some("COMB+"),
            _ => Some("?"),
        }
    }

    fn at(&self, id: usize) -> f32 {
        self.v[id][0] as f32 + self.v[id][1] as f32 / 256.0
    }

    pub fn values(&self) -> Values {
        let mut out = default_patch();
        let mut put = |p: Param, v: f32| out[p as usize] = p.clamp(v.round() as i32);
        for id in 1..IDS {
            // Los controles del motor quieren decir otra cosa en otra máquina.
            if self.machine != FM && (ALGO..TYPE).contains(&id) {
                continue;
            }
            if let Some(p) = same(id) {
                // De una lista vale sólo el entero.
                put(p, if matches!(p.kind(), Kind::Plain | Kind::Bipolar) { self.at(id) } else { self.v[id][0] as f32 });
            }
        }
        put(Param::Tune, TUNE_MAX as f32);
        if self.machine == FM {
            let pair = (u16::from_be_bytes(self.v[36]) / 2).min(360) as usize;
            let (c, a) = (RATIO_B[self.v[34][0].min(18) as usize], ratio_a(self.v[35][0]));
            for (ratio_at, offset_at, offset, list, r) in [
                (Param::RatC, Param::OfsC, 66, &RATIO_C[..], c),
                (Param::RatA, Param::OfsA, 67, &RATIO_A[..], a),
                (Param::RatB1, Param::OfsB1, 68, &RATIO_B[..], RATIO_B[pair / 19]),
                (Param::RatB2, Param::OfsB2, 69, &RATIO_B[..], RATIO_B[pair % 19]),
            ] {
                let (i, o) = ratio(list, r, self.at(offset));
                put(ratio_at, i as f32);
                put(offset_at, o as f32);
            }
            let harm = (self.at(HARM) - 63.0) / 26.0;
            put(Param::Harm, 64.0 + harm * if harm < 0.0 { 64.0 } else { 63.0 });
            for (p, id) in [(Param::TrgA, 52), (Param::RstA, 53), (Param::TrgB, 55), (Param::RstB, 56)] {
                put(p, (self.v[id][0] != 0) as u8 as f32);
            }
        }
        match self.filter {
            LP4 => {
                put(Param::Filt, 1.0);
                put(Param::Type, 0.0);
            }
            MULTI => {}
            // LP2, HP2 o apagado.
            LEGACY if self.v[TYPE][0] < 2 => put(Param::Type, self.v[TYPE][0] as f32 * 127.0),
            _ => {
                for (p, v) in [(Param::Type, 0), (Param::Freq, 127), (Param::Reso, 0), (Param::Fenv, 64), (Param::Fkey, 0)] {
                    put(p, v as f32);
                }
            }
        }
        // KEY.T va en por ciento.
        if self.other_filter().is_none() && !(self.filter == LEGACY && self.v[TYPE][0] >= 2) {
            put(Param::Fkey, self.at(82) * 127.0 / 100.0);
        }
        put(Param::Mode, (self.v[97][0] == 0) as u8 as f32);
        put(Param::Port, (self.v[99][0] >= 64) as u8 as f32);
        put(Param::Velo, [0.0, 2.0, 1.0, 3.0, 3.0][self.curve.min(4) as usize]);
        // La octava va de a doce semitonos; lo que no entra, a TUNE.
        let semis = self.octave as i32;
        let oct = (semis / 12).clamp(-4, 4);
        put(Param::Oct, (4 + oct) as f32);
        put(Param::Tune, (TUNE_MAX as i32 + semis - oct * 12) as f32);
        for n in 0..LFOS {
            let dest = self.v[13 + n][0];
            let p = same(dest as usize).filter(|&p| lfo_target(n, p as u8 + 1).is_some());
            put(ALL_PARAMS[lfo(n, LFO_DEST)], p.map_or(0.0, |p| p as u8 as f32 + 1.0));
            if dest == PITCH {
                // El nuestro crece con el cuadrado, para afinar un vibrato.
                let x = (self.at(29 + n) - 64.0) / 64.0;
                put(ALL_PARAMS[lfo(n, LFO_DEPTH)], 64.0 + 64.0 * x.signum() * x.abs().sqrt());
            }
        }
        out
    }
}

/// Los p-locks que convierten el sonido `base` en `step`.
pub(super) fn locks(base: &Values, step: &Values) -> Values {
    let mut out = EMPTY_LOCKS;
    for p in ALL_PARAMS.into_iter().filter(|p| p.lockable()) {
        if base[p as usize] != step[p as usize] {
            out[p as usize] = step[p as usize];
        }
    }
    // La octava es de la pista: en un paso la cambia TUNE.
    let octaves = step[Param::Oct as usize] as i32 - base[Param::Oct as usize] as i32;
    if octaves != 0 {
        out[Param::Tune as usize] = Param::Tune.clamp(step[Param::Tune as usize] as i32 + octaves * 12);
    }
    out
}
