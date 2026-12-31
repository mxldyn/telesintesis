//! Detalle de un canal del mixer. Arriba, el recorrido de la señal como una
//! cadena de nodos: la entrada, hasta cuatro efectos y la salida, con los dos
//! envíos colgando del nodo del que se toman (el anterior a la salida si son
//! PRE, la salida si son POST). Abajo, los controles del nodo elegido.
//!
//! El principal ([`MASTER`]) se abre en la misma pantalla: no tiene envíos, su
//! entrada es lo que los canales le mandan y su salida es un par de la interfaz.

use crate::home::{CHANNELS, Drag, MASTER, Rect, db, fader, kind, meter, meter_pos, text, text_c, text_r, text_w};
use crate::save::{focus_ring, glass, key_label, readout};
use crate::setup::{Channel, FxSetup, IN_PAIRS, VstSetup, gain_db, in_label, out_label};
use crate::{App, View};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::{Duration, Instant};
use tele_engine::mixer::{FX_SLOTS, OUT_PAIRS};
use tele_gfx::skin::{self, hue, tok};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::HostView;
use tele_ui::fxdraw::{filter_response, fx_icon, switch};
use tele_ui::i18n::t;
use tele_ui::typed::{Field, closest_value, shown_number};
use teleplug::{Descriptor, Graph, ParamInfo, ParamKind, Unit};

const ROW: i32 = 20;
/// Alto de un nodo de la cadena y separación entre nodos (y entre filas).
const NODE_H: i32 = 52;
const GAP: i32 = 26;
/// Ancho de los nodos de entrada, salida y envío, y de los de efecto.
const IO_W: i32 = 132;
const FX_W: i32 = 148;
/// Alto del recuadro de la cadena: título, fila de nodos y fila de envíos.
const CHAIN_H: i32 = 20 + 14 + NODE_H + GAP + NODE_H + 12;
/// Ancho de la lista de opciones de un nodo.
const LIST_W: i32 = 340;
/// Perillas del canal, como las numera [`App::turn_knob`].
const PAN: usize = 0;
const GAIN: usize = 3;
/// Dos clics así de seguidos sobre lo mismo son un doble clic.
const DOUBLE: Duration = Duration::from_millis(400);
/// Cuánto se retiene el pico que muestra un medidor.
const HOLD: Duration = Duration::from_millis(1500);

/// Un nodo de la cadena: lo que se elige para configurar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Node {
    #[default]
    Input,
    Fx(usize),
    Output,
    /// 0 = envío A, 1 = envío B.
    Send(usize),
}

/// Los nodos en el orden en que los recorre TAB; el principal no tiene envíos.
fn node_order(fx: usize, sends: bool) -> Vec<Node> {
    let mut v = vec![Node::Input];
    v.extend((0..fx).map(Node::Fx));
    v.push(Node::Output);
    if sends {
        v.extend([Node::Send(0), Node::Send(1)]);
    }
    v
}

/// Lo que se toca con el ratón.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Node(Node),
    /// La × de un efecto.
    Remove(usize),
    /// El + de la cadena.
    Add,
    /// Fila del menú de plugins.
    Pick(usize),
    /// Fila de la lista del nodo elegido.
    Row(usize),
    /// Perilla del canal: pan, envío A, envío B o ganancia.
    Knob(usize),
    /// La cifra debajo de una perilla del canal: doble clic la deja escribir.
    KnobValue(usize),
    Fader,
    Mute,
    Solo,
    /// El nombre del canal, en la barra de título: un clic lo deja escribir.
    Name,
    /// Botón PRE (`true`) o POST de un envío.
    Pre(usize, bool),
    /// Perilla de un parámetro del efecto.
    Param(usize),
    /// La cifra debajo de un parámetro del efecto: doble clic la deja escribir.
    ParamValue(usize),
    /// Botón que deja un parámetro del efecto en un valor.
    Choice(usize, f32),
    /// Fila de la tabla de parámetros del efecto.
    Legend(usize),
    /// Los botones del panel de un VST: abrir su ventana, asignar perillas,
    /// guardar un preset, y la lista de presets con sus filas.
    VstOpen,
    VstAssign,
    VstSave,
    VstPreset,
    VstPresetPick(usize),
}

/// En qué nivel está el menú de plugins: los efectos de fábrica (con la
/// entrada a los VST al final), las marcas de VST, o los de una marca.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Level {
    #[default]
    Root,
    Vendors,
    Plugins(usize),
}

/// Lo que hace una fila del menú de plugins.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuRow {
    /// Un plugin del registro (de fábrica o .wasm).
    Plugin(usize),
    /// «VST plugin…»: entra a las marcas.
    VstFolder,
    /// Vuelve al nivel de arriba.
    Back,
    /// Una marca: entra a sus plugins.
    Vendor(usize),
    /// Un VST del catálogo.
    Vst(usize),
    /// Un aviso: no hace nada.
    Note,
}

/// Ancho del menú de plugins: más ancho con nombres de VST.
const MENU_W: i32 = 176;
const VST_MENU_W: i32 = 288;
const MENU_ROW: i32 = 22;

/// Menú de plugins abierto: el lugar de la cadena que cambia (`None` = se
/// agrega uno al final), dónde cuelga y la fila con el cursor.
#[derive(Clone, Copy, Debug)]
struct Menu {
    slot: Option<usize>,
    x: i32,
    y: i32,
    cursor: usize,
    level: Level,
    /// Primera fila a la vista (las listas largas corren).
    top: usize,
}

/// Perilla de un efecto agarrada con el ratón: cuál, dónde y con qué valor
/// (0..1) se la agarró.
#[derive(Clone, Copy, Debug)]
struct FxDrag {
    param: usize,
    x: i32,
    y: i32,
    start: f32,
}

#[derive(Default)]
pub struct Detail {
    node: Node,
    /// Fila con el cursor en la lista del nodo elegido.
    cursor: usize,
    /// Parámetro elegido del efecto.
    param: usize,
    /// Recién abierto: el cursor va a la opción vigente.
    fresh: bool,
    /// Zonas dibujadas, para el ratón; la última gana.
    hits: Vec<(Rect, Hit)>,
    menu: Option<Menu>,
    fx_drag: Option<FxDrag>,
    last_click: Option<(Instant, Hit)>,
    /// Escribiendo el valor de una perilla (`KnobValue` o `ParamValue`): cuál
    /// y lo escrito.
    edit: Option<(Hit, Field)>,
    /// Ancho del lienzo y tramo del fader (arriba, alto) del último dibujo.
    width: i32,
    fader: (i32, i32),
    /// Medidores de entrada y de salida (izquierda y derecha de cada uno),
    /// con su caída, y el pico retenido de cada uno (lineal) con el momento
    /// en que se lo vio.
    meters: [[f32; 2]; 2],
    holds: [Option<(f64, Instant)>; 2],
    /// Filas del menú de plugins que entraron en el último dibujo.
    menu_fit: usize,
    /// La lista de presets de un VST abierta: la fila con el cursor.
    presets: Option<usize>,
    /// Escribiendo el nombre de un preset para guardarlo.
    naming: Option<String>,
    /// Escribiendo el nombre del canal.
    rename: Option<String>,
}

impl Detail {
    pub fn open(&mut self) {
        *self = Self { fresh: true, ..Self::default() };
    }

    /// Se está escribiendo el valor de una perilla: las teclas son todas suyas.
    pub fn editing(&self) -> bool {
        self.edit.is_some() || self.naming.is_some() || self.rename.is_some()
    }

    /// Deja de escribir la cifra sin cambiar nada.
    pub fn cancel_edit(&mut self) {
        (self.edit, self.naming, self.rename) = (None, None, None);
    }
}

/// Dónde va cada nodo de la cadena.
#[derive(Debug, PartialEq)]
struct Chain {
    input: Rect,
    fx: Vec<Rect>,
    /// El + para agregar un efecto, mientras quede lugar.
    add: Option<Rect>,
    output: Rect,
    sends: [Rect; 2],
    /// El nodo del que cuelga cada envío.
    taps: [Rect; 2],
}

/// El recuadro de la cadena en un lienzo de ancho `w`: con la fila de los
/// envíos o, para el principal, sin ella.
fn chain_area(w: i32, sends: bool) -> Rect {
    Rect { x: 16, y: 64, w: w - 32, h: if sends { CHAIN_H } else { CHAIN_H - NODE_H - GAP } }
}

/// Arma la cadena: entrada → efectos → (+) → salida en una fila y, en otra
/// más abajo, cada envío debajo del nodo del que se toma: el anterior a la
/// salida si es PRE, la salida si es POST. Dos envíos tomados del mismo nodo
/// quedan uno al lado del otro.
fn chain_layout(area: Rect, fx: usize, pre: [bool; 2]) -> Chain {
    let y = area.y + 34;
    let mut x = area.x + 20;
    let mut place = |w: i32| {
        let r = Rect { x, y, w, h: NODE_H };
        x += w + GAP;
        r
    };
    let input = place(IO_W);
    let fx: Vec<Rect> = (0..fx.min(FX_SLOTS)).map(|_| place(FX_W)).collect();
    let add = (fx.len() < FX_SLOTS).then(|| {
        let r = place(36);
        Rect { y: y + 8, h: NODE_H - 16, ..r }
    });
    let output = place(IO_W);
    let before = fx.last().copied().unwrap_or(input);
    let taps = pre.map(|p| if p { before } else { output });
    let second = if pre[0] == pre[1] { IO_W + 12 } else { 0 };
    let send = |x: i32| Rect { x, y: y + NODE_H + GAP, w: IO_W, h: NODE_H };
    Chain { input, fx, add, output, sends: [send(taps[0].x), send(taps[1].x + second)], taps }
}

/// Una opción de la lista de un nodo.
struct Opt {
    /// Lo que se guarda en el proyecto.
    value: String,
    label: String,
    /// Aclaración, a la derecha.
    tag: String,
    /// Color de lo que nombra (el de su máquina), si lo tiene.
    swatch: Option<u32>,
    /// No se puede usar ahora: un par que la interfaz no tiene.
    dim: bool,
}

impl Opt {
    fn plain(value: &str, label: &str) -> Self {
        Self { value: value.into(), label: label.into(), tag: String::new(), swatch: None, dim: false }
    }
}

/// Con qué parámetros va enlazado el `param` (él incluido) y cuál manda, si
/// el interruptor de su enlace está puesto según `value_of`. Al mover uno del
/// grupo manda ése; al poner el interruptor, el primero.
fn linked(d: &Descriptor, param: usize, value_of: impl Fn(usize) -> f32) -> Option<(usize, Vec<usize>)> {
    d.links.iter().find_map(|link| {
        let toggle = d.param_index(&link.toggle)?;
        let group: Vec<usize> = link.params.iter().filter_map(|id| d.param_index(id)).collect();
        let leader = if group.contains(&param) { param } else { *group.first()? };
        ((toggle == param || group.contains(&param)) && value_of(toggle) >= 0.5).then_some((leader, group))
    })
}

/// Texto del valor de un parámetro. Un tiempo en pasos que no cae en una
/// fracción con nombre se muestra en milisegundos, al `tempo` del momento.
fn fx_text(info: &ParamInfo, plain: f32, tempo: f64) -> String {
    if info.unit == Unit::Steps && info.snap_at(plain).is_none() {
        return format!("{:.0}ms", plain as f64 * 15_000.0 / tempo.max(1.0));
    }
    info.format(plain)
}

