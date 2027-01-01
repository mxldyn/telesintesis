//! MIDI de las máquinas y del transporte:
//!
//! - lo que el motor tiene que saber de rutas, relojes y del clock que sigue
//!   el transporte, sacado del setup del proyecto y de la configuración
//!   (`sync_*`);
//! - el botón EXT de la barra de arriba (el transporte sigue al clock que
//!   entra por MIDI CLOCK IN);
//! - el menú que se abre desde el botón MIDI de una máquina: de qué máquinas y
//!   puertos recibe, a cuáles manda (los mismos cables de la patchera) y de
//!   dónde toma el tiempo (su propio tempo, el
//!   composer o el clock de un puerto).

use crate::App;
use crate::home::{Rect, text, text_c, text_r, text_w};
use crate::save::{focus_ring, glass, mark, sheet};
use crate::setup::{COMPOSER, INTERNAL, Route, Setup};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use tele_engine::clock::ClockSource;
use tele_engine::{EngineCmd, MACHINE_SLOTS, MAX_NODES, TEMPO_RANGE};
use tele_gfx::skin::{self, tok};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::i18n::t;

/// Rutas que el motor tiene prendidas, como se le mandaron.
pub(crate) type RouteMatrix = [[bool; MAX_NODES]; MAX_NODES];

/// Dónde va el botón EXT de la barra: a la derecha de MIDI IN│OUT (`m` es
/// donde empieza el transporte).
pub(crate) fn ext_zone(m: i32) -> Rect {
    let leds = 168 + 38 + (text_w("IN") + 9) + (text_w("OUT") + 9);
    Rect { x: m + leds + 8, y: 4, w: text_w("EXT") + 10, h: 16 }
}

/// Cómo se muestra un puerto en las listas: el de la red local, con cuántas
/// computadoras hay conectadas por él.
pub(crate) fn port_label(name: &str) -> String {
    if name == tele_engine::net::PORT { format!("{name} · {}", tele_engine::net::peers()) } else { name.to_string() }
}

/// Si la externa recibe (`input`) o manda por el puerto `port`.
fn uses(e: &crate::setup::External, port: &str, input: bool) -> bool {
    (if input { &e.midi_in } else { &e.midi_out }).as_deref() == Some(port)
}

/// Los cables que una máquina tiene o puede tener con las otras, los que
/// entran y los que salen. Los de un THRU y el del clock, que se tienden en la
/// patchera, están si están puestos.
fn wires(setup: &Setup, machines: &[&str], id: &str) -> [Vec<Route>; 2] {
    let route = |from: &str, to: &str| Route { from: from.into(), to: to.into() };
    let others = || machines.iter().filter(|m| **m != id);
    let mut ins: Vec<Route> = others().map(|m| route(m, id)).collect();
    let mut outs: Vec<Route> = others().map(|m| route(id, m)).collect();
    let loose = |from: &str| from == crate::setup::CLOCK || crate::setup::thru_of(from).is_some();
    ins.extend(setup.routes.iter().filter(|r| r.to == id && loose(&r.from)).cloned());
    outs.extend(setup.routes.iter().filter(|r| crate::setup::thru_of(&r.from) == Some(id)).cloned());
    [ins, outs]
}

/// Cómo se lee un cable del lado que le toca.
fn wire_label(route: &Route, input: bool) -> String {
    match (crate::setup::thru_of(&route.from), input) {
        (Some(machine), true) => format!("{machine} · thru"),
        (Some(_), false) => format!("thru · {}", route.to),
        (None, true) => route.from.clone(),
        (None, false) => route.to.clone(),
    }
}

/// Una fila del menú MIDI de una máquina.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    /// Un cable que no es de un puerto: el `i` de `MidiMenu::wires`, de los que
    /// entran (`true`) o de los que salen.
    Wire(bool, usize),
    /// Recibir del puerto de entrada `i` (de `MidiMenu::ins`).
    In(usize),
    /// Mandar al puerto de salida `i`.
    Out(usize),
    /// Tiempo propio.
    Internal,
    /// Seguir al composer.
    Composer,
    /// Seguir al clock del puerto de entrada `i`.
    Port(usize),
    /// El tempo propio.
    Tempo,
}

