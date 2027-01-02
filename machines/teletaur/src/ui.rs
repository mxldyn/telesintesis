//! Mitad de UI: dueña de los patterns. Cada cambio hace una copia del que toca
//! y se la manda entera al hilo de audio; lo demás se comparte, así la foto
//! para deshacer son sólo punteros.

use crate::file::{self, Settings};
use crate::gui::Gui;
use crate::model::*;
use crate::presets::{self, Preset};
use crate::{Back, Cmd, Shared, old};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyEvent, KeyEventKind};
use ratatui::layout::Rect as Area;
use ratatui::widgets::Paragraph;
use rtrb::{Consumer, Producer};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_ui::i18n::t;
use tele_ui::{HostView, MachineUi, PadLight, SurfacePad, TileIo};

/// CC que mueven las ocho perillas de la miniatura.
pub const CC_PARAMS: [u8; 8] = [70, 71, 72, 73, 74, 75, 76, 77];

thread_local! {
    /// El pattern copiado. Es uno para todas las teletaur (sus ventanas corren
    /// en el mismo hilo), así se pega también en otra: lleva su sonido y las
    /// perillas de la miniatura.
    pub(crate) static COPIED: std::cell::RefCell<Option<Arc<Pattern>>> = const { std::cell::RefCell::new(None) };
}

/// Lo que se deshace.
struct UndoSnap {
    patterns: Vec<Arc<Pattern>>,
    mute: bool,
    channel: u8,
    input: (u8, u8),
}

/// Quién sostiene una nota.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Holder {
    Key(char),
    Mouse,
    Pad(usize),
    /// Un paso que se está escuchando.
    Step,
}

/// Lo que tiene una nota además de sus valores fijados.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Field {
    Note,
    Vel,
    Len,
    Micro,
}

pub struct TeletaurUi {
    tx: Producer<Cmd>,
    back: Consumer<Back>,
    pub(crate) shared: Arc<Shared>,
    pub(crate) patterns: Vec<Arc<Pattern>>,
    pub(crate) mute: bool,
    /// El canal MIDI que la toca (0 = ninguno).
    pub(crate) channel: u8,
    /// Las entradas que van al filtro, desde 1 (0 = ninguna).
    pub(crate) input: (u8, u8),
    /// Lo que se puede conectar a la entrada y si está puesto: lo dice el host.
    pub(crate) sources: Vec<(String, bool)>,
    /// Lo elegido de esa lista, para el host (vacío = desconectar).
    pub(crate) wanted: Option<String>,
    /// El pattern a la vista: el que suena.
    pattern: usize,
    /// El último que publicó el hilo de audio.
    seen: i32,
    /// El paso con el cursor, y si las perillas lo editan a él (p-locks).
    pub(crate) step: usize,
    pub(crate) hold: bool,
    pub(crate) run: bool,
    pub(crate) rec: bool,
    pub(crate) fill: bool,
    /// Lo grabado cae justo en el paso.
    pub(crate) quantize: bool,
    /// Tónica (0 = sin escala) y escala del teclado y del roll.
    pub(crate) key: u8,
    pub(crate) scale: u8,
    /// Octava del teclado.
    pub(crate) octave: u8,
    /// La última nota puesta: la que sigue nace igual.
    pub(crate) last: (u8, u8, u8),
    pub(crate) own: Vec<Preset>,
    pub(crate) factory: Vec<Preset>,
    preset_path: Option<PathBuf>,
    clip: Option<Trig>,
    pub(crate) message: String,
    /// Las notas sostenidas.
    pub(crate) held: Vec<(Holder, u8)>,
    pub(crate) gui: Gui,
}

impl TeletaurUi {
    pub(crate) fn new(tx: Producer<Cmd>, back: Consumer<Back>, shared: Arc<Shared>) -> Self {
        let s = Settings::default();
        Self {
            tx,
            back,
            shared,
            patterns: presets::blank_patterns(),
            mute: s.mute,
            channel: s.channel,
            input: s.input,
            sources: Vec::new(),
            wanted: None,
            pattern: 0,
            seen: 0,
            step: 0,
            hold: false,
            run: true,
            rec: false,
            fill: false,
            quantize: true,
            key: 0,
            scale: 0,
            octave: 2,
            last: (FIRST_NOTE, 100, FIRST_LEN),
            own: Vec::new(),
            factory: presets::factory(),
            preset_path: presets::user_file(),
            clip: None,
            message: String::new(),
            held: Vec::new(),
            gui: Gui::default(),
        }
    }

