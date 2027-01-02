use crate::Cmd;
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui::widgets::Paragraph;
use rtrb::{Consumer, Producer};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{Rect, text, text_c, text_r, text_w};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::i18n::t;
use tele_ui::{Follow, HostView, MachineUi, MidiReq, TileIo};
use tele_vst::shared::{PresetFile, preset_file_name};
use tele_vst::{Format, Plugin, PluginInfo, Synth, base64};

/// Tamaño de la miniatura: los botones arriba, seis perillas y, abajo,
/// otras tres con A, el crossfader y B al lado.
pub const TILE_SIZE: (i32, i32) = (480, 260);
/// Cuántas perillas se le pueden asignar.
pub const MAX_KNOBS: usize = 9;
const COLS: usize = 6;
/// Alto de una fila de perillas: el nombre, la perilla y su valor.
const ROW_H: i32 = 78;
/// El radio de las perillas, como las de la miniatura de teletrack.
const KNOB_R: i32 = 16;
const LIST_ROW: i32 = 20;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Open,
    Assign,
    Save,
    Preset,
    PresetPick(usize),
    /// Los dos desplegables del MIDI (de dónde recibe y por qué canal) y sus filas.
    Source,
    SourcePick(usize),
    Channel,
    ChannelPick(u8),
    Knob(usize),
    /// El número de abajo de una perilla: un clic lo deja escribir.
    KnobValue(usize),
    /// A (`false`) o B: las perillas pasan a fijar lo que valen de ese lado.
    Side(bool),
    Xfade,
}

/// Cuál de los desplegables del MIDI está abierto.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Menu {
    Source,
    Channel,
}