/// El menú MIDI de una máquina, abierto.
pub(crate) struct MidiMenu {
    /// La máquina (su número entre `App::machines`).
    machine: usize,
    /// Puertos que se ofrecen: los conectados y, atrás, los que la máquina
    /// usa y no están.
    ins: Vec<String>,
    outs: Vec<String>,
    /// Los cables con las otras máquinas, puestos o no: los que entran y los
    /// que salen.
    wires: [Vec<Route>; 2],
    /// Cuántos de cada lista están conectados.
    live: [usize; 2],
    /// La fila con el foco (entre las que se pueden elegir).
    cursor: usize,
    /// Lo último que salió mal.
    notice: String,
}

const MENU_W: i32 = 400;
const ROW_H: i32 = 18;

/// Dónde cae cada cosa del menú.
struct Zones {
    r: Rect,
    /// Títulos de las partes: y y clave del texto.
    labels: Vec<(i32, &'static str)>,
    rows: Vec<(Row, Rect)>,
    /// Los botones − y + del tempo.
    minus: Rect,
    plus: Rect,
    /// Renglón de «no hay puertos» bajo un título, si hace falta.
    empty: Vec<i32>,
    notice_y: i32,
}

/// El THRU de una máquina repite lo que le llega: lo que entra a la del lugar
/// `machine` va también al destino `dst` de cada cable de `thru` (y de ahí,
/// si es otra máquina con su THRU enchufado, sigue). Nada vuelve a la
/// máquina de la que salió.
pub(crate) fn thru_routes(want: &mut RouteMatrix, thru: &[(usize, usize)], machines: usize) {
    let mut changed = true;
    while changed {
        changed = false;
        for &(machine, dst) in thru {
            for row in want.iter_mut().enumerate().filter(|(src, _)| !(*src < machines && *src == dst)).map(|(_, row)| row) {
                if row[machine] && !row[dst] {
                    row[dst] = true;
                    changed = true;
                }
            }
        }
    }
}

impl App {
    // ---------- lo que sabe el motor ----------

    /// Abre los puertos que usan las externas de `setup` (si no lo estaban).
    pub(crate) fn open_ports_for(&mut self, setup: &Setup) {
        for e in &setup.external {
            if let Some(port) = &e.midi_in {
                self.ports.in_slot(&mut self.engine, port);
            }
            if let Some(port) = &e.midi_out {
                self.ports.out_slot(port);
            }
        }
    }

    /// Deja prendidas en el motor las rutas del proyecto y las del clock de
    /// la configuración, y apagadas todas las demás.
    pub(crate) fn sync_routes(&mut self) {
        let layout = self.engine.layout;
        let mut want: RouteMatrix = [[false; MAX_NODES]; MAX_NODES];
        for r in &self.setup.routes {
            if let Some((s, d)) = self.names.route_index(r) {
                want[s][d] = true;
            }
        }
        for port in self.config.midi.clock_out.clone() {
            if let Some(k) = self.ports.out_slot(&port) {
                want[layout.clock_src()][layout.ext_out_dst(k)] = true;
            }
        }
        thru_routes(&mut want, &self.thru_cables(), layout.machines);
        let mut connected = [false; MACHINE_SLOTS];
        for (src, row) in want.iter().enumerate() {
            for (dst, &on) in row.iter().enumerate() {
                if self.routes_sent[src][dst] != on {
                    self.engine.send(EngineCmd::Route { src, dst, on });
                    self.routes_sent[src][dst] = on;
                    // Una máquina que recién sale a un puerto externo.
                    if on && src < layout.machines && dst >= layout.machines {
                        connected[src.min(MACHINE_SLOTS - 1)] = true;
                    }
                }
            }
        }
        // Después de la ruta: el motor la aplica antes de que la máquina mande.
        for (slot, _) in connected.iter().enumerate().filter(|(_, c)| **c) {
            if let Some(i) = self.instances.iter().position(|m| m.slot == slot) {
                self.machines[i].midi_connected();
            }
        }
    }

    /// Los cables que salen del THRU de una máquina: el lugar de la máquina
    /// y el destino del motor al que van.
    fn thru_cables(&self) -> Vec<(usize, usize)> {
        let mut cables = Vec::new();
        for r in &self.setup.routes {
            let Some(machine) = crate::setup::thru_of(&r.from) else { continue };
            let Some(slot) = self.instances.iter().find(|i| i.id == machine).map(|i| i.slot) else { continue };
            let to = crate::setup::Route { from: machine.to_string(), to: r.to.clone() };
            if let Some((_, dst)) = self.names.route_index(&to) {
                cables.push((slot, dst));
            }
        }
        cables
    }

