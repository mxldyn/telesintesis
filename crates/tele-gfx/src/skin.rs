//! El aspecto de telesintesis: su paleta y sus controles.
//!
//! La idea es un panel esmaltado e impreso, no una máquina de plástico: todo
//! es plano. Un fondo liso, leyendas claras y un solo color para lo que está
//! vivo (de fábrica, gris grafito y celeste; ver [`crate::palettes`]). No hay relieves, brillos ni texturas: el
//! estado de un control se lee en su relleno y en su contorno.
//!
//! - **Suelto**: relleno liso. **Apretado**: el relleno se vacía y queda el
//!   contorno. **Encendido**: un punto o una raya de color.
//! - Un color significa siempre lo mismo (ver [`tok`] y [`hue`]).

use crate::Canvas;
use crate::widgets::{Rect, text_w};

/// Los colores de la interfaz, por lo que quieren decir, en la paleta puesta
/// (ver [`crate::palettes`]).
pub mod tok {
    /// El fondo de la ventana.
    pub fn back() -> u32 {
        crate::palettes::now().back
    }
    /// El marco de un instrumento y las barras de la ventana.
    pub fn frame() -> u32 {
        crate::palettes::now().frame
    }
    /// La cara donde van los controles, y la misma un paso más clara.
    pub fn panel() -> u32 {
        crate::palettes::now().panel
    }
    pub fn panel_hi() -> u32 {
        crate::palettes::now().panel_hi
    }
    /// Un hueco para agrupar, y el de una ranura o un medidor.
    pub fn well() -> u32 {
        crate::palettes::now().well
    }
    pub fn groove() -> u32 {
        crate::palettes::now().groove
    }
    /// El fondo de una pantalla.
    pub fn screen() -> u32 {
        crate::palettes::now().screen
    }
    /// El contorno de caras y pantallas.
    pub fn edge() -> u32 {
        crate::palettes::now().edge
    }
    /// Una tecla suelta.
    pub fn key() -> u32 {
        crate::palettes::now().key
    }
    /// Títulos, y lo que está elegido.
    pub fn ink() -> u32 {
        crate::palettes::now().ink
    }
    /// Leyendas, y leyendas secundarias.
    pub fn label() -> u32 {
        crate::palettes::now().label
    }
    pub fn label_dim() -> u32 {
        crate::palettes::now().label_dim
    }
    /// La leyenda de lo que no se puede usar.
    pub fn off() -> u32 {
        crate::palettes::now().off
    }
    /// El foco y las marcas de una escala.
    pub fn focus() -> u32 {
        crate::palettes::now().focus
    }
    /// Lo que está encendido en una pantalla; y apagado, en la misma.
    pub fn lit() -> u32 {
        crate::palettes::now().lit
    }
    pub fn lit_dim() -> u32 {
        crate::palettes::now().lit_dim
    }
    /// Suena.
    pub fn go() -> u32 {
        crate::palettes::now().go
    }
    /// Graba, está callado o es un peligro.
    pub fn alert() -> u32 {
        crate::palettes::now().alert
    }
    /// La luz apagada de un medidor.
    pub fn unlit() -> u32 {
        crate::palettes::now().unlit
    }
    /// Los puntos de la cuadrícula, sobre el fondo.
    pub fn dot() -> u32 {
        crate::palettes::now().dot
    }
}

/// Los matices que distinguen grupos (pistas, máquinas).
pub mod hue {
    pub fn main() -> u32 {
        crate::palettes::now().lit
    }
    pub fn sun() -> u32 {
        crate::palettes::now().sun
    }
    pub fn leaf() -> u32 {
        crate::palettes::now().leaf
    }
    pub fn coral() -> u32 {
        crate::palettes::now().coral
    }
    pub fn aqua() -> u32 {
        crate::palettes::now().aqua
    }
    pub fn blue() -> u32 {
        crate::palettes::now().blue
    }
    pub fn indigo() -> u32 {
        crate::palettes::now().indigo
    }
    pub fn pink() -> u32 {
        crate::palettes::now().pink
    }
}

