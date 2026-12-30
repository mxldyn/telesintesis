//! Deshacer y rehacer global.
//!
//! No hay un comando por cada cosa que se toca: el host guarda una foto del
//! estado (el mixer, el tempo y lo que cada máquina diga que se deshace) y
//! cada cuadro mira si cambió. Una acción es lo que cambia entre dos
//! fronteras: un clic o una tecla nuevos, o 400 ms sin tocar nada. Así un
//! arrastre de perilla, un trazo de trigs o una tanda de vueltas de rueda
//! son un solo paso.
//!
//! Las fotos comparten lo que no cambió (los patterns y parts de teletrack
//! van en `Arc`), así que cada paso cuesta sólo lo que se editó. La historia
//! se acota por memoria y por cantidad de pasos.

use crate::App;
use crate::setup::Setup;
use std::any::Any;
use std::time::{Duration, Instant};
use tele_engine::EngineCmd;

/// Pasos que se guardan como mucho.
const MAX_STEPS: usize = 2000;
/// Memoria que pueden retener los pasos viejos (copias de lo editado).
const BUDGET: usize = 384 << 20;
/// Sin tocar nada durante este tiempo, la acción en curso se cierra.
const IDLE: Duration = Duration::from_millis(400);

enum Entry {
    Setup(Box<Setup>),
    Tempo(f64),
    Machine(String, Box<dyn Any>),
}

struct Step {
    entries: Vec<Entry>,
    cost: usize,
}

/// Cómo estaba todo al cerrarse la última acción.
struct Base {
    setup: Setup,
    tempo: f64,
    machines: Vec<(String, Option<Box<dyn Any>>)>,
}

pub(crate) struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    base: Option<Base>,
    last_input: Instant,
    /// El tempo tarda un cuadro en llegar al motor: tras deshacerlo no se mira.
    quiet_until: Instant,
}

impl History {
    pub(crate) fn new() -> Self {
        let now = Instant::now();
        Self { undo: Vec::new(), redo: Vec::new(), base: None, last_input: now, quiet_until: now }
    }

    fn total_cost(&self) -> usize {
        self.undo.iter().chain(&self.redo).map(|s| s.cost).sum()
    }

    fn trim(&mut self) {
        while self.undo.len() > MAX_STEPS || (self.total_cost() > BUDGET && !self.undo.is_empty()) {
            self.undo.remove(0);
        }
    }
}

impl App {
    fn history_snapshot(&self, tempo: f64) -> Base {
        Base {
            setup: self.setup.clone(),
            tempo,
            machines: self.instances.iter().zip(&self.machines).map(|(i, m)| (i.id.clone(), m.undo_snapshot())).collect(),
        }
    }

    /// Empieza una historia nueva desde el estado de ahora (otro proyecto, o
    /// máquinas que se agregaron o quitaron).
    pub(crate) fn history_reset(&mut self) {
        let tempo = self.engine.status().tempo();
        let base = self.history_snapshot(tempo);
        let h = &mut self.history;
        h.undo.clear();
        h.redo.clear();
        h.base = Some(base);
        h.quiet_until = Instant::now() + Duration::from_millis(500);
    }

    /// El lugar que una miniatura recibe sola (máquina nueva, proyecto de
    /// antes) no es un paso que deshacer: la foto lo toma como propio.
    pub(crate) fn history_absorb_tiles(&mut self) {
        if let Some(base) = &mut self.history.base {
            base.setup.tiles = self.setup.tiles.clone();
        }
    }

    /// Entró un evento de la persona. En una frontera (un clic o una tecla
    /// nuevos) lo hecho hasta ahora se cierra antes de que el evento actúe.
    pub(crate) fn history_input(&mut self, boundary: bool) {
        if boundary {
            self.history_commit();
        }
        self.history.last_input = Instant::now();
    }

    /// Cada cuadro: cierra la acción si pasó un rato sin tocar nada.
    pub(crate) fn history_tick(&mut self) {
        if self.loading.is_some() {
            return;
        }
        if self.history.base.is_none() {
            return self.history_reset();
        }
        if self.history.last_input.elapsed() >= IDLE {
            self.history_commit();
        }
    }

