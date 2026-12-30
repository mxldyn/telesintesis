//! El aspecto de telesintesis: su paleta y sus controles.
//!
//! La idea es un panel esmaltado e impreso, no una máquina de plástico: todo
//! es plano. Un azul petróleo de fondo, leyendas color hielo y un solo color
//! para lo que está vivo, menta. No hay relieves, brillos ni texturas: el
//! estado de un control se lee en su relleno y en su contorno.
//!
//! - **Suelto**: relleno liso. **Apretado**: el relleno se vacía y queda el
//!   contorno. **Encendido**: un punto o una raya de color.
//! - Un color significa siempre lo mismo (ver [`tok`] y [`hue`]).

use crate::Canvas;
use crate::widgets::{Rect, text_w};

/// Los colores de la interfaz, por lo que quieren decir.
pub mod tok {
    /// El fondo de la ventana.
    pub const BACK: u32 = 0x0b151b;
    /// El marco de un instrumento y las barras de la ventana.
    pub const FRAME: u32 = 0x12212a;
    /// La cara donde van los controles, y la misma un paso más clara.
    pub const PANEL: u32 = 0x182b35;
    pub const PANEL_HI: u32 = 0x20353f;
    /// Un hueco para agrupar, y el de una ranura o un medidor.
    pub const WELL: u32 = 0x0e1b22;
    pub const GROOVE: u32 = 0x081015;
    /// El fondo de una pantalla.
    pub const SCREEN: u32 = 0x07191c;
    /// El contorno de caras y pantallas.
    pub const EDGE: u32 = 0x2b4550;
    /// Una tecla suelta.
    pub const KEY: u32 = 0x2a434f;
    /// Títulos, y lo que está elegido.
    pub const INK: u32 = 0xf2f8f6;
    /// Leyendas, y leyendas secundarias.
    pub const LABEL: u32 = 0xc0d2d3;
    pub const LABEL_DIM: u32 = 0x86a0a6;
    /// La leyenda de lo que no se puede usar.
    pub const OFF: u32 = 0x5b757d;
    /// El foco y las marcas de una escala.
    pub const FOCUS: u32 = 0x37b99b;
    /// Lo que está encendido en una pantalla; y apagado, en la misma.
    pub const LIT: u32 = 0x5fe8c4;
    pub const LIT_DIM: u32 = 0x2f7266;
    /// Suena.
    pub const GO: u32 = 0xa5dd4a;
    /// Graba, está callado o es un peligro.
    pub const ALERT: u32 = 0xff5266;
    /// La luz apagada de un medidor.
    pub const UNLIT: u32 = 0x142830;
}

/// Los matices que distinguen grupos (pistas, máquinas).
pub mod hue {
    pub const MINT: u32 = super::tok::LIT;
    pub const SUN: u32 = 0xf6cb4c;
    pub const LEAF: u32 = 0xbfdf55;
    pub const CORAL: u32 = 0xff9272;
    pub const AQUA: u32 = 0x4ec4e6;
    pub const BLUE: u32 = 0x5c9dfa;
    pub const INDIGO: u32 = 0x98a2ff;
    pub const PINK: u32 = 0xf586bb;
}

/// Fondo del renglón elegido de una lista.
pub const CUR: u32 = 0x11363a;
/// Fondo de algo retenido o en peligro.
pub const HOT: u32 = 0x3d1a29;
/// Una línea que separa grupos sobre la cara.
pub const RULE: u32 = tok::EDGE;

// ---------- piezas de dibujo ----------

/// `a` con `t` (0 a 1) de `b` encima.
pub const fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = (t.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let mut out = 0;
    let mut shift = 0;
    while shift < 24 {
        let (from, to) = (a >> shift & 0xff, b >> shift & 0xff);
        out |= ((from * (255 - t) + to * t + 127) / 255) << shift;
        shift += 8;
    }
    out
}

/// Un velo de `color` sobre un rectángulo.
pub fn shade(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, color: u32, alpha: f32) {
    for py in y..y + h {
        for px in x..x + w {
            c.blend(px, py, color, alpha);
        }
    }
}

fn inset(r: Rect, by: i32) -> Rect {
    Rect { x: r.x + by, y: r.y + by, w: r.w - 2 * by, h: r.h - 2 * by }
}

/// Distancia (negativa adentro) del centro de un píxel al borde de un
/// rectángulo de esquinas redondeadas.
fn rounded(r: Rect, rad: f32, x: i32, y: i32) -> f32 {
    let (hw, hh) = (r.w as f32 / 2.0, r.h as f32 / 2.0);
    let qx = (x as f32 + 0.5 - r.x as f32 - hw).abs() - hw + rad;
    let qy = (y as f32 + 0.5 - r.y as f32 - hh).abs() - hh + rad;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}

