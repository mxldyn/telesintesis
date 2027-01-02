//! Los modelos de síntesis: cómo se llaman, de qué familia son y qué mueve
//! cada una de sus ocho perillas. Cómo suenan está en `synth`.

use crate::model::{CENTER, Kind};

/// Perillas de síntesis de un modelo. La última siempre es el nivel.
pub const KNOBS: usize = 8;

/// La familia de un sonido: le da su color, esté en el pad que esté.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Kick,
    Snare,
    Tom,
    Cymbal,
    Other,
}

#[derive(Clone, Copy, Debug)]
pub struct Knob {
    /// Vacío = este modelo no la usa.
    pub label: &'static str,
    pub kind: Kind,
    pub default: u8,
}

pub struct Info {
    /// Con la que se guarda: no cambia nunca.
    pub key: &'static str,
    pub name: &'static str,
    pub family: Family,
    pub knobs: [Knob; KNOBS],
}

const NONE: Knob = Knob { label: "", kind: Kind::Plain, default: 0 };
const LEV: Knob = Knob { label: "lev", kind: Kind::Plain, default: 100 };
/// Semitonos para los dos lados.
const TUN: Knob = semis("tun", 0);

const fn k(label: &'static str, default: u8) -> Knob {
    Knob { label, kind: Kind::Plain, default }
}
const fn semis(label: &'static str, at: i8) -> Knob {
    Knob { label, kind: Kind::Bipolar, default: (CENTER as i8 + at) as u8 }
}
const fn l(label: &'static str, names: &'static [&'static str]) -> Knob {
    Knob { label, kind: Kind::List(names), default: 0 }
}

/// Un seno, uno torcido y un triángulo: cada vez con más armónicos.
pub const BODIES: [&str; 3] = ["sin", "asy", "tri"];
pub const SNAPS: [&str; 4] = ["off", "low", "mid", "high"];
pub const RIDES: [&str; 4] = ["a", "b", "c", "d"];
pub const WAVES: [&str; 5] = ["sin", "tri", "saw", "sqr", "pls"];
pub const CONFIGS: [&str; 4] = ["sin", "fm", "ring", "sync"];
pub const POLES: [&str; 2] = ["+", "-"];

macro_rules! models {
    ($($id:ident = $key:literal, $name:literal, $family:ident, [$($knob:expr),*];)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Model { $($id),* }
        impl Model {
            pub const ALL: &'static [Model] = &[$(Model::$id),*];
            pub fn info(self) -> &'static Info {
                static ALL: &[Info] = &[$(Info { key: $key, name: $name, family: Family::$family, knobs: [$($knob),*] }),*];
                &ALL[self as usize]
            }
        }
    };
}