    pub(crate) fn patterns(&self) -> Vec<Arc<Pattern>> {
        self.patterns.clone()
    }

    pub(crate) fn send(&mut self, cmd: Cmd) {
        self.poll();
        if self.tx.push(cmd).is_err() {
            self.message = t("tf.busy").into();
        }
    }

    /// Lee lo que mandó el hilo de audio: libera memoria, escribe lo grabado y
    /// sigue al pattern que suena.
    pub(crate) fn poll(&mut self) {
        while let Ok(b) = self.back.pop() {
            match b {
                Back::Pattern(_) => {}
                Back::On { pattern, step, micro, note, vel, accent, tied } => {
                    let micro = if self.quantize { 0 } else { micro };
                    let before = self.gui.take.replace((pattern, step, note));
                    self.edit_pattern_of(pattern, |p| {
                        // Tocada sin soltar la anterior: esa liga con esta.
                        if let Some((_, from, _)) = before.filter(|b| tied && b.0 == pattern && b.1 != step) {
                            p.trigs[from].slide = p.trigs[from].is_note();
                        }
                        let locks = p.trigs[step].locks;
                        p.trigs[step] = Trig { vel: vel.max(1), micro, accent, locks, ..Trig::note(note) };
                    });
                }
                Back::Off { note, steps } => {
                    // Con otra encima, ésta ya tiene su slide.
                    let Some((pattern, step, _)) = self.gui.take.take_if(|t| t.2 == note) else { continue };
                    let steps = if self.quantize { steps.round().max(0.75) } else { steps };
                    self.edit_pattern_of(pattern, |p| p.trigs[step].len = len_from_steps(steps));
                }
            }
        }
        let now = self.shared.pattern.load(Ordering::Relaxed);
        if now != self.seen {
            self.seen = now;
            self.show_pattern((now.max(0) as usize).min(PATTERNS - 1));
        }
    }

    // ---------- lo que se ve ----------

    pub(crate) fn pattern_index(&self) -> usize {
        self.pattern
    }

    pub(crate) fn pat(&self) -> &Pattern {
        &self.patterns[self.pattern]
    }

    pub(crate) fn trig(&self, step: usize) -> &Trig {
        &self.pat().trigs[step]
    }

    pub(crate) fn length(&self) -> usize {
        self.pat().len()
    }

    pub(crate) fn queued(&self) -> Option<usize> {
        usize::try_from(self.shared.queued.load(Ordering::Relaxed)).ok()
    }

    /// Por dónde va, en pasos con su fracción.
    pub(crate) fn pos(&self) -> Option<f32> {
        Some(f32::from_bits(self.shared.pos.load(Ordering::Relaxed))).filter(|p| *p >= 0.0)
    }

    /// La nota que suena.
    pub(crate) fn sounding(&self) -> Option<u8> {
        u8::try_from(self.shared.note.load(Ordering::Relaxed)).ok()
    }

    /// El corte que se oye, con su envolvente, mientras suena algo.
    pub(crate) fn cutoff_now(&self) -> Option<f32> {
        Some(f32::from_bits(self.shared.cutoff.load(Ordering::Relaxed))).filter(|hz| *hz > 0.0)
    }

    /// Lo que muestra (y edita) una perilla: con un paso tomado, su lock.
    pub fn value(&self, p: Param) -> u8 {
        let locks = if self.hold && p.lockable() { &self.trig(self.step).locks } else { &EMPTY_LOCKS };
        resolve(&self.pat().values, locks, p)
    }

    /// El valor, escrito como se lee.
    pub(crate) fn shown(&self, p: Param, v: u8) -> String {
        p.show(v, self.value(Param::Lsyn) != 0)
    }

    pub(crate) fn locked(&self, p: Param) -> bool {
        self.hold && self.trig(self.step).locks[p as usize] != NO_LOCK
    }

    // ---------- cambios ----------

    pub(crate) fn edit_pattern_of(&mut self, id: usize, f: impl FnOnce(&mut Pattern)) {
        let mut p = (*self.patterns[id]).clone();
        f(&mut p);
        if p != *self.patterns[id] {
            self.put_pattern(id, Arc::new(p));
        }
    }