/// El valor de un parámetro de efecto para lo escrito. Si la perilla
/// muestra el valor en sus unidades ("6k" → 6000 Hz, "40" %), va tal cual;
/// si no (tiempos musicales, opciones), al más parecido de lo que puede
/// mostrar.
fn typed_plain(info: &ParamInfo, typed: &str, tempo: f64) -> Option<f32> {
    let (lo, hi) = (info.to_plain(0.0).min(info.to_plain(1.0)), info.to_plain(0.0).max(info.to_plain(1.0)));
    if let Some(t) = shown_number(typed)
        && info.steps().is_none()
        && (lo..=hi).contains(&t)
        && shown_number(&fx_text(info, t, tempo)).is_some_and(|back| (back - t).abs() <= t.abs().max(1.0) * 0.02)
    {
        return Some(t);
    }
    // Si no, entre lo que puede mostrar (una grilla fina, o sus pasos): un
    // nombre igual gana; si no, el número más cercano.
    let n = info.steps().map_or(2_000, |s| s.max(1));
    let plains = (0..=n).map(|k| info.to_plain(k as f32 / n as f32));
    let shown: Vec<(f32, String)> = plains.map(|p| (p, fx_text(info, p, tempo))).collect();
    if let Some((p, _)) = shown.iter().find(|(_, text)| text.trim().eq_ignore_ascii_case(typed.trim())) {
        return Some(*p);
    }
    let want = shown_number(typed)?;
    shown
        .iter()
        .filter_map(|(p, text)| shown_number(text).map(|v| (*p, (v - want).abs())))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
}

/// Cómo se guarda que el principal sale por el par `k` (desde 1): `master`
/// es el primero, como en un proyecto que no dice nada.
fn main_out(k: usize) -> String {
    if k <= 1 { "master".into() } else { format!("out {k}") }
}

/// Texto de un pico lineal en dB.
fn peak_text(peak: f64) -> String {
    if peak <= 1e-5 { "-inf dB".into() } else { format!("{:+.1} dB", 20.0 * peak.log10()) }
}

fn gain_text(gain: u8) -> String {
    let db = gain_db(gain);
    if db == 0.0 { "0.0 dB".into() } else { format!("{db:+.1} dB") }
}

fn pan_text(pan: u8) -> String {
    match pan as i32 - 64 {
        0 => "C".to_string(),
        d if d < 0 => format!("L {}", -d * 100 / 64),
        d => format!("R {}", d * 100 / 63),
    }
}

// ---------- primitivas ----------

/// Un recuadro: el marco con su título arriba y, adentro, la cara.
/// El título del que tiene los controles va en tinta.
fn panel(c: &mut Canvas, r: Rect, title: &str, focus: bool) {
    skin::frame(c, r);
    skin::panel(c, Rect { x: r.x + 3, y: r.y + 21, w: r.w - 6, h: r.h - 24 });
    text(c, r.x + 8, r.y + 3, &title.to_lowercase(), if focus { tok::ink() } else { tok::label() });
}

/// Un nodo de la cadena, como una tecla: su papel arriba y, en un visor, lo
/// que tiene puesto. El elegido queda apretado, con el contorno del foco.
/// `stripe`: una raya del matiz de lo que entra; `live`: tiene algo puesto.
/// Devuelve cuánto baja lo que lleva encima.
fn node(c: &mut Canvas, r: Rect, label: &str, name: &str, on: bool, stripe: Option<u32>, live: bool) -> i32 {
    let dy = skin::key(c, r, on);
    if on {
        focus_ring(c, r);
    }
    if let Some(color) = stripe {
        c.rect(r.x + 7, r.y + 7 + dy, 2, 12, color);
    }
    let lx = r.x + if stripe.is_some() { 14 } else { 10 };
    text(c, lx, r.y + 5 + dy, &label.to_lowercase(), if on { tok::ink() } else { tok::label_dim() });
    let window = Rect { x: r.x + 6, y: r.y + 24 + dy, w: r.w - 12, h: 20 };
    skin::screen(c, window);
    let shown: String = name.to_lowercase().chars().take(((r.w - 24) / 8) as usize).collect();
    if live {
        c.text(window.x + 5, window.y + 2, &shown, tok::lit());
    } else {
        text(c, window.x + 5, window.y + 2, &shown, glass(0.35));
    }
    dy
}

/// Medidor de dos barras con la escala en dB a su derecha.
fn scale_meter(c: &mut Canvas, x: i32, y: i32, h: i32, [left, right]: [f32; 2]) {
    meter(c, x, y, 14, h, left);
    meter(c, x + 18, y, 14, h, right);
    for db in [0, -12, -24, -36, -48] {
        let ty = y + h - ((db as f32 + 54.0) / 60.0 * h as f32).round() as i32;
        c.rect(x + 37, ty, 4, 1, if db == 0 { tok::focus() } else { skin::mix(tok::panel(), tok::label(), 0.35) });
        text(c, x + 47, ty - 8, &db.to_string(), tok::label_dim());
    }
}

/// Una leyenda y, al lado, su valor en un visor (en rojo si `hot`).
fn labelled(c: &mut Canvas, x: i32, y: i32, label: &str, value: &str, hot: bool) {
    text(c, x, y, label, tok::label_dim());
    let vx = x + if label.is_empty() { 0 } else { text_w(label) + 8 };
    readout(c, vx, y - 1, value, if hot { tok::alert() } else { tok::lit() });
}

impl App {
    fn descriptor(&self, plugin: &str) -> Option<Descriptor> {
        self.plugins.find(plugin).and_then(|i| self.plugins.get(i)).map(|f| f.descriptor.clone())
    }

    /// Cómo se llama un efecto de una cadena.
    fn fx_name(&self, fx: &FxSetup) -> String {
        match &fx.vst {
            Some(v) => v.name.clone(),
            None => self.descriptor(&fx.plugin).map_or(format!("{} ?", fx.plugin), |d| d.name),
        }
    }

    /// El VST del efecto de (`ch`, `slot`), si es uno.
    fn vst_of(&self, ch: usize, slot: usize) -> Option<&VstSetup> {
        self.chan(ch).fx.get(slot).and_then(|fx| fx.vst.as_ref())
    }

    /// Valor (0..1) de la perilla `knob` del panel de un VST.
    fn vst_knob_value(&self, ch: usize, slot: usize, knob: usize) -> f32 {
        let Some(v) = self.vst_of(ch, slot) else { return 0.0 };
        match (v.knobs.get(knob), self.vst.live.get(&v.key)) {
            (Some(k), Some(live)) => live.plugin.get(k.param as usize),
            _ => 0.0,
        }
    }

    fn vst_set_knob(&mut self, ch: usize, slot: usize, knob: usize, value: f32) {
        let Some((key, param)) = self.vst_of(ch, slot).and_then(|v| v.knobs.get(knob).map(|k| (v.key, k.param as usize))) else { return };
        if let Some(live) = self.vst.live.get_mut(&key) {
            live.plugin.set(param, value.clamp(0.0, 1.0));
        }
    }

    /// El plugin de (`ch`, `slot`) está en modo asignación.
    fn vst_assigning(&self, ch: usize, slot: usize) -> bool {
        self.vst_of(ch, slot).and_then(|v| self.vst.live.get(&v.key)).is_some_and(|l| l.assign)
    }

    /// Abre la ventana del plugin; con `assign`, además entra (o sale, si ya
    /// estaba) al modo en que lo que se toca ahí pasa a ser una perilla.
    fn vst_open(&mut self, ch: usize, slot: usize, assign: bool) {
        let Some(key) = self.vst_of(ch, slot).map(|v| v.key) else { return };
        let Some(live) = self.vst.live.get_mut(&key) else { return };
        if assign && live.assign {
            live.assign = false;
            return;
        }
        match live.plugin.open_editor() {
            Ok(()) => {
                // Lo que se tocó antes no cuenta.
                live.plugin.take_edits();
                live.assign = assign;
            }
            Err(e) => self.message = format!("⚠ {e}"),
        }
    }

    /// Saca la perilla `knob` del panel de un VST.
    fn vst_drop_knob(&mut self, ch: usize, slot: usize, knob: usize) {
        if let Some(v) = self.chan_mut(ch).fx.get_mut(slot).and_then(|fx| fx.vst.as_mut())
            && knob < v.knobs.len()
        {
            v.knobs.remove(knob);
        }
    }

    /// Las filas del menú de plugins en un nivel: qué hace cada una, su
    /// nombre y una aclaración a la derecha.
    fn fx_menu_rows(&self, level: Level) -> Vec<(MenuRow, String, String)> {
        let catalog = &self.vst.catalog;
        let vendors = crate::vst::vendors(catalog);
        let vendor_name = |v: &String| if v.is_empty() { t("vst.no_vendor").to_string() } else { v.clone() };
        match level {
            Level::Root => {
                let mut rows: Vec<_> = self.plugins.iter().enumerate().map(|(i, f)| (MenuRow::Plugin(i), f.descriptor.name.clone(), String::new())).collect();
                rows.push((MenuRow::VstFolder, t("vst.menu").to_string(), "▸".into()));
                rows
            }
            Level::Vendors => {
                let mut rows = vec![(MenuRow::Back, "< ..".to_string(), String::new())];
                if vendors.is_empty() {
                    rows.push((MenuRow::Note, t("vst.empty").to_string(), String::new()));
                }
                rows.extend(vendors.iter().enumerate().map(|(i, v)| (MenuRow::Vendor(i), vendor_name(v), crate::vst::of_vendor(catalog, v).len().to_string())));
                rows
            }
            Level::Plugins(v) => {
                let mut rows = vec![(MenuRow::Back, "< ..".to_string(), String::new())];
                if let Some(vendor) = vendors.get(v) {
                    rows.extend(crate::vst::of_vendor(catalog, vendor).into_iter().map(|i| (MenuRow::Vst(i), catalog[i].name.clone(), catalog[i].format.tag().to_string())));
                }
                rows
            }
        }
    }

    /// Hace lo que dice la fila `row` del menú: elegir un plugin (y cerrarlo)
    /// o cambiar de nivel.
    fn menu_activate(&mut self, ch: usize, menu: Menu, row: usize) {
        let Some((action, ..)) = self.fx_menu_rows(menu.level).get(row).cloned() else { return };
        let go = |level: Level, cursor: usize| Some(Menu { level, cursor, top: 0, ..menu });
        self.detail.menu = match (action, menu.level) {
            (MenuRow::Plugin(i), _) => {
                self.pick_fx(ch, menu.slot, i);
                None
            }
            (MenuRow::Vst(i), _) => {
                self.pick_vst(ch, menu.slot, i);
                None
            }
            (MenuRow::VstFolder, _) => go(Level::Vendors, 1),
            (MenuRow::Vendor(v), _) => go(Level::Plugins(v), 1),
            (MenuRow::Back, Level::Plugins(v)) => go(Level::Vendors, v + 1),
            (MenuRow::Back, _) => go(Level::Root, self.plugins.len()),
            (MenuRow::Note, _) => Some(menu),
        };
    }

    /// Pone el VST número `index` del catálogo en la cadena (en `slot` o,
    /// con `None`, al final), lo carga y abre su ventana.
    fn pick_vst(&mut self, ch: usize, slot: Option<usize>, index: usize) {
        let Some(info) = self.vst.catalog.get(index).cloned() else { return };
        let setup = self.vst_setup(&info);
        let fx = &mut self.chan_mut(ch).fx;
        let slot = match slot {
            Some(s) if s < fx.len() => {
                fx[s] = setup;
                s
            }
            None if fx.len() < FX_SLOTS => {
                fx.push(setup);
                fx.len() - 1
            }
            _ => return,
        };
        self.push_fx_slot(ch, slot);
        self.select(ch, Node::Fx(slot));
        self.vst_open(ch, slot, false);
    }

    /// Lo que el nodo tiene elegido en su lista.
    fn current(&self, ch: usize, node: Node) -> String {
        let c = self.chan(ch);
        match node {
            // El principal no elige entrada, y su salida es un par de la interfaz.
            Node::Input if ch == MASTER => String::new(),
            Node::Output if ch == MASTER => main_out(self.main_pair()),
            Node::Input => c.input.clone(),
            Node::Output => c.output.clone(),
            Node::Send(k) => c.send_to(k).to_string(),
            Node::Fx(_) => String::new(),
        }
    }