/// Los píxeles de las cuatro esquinas de `r`, de lado `rad`.
fn corners(r: Rect, rad: i32) -> impl Iterator<Item = (i32, i32)> {
    (0..rad).flat_map(move |j| (0..rad).map(move |i| (i, j))).flat_map(move |(i, j)| {
        let (right, bottom) = (r.x + r.w - 1 - i, r.y + r.h - 1 - j);
        [(r.x + i, r.y + j), (right, r.y + j), (r.x + i, bottom), (right, bottom)]
    })
}

fn radius(r: Rect, rad: i32) -> i32 {
    rad.min(r.w / 2).min(r.h / 2).max(0)
}

/// Un rectángulo liso de esquinas redondeadas.
pub fn round_fill(c: &mut Canvas, r: Rect, rad: i32, color: u32) {
    if r.w <= 0 || r.h <= 0 {
        return;
    }
    let rad = radius(r, rad);
    c.rect(r.x + rad, r.y, r.w - 2 * rad, r.h, color);
    c.rect(r.x, r.y + rad, rad, r.h - 2 * rad, color);
    c.rect(r.x + r.w - rad, r.y + rad, rad, r.h - 2 * rad, color);
    for (x, y) in corners(r, rad) {
        c.blend(x, y, color, 0.5 - rounded(r, rad as f32, x, y));
    }
}

/// El contorno de un píxel de un rectángulo de esquinas redondeadas.
pub fn round_frame(c: &mut Canvas, r: Rect, rad: i32, color: u32) {
    if r.w <= 0 || r.h <= 0 {
        return;
    }
    let rad = radius(r, rad);
    c.rect(r.x + rad, r.y, r.w - 2 * rad, 1, color);
    c.rect(r.x + rad, r.y + r.h - 1, r.w - 2 * rad, 1, color);
    c.rect(r.x, r.y + rad, 1, r.h - 2 * rad, color);
    c.rect(r.x + r.w - 1, r.y + rad, 1, r.h - 2 * rad, color);
    for (x, y) in corners(r, rad) {
        c.blend(x, y, color, 1.0 - (rounded(r, rad as f32, x, y) + 0.5).abs());
    }
}

/// Un disco liso.
fn disc(c: &mut Canvas, cx: i32, cy: i32, rad: f32, color: u32) {
    let reach = rad.ceil() as i32 + 1;
    for y in -reach..=reach {
        for x in -reach..=reach {
            c.blend(cx + x, cy + y, color, rad + 0.5 - (x as f32).hypot(y as f32));
        }
    }
}

/// Texto con las letras separadas `gap` píxeles: el nombre de una máquina.
pub fn spaced(c: &mut Canvas, mut x: i32, y: i32, s: &str, gap: i32, color: u32) -> i32 {
    for ch in s.chars() {
        x += c.glyph(x, y, ch, color) + gap;
    }
    x - gap
}

pub fn spaced_w(s: &str, gap: i32) -> i32 {
    text_w(s) + gap * (s.chars().count() as i32 - 1).max(0)
}

// ---------- superficies ----------

/// El marco de un instrumento.
pub fn frame(c: &mut Canvas, r: Rect) {
    round_fill(c, r, 4, tok::FRAME);
    round_frame(c, r, 4, tok::EDGE);
}

/// La cara donde van los controles.
pub fn panel(c: &mut Canvas, r: Rect) {
    round_fill(c, r, 2, tok::PANEL);
}

/// Un hueco para agrupar.
pub fn well(c: &mut Canvas, r: Rect) {
    inlay(c, r, 2, tok::WELL);
}

/// Una zona de color `fill` recortada en la cara, con su contorno.
pub fn inlay(c: &mut Canvas, r: Rect, rad: i32, fill: u32) {
    round_fill(c, r, rad, fill);
    round_frame(c, r, rad, mix(fill, tok::EDGE, 0.55));
}

/// Una pantalla.
pub fn screen(c: &mut Canvas, r: Rect) {
    inlay(c, r, 2, tok::SCREEN);
}

/// Una hoja que se abre encima de lo demás (un menú, un diálogo): el marco,
/// despegado del fondo por un borde oscuro.
pub fn sheet(c: &mut Canvas, r: Rect) {
    shade(c, r.x - 5, r.y - 5, r.w + 10, r.h + 10, tok::GROOVE, 0.6);
    frame(c, r);
}

/// La barra de ayudas, al pie.
pub fn footer(c: &mut Canvas, r: Rect) {
    c.rect(r.x, r.y, r.w, r.h, tok::WELL);
}

/// El foco: un contorno separado del control.
pub fn focus(c: &mut Canvas, r: Rect) {
    round_frame(c, Rect { x: r.x - 4, y: r.y - 4, w: r.w + 8, h: r.h + 8 }, 5, tok::FOCUS);
}

