//! Vista PATTERNS: todos los bancos y patterns en una rejilla, la part y la
//! regla de cambio de cada pattern, y la cadena.

use crate::file::{bank_label, pattern_label};
use crate::gui::{audio_tint, play_ink, View, panel};
use crate::model::*;
use crate::ui::TeletrackUi;
use crate::CHAIN_MAX;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tele_gfx::skin::{self, hue, tok};
use tele_gfx::widgets::{Rect, text, text_r, text_w};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::HostView;
use tele_ui::i18n::t;

/// Letras que entran en el nombre de un pattern.
pub(crate) const NAME_MAX: usize = 12;
/// Lo que entra debajo de la letra del banco, en la grilla de patterns.
pub(crate) const BANK_NAME_MAX: usize = 8;

/// La ficha de un pattern: sus filas y lo que mide. Es la misma en el
/// recuadro de PATTERNS y en el menú rápido de la barra de título.
pub(crate) const CFG_ROWS: usize = 8;
pub(crate) const CFG_ROW_H: i32 = 26;
pub(crate) const CFG_W: i32 = 380;
/// Ancho de la columna de los rótulos.
const CFG_LABEL: i32 = 116;
/// Largos que se eligen con un botón (0 = automático).
const LENGTHS: [u16; 5] = [0, 16, 32, 64, 128];
const ROW_NAME: usize = 0;
const ROW_PART: usize = 1;
const ROW_LENGTH: usize = 2;
const ROW_SPEED: usize = 3;
const ROW_SCALE: usize = 4;
const ROW_CHANGE: usize = 5;
const ROW_RETRIG: usize = 6;
const ROW_COLOR: usize = 7;

/// Un control de la ficha de un pattern.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Cfg {
    /// La fila, fuera de sus botones.
    Row(usize),
    Name,
    Part(u8),
    /// Un largo fijo (0 = automático).
    Length(u16),
    /// Un paso más, o uno menos.
    LengthStep(i32),
    Speed(u8),
    PerTrack(bool),
    Change(u8),
    /// RETRIG QUANT: uno más, o uno menos.
    RetrigStep(i32),
    /// El color, entre `tele_ui::PAD_COLORS`.
    Color(u8),
}

impl Cfg {
    pub(crate) fn row(self) -> usize {
        match self {
            Cfg::Row(n) => n,
            Cfg::Name => ROW_NAME,
            Cfg::Part(_) => ROW_PART,
            Cfg::Length(_) | Cfg::LengthStep(_) => ROW_LENGTH,
            Cfg::Speed(_) => ROW_SPEED,
            Cfg::PerTrack(_) => ROW_SCALE,
            Cfg::Change(_) => ROW_CHANGE,
            Cfg::RetrigStep(_) => ROW_RETRIG,
            Cfg::Color(_) => ROW_COLOR,
        }
    }
}

/// Lo que se lee en el visor, apagado: tenue.
fn lit_dim() -> u32 {
    tok::lit_dim()
}

/// Una llave de teclas pegadas, con una trabada (apretada, y su leyenda en
/// ámbar): devuelve la zona de cada una. Las de `dead` llevan la leyenda
/// apagada (no se pueden elegir).
fn switch(c: &mut Canvas, x: i32, y: i32, labels: &[&str], on: Option<usize>, dead: &[usize]) -> Vec<Rect> {
    let mut zones = Vec::with_capacity(labels.len());
    let mut bx = x;
    for (i, label) in labels.iter().enumerate() {
        let r = Rect { x: bx, y, w: text_w(label) + 12, h: 20 };
        let lit = on == Some(i);
        let dy = skin::chip(c, r, lit);
        let ink = if lit {
            audio_tint().0
        } else if dead.contains(&i) {
            tok::off()
        } else {
            tok::label()
        };
        text(c, r.x + 6, r.y + 1 + dy, &label.to_lowercase(), ink);
        zones.push(r);
        // Pegados: comparten el borde.
        bx += r.w - 1;
    }
    zones
}

