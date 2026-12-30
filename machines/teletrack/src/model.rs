//! Modelo de datos de teletrack, compartido por la mitad UI y la mitad RT.
//!
//! Todo es de tamaño fijo y `Copy`: el hilo de audio guarda su propia copia del
//! banco y la UI le manda cambios puntuales, sin allocations en el camino.


/// Pistas de audio (1..8) y MIDI (9..16, en pantalla M1..M8).
pub const TRACKS: usize = 8;
pub const MIDI_TRACKS: usize = 8;
pub const ALL_TRACKS: usize = TRACKS + MIDI_TRACKS;
/// Pasos de una página del secuenciador.
pub const PAGE: usize = 64;
/// Páginas que puede tener una pista.
pub const MAX_PAGES: usize = 8;
/// Largo máximo de una pista, en pasos.
pub const STEPS: usize = PAGE * MAX_PAGES;
/// Largo de un pattern nuevo.
pub const DEFAULT_LENGTH: usize = 16;
/// Patterns por banco.
pub const PATTERNS: usize = 16;
/// Bancos de un proyecto nuevo y máximo que se puede agregar.
pub const DEFAULT_BANKS: usize = 16;
pub const MAX_BANKS: usize = 64;
pub const MAX_PATTERNS: usize = MAX_BANKS * PATTERNS;
/// Parts por banco.
pub const PARTS: usize = 4;
pub const MAX_PARTS: usize = MAX_BANKS * PARTS;
/// Slices que puede tener un sample.
pub const MAX_SLICES: usize = 64;
pub const SCENES: usize = 16;
/// Perillas de la miniatura, que se asignan a parámetros de las pistas.
pub const MACROS: usize = 8;

/// La letra de una perilla de la miniatura: A…H.
pub fn macro_name(knob: usize) -> char {
    (b'A' + knob.min(MACROS - 1) as u8) as char
}
pub const POOL: usize = 255;
/// Cuánto espera un sample disparado a mano antes de sonar, como el QUANTIZED
/// TRIG del Octatrack. 0 = ya (DIRECT), 1 = al terminar el pattern (PAT.LEN) y
/// de 2 en adelante, a la próxima marca de `QUANT_STEPS[q - 2]` pasos (1/16).
pub const QUANT_DIRECT: u8 = 0;
pub const QUANT_PATTERN: u8 = 1;
pub const QUANT_STEPS: [u16; 16] = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256];
/// Cuántas opciones hay (para recorrerlas).
pub const QUANT_COUNT: usize = 2 + QUANT_STEPS.len();

/// Pasos de la marca a la que espera `q` (`None` = ya, o el pattern entero).
pub fn quant_steps(q: u8) -> Option<u16> {
    (q >= 2).then(|| QUANT_STEPS.get(q as usize - 2).copied()).flatten()
}

/// Cómo se nombra `q` en el menú.
pub fn quant_label(q: u8) -> String {
    match q {
        QUANT_DIRECT => "FREE".into(),
        QUANT_PATTERN => "PLEN".into(),
        _ => quant_steps(q).map_or_else(|| "FREE".into(), |n| n.to_string()),
    }
}

/// Lo que se guarda al lado del audio: ausente = FREE, 0 = el pattern, n = pasos.
pub fn quant_to_file(q: u8) -> Option<u16> {
    match q {
        QUANT_DIRECT => None,
        QUANT_PATTERN => Some(0),
        _ => quant_steps(q),
    }
}

pub fn quant_from_file(v: Option<u16>) -> u8 {
    match v {
        None => QUANT_DIRECT,
        Some(0) => QUANT_PATTERN,
        Some(n) => QUANT_STEPS.iter().position(|&s| s == n).map_or(QUANT_DIRECT, |i| i as u8 + 2),
    }
}

/// Cuántas entradas de la interfaz se pueden elegir para una pista.
pub const MAX_INPUTS: u8 = 64;

/// Valor de SMPL de una pista sin sample (el último slot queda reservado).
pub const NO_SAMPLE: u8 = (POOL - 1) as u8;

/// Valor "sin lock" en trigs y scenes.
pub const NO_LOCK: u8 = 255;

/// Parámetros de una pista. Todos van de 0 a 127, como en el OT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Param {
    Smpl,
    Ptch,
    Strt,
    Len,
    Atk,
    Hold,
    Rel,
    Vol,
    Pan,
    // Slots de efectos: hasta 12 parámetros del plugin cargado en cada uno.
    Fx1P1,
    Fx1P2,
    Fx1P3,
    Fx1P4,
    Fx1P5,
    Fx1P6,
    Fx1P7,
    Fx1P8,
    Fx1P9,
    Fx1P10,
    Fx1P11,
    Fx1P12,
    Fx2P1,
    Fx2P2,
    Fx2P3,
    Fx2P4,
    Fx2P5,
    Fx2P6,
    Fx2P7,
    Fx2P8,
    Fx2P9,
    Fx2P10,
    Fx2P11,
    Fx2P12,
    Fx3P1,
    Fx3P2,
    Fx3P3,
    Fx3P4,
    Fx3P5,
    Fx3P6,
    Fx3P7,
    Fx3P8,
    Fx3P9,
    Fx3P10,
    Fx3P11,
    Fx3P12,
    Fx4P1,
    Fx4P2,
    Fx4P3,
    Fx4P4,
    Fx4P5,
    Fx4P6,
    Fx4P7,
    Fx4P8,
    Fx4P9,
    Fx4P10,
    Fx4P11,
    Fx4P12,
    // Pistas MIDI.
    Chan,
    Note,
    Vel,
    MLen,
    Cc1N,
    Cc1V,
    Cc2N,
    Cc2V,
    /// Slice del sample que dispara la pista (0 = ninguno: usa STRT y LEN).
    Slic,
    /// Velocidad de reproducción: 64 = detenido, 128 = normal, 0 = normal
    /// hacia atrás (en pantalla, -64..+64).
    Rate,
    /// Sentido: 0 adelante, 1 atrás, 2 ida y vuelta.
    Dir,
    /// Loop: `LOOP_AUTO` (el de cada slice), `LOOP_ON` (el tramo entero) o `LOOP_OFF`.
    Loop,
    /// Qué hace RATE: 0 = cinta (velocidad y tono juntos); los demás son
    /// timestretch (el sample sigue el tempo del proyecto y RATE no cambia el
    /// tono): 1 = espectral, 2 = por golpes, 3 = granular alineado, 4 =
    /// granular de textura. Ver `MODE_*`.
    Mode,
    /// Nivel en que queda la envolvente después de HOLD y la caída (REL):
    /// 0 = se apaga.
    Sus,
    /// Caída después de HOLD, hasta el nivel de SUS.
    Dec,
    /// Forma de las pendientes de ATK, DEC y REL (ver `SHAPE_NAMES`).
    AtkShape,
    DecShape,
    RelShape,
    // Pistas MIDI: acorde, programa y arpegiador.
    /// Notas 2 a 4 del acorde, como distancia a NOTE (64 = no suena;
    /// en pantalla, -64..+63).
    Not2,
    Not3,
    Not4,
    /// Transposición de todo lo que manda la pista (64 = ninguna).
    Tran,
    /// Legato: 0 no, 1 sí.
    Leg,
    /// Banco (MSB), programa y sub-banco (LSB): 0 = no se manda, 1..128
    /// mandan 0..127.
    Bank,
    Prog,
    Sbnk,
    /// Arpegiador: encendido, orden de las notas (`ARP_MODES`), ticks por
    /// nota (6 = semicorcheas), octavas que recorre, largo de cada nota (en
    /// octavos de su paso) y pasos de su secuencia.
    Arp,
    ArpMode,
    ArpSpd,
    ArpRnge,
    ArpNlen,
    ArpLen,
    /// Escala a la que se llevan las notas: tónica (0 = OFF, 1..12 = C..B)
    /// y tipo (`SCALES`).
    Key,
    Scal,
    /// Condición para que el trig dispare (`cond_name`): 0 = siempre.
    Cond,
    /// Microtiming del trig, en 24avos de paso: 64 = en la rejilla, menos =
    /// antes, más = después (hasta 23).
    Micr,
    /// Afinación fina de una pista de audio, en cents: 64 = nada, ±50.
    Fine,
    /// Los tres LFO de la pista, seis valores cada uno: velocidad,
    /// profundidad, destino (`lfo_target`), onda, multiplicador y disparo.
    Lfo1Spd,
    Lfo1Dep,
    Lfo1Dest,
    Lfo1Wave,
    Lfo1Mult,
    Lfo1Trig,
    Lfo1Phase,
    Lfo2Spd,
    Lfo2Dep,
    Lfo2Dest,
    Lfo2Wave,
    Lfo2Mult,
    Lfo2Trig,
    Lfo2Phase,
    Lfo3Spd,
    Lfo3Dep,
    Lfo3Dest,
    Lfo3Wave,
    Lfo3Mult,
    Lfo3Trig,
    Lfo3Phase,
    /// Entradas de la interfaz de audio que se mezclan con una pista de
    /// audio: 0 = ninguna, n = la entrada n. Con las dos, en estéreo; con
    /// una, en mono. Van en la part, como el sample (y como las entradas de
    /// una pista Thru del Octatrack).
    InL,
    InR,
    /// Mezcla entre la pista y la entrada, de potencia constante: 0 = sólo
    /// la pista, 127 = sólo la entrada.
    InMx,
    /// Retrig: cuántas veces más se vuelve a disparar el sample después del
    /// trig (0 = ninguna), y cada cuánto, en 16avos de paso menos uno
    /// (15 = un paso). Como RTRG y RTIM del Octatrack.
    Rtrg,
    Rtim,
    /// Pistas MIDI: lo que llega por el canal que escucha (InL) sale en vivo
    /// por el canal de la pista (Chan), sin grabar.
    Thru,
}

