//! Pantalla principal: el lienzo de máquinas arriba y el mixer abajo, dibujados
//! con píxeles. El foco se mueve con flechas o con el ratón.

use crate::{App, View};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::cell::Cell;
use std::time::{Duration, Instant};
use tele_gfx::skin::{self, hue, tok};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
pub(crate) use tele_gfx::widgets::{Rect, col, focus_frame, text, text_c, text_r, text_w};
use tele_ui::{HostView, TileIo};
use tele_ui::i18n::t;

/// Canales del mixer (fijos; el usuario no agrega).
pub const CHANNELS: usize = 16;
/// Cuánto queda encendido un indicador MIDI después de un mensaje.
const MIDI_FLASH: Duration = Duration::from_millis(120);

/// Un indicador de actividad: recuerda cuántos mensajes llevaba contados el
/// motor y cuándo vio cambiar la cuenta por última vez.
#[derive(Default)]
pub(crate) struct Led(Cell<(u64, Option<Instant>)>);

impl Led {
    /// Con la cuenta de ahora, si está encendido: lo prende cada mensaje
    /// nuevo y se apaga solo al rato.
    pub(crate) fn lit(&self, count: u64, now: Instant) -> bool {
        let (seen, at) = self.0.get();
        let at = if count != seen { Some(now) } else { at };
        self.0.set((count, at));
        at.is_some_and(|at| now.duration_since(at) < MIDI_FLASH)
    }
}

/// El principal, donde se pide un número de canal.
pub(crate) const MASTER: usize = tele_engine::mixer::MASTER;

/// Tamaño de la miniatura de casi toda máquina: seis entran (tres por dos)
/// en la ventana de 1200×800. Las de teletrack, teledrumz y telefemme son más grandes.
pub(crate) const TILE: (i32, i32) = (376, 200);

/// Tamaño, color y descripción de cada máquina en el lienzo.
pub(crate) fn kind(name: &str) -> (i32, i32, u32, &'static str) {
    // `teletrack-2` es una teletrack más.
    let (w, h) = TILE;
    match crate::fleet::kind_of(name) {
        "teletrack" => (teletrack::TILE_SIZE.0, teletrack::TILE_SIZE.1, hue::main(), "desc.teletrack"),
        "vst" => (televst::TILE_SIZE.0, televst::TILE_SIZE.1, hue::indigo(), "desc.vst"),
        "teledrumz" => (teledrumz::TILE_SIZE.0, teledrumz::TILE_SIZE.1, hue::leaf(), "desc.teledrumz"),
        "telefemme" => (telefemme::TILE_SIZE.0, telefemme::TILE_SIZE.1, hue::pink(), "desc.telefemme"),
        "teletaur" => (teletaur::TILE_SIZE.0, teletaur::TILE_SIZE.1, hue::coral(), "desc.teletaur"),
        _ => (w, h, col::fg(), "desc.external"),
    }
}

/// El cuadro de la miniatura de una máquina puesta en `at` del lienzo.
fn tile_rect(name: &str, at: [i32; 2]) -> Rect {
    let (w, h, ..) = kind(name);
    Rect { x: at[0], y: at[1], w, h }
}

/// Nombre corto para la etiqueta del canal: TRACK, DRUMZ…
pub(crate) fn short(name: &str, max: usize) -> String {
    name.strip_prefix("tele").unwrap_or(name).to_uppercase().chars().take(max).collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Focus {
    Machine(usize),
    Plus,
    Channel(usize),
    Master,
}

/// Las miniaturas se acomodan de a tanto al arrastrarlas.
const SNAP: i32 = 8;
/// Lo más arriba y a la izquierda que llega una miniatura en el lienzo.
const TILE_MIN: [i32; 2] = [8, 28];
/// El botón de agregar máquina: su alto y su margen contra la esquina.
const PLUS_H: i32 = 26;
const PLUS_GAP: i32 = 12;
/// Cuánto corre el lienzo una línea de rueda.
const WHEEL_STEP: f32 = 32.0;
/// Arrastrando una miniatura, a esta distancia del borde el lienzo se corre
/// solo, de a tanto por cuadro.
const EDGE: i32 = 24;
const EDGE_STEP: i32 = 12;

/// El lugar de la grilla más cercano donde puede ir una miniatura.
fn snap(x: i32, y: i32) -> [i32; 2] {
    let to = |v: i32, base: i32| (v - base + SNAP / 2).div_euclid(SNAP) * SNAP + base;
    [to(x, 0).max(TILE_MIN[0]), to(y, 4).max(TILE_MIN[1])]
}

/// Un lugar para una miniatura nueva de ese tamaño: el primero, en filas de
/// las que entren en un lienzo de `w` de ancho, donde no pise a las que ya
/// están ni se salga por la derecha (salvo en la primera columna).
fn free_place(placed: &[Rect], size: (i32, i32), w: i32) -> [i32; 2] {
    let cols = ((w - 16) / (TILE.0 + 16)).max(1);
    let fits = |p: &[i32; 2]| {
        let inside = p[0] == 16 || p[0] + size.0 <= w - 16;
        inside && !placed.iter().any(|q| p[0] < q.x + q.w && q.x < p[0] + size.0 && p[1] < q.y + q.h && q.y < p[1] + size.1)
    };
    // En cada fila se prueban las columnas de la grilla y también el lugar
    // pegado a la derecha de cada miniatura (no todas miden lo mismo).
    let mut xs: Vec<i32> = (0..cols).map(|k| 16 + k * (TILE.0 + 16)).chain(placed.iter().map(|q| q.x + q.w + 16)).collect();
    xs.sort_unstable();
    (0..).flat_map(|row| xs.iter().map(move |&x| [x, 44 + row * (TILE.1 + 20)])).find(fits).unwrap_or([16, 44])
}

/// Las miniaturas en el orden en que se leen: por filas, de izquierda a
/// derecha. Es de la misma fila la que empieza antes de la mitad de la
/// primera: a mano no quedan alineadas justo.
fn reading_order(tiles: &[Rect]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..tiles.len()).collect();
    left.sort_by_key(|&i| (tiles[i].y, tiles[i].x));
    let mut out = Vec::new();
    while let Some(&first) = left.first() {
        let end = tiles[first].y + tiles[first].h / 2;
        let (mut row, rest): (Vec<usize>, Vec<usize>) = left.iter().partition(|&&i| i == first || tiles[i].y < end);
        row.sort_by_key(|&i| tiles[i].x);
        out.append(&mut row);
        left = rest;
    }
    out
}

/// Dónde cae cada cosa para una ventana de `w`×`h`.
struct Layout {
    /// Las miniaturas, ya corridas por el scroll: pueden caer fuera de `view`.
    tiles: Vec<Rect>,
    /// El botón de agregar máquina, fijo en la esquina de abajo a la derecha.
    plus: Rect,
    /// El lienzo de máquinas: entre la barra de arriba y el mixer.
    view: Rect,
    mixer_y: i32,
    strips: [Rect; CHANNELS],
    master: Rect,
}

impl Layout {
    /// `places`: dónde está cada miniatura en el lienzo y cuánto mide;
    /// `scroll`: cuánto está corrido el lienzo.
    #[cfg(test)]
    fn new(places: &[Rect], scroll: (i32, i32), w: i32, h: i32) -> Self {
        Self::with(places, scroll, w, h, MixView::Full)
    }

    /// Según la vista del mixer: colapsado queda sólo la etiqueta de cada canal, y el
    /// lienzo se queda con el resto.
    fn with(places: &[Rect], scroll: (i32, i32), w: i32, h: i32, mix: MixView) -> Self {
        // El mixer toma ~37% del alto; el lienzo, el resto.
        let mixer_h = match mix {
            MixView::Full => (h * 37 / 100).max(296),
            MixView::Knobs => KNOBS_H,
            MixView::Collapsed => COLLAPSED_H,
        };
        let mixer_y = h - 24 - mixer_h;
        let view = Rect { x: 0, y: 25, w, h: mixer_y - 6 - 25 };
        let tiles = places.iter().map(|p| Rect { x: p.x - scroll.0, y: p.y - scroll.1, ..*p }).collect();
        let pw = text_w(t("add_machine")) + 38;
        let plus = Rect { x: w - 16 - pw, y: view.y + view.h - PLUS_GAP - PLUS_H, w: pw, h: PLUS_H };
        let master_w = (w * 85 / 1000).max(108);
        let pitch = (w - 24 - master_w - 12) / CHANNELS as i32;
        let strips = std::array::from_fn(|i| Rect { x: 12 + i as i32 * pitch, y: mixer_y, w: pitch - 4, h: mixer_h });
        let master = Rect { x: w - 12 - master_w, y: mixer_y, w: master_w, h: mixer_h };
        Self { tiles, plus, view, mixer_y, strips, master }
    }

    /// Qué hay bajo el puntero. En el lienzo, el + va encima de todo; después
    /// la miniatura `top` y las demás, de la última a la primera (como se
    /// dibujan).
    fn focus_at(&self, x: i32, y: i32, top: Option<usize>) -> Option<Focus> {
        if self.view.contains(x, y) {
            if self.plus.contains(x, y) {
                return Some(Focus::Plus);
            }
            let hit = |i: &usize| self.tiles.get(*i).is_some_and(|r| r.contains(x, y));
            return top.into_iter().chain((0..self.tiles.len()).rev()).find(hit).map(Focus::Machine);
        }
        if let Some(i) = self.strips.iter().position(|r| r.contains(x, y)) {
            return Some(Focus::Channel(i));
        }
        self.master.contains(x, y).then_some(Focus::Master)
    }

    /// El orden en que se dibujan las miniaturas: `top` al final, encima.
    fn order(&self, top: Option<usize>) -> Vec<usize> {
        let top = top.filter(|t| *t < self.tiles.len());
        (0..self.tiles.len()).filter(|i| Some(*i) != top).chain(top).collect()
    }
}

/// El volumen que es 0 dB: el fader en la marca larga.
pub(crate) const UNITY: i32 = 100;

/// Zona del fader dentro de una tira: (y de arriba, alto).
fn fader_span(r: &Rect) -> (i32, i32) {
    (r.y + 92, r.h - 122)
}

/// Cómo se ve el mixer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum MixView {
    /// Entero: pan y envíos, y el fader con su medidor a lo alto.
    Full,
    /// Perillas: el ecualizador en columna y más grande, con sus cruces; el
    /// fader y el medidor, acostados.
    Knobs,
    /// Sólo la etiqueta de cada canal.
    Collapsed,
}

/// Alto del mixer en la vista de perillas.
const KNOBS_H: i32 = 350;

/// Una perilla de una tira: su número (0 = pan, 1 y 2 = envíos, 4 a 6 =
/// graves, medios y agudos, 7 y 8 = los cruces), leyenda, centro y radio.
struct StripKnob {
    knob: usize,
    label: &'static str,
    x: i32,
    y: i32,
    rad: i32,
}

/// Las perillas de una tira, según la vista.
fn strip_knobs(r: &Rect, mix: MixView) -> Vec<StripKnob> {
    let k = |knob, label, x, y, rad| StripKnob { knob, label, x: r.x + x, y: r.y + y, rad };
    let (mid, left, right) = (r.w / 2, r.w / 4 + 1, r.w * 3 / 4 - 1);
    let small = (r.w / 6 - 2).min(10) + 1;
    let row = |y: i32| [k(0, "pan", r.w / 6, y, small), k(1, "a", r.w * 3 / 6, y, small), k(2, "b", r.w * 5 / 6, y, small)];
    match mix {
        MixView::Full => row(52).into(),
        MixView::Knobs => {
            let eq = [k(6, "high", mid, 59, 18), k(5, "mid", mid, 115, 18), k(4, "low", mid, 171, 18)];
            eq.into_iter().chain([k(7, "", left, 218, 10), k(8, "", right, 218, 10)]).chain(row(258)).collect()
        }
        MixView::Collapsed => Vec::new(),
    }
}

/// La perilla de la tira que cae bajo el puntero (con su leyenda).
fn strip_knob_at(r: &Rect, mix: MixView, x: i32, y: i32) -> Option<usize> {
    strip_knobs(r, mix).into_iter().find(|k| (x - k.x).abs() <= k.rad + 4 && y >= k.y - k.rad - 3 && y <= k.y + k.rad + 16).map(|k| k.knob)
}

/// El fader acostado de la vista de perillas: (x de la izquierda, largo, y).
fn hfader_span(r: &Rect) -> (i32, i32, i32) {
    (r.x + 12, r.w - 24, r.y + 312)
}