models! {
    BdHard = "bd hard", "bd hard", Kick, [TUN, k("dec", 62), k("hld", 25), k("swt", 35), k("swd", 76), l("wav", &BODIES), k("tic", 38), LEV];
    BdClassic = "bd classic", "bd classic", Kick, [TUN, k("dec", 78), k("hld", 14), k("swt", 30), k("swd", 46), l("wav", &BODIES), k("tic", 22), LEV];
    BdSharp = "bd sharp", "bd sharp", Kick, [TUN, k("dec", 58), k("hld", 30), k("swt", 22), k("swd", 96), l("wav", &BODIES), k("tic", 70), LEV];
    BdSilky = "bd silky", "bd silky", Kick, [TUN, k("dec", 70), k("swd", 60), k("swt", 42), k("hld", 20), k("clk", 30), k("dst", 24), LEV];
    BdFm = "bd fm", "bd fm", Kick, [TUN, k("dec", 66), k("fma", 50), k("swt", 34), k("fms", 40), k("fmd", 40), semis("fmt", 7), LEV];
    BdAcoustic = "bd acoustic", "bd acoustic", Kick, [TUN, k("dec", 52), k("swd", 40), k("swt", 40), k("hld", 12), k("imp", 60), l("wav", &BODIES), LEV];
    SdNatural = "sd natural", "sd natural", Snare, [TUN, k("bdy", 44), k("nse", 52), k("lpf", 110), k("bal", 70), k("res", 20), k("hpf", 50), LEV];
    SdHard = "sd hard", "sd hard", Snare, [TUN, k("dec", 46), k("swd", 50), k("tic", 50), k("ndc", 50), k("nlv", 90), k("swt", 30), LEV];
    SdClassic = "sd classic", "sd classic", Snare, [TUN, k("dec", 44), k("det", 50), k("snp", 50), k("ndc", 50), k("nlv", 80), k("bal", 54), LEV];
    SdFm = "sd fm", "sd fm", Snare, [TUN, k("dec", 46), semis("fmt", 9), k("fmd", 36), k("ndc", 50), k("nlv", 70), k("fma", 50), LEV];
    SdAcoustic = "sd acoustic", "sd acoustic", Snare, [TUN, k("dec", 42), k("ndc", 54), k("hld", 10), k("nlv", 84), k("imp", 60), k("swd", 30), LEV];
    RsHard = "rs hard", "rs hard", Snare, [TUN, k("dec", 26), k("swd", 30), k("tic", 70), k("nlv", 30), k("sym", 64), k("swt", 20), LEV];
    RsClassic = "rs classic", "rs classic", Snare, [semis("tn1", 0), k("dec", 26), k("bal", 64), semis("tn2", 0), k("sym", 64), k("nlv", 20), k("tic", 50), LEV];
    CpClassic = "cp classic", "cp classic", Snare, [k("ton", 60), k("ndc", 54), k("num", 42), k("rat", 50), k("nlv", 100), k("rnd", 20), k("cdc", 24), LEV];
    BtClassic = "bt classic", "bt classic", Kick, [TUN, k("dec", 70), k("swd", 24), k("nlv", 20), l("snp", &SNAPS), NONE, NONE, LEV];
    XtClassic = "xt classic", "xt classic", Tom, [TUN, k("dec", 62), k("swd", 34), k("swt", 50), k("ndc", 30), k("nlv", 30), k("ton", 60), LEV];
    ChClassic = "ch classic", "ch classic", Cymbal, [TUN, k("dec", 26), k("col", 64), NONE, NONE, NONE, NONE, LEV];
    ChMetallic = "ch metallic", "ch metallic", Cymbal, [TUN, k("dec", 24), NONE, NONE, NONE, NONE, NONE, LEV];
    OhClassic = "oh classic", "oh classic", Cymbal, [TUN, k("dec", 66), k("col", 64), NONE, NONE, NONE, NONE, LEV];
    OhMetallic = "oh metallic", "oh metallic", Cymbal, [TUN, k("dec", 64), NONE, NONE, NONE, NONE, NONE, LEV];
    HhBasic = "hh basic", "hh basic", Cymbal, [TUN, k("dec", 30), k("ton", 70), k("trd", 20), l("rst", &crate::model::ON_OFF), NONE, NONE, LEV];
    HhLab = "hh lab", "hh lab", Cymbal, [semis("tn1", 0), k("dec", 40), semis("tn2", 0), semis("tn3", 0), semis("tn4", 0), semis("tn5", 0), semis("tn6", 0), LEV];
    CyClassic = "cy classic", "cy classic", Cymbal, [TUN, k("dec", 90), k("col", 60), k("ton", 60), NONE, NONE, NONE, LEV];
    CyMetallic = "cy metallic", "cy metallic", Cymbal, [TUN, k("dec", 88), k("ton", 64), k("trd", 40), NONE, NONE, NONE, LEV];
    CyRide = "cy ride", "cy ride", Cymbal, [TUN, k("tai", 86), k("hit", 30), l("typ", &RIDES), k("c1", 90), k("c2", 60), k("c3", 50), LEV];
    CbClassic = "cb classic", "cb classic", Cymbal, [TUN, k("dec", 48), k("det", 64), NONE, NONE, NONE, NONE, LEV];
    CbMetallic = "cb metallic", "cb metallic", Cymbal, [TUN, k("dec", 52), k("det", 64), NONE, NONE, NONE, NONE, LEV];
    SyDual = "sy dual vco", "sy dual vco", Other, [semis("tn1", 0), k("dc1", 60), k("bal", 64), semis("det", 7), l("cfg", &CONFIGS), k("dc2", 60), semis("bnd", 0), LEV];
    SyChip = "sy chip", "sy chip", Other, [TUN, k("dec", 60), l("wav", &WAVES), k("spd", 60), semis("of2", 0), semis("of3", 0), semis("of4", 0), LEV];
    SyRaw = "sy raw", "sy raw", Other, [TUN, k("dec", 66), k("nlv", 0), semis("det", 0), l("wv1", &WAVES), l("wv2", &WAVES), k("bal", 64), LEV];
    UtNoise = "ut noise", "ut noise", Other, [k("lpf", 110), k("dec", 56), semis("swd", 0), k("swt", 40), k("res", 10), k("hpf", 10), k("atk", 0), LEV];
    UtImpulse = "ut impulse", "ut impulse", Other, [k("atk", 0), k("dec", 20), l("pol", &POLES), NONE, NONE, NONE, NONE, LEV];
    // Los del primer teledrumz: los proyectos que los usan suenan igual.
    OldKick = "kick", "kick v1", Kick, [k("tun", 40), k("dec", 60), k("ton", 30), k("pnc", 80), NONE, NONE, NONE, LEV];
    OldSnare = "snare", "snare v1", Snare, [k("tun", 50), k("dec", 50), k("ton", 70), k("pnc", 60), NONE, NONE, NONE, LEV];
    OldClap = "clap", "clap v1", Snare, [k("tun", 50), k("dec", 50), k("ton", 50), k("pnc", 50), NONE, NONE, NONE, LEV];
    OldHat = "hat", "hat v1", Cymbal, [k("tun", 64), k("dec", 12), k("ton", 70), k("pnc", 20), NONE, NONE, NONE, LEV];
    OldTom = "tom", "tom v1", Tom, [k("tun", 40), k("dec", 60), k("ton", 20), k("pnc", 50), NONE, NONE, NONE, LEV];
    OldMetal = "metal", "metal v1", Cymbal, [k("tun", 60), k("dec", 40), k("ton", 60), k("pnc", 30), NONE, NONE, NONE, LEV];
}

impl Model {
    pub fn from_key(key: &str) -> Option<Model> {
        Model::ALL.iter().copied().find(|m| m.info().key == key)
    }

    pub fn name(self) -> &'static str {
        self.info().name
    }

    pub fn family(self) -> Family {
        self.info().family
    }

    /// El de aquel teledrumz, si es uno de esos seis.
    pub(crate) fn legacy(self) -> Option<crate::legacy::Model> {
        use crate::legacy::Model as Old;
        Some(match self {
            Model::OldKick => Old::Kick,
            Model::OldSnare => Old::Snare,
            Model::OldClap => Old::Clap,
            Model::OldHat => Old::Hat,
            Model::OldTom => Old::Tom,
            Model::OldMetal => Old::Metal,
            _ => return None,
        })
    }

    pub(crate) fn from_legacy(old: crate::legacy::Model) -> Model {
        Model::ALL.iter().copied().find(|m| m.legacy() == Some(old)).unwrap_or(Model::OldKick)
    }
}