pub const SHAPE_NAMES: [&str; 3] = ["LIN", "EXP", "LOG"];

pub const PARAMS: usize = 121;

/// Valores de `Param::Mode`.
pub const MODE_PITCH: u8 = 0;
/// Espectral, hecho fuera del hilo de audio: para loops completos.
pub const MODE_COMPLEX: u8 = 1;
/// Por golpes, en tiempo real: baterías y percusión.
pub const MODE_BEAT: u8 = 2;
/// Granular alineado, en tiempo real: voces, bajos, líneas con tono.
pub const MODE_TONE: u8 = 3;
/// Granular de textura, en tiempo real: pads, ambientes, congelar.
pub const MODE_TEXTURE: u8 = 4;
/// Como PTCH (la velocidad mueve el tono), pero la velocidad sigue al tempo:
/// con el proyecto al doble del BPM del sample, suena al doble y una octava arriba.
pub const MODE_TAPE: u8 = 5;
pub const MODE_NAMES: [&str; 6] = ["PTCH", "CPLX", "BEAT", "TONE", "TEXT", "TAPE"];

pub const ALL_PARAMS: [Param; PARAMS] = [
    Param::Smpl,
    Param::Ptch,
    Param::Strt,
    Param::Len,
    Param::Atk,
    Param::Hold,
    Param::Rel,
    Param::Vol,
    Param::Pan,
    Param::Fx1P1,
    Param::Fx1P2,
    Param::Fx1P3,
    Param::Fx1P4,
    Param::Fx1P5,
    Param::Fx1P6,
    Param::Fx1P7,
    Param::Fx1P8,
    Param::Fx1P9,
    Param::Fx1P10,
    Param::Fx1P11,
    Param::Fx1P12,
    Param::Fx2P1,
    Param::Fx2P2,
    Param::Fx2P3,
    Param::Fx2P4,
    Param::Fx2P5,
    Param::Fx2P6,
    Param::Fx2P7,
    Param::Fx2P8,
    Param::Fx2P9,
    Param::Fx2P10,
    Param::Fx2P11,
    Param::Fx2P12,
    Param::Fx3P1,
    Param::Fx3P2,
    Param::Fx3P3,
    Param::Fx3P4,
    Param::Fx3P5,
    Param::Fx3P6,
    Param::Fx3P7,
    Param::Fx3P8,
    Param::Fx3P9,
    Param::Fx3P10,
    Param::Fx3P11,
    Param::Fx3P12,
    Param::Fx4P1,
    Param::Fx4P2,
    Param::Fx4P3,
    Param::Fx4P4,
    Param::Fx4P5,
    Param::Fx4P6,
    Param::Fx4P7,
    Param::Fx4P8,
    Param::Fx4P9,
    Param::Fx4P10,
    Param::Fx4P11,
    Param::Fx4P12,
    Param::Chan,
    Param::Note,
    Param::Vel,
    Param::MLen,
    Param::Cc1N,
    Param::Cc1V,
    Param::Cc2N,
    Param::Cc2V,
    Param::Slic,
    Param::Rate,
    Param::Dir,
    Param::Loop,
    Param::Mode,
    Param::Sus,
    Param::Dec,
    Param::AtkShape,
    Param::DecShape,
    Param::RelShape,
    Param::Not2,
    Param::Not3,
    Param::Not4,
    Param::Tran,
    Param::Leg,
    Param::Bank,
    Param::Prog,
    Param::Sbnk,
    Param::Arp,
    Param::ArpMode,
    Param::ArpSpd,
    Param::ArpRnge,
    Param::ArpNlen,
    Param::ArpLen,
    Param::Key,
    Param::Scal,
    Param::Cond,
    Param::Micr,
    Param::Fine,
    Param::Lfo1Spd,
    Param::Lfo1Dep,
    Param::Lfo1Dest,
    Param::Lfo1Wave,
    Param::Lfo1Mult,
    Param::Lfo1Trig,
    Param::Lfo1Phase,
    Param::Lfo2Spd,
    Param::Lfo2Dep,
    Param::Lfo2Dest,
    Param::Lfo2Wave,
    Param::Lfo2Mult,
    Param::Lfo2Trig,
    Param::Lfo2Phase,
    Param::Lfo3Spd,
    Param::Lfo3Dep,
    Param::Lfo3Dest,
    Param::Lfo3Wave,
    Param::Lfo3Mult,
    Param::Lfo3Trig,
    Param::Lfo3Phase,
    Param::InL,
    Param::InR,
    Param::InMx,
    Param::Rtrg,
    Param::Rtim,
    Param::Thru,
];

pub struct ParamInfo {
    /// Clave estable para el archivo de proyecto.
    pub key: &'static str,
    pub default: u8,
    pub min: u8,
    pub max: u8,
}

const fn info(key: &'static str, default: u8, min: u8, max: u8) -> ParamInfo {
    ParamInfo { key, default, min, max }
}