    pub(crate) fn put_pattern(&mut self, id: usize, p: Arc<Pattern>) {
        self.patterns[id] = Arc::clone(&p);
        self.send(Cmd::Pattern(id, p));
    }

    pub(crate) fn edit_pattern(&mut self, f: impl FnOnce(&mut Pattern)) {
        self.edit_pattern_of(self.pattern, f);
    }

    pub(crate) fn edit_trig(&mut self, step: usize, f: impl FnOnce(&mut Trig)) {
        self.edit_pattern(|p| f(&mut p.trigs[step]));
    }

    /// Cambia el sonido del pattern, sin mirar el paso tomado.
    pub fn set_param(&mut self, p: Param, v: u8) {
        if p.is_sound() {
            self.edit_pattern(|pat| pat.values[p as usize] = p.clamp(v as i32));
        }
    }

    /// Mueve una perilla: en el paso tomado si hay uno, o en el sonido.
    pub(crate) fn set_value(&mut self, p: Param, v: i32) {
        let v = p.clamp(v);
        if self.hold && p.lockable() {
            self.set_lock(self.step, p, v);
        } else {
            self.set_param(p, v);
        }
    }

    pub(crate) fn nudge(&mut self, p: Param, by: i32) {
        self.set_value(p, self.value(p) as i32 + by);
    }

    /// Doble clic: saca el lock del paso, o vuelve al valor de fábrica.
    pub(crate) fn reset_value(&mut self, p: Param) {
        if self.hold && p.lockable() {
            self.clear_lock(p);
        } else {
            self.set_param(p, p.default_value());
        }
    }

    /// Fija un valor en un paso. Uno vacío pasa a tener sólo locks.
    pub fn set_lock(&mut self, step: usize, p: Param, v: u8) {
        if !p.lockable() {
            return;
        }
        self.edit_trig(step, |t| {
            if t.kind == TrigKind::Off {
                *t = Trig { kind: TrigKind::Lock, ..Trig::default() };
            }
            t.locks[p as usize] = p.clamp(v as i32);
        });
    }

    pub(crate) fn clear_lock(&mut self, p: Param) {
        self.edit_trig(self.step, |t| t.locks[p as usize] = NO_LOCK);
    }

    // ---------- las perillas de la miniatura ----------

    /// A qué está asignada cada una, en el pattern a la vista.
    pub(crate) fn macros(&self) -> &Macros {
        &self.pat().macros
    }

    /// Asigna una perilla (`None` = la libera). Un parámetro va en una sola:
    /// la que lo tenía lo suelta.
    pub(crate) fn assign_macro(&mut self, knob: usize, to: Option<Param>) {
        self.edit_pattern(|p| {
            for m in &mut p.macros {
                if to.is_some() && *m == to {
                    *m = None;
                }
            }
            p.macros[knob] = to;
        });
    }

    /// Qué perilla de la miniatura mueve ese parámetro.
    pub(crate) fn macro_of(&self, p: Param) -> Option<usize> {
        self.macros().iter().position(|m| *m == Some(p))
    }

    /// Cambia el pattern a la vista. Una perilla de la miniatura agarrada se
    /// suelta: en el nuevo puede mover otra cosa.
    fn show_pattern(&mut self, id: usize) {
        if id == self.pattern {
            return;
        }
        if matches!(self.gui.drag, Some(crate::gui::Drag::Macro(..))) {
            self.gui.drag = None;
        }
        self.pattern = id;
        self.remember_last();
        self.show_notes();
    }

    /// Las notas nuevas nacen como las que ya tiene el pattern.
    fn remember_last(&mut self) {
        if let Some(t) = self.pat().trigs.iter().find(|t| t.is_note()) {
            self.last = (t.note, t.vel, t.len);
        }
    }

    // ---------- la máquina ----------

    pub fn set_mute(&mut self, on: bool) {
        self.mute = on;
        self.send(Cmd::Mute(on));
    }

    /// El canal MIDI que la toca: de 1 a 16, o 0 para ninguno.
    pub fn set_channel(&mut self, channel: i32) {
        self.channel = channel.clamp(0, CHANNELS as i32) as u8;
        self.send(Cmd::Channel(self.channel));
    }