/// Los Hz de un cruce, para leerlos bajo su perilla.
fn cross_label(value: u8, center: f32) -> String {
    let hz = tele_engine::mixer::eq_cross_hz(value, center);
    if hz >= 1000.0 { format!("{:.1}k", hz / 1000.0) } else { format!("{hz:.0}") }
}

fn solo_box(r: &Rect) -> Rect {
    Rect { x: r.x + r.w - 19, y: r.y + r.h - 22, w: 16, h: 18 }
}

/// La tecla de mute, a la izquierda de la de solo.
fn mute_box(r: &Rect) -> Rect {
    Rect { x: r.x + r.w - 37, y: r.y + r.h - 22, w: 16, h: 18 }
}

/// Pico lineal → posición 0..1 del medidor: 0 dB cae en 0.9 (arriba, rojo).
pub(crate) fn meter_pos(peak: f64) -> f32 {
    if peak <= 0.0 {
        return 0.0;
    }
    (((20.0 * peak.log10()) + 54.0) / 60.0).clamp(0.0, 1.0) as f32
}

pub(crate) fn db(volume: u8) -> String {
    if volume == 0 { "-inf".into() } else { format!("{:+.1}", 20.0 * (volume as f32 / 100.0).log10()) }
}

/// Arrastre en curso: un fader, o una perilla (0 = pan, 1 = envío A,
/// 2 = envío B, 3 = ganancia de entrada) desde el punto y el valor donde se
/// la agarró.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Drag {
    Fader(usize),
    Knob { ch: usize, knob: usize, x: i32, y: i32, start: i32 },
}

/// Cuánto del borde del lienzo agarra su barra.
const BAR_REACH: i32 = 9;

/// Una barra del lienzo: dónde empieza su parte llena, cuánto mide, cuánto
/// puede moverse y cuánto corre el lienzo en total.
#[derive(Clone, Copy)]
struct Bar {
    at: i32,
    len: i32,
    travel: i32,
    max: i32,
}

/// Lo que el ratón tiene agarrado en el lienzo de máquinas.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Grab {
    /// La miniatura `i`, tomada a `off` de su esquina. No se mueve hasta que
    /// el puntero (`at`) se aleja de donde la tomaron (`from`); soltarla sin
    /// haberla movido abre la máquina si `open`.
    Tile { i: usize, off: (i32, i32), from: (i32, i32), at: (i32, i32), moved: bool, open: bool },
    /// El fondo: corre el lienzo. Dónde lo tomaron y con qué scroll.
    Pan { from: (i32, i32), scroll: (i32, i32) },
    /// La barra que dice qué parte del lienzo se ve: la de abajo o la del costado.
    Bar { side: bool, from: i32, scroll: i32 },
}

pub struct Home {
    pub focus: Focus,
    /// Cómo se ve el mixer (Tab pasa a la siguiente).
    pub(crate) mix: MixView,
    /// La última perilla de una tira que se tocó con el ratón (canal y
    /// perilla): ⌫ la vuelve a su lugar.
    pub(crate) touched: Option<(usize, usize)>,
    /// Cuánto está corrido el lienzo de máquinas.
    pub(crate) scroll: (i32, i32),
    /// Lo que falta para un píxel al deslizar de costado.
    swipe: f32,
    /// La miniatura que va encima de las demás: la última que se tocó.
    top: Option<usize>,
    /// Lo agarrado en el lienzo: una miniatura que se mueve, o el fondo.
    grab: Option<Grab>,
    /// Hay que correr el lienzo hasta que se vea la miniatura del foco.
    pub(crate) reveal: bool,
    /// Último foco en el lienzo, para volver desde el mixer con esc.
    last_tile: Focus,
    /// Lo que sale de cada canal (y del principal): izquierda, derecha.
    meters: [[f32; 2]; CHANNELS + 1],
    /// Lo que entra a cada canal (el medidor de la miniatura de su máquina).
    in_meters: [f32; CHANNELS + 1],
    /// Menú de tipos de máquina para agregar: el elegido y dónde cuelga.
    pub(crate) add_menu: Option<(usize, i32, i32)>,
    /// En qué nivel está ese menú y su primera fila a la vista.
    add_level: AddLevel,
    add_top: usize,
    /// Pidieron eliminar la máquina (número): esperando que confirmen.
    pub(crate) confirm: Option<usize>,
    /// La máquina cuya miniatura agarró el ratón (recibe lo que sigue hasta soltar).
    tile_drag: Option<usize>,
    /// Último clic en la cabecera de una máquina: dos seguidos la abren.
    header_click: Option<(usize, std::time::Instant)>,
    /// Lo que se está arrastrando con el ratón.
    pub(crate) drag: Option<Drag>,
    /// Tecla mantenida: con ella las flechas mueven esa perilla
    /// (0 = pan con `p`, 1 = envío A con `a`, 2 = envío B con `b`).
    pub(crate) held: Option<usize>,
    size: (i32, i32),
    /// Menú abierto para elegir el canal de una máquina: cuál, y dónde cuelga.
    pub(crate) menu: Option<(usize, i32, i32)>,
}

/// En la cabecera de una máquina: la etiqueta de su canal (abre el menú) y
/// el cuadradito (mutea el canal).
/// `midi`: la máquina tiene además el cuadradito que calla su MIDI, a la
/// derecha del de mute, que se corre con la etiqueta para hacerle lugar.
fn tile_tag(r: &Rect, midi: bool) -> Rect {
    Rect { x: r.x + r.w - 104 - if midi { MIDI_SQ } else { 0 }, y: r.y + 1, w: 82, h: 19 }
}

/// Lo que ocupa el cuadradito del MIDI en la cabecera, y su color.
/// Las teclas que mutean los dieciséis canales: la fila de números y, para
/// los últimos seis, la de `q` a `y`.
const MUTE_KEYS: [char; CHANNELS] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0', 'q', 'w', 'e', 'r', 't', 'y'];
const MIDI_SQ: i32 = 16;
/// Alto del mixer colapsado: la etiqueta de cada canal y nada más.
const COLLAPSED_H: i32 = 38;
fn midi_color() -> u32 {
    hue::indigo()
}

/// El cuadradito que calla el MIDI de la máquina: el último de la cabecera.
fn tile_midi(r: &Rect) -> Rect {
    Rect { x: r.x + r.w - 19, y: r.y + 1, w: 18, h: 19 }
}

/// Lo que queda del cuadro de una máquina bajo su cabecera.
fn tile_body(r: &Rect) -> Rect {
    Rect { x: r.x + 1, y: r.y + 21, w: r.w - 2, h: r.h - 22 }
}

/// El que mutea su canal: el último, o antes del de MIDI si la máquina lo tiene.
fn tile_mute(r: &Rect, midi: bool) -> Rect {
    if midi { Rect { x: r.x + r.w - 21 - MIDI_SQ, y: r.y + 1, w: 18, h: 19 } } else { Rect { x: r.x + r.w - 21, y: r.y + 1, w: 20, h: 19 } }
}

/// La luz de uno de esos cuadraditos, en su lugar.
fn tile_led(zone: Rect) -> Rect {
    Rect { x: zone.x + 6, y: zone.y + 6, w: 8, h: 8 }
}

const ADD_W: i32 = 360;
const ADD_ROW: i32 = 36;
/// Alto de las filas de las listas de marcas y de instrumentos.
const ADD_LINE: i32 = 20;

/// El nivel del menú de agregar: los tipos de máquina o, adentro de «vst
/// machine», las marcas de instrumentos y los de una marca.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum AddLevel {
    #[default]
    Kinds,
    Vendors,
    Plugins(usize),
}

/// Lo que hace una fila del menú de agregar.
#[derive(Clone, PartialEq, Debug)]
enum AddAct {
    /// Agrega una máquina de ese tipo.
    Kind(&'static str),
    /// Todavía no se puede.
    Soon,
    Go(AddLevel),
    /// Agrega una máquina VST con ese instrumento del catálogo.
    Vst(usize),
    Note,
}

/// Una fila del menú de agregar: nombre, aclaración, color y qué hace.
struct AddItem {
    name: String,
    note: String,
    color: u32,
    act: AddAct,
}

/// El menú de tipos de máquina, colgado de `anchor` sin salirse de la ventana.
fn add_rect(anchor: (i32, i32), size: (i32, i32)) -> Rect {
    // Los tipos de máquina o, adentro de «vst machine», una lista del mismo alto.
    let h = 28 + crate::fleet::KINDS.len() as i32 * ADD_ROW + 8;
    Rect { x: anchor.0.clamp(8, (size.0 - ADD_W - 8).max(8)), y: anchor.1.min(size.1 - h - 28).max(28), w: ADD_W, h }
}

/// La ventana de confirmar que se elimina una máquina, centrada.
fn confirm_rect(size: (i32, i32)) -> Rect {
    let (w, h) = (460.min(size.0 - 16), 140);
    Rect { x: (size.0 - w) / 2, y: (size.1 - h) / 2, w, h }
}

/// Sus dos botones: eliminar y cancelar.
fn confirm_buttons(r: Rect) -> (Rect, Rect) {
    let bw = (r.w - 60) / 2;
    (Rect { x: r.x + 20, y: r.y + r.h - 44, w: bw, h: 28 }, Rect { x: r.x + r.w - 20 - bw, y: r.y + r.h - 44, w: bw, h: 28 })
}

const MENU_ROW: i32 = 18;
const MENU_W: i32 = 208;

/// Filas del menú de canal: la primera es "ninguno", después los canales.
fn menu_rect(anchor: (i32, i32), size: (i32, i32)) -> Rect {
    let h = (CHANNELS as i32 + 1) * MENU_ROW + 8;
    Rect { x: (anchor.0 - MENU_W).clamp(8, (size.0 - MENU_W - 8).max(8)), y: anchor.1.min(size.1 - h - 28).max(28), w: MENU_W, h }
}

impl Home {
    pub fn new(machines: usize) -> Self {
        let focus = if machines > 0 { Focus::Machine(0) } else { Focus::Plus };
        Self { focus, mix: MixView::Full, touched: None, scroll: (0, 0), swipe: 0.0, top: None, grab: None, reveal: false, last_tile: focus, meters: [[0.0; 2]; CHANNELS + 1], in_meters: [0.0; CHANNELS + 1], add_menu: None, add_level: AddLevel::Kinds, add_top: 0, confirm: None, tile_drag: None, header_click: None, drag: None, held: None, size: (1200, 800), menu: None }
    }

    /// La miniatura `i` pasa encima de las demás y el lienzo se corre hasta
    /// que se vea.
    pub(crate) fn show_tile(&mut self, i: usize) {
        (self.top, self.reveal) = (Some(i), true);
    }

    /// Las máquinas cambiaron: nada de lo que el ratón tenía vale.
    pub(crate) fn forget_tiles(&mut self) {
        (self.top, self.grab, self.tile_drag, self.header_click) = (None, None, None, None);
    }
}

// ---------- primitivas ----------

/// Medidor de segmentos: verde, amarillo desde -12 dB, rojo sobre 0 dB.
pub(crate) fn meter(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, level: f32) {
    let n = h / 4;
    skin::inlay(c, Rect { x: x - 2, y: y - 2, w: w + 4, h: h + 3 }, 2, tok::groove());
    for i in 0..n {
        let pos = i as f32 / n as f32;
        let (on, off) = col::meter()[if pos >= 0.9 { 2 } else if pos >= 0.7 { 1 } else { 0 }];
        c.rect(x, y + h - 4 - i * 4, w, 3, if level > 0.0 && pos < level { on } else { off });
    }
}

/// Un medidor acostado: crece hacia la derecha.
fn hmeter(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, level: f32) {
    let n = w / 4;
    skin::inlay(c, Rect { x: x - 2, y: y - 1, w: n * 4 + 3, h: h + 2 }, 1, tok::groove());
    for i in 0..n {
        let pos = i as f32 / n as f32;
        let (on, off) = col::meter()[if pos >= 0.9 { 2 } else if pos >= 0.7 { 1 } else { 0 }];
        c.rect(x + i * 4, y, 3, h, if level > 0.0 && pos < level { on } else { off });
    }
}

/// Un fader acostado: de `x` (mínimo) a `x + w` (máximo), con la marca de 0 dB.
fn hfader(c: &mut Canvas, x: i32, y: i32, w: i32, pos: f32, cap: u32) {
    let unity = x + (100.0 / 127.0 * w as f32).round() as i32;
    c.rect(unity, y - 9, 1, 5, tok::focus());
    skin::slot(c, x - 4, y - 1, w + 9, 4);
    let cx = x + (pos * w as f32).round() as i32;
    skin::fader_cap(c, cx, y + 1, 13, 18, true, cap);
}

pub(crate) fn fader(c: &mut Canvas, x: i32, y: i32, h: i32, pos: f32, cap_w: i32, cap: u32) {
    let tick = skin::mix(tok::panel(), tok::label(), 0.25);
    for k in 0..=8 {
        let ty = y + k * h / 8;
        c.rect(x - 16, ty, 5, 1, tick);
    }
    // La marca impresa es la unidad (0 dB): volumen 100 de 127.
    let unity = y + ((1.0 - 100.0 / 127.0) * h as f32).round() as i32;
    c.rect(x - 16, unity, 9, 1, tok::focus());
    skin::slot(c, x - 1, y - 4, 4, h + 9);
    let cy = y + ((1.0 - pos) * h as f32).round() as i32;
    skin::fader_cap(c, x + 1, cy, cap_w, 15, false, cap);
}

impl App {
    /// Dónde está la miniatura de cada máquina en el lienzo, y cuánto mide.
    fn tile_places(&self) -> Vec<Rect> {
        self.instances.iter().map(|i| tile_rect(&i.id, self.setup.tiles.get(&i.id).copied().unwrap_or([16, 44]))).collect()
    }