/// Fondo del renglón elegido de una lista.
pub fn cur() -> u32 {
    crate::palettes::now().cur
}
/// Fondo de algo retenido o en peligro.
pub fn hot() -> u32 {
    crate::palettes::now().hot
}
/// Una línea que separa grupos sobre la cara.
pub fn rule() -> u32 {
    tok::edge()
}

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

/// Cuánta luz da un color, de 0 a 1.
fn light(color: u32) -> f32 {
    let [r, g, b] = [16, 8, 0].map(|shift| (color >> shift & 0xff) as f32 / 255.0);
    0.2126 * r * r + 0.7152 * g * g + 0.0722 * b * b
}

/// Con qué escribir encima de un relleno: el fondo o la tinta de la paleta,
/// el que más se despega. En una paleta clara, los rellenos son oscuros.
pub fn over(fill: u32) -> u32 {
    let apart = |ink| {
        let (a, b) = (light(ink) + 0.05, light(fill) + 0.05);
        a.max(b) / a.min(b)
    };
    if apart(tok::back()) >= apart(tok::ink()) { tok::back() } else { tok::ink() }
}

/// Si la paleta puesta es clara: tinta oscura sobre un fondo claro.
pub fn is_light() -> bool {
    light(tok::back()) > light(tok::ink())
}