    /// Las entradas de audio que van al filtro, desde 1 (0 = ninguna).
    pub fn set_input(&mut self, l: u8, r: u8) {
        self.input = (l, r);
        self.send(Cmd::Input(l, r));
    }

    // ---------- pasos ----------

    /// Una nota en un paso, con lo que sólo tiene esta máquina.
    pub fn set_note(&mut self, step: usize, note: u8, accent: bool, slide: bool) {
        self.put_note(step, note);
        self.edit_trig(step, |t| (t.accent, t.slide) = (accent, slide));
    }

    /// Pone una nota en un paso: como la última, y con los locks que tenía.
    pub(crate) fn put_note(&mut self, step: usize, note: u8) {
        let (_, vel, len) = self.last;
        self.edit_trig(step, |t| {
            *t = if t.is_note() { Trig { note, ..*t } } else { Trig { vel, len, locks: t.locks, ..Trig::note(note) } };
        });
        self.last.0 = note;
    }

    /// Un clic en un paso: pone una nota o lo vacía.
    pub(crate) fn set_trig(&mut self, step: usize, on: bool) {
        if !on {
            self.edit_trig(step, |t| *t = Trig::default());
        } else if !self.trig(step).is_note() {
            self.put_note(step, self.last.0);
        }
    }

    pub(crate) fn toggle_lock_trig(&mut self, step: usize) {
        self.edit_trig(step, |t| {
            *t = if t.kind == TrigKind::Lock { Trig::default() } else { Trig { kind: TrigKind::Lock, locks: t.locks, ..Trig::default() } };
        });
    }

    /// Lo que sólo tiene sentido en una nota. Sin nota, lo dice.
    fn on_note(&mut self, f: impl FnOnce(&mut Trig)) {
        if self.trig(self.step).is_note() {
            self.edit_trig(self.step, f);
        } else {
            self.message = t("ta.no_note").into();
        }
    }

    pub(crate) fn toggle_accent(&mut self) {
        self.on_note(|t| t.accent = !t.accent);
    }

    pub(crate) fn toggle_slide(&mut self) {
        self.on_note(|t| t.slide = !t.slide);
    }

    pub(crate) fn field(&self, f: Field) -> i32 {
        let t = self.trig(self.step);
        let (note, vel, len) = if t.is_note() { (t.note, t.vel, t.len) } else { self.last };
        match f {
            Field::Note => note as i32,
            Field::Vel => vel as i32,
            Field::Len => len as i32,
            Field::Micro => t.micro as i32,
        }
    }

    pub(crate) fn set_field(&mut self, f: Field, v: i32) {
        self.on_note(|t| match f {
            Field::Note => t.note = v.clamp(0, 127) as u8,
            Field::Vel => t.vel = v.clamp(1, 127) as u8,
            Field::Len => t.len = v.clamp(1, LEN_INF as i32) as u8,
            Field::Micro => t.micro = v.clamp(-MICRO_MAX as i32, MICRO_MAX as i32) as i8,
        });
        let t = self.trig(self.step);
        if t.is_note() {
            self.last = (t.note, t.vel, t.len);
        }
    }

    /// Un valor de los que son del paso (probabilidad, retrig…).
    pub(crate) fn step_value(&self, p: Param) -> u8 {
        self.trig(self.step).get(p)
    }

    /// Lo cambia. El de fábrica no se guarda.
    pub(crate) fn set_step_value(&mut self, p: Param, v: i32) {
        let v = p.clamp(v);
        self.on_note(|t| t.locks[p as usize] = if v == p.default_value() { NO_LOCK } else { v });
    }

    /// El primer paso de los que entran en los pads de una superficie: el
    /// tramo de la página a la vista o, siguiéndolo, el que suena.
    fn step_pads_from(&self, cols: usize, rows: usize) -> usize {
        let per = tele_ui::steps::block_len(cols, rows);
        let head = self.pos().filter(|_| self.gui.follow && self.gui.playing);
        head.map_or(self.gui.page * PAGE, |p| p as usize).min(self.length() - 1) / per * per
    }

    // ---------- el pattern entero ----------

    /// Lo repite a continuación, con el doble de largo.
    pub(crate) fn double(&mut self) {
        let len = self.length();
        if len * 2 > STEPS {
            self.message = t("td.full").into();
            return;
        }
        self.edit_pattern(|p| {
            p.trigs.copy_within(0..len, len);
            p.length = (len * 2) as u8;
        });
    }