    /// Si algo cambió desde la última foto, lo anterior pasa a ser un paso.
    pub(crate) fn history_commit(&mut self) {
        let Some(mut base) = self.history.base.take() else { return };
        // Si las máquinas no son las de la foto, no hay con qué comparar.
        let same = base.machines.len() == self.instances.len() && base.machines.iter().zip(&self.instances).all(|(b, i)| b.0 == i.id);
        if !same {
            return self.history_reset();
        }
        let tempo = self.engine.status().tempo();
        let mut entries = Vec::new();
        let mut cost = 0;
        if base.setup != self.setup {
            entries.push(Entry::Setup(Box::new(std::mem::replace(&mut base.setup, self.setup.clone()))));
        }
        if Instant::now() >= self.history.quiet_until && (base.tempo - tempo).abs() > 0.04 {
            entries.push(Entry::Tempo(std::mem::replace(&mut base.tempo, tempo)));
        }
        for ((id, snap), machine) in base.machines.iter_mut().zip(&self.machines) {
            let Some(old) = snap.as_deref() else { continue };
            if machine.undo_changed(old) {
                cost += machine.undo_cost(old);
                let old = snap.take().expect("había foto");
                *snap = machine.undo_snapshot();
                entries.push(Entry::Machine(id.clone(), old));
            }
        }
        self.history.base = Some(base);
        if entries.is_empty() {
            return;
        }
        let h = &mut self.history;
        h.undo.push(Step { entries, cost: cost + 256 });
        h.redo.clear();
        h.trim();
    }

    /// Pone lo de `step` y devuelve el paso inverso (lo que había).
    fn history_apply(&mut self, step: Step) -> Step {
        let mut inverse = Vec::new();
        let mut cost = 0;
        for entry in step.entries {
            match entry {
                Entry::Setup(setup) => {
                    inverse.push(Entry::Setup(Box::new(self.setup.clone())));
                    let before = self.fx_counts();
                    self.setup = *setup;
                    self.push_setup();
                    self.drop_fx_since(&before);
                    self.push_cue();
                }
                Entry::Tempo(bpm) => {
                    inverse.push(Entry::Tempo(self.engine.status().tempo()));
                    self.engine.send(EngineCmd::SetTempo(bpm));
                }
                Entry::Machine(id, snap) => {
                    let Some(i) = self.instances.iter().position(|m| m.id == id) else { continue };
                    let Some(now) = self.machines[i].undo_snapshot() else { continue };
                    cost += self.machines[i].undo_cost(&*now);
                    self.machines[i].undo_restore(snap);
                    inverse.push(Entry::Machine(id, now));
                }
            }
        }
        // Lo que se acaba de poner es la nueva base.
        let tempo = self.engine.status().tempo();
        self.history.base = Some(self.history_snapshot(tempo));
        self.history.quiet_until = Instant::now() + Duration::from_millis(500);
        Step { entries: inverse, cost: cost + 256 }
    }

    pub(crate) fn undo(&mut self) {
        self.history_commit();
        let Some(step) = self.history.undo.pop() else {
            self.message = "nothing to undo".into();
            return;
        };
        let tempo_target = tempo_of(&step);
        let inverse = self.history_apply(step);
        if let (Some(t), Some(b)) = (tempo_target, self.history.base.as_mut()) {
            b.tempo = t;
        }
        self.history.redo.push(inverse);
        self.message = format!("undo ({} left)", self.history.undo.len());
    }

    pub(crate) fn redo(&mut self) {
        self.history_commit();
        let Some(step) = self.history.redo.pop() else {
            self.message = "nothing to redo".into();
            return;
        };
        let tempo_target = tempo_of(&step);
        let inverse = self.history_apply(step);
        if let (Some(t), Some(b)) = (tempo_target, self.history.base.as_mut()) {
            b.tempo = t;
        }
        self.history.undo.push(inverse);
        self.history.trim();
        self.message = format!("redo ({} left)", self.history.redo.len());
    }
}

/// El tempo que un paso va a poner, si cambia el tempo.
fn tempo_of(step: &Step) -> Option<f64> {
    step.entries.iter().find_map(|e| if let Entry::Tempo(t) = e { Some(*t) } else { None })
}
