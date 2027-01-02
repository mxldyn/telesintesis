//! Mitad de UI: dueña de los patterns, los kits y los samples. Cada cambio
//! hace una copia de lo que toca y se la manda entera al hilo de audio; lo
//! demás se comparte, así la foto para deshacer son sólo punteros.

use crate::gui::Gui;
use crate::model::*;
use crate::models::Model;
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
use tele_dsp::Sample;
use tele_ui::files::{find_moved, free_name, relative_source};
use tele_ui::i18n::t;
use tele_ui::{HostView, MachineUi, PadLight, SurfacePad, TileIo};

/// CC que mueven las ocho perillas de la miniatura y el crossfader: los
/// mismos que en teletrack.
pub const CC_PARAMS: [u8; 8] = [70, 71, 72, 73, 74, 75, 76, 77];
pub const CC_XFADE: u8 = 1;

/// Qué hacen los pads.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum PadMode {
    #[default]
    Play,
    Mute,
    /// Dieciséis notas del pad elegido.
    Chrom,
    /// Dieciséis fuerzas del pad elegido.
    Vel,
    /// Las dieciséis scenes: las perillas guardan en la elegida.
    Scene,
}

/// Lo copiado, para pegar.
#[derive(Clone)]
pub(crate) enum Clip {
    Trig(Box<Trig>),
    Scene(Arc<Scene>),
}

/// Un sample del pool.
#[derive(Clone)]
pub(crate) struct PoolEntry {
    pub source: String,
    /// `None` = el archivo no está: su lugar queda en silencio.
    pub sample: Option<Arc<Sample>>,
}

impl PoolEntry {
    pub fn name(&self) -> String {
        Path::new(&self.source).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

type Pool = Vec<Option<PoolEntry>>;

/// Un pattern copiado, con el kit que usa y los samples de ese kit.
#[derive(Clone)]
pub(crate) struct Copied {
    pattern: Arc<Pattern>,
    kit: Arc<Kit>,
    samples: Vec<(u8, PoolEntry)>,
}

thread_local! {
    /// Es uno para todas las teledrumz (sus ventanas corren en el mismo
    /// hilo), así se pega también en otra.
    static COPIED: std::cell::RefCell<Option<Copied>> = const { std::cell::RefCell::new(None) };
}

/// Lo que se deshace.
struct UndoSnap {
    patterns: Vec<Arc<Pattern>>,
    kits: Vec<Arc<Kit>>,
    mutes: [bool; TRACKS],
    solos: [bool; TRACKS],
    pool: Pool,
}

pub struct TeledrumzUi {
    tx: Producer<Cmd>,
    back: Consumer<Back>,
    pub(crate) shared: Arc<Shared>,
    pub(crate) patterns: Vec<Arc<Pattern>>,
    pub(crate) kits: Vec<Arc<Kit>>,
    pub(crate) pool: Pool,
    pub(crate) mutes: [bool; TRACKS],
    pub(crate) solos: [bool; TRACKS],
    /// El pad elegido.
    pub(crate) pad: usize,
    pub(crate) mode: PadMode,
    /// El pattern a la vista: el que suena.
    pattern: usize,
    /// El último que publicó el hilo de audio.
    seen: i32,
    /// El paso con el cursor, y si las perillas lo editan a él (p-locks).
    pub(crate) step: usize,
    pub(crate) hold: bool,
    /// La scene que se edita.
    pub(crate) scene: usize,
    /// El lado del crossfader que espera su scene (`true` = B).
    pub(crate) arm: Option<bool>,
    pub(crate) xfade: u8,
    pub(crate) run: bool,
    pub(crate) rec: bool,
    pub(crate) fill: bool,
    /// Lo grabado cae justo en el paso.
    pub(crate) quantize: bool,
    /// Octavas que corre el modo cromático.
    pub(crate) octave: i32,
    /// Con qué fuerza suena lo que no manda la suya, y si vale para todo.
    pub(crate) vel: u8,
    pub(crate) fixed: bool,
    pub(crate) accent: bool,
    /// Apretar un pad sólo lo elige.
    pub(crate) select_only: bool,
    /// Los pads repiten mientras se los aprieta: 1/8, 1/16 o 1/32, y en tresillos.
    pub(crate) roll: Option<usize>,
    pub(crate) triplet: bool,
    pub(crate) own: Vec<Preset>,
    pub(crate) factory: Vec<Preset>,
    preset_path: Option<PathBuf>,
    pub(crate) base_dir: Option<PathBuf>,
    pub(crate) clip: Option<Clip>,
    pub(crate) message: String,
    /// Los pads apretados, y quién.
    pub(crate) held: Vec<(Holder, usize)>,
    pub(crate) gui: Gui,
}

/// Quién aprieta un pad.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Holder {
    Key(char),
    Mouse,
}

impl TeledrumzUi {
    pub(crate) fn new(tx: Producer<Cmd>, back: Consumer<Back>, shared: Arc<Shared>) -> Self {
        Self {
            tx,
            back,
            shared,
            patterns: presets::blank_patterns(),
            kits: presets::blank_kits(),
            pool: vec![None; POOL],
            mutes: [false; TRACKS],
            solos: [false; TRACKS],
            pad: 0,
            mode: PadMode::Play,
            pattern: 0,
            seen: 0,
            step: 0,
            hold: false,
            scene: 0,
            arm: None,
            xfade: 0,
            run: true,
            rec: false,
            fill: false,
            quantize: true,
            octave: 0,
            vel: 100,
            fixed: false,
            accent: false,
            select_only: false,
            roll: None,
            triplet: false,
            own: Vec::new(),
            factory: presets::factory(),
            preset_path: presets::user_file(),
            base_dir: None,
            clip: None,
            message: String::new(),
            held: Vec::new(),
            gui: Gui::default(),
        }
    }

    pub(crate) fn patterns(&self) -> Vec<Arc<Pattern>> {
        self.patterns.clone()
    }