    /// Las opciones de la lista de un nodo. Entrada: ninguna, cada máquina o
    /// externa con audio y los pares de entradas de la interfaz. Salida y
    /// envíos: los otros canales y los pares de salidas físicas (la salida,
    /// además, el principal). Un par que la interfaz no tiene sólo aparece si
    /// es el elegido, para que se vea por qué no suena. El par por el que
    /// sale el principal no se ofrece a los canales: para eso está MASTER.
    ///
    /// Para el principal, la entrada lista los canales que le llegan (elegir
    /// uno lo abre) y la salida, los pares de salidas de la interfaz.
    fn options(&self, ch: usize, node: Node) -> Vec<Opt> {
        let current = self.current(ch, node);
        let mut v = Vec::new();
        match node {
            Node::Fx(_) => {}
            Node::Input if ch == MASTER => {
                for i in (0..CHANNELS).filter(|&i| self.setup.channels[i].output == "master" && self.channel_live(i)) {
                    let value = format!("ch {}", i + 1);
                    v.push(Opt { label: self.dest_label(&value), tag: String::new(), swatch: Some(self.channel_color(i)), dim: false, value });
                }
            }
            Node::Output if ch == MASTER => {
                let device: String = self.engine.device_name.chars().take(22).collect();
                for k in 1..=OUT_PAIRS {
                    let (value, have) = (main_out(k), k <= self.out_pairs());
                    if have || value == current {
                        let tag = if have { device.clone() } else { t("ch.missing").to_string() };
                        v.push(Opt { value, label: out_label(k), tag, swatch: None, dim: !have });
                    }
                }
            }
            Node::Input => {
                v.push(Opt::plain("", t("none")));
                for name in self.names.project_sources().iter() {
                    let tag = t(if crate::fleet::KINDS.contains(&crate::fleet::kind_of(name)) { "ch.machine" } else { "ch.external" }).to_string();
                    v.push(Opt { value: name.clone(), label: name.clone(), tag, swatch: Some(kind(name).2), dim: false });
                }
                let device: String = self.engine.audio.input.as_deref().unwrap_or(t("ch.interface")).chars().take(20).collect();
                for k in 1..=IN_PAIRS {
                    let (value, have) = (format!("in {k}"), k <= self.engine.in_channels.div_ceil(2));
                    if have || value == current {
                        let tag = if have { device.clone() } else { t("ch.missing").to_string() };
                        v.push(Opt { value, label: in_label(k), tag, swatch: None, dim: !have });
                    }
                }
            }
            Node::Output | Node::Send(_) => {
                if node == Node::Output {
                    // Al lado, por qué salidas sale el principal.
                    v.push(Opt { tag: out_label(self.main_pair()).to_lowercase(), ..Opt::plain("master", "master") });
                }
                for i in (0..CHANNELS).filter(|&i| i != ch) {
                    let value = format!("ch {}", i + 1);
                    let swatch = self.channel_live(i).then(|| self.channel_color(i));
                    v.push(Opt { label: self.dest_label(&value), tag: String::new(), swatch, dim: false, value });
                }
                for k in 1..=OUT_PAIRS {
                    let (value, have) = (format!("out {k}"), k <= self.out_pairs());
                    if (have && k != self.main_pair()) || value == current {
                        let tag = if have { String::new() } else { t("ch.missing").to_string() };
                        v.push(Opt { label: self.dest_label(&value), tag, swatch: None, dim: !have, value });
                    }
                }
                v.push(Opt::plain("none", t("none")));
            }
        }
        v
    }