    fn layout(&self) -> Layout {
        Layout::with(&self.tile_places(), self.home.scroll, self.home.size.0, self.home.size.1, self.home.mix)
    }

    /// Las miniaturas sin lugar (una máquina nueva, un proyecto de antes)
    /// reciben el primero libre; las de máquinas que ya no están se olvidan.
    pub(crate) fn settle_tiles(&mut self) {
        let ids: Vec<String> = self.instances.iter().map(|i| i.id.clone()).collect();
        let before = self.setup.tiles.len();
        self.setup.tiles.retain(|id, _| ids.contains(id));
        let mut changed = self.setup.tiles.len() != before;
        for id in ids {
            if !self.setup.tiles.contains_key(&id) {
                let placed: Vec<Rect> = self.setup.tiles.iter().map(|(other, at)| tile_rect(other, *at)).collect();
                let (w, h, ..) = kind(&id);
                self.setup.tiles.insert(id, free_place(&placed, (w, h), self.home.size.0));
                changed = true;
            }
        }
        if changed {
            self.history_absorb_tiles();
        }
    }

    /// Hasta dónde se puede correr el lienzo: lo que las miniaturas se pasan
    /// de la vista (abajo, con lugar para sacarlas de atrás del +).
    fn scroll_max(&self, lay: &Layout) -> (i32, i32) {
        let places = self.tile_places();
        let right = places.iter().map(|p| p.x + p.w + 16).max().unwrap_or(0);
        let bottom = places.iter().map(|p| p.y + p.h + PLUS_GAP * 2 + PLUS_H).max().unwrap_or(0);
        ((right - lay.view.w).max(0), (bottom - lay.view.y - lay.view.h).max(0))
    }

    /// Corre el lienzo hasta ahí, o hasta donde llegue.
    fn scroll_to(&mut self, x: i32, y: i32) {
        let max = self.scroll_max(&self.layout());
        self.home.scroll = (x.clamp(0, max.0), y.clamp(0, max.1));
    }

    /// La miniatura agarrada sigue al puntero, de a pasos de la grilla.
    fn move_grabbed(&mut self) {
        let Some(Grab::Tile { i, off, at, .. }) = self.home.grab else { return };
        let Some(id) = self.instances.get(i).map(|m| m.id.clone()) else { return };
        let (sx, sy) = self.home.scroll;
        self.setup.tiles.insert(id, snap(at.0 + sx - off.0, at.1 + sy - off.1));
    }

    /// Antes de dibujar: el lienzo se corre para mostrar la miniatura del
    /// foco si lo pidieron, sigue a la que se arrastra contra un borde y no
    /// queda corrido más allá de lo que hay.
    fn settle_scroll(&mut self) {
        let lay = self.layout();
        let v = lay.view;
        if std::mem::take(&mut self.home.reveal)
            && let Focus::Machine(i) = self.home.focus
            && let Some(p) = self.tile_places().get(i)
        {
            let (sx, sy) = self.home.scroll;
            let x = sx.max(p.x + p.w + 16 - v.w).min(p.x - 16);
            let y = sy.max(p.y + p.h + PLUS_GAP - v.y - v.h).min(p.y - v.y - 3);
            self.home.scroll = (x.max(0), y.max(0));
        }
        match self.home.grab {
            Some(Grab::Tile { at, moved: true, .. }) => {
                let pull = |p: i32, lo: i32, hi: i32| if p >= hi - EDGE { EDGE_STEP } else if p < lo + EDGE { -EDGE_STEP } else { 0 };
                let (sx, sy) = self.home.scroll;
                let to = ((sx + pull(at.0, v.x, v.x + v.w)).max(0), (sy + pull(at.1, v.y, v.y + v.h)).max(0));
                if to != self.home.scroll {
                    self.home.scroll = to;
                    self.move_grabbed();
                }
            }
            Some(_) => {}
            None => {
                let (sx, sy) = self.home.scroll;
                self.scroll_to(sx, sy);
            }
        }
    }

    pub(crate) fn set_volume(&mut self, ch: usize, value: i32) {
        if ch <= MASTER {
            self.chan_mut(ch).volume = value.clamp(0, 127) as u8;
            self.push_levels(ch);
        }
    }

    pub(crate) fn volume(&self, ch: usize) -> i32 {
        self.chan(ch).volume as i32
    }

    pub(crate) fn knob_value(&self, ch: usize, knob: usize) -> i32 {
        let c = self.chan(ch);
        *c.clone().knob_mut(knob) as i32
    }

    /// Vuelve una perilla de la tira a su lugar: el medio, o cero los envíos.
    pub(crate) fn reset_strip_knob(&mut self, ch: usize, knob: usize) {
        if ch < MASTER {
            *self.chan_mut(ch).knob_mut(knob) = if knob == 1 || knob == 2 { 0 } else { 64 };
            self.push_levels(ch);
        }
    }

    /// Agarra una perilla con el ratón.
    pub(crate) fn grab_knob(&mut self, ch: usize, knob: usize, e: &MouseEvent) {
        self.home.touched = Some((ch, knob));
        self.home.drag = Some(Drag::Knob { ch, knob, x: e.x, y: e.y, start: self.knob_value(ch, knob) });
    }

    /// Sigue el arrastre de una perilla: hacia arriba o a la derecha sube.
    /// Devuelve si había una agarrada.
    pub(crate) fn drag_knob(&mut self, e: &MouseEvent) -> bool {
        let Some(Drag::Knob { ch, knob, x, y, start }) = self.home.drag else { return false };
        let mut value = (start + (e.x - x) - (e.y - y)).clamp(0, 127);
        // El pan y el ecualizador se pegan al centro y la ganancia, a 0 dB.
        if ((knob == 0 || knob >= 4) && (value - 64).abs() <= 3) || (knob == 3 && (value - 64).abs() <= 2) {
            value = 64;
        }
        *self.chan_mut(ch).knob_mut(knob) = value as u8;
        self.push_levels(ch);
        true
    }

    /// Mueve una perilla del canal: 0 = pan, 1 = envío A, 2 = envío B,
    /// 3 = ganancia de entrada (la única que tiene el principal), 4, 5 y 6 =
    /// graves, medios y agudos del ecualizador.
    pub(crate) fn turn_knob(&mut self, ch: usize, knob: usize, delta: i32) {
        if ch > MASTER || (ch == MASTER && knob != 3) {
            return;
        }
        let c = self.chan_mut(ch);
        if knob == 0 || knob >= 3 {
            let field = c.knob_mut(knob);
            let before = *field as i32;
            let mut value = (before + delta).clamp(0, 127);
            // El centro (64: pan al medio, ganancia en 0 dB) es un tope: no se lo saltea.
            if (before < 64 && value > 64) || (before > 64 && value < 64) || (value - 64).abs() < delta.abs().min(3) {
                value = 64;
            }
            *field = value as u8;
        } else {
            let v = c.send_mut(knob - 1);
            *v = (*v as i32 + delta).clamp(0, 127) as u8;
        }
        self.push_levels(ch);
    }

    /// Solo: mientras haya alguno, sólo suenan esos canales (y sus retornos).
    pub(crate) fn toggle_solo(&mut self, ch: usize) {
        if ch < CHANNELS {
            let c = &mut self.setup.channels[ch];
            c.solo = !c.solo;
            for i in 0..CHANNELS {
                self.push_levels(i);
            }
        }
    }

    /// Manda la máquina `machine` al canal `to` (`None` = a ninguno). El
    /// canal elegido deja lo que tuviera; el anterior queda libre.
    pub(crate) fn assign_machine(&mut self, machine: usize, to: Option<usize>) {
        let name = self.instances[machine].id.clone();
        for c in self.setup.channels.iter_mut().filter(|c| c.input == name) {
            c.input.clear();
        }
        if let Some(ch) = to.filter(|&ch| ch < CHANNELS) {
            self.setup.channels[ch].input = name;
        }
        // El ruteo cambia a quién deja sonar un solo.
        for ch in 0..CHANNELS {
            self.push_routing(ch);
            self.push_levels(ch);
        }
    }

    /// El menú de canal de una máquina, encima de todo: una hoja con la lista
    /// de canales en un visor.
    fn draw_channel_menu(&self, c: &mut Canvas) {
        let Some((machine, x, y)) = self.home.menu else { return };
        let r = menu_rect((x, y), self.home.size);
        let name = self.instances[machine].id.clone();
        let current = self.channel_of(&name);
        skin::sheet(c, r);
        skin::screen(c, Rect { x: r.x + 2, y: r.y + 2, w: r.w - 4, h: r.h - 5 });
        for row in 0..=CHANNELS {
            let ry = r.y + 4 + row as i32 * MENU_ROW;
            let ch = row.checked_sub(1);
            let on = ch == current;
            // El canal que tiene: su renglón encendido, con la raya del matiz
            // de la máquina.
            let ink = skin::row(c, Rect { x: r.x + 3, y: ry, w: r.w - 6, h: MENU_ROW - 1 }, on);
            if on {
                c.rect(r.x + 4, ry + 2, 2, MENU_ROW - 5, kind(&name).2);
            }
            let (label, who) = match ch {
                None => ("—".to_string(), String::new()),
                Some(ch) => (format!("ch {:02}", ch + 1), self.setup.channels[ch].input.clone()),
            };
            text(c, r.x + 10, ry + 1, &label, ink);
            let who: String = who.chars().take(16).collect();
            text(c, r.x + 66, ry + 1, &who, skin::mix(tok::screen(), ink, 0.6));
        }
    }

    /// El menú para elegir qué máquina agregar, encima de todo: una hoja con
    /// los tipos en un visor.
    fn draw_add_menu(&self, c: &mut Canvas) {
        let Some((cursor, x, y)) = self.home.add_menu else { return };
        let r = add_rect((x, y), self.home.size);
        skin::sheet(c, r);
        skin::spaced(c, r.x + 10, r.y + 5, "add a machine", 1, tok::ink());
        text_r(c, r.x + r.w - 10, r.y + 5, &format!("{}/{}", self.machines.len(), tele_engine::MACHINE_SLOTS), tok::label_dim());
        skin::screen(c, Rect { x: r.x + 3, y: r.y + 25, w: r.w - 6, h: r.h - 29 });
        let items = self.add_items();
        if self.home.add_level != AddLevel::Kinds {
            // Marcas o instrumentos: una lista de filas finas, que corre.
            let fit = self.add_fit();
            let top = self.home.add_top.min(items.len().saturating_sub(fit));
            if items.len() > fit {
                text_r(c, r.x + r.w - 96, r.y + 5, &format!("{}-{} / {}", top + 1, (top + fit).min(items.len()), items.len()), tok::label_dim());
            }
            for (line, (i, item)) in items.iter().enumerate().skip(top).take(fit).enumerate() {
                let row = Rect { x: r.x + 4, y: r.y + 28 + line as i32 * ADD_LINE, w: r.w - 8, h: ADD_LINE - 1 };
                let ink = skin::row(c, row, i == cursor);
                let ink = if item.act == AddAct::Note { skin::mix(tok::screen(), ink, 0.5) } else { ink };
                let room = ((row.w - 24 - text_w(&item.note)) / 8).max(4) as usize;
                let shown: String = item.name.to_lowercase().chars().take(room).collect();
                text(c, row.x + 8, row.y + 1, &shown, ink);
                text_r(c, row.x + row.w - 8, row.y + 1, &item.note, skin::mix(tok::screen(), ink, 0.55));
            }
            return;
        }
        for (i, item) in items.iter().enumerate() {
            let ry = r.y + 28 + i as i32 * ADD_ROW;
            let on = i == cursor;
            let soon = item.act == AddAct::Soon;
            let ink = skin::row(c, Rect { x: r.x + 4, y: ry, w: r.w - 8, h: ADD_ROW - 2 }, on && !soon);
            // Las que todavía no están van apagadas.
            let ink = if soon { skin::mix(tok::screen(), ink, 0.4) } else { ink };
            c.rect(r.x + 10, ry + 4, 3, ADD_ROW - 10, if soon { skin::mix(tok::screen(), item.color, 0.35) } else { item.color });
            if on && !soon {
                c.text(r.x + 26, ry + 1, &item.name, ink);
            } else {
                text(c, r.x + 26, ry + 1, &item.name, ink);
            }
            text(c, r.x + 26, ry + 17, &item.note, skin::mix(tok::screen(), ink, 0.55));
        }
    }