    /// Apaga en el motor todas las rutas (antes de cambiar las máquinas).
    pub(crate) fn clear_routes(&mut self) {
        for (src, row) in self.routes_sent.iter_mut().enumerate() {
            for (dst, on) in row.iter_mut().enumerate() {
                if std::mem::take(on) {
                    self.engine.send(EngineCmd::Route { src, dst, on: false });
                }
            }
        }
    }

    /// El reloj de cada lugar del motor: el de la máquina que lo ocupa (los
    /// vacíos siguen al composer).
    pub(crate) fn sync_clocks(&mut self) {
        let tempo = self.host_view().tempo;
        for slot in 0..MACHINE_SLOTS {
            let id = self.instances.iter().find(|i| i.slot == slot).map(|i| i.id.clone());
            let clock = id.map(|id| self.setup.clock_of(&id)).unwrap_or_default();
            let source = match clock.source.as_str() {
                COMPOSER => ClockSource::Host,
                INTERNAL => ClockSource::Internal,
                port => self.ports.in_slot(&mut self.engine, port).map_or(ClockSource::Host, |k| ClockSource::Port(k as u8)),
            };
            self.engine.send(EngineCmd::MachineClock { slot, source, tempo: clock.tempo.unwrap_or(tempo) });
        }
    }

    /// Si el transporte sigue al clock de MIDI CLOCK IN. Devuelve qué falta,
    /// si se pidió seguirlo y no se puede.
    pub(crate) fn sync_master(&mut self) -> Option<String> {
        let midi = self.config.midi.clone();
        let port = midi.clock_in.as_deref().filter(|_| midi.sync);
        let slot = port.and_then(|p| self.ports.in_slot(&mut self.engine, p));
        self.engine.send(EngineCmd::Sync(slot.map(|k| k as u8)));
        self.sync_link();
        match (midi.sync, port, slot) {
            (true, None, _) => Some(t("midi.sync_pick").to_string()),
            (true, Some(p), None) => Some(format!("{p}: {}", t("config.not_connected"))),
            _ => None,
        }
    }

    /// Entra a (o sale de) la sesión de Ableton Link de la red, según la
    /// configuración. La conexión se crea la primera vez que se la pide.
    fn sync_link(&mut self) {
        let on = self.config.midi.link && !self.config.midi.sync;
        if on && self.link.is_none() {
            let link = tele_link::Link::new(self.host_view().tempo);
            self.engine.set_session(link.session());
            self.link = Some(link);
        }
        let Some(link) = &self.link else { return };
        if link.enabled() != on {
            link.enable(on);
            self.engine.send(EngineCmd::Link(on));
        }
    }

    /// El botón EXT: el transporte sigue (o deja de seguir) al clock que
    /// entra. Sin puerto elegido, abre la configuración en esa parte. Con
    /// LINK prendido, lo apaga.
    pub(crate) fn toggle_sync(&mut self) {
        let midi = &mut self.config.midi;
        (midi.sync, midi.link) = (!midi.sync && !midi.link, false);
        let saved = self.save_config().err().map(|e| format!("{}: {e}", t("save.error")));
        let note = self.sync_master();
        if self.config.midi.sync && self.config.midi.clock_in.is_none() {
            self.open_config();
            self.config_focus_clock_in();
        }
        if let Some(note) = saved.or(note) {
            self.toast = Some((std::time::Instant::now(), note));
        }
    }

    /// Play / stop, como la barra espaciadora. Siguiendo un clock de afuera
    /// no se puede: avisa.
    pub(crate) fn toggle_play(&mut self) {
        if self.config.midi.sync {
            self.toast = Some((std::time::Instant::now(), t("midi.sync_on").to_string()));
            return;
        }
        let playing = self.host_view().playing;
        self.engine.send(if playing { EngineCmd::Stop } else { EngineCmd::Play });
    }