    fn dest_label(&self, dest: &str) -> String {
        if dest == "master" {
            "master".into()
        } else if let Some(n) = dest.strip_prefix("ch ").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=CHANNELS).contains(n)) {
            let label = self.channel_label(n - 1, 10);
            format!("{n:02} {}", if label.is_empty() { "—".into() } else { label })
        } else if let Some(k) = dest.strip_prefix("out ").and_then(|n| n.parse::<usize>().ok()).filter(|k| *k >= 1) {
            out_label(k)
        } else {
            t("none").into()
        }
    }

    /// Elige un nodo: el cursor de su lista va a la opción vigente.
    fn select(&mut self, ch: usize, node: Node) {
        (self.detail.node, self.detail.param) = (node, 0);
        let current = self.current(ch, node);
        self.detail.cursor = self.options(ch, node).iter().position(|o| o.value == current).unwrap_or(0);
    }

    /// El nodo elegido existe: si era un efecto que ya no está, pasa al que
    /// quedó en su lugar (o al anterior, o a la entrada).
    fn fix_node(&mut self, ch: usize) {
        let fx = self.chan(ch).fx.len();
        match self.detail.node {
            Node::Fx(slot) if slot >= fx => self.select(ch, if fx == 0 { Node::Input } else { Node::Fx(fx - 1) }),
            // El principal no tiene envíos.
            Node::Send(_) if ch == MASTER => self.select(ch, Node::Output),
            Node::Fx(slot) => {
                let fx = &self.chan(ch).fx[slot];
                let params = match &fx.vst {
                    Some(v) => v.knobs.len(),
                    None => self.descriptor(&fx.plugin).map_or(0, |d| d.params.len()),
                };
                self.detail.param = self.detail.param.min(params.saturating_sub(1));
            }
            _ => {}
        }
    }

    /// Aplica la fila `row` de la lista del nodo elegido.
    fn apply_choice(&mut self, ch: usize, row: usize) {
        let node = self.detail.node;
        let Some(value) = self.options(ch, node).get(row).map(|o| o.value.clone()) else { return };
        // En el principal, la entrada es la lista de canales que le llegan:
        // elegir uno abre su detalle.
        if ch == MASTER && node == Node::Input {
            if let tele_engine::mixer::Dest::Channel(n) = crate::setup::parse_dest(&value) {
                self.detail.open();
                self.view = View::Channel(n as usize);
            }
            return;
        }
        let c = self.chan_mut(ch);
        match node {
            Node::Input => c.input = value,
            Node::Output => c.output = value,
            Node::Send(k) => *c.send_to_mut(k) = value,
            Node::Fx(_) => return,
        }
        self.detail.cursor = row;
        self.push_routing(ch);
        // El ruteo cambia a quién deja sonar un solo.
        for i in 0..CHANNELS {
            self.push_levels(i);
        }
    }

    fn set_send_pre(&mut self, ch: usize, send: usize, pre: bool) {
        *self.chan_mut(ch).send_pre_mut(send) = pre;
        self.push_levels(ch);
    }

    /// Vuelve una perilla del canal a su punto de partida: la ganancia y los
    /// envíos a 0 dB, el pan al centro.
    fn reset_knob(&mut self, ch: usize, knob: usize) {
        let c = self.chan_mut(ch);
        match knob {
            PAN => c.pan = 64,
            GAIN => c.gain = 64,
            _ => *c.send_mut(knob - 1) = 100,
        }
        self.push_levels(ch);
    }

    /// La perilla que mueven ←→ en el nodo elegido.
    fn node_knob(&self) -> Option<usize> {
        match self.detail.node {
            Node::Input => Some(GAIN),
            // El principal no tiene pan.
            Node::Output if self.view == View::Channel(MASTER) => None,
            Node::Output => Some(PAN),
            Node::Send(k) => Some(k + 1),
            Node::Fx(_) => None,
        }
    }

    // ---------- efectos ----------

    /// Abre el menú de plugins para cambiar el efecto de `slot` o, con
    /// `None`, para agregar uno; cuelga de `at` o, sin él, de su nodo.
    fn open_fx_menu(&mut self, ch: usize, slot: Option<usize>, at: Option<(i32, i32)>) {
        let fx = &self.chan(ch).fx;
        if self.plugins.iter().next().is_none() || (slot.is_none() && fx.len() >= FX_SLOTS) {
            return;
        }
        let current = slot.and_then(|s| fx.get(s)).and_then(|fx| self.plugins.find(&fx.plugin));
        let c = self.chan(ch);
        let lay = chain_layout(chain_area(self.detail.width.max(1200), ch != MASTER), c.fx.len(), [c.send_a_pre, c.send_b_pre]);
        let under = match slot {
            Some(s) => lay.fx.get(s).copied(),
            None => lay.add,
        };
        let (x, y) = at.or(under.map(|r| (r.x + 8, r.y + r.h + 4))).unwrap_or((40, 160));
        (self.detail.presets, self.detail.naming) = (None, None);
        self.detail.menu = Some(Menu { slot, x, y, cursor: current.unwrap_or(0), level: Level::Root, top: 0 });
    }

    /// Pone el plugin número `plugin` en el lugar `slot` de la cadena (con
    /// sus valores iniciales) o, con `None`, lo agrega al final.
    fn pick_fx(&mut self, ch: usize, slot: Option<usize>, plugin: usize) {
        let Some(id) = self.plugins.get(plugin).map(|f| f.descriptor.id.clone()) else { return };
        let fx = &mut self.chan_mut(ch).fx;
        let slot = match slot {
            Some(s) if s < fx.len() => {
                if fx[s].plugin == id {
                    return;
                }
                fx[s] = FxSetup { plugin: id, params: Default::default(), vst: None };
                s
            }
            None if fx.len() < FX_SLOTS => {
                fx.push(FxSetup { plugin: id, params: Default::default(), vst: None });
                fx.len() - 1
            }
            _ => return,
        };
        self.push_fx_slot(ch, slot);
        self.select(ch, Node::Fx(slot));
    }

    fn remove_fx(&mut self, ch: usize, slot: usize) {
        if slot >= self.chan(ch).fx.len() {
            return;
        }
        self.chan_mut(ch).fx.remove(slot);
        // Los de atrás se corren un lugar: se rearman desde acá.
        for s in slot..FX_SLOTS {
            self.push_fx_slot(ch, s);
        }
        if let Node::Fx(chosen) = self.detail.node
            && chosen > slot
        {
            self.detail.node = Node::Fx(chosen - 1);
        }
        self.fix_node(ch);
    }

    fn put_fx_param(&mut self, ch: usize, slot: usize, param: usize, id: &str, value: f32) {
        self.chan_mut(ch).fx[slot].params.insert(id.to_string(), value);
        self.engine.send(tele_engine::EngineCmd::FxParam { channel: ch, slot, param, value });
    }

    /// Pone un parámetro de un efecto, en sus unidades. Los que van enlazados
    /// con él (los dos tiempos de un delay con SYNC) lo siguen.
    fn set_fx_param(&mut self, ch: usize, slot: usize, param: usize, value: f32) {
        let Some(fx) = self.chan(ch).fx.get(slot) else { return };
        let Some(d) = self.descriptor(&fx.plugin) else { return };
        let Some(info) = d.params.get(param) else { return };
        self.put_fx_param(ch, slot, param, &info.id, value);
        let fx = self.chan(ch).fx[slot].clone();
        if let Some((leader, group)) = linked(&d, param, |k| self.fx_value(&fx, k)) {
            let value = self.fx_value(&fx, leader);
            for k in group.into_iter().filter(|&k| k != leader) {
                self.put_fx_param(ch, slot, k, &d.params[k].id, value);
            }
        }
    }

    /// Mueve un parámetro `steps` pasos: de a un valor si tiene pocos, de a
    /// 1/127 de su recorrido si es continuo.
    fn turn_fx_param(&mut self, ch: usize, slot: usize, param: usize, steps: i32) {
        if self.vst_of(ch, slot).is_some() {
            let value = self.vst_knob_value(ch, slot, param) + steps as f32 / 127.0;
            return self.vst_set_knob(ch, slot, param, value);
        }
        let Some(fx) = self.chan(ch).fx.get(slot) else { return };
        let Some(d) = self.descriptor(&fx.plugin) else { return };
        let Some(info) = d.params.get(param) else { return };
        let now = self.fx_value(fx, param);
        let value = match info.steps() {
            Some(n) => (now.round() as i32 + steps.signum()).clamp(0, n as i32 - 1) as f32,
            None => info.to_plain(info.to_norm(now) + steps as f32 / 127.0),
        };
        self.set_fx_param(ch, slot, param, value);
    }

    fn reset_fx_param(&mut self, ch: usize, slot: usize, param: usize) {
        let Some(fx) = self.chan(ch).fx.get(slot) else { return };
        if let Some(default) = self.descriptor(&fx.plugin).and_then(|d| d.params.get(param).map(|p| p.default)) {
            self.set_fx_param(ch, slot, param, default);
        }
    }

    // ---------- teclado y ratón ----------

    pub fn channel_key(&mut self, key: KeyEvent, ch: usize) {
        // Escribiendo el nombre del canal: todas las teclas son suyas.
        if let Some(name) = self.detail.rename.as_mut() {
            if key.kind == KeyEventKind::Release {
                return;
            }
            match key.code {
                KeyCode::Enter => {
                    let name = self.detail.rename.take().unwrap_or_default();
                    self.chan_mut(ch).name = name.trim().to_string();
                }
                KeyCode::Esc => self.detail.rename = None,
                KeyCode::Backspace => {
                    name.pop();
                }
                KeyCode::Char(c) if !c.is_control() && name.chars().count() < 24 => name.push(c),
                _ => {}
            }
            return;
        }
        // Escribiendo el nombre de un preset: todas las teclas son suyas.
        if let Some(name) = self.detail.naming.as_mut() {
            if key.kind == KeyEventKind::Release {
                return;
            }
            match key.code {
                KeyCode::Enter => {
                    let name = self.detail.naming.take().unwrap_or_default();
                    if let Node::Fx(slot) = self.detail.node {
                        self.vst_save_preset(ch, slot, &name);
                    }
                }
                KeyCode::Esc => self.detail.naming = None,
                KeyCode::Backspace => {
                    name.pop();
                }
                KeyCode::Char(c) if !c.is_control() && name.chars().count() < 32 => name.push(c),
                _ => {}
            }
            return;
        }
        // Escribiendo el valor de una perilla: todas las teclas son suyas.
        if let Some((_, field)) = self.detail.edit.as_mut() {
            if key.kind == KeyEventKind::Release {
                return;
            }
            match key.code {
                KeyCode::Enter => self.apply_edit(ch),
                KeyCode::Esc => self.detail.edit = None,
                code => field.key(code),
            }
            return;
        }
        // Mantener p / a / b: las flechas mueven esa perilla.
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
        // Con el menú de plugins abierto, las teclas son suyas.
        if let Some(menu) = self.detail.menu {
            let rows = self.fx_menu_rows(menu.level);
            let last = rows.len().saturating_sub(1);
            let page = self.detail.menu_fit.max(2) - 1;
            let to = |cursor: usize| Some(Menu { cursor: cursor.min(last), ..menu });
            let back = rows.iter().position(|r| r.0 == MenuRow::Back);
            let enters = matches!(rows.get(menu.cursor), Some((MenuRow::VstFolder | MenuRow::Vendor(_), ..)));
            match key.code {
                KeyCode::Up => self.detail.menu = to(menu.cursor.saturating_sub(1)),
                KeyCode::Down => self.detail.menu = to(menu.cursor + 1),
                KeyCode::PageUp => self.detail.menu = to(menu.cursor.saturating_sub(page)),
                KeyCode::PageDown => self.detail.menu = to(menu.cursor + page),
                KeyCode::Enter => self.menu_activate(ch, menu, menu.cursor),
                KeyCode::Right if enters => self.menu_activate(ch, menu, menu.cursor),
                // Escape y ← suben un nivel; desde el primero, Escape cierra.
                KeyCode::Esc | KeyCode::Left if back.is_some() => self.menu_activate(ch, menu, back.unwrap_or(0)),
                KeyCode::Esc => self.detail.menu = None,
                _ => {}
            }
            return;
        }
        // Con la lista de presets abierta, ídem.
        if let (Some(cursor), Node::Fx(slot)) = (self.detail.presets, self.detail.node) {
            let fx = self.chan(ch).fx.get(slot).cloned().unwrap_or_default();
            let last = self.vst_presets(&fx).len().saturating_sub(1);
            match key.code {
                KeyCode::Up => self.detail.presets = Some(cursor.saturating_sub(1)),
                KeyCode::Down => self.detail.presets = Some((cursor + 1).min(last)),
                KeyCode::Enter => {
                    self.detail.presets = None;
                    self.vst_load_preset(ch, slot, cursor);
                }
                KeyCode::Esc => self.detail.presets = None,
                _ => {}
            }
            return;
        }
        if hold.is_some() {
            self.home.held = hold;
            return;
        }
        self.message.clear();
        if let Some(knob) = self.home.held {
            match key.code {
                KeyCode::Left | KeyCode::Down => return self.turn_knob(ch, knob, -4),
                KeyCode::Right | KeyCode::Up => return self.turn_knob(ch, knob, 4),
                _ => {}
            }
        }
        let node = self.detail.node;
        let fx_len = self.chan(ch).fx.len();
        let big = if key.modifiers.contains(KeyModifiers::SHIFT) { 8 } else { 1 };
        match key.code {
            KeyCode::Char('m') => return self.toggle_mute(ch),
            KeyCode::Char('s') => return self.toggle_solo(ch),
            KeyCode::PageUp => return self.set_volume(ch, self.volume(ch) + 4),
            KeyCode::PageDown => return self.set_volume(ch, self.volume(ch) - 4),
            KeyCode::Esc => {
                (self.home.held, self.home.drag, self.detail.fx_drag) = (None, None, None);
                self.view = View::Home;
                return;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let order = node_order(fx_len, ch != MASTER);
                let at = order.iter().position(|n| *n == node).unwrap_or(0);
                let step = if key.code == KeyCode::Tab { 1 } else { order.len() - 1 };
                return self.select(ch, order[(at + step) % order.len()]);
            }
            // No `+`: es del tempo, en todas las vistas.
            KeyCode::Char('e') | KeyCode::Insert => return self.open_fx_menu(ch, None, None),
            _ => {}
        }
        if let Node::Fx(slot) = node {
            let param = self.detail.param;
            match key.code {
                KeyCode::Left => self.detail.param = param.saturating_sub(1),
                // Hasta dónde llega lo acota `fix_node` al dibujar.
                KeyCode::Right => self.detail.param = param + 1,
                KeyCode::Up => self.turn_fx_param(ch, slot, param, big),
                KeyCode::Down => self.turn_fx_param(ch, slot, param, -big),
                // Asignando perillas de un VST, ⌫ y Supr quitan la elegida.
                KeyCode::Backspace | KeyCode::Delete if self.vst_assigning(ch, slot) => self.vst_drop_knob(ch, slot, param),
                KeyCode::Backspace => self.reset_fx_param(ch, slot, param),
                KeyCode::Enter => self.open_fx_menu(ch, Some(slot), None),
                KeyCode::Delete | KeyCode::Char('x') => self.remove_fx(ch, slot),
                _ => {}
            }
            self.fix_node(ch);
            return;
        }
        let rows = self.options(ch, node).len();
        let knob = self.node_knob();
        match (key.code, knob) {
            (KeyCode::Up, _) => self.detail.cursor = self.detail.cursor.saturating_sub(1),
            (KeyCode::Down, _) => self.detail.cursor = (self.detail.cursor + 1).min(rows.saturating_sub(1)),
            (KeyCode::Enter, _) => self.apply_choice(ch, self.detail.cursor),
            (KeyCode::Left, Some(knob)) => self.turn_knob(ch, knob, -big),
            (KeyCode::Right, Some(knob)) => self.turn_knob(ch, knob, big),
            (KeyCode::Backspace, Some(knob)) => self.reset_knob(ch, knob),
            (KeyCode::Char('f'), _) => {
                if let Node::Send(k) = node {
                    self.set_send_pre(ch, k, !self.chan(ch).send_pre(k));
                }
            }
            _ => {}
        }
    }

    /// La cifra de una perilla en su visor, o el campo donde se la escribe,
    /// centrada en `zone` (que es también la del doble clic, con `hit`).
    fn value_field(&mut self, c: &mut Canvas, zone: Rect, hit: Hit, shown: &str) {
        let shown = shown.to_lowercase();
        match self.detail.edit.as_ref().filter(|e| e.0 == hit) {
            Some((_, field)) => field.draw(c, zone.cx(), zone.y, zone.h, zone.w - 6, &shown),
            None => {
                // En su visor, del ancho de la cifra.
                let w = (text_w(&shown) + 14).max(56).min(zone.w - 6);
                skin::screen(c, Rect { x: zone.cx() - w / 2, y: zone.y, w, h: zone.h });
                c.text(zone.cx() - text_w(&shown) / 2, zone.y + 2, &shown, tok::lit());
            }
        }
        self.detail.hits.push((zone, hit));
    }

    /// Lo que muestra la perilla `knob` del canal con el valor `v`.
    fn knob_text(&self, ch: usize, knob: usize, v: u8) -> String {
        let _ = ch;
        match knob {
            PAN => pan_text(v),
            GAIN => gain_text(v),
            _ => format!("{} dB", db(v)),
        }
    }

    /// Escribe en la perilla lo tipeado: el valor más parecido.
    fn apply_edit(&mut self, ch: usize) {
        let Some((hit, field)) = self.detail.edit.take() else { return };
        // Sin escribir nada queda como estaba.
        if field.untouched() {
            return;
        }
        let typed = field.text().to_string();
        match hit {
            Hit::KnobValue(knob) => {
                if ch == MASTER && knob != GAIN {
                    return;
                }
                let Some(v) = closest_value(&typed, (0..=127u8).map(|v| (v, self.knob_text(ch, knob, v)))) else {
                    self.message = format!("{typed}?");
                    return;
                };
                let c = self.chan_mut(ch);
                match knob {
                    PAN => c.pan = v,
                    GAIN => c.gain = v,
                    _ => *c.send_mut(knob - 1) = v,
                }
                self.push_levels(ch);
            }
            Hit::ParamValue(i) => {
                let Node::Fx(slot) = self.detail.node else { return };
                let Some(fx) = self.chan(ch).fx.get(slot) else { return };
                let Some(info) = self.descriptor(&fx.plugin).and_then(|d| d.params.get(i).cloned()) else { return };
                let tempo = self.host_view().tempo;
                match typed_plain(&info, &typed, tempo) {
                    Some(plain) => self.set_fx_param(ch, slot, i, plain),
                    None => self.message = format!("{}: {typed}?", info.label),
                }
            }
            _ => {}
        }
    }

    fn fader_to(&mut self, ch: usize, y: i32) {
        let (fy, fh) = self.detail.fader;
        if fh > 0 {
            self.set_volume(ch, ((1.0 - (y - fy) as f32 / fh as f32) * 127.0).round() as i32);
        }
    }

    pub fn channel_mouse(&mut self, e: MouseEvent, ch: usize) {
        let hit = self.detail.hits.iter().rev().find(|(r, _)| r.contains(e.x, e.y)).map(|&(_, h)| h);
        // Escribiendo el valor de una perilla, un clic en otro lado lo confirma.
        if e.kind == MouseKind::Down
            && let Some((editing, _)) = self.detail.edit
            && hit != Some(editing)
        {
            self.apply_edit(ch);
        }
        // Con el menú abierto, el clic elige un plugin o lo cierra.
        if let Some(menu) = self.detail.menu {
            match (e.kind, hit) {
                (MouseKind::Down, Some(Hit::Pick(i))) => self.menu_activate(ch, menu, i),
                (MouseKind::Down, _) => self.detail.menu = None,
                (MouseKind::Move, Some(Hit::Pick(i))) => self.detail.menu = Some(Menu { cursor: i, ..menu }),
                // La rueda corre las listas largas.
                (MouseKind::Wheel(lines), _) => {
                    let rows = self.fx_menu_rows(menu.level).len();
                    let max = rows.saturating_sub(self.detail.menu_fit.max(1)) as i32;
                    let top = (menu.top as i32 - (lines * 3.0).round() as i32).clamp(0, max) as usize;
                    let cursor = menu.cursor.clamp(top, (top + self.detail.menu_fit.max(1) - 1).min(rows.saturating_sub(1)));
                    self.detail.menu = Some(Menu { top, cursor, ..menu });
                }
                _ => {}
            }
            return;
        }
        // Con la lista de presets abierta, el clic elige uno o la cierra.
        if let Some(cursor) = self.detail.presets {
            match (e.kind, hit, self.detail.node) {
                (MouseKind::Down, Some(Hit::VstPresetPick(i)), Node::Fx(slot)) => {
                    self.detail.presets = None;
                    self.vst_load_preset(ch, slot, i);
                }
                (MouseKind::Down, ..) => self.detail.presets = None,
                (MouseKind::Move, Some(Hit::VstPresetPick(i)), _) if i != cursor => self.detail.presets = Some(i),
                _ => {}
            }
            return;
        }
        // Escribiendo el nombre del canal, un clic en otro lado lo confirma.
        if e.kind == MouseKind::Down
            && hit != Some(Hit::Name)
            && let Some(name) = self.detail.rename.take()
        {
            self.chan_mut(ch).name = name.trim().to_string();
        }
        // Escribiendo el nombre de un preset, un clic en otro lado lo deja.
        if e.kind == MouseKind::Down && self.detail.naming.is_some() && hit != Some(Hit::VstSave) {
            self.detail.naming = None;
        }
        let slot = match self.detail.node {
            Node::Fx(slot) => Some(slot),
            _ => None,
        };
        match e.kind {
            MouseKind::Up => (self.home.drag, self.detail.fx_drag) = (None, None),
            MouseKind::HWheel(_) => {}
            MouseKind::Move => {
                if self.drag_knob(&e) {
                } else if self.home.drag == Some(Drag::Fader(ch)) {
                    self.fader_to(ch, e.y);
                } else if let (Some(drag), Some(slot)) = (self.detail.fx_drag, slot)
                    && self.vst_of(ch, slot).is_some()
                {
                    let norm = drag.start + ((e.x - drag.x) - (e.y - drag.y)) as f32 / 160.0;
                    self.vst_set_knob(ch, slot, drag.param, norm);
                } else if let (Some(drag), Some(slot)) = (self.detail.fx_drag, slot) {
                    let fx = &self.chan(ch).fx[slot];
                    if let Some(info) = self.descriptor(&fx.plugin).and_then(|d| d.params.get(drag.param).cloned()) {
                        let norm = drag.start + ((e.x - drag.x) - (e.y - drag.y)) as f32 / 160.0;
                        self.set_fx_param(ch, slot, drag.param, info.to_plain(norm));
                    }
                }
            }
            MouseKind::Down => {
                let Some(hit) = hit else { return };
                self.message.clear();
                let now = Instant::now();
                let double = self.detail.last_click.is_some_and(|(at, last)| last == hit && now.duration_since(at) < DOUBLE);
                self.detail.last_click = (!double).then_some((now, hit));
                match hit {
                    // Otro clic sobre el efecto elegido: el menú para cambiarlo.
                    Hit::Node(Node::Fx(s)) if slot == Some(s) => self.open_fx_menu(ch, Some(s), Some((e.x, e.y + 12))),
                    Hit::Node(n) => self.select(ch, n),
                    Hit::Remove(s) => self.remove_fx(ch, s),
                    Hit::Add => self.open_fx_menu(ch, None, Some((e.x, e.y + 12))),
                    Hit::Row(row) => self.apply_choice(ch, row),
                    Hit::Knob(knob) if double => self.reset_knob(ch, knob),
                    Hit::Knob(knob) => self.grab_knob(ch, knob, &e),
                    // Doble clic en la cifra: a escribir el valor.
                    Hit::KnobValue(_) if double => {
                        self.home.drag = None;
                        self.detail.edit = Some((hit, Field::default()));
                    }
                    Hit::KnobValue(knob) => self.grab_knob(ch, knob, &e),
                    Hit::VstOpen | Hit::VstAssign => {
                        if let Some(slot) = slot {
                            self.vst_open(ch, slot, hit == Hit::VstAssign);
                        }
                    }
                    // SAVE pide el nombre; otro clic (o Enter) lo guarda.
                    Hit::VstSave => match (self.detail.naming.take(), slot) {
                        (Some(name), Some(slot)) => self.vst_save_preset(ch, slot, &name),
                        _ => self.detail.naming = Some(String::new()),
                    },
                    Hit::VstPreset => {
                        let fx = slot.and_then(|s| self.chan(ch).fx.get(s).cloned()).unwrap_or_default();
                        let names = self.vst_presets(&fx);
                        let current = fx.vst.as_ref().and_then(|v| names.iter().position(|n| *n == v.preset));
                        self.detail.presets = Some(current.unwrap_or(0));
                    }
                    Hit::VstPresetPick(_) => {}
                    // Una perilla de un VST: se la agarra (no tiene valor por
                    // defecto al que volver ni cifra que escribir).
                    Hit::Param(i) | Hit::ParamValue(i) if slot.is_some_and(|s| self.vst_of(ch, s).is_some()) => {
                        self.detail.param = i;
                        let start = self.vst_knob_value(ch, slot.unwrap_or(0), i);
                        self.detail.fx_drag = Some(FxDrag { param: i, x: e.x, y: e.y, start });
                    }
                    Hit::ParamValue(i) if double && slot.is_some() => {
                        self.detail.param = i;
                        self.detail.fx_drag = None;
                        self.detail.edit = Some((hit, Field::default()));
                    }
                    Hit::Fader if double => self.set_volume(ch, 100),
                    Hit::Fader => {
                        self.home.drag = Some(Drag::Fader(ch));
                        self.fader_to(ch, e.y);
                    }
                    Hit::Mute => self.toggle_mute(ch),
                    Hit::Solo => self.toggle_solo(ch),
                    Hit::Name => {
                        if self.detail.rename.is_none() {
                            self.detail.rename = Some(self.chan(ch).name.clone());
                        }
                    }
                    Hit::Pre(k, pre) => self.set_send_pre(ch, k, pre),
                    Hit::Legend(i) => self.detail.param = i,
                    Hit::Param(i) | Hit::ParamValue(i) | Hit::Choice(i, _) => {
                        let Some(slot) = slot else { return };
                        self.detail.param = i;
                        match hit {
                            Hit::Choice(_, value) => self.set_fx_param(ch, slot, i, value),
                            _ if double => self.reset_fx_param(ch, slot, i),
                            _ => {
                                let fx = &self.chan(ch).fx[slot];
                                let info = self.descriptor(&fx.plugin).and_then(|d| d.params.get(i).cloned());
                                if let Some(info) = info {
                                    self.detail.fx_drag = Some(FxDrag { param: i, x: e.x, y: e.y, start: info.to_norm(self.fx_value(fx, i)) });
                                }
                            }
                        }
                    }
                    Hit::Pick(_) => {}
                }
            }
            MouseKind::Wheel(lines) => {
                let lines = tele_gfx::turn(lines);
                let step = (lines * 2.0).round() as i32;
                let step = if step == 0 { lines.signum() as i32 } else { step };
                match (hit, slot) {
                    (Some(Hit::Knob(knob) | Hit::KnobValue(knob)), _) => self.turn_knob(ch, knob, step * 2),
                    (Some(Hit::Fader), _) => self.set_volume(ch, self.volume(ch) + step),
                    (Some(Hit::Param(i) | Hit::ParamValue(i) | Hit::Choice(i, _)), Some(slot)) => {
                        self.detail.param = i;
                        self.turn_fx_param(ch, slot, i, step);
                    }
                    _ => {}
                }
            }
        }
    }

    // ---------- dibujo ----------

    /// Los medidores de entrada y de salida: suben de golpe, caen de a poco
    /// y retienen un rato el pico más alto para poder leerlo.
    fn update_meters(&mut self, ch: usize) {
        let status = self.engine.status();
        let peaks = [status.channel_in_peak_lr(ch), status.channel_peak_lr(ch)];
        let now = Instant::now();
        for (i, sides) in peaks.into_iter().enumerate() {
            for (m, side) in self.detail.meters[i].iter_mut().zip(sides) {
                *m = meter_pos(side).max(*m - 0.02);
            }
            // El número es el del lado más alto.
            let peak = sides[0].max(sides[1]);
            let held = self.detail.holds[i].filter(|&(value, at)| value >= peak && now.duration_since(at) < HOLD);
            self.detail.holds[i] = Some(held.unwrap_or((peak, now)));
        }
    }

    pub fn draw_channel(&mut self, c: &mut Canvas, host: &HostView, ch: usize) {
        if std::mem::take(&mut self.detail.fresh) {
            self.select(ch, Node::Input);
        }
        self.fix_node(ch);
        let (w, h) = (c.w as i32, c.h as i32);
        self.detail.width = w;
        self.detail.hits.clear();
        self.update_meters(ch);
        c.fill(tok::back());
        self.draw_header(c, host);
        let chan = self.chan(ch).clone();
        let main = ch == MASTER;
        let color = if main {
            tok::ink()
        } else if self.channel_live(ch) {
            self.channel_color(ch)
        } else {
            tok::label_dim()
        };
        let chosen = self.detail.node;

        // Barra de título: el canal, con la raya de su matiz, y a la derecha
        // las teclas de mute y de solo (el principal no las tiene).
        for y in 0..28 {
            c.rect(0, 25 + y, w, 1, skin::mix(tok::frame(), tok::frame(), y as f32 / 27.0));
        }
        c.rect(0, 53, w, 1, tok::groove());
        let tag = if main { "master".to_string() } else { format!("{} {:02}", t("channel"), ch + 1) };
        c.rect(16, 33, 3, 12, color);
        let end = skin::spaced(c, 25, 31, &tag, 1, tok::ink());
        let label = if main { out_label(self.main_pair()) } else { self.channel_label(ch, 24) };
        if main {
            text(c, end + 14, 31, &label.to_lowercase(), tok::label());
        } else {
            // El nombre del canal, en un visor: un clic lo deja escribir.
            let tx = end + 14 + text_w(t("ch.name")) + 8;
            text(c, end + 14, 31, t("ch.name"), tok::label_dim());
            let field = Rect { x: tx, y: 29, w: 24 * 8 + 16, h: 20 };
            skin::screen(c, field);
            match self.detail.rename.clone() {
                Some(name) => {
                    c.text(field.x + 6, field.y + 1, &name.to_lowercase(), tok::lit());
                    c.rect(field.x + 7 + text_w(&name), field.y + 3, 2, 14, tok::lit());
                    skin::focus(c, field);
                    text(c, field.x + field.w + 12, 31, t("ch.name_hint"), tok::label_dim());
                }
                // Sin nombre propio se ve, apagado, el de la entrada.
                None => text(c, field.x + 6, field.y + 1, &label.to_lowercase(), if chan.name.is_empty() { tok::off() } else { tok::lit() }),
            }
            self.detail.hits.push((field, Hit::Name));
        }
        text_r(c, w - 16, 31, t("back"), tok::label_dim());
        let mut x = w - 16 - text_w(t("back")) - 20;
        for (label, on, lit, hit) in [("solo", chan.solo, tok::alert(), Hit::Solo), ("mute", chan.mute, hue::aqua(), Hit::Mute)] {
            if main {
                break;
            }
            let r = Rect { x: x - 52, y: 30, w: 52, h: 19 };
            skin::chip_label(c, r, label, on, lit);
            self.detail.hits.push((r, hit));
            x -= 58;
        }

        // El recorrido de la señal.
        let area = chain_area(w, ch != MASTER);
        panel(c, area, t("signal"), false);
        text_r(c, area.x + area.w - 8, area.y + 3, t("ch.chain_hint"), tok::label_dim());
        let pre = [chan.send_a_pre, chan.send_b_pre];
        let lay = chain_layout(area, chan.fx.len(), pre);
        let row: Vec<Rect> = std::iter::once(lay.input).chain(lay.fx.iter().copied()).chain(lay.add).chain([lay.output]).collect();
        let my = lay.input.y + NODE_H / 2;
        for pair in row.windows(2) {
            let (from, to) = (pair[0].x + pair[0].w, pair[1].x);
            c.line(from + 3, my, to - 4, my, tok::label_dim());
            c.line(to - 4, my, to - 9, my - 4, tok::label_dim());
            c.line(to - 4, my, to - 9, my + 4, tok::label_dim());
        }
        // Cada envío cuelga del nodo del que se toma. Si comparten el tramo
        // de arriba, queda encima el elegido (del color del foco) y, si no,
        // el que tiene destino.
        let live = [0, 1].map(|k| chan.send_to(k) != "none");
        let weight = |k: usize| if chosen == Node::Send(k) { 2 } else { live[k] as i32 };
        for k in if weight(0) > weight(1) { [1, 0] } else { [0, 1] } {
            if main {
                break;
            }
            let (tap, send) = (lay.taps[k], lay.sends[k]);
            let ink = if chosen == Node::Send(k) {
                tok::focus()
            } else if live[k] {
                tok::label_dim()
            } else {
                skin::rule()
            };
            let (x0, x1, top, bottom) = (tap.x + 24, send.x + 24, tap.y + tap.h + 3, send.y - 4);
            let turn = top + (bottom - top) / 2;
            c.line(x0, top, x0, turn, ink);
            c.line(x0, turn, x1, turn, ink);
            c.line(x1, turn, x1, bottom, ink);
            c.line(x1, bottom, x1 - 4, bottom - 5, ink);
            c.line(x1, bottom, x1 + 4, bottom - 5, ink);
            c.rect(x0 - 2, top - 1, 5, 3, ink);
        }
        let source = self.input_name(ch);
        let dy = node(c, lay.input, t("input"), &source, chosen == Node::Input, Some(color), main || !chan.input.is_empty());
        if chan.gain != 64 {
            text_r(c, lay.input.x + lay.input.w - 8, lay.input.y + 5 + dy, &format!("{:+.1}", gain_db(chan.gain)), tok::label());
        }
        self.detail.hits.push((lay.input, Hit::Node(Node::Input)));
        for (slot, (r, fx)) in lay.fx.iter().zip(&chan.fx).enumerate() {
            let on = chosen == Node::Fx(slot);
            let name = self.fx_name(fx);
            let dy = node(c, *r, &format!("fx {}", slot + 1), &name, on, None, true);
            self.detail.hits.push((*r, Hit::Node(Node::Fx(slot))));
            let del = Rect { x: r.x + r.w - 20, y: r.y + 3, w: 17, h: 17 };
            text_c(c, del.x + del.w / 2, del.y + 2 + dy, "×", if on { tok::ink() } else { tok::label_dim() });
            self.detail.hits.push((del, Hit::Remove(slot)));
        }
        // El + de la cadena: una tecla.
        if let Some(r) = lay.add {
            let dy = skin::key(c, r, false);
            let (cx, cy) = (r.cx(), r.y + r.h / 2 - 1 + dy);
            c.rect(cx - 5, cy - 1, 11, 2, tok::label());
            c.rect(cx - 1, cy - 5, 2, 11, tok::label());
            self.detail.hits.push((r, Hit::Add));
        }
        let out = lay.output;
        let dest = if main { out_label(self.main_pair()) } else { self.dest_label(&chan.output) };
        let dy = node(c, out, t("output"), &dest, chosen == Node::Output, None, chan.output != "none");
        let (state, ink) = if chan.mute {
            ("mute".to_string(), hue::aqua())
        } else if chan.solo {
            ("solo".to_string(), tok::alert())
        } else {
            (db(chan.volume), tok::label())
        };
        text_r(c, out.x + out.w - 8, out.y + 5 + dy, &state, ink);
        self.detail.hits.push((out, Hit::Node(Node::Output)));
        for k in 0..if main { 0 } else { 2 } {
            let r = lay.sends[k];
            let name = if live[k] { self.dest_label(chan.send_to(k)) } else { "—".to_string() };
            let label = format!("{} {}", t("send"), ["a", "b"][k]);
            let dy = node(c, r, &label, &name, chosen == Node::Send(k), None, live[k]);
            text_r(c, r.x + r.w - 8, r.y + 5 + dy, if pre[k] { "pre" } else { "post" }, if live[k] { tok::label() } else { tok::off() });
            self.detail.hits.push((r, Hit::Node(Node::Send(k))));
        }

        // Los controles del nodo elegido.
        let top = area.y + area.h + 12;
        let p = Rect { x: 16, y: top, w: w - 32, h: h - 32 - top };
        match chosen {
            Node::Input => self.draw_input(c, p, ch, &chan),
            Node::Output => self.draw_output(c, p, ch, &chan),
            Node::Send(k) => self.draw_send(c, p, ch, &chan, k),
            Node::Fx(slot) => self.draw_fx(c, p, ch, slot, host.tempo),
        }
        self.draw_fx_menu(c, ch);

        // La barra de ayudas, hundida, al pie.
        c.rect(0, h - 22, w, 22, tok::frame());
        skin::footer(c, Rect { x: 4, y: h - 19, w: w - 8, h: 17 });
        let hint = match chosen {
            Node::Fx(slot) if self.vst_of(ch, slot).is_some() => t("hint.vst"),
            Node::Fx(_) => t("hint.fx"),
            Node::Send(_) => t("hint.send"),
            _ if main => t("hint.master"),
            _ => t("hint.detail"),
        };
        if self.message.is_empty() {
            text(c, 12, h - 18, hint, tok::label_dim());
        } else {
            text(c, 12, h - 18, &self.message, tok::label());
        }
    }

    /// Cómo se muestra una entrada: su nombre, o `IN 3/4` si es un par de la interfaz.
    fn source_label(&self, input: &str) -> String {
        crate::setup::in_pair(input).map_or_else(|| input.to_string(), in_label)
    }

    /// Lo que entra a un canal, para mostrar: su fuente o, en el principal,
    /// cuántos canales le llegan.
    fn input_name(&self, ch: usize) -> String {
        let input = &self.chan(ch).input;
        if ch == MASTER {
            format!("{} {}", self.options(ch, Node::Input).len(), t("ch.channels"))
        } else if input.is_empty() {
            t("none").to_string()
        } else {
            self.source_label(input)
        }
    }

    /// Recuadro de un nodo con lista: su título, las opciones a la izquierda
    /// (en un visor) y una raya; devuelve dónde empiezan los controles, a la
    /// derecha.
    fn draw_list_panel(&mut self, c: &mut Canvas, p: Rect, title: &str, caption: &str, ch: usize) -> i32 {
        panel(c, p, title, true);
        let node = self.detail.node;
        let (options, current) = (self.options(ch, node), self.current(ch, node));
        let list = Rect { x: p.x + 16, y: p.y + 32, w: LIST_W, h: p.h - 40 };
        text(c, list.x, list.y, caption, tok::label_dim());
        // En columnas, si no entran en una.
        let top = list.y + 24;
        let per_col = ((list.y + list.h - top) / ROW).max(1) as usize;
        let cols = options.len().div_ceil(per_col).max(1) as i32;
        let cw = list.w / cols;
        // La entrada del principal no se elige: es la lista de lo que le llega.
        let pick = !(ch == MASTER && node == Node::Input);
        // El vidrio, del alto de lo que hay para mostrar.
        let shown_rows = options.len().clamp(1, per_col) as i32;
        skin::screen(c, Rect { x: list.x - 3, y: top - 3, w: list.w + 2, h: shown_rows * ROW + 6 });
        if options.is_empty() {
            text(c, list.x + 8, top + 2, t("none"), glass(0.35));
        }
        for (i, o) in options.iter().enumerate() {
            let row = Rect { x: list.x + (i / per_col) as i32 * cw, y: top + (i % per_col) as i32 * ROW, w: cw - 4, h: ROW };
            self.detail.hits.push((row, Hit::Row(i)));
            let (cursor, is_current) = (self.detail.cursor == i, o.value == current);
            let ink = skin::row(c, row, cursor);
            // La vigente, con su luz; donde no se elige, una flecha: lleva ahí.
            if !pick {
                text(c, row.x + 8, row.y + 2, "▸", ink);
            } else {
                let lamp = Rect { x: row.x + 9, y: row.y + 7, w: 7, h: 7 };
                if is_current {
                    skin::led(c, lamp, Some(tok::go()));
                } else {
                    c.rect(lamp.x, lamp.y, lamp.w, lamp.h, tok::unlit());
                }
            }
            if let Some(color) = o.swatch {
                c.rect(row.x + 26, row.y + 4, 3, 12, color);
            }
            let ink = if o.dim {
                glass(0.3)
            } else if is_current {
                tok::lit()
            } else {
                ink
            };
            let room = ((row.w - 44 - text_w(&o.tag) - 12) / 8).max(4) as usize;
            let shown: String = o.label.to_lowercase().chars().take(room).collect();
            text(c, row.x + 36, row.y + 2, &shown, ink);
            // La aclaración (el nombre de la interfaz, tal cual), más tenue.
            text_r(c, row.x + row.w - 8, row.y + 2, &o.tag, glass(0.4));
        }
        let rule = list.x + list.w + 16;
        c.rect(rule, p.y + 28, 1, p.h - 36, skin::rule());
        rule + 28
    }

    /// Perilla grande de un canal con su nombre arriba y su valor, en un
    /// visor, abajo. Agarrada, la leyenda va encendida.
    fn draw_knob(&mut self, c: &mut Canvas, (x, y): (i32, i32), which: usize, caption: &str, value: &str, v: u8) {
        let active = self.home.held == Some(which) || matches!(self.home.drag, Some(Drag::Knob { knob, .. }) if knob == which);
        text(c, x, y, caption, if active { tok::lit() } else { tok::label_dim() });
        skin::knob(c, x + 40, y + 68, 32, v as f32 / 127.0, tok::lit(), tok::ink());
        self.detail.hits.push((Rect { x: x - 8, y: y + 26, w: 96, h: 106 }, Hit::Knob(which)));
        self.value_field(c, Rect { x: x - 8, y: y + 110, w: 96, h: 20 }, Hit::KnobValue(which), value);
    }

    /// Alto de los medidores y del fader para un recuadro de alto `h`.
    fn meter_height(h: i32) -> i32 {
        (h - 120).clamp(120, 280) / 4 * 4
    }

    fn draw_input(&mut self, c: &mut Canvas, p: Rect, ch: usize, chan: &Channel) {
        let main = ch == MASTER;
        let title = format!("{} · {}", t("input"), self.input_name(ch));
        let x = self.draw_list_panel(c, p, &title, t(if main { "ch.feeds" } else { "ch.source" }), ch);
        let top = p.y + 32;
        self.draw_knob(c, (x, top), GAIN, t("ch.gain"), &gain_text(chan.gain), chan.gain);
        text(c, x, top + 140, t("ch.reset_db"), tok::label_dim());
        // Lo que entra a la cadena, después de la ganancia.
        let (mx, mh) = (x + 190, Self::meter_height(p.h));
        text(c, mx, top, t("ch.in_level"), tok::label_dim());
        scale_meter(c, mx, top + 36, mh, self.detail.meters[0]);
        let peak = self.detail.holds[0].map_or(0.0, |(v, _)| v);
        labelled(c, mx, top + 48 + mh, t("ch.peak"), &peak_text(peak).to_lowercase(), peak >= 1.0);
        if self.engine.in_channels == 0 && !main {
            text(c, x, p.y + p.h - 28, t("ch.no_input"), tok::label_dim());
        }
    }

    fn draw_output(&mut self, c: &mut Canvas, p: Rect, ch: usize, chan: &Channel) {
        let main = ch == MASTER;
        let dest = if main { out_label(self.main_pair()) } else { self.dest_label(&chan.output) };
        let x = self.draw_list_panel(c, p, &format!("{} · {dest}", t("output")), t(if main { "ch.main_out" } else { "ch.dest" }), ch);
        let top = p.y + 32;
        // Volumen y, al lado, lo que sale.
        let (fy, fh) = (top + 36, Self::meter_height(p.h));
        text(c, x, top, t("ch.volume"), tok::label_dim());
        fader(c, x + 28, fy, fh, chan.volume as f32 / 127.0, 32, if chan.mute { tok::label_dim() } else { tok::ink() });
        self.detail.fader = (fy, fh);
        self.detail.hits.push((Rect { x: x + 4, y: fy - 8, w: 52, h: fh + 16 }, Hit::Fader));
        labelled(c, x, fy + fh + 12, "", &format!("{} db", db(chan.volume)), false);
        let mx = x + 110;
        text(c, mx, top, t("ch.out_level"), tok::label_dim());
        scale_meter(c, mx, fy, fh, self.detail.meters[1]);
        let peak = self.detail.holds[1].map_or(0.0, |(v, _)| v);
        labelled(c, mx, fy + fh + 12, t("ch.peak"), &peak_text(peak).to_lowercase(), peak >= 1.0);
        // Pan, mute y solo: el principal no los tiene.
        if main {
            return;
        }
        let px = mx + 210;
        self.draw_knob(c, (px, top), PAN, "pan", &pan_text(chan.pan), chan.pan);
        text(c, px, top + 140, t("ch.reset_pan"), tok::label_dim());
        // Dos teclas: apretadas, con la leyenda en azul (mute) o en rojo (solo).
        for (i, (label, on, lit, hit)) in [("mute", chan.mute, hue::aqua(), Hit::Mute), ("solo", chan.solo, tok::alert(), Hit::Solo)].into_iter().enumerate() {
            let r = Rect { x: px + i as i32 * 72, y: top + 176, w: 64, h: 24 };
            key_label(c, r, label, on, lit);
            self.detail.hits.push((r, hit));
        }
    }

    fn draw_send(&mut self, c: &mut Canvas, p: Rect, ch: usize, chan: &Channel, k: usize) {
        let dest = if chan.send_to(k) == "none" { t("none").to_string() } else { self.dest_label(chan.send_to(k)) };
        let title = format!("{} {} · {}", t("send"), ["a", "b"][k], dest);
        let x = self.draw_list_panel(c, p, &title, t("ch.send_dest"), ch);
        let top = p.y + 32;
        self.draw_knob(c, (x, top), k + 1, t("ch.send_level"), &format!("{} dB", db(chan.send(k))), chan.send(k));
        text(c, x, top + 140, t("ch.reset_db"), tok::label_dim());
        // De dónde se toma: antes o después del fader. Dos teclas; la que
        // vale queda apretada.
        let sx = x + 190;
        text(c, sx, top, "pre / post fader", tok::label_dim());
        let is_pre = chan.send_pre(k);
        for (i, (label, pre)) in [("pre", true), ("post", false)].into_iter().enumerate() {
            let b = Rect { x: sx + i as i32 * 70, y: top + 30, w: 66, h: 24 };
            key_label(c, b, label, is_pre == pre, tok::lit());
            self.detail.hits.push((b, Hit::Pre(k, pre)));
        }
        text(c, sx, top + 68, t(if is_pre { "ch.pre_note" } else { "ch.post_note" }), tok::label());
    }

    /// Recuadro de un efecto: sus perillas en fila, la curva que lo describe
    /// (si la declara) a la derecha y, abajo, qué es cada parámetro.
    fn draw_fx(&mut self, c: &mut Canvas, p: Rect, ch: usize, slot: usize, tempo: f64) {
        let Some(fx) = self.chan(ch).fx.get(slot).cloned() else { return };
        if let Some(v) = &fx.vst {
            return self.draw_vst(c, p, slot, &fx, v);
        }
        let Some(d) = self.descriptor(&fx.plugin) else {
            panel(c, p, &format!("fx {} · {}", slot + 1, fx.plugin), true);
            text(c, p.x + 16, p.y + 40, t("ch.no_plugin"), tok::alert());
            return;
        };
        let title = format!("fx {} · {}", slot + 1, d.name);
        panel(c, p, &title, true);
        let about: String = d.description.to_lowercase().chars().take(((p.w - 48 - text_w(&title)) / 8).max(0) as usize).collect();
        text_r(c, p.x + p.w - 8, p.y + 3, &about, tok::label_dim());
        let values: Vec<f32> = (0..d.params.len()).map(|i| self.fx_value(&fx, i)).collect();
        let n = d.params.len() as i32;
        let cw = ((p.w - 16) / n.max(8)).min(128);
        let slope_id = match &d.graph {
            Some(Graph::Filter { slope, .. }) => slope.clone(),
            None => None,
        };
        let dragged = self.detail.fx_drag.map(|d| d.param);
        for (i, info) in d.params.iter().enumerate() {
            let zone = Rect { x: p.x + 8 + i as i32 * cw + 4, y: p.y + 32, w: cw - 8, h: 92 };
            let cx = zone.x + zone.w / 2;
            let (sel, active, value) = (self.detail.param == i, dragged == Some(i), values[i]);
            // El elegido, con el contorno del foco; agarrado, la leyenda encendida.
            if sel {
                skin::round_frame(c, zone, 4, tok::focus());
            }
            text_c(c, cx, zone.y + 4, &info.label.to_lowercase(), if active { tok::lit() } else if sel { tok::ink() } else { tok::label_dim() });
            self.detail.hits.push((zone, Hit::Param(i)));
            match &info.kind {
                // Sí o no: una llave, con su dibujo si se lo conoce.
                ParamKind::Toggle => {
                    let on = value >= 0.5;
                    let drawn = fx_icon(c, cx - 32, zone.y + 39, &info.id, if on { tok::lit() } else { tok::label_dim() });
                    let b = Rect { x: if drawn { cx - 12 } else { cx - 20 }, y: zone.y + 35, w: 40, h: 18 };
                    switch(c, b, on, tok::lit());
                    text_c(c, cx, zone.y + 70, &info.format(value).to_lowercase(), if on { tok::ink() } else { tok::label_dim() });
                    let zone = Rect { x: b.x - 22, y: b.y - 4, w: b.w + 24, h: b.h + 8 };
                    self.detail.hits.push((zone, Hit::Choice(i, if on { 0.0 } else { 1.0 })));
                }
                // Hasta tres opciones: una tecla chica por cada una; la que
                // vale queda apretada, con la leyenda encendida.
                ParamKind::Choice { options } if options.len() <= 3 => {
                    let slope = slope_id.as_deref() == Some(info.id.as_str());
                    let bw = (zone.w - 6).min(76);
                    let top = zone.y + 28 + (3 - options.len() as i32) * 10;
                    for (o, name) in options.iter().enumerate() {
                        let b = Rect { x: cx - bw / 2, y: top + o as i32 * 20, w: bw, h: 18 };
                        let on = o == value.round() as usize;
                        let dy = skin::chip(c, b, on);
                        let ink = if on { tok::lit() } else { tok::label() };
                        let known = !slope && fx_icon(c, b.x + (b.w - 16 - text_w(name)).max(4) / 2, b.y + 4 + dy, name, ink);
                        let room = if slope || known { 16 } else { 0 };
                        let lx = b.x + (b.w - room - text_w(name)).max(4) / 2;
                        if slope {
                            // Un corte: suave para 12 dB, empinado para 24.
                            let knee = if o == 0 { 4 } else { 7 };
                            c.line(lx, b.y + 6 + dy, lx + knee, b.y + 6 + dy, ink);
                            c.line(lx + knee, b.y + 6 + dy, lx + if o == 0 { 12 } else { 10 }, b.y + 13 + dy, ink);
                        }
                        text(c, lx + room, b.y + dy, &name.to_lowercase(), ink);
                        self.detail.hits.push((b, Hit::Choice(i, o as f32)));
                    }
                }
                _ => {
                    skin::knob(c, cx, zone.y + 44, 18, info.to_norm(value), tok::lit(), tok::ink());
                    let shown: String = fx_text(info, value, tempo).chars().take((zone.w / 8) as usize).collect();
                    self.value_field(c, Rect { x: zone.x, y: zone.y + 68, w: zone.w, h: 20 }, Hit::ParamValue(i), &shown);
                }
            }
        }
        // La curva del efecto, a la derecha de sus perillas.
        let mut right = p.x + p.w - 12;
        if let Some(Graph::Filter { hp, lp, reso, slope }) = &d.graph {
            let gw = (right - (p.x + 8 + n * cw + 20)).min(520);
            if gw >= 160 {
                let value = |id: &Option<String>| id.as_deref().and_then(|id| d.param_index(id)).map(|k| (d.params[k].to_norm(values[k]), values[k]));
                // El pasa-altos en su mínimo y el pasa-bajos en su máximo no actúan.
                let hp_hz = value(hp).filter(|&(norm, _)| norm > 0.0).map(|(_, hz)| hz);
                let lp_hz = value(lp).filter(|&(norm, _)| norm < 1.0).map(|(_, hz)| hz);
                let q = value(reso).map_or(0.0, |(_, v)| v / 100.0);
                let steep = value(slope).is_some_and(|(_, v)| v >= 0.5);
                let r = Rect { x: right - gw, y: p.y + 30, w: gw, h: (p.h - 42).clamp(94, 220) };
                filter_response(c, r, hp_hz, lp_hz, q, steep, tok::lit());
                right = r.x - 24;
            }
        }
        // Qué es cada parámetro y cuánto vale: una lista en su visor.
        let table = Rect { x: p.x + 12, y: p.y + 144, w: (right - p.x - 12).min(640), h: 0 };
        text(c, table.x + 8, table.y, t("ch.params"), tok::label_dim());
        let fit = ((p.y + p.h - 8 - (table.y + 24)) / ROW).clamp(0, d.params.len() as i32);
        if fit > 0 && table.w >= 200 {
            skin::screen(c, Rect { x: table.x - 1, y: table.y + 22, w: table.w + 2, h: fit * ROW + 4 });
        }
        for (i, info) in d.params.iter().enumerate() {
            let row = Rect { x: table.x, y: table.y + 24 + i as i32 * ROW, w: table.w, h: ROW };
            if row.y + row.h > p.y + p.h - 8 || row.w < 200 {
                break;
            }
            let sel = self.detail.param == i;
            let ink = skin::row(c, row, sel);
            let value = fx_text(info, values[i], tempo).to_lowercase();
            let about: String = info.name.to_lowercase().chars().take(((row.w - 72 - text_w(&value) - 24) / 8).max(0) as usize).collect();
            text(c, row.x + 8, row.y + 2, &info.label.to_lowercase(), ink);
            text(c, row.x + 72, row.y + 2, &about, skin::mix(tok::screen(), ink, 0.6));
            text_r(c, row.x + row.w - 8, row.y + 2, &value, tok::lit());
            self.detail.hits.push((row, Hit::Legend(i)));
        }
    }

    /// Panel de un VST: los botones (abrir su ventana, asignar perillas,
    /// guardar un preset y elegir uno guardado) y, debajo, las perillas que
    /// se le asignaron, con el nombre y el valor que da el plugin.
    fn draw_vst(&mut self, c: &mut Canvas, p: Rect, slot: usize, fx: &FxSetup, v: &VstSetup) {
        let title = format!("fx {} · {}", slot + 1, v.name);
        panel(c, p, &title, true);
        let format = fx.plugin.split(':').next().unwrap_or_default();
        let about = if v.vendor.is_empty() { format.to_string() } else { format!("{} · {format}", v.vendor.to_lowercase()) };
        text_r(c, p.x + p.w - 8, p.y + 3, &about, tok::label_dim());
        let Some(live) = self.vst.live.get(&v.key) else {
            let why = self.vst.errors.get(&v.key).cloned().unwrap_or_else(|| t("ch.no_plugin").to_string());
            text(c, p.x + 16, p.y + 40, &format!("{} · {why}", t("vst.not_loaded")), tok::alert());
            text(c, p.x + 16, p.y + 60, &v.path, tok::label_dim());
            return;
        };
        let (open, assign) = (live.plugin.editor_open(), live.assign);
        let knobs: Vec<(String, f32, String)> = v.knobs.iter().map(|k| (k.name.clone(), live.plugin.get(k.param as usize), live.plugin.text(k.param as usize))).collect();
        let naming = self.detail.naming.clone();

        // Los botones.
        let top = p.y + 32;
        let mut x = p.x + 16;
        for (label, hit, on) in [("open", Hit::VstOpen, open), ("assign", Hit::VstAssign, assign), ("save", Hit::VstSave, naming.is_some())] {
            let r = Rect { x, y: top, w: text_w(label) + 24, h: 22 };
            skin::chip_label(c, r, label, on, if hit == Hit::VstAssign { tok::alert() } else { tok::lit() });
            self.detail.hits.push((r, hit));
            x += r.w + 6;
        }
        // Al lado de SAVE: el nombre que se está escribiendo o el preset elegido.
        x += 10;
        let preset_box = Rect { x, y: top + 1, w: 264, h: 20 };
        skin::screen(c, preset_box);
        match &naming {
            Some(name) => {
                skin::round_frame(c, preset_box, 2, tok::focus());
                let shown: String = name.chars().rev().take(30).collect::<Vec<_>>().into_iter().rev().collect();
                c.text(preset_box.x + 6, preset_box.y + 2, &format!("{shown}_"), tok::lit());
                text(c, preset_box.x + preset_box.w + 10, top + 3, t("vst.name_hint"), tok::label_dim());
            }
            None => {
                let name = if v.preset.is_empty() { "preset —".to_string() } else { v.preset.to_lowercase() };
                let shown: String = name.chars().take(29).collect();
                c.text(preset_box.x + 6, preset_box.y + 2, &shown, if v.preset.is_empty() { glass(0.4) } else { tok::lit() });
                text_r(c, preset_box.x + preset_box.w - 6, preset_box.y + 2, "▾", glass(0.6));
                self.detail.hits.push((preset_box, Hit::VstPreset));
            }
        }

        // Las perillas asignadas, en fila.
        let cw = ((p.w - 16) / crate::vst::MAX_KNOBS as i32).min(128);
        let dragged = self.detail.fx_drag.map(|d| d.param);
        for (i, (name, value, shown)) in knobs.iter().enumerate() {
            let zone = Rect { x: p.x + 8 + i as i32 * cw + 4, y: top + 40, w: cw - 8, h: 92 };
            let cx = zone.x + zone.w / 2;
            let (sel, active) = (self.detail.param == i, dragged == Some(i));
            if sel {
                skin::round_frame(c, zone, 4, if assign { tok::alert() } else { tok::focus() });
            }
            let label: String = name.to_lowercase().chars().take(((zone.w - 8) / 8).max(1) as usize).collect();
            text_c(c, cx, zone.y + 4, &label, if active { tok::lit() } else if sel { tok::ink() } else { tok::label_dim() });
            self.detail.hits.push((zone, Hit::Param(i)));
            skin::knob(c, cx, zone.y + 44, 18, *value, tok::lit(), tok::ink());
            let shown: String = shown.chars().take((zone.w / 8).max(1) as usize).collect();
            self.value_field(c, Rect { x: zone.x, y: zone.y + 68, w: zone.w, h: 20 }, Hit::ParamValue(i), &shown);
        }
        // Debajo: la perilla elegida con su nombre entero, y qué se puede hacer.
        let note_y = top + 144;
        if let Some((name, _, shown)) = knobs.get(self.detail.param) {
            text(c, p.x + 16, note_y, &format!("{} = {}", name.to_lowercase(), shown.to_lowercase()), tok::label());
        }
        let hint = if assign {
            t("vst.assigning")
        } else if knobs.is_empty() {
            t("vst.assign_hint")
        } else {
            ""
        };
        text(c, p.x + 16, note_y + 20, hint, if assign { tok::alert() } else { tok::label_dim() });
        text_r(c, p.x + p.w - 16, note_y, &format!("{} / {}", knobs.len(), crate::vst::MAX_KNOBS), tok::label_dim());

        // La lista de presets, colgando de su visor.
        if let Some(cursor) = self.detail.presets {
            let names = self.vst_presets(fx);
            let rows = names.len().max(1) as i32;
            let sheet = Rect { x: preset_box.x, y: preset_box.y + preset_box.h + 3, w: preset_box.w, h: rows * MENU_ROW + 8 };
            skin::sheet(c, sheet);
            skin::screen(c, Rect { x: sheet.x + 3, y: sheet.y + 3, w: sheet.w - 6, h: sheet.h - 6 });
            if names.is_empty() {
                text(c, sheet.x + 12, sheet.y + 6, t("vst.no_presets"), glass(0.4));
            }
            for (i, name) in names.iter().enumerate() {
                let row = Rect { x: sheet.x + 4, y: sheet.y + 4 + i as i32 * MENU_ROW, w: sheet.w - 8, h: MENU_ROW - 2 };
                let on = *name == v.preset;
                let ink = skin::row(c, row, cursor == i);
                if on {
                    skin::led(c, Rect { x: row.x + row.w - 14, y: row.y + 7, w: 7, h: 7 }, Some(tok::go()));
                }
                let shown: String = name.to_lowercase().chars().take(28).collect();
                text(c, row.x + 8, row.y + 2, &shown, if on { tok::lit() } else { ink });
                self.detail.hits.push((row, Hit::VstPresetPick(i)));
            }
        }
    }

    /// Menú de plugins, para agregar un efecto o cambiar el de un nodo: una
    /// hoja con la lista en un visor. El que está puesto lleva su luz. La
    /// última fila entra a los VST: primero las marcas y, adentro de cada
    /// una, sus plugins; las listas largas corren.
    fn draw_fx_menu(&mut self, c: &mut Canvas, ch: usize) {
        let Some(mut menu) = self.detail.menu else { return };
        let rows = self.fx_menu_rows(menu.level);
        let current = menu.slot.and_then(|s| self.chan(ch).fx.get(s)).map(|fx| fx.plugin.clone());
        let (w, rh) = (if menu.level == Level::Root { MENU_W } else { VST_MENU_W }, MENU_ROW);
        let fit = (((c.h as i32 - 30 - 8 - 30) / rh).max(4) as usize).min(rows.len().max(1));
        // La fila con el cursor, siempre a la vista.
        menu.cursor = menu.cursor.min(rows.len().saturating_sub(1));
        menu.top = menu.top.min(menu.cursor).max((menu.cursor + 1).saturating_sub(fit)).min(rows.len().saturating_sub(fit));
        (self.detail.menu, self.detail.menu_fit) = (Some(menu), fit);
        let h = 26 + fit as i32 * rh + 4;
        let (x, y) = (menu.x.min(c.w as i32 - w - 8).max(8), menu.y.min(c.h as i32 - h - 30).max(8));
        skin::sheet(c, Rect { x, y, w, h });
        let vendors = crate::vst::vendors(&self.vst.catalog);
        let title = match menu.level {
            Level::Root => t("tt.fx_pick").to_string(),
            Level::Vendors => "vst".to_string(),
            Level::Plugins(v) => vendors.get(v).filter(|v| !v.is_empty()).map_or_else(|| "vst".to_string(), |v| v.to_lowercase().chars().take(22).collect()),
        };
        skin::spaced(c, x + 10, y + 4, &title, 1, tok::ink());
        if rows.len() > fit {
            text_r(c, x + w - 8, y + 4, &format!("{}–{} / {}", menu.top + 1, menu.top + fit, rows.len()), tok::label_dim());
        }
        skin::screen(c, Rect { x: x + 3, y: y + 23, w: w - 6, h: h - 27 });
        for (line, (i, (action, name, tag))) in rows.iter().enumerate().skip(menu.top).take(fit).enumerate() {
            let row = Rect { x: x + 4, y: y + 26 + line as i32 * rh, w: w - 8, h: rh - 2 };
            let on = match action {
                MenuRow::Plugin(k) => self.plugins.get(*k).is_some_and(|f| current.as_deref() == Some(f.descriptor.id.as_str())),
                MenuRow::Vst(k) => self.vst.catalog.get(*k).is_some_and(|p| current.as_deref() == Some(p.id().as_str())),
                _ => false,
            };
            let ink = skin::row(c, row, menu.cursor == i);
            let ink = match action {
                MenuRow::Note => glass(0.4),
                _ if on => tok::lit(),
                _ => ink,
            };
            let room = ((row.w - 16 - if tag.is_empty() { 0 } else { text_w(tag) + 12 }) / 8).max(4) as usize;
            let shown: String = name.to_lowercase().chars().take(room).collect();
            text(c, row.x + 8, row.y + 2, &shown, ink);
            if on {
                skin::led(c, Rect { x: row.x + row.w - 14, y: row.y + 7, w: 7, h: 7 }, Some(tok::go()));
            } else {
                text_r(c, row.x + row.w - 8, row.y + 2, tag, glass(0.45));
            }
            self.detail.hits.push((row, Hit::Pick(i)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlap(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn a_send_hangs_below_the_node_it_is_taken_from() {
        let area = chain_area(1200, true);
        // POST: debajo de la salida. PRE sin efectos: debajo de la entrada.
        let lay = chain_layout(area, 0, [false, true]);
        assert_eq!((lay.taps[0], lay.taps[1]), (lay.output, lay.input));
        assert_eq!((lay.sends[0].x, lay.sends[1].x), (lay.output.x, lay.input.x));
        assert!(lay.sends.iter().all(|s| s.y > lay.output.y + lay.output.h), "en otra línea, más abajo");
        // PRE con efectos: debajo del último, que es el nodo anterior a la salida.
        let lay = chain_layout(area, 3, [true, false]);
        assert_eq!((lay.taps[0], lay.taps[1]), (lay.fx[2], lay.output));
        // Los dos tomados del mismo nodo: uno al lado del otro.
        let lay = chain_layout(area, 2, [true, true]);
        assert_eq!(lay.taps[0], lay.taps[1]);
        assert_eq!(lay.sends[1].x, lay.sends[0].x + IO_W + 12);
    }

    #[test]
    fn every_chain_fits_in_the_smallest_window_without_overlaps() {
        let area = chain_area(1200, true);
        for fx in 0..=FX_SLOTS {
            for pre in [[false, false], [false, true], [true, false], [true, true]] {
                let lay = chain_layout(area, fx, pre);
                assert_eq!((lay.fx.len(), lay.add.is_some()), (fx, fx < FX_SLOTS), "el + está mientras quede lugar");
                let all: Vec<Rect> = [lay.input, lay.output].into_iter().chain(lay.fx.clone()).chain(lay.add).chain(lay.sends).collect();
                for (i, a) in all.iter().enumerate() {
                    let inside = a.x >= area.x + 8 && a.x + a.w <= area.x + area.w - 8 && a.y >= area.y + 20 && a.y + a.h <= area.y + area.h - 8;
                    assert!(inside, "{fx} {pre:?}: {a:?} se sale de {area:?}");
                    assert!(all[i + 1..].iter().all(|b| !overlap(*a, *b)), "{fx} {pre:?}: {a:?} pisa a otro");
                }
            }
        }
    }

    #[test]
    fn tab_walks_the_chain_and_then_the_sends() {
        assert_eq!(node_order(0, true), [Node::Input, Node::Output, Node::Send(0), Node::Send(1)]);
        assert_eq!(node_order(2, true)[..4], [Node::Input, Node::Fx(0), Node::Fx(1), Node::Output]);
        assert_eq!(node_order(1, false), [Node::Input, Node::Fx(0), Node::Output], "el principal no tiene envíos");
    }

    #[test]
    fn linked_parameters_follow_while_their_switch_is_on() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let d = reg.get(reg.find("tele.delay").unwrap()).unwrap().descriptor.clone();
        let (time, timer, sync, fb) = (d.param_index("time").unwrap(), d.param_index("timer").unwrap(), d.param_index("sync").unwrap(), d.param_index("fb").unwrap());
        let on = |k: usize| if k == sync { 1.0 } else { 0.0 };
        // Al mover uno de los dos tiempos manda ése; al poner SYNC, el primero.
        assert_eq!(linked(&d, timer, on), Some((timer, vec![time, timer])));
        assert_eq!(linked(&d, sync, on), Some((time, vec![time, timer])));
        assert_eq!(linked(&d, fb, on), None, "la realimentación no está enlazada");
        assert_eq!(linked(&d, timer, |_| 0.0), None, "sin SYNC cada tiempo va por su lado");
    }

    #[test]
    fn values_read_as_a_person_would_say_them() {
        assert_eq!((gain_text(64), gain_text(80), gain_text(0)), ("0.0 dB".into(), "+6.0 dB".into(), "-24.0 dB".into()));
        assert_eq!((peak_text(0.0), peak_text(1.0), peak_text(0.5)), ("-inf dB".into(), "+0.0 dB".into(), "-6.0 dB".into()));
        assert_eq!((pan_text(64), pan_text(0), pan_text(127)), ("C".into(), "L 100".into(), "R 100".into()));
        // Un tiempo sin nombre se lee en milisegundos al tempo del momento.
        let time = ParamInfo::linear("time", "TIME", "", 0.125, 16.0, 3.0).unit(Unit::Steps).snaps(&[(4.0, "1/4")]);
        assert_eq!((fx_text(&time, 4.0, 120.0), fx_text(&time, 5.0, 120.0)), ("1/4".into(), "625ms".into()));
    }
}