impl Param {
    pub const fn info(self) -> ParamInfo {
        match self {
            Param::Smpl => info("smpl", 0, 0, (POOL - 1) as u8),
            Param::Ptch => info("ptch", 64, 40, 88),
            Param::Strt => info("strt", 0, 0, 127),
            Param::Len => info("len", LEN_ONE, 0, 127),
            Param::Atk => info("atk", 0, 0, 127),
            Param::Hold => info("hold", 127, 0, 127),
            Param::Rel => info("rel", 127, 0, 127),
            Param::Vol => info("vol", 100, 0, 127),
            Param::Pan => info("pan", 64, 0, 127),
            Param::Fx1P1 => info("fx1_1", 0, 0, 127),
            Param::Fx1P2 => info("fx1_2", 0, 0, 127),
            Param::Fx1P3 => info("fx1_3", 0, 0, 127),
            Param::Fx1P4 => info("fx1_4", 0, 0, 127),
            Param::Fx1P5 => info("fx1_5", 0, 0, 127),
            Param::Fx1P6 => info("fx1_6", 0, 0, 127),
            Param::Fx1P7 => info("fx1_7", 0, 0, 127),
            Param::Fx1P8 => info("fx1_8", 0, 0, 127),
            Param::Fx1P9 => info("fx1_9", 0, 0, 127),
            Param::Fx1P10 => info("fx1_10", 0, 0, 127),
            Param::Fx1P11 => info("fx1_11", 0, 0, 127),
            Param::Fx1P12 => info("fx1_12", 0, 0, 127),
            Param::Fx2P1 => info("fx2_1", 0, 0, 127),
            Param::Fx2P2 => info("fx2_2", 0, 0, 127),
            Param::Fx2P3 => info("fx2_3", 0, 0, 127),
            Param::Fx2P4 => info("fx2_4", 0, 0, 127),
            Param::Fx2P5 => info("fx2_5", 0, 0, 127),
            Param::Fx2P6 => info("fx2_6", 0, 0, 127),
            Param::Fx2P7 => info("fx2_7", 0, 0, 127),
            Param::Fx2P8 => info("fx2_8", 0, 0, 127),
            Param::Fx2P9 => info("fx2_9", 0, 0, 127),
            Param::Fx2P10 => info("fx2_10", 0, 0, 127),
            Param::Fx2P11 => info("fx2_11", 0, 0, 127),
            Param::Fx2P12 => info("fx2_12", 0, 0, 127),
            Param::Fx3P1 => info("fx3_1", 0, 0, 127),
            Param::Fx3P2 => info("fx3_2", 0, 0, 127),
            Param::Fx3P3 => info("fx3_3", 0, 0, 127),
            Param::Fx3P4 => info("fx3_4", 0, 0, 127),
            Param::Fx3P5 => info("fx3_5", 0, 0, 127),
            Param::Fx3P6 => info("fx3_6", 0, 0, 127),
            Param::Fx3P7 => info("fx3_7", 0, 0, 127),
            Param::Fx3P8 => info("fx3_8", 0, 0, 127),
            Param::Fx3P9 => info("fx3_9", 0, 0, 127),
            Param::Fx3P10 => info("fx3_10", 0, 0, 127),
            Param::Fx3P11 => info("fx3_11", 0, 0, 127),
            Param::Fx3P12 => info("fx3_12", 0, 0, 127),
            Param::Fx4P1 => info("fx4_1", 0, 0, 127),
            Param::Fx4P2 => info("fx4_2", 0, 0, 127),
            Param::Fx4P3 => info("fx4_3", 0, 0, 127),
            Param::Fx4P4 => info("fx4_4", 0, 0, 127),
            Param::Fx4P5 => info("fx4_5", 0, 0, 127),
            Param::Fx4P6 => info("fx4_6", 0, 0, 127),
            Param::Fx4P7 => info("fx4_7", 0, 0, 127),
            Param::Fx4P8 => info("fx4_8", 0, 0, 127),
            Param::Fx4P9 => info("fx4_9", 0, 0, 127),
            Param::Fx4P10 => info("fx4_10", 0, 0, 127),
            Param::Fx4P11 => info("fx4_11", 0, 0, 127),
            Param::Fx4P12 => info("fx4_12", 0, 0, 127),
            Param::Chan => info("chan", 0, 0, 16),
            Param::Note => info("note", 60, 0, 127),
            Param::Vel => info("vel", 100, 1, 127),
            Param::MLen => info("mlen", 6, 1, 127),
            Param::Cc1N => info("cc1n", 1, 0, 127),
            Param::Cc1V => info("cc1v", 0, 0, 127),
            Param::Cc2N => info("cc2n", 74, 0, 127),
            Param::Cc2V => info("cc2v", 64, 0, 127),
            Param::Slic => info("slic", 0, 0, MAX_SLICES as u8),
            Param::Rate => info("rate", 128, 0, 128),
            Param::Dir => info("dir", 0, 0, 2),
            Param::Loop => info("loop", LOOP_AUTO, 0, 2),
            Param::Mode => info("mode", 0, 0, 5),
            Param::Sus => info("sus", 0, 0, 127),
            Param::Dec => info("dec", 24, 0, 127),
            Param::AtkShape => info("atk_shape", 0, 0, 2),
            Param::DecShape => info("dec_shape", 0, 0, 2),
            Param::RelShape => info("rel_shape", 0, 0, 2),
            Param::Not2 => info("not2", 64, 0, 127),
            Param::Not3 => info("not3", 64, 0, 127),
            Param::Not4 => info("not4", 64, 0, 127),
            Param::Tran => info("tran", 64, 0, 127),
            Param::Leg => info("leg", 0, 0, 1),
            Param::Bank => info("bank", 0, 0, 128),
            Param::Prog => info("prog", 0, 0, 128),
            Param::Sbnk => info("sbnk", 0, 0, 128),
            Param::Arp => info("arp", 0, 0, 1),
            Param::ArpMode => info("arp_mode", ARP_UP, 0, ARP_MODES.len() as u8 - 1),
            Param::ArpSpd => info("arp_spd", 6, 1, 96),
            Param::ArpRnge => info("arp_rnge", 1, 1, 8),
            Param::ArpNlen => info("arp_nlen", 6, 1, 127),
            Param::ArpLen => info("arp_len", 8, 1, ARP_STEPS as u8),
            Param::Key => info("key", 0, 0, 12),
            Param::Scal => info("scale", 0, 0, SCALES.len() as u8 - 1),
            Param::Cond => info("cond", 0, 0, COND_MAX),
            Param::Micr => info("micro", 64, 64 - MICRO_MAX, 64 + MICRO_MAX),
            Param::Fine => info("fine", 64, 14, 114),
            Param::Lfo1Spd => info("lfo1_spd", 32, 0, 127),
            Param::Lfo1Dep => info("lfo1_dep", 0, 0, 127),
            Param::Lfo1Dest => info("lfo1_dest", 0, 0, LFO_TARGETS),
            Param::Lfo1Wave => info("lfo1_wave", 0, 0, LFO_WAVES.len() as u8 - 1),
            Param::Lfo1Mult => info("lfo1_mult", 0, 0, LFO_MULTS.len() as u8 - 1),
            Param::Lfo1Trig => info("lfo1_trig", 0, 0, LFO_TRIGS.len() as u8 - 1),
            Param::Lfo1Phase => info("lfo1_phase", 0, 0, 127),
            Param::Lfo2Spd => info("lfo2_spd", 32, 0, 127),
            Param::Lfo2Dep => info("lfo2_dep", 0, 0, 127),
            Param::Lfo2Dest => info("lfo2_dest", 0, 0, LFO_TARGETS),
            Param::Lfo2Wave => info("lfo2_wave", 0, 0, LFO_WAVES.len() as u8 - 1),
            Param::Lfo2Mult => info("lfo2_mult", 0, 0, LFO_MULTS.len() as u8 - 1),
            Param::Lfo2Trig => info("lfo2_trig", 0, 0, LFO_TRIGS.len() as u8 - 1),
            Param::Lfo2Phase => info("lfo2_phase", 0, 0, 127),
            Param::Lfo3Spd => info("lfo3_spd", 32, 0, 127),
            Param::Lfo3Dep => info("lfo3_dep", 0, 0, 127),
            Param::Lfo3Dest => info("lfo3_dest", 0, 0, LFO_TARGETS),
            Param::Lfo3Wave => info("lfo3_wave", 0, 0, LFO_WAVES.len() as u8 - 1),
            Param::Lfo3Mult => info("lfo3_mult", 0, 0, LFO_MULTS.len() as u8 - 1),
            Param::Lfo3Trig => info("lfo3_trig", 0, 0, LFO_TRIGS.len() as u8 - 1),
            Param::Lfo3Phase => info("lfo3_phase", 0, 0, 127),
            Param::InL => info("in_l", 0, 0, MAX_INPUTS),
            Param::InR => info("in_r", 0, 0, MAX_INPUTS),
            Param::InMx => info("in_mix", 64, 0, 127),
            Param::Rtrg => info("rtrg", 0, 0, 127),
            Param::Rtim => info("rtim", 15, 0, 127),
            Param::Thru => info("thru", 1, 0, 1),
        }
    }

    /// Nombre corto para la pantalla. Los de los slots FX los da el plugin
    /// (ver `fx::FxCatalog`); acá queda un genérico.
    pub fn label(self) -> &'static str {
        match self {
            Param::Smpl => "SMPL",
            Param::Ptch => "PTCH",
            Param::Strt => "STRT",
            Param::Len => "LEN",
            Param::Atk => "ATK",
            Param::Hold => "HOLD",
            Param::Rel => "REL",
            Param::Vol => "VOL",
            Param::Pan => "PAN",
            Param::Chan => "CHAN",
            Param::Note => "NOTE",
            Param::Vel => "VEL",
            Param::MLen => "LEN",
            Param::Cc1N => "CC1#",
            Param::Cc1V => "CC1",
            Param::Cc2N => "CC2#",
            Param::Cc2V => "CC2",
            Param::Slic => "SLIC",
            Param::Rate => "RATE",
            Param::Dir => "DIR",
            Param::Loop => "LOOP",
            Param::Mode => "MODE",
            Param::Sus => "SUS",
            Param::Dec => "DEC",
            Param::AtkShape => "A.SH",
            Param::DecShape => "D.SH",
            Param::RelShape => "R.SH",
            Param::Not2 => "NOT2",
            Param::Not3 => "NOT3",
            Param::Not4 => "NOT4",
            Param::Tran => "TRAN",
            Param::Leg => "LEG",
            Param::Bank => "BANK",
            Param::Prog => "PROG",
            Param::Sbnk => "SBNK",
            Param::Arp => "ARP",
            Param::ArpMode => "MODE",
            Param::ArpSpd => "SPD",
            Param::ArpRnge => "RNGE",
            Param::ArpNlen => "NLEN",
            Param::ArpLen => "LEN",
            Param::Key => "KEY",
            Param::Scal => "SCALE",
            Param::Cond => "COND",
            Param::Micr => "MICRO",
            Param::Fine => "FINE",
            Param::Lfo1Spd => "SPD",
            Param::Lfo1Dep => "DEP",
            Param::Lfo1Dest => "DST",
            Param::Lfo1Wave => "WAV",
            Param::Lfo1Mult => "MUL",
            Param::Lfo1Trig => "TRG",
            Param::Lfo1Phase => "PHS",
            Param::Lfo2Spd => "SPD",
            Param::Lfo2Dep => "DEP",
            Param::Lfo2Dest => "DST",
            Param::Lfo2Wave => "WAV",
            Param::Lfo2Mult => "MUL",
            Param::Lfo2Trig => "TRG",
            Param::Lfo2Phase => "PHS",
            Param::Lfo3Spd => "SPD",
            Param::Lfo3Dep => "DEP",
            Param::Lfo3Dest => "DST",
            Param::Lfo3Wave => "WAV",
            Param::Lfo3Mult => "MUL",
            Param::Lfo3Trig => "TRG",
            Param::Lfo3Phase => "PHS",
            Param::InL => "INL",
            Param::InR => "INR",
            Param::InMx => "INP",
            Param::Rtrg => "RTRG",
            Param::Rtim => "RTIM",
            Param::Thru => "THRU",
            _ => "P",
        }
    }

    /// Slot FX y número de parámetro dentro del plugin.
    pub fn fx_slot(self) -> Option<(usize, usize)> {
        let i = self as usize;
        let base = Param::Fx1P1 as usize;
        (base..base + FX_SLOTS * FX_PARAMS).contains(&i).then(|| ((i - base) / FX_PARAMS, (i - base) % FX_PARAMS))
    }

    pub fn fx(slot: usize, n: usize) -> Param {
        ALL_PARAMS[Param::Fx1P1 as usize + slot * FX_PARAMS + n]
    }

    /// El valor `field` (`LFO_SPD`…) del LFO `n` (0..3).
    pub fn lfo(n: usize, field: usize) -> Param {
        ALL_PARAMS[Param::Lfo1Spd as usize + n * LFO_FIELDS + field]
    }

    /// (LFO, valor) si el parámetro es de un LFO.
    pub fn lfo_field(self) -> Option<(usize, usize)> {
        let i = (self as usize).checked_sub(Param::Lfo1Spd as usize)?;
        (i < LFOS * LFO_FIELDS).then_some((i / LFO_FIELDS, i % LFO_FIELDS))
    }

    pub fn from_key(key: &str) -> Option<Param> {
        ALL_PARAMS.into_iter().find(|p| p.info().key == key)
    }

    pub fn clamp(self, v: i32) -> u8 {
        let i = self.info();
        v.clamp(i.min as i32, i.max as i32) as u8
    }
}