    pub(crate) fn draw_ext_button(&self, c: &mut Canvas, m: i32) {
        let z = ext_zone(m);
        let link = self.config.midi.link && !self.config.midi.sync;
        let on = self.config.midi.sync || link;
        // Siguiendo, el punto late con el clock que llega; en LINK, queda
        // encendido cuando hay alguien más en la sesión.
        let pulse = if link { self.engine.status().peers() > 0 } else { on && self.midi_leds_clock.lit(self.engine.status().clock_in(), std::time::Instant::now()) };
        let dy = skin::key(c, Rect { x: z.x - 2, y: z.y - 2, w: z.w + 4, h: z.h + 4 }, on);
        text(c, z.x + 5, z.y - 1 + dy, if link { "lnk" } else { "ext" }, if pulse { tok::ink() } else if on { tok::go() } else { tok::label_dim() });
    }

    // ---------- las máquinas que eligen ellas de dónde reciben ----------

    /// En cada cuadro: a las máquinas que muestran sus fuentes de MIDI (la
    /// VST) se les dice cuáles hay y de cuáles reciben, y se hace lo que pidan.
    pub(crate) fn midi_sources_tick(&mut self) {
        for i in 0..self.machines.len() {
            if !self.machines[i].wants_midi_sources() {
                continue;
            }
            let id = self.instances[i].id.clone();
            match self.machines[i].midi_request() {
                Some(tele_ui::MidiReq::Open) => self.midi_ports_seen = tele_engine::midi::input_names(),
                Some(tele_ui::MidiReq::Toggle(name)) => {
                    // Una máquina, una externa o un puerto todavía sin usar.
                    let known = self.instances.iter().any(|m| m.id == name) || self.setup.external.iter().any(|e| e.name == name && e.midi_in.is_some());
                    let from = if known { name } else { self.setup.external_for(&name, true) };
                    let route = Route { from, to: id.clone() };
                    if self.setup.routes.contains(&route) {
                        self.setup.routes.retain(|r| *r != route);
                    } else {
                        self.setup.routes.push(route);
                    }
                    self.refresh_names();
                    self.sync_routes();
                }
                None => {}
            }
            let routed = |from: &str| self.setup.routes.iter().any(|r| r.from == from && r.to == id);
            let mut sources: Vec<(String, bool)> = self.instances.iter().filter(|m| m.id != id).map(|m| (m.id.clone(), routed(&m.id))).collect();
            sources.extend(self.setup.external.iter().filter(|e| e.midi_in.is_some()).map(|e| (e.name.clone(), routed(&e.name))));
            let fresh: Vec<&String> = self.midi_ports_seen.iter().filter(|p| !self.setup.external.iter().any(|e| e.midi_in.as_ref() == Some(*p))).collect();
            sources.extend(fresh.into_iter().map(|p| (p.clone(), false)));
            self.machines[i].midi_sources(&sources);
        }
    }

    // ---------- el menú de una máquina ----------

    /// Abre (o cierra, si ya estaba) el menú MIDI de la máquina `machine`.
    pub(crate) fn toggle_midi_menu(&mut self, machine: usize) {
        if self.midi_menu.take().is_some() || machine >= self.machines.len() {
            return;
        }
        let mut menu = MidiMenu { machine, ins: Vec::new(), outs: Vec::new(), wires: Default::default(), live: [0; 2], cursor: 0, notice: String::new() };
        self.refresh_menu(&mut menu);
        self.midi_menu = Some(menu);
    }

    fn refresh_menu(&self, menu: &mut MidiMenu) {
        let id = self.instances[menu.machine].id.clone();
        let mut ins = tele_engine::midi::input_names();
        let mut outs = tele_engine::midi::output_names();
        menu.live = [ins.len(), outs.len()];
        // Lo que usa y no está, atrás.
        for e in &self.setup.external {
            let listens = self.setup.routes.iter().any(|r| r.from == e.name && r.to == id);
            let speaks = self.setup.routes.iter().any(|r| r.from == id && r.to == e.name);
            if let Some(p) = e.midi_in.as_ref().filter(|p| listens && !ins.contains(p)) {
                ins.push(p.clone());
            }
            if let Some(p) = e.midi_out.as_ref().filter(|p| speaks && !outs.contains(p)) {
                outs.push(p.clone());
            }
        }
        let source = self.setup.clock_of(&id).source;
        if source != COMPOSER && source != INTERNAL && !ins.contains(&source) {
            ins.push(source);
        }
        (menu.ins, menu.outs) = (ins, outs);
        let machines: Vec<&str> = self.instances.iter().map(|m| m.id.as_str()).collect();
        menu.wires = wires(&self.setup, &machines, &id);
    }