    pub(crate) fn kits(&self) -> Vec<Arc<Kit>> {
        self.kits.clone()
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
            if let Back::Hit { pattern, pad, step, micro, vel, note, rate } = b {
                let micro = if self.quantize { 0 } else { micro };
                self.edit_track_of(pattern, pad, |t| {
                    let g = &mut t.trigs[step];
                    if g.kind != TrigKind::Hit {
                        (g.kind, g.accent) = (TrigKind::Hit, false);
                    }
                    g.micro = micro;
                    g.locks[Param::Vel as usize] = vel;
                    g.locks[Param::Note as usize] = note;
                    g.locks[Param::Rate as usize] = rate;
                    // Apretado, repite una negra.
                    g.locks[Param::Rlen as usize] = if rate == NO_LOCK { NO_LOCK } else { len_from_steps(4.0) };
                });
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

    pub(crate) fn kit_index(&self) -> usize {
        (self.pat().kit as usize).min(KITS - 1)
    }

    pub(crate) fn kit(&self) -> &Kit {
        &self.kits[self.kit_index()]
    }

    /// Cómo se llama un kit: su nombre o, sin él, su número.
    pub(crate) fn kit_name(&self, k: usize) -> String {
        let name = self.kits[k].name.as_str();
        if name.is_empty() { format!("kit {:02}", k + 1) } else { name.into() }
    }

    pub(crate) fn sound(&self) -> &Sound {
        &self.kit().sounds[self.pad]
    }

    pub(crate) fn model(&self, pad: usize) -> Model {
        self.kit().sounds[pad].model
    }

    pub(crate) fn trig(&self, pad: usize, step: usize) -> &Trig {
        &self.pat().tracks[pad].trigs[step]
    }

    pub(crate) fn queued(&self) -> Option<usize> {
        usize::try_from(self.shared.queued.load(Ordering::Relaxed)).ok()
    }

    /// Por dónde va un pad, en pasos con su fracción.
    pub(crate) fn pos(&self, pad: usize) -> Option<f32> {
        Some(f32::from_bits(self.shared.pos[pad].load(Ordering::Relaxed))).filter(|p| *p >= 0.0)
    }

    /// Con qué fuerza está sonando un pad, de 0 a 1.
    pub(crate) fn light(&self, pad: usize) -> f32 {
        f32::from_bits(self.shared.lights[pad].load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    /// Lo que son ahora los pads: con A o B apretado, las scenes.
    pub(crate) fn pad_mode(&self) -> PadMode {
        if self.arm.is_some() { PadMode::Scene } else { self.mode }
    }

    /// Las perillas guardan en la scene elegida.
    pub(crate) fn in_scene(&self) -> bool {
        self.mode == PadMode::Scene
    }

    /// Lo que muestra (y edita) una perilla del pad elegido: con un paso
    /// tomado, su lock; en el modo scene, lo que tiene la scene.
    pub fn value(&self, p: Param) -> u8 {
        self.value_on(self.pad, p)
    }

    /// Lo mismo de cualquier pad. El paso tomado es del elegido.
    pub(crate) fn value_on(&self, pad: usize, p: Param) -> u8 {
        let base = self.kit().sounds[pad].values[p as usize];
        let over = if self.in_scene() && p.in_scene() {
            self.kit().scenes[self.scene].locks[pad][p as usize]
        } else if self.hold && pad == self.pad {
            self.trig(pad, self.step).locks[p as usize]
        } else {
            NO_LOCK
        };
        (if over == NO_LOCK { base } else { over }).min(p.max(self.model(pad)))
    }

    /// Lo que se ve no es lo del sonido: es del paso o de la scene.
    pub(crate) fn locked_on(&self, pad: usize, p: Param) -> bool {
        if self.in_scene() && p.in_scene() {
            return self.kit().scenes[self.scene].locks[pad][p as usize] != NO_LOCK;
        }
        self.hold && pad == self.pad && self.trig(pad, self.step).locks[p as usize] != NO_LOCK
    }

    /// Lo que suena con el crossfader donde está.
    pub(crate) fn now(&self, pad: usize, p: Param) -> u8 {
        resolve(self.kit(), pad, &EMPTY_LOCKS, self.xfade, p).round() as u8
    }

    pub(crate) fn silenced(&self, pad: usize) -> bool {
        self.mutes[pad] || (self.solos.contains(&true) && !self.solos[pad])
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

    fn edit_track_of(&mut self, id: usize, pad: usize, f: impl FnOnce(&mut Track)) {
        let mut tr = (*self.patterns[id].tracks[pad]).clone();
        f(&mut tr);
        if tr != *self.patterns[id].tracks[pad] {
            let mut p = (*self.patterns[id]).clone();
            p.tracks[pad] = Arc::new(tr);
            self.put_pattern(id, Arc::new(p));
        }
    }

    pub(crate) fn edit_track(&mut self, pad: usize, f: impl FnOnce(&mut Track)) {
        self.edit_track_of(self.pattern, pad, f);
    }

    pub(crate) fn edit_trig(&mut self, pad: usize, step: usize, f: impl FnOnce(&mut Trig)) {
        self.edit_track(pad, |t| f(&mut t.trigs[step]));
    }

    pub(crate) fn put_kit(&mut self, k: usize, kit: Arc<Kit>) {
        self.kits[k] = Arc::clone(&kit);
        self.send(Cmd::Kit(k, kit));
    }

    pub(crate) fn edit_kit(&mut self, f: impl FnOnce(&mut Kit)) {
        let k = self.kit_index();
        let mut kit = (*self.kits[k]).clone();
        f(&mut kit);
        if kit != *self.kits[k] {
            self.put_kit(k, Arc::new(kit));
        }
    }

    pub(crate) fn edit_scene(&mut self, n: usize, f: impl FnOnce(&mut Scene)) {
        self.edit_kit(|k| {
            let mut s = (*k.scenes[n]).clone();
            f(&mut s);
            if s != *k.scenes[n] {
                k.scenes[n] = Arc::new(s);
            }
        });
    }

    /// Cambia el sonido de un pad, sin mirar el paso tomado ni la scene.
    pub fn set_param(&mut self, pad: usize, p: Param, v: u8) {
        self.edit_kit(|k| {
            let s = &mut k.sounds[pad];
            s.values[p as usize] = p.clamp(s.model, v as i32);
        });
    }

    /// Mueve una perilla. En el modo scene va a la scene; con un paso tomado,
    /// al paso; grabando, al paso que suena; si no, al sonido.
    pub(crate) fn set_value_on(&mut self, pad: usize, p: Param, v: i32) {
        let v = p.clamp(self.model(pad), v);
        if self.in_scene() && p.in_scene() {
            let n = self.scene;
            return self.edit_scene(n, |s| s.locks[pad][p as usize] = v);
        }
        if self.hold && pad == self.pad {
            return self.set_lock(pad, self.step, p, v);
        }
        if self.rec
            && self.gui.playing
            && p.in_scene()
            && let Some(at) = self.pos(pad)
        {
            self.set_lock(pad, at as usize, p, v);
            self.send(Cmd::Turn { pad, param: p, value: v });
            return;
        }
        self.set_param(pad, p, v);
    }

    pub(crate) fn set_value(&mut self, p: Param, v: i32) {
        self.set_value_on(self.pad, p, v);
    }

    /// El que sigue (o el de atrás, a `by`) de un valor: un destino de LFO va
    /// por su lista, no por el número, y un sample por los que hay.
    pub(crate) fn stepped(&self, pad: usize, p: Param, now: u8, by: i32) -> i32 {
        let list: Vec<u8> = match p {
            Param::Dst => lfo_dests(self.model(pad)).collect(),
            Param::Smp => std::iter::once(0).chain((1..=POOL as u8).filter(|&s| self.pool[s as usize - 1].is_some())).collect(),
            _ => return now as i32 + by,
        };
        let at = list.iter().position(|&v| v == now).unwrap_or(0) as i32;
        list[(at + by).clamp(0, list.len() as i32 - 1) as usize] as i32
    }

    pub(crate) fn nudge_on(&mut self, pad: usize, p: Param, by: i32) {
        let now = self.value_on(pad, p);
        self.set_value_on(pad, p, self.stepped(pad, p, now, by));
    }

    pub(crate) fn nudge(&mut self, p: Param, by: i32) {
        self.nudge_on(self.pad, p, by);
    }

    /// Saca el valor del paso o de la scene; sin ninguno, vuelve al del modelo.
    pub(crate) fn reset_value_on(&mut self, pad: usize, p: Param) {
        if self.in_scene() && p.in_scene() {
            let n = self.scene;
            self.edit_scene(n, |s| s.locks[pad][p as usize] = NO_LOCK);
        } else if self.hold && pad == self.pad {
            self.edit_trig(pad, self.step, |t| t.locks[p as usize] = NO_LOCK);
        } else {
            self.set_param(pad, p, p.default_for(self.model(pad)));
        }
    }

    /// Fija un valor en un paso. Uno vacío pasa a ser un trig de lock.
    pub fn set_lock(&mut self, pad: usize, step: usize, p: Param, v: u8) {
        let v = p.clamp(self.model(pad), v as i32);
        self.edit_trig(pad, step, |t| {
            if t.kind == TrigKind::Off {
                t.kind = TrigKind::Lock;
            }
            t.locks[p as usize] = v;
        });
    }

    pub(crate) fn set_send(&mut self, s: Send, v: i32) {
        self.edit_kit(|k| k.sends[s as usize] = v.clamp(0, 127) as u8);
    }

    // ---------- las perillas de la miniatura ----------

    /// Asigna una perilla (`None` = la libera). Un parámetro va en una sola:
    /// la que lo tenía lo suelta.
    pub(crate) fn assign_macro(&mut self, knob: usize, to: Option<(usize, Param)>) {
        self.edit_kit(|k| {
            for m in &mut k.macros {
                if to.is_some() && *m == to {
                    *m = None;
                }
            }
            k.macros[knob] = to;
        });
    }

    pub(crate) fn macros(&self) -> &Macros {
        &self.kit().macros
    }

    /// Qué perilla de la miniatura mueve ese parámetro del pad elegido.
    pub(crate) fn macro_of(&self, p: Param) -> Option<usize> {
        self.macros().iter().position(|m| *m == Some((self.pad, p)))
    }

    /// Cambia el pattern a la vista. Una perilla de la miniatura agarrada se
    /// suelta: en el kit nuevo puede mover otra cosa.
    fn show_pattern(&mut self, id: usize) {
        if id != self.pattern && matches!(self.gui.drag, Some(crate::gui::Drag::Macro(..))) {
            self.gui.drag = None;
        }
        self.pattern = id;
    }

    // ---------- mutes, scenes y crossfader ----------

    fn send_mutes(&mut self) {
        for pad in 0..TRACKS {
            let on = self.silenced(pad);
            self.send(Cmd::Mute { pad, on });
        }
    }

    pub fn set_mute(&mut self, pad: usize, on: bool) {
        self.mutes[pad] = on;
        self.send_mutes();
    }

    pub(crate) fn toggle_solo(&mut self, pad: usize) {
        self.solos[pad] = !self.solos[pad];
        self.send_mutes();
    }

    pub fn set_xfade(&mut self, x: i32) {
        self.xfade = x.clamp(0, 127) as u8;
        self.send(Cmd::Xfade(self.xfade));
    }

    /// Un clic en una scene: con A o B apretado, va a ese lado; si no, es la
    /// que se edita.
    pub(crate) fn pick_scene(&mut self, n: usize) {
        if n >= SCENES {
            return;
        }
        match self.arm.take() {
            Some(side) => self.edit_kit(|k| k.sides[side as usize] = n as u8),
            None => self.scene = n,
        }
    }

    pub(crate) fn toggle_arm(&mut self, side: bool) {
        self.arm = if self.arm == Some(side) { None } else { Some(side) };
    }

    // ---------- trigs ----------

    /// Un clic en un paso: pone un golpe, o lo vacía.
    pub fn set_trig(&mut self, pad: usize, step: usize, on: bool) {
        self.edit_trig(pad, step, |t| {
            if on && t.kind != TrigKind::Hit {
                t.kind = TrigKind::Hit;
            } else if !on {
                *t = Trig::default();
            }
        });
    }

    pub(crate) fn toggle_lock_trig(&mut self, pad: usize, step: usize) {
        self.edit_trig(pad, step, |t| {
            *t = if t.kind == TrigKind::Lock { Trig::default() } else { Trig { kind: TrigKind::Lock, locks: t.locks, ..Trig::default() } };
        });
    }

    /// Largo del pad (o del pattern, si van juntos).
    pub(crate) fn length(&self, pad: usize) -> usize {
        self.pat().track_clock(pad).0
    }

    pub(crate) fn set_length(&mut self, len: i32) {
        let len = len.clamp(1, STEPS as i32) as u8;
        if self.pat().per_track {
            self.edit_track(self.pad, |t| t.length = len);
        } else {
            self.edit_pattern(|p| p.length = len);
        }
    }

    pub(crate) fn nudge_speed(&mut self, by: i32) {
        let speed = (self.pat().track_clock(self.pad).1 as i32 + by).clamp(0, SPEEDS.len() as i32 - 1) as u8;
        if self.pat().per_track {
            self.edit_track(self.pad, |t| t.speed = speed);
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

    /// Repite lo que hay a continuación, con el doble de largo.
    pub(crate) fn double(&mut self) {
        let len = self.length(self.pad);
        if len * 2 > STEPS {
            self.message = t("td.full").into();
            return;
        }
        if self.pat().per_track {
            self.edit_track(self.pad, |t| {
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

    pub(crate) fn rotate(&mut self, right: bool) {
        let len = self.length(self.pad);
        self.edit_track(self.pad, |t| if right { t.trigs[..len].rotate_right(1) } else { t.trigs[..len].rotate_left(1) });
    }

    pub(crate) fn clear_track(&mut self, pad: usize) {
        self.edit_track(pad, |t| t.trigs = [Trig::default(); STEPS]);
    }

    /// Reparte `n` golpes parejos. Los que ya estaban en su lugar quedan como
    /// son, y los trigs de lock no se tocan.
    pub(crate) fn spread(&mut self, n: usize) {
        let len = self.length(self.pad);
        let on = euclid(n, len);
        self.edit_track(self.pad, |t| {
            for (s, g) in t.trigs[..len].iter_mut().enumerate() {
                match (on(s), g.kind) {
                    (true, TrigKind::Off | TrigKind::Lock) => g.kind = TrigKind::Hit,
                    (false, TrigKind::Hit) => *g = Trig::default(),
                    _ => {}
                }
            }
        });
    }

    // ---------- elegir ----------

    pub(crate) fn select_pad(&mut self, pad: usize) {
        if pad != self.pad && pad < TRACKS {
            self.pad = pad;
            self.hold = false;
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

    pub fn set_rec(&mut self, on: bool) {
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

    /// El valor de RATE con el que repiten los pads apretados.
    fn roll_rate(&self) -> u8 {
        // Lugares de 1/8, 1/16 y 1/32 (y de sus tresillos) en RETRIG_RATES, más uno.
        const PLAIN: [u8; 3] = [7, 9, 12];
        const TRIPLET: [u8; 3] = [8, 11, 14];
        self.roll.map_or(NO_LOCK, |i| if self.triplet { TRIPLET[i] } else { PLAIN[i] })
    }

    /// Toca un pad con esa fuerza y, si se dice, otra nota.
    pub fn hit(&mut self, pad: usize, vel: u8, note: Option<u8>) {
        let mut locks = if self.hold && pad == self.pad { self.trig(pad, self.step).locks } else { EMPTY_LOCKS };
        locks[Param::Rate as usize] = self.roll_rate();
        if let Some(n) = note {
            locks[Param::Note as usize] = n;
        }
        let vel = if self.accent { 127 } else if self.fixed { self.vel } else { vel };
        self.send(Cmd::Hit { pad, vel: vel.max(1), locks: Box::new(locks) });
    }

    /// La nota del pad `n` en el modo cromático: el 1 es la del sonido.
    pub(crate) fn chrom_note(&self, n: usize) -> u8 {
        (CENTER as i32 + n as i32 + self.octave * 12).clamp(0, 127) as u8
    }

    /// Aprieta el pad `n`: lo que hace depende del modo.
    pub(crate) fn press(&mut self, who: Holder, n: usize, vel: u8) {
        if n >= TRACKS || self.held.iter().any(|h| h.0 == who) {
            return;
        }
        let sounds = match self.pad_mode() {
            PadMode::Play => {
                self.select_pad(n);
                // Con el navegador abierto, elegir un pad es elegir a dónde va.
                if !self.select_only {
                    self.hit(n, vel, None);
                }
                n
            }
            PadMode::Mute => return self.set_mute(n, !self.mutes[n]),
            PadMode::Chrom => {
                self.hit(self.pad, vel, Some(self.chrom_note(n)));
                self.pad
            }
            PadMode::Vel => {
                self.vel = level_of(n);
                let (fixed, accent) = (std::mem::take(&mut self.fixed), std::mem::take(&mut self.accent));
                self.hit(self.pad, level_of(n), None);
                (self.fixed, self.accent) = (fixed, accent);
                self.pad
            }
            PadMode::Scene => return self.pick_scene(n),
        };
        self.held.push((who, sounds));
    }

    pub(crate) fn lift(&mut self, who: Holder) -> bool {
        let Some(i) = self.held.iter().position(|h| h.0 == who) else { return false };
        let (_, pad) = self.held.remove(i);
        self.send(Cmd::Lift(pad));
        true
    }

    /// Hace sonar un paso como está.
    pub(crate) fn audition(&mut self, pad: usize, step: usize) {
        let trig = *self.trig(pad, step);
        let mut locks = trig.locks;
        locks[Param::Rate as usize] = NO_LOCK;
        let vel = (trig.strength(self.pat().accent) * 127.0) as u8;
        self.send(Cmd::Hit { pad, vel: vel.max(1), locks: Box::new(locks) });
    }

    // ---------- sonidos ----------

    pub(crate) fn set_model(&mut self, pad: usize, m: Model) {
        self.edit_kit(|k| k.sounds[pad] = Sound { name: Name::default(), ..k.sounds[pad].with_model(m) });
    }

    pub(crate) fn step_model(&mut self, by: i32) {
        let n = Model::ALL.len() as i32;
        let m = Model::ALL[(self.sound().model as i32 + by).rem_euclid(n) as usize];
        self.set_model(self.pad, m);
    }

    pub(crate) fn preset_names(&self) -> Vec<(bool, String)> {
        // Los modelos pelados ya están en su propia lista.
        self.factory[Model::ALL.len()..].iter().map(|p| (false, p.name.clone())).chain(self.own.iter().map(|p| (true, p.name.clone()))).collect()
    }

    pub(crate) fn preset(&self, i: usize) -> Option<&Preset> {
        let made = &self.factory[Model::ALL.len()..];
        made.get(i).or_else(|| self.own.get(i.checked_sub(made.len())?))
    }

    /// Pone un sonido en el pad. El sample y el grupo de choke son del pad:
    /// quedan.
    pub(crate) fn load_preset(&mut self, i: usize) {
        let Some(p) = self.preset(i).cloned() else { return };
        let pad = self.pad;
        self.edit_kit(|k| {
            let old = k.sounds[pad].values;
            k.sounds[pad] = Sound { name: Name::new(&p.name), ..p.sound };
            for q in block(Group::Smp).into_iter().chain([Param::Choke]) {
                k.sounds[pad].values[q as usize] = old[q as usize];
            }
        });
        self.message = format!("{} · {}", PAD_NAMES[pad], p.name);
    }

    pub(crate) fn read_own(&mut self) {
        if let Some(path) = &self.preset_path {
            match presets::read(path) {
                Ok(own) => self.own = own,
                Err(e) => self.message = e,
            }
        }
    }

    /// Guarda el sonido del pad con ese nombre; uno propio con el mismo
    /// nombre se reemplaza. El sample es del proyecto: no va.
    pub(crate) fn save_preset(&mut self, name: &str) -> Result<(), String> {
        let name = Name::new(name.trim());
        if name.as_str().is_empty() {
            return Err(t("tf.preset_name").into());
        }
        let Some(path) = self.preset_path.clone() else { return Err(t("tf.preset_nowhere").into()) };
        // Se lee de nuevo: otra teledrumz puede haber guardado los suyos. Un
        // archivo que no se entiende no se pisa.
        let mut own = presets::read(&path)?;
        let mut sound = Sound { name, ..*self.sound() };
        for p in block(Group::Smp).into_iter().chain([Param::Choke]) {
            sound.values[p as usize] = p.default_value();
        }
        let new = Preset { name: name.as_str().into(), sound };
        match own.iter_mut().find(|p| p.name == new.name) {
            Some(p) => *p = new,
            None => own.push(new),
        }
        presets::write(&path, &own)?;
        self.own = own;
        let pad = self.pad;
        self.edit_kit(|k| k.sounds[pad].name = name);
        self.message = format!("{} «{}»", t("td.sound_saved"), name.as_str());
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

    /// El modelo como sale de fábrica, con el sample y el choke del pad.
    pub(crate) fn init_sound(&mut self, pad: usize) {
        self.edit_kit(|k| {
            let old = k.sounds[pad];
            let mut s = Sound::new(old.model);
            for p in block(Group::Smp).into_iter().chain([Param::Choke]) {
                s.values[p as usize] = old.values[p as usize];
            }
            k.sounds[pad] = s;
        });
    }

    // ---------- kits ----------

    pub(crate) fn choose_kit(&mut self, k: usize) {
        self.edit_pattern(|p| p.kit = k.min(KITS - 1) as u8);
    }

    /// Un lugar sin usar: como vino y que ningún pattern con algo elige.
    fn free_kit(&self) -> Option<usize> {
        let blank = presets::blank_kits();
        let used = |k: usize| self.patterns.iter().any(|p| p.kit as usize == k && (!p.is_empty() || p.kit != 0));
        (0..KITS).filter(|&k| !used(k)).filter(|&k| self.kits[k].name.as_str().is_empty()).find(|&k| *self.kits[k] == *blank[k])
    }

    /// Una copia del kit a la vista en un lugar libre, para este pattern.
    pub(crate) fn save_kit_as(&mut self, name: &str) -> Result<(), String> {
        let k = self.free_kit().ok_or_else(|| t("td.kits_full").to_string())?;
        let mut kit = self.kit().clone();
        kit.name = Name::new(name.trim());
        self.put_kit(k, Arc::new(kit));
        self.choose_kit(k);
        self.message = format!("{} «{}»", t("td.kit_saved"), self.kit_name(k));
        Ok(())
    }

    // ---------- samples ----------

    pub(crate) fn sample_of(&self, pad: usize) -> Option<&PoolEntry> {
        let slot = self.value_on(pad, Param::Smp) as usize;
        self.pool[..].get(slot.checked_sub(1)?)?.as_ref()
    }

    fn set_slot(&mut self, slot: usize, e: Option<PoolEntry>) {
        let sample = e.as_ref().and_then(|e| e.sample.clone());
        self.pool[slot] = e;
        self.send(Cmd::Sample(slot, sample));
    }

    /// Los lugares del pool que algún kit, scene o paso usa.
    fn used_slots(&self) -> [bool; POOL + 1] {
        let mut used = [false; POOL + 1];
        let p = Param::Smp as usize;
        let kits = self.kits.iter().flat_map(|k| k.sounds.iter().map(|s| s.values[p]).chain(k.scenes.iter().flat_map(|s| s.locks.iter().map(|l| l[p]))));
        let steps = self.patterns.iter().flat_map(|q| &q.tracks).flat_map(|t| t.trigs.iter().map(|g| g.locks[p]));
        for v in kits.chain(steps).filter(|&v| v as usize <= POOL) {
            used[v as usize] = true;
        }
        used
    }

    /// El lugar de un sample en el pool; si no estaba, entra en uno libre o
    /// en uno que ya nadie usa.
    fn add_to_pool(&mut self, e: PoolEntry) -> Result<usize, String> {
        if let Some(slot) = self.pool.iter().position(|p| p.as_ref().is_some_and(|p| p.source == e.source && p.sample.is_some())) {
            return Ok(slot);
        }
        let free = self.pool.iter().position(Option::is_none).or_else(|| {
            let used = self.used_slots();
            (0..POOL).find(|&s| !used[s + 1])
        });
        let slot = free.ok_or_else(|| t("td.pool_full").to_string())?;
        self.set_slot(slot, Some(e));
        Ok(slot)
    }

    /// Carga un archivo en un pad.
    pub fn load_into(&mut self, path: &Path, pad: usize) {
        match Sample::load(path) {
            Ok(s) => self.put_sample(path, Arc::new(s), pad),
            Err(e) => self.message = format!("{}: {e}", path.display()),
        }
    }

    pub(crate) fn put_sample(&mut self, path: &Path, sample: Arc<Sample>, pad: usize) {
        let source = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()).to_string_lossy().into_owned();
        let entry = PoolEntry { source, sample: Some(sample) };
        let name = entry.name();
        match self.add_to_pool(entry) {
            Ok(slot) => {
                self.set_value_on(pad, Param::Smp, slot as i32 + 1);
                self.message = format!("{name} > {}", PAD_NAMES[pad]);
            }
            Err(e) => self.message = e,
        }
    }

    /// Escucha un sample por la salida CUE (`None` = corta).
    pub(crate) fn listen(&mut self, sample: Option<Arc<Sample>>) {
        self.send(Cmd::Audition(sample));
    }

    /// Toca el pad elegido con ese sample, sin cargarlo.
    pub(crate) fn try_sample(&mut self, sample: Arc<Sample>) {
        self.send(Cmd::Sample(POOL, Some(sample)));
        let mut locks = EMPTY_LOCKS;
        locks[Param::Smp as usize] = TRYING;
        self.send(Cmd::Hit { pad: self.pad, vel: self.vel, locks: Box::new(locks) });
    }

    // ---------- copiar y pegar patterns ----------

    pub(crate) fn copy_pattern(&mut self, id: usize) {
        let pattern = Arc::clone(&self.patterns[id]);
        let kit = Arc::clone(&self.kits[(pattern.kit as usize).min(KITS - 1)]);
        let p = Param::Smp as usize;
        let mut slots: Vec<u8> = kit.sounds.iter().map(|s| s.values[p]).chain(kit.scenes.iter().flat_map(|s| s.locks.iter().map(|l| l[p]))).chain(pattern.tracks.iter().flat_map(|t| t.trigs.iter().map(|g| g.locks[p]))).collect();
        slots.sort_unstable();
        slots.dedup();
        let samples = slots.into_iter().filter(|&s| s != 0 && s as usize <= POOL).filter_map(|s| Some((s, self.pool[s as usize - 1].clone()?))).collect();
        COPIED.set(Some(Copied { pattern, kit, samples }));
    }

    /// Pega el pattern copiado, con su kit: si acá ya hay uno igual usa ese;
    /// si no, va a un lugar libre. `false` = no había nada copiado.
    pub(crate) fn paste_pattern(&mut self, id: usize) -> Result<bool, String> {
        let Some(c) = COPIED.with_borrow(Clone::clone) else { return Ok(false) };
        // Los samples tienen otro número acá.
        let mut to = [NO_LOCK; POOL + 1];
        to[0] = 0;
        for (slot, entry) in c.samples {
            to[slot as usize] = self.add_to_pool(entry)? as u8 + 1;
        }
        let p = Param::Smp as usize;
        let map = |v: &mut u8| {
            if let Some(&new) = to.get(*v as usize).filter(|&&n| n != NO_LOCK) {
                *v = new;
            }
        };
        let mut kit = (*c.kit).clone();
        kit.sounds.iter_mut().for_each(|s| map(&mut s.values[p]));
        for s in &mut kit.scenes {
            if s.locks.iter().any(|l| l[p] != NO_LOCK) {
                Arc::make_mut(s).locks.iter_mut().for_each(|l| map(&mut l[p]));
            }
        }
        let mut pattern = (*c.pattern).clone();
        for tr in &mut pattern.tracks {
            if tr.trigs.iter().any(|g| g.locks[p] != NO_LOCK) {
                Arc::make_mut(tr).trigs.iter_mut().for_each(|g| map(&mut g.locks[p]));
            }
        }
        let same = (pattern.kit as usize..KITS).chain(0..KITS).find(|&k| *self.kits[k] == kit);
        let k = match same {
            Some(k) => k,
            None => {
                let k = self.free_kit().ok_or_else(|| t("td.kits_full").to_string())?;
                self.put_kit(k, Arc::new(kit));
                k
            }
        };
        pattern.kit = k as u8;
        self.put_pattern(id, Arc::new(pattern));
        Ok(true)
    }

    /// Una secuencia de muestra, para probar y para las capturas.
    pub fn demo(&mut self) {
        const ROWS: [&str; TRACKS] = [
            "x...x...x...x...x...x...x..xx...", "....x.......x.......x.......x.x.", "..........x............x........", "............x...............x...",
            "", "...............x..............x.", "..............x..............x..", ".............x..............x...",
            "x.x.x.x.x.x.x.x.x.x.x.x.x.x.xxxx", "..x...x...x...x...x...x...x...x.", "x...............................", "...x..x....x......x..x....x.....",
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx", "......x.........x.....x.........", "x.....x...x.....x.....x...x.....", "",
        ];
        self.edit_pattern(|p| {
            p.length = 32;
            p.swing = 54;
            for (t, row) in p.tracks.iter_mut().zip(ROWS).filter(|(_, r)| !r.is_empty()) {
                let t = Arc::make_mut(t);
                for (s, _) in row.chars().enumerate().filter(|c| c.1 == 'x') {
                    t.trigs[s] = Trig::HIT;
                    if s % 2 == 1 {
                        t.trigs[s].locks[Param::Vel as usize] = 70;
                    }
                }
            }
            let kick = Arc::make_mut(&mut p.tracks[0]);
            kick.trigs[4].accent = true;
            kick.trigs[4].locks[Param::S2 as usize] = 84;
            kick.trigs[4].locks[Param::SndR as usize] = 40;
            kick.trigs[27].locks[Param::Cond as usize] = cond_of_ratio(1, 2).unwrap_or(0);
        });
        let put = |s: &mut Scene, list: &[(usize, Param, u8)]| list.iter().for_each(|&(pad, p, v)| s.locks[pad][p as usize] = v);
        self.edit_kit(|k| {
            let mut made = |n: usize, name: &str, list: &[(usize, Param, u8)]| {
                let mut s = Scene { name: Name::new(name), ..Scene::default() };
                put(&mut s, list);
                k.scenes[n] = Arc::new(s);
            };
            made(0, "dry", &[(3, Param::SndR, 0), (1, Param::SndR, 0)]);
            made(2, "space", &[(3, Param::SndR, 96), (8, Param::S2, 70), (0, Param::S1, 52), (5, Param::SndD, 64)]);
            made(3, "no kick", &[(0, Param::Vol, 0)]);
            k.sides = [0, 2];
        });
    }

    #[cfg(test)]
    pub(crate) fn presets_at(&mut self, path: PathBuf) {
        self.preset_path = Some(path);
        self.read_own();
    }

    /// Para tests y host: carga un proyecto desde texto TOML.
    pub fn load_str(&mut self, text: &str) -> Result<(), String> {
        let table: toml::Table = text.parse().map_err(|e| format!("{e}"))?;
        self.load(&table, Path::new("."))
    }
}

impl MachineUi for TeledrumzUi {
    fn name(&self) -> &str {
        "teledrumz"
    }

    fn render(&mut self, frame: &mut Frame, area: Area, _host: &HostView) {
        // Se dibuja en la ventana; en la terminal sólo se dice qué suena.
        self.poll();
        let text = format!("teledrumz · {} · {} {}", pattern_name(self.pattern), PAD_NAMES[self.pad], self.sound().model.name());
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

    fn tile_mouse(&mut self, _body: tele_gfx::widgets::Rect, event: tele_gfx::MouseEvent) -> bool {
        self.gui_tile_mouse(event)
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

    /// Un archivo soltado va al pad que tiene debajo; fuera de los pads, al elegido.
    fn drop_file(&mut self, path: &Path) {
        self.message.clear();
        if Sample::is_audio(path) {
            self.load_into(path, self.gui.over_pad.unwrap_or(self.pad));
        }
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
        vec![t("td.hint.step").into()]
    }

    fn surface_pads(&self, cols: usize, rows: usize) -> Vec<SurfacePad> {
        self.pattern_pads(cols, rows)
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
        self.drum_pads(cols, rows)
    }

    fn surface_steps_pad(&mut self, col: usize, row: usize, cols: usize, rows: usize) {
        self.drum_pad(col, row, cols, rows);
    }

    fn surface_steps_scroll(&mut self, dx: i32, dy: i32, _cols: usize, _rows: usize) {
        if self.mode == PadMode::Chrom && dx != 0 {
            self.shift_octave(dx);
        } else if dx != 0 {
            self.select_pad((self.pad as i32 + dx).rem_euclid(TRACKS as i32) as usize);
        }
        if dy != 0 {
            self.turn_page(dy);
        }
    }

    /// A la derecha de los pads: las fuerzas o los pasos del pad elegido.
    fn surface_next_mode(&mut self) {
        self.gui.surface_mutes = false;
        self.gui.surface_seq = !self.gui.surface_seq;
        self.message = t(if self.gui.surface_seq { "td.pads_steps" } else { "td.pads_vel" }).into();
    }

    fn surface_mode_on(&self) -> bool {
        self.gui.surface_seq
    }

    fn surface_next_mutes(&mut self) {
        self.gui.surface_mutes = !self.gui.surface_mutes;
        self.message = t(if self.gui.surface_mutes { "td.pads_mutes" } else { "td.pads_play" }).into();
    }

    fn surface_mutes_on(&self) -> bool {
        self.gui.surface_mutes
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
        self.select_pad((self.pad as i32 + by).rem_euclid(TRACKS as i32) as usize);
        true
    }

    /// Los botones de disparo tocan los primeros pads o, con A o B apretado,
    /// eligen la scene de ese lado.
    fn surface_triggers(&self, n: usize) -> Vec<PadLight> {
        (0..n.min(TRACKS))
            .map(|i| match self.arm {
                Some(side) if self.kit().sides[side as usize] as usize == i => PadLight::On,
                Some(_) if self.kit().scenes[i].is_empty() => PadLight::Off,
                None if self.light(i) > 0.05 => PadLight::On,
                _ => PadLight::Dim,
            })
            .collect()
    }

    fn surface_trigger(&mut self, i: usize, _n: usize) {
        if self.arm.is_some() {
            self.pick_scene(i);
        } else if i < TRACKS {
            self.hit(i, self.vel, None);
        }
    }

    fn surface_side(&self) -> Option<bool> {
        self.arm
    }

    fn surface_next_side(&mut self) {
        self.arm = match self.arm {
            None => Some(false),
            Some(false) => Some(true),
            Some(true) => None,
        };
    }

    fn surface_stop(&mut self) {
        self.held.clear();
        self.send(Cmd::Panic);
    }

    fn surface_levels(&self) -> Vec<u8> {
        (0..TRACKS).map(|pad| self.value_on(pad, Param::Vol)).collect()
    }

    fn set_surface_level(&mut self, pad: usize, level: u8) {
        if pad < TRACKS {
            self.set_value_on(pad, Param::Vol, level as i32);
            self.message = format!("{} vol {}", PAD_NAMES[pad], level.min(127));
        }
    }

    fn surface_levels_at(&mut self, first: usize, n: usize) {
        self.message = format!("{} {}-{}", t("surface.levels"), PAD_NAMES[first.min(TRACKS - 1)], PAD_NAMES[(first + n).min(TRACKS) - 1]);
    }

    fn surface_knob(&self, k: usize) -> Option<u8> {
        let (pad, p) = self.macros().get(k).copied().flatten()?;
        Some((self.value_on(pad, p) as u32 * 127 / p.max(self.model(pad)).max(1) as u32) as u8)
    }

    fn set_surface_knob(&mut self, k: usize, position: u8) {
        if let Some((pad, p)) = self.macros().get(k).copied().flatten() {
            self.touch_macro(k);
            self.set_value_on(pad, p, (position as i32 * p.max(self.model(pad)) as i32 + 63) / 127);
        }
    }

    fn surface_has_fader(&self) -> bool {
        true
    }

    fn surface_fader(&mut self, position: u8) -> bool {
        self.set_xfade(position as i32);
        true
    }

    fn midi_cc(&mut self, _channel: u8, cc: u8, value: u8) {
        if let Some(k) = CC_PARAMS.iter().position(|&c| c == cc) {
            self.set_surface_knob(k, value);
        } else if cc == CC_XFADE {
            self.set_xfade(value as i32);
        }
    }

    fn collect_samples(&mut self, project_dir: &Path) -> Result<usize, String> {
        let dir = &project_dir.join("samples");
        let mut copied = 0;
        for e in self.pool.iter_mut().flatten().filter(|e| e.sample.is_some()) {
            let from = PathBuf::from(&e.source);
            // Lo que ya está en la carpeta del proyecto se queda donde está.
            let inside = match (std::fs::canonicalize(&from), std::fs::canonicalize(project_dir)) {
                (Ok(f), Ok(d)) => f.starts_with(d),
                _ => false,
            };
            if inside {
                continue;
            }
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let to = free_name(dir, &from);
            if !to.exists() {
                std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
                copied += 1;
            }
            e.source = to.to_string_lossy().into_owned();
        }
        Ok(copied)
    }

    fn undo_snapshot(&self) -> Option<Box<dyn std::any::Any>> {
        Some(Box::new(UndoSnap { patterns: self.patterns.clone(), kits: self.kits.clone(), mutes: self.mutes, solos: self.solos, pool: self.pool.clone() }))
    }

    fn undo_changed(&self, snapshot: &dyn std::any::Any) -> bool {
        let Some(s) = snapshot.downcast_ref::<UndoSnap>() else { return false };
        self.mutes != s.mutes
            || self.solos != s.solos
            || self.patterns.iter().zip(&s.patterns).any(|(a, b)| !Arc::ptr_eq(a, b))
            || self.kits.iter().zip(&s.kits).any(|(a, b)| !Arc::ptr_eq(a, b))
    }

    fn undo_cost(&self, snapshot: &dyn std::any::Any) -> usize {
        let Some(s) = snapshot.downcast_ref::<UndoSnap>() else { return 0 };
        // Lo que sólo la foto tiene.
        let tracks = s.patterns.iter().filter(|p| Arc::strong_count(p) == 1).flat_map(|p| &p.tracks).filter(|t| Arc::strong_count(t) == 1).count();
        let kits = s.kits.iter().filter(|k| Arc::strong_count(k) == 1);
        let scenes = kits.clone().flat_map(|k| &k.scenes).filter(|s| Arc::strong_count(s) == 1).count();
        tracks * std::mem::size_of::<Track>() + kits.count() * std::mem::size_of::<Kit>() + scenes * std::mem::size_of::<Scene>() + 8192
    }

    fn undo_restore(&mut self, snapshot: Box<dyn std::any::Any>) {
        let Ok(s) = snapshot.downcast::<UndoSnap>() else { return };
        for (slot, e) in s.pool.into_iter().enumerate() {
            if e.as_ref().map(|e| &e.source) != self.pool[slot].as_ref().map(|e| &e.source) {
                self.set_slot(slot, e);
            }
        }
        for (k, kit) in s.kits.into_iter().enumerate() {
            if !Arc::ptr_eq(&kit, &self.kits[k]) {
                self.put_kit(k, kit);
            }
        }
        for (id, p) in s.patterns.into_iter().enumerate() {
            if !Arc::ptr_eq(&p, &self.patterns[id]) {
                self.put_pattern(id, p);
            }
        }
        (self.mutes, self.solos) = (s.mutes, s.solos);
        self.send_mutes();
    }

    fn save(&self, base_dir: &Path) -> toml::Table {
        let samples = self.pool.iter().enumerate().filter_map(|(i, e)| Some(file::SampleFile { slot: i as u8 + 1, source: relative_source(&e.as_ref()?.source, base_dir) })).collect();
        let saving = file::Saving { patterns: &self.patterns, kits: &self.kits, current: self.pattern, xfade: self.xfade, mutes: &self.mutes, samples };
        toml::Table::try_from(file::to_file(saving)).unwrap_or_default()
    }

    fn load(&mut self, table: &toml::Table, base_dir: &Path) -> Result<(), String> {
        self.read_own();
        self.base_dir = Some(base_dir.to_path_buf());
        if table.is_empty() {
            return Ok(());
        }
        let err = |e: toml::de::Error| format!("teledrumz: {e}");
        // El primer teledrumz no escribía el número de formato.
        let (loaded, current, samples) = if table.contains_key("format") {
            let f: file::TeledrumzFile = table.clone().try_into().map_err(err)?;
            let loaded = file::from_file(&f)?;
            (loaded, (f.current as usize).saturating_sub(1), f.samples)
        } else {
            let f: old::OldFile = table.clone().try_into().map_err(err)?;
            (old::convert(&f)?, 0, Vec::new())
        };
        let mut warnings = loaded.warnings;
        let mut pool: Pool = vec![None; POOL];
        let mut moved = 0;
        for s in samples {
            let slot = file::index(s.slot, POOL, "sample")?;
            let mut path = base_dir.join(&s.source);
            if !path.is_file()
                && let Some(found) = find_moved(&path, base_dir)
            {
                path = found;
                moved += 1;
            }
            // Un archivo que falta no impide abrir el proyecto.
            let sample = Sample::load(&path).map(Arc::new).map_err(|e| warnings.push(format!("{}: {e}", path.display()))).ok();
            pool[slot] = Some(PoolEntry { source: path.to_string_lossy().into_owned(), sample });
        }
        for (slot, e) in pool.into_iter().enumerate() {
            if e.is_some() || self.pool[slot].is_some() {
                self.set_slot(slot, e);
            }
        }
        for (k, kit) in loaded.kits.into_iter().enumerate() {
            if kit != self.kits[k] {
                self.put_kit(k, kit);
            }
        }
        for (id, p) in loaded.patterns.into_iter().enumerate() {
            if p != self.patterns[id] {
                self.put_pattern(id, p);
            }
        }
        (self.mutes, self.solos) = (loaded.mutes, [false; TRACKS]);
        self.send_mutes();
        self.set_xfade(loaded.xfade as i32);
        self.select_pattern(current.min(PATTERNS - 1));
        if moved > 0 {
            warnings.insert(0, t("tt.moved").replace("{n}", &moved.to_string()));
        }
        if !warnings.is_empty() {
            self.message = warnings.join(" · ");
        }
        Ok(())
    }
}