/// Un número sobre su vidrio, entre las teclas - y +. `lit`: es un valor
/// puesto (si no, va tenue).
fn readout(c: &mut Canvas, r: Rect, value: &str, lit: bool) {
    skin::screen(c, r);
    let x = r.cx() - text_w(value) / 2;
    if lit {
        c.text(x, r.y + 2, value, tok::lit());
    } else {
        text(c, x, r.y + 2, value, lit_dim());
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum PHit {
    Cell(usize),
    Cfg(Cfg),
    /// La llave de la cadena: apagada o encendida.
    Chain(bool),
    /// Encadenar los patterns elegidos y tocarlos desde el primero.
    ChainSelection,
    /// Vaciar la cadena.
    ChainClear,
    AddBank,
    DeleteBank,
    Ot(crate::otview::OtMode),
    /// El fondo del cajón: un clic ahí no pasa a lo que tapa.
    Drawer,
    /// Dejar lo hecho y cerrar el cajón.
    Save,
    /// La letra (y el nombre) de un banco, a la izquierda de su fila.
    Bank(usize),
}

#[derive(Default)]
pub struct PatternsView {
    /// Pattern bajo el cursor (banco × 16 + número).
    pub(crate) cursor: usize,
    /// Primer banco a la vista.
    pub(crate) scroll: usize,
    /// Nombre que se está escribiendo.
    pub(crate) rename: Option<String>,
    /// Nombre de banco que se está escribiendo: el banco y lo tipeado.
    pub(crate) bank_rename: Option<(usize, String)>,
    hits: Vec<(Rect, PHit)>,
    last_click: Option<(Instant, usize)>,
    /// Patterns elegidos juntos (todos de un banco, en orden, con el
    /// cursor entre ellos); con menos de dos, es sólo el del cursor.
    pub(crate) sel: Vec<usize>,
    /// Desde dónde se cuenta un rango con shift+clic.
    anchor: usize,
    /// El cajón con la ficha del pattern está abierto.
    pub(crate) drawer: bool,
    /// El banco que se pidió eliminar: falta pedirlo otra vez.
    doomed: Option<usize>,
    /// Un banco agarrado de su letra: cuál, dónde se lo agarró y, si ya
    /// se movió, sobre qué banco está.
    bank_drag: Option<(usize, i32, Option<usize>)>,
    /// Lo que se acaba de copiar o pegar, para avisarlo en su celda.
    notice: Option<(usize, Notice, Instant)>,
    notice_bank: Option<(usize, Notice, Instant)>,
    /// El banco elegido (un clic en su letra): es lo que se copia.
    pub(crate) bank_sel: Option<usize>,
    /// El banco sobre el que se pidió pegar otro: falta pedirlo otra vez.
    replace: Option<usize>,
    last_bank_click: Option<(Instant, usize)>,
    /// Las filas a la vista: dónde empiezan, su alto, el primer banco y cuántas.
    rows_at: (i32, i32, usize, usize),
}

/// Cómo salió copiar o pegar un pattern.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Notice {
    Copied,
    Pasted,
    /// Pegado, pero sin su part: no había lugar en el banco.
    NoPart,
    /// No se pegó: los samples no entran.
    NoRoom,
    /// Ahí hay algo: se pega si se lo pide otra vez.
    Again,
}

impl Notice {
    /// Lo que dice y de qué color.
    fn look(self) -> (&'static str, u32) {
        let (key, color) = match self {
            Notice::Copied => ("tt.notice.copied", tok::focus()),
            Notice::Pasted => ("tt.notice.pasted", tok::go()),
            Notice::NoPart => ("tt.notice.no_part", hue::sun()),
            Notice::NoRoom => ("tt.notice.no_room", tok::alert()),
            Notice::Again => ("tt.notice.again", hue::sun()),
        };
        (t(key), color)
    }
}

impl PatternsView {
    pub(crate) fn notify(&mut self, id: usize, what: Notice) {
        self.notice = Some((id, what, Instant::now()));
    }

    pub(crate) fn notify_bank(&mut self, bank: usize, what: Notice) {
        self.notice_bank = Some((bank, what, Instant::now()));
    }

    /// Elige un banco entero; el cursor va a su primer pattern.
    pub(crate) fn pick_bank(&mut self, bank: usize) {
        self.bank_sel = Some(bank);
        self.sel.clear();
        (self.cursor, self.anchor) = (bank * PATTERNS, bank * PATTERNS);
    }

    /// Si pegar encima de `bank` ya se pidió recién; si no, queda pedido.
    pub(crate) fn may_replace(&mut self, bank: usize) -> bool {
        if self.replace.take() == Some(bank) {
            return true;
        }
        self.replace = Some(bank);
        false
    }

    /// Se está escribiendo el nombre de un pattern o de un banco.
    pub(crate) fn typing(&self) -> bool {
        self.rename.is_some() || self.bank_rename.is_some()
    }
}

/// Los patterns elegidos, para el título: `B01-B10` si son seguidos, o
/// `B01,B04,B06-10` con los rangos abreviados.
pub(crate) fn selection_label(ids: &[usize]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &id in ids {
        match runs.last_mut() {
            Some(run) if run.1 + 1 == id => run.1 = id,
            _ => runs.push((id, id)),
        }
    }
    if let [(a, b)] = runs[..] {
        return if a == b { pattern_label(a) } else { format!("{}-{}", pattern_label(a), pattern_label(b)) };
    }
    let part = |&(a, b): &(usize, usize)| if a == b { pattern_label(a) } else { format!("{}-{:02}", pattern_label(a), b % PATTERNS + 1) };
    runs.iter().map(part).collect::<Vec<_>>().join(",")
}

impl TeletrackUi {
    /// El color con el que se ve un pattern: el que se le puso, o el de la máquina.
    pub(crate) fn pattern_hue(&self, id: usize) -> u32 {
        match self.song.colors[id] as usize {
            0 => audio_tint().0,
            n => tele_ui::PAD_COLORS[n % tele_ui::PAD_COLORS.len()].1,
        }
    }

    fn chain_add(&mut self, id: usize) {
        let n = self.song.chain.len();
        if n > 0 && self.song.chain[n - 1].0 as usize == id {
            self.song.chain[n - 1].1 = (self.song.chain[n - 1].1 + 1).min(64);
        } else if n < CHAIN_MAX {
            self.song.chain.push((id as u16, 1));
        } else {
            self.message = t("tt.chain_full").into();
            return;
        }
        self.song.chain_on = true;
        self.send_chain();
    }

    /// Los patterns a los que van los cambios de la ficha: los elegidos, o
    /// el del cursor.
    pub(crate) fn pattern_targets(&self) -> Vec<usize> {
        let v = &self.gui.patterns;
        if v.sel.len() > 1 { v.sel.clone() } else { vec![v.cursor] }
    }

    /// Un clic en un pattern de la rejilla: con shift elige el rango desde
    /// el anterior; con ⌘ lo suma o lo saca de los elegidos. Los dos sólo
    /// dentro de un banco: en otro, empieza de nuevo con ese.
    fn pick_pattern(&mut self, id: usize, shift: bool, command: bool) {
        let v = &mut self.gui.patterns;
        let same_bank = |a: usize| a / PATTERNS == id / PATTERNS;
        if shift && same_bank(v.anchor) {
            let (a, b) = (v.anchor.min(id), v.anchor.max(id));
            v.sel = (a..=b).collect();
        } else if command && same_bank(v.cursor) {
            if v.sel.len() < 2 {
                v.sel = vec![v.cursor];
            }
            match v.sel.binary_search(&id) {
                // Sacarlo, salvo que sea el único que queda.
                Ok(i) if v.sel.len() > 1 => {
                    v.sel.remove(i);
                    v.anchor = id;
                    if v.cursor == id {
                        v.cursor = v.sel[i.min(v.sel.len() - 1)];
                    }
                    return;
                }
                Ok(_) => {}
                Err(i) => v.sel.insert(i, id),
            }
            v.anchor = id;
        } else {
            v.sel.clear();
            v.anchor = id;
        }
        v.cursor = id;
    }

    /// Un control de la ficha, en todos los patterns elegidos. Los valores
    /// fijos van iguales a todos; un paso de largo, a cada uno desde el suyo.
    /// El nombre es sólo del pattern del cursor.
    fn cfg_apply_all(&mut self, cfg: Cfg, coarse: bool) {
        let ids = if cfg == Cfg::Name { vec![self.gui.patterns.cursor] } else { self.pattern_targets() };
        for id in ids {
            self.cfg_apply(id, cfg, coarse);
        }
    }

    /// La rueda o las flechas sobre una fila, con varios elegidos: el valor
    /// de al lado del que tiene el del cursor, para todos.
    fn cfg_nudge_all(&mut self, row: usize, delta: i32, coarse: bool) {
        if let Some(cfg) = self.nudged(self.gui.patterns.cursor, row, delta) {
            self.cfg_apply_all(cfg, coarse);
        }
    }

    /// Encadena los patterns elegidos (una vuelta cada uno), enciende la
    /// cadena y la arranca desde el primero: ya, si está detenido, o como
    /// el pattern que sigue, si suena.
    fn chain_selection(&mut self) {
        let ids = self.pattern_targets();
        let chain: Vec<(usize, u8)> = ids.iter().map(|&id| (id, 1)).collect();
        self.set_chain(&chain, true);
        self.select_pattern(ids[0]);
        // Ya están en la cadena (con su número): la ficha vuelve a ser de uno.
        self.gui.patterns.sel.clear();
        (self.gui.patterns.cursor, self.gui.patterns.anchor) = (ids[0], ids[0]);
    }

    fn add_bank(&mut self) {
        if self.song.banks < MAX_BANKS {
            self.song.banks += 1;
            self.gui.patterns.cursor = (self.song.banks - 1) * PATTERNS;
        }
    }

    /// Cambia un banco de lugar: toda su fila (patterns, parts, nombre)
    /// pasa a `to` y los del medio se corren. Las letras no se mueven: son
    /// del lugar. Lo que suena, la cadena y el cursor siguen a su banco.
    pub(crate) fn move_bank(&mut self, from: usize, to: usize) {
        use crate::bank::{moved, shift};
        if from == to || from.max(to) >= self.song.banks {
            return;
        }
        shift(&mut self.song.patterns, PATTERNS, from, to);
        shift(&mut self.song.names, PATTERNS, from, to);
        shift(&mut self.song.colors, PATTERNS, from, to);
        shift(&mut self.song.parts, PARTS, from, to);
        shift(&mut self.song.bank_names, 1, from, to);
        shift(&mut self.fx_ready, PARTS, from, to);
        let place = |id: usize| moved(id / PATTERNS, from, to) * PATTERNS + id % PATTERNS;
        for entry in self.song.chain.iter_mut() {
            entry.0 = place(entry.0 as usize) as u16;
        }
        self.macros = std::mem::take(&mut self.macros).into_iter().map(|(part, m)| (moved(part / PARTS, from, to) * PARTS + part % PARTS, m)).collect();
        self.clip_follows_bank(from, to);
        // El motor hace lo mismo con lo suyo; la ventana no espera a que avise.
        let current = place(self.pattern_index());
        self.shared.pattern.store(current as i32, std::sync::atomic::Ordering::Relaxed);
        self.send(crate::Cmd::MoveBank { from, to });
        self.gui.patterns.sel.clear();
        self.gui.patterns.bank_sel = None;
        self.gui.patterns.cursor = place(self.gui.patterns.cursor);
        self.gui.patterns.anchor = self.gui.patterns.cursor;
        self.message = t("tt.bank.moved").replace("{from}", &bank_label(from)).replace("{to}", &bank_label(to));
    }

    /// El banco de la fila que pasa por `y` (el primero o el último a la
    /// vista, si queda afuera).
    fn bank_at(&self, y: i32) -> usize {
        let (top, each, first, shown) = self.gui.patterns.rows_at;
        first + ((y - top) / each.max(1)).clamp(0, shown.max(1) as i32 - 1) as usize
    }

    /// Elimina el banco del cursor: sus patterns, sus parts y su nombre.
    /// Hay que pedirlo dos veces seguidas. La fila se va y las de abajo
    /// suben un lugar (las letras son del lugar: no se corren); nunca quedan
    /// menos de los 16 bancos de siempre, así que ahí la última queda vacía.
    pub(crate) fn delete_bank(&mut self) {
        let bank = self.gui.patterns.cursor / PATTERNS;
        let label = crate::file::bank_label(bank);
        if self.gui.patterns.doomed != Some(bank) {
            self.gui.patterns.doomed = Some(bank);
            self.message = t("tt.bank.again").replace("{bank}", &label);
            return;
        }
        self.gui.patterns.doomed = None;
        crate::bank::clear(&mut self.song, bank);
        for part in (bank * PARTS..).take(PARTS) {
            self.macros.remove(&part);
        }
        if self.song.chain.iter().any(|&(id, _)| id as usize / PATTERNS == bank) {
            self.song.chain.retain(|&(id, _)| id as usize / PATTERNS != bank);
            self.song.chain_on &= !self.song.chain.is_empty();
            self.send_chain();
        }
        self.sync_bank(bank);
        // La fila se va: el banco vacío pasa al final y los de abajo suben
        // un lugar. Por encima de los 16 de siempre, además se quita.
        let cursor = self.gui.patterns.cursor;
        self.move_bank(bank, self.song.banks - 1);
        if self.song.banks > DEFAULT_BANKS {
            self.song.banks -= 1;
        }
        self.gui.patterns.sel.clear();
        self.gui.patterns.cursor = cursor.min(self.song.banks * PATTERNS - 1);
        self.gui.patterns.anchor = self.gui.patterns.cursor;
        // La ficha era de un pattern del banco que se fue: no pasa al que
        // queda bajo el cursor.
        self.gui.patterns.rename = None;
        self.gui.patterns.drawer = false;
        self.message = t("tt.bank.deleted").replace("{bank}", &label).replace("{cmd}", tele_ui::COMMAND_LABEL);
    }

    /// Lo que dura un pattern en automático: su pista más larga, en pasos a
    /// la velocidad del pattern (como se cuenta el largo cuando es fijo).
    fn auto_length(&self, id: usize) -> i32 {
        let p = self.song.pat(id);
        let step = SPEEDS[(p.speed as usize).min(SPEEDS.len() - 1)].1 as u32;
        p.master_ticks().div_ceil(step) as i32
    }

    /// Largo maestro de un pattern (0 = automático, sólo con la escala por pista).
    fn set_master_length(&mut self, id: usize, length: u16) {
        let p = self.pat_mut(id);
        let min = if p.per_track { 0 } else { 1 };
        p.length = length.clamp(min, STEPS as u16);
        self.send_meta(id);
    }

    /// Alarga o acorta un pattern. Desde automático parte de lo que venía
    /// durando; por debajo de 1, con la escala por pista, vuelve a automático.
    pub(crate) fn step_length(&mut self, id: usize, delta: i32) {
        let p = self.song.pat(id);
        let (per_track, auto) = (p.per_track, p.per_track && p.length == 0);
        let to = if auto { self.auto_length(id) } else { p.length as i32 } + delta;
        let length = if to < 1 && per_track && !auto { 0 } else { to.clamp(1, STEPS as i32) };
        self.set_master_length(id, length as u16);
    }

    /// La velocidad a la que va un pattern. Con la escala por pista es la de
    /// sus pistas, si todas van igual (`None` si cada una va a la suya).
    fn shown_speed(&self, id: usize) -> Option<u8> {
        let p = self.song.pat(id);
        if !p.per_track {
            return Some(p.speed);
        }
        let first = p.tracks[0].speed;
        p.tracks.iter().all(|seq| seq.speed == first).then_some(first)
    }

    /// Pone la velocidad de un pattern. Con la escala por pista cada pista
    /// tiene la suya: se pone en todas (después se pueden cambiar de a una
    /// en el secuenciador).
    fn set_pattern_speed(&mut self, id: usize, speed: u8) {
        let speed = speed.min(SPEEDS.len() as u8 - 1);
        let p = self.pat_mut(id);
        p.speed = speed;
        if p.per_track {
            for seq in p.tracks.iter_mut() {
                seq.speed = speed;
            }
        }
        self.send_pattern(id);
    }

    /// Un paso más rápido o más lento.
    pub(crate) fn pattern_speed(&mut self, id: usize, delta: i32) {
        let from = self.shown_speed(id).unwrap_or(self.song.pat(id).speed) as i32;
        let to = (from + delta).clamp(0, SPEEDS.len() as i32 - 1) as u8;
        if Some(to) != self.shown_speed(id) {
            self.set_pattern_speed(id, to);
        }
    }

    /// La regla de cambio que sigue (da la vuelta).
    pub(crate) fn cycle_change(&mut self, id: usize) {
        let p = self.song.pat(id);
        self.set_change_rule(id, (p.change + 1) % CHANGES.len() as u8, START_FIRST);
    }

    /// Enciende o apaga la cadena (vacía no se enciende).
    fn chain_switch(&mut self, on: bool) {
        self.song.chain_on = on && !self.song.chain.is_empty();
        self.send_chain();
    }

    /// Entra a escribir el nombre de un banco (lo que hubiera a medio
    /// escribir en otro lado se deja).
    pub(crate) fn start_bank_rename(&mut self, bank: usize) {
        self.gui.patterns.rename = None;
        self.gui.patterns.bank_rename = Some((bank, self.song.bank_names[bank].clone()));
    }

    /// Deja de escribir el nombre de un banco, guardándolo.
    fn commit_bank_rename(&mut self) {
        if let Some((bank, name)) = self.gui.patterns.bank_rename.take() {
            self.song.bank_names[bank] = name.trim().to_string();
        }
    }

    /// Entra a escribir el nombre de un pattern.
    pub(crate) fn start_rename(&mut self, id: usize) {
        if self.gui.patterns.rename.is_none() || self.gui.patterns.cursor != id {
            self.gui.patterns.cursor = id;
            self.gui.patterns.rename = Some(self.song.names[id].clone());
        }
    }

    /// Un clic en un control de la ficha del pattern `id`. Con `coarse` (⌘),
    /// los pasos del largo son de a 16.
    pub(crate) fn cfg_apply(&mut self, id: usize, cfg: Cfg, coarse: bool) {
        let p = self.song.pat(id);
        let (part, length, speed, change, per_track) = (p.part, p.length, p.speed, p.change, p.per_track);
        match cfg {
            Cfg::Name => self.start_rename(id),
            Cfg::Part(n) if n != part => self.set_pattern_part(id, n as usize),
            Cfg::Length(n) if n != length && (n > 0 || per_track) => self.set_master_length(id, n),
            Cfg::LengthStep(d) => self.step_length(id, d * if coarse { 16 } else { 1 }),
            Cfg::Speed(n) if Some(n) != self.shown_speed(id) || n != speed => self.set_pattern_speed(id, n),
            Cfg::PerTrack(on) if on != per_track => self.toggle_scale_mode(id),
            Cfg::Change(n) if n != change => self.set_change_rule(id, n, START_FIRST),
            Cfg::RetrigStep(d) => {
                let q = (p.retrig_quant as i32 + d).clamp(0, QUANT_COUNT as i32 - 1) as u8;
                if q != p.retrig_quant {
                    self.set_retrig_quant(id, q);
                }
            }
            Cfg::Color(n) if (n as usize) < tele_ui::PAD_COLORS.len() => {
                self.song.colors[id] = n;
                if n != 0 {
                    // Un pattern con color existe, aunque esté vacío: así se guarda.
                    self.pat_mut(id);
                }
            }
            _ => {}
        }
    }

    /// La rueda, o ← →, sobre una fila de la ficha: el valor de al lado.
    pub(crate) fn cfg_nudge(&mut self, id: usize, row: usize, delta: i32, coarse: bool) {
        if let Some(cfg) = self.nudged(id, row, delta) {
            self.cfg_apply(id, cfg, coarse);
        }
    }

    /// El control que corresponde a mover una fila de la ficha de `id`.
    fn nudged(&self, id: usize, row: usize, delta: i32) -> Option<Cfg> {
        let p = self.song.pat(id);
        let (part, change) = (p.part as i32, p.change as i32);
        let speed = self.shown_speed(id).unwrap_or(p.speed) as i32;
        let to = |v: i32, n: usize| (v + delta).clamp(0, n as i32 - 1) as u8;
        let cfg = match row {
            ROW_PART => Cfg::Part(to(part, PARTS)),
            ROW_LENGTH => Cfg::LengthStep(delta),
            ROW_SPEED => Cfg::Speed(to(speed, SPEEDS.len())),
            ROW_SCALE => Cfg::PerTrack(delta < 0),
            ROW_CHANGE => Cfg::Change(to(change, CHANGES.len())),
            ROW_RETRIG => Cfg::RetrigStep(delta.signum()),
            ROW_COLOR => Cfg::Color(to(self.song.colors[id] as i32, tele_ui::PAD_COLORS.len())),
            _ => return None,
        };
        Some(cfg)
    }

    /// Dibuja la ficha del pattern `id` con sus controles, a partir de
    /// `(x, y)`, y devuelve sus zonas. `focus` marca una fila: la que mueven
    /// las flechas.
    pub(crate) fn draw_cfg(&self, c: &mut Canvas, x: i32, y: i32, id: usize, focus: Option<usize>) -> Vec<(Rect, Cfg)> {
        let p = self.song.pat(id);
        let mut zones = Vec::new();
        let row_y = |row: usize| y + row as i32 * CFG_ROW_H;
        let labels = [t("tt.pt.name"), "PART", t("tt.pt.length"), t("tt.pt.speed"), t("tt.pt.scale"), t("tt.pt.change"), "RETRIG QUANT", t("tt.pt.color")];
        for (row, label) in labels.into_iter().enumerate() {
            zones.push((Rect { x, y: row_y(row) - 3, w: CFG_W, h: CFG_ROW_H }, Cfg::Row(row)));
            let on = focus == Some(row);
            if on {
                // La fila en foco: el contorno fino de las marcas.
                skin::round_frame(c, Rect { x: x + 2, y: row_y(row) - 3, w: CFG_W - 4, h: CFG_ROW_H }, 3, tok::focus());
            }
            text(c, x + 8, row_y(row) + 2, &label.to_lowercase(), if on { tok::ink() } else { tok::label() });
        }
        let cx = x + CFG_LABEL;
        // El nombre: un visor donde se escribe.
        let typing = self.gui.patterns.rename.as_ref().filter(|_| self.gui.patterns.cursor == id);
        let field = Rect { x: cx, y: row_y(ROW_NAME), w: (NAME_MAX as i32 + 1) * 8 + 12, h: 20 };
        skin::screen(c, field);
        match typing {
            Some(name) => {
                skin::round_frame(c, Rect { x: field.x - 2, y: field.y - 2, w: field.w + 4, h: field.h + 4 }, 3, tok::focus());
                c.text(field.x + 6, field.y + 2, &format!("{name}_"), tok::lit());
            }
            None if self.song.names[id].is_empty() => text(c, field.x + 6, field.y + 2, "—", lit_dim()),
            None => {
                c.text(field.x + 6, field.y + 2, &self.song.names[id], tok::lit());
            }
        }
        zones.push((field, Cfg::Name));
        // La part: una de las cuatro del banco.
        for (n, r) in switch(c, cx, row_y(ROW_PART), &["1", "2", "3", "4"], Some(p.part as usize), &[]).into_iter().enumerate() {
            zones.push((r, Cfg::Part(n as u8)));
        }
        // El largo: los más usados con una tecla y, al lado, de a un paso.
        // Automático sólo existe con la escala por pista.
        let auto = p.per_track && p.length == 0;
        let names: Vec<String> = LENGTHS.iter().map(|&n| if n == 0 { "AUTO".to_string() } else { n.to_string() }).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let lit = LENGTHS.iter().position(|&n| n == p.length).filter(|&i| i > 0 || auto);
        let dead: &[usize] = if p.per_track { &[] } else { &[0] };
        let presets = switch(c, cx, row_y(ROW_LENGTH), &names, lit, dead);
        let sx = presets.last().map_or(cx, |r| r.x + r.w) + 8;
        for (n, r) in presets.into_iter().enumerate() {
            if !dead.contains(&n) {
                zones.push((r, Cfg::Length(LENGTHS[n])));
            }
        }
        let ly = row_y(ROW_LENGTH);
        let number = Rect { x: sx + 19, y: ly, w: 40, h: 20 };
        // En automático, lo que está durando (tenue: no es un valor puesto).
        let shown = if auto { self.auto_length(id) } else { p.length as i32 };
        readout(c, number, &shown.to_string(), !auto);
        for (bx, label, step) in [(sx, "-", -1), (sx + 58, "+", 1)] {
            let r = Rect { x: bx, y: ly, w: 20, h: 20 };
            skin::chip_label(c, r, label, false, tok::label());
            zones.push((r, Cfg::LengthStep(step)));
        }
        // La velocidad.
        let speeds = SPEEDS.map(|s| s.0);
        // Con la escala por pista es la de todas las pistas: si cada una va
        // a la suya, no hay ninguna encendida.
        let speed = self.shown_speed(id).map(|s| s as usize);
        for (n, r) in switch(c, cx, row_y(ROW_SPEED), &speeds, speed, &[]).into_iter().enumerate() {
            zones.push((r, Cfg::Speed(n as u8)));
        }
        // La escala: cada pista con su largo, o todas con el del pattern.
        let scales = [t("tt.pt.per_track"), t("tt.pt.per_pattern")];
        for (n, r) in switch(c, cx, row_y(ROW_SCALE), &scales, Some(!p.per_track as usize), &[]).into_iter().enumerate() {
            zones.push((r, Cfg::PerTrack(n == 0)));
        }
        // Cuándo se pasa al que está en cola, y desde dónde arranca.
        let changes = ["tt.chg.end", "tt.chg.bar", "tt.chg.beat", "tt.chg.now", "tt.chg.jump"].map(t);
        for (n, r) in switch(c, cx, row_y(ROW_CHANGE), &changes, Some(p.change as usize), &[]).into_iter().enumerate() {
            zones.push((r, Cfg::Change(n as u8)));
        }
        // RETRIG QUANT: las mismas marcas que el QUANT de los slices, de a una.
        let ry = row_y(ROW_RETRIG);
        let number = Rect { x: cx + 19, y: ry, w: 48, h: 20 };
        readout(c, number, &quant_label(p.retrig_quant).to_lowercase(), true);
        for (bx, label, step) in [(cx, "-", -1), (cx + 66, "+", 1)] {
            let r = Rect { x: bx, y: ry, w: 20, h: 20 };
            skin::chip_label(c, r, label, false, tok::label());
            zones.push((r, Cfg::RetrigStep(step)));
        }
        // El color: una pastilla por cada uno (la primera, el de la máquina);
        // la elegida, con su contorno. Es el que muestran los pads.
        let chosen = self.song.colors[id] as usize;
        for (n, (_, rgb)) in tele_ui::PAD_COLORS.iter().enumerate() {
            let r = Rect { x: cx + n as i32 * 21, y: row_y(ROW_COLOR) + 1, w: 18, h: 18 };
            let rgb = if n == 0 { audio_tint().0 } else { *rgb };
            skin::round_fill(c, r, 3, rgb);
            if n == chosen {
                skin::round_frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 4, tok::ink());
            }
            zones.push((r, Cfg::Color(n as u8)));
        }
        zones
    }

    /// Una tecla mientras se escribe el nombre del pattern bajo el cursor:
    /// son todas del nombre. Devuelve `false` si no se estaba escribiendo.
    pub(crate) fn rename_key(&mut self, key: KeyEvent) -> bool {
        // El nombre de un banco: igual, más corto.
        if let Some((bank, mut name)) = self.gui.patterns.bank_rename.take() {
            match key.code {
                KeyCode::Enter => self.song.bank_names[bank] = name.trim().to_string(),
                KeyCode::Esc => {}
                KeyCode::Backspace => {
                    name.pop();
                    self.gui.patterns.bank_rename = Some((bank, name));
                }
                KeyCode::Char(c) if name.chars().count() < BANK_NAME_MAX && !c.is_control() => {
                    name.push(c.to_ascii_uppercase());
                    self.gui.patterns.bank_rename = Some((bank, name));
                }
                _ => self.gui.patterns.bank_rename = Some((bank, name)),
            }
            return true;
        }
        let Some(mut name) = self.gui.patterns.rename.take() else { return false };
        let id = self.gui.patterns.cursor;
        match key.code {
            KeyCode::Enter => {
                self.song.names[id] = name.trim().to_string();
                if !self.song.names[id].is_empty() {
                    // Un pattern con nombre existe, aunque esté vacío.
                    self.pat_mut(id);
                }
                return true;
            }
            KeyCode::Esc => return true,
            KeyCode::Backspace => {
                name.pop();
            }
            KeyCode::Char(c) if name.chars().count() < NAME_MAX && !c.is_control() => name.push(c.to_ascii_uppercase()),
            _ => {}
        }
        self.gui.patterns.rename = Some(name);
        true
    }

    pub(crate) fn patterns_key(&mut self, key: KeyEvent) -> bool {
        if self.rename_key(key) {
            return true;
        }
        let id = self.gui.patterns.cursor;
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        // Cualquier otra tecla deja sin efecto el pedido de eliminar el banco.
        if !(shift && matches!(key.code, KeyCode::Char('d' | 'D'))) {
            self.gui.patterns.doomed = None;
        }
        self.gui.patterns.replace = None;
        // El aviso de lo pegado se va al seguir: no tapa lo que se hace ahí.
        if !matches!(key.code, KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down) {
            (self.gui.patterns.notice, self.gui.patterns.notice_bank) = (None, None);
        }
        // Shift y una letra es para el banco; con lo demás se vuelve al pattern.
        if !matches!(key.code, KeyCode::Char(c) if shift || c.is_ascii_uppercase()) {
            let picked = self.gui.patterns.bank_sel.take();
            if picked.is_some() && key.code == KeyCode::Esc {
                return true;
            }
        }
        let last = self.song.banks * PATTERNS - 1;
        let step = |d: i32| (id as i32 + d).clamp(0, last as i32) as usize;
        let many = self.gui.patterns.sel.len() > 1;
        // Lo que cambia la ficha va a todos los elegidos.
        let all = |ui: &mut Self, f: &dyn Fn(&mut Self, usize)| {
            for id in ui.pattern_targets() {
                f(ui, id);
            }
        };
        match key.code {
            // Esc cierra primero el cajón; después, con varios elegidos,
            // deja sólo el del cursor.
            KeyCode::Esc if self.gui.patterns.drawer => self.gui.patterns.drawer = false,
            KeyCode::Esc if many => self.gui.patterns.sel.clear(),
            // Tab vuelve como vino; esc también.
            KeyCode::Tab | KeyCode::Esc => {
                self.gui.patterns.drawer = false;
                self.gui.view = View::Main;
            }
            KeyCode::Char('f') => self.gui.patterns.drawer = !self.gui.patterns.drawer,
            KeyCode::Left if shift => all(self, &|ui, id| ui.step_length(id, -1)),
            KeyCode::Right if shift => all(self, &|ui, id| ui.step_length(id, 1)),
            KeyCode::Up if shift => all(self, &|ui, id| ui.step_length(id, 16)),
            KeyCode::Down if shift => all(self, &|ui, id| ui.step_length(id, -16)),
            KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down => {
                let to = match key.code {
                    KeyCode::Left => step(-1),
                    KeyCode::Right => step(1),
                    KeyCode::Up if id >= PATTERNS => id - PATTERNS,
                    KeyCode::Down if id + PATTERNS <= last => id + PATTERNS,
                    _ => id,
                };
                self.gui.patterns.sel.clear();
                (self.gui.patterns.cursor, self.gui.patterns.anchor) = (to, to);
            }
            KeyCode::Enter if shift && many => self.chain_selection(),
            KeyCode::Enter if shift => self.chain_add(id),
            KeyCode::Enter => self.select_pattern(id),
            KeyCode::Backspace if shift => self.set_chain(&[], false),
            KeyCode::Backspace => {
                self.song.chain.pop();
                self.song.chain_on &= !self.song.chain.is_empty();
                self.send_chain();
            }
            KeyCode::Delete if shift => all(self, &|ui, id| ui.clear_pattern(id)),
            KeyCode::Char(c @ '1'..='4') => self.cfg_apply_all(Cfg::Part(c as u8 - b'1'), false),
            KeyCode::Char('9') => self.cfg_nudge_all(ROW_SPEED, -1, false),
            KeyCode::Char('0') => self.cfg_nudge_all(ROW_SPEED, 1, false),
            KeyCode::Char('t') => self.cfg_apply_all(Cfg::PerTrack(!self.song.pat(id).per_track), false),
            // Como en la vista principal: el pattern anterior y el siguiente.
            KeyCode::Char('{') => self.step_pattern(-1),
            KeyCode::Char('}') => self.step_pattern(1),
            KeyCode::Char('c') => {
                let p = self.song.pat(id);
                self.cfg_apply_all(Cfg::Change((p.change + 1) % CHANGES.len() as u8), false);
            }
            KeyCode::Char('x') => self.chain_switch(!self.song.chain_on),
            KeyCode::Char('R') => self.start_bank_rename(id / PATTERNS),
            KeyCode::Char('r') if shift => self.start_bank_rename(id / PATTERNS),
            KeyCode::Char('r') => {
                // El nombre se escribe en el cajón.
                self.gui.patterns.drawer = true;
                self.start_rename(id);
            }
            KeyCode::Char('B') => self.gui.patterns.pick_bank(id / PATTERNS),
            KeyCode::Char('b') if shift => self.gui.patterns.pick_bank(id / PATTERNS),
            KeyCode::Char('b') => self.add_bank(),
            KeyCode::Char('i' | 'I') if shift => self.open_ot(crate::otview::OtMode::BankIn),
            KeyCode::Char('e' | 'E') if shift => self.open_ot(crate::otview::OtMode::BankOut),
            KeyCode::Char('d' | 'D') if shift => self.delete_bank(),
            KeyCode::Char('i') => self.open_ot(crate::otview::OtMode::Import),
            KeyCode::Char('e') => self.open_ot(crate::otview::OtMode::Export),
            KeyCode::Char('l' | 'L') => self.open_browser(),
            _ => return false,
        }
        true
    }

    pub(crate) fn patterns_mouse(&mut self, e: MouseEvent) {
        let hit = self.gui.patterns.hits.iter().rev().find(|(r, _)| r.contains(e.x, e.y)).map(|&(_, h)| h);
        let main = self.gui_title_hit(e);
        // Un clic en otro lado deja puesto el nombre de banco que se escribía.
        if e.kind == MouseKind::Down && self.gui.patterns.bank_rename.as_ref().is_some_and(|r| hit != Some(PHit::Bank(r.0))) {
            self.commit_bank_rename();
        }
        if e.kind == MouseKind::Down && hit != Some(PHit::DeleteBank) {
            self.gui.patterns.doomed = None;
        }
        if e.kind == MouseKind::Down {
            self.gui.patterns.replace = None;
            (self.gui.patterns.notice, self.gui.patterns.notice_bank) = (None, None);
            if matches!(hit, Some(PHit::Cell(_))) {
                self.gui.patterns.bank_sel = None;
            }
        }
        match (e.kind, hit) {
            _ if main => {}
            // La letra de un banco: un clic lo elige (para copiarlo) y dos le
            // ponen nombre; arrastrada, lleva el banco a otro lugar.
            (MouseKind::Down, Some(PHit::Bank(b))) => {
                if self.gui.patterns.bank_rename.is_none() {
                    self.gui.patterns.bank_drag = Some((b, e.y, None));
                }
            }
            (MouseKind::Move, _) if self.gui.patterns.bank_drag.is_some() => {
                let over = self.bank_at(e.y);
                if let Some((_, from_y, target)) = self.gui.patterns.bank_drag.as_mut()
                    && (target.is_some() || (e.y - *from_y).abs() > 4)
                {
                    *target = Some(over);
                }
            }
            (MouseKind::Up, _) if self.gui.patterns.bank_drag.is_some() => match self.gui.patterns.bank_drag.take() {
                Some((b, _, Some(to))) => self.move_bank(b, to),
                Some((b, _, None)) => {
                    let now = Instant::now();
                    let last = self.gui.patterns.last_bank_click.replace((now, b));
                    self.gui.patterns.rename = None;
                    self.gui.patterns.drawer = false;
                    self.gui.patterns.pick_bank(b);
                    if last.is_some_and(|(when, of)| of == b && now.duration_since(when) < Duration::from_millis(500)) {
                        self.gui.patterns.last_bank_click = None;
                        self.start_bank_rename(b);
                    }
                }
                None => {}
            },
            (MouseKind::Down, Some(PHit::Cell(id))) => {
                self.gui.patterns.rename = None;
                let now = Instant::now();
                let again = self.gui.patterns.last_click.is_some_and(|(when, last)| last == id && now.duration_since(when) < Duration::from_millis(500));
                self.pick_pattern(id, e.shift, e.command);
                // Un clic abre la ficha del pattern.
                self.gui.patterns.drawer = true;
                self.gui.patterns.last_click = Some((now, id));
                if again && !e.shift && !e.command {
                    self.gui.patterns.last_click = None;
                    self.select_pattern(id);
                }
            }
            (MouseKind::Down, Some(PHit::Cfg(cfg))) => {
                if cfg != Cfg::Name {
                    self.gui.patterns.rename = None;
                }
                self.cfg_apply_all(cfg, e.command);
            }
            (MouseKind::Down, Some(PHit::Chain(on))) => self.chain_switch(on),
            (MouseKind::Down, Some(PHit::ChainSelection)) => self.chain_selection(),
            (MouseKind::Down, Some(PHit::ChainClear)) => self.set_chain(&[], false),
            (MouseKind::Down, Some(PHit::Save)) => {
                // Lo que se estaba escribiendo queda puesto.
                if self.gui.patterns.rename.is_some() {
                    self.rename_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
                }
                self.gui.patterns.drawer = false;
            }
            (MouseKind::Down, Some(PHit::AddBank)) => self.add_bank(),
            (MouseKind::Down, Some(PHit::DeleteBank)) => self.delete_bank(),
            (MouseKind::Down, Some(PHit::Ot(mode))) => self.open_ot(mode),
            (MouseKind::Wheel(lines), Some(PHit::Cfg(cfg))) => self.cfg_nudge_all(cfg.row(), if tele_gfx::turn(lines) > 0.0 { 1 } else { -1 }, e.command),
            (MouseKind::Wheel(lines), _) => {
                let max = self.song.banks.saturating_sub(1);
                self.gui.patterns.scroll = (self.gui.patterns.scroll as i32 - if lines > 0.0 { 1 } else { -1 }).clamp(0, max as i32) as usize;
            }
            _ => {}
        }
    }

    pub(crate) fn draw_patterns(&mut self, c: &mut Canvas, top: i32, host: &HostView) {
        let (w, h) = (c.w as i32, c.h as i32);
        self.gui.patterns.hits.clear();
        let cursor = self.gui.patterns.cursor.min(self.song.banks * PATTERNS - 1);
        self.gui.patterns.cursor = cursor;
        // Los elegidos siguen siendo patterns que existen y del banco del cursor.
        let last = self.song.banks * PATTERNS;
        self.gui.patterns.sel.retain(|&id| id < last && id / PATTERNS == cursor / PATTERNS);
        if !self.gui.patterns.sel.contains(&cursor) {
            self.gui.patterns.sel.clear();
        }
        let targets = self.pattern_targets();
        let many = targets.len() > 1;
        let current = self.pattern_index();
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let side_w = CFG_W + 8;
        let grid = Rect { x: 16, y: top + 10, w: w - 32, h: h - 30 - (top + 10) };
        panel(c, grid, "patterns", true);
        text_r(c, grid.x + grid.w - 8, grid.y + 3, &format!("{} banks", self.song.banks), tok::label_dim());
        // Con algún banco con nombre (o escribiéndolo), la columna de las
        // letras se ensancha para que entre debajo de la letra.
        let named = self.gui.patterns.bank_rename.is_some() || self.song.bank_names[..self.song.banks].iter().any(|n| !n.is_empty());
        let gutter = if named { 40 + (BANK_NAME_MAX as i32 - 1) * 8 } else { 40 };
        let (cw, ch) = ((grid.w - gutter - 8) / PATTERNS as i32, 38);
        let gx = grid.x + gutter;
        for i in 0..PATTERNS {
            text(c, gx + i as i32 * cw + 4, grid.y + 24, &(i + 1).to_string(), tok::label_dim());
        }
        let rows = ((grid.h - 44 - 24) / ch).max(1) as usize;
        // El cursor siempre a la vista.
        let bank = cursor / PATTERNS;
        let mut scroll = self.gui.patterns.scroll.min(self.song.banks.saturating_sub(rows));
        if self.gui.patterns.last_click.is_none() || bank < scroll || bank >= scroll + rows {
            if bank < scroll {
                scroll = bank;
            } else if bank >= scroll + rows {
                scroll = bank + 1 - rows;
            }
        }
        self.gui.patterns.scroll = scroll;
        self.gui.patterns.rows_at = (grid.y + 44, ch, scroll, rows.min(self.song.banks - scroll));
        // Cada pattern es un pad: encendido el que suena, a media luz los que
        // tienen algo, apagados los vacíos. Los contornos (el cursor, los
        // elegidos, el que está en cola) van después, encima de todos.
        let mut marks: Vec<(Rect, i32, u32)> = Vec::new();
        // Todos juntos, hundidos en la cara.
        let shown = rows.min(self.song.banks - scroll) as i32;
        skin::well(c, Rect { x: gx - 4, y: grid.y + 40, w: PATTERNS as i32 * cw + 5, h: shown * ch + 5 });
        let mut notice = None;
        for row in 0..rows.min(self.song.banks - scroll) {
            let b = scroll + row;
            let y = grid.y + 44 + row as i32 * ch;
            let lit = if b == current / PATTERNS { play_ink() } else { tok::label() };
            let label = Rect { x: grid.x + 6, y, w: gutter - 12, h: ch - 3 };
            match (self.gui.patterns.bank_rename.as_ref().filter(|r| r.0 == b), self.song.bank_names[b].as_str()) {
                (Some((_, typed)), _) => {
                    let field = Rect { x: label.x + 2, y: y + 9, w: label.w - 4, h: 17 };
                    skin::screen(c, field);
                    skin::round_frame(c, field, 2, tok::focus());
                    c.text(field.x + 4, field.y, &format!("{typed}_"), tok::lit());
                }
                (None, "") => text(c, grid.x + 12, y + 10, &bank_label(b).to_lowercase(), lit),
                // Con nombre, el nombre va en lugar de la letra.
                (None, name) => text(c, grid.x + 12, y + 10, &name.to_lowercase(), lit),
            }
            self.gui.patterns.hits.push((label, PHit::Bank(b)));
            // Arrastrando un banco: su letra marcada, y la raya donde va a caer.
            if let Some((from, _, Some(to))) = self.gui.patterns.bank_drag {
                if b == from {
                    marks.push((label, 3, tok::focus()));
                }
                if b == to && to != from {
                    let edge = if to > from { y + ch - 3 } else { y - 3 };
                    c.rect(grid.x + 6, edge, gutter - 12 + PATTERNS as i32 * cw, 2, tok::focus());
                }
            }
            // El banco elegido: su letra y su fila, con el contorno del foco.
            let line = Rect { x: gx, y, w: PATTERNS as i32 * cw - 3, h: ch - 3 };
            if self.gui.patterns.bank_sel == Some(b) {
                marks.push((Rect { x: label.x - 2, y: y - 2, w: line.x + line.w + 4 - label.x, h: ch + 1 }, 5, tok::focus()));
            }
            if let Some((_, what, at)) = self.gui.patterns.notice_bank.filter(|n| n.0 == b && n.2.elapsed() < skin::NOTICE) {
                let (label, color) = what.look();
                notice = Some((line, label, color, at.elapsed()));
            }
            for i in 0..PATTERNS {
                let id = b * PATTERNS + i;
                let r = Rect { x: gx + i as i32 * cw, y, w: cw - 3, h: ch - 3 };
                let p = self.song.pat(id);
                let filled = !p.is_empty();
                let (is_cur, is_q) = (id == current, queued == id as i32);
                let picked = many && targets.contains(&id);
                let state = if is_cur {
                    skin::Pad::Lit
                } else if filled || self.song.colors[id] != 0 {
                    // Con color, aunque esté vacío: que se vea cuál es.
                    skin::Pad::Dim
                } else {
                    skin::Pad::Off
                };
                let ink = skin::pad(c, r, self.pattern_hue(id), state, false);
                let chars = ((r.w - 6) / 8).max(1) as usize;
                let name = &self.song.names[id];
                // El número de un pattern vacío y sin nombre va apagado.
                let (shown, top): (String, u32) = if name.is_empty() { (format!("{:02}", i + 1), if is_cur || filled { ink } else { tok::off() }) } else { (name.chars().take(chars).collect(), ink) };
                text(c, r.x + 4, r.y + 1, &shown, top);
                // Abajo: la part (la 1 también, si el pattern tiene algo) y
                // el lugar en la cadena.
                if (p.part != 0 || filled || !name.is_empty()) && r.w >= 40 {
                    text(c, r.x + 4, r.y + 14, &format!("p{}", p.part + 1), if is_cur { ink } else { tok::label_dim() });
                }
                if let Some(n) = self.song.chain.iter().position(|e| e.0 as usize == id) {
                    let on = self.song.chain_on;
                    text_r(c, r.x + r.w - 4, r.y + 14, &format!("#{}", n + 1), if is_cur { ink } else if on { tok::lit() } else { tok::off() });
                }
                // La lámpara, al pie: verde el que suena, amarilla el que está en cola.
                if is_cur || is_q {
                    let lamp = Rect { x: r.x + 5, y: r.y + r.h - 4, w: r.w - 10, h: 2 };
                    c.rect(lamp.x - 1, lamp.y - 1, lamp.w + 2, lamp.h + 2, tok::groove());
                    c.rect(lamp.x, lamp.y, lamp.w, lamp.h, if is_cur { play_ink() } else { hue::sun() });
                }
                // Su color, si se le puso uno: un punto en la esquina.
                if self.song.colors[id] != 0 && !is_cur {
                    c.rect(r.x + r.w - 10, r.y + 5, 5, 5, self.pattern_hue(id));
                }
                if is_q {
                    marks.push((r, 3, hue::sun()));
                }
                if picked {
                    marks.push((r, 3, tok::focus()));
                }
                if id == cursor && self.gui.patterns.bank_sel.is_none() {
                    // El foco: el contorno fino, separado del pad.
                    marks.push((Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 5, tok::focus()));
                }
                if let Some((_, what, at)) = self.gui.patterns.notice.filter(|n| n.0 == id && n.2.elapsed() < skin::NOTICE) {
                    let (label, color) = what.look();
                    notice = Some((r, label, color, at.elapsed()));
                }
                self.gui.patterns.hits.push((r, PHit::Cell(id)));
            }
        }
        if let Some((r, label, color, since)) = notice {
            skin::notice(c, r, label, color, since);
        }
        // Lo que una superficie conectada tiene en sus pads: un marco
        // alrededor de esos patterns (la parte que está a la vista).
        if let Some((cols, rows_s, when)) = self.gui.surface_seen.get()
            && when.elapsed() < Duration::from_secs(1)
        {
            let (bank0, col0) = self.surface_window(cols);
            let (first, end) = (bank0.max(scroll), (bank0 + rows_s).min(scroll + shown as usize).min(self.song.banks));
            if first < end {
                let y = grid.y + 44 + (first - scroll) as i32 * ch;
                let r = Rect { x: gx + col0 as i32 * cw - 3, y: y - 3, w: cols.min(PATTERNS - col0) as i32 * cw + 3, h: (end - first) as i32 * ch + 3 };
                skin::round_frame(c, r, 4, tok::ink());
                skin::round_frame(c, Rect { x: r.x + 1, y: r.y + 1, w: r.w - 2, h: r.h - 2 }, 3, tok::ink());
                c.text_small(r.x + r.w - 26, r.y - 9, "pads", tok::ink());
            }
        }
        for (r, rad, color) in marks {
            skin::round_frame(c, r, rad, color);
        }
        let mut x = grid.x + 12;
        if self.song.banks < MAX_BANKS {
            let label = t("tt.add_bank");
            let r = Rect { x, y: grid.y + grid.h - 24, w: text_w(label) + 16, h: 18 };
            skin::chip_label(c, r, label, false, tok::label());
            self.gui.patterns.hits.push((r, PHit::AddBank));
            x += r.w + 8;
        }
        use crate::otview::OtMode;
        // Lo del banco del cursor (traer uno, llevarlo, eliminarlo) y, al
        // final, traer o armar un proyecto del Octatrack.
        let chips = [
            (t("tt.bank.open_in"), PHit::Ot(OtMode::BankIn)),
            (t("tt.bank.open_out"), PHit::Ot(OtMode::BankOut)),
            (t("tt.bank.delete"), PHit::DeleteBank),
            (t("tt.ot.open_in"), PHit::Ot(OtMode::Import)),
            (t("tt.ot.open_out"), PHit::Ot(OtMode::Export)),
        ];
        for (label, hit) in chips {
            let r = Rect { x, y: grid.y + grid.h - 24, w: text_w(label) + 16, h: 18 };
            skin::chip_label(c, r, label, hit == PHit::DeleteBank && self.gui.patterns.doomed.is_some(), tok::label());
            self.gui.patterns.hits.push((r, hit));
            x += r.w + 8;
        }
        text_r(c, grid.x + grid.w - 12, grid.y + grid.h - 22, if host.playing { t("tt.pt.playing") } else { t("tt.pt.stopped") }, tok::label_dim());

        // El cajón con la ficha del pattern bajo el cursor: sale del lado
        // que no tapa a ese pattern.
        if !self.gui.patterns.drawer {
            return;
        }
        let col = (cursor % PATTERNS) as i32;
        let left = gx + (col + 1) * cw > w - 16 - side_w - 8;
        let side = Rect { x: if left { 16 } else { w - 16 - side_w }, y: top + 10, w: side_w, h: grid.h };
        let title = if many { format!("patterns {}", selection_label(&targets)) } else { format!("pattern {}", pattern_label(cursor)) }.to_lowercase();
        // Una sombra en el borde que da a la rejilla.
        c.rect(if left { side.x + side.w } else { side.x - 6 }, side.y, 6, side.h, tok::groove());
        panel(c, side, &title, true);
        self.gui.patterns.hits.push((side, PHit::Drawer));
        let label = t("tt.pt.save");
        let save = Rect { x: side.x + side.w - 10 - text_w(label) - 16, y: side.y + 1, w: text_w(label) + 16, h: 18 };
        skin::chip_label(c, save, label, false, tok::go());
        self.gui.patterns.hits.push((save, PHit::Save));
        for (r, cfg) in self.draw_cfg(c, side.x + 4, side.y + 32, cursor, None) {
            self.gui.patterns.hits.push((r, PHit::Cfg(cfg)));
        }
        // La cadena: debajo de una línea, su llave y la lista en un visor.
        let mut y = side.y + 32 + CFG_ROWS as i32 * CFG_ROW_H + 6;
        c.rect(side.x + 4, y - 2, side.w - 8, 1, skin::rule());
        text(c, side.x + 12, y + 6, t("tt.pt.chain"), tok::label());
        let on = self.song.chain_on;
        let keys = switch(c, side.x + 4 + CFG_LABEL, y + 4, &["off", "on"], Some(on as usize), &[]);
        let after = keys.last().map_or(0, |r| r.x + r.w) + 8;
        for (n, r) in keys.into_iter().enumerate() {
            self.gui.patterns.hits.push((r, PHit::Chain(n == 1)));
        }
        // Con varios elegidos: hacer la cadena con ellos y arrancarla.
        if many {
            let label = t("tt.pt.chain_sel");
            let r = Rect { x: after, y: y + 4, w: text_w(label) + 12, h: 20 };
            let dy = skin::chip(c, r, false);
            text(c, r.x + 6, r.y + 1 + dy, label, tok::focus());
            self.gui.patterns.hits.push((r, PHit::ChainSelection));
        }
        y += 38;
        let at = self.shared.chain_pos.load(Ordering::Relaxed);
        // Qué hace la llave (con la cadena vacía, cómo se arma).
        let hint = if many {
            t("tt.pt.chain_sel_hint")
        } else if self.song.chain.is_empty() {
            t("tt.pt.chain_empty")
        } else {
            t("tt.pt.chain_help")
        };
        text(c, side.x + 12, y, hint, tok::label_dim());
        // Vaciarla de una vez (⌫ saca sólo el último).
        if !self.song.chain.is_empty() {
            let label = t("tt.pt.chain_clear");
            let r = Rect { x: side.x + side.w - 12 - text_w(label) - 12, y: y + 20, w: text_w(label) + 12, h: 20 };
            skin::chip_label(c, r, label, false, tok::label());
            self.gui.patterns.hits.push((r, PHit::ChainClear));
        }
        y += 22;
        // La lista, en su visor (a la izquierda de la tecla de vaciar): el
        // renglón por el que va la cadena, con su fondo y una luz verde.
        let room = side.y + side.h - 4 - y;
        let shown = if room < 18 { 0 } else { self.song.chain.len().min(((room - 18) / 20 + 1) as usize) };
        if shown > 0 {
            let glass = Rect { x: side.x + 8, y: y - 3, w: 244, h: shown as i32 * 20 + 4 };
            skin::screen(c, glass);
            for (i, &(id, reps)) in self.song.chain.iter().take(shown).enumerate() {
                let here = at == i as i32;
                let id = id as usize;
                let ink = skin::row(c, Rect { x: glass.x + 1, y: y - 2, w: glass.w - 2, h: 20 }, here);
                text(c, side.x + 12, y, &format!("{:>2}.", i + 1), lit_dim());
                text(c, side.x + 44, y, &pattern_label(id).to_lowercase(), ink);
                text(c, side.x + 84, y, &format!("×{reps}"), lit_dim());
                text(c, side.x + 132, y, &self.song.names[id], lit_dim());
                if here {
                    skin::led(c, Rect { x: glass.x + glass.w - 12, y: y + 6, w: 5, h: 5 }, Some(play_ink()));
                }
                y += 20;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::tests::{cmd, key, ui};

    fn shift(ui: &mut TeletrackUi, code: KeyCode) {
        tele_ui::MachineUi::key(ui, KeyEvent::new(code, KeyModifiers::SHIFT));
    }

    #[test]
    fn a_pattern_copied_in_a_teletrack_is_pasted_in_another_with_its_samples_and_plugins() {
        use crate::model::{FX_PARAMS, NO_SAMPLE, Param};
        use tele_dsp::sample::builtin;
        let smpl = Param::Smpl as usize;
        let (mut one, mut other) = (ui(), ui());
        // En la primera: dos samples (uno sólo en un p-lock), un VST y una perilla.
        for name in ["hat", "kick", "snare"] {
            one.add_to_pool(format!("builtin:{name}"), builtin::by_name(name).unwrap()).unwrap();
        }
        one.set_slices(1, crate::slices::grid(4));
        one.part_mut(0).tracks[2].params[smpl] = 1;
        one.set_trig(2, 4, true);
        one.pat_mut(0).tracks[2].trigs[4].locks[smpl] = 2;
        let info = tele_vst::PluginInfo { format: tele_vst::Format::Vst3, path: "/no/eco.vst3".into(), uid: "eco".into(), name: "eco".into(), vendor: String::new(), instrument: false };
        let plugin = one.vst_new(info);
        one.part_mut(0).tracks[2].fx[0] = plugin;
        one.assign_macro(3, Some((2, Param::Ptch)));
        // La otra ya tiene el redoblante, y un VST suyo.
        let snare = other.add_to_pool("builtin:snare", builtin::by_name("snare").unwrap()).unwrap();
        let info = tele_vst::PluginInfo { format: tele_vst::Format::Vst3, path: "/no/otro.vst3".into(), uid: "otro".into(), name: "otro".into(), vendor: String::new(), instrument: false };
        other.vst_new(info);
        // El pattern A01 de la otra está en uso: su part no se pisa.
        other.set_trig(0, 0, true);
        one.copy_pattern(0);
        other.paste_pattern(5);
        let part = *other.song.part(other.song.part_of(5));
        let kick = other.pool.iter().position(|e| e.source == "builtin:kick").unwrap();
        assert_eq!(other.gui.patterns.notice.map(|n| (n.0, n.1)), Some((5, Notice::Pasted)), "y su celda lo avisa");
        assert_eq!((other.song.part_of(5), other.pool.len()), (1, 2), "sólo viaja lo que usa, sin repetir");
        assert_eq!(part.tracks[2].params[smpl] as usize, kick);
        assert_eq!(other.song.pat(5).tracks[2].trigs[4].locks[smpl] as usize, snare);
        assert_eq!(other.pool[kick].slices.len(), 4, "con sus slices");
        let vst = other.vst_of(part.tracks[2].fx[0]).unwrap();
        assert_eq!((other.vsts[vst].info.name.as_str(), other.vsts[vst].id != other.vsts[0].id), ("eco", true));
        assert_eq!(other.macros.get(&1).unwrap()[3], Some((2, Param::Ptch)));
        assert_eq!(part.tracks[0].params[smpl], NO_SAMPLE);
        assert_eq!(part.tracks[2].params[Param::fx(0, FX_PARAMS - 1) as usize], one.song.part(0).tracks[2].params[Param::fx(0, FX_PARAMS - 1) as usize]);
        // Otra vez: la misma part, sin otro VST ni otros samples.
        other.paste_pattern(6);
        assert_eq!((other.song.part_of(6), other.vsts.len(), other.pool.len()), (1, 2, 2));
        // Un kit cargado en una part sin trigs tampoco se pisa.
        let mut third = ui();
        third.part_mut(0).tracks[0].params[smpl] = 9;
        third.paste_pattern(5);
        assert_eq!((third.song.part_of(5), third.song.part(0).tracks[0].params[smpl]), (1, 9));
        // Lo último copiado es lo que se pega, venga de donde venga.
        other.copy_pattern(0);
        one.paste_pattern(7);
        assert!(one.song.pat(7).tracks[0].trigs[0].on);
        // Si los samples no entran, no se pega nada.
        one.copy_pattern(0);
        other.pool.truncate(1);
        while other.pool.len() < NO_SAMPLE as usize {
            other.add_to_pool(format!("builtin:{}", other.pool.len()), tele_dsp::sample::Sample::from_mono("x", 48_000.0, vec![0.0; 2])).unwrap();
        }
        other.paste_pattern(9);
        assert_eq!(other.gui.patterns.notice.map(|n| (n.0, n.1)), Some((9, Notice::NoRoom)));
        assert!(other.song.patterns[9].is_none() && other.pool.len() == NO_SAMPLE as usize, "{}", other.message);
    }

    #[test]
    fn a_bank_is_copied_whole_to_another_place_or_another_teletrack() {
        use crate::model::Param;
        use tele_dsp::sample::builtin;
        let smpl = Param::Smpl as usize;
        let (mut one, mut other) = (ui(), ui());
        for name in ["hat", "kick"] {
            one.add_to_pool(format!("builtin:{name}"), builtin::by_name(name).unwrap()).unwrap();
        }
        // Banco B: dos patterns, uno con la part 3, un VST, nombres y color.
        let b = PATTERNS;
        one.set_trig(0, 0, true);
        one.select_pattern(b);
        one.pat_mut(b).tracks[0].trigs[3].on = true;
        one.pat_mut(b + 5).part = 2;
        let info = tele_vst::PluginInfo { format: tele_vst::Format::Vst3, path: "/no/eco.vst3".into(), uid: "eco".into(), name: "eco".into(), vendor: String::new(), instrument: false };
        let plugin = one.vst_new(info);
        one.part_mut(PARTS + 2).tracks[1].params[smpl] = 1;
        one.part_mut(PARTS + 2).tracks[1].fx[0] = plugin;
        (one.song.names[b], one.song.bank_names[1], one.song.colors[b + 5]) = ("UNO".into(), "LIVE".into(), 3);
        // Shift+B elige el banco del cursor; con él, el atajo copia todo.
        for ui in [&mut one, &mut other] {
            key(ui, KeyCode::Tab);
        }
        key(&mut one, KeyCode::Down);
        shift(&mut one, KeyCode::Char('B'));
        assert_eq!(one.gui.patterns.bank_sel, Some(1));
        cmd(&mut one, KeyCode::Char('c'));
        for _ in 0..2 {
            key(&mut other, KeyCode::Down);
        }
        cmd(&mut other, KeyCode::Char('v'));
        let c = 2 * PATTERNS;
        assert!(other.song.pat(c).tracks[0].trigs[3].on, "{}", other.message);
        assert_eq!((other.song.names[c].as_str(), other.song.bank_names[2].as_str(), other.song.colors[c + 5]), ("UNO", "LIVE", 3));
        let part = *other.song.part(other.song.part_of(c + 5));
        assert_eq!((other.song.part_of(c + 5), other.pool.len(), part.tracks[1].params[smpl]), (2 * PARTS + 2, 1, 0), "sólo viaja el sample que usa");
        assert_eq!((other.pool[0].source.as_str(), other.vsts[other.vst_of(part.tracks[1].fx[0]).unwrap()].info.name.as_str()), ("builtin:kick", "eco"));
        assert_eq!(other.gui.patterns.notice_bank.map(|n| (n.0, n.1)), Some((2, Notice::Pasted)));
        // Encima de un banco con algo hay que pedirlo dos veces seguidas.
        key(&mut one, KeyCode::Up);
        assert!(one.gui.patterns.bank_sel.is_none());
        cmd(&mut one, KeyCode::Char('v'));
        assert!(one.song.pat(0).tracks[0].trigs[0].on && one.song.names[0].is_empty());
        key(&mut one, KeyCode::Right);
        cmd(&mut one, KeyCode::Char('v'));
        assert!(one.song.names[0].is_empty(), "en el medio hubo otra tecla");
        cmd(&mut one, KeyCode::Char('v'));
        assert_eq!((one.song.names[0].as_str(), one.song.pat(0).tracks[0].trigs[0].on), ("UNO", false));
        // En la misma máquina, el VST de la copia es otro.
        assert_ne!(one.song.part(2).tracks[1].fx[0], one.song.part(PARTS + 2).tracks[1].fx[0]);
        assert_eq!(one.song.part(2).tracks[1].params[smpl], 1);
        // Un banco vacío no se copia, y un pattern solo pide su lugar.
        one.copy_bank(9);
        assert!(matches!(one.gui.patterns.notice_bank, Some((0, Notice::Pasted, _))));
        one.copy_pattern(0);
        one.gui.patterns.pick_bank(8);
        cmd(&mut one, KeyCode::Char('v'));
        assert!(one.song.patterns[8 * PATTERNS].is_none());
    }

    #[test]
    fn a_copied_pattern_takes_its_part_along_to_another_bank() {
        use crate::model::{NO_SAMPLE, Param};
        let smpl = Param::Smpl as usize;
        let mut ui = ui();
        // A01: un golpe, y en su part un sample y un efecto.
        ui.set_trig(0, 4, true);
        (ui.part_mut(0).tracks[0].params[smpl], ui.part_mut(0).tracks[0].fx[1]) = (3, 5);
        let (a, d) = (0, 3 * PATTERNS);
        key(&mut ui, KeyCode::Tab);
        cmd(&mut ui, KeyCode::Char('c'));
        for _ in 0..3 {
            key(&mut ui, KeyCode::Down);
        }
        cmd(&mut ui, KeyCode::Char('v'));
        // D01 es de otro banco: recibe el pattern y, en su banco, la part entera.
        assert_eq!(ui.song.pat(d), ui.song.pat(a));
        assert_eq!(ui.song.part_of(d), 3 * PARTS, "en el mismo número de part");
        assert_eq!(ui.song.part(3 * PARTS), ui.song.part(0));
        assert_eq!((ui.song.part(3 * PARTS).tracks[0].params[smpl], ui.song.part(3 * PARTS).tracks[0].fx[1]), (3, 5));
        assert!(ui.message.contains("with its part"), "{}", ui.message);
        // Pegado otra vez en ese banco, no hace otra part: usa la que ya está.
        ui.paste_pattern(d + 1);
        assert_eq!(ui.song.part_of(d + 1), 3 * PARTS);
        assert!(ui.song.parts[3 * PARTS + 1..4 * PARTS].iter().all(|p| p.is_none()));
        // Si la part cambió antes de copiar, va a un lugar libre: la de D01 y D02 no se toca.
        ui.part_mut(0).tracks[1].params[smpl] = 4;
        ui.copy_pattern(a);
        ui.paste_pattern(d + 2);
        assert_eq!(ui.song.part_of(d + 2), 3 * PARTS + 1);
        assert_eq!(ui.song.part(3 * PARTS + 1), ui.song.part(0));
        assert_eq!(ui.song.part(3 * PARTS).tracks[1].params[smpl], NO_SAMPLE);
        // En su mismo banco, la copia comparte la part del original: no se duplica.
        ui.paste_pattern(a + 4);
        assert_eq!((ui.song.part_of(a + 4), ui.song.parts[1].is_none()), (0, true));
        assert_eq!(ui.message, "pasted in A05");
        // Un pattern que era el único con su part la deja libre: ahí va la copiada.
        let f = 5 * PATTERNS;
        ui.set_pattern_part(f, 0);
        ui.part_mut(5 * PARTS).tracks[2].params[smpl] = 9;
        ui.paste_pattern(f);
        assert_eq!((ui.song.part_of(f), ui.song.part(5 * PARTS) == ui.song.part(0)), (5 * PARTS, true));
        // Con las cuatro parts del banco en uso por otros patterns no se pisa ninguna.
        let e = 4 * PATTERNS;
        for n in 0..PARTS {
            ui.set_pattern_part(e + n, n);
        }
        ui.paste_pattern(e + 4);
        assert_eq!(ui.song.pat(e + 4).tracks, ui.song.pat(a).tracks);
        assert!(ui.song.parts[4 * PARTS..5 * PARTS].iter().all(|p| p.is_none()), "siguen las de fábrica");
        assert!(ui.message.contains("without its part") && ui.message.contains("bank E"), "{}", ui.message);
    }

    #[test]
    fn the_pattern_sheet_edits_with_switches_and_a_stepper_for_the_length() {
        let mut ui = ui();
        let mut c = Canvas::new(1200, 800);
        let id = 3 * PATTERNS + 2;
        // Todos los controles entran en la ficha, cada uno en su fila y sin pisarse.
        let zones = ui.draw_cfg(&mut c, 100, 200, id, Some(2));
        let controls: Vec<(Rect, Cfg)> = zones.iter().copied().filter(|(_, z)| !matches!(z, Cfg::Row(_))).collect();
        assert_eq!(zones.len() - controls.len(), CFG_ROWS);
        for (i, &(r, cfg)) in controls.iter().enumerate() {
            let top = 200 + cfg.row() as i32 * CFG_ROW_H;
            assert!(r.x >= 100 + CFG_LABEL && r.x + r.w <= 100 + CFG_W && r.y >= top && r.y + r.h <= top + CFG_ROW_H, "{cfg:?} {r:?}");
            for &(o, other) in &controls[i + 1..] {
                assert!(other.row() != cfg.row() || o.x >= r.x + r.w - 1 || r.x >= o.x + o.w - 1, "{cfg:?} {other:?}");
            }
        }
        // En los dos idiomas: los rótulos no llegan a los controles y las llaves entran.
        for (lang, _) in tele_ui::i18n::LANGS {
            let tr = |key| tele_ui::i18n::text(lang, key);
            for label in ["tt.pt.name", "tt.pt.length", "tt.pt.speed", "tt.pt.scale", "tt.pt.change"] {
                assert!(8 + text_w(tr(label)) < CFG_LABEL, "{lang:?} {label}");
            }
            let rows: [&[&'static str]; 2] = [&["tt.pt.per_track", "tt.pt.per_pattern"], &["tt.chg.end", "tt.chg.bar", "tt.chg.beat", "tt.chg.now", "tt.chg.jump"]];
            for keys in rows {
                let w: i32 = keys.iter().map(|k| text_w(tr(k)) + 11).sum::<i32>() + 1;
                assert!(w <= CFG_W - CFG_LABEL, "{lang:?} {keys:?}: {w}");
            }
        }
        assert!(ui.song.patterns[id].is_none(), "dibujar no crea el pattern");

        // Un clic en lo que ya está elegido no toca nada (ni crea el pattern).
        for cfg in [Cfg::Part(0), Cfg::Length(0), Cfg::Speed(DEFAULT_SPEED), Cfg::PerTrack(true), Cfg::Change(CHANGE_END), Cfg::Row(3)] {
            ui.cfg_apply(id, cfg, false);
        }
        assert!(ui.song.patterns[id].is_none());
        // Las llaves ponen el valor directamente.
        ui.cfg_apply(id, Cfg::Part(3), false);
        ui.cfg_apply(id, Cfg::Speed(6), false);
        ui.cfg_apply(id, Cfg::Change(CHANGE_BEAT), false);
        let p = ui.song.pat(id);
        assert_eq!((p.part, p.speed, p.change, p.start), (3, 6, CHANGE_BEAT, START_FIRST));
        // La velocidad, con la escala por pista, es la de todas las pistas.
        assert!(p.per_track && p.tracks.iter().all(|seq| seq.speed == 6));
        assert_eq!(ui.shown_speed(id), Some(6));
        // Si después una pista va a la suya, la llave no muestra ninguna; elegir una las empareja.
        ui.pat_mut(id).tracks[3].speed = 2;
        assert_eq!(ui.shown_speed(id), None);
        ui.cfg_apply(id, Cfg::Speed(6), false);
        assert_eq!(ui.shown_speed(id), Some(6));
        // El largo: en automático dura lo que su pista más larga; + y - parten de ahí.
        assert_eq!((ui.song.pat(id).length, ui.auto_length(id)), (0, DEFAULT_LENGTH as i32));
        ui.cfg_apply(id, Cfg::LengthStep(1), false);
        assert_eq!(ui.song.pat(id).length, DEFAULT_LENGTH as u16 + 1);
        ui.cfg_apply(id, Cfg::LengthStep(1), true);
        assert_eq!(ui.song.pat(id).length, DEFAULT_LENGTH as u16 + 17, "con ⌘, de a 16");
        ui.cfg_apply(id, Cfg::Length(64), false);
        ui.cfg_apply(id, Cfg::LengthStep(-1), true);
        assert_eq!(ui.song.pat(id).length, 48);
        // Por debajo de 1 vuelve a automático; el botón AUTO, también.
        ui.cfg_apply(id, Cfg::Length(16), false);
        ui.step_length(id, -16);
        assert_eq!(ui.song.pat(id).length, 0);
        ui.cfg_apply(id, Cfg::Length(128), false);
        ui.cfg_apply(id, Cfg::Length(0), false);
        assert_eq!(ui.song.pat(id).length, 0);
        ui.step_length(id, 1000);
        assert_eq!(ui.song.pat(id).length, STEPS as u16, "hasta el máximo");
        // Con la escala por pattern no hay automático: el mínimo es 1 y AUTO no se puede elegir.
        ui.cfg_apply(id, Cfg::Length(32), false);
        ui.cfg_apply(id, Cfg::PerTrack(false), false);
        assert!(!ui.song.pat(id).per_track);
        let zones = ui.draw_cfg(&mut c, 100, 200, id, None);
        assert!(!zones.iter().any(|(_, z)| *z == Cfg::Length(0)));
        ui.cfg_apply(id, Cfg::Length(0), false);
        ui.step_length(id, -1000);
        assert_eq!(ui.song.pat(id).length, 1);
        // La rueda y las flechas pasan al valor de al lado, sin dar la vuelta.
        ui.cfg_nudge(id, Cfg::Part(0).row(), 1, false);
        assert_eq!(ui.song.pat(id).part, 3, "ya estaba en la última");
        ui.cfg_nudge(id, Cfg::Part(0).row(), -1, false);
        ui.cfg_nudge(id, Cfg::Speed(0).row(), -1, false);
        ui.cfg_nudge(id, Cfg::Change(0).row(), 1, false);
        ui.cfg_nudge(id, Cfg::PerTrack(true).row(), -1, false);
        ui.cfg_nudge(id, Cfg::Length(0).row(), 1, true);
        let p = ui.song.pat(id);
        assert_eq!((p.part, p.speed, p.change, p.start, p.per_track, p.length), (2, 5, CHANGE_NOW, START_FIRST, true, 17));
        assert!(p.tracks.iter().all(|seq| seq.speed == 5));
    }

    #[test]
    fn the_grid_sets_part_rules_names_and_the_chain() {
        let mut ui = ui();
        key(&mut ui, KeyCode::Tab);
        assert_eq!(ui.gui.view, View::Patterns);
        key(&mut ui, KeyCode::Down);
        key(&mut ui, KeyCode::Right);
        let id = PATTERNS + 1; // B02
        assert_eq!(ui.gui.patterns.cursor, id);
        // Por defecto todos usan la part 1; acá se cambia.
        assert_eq!(ui.song.pat(id).part, 0);
        key(&mut ui, KeyCode::Char('3'));
        assert_eq!(ui.song.pat(id).part, 2);
        assert_eq!(ui.song.part_of(id), PARTS + 2, "las parts son del banco");
        key(&mut ui, KeyCode::Char('c'));
        assert_eq!((ui.song.pat(id).change, ui.song.pat(id).start), (CHANGE_BAR, START_FIRST));
        // Nombre: mientras se escribe, las letras no son atajos.
        key(&mut ui, KeyCode::Char('r'));
        assert!(tele_ui::MachineUi::captures_keys(&ui));
        for c in "ps 1".chars() {
            key(&mut ui, KeyCode::Char(c));
        }
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.song.names[id], "PS 1");
        assert_eq!(ui.gui.view, View::Patterns);
        // Cadena: shift+enter agrega; repetir suma vueltas.
        shift(&mut ui, KeyCode::Enter);
        shift(&mut ui, KeyCode::Enter);
        key(&mut ui, KeyCode::Left);
        shift(&mut ui, KeyCode::Enter);
        assert_eq!(ui.song.chain, vec![(id as u16, 2), (id as u16 - 1, 1)]);
        assert!(ui.song.chain_on);
        key(&mut ui, KeyCode::Backspace);
        key(&mut ui, KeyCode::Backspace);
        assert!(ui.song.chain.is_empty() && !ui.song.chain_on);
        // Más bancos, y esc vuelve.
        key(&mut ui, KeyCode::Char('b'));
        assert_eq!(ui.song.banks, DEFAULT_BANKS + 1);
        // `r` abrió el cajón: esc lo cierra, y el siguiente vuelve.
        assert!(ui.gui.patterns.drawer);
        key(&mut ui, KeyCode::Esc);
        assert!(!ui.gui.patterns.drawer && ui.gui.view == View::Patterns);
        key(&mut ui, KeyCode::Esc);
        assert_eq!(ui.gui.view, View::Main);
    }

    #[test]
    fn a_click_opens_the_drawer_beside_the_pattern_and_save_closes_it() {
        let mut ui = ui();
        key(&mut ui, KeyCode::Tab);
        let host = HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let mut c = Canvas::new(1456, 900);
        ui.draw_patterns(&mut c, 40, &host);
        // Cerrado, no hay ficha; la rejilla ocupa todo el ancho.
        assert!(!ui.gui.patterns.hits.iter().any(|(_, h)| matches!(h, PHit::Cfg(_) | PHit::Save)));
        let cell = |ui: &TeletrackUi, id: usize| ui.gui.patterns.hits.iter().find(|(_, h)| *h == PHit::Cell(id)).map(|(r, _)| *r).unwrap();
        assert!(cell(&ui, 15).x + cell(&ui, 15).w > 1456 - 60);
        let press = |ui: &mut TeletrackUi, r: Rect| ui.patterns_mouse(MouseEvent { x: r.x + r.w / 2, y: r.y + r.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        // Un clic en el último de la fila: el cajón sale a la izquierda y no lo tapa.
        let last = cell(&ui, 15);
        press(&mut ui, last);
        assert!(ui.gui.patterns.drawer && ui.gui.patterns.cursor == 15);
        ui.draw_patterns(&mut c, 40, &host);
        let drawer = |ui: &TeletrackUi| ui.gui.patterns.hits.iter().find(|(_, h)| *h == PHit::Drawer).map(|(r, _)| *r).unwrap();
        assert!(drawer(&ui).x + drawer(&ui).w < last.x);
        // El segundo clic sigue cayendo en el pattern: lo elige para tocar.
        press(&mut ui, last);
        assert!(ui.gui.patterns.last_click.is_none(), "fue un doble clic");
        // Lo que el cajón tapa no recibe el clic.
        let first = cell(&ui, 0);
        press(&mut ui, first);
        assert_eq!(ui.gui.patterns.cursor, 15);
        // Cerrado con esc, un clic en el primero lo saca a la derecha.
        key(&mut ui, KeyCode::Esc);
        ui.draw_patterns(&mut c, 40, &host);
        press(&mut ui, first);
        ui.draw_patterns(&mut c, 40, &host);
        assert!(drawer(&ui).x > first.x + first.w);
        // Guardar deja lo hecho y lo cierra.
        let part = ui.gui.patterns.hits.iter().find(|(_, h)| *h == PHit::Cfg(Cfg::Part(2))).map(|(r, _)| *r).unwrap();
        press(&mut ui, part);
        let save = ui.gui.patterns.hits.iter().find(|(_, h)| *h == PHit::Save).map(|(r, _)| *r).unwrap();
        press(&mut ui, save);
        assert!(!ui.gui.patterns.drawer);
        assert_eq!(ui.song.pat(0).part, 2);
    }

    #[test]
    fn a_bank_takes_a_name_typed_after_shift_r_or_a_click_on_its_letter() {
        let mut ui = ui();
        ui.gui.view = View::Patterns;
        ui.gui.patterns.cursor = PATTERNS + 2; // banco B
        shift(&mut ui, KeyCode::Char('R'));
        for c in "dnb y algo más".chars() {
            key(&mut ui, KeyCode::Char(c));
        }
        assert!(tele_ui::MachineUi::captures_keys(&ui), "escribiendo, las teclas son del nombre");
        key(&mut ui, KeyCode::Enter);
        assert_eq!((ui.song.bank_names[1].as_str(), ui.song.banks), ("DNB Y AL", DEFAULT_BANKS), "ocho letras, y la b no agregó un banco");
        // Esc lo deja como estaba; vacío vuelve a ser sólo la letra.
        ui.start_bank_rename(1);
        key(&mut ui, KeyCode::Backspace);
        key(&mut ui, KeyCode::Esc);
        assert_eq!(ui.song.bank_names[1], "DNB Y AL");
        // Dos clics en la letra lo abren y uno en un pattern lo deja puesto.
        ui.gui.patterns.hits = vec![(Rect { x: 0, y: 0, w: 10, h: 10 }, PHit::Bank(0)), (Rect { x: 20, y: 0, w: 10, h: 10 }, PHit::Cell(0))];
        let down = |ui: &mut TeletrackUi, x| {
            ui.patterns_mouse(MouseEvent { x, y: 5, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.patterns_mouse(MouseEvent { x, y: 5, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        down(&mut ui, 5);
        assert_eq!((ui.gui.patterns.bank_sel, ui.gui.patterns.typing()), (Some(0), false), "uno solo elige el banco");
        down(&mut ui, 5);
        key(&mut ui, KeyCode::Char('x'));
        down(&mut ui, 25);
        assert_eq!((ui.song.bank_names[0].as_str(), ui.gui.patterns.bank_rename.is_none()), ("X", true));
    }

    #[test]
    fn a_pattern_takes_a_colour_from_its_sheet_and_the_pads_of_a_surface_show_it() {
        use tele_ui::{MachineUi, PadLight, SurfacePad};
        let mut ui = ui();
        let mut c = Canvas::new(1456, 900);
        ui.open_patterns();
        ui.gui.patterns.cursor = 2;
        ui.gui.patterns.drawer = true;
        ui.draw_patterns(&mut c, 40, &HostView { playing: false, tempo: 120.0, beat: 0.0 });
        let swatch = ui.gui.patterns.hits.iter().find(|(_, h)| *h == PHit::Cfg(Cfg::Color(1))).map(|(r, _)| *r).expect("la pastilla del rojo");
        ui.patterns_mouse(MouseEvent { x: swatch.cx(), y: swatch.y + 4, kind: MouseKind::Down, command: false, shift: false, alt: false });
        assert_eq!((ui.song.colors[2], ui.song.patterns[2].is_some(), ui.pattern_hue(2)), (1, true, tele_ui::PAD_COLORS[1].1));
        // En una grilla de 8 × 5: una fila por banco; el que está elegido,
        // encendido; el que tiene color, a media luz con su color.
        let pads = ui.surface_pads(8, 5);
        assert_eq!(pads.len(), 40);
        assert_eq!((pads[0], pads[2], pads[3]), (SurfacePad { color: 0, light: PadLight::On }, SurfacePad { color: 1, light: PadLight::Dim }, SurfacePad::default()));
        // Las flechas la corren: a los patterns 9-16 y un banco más abajo.
        ui.surface_scroll(1, 1, 8, 5);
        assert_eq!(ui.gui.surface_at, (1, 8));
        ui.song.colors[PATTERNS + 9] = 4;
        assert_eq!(ui.surface_pads(8, 5)[1].color, 4);
        ui.surface_scroll(-1, -1, 8, 5);
        ui.surface_scroll(-1, -1, 8, 5);
        assert_eq!(ui.gui.surface_at, (0, 0));
        // Al llegar desde la superficie quedan en la fila del que suena, la
        // primera, aunque sea el último banco.
        let last = (ui.song.banks - 1) * PATTERNS;
        ui.shared.pattern.store((last + 10) as i32, std::sync::atomic::Ordering::Relaxed);
        ui.surface_locate(8, 5);
        assert_eq!((ui.surface_window(8), ui.gui.patterns.cursor), ((ui.song.banks - 1, 8), last + 10));
        assert_eq!(ui.surface_pads(8, 5)[2].light, PadLight::On);
        assert!(ui.surface_pads(8, 5)[8..].iter().all(|p| p.light == PadLight::Off));
        ui.shared.pattern.store(0, std::sync::atomic::Ordering::Relaxed);
        ui.surface_locate(8, 5);
        // Vaciar el pattern le saca el color; mover el banco se lo lleva.
        ui.move_bank(0, 1);
        assert_eq!((ui.song.colors[2], ui.song.colors[PATTERNS + 2]), (0, 1));
        ui.clear_pattern(PATTERNS + 2);
        assert_eq!(ui.song.colors[PATTERNS + 2], 0);
    }

    #[test]
    fn the_knobs_and_the_fader_of_a_surface_move_the_tile_knobs_and_the_crossfader() {
        use tele_ui::MachineUi;
        let mut ui = ui();
        assert_eq!(ui.surface_knob(0), None);
        ui.assign_macro(0, Some((2, Param::Vol)));
        ui.set_surface_knob(0, 100);
        assert_eq!((ui.part().tracks[2].params[Param::Vol as usize], ui.surface_knob(0)), (100, Some(100)));
        // Un parámetro con otro recorrido lo usa entero.
        ui.assign_macro(1, Some((2, Param::Ptch)));
        let info = Param::Ptch.info();
        ui.set_surface_knob(1, 127);
        assert_eq!((ui.part().tracks[2].params[Param::Ptch as usize], ui.surface_knob(1)), (info.max, Some(127)));
        ui.set_surface_knob(1, 0);
        assert_eq!(ui.part().tracks[2].params[Param::Ptch as usize], info.min);
        assert!(ui.surface_fader(90));
        assert_eq!(ui.xfade(), 90);
    }

    #[test]
    fn deleting_a_bank_takes_its_row_away_and_the_ones_below_move_up() {
        let mut ui = ui();
        ui.gui.view = View::Patterns;
        // B y C con nombre, un pattern y una part propia; la cadena pasa por los dos.
        ui.song.bank_names[1] = "DNB".into();
        ui.song.bank_names[2] = "DUB".into();
        ui.pat_mut(PATTERNS + 2).tracks[0].trigs[0].on = true;
        ui.pat_mut(2 * PATTERNS + 5).tracks[0].trigs[3].on = true;
        ui.song.names[2 * PATTERNS + 5] = "DOS".into();
        ui.set_part_param(2 * PARTS + 1, 0, Param::Ptch, 70);
        ui.set_chain(&[(PATTERNS + 2, 1), (2 * PATTERNS + 5, 2)], false);
        ui.gui.patterns.cursor = PATTERNS + 2;
        ui.delete_bank();
        assert_eq!(ui.song.bank_names[1], "DNB", "una sola vez no hace nada");
        ui.gui.patterns.drawer = true;
        ui.delete_bank();
        assert!(!ui.gui.patterns.drawer, "la ficha del pattern que se fue se cierra");
        // C quedó en el lugar de B, con todo lo suyo; las letras no se corren.
        assert_eq!((ui.song.bank_names[1].as_str(), ui.song.bank_names[2].as_str()), ("DUB", ""));
        assert!(ui.song.pat(PATTERNS + 5).tracks[0].trigs[3].on && ui.song.patterns[PATTERNS + 2].is_none());
        assert_eq!(ui.song.names[PATTERNS + 5], "DOS");
        assert_eq!(ui.song.part(PARTS + 1).tracks[0].params[Param::Ptch as usize], 70);
        assert_eq!(ui.song.chain, vec![((PATTERNS + 5) as u16, 2)]);
        // Siguen los 16 de siempre (el último, vacío) y el cursor no se movió de fila.
        assert_eq!(ui.song.banks, DEFAULT_BANKS);
        assert!(crate::bank::is_empty(&ui.song, DEFAULT_BANKS - 1));
        assert_eq!(ui.gui.patterns.cursor, PATTERNS + 2);
        // Con un banco de más, la fila además desaparece.
        ui.add_bank();
        ui.gui.patterns.cursor = 0;
        ui.delete_bank();
        ui.delete_bank();
        assert_eq!((ui.song.banks, ui.song.bank_names[0].as_str()), (DEFAULT_BANKS, "DUB"));
    }

    #[test]
    fn dragging_a_bank_by_its_letter_moves_the_whole_row_and_the_letters_stay() {
        let mut ui = ui();
        ui.gui.view = View::Patterns;
        // B con nombre y un pattern, D con otro; la cadena pasa por los dos.
        ui.song.bank_names[1] = "DNB".into();
        ui.pat_mut(PATTERNS + 2).tracks[0].trigs[0].on = true;
        ui.pat_mut(3 * PATTERNS).tracks[0].trigs[5].on = true;
        ui.set_pattern_part(PATTERNS + 2, 1);
        ui.set_part_param(PARTS + 1, 0, Param::Ptch, 70);
        ui.song.names[PATTERNS + 2] = "UNO".into();
        ui.set_chain(&[(PATTERNS + 2, 1), (3 * PATTERNS, 2)], false);
        ui.select_pattern(PATTERNS + 2);
        ui.shared.pattern.store((PATTERNS + 2) as i32, std::sync::atomic::Ordering::Relaxed);
        ui.gui.patterns.cursor = 3 * PATTERNS;
        // Las filas, como las deja el dibujo: de 40 de alto desde y = 100.
        ui.gui.patterns.rows_at = (100, 40, 0, 16);
        ui.gui.patterns.hits = (0..16).map(|b| (Rect { x: 0, y: 100 + b * 40, w: 30, h: 37 }, PHit::Bank(b as usize))).collect();
        let mouse = |ui: &mut TeletrackUi, kind, y| ui.patterns_mouse(MouseEvent { x: 10, y, kind, command: false, shift: false, alt: false });
        // B (fila 1) arrastrado hasta la fila de D (3).
        mouse(&mut ui, MouseKind::Down, 150);
        mouse(&mut ui, MouseKind::Move, 200);
        mouse(&mut ui, MouseKind::Move, 235);
        assert_eq!(ui.gui.patterns.bank_drag.map(|d| d.2), Some(Some(3)));
        mouse(&mut ui, MouseKind::Up, 235);
        assert!(ui.gui.patterns.bank_rename.is_none(), "arrastrar no abre el nombre");
        // B quedó en D; C y D subieron uno.
        assert_eq!((ui.song.bank_names[1].as_str(), ui.song.bank_names[3].as_str()), ("", "DNB"));
        assert!(ui.song.patterns[PATTERNS + 2].is_none() && ui.song.pat(3 * PATTERNS + 2).tracks[0].trigs[0].on);
        assert_eq!(ui.song.names[3 * PATTERNS + 2], "UNO");
        assert!(ui.song.pat(2 * PATTERNS).tracks[0].trigs[5].on, "D pasó a C");
        // Su part viajó con él, y lo que suena, la cadena y el cursor lo siguen.
        assert_eq!(ui.song.part(ui.song.part_of(3 * PATTERNS + 2)).tracks[0].params[Param::Ptch as usize], 70);
        assert_eq!(ui.pattern_index(), 3 * PATTERNS + 2);
        assert_eq!(ui.song.chain, vec![((3 * PATTERNS + 2) as u16, 1), ((2 * PATTERNS) as u16, 2)]);
        assert_eq!(ui.gui.patterns.cursor, 2 * PATTERNS);
        // De vuelta para arriba: queda todo como al principio.
        mouse(&mut ui, MouseKind::Down, 230);
        mouse(&mut ui, MouseKind::Move, 150);
        mouse(&mut ui, MouseKind::Up, 150);
        assert_eq!(ui.song.bank_names[1], "DNB");
        assert!(ui.song.pat(PATTERNS + 2).tracks[0].trigs[0].on && ui.song.pat(3 * PATTERNS).tracks[0].trigs[5].on);
        // Dos clics sin mover abren el nombre.
        for kind in [MouseKind::Down, MouseKind::Up, MouseKind::Down, MouseKind::Up] {
            mouse(&mut ui, kind, 150);
        }
        assert_eq!(ui.gui.patterns.bank_rename.as_ref().map(|r| r.0), Some(1));
    }

    fn click(ui: &mut TeletrackUi, id: usize, shift: bool, command: bool) {
        ui.pick_pattern(id, shift, command);
    }

    #[test]
    fn the_title_names_the_picked_patterns_with_ranges() {
        let b = PATTERNS; // B01
        assert_eq!(selection_label(&[b + 8]), "B09");
        assert_eq!(selection_label(&(b..b + 10).collect::<Vec<_>>()), "B01-B10");
        assert_eq!(selection_label(&[b, b + 3, b + 5, b + 6, b + 7, b + 8, b + 9]), "B01,B04,B06-10");
        assert_eq!(selection_label(&[0, 1, 4]), "A01-02,A05");
    }

    #[test]
    fn shift_picks_a_range_and_command_picks_one_by_one_in_a_single_bank() {
        let mut ui = ui();
        key(&mut ui, KeyCode::Tab);
        let b = PATTERNS;
        click(&mut ui, b, false, false);
        click(&mut ui, b + 3, true, false);
        assert_eq!(ui.pattern_targets(), vec![b, b + 1, b + 2, b + 3]);
        // ⌘ saca uno y suma otro.
        click(&mut ui, b + 1, false, true);
        click(&mut ui, b + 9, false, true);
        assert_eq!(ui.pattern_targets(), vec![b, b + 2, b + 3, b + 9]);
        // Shift sigue desde el último que se tocó.
        click(&mut ui, b + 11, true, false);
        assert_eq!(ui.pattern_targets(), vec![b + 9, b + 10, b + 11]);
        // Otro banco no se suma: empieza de nuevo con ese.
        click(&mut ui, 2, false, true);
        assert_eq!(ui.pattern_targets(), vec![2]);
        click(&mut ui, b + 5, true, false);
        assert_eq!(ui.pattern_targets(), vec![b + 5]);
        // Un clic solo, o las flechas, dejan uno; esc también (y no se va de la vista).
        click(&mut ui, b + 6, true, false);
        assert_eq!(ui.pattern_targets().len(), 2);
        key(&mut ui, KeyCode::Esc);
        assert_eq!((ui.pattern_targets(), ui.gui.view), (vec![b + 6], View::Patterns));
    }

    #[test]
    fn the_sheet_changes_every_picked_pattern_at_once() {
        let mut ui = ui();
        key(&mut ui, KeyCode::Tab);
        let b = PATTERNS;
        click(&mut ui, b + 2, false, false);
        click(&mut ui, b + 4, true, false);
        click(&mut ui, b + 9, false, true);
        let picked = [b + 2, b + 3, b + 4, b + 9];
        ui.pat_mut(b + 9).length = 20;
        ui.cfg_apply_all(Cfg::Part(2), false);
        ui.cfg_apply_all(Cfg::Change(CHANGE_BEAT), false);
        ui.cfg_apply_all(Cfg::LengthStep(1), false);
        key(&mut ui, KeyCode::Char('0'));
        for id in picked {
            let p = ui.song.pat(id);
            assert_eq!((p.part, p.change, p.speed), (2, CHANGE_BEAT, DEFAULT_SPEED + 1), "{}", pattern_label(id));
        }
        // El largo, de a un paso desde el de cada uno.
        assert_eq!(ui.song.pat(b + 2).length, DEFAULT_LENGTH as u16 + 1);
        assert_eq!(ui.song.pat(b + 9).length, 21);
        assert!(ui.song.patterns[b + 5].is_none() && ui.song.patterns[b + 1].is_none(), "los demás no se tocan");
        // Con varios, el título los nombra.
        let mut c = Canvas::new(1400, 800);
        ui.draw_patterns(&mut c, 40, &HostView { playing: false, tempo: 120.0, beat: 0.0 });
        assert_eq!(selection_label(&ui.pattern_targets()), "B03-05,B10");
        // shift+enter los encadena, una vuelta cada uno, y enciende la cadena.
        shift(&mut ui, KeyCode::Enter);
        assert_eq!(ui.song.chain, picked.iter().map(|&id| (id as u16, 1)).collect::<Vec<_>>());
        assert!(ui.song.chain_on);
        assert_eq!(ui.pattern_targets(), vec![picked[0]], "y deja de elegirlos");
        // shift+⌫ la vacía de una vez, y se apaga; el botón hace lo mismo.
        shift(&mut ui, KeyCode::Backspace);
        assert!(ui.song.chain.is_empty() && !ui.song.chain_on);
        shift(&mut ui, KeyCode::Enter);
        ui.gui.patterns.drawer = true;
        ui.draw_patterns(&mut c, 40, &HostView { playing: false, tempo: 120.0, beat: 0.0 });
        let clear = ui.gui.patterns.hits.iter().find(|(_, h)| *h == PHit::ChainClear).map(|(r, _)| *r).expect("el botón");
        ui.patterns_mouse(MouseEvent { x: clear.cx(), y: clear.y + 4, kind: MouseKind::Down, command: false, shift: false, alt: false });
        assert!(ui.song.chain.is_empty() && !ui.song.chain_on);
    }

    #[test]
    fn copy_paste_and_clear_work_on_the_pattern_under_the_cursor() {
        let mut ui = ui();
        ui.set_trig(2, 7, true);
        key(&mut ui, KeyCode::Tab);
        cmd(&mut ui, KeyCode::Char('c'));
        key(&mut ui, KeyCode::Right);
        cmd(&mut ui, KeyCode::Char('v'));
        assert!(ui.song.pat(1).tracks[2].trigs[7].on);
        shift(&mut ui, KeyCode::Delete);
        assert!(ui.song.patterns[1].is_none());
        assert!(ui.song.pat(0).tracks[2].trigs[7].on);
    }
}