    fn menu_rows(&self, menu: &MidiMenu) -> Vec<Row> {
        let id = &self.instances[menu.machine].id;
        let mut rows: Vec<Row> = (0..menu.wires[0].len()).map(|i| Row::Wire(true, i)).collect();
        rows.extend((0..menu.ins.len()).map(Row::In));
        rows.extend((0..menu.wires[1].len()).map(|i| Row::Wire(false, i)));
        rows.extend((0..menu.outs.len()).map(Row::Out));
        rows.extend([Row::Internal, Row::Composer]);
        rows.extend((0..menu.ins.len()).map(Row::Port));
        if self.setup.clock_of(id).source == INTERNAL {
            rows.push(Row::Tempo);
        }
        rows
    }

    /// Si una fila está marcada.
    fn row_on(&self, menu: &MidiMenu, row: Row) -> bool {
        let id = &self.instances[menu.machine].id;
        let source = self.setup.clock_of(id).source;
        let routed = |port: &str, input: bool| {
            self.setup.external.iter().filter(|e| uses(e, port, input)).any(|e| {
                self.setup.routes.iter().any(|r| if input { r.from == e.name && r.to == *id } else { r.from == *id && r.to == e.name })
            })
        };
        match row {
            Row::Wire(input, i) => self.setup.routes.contains(&menu.wires[!input as usize][i]),
            Row::In(i) => routed(&menu.ins[i], true),
            Row::Out(i) => routed(&menu.outs[i], false),
            Row::Internal => source == INTERNAL,
            Row::Composer => source == COMPOSER,
            Row::Port(i) => source == menu.ins[i],
            Row::Tempo => false,
        }
    }

    fn menu_zones(&self, menu: &MidiMenu, chip: Rect, w: i32) -> Zones {
        let rows = self.menu_rows(menu);
        let x = (chip.x + chip.w - MENU_W).clamp(8, (w - 8 - MENU_W).max(8));
        let mut y = chip.y + chip.h + 5 + 30;
        let (mut labels, mut placed, mut empty) = (Vec::new(), Vec::new(), Vec::new());
        let mut part = |key: &'static str, kind: fn(&Row) -> bool, y: &mut i32, placed: &mut Vec<(Row, Rect)>| {
            labels.push((*y, key));
            *y += 20;
            let mine: Vec<Row> = rows.iter().copied().filter(kind).collect();
            if mine.is_empty() {
                empty.push(*y);
                *y += ROW_H;
            }
            for row in mine {
                placed.push((row, Rect { x: x + 8, y: *y, w: MENU_W - 16, h: ROW_H }));
                *y += ROW_H;
            }
            *y += 10;
        };
        part("midi.in", |r| matches!(r, Row::Wire(true, _) | Row::In(_)), &mut y, &mut placed);
        part("midi.out", |r| matches!(r, Row::Wire(false, _) | Row::Out(_)), &mut y, &mut placed);
        part("midi.source", |r| matches!(r, Row::Internal | Row::Composer | Row::Port(_) | Row::Tempo), &mut y, &mut placed);
        let tempo = placed.iter().find(|(r, _)| *r == Row::Tempo).map(|(_, b)| *b).unwrap_or_default();
        let minus = Rect { x: tempo.x + 120, y: tempo.y, w: 20, h: ROW_H - 1 };
        let plus = Rect { x: minus.x + 110, y: tempo.y, w: 20, h: ROW_H - 1 };
        let notice_y = y;
        let top = chip.y + chip.h + 5;
        Zones { r: Rect { x, y: top, w: MENU_W, h: notice_y + 40 - top }, labels, rows: placed, minus, plus, empty, notice_y }
    }