pub type Page = (&'static str, &'static [Param]);

/// LFOs por pista, como en el Octatrack, y los valores de cada uno.
pub const LFOS: usize = 3;
pub const LFO_FIELDS: usize = 7;
pub const LFO_SPD: usize = 0;
pub const LFO_DEP: usize = 1;
pub const LFO_DEST: usize = 2;
pub const LFO_WAVE: usize = 3;
pub const LFO_MULT: usize = 4;
pub const LFO_TRIG: usize = 5;
/// Dónde arranca la onda dentro de su vuelta: 0..127 = 0..360°.
pub const LFO_PHASE: usize = 6;
/// En qué orden se recorren los valores de un LFO en la pantalla.
pub const LFO_ORDER: [usize; LFO_FIELDS] = [LFO_SPD, LFO_DEP, LFO_PHASE, LFO_DEST, LFO_WAVE, LFO_MULT, LFO_TRIG];
/// Ondas: las once básicas (seis y sus invertidas) y las ocho dibujadas,
/// una por pista (`PartTrack::design`).
pub const LFO_WAVES: [&str; 19] = ["TRI", "SAW", "SQR", "EXP", "RMP", "RND", "ITRI", "ISAW", "ISQR", "IEXP", "IRMP", "T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8"];
pub const LFO_DESIGN: u8 = 11;
/// Por cuánto se multiplica SPD. Un LFO da SPD × MULT / 128 vueltas por
/// compás: SPD 32 con ×4 es una vuelta por compás.
pub const LFO_MULTS: [u16; 7] = [1, 2, 4, 8, 16, 32, 64];
/// Qué hace el LFO con los trigs: libre; vuelve a empezar; queda fijo en el
/// valor que tenía; da una vuelta (o media) y para; y lo mismo pero con el
/// arranque del pattern en vez de con el trig.
pub const LFO_TRIGS: [&str; 8] = ["FREE", "TRIG", "HOLD", "ONE", "HALF", "S.TRG", "S.ONE", "S.HLF"];
pub const LFO_FREE: u8 = 0;
pub const LFO_RETRIG: u8 = 1;
pub const LFO_HOLD: u8 = 2;
pub const LFO_ONE: u8 = 3;
pub const LFO_HALF: u8 = 4;
pub const LFO_SYNC_TRIG: u8 = 5;
pub const LFO_SYNC_ONE: u8 = 6;
pub const LFO_SYNC_HALF: u8 = 7;
/// Pasos de una onda dibujada.
pub const LFO_STEPS: usize = 16;

const AUDIO_TARGETS: [Param; 12] = [Param::Ptch, Param::Fine, Param::Strt, Param::Len, Param::Rate, Param::Atk, Param::Hold, Param::Dec, Param::Sus, Param::Rel, Param::Vol, Param::Pan];
const MIDI_TARGETS: [Param; 12] = [Param::Note, Param::Vel, Param::MLen, Param::Not2, Param::Not3, Param::Not4, Param::Tran, Param::Cc1V, Param::Cc2V, Param::ArpSpd, Param::ArpRnge, Param::ArpNlen];
/// Velocidad y profundidad de los LFO 1 y 2: los puede mover un LFO de
/// número más alto.
const LFO_TO_LFO: [Param; 4] = [Param::Lfo1Spd, Param::Lfo1Dep, Param::Lfo2Spd, Param::Lfo2Dep];
/// El destino más alto que se puede elegir (en una pista de audio).
pub const LFO_TARGETS: u8 = (AUDIO_TARGETS.len() + FX_SLOTS * FX_LFO + LFO_TO_LFO.len()) as u8;
/// Cuántos parámetros de cada efecto puede mover un LFO: los primeros. El
/// número no sigue a `FX_PARAMS` porque los destinos se guardan numerados.
const FX_LFO: usize = 8;

/// A qué parámetro de la pista apunta el destino `v` de un LFO (0 = nada).
pub fn lfo_target(track: usize, v: u8) -> Option<Param> {
    let i = (v as usize).checked_sub(1)?;
    if is_midi(track) {
        return MIDI_TARGETS.get(i).or_else(|| LFO_TO_LFO.get(i - MIDI_TARGETS.len())).copied();
    }
    let fx = FX_SLOTS * FX_LFO;
    match i.checked_sub(AUDIO_TARGETS.len()) {
        None => Some(AUDIO_TARGETS[i]),
        Some(k) if k < fx => Some(Param::fx(k / FX_LFO, k % FX_LFO)),
        Some(k) => LFO_TO_LFO.get(k - fx).copied(),
    }
}

/// El destino que apunta al parámetro `p` en esa pista (0 si no se puede).
pub fn lfo_dest(track: usize, p: Param) -> u8 {
    (1..=LFO_TARGETS).find(|&v| lfo_target(track, v) == Some(p)).unwrap_or(0)
}

/// Corre la fase `ph` (0..1) lo que dice el valor PHS de un LFO.
pub fn lfo_shift(ph: f32, phase: u8) -> f32 {
    if phase == 0 { ph } else { (ph + phase as f32 / 128.0).fract() }
}

/// Valor de la onda `wave` en la fase `phase` (0..1), de -1 a 1. `rnd` es
/// el número al azar de esta vuelta; las dibujadas salen de las pistas de
/// la misma clase (audio o MIDI) de `part`.
pub fn lfo_shape(part: &Part, midi: bool, wave: u8, phase: f32, rnd: f32) -> f32 {
    let ph = phase.clamp(0.0, 1.0);
    let basic = |w: u8| match w {
        0 if ph < 0.25 => 4.0 * ph,
        0 if ph < 0.75 => 2.0 - 4.0 * ph,
        0 => 4.0 * ph - 4.0,
        1 => 1.0 - 2.0 * ph,
        2 if ph < 0.5 => 1.0,
        2 => -1.0,
        3 => (1.0 - ph) * (1.0 - ph),
        4 => ph,
        _ => rnd,
    };
    match wave {
        0..=5 => basic(wave),
        6..=10 => -basic(wave - 6),
        _ => {
            let owner = (wave - LFO_DESIGN) as usize % TRACKS + if midi { TRACKS } else { 0 };
            let t = &part.tracks[owner];
            let at = (ph * LFO_STEPS as f32).min(LFO_STEPS as f32 - 0.001);
            let step = at as usize;
            let here = t.design[step] as f32 / 127.0;
            if t.design_interp >> step & 1 == 0 {
                return here;
            }
            let next = t.design[(step + 1) % LFO_STEPS] as f32 / 127.0;
            here + (next - here) * at.fract()
        }
    }
}

/// Microtiming máximo, en 24avos de paso para cada lado.
pub const MICRO_MAX: u8 = 23;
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

/// Páginas de parámetros de las pistas de audio. La de FX lleva los de toda
/// la cadena; se ven los del efecto elegido.
/// Lo que es de cada trig: con un paso sostenido es su condición y su
/// microtiming; sin él, lo que valen los trigs de la pista que no dicen nada.
pub const TRIG_PAGE: Page = ("TRIG", &[Param::Cond, Param::Micr]);

const LFO_PAGE: Page = ("LFO", &[Param::Lfo1Spd, Param::Lfo1Dep, Param::Lfo1Phase, Param::Lfo1Dest, Param::Lfo1Wave, Param::Lfo1Mult, Param::Lfo1Trig, Param::Lfo2Spd, Param::Lfo2Dep, Param::Lfo2Phase, Param::Lfo2Dest, Param::Lfo2Wave, Param::Lfo2Mult, Param::Lfo2Trig, Param::Lfo3Spd, Param::Lfo3Dep, Param::Lfo3Phase, Param::Lfo3Dest, Param::Lfo3Wave, Param::Lfo3Mult, Param::Lfo3Trig]);

pub const AUDIO_PAGES: [Page; 5] = [
    ("SRC", &[Param::Slic, Param::Ptch, Param::Fine, Param::Strt, Param::Len, Param::Rate, Param::Mode, Param::Dir, Param::Loop, Param::Rtrg, Param::Rtim]),
    ("AMP", &[Param::Atk, Param::Hold, Param::Dec, Param::Sus, Param::Rel, Param::Vol, Param::Pan, Param::InMx]),
    (
        "FX",
        &[Param::Fx1P1, Param::Fx1P2, Param::Fx1P3, Param::Fx1P4, Param::Fx1P5, Param::Fx1P6, Param::Fx1P7, Param::Fx1P8, Param::Fx1P9, Param::Fx1P10, Param::Fx1P11, Param::Fx1P12, Param::Fx2P1, Param::Fx2P2, Param::Fx2P3, Param::Fx2P4, Param::Fx2P5, Param::Fx2P6, Param::Fx2P7, Param::Fx2P8, Param::Fx2P9, Param::Fx2P10, Param::Fx2P11, Param::Fx2P12, Param::Fx3P1, Param::Fx3P2, Param::Fx3P3, Param::Fx3P4, Param::Fx3P5, Param::Fx3P6, Param::Fx3P7, Param::Fx3P8, Param::Fx3P9, Param::Fx3P10, Param::Fx3P11, Param::Fx3P12, Param::Fx4P1, Param::Fx4P2, Param::Fx4P3, Param::Fx4P4, Param::Fx4P5, Param::Fx4P6, Param::Fx4P7, Param::Fx4P8, Param::Fx4P9, Param::Fx4P10, Param::Fx4P11, Param::Fx4P12],
    ),
    LFO_PAGE,
    TRIG_PAGE,
];