    /// Las filas del menú de agregar en el nivel en que está.
    fn add_items(&self) -> Vec<AddItem> {
        let back = |to: AddLevel| AddItem { name: "< ..".into(), note: String::new(), color: hue::indigo(), act: AddAct::Go(to) };
        match self.home.add_level {
            AddLevel::Kinds => crate::fleet::KINDS
                .iter()
                .map(|k| {
                    let (.., color, desc) = kind(k);
                    let soon = crate::fleet::SOON.contains(k);
                    let name = match (*k, soon) {
                        ("vst", _) => "vst machine".to_string(),
                        (_, true) => format!("{k} (soon)"),
                        _ => k.to_string(),
                    };
                    let act = if soon { AddAct::Soon } else if *k == "vst" { AddAct::Go(AddLevel::Vendors) } else { AddAct::Kind(k) };
                    AddItem { name, note: t(desc).to_string(), color, act }
                })
                .collect(),
            AddLevel::Vendors => {
                let vendors = tele_vst::shared::vendors_of(&self.vst.catalog, true);
                let mut items = vec![back(AddLevel::Kinds)];
                if vendors.is_empty() {
                    items.push(AddItem { name: t("vst.empty").to_string(), note: String::new(), color: hue::indigo(), act: AddAct::Note });
                }
                items.extend(vendors.iter().enumerate().map(|(i, v)| AddItem {
                    name: if v.is_empty() { t("vst.no_vendor").to_string() } else { v.clone() },
                    note: tele_vst::shared::of_vendor_kind(&self.vst.catalog, v, true).len().to_string(),
                    color: hue::indigo(),
                    act: AddAct::Go(AddLevel::Plugins(i)),
                }));
                items
            }
            AddLevel::Plugins(v) => {
                let vendors = tele_vst::shared::vendors_of(&self.vst.catalog, true);
                let mut items = vec![back(AddLevel::Vendors)];
                if let Some(vendor) = vendors.get(v) {
                    items.extend(tele_vst::shared::of_vendor_kind(&self.vst.catalog, vendor, true).into_iter().map(|i| AddItem {
                        name: self.vst.catalog[i].name.clone(),
                        note: self.vst.catalog[i].format.tag().to_string(),
                        color: hue::indigo(),
                        act: AddAct::Vst(i),
                    }));
                }
                items
            }
        }
    }

    /// Cuántas filas finas entran en el menú de agregar.
    fn add_fit(&self) -> usize {
        ((crate::fleet::KINDS.len() as i32 * ADD_ROW) / ADD_LINE) as usize
    }

    /// La fila del menú de agregar que está en (`x`, `y`), si hay.
    fn add_row_at(&self, x: i32, y: i32) -> Option<usize> {
        let (_, mx, my) = self.home.add_menu?;
        let r = add_rect((mx, my), self.home.size);
        if !r.contains(x, y) || y < r.y + 28 {
            return None;
        }
        let count = self.add_items().len();
        let row = match self.home.add_level {
            AddLevel::Kinds => ((y - r.y - 28) / ADD_ROW) as usize,
            _ => self.home.add_top.min(count.saturating_sub(self.add_fit())) + ((y - r.y - 28) / ADD_LINE) as usize,
        };
        (row < count).then_some(row)
    }

    /// Hace lo que dice la fila `row` del menú de agregar.
    fn add_activate(&mut self, row: usize) {
        let Some((_, x, y)) = self.home.add_menu else { return };
        let Some(act) = self.add_items().get(row).map(|i| i.act.clone()) else { return };
        match act {
            AddAct::Soon | AddAct::Note => {}
            AddAct::Go(level) => {
                // Al volver, el cursor queda en la fila por la que se entró.
                let cursor = match (self.home.add_level, level) {
                    (AddLevel::Plugins(v), AddLevel::Vendors) => v + 1,
                    (_, AddLevel::Kinds) => crate::fleet::KINDS.iter().position(|k| *k == "vst").unwrap_or(0),
                    _ => 1,
                };
                (self.home.add_menu, self.home.add_level, self.home.add_top) = (Some((cursor, x, y)), level, 0);
                self.add_reveal(cursor);
            }
            AddAct::Kind(kind) => {
                self.close_add_menu();
                self.add_picked(kind, None);
            }
            AddAct::Vst(i) => {
                let info = self.vst.catalog.get(i).cloned();
                self.close_add_menu();
                if info.is_some() {
                    self.add_picked("vst", info);
                }
            }
        }
    }

    fn close_add_menu(&mut self) {
        (self.home.add_menu, self.home.add_level, self.home.add_top) = (None, AddLevel::Kinds, 0);
    }

    /// Corre la lista para que la fila `cursor` quede a la vista.
    fn add_reveal(&mut self, cursor: usize) {
        let fit = self.add_fit();
        self.home.add_top = self.home.add_top.min(cursor).max((cursor + 1).saturating_sub(fit));
    }

    /// La pregunta de si de verdad se elimina la máquina: una hoja con sus
    /// dos teclas (la que elimina, con la leyenda en rojo).
    fn draw_confirm(&self, c: &mut Canvas) {
        let Some(i) = self.home.confirm else { return };
        let Some(inst) = self.instances.get(i) else { return };
        let r = confirm_rect(self.home.size);
        skin::sheet(c, r);
        skin::panel(c, Rect { x: r.x + 3, y: r.y + 3, w: r.w - 6, h: r.h - 6 });
        let color = kind(&inst.id).2;
        c.rect(r.x + 20, r.y + 20, 3, 12, color);
        skin::spaced(c, r.x + 30, r.y + 18, &format!("delete {}?", inst.id.to_lowercase()), 1, tok::ink());
        let tail = match self.channel_of(&inst.id) {
            Some(ch) => format!("its channel (ch {:02}) is left empty.", ch + 1),
            None => "it is not on any channel.".to_string(),
        };
        text(c, r.x + 20, r.y + 48, &tail, tok::label());
        text(c, r.x + 20, r.y + 66, "what is in it is lost unless you saved.", tok::label_dim());
        let (yes, no) = confirm_buttons(r);
        for (b, label, ink) in [(yes, "enter  delete", tok::alert()), (no, "esc  cancel", tok::label())] {
            let dy = skin::key(c, b, false);
            text_c(c, b.cx(), b.y + 5 + dy, label, ink);
        }
    }

    /// Abre el menú de tipos (o avisa que ya hay seis máquinas).
    pub(crate) fn open_add_menu(&mut self) {
        if self.machines.len() >= tele_engine::MACHINE_SLOTS {
            self.message = format!("{} machines at most: delete one first", tele_engine::MACHINE_SLOTS);
            return;
        }
        // Cuelga del +, hacia arriba.
        let plus = self.layout().plus;
        self.home.add_menu = Some((0, plus.x + plus.w - ADD_W, plus.y - 8 - add_rect((0, 0), self.home.size).h));
    }

    /// Agrega una máquina del tipo número `k` de la lista y lo dice.
    fn add_picked(&mut self, kind: &str, vst: Option<tele_vst::PluginInfo>) {
        self.message = match self.add_machine_with(kind, vst) {
            Ok(i) => {
                let id = self.instances[i].id.clone();
                match self.channel_of(&id) {
                    Some(ch) => format!("added {id} on CH {:02}", ch + 1),
                    None => format!("added {id}: no free channel, give it one from its CH tag"),
                }
            }
            Err(e) => e,
        };
    }

    /// Elimina la máquina que estaba esperando confirmación.
    fn delete_confirmed(&mut self) {
        let Some(i) = self.home.confirm.take() else { return };
        if let Some(id) = self.instances.get(i).map(|m| m.id.clone()) {
            self.remove_machine(i);
            if self.machines.is_empty() && matches!(self.view, View::Machine) {
                self.view = View::Home;
            }
            self.message = format!("deleted {id}");
        }
    }

    pub(crate) fn toggle_mute(&mut self, ch: usize) {
        if ch < CHANNELS {
            let c = &mut self.setup.channels[ch];
            c.mute = !c.mute;
            self.push_levels(ch);
        }
    }

    // ---------- dibujo ----------

    pub fn draw_home(&mut self, c: &mut Canvas, host: &HostView) {
        let (w, h) = (c.w as i32, c.h as i32);
        self.home.size = (w, h);
        self.settle_tiles();
        self.settle_scroll();
        let lay = self.layout();
        let (v, (sx, sy)) = (lay.view, self.home.scroll);
        c.fill(col::bg());
        // Los puntos del fondo se corren con el lienzo.
        for y in (40 - sy.rem_euclid(16)..v.y + v.h - 4).step_by(16) {
            for x in (16 - sx.rem_euclid(16)..w - 8).step_by(16) {
                c.pixel(x, y, col::dot());
            }
        }

        let status = self.engine.status();
        // El principal es el canal que sigue al último.
        for (ch, m) in self.home.meters.iter_mut().enumerate() {
            let peaks = status.channel_peak_lr(ch);
            for (m, p) in m.iter_mut().zip(peaks) {
                *m = meter_pos(p).max(*m - 0.02);
            }
        }
        for (ch, m) in self.home.in_meters.iter_mut().enumerate() {
            *m = meter_pos(status.channel_in_peak(ch)).max(*m - 0.02);
        }

        // Las miniaturas, la última tocada encima. Lo que se pasa del lienzo
        // queda tapado por la barra de arriba y por el mixer, que van después.
        let focus = self.home.focus;
        for i in lay.order(self.home.top) {
            let r = lay.tiles[i];
            if r.x < v.x + v.w && r.x + r.w > v.x && r.y < v.y + v.h && r.y + r.h > v.y {
                self.draw_tile(c, r, i, focus == Focus::Machine(i), host);
            }
        }
        // Cuánto del lienzo se ve, si no entra todo.
        let [below, side] = self.bars(&lay);
        let held = |k: bool| matches!(self.home.grab, Some(Grab::Bar { side, .. }) if side == k);
        let ink = |k: bool| if held(k) { tok::ink() } else { col::mid() };
        if let Some(b) = below {
            c.rect(b.at, v.y + v.h - 5, b.len, 4, ink(false));
        }
        if let Some(b) = side {
            c.rect(v.x + v.w - 5, b.at, 4, b.len, ink(true));
        }
        // El + va en su esquina, encima de lo que haya.
        let full = self.machines.len() >= tele_engine::MACHINE_SLOTS;
        let pc = if focus == Focus::Plus { tok::ink() } else if full { tok::off() } else { tok::label() };
        let p = lay.plus;
        let dy = skin::key(c, p, false);
        c.rect(p.x + 10, p.y + p.h / 2 - 2 + dy, 12, 2, pc);
        c.rect(p.x + 15, p.y + p.h / 2 - 7 + dy, 2, 12, pc);
        text(c, p.x + 29, p.y + (p.h - 16) / 2 - 1 + dy, t("add_machine"), pc);
        if focus == Focus::Plus {
            focus_frame(c, p);
        }

        // El mixer: un marco de lado a lado, con una cara por canal.
        c.rect(0, lay.mixer_y - 6, w, h - lay.mixer_y + 6, tok::frame());
        c.rect(0, lay.mixer_y - 7, w, 1, tok::groove());
        for (i, r) in lay.strips.iter().enumerate() {
            self.draw_strip(c, *r, i, focus == Focus::Channel(i));
        }
        self.draw_master(c, lay.master, focus == Focus::Master);
        self.draw_header(c, host);

        self.draw_channel_menu(c);
        self.draw_add_menu(c);
        self.draw_confirm(c);
        skin::footer(c, Rect { x: 4, y: h - 19, w: w - 8, h: 17 });
        let hint = match focus {
            Focus::Channel(_) | Focus::Master => t("hint.mixer"),
            _ => t("hint.canvas"),
        };
        if self.message.is_empty() {
            text(c, 12, h - 18, hint, tok::label_dim());
        } else {
            text(c, 12, h - 18, &self.message.to_lowercase(), tok::label());
        }
    }

