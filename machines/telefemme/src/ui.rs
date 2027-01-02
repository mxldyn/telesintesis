//! Mitad de UI: dueña de los patterns. Cada cambio hace una copia de lo que
//! toca y se la manda entera al hilo de audio; lo demás se comparte, así la
//! foto para deshacer son sólo punteros.

use crate::gui::Gui;
use crate::model::*;
use crate::presets::{self, Preset};
use crate::{Back, Cmd, Shared, file, old};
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

/// Lo copiado, para pegar.
#[derive(Clone)]
pub(crate) enum Clip {
    Trig(Box<Trig>),
    /// Notas del roll: cuánto después de la primera, y la nota.
    Notes(Vec<(i32, NoteEv)>),
}

thread_local! {
    /// El pattern copiado. Es uno para todas las telefemme (sus ventanas
    /// corren en el mismo hilo), así se pega también en otra: lleva adentro
    /// sus sonidos, sus efectos y las perillas de la miniatura.
    pub(crate) static COPIED: std::cell::RefCell<Option<Arc<Pattern>>> = const { std::cell::RefCell::new(None) };
}

/// Lo que se deshace.
struct UndoSnap {
    patterns: Vec<Arc<Pattern>>,
    mutes: [bool; TRACKS],
    channels: Channels,
}

pub struct TelefemmeUi {
    tx: Producer<Cmd>,
    back: Consumer<Back>,
    pub(crate) shared: Arc<Shared>,
    pub(crate) patterns: Vec<Arc<Pattern>>,
    pub(crate) mutes: [bool; TRACKS],
    /// El canal MIDI que toca cada pista, en todos los patterns (0 = ninguno).
    pub(crate) channels: Channels,
    pub(crate) track: usize,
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
    pub(crate) own: Vec<Preset>,
    pub(crate) factory: Vec<Preset>,
    preset_path: Option<PathBuf>,
    pub(crate) clip: Option<Clip>,
    pub(crate) message: String,
    /// Las notas sostenidas: quién la toca, pista y nota.
    pub(crate) held: Vec<(Holder, usize, u8)>,
    pub(crate) gui: Gui,
}

/// Quién sostiene una nota.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Holder {
    Key(char),
    Mouse,
    Pad(usize),
}