/// Páginas de las pistas MIDI, como en el OT: la nota y su acorde, el
/// arpegiador (su secuencia se edita aparte: ver `PartTrack::arp`), los CC y
/// adónde va todo (canal, banco y programa).
pub const MIDI_PAGES: [Page; 6] = [
    ("NOTE", &[Param::Note, Param::Vel, Param::MLen, Param::Not2, Param::Not3, Param::Not4, Param::Tran, Param::Leg]),
    ("ARP", &[Param::Arp, Param::ArpMode, Param::ArpSpd, Param::ArpRnge, Param::ArpNlen, Param::ArpLen, Param::Key, Param::Scal]),
    ("CC", &[Param::Cc1N, Param::Cc1V, Param::Cc2N, Param::Cc2V]),
    ("CHAN", &[Param::Chan, Param::Bank, Param::Prog, Param::Sbnk]),
    LFO_PAGE,
    TRIG_PAGE,
];
/// Cuál de ellas es la del arpegiador.
pub const ARP_PAGE: usize = 1;

/// Notas que puede tener el acorde de un trig MIDI.
pub const CHORD: usize = 4;
/// LEN de una nota MIDI que no se corta sola: dura hasta el trig siguiente.
pub const LEN_INF: u8 = 127;
/// Pasos de la secuencia del arpegiador y cuánto puede correr cada uno la
/// nota, en semitonos.
pub const ARP_STEPS: usize = 16;
pub const ARP_OFFSET: i8 = 24;

/// Orden en que el arpegiador recorre las notas del acorde.
pub const ARP_MODES: [&str; 6] = ["TRUE", "UP", "DOWN", "CYCL", "SHFL", "RND"];
/// Como se cargaron.
pub const ARP_TRUE: u8 = 0;
pub const ARP_UP: u8 = 1;
pub const ARP_DOWN: u8 = 2;
/// Sube y baja.
pub const ARP_CYCLE: u8 = 3;
/// Al azar, sin repetir hasta haberlas tocado todas.
pub const ARP_SHUFFLE: u8 = 4;
pub const ARP_RANDOM: u8 = 5;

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

/// La nota que sale por MIDI: transpuesta y llevada a la escala. `None` si
/// se va del rango.
#[inline]
pub fn sounding(note: i32, tran: u8, key: u8, scale: u8) -> Option<u8> {
    let n = quantize(note + tran as i32 - 64, key, scale);
    (0..=127).contains(&n).then_some(n as u8)
}

/// Notas del acorde de una pista MIDI, en el orden en que se cargaron: NOTE
/// y las de NOT2..NOT4 que estén puestas, entren en el rango MIDI y no
/// repitan otra. Devuelve cuántas son.
pub fn chord(v: impl Fn(Param) -> u8) -> ([u8; CHORD], usize) {
    let root = v(Param::Note) as i32;
    let mut notes = [root as u8; CHORD];
    let mut count = 1;
    for p in [Param::Not2, Param::Not3, Param::Not4] {
        let (offset, note) = (v(p), root + v(p) as i32 - 64);
        if offset != 64 && (0..=127).contains(&note) && !notes[..count].contains(&(note as u8)) {
            notes[count] = note as u8;
            count += 1;
        }
    }
    (notes, count)
}

pub fn is_midi(track: usize) -> bool {
    track >= TRACKS
}

pub fn pages(track: usize) -> &'static [Page] {
    if is_midi(track) { &MIDI_PAGES } else { &AUDIO_PAGES }
}

/// Efectos que puede tener en cadena una pista.
pub const FX_SLOTS: usize = 4;
/// Parámetros por slot de efectos (una página de perillas).
pub const FX_PARAMS: usize = 12;
/// Slot de efectos vacío.
pub const NO_FX: u16 = u16::MAX;

/// Plugin y valores iniciales de cada slot FX en una pista nueva (salen del
/// registro de plugins: ver `fx::FxCatalog::defaults`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FxDefaults {
    pub slots: [(u16, [u8; FX_PARAMS]); FX_SLOTS],
}

impl FxDefaults {
    pub const NONE: Self = Self { slots: [(NO_FX, [0; FX_PARAMS]); FX_SLOTS] };
}

pub type Locks = [u8; PARAMS];
pub const EMPTY_LOCKS: Locks = [NO_LOCK; PARAMS];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trig {
    pub on: bool,
    pub locks: Locks,
}

impl Default for Trig {
    fn default() -> Self {
        Self { on: false, locks: EMPTY_LOCKS }
    }
}

impl Trig {
    pub fn has_locks(&self) -> bool {
        self.locks.iter().any(|&v| v != NO_LOCK)
    }
}

/// Velocidades de una pista: nombre y cuántos ticks dura un paso (24 ticks
/// por negra, así 1x = semicorcheas).
pub const SPEEDS: [(&str, u8); 7] = [("1/8", 48), ("1/4", 24), ("1/2", 12), ("3/4", 8), ("1x", 6), ("3/2", 4), ("2x", 3)];
pub const DEFAULT_SPEED: u8 = 4;
pub const TICKS_PER_BEAT: f64 = 24.0;

/// Cuándo se pasa al pattern en cola.
pub const CHANGES: [&str; 5] = ["end", "bar", "beat", "now", "jump"];
pub const CHANGE_END: u8 = 0;
pub const CHANGE_BAR: u8 = 1;
pub const CHANGE_BEAT: u8 = 2;
pub const CHANGE_NOW: u8 = 3;
/// En el tiempo, como BEAT, pero el secuenciador sigue por donde venía
/// (diga lo que diga START); si el pattern nuevo no llega hasta ese paso,
/// arranca desde el principio.
pub const CHANGE_JUMP: u8 = 4;
/// Desde dónde arranca el pattern siguiente.
pub const STARTS: [&str; 2] = ["first", "keep"];
pub const START_FIRST: u8 = 0;
pub const START_KEEP: u8 = 1;

/// Los pasos de una pista en un pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackSeq {
    /// Largo y velocidad propios (valen en el modo "por pista").
    pub length: u16,
    pub speed: u8,
    /// Siempre `STEPS` elementos.
    pub trigs: Box<[Trig]>,
}

impl Default for TrackSeq {
    fn default() -> Self {
        Self { length: DEFAULT_LENGTH as u16, speed: DEFAULT_SPEED, trigs: vec![Trig::default(); STEPS].into_boxed_slice() }
    }
}

/// Un pattern pesa ~250 KB: vive siempre en un `Box`.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    /// Part del banco (0..4).
    pub part: u8,
    /// Largo maestro, en pasos a la velocidad del pattern: ahí el pattern
    /// vuelve a empezar (y ahí cambia, con la regla "fin del pattern").
    /// En el modo por pista, 0 = automático: lo que dura la pista más larga.
    pub length: u16,
    pub speed: u8,
    /// Cada pista con su largo y velocidad (si no, todas usan los del pattern).
    pub per_track: bool,
    /// Regla para pasar al pattern en cola (`CHANGE_*`) y desde dónde arranca
    /// el que sigue (`START_*`).
    pub change: u8,
    pub start: u8,
    /// Cuánto espera RETRIG para volver a empezar el pattern (`QUANT_*`, como
    /// el QUANT de los slices): FREE = en el próximo tick.
    pub retrig_quant: u8,
    pub tracks: [TrackSeq; ALL_TRACKS],
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            part: 0,
            length: 0,
            speed: DEFAULT_SPEED,
            per_track: true,
            change: CHANGE_END,
            start: START_FIRST,
            retrig_quant: QUANT_DIRECT,
            tracks: Default::default(),
        }
    }
}

impl Pattern {
    pub fn is_empty(&self) -> bool {
        self.tracks.iter().all(|t| t.trigs.iter().all(|t| !t.on))
    }

    /// Largo efectivo de una pista, en pasos.
    #[inline]
    pub fn track_len(&self, track: usize) -> usize {
        let len = if self.per_track { self.tracks[track].length } else { self.length };
        (len as usize).clamp(1, STEPS)
    }

    /// Ticks que dura un paso de la pista.
    #[inline]
    pub fn track_ticks(&self, track: usize) -> u32 {
        let speed = if self.per_track { self.tracks[track].speed } else { self.speed };
        SPEEDS[(speed as usize).min(SPEEDS.len() - 1)].1 as u32
    }

    /// Largo maestro en ticks.
    #[inline]
    pub fn master_ticks(&self) -> u32 {
        if self.per_track && self.length == 0 {
            return (0..ALL_TRACKS).map(|t| self.track_len(t) as u32 * self.track_ticks(t)).max().unwrap_or(96);
        }
        (self.length as u32).clamp(1, STEPS as u32) * SPEEDS[(self.speed as usize).min(SPEEDS.len() - 1)].1 as u32
    }

    /// Páginas que ocupa una pista.
    pub fn track_pages(&self, track: usize) -> usize {
        self.track_len(track).div_ceil(PAGE)
    }
}

/// Slices de un sample, como fracciones 0..1 de su largo (inicio, fin), y
/// dónde empieza el loop de cada uno, como fracción del sample (negativo =
/// no tiene; va hasta el fin del slice).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliceTable {
    pub count: u8,
    pub slices: [(f32, f32); MAX_SLICES],
    pub loops: [f32; MAX_SLICES],
    /// Sin slices: dónde empieza el loop del sample entero (negativo = no tiene).
    pub whole: f32,
}