    pub(crate) fn rotate(&mut self, right: bool) {
        let len = self.length();
        self.edit_pattern(|p| if right { p.trigs[..len].rotate_right(1) } else { p.trigs[..len].rotate_left(1) });
    }

    pub(crate) fn clear_steps(&mut self) {
        self.edit_pattern(|p| p.trigs = [Trig::default(); STEPS]);
    }

    pub fn select_pattern(&mut self, id: usize) {
        if id >= PATTERNS {
            return;
        }
        self.send(Cmd::SelectPattern(id));
        // Parada no hay nada que esperar: se ve ya.
        if !self.gui.playing {
            self.show_pattern(id);
        }
    }

    pub(crate) fn step_pattern(&mut self, by: i32) {
        let from = self.queued().unwrap_or(self.pattern) as i32;
        self.select_pattern((from + by).clamp(0, PATTERNS as i32 - 1) as usize);
    }

    pub(crate) fn set_run(&mut self, on: bool) {
        self.run = on;
        self.send(Cmd::Run(on));
    }

    pub(crate) fn set_rec(&mut self, on: bool) {
        self.rec = on;
        self.send(Cmd::Record(on));
    }

    pub(crate) fn set_fill(&mut self, on: bool) {
        self.fill = on;
        self.send(Cmd::Fill(on));
    }

    pub(crate) fn restart(&mut self) {
        self.send(Cmd::Restart);
    }

    // ---------- tocar ----------

    /// Una nota a mano. Con un paso tomado, además queda en el paso.
    pub(crate) fn press(&mut self, who: Holder, note: u8) {
        if self.held.iter().any(|h| h.0 == who) {
            return;
        }
        let locks = if self.hold { self.trig(self.step).locks } else { EMPTY_LOCKS };
        if self.hold {
            self.put_note(self.step, note);
        }
        self.held.push((who, note));
        self.send(Cmd::Note { note, vel: self.last.1.max(1), accent: false, locks });
    }

    pub(crate) fn lift(&mut self, who: Holder) -> bool {
        let Some(i) = self.held.iter().position(|h| h.0 == who) else { return false };
        let (_, note) = self.held.remove(i);
        if !self.held.iter().any(|h| h.1 == note) {
            self.send(Cmd::NoteOff(note));
        }
        true
    }

    pub(crate) fn lift_all(&mut self) {
        while let Some(&(who, _)) = self.held.first() {
            self.lift(who);
        }
    }

    /// Hace sonar un paso como está.
    pub(crate) fn audition(&mut self, step: usize) {
        let trig = *self.trig(step);
        if trig.is_note() {
            self.lift(Holder::Step);
            self.held.push((Holder::Step, trig.note));
            self.send(Cmd::Note { note: trig.note, vel: trig.vel, accent: trig.accent, locks: trig.locks });
        }
    }

    // ---------- copiar y pegar un paso ----------

    pub(crate) fn copy_step(&mut self) {
        self.clip = Some(*self.trig(self.step));
        self.message = t("tf.copied_step").into();
    }

    pub(crate) fn paste_step(&mut self) -> bool {
        let Some(trig) = self.clip else { return false };
        self.edit_trig(self.step, |t| *t = trig);
        true
    }

    // ---------- presets ----------

    pub(crate) fn preset_names(&self) -> Vec<(bool, String)> {
        self.factory.iter().map(|p| (false, p.name.clone())).chain(self.own.iter().map(|p| (true, p.name.clone()))).collect()
    }

    /// Pone un preset en el pattern.
    pub(crate) fn load_preset(&mut self, i: usize) {
        let Some(p) = self.factory.iter().chain(&self.own).nth(i).cloned() else { return };
        self.edit_pattern(|pat| (pat.sound, pat.values) = (Name::new(&p.name), p.values));
        self.message = format!("{} · {}", pattern_name(self.pattern), p.name);
    }

    /// Si el sonido ya no es el del preset que dice su nombre.
    pub(crate) fn preset_touched(&self) -> bool {
        let p = self.pat();
        self.factory.iter().chain(&self.own).filter(|q| q.name == p.sound.as_str()).all(|q| q.values != p.values)
    }

    pub(crate) fn read_own(&mut self) {
        if let Some(path) = &self.preset_path {
            match presets::read(path) {
                Ok(own) => self.own = own,
                Err(e) => self.message = e,
            }
        }
    }

