//! Las paletas de la interfaz, y cuál está puesta.
//!
//! Una paleta les da un valor a los colores de [`crate::skin::tok`] y
//! [`crate::skin::hue`], que se llaman por lo que quieren decir. Nadie guarda
//! un color: se pide cada vez que se dibuja, y así cambiar de paleta se ve en
//! el cuadro siguiente.
//!
//! Para agregar una: sumarla a [`PALETTES`] y ponerle su nombre en
//! `tele_ui::i18n`. Los tests de este archivo miden que se
//! lea y que los colores que significan cosas distintas no se confundan.

use std::cell::Cell;

/// Los colores de una paleta, por lo que quieren decir.
#[derive(Debug, PartialEq)]
pub struct Palette {
    /// Con qué nombre se guarda en la configuración.
    pub id: &'static str,
    /// La clave de su nombre en `tele_ui::i18n`.
    pub name: &'static str,
    /// El fondo de la ventana.
    pub back: u32,
    /// El marco de un instrumento y las barras de la ventana.
    pub frame: u32,
    /// La cara donde van los controles, y la misma un paso más clara.
    pub panel: u32,
    pub panel_hi: u32,
    /// Un hueco para agrupar, y el de una ranura o un medidor.
    pub well: u32,
    pub groove: u32,
    /// El fondo de una pantalla.
    pub screen: u32,
    /// El contorno de caras y pantallas.
    pub edge: u32,
    /// Una tecla suelta.
    pub key: u32,
    /// Títulos, y lo que está elegido.
    pub ink: u32,
    /// Leyendas, y leyendas secundarias.
    pub label: u32,
    pub label_dim: u32,
    /// La leyenda de lo que no se puede usar.
    pub off: u32,
    /// El foco y las marcas de una escala.
    pub focus: u32,
    /// Lo que está encendido en una pantalla; y apagado, en la misma.
    pub lit: u32,
    pub lit_dim: u32,
    /// Suena.
    pub go: u32,
    /// Graba, está callado o es un peligro.
    pub alert: u32,
    /// La luz apagada de un medidor.
    pub unlit: u32,
    /// Fondo del renglón elegido de una lista.
    pub cur: u32,
    /// Fondo de algo retenido o en peligro.
    pub hot: u32,
    /// Los puntos de la cuadrícula, sobre el fondo.
    pub dot: u32,
    /// Los matices que distinguen grupos (pistas, máquinas); el primero es `lit`.
    pub sun: u32,
    pub leaf: u32,
    pub coral: u32,
    pub aqua: u32,
    pub blue: u32,
    pub indigo: u32,
    pub pink: u32,
}