impl Default for SliceTable {
    fn default() -> Self {
        Self { count: 0, slices: [(0.0, 1.0); MAX_SLICES], loops: [-1.0; MAX_SLICES], whole: -1.0 }
    }
}

/// LEN de una pista de audio con este valor es un slice entero: por debajo
/// es una fracción del slice (en 64avos); por encima, un slice más por paso.
pub const LEN_ONE: u8 = 64;

/// Lo que dice LEN: cuántos slices seguidos suenan (1 o más) y qué fracción
/// del primero (1 = entero; menos sólo con uno).
pub fn len_slices(v: u8) -> (usize, f32) {
    if v >= LEN_ONE { ((v - LEN_ONE) as usize + 1, 1.0) } else { (1, v as f32 / LEN_ONE as f32) }
}

/// LEN como se lee: «1», «2»… slices, o la fracción del slice («1/2», «3/64»).
pub fn len_label(v: u8) -> String {
    match v {
        0 => "0".into(),
        v if v >= LEN_ONE => len_slices(v).0.to_string(),
        v => {
            let shift = v.trailing_zeros();
            format!("{}/{}", v >> shift, LEN_ONE >> shift)
        }
    }
}

/// El LEN de un proyecto de antes (0..127, la fracción del slice) en el de
/// ahora: 127 era el slice entero.
pub fn len_from_fraction(old: u8) -> u8 {
    ((old.min(127) as u32 * LEN_ONE as u32 * 2 + 127) / 254) as u8
}

/// LOOP. `AUTO`: da vueltas sólo el slice que tiene su punto de loop, desde
/// ahí. `ON`: da vueltas siempre; desde el punto de loop del slice, si lo
/// tiene, y si no el tramo entero. `OFF`: nunca.
pub const LOOP_AUTO: u8 = 0;
pub const LOOP_ON: u8 = 1;
pub const LOOP_OFF: u8 = 2;
pub const LOOP_NAMES: [&str; 3] = ["AUTO", "ON", "OFF"];

/// Por dónde pasa la voz de una pista de audio, en fracciones del sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// El tramo: hacia adelante arranca en `start` y llega hasta `end`;
    /// hacia atrás, al revés.
    pub start: f32,
    pub end: f32,
    /// Si se queda dando vueltas, en qué pedazo (desde que llega a un borde).
    pub lap: Option<(f32, f32)>,
}