    /// Guarda el sonido con ese nombre; uno propio con el mismo nombre se
    /// reemplaza.
    pub(crate) fn save_preset(&mut self, name: &str) -> Result<(), String> {
        let name = Name::new(name.trim()).as_str().to_string();
        if name.is_empty() {
            return Err(t("tf.preset_name").into());
        }
        let Some(path) = self.preset_path.clone() else { return Err(t("tf.preset_nowhere").into()) };
        // Se lee de nuevo: otra teletaur puede haber guardado los suyos. Un
        // archivo que no se entiende no se pisa.
        let mut own = presets::read(&path)?;
        let new = Preset { name: name.clone(), values: self.pat().values };
        match own.iter_mut().find(|p| p.name == name) {
            Some(p) => *p = new,
            None => own.push(new),
        }
        presets::write(&path, &own)?;
        self.own = own;
        self.edit_pattern(|p| p.sound = Name::new(&name));
        self.message = format!("{} «{name}»", t("tf.preset_saved"));
        Ok(())
    }

    pub(crate) fn delete_preset(&mut self, name: &str) -> Result<(), String> {
        let Some(path) = self.preset_path.clone() else { return Ok(()) };
        let mut own = presets::read(&path)?;
        own.retain(|p| p.name != name);
        presets::write(&path, &own)?;
        self.own = own;
        Ok(())
    }

    /// Un sonido en blanco.
    pub(crate) fn init_sound(&mut self) {
        self.edit_pattern(|p| (p.sound, p.values) = (Name::new("init"), default_patch()));
    }

    /// Una secuencia de muestra, para probar y para las capturas.
    pub fn demo(&mut self) {
        const NOTES: [(usize, u8, f32, u8, bool, bool); 16] = [
            (0, 36, 1.5, 100, false, false),
            (3, 36, 0.75, 84, false, false),
            (4, 48, 2.0, 112, true, true),
            (6, 46, 0.75, 96, false, false),
            (8, 36, 1.5, 100, false, false),
            (10, 39, 2.0, 92, false, true),
            (12, 41, 2.0, 100, false, true),
            (14, 43, 0.75, 118, true, false),
            (16, 36, 1.5, 100, false, false),
            (19, 36, 0.75, 84, false, false),
            (20, 48, 2.0, 112, true, true),
            (22, 46, 0.75, 96, false, false),
            (24, 34, 2.5, 104, false, false),
            (27, 34, 0.75, 80, false, false),
            (28, 41, 2.0, 100, false, true),
            (30, 39, 1.5, 96, false, false),
        ];
        self.edit_pattern(|p| {
            (p.length, p.swing) = (32, 54);
            for (step, note, len, vel, accent, slide) in NOTES {
                p.trigs[step] = Trig { vel, len: len_from_steps(len), accent, slide, ..Trig::note(note) };
            }
            p.trigs[4].locks[Param::Freq as usize] = 64;
            p.trigs[4].locks[Param::Fdec as usize] = 60;
            p.trigs[14].locks[Param::Cond as usize] = cond_of_ratio(1, 2).unwrap_or(0);
            p.trigs[24].locks[Param::Reso as usize] = 96;
        });
    }

    #[cfg(test)]
    pub(crate) fn presets_at(&mut self, path: PathBuf) {
        self.preset_path = Some(path);
        self.read_own();
    }
}

impl MachineUi for TeletaurUi {
    fn name(&self) -> &str {
        "teletaur"
    }

    fn render(&mut self, frame: &mut Frame, area: Area, _host: &HostView) {
        // Se dibuja en la ventana; en la terminal sólo se dice qué suena.
        self.poll();
        let text = format!("teletaur · {} · {}", pattern_name(self.pattern), self.pat().sound.as_str());
        frame.render_widget(Paragraph::new(text), area);
    }

    fn draw(&mut self, canvas: &mut tele_gfx::Canvas, top: i32, host: &HostView) -> bool {
        self.draw_window(canvas, top, host);
        true
    }

    fn mouse(&mut self, event: tele_gfx::MouseEvent) {
        self.gui_mouse(event);
    }

    fn scroll(&mut self, x: i32, y: i32, px: f32) -> bool {
        self.gui_scroll(x, y, px)
    }