    pub(crate) fn draw_header(&self, c: &mut Canvas, host: &HostView) {
        let w = c.w as i32;
        for y in 0..24 {
            c.rect(0, y, w, 1, skin::mix(tok::frame(), tok::frame(), y as f32 / 23.0));
        }
        c.rect(0, 24, w, 1, tok::groove());
        // El nombre del modelo, con las letras separadas.
        let end = skin::spaced(c, 10, 4, "telesintesis", 2, tok::ink());
        let project = self.project.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        text(c, end + 14, 4, &project, tok::label_dim());
        let m = self.transport_x(w);
        let (fg, label) = if host.playing { (tok::go(), "▶ play") } else { (tok::label(), "■ stop") };
        let play = crate::tempo::play_zone(m);
        let dy = skin::key(c, play, host.playing);
        text(c, play.x + 8, 3 + dy, label, fg);
        // El tempo, en su visor.
        skin::screen(c, Rect { x: m + 72, y: 3, w: 88, h: 18 });
        c.text(m + 80, 4, &format!("{:.1} bpm", host.tempo * (1.0 + self.engine.status().nudge())), tok::lit());
        // El metrónomo: encendido, y con el transporte andando, late con cada
        // negra (más largo en la primera del compás).
        let z = crate::tempo::metro_zone(m);
        let on = self.config.metronome.on;
        let into = host.beat.max(0.0).fract();
        let flash = on && host.playing && into < if (host.beat.max(0.0) % 4.0) < 1.0 { 0.3 } else { 0.12 };
        let dy = skin::key(c, Rect { x: z.x - 2, y: z.y - 2, w: z.w + 4, h: z.h + 4 }, on);
        text(c, z.x + 5, z.y - 1 + dy, "click", if flash { tok::ink() } else if on { tok::go() } else { tok::label_dim() });
        // MIDI: IN y OUT se encienden un momento con cada mensaje que entra
        // por los puertos externos o sale hacia ellos.
        let (status, now) = (self.engine.status(), Instant::now());
        let mut x = m + 168;
        text(c, x, 4, "midi", tok::label_dim());
        x += 38;
        for (led, (label, count, color)) in self.midi_leds.iter().zip([("in", status.midi_in(), tok::go()), ("out", status.midi_out(), hue::indigo())]) {
            let (on, w) = (led.lit(count, now), text_w(label) + 10);
            // Dos luces en su hueco: se encienden con cada mensaje.
            skin::inlay(c, Rect { x, y: 3, w, h: 18 }, 2, tok::screen());
            if on {
                c.text(x + 5, 4, label, color);
            } else {
                text(c, x + 5, 4, label, tok::off());
            }
            // Pegados: comparten el borde del medio.
            x += w - 1;
        }
        // EXT: el transporte sigue al clock que entra por MIDI.
        let ext = crate::midimenu::ext_zone(m);
        debug_assert_eq!(x + 8, ext.x, "EXT va pegado a los indicadores");
        self.draw_ext_button(c, m);
        let x = ext.x + ext.w;
        // Por dónde va: compás y tiempo (con lugar fijo, así el CPU
        // no se corre cuando cambia de cifras).
        // Detenido, apagado.
        let beat = if host.playing { host.beat.max(0.0) } else { 0.0 };
        let pos = format!("{}.{}", (beat / 4.0).floor() as i64 + 1, (beat % 4.0).floor() as i64 + 1);
        if host.playing {
            c.text(x + 12, 4, &pos, tok::lit());
        } else {
            text(c, x + 12, 4, &pos, tok::off());
        }
        let x = x + 12 + text_w("999.4");
        // Cuánto del tiempo de cada bloque se va en calcular el audio: desde
        // el 80 %, en rojo (cerca de los cortes).
        let cpu = self.cpu.shown();
        let pct = (cpu * 100.0).round() as i64;
        text(c, x + 12, 4, &format!("cpu {pct:>2}%"), if cpu >= CPU_RED { tok::alert() } else { tok::label_dim() });
    }

    fn draw_tile(&mut self, c: &mut Canvas, r: Rect, i: usize, focus: bool, host: &HostView) {
        let name = self.instances[i].id.clone();
        let (_, _, color, desc) = kind(&name);
        // El marco, con el nombre del modelo arriba (y una raya de su
        // matiz), y adentro la cara donde dibuja la máquina.
        c.rect(r.x + 3, r.y + r.h, r.w - 6, 2, tok::groove());
        skin::frame(c, r);
        skin::panel(c, Rect { x: r.x + 4, y: r.y + 21, w: r.w - 8, h: r.h - 25 });
        c.rect(r.x + 9, r.y + 5, 3, 12, color);
        // Una máquina VST se llama como su instrumento.
        let shown = self.machines[i].title().unwrap_or_else(|| name.clone());
        skin::spaced(c, r.x + 18, r.y + 3, &shown.to_lowercase(), 2, tok::ink());
        let channel = self.channel_of(&name);
        let tag = channel.map_or("→ —".to_string(), |ch| format!("→ ch {:02}", ch + 1));
        let midi = self.machines[i].midi_muted();
        text_r(c, r.x + r.w - 24 - if midi.is_some() { MIDI_SQ } else { 0 }, r.y + 3, &tag, tok::label_dim());
        // La luz del MIDI: encendida si sale, apagada si está callado.
        if let Some(muted) = midi {
            skin::led(c, tile_led(tile_midi(&r)), (!muted).then_some(midi_color()));
        }
        // La del canal: encendida si suena, apagada si está muteado.
        let muted = channel.is_some_and(|ch| self.setup.channels[ch].mute);
        skin::led(c, tile_led(tile_mute(&r, midi.is_some())), (!muted).then_some(color));
        // El cuerpo lo dibuja la máquina si sabe; si no, una descripción y el nivel.
        let io = TileIo {
            color,
            level_in: channel.map_or(0.0, |ch| self.home.in_meters[ch]),
            level_out: channel.map_or(0.0, |ch| self.home.meters[ch][0].max(self.home.meters[ch][1])),
        };
        if !self.machines[i].draw_tile(c, tile_body(&r), host, &io) {
            text(c, r.x + 20, r.y + 38, t(desc), tok::label());
            let level = channel.map_or(0.0, |ch| self.home.meters[ch][0].max(self.home.meters[ch][1]));
            let (bx, by, n) = (r.x + 23, r.y + r.h / 2 + 4, (r.w - 46) / 6);
            skin::inlay(c, Rect { x: bx - 3, y: by - 3, w: n * 6 + 4, h: 20 }, 2, tok::groove());
            for k in 0..n {
                let pos = k as f32 / n as f32;
                let lit = level > 0.0 && pos < level;
                c.rect(bx + k * 6, by, 4, 14, if lit { if pos >= 0.9 { tok::alert() } else { color } } else { tok::unlit() });
            }
            text(c, r.x + 20, r.y + r.h - 28, t("enter_open"), tok::off());
        }
        if focus {
            focus_frame(c, r);
        }
    }

    fn draw_strip(&self, c: &mut Canvas, r: Rect, i: usize, focus: bool) {
        let ch = &self.setup.channels[i];
        let on = self.channel_live(i);
        let muted = ch.mute;
        // Una cara por canal. Arriba, en un hueco, su etiqueta, con una raya
        // del matiz de la máquina: encendida si suena, tenue si está muteado.
        let shade = self.channel_color(i);
        let ink = if !on { tok::off() } else if muted { tok::label_dim() } else { tok::ink() };
        let soft = if on { tok::label_dim() } else { tok::off() };
        skin::panel(c, r);
        skin::well(c, Rect { x: r.x + 2, y: r.y + 2, w: r.w - 4, h: 34 });
        let collapsed = self.home.mix == MixView::Collapsed;
        if on {
            skin::led(c, Rect { x: r.x + 5, y: r.y + 5, w: 3, h: 28 }, (!muted).then_some(shade));
            if muted {
                c.rect(r.x + 5, r.y + 5, 3, 28, skin::mix(tok::well(), shade, 0.22));
            }
        }
        // Etiqueta de dos líneas: número (y qué envíos recibe) y nombre.
        text(c, r.x + 12, r.y + 3, &format!("{:02}", i + 1), ink);
        let receives = self.receives(i);
        let mark: String = [(receives[0], 'A'), (receives[1], 'B')].iter().filter(|m| m.0).map(|m| m.1).collect();
        if !mark.is_empty() {
            text_r(c, r.x + r.w - 15, r.y + 3, &format!("←{}", mark.to_lowercase()), soft);
        }
        // Tres puntos verticales: clic ahí abre el detalle.
        for k in 0..3 {
            c.rect(r.x + r.w - 9, r.y + 11 + k * 6, 3, 3, soft);
        }
        let label = if on { self.channel_label(i, ((r.w - 16) / 8) as usize).to_lowercase() } else { "—".into() };
        text(c, r.x + 12, r.y + 18, &label, ink);
        // Colapsado, del canal queda su etiqueta (y si está en solo, en amarillo).
        if collapsed {
            if ch.solo {
                text_r(c, r.x + r.w - 15, r.y + 18, "s", tok::alert());
            }
            if focus {
                focus_frame(c, r);
            }
            return;
        }
        // Las perillas: el ecualizador (y, en su vista, los cruces), pan y
        // envíos; un envío sin destino se ve apagado.
        let mix = self.home.mix;
        for k in strip_knobs(&r, mix) {
            let live = on && match k.knob {
                1 => ch.send_a_to != "none",
                2 => ch.send_b_to != "none",
                _ => true,
            };
            let value = *ch.clone().knob_mut(k.knob);
            let held = (focus && k.knob < 3 && self.home.held == Some(k.knob)) || matches!(self.home.drag, Some(Drag::Knob { ch, knob, .. }) if ch == i && knob == k.knob);
            // El arco, del matiz del canal; agarrada, la leyenda encendida.
            let (ring, pointer) = if live { (shade, tok::ink()) } else { (tok::edge(), tok::off()) };
            skin::knob(c, k.x, k.y, k.rad, value as f32 / 127.0, ring, pointer);
            let label = match k.knob {
                7 => cross_label(value, teleplug::eq3::LOW_HZ),
                8 => cross_label(value, teleplug::eq3::HIGH_HZ),
                _ => k.label.to_string(),
            };
            text_c(c, k.x, k.y + k.rad + if k.rad > 12 { 0 } else { 2 }, &label, if held { tok::lit() } else if live { soft } else { tok::off() });
        }
        let cap = if !on { tok::off() } else if muted { tok::label_dim() } else { tok::ink() };
        // Izquierda y derecha, después del fader y el pan.
        let [left, right] = self.home.meters[i];
        if mix == MixView::Knobs {
            // Acostados: el medidor (izquierda arriba) y, debajo, el fader.
            let (fx, fw, fy) = hfader_span(&r);
            hmeter(c, fx - 4, fy - 22, fw + 8, 4, left);
            hmeter(c, fx - 4, fy - 16, fw + 8, 4, right);
            hfader(c, fx, fy, fw, ch.volume as f32 / 127.0, cap);
        } else {
            let (fy, fh) = fader_span(&r);
            fader(c, r.x + r.w * 32 / 100, fy, fh, ch.volume as f32 / 127.0, 18, cap);
            let mw = (r.w * 15 / 100).max(8);
            let mx = r.x + r.w - 6 - mw * 2 - 2;
            meter(c, mx, fy, mw, fh, left);
            meter(c, mx + mw + 2, fy, mw, fh, right);
        }
        // El nivel se lee encendido; solo, una tecla que queda apretada.
        if on {
            c.text(r.x + 4, r.y + r.h - 21, &db(ch.volume), tok::lit());
        } else {
            text(c, r.x + 4, r.y + r.h - 21, &db(ch.volume), tok::off());
        }
        // Mute (azul) y solo (rojo): teclas que quedan apretadas.
        for (b, label, down, lit) in [(mute_box(&r), "m", ch.mute, hue::aqua()), (solo_box(&r), "s", ch.solo, tok::alert())] {
            let dy = skin::key(c, b, down);
            text(c, b.x + 4, b.y + dy, label, if down { lit } else { tok::label_dim() });
        }
        if focus {
            focus_frame(c, r);
        }
    }