/// La máquina en el archivo del proyecto.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
struct VstFile {
    #[serde(default)]
    format: String,
    #[serde(default)]
    uid: String,
    #[serde(default)]
    name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    vendor: String,
    #[serde(default)]
    path: String,
    /// Canal MIDI que escucha (0 = todos).
    #[serde(default, skip_serializing_if = "is_zero")]
    channel: u8,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    midi_off: bool,
    /// Cómo sigue la afinación del proyecto: nada, `note` o `bend N`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    tuning: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    knobs: Vec<KnobFile>,
    /// El crossfader, de A (0) a B (127).
    #[serde(default, skip_serializing_if = "is_zero")]
    xfade: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    preset: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    state: String,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

/// Cómo se guarda [`Follow`] en el proyecto.
fn follow_tag(follow: Follow) -> String {
    match follow {
        Follow::Off => String::new(),
        Follow::Note => "note".into(),
        Follow::Bend(range) => format!("bend {range}"),
    }
}

/// Lo que no se entiende es no seguirla.
fn follow_from(tag: &str) -> Follow {
    match tag.strip_prefix("bend ").and_then(|n| n.parse().ok()).filter(|n| (1..=96).contains(n)) {
        Some(range) => Follow::Bend(range),
        None if tag == "note" => Follow::Note,
        None => Follow::Off,
    }
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
struct KnobFile {
    param: u32,
    name: String,
    /// Lo que vale con el crossfader en A y en B, si se fijó, y lo que
    /// vale del lado donde no.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    a: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    b: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base: Option<f32>,
}

/// Una perilla: el parámetro del plugin que mueve y su nombre.
#[derive(Clone, Debug, Default, PartialEq)]
struct Knob {
    param: u32,
    name: String,
    /// Lo que vale con el crossfader en A y en B, si se fijó (0..1).
    sides: [Option<f32>; 2],
    /// Lo que vale del lado donde no se fijó nada.
    base: f32,
}

impl Knob {
    fn locked(&self) -> bool {
        self.sides.iter().any(Option::is_some)
    }

    /// Lo que vale con el crossfader en `at`, de A (0) a B (1): del lado
    /// donde no se le fijó nada, lo que valía.
    fn at(&self, at: f32) -> f32 {
        let (a, b) = (self.sides[0].unwrap_or(self.base), self.sides[1].unwrap_or(self.base));
        a + (b - a) * at
    }
}

/// Extremos del recorrido del crossfader dentro de su recuadro.
fn xfade_span(r: Rect) -> (i32, i32) {
    (r.x + 10, r.x + r.w - 10)
}

/// Una letra grande (A, B), como las de la miniatura de teletrack.
fn letter(c: &mut Canvas, x: i32, y: i32, ch: char, color: u32) {
    let g = tele_gfx::font::glyph(ch);
    for (dy, row) in g.rows.iter().enumerate() {
        for dx in (0..8).filter(|dx| row >> (15 - dx) & 1 != 0) {
            let (px, py) = (dx * 3 / 2, dy as i32 * 3 / 2);
            c.rect(x + px, y + py, (dx + 1) * 3 / 2 - px, (dy as i32 + 1) * 3 / 2 - py, color);
        }
    }
}

pub struct VstUi {
    tx: Producer<Cmd>,
    trash: Consumer<Box<dyn Synth>>,
    /// Los program change que recibió el audio (0..=127).
    programs: Consumer<u8>,
    info: Option<PluginInfo>,
    plugin: Option<Plugin>,
    /// Por qué no cargó.
    error: Option<String>,
    /// El estado a ponerle cuando cargue.
    pending: Option<Vec<u8>>,
    /// Abrir su ventana apenas cargue (recién agregada).
    open_when_ready: bool,
    audio: Option<(f32, usize)>,
    knobs: Vec<Knob>,
    /// El crossfader, de A (0) a B (127): lleva cada perilla de lo que se
    /// le fijó de un lado a lo del otro.
    xfade: u8,
    /// A o B apretada: las perillas fijan lo que valen de ese lado (y
    /// suena ese lado, esté donde esté el crossfader).
    arm: Option<bool>,
    xfade_drag: bool,
    preset: String,
    assign: bool,
    channel: u8,
    midi_off: bool,
    follow: Follow,
    /// La carpeta del proyecto, cuando se sabe (al guardar o abrir).
    base_dir: RefCell<Option<PathBuf>>,
    sel: usize,
    drag: Option<(usize, i32, f32)>,
    naming: Option<String>,
    /// Escribiendo el valor de una perilla: cuál y lo tipeado.
    typing: Option<(usize, String)>,
    list: Option<Vec<String>>,
    hits: Vec<(Rect, Hit)>,
    note: String,
    /// Las fuentes de MIDI que hay y si recibe de cada una (lo dice el host).
    sources: Vec<(String, bool)>,
    request: Option<MidiReq>,
    menu: Option<Menu>,
}

impl VstUi {
    pub(crate) fn new(tx: Producer<Cmd>, trash: Consumer<Box<dyn Synth>>, programs: Consumer<u8>, info: Option<PluginInfo>) -> Self {
        Self {
            tx,
            trash,
            programs,
            open_when_ready: info.is_some(),
            info,
            plugin: None,
            error: None,
            pending: None,
            audio: None,
            knobs: Vec::new(),
            xfade: 0,
            arm: None,
            xfade_drag: false,
            preset: String::new(),
            assign: false,
            channel: 0,
            midi_off: false,
            follow: Follow::Off,
            base_dir: RefCell::new(None),
            sel: 0,
            drag: None,
            naming: None,
            typing: None,
            list: None,
            hits: Vec::new(),
            note: String::new(),
            sources: Vec::new(),
            request: None,
            menu: None,
        }
    }

    fn send(&mut self, cmd: Cmd) {
        // Sin lugar (el audio parado): se pierde; lo importante se manda de
        // nuevo al cargar.
        let _ = self.tx.push(cmd);
    }

    /// Carga el plugin si se puede y todavía no está, y se lo da al motor.
    fn ensure(&mut self) {
        let (Some((sr, mb)), Some(info)) = (self.audio, self.info.clone()) else { return };
        if self.plugin.is_some() || self.error.is_some() {
            return;
        }
        match Plugin::load(&info, sr, mb) {
            Ok(mut plugin) => {
                if let Some(state) = self.pending.take()
                    && let Err(e) = plugin.set_state(&state)
                {
                    self.note = e;
                }
                self.send(Cmd::Synth(Some(plugin.synth())));
                self.send(Cmd::Channel(self.channel));
                self.send(Cmd::MidiOff(self.midi_off));
                self.send(Cmd::Follow(self.follow));
                if std::mem::take(&mut self.open_when_ready)
                    && let Err(e) = plugin.open_editor()
                {
                    self.note = e;
                }
                self.plugin = Some(plugin);
                self.apply_sides();
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Saca el plugin del motor y lo cierra, guardándose su estado.
    fn unload(&mut self) {
        if let Some(plugin) = self.plugin.take() {
            self.pending = Some(plugin.state());
            self.send(Cmd::Synth(None));
        }
        (self.assign, self.error) = (false, None);
    }

    /// En cada cuadro: el plugin hace lo suyo y, asignando, lo que se toca en
    /// su ventana pasa a ser una perilla.
    fn tick(&mut self) {
        while self.trash.pop().is_ok() {}
        // Un program change elige el preset de ese número (el 1 es el
        // primero de la lista); de varios seguidos vale el último.
        let mut program = None;
        while let Ok(p) = self.programs.pop() {
            program = Some(p as usize);
        }
        if let Some(p) = program
            && !self.load_preset(p)
        {
            self.note = format!("{} {:02}", t("vst.no_program"), p + 1);
        }
        let Some(plugin) = self.plugin.as_mut() else { return };
        plugin.idle();
        let edits = plugin.take_edits();
        if !plugin.editor_open() {
            self.assign = false;
        }
        if !self.assign {
            return;
        }
        for (param, _) in edits {
            if self.knobs.iter().any(|k| k.param == param as u32) {
                continue;
            }
            let Some(name) = plugin.params().get(param).filter(|p| p.usable).map(|p| p.name.clone()) else { continue };
            if self.knobs.len() >= MAX_KNOBS {
                self.note = format!("{MAX_KNOBS} / {MAX_KNOBS}");
                break;
            }
            self.knobs.push(Knob { param: param as u32, name, ..Knob::default() });
            self.sel = self.knobs.len() - 1;
        }
    }

    fn open(&mut self, assign: bool) {
        self.ensure();
        let Some(plugin) = self.plugin.as_mut() else { return };
        if assign && self.assign {
            self.assign = false;
            return;
        }
        match plugin.open_editor() {
            Ok(()) => {
                plugin.take_edits();
                self.assign = assign;
                if assign {
                    self.arm(None);
                }
            }
            Err(e) => self.note = e,
        }
    }

    /// Mueve una perilla. Con A o B apretada, eso es lo que pasa a valer
    /// de ese lado; si no, lo que vale donde no se le fijó nada.
    fn set_knob(&mut self, knob: usize, value: f32) {
        let (Some(plugin), Some(k)) = (self.plugin.as_mut(), self.knobs.get_mut(knob)) else { return };
        let value = value.clamp(0.0, 1.0);
        match self.arm {
            Some(side) => {
                if !k.locked() {
                    k.base = plugin.get(k.param as usize);
                }
                k.sides[side as usize] = Some(value);
            }
            None => k.base = value,
        }
        plugin.set(k.param as usize, value);
    }

    /// Por dónde va de A (0) a B (1): con un lado apretado, en ese lado.
    fn side_position(&self) -> f32 {
        match self.arm {
            Some(side) => side as u8 as f32,
            None => self.xfade as f32 / 127.0,
        }
    }

    /// Lleva las perillas con algo fijado a lo que les toca por donde va el
    /// crossfader. Las demás no se tocan.
    fn apply_sides(&mut self) {
        let at = self.side_position();
        let Some(plugin) = self.plugin.as_mut() else { return };
        for k in self.knobs.iter().filter(|k| k.locked()) {
            plugin.set(k.param as usize, k.at(at));
        }
    }

    fn set_xfade(&mut self, position: i32) {
        self.xfade = position.clamp(0, 127) as u8;
        self.apply_sides();
    }

    /// Aprieta A o B (o los suelta).
    fn arm(&mut self, side: Option<bool>) {
        self.arm = side;
        if side.is_some() {
            self.assign = false;
        }
        self.apply_sides();
    }

    /// Suelta lo que la perilla tenía fijado de ese lado.
    fn free_side(&mut self, knob: usize, side: bool) {
        if let Some(k) = self.knobs.get_mut(knob) {
            k.sides[side as usize] = None;
            if !k.locked()
                && let Some(plugin) = self.plugin.as_mut()
            {
                plugin.set(k.param as usize, k.base);
            }
        }
        self.apply_sides();
    }

    /// Lo escrito pasa a ser el valor de la perilla, si el plugin (o la
    /// búsqueda por su texto) le encuentra un valor. Vacío no cambia nada.
    fn apply_typed(&mut self, knob: usize, typed: &str) {
        let (Some(plugin), Some(k)) = (self.plugin.as_mut(), self.knobs.get(knob)) else { return };
        if typed.trim().is_empty() {
            return;
        }
        if !plugin.set_text(k.param as usize, typed) {
            self.note = format!("{}: {}", t("vst.bad_value"), typed.trim());
            return;
        }
        // Lo escrito vale como haberla movido hasta ahí.
        let value = plugin.get(k.param as usize);
        self.set_knob(knob, value);
    }

    fn knob_value(&self, knob: usize) -> f32 {
        match (self.plugin.as_ref(), self.knobs.get(knob)) {
            (Some(plugin), Some(k)) => plugin.get(k.param as usize),
            _ => 0.0,
        }
    }

    fn preset_path(&self) -> Option<PathBuf> {
        let name = &self.info.as_ref()?.name;
        Some(self.base_dir.borrow().as_ref()?.join("settings").join(preset_file_name(name)))
    }

    fn presets(&self) -> Vec<String> {
        let (Some(path), Some(info)) = (self.preset_path(), self.info.as_ref()) else { return Vec::new() };
        let file = PresetFile::read(&path);
        if !file.plugin.is_empty() && file.plugin != info.id() {
            return Vec::new();
        }
        file.preset.into_iter().map(|p| p.name).collect()
    }

    fn save_preset(&mut self, typed: &str) {
        let Some(path) = self.preset_path() else {
            self.note = t("vst.save_first").to_string();
            return;
        };
        let (Some(state), Some(id)) = (self.plugin.as_ref().map(|p| p.state()), self.info.as_ref().map(|i| i.id())) else { return };
        let mut file = PresetFile::read(&path);
        if file.plugin != id {
            file = PresetFile { plugin: id, ..PresetFile::default() };
        }
        let name = file.put(typed, &state);
        match file.write(&path) {
            Ok(()) => {
                self.note = format!("{}: {name}", t("vst.saved"));
                self.preset = name;
            }
            Err(e) => self.note = e,
        }
    }

    /// Carga el preset de ese lugar de la lista. `false` si no hay tal.
    fn load_preset(&mut self, index: usize) -> bool {
        let Some(path) = self.preset_path() else { return false };
        let file = PresetFile::read(&path);
        if !file.plugin.is_empty() && self.info.as_ref().is_some_and(|i| i.id() != file.plugin) {
            return false;
        }
        let Some(preset) = file.preset.get(index) else { return false };
        let (Some(state), Some(plugin)) = (base64::decode(&preset.state), self.plugin.as_mut()) else { return false };
        match plugin.set_state(&state) {
            Ok(()) => self.preset = preset.name.clone(),
            Err(e) => self.note = e,
        }
        // Lo fijado en A y B sigue mandando sobre sus perillas.
        self.apply_sides();
        true
    }

    /// El crossfader, a donde está el ratón.
    fn xfade_to(&mut self, x: i32) {
        let Some(r) = self.hits.iter().find(|(_, h)| *h == Hit::Xfade).map(|(r, _)| *r) else { return };
        let (lo, hi) = xfade_span(r);
        self.set_xfade(((x - lo) * 127 + (hi - lo) / 2) / (hi - lo).max(1));
    }

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| *h)
    }
}

impl MachineUi for VstUi {
    fn name(&self) -> &str {
        "vst"
    }

    fn title(&self) -> Option<String> {
        self.info.as_ref().map(|i| i.name.clone())
    }

    fn render(&mut self, frame: &mut Frame, area: ratatui::layout::Rect, _host: &HostView) {
        let name = self.info.as_ref().map_or("vst", |i| i.name.as_str());
        frame.render_widget(Paragraph::new(format!(" {name} · esc")), area);
    }

    fn key(&mut self, _key: KeyEvent) -> bool {
        false
    }

    fn help(&self) -> Vec<String> {
        Vec::new()
    }

    /// No tiene pantalla propia: todo está en la miniatura.
    fn tile_opens(&self, _body: Rect, _x: i32, _y: i32) -> bool {
        false
    }

    fn audio_ready(&mut self, sample_rate: f32, max_block: usize) {
        if self.audio.is_some_and(|(sr, _)| sr != sample_rate) {
            self.unload();
        }
        self.audio = Some((sample_rate, max_block));
        self.ensure();
    }

    /// El host llama acá en cada cuadro.
    fn input_channels(&mut self, _channels: usize) {
        self.tick();
    }

    fn wants_midi_sources(&self) -> bool {
        true
    }

    fn midi_sources(&mut self, sources: &[(String, bool)]) {
        if self.sources != sources {
            self.sources = sources.to_vec();
        }
    }

    fn midi_request(&mut self) -> Option<MidiReq> {
        self.request.take()
    }

    /// No tiene pantalla propia: todo está en la miniatura.
    fn has_detail(&self) -> bool {
        false
    }

    // Una superficie de control mueve sus perillas y su crossfader.
    fn surface_knob(&self, k: usize) -> Option<u8> {
        (k < self.knobs.len()).then(|| (self.knob_value(k) * 127.0).round() as u8)
    }

    fn set_surface_knob(&mut self, k: usize, position: u8) {
        self.set_knob(k, position.min(127) as f32 / 127.0);
    }

    fn surface_has_fader(&self) -> bool {
        true
    }

    fn surface_fader(&mut self, position: u8) -> bool {
        self.set_xfade(position as i32);
        true
    }

    fn midi_muted(&self) -> Option<bool> {
        Some(self.midi_off)
    }

    fn set_midi_muted(&mut self, muted: bool) {
        self.midi_off = muted;
        self.send(Cmd::MidiOff(muted));
    }

    fn follow(&self) -> Option<Follow> {
        self.info.is_some().then_some(self.follow)
    }

    fn set_follow(&mut self, follow: Follow) {
        self.follow = follow;
        self.send(Cmd::Follow(follow));
    }

    fn draw_tile(&mut self, c: &mut Canvas, b: Rect, _host: &HostView, io: &TileIo) -> bool {
        self.hits.clear();
        let (open, assign) = (self.plugin.as_ref().is_some_and(|p| p.editor_open()), self.assign);
        // Los botones.
        let y = b.y + 7;
        let mut x = b.x + 8;
        for (label, hit, on, color) in [("open", Hit::Open, open, tok::lit()), ("assign", Hit::Assign, assign, tok::alert()), ("save", Hit::Save, self.naming.is_some(), tok::lit())] {
            let r = Rect { x, y, w: text_w(label) + 12, h: 18 };
            skin::chip_label(c, r, label, on, color);
            self.hits.push((r, hit));
            x += r.w + 5;
        }
        // Entre medio: el nombre que se escribe o el preset elegido.
        let pb = Rect { x: x + 4, y, w: b.x + b.w - 8 - (x + 4), h: 18 };
        skin::screen(c, pb);
        let room = ((pb.w - 22) / 8).max(1) as usize;
        match &self.naming {
            Some(name) => {
                skin::round_frame(c, pb, 2, tok::focus());
                let shown: String = name.chars().rev().take(room).collect::<Vec<_>>().into_iter().rev().collect();
                text(c, pb.x + 6, pb.y + 1, &format!("{shown}_"), tok::lit());
            }
            None => {
                let name = if self.preset.is_empty() { "preset —".to_string() } else { self.preset.to_lowercase() };
                let shown: String = name.chars().take(room).collect();
                text(c, pb.x + 6, pb.y + 1, &shown, if self.preset.is_empty() { tok::off() } else { tok::lit() });
                text_r(c, pb.x + pb.w - 6, pb.y + 1, "▾", tok::off());
                self.hits.push((pb, Hit::Preset));
            }
        }

        // Segunda fila, el MIDI: de dónde recibe y por qué canal, cada uno
        // con su desplegable.
        let my = y + 25;
        text(c, b.x + 10, my + 1, "midi in", tok::label());
        let on: Vec<&str> = self.sources.iter().filter(|s| s.1).map(|s| s.0.as_str()).collect();
        let from = match on.as_slice() {
            [] => "—".to_string(),
            [one] => one.to_lowercase(),
            many => format!("{} +{}", many[0].to_lowercase(), many.len() - 1),
        };
        let sb = Rect { x: b.x + 10 + text_w("midi in") + 8, y: my, w: 208, h: 18 };
        let cb = Rect { x: b.x + b.w - 8 - 64, y: my, w: 64, h: 18 };
        text_r(c, cb.x - 8, my + 1, "ch", tok::label());
        for (r, label, hit, lit) in [(sb, from, Hit::Source, !on.is_empty()), (cb, if self.channel == 0 { "all".to_string() } else { format!("{:02}", self.channel) }, Hit::Channel, true)] {
            skin::screen(c, r);
            let shown: String = label.chars().take(((r.w - 22) / 8).max(1) as usize).collect();
            text(c, r.x + 6, r.y + 1, &shown, if lit { tok::lit() } else { tok::off() });
            text_r(c, r.x + r.w - 6, r.y + 1, "▾", tok::off());
            self.hits.push((r, hit));
        }
        // Las perillas: seis arriba y tres abajo.
        let (top, cw) = (b.y + 58, (b.w - 12) / COLS as i32);
        let armed = self.arm;
        for (i, k) in self.knobs.iter().enumerate() {
            let zone = Rect { x: b.x + 6 + (i % COLS) as i32 * cw + 2, y: top + (i / COLS) as i32 * ROW_H, w: cw - 4, h: ROW_H - 2 };
            let cx = zone.x + zone.w / 2;
            let (sel, dragged) = (self.sel == i, self.drag.is_some_and(|d| d.0 == i));
            if sel {
                skin::round_frame(c, zone, 3, if assign { tok::alert() } else if armed.is_some() { tok::lit() } else { tok::focus() });
            }
            let room = ((zone.w - 4) / 8).max(1) as usize;
            let label: String = k.name.to_lowercase().chars().take(room).collect();
            text_c(c, cx, zone.y + 2, &label, if dragged { tok::lit() } else if sel { tok::ink() } else { tok::label() });
            // Con A o B apretada, la que tiene algo fijado de ese lado va en
            // rojo, como un p-lock de teletrack; sin apretar, una luz apenas
            // dice que tiene algo fijado de algún lado.
            let set = armed.is_some_and(|side| k.sides[side as usize].is_some());
            let (ring, pointer) = if set { (tok::alert(), tok::alert()) } else if dragged { (io.color, tok::lit()) } else { (io.color, tok::ink()) };
            skin::knob(c, cx, zone.y + 20 + KNOB_R, KNOB_R, self.knob_value(i), ring, pointer);
            if armed.is_none() && k.locked() {
                skin::led(c, Rect { x: cx + KNOB_R + 3, y: zone.y + 22, w: 7, h: 7 }, Some(tok::label_dim()));
            }
            let value = Rect { x: zone.x + 2, y: zone.y + 56, w: zone.w - 4, h: 18 };
            match self.typing.as_ref().filter(|t| t.0 == i) {
                Some((_, typed)) => {
                    skin::screen(c, value);
                    skin::round_frame(c, value, 2, tok::focus());
                    let shown: String = typed.chars().rev().take(room.saturating_sub(1)).collect::<Vec<_>>().into_iter().rev().collect();
                    text_c(c, cx, value.y + 2, &format!("{shown}_"), tok::lit());
                }
                None => {
                    let shown: String = self.plugin.as_ref().map(|p| p.text(k.param as usize)).unwrap_or_default().to_lowercase().chars().take(room).collect();
                    text_c(c, cx, value.y + 2, &shown, if set { tok::alert() } else { tok::lit() });
                }
            }
            self.hits.push((zone, Hit::Knob(i)));
            self.hits.push((value, Hit::KnobValue(i)));
        }
        // Al lado de las tres de abajo: A, el crossfader y B.
        let (rx, ry) = (b.x + b.w - 8 - 188, top + ROW_H + 10);
        for (r, label, side) in [(Rect { x: rx, y: ry + 14, w: 30, h: 36 }, 'A', false), (Rect { x: rx + 158, y: ry + 14, w: 30, h: 36 }, 'B', true)] {
            let on = armed == Some(side);
            let dy = skin::key(c, r, on);
            letter(c, r.cx() - 6, r.y + 5 + dy, label, if on { tok::lit() } else { tok::ink() });
            self.hits.push((r, Hit::Side(side)));
        }
        let x = Rect { x: rx + 34, y: ry, w: 120, h: 56 };
        let (lo, hi) = xfade_span(x);
        let tick = skin::mix(tok::panel(), tok::label(), 0.25);
        for k in 0..=10 {
            c.rect(lo + k * (hi - lo) / 10, x.y + 4, 1, if k % 5 == 0 { 10 } else { 6 }, if k % 5 == 0 { tok::focus() } else { tick });
        }
        skin::slot(c, lo - 8, x.y + x.h / 2 + 6, hi - lo + 17, 4);
        let kx = lo + (self.xfade as i32 * (hi - lo)) / 127;
        skin::fader_cap(c, kx, x.y + 18 + (x.h - 22) / 2, 15, x.h - 22, true, if self.xfade_drag { tok::lit() } else { tok::ink() });
        self.hits.push((x, Hit::Xfade));
        // Lo que haya que decir: donde no hay perillas o, si están todas las
        // filas, en el renglón de abajo.
        let message = if let Some(e) = &self.error {
            format!("{} · {e}", t("vst.not_loaded"))
        } else if self.info.is_none() {
            t("ch.no_plugin").to_string()
        } else if self.naming.is_some() {
            t("vst.name_hint").to_string()
        } else if !self.note.is_empty() {
            self.note.clone()
        } else if assign {
            t("vst.assigning").to_string()
        } else if let Some(side) = armed {
            t("vst.side").replace("{side}", if side { "B" } else { "A" })
        } else if self.knobs.is_empty() {
            t("vst.assign_hint").to_string()
        } else {
            String::new()
        };
        if !message.is_empty() {
            let (y0, wide, most) = match self.knobs.len() {
                0 => (top + 8, b.w - 24, 4),
                1..=COLS => (top + ROW_H + 8, rx - 12 - (b.x + 12), 4),
                _ => (top + 2 * ROW_H + 1, b.w - 24, 1),
            };
            let room = (wide / 8).max(1) as usize;
            let lines: Vec<String> = message.chars().collect::<Vec<_>>().chunks(room).map(|l| l.iter().collect()).collect();
            let color = if self.error.is_some() || assign { tok::alert() } else if armed.is_some() { tok::lit() } else { tok::off() };
            for (k, line) in lines.iter().take(most).enumerate() {
                text(c, b.x + 12, y0 + k as i32 * 16, line.trim_start(), color);
            }
        }

        // Los desplegables del MIDI, encima de las perillas.
        match self.menu {
            Some(Menu::Source) => {
                let sheet = Rect { x: sb.x, y: sb.y + sb.h + 2, w: sb.w.max(240), h: self.sources.len().max(1) as i32 * LIST_ROW + 8 };
                skin::sheet(c, sheet);
                skin::screen(c, Rect { x: sheet.x + 3, y: sheet.y + 3, w: sheet.w - 6, h: sheet.h - 6 });
                if self.sources.is_empty() {
                    text(c, sheet.x + 10, sheet.y + 5, "—", tok::off());
                }
                for (k, (name, on)) in self.sources.iter().enumerate() {
                    let row = Rect { x: sheet.x + 4, y: sheet.y + 4 + k as i32 * LIST_ROW, w: sheet.w - 8, h: LIST_ROW - 2 };
                    skin::led(c, Rect { x: row.x + 6, y: row.y + 5, w: 7, h: 7 }, on.then_some(tok::go()));
                    let shown: String = name.to_lowercase().chars().take(((row.w - 30) / 8).max(1) as usize).collect();
                    text(c, row.x + 22, row.y + 1, &shown, if *on { tok::lit() } else { tok::label() });
                    self.hits.push((row, Hit::SourcePick(k)));
                }
            }
            Some(Menu::Channel) => {
                // «all» y, debajo, los dieciséis canales de a cuatro.
                let (cell, w) = (38, 4 * 38 + 8);
                let sheet = Rect { x: cb.x + cb.w - w, y: cb.y + cb.h + 2, w, h: 5 * LIST_ROW + 8 };
                skin::sheet(c, sheet);
                skin::screen(c, Rect { x: sheet.x + 3, y: sheet.y + 3, w: sheet.w - 6, h: sheet.h - 6 });
                for ch in 0..=16u8 {
                    let row = match ch {
                        0 => Rect { x: sheet.x + 4, y: sheet.y + 4, w: sheet.w - 8, h: LIST_ROW - 2 },
                        n => Rect { x: sheet.x + 4 + ((n - 1) % 4) as i32 * cell, y: sheet.y + 4 + (1 + (n - 1) / 4) as i32 * LIST_ROW, w: cell - 2, h: LIST_ROW - 2 },
                    };
                    let on = ch == self.channel;
                    if on {
                        skin::round_frame(c, row, 2, tok::focus());
                    }
                    text_c(c, row.x + row.w / 2, row.y + 1, &if ch == 0 { "all".to_string() } else { format!("{ch:02}") }, if on { tok::lit() } else { tok::label() });
                    self.hits.push((row, Hit::ChannelPick(ch)));
                }
            }
            None => {}
        }

        // La lista de presets, colgando de su visor.
        if let Some(names) = &self.list {
            let sheet = Rect { x: pb.x, y: pb.y + pb.h + 2, w: pb.w, h: names.len().max(1) as i32 * LIST_ROW + 8 };
            skin::sheet(c, sheet);
            skin::screen(c, Rect { x: sheet.x + 3, y: sheet.y + 3, w: sheet.w - 6, h: sheet.h - 6 });
            if names.is_empty() {
                text(c, sheet.x + 10, sheet.y + 5, t("vst.no_presets"), tok::off());
            }
            for (k, name) in names.iter().enumerate() {
                let row = Rect { x: sheet.x + 4, y: sheet.y + 4 + k as i32 * LIST_ROW, w: sheet.w - 8, h: LIST_ROW - 2 };
                // Adelante, su número de programa.
                text(c, row.x + 6, row.y + 1, &format!("{:02}", k + 1), tok::off());
                let shown: String = name.to_lowercase().chars().take(room.saturating_sub(3)).collect();
                text(c, row.x + 30, row.y + 1, &shown, if *name == self.preset { tok::lit() } else { tok::label() });
                self.hits.push((row, Hit::PresetPick(k)));
            }
        }
        true
    }

    fn tile_mouse(&mut self, _body: Rect, e: MouseEvent) -> bool {
        let hit = self.hit(e.x, e.y);
        match e.kind {
            MouseKind::Down => {
                self.note.clear();
                // Con la lista abierta, el clic elige un preset o la cierra.
                if self.list.take().is_some() {
                    if let Some(Hit::PresetPick(k)) = hit {
                        let _ = self.load_preset(k);
                    }
                    return true;
                }
                // Con un desplegable del MIDI abierto, lo mismo: el de fuentes
                // queda abierto mientras se marcan.
                if let Some(menu) = self.menu.take() {
                    match hit {
                        Some(Hit::SourcePick(k)) => {
                            if let Some((name, on)) = self.sources.get_mut(k) {
                                *on = !*on;
                                self.request = Some(MidiReq::Toggle(name.clone()));
                            }
                            self.menu = Some(menu);
                        }
                        Some(Hit::ChannelPick(ch)) => {
                            self.channel = ch;
                            self.send(Cmd::Channel(ch));
                        }
                        _ => {}
                    }
                    return true;
                }
                if hit != Some(Hit::Save) {
                    self.naming = None;
                }
                // Un clic en cualquier lado deja lo que se estaba escribiendo.
                if let Some((i, typed)) = self.typing.take() {
                    self.apply_typed(i, &typed);
                    if hit == Some(Hit::KnobValue(i)) {
                        return true;
                    }
                }
                match hit {
                    Some(Hit::Open) => self.open(false),
                    Some(Hit::Assign) => self.open(true),
                    // SAVE pide el nombre; otro clic (o enter) guarda.
                    Some(Hit::Save) => match self.naming.take() {
                        Some(name) => self.save_preset(&name),
                        None => self.naming = Some(String::new()),
                    },
                    Some(Hit::Preset) => self.list = Some(self.presets()),
                    Some(Hit::Channel) => self.menu = Some(Menu::Channel),
                    Some(Hit::Source) => {
                        self.menu = Some(Menu::Source);
                        self.request = Some(MidiReq::Open);
                    }
                    // Asignando, el clic sólo elige la perilla (para quitarla).
                    Some(Hit::KnobValue(i)) if !self.assign && self.plugin.is_some() => {
                        self.sel = i;
                        self.typing = Some((i, String::new()));
                    }
                    Some(Hit::Knob(i) | Hit::KnobValue(i)) => {
                        self.sel = i;
                        self.drag = Some((i, e.y, self.knob_value(i)));
                    }
                    // A o B queda apretada hasta otro clic.
                    Some(Hit::Side(side)) => self.arm((self.arm != Some(side)).then_some(side)),
                    Some(Hit::Xfade) => {
                        self.xfade_drag = true;
                        self.xfade_to(e.x);
                    }
                    Some(Hit::PresetPick(_) | Hit::SourcePick(_) | Hit::ChannelPick(_)) | None => return false,
                }
                true
            }
            MouseKind::Move if self.xfade_drag => {
                self.xfade_to(e.x);
                true
            }
            MouseKind::Move => match self.drag {
                Some((i, from, start)) => {
                    self.set_knob(i, start + (from - e.y) as f32 / 150.0);
                    true
                }
                None => false,
            },
            MouseKind::Up => std::mem::take(&mut self.xfade_drag) | self.drag.take().is_some(),
            MouseKind::Wheel(lines) => match hit {
                Some(Hit::Xfade) => {
                    self.set_xfade(self.xfade as i32 - (lines * 4.0).round() as i32);
                    true
                }
                Some(Hit::Knob(i) | Hit::KnobValue(i)) => {
                    self.sel = i;
                    self.set_knob(i, self.knob_value(i) + lines / 64.0);
                    true
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn tile_scroll(&mut self, _body: Rect, x: i32, y: i32, px: f32) -> bool {
        match self.hit(x, y) {
            Some(Hit::Knob(i) | Hit::KnobValue(i)) => {
                self.sel = i;
                self.set_knob(i, self.knob_value(i) + px / 300.0);
                true
            }
            _ => false,
        }
    }

    fn tile_captures_keys(&self) -> bool {
        self.naming.is_some() || self.typing.is_some()
    }

    fn tile_key(&mut self, key: KeyEvent) -> bool {
        if key.kind == KeyEventKind::Release {
            return self.naming.is_some() || self.typing.is_some();
        }
        // Escribiendo el valor de una perilla: enter lo pone, esc lo deja.
        if let Some((i, typed)) = self.typing.as_mut() {
            match key.code {
                KeyCode::Enter => {
                    let (i, typed) = (*i, std::mem::take(typed));
                    self.typing = None;
                    self.apply_typed(i, &typed);
                }
                KeyCode::Esc => self.typing = None,
                KeyCode::Backspace => {
                    typed.pop();
                }
                KeyCode::Char(ch) if !ch.is_control() && typed.chars().count() < 16 => typed.push(ch),
                _ => {}
            }
            return true;
        }
        // Escribiendo el nombre de un preset: todas las teclas son suyas.
        if let Some(name) = self.naming.as_mut() {
            match key.code {
                KeyCode::Enter => {
                    let name = self.naming.take().unwrap_or_default();
                    self.save_preset(&name);
                }
                KeyCode::Esc => self.naming = None,
                KeyCode::Backspace => {
                    name.pop();
                }
                KeyCode::Char(ch) if !ch.is_control() && name.chars().count() < 32 => name.push(ch),
                _ => {}
            }
            return true;
        }
        if self.list.is_some() || self.menu.is_some() {
            (self.list, self.menu) = (None, None);
            return true;
        }
        // Enter abre la ventana del plugin (la máquina no tiene otra pantalla).
        if key.code == KeyCode::Enter && key.modifiers.is_empty() {
            self.open(false);
            return true;
        }
        // Con A o B apretada, ⌫ y supr sueltan lo que la perilla elegida
        // tenía fijado de ese lado, y esc suelta A o B.
        if let Some(side) = self.arm {
            match key.code {
                KeyCode::Backspace | KeyCode::Delete => {
                    self.free_side(self.sel, side);
                    return true;
                }
                KeyCode::Esc => {
                    self.arm(None);
                    return true;
                }
                _ => {}
            }
        }
        // Asignando, ⌫ y supr quitan la perilla elegida.
        if self.assign && matches!(key.code, KeyCode::Backspace | KeyCode::Delete) && self.sel < self.knobs.len() {
            self.knobs.remove(self.sel);
            self.sel = self.sel.min(self.knobs.len().saturating_sub(1));
            return true;
        }
        false
    }

    fn save(&self, base_dir: &Path) -> toml::Table {
        *self.base_dir.borrow_mut() = Some(base_dir.to_path_buf());
        let Some(info) = &self.info else { return toml::Table::new() };
        let state = self.plugin.as_ref().map(|p| p.state()).or_else(|| self.pending.clone());
        let file = VstFile {
            format: info.format.tag().to_string(),
            uid: info.uid.clone(),
            name: info.name.clone(),
            vendor: info.vendor.clone(),
            path: info.path.to_string_lossy().into_owned(),
            channel: self.channel,
            midi_off: self.midi_off,
            tuning: follow_tag(self.follow),
            knobs: self.knobs.iter().map(|k| KnobFile { param: k.param, name: k.name.clone(), a: k.sides[0], b: k.sides[1], base: k.locked().then_some(k.base) }).collect(),
            xfade: self.xfade,
            preset: self.preset.clone(),
            state: state.map_or_else(String::new, |s| base64::encode(&s)),
        };
        toml::Table::try_from(file).unwrap_or_default()
    }

    fn load(&mut self, table: &toml::Table, base_dir: &Path) -> Result<(), String> {
        let f: VstFile = table.clone().try_into().map_err(|e| format!("vst: {e}"))?;
        *self.base_dir.borrow_mut() = Some(base_dir.to_path_buf());
        self.unload();
        self.info = (!f.path.is_empty()).then(|| PluginInfo { format: Format::from_tag(&f.format).unwrap_or(Format::Vst3), path: PathBuf::from(&f.path), uid: f.uid.clone(), name: f.name.clone(), vendor: f.vendor.clone(), instrument: true });
        self.pending = base64::decode(&f.state).filter(|s| !s.is_empty());
        let side = |v: Option<f32>| v.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
        self.knobs = f.knobs.into_iter().take(MAX_KNOBS).map(|k| Knob { param: k.param, name: k.name, sides: [side(k.a), side(k.b)], base: side(k.base).unwrap_or(0.0) }).collect();
        (self.xfade, self.arm) = (f.xfade.min(127), None);
        (self.preset, self.channel, self.midi_off, self.open_when_ready) = (f.preset, f.channel.min(16), f.midi_off, false);
        self.follow = follow_from(&f.tuning);
        self.ensure();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crossfader_takes_a_knob_from_what_it_is_worth_on_a_to_what_it_is_worth_on_b() {
        let mut k = Knob { base: 0.5, ..Knob::default() };
        assert!(!k.locked());
        // Fijada de un solo lado, del otro vale lo que valía.
        k.sides[0] = Some(0.1);
        assert!(k.locked());
        assert_eq!((k.at(0.0), k.at(1.0)), (0.1, 0.5));
        assert!((k.at(0.5) - 0.3).abs() < 1e-6);
        k.sides[1] = Some(0.9);
        assert_eq!((k.at(0.0), k.at(1.0)), (0.1, 0.9));
        // A o B apretada: suena ese lado, esté donde esté el crossfader.
        let (_rt, mut ui) = crate::new(None);
        ui.xfade = 127;
        assert_eq!(ui.side_position(), 1.0);
        ui.arm(Some(false));
        assert_eq!(ui.side_position(), 0.0);
        // Una superficie mueve el crossfader.
        ui.arm(None);
        assert!(ui.surface_fader(64) && ui.xfade == 64 && !ui.has_detail());
    }

    #[test]
    fn the_machine_keeps_its_instrument_knobs_and_channel_in_the_project() {
        let info = PluginInfo { format: Format::Vst2, path: "/no/Synth.vst".into(), uid: "42".into(), name: "Synth".into(), vendor: "ACME".into(), instrument: true };
        let (_rt, mut ui) = crate::new(Some(info));
        ui.knobs = vec![Knob { param: 3, name: "Cutoff".into(), sides: [Some(0.25), None], base: 0.5 }, Knob { param: 9, name: "Reso".into(), ..Knob::default() }];
        ui.xfade = 90;
        (ui.channel, ui.preset) = (5, "bajo".into());
        ui.set_midi_muted(true);
        assert!(!ui.save(&std::env::temp_dir()).contains_key("tuning"), "sin elegir nada no se escribe");
        ui.set_follow(Follow::Bend(12));
        let dir = std::env::temp_dir();
        let table = ui.save(&dir);
        let (_rt2, mut other) = crate::new(None);
        assert_eq!(other.title(), None);
        other.load(&table, &dir).unwrap();
        assert_eq!(other.title().as_deref(), Some("Synth"));
        assert_eq!((other.knobs.clone(), other.channel, other.preset.as_str(), other.midi_muted()), (ui.knobs.clone(), 5, "bajo", Some(true)));
        assert_eq!((other.xfade, other.follow()), (90, Some(Follow::Bend(12))));
        assert_eq!(["note", "", "bend 0", "otra"].map(follow_from), [Follow::Note, Follow::Off, Follow::Off, Follow::Off]);
        // Sin audio no cargó nada, y lo dibuja igual.
        let mut c = Canvas::new(600, 400);
        let host = HostView { playing: false, tempo: 120.0, beat: 0.0 };
        assert!(other.draw_tile(&mut c, Rect { x: 10, y: 10, w: 472, h: 235 }, &host, &TileIo::default()));
        assert_eq!(other.hits.iter().filter(|(_, h)| matches!(h, Hit::Knob(_))).count(), 2);
        // El canal MIDI se elige de su desplegable.
        let body = Rect { x: 10, y: 10, w: 472, h: 235 };
        let mut click = |ui: &mut VstUi, want: Hit| {
            ui.draw_tile(&mut c, body, &host, &TileIo::default());
            let z = ui.hits.iter().rev().find(|(_, h)| *h == want).expect("está a la vista").0;
            ui.tile_mouse(body, MouseEvent { x: z.x + 2, y: z.y + 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        click(&mut other, Hit::Channel);
        click(&mut other, Hit::ChannelPick(11));
        assert_eq!((other.channel, other.menu), (11, None));
        // Y de dónde recibe, del otro: marcar una fuente se lo pide al host y la lista sigue abierta.
        other.midi_sources(&[("teletrack".to_string(), false), ("Scarlett".to_string(), true)]);
        click(&mut other, Hit::Source);
        assert_eq!(other.midi_request(), Some(MidiReq::Open));
        click(&mut other, Hit::SourcePick(0));
        assert_eq!(other.midi_request(), Some(MidiReq::Toggle("teletrack".to_string())));
        assert_eq!(other.menu, Some(Menu::Source));
    }
}