    fn midi_chip(&self) -> Option<tele_gfx::widgets::Rect> {
        Some(self.gui.midi_chip).filter(|r| r.w > 0)
    }

    fn draw_tile(&mut self, canvas: &mut tele_gfx::Canvas, body: tele_gfx::widgets::Rect, host: &HostView, _io: &TileIo) -> bool {
        self.draw_tile_body(canvas, body, host);
        true
    }

    fn tile_mouse(&mut self, body: tele_gfx::widgets::Rect, event: tele_gfx::MouseEvent) -> bool {
        self.gui_tile_mouse(body, event)
    }

    fn tile_scroll(&mut self, _body: tele_gfx::widgets::Rect, x: i32, y: i32, px: f32) -> bool {
        self.gui_scroll(x, y, px)
    }

    fn tile_opens(&self, _body: tele_gfx::widgets::Rect, x: i32, y: i32) -> bool {
        self.gui_tile_opens(x, y)
    }

    fn tile_key(&mut self, key: KeyEvent) -> bool {
        self.gui_tile_key(key)
    }

    fn captures_keys(&self) -> bool {
        self.gui.naming.is_some()
    }

    fn key(&mut self, key: KeyEvent) -> bool {
        if key.kind == KeyEventKind::Release {
            return self.gui_key_release(key);
        }
        self.message.clear();
        self.gui_key(key)
    }

    fn help(&self) -> Vec<String> {
        vec![t("ta.hint.step").into()]
    }

    fn surface_pads(&self, cols: usize, rows: usize) -> Vec<SurfacePad> {
        self.pads(cols, rows)
    }

    fn surface_pad(&mut self, col: usize, row: usize, cols: usize, _rows: usize) {
        let (bank0, col0) = self.surface_window(cols);
        if col0 + col < BANK {
            self.select_pattern((bank0 + row) * BANK + col0 + col);
        }
    }

    fn surface_scroll(&mut self, dx: i32, dy: i32, cols: usize, _rows: usize) {
        self.pads_scroll(dx, dy, cols);
    }

    fn surface_steps(&self, cols: usize, rows: usize) -> Vec<SurfacePad> {
        self.pads_steps(cols, rows, self.step_pads_from(cols, rows))
    }

    fn surface_steps_pad(&mut self, col: usize, row: usize, cols: usize, rows: usize) {
        self.pads_step_hit(col, row, cols, rows, self.step_pads_from(cols, rows));
    }

    fn surface_steps_scroll(&mut self, dx: i32, dy: i32, cols: usize, rows: usize) {
        // De costado, la octava de los botones de disparo; arriba y abajo, la secuencia.
        self.shift_octave(dx);
        let to = self.step_pads_from(cols, rows) as i32 + dy * tele_ui::steps::block_len(cols, rows) as i32;
        if dy != 0 && (0..self.length() as i32).contains(&to) {
            (self.gui.page, self.gui.follow) = (to as usize / PAGE, false);
        }
    }

    fn surface_overview(&mut self) -> bool {
        self.toggle_patterns();
        true
    }

    fn surface_overview_on(&self) -> bool {
        self.patterns_open()
    }

    fn surface_locate(&mut self, cols: usize, _rows: usize) {
        self.gui.surface_at = (self.pattern / BANK, self.pattern % BANK / cols.max(1) * cols);
        self.gui.cursor = self.pattern;
    }

    /// Los botones de disparo tocan las notas de la escala, desde la octava elegida.
    fn surface_triggers(&self, n: usize) -> Vec<PadLight> {
        (0..n).map(|i| if self.held.iter().any(|h| h.0 == Holder::Pad(i)) { PadLight::Playing } else { PadLight::Dim }).collect()
    }

    fn surface_trigger(&mut self, i: usize, _n: usize) {
        // La superficie no avisa al soltar: la nota nueva reemplaza a la
        // anterior, ligada, y la corta «detener».
        let before = self.held.iter().map(|h| h.0).find(|h| matches!(h, Holder::Pad(_)));
        if before == Some(Holder::Pad(i)) {
            self.lift(Holder::Pad(i));
            return;
        }
        if let Some(note) = self.scale_note(i) {
            self.press(Holder::Pad(i), note);
        }
        if let Some(who) = before {
            self.lift(who);
        }
    }