/// Un renglón de una lista sobre una pantalla: el elegido va con su fondo.
/// Devuelve el color del texto.
pub fn row(c: &mut Canvas, r: Rect, cur: bool) -> u32 {
    if cur {
        c.rect(r.x, r.y, r.w, r.h, CUR);
        tok::LIT
    } else {
        mix(tok::SCREEN, tok::LIT, 0.72)
    }
}

// ---------- teclas y luces ----------

/// Una tecla, lisa. `down`: apretada o trabada, queda sólo su contorno.
/// Devuelve cuánto baja lo que lleva encima.
pub fn key(c: &mut Canvas, r: Rect, down: bool) -> i32 {
    slab(c, inset(r, 1), 3, down)
}

/// Una tecla chica (de 16 a 20 px de alto), para barras y filas apretadas.
/// Devuelve cuánto baja lo que lleva encima.
pub fn chip(c: &mut Canvas, r: Rect, down: bool) -> i32 {
    slab(c, r, 2, down)
}

fn slab(c: &mut Canvas, r: Rect, rad: i32, down: bool) -> i32 {
    if down {
        round_fill(c, r, rad, tok::WELL);
        round_frame(c, r, rad, tok::FOCUS);
    } else {
        round_fill(c, r, rad, tok::KEY);
    }
    down as i32
}

/// Una tecla chica con su leyenda centrada. Trabada (`on`), la leyenda toma
/// el color `lit`.
pub fn chip_label(c: &mut Canvas, r: Rect, label: &str, on: bool, lit: u32) {
    let dy = chip(c, r, on);
    c.text(r.cx() - text_w(label) / 2, r.y + (r.h - 17) / 2 + dy, label, if on { lit } else { tok::LABEL });
}

/// La luz de una tecla: un punto en su esquina, apagado o de `color`.
pub fn lamp(c: &mut Canvas, key: Rect, color: Option<u32>) {
    let side = if key.h >= 34 { 5 } else { 4 };
    led(c, Rect { x: key.x + key.w - side - 5, y: key.y + 5, w: side, h: side }, color);
}

/// Una luz: apagada, o de `color`.
pub fn led(c: &mut Canvas, r: Rect, color: Option<u32>) {
    c.rect(r.x, r.y, r.w, r.h, color.unwrap_or(tok::GROOVE));
}

/// Una llave de sí o no: un carril con un taco que se corre a la derecha,
/// donde el carril se llena de `hue`.
pub fn switch(c: &mut Canvas, r: Rect, on: bool, hue: u32) {
    round_fill(c, r, 3, if on { mix(tok::GROOVE, hue, 0.6) } else { tok::GROOVE });
    round_frame(c, r, 3, if on { hue } else { tok::EDGE });
    let cap = inset(r, 3);
    let w = (cap.w * 2 / 5).max(4);
    let x = if on { cap.x + cap.w - w } else { cap.x };
    round_fill(c, Rect { x, w, ..cap }, 1, if on { tok::INK } else { tok::LABEL_DIM });
}

/// Los dibujos de un transporte, centrados en (`cx`, `cy`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Transport {
    Rec,
    Play,
    Stop,
}

/// El dibujo de una tecla de transporte: un disco, un triángulo o un cuadrado.
pub fn transport(c: &mut Canvas, cx: i32, cy: i32, kind: Transport, color: u32) {
    match kind {
        Transport::Rec => disc(c, cx, cy, 4.0, color),
        Transport::Play => {
            for step in 0..8 {
                let half = (7 - step) * 5 / 7;
                c.rect(cx - 3 + step, cy - half, 1, 2 * half + 1, color);
            }
        }
        Transport::Stop => c.rect(cx - 4, cy - 4, 8, 8, color),
    }
}

// ---------- pads ----------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pad {
    /// Fuera de la secuencia: no se puede usar.
    Dead,
    Off,
    Dim,
    Lit,
}

/// La cara de un pad: deja aire entre uno y otro.
fn pad_face(r: Rect) -> Rect {
    inset(r, 1)
}

/// Un pad del matiz `hue`: un contorno que se llena al encenderse. `head`:
/// por ahí va la secuencia. Devuelve el color para lo que lleve escrito.
pub fn pad(c: &mut Canvas, r: Rect, hue: u32, state: Pad, head: bool) -> u32 {
    let r = pad_face(r);
    let (fill, line, ink) = match state {
        Pad::Dead => (tok::WELL, tok::WELL, tok::EDGE),
        Pad::Off => (tok::PANEL_HI, tok::EDGE, tok::LABEL_DIM),
        Pad::Dim => (mix(tok::PANEL_HI, hue, 0.12), mix(tok::EDGE, hue, 0.55), mix(tok::LABEL, hue, 0.4)),
        Pad::Lit => (hue, hue, mix(hue, tok::BACK, 0.85)),
    };
    round_fill(c, r, 3, fill);
    round_frame(c, r, 3, line);
    if head {
        // Un marco grueso y claro, que se ve sobre cualquier estado.
        round_frame(c, r, 3, tok::INK);
        round_frame(c, inset(r, 1), 2, tok::INK);
    }
    ink
}