    fn draw_master(&self, c: &mut Canvas, r: Rect, focus: bool) {
        skin::panel(c, r);
        skin::well(c, Rect { x: r.x + 2, y: r.y + 2, w: r.w - 4, h: 34 });
        skin::led(c, Rect { x: r.x + 5, y: r.y + 5, w: 3, h: 28 }, Some(tok::ink()));
        text(c, r.x + 12, r.y + 3, "master", tok::ink());
        // Por qué salidas sale y, como en los canales, los tres puntos que abren su detalle.
        text(c, r.x + 12, r.y + 18, &crate::setup::out_label(self.main_pair()).to_lowercase(), tok::label_dim());
        for k in 0..3 {
            c.rect(r.x + r.w - 9, r.y + 11 + k * 6, 3, 3, tok::label_dim());
        }
        if self.home.mix == MixView::Collapsed {
            if focus {
                focus_frame(c, r);
            }
            return;
        }
        let (fy, fh) = fader_span(&r);
        let mw = r.w * 16 / 100;
        text(c, r.x + r.w - 10 - mw * 2, r.y + 60, "l", tok::label_dim());
        text_r(c, r.x + r.w - 8, r.y + 60, "r", tok::label_dim());
        fader(c, r.x + r.w * 28 / 100, fy, fh, self.setup.main.volume as f32 / 127.0, 24, tok::ink());
        let [left, right] = self.home.meters[MASTER];
        meter(c, r.x + r.w - 10 - mw * 2, fy, mw, fh, left);
        meter(c, r.x + r.w - 8 - mw, fy, mw, fh, right);
        c.text(r.x + 4, r.y + r.h - 21, &db(self.setup.main.volume), tok::lit());
        if self.engine.status().peak() > 1.0 {
            c.text(r.x + r.w - 6 - text_w("clip"), r.y + r.h - 21, "clip", tok::alert());
        }
        if focus {
            focus_frame(c, r);
        }
    }

    // ---------- teclado ----------

    fn open_focus(&mut self) {
        match self.home.focus {
            Focus::Machine(i) if self.machines.get(i).is_some_and(|m| m.has_detail()) => {
                self.focus = i;
                self.view = View::Machine;
            }
            Focus::Machine(_) => {}
            Focus::Plus => self.open_add_menu(),
            Focus::Channel(ch) => {
                self.detail.open();
                self.view = View::Channel(ch);
            }
            Focus::Master => {
                self.detail.open();
                self.view = View::Channel(MASTER);
            }
        }
    }

    /// El foco pasa a la miniatura de la máquina siguiente (después de la
    /// última, la primera). Desde el mixer o el +, a la primera.
    pub fn home_next_machine(&mut self) {
        self.home_step_machine(1);
    }

    /// Lo mismo hacia cualquiera de los dos lados (antes de la primera, la última).
    pub(crate) fn home_step_machine(&mut self, by: i32) {
        let next = match self.home.focus {
            Focus::Machine(i) => self.machines_from(i, by).first().copied().or(Some(i)),
            _ => reading_order(&self.tile_places()).first().copied(),
        };
        let Some(next) = next else { return };
        self.home.focus = Focus::Machine(next);
        self.home.reveal = true;
    }

    /// La máquina con pantalla propia que sigue a `from` (con `by` = -1, la
    /// anterior), dando la vuelta: las que no tienen se saltean. Si es la
    /// única, ella misma.
    pub(crate) fn detail_from(&self, from: usize, by: i32) -> Option<usize> {
        self.machines_from(from, by).into_iter().chain([from]).find(|&i| self.machines.get(i).is_some_and(|m| m.has_detail()))
    }

    /// Las demás máquinas, desde la que sigue a `from` (con `by` = -1, la
    /// anterior) y dando la vuelta. El orden es el que se ve en el lienzo,
    /// no aquel en que se agregaron.
    pub(crate) fn machines_from(&self, from: usize, by: i32) -> Vec<usize> {
        let mut order = reading_order(&self.tile_places());
        if by < 0 {
            order.reverse();
        }
        let at = order.iter().position(|&i| i == from).unwrap_or(0);
        order.rotate_left(at);
        order.retain(|&i| i != from);
        order
    }

    /// `at`, si tiene pantalla propia; si no, la siguiente que tenga.
    pub(crate) fn detail_at(&self, at: usize) -> Option<usize> {
        if self.machines.get(at).is_some_and(|m| m.has_detail()) { Some(at) } else { self.detail_from(at, 1) }
    }

    /// El mixer pasa a su vista siguiente: entero, perillas, colapsado.
    pub(crate) fn next_mix_view(&mut self) {
        self.home.mix = match self.home.mix {
            MixView::Full => MixView::Knobs,
            MixView::Knobs => MixView::Collapsed,
            MixView::Collapsed => MixView::Full,
        };
        self.home.reveal = true;
    }

    /// La máquina elegida en el lienzo: la del foco o, con el foco en el
    /// mixer, la última que lo tuvo.
    pub(crate) fn home_machine(&self) -> Option<usize> {
        match (self.home.focus, self.home.last_tile) {
            (Focus::Machine(i), _) | (Focus::Channel(_) | Focus::Master, Focus::Machine(i)) => Some(i).filter(|&i| i < self.machines.len()),
            _ => None,
        }
    }

    /// Mueve el foco dentro del lienzo a la miniatura (o al +) más cercana
    /// hacia ese lado. Sin ninguna, de costado sigue el orden de las máquinas
    /// (después de la última, el +) y hacia abajo pasa al mixer.
    fn move_tile(&mut self, dx: i32, dy: i32) {
        let lay = self.layout();
        let n = lay.tiles.len();
        let all: Vec<(Focus, Rect)> = lay.tiles.iter().enumerate().map(|(i, r)| (Focus::Machine(i), *r)).chain([(Focus::Plus, lay.plus)]).collect();
        let at = match self.home.focus {
            Focus::Machine(i) if i < n => i,
            _ => n,
        };
        let center = |r: &Rect| (r.cx(), r.y + r.h / 2);
        let (hx, hy) = center(&all[at].1);
        // Cuenta lo que está más hacia ese lado que hacia los otros.
        let near = all.iter().enumerate().filter(|(i, _)| *i != at).filter_map(|(_, (f, r))| {
            let (x, y) = center(r);
            let (along, across) = if dx != 0 { ((x - hx) * dx, (y - hy).abs()) } else { ((y - hy) * dy, (x - hx).abs()) };
            (along > 0 && across <= along).then_some((along + across * 2, *f))
        });
        if let Some((_, f)) = near.min_by_key(|(score, _)| *score) {
            self.home.focus = f;
        } else if dx != 0 {
            self.home.focus = all[(at as i32 + dx).clamp(0, n as i32) as usize].0;
        } else if dy > 0 {
            // Abajo del lienzo está el mixer.
            self.home.last_tile = self.home.focus;
            let i = lay.strips.iter().enumerate().min_by_key(|(_, r)| (r.cx() - hx).abs()).map_or(0, |(i, _)| i);
            self.home.focus = Focus::Channel(i);
        }
        self.home.reveal = true;
    }

    /// La miniatura elegida está escribiendo algo: las teclas son suyas y
    /// no de los atajos globales (espacio, tempo…).
    pub fn home_captures_keys(&self) -> bool {
        matches!(self.home.focus, Focus::Machine(i) if self.home.confirm.is_none() && self.home.add_menu.is_none() && self.home.menu.is_none() && self.machines.get(i).is_some_and(|m| m.tile_captures_keys()))
    }

    pub fn home_key(&mut self, key: KeyEvent) {
        self.settle_tiles();
        // Con una miniatura elegida, la máquina toca con el teclado (slices,
        // notas) y cambia de pattern como en su ventana.
        if let Focus::Machine(i) = self.home.focus
            && self.home.confirm.is_none()
            && self.home.add_menu.is_none()
            && self.home.menu.is_none()
            && self.machines.get_mut(i).is_some_and(|m| m.tile_key(key))
        {
            return;
        }
        if key.kind == KeyEventKind::Release {
            return;
        }
        // La confirmación de eliminar y el menú de agregar se quedan con las teclas.
        if self.home.confirm.is_some() {
            match key.code {
                KeyCode::Enter | KeyCode::Char('y' | 'Y') => self.delete_confirmed(),
                KeyCode::Esc | KeyCode::Char('n' | 'N') | KeyCode::Backspace | KeyCode::Delete => self.home.confirm = None,
                _ => {}
            }
            return;
        }
        if let Some((cursor, x, y)) = self.home.add_menu {
            let items = self.add_items();
            let last = items.len().saturating_sub(1);
            let page = self.add_fit().max(2) - 1;
            let go = |app: &mut Self, to: usize| {
                app.home.add_menu = Some((to.min(last), x, y));
                app.add_reveal(to.min(last));
            };
            let back = items.iter().position(|i| matches!(i.act, AddAct::Go(_)) && i.name.starts_with('<'));
            match key.code {
                KeyCode::Up => go(self, cursor.saturating_sub(1)),
                KeyCode::Down => go(self, cursor + 1),
                KeyCode::PageUp => go(self, cursor.saturating_sub(page)),
                KeyCode::PageDown => go(self, cursor + page),
                KeyCode::Enter => self.add_activate(cursor),
                KeyCode::Right if matches!(items.get(cursor).map(|i| &i.act), Some(AddAct::Go(_))) => self.add_activate(cursor),
                // Escape y ← suben un nivel; desde el primero, Escape cierra.
                KeyCode::Esc | KeyCode::Left if back.is_some() => self.add_activate(back.unwrap_or(0)),
                KeyCode::Esc => self.close_add_menu(),
                _ => {}
            }
            return;
        }
        // Cualquier tecla cierra el menú de canal.
        if self.home.menu.take().is_some() {
            return;
        }
        // Mantener p / a / b: las flechas mueven esa perilla del canal en foco.
        let hold = match key.code {
            KeyCode::Char('p') => Some(0),
            KeyCode::Char('a') => Some(1),
            KeyCode::Char('b') => Some(2),
            _ => None,
        };
        if key.kind == KeyEventKind::Release {
            if hold.is_some() && self.home.held == hold {
                self.home.held = None;
            }
            return;
        }
        if hold.is_some() && matches!(self.home.focus, Focus::Channel(_)) {
            self.home.held = hold;
            return;
        }
        self.message.clear();
        // Tab pasa a la vista siguiente del mixer: entero, perillas, colapsado.
        if key.code == KeyCode::Tab {
            self.next_mix_view();
            return;
        }
        // Sin una máquina elegida, 1…0 y q…y mutean o desmutean los canales.
        if !matches!(self.home.focus, Focus::Machine(_))
            && !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT)
            && let KeyCode::Char(k) = key.code
            && let Some(ch) = MUTE_KEYS.iter().position(|&m| m == k.to_ascii_lowercase())
        {
            self.toggle_mute(ch);
            return;
        }
        let ch = match self.home.focus {
            Focus::Channel(i) => i,
            Focus::Master => MASTER,
            _ => {
                match key.code {
                    KeyCode::Left => self.move_tile(-1, 0),
                    KeyCode::Right => self.move_tile(1, 0),
                    KeyCode::Up => self.move_tile(0, -1),
                    KeyCode::Down => self.move_tile(0, 1),
                    KeyCode::Enter => self.open_focus(),
                    // Eliminar la máquina del foco, si confirman.
                    KeyCode::Backspace | KeyCode::Delete => {
                        if let Focus::Machine(i) = self.home.focus {
                            self.home.confirm = Some(i);
                        }
                    }
                    _ => {}
                }
                return;
            }
        };
        let turning = self.home.held.filter(|_| ch != MASTER);
        match (key.code, turning) {
            (KeyCode::Left | KeyCode::Down, Some(knob)) => self.turn_knob(ch, knob, -4),
            (KeyCode::Right | KeyCode::Up, Some(knob)) => self.turn_knob(ch, knob, 4),
            (KeyCode::Left, _) => self.home.focus = if ch == MASTER { Focus::Channel(CHANNELS - 1) } else { Focus::Channel(ch.saturating_sub(1)) },
            (KeyCode::Right, _) => self.home.focus = if ch + 1 >= CHANNELS { Focus::Master } else { Focus::Channel(ch + 1) },
            (KeyCode::Up, _) => self.set_volume(ch, self.volume(ch) + 1),
            (KeyCode::Down, _) => self.set_volume(ch, self.volume(ch) - 1),
            (KeyCode::PageUp, _) => self.set_volume(ch, self.volume(ch) + 8),
            (KeyCode::PageDown, _) => self.set_volume(ch, self.volume(ch) - 8),
            // La perilla que se tocó recién con el ratón vuelve a su lugar;
            // si no, el fader vuelve a 0 dB.
            (KeyCode::Backspace | KeyCode::Delete, _) => match self.home.touched.filter(|t| t.0 == ch) {
                Some((_, knob)) => self.reset_strip_knob(ch, knob),
                None => self.set_volume(ch, UNITY),
            },
            (KeyCode::Char('s'), _) => self.toggle_solo(ch),
            (KeyCode::Char('m'), _) => self.toggle_mute(ch),
            (KeyCode::Enter, _) => self.open_focus(),
            (KeyCode::Esc, _) => self.home.focus = self.home.last_tile,
            _ => {}
        }
    }