impl TelefemmeUi {
    pub(crate) fn new(tx: Producer<Cmd>, back: Consumer<Back>, shared: Arc<Shared>) -> Self {
        Self {
            tx,
            back,
            shared,
            patterns: presets::blank_patterns(),
            mutes: [false; TRACKS],
            channels: default_channels(),
            track: 0,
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
            octave: 4,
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

    /// Lee lo que mandó el hilo de audio: libera memoria, escribe lo grabado
    /// y sigue al pattern que suena.
    pub(crate) fn poll(&mut self) {
        while let Ok(b) = self.back.pop() {
            match b {
                Back::Pattern(_) | Back::Locks(_) => {}
                Back::On { pattern, track, step, micro, note, vel } => {
                    let micro = if self.quantize { 0 } else { micro };
                    self.gui.takes.retain(|t| (t.0, t.1) != (track, note));
                    self.gui.takes.push((track, note, pattern, step));
                    self.edit_track_of(pattern, track, |t| {
                        t.trigs[step].add(NoteEv { note, vel, len: 8, micro });
                    });
                }
                Back::Off { track, note, steps } => {
                    let Some(i) = self.gui.takes.iter().position(|t| (t.0, t.1) == (track, note)) else { continue };
                    let (_, _, pattern, step) = self.gui.takes.remove(i);
                    let steps = if self.quantize { steps.round().max(0.5) } else { steps };
                    self.edit_track_of(pattern, track, |t| {
                        let n = t.trigs[step].count as usize;
                        if let Some(ev) = t.trigs[step].notes[..n].iter_mut().find(|e| e.note == note) {
                            ev.len = len_from_steps(steps);
                        }
                    });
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

    pub(crate) fn tr(&self) -> &Track {
        &self.pat().tracks[self.track]
    }

    pub(crate) fn trig(&self, track: usize, step: usize) -> &Trig {
        &self.pat().tracks[track].trigs[step]
    }

    pub(crate) fn queued(&self) -> Option<usize> {
        usize::try_from(self.shared.queued.load(Ordering::Relaxed)).ok()
    }

    /// Por dónde va una pista, en pasos con su fracción.
    pub(crate) fn pos(&self, track: usize) -> Option<f32> {
        Some(f32::from_bits(self.shared.pos[track].load(Ordering::Relaxed))).filter(|p| *p >= 0.0)
    }

    /// Lo que muestra (y edita) una perilla: con un paso tomado, su lock.
    pub fn value(&self, p: Param) -> u8 {
        let locks = if self.hold && p.lockable() { &self.trig(self.track, self.step).locks } else { &EMPTY_LOCKS };
        crate::synth::resolve(&self.tr().values, locks, p)
    }

    pub(crate) fn locked(&self, p: Param) -> bool {
        self.hold && self.trig(self.track, self.step).locks[p as usize] != NO_LOCK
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

    fn edit_track_of(&mut self, id: usize, track: usize, f: impl FnOnce(&mut Track)) {
        let mut tr = (*self.patterns[id].tracks[track]).clone();
        f(&mut tr);
        if tr != *self.patterns[id].tracks[track] {
            let mut p = (*self.patterns[id]).clone();
            p.tracks[track] = Arc::new(tr);
            self.put_pattern(id, Arc::new(p));
        }
    }

    pub(crate) fn edit_track(&mut self, track: usize, f: impl FnOnce(&mut Track)) {
        self.edit_track_of(self.pattern, track, f);
    }

    pub(crate) fn edit_trig(&mut self, track: usize, step: usize, f: impl FnOnce(&mut Trig)) {
        self.edit_track(track, |t| f(&mut t.trigs[step]));
    }

    /// Cambia el sonido de la pista, sin mirar el paso tomado.
    pub fn set_param(&mut self, track: usize, p: Param, v: u8) {
        self.edit_track(track, |t| t.values[p as usize] = p.clamp(v as i32));
    }

    /// Mueve una perilla: en el paso tomado si hay uno, o en la pista.
    pub(crate) fn set_value(&mut self, p: Param, v: i32) {
        let v = p.clamp(v);
        if self.hold && p.lockable() {
            self.set_lock(self.track, self.step, p, v);
        } else {
            self.set_param(self.track, p, v);
        }
    }

    pub(crate) fn nudge(&mut self, p: Param, by: i32) {
        self.nudge_on(self.track, p, by);
    }

    fn nudge_on(&mut self, track: usize, p: Param, by: i32) {
        let now = self.value_on(track, p);
        // Un destino de LFO va por su lista, no por el número.
        if let Some(n) = (0..LFOS).find(|&n| p as usize == lfo(n, LFO_DEST)) {
            let list: Vec<u8> = lfo_dests(n).collect();
            let at = list.iter().position(|&v| v == now).unwrap_or(0) as i32;
            return self.set_value_on(track, p, list[(at + by).clamp(0, list.len() as i32 - 1) as usize] as i32);
        }
        self.set_value_on(track, p, now as i32 + by);
    }

    /// Lo mismo de cualquier pista. El paso tomado es de la elegida: en las
    /// demás, siempre el sonido.
    pub(crate) fn value_on(&self, track: usize, p: Param) -> u8 {
        if track == self.track { self.value(p) } else { self.pat().tracks[track].values[p as usize] }
    }

    fn set_value_on(&mut self, track: usize, p: Param, v: i32) {
        if track == self.track { self.set_value(p, v) } else { self.set_param(track, p, p.clamp(v)) }
    }

    // ---------- las perillas de la miniatura ----------

    /// A qué está asignada cada una, en el pattern a la vista.
    pub(crate) fn macros(&self) -> &Macros {
        &self.pat().macros
    }

    /// Asigna una perilla (`None` = la libera). Un parámetro va en una sola:
    /// la que lo tenía lo suelta.
    pub(crate) fn assign_macro(&mut self, knob: usize, to: Option<(usize, Param)>) {
        self.edit_pattern(|p| {
            for m in &mut p.macros {
                if to.is_some() && *m == to {
                    *m = None;
                }
            }
            p.macros[knob] = to;
        });
    }

    /// Cambia el pattern a la vista. Una perilla de la miniatura agarrada se
    /// suelta: en el nuevo puede mover otra cosa.
    fn show_pattern(&mut self, id: usize) {
        if id != self.pattern && matches!(self.gui.drag, Some(crate::gui::Drag::Macro(..))) {
            self.gui.drag = None;
        }
        self.pattern = id;
    }

    /// Qué perilla de la miniatura mueve ese parámetro de la pista elegida.
    pub(crate) fn macro_of(&self, p: Param) -> Option<usize> {
        self.macros().iter().position(|m| *m == Some((self.track, p)))
    }

    pub(crate) fn set_macro(&mut self, knob: usize, v: i32) {
        if let Some((track, p)) = self.macros()[knob] {
            self.set_value_on(track, p, v);
        }
    }

    pub(crate) fn nudge_macro(&mut self, knob: usize, by: i32) {
        if let Some((track, p)) = self.macros()[knob] {
            self.nudge_on(track, p, by);
        }
    }

    /// Doble clic: saca el lock del paso, o vuelve al valor de fábrica.
    pub(crate) fn reset_value(&mut self, p: Param) {
        if self.hold && p.lockable() {
            self.clear_lock(p);
        } else {
            self.set_param(self.track, p, p.default_value());
        }
    }

    /// Fija un valor en un paso. Uno vacío pasa a ser un trig de lock.
    pub fn set_lock(&mut self, track: usize, step: usize, p: Param, v: u8) {
        if !p.lockable() {
            return;
        }
        self.edit_trig(track, step, |t| {
            if t.kind == TrigKind::Off {
                t.kind = TrigKind::Lock;
            }
            t.locks[p as usize] = p.clamp(v as i32);
        });
    }

    pub(crate) fn clear_lock(&mut self, p: Param) {
        self.edit_trig(self.track, self.step, |t| t.locks[p as usize] = NO_LOCK);
    }

    pub(crate) fn set_send(&mut self, s: Send, v: i32) {
        self.edit_pattern(|p| p.sends[s as usize] = v.clamp(0, 127) as u8);
    }

    pub(crate) fn set_level(&mut self, track: usize, v: i32) {
        self.edit_track(track, |t| t.level = v.clamp(0, 127) as u8);
    }

    pub fn set_mute(&mut self, track: usize, on: bool) {
        self.mutes[track] = on;
        self.send(Cmd::Mute { track, on });
    }

    /// El canal MIDI que toca una pista: de 1 a 16, o 0 para ninguno.
    pub fn set_channel(&mut self, track: usize, channel: i32) {
        self.channels[track] = channel.clamp(0, CHANNELS as i32) as u8;
        self.send(Cmd::Channel { track, channel: self.channels[track] });
    }

    /// Pone una sola nota en un paso.
    pub fn set_note(&mut self, track: usize, step: usize, note: u8) {
        self.edit_trig(track, step, |t| {
            let locks = t.locks;
            *t = Trig { locks, ..Trig::note(NoteEv::new(note)) };
        });
    }

    /// Un clic en un paso: pone una nota que sigue a la pista, o lo vacía.
    pub(crate) fn set_trig(&mut self, track: usize, step: usize, on: bool) {
        self.edit_trig(track, step, |t| {
            if on && t.kind != TrigKind::Note {
                let locks = t.locks;
                *t = Trig { locks, ..Trig::note(NoteEv::FOLLOW) };
            } else if !on {
                *t = Trig::default();
            }
        });
    }

    /// El primer paso de los que entran en los pads de una superficie: el
    /// tramo de la página a la vista o, siguiéndolo, el que suena.
    fn step_pads_from(&self, cols: usize, rows: usize) -> usize {
        let per = tele_ui::steps::block_len(cols, rows);
        let head = self.pos(self.track).filter(|_| self.gui.follow && self.gui.playing);
        head.map_or(self.gui.page * PAGE, |p| p as usize).min(self.length(self.track) - 1) / per * per
    }

    pub(crate) fn toggle_lock_trig(&mut self, track: usize, step: usize) {
        self.edit_trig(track, step, |t| {
            *t = if t.kind == TrigKind::Lock { Trig::default() } else { Trig { kind: TrigKind::Lock, locks: t.locks, ..Trig::default() } };
        });
    }

    // ---------- largo y velocidad ----------

    /// Largo de la pista elegida (o del pattern, si van juntas).
    pub(crate) fn length(&self, track: usize) -> usize {
        self.pat().track_clock(track).0
    }

    pub(crate) fn set_length(&mut self, track: usize, len: i32) {
        let len = len.clamp(1, STEPS as i32) as u8;
        if self.pat().per_track {
            self.edit_track(track, |t| t.length = len);
        } else {
            self.edit_pattern(|p| p.length = len);
        }
    }

    pub(crate) fn nudge_speed(&mut self, track: usize, by: i32) {
        let speed = (self.pat().track_clock(track).1 as i32 + by).clamp(0, SPEEDS.len() as i32 - 1) as u8;
        if self.pat().per_track {
            self.edit_track(track, |t| t.speed = speed);
        } else {
            self.edit_pattern(|p| p.speed = speed);
        }
    }

    /// Al pasar a largo por pista, cada una arranca con el que tenía.
    pub(crate) fn toggle_per_track(&mut self) {
        self.edit_pattern(|p| {
            let (len, speed) = (p.length.max(1), p.speed);
            if p.per_track {
                p.length = len;
            } else {
                for t in &mut p.tracks {
                    if (t.length, t.speed) != (len, speed) {
                        let t = Arc::make_mut(t);
                        (t.length, t.speed) = (len, speed);
                    }
                }
                p.length = 0;
            }
            p.per_track = !p.per_track;
        });
    }

    /// Repite la pista a continuación, con el doble de largo.
    pub(crate) fn double(&mut self, track: usize) {
        let len = self.length(track);
        if len * 2 > STEPS {
            self.message = t("tf.full").into();
            return;
        }
        if self.pat().per_track {
            self.edit_track(track, |t| {
                t.trigs.copy_within(0..len, len);
                t.length = (len * 2) as u8;
            });
        } else {
            self.edit_pattern(|p| {
                for t in &mut p.tracks {
                    if !t.is_silent() {
                        Arc::make_mut(t).trigs.copy_within(0..len, len);
                    }
                }
                p.length = (len * 2) as u8;
            });
        }
    }

    pub(crate) fn rotate(&mut self, track: usize, right: bool) {
        let len = self.length(track);
        self.edit_track(track, |t| if right { t.trigs[..len].rotate_right(1) } else { t.trigs[..len].rotate_left(1) });
    }

    pub(crate) fn clear_track(&mut self, track: usize) {
        self.edit_track(track, |t| t.trigs = [Trig::default(); STEPS]);
    }

    // ---------- elegir ----------

    pub(crate) fn select_track(&mut self, track: usize) {
        if track != self.track {
            self.track = track.min(TRACKS - 1);
            self.hold = false;
            self.gui.chosen.clear();
            self.show_notes();
        }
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
        let track = self.track;
        let locks = if self.hold { self.trig(track, self.step).locks } else { EMPTY_LOCKS };
        if self.hold {
            let (step, first) = (self.step, self.held.is_empty());
            self.edit_trig(track, step, |t| {
                // La primera cambia lo que había; las demás, sostenida esa, arman el acorde.
                if first {
                    let locks = t.locks;
                    *t = Trig { locks, ..Trig::default() };
                }
                t.add(NoteEv::new(note));
            });
        }
        self.held.push((who, track, note));
        let vel = self.tr().values[Param::Vel as usize].max(1);
        self.send(Cmd::Note { track, note, vel, locks: Box::new(locks) });
    }

    pub(crate) fn lift(&mut self, who: Holder) -> bool {
        let Some(i) = self.held.iter().position(|h| h.0 == who) else { return false };
        let (_, track, note) = self.held.remove(i);
        if !self.held.iter().any(|h| (h.1, h.2) == (track, note)) {
            self.send(Cmd::NoteOff { track, note });
        }
        true
    }

    pub(crate) fn lift_all(&mut self) {
        while let Some(&(who, ..)) = self.held.first() {
            self.lift(who);
        }
    }

    /// Hace sonar un paso como está.
    pub(crate) fn audition(&mut self, track: usize, step: usize) {
        let tr = Arc::clone(&self.pat().tracks[track]);
        let trig = tr.trigs[step];
        for (i, ev) in trig.notes().iter().enumerate() {
            let pick = |v: u8, p: Param| if v == NO_LOCK { tr.values[p as usize] } else { v };
            let (note, vel) = (pick(ev.note, Param::Note), pick(ev.vel, Param::Vel).max(1));
            self.held.push((Holder::Pad(100 + i), track, note));
            self.send(Cmd::Note { track, note, vel, locks: Box::new(trig.locks) });
        }
    }

    // ---------- presets ----------

    pub(crate) fn preset_names(&self) -> Vec<(bool, String)> {
        self.factory.iter().map(|p| (false, p.name.clone())).chain(self.own.iter().map(|p| (true, p.name.clone()))).collect()
    }

    pub(crate) fn preset(&self, i: usize) -> Option<&Preset> {
        self.factory.get(i).or_else(|| self.own.get(i - self.factory.len().min(i)))
    }

    /// Pone un preset en la pista. La voz y el sonido son del preset.
    pub(crate) fn load_preset(&mut self, track: usize, i: usize) {
        let Some(p) = self.preset(i).cloned() else { return };
        self.put_sound(track, &p);
    }

    pub(crate) fn put_sound(&mut self, track: usize, p: &Preset) {
        self.edit_track(track, |t| (t.name, t.values) = (Name::new(&p.name), p.values));
        self.message = format!("t{} · {}", track + 1, p.name);
    }

    /// Suma varios a los propios. Los que ya están no se repiten, y uno
    /// distinto con un nombre usado recibe un número. Devuelve cuántos entraron.
    pub(crate) fn add_presets(&mut self, sounds: Vec<Preset>) -> Result<usize, String> {
        let Some(path) = self.preset_path.clone() else { return Err(t("tf.preset_nowhere").into()) };
        let mut own = presets::read(&path)?;
        let before = own.len();
        presets::merge(&mut own, &self.factory, sounds);
        let added = own.len() - before;
        if added > 0 {
            presets::write(&path, &own)?;
        }
        self.own = own;
        Ok(added)
    }

    /// Si el sonido de la pista ya no es el del preset que dice su nombre.
    pub(crate) fn preset_touched(&self, track: usize) -> bool {
        let tr = &self.pat().tracks[track];
        self.factory.iter().chain(&self.own).filter(|p| p.name == tr.name.as_str()).all(|p| p.values != tr.values)
    }

    pub(crate) fn read_own(&mut self) {
        if let Some(path) = &self.preset_path {
            match presets::read(path) {
                Ok(own) => self.own = own,
                Err(e) => self.message = e,
            }
        }
    }

    /// Guarda el sonido de la pista con ese nombre; uno propio con el mismo
    /// nombre se reemplaza.
    pub(crate) fn save_preset(&mut self, name: &str) -> Result<(), String> {
        let name = Name::new(name.trim()).as_str().to_string();
        if name.is_empty() {
            return Err(t("tf.preset_name").into());
        }
        let Some(path) = self.preset_path.clone() else { return Err(t("tf.preset_nowhere").into()) };
        // Se lee de nuevo: otra telefemme puede haber guardado los suyos. Un
        // archivo que no se entiende no se pisa.
        let mut own = presets::read(&path)?;
        let new = Preset { name: name.clone(), values: self.tr().values };
        match own.iter_mut().find(|p| p.name == name) {
            Some(p) => *p = new,
            None => own.push(new),
        }
        presets::write(&path, &own)?;
        self.own = own;
        self.edit_track(self.track, |t| t.name = Name::new(&name));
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

    /// Un sonido en blanco: un seno.
    pub(crate) fn init_sound(&mut self) {
        self.edit_track(self.track, |t| (t.name, t.values) = (Name::new("init"), default_patch()));
    }

    /// Una secuencia de muestra, para probar y para las capturas.
    pub fn demo(&mut self) {
        let put = |t: &mut Track, notes: &[(usize, &[u8], f32)]| {
            for &(step, chord, len) in notes {
                for &n in chord {
                    t.trigs[step].add(NoteEv { len: len_from_steps(len), ..NoteEv::new(n) });
                }
            }
        };
        self.edit_pattern(|p| {
            p.length = 32;
            put(Arc::make_mut(&mut p.tracks[0]), &[(0, &[36], 1.0), (3, &[39], 1.0), (6, &[43], 0.5), (10, &[34], 1.0), (12, &[36], 0.5), (16, &[36], 1.0), (19, &[39], 1.0), (22, &[43], 0.5), (26, &[46], 1.0), (28, &[34], 1.0)]);
            put(Arc::make_mut(&mut p.tracks[1]), &[(0, &[48, 55, 58, 63], 3.5), (8, &[51, 58, 62, 67], 3.5), (16, &[56, 60, 63, 68], 3.5), (24, &[55, 58, 62, 65], 6.0)]);
            for s in (0..32).step_by(4) {
                put(Arc::make_mut(&mut p.tracks[6]), &[(s, &[31], 2.0)]);
                put(Arc::make_mut(&mut p.tracks[8]), &[(s + 2, &[84], 1.0)]);
            }
            put(Arc::make_mut(&mut p.tracks[7]), &[(4, &[54], 2.0), (12, &[54], 2.0), (20, &[54], 2.0), (28, &[54], 2.0)]);
            let bass = Arc::make_mut(&mut p.tracks[0]);
            bass.trigs[3].locks[Param::LevA as usize] = 110;
            bass.trigs[3].locks[Param::Freq as usize] = 96;
            bass.trigs[10].locks[Param::Cond as usize] = cond_of_ratio(1, 2).unwrap_or(0);
            bass.trigs[15] = Trig { kind: TrigKind::Lock, ..Trig::default() };
            bass.trigs[15].locks[Param::Freq as usize] = 60;
        });
    }

    #[cfg(test)]
    pub(crate) fn presets_at(&mut self, path: PathBuf) {
        self.preset_path = Some(path);
        self.read_own();
    }
}

impl MachineUi for TelefemmeUi {
    fn name(&self) -> &str {
        "telefemme"
    }

    fn render(&mut self, frame: &mut Frame, area: Area, _host: &HostView) {
        // Se dibuja en la ventana; en la terminal sólo se dice qué suena.
        self.poll();
        let text = format!("telefemme · {} · t{} {}", pattern_name(self.pattern), self.track + 1, self.tr().name.as_str());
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

    fn tile_scroll(&mut self, body: tele_gfx::widgets::Rect, x: i32, y: i32, px: f32) -> bool {
        self.gui_tile_scroll(body, x, y, px)
    }

    fn tile_opens(&self, body: tele_gfx::widgets::Rect, x: i32, y: i32) -> bool {
        self.gui_tile_opens(body, x, y)
    }

    fn tile_key(&mut self, key: KeyEvent) -> bool {
        self.gui_tile_key(key)
    }

    fn drop_file(&mut self, path: &Path) {
        self.message.clear();
        self.dn_drop(path);
    }

    fn captures_keys(&self) -> bool {
        self.gui.captures_keys()
    }

    fn key(&mut self, key: KeyEvent) -> bool {
        if key.kind == KeyEventKind::Release {
            return self.gui_key_release(key);
        }
        self.message.clear();
        self.gui_key(key)
    }

    fn help(&self) -> Vec<String> {
        vec![t("tf.hint.step").into()]
    }

    // Una superficie de control: los patterns en la grilla, un banco por fila.
    fn surface_pads(&self, cols: usize, rows: usize) -> Vec<SurfacePad> {
        self.gui.surface_seen.set(Some((cols, rows, std::time::Instant::now())));
        let (bank0, col0) = self.surface_window(cols);
        let mut pads = vec![SurfacePad::default(); cols * rows];
        for (row, bank) in (bank0..PATTERNS / BANK).take(rows).enumerate() {
            for (col, n) in (col0..BANK).take(cols).enumerate() {
                let id = bank * BANK + n;
                let light = if id == self.pattern {
                    if self.gui.playing && self.run { PadLight::Playing } else { PadLight::On }
                } else if self.queued() == Some(id) {
                    PadLight::Queued
                } else if !self.patterns[id].is_empty() {
                    PadLight::Dim
                } else {
                    PadLight::Off
                };
                pads[row * cols + col] = SurfacePad { color: 0, light };
            }
        }
        pads
    }

    fn surface_pad(&mut self, col: usize, row: usize, cols: usize, _rows: usize) {
        let (bank0, col0) = self.surface_window(cols);
        if col0 + col < BANK {
            self.select_pattern((bank0 + row) * BANK + col0 + col);
        }
    }

    fn surface_scroll(&mut self, dx: i32, dy: i32, cols: usize, _rows: usize) {
        let (bank, col) = self.surface_window(cols);
        let step = |at: usize, by: i32, max: usize| (at as i32 + by).clamp(0, max as i32) as usize;
        self.gui.surface_at = (step(bank, dy, PATTERNS / BANK - 1), step(col, dx * cols as i32, BANK.saturating_sub(cols)));
    }

    fn surface_steps(&self, cols: usize, rows: usize) -> Vec<SurfacePad> {
        use tele_ui::steps::{StepPad, step_pads};
        /// El rosa de la máquina.
        const PINK: u8 = 10;
        if self.gui.pads_mutes {
            return tele_ui::steps::mute_pads(cols, rows, TRACKS, |t| (PINK, self.mutes[t]));
        }
        let head = self.pos(self.track).filter(|_| self.gui.playing).map(|p| p as usize);
        step_pads(cols, rows, self.step_pads_from(cols, rows), self.length(self.track), PINK, head, |s| match self.trig(self.track, s).kind {
            TrigKind::Note => StepPad::Trig,
            TrigKind::Lock => StepPad::Locks,
            TrigKind::Off => StepPad::Empty,
        })
    }

    fn surface_steps_pad(&mut self, col: usize, row: usize, cols: usize, rows: usize) {
        use tele_ui::steps::{StepHit, step_hit};
        if self.gui.pads_mutes {
            let track = row * cols + col;
            if track < TRACKS {
                self.set_mute(track, !self.mutes[track]);
            }
            return;
        }
        match step_hit(col, row, cols, rows, self.step_pads_from(cols, rows), self.length(self.track)) {
            Some(StepHit::Step(step)) => {
                let on = self.trig(self.track, step).kind != TrigKind::Note;
                self.set_trig(self.track, step, on);
                self.step = step;
                if !self.gui.follow {
                    self.gui.page = step / PAGE;
                }
            }
            Some(StepHit::Block(from)) => (self.gui.page, self.gui.follow) = (from / PAGE, false),
            None => {}
        }
    }

    fn surface_steps_scroll(&mut self, dx: i32, dy: i32, cols: usize, rows: usize) {
        // De costado, la octava de los botones de disparo; arriba y abajo, la secuencia.
        self.shift_octave(dx);
        if self.gui.pads_mutes {
            return;
        }
        let to = self.step_pads_from(cols, rows) as i32 + dy * tele_ui::steps::block_len(cols, rows) as i32;
        if dy != 0 && (0..self.length(self.track) as i32).contains(&to) {
            (self.gui.page, self.gui.follow) = (to as usize / PAGE, false);
        }
    }

    /// No tiene slices: desde los mutes, vuelve a la secuencia.
    fn surface_next_mode(&mut self) {
        if self.gui.pads_mutes {
            self.surface_next_mutes();
        }
    }

    fn surface_next_mutes(&mut self) {
        self.gui.pads_mutes = !self.gui.pads_mutes;
        self.message = t(if self.gui.pads_mutes { "tt.pads_mutes" } else { "tt.pads_steps" }).into();
    }

    fn surface_mutes_on(&self) -> bool {
        self.gui.pads_mutes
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

    fn surface_step(&mut self, by: i32) -> bool {
        self.select_track((self.track as i32 + by).rem_euclid(TRACKS as i32) as usize);
        true
    }

    /// Los botones de disparo tocan las notas de la escala, desde la octava elegida.
    fn surface_triggers(&self, n: usize) -> Vec<PadLight> {
        (0..n).map(|i| if self.held.iter().any(|h| h.0 == Holder::Pad(i)) { PadLight::Playing } else { PadLight::Dim }).collect()
    }

    fn surface_trigger(&mut self, i: usize, _n: usize) {
        // La superficie no avisa al soltar: la nota anterior se corta con la nueva.
        for p in 0..self.held.len() {
            if let Some(&(who @ Holder::Pad(_), ..)) = self.held.get(p) {
                self.lift(who);
                break;
            }
        }
        if let Some(note) = self.scale_note(i) {
            self.press(Holder::Pad(i), note);
        }
    }

    fn surface_stop(&mut self) {
        self.held.clear();
        self.send(Cmd::Panic);
    }

    fn surface_levels(&self) -> Vec<u8> {
        self.pat().tracks.iter().map(|t| t.level).collect()
    }

    fn set_surface_level(&mut self, track: usize, level: u8) {
        if track < TRACKS {
            self.set_level(track, level as i32);
            self.message = format!("t{} level {}", track + 1, level.min(127));
        }
    }

    fn surface_levels_at(&mut self, first: usize, n: usize) {
        self.message = format!("{} t{}-t{}", t("surface.levels"), first + 1, (first + n).min(TRACKS));
    }

    fn surface_knob(&self, k: usize) -> Option<u8> {
        let (track, p) = self.macros().get(k).copied().flatten()?;
        Some((self.value_on(track, p) as u32 * 127 / p.max().max(1) as u32) as u8)
    }

    fn set_surface_knob(&mut self, k: usize, position: u8) {
        if let Some((_, p)) = self.macros().get(k).copied().flatten() {
            self.set_macro(k, (position as i32 * p.max() as i32 + 63) / 127);
        }
    }

    fn midi_cc(&mut self, _channel: u8, cc: u8, value: u8) {
        if let Some(k) = CC_PARAMS.iter().position(|&c| c == cc) {
            self.set_surface_knob(k, value);
        }
    }

    fn undo_snapshot(&self) -> Option<Box<dyn std::any::Any>> {
        Some(Box::new(UndoSnap { patterns: self.patterns.clone(), mutes: self.mutes, channels: self.channels }))
    }

    fn undo_changed(&self, snapshot: &dyn std::any::Any) -> bool {
        let Some(s) = snapshot.downcast_ref::<UndoSnap>() else { return false };
        self.mutes != s.mutes || self.channels != s.channels || self.patterns.iter().zip(&s.patterns).any(|(a, b)| !Arc::ptr_eq(a, b))
    }

    fn undo_cost(&self, snapshot: &dyn std::any::Any) -> usize {
        let Some(s) = snapshot.downcast_ref::<UndoSnap>() else { return 0 };
        // Las pistas que sólo la foto tiene.
        let tracks = s.patterns.iter().filter(|p| Arc::strong_count(p) == 1).flat_map(|p| &p.tracks).filter(|t| Arc::strong_count(t) == 1).count();
        tracks * std::mem::size_of::<Track>() + 4096
    }

    fn undo_restore(&mut self, snapshot: Box<dyn std::any::Any>) {
        let Ok(s) = snapshot.downcast::<UndoSnap>() else { return };
        for (id, p) in s.patterns.into_iter().enumerate() {
            if !Arc::ptr_eq(&p, &self.patterns[id]) {
                self.put_pattern(id, p);
            }
        }
        for t in 0..TRACKS {
            if self.mutes[t] != s.mutes[t] {
                self.set_mute(t, s.mutes[t]);
            }
            if self.channels[t] != s.channels[t] {
                self.set_channel(t, s.channels[t] as i32);
            }
        }
    }

    fn save(&self, _base_dir: &Path) -> toml::Table {
        toml::Table::try_from(file::to_file(&self.patterns, self.pattern, &self.mutes, &self.channels)).unwrap_or_default()
    }

    fn load(&mut self, table: &toml::Table, _base_dir: &Path) -> Result<(), String> {
        self.read_own();
        if table.is_empty() {
            return Ok(());
        }
        let (loaded, current) = if old::is_old(table) {
            (old::load(table)?, 0)
        } else {
            let f: file::TelefemmeFile = table.clone().try_into().map_err(|e: toml::de::Error| e.to_string())?;
            (file::from_file(&f)?, (f.current as usize).saturating_sub(1))
        };
        for (id, p) in loaded.patterns.into_iter().enumerate() {
            if *p != *self.patterns[id] {
                self.put_pattern(id, p);
            }
        }
        for (t, on) in loaded.mutes.into_iter().enumerate() {
            self.set_mute(t, on);
        }
        for (t, channel) in loaded.channels.into_iter().enumerate() {
            self.set_channel(t, channel as i32);
        }
        self.select_pattern(current.min(PATTERNS - 1));
        if !loaded.warnings.is_empty() {
            self.message = loaded.warnings.join(" · ");
        }
        Ok(())
    }
}