/// El tramo que suena: el slice `slic` (1.., o 0 = el sample entero) de la
/// tabla, desde su STRT, lo que diga LEN (una fracción del slice o varios
/// slices seguidos) y con el loop que diga LOOP. `backward` = la voz lo
/// recorre del final al principio. Con `from`, arranca en ese punto del
/// slice (y un LEN menor que 1 mide lo que queda).
///
/// Varios slices suenan de corrido, del inicio del primero al fin del
/// último, y la voz se queda dando vueltas en el último al que llega
/// (hacia atrás, el primero) si tiene punto de loop; si no, termina ahí.
/// Hacia atrás, el slice elegido es donde arranca: LEN suma los que tiene
/// antes, que es para donde va.
pub fn span_of(table: Option<&SliceTable>, slic: u8, strt: u8, len: u8, looping: u8, backward: bool, from: Option<f32>) -> Span {
    const WHOLE: [(f32, f32); 1] = [(0.0, 1.0)];
    // El sample entero lleva su propio punto de loop.
    let whole = [table.map_or(-1.0, |t| t.whole)];
    let (count, frac) = len_slices(len);
    // Los slices que recorre; sin slices (o sin elegir uno), el sample entero.
    let (run, loops): (&[(f32, f32)], &[f32]) = match table.filter(|t| slic >= 1 && slic <= t.count) {
        Some(t) => {
            let chosen = slic as usize - 1;
            let (first, last) = if backward { ((chosen + 1).saturating_sub(count), chosen + 1) } else { (chosen, (chosen + count).min(t.count as usize)) };
            (&t.slices[first..last], &t.loops[first..last])
        }
        None => (&WHOLE, &whole),
    };
    let (a, b) = (run[0].0, run[0].1.max(run[0].0));
    let start = match from {
        // Hacia atrás el punto cae en el slice elegido, el último del tramo.
        Some(at) if backward => at.clamp(a, run[run.len() - 1].1.max(a)),
        Some(at) => at.clamp(a, b),
        None => a + (b - a) * strt as f32 / 128.0,
    };
    // Sin punto de loop a la vista: con LOOP ON da vueltas el tramo entero.
    let plain = |start: f32, end: f32| Span { start, end, lap: (looping == LOOP_ON).then_some((start, end)) };
    // Menos de un slice: una parte, medida desde donde arranca. No llega al
    // final del slice, así que su punto de loop no cuenta.
    if frac < 1.0 {
        let room = if from.is_some() { b - start } else { b - a };
        return plain(start, (start + room * frac).min(b));
    }
    let end = run.iter().map(|s| s.1).fold(b, f32::max);
    if looping == LOOP_OFF {
        return plain(start, end);
    }
    // Da vueltas en el último slice al que llega (hacia atrás, el primero
    // del tramo), si tiene punto de loop; los anteriores pasan de largo.
    let i = if backward { 0 } else { run.len() - 1 };
    let lap = (loops[i] >= run[i].0 && loops[i] < run[i].1).then_some((loops[i], run[i].1));
    match lap {
        // Hacia atrás baja desde el final hasta el punto de loop y se queda ahí.
        Some(lap) if backward => Span { start: lap.0, end: end.max(lap.1), lap: Some(lap) },
        Some(lap) if lap.1 > start => Span { start, end: end.max(lap.1), lap: Some(lap) },
        _ => plain(start, end),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartTrack {
    pub params: [u8; PARAMS],
    /// Plugin de cada slot FX (índice del registro de la sesión, o `NO_FX`).
    pub fx: [u16; FX_SLOTS],
    /// Los efectos apagados de la cadena (un bit por slot): el sonido pasa
    /// de largo, sin perder el efecto ni sus perillas.
    pub fx_off: u8,
    /// Secuencia del arpegiador (pistas MIDI): cuántos semitonos corre la
    /// nota cada paso, y los pasos apagados (un bit por paso: ahí calla).
    pub arp: [i8; ARP_STEPS],
    pub arp_off: u16,
    /// La onda dibujada de la pista (T1..T8 para los LFO): el valor de cada
    /// paso, y los pasos que van en rampa hacia el siguiente.
    pub design: [i8; LFO_STEPS],
    pub design_interp: u16,
}

impl PartTrack {
    pub fn new(track: usize, d: &FxDefaults) -> Self {
        let mut params = ALL_PARAMS.map(|p| p.info().default);
        if is_midi(track) {
            // M1..M8 salen por los canales 1..8.
            params[Param::Chan as usize] = (track - TRACKS + 1) as u8;
        } else {
            params[Param::Smpl as usize] = NO_SAMPLE;
        }
        let mut fx = [NO_FX; FX_SLOTS];
        if !is_midi(track) {
            for (slot, (plugin, values)) in d.slots.iter().enumerate() {
                fx[slot] = *plugin;
                for (n, v) in values.iter().enumerate() {
                    params[Param::fx(slot, n) as usize] = *v;
                }
            }
        }
        Self { params, fx, fx_off: 0, arp: [0; ARP_STEPS], arp_off: 0, design: [0; LFO_STEPS], design_interp: 0 }
    }
}

/// Una scene guarda valores destino por pista y parámetro (`NO_LOCK` = no toca).
pub type Scene = [Locks; ALL_TRACKS];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub tracks: [PartTrack; ALL_TRACKS],
    pub scenes: [Scene; SCENES],
    pub scene_a: u8,
    pub scene_b: u8,
    /// Forma del crossfade entre A y B (índice de `XFADE_CURVES`).
    pub xfade_curve: u8,
}

impl Default for Part {
    fn default() -> Self {
        Self::new(&FxDefaults::NONE)
    }
}

impl Part {
    pub fn new(d: &FxDefaults) -> Self {
        Self {
            tracks: std::array::from_fn(|t| PartTrack::new(t, d)),
            scenes: [[EMPTY_LOCKS; ALL_TRACKS]; SCENES],
            scene_a: 0,
            scene_b: 1,
            xfade_curve: 0,
        }
    }
}

/// Las formas del crossfade, de A (0) a B (127): cuánto de B hay en cada punto.
pub const XFADE_CURVES: [&str; 6] = ["LINEAR", "SMOOTH", "LOG", "EXP", "SHARP", "CUT"];

/// Cuánto de B (0..=1) hay con el crossfader en `x` (0..=127) y la forma `curve`.
pub fn crossfade_weight(curve: u8, x: u8) -> f32 {
    let t = x.min(127) as f32 / 127.0;
    match curve {
        // Lo que hay en el medio de A y B, sin más.
        0 => t,
        // Suave en los extremos y rápido en el medio.
        1 => t * t * (3.0 - 2.0 * t),
        // Sale rápido de A y llega lento a B.
        2 => (1.0 + 9.0 * t).ln() / 10f32.ln(),
        // Sale lento de A y llega rápido a B.
        3 => (10f32.powf(t) - 1.0) / 9.0,
        // Casi un corte en el medio, como un crossfader de DJ.
        4 => ((t - 0.5) * 8.0 + 0.5).clamp(0.0, 1.0),
        // Un interruptor: A hasta la mitad, B desde ahí.
        _ => {
            if x >= 64 {
                1.0
            } else {
                0.0
            }
        }
    }
}

/// Valor efectivo de un parámetro: lock del trig, si no el de la part, y luego
/// el crossfader entre las scenes A y B (lado sin lock = valor base).
#[inline]
pub fn resolve(part: &Part, track: usize, trig_locks: &Locks, xfade: u8, p: Param) -> u8 {
    let i = p as usize;
    let base = match trig_locks[i] {
        NO_LOCK => part.tracks[track].params[i],
        v => v,
    };
    // Sample, canal, números de CC, programa y lo que es una opción o una
    // llave no se interpolan.
    if matches!(
        p,
        Param::Smpl | Param::Slic | Param::Chan | Param::Cc1N | Param::Cc2N | Param::Bank | Param::Prog | Param::Sbnk
            | Param::Leg | Param::Arp | Param::ArpMode | Param::Key | Param::Scal | Param::Cond | Param::Micr
    ) || p.lfo_field().is_some_and(|(_, field)| field >= LFO_DEST && field != LFO_PHASE)
    {
        return base;
    }
    let pick = |scene: u8| match part.scenes[scene as usize][track][i] {
        NO_LOCK => base,
        v => v,
    };
    let (a, b) = (pick(part.scene_a) as i32, pick(part.scene_b) as i32);
    if part.xfade_curve == 0 {
        return (a + (b - a) * xfade as i32 / 127) as u8;
    }
    (a as f32 + (b - a) as f32 * crossfade_weight(part.xfade_curve, xfade)).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cuatro slices iguales; el segundo con loop desde su mitad.
    fn four() -> SliceTable {
        let mut t = SliceTable { count: 4, ..Default::default() };
        for (i, s) in t.slices.iter_mut().take(4).enumerate() {
            *s = (i as f32 * 0.25, (i + 1) as f32 * 0.25);
        }
        t.loops[1] = 0.375;
        t
    }

    #[test]
    fn len_reads_as_slices_or_as_a_fraction_of_one() {
        assert_eq!(Param::Len.info().default, LEN_ONE);
        assert_eq!((len_slices(64), len_slices(65), len_slices(127)), ((1, 1.0), (2, 1.0), (64, 1.0)));
        assert_eq!((len_slices(32), len_slices(0)), ((1, 0.5), (1, 0.0)));
        let label = |v| len_label(v);
        assert_eq!((label(0), label(64), label(66), label(127)), ("0".into(), "1".into(), "3".into(), "64".into()));
        assert_eq!((label(32), label(16), label(48), label(1), label(63)), ("1/2".into(), "1/4".into(), "3/4".into(), "1/64".into(), "63/64".into()));
        // Lo que venía de un proyecto de antes: 127 era el slice entero.
        assert_eq!((len_from_fraction(127), len_from_fraction(0), len_from_fraction(64), len_from_fraction(126), len_from_fraction(1)), (64, 0, 32, 63, 1));
    }

    #[test]
    fn a_slice_plays_to_its_end_and_len_adds_the_ones_that_follow() {
        let t = four();
        let plan = |slic, len, looping, backward| span_of(Some(&t), slic, 0, len, looping, backward, None);
        // Un slice sin loop: suena y termina.
        assert_eq!(plan(1, 64, LOOP_AUTO, false), Span { start: 0.0, end: 0.25, lap: None });
        assert_eq!(plan(3, 64, LOOP_AUTO, false), Span { start: 0.5, end: 0.75, lap: None });
        // LEN 2 desde el 3: el 3 y el 4. Más de los que quedan: hasta el último.
        assert_eq!(plan(3, 65, LOOP_AUTO, false), Span { start: 0.5, end: 1.0, lap: None });
        assert_eq!(plan(3, 127, LOOP_AUTO, false), Span { start: 0.5, end: 1.0, lap: None });
        // El slice con loop: llega a su fin y se queda desde su punto de loop.
        assert_eq!(plan(2, 64, LOOP_AUTO, false), Span { start: 0.25, end: 0.5, lap: Some((0.375, 0.5)) });
        // Varios seguidos: suenan todos. El loop de uno del medio no cuenta:
        // sólo el del último al que llega; si no tiene, termina ahí.
        assert_eq!(plan(1, 67, LOOP_AUTO, false), Span { start: 0.0, end: 1.0, lap: None });
        assert_eq!(plan(1, 66, LOOP_AUTO, false), Span { start: 0.0, end: 0.75, lap: None });
        assert_eq!(plan(1, 65, LOOP_AUTO, false), Span { start: 0.0, end: 0.5, lap: Some((0.375, 0.5)) });
        // Si LEN no llega hasta él, no hay loop.
        assert_eq!(plan(1, 64, LOOP_AUTO, false), Span { start: 0.0, end: 0.25, lap: None });
        // LOOP OFF no hace caso de los puntos de loop.
        assert_eq!(plan(1, 67, LOOP_OFF, false), Span { start: 0.0, end: 1.0, lap: None });
        // LOOP ON da vueltas siempre: desde el punto de loop del slice que lo tiene...
        assert_eq!(plan(1, 65, LOOP_ON, false), Span { start: 0.0, end: 0.5, lap: Some((0.375, 0.5)) });
        // ...y si ninguno tiene, el tramo entero (como siempre).
        assert_eq!(plan(3, 64, LOOP_ON, false), Span { start: 0.5, end: 0.75, lap: Some((0.5, 0.75)) });
        assert_eq!(plan(3, 65, LOOP_ON, false), Span { start: 0.5, end: 1.0, lap: Some((0.5, 1.0)) });
        // Hacia atrás arranca del final del slice elegido y LEN suma los de
        // antes: el último al que llega es el primero del tramo.
        assert_eq!(plan(3, 65, LOOP_AUTO, true), Span { start: 0.375, end: 0.75, lap: Some((0.375, 0.5)) });
        assert_eq!(plan(4, 66, LOOP_AUTO, true), Span { start: 0.375, end: 1.0, lap: Some((0.375, 0.5)) });
        assert_eq!(plan(2, 66, LOOP_AUTO, true), Span { start: 0.0, end: 0.5, lap: None });
        assert_eq!(plan(3, 127, LOOP_AUTO, true), Span { start: 0.0, end: 0.75, lap: None }, "más de los que hay: hasta el primero");
        assert_eq!(plan(1, 67, LOOP_AUTO, true), Span { start: 0.0, end: 0.25, lap: None });
    }

    #[test]
    fn a_short_len_trims_the_slice_and_strt_moves_where_it_starts() {
        let t = four();
        // Medio slice: no llega al final, así que su loop no cuenta.
        assert_eq!(span_of(Some(&t), 2, 0, 32, LOOP_AUTO, false, None), Span { start: 0.25, end: 0.375, lap: None });
        assert_eq!(span_of(Some(&t), 2, 0, 32, LOOP_ON, false, None), Span { start: 0.25, end: 0.375, lap: Some((0.25, 0.375)) });
        assert_eq!(span_of(Some(&t), 2, 0, 0, LOOP_AUTO, false, None).end, 0.25, "LEN 0 no toca nada");
        // STRT a la mitad del slice: arranca ahí y termina donde termina el slice.
        let s = span_of(Some(&t), 3, 64, 64, LOOP_AUTO, false, None);
        assert_eq!((s.start, s.end), (0.625, 0.75));
        // Pasado el punto de loop, igual vuelve a él.
        let s = span_of(Some(&t), 2, 96, 64, LOOP_AUTO, false, None);
        assert_eq!((s.start, s.end, s.lap), (0.4375, 0.5, Some((0.375, 0.5))));
        // Disparado desde un punto: arranca ahí; un LEN corto mide lo que queda.
        assert_eq!(span_of(Some(&t), 3, 0, 64, LOOP_AUTO, false, Some(0.7)), Span { start: 0.7, end: 0.75, lap: None });
        assert_eq!(span_of(Some(&t), 3, 0, 32, LOOP_AUTO, false, Some(0.55)).end, 0.65);
        // Sin slice elegido (o sin slices), el sample entero: LEN sólo lo acorta.
        for table in [Some(&t), None] {
            assert_eq!(span_of(table, 0, 0, 64, LOOP_AUTO, false, None), Span { start: 0.0, end: 1.0, lap: None });
            assert_eq!(span_of(table, 0, 0, 100, LOOP_AUTO, false, None).end, 1.0);
            assert_eq!(span_of(table, 0, 0, 16, LOOP_ON, false, None), Span { start: 0.0, end: 0.25, lap: Some((0.0, 0.25)) });
        }
    }

    #[test]
    fn every_param_has_its_own_key_and_place() {
        for (i, p) in ALL_PARAMS.into_iter().enumerate() {
            assert_eq!(p as usize, i, "{p:?} fuera de lugar");
            assert!(ALL_PARAMS[i + 1..].iter().all(|q| q.info().key != p.info().key), "clave repetida: {}", p.info().key);
            let info = p.info();
            assert!(info.min <= info.default && info.default <= info.max && info.max != NO_LOCK, "{p:?}");
        }
    }

    #[test]
    fn every_scale_brings_any_note_onto_one_of_its_own() {
        for (name, table) in SCALES {
            assert_eq!(table[0], 0, "{name}: la tónica es de la escala");
            for (degree, &delta) in table.iter().enumerate() {
                let lands = (degree as i32 + delta as i32).rem_euclid(12) as usize;
                assert_eq!(table[lands], 0, "{name}: el grado {degree} cae en {lands}, que no es de la escala");
            }
        }
        // Las de octamax: mayor y menor como las de fábrica del OT.
        let notes = |scale: usize| (0..12).filter(|&d| SCALES[scale].1[d] == 0).collect::<Vec<_>>();
        assert_eq!(notes(0), [0, 2, 4, 5, 7, 9, 11]);
        assert_eq!(notes(1), [0, 2, 3, 5, 7, 8, 10]);
        assert_eq!(notes(7), [0, 3, 5, 6, 7, 10], "blues");
        assert_eq!(notes(11), [0, 2, 3, 7, 8], "hirajoshi");
    }

    #[test]
    fn the_scale_follows_its_key_and_off_leaves_the_notes_alone() {
        assert_eq!(quantize(61, 0, 0), 61, "sin escala");
        // Do mayor: C# baja a C. Re mayor (KEY 3): C# es de la escala y C baja a B.
        assert_eq!(quantize(61, 1, 0), 60);
        assert_eq!((quantize(61, 3, 0), quantize(60, 3, 0)), (61, 59));
        // Transponer y después llevar a la escala; fuera de rango no suena.
        assert_eq!(sounding(60, 64 + 1, 1, 0), Some(60));
        assert_eq!(sounding(60, 64 + 2, 1, 0), Some(62));
        assert_eq!(sounding(120, 64 + 12, 0, 0), None);
    }

    #[test]
    fn an_lfo_has_its_waves_and_its_targets() {
        for (i, p) in ALL_PARAMS.into_iter().enumerate() {
            assert_eq!(p as usize, i);
        }
        assert_eq!((Param::lfo(0, LFO_SPD), Param::lfo(1, LFO_DEST), Param::lfo(2, LFO_TRIG)), (Param::Lfo1Spd, Param::Lfo2Dest, Param::Lfo3Trig));
        assert_eq!((Param::Lfo2Wave.lfo_field(), Param::Fine.lfo_field(), Param::Lfo3Phase.lfo_field()), (Some((1, LFO_WAVE)), None, Some((2, LFO_PHASE))));
        // La fase corre la onda: un cuarto de vuelta de más hace que la seno-triangular arranque arriba.
        assert_eq!((lfo_shift(0.5, 0), lfo_shift(0.75, 32), lfo_shift(1.0, 0)), (0.5, 0.0, 1.0));
        // Destinos: nada, los de la pista, los de sus efectos y los LFO de abajo.
        assert_eq!((lfo_target(0, 0), lfo_target(0, 1), lfo_target(0, 13), lfo_target(0, LFO_TARGETS)), (None, Some(Param::Ptch), Some(Param::Fx1P1), Some(Param::Lfo2Dep)));
        assert_eq!((lfo_target(8, 1), lfo_target(8, 8), lfo_target(8, 16), lfo_target(8, 17)), (Some(Param::Note), Some(Param::Cc1V), Some(Param::Lfo2Dep), None));
        assert_eq!((lfo_dest(0, Param::Vol), lfo_dest(8, Param::Vol)), (11, 0));
        assert_eq!(lfo_target(0, lfo_dest(0, Param::Fx2P3)), Some(Param::Fx2P3));
        // Los destinos se guardan numerados: de cada efecto entran los ocho
        // primeros parámetros, y el noveno no corre los números de los demás.
        assert_eq!((lfo_target(0, 20), lfo_target(0, 21), lfo_target(0, 44), lfo_target(0, 45), LFO_TARGETS), (Some(Param::Fx1P8), Some(Param::Fx2P1), Some(Param::Fx4P8), Some(Param::Lfo1Spd), 48));
        assert_eq!((lfo_dest(0, Param::Fx1P9), Param::fx(3, 8), Param::Fx2P9.fx_slot()), (0, Param::Fx4P9, Some((1, 8))));
        // Ondas: de -1 a 1, y las invertidas dadas vuelta.
        let mut part = Part::default();
        let w = |part: &Part, wave: u8, ph: f32| lfo_shape(part, false, wave, ph, 0.3);
        assert_eq!([0.0, 0.25, 0.5, 0.75].map(|ph| w(&part, 0, ph)), [0.0, 1.0, 0.0, -1.0]);
        assert_eq!((w(&part, 1, 0.0), w(&part, 1, 0.5), w(&part, 2, 0.2), w(&part, 2, 0.7)), (1.0, 0.0, 1.0, -1.0));
        assert_eq!((w(&part, 3, 0.0), w(&part, 3, 1.0), w(&part, 4, 0.25), w(&part, 5, 0.9)), (1.0, 0.0, 0.25, 0.3));
        assert_eq!((w(&part, 7, 0.0), w(&part, 10, 0.25), w(&part, 6, 0.25)), (-1.0, -0.25, -1.0));
        // Dibujada: T3 es la de la pista 3; por pasos, o en rampa al siguiente.
        part.tracks[2].design[..2].copy_from_slice(&[127, -127]);
        assert_eq!((w(&part, LFO_DESIGN + 2, 0.0), w(&part, LFO_DESIGN + 2, 0.03), w(&part, LFO_DESIGN + 2, 0.07), w(&part, LFO_DESIGN, 0.0)), (1.0, 1.0, -1.0, 0.0));
        part.tracks[2].design_interp = 1;
        assert!(w(&part, LFO_DESIGN + 2, 0.03125).abs() < 1e-5);
        // Destino, onda, multiplicador y disparo no se funden entre scenes.
        part.scenes[1][0][Param::Lfo1Wave as usize] = 4;
        part.scenes[1][0][Param::Lfo1Dep as usize] = 100;
        assert_eq!((resolve(&part, 0, &EMPTY_LOCKS, 127, Param::Lfo1Wave), resolve(&part, 0, &EMPTY_LOCKS, 127, Param::Lfo1Dep)), (0, 100));
    }

    #[test]
    fn trig_conditions_are_the_ones_of_the_octatrack() {
        assert_eq!([0, 7, 8, 9, 19, 29, 30, 31, 32, 35, 38, 57, 64].map(cond_name), ["ALWAYS", "1ST", "!1ST", "1%", "50%", "99%", "1:2", "2:2", "1:3", "1:4", "4:4", "1:8", "8:8"]);
        // 1ST sólo la primera vuelta; A:B, la vuelta A de cada B.
        assert!(cond_passes(7, 0, false, false, 0) && !cond_passes(7, 1, false, false, 0) && cond_passes(8, 3, false, false, 0));
        let laps = |code| (0..8).filter(|&l| cond_passes(code, l, false, false, 0)).collect::<Vec<u32>>();
        assert_eq!((laps(30), laps(31), laps(37), laps(57), laps(64)), (vec![0, 2, 4, 6], vec![1, 3, 5, 7], vec![2, 6], vec![0], vec![7]));
        // Las probabilidades comparan con el azar; PRE y NEI, con lo que pasó antes.
        assert!(cond_passes(19, 0, false, false, 49) && !cond_passes(19, 0, false, false, 50));
        assert!(cond_passes(3, 0, true, false, 0) && cond_passes(4, 0, false, false, 0) && cond_passes(5, 0, false, true, 0) && !cond_passes(6, 0, false, true, 0));
        assert!(!cond_passes(1, 0, true, true, 0) && cond_passes(2, 0, false, false, 99));
    }

    #[test]
    fn the_chord_is_the_note_plus_the_offsets_that_are_set() {
        let mut params = ALL_PARAMS.map(|p| p.info().default);
        let v = |params: &[u8; PARAMS]| chord(|p| params[p as usize]);
        assert_eq!(v(&params), ([60; CHORD], 1), "de fábrica, una sola nota");
        params[Param::Not2 as usize] = 64 + 7;
        params[Param::Not4 as usize] = 64 - 12;
        let (notes, count) = v(&params);
        assert_eq!(&notes[..count], [60, 67, 48]);
        // Una repetida no cuenta, y una fuera del rango MIDI tampoco.
        params[Param::Not3 as usize] = 64 + 7;
        assert_eq!(v(&params).1, 3);
        params[Param::Note as usize] = 125;
        let (notes, count) = v(&params);
        assert_eq!(&notes[..count], [125, 113]);
    }
}

#[cfg(test)]
mod xfade_tests {
    use super::*;

    #[test]
    fn every_crossfade_shape_goes_from_a_to_b_and_never_backwards() {
        for curve in 0..XFADE_CURVES.len() as u8 {
            assert_eq!(crossfade_weight(curve, 0), 0.0, "{curve}");
            assert!((crossfade_weight(curve, 127) - 1.0).abs() < 1e-5, "{curve}");
            let mut last = 0.0;
            for x in 0..=127 {
                let w = crossfade_weight(curve, x);
                assert!(w >= last - 1e-6 && (0.0..=1.0 + 1e-6).contains(&w), "{curve} en {x}");
                last = w;
            }
        }
        // Cada una a su manera en el medio.
        assert!(crossfade_weight(2, 32) > crossfade_weight(0, 32), "LOG sale rápido");
        assert!(crossfade_weight(3, 32) < crossfade_weight(0, 32), "EXP sale lento");
        assert_eq!((crossfade_weight(5, 63), crossfade_weight(5, 64)), (0.0, 1.0));
    }
}