    // ---------- ratón ----------

    /// El trackpad sobre una miniatura: si lo usa (una perilla), lo sigue
    /// píxel a píxel.
    pub fn home_scroll(&mut self, x: i32, y: i32, px: f32) -> bool {
        if self.home.confirm.is_some() || self.home.add_menu.is_some() || self.home.menu.is_some() || self.home.grab.is_some() {
            return false;
        }
        let lay = self.layout();
        if !lay.view.contains(x, y) {
            return false;
        }
        match lay.focus_at(x, y, self.home.top) {
            Some(Focus::Machine(i)) => self.machines[i].tile_scroll(tile_body(&lay.tiles[i]), x, y, px),
            _ => false,
        }
    }

    /// Dos dedos de costado: corren el lienzo, también sobre una miniatura
    /// (ninguna los usa). `px` puede traer menos de un píxel.
    pub fn home_swipe(&mut self, x: i32, y: i32, px: f32) -> bool {
        if self.home.confirm.is_some() || self.home.add_menu.is_some() || self.home.menu.is_some() || self.home.grab.is_some() || self.home.tile_drag.is_some() {
            return false;
        }
        if !self.layout().view.contains(x, y) {
            return false;
        }
        // Lo que no llega a un píxel espera; al cambiar de sentido no cuenta.
        let rest = if self.home.swipe * px < 0.0 { 0.0 } else { self.home.swipe } + px;
        self.home.swipe = rest.fract();
        let (sx, sy) = self.home.scroll;
        self.scroll_to(sx - rest.trunc() as i32, sy);
        true
    }

    /// Las barras del lienzo, cada una si hay algo que no entra: la de abajo
    /// y la del costado.
    fn bars(&self, lay: &Layout) -> [Option<Bar>; 2] {
        let (v, (sx, sy)) = (lay.view, self.home.scroll);
        let max = self.scroll_max(lay);
        let bar = |at: i32, span: i32, now: i32, max: i32| {
            let max = max.max(now);
            (max > 0).then(|| {
                let len = (span * span / (span + max)).max(24);
                Bar { at: at + (span - len) * now / max, len, travel: span - len, max }
            })
        };
        [bar(v.x, v.w, sx, max.0), bar(v.y, v.h, sy, max.1)]
    }

    /// Qué barra está bajo el ratón: se agarra de la franja entera del borde.
    fn bar_at(&self, lay: &Layout, x: i32, y: i32) -> Option<(bool, Bar)> {
        let v = lay.view;
        if !v.contains(x, y) || lay.plus.contains(x, y) {
            return None;
        }
        let [below, side] = self.bars(lay);
        below.filter(|_| y >= v.y + v.h - BAR_REACH).map(|b| (false, b)).or(side.filter(|_| x >= v.x + v.w - BAR_REACH).map(|b| (true, b)))
    }

    pub fn home_mouse(&mut self, e: MouseEvent) {
        self.settle_tiles();
        let lay = self.layout();
        if let Some(i) = self.home.confirm {
            if e.kind == MouseKind::Down {
                let (yes, no) = confirm_buttons(confirm_rect(self.home.size));
                if yes.contains(e.x, e.y) && self.instances.get(i).is_some() {
                    self.delete_confirmed();
                } else if no.contains(e.x, e.y) || !confirm_rect(self.home.size).contains(e.x, e.y) {
                    self.home.confirm = None;
                }
            }
            return;
        }
        if let Some((cursor, x, y)) = self.home.add_menu {
            let over = self.add_row_at(e.x, e.y);
            match e.kind {
                MouseKind::Move => {
                    if let Some(k) = over {
                        self.home.add_menu = Some((k, x, y));
                    }
                }
                MouseKind::Down => match over {
                    Some(k) => self.add_activate(k),
                    None => self.close_add_menu(),
                },
                // La rueda corre las listas largas.
                MouseKind::Wheel(lines) => {
                    let max = self.add_items().len().saturating_sub(self.add_fit()) as i32;
                    self.home.add_top = (self.home.add_top as i32 - (lines * 3.0).round() as i32).clamp(0, max) as usize;
                }
                _ => {}
            }
            let _ = cursor;
            return;
        }
        // Con el menú de canal abierto, el clic elige una fila o lo cierra.
        if let Some((machine, x, y)) = self.home.menu {
            if e.kind == MouseKind::Down {
                let r = menu_rect((x, y), self.home.size);
                self.home.menu = None;
                let row = (e.y - r.y - 4) / MENU_ROW;
                if r.contains(e.x, e.y) && (0..=CHANNELS as i32).contains(&row) {
                    self.assign_machine(machine, (row as usize).checked_sub(1));
                }
            }
            return;
        }
        // Una miniatura agarrada por el ratón recibe todo hasta que la suelten.
        if let Some(i) = self.home.tile_drag {
            if matches!(e.kind, MouseKind::Up) {
                self.home.tile_drag = None;
            }
            self.machines[i].tile_mouse(tile_body(&lay.tiles[i]), e);
            return;
        }
        // Lo agarrado en el lienzo: una miniatura que se mueve, o el fondo.
        if let Some(grab) = self.home.grab {
            match (grab, e.kind) {
                (Grab::Tile { i, off, from, moved, open, .. }, MouseKind::Move) => {
                    let moved = moved || (e.x - from.0).abs().max((e.y - from.1).abs()) > 4;
                    self.home.grab = Some(Grab::Tile { i, off, from, at: (e.x, e.y), moved, open });
                    if moved {
                        self.move_grabbed();
                    }
                }
                (Grab::Tile { i, moved, open, .. }, MouseKind::Up) => {
                    self.home.grab = None;
                    // Soltada sin moverla: fue un clic.
                    if !moved && open {
                        self.home.focus = Focus::Machine(i);
                        self.open_focus();
                    }
                }
                (Grab::Pan { from, scroll }, MouseKind::Move) => self.scroll_to(scroll.0 - (e.x - from.0), scroll.1 - (e.y - from.1)),
                (Grab::Bar { side, from, scroll }, MouseKind::Move) => {
                    if let Some(b) = self.bars(&lay)[side as usize] {
                        let by = ((if side { e.y } else { e.x }) - from) * b.max / b.travel.max(1);
                        let (sx, sy) = self.home.scroll;
                        if side { self.scroll_to(sx, scroll + by) } else { self.scroll_to(scroll + by, sy) }
                    }
                }
                (Grab::Pan { .. } | Grab::Bar { .. }, MouseKind::Up) => self.home.grab = None,
                _ => {}
            }
            return;
        }
        // La barra va encima de las miniaturas. Un clic fuera de su parte
        // llena la lleva ahí, centrada en el puntero, y queda agarrada.
        if e.kind == MouseKind::Down
            && let Some((side, b)) = self.bar_at(&lay, e.x, e.y)
        {
            let p = if side { e.y } else { e.x };
            if !(b.at..b.at + b.len).contains(&p) {
                let start = if side { lay.view.y } else { lay.view.x };
                let to = (p - b.len / 2 - start) * b.max / b.travel.max(1);
                let (sx, sy) = self.home.scroll;
                if side { self.scroll_to(sx, to) } else { self.scroll_to(to, sy) }
            }
            let now = if side { self.home.scroll.1 } else { self.home.scroll.0 };
            self.home.grab = Some(Grab::Bar { side, from: p, scroll: now });
            return;
        }
        let hit = lay.focus_at(e.x, e.y, self.home.top);
        // La rueda sobre el lienzo: la miniatura de abajo si la usa; si no, lo corre.
        if let MouseKind::Wheel(lines) | MouseKind::HWheel(lines) = e.kind
            && lay.view.contains(e.x, e.y)
        {
            if let Some(Focus::Machine(i)) = hit
                && self.machines[i].tile_mouse(tile_body(&lay.tiles[i]), e)
            {
                return;
            }
            let by = -(lines * WHEEL_STEP).round() as i32;
            let (sx, sy) = self.home.scroll;
            return if matches!(e.kind, MouseKind::HWheel(_)) { self.scroll_to(sx + by, sy) } else { self.scroll_to(sx, sy + by) };
        }
        let strip_rect = |ch: usize| if ch == MASTER { lay.master } else { lay.strips[ch] };
        let mix = self.home.mix;
        // El fader va a lo alto, salvo el de los canales en la vista de perillas.
        let drag_to = |app: &mut App, ch: usize, x: i32, y: i32| {
            let r = strip_rect(ch);
            let pos = if mix == MixView::Knobs && ch != MASTER {
                let (fx, fw, _) = hfader_span(&r);
                (x - fx) as f32 / fw as f32
            } else {
                let (fy, fh) = fader_span(&r);
                1.0 - (y - fy) as f32 / fh as f32
            };
            app.set_volume(ch, (pos * 127.0).round() as i32);
        };
        match e.kind {
            MouseKind::Move => {
                if self.drag_knob(&e) {
                } else if let Some(Drag::Fader(ch)) = self.home.drag {
                    drag_to(self, ch, e.x, e.y);
                } else if let Some(f) = hit {
                    if matches!(f, Focus::Channel(_) | Focus::Master) && matches!(self.home.focus, Focus::Machine(_) | Focus::Plus) {
                        self.home.last_tile = self.home.focus;
                    }
                    self.home.focus = f;
                }
            }
            MouseKind::Up => self.home.drag = None,
            MouseKind::HWheel(_) => {}
            MouseKind::Down => {
                self.home.touched = None;
                let Some(f) = hit else {
                    // El fondo del lienzo se agarra para correrlo.
                    if lay.view.contains(e.x, e.y) {
                        self.home.grab = Some(Grab::Pan { from: (e.x, e.y), scroll: self.home.scroll });
                    }
                    return;
                };
                self.home.focus = f;
                self.message.clear();
                let ch = match f {
                    Focus::Channel(i) => i,
                    Focus::Master => MASTER,
                    Focus::Machine(i) => {
                        let r = lay.tiles[i];
                        self.home.top = Some(i);
                        let midi = self.machines[i].midi_muted();
                        if tile_mute(&r, midi.is_some()).contains(e.x, e.y) {
                            // El cuadradito mutea el canal de la máquina.
                            let name = self.instances[i].id.clone();
                            if let Some(ch) = self.channel_of(&name) {
                                self.toggle_mute(ch);
                            }
                            return;
                        }
                        if let Some(muted) = midi
                            && tile_midi(&r).contains(e.x, e.y)
                        {
                            // El cuadradito violeta calla todo el MIDI de la máquina.
                            self.machines[i].set_midi_muted(!muted);
                            return;
                        }
                        if tile_tag(&r, midi.is_some()).contains(e.x, e.y) {
                            // La etiqueta del canal abre el menú para cambiarlo.
                            let tag = tile_tag(&r, midi.is_some());
                            self.home.menu = Some((i, tag.x + tag.w, tag.y + tag.h + 2));
                            return;
                        }
                        let header = e.y < tile_body(&r).y;
                        // El cuerpo de la miniatura tiene sus botones.
                        if !header && self.machines[i].tile_mouse(tile_body(&r), e) {
                            self.home.tile_drag = Some(i);
                            return;
                        }
                        // Un clic en la cabecera sólo deja la máquina elegida; dos seguidos la abren.
                        if header {
                            let now = std::time::Instant::now();
                            let twice = self.home.header_click.is_some_and(|(k, at)| k == i && now.duration_since(at).as_millis() < 400);
                            self.home.header_click = (!twice).then_some((i, now));
                            if twice {
                                return self.open_focus();
                            }
                        }
                        // De ahí se la agarra para moverla; lo que el cuerpo no
                        // usa, soltado sin moverla, abre la máquina.
                        self.home.grab = Some(Grab::Tile { i, off: (e.x - r.x, e.y - r.y), from: (e.x, e.y), at: (e.x, e.y), moved: false, open: !header && self.machines[i].tile_opens(tile_body(&r), e.x, e.y) });
                        return;
                    }
                    Focus::Plus => return self.open_focus(),
                };
                let r = strip_rect(ch);
                let (fy, fh) = fader_span(&r);
                let open = mix != MixView::Collapsed;
                if e.y < r.y + 37 {
                    // La cabecera abre el detalle del canal.
                    self.open_focus();
                } else if !open {
                } else if ch != MASTER && solo_box(&r).contains(e.x, e.y) {
                    self.toggle_solo(ch);
                } else if ch != MASTER && mute_box(&r).contains(e.x, e.y) {
                    self.toggle_mute(ch);
                } else if ch != MASTER && e.y >= r.y + r.h - 22 {
                    // Los dB de abajo: un clic baja el canal al mínimo.
                    self.set_volume(ch, 0);
                } else if let Some(knob) = strip_knob_at(&r, mix, e.x, e.y).filter(|_| ch != MASTER) {
                    // Perillas: se agarran y se arrastran.
                    self.grab_knob(ch, knob, &e);
                } else if mix == MixView::Knobs && ch != MASTER {
                    if (e.y - hfader_span(&r).2).abs() <= 12 {
                        self.home.drag = Some(Drag::Fader(ch));
                        drag_to(self, ch, e.x, e.y);
                    }
                } else if e.y >= fy - 8 && e.y <= fy + fh + 8 && e.x < r.x + r.w * 60 / 100 {
                    self.home.drag = Some(Drag::Fader(ch));
                    drag_to(self, ch, e.x, e.y);
                }
            }
            MouseKind::Wheel(lines) => {
                let ch = match hit {
                    Some(Focus::Channel(i)) => i,
                    Some(Focus::Master) => MASTER,
                    _ => return,
                };
                let lines = tele_gfx::turn(lines);
                let step = (lines * 2.0).round() as i32;
                let step = if step == 0 { lines.signum() as i32 } else { step };
                let r = strip_rect(ch);
                if mix == MixView::Collapsed {
                } else if let Some(knob) = strip_knob_at(&r, mix, e.x, e.y).filter(|_| ch != MASTER) {
                    // Sobre una perilla: la rueda la mueve.
                    self.home.touched = Some((ch, knob));
                    self.turn_knob(ch, knob, step * 2);
                } else {
                    self.set_volume(ch, self.volume(ch) + step);
                }
            }
        }
    }
}