/// La marca de cada negra: una escuadra en la esquina de arriba a la
/// izquierda. `ink`: el color que devolvió [`pad`].
pub fn pad_mark(c: &mut Canvas, r: Rect, state: Pad, ink: u32) {
    let f = pad_face(r);
    let gap = if f.w >= 28 { 4 } else { 3 };
    let len = (f.w / 4).clamp(4, 9);
    let color = if state == Pad::Lit { ink } else { mix(tok::PANEL_HI, ink, 0.8) };
    c.rect(f.x + gap, f.y + gap, len, 2, color);
    c.rect(f.x + gap, f.y + gap, 2, len, color);
}

// ---------- perillas y faders ----------

/// El recorrido de una perilla: 270°, desde abajo a la izquierda.
fn turn(v: f32) -> f32 {
    (135.0 + 270.0 * v).to_radians()
}

/// Una perilla de `r` de radio contando su arco: un disco liso con su aguja
/// y, alrededor, el recorrido, lleno del color `arc` hasta `v` (0 a 1).
/// `index`: el color de la aguja.
pub fn knob(c: &mut Canvas, cx: i32, cy: i32, r: i32, v: f32, arc: u32, index: u32) {
    let v = v.clamp(0.0, 1.0);
    let middle = r as f32 - 1.0;
    let rest = mix(tok::EDGE, arc, 0.15);
    for y in -r - 1..=r + 1 {
        for x in -r - 1..=r + 1 {
            let (fx, fy) = (x as f32, y as f32);
            let cover = 1.5 - (fx.hypot(fy) - middle).abs();
            let at = (fy.atan2(fx).to_degrees() - 135.0).rem_euclid(360.0) / 270.0;
            if cover > 0.0 && at <= 1.0 {
                c.blend(cx + x, cy + y, if v > 0.0 && at <= v { arc } else { rest }, cover);
            }
        }
    }
    dial(c, cx, cy, r, v, index);
}

/// Una perilla para lo que va de a pasos: en vez del arco, un punto por paso,
/// y encendido (de `lit`) el del paso `step`. Mismo tamaño que [`knob`].
#[allow(clippy::too_many_arguments)]
pub fn knob_steps(c: &mut Canvas, cx: i32, cy: i32, r: i32, step: usize, steps: usize, lit: u32, index: u32) {
    let last = steps.max(2) - 1;
    let step = step.min(last);
    for k in 0..=last {
        let (sin, cos) = turn(k as f32 / last as f32).sin_cos();
        let (px, py) = (cos * r as f32, sin * r as f32);
        let (color, rad) = if k == step { (lit, 1.9) } else { (tok::OFF, 1.0) };
        for y in py as i32 - 3..=py as i32 + 3 {
            for x in px as i32 - 3..=px as i32 + 3 {
                c.blend(cx + x, cy + y, color, rad + 0.5 - (x as f32 - px).hypot(y as f32 - py));
            }
        }
    }
    dial(c, cx, cy, r, step as f32 / last as f32, index);
}

/// El disco de una perilla y su aguja, del centro al borde.
fn dial(c: &mut Canvas, cx: i32, cy: i32, r: i32, v: f32, index: u32) {
    let cap = r as f32 - 4.5;
    disc(c, cx, cy, cap, tok::KEY);
    let (sin, cos) = turn(v).sin_cos();
    for y in -r..=r {
        for x in -r..=r {
            let (fx, fy) = (x as f32, y as f32);
            let along = (fx * cos + fy * sin).clamp(0.0, cap);
            c.blend(cx + x, cy + y, index, 1.3 - (fx - along * cos).hypot(fy - along * sin));
        }
    }
}

/// La tapa de un fader, de `w`×`h` centrada en (`cx`, `cy`): lisa, cruzada
/// por una franja de `ink` a lo ancho, o a lo alto si el fader es horizontal.
pub fn fader_cap(c: &mut Canvas, cx: i32, cy: i32, w: i32, h: i32, across: bool, ink: u32) {
    let r = Rect { x: cx - w / 2, y: cy - h / 2, w, h };
    round_fill(c, inset(r, -1), 3, tok::GROOVE);
    round_fill(c, r, 2, mix(tok::KEY, tok::LABEL_DIM, 0.45));
    if across {
        c.rect(cx - 1, r.y, 3, r.h, ink);
    } else {
        c.rect(r.x, cy - 1, r.w, 3, ink);
    }
}

/// La ranura de un fader.
pub fn slot(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
    c.rect(x, y, w, h, tok::GROOVE);
}