    /// Marca, desmarca o elige una fila.
    fn menu_choose(&mut self, menu: &mut MidiMenu, row: Row) {
        let id = self.instances[menu.machine].id.clone();
        menu.notice.clear();
        let mut clock = self.setup.clock_of(&id);
        match row {
            Row::Wire(input, i) => {
                let wire = menu.wires[!input as usize][i].clone();
                if self.setup.routes.contains(&wire) {
                    self.setup.routes.retain(|r| *r != wire);
                } else {
                    self.setup.routes.push(wire);
                }
                self.sync_routes();
            }
            Row::In(i) | Row::Out(i) => {
                let input = matches!(row, Row::In(_));
                let port = if input { menu.ins[i].clone() } else { menu.outs[i].clone() };
                if self.row_on(menu, row) {
                    let names: Vec<String> = self.setup.external.iter().filter(|e| uses(e, &port, input)).map(|e| e.name.clone()).collect();
                    self.setup.routes.retain(|r| !(if input { names.contains(&r.from) && r.to == id } else { r.from == id && names.contains(&r.to) }));
                } else {
                    let ext = self.setup.external_for(&port, input);
                    let route = if input { Route { from: ext, to: id.clone() } } else { Route { from: id.clone(), to: ext } };
                    if !self.setup.routes.contains(&route) {
                        self.setup.routes.push(route.clone());
                    }
                    self.refresh_names();
                    if self.names.route_index(&route).is_none() {
                        menu.notice = format!("{port}: {}", if self.ports.ins.len().max(self.ports.outs.len()) >= tele_engine::MIDI_PORTS { t("midi.full") } else { t("config.not_connected") });
                    }
                }
                self.refresh_names();
                self.sync_routes();
            }
            Row::Internal | Row::Composer | Row::Port(_) => {
                clock.source = match row {
                    Row::Internal => INTERNAL.to_string(),
                    Row::Composer => COMPOSER.to_string(),
                    Row::Port(i) => menu.ins[i].clone(),
                    _ => unreachable!(),
                };
                // El tempo propio arranca en el del composer.
                if clock.source == INTERNAL && clock.tempo.is_none() {
                    clock.tempo = Some((self.host_view().tempo * 10.0).round() / 10.0);
                }
                if let Row::Port(i) = row
                    && self.ports.in_slot(&mut self.engine, &menu.ins[i]).is_none()
                {
                    menu.notice = format!("{}: {}", menu.ins[i], t("config.not_connected"));
                }
                self.setup.set_clock(&id, clock);
                self.sync_clocks();
            }
            Row::Tempo => {}
        }
    }

    /// Mueve el tempo propio de la máquina del menú.
    fn menu_tempo(&mut self, menu: &MidiMenu, delta: f64) {
        let id = self.instances[menu.machine].id.clone();
        let mut clock = self.setup.clock_of(&id);
        let now = clock.tempo.unwrap_or(self.host_view().tempo);
        clock.tempo = Some((((now + delta) * 10.0).round() / 10.0).clamp(TEMPO_RANGE.0, TEMPO_RANGE.1));
        self.setup.set_clock(&id, clock);
        self.sync_clocks();
    }