/// Desde aquí el medidor de CPU se pone en rojo.
pub(crate) const CPU_RED: f64 = 0.8;

/// El medidor de CPU de la barra: muestra el pico de carga del hilo de audio
/// y baja despacio, para que un pico se alcance a leer.
#[derive(Default)]
pub(crate) struct CpuMeter {
    shown: f64,
    at: Option<Instant>,
}

impl CpuMeter {
    /// Lo medido desde el cuadro anterior: sube enseguida y baja a la mitad
    /// cada medio segundo.
    pub(crate) fn feed(&mut self, peak: f64, now: Instant) {
        let dt = self.at.map_or(0.0, |t| now.duration_since(t).as_secs_f64());
        self.at = Some(now);
        let fallen = self.shown * 0.5f64.powf(dt / 0.5);
        self.shown = peak.max(fallen);
    }

    pub(crate) fn shown(&self) -> f64 {
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_machine_is_the_next_one_on_the_canvas_even_if_it_was_added_last() {
        // La tercera entró en el hueco entre las dos primeras; la cuarta
        // quedó en la misma fila, un poco más arriba; la quinta, abajo.
        let (w, h) = TILE;
        let at = |x, y| Rect { x, y, w, h };
        let tiles = [at(16, 44), at(2 * w + 50, 44), at(w + 32, 44), at(3 * w + 70, 20), at(16, h + 64)];
        assert_eq!(reading_order(&tiles), [0, 2, 1, 3, 4]);
        assert!(reading_order(&[]).is_empty());
    }

    /// Dónde quedan `n` miniaturas agregadas una tras otra en un lienzo de `w`.
    fn placed(n: usize, w: i32) -> Vec<Rect> {
        let mut all = Vec::new();
        for _ in 0..n {
            let at = free_place(&all, TILE, w);
            all.push(small(at));
        }
        all
    }

    /// Una miniatura del tamaño común puesta ahí.
    fn small(at: [i32; 2]) -> Rect {
        Rect { x: at[0], y: at[1], w: TILE.0, h: TILE.1 }
    }

    #[test]
    fn new_tiles_fill_rows_and_skip_the_places_that_are_taken() {
        // En 1200 de ancho van tres por fila; la cuarta baja.
        let p = placed(4, 1200);
        assert!(p[..3].iter().all(|q| q.y == 44) && p[0] == small([16, 44]));
        assert_eq!(p[3], small([16, 44 + TILE.1 + 20]));
        // En 1920 entran las cuatro en una sola fila.
        assert!(placed(4, 1920).iter().all(|q| q.y == 44));
        // Con una miniatura arrastrada encima del segundo lugar, la nueva va pegada a su derecha.
        assert_eq!(free_place(&[small([16, 44]), small([300, 100])], TILE, 1200), [300 + TILE.0 + 16, 44]);
        // La de teletrack es más grande: pegada a su derecha entra una común,
        // y otra teletrack baja hasta donde no la pisa.
        let big = teletrack::TILE_SIZE;
        let track = tile_rect("teletrack", free_place(&[], big, 1200));
        assert_eq!((track.x, track.y, track.w, track.h), (16, 44, big.0, big.1));
        assert_eq!(free_place(&[track], TILE, 1200), [track.x + track.w + 16, 44]);
        let second = free_place(&[track], big, 1200);
        assert!(second[0] == 16 && second[1] >= track.y + track.h, "{second:?}");
        // Dos teletracks entran lado a lado en una ventana de 1456.
        assert_eq!(free_place(&[track], big, 1456), [16 + big.0 + 16, 44]);
        assert!(16 + 2 * (big.0 + 16) <= 1456);
        // En una ventana más angosta que ella va igual en la primera columna.
        assert_eq!(free_place(&[], big, 600), [16, 44]);
    }

    #[test]
    fn the_plus_stays_small_in_the_corner_above_any_tile_while_the_canvas_scrolls() {
        let l = Layout::new(&[small([900, 300])], (0, 0), 1200, 800);
        assert_eq!((l.plus.x + l.plus.w, l.plus.y + l.plus.h), (1200 - 16, l.view.y + l.view.h - PLUS_GAP));
        assert!(l.plus.w < TILE.0 / 2 && l.plus.h < TILE.1 / 4, "mucho más chico que una miniatura");
        // Una miniatura debajo del +: el clic es del +; fuera de él, de la miniatura.
        let (x, y) = (l.plus.x + 4, l.plus.y + 4);
        assert!(l.tiles[0].contains(x, y));
        assert_eq!(l.focus_at(x, y, Some(0)), Some(Focus::Plus));
        assert_eq!(l.focus_at(l.tiles[0].x + 4, l.tiles[0].y + 4, None), Some(Focus::Machine(0)));
        // El scroll corre las miniaturas, no el +.
        let s = Layout::new(&[small([900, 300])], (100, 40), 1200, 800);
        assert_eq!((s.tiles[0].x, s.tiles[0].y), (800, 260));
        assert_eq!((s.plus.x, s.plus.y), (l.plus.x, l.plus.y));
        // Lo que una miniatura se mete bajo el mixer es del mixer.
        let l = Layout::new(&[small([16, 400])], (0, 0), 1200, 800);
        assert!(l.tiles[0].y + l.tiles[0].h > l.mixer_y);
        assert_eq!(l.focus_at(40, l.mixer_y + 10, None), Some(Focus::Channel(0)));
        // Y el fondo vacío no es de nadie.
        assert_eq!(l.focus_at(700, 100, None), None);
    }

    #[test]
    fn of_two_tiles_that_overlap_the_last_touched_is_on_top() {
        let l = Layout::new(&[small([16, 44]), small([100, 100])], (0, 0), 1200, 800);
        assert_eq!(l.focus_at(120, 120, None), Some(Focus::Machine(1)));
        assert_eq!(l.focus_at(120, 120, Some(0)), Some(Focus::Machine(0)));
        assert_eq!((l.order(None), l.order(Some(0))), (vec![0, 1], vec![1, 0]));
        // Donde la de arriba no llega, sigue estando la otra.
        assert_eq!(l.focus_at(450, 250, Some(0)), Some(Focus::Machine(1)));
    }

    #[test]
    fn a_dragged_tile_snaps_to_the_grid_and_stops_at_the_top_left() {
        assert_eq!(snap(16, 44), [16, 44]);
        assert_eq!(snap(19, 47), [16, 44]);
        assert_eq!(snap(21, 49), [24, 52]);
        assert_eq!(snap(-300, -50), TILE_MIN);
        // Hacia la derecha y abajo no hay tope: el lienzo crece.
        assert_eq!(snap(5000, 3000), [5000, 3004]);
    }

    #[test]
    fn every_machine_tile_is_the_same_size_and_six_fit_the_smallest_window() {
        let l = Layout::new(&placed(6, 1200), (0, 0), 1200, 800);
        assert!(l.tiles.iter().all(|r| (r.w, r.h) == TILE), "todas iguales");
        assert!(l.tiles.iter().all(|r| r.x + r.w <= 1200 - 16 && r.y + r.h < l.mixer_y), "se salen o pisan el mixer");
        // Y no se pisan entre sí.
        for (i, a) in l.tiles.iter().enumerate() {
            for b in &l.tiles[i + 1..] {
                assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y, "{a:?} pisa a {b:?}");
            }
        }
    }

    #[test]
    fn sixteen_strips_and_the_master_fit_any_width() {
        for (w, h) in [(1200, 800), (1728, 1117), (1920, 1080)] {
            let l = Layout::new(&placed(4, w), (0, 0), w, h);
            assert!(l.strips.windows(2).all(|p| p[0].x + p[0].w <= p[1].x), "se pisan en {w}");
            assert!(l.strips[CHANNELS - 1].x + l.strips[CHANNELS - 1].w <= l.master.x);
            assert!(l.master.x + l.master.w <= w && l.master.y + l.master.h <= h - 20);
            assert!(l.tiles.iter().all(|r| r.y + r.h < l.mixer_y), "las máquinas se meten en el mixer en {w}×{h}");
        }
    }

    #[test]
    fn the_mute_square_of_a_tile_goes_before_the_midi_one_and_they_do_not_overlap() {
        let r = Rect { x: 100, y: 40, w: 300, h: 200 };
        let (tag, mute, midi) = (tile_tag(&r, true), tile_mute(&r, true), tile_midi(&r));
        assert!(tag.x + tag.w <= mute.x && mute.x + mute.w <= midi.x && midi.x + midi.w <= r.x + r.w);
        assert!(tile_tag(&r, false).x + tag.w <= tile_mute(&r, false).x);
        for zone in [mute, midi, tile_mute(&r, false)] {
            let led = tile_led(zone);
            assert!(zone.contains(led.x, led.y) && zone.contains(led.x + led.w - 1, led.y + led.h - 1));
        }
    }

    #[test]
    fn a_midi_led_flashes_with_each_new_message_and_goes_out_by_itself() {
        let (led, t0) = (Led::default(), Instant::now());
        let ms = Duration::from_millis;
        assert!(!led.lit(0, t0), "sin mensajes, apagado");
        assert!(led.lit(3, t0 + ms(10)), "llegó algo");
        assert!(led.lit(3, t0 + ms(100)), "queda un momento");
        assert!(!led.lit(3, t0 + ms(200)), "y se apaga solo");
        // Un chorro de mensajes lo deja prendido; al cortarse, se apaga.
        for i in 0..10 {
            assert!(led.lit(4 + i, t0 + ms(300 + 50 * i)));
        }
        assert!(!led.lit(13, t0 + ms(300 + 450 + 150)));
    }

    #[test]
    fn meter_puts_zero_db_at_the_red_line() {
        assert_eq!(meter_pos(0.0), 0.0);
        assert!((meter_pos(1.0) - 0.9).abs() < 1e-6);
        assert!(meter_pos(2.0) > 0.9 && meter_pos(0.25) < 0.7);
        assert_eq!(db(100), "+0.0");
        assert_eq!(db(0), "-inf");
    }
}

#[cfg(test)]
mod cpu_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_cpu_meter_jumps_to_a_peak_and_falls_slowly() {
        let (mut m, t0) = (CpuMeter::default(), Instant::now());
        m.feed(0.3, t0);
        assert_eq!(m.shown(), 0.3);
        // Un pico se ve enseguida; medio segundo después, la mitad.
        m.feed(0.9, t0 + Duration::from_millis(16));
        assert!(m.shown() >= CPU_RED);
        m.feed(0.0, t0 + Duration::from_millis(516));
        assert!((m.shown() - 0.45).abs() < 1e-9, "{}", m.shown());
        // Lo nuevo más alto que lo que va bajando gana.
        m.feed(0.6, t0 + Duration::from_millis(532));
        assert_eq!(m.shown(), 0.6);
    }
}