/// Un tono de una pantalla: su color, más o menos encendido. Sobre un fondo
/// claro lo tenue se pierde antes, y va un poco más cargado.
pub fn glass(alpha: f32) -> u32 {
    mix(tok::screen(), tok::lit(), if is_light() { alpha.powf(0.6) } else { alpha })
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

/// Cuánto dura un aviso (`notice`).
pub const NOTICE: std::time::Duration = std::time::Duration::from_millis(1600);

/// Un aviso corto encima de un pad: lleno de `color` con su palabra y, al
/// final, sólo el contorno que se va, con el pad ya a la vista.
pub fn notice(c: &mut Canvas, r: Rect, label: &str, color: u32, since: std::time::Duration) {
    let t = since.as_secs_f32() / NOTICE.as_secs_f32();
    if t >= 1.0 {
        return;
    }
    if t < 0.6 {
        round_fill(c, r, 4, color);
        crate::widgets::small_c(c, r.cx(), r.y + (r.h - 12) / 2, label, over(color));
    }
    let frame = mix(color, tok::groove(), ((t - 0.6) / 0.4).max(0.0));
    for d in 1..=2 {
        round_frame(c, Rect { x: r.x - d, y: r.y - d, w: r.w + 2 * d, h: r.h + 2 * d }, 4 + d, frame);
    }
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
    round_fill(c, r, 4, tok::frame());
    round_frame(c, r, 4, tok::edge());
}

/// La cara donde van los controles.
pub fn panel(c: &mut Canvas, r: Rect) {
    round_fill(c, r, 2, tok::panel());
}

/// Un hueco para agrupar.
pub fn well(c: &mut Canvas, r: Rect) {
    inlay(c, r, 2, tok::well());
}

/// Una zona de color `fill` recortada en la cara, con su contorno.
pub fn inlay(c: &mut Canvas, r: Rect, rad: i32, fill: u32) {
    round_fill(c, r, rad, fill);
    round_frame(c, r, rad, mix(fill, tok::edge(), 0.55));
}

/// Una pantalla.
pub fn screen(c: &mut Canvas, r: Rect) {
    inlay(c, r, 2, tok::screen());
}

/// Una hoja que se abre encima de lo demás (un menú, un diálogo): el marco,
/// despegado del fondo por un borde oscuro.
pub fn sheet(c: &mut Canvas, r: Rect) {
    shade(c, r.x - 5, r.y - 5, r.w + 10, r.h + 10, tok::groove(), 0.6);
    frame(c, r);
}

/// La barra de ayudas, al pie.
pub fn footer(c: &mut Canvas, r: Rect) {
    c.rect(r.x, r.y, r.w, r.h, tok::well());
}

/// El foco: un contorno separado del control.
pub fn focus(c: &mut Canvas, r: Rect) {
    round_frame(c, Rect { x: r.x - 4, y: r.y - 4, w: r.w + 8, h: r.h + 8 }, 5, tok::focus());
}

/// Un renglón de una lista sobre una pantalla: el elegido va con su fondo.
/// Devuelve el color del texto.
pub fn row(c: &mut Canvas, r: Rect, cur: bool) -> u32 {
    if cur {
        c.rect(r.x, r.y, r.w, r.h, self::cur());
        tok::lit()
    } else {
        glass(0.72)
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
        round_fill(c, r, rad, tok::well());
        round_frame(c, r, rad, tok::focus());
    } else {
        round_fill(c, r, rad, tok::key());
    }
    down as i32
}

/// Una tecla chica con su leyenda centrada. Trabada (`on`), la leyenda toma
/// el color `lit`.
pub fn chip_label(c: &mut Canvas, r: Rect, label: &str, on: bool, lit: u32) {
    let dy = chip(c, r, on);
    c.text(r.cx() - text_w(label) / 2, r.y + (r.h - 17) / 2 + dy, label, if on { lit } else { tok::label() });
}

/// La luz de una tecla: un punto en su esquina, apagado o de `color`.
pub fn lamp(c: &mut Canvas, key: Rect, color: Option<u32>) {
    let side = if key.h >= 34 { 5 } else { 4 };
    led(c, Rect { x: key.x + key.w - side - 5, y: key.y + 5, w: side, h: side }, color);
}

/// Una luz: apagada, o de `color`.
pub fn led(c: &mut Canvas, r: Rect, color: Option<u32>) {
    c.rect(r.x, r.y, r.w, r.h, color.unwrap_or(tok::groove()));
}

/// Una llave de sí o no: un carril con un taco que se corre a la derecha,
/// donde el carril se llena de `hue`.
pub fn switch(c: &mut Canvas, r: Rect, on: bool, hue: u32) {
    round_fill(c, r, 3, if on { mix(tok::groove(), hue, 0.6) } else { tok::groove() });
    round_frame(c, r, 3, if on { hue } else { tok::edge() });
    let cap = inset(r, 3);
    let w = (cap.w * 2 / 5).max(4);
    let x = if on { cap.x + cap.w - w } else { cap.x };
    round_fill(c, Rect { x, w, ..cap }, 1, if on { tok::ink() } else { tok::label_dim() });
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
        Pad::Dead => (tok::well(), tok::well(), tok::edge()),
        Pad::Off => (tok::panel_hi(), tok::edge(), tok::label_dim()),
        Pad::Dim => (mix(tok::panel_hi(), hue, 0.12), mix(tok::edge(), hue, 0.55), mix(tok::label(), hue, 0.4)),
        Pad::Lit => (hue, hue, mix(hue, over(hue), 0.85)),
    };
    round_fill(c, r, 3, fill);
    round_frame(c, r, 3, line);
    if head {
        // Un marco grueso y claro, que se ve sobre cualquier estado.
        round_frame(c, r, 3, tok::ink());
        round_frame(c, inset(r, 1), 2, tok::ink());
    }
    ink
}

/// La marca de cada negra: una escuadra en la esquina de arriba a la
/// izquierda. `ink`: el color que devolvió [`pad`].
pub fn pad_mark(c: &mut Canvas, r: Rect, state: Pad, ink: u32) {
    let f = pad_face(r);
    let gap = if f.w >= 28 { 4 } else { 3 };
    let len = (f.w / 4).clamp(4, 9);
    let color = if state == Pad::Lit { ink } else { mix(tok::panel_hi(), ink, 0.8) };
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
    let rest = mix(tok::edge(), arc, 0.15);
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
        let (color, rad) = if k == step { (lit, 1.9) } else { (tok::off(), 1.0) };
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
    disc(c, cx, cy, cap, tok::key());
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
    round_fill(c, inset(r, -1), 3, tok::groove());
    round_fill(c, r, 2, mix(tok::key(), tok::label_dim(), 0.45));
    if across {
        c.rect(cx - 1, r.y, 3, r.h, ink);
    } else {
        c.rect(r.x, cy - 1, r.w, 3, ink);
    }
}

/// La ranura de un fader.
pub fn slot(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
    c.rect(x, y, w, h, tok::groove());
}