    fn surface_stop(&mut self) {
        self.held.clear();
        self.send(Cmd::Panic);
    }

    fn surface_knob(&self, k: usize) -> Option<u8> {
        let p = self.macros().get(k).copied().flatten()?;
        Some((self.value(p) as u32 * 127 / p.max().max(1) as u32) as u8)
    }

    fn set_surface_knob(&mut self, k: usize, position: u8) {
        if let Some(p) = self.macros().get(k).copied().flatten() {
            self.set_value(p, (position as i32 * p.max() as i32 + 63) / 127);
        }
    }

    fn midi_cc(&mut self, _channel: u8, cc: u8, value: u8) {
        if let Some(k) = CC_PARAMS.iter().position(|&c| c == cc) {
            self.set_surface_knob(k, value);
        }
    }

    fn audio_ins(&self) -> Vec<(u8, u8)> {
        vec![self.input]
    }

    fn set_audio_in(&mut self, _track: usize, left: u8, right: u8) {
        let first = self.input == (0, 0) && (left, right) != (0, 0);
        self.set_input(left, right);
        if first && self.pat().values[Param::Ext as usize] == 0 {
            self.message = t("ta.ext_up").into();
        }
    }

    fn audio_ins_of(&self) -> String {
        t("tf.filter").to_uppercase()
    }

    fn wants_audio_sources(&self) -> bool {
        true
    }

    fn audio_sources(&mut self, sources: Vec<(String, bool)>) {
        self.sources = sources;
    }

    fn audio_request(&mut self) -> Option<String> {
        self.wanted.take()
    }

    fn undo_snapshot(&self) -> Option<Box<dyn std::any::Any>> {
        Some(Box::new(UndoSnap { patterns: self.patterns.clone(), mute: self.mute, channel: self.channel, input: self.input }))
    }

    fn undo_changed(&self, snapshot: &dyn std::any::Any) -> bool {
        let Some(s) = snapshot.downcast_ref::<UndoSnap>() else { return false };
        (self.mute, self.channel, self.input) != (s.mute, s.channel, s.input) || self.patterns.iter().zip(&s.patterns).any(|(a, b)| !Arc::ptr_eq(a, b))
    }

    fn undo_cost(&self, snapshot: &dyn std::any::Any) -> usize {
        let Some(s) = snapshot.downcast_ref::<UndoSnap>() else { return 0 };
        // Los patterns que sólo la foto tiene.
        s.patterns.iter().filter(|p| Arc::strong_count(p) == 1).count() * std::mem::size_of::<Pattern>() + 2048
    }

    fn undo_restore(&mut self, snapshot: Box<dyn std::any::Any>) {
        let Ok(s) = snapshot.downcast::<UndoSnap>() else { return };
        for (id, p) in s.patterns.into_iter().enumerate() {
            if !Arc::ptr_eq(&p, &self.patterns[id]) {
                self.put_pattern(id, p);
            }
        }
        if self.mute != s.mute {
            self.set_mute(s.mute);
        }
        if self.channel != s.channel {
            self.set_channel(s.channel as i32);
        }
        if self.input != s.input {
            self.set_input(s.input.0, s.input.1);
        }
    }

    fn save(&self, _base_dir: &Path) -> toml::Table {
        let s = Settings { current: self.pattern, mute: self.mute, channel: self.channel, input: self.input };
        toml::Table::try_from(file::to_file(&self.patterns, &s)).unwrap_or_default()
    }

    fn load(&mut self, table: &toml::Table, _base_dir: &Path) -> Result<(), String> {
        self.read_own();
        if table.is_empty() {
            return Ok(());
        }
        let (patterns, s, warnings) = if old::is_old(table) {
            let (patterns, warnings) = old::load(table)?;
            (patterns, Settings::default(), warnings)
        } else {
            file::from_file(&table.clone().try_into().map_err(|e: toml::de::Error| e.to_string())?)?
        };
        for (id, p) in patterns.into_iter().enumerate() {
            if *p != *self.patterns[id] {
                self.put_pattern(id, p);
            }
        }
        self.set_mute(s.mute);
        self.set_channel(s.channel as i32);
        self.set_input(s.input.0, s.input.1);
        self.select_pattern(s.current);
        self.remember_last();
        self.show_notes();
        if !warnings.is_empty() {
            self.message = warnings.join(" · ");
        }
        Ok(())
    }
}