    pub(crate) fn midi_menu_key(&mut self, key: KeyEvent) {
        let Some(mut menu) = self.midi_menu.take() else { return };
        if menu.machine >= self.machines.len() {
            return;
        }
        let rows = self.menu_rows(&menu);
        menu.cursor = menu.cursor.min(rows.len().saturating_sub(1));
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let step = if shift { 0.1 } else { 1.0 };
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Up => menu.cursor = menu.cursor.saturating_sub(1),
            KeyCode::Down => menu.cursor = (menu.cursor + 1).min(rows.len().saturating_sub(1)),
            KeyCode::Left | KeyCode::Char('-') if rows.get(menu.cursor) == Some(&Row::Tempo) => self.menu_tempo(&menu, -step),
            KeyCode::Right | KeyCode::Char('+' | '=') if rows.get(menu.cursor) == Some(&Row::Tempo) => self.menu_tempo(&menu, step),
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(&row) = rows.get(menu.cursor) {
                    self.menu_choose(&mut menu, row);
                }
            }
            _ => {}
        }
        self.midi_menu = Some(menu);
    }

    pub(crate) fn midi_menu_mouse(&mut self, e: MouseEvent, w: i32) {
        let Some(mut menu) = self.midi_menu.take() else { return };
        let Some(chip) = self.machines.get(menu.machine).and_then(|m| m.midi_chip()) else { return };
        let z = self.menu_zones(&menu, chip, w);
        let on = |r: Rect| r.contains(e.x, e.y);
        let hit = z.rows.iter().position(|(_, b)| on(*b));
        match e.kind {
            // Otro clic en el botón, o afuera, lo cierra.
            MouseKind::Down if !on(z.r) => return,
            MouseKind::Down if on(z.minus) => self.menu_tempo(&menu, if e.command { -0.1 } else { -1.0 }),
            MouseKind::Down if on(z.plus) => self.menu_tempo(&menu, if e.command { 0.1 } else { 1.0 }),
            MouseKind::Down => {
                if let Some(i) = hit {
                    menu.cursor = i;
                    let row = z.rows[i].0;
                    if row != Row::Tempo {
                        self.menu_choose(&mut menu, row);
                    }
                }
            }
            MouseKind::Wheel(lines) if hit.is_some_and(|i| z.rows[i].0 == Row::Tempo) => {
                let step = if e.command { 0.1 } else { 1.0 };
                self.menu_tempo(&menu, if tele_gfx::turn(lines) > 0.0 { step } else { -step });
            }
            _ => {}
        }
        self.midi_menu = Some(menu);
    }

    /// Lo que el host dibuja sobre la pantalla de una máquina: su tecla MIDI
    /// (apretada con el menú abierto), cómo anda su reloj si no sigue al
    /// composer, y el menú.
    pub(crate) fn draw_machine_midi(&self, c: &mut Canvas) {
        let Some(m) = self.machines.get(self.focus) else { return };
        let Some(chip) = m.midi_chip() else { return };
        let id = &self.instances[self.focus].id;
        let clock = self.setup.clock_of(id);
        let badge = match clock.source.as_str() {
            COMPOSER => None,
            INTERNAL => Some(format!("int {:.1} bpm", clock.tempo.unwrap_or(self.host_view().tempo))),
            port => Some(format!("ext {}", port.chars().take(18).collect::<String>())),
        };
        // Sin vidrio: va sobre la barra de la máquina, que no le deja lugar.
        if let Some(badge) = badge {
            c.text(chip.x - 10 - text_w(&badge), chip.y, &badge, tok::lit());
        }
        let Some(menu) = self.midi_menu.as_ref().filter(|menu| menu.machine == self.focus) else { return };
        skin::chip_label(c, chip, "midi", true, tok::lit());
        focus_ring(c, chip);
        let z = self.menu_zones(menu, chip, c.w as i32);
        let r = z.r;
        sheet(c, r, &format!("midi · {id}"));
        text_r(c, r.x + r.w - 10, r.y + 4, t("config.close"), tok::label_dim());
        for (y, key) in &z.labels {
            text(c, r.x + 12, *y, t(key), tok::label_dim());
        }
        // Cada parte, en su visor: las filas seguidas van en el mismo vidrio.
        // El tempo propio queda afuera, en la cara, con sus teclas.
        let listed: Vec<Rect> = z.rows.iter().filter(|(row, _)| *row != Row::Tempo).map(|(_, b)| *b).collect();
        let mut from = 0;
        for i in 0..listed.len() {
            if i + 1 == listed.len() || listed[i + 1].y != listed[i].y + ROW_H {
                let (first, last) = (listed[from], listed[i]);
                skin::screen(c, Rect { x: first.x - 1, y: first.y - 1, w: first.w + 2, h: last.y + last.h - first.y + 1 });
                from = i + 1;
            }
        }
        for y in &z.empty {
            skin::screen(c, Rect { x: r.x + 7, y: *y - 1, w: MENU_W - 14, h: ROW_H + 1 });
            text(c, r.x + 18, *y, t("config.no_ports"), glass(0.35));
        }
        let tempo = clock.tempo.unwrap_or(self.host_view().tempo);
        for (i, (row, b)) in z.rows.iter().enumerate() {
            let cursor = i == menu.cursor;
            if *row == Row::Tempo {
                // El tempo propio: la leyenda, las teclas − y + y, entre las
                // dos, el valor en su visor (con el contorno si tiene el foco).
                text(c, b.x + 26, b.y, t("midi.tempo"), if cursor { tok::ink() } else { tok::label() });
                for (btn, sign) in [(z.minus, "−"), (z.plus, "+")] {
                    let dy = skin::chip(c, btn, false);
                    text_c(c, btn.cx(), btn.y + dy, sign, tok::label());
                }
                let value = Rect { x: z.minus.x + z.minus.w + 4, y: b.y + 1, w: z.plus.x - z.minus.x - z.minus.w - 8, h: ROW_H - 2 };
                skin::screen(c, value);
                if cursor {
                    focus_ring(c, value);
                }
                let shown = format!("{tempo:.1} bpm");
                c.text(value.cx() - text_w(&shown) / 2, b.y, &shown, tok::lit());
                continue;
            }
            let ink = skin::row(c, Rect { h: b.h - 1, ..*b }, cursor);
            let chosen = self.row_on(menu, *row);
            // De a varios (IN, OUT): casillas; de a uno (el clock): redondeles.
            mark(c, b.x + 8, b.y, chosen, matches!(row, Row::Wire(..) | Row::In(_) | Row::Out(_)));
            let missing = |i: usize, live: usize| (i >= live).then(|| t("config.not_connected"));
            let (label, note) = match row {
                Row::Wire(input, i) => (wire_label(&menu.wires[!*input as usize][*i], *input), None),
                Row::In(i) => (port_label(&menu.ins[*i]), missing(*i, menu.live[0])),
                Row::Out(i) => (port_label(&menu.outs[*i]), missing(*i, menu.live[1])),
                Row::Internal => ("int".to_string(), None),
                Row::Composer => ("ext · composer".to_string(), None),
                Row::Port(i) => (format!("ext · {}", port_label(&menu.ins[*i])), missing(*i, menu.live[0])),
                Row::Tempo => (String::new(), None),
            };
            let room = (b.w - 40 - note.map_or(0, |n| text_w(n) + 12)) / 8;
            let shown: String = if label.chars().count() > room.max(1) as usize { format!("{}…", label.chars().take(room.max(2) as usize - 1).collect::<String>()) } else { label };
            text(c, b.x + 26, b.y, &shown, if chosen { tok::lit() } else { ink });
            if let Some(note) = note {
                text_r(c, b.x + b.w - 6, b.y, note, glass(0.4));
            }
        }
        if !menu.notice.is_empty() {
            text(c, r.x + 12, z.notice_y, &menu.notice, tok::alert());
        }
        text(c, r.x + 12, z.notice_y + 18, t("midi.hint"), tok::label_dim());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_lists_every_cable_of_the_patch_bay_with_other_machines() {
        let route = |from: &str, to: &str| Route { from: from.into(), to: to.into() };
        let mut setup = Setup::default_for(&[], &[], &[]);
        setup.routes = vec![route("teletrack", "telefemme"), route("teletrack:thru", "Scarlett"), route("clock", "telefemme"), route("Scarlett", "telefemme")];
        let machines = ["teletrack", "vst", "telefemme"];
        let read = |id: &str| wires(&setup, &machines, id).map(|w| w.into_iter().map(|r| (r.from.clone(), r.to.clone(), setup.routes.contains(&r))).collect::<Vec<_>>());
        let row = |from: &str, to: &str, on: bool| (from.to_string(), to.to_string(), on);
        let [ins, outs] = read("telefemme");
        // El puerto no está acá: va con los puertos.
        assert_eq!(ins, [row("teletrack", "telefemme", true), row("vst", "telefemme", false), row("clock", "telefemme", true)]);
        assert_eq!(outs, [row("telefemme", "teletrack", false), row("telefemme", "vst", false)]);
        let [ins, outs] = read("teletrack");
        assert_eq!(ins, [row("vst", "teletrack", false), row("telefemme", "teletrack", false)]);
        assert_eq!(outs, [row("teletrack", "vst", false), row("teletrack", "telefemme", true), row("teletrack:thru", "Scarlett", true)]);
        assert_eq!((wire_label(&route("teletrack:thru", "vst"), true), wire_label(&route("teletrack:thru", "vst"), false)), ("teletrack · thru".into(), "thru · vst".into()));
    }

    #[test]
    fn a_thru_repeats_what_reaches_its_machine_and_never_sends_a_machine_back_to_itself() {
        // Tres máquinas (0, 1, 2); el clock es la fuente 3, una externa la 4
        // y, como destino, la 3.
        let mut want: RouteMatrix = [[false; MAX_NODES]; MAX_NODES];
        want[4][0] = true; // externa → máquina 0
        want[1][0] = true; // máquina 1 → máquina 0
        // THRU de la 0 a la 1, y THRU de la 1 a la externa.
        thru_routes(&mut want, &[(0, 1), (1, 3)], 3);
        assert!(want[4][1], "lo de la externa sigue a la máquina 1");
        assert!(want[4][3], "y de ahí, por su THRU, vuelve a salir");
        assert!(!want[1][1], "la máquina 1 no se escucha a sí misma");
        assert!(!want[0][1] && !want[2][1], "el THRU no lleva lo que la máquina toca");
    }
}