/// Las paletas que se pueden elegir. La primera es la de fábrica.
pub static PALETTES: [Palette; 9] = [
    // Gris neutro y celeste.
    Palette {
        id: "graphite",
        name: "palette.graphite",
        back: 0x121314,
        frame: 0x1c1d1f,
        panel: 0x26282a,
        panel_hi: 0x303235,
        well: 0x17181a,
        groove: 0x0c0d0e,
        screen: 0x101214,
        edge: 0x3f4246,
        key: 0x3d4044,
        ink: 0xf6f6f4,
        label: 0xcfd0cf,
        label_dim: 0x9a9c9e,
        off: 0x6d7073,
        focus: 0x4a9ed6,
        lit: 0x78c8ff,
        lit_dim: 0x3b647f,
        go: 0xa5dd4a,
        alert: 0xff3a52,
        unlit: 0x222426,
        cur: 0x1c3446,
        hot: 0x431c24,
        dot: 0x1f2022,
        sun: 0xf6cb4c,
        leaf: 0xbfdf55,
        coral: 0xff8868,
        aqua: 0x4fe0d0,
        blue: 0x5c8dfa,
        indigo: 0xc79bff,
        pink: 0xf586bb,
    },
    // Azul petróleo y menta.
    Palette {
        id: "petrol",
        name: "palette.petrol",
        back: 0x0b151b,
        frame: 0x12212a,
        panel: 0x182b35,
        panel_hi: 0x20353f,
        well: 0x0e1b22,
        groove: 0x081015,
        screen: 0x07191c,
        edge: 0x2b4550,
        key: 0x2a434f,
        ink: 0xf2f8f6,
        label: 0xc0d2d3,
        label_dim: 0x86a0a6,
        off: 0x5b757d,
        focus: 0x37b99b,
        lit: 0x5fe8c4,
        lit_dim: 0x2f7266,
        go: 0xa5dd4a,
        alert: 0xff5266,
        unlit: 0x142830,
        cur: 0x11363a,
        hot: 0x3d1a29,
        dot: 0x15262f,
        sun: 0xf6cb4c,
        leaf: 0xbfdf55,
        coral: 0xff9272,
        aqua: 0x4ec4e6,
        blue: 0x5c9dfa,
        indigo: 0x98a2ff,
        pink: 0xf586bb,
    },
    // Violeta de noche y rosa.
    Palette {
        id: "midnight",
        name: "palette.midnight",
        back: 0x0e0c1a,
        frame: 0x17142a,
        panel: 0x211d39,
        panel_hi: 0x2b2648,
        well: 0x120f22,
        groove: 0x090711,
        screen: 0x0f0b20,
        edge: 0x3d3663,
        key: 0x3a3460,
        ink: 0xf6f3ff,
        label: 0xcdc7e4,
        label_dim: 0x9b93bd,
        off: 0x6f678f,
        focus: 0xd457b4,
        lit: 0xff8ade,
        lit_dim: 0x7d4372,
        go: 0xa5dd4a,
        alert: 0xff5252,
        unlit: 0x1d1933,
        cur: 0x3a1f48,
        hot: 0x47162c,
        dot: 0x1a1730,
        sun: 0xf6cb4c,
        leaf: 0xbfdf55,
        coral: 0xff9470,
        aqua: 0x5fd4f0,
        blue: 0x4f8dff,
        indigo: 0x8fa6ff,
        pink: 0xd0a0ff,
    },
    // Verde de monte y lima.
    Palette {
        id: "forest",
        name: "palette.forest",
        back: 0x0c140d,
        frame: 0x142017,
        panel: 0x1c2b1f,
        panel_hi: 0x263829,
        well: 0x101a12,
        groove: 0x080e09,
        screen: 0x081609,
        edge: 0x35503a,
        key: 0x324a37,
        ink: 0xf4f8ee,
        label: 0xc8d6c4,
        label_dim: 0x90a68e,
        off: 0x647a63,
        focus: 0x8fb64a,
        lit: 0xc6ee6a,
        lit_dim: 0x5c7636,
        go: 0x3fdc8c,
        alert: 0xff3d55,
        unlit: 0x1a2a1d,
        cur: 0x2a3c16,
        hot: 0x44201c,
        dot: 0x17231a,
        sun: 0xffc24a,
        leaf: 0x8fe0a0,
        coral: 0xff8058,
        aqua: 0x4fd8d8,
        blue: 0x5f9bf5,
        indigo: 0x7cc4ff,
        pink: 0xf58ac0,
    },
    // Borravino y durazno.
    Palette {
        id: "wine",
        name: "palette.wine",
        back: 0x180d12,
        frame: 0x25151c,
        panel: 0x331d27,
        panel_hi: 0x402632,
        well: 0x1e1117,
        groove: 0x10080c,
        screen: 0x1b0b11,
        edge: 0x5a3846,
        key: 0x553442,
        ink: 0xfff5f0,
        label: 0xe2cbcb,
        label_dim: 0xb3939a,
        off: 0x84656e,
        focus: 0xd99a5e,
        lit: 0xffc48f,
        lit_dim: 0x865f48,
        go: 0xa5dd4a,
        alert: 0xff4f5e,
        unlit: 0x2f1b24,
        cur: 0x4d2a26,
        hot: 0x5a1426,
        dot: 0x28171f,
        sun: 0xf9e04c,
        leaf: 0xbfdf55,
        coral: 0xf88ad8,
        aqua: 0x5fd0e6,
        blue: 0x5c9dfa,
        indigo: 0x8fb4ff,
        pink: 0xd8a0ff,
    },
    // Clara, de papel, con tinta verde azulada.
    Palette {
        id: "paper",
        name: "palette.paper",
        back: 0xd9d4c7,
        frame: 0xe6e1d5,
        panel: 0xf1ede3,
        panel_hi: 0xe4dfd1,
        well: 0xdcd6c8,
        groove: 0xb9b2a1,
        screen: 0xfaf8f1,
        edge: 0xb5ad9b,
        key: 0xc8c0ac,
        ink: 0x1a1916,
        label: 0x3c3a34,
        label_dim: 0x67635a,
        off: 0x979184,
        focus: 0x2a8f96,
        lit: 0x0a636c,
        lit_dim: 0x8fb5b5,
        go: 0x4c8a12,
        alert: 0xc8143f,
        unlit: 0xd3cdbe,
        cur: 0xcfe3df,
        hot: 0xf3cfcf,
        dot: 0xcdc7b8,
        sun: 0x8a7400,
        leaf: 0x6c8614,
        coral: 0xcf5518,
        aqua: 0x1583a8,
        blue: 0x2563c9,
        indigo: 0x5a4bc8,
        pink: 0xb8377f,
    },
    // Clara y fría, con tinta azul.
    Palette {
        id: "mist",
        name: "palette.mist",
        back: 0xc3ccd4,
        frame: 0xd3dbe2,
        panel: 0xe2e8ed,
        panel_hi: 0xd4dce3,
        well: 0xc8d1d9,
        groove: 0x9facb8,
        screen: 0xf2f6f9,
        edge: 0x9eacb8,
        key: 0xadbac6,
        ink: 0x10171d,
        label: 0x2f3c47,
        label_dim: 0x4c5a67,
        off: 0x8594a1,
        focus: 0x3f78d8,
        lit: 0x1d55b8,
        lit_dim: 0x93abd0,
        go: 0x2f8a35,
        alert: 0xc91f3f,
        unlit: 0xc4ced6,
        cur: 0xd0def2,
        hot: 0xf2cdd4,
        dot: 0xb6c1cb,
        sun: 0x8a6f00,
        leaf: 0x627d10,
        coral: 0xc64f14,
        aqua: 0x0f7f9c,
        blue: 0x2f6fe0,
        indigo: 0x7a3cc0,
        pink: 0xb5307f,
    },
    // Negro, blanco y colores plenos: la que más se lee.
    Palette {
        id: "contrast",
        name: "palette.contrast",
        back: 0x000000,
        frame: 0x0a0a0a,
        panel: 0x141414,
        panel_hi: 0x242424,
        well: 0x050505,
        groove: 0x000000,
        screen: 0x000000,
        edge: 0x6a6a6a,
        key: 0x383838,
        ink: 0xffffff,
        label: 0xf0f0f0,
        label_dim: 0xc4c4c4,
        off: 0x8a8a8a,
        focus: 0x00b8d0,
        lit: 0x00f0ff,
        lit_dim: 0x007f88,
        go: 0x7dff3a,
        alert: 0xff4040,
        unlit: 0x262626,
        cur: 0x00383d,
        hot: 0x550010,
        dot: 0x1c1c1c,
        sun: 0xffdd00,
        leaf: 0xc8ff4a,
        coral: 0xff9a40,
        aqua: 0x4fb8ff,
        blue: 0x5a90ff,
        indigo: 0xc08cff,
        pink: 0xff80c8,
    },
    // Sólo grises: lo que en las demás distingue el matiz, acá lo distingue la
    // claridad.
    Palette {
        id: "mono",
        name: "palette.mono",
        back: 0x0a0a0a,
        frame: 0x161616,
        panel: 0x1f1f1f,
        panel_hi: 0x2b2b2b,
        well: 0x101010,
        groove: 0x040404,
        screen: 0x080808,
        edge: 0x424242,
        key: 0x383838,
        ink: 0xfafafa,
        label: 0xcccccc,
        label_dim: 0x989898,
        off: 0x686868,
        focus: 0xa8a8a8,
        lit: 0xffffff,
        lit_dim: 0x666666,
        go: 0x929292,
        alert: 0xe2e2e2,
        unlit: 0x1c1c1c,
        cur: 0x343434,
        hot: 0x4a4a4a,
        dot: 0x181818,
        sun: 0xc8c8c8,
        leaf: 0xd4d4d4,
        coral: 0x7a7a7a,
        aqua: 0xb8b8b8,
        blue: 0x9c9c9c,
        indigo: 0xaeaeae,
        pink: 0x8a8a8a,
    },
];

thread_local! {
    // Por hilo: la ventana dibuja siempre desde el mismo, y así los tests
    // que prueban otra paleta no se la cambian a los demás.
    static NOW: Cell<&'static Palette> = const { Cell::new(&PALETTES[0]) };
}

/// La paleta puesta.
pub fn now() -> &'static Palette {
    NOW.get()
}

/// Pone una paleta en el hilo que dibuja.
pub fn wear(palette: &'static Palette) {
    NOW.set(palette);
}

/// La paleta que se llama `id`; la de fábrica si no hay ninguna.
pub fn named(id: &str) -> &'static Palette {
    PALETTES.iter().find(|p| p.id == id).unwrap_or(&PALETTES[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channels(c: u32) -> [f32; 3] {
        [c >> 16 & 0xff, c >> 8 & 0xff, c & 0xff].map(|v| v as f32 / 255.0)
    }

    /// El contraste entre dos colores, de 1 a 21 (el de las WCAG).
    fn contrast(a: u32, b: u32) -> f32 {
        let light = |c| {
            let [r, g, b] = channels(c).map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_palette_can_be_read() {
        for p in &PALETTES {
            for (what, ink, on, least) in [
                ("título en la cara", p.ink, p.panel, 7.0),
                ("título en una barra", p.ink, p.frame, 7.0),
                ("título en una tecla", p.ink, p.key, 7.0),
                ("leyenda en la cara", p.label, p.panel, 4.5),
                ("leyenda en una tecla", p.label, p.key, 4.5),
                ("secundaria en la cara", p.label_dim, p.panel, 4.0),
                ("secundaria en el fondo", p.label_dim, p.back, 4.0),
                ("pantalla", p.lit, p.screen, 4.5),
                ("renglón elegido", p.lit, p.cur, 4.5),
                ("tecla apretada", p.lit, p.well, 4.0),
                ("peligro en la cara", p.alert, p.panel, 4.0),
                ("solo en la cara", p.sun, p.panel, 3.0),
                ("midi en la cara", p.indigo, p.panel, 3.0),
                ("loop en la pantalla", p.coral, p.screen, 3.0),
                ("suena en la pantalla", p.go, p.screen, 3.0),
                ("foco en la cara", p.focus, p.panel, 3.0),
                ("lo que no se usa", p.off, p.panel, 2.0),
            ] {
                let got = contrast(ink, on);
                assert!(got >= least, "{}: {what}, {got:.1} de {least}", p.id);
            }
        }
    }

    #[test]
    fn colors_with_different_meanings_do_not_look_alike() {
        for p in &PALETTES {
            // Sin matices sólo queda la claridad, y ahí no entran tan separados.
            let gray = channels(p.lit).iter().all(|v| *v == channels(p.lit)[0]) && channels(p.indigo).iter().all(|v| *v == channels(p.indigo)[0]);
            let least = if gray { 0.15 } else { 0.25 };
            let means = [("encendido", p.lit), ("midi", p.indigo), ("loop", p.coral), ("solo", p.sun), ("suena", p.go), ("graba", p.alert)];
            for (i, (a, x)) in means.iter().enumerate() {
                for (b, y) in &means[i + 1..] {
                    let (x, y) = (channels(*x), channels(*y));
                    let far = (0..3).map(|k| (x[k] - y[k]).powi(2)).sum::<f32>().sqrt();
                    assert!(far > least, "{}: {a} y {b} se parecen ({far:.2})", p.id);
                }
            }
        }
    }

    #[test]
    fn a_palette_is_worn_by_name_and_an_unknown_one_is_the_first() {
        for (i, p) in PALETTES.iter().enumerate() {
            assert_eq!(PALETTES.iter().position(|q| q.id == p.id), Some(i), "dos paletas se llaman {}", p.id);
            wear(named(p.id));
            assert_eq!((now(), crate::skin::tok::back()), (p, p.back));
        }
        assert_eq!(named("no existe"), &PALETTES[0]);
    }
}
