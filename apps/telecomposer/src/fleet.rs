//! Las máquinas del proyecto: cuáles hay, en qué lugar del motor está cada
//! una y cómo se agregan y se quitan. Hay hasta [`MACHINE_SLOTS`] a la vez y
//! puede haber más de una del mismo tipo.

use crate::App;
use crate::home::{CHANNELS, Focus};
use crate::setup::{Names, Route};
use std::path::PathBuf;
use std::sync::Arc;
use tele_core::Machine;
use tele_engine::{MACHINE_SLOTS, MAX_BLOCK, Silent};
use tele_ui::MachineUi;

/// Los tipos de máquina que se pueden agregar, en el orden en que se ofrecen.
pub(crate) const KINDS: [&str; 5] = ["teletrack", "vst", "teledrumz", "telefemme", "teletaur"];

/// Las que todavía no se pueden agregar: en el menú van apagadas, con
/// «(soon)». Las de un proyecto que ya las tiene se siguen abriendo.
pub(crate) const SOON: [&str; 2] = ["teledrumz", "teletaur"];

/// Cómo se llaman los lugares vacíos en las listas de nodos: no se ofrecen en
/// ningún menú.
pub(crate) const FREE: &str = "free ";

/// Una máquina del proyecto.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Instance {
    /// Cómo la nombran el mixer, las rutas y el archivo: el tipo, y con un
    /// número (`teletrack-2`) la segunda, tercera… del mismo tipo.
    pub id: String,
    /// Su lugar en el motor.
    pub slot: usize,
}

/// El tipo de máquina de un id: `teletrack-2` → `teletrack`.
pub(crate) fn kind_of(id: &str) -> &str {
    // Una pista suya (`teletrack-2:3`) es de la misma máquina.
    id.split(['-', ':']).next().unwrap_or(id)
}

/// El id que le toca a una máquina nueva de `kind`, dado los que ya hay.
pub(crate) fn new_id<'a>(kind: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    let free = |id: &str| !taken.clone().any(|t| t == id);
    if free(kind) {
        return kind.to_string();
    }
    (2..).map(|n| format!("{kind}-{n}")).find(|id| free(id)).unwrap_or_default()
}

/// Los nombres de los lugares del motor, en orden: el id de la máquina que
/// lo ocupa o uno de lugar libre.
pub(crate) fn slot_names(instances: &[Instance]) -> Vec<String> {
    (0..MACHINE_SLOTS).map(|s| instances.iter().find(|i| i.slot == s).map_or_else(|| format!("{FREE}{}", s + 1), |i| i.id.clone())).collect()
}

/// Las dos mitades de una máquina: la del motor y la de la interfaz.
pub(crate) type Halves = (Box<dyn Machine>, Box<dyn MachineUi>);

/// Las dos mitades de una máquina nueva de `kind`. Con `samples`, una de
/// teletrack arranca con esos archivos cargados.
pub(crate) fn create(kind: &str, plugins: &Arc<teleplug::Registry>, samples: &[PathBuf]) -> Result<Halves, String> {
    create_with(kind, plugins, samples, None)
}

/// Lo mismo; una máquina VST arranca con el instrumento `vst`.
pub(crate) fn create_with(kind: &str, plugins: &Arc<teleplug::Registry>, samples: &[PathBuf], vst: Option<tele_vst::PluginInfo>) -> Result<Halves, String> {
    Ok(match kind {
        "vst" => {
            let (rt, ui) = televst::new(vst);
            (rt, Box::new(ui))
        }
        "teletrack" => {
            let (rt, mut ui) = teletrack::new(Arc::clone(plugins));
            for path in samples {
                ui.load_wav(path)?;
            }
            (rt, Box::new(ui))
        }
        "teledrumz" => {
            let (rt, ui) = teledrumz::new();
            (rt, Box::new(ui))
        }
        "telefemme" => {
            let (rt, ui) = telefemme::new();
            (rt, Box::new(ui))
        }
        "teletaur" => {
            let (rt, ui) = teletaur::new();
            (rt, Box::new(ui))
        }
        other => return Err(format!("máquina desconocida: {other}")),
    })
}

/// ¿El canal está libre para una máquina nueva? Sin entrada y que no sea el
/// retorno de nadie (un envío o una salida que va a él).
fn is_free(channels: &[crate::setup::Channel], ch: usize) -> bool {
    let to = format!("ch {}", ch + 1);
    channels[ch].input.is_empty() && !channels.iter().enumerate().any(|(i, c)| i != ch && [&c.send_a_to, &c.send_b_to, &c.output].iter().any(|d| **d == to))
}

impl App {
    /// Lugares del motor sin máquina.
    pub(crate) fn free_slot(&self) -> Option<usize> {
        (0..MACHINE_SLOTS).find(|s| !self.instances.iter().any(|i| i.slot == *s))
    }

    /// El primer canal del mixer sin entrada que no sea un retorno.
    pub(crate) fn free_channel(&self) -> Option<usize> {
        (0..CHANNELS).find(|&ch| is_free(&self.setup.channels, ch))
    }

    /// Rearma los nombres de nodos con las máquinas de ahora (y abre los
    /// puertos de externas nuevas).
    pub(crate) fn refresh_names(&mut self) {
        let setup = self.setup.clone();
        self.refresh_names_for(&setup);
    }

    /// Como `refresh_names`, pero para un setup que todavía no es el de ahora.
    pub(crate) fn refresh_names_for(&mut self, setup: &crate::setup::Setup) {
        self.open_ports_for(setup);
        let slots = slot_names(&self.instances);
        let slots: Vec<&str> = slots.iter().map(String::as_str).collect();
        self.names = Names::new(&slots, setup, &self.ports.ins, &self.ports.outs);
    }

    /// Deja anotadas en el setup las máquinas que hay.
    pub(crate) fn instances_to_setup(&self, setup: &mut crate::setup::Setup) {
        setup.machines = Some(self.instances.iter().map(|i| i.id.clone()).collect());
    }

    /// Agrega una máquina de `kind` al primer lugar y al primer canal libres.
    /// Devuelve su número entre las máquinas.
    pub(crate) fn add_machine(&mut self, kind: &str) -> Result<usize, String> {
        self.add_machine_with(kind, None)
    }

    /// Lo mismo; una máquina VST arranca con el instrumento `vst`.
    pub(crate) fn add_machine_with(&mut self, kind: &str, vst: Option<tele_vst::PluginInfo>) -> Result<usize, String> {
        let Some(slot) = self.free_slot() else { return Err(format!("máximo {MACHINE_SLOTS} máquinas")) };
        let id = new_id(kind, self.instances.iter().map(|i| i.id.as_str()));
        let (mut rt, mut ui) = create_with(kind, &self.plugins, &[], vst)?;
        rt.prepare(self.engine.sample_rate, MAX_BLOCK);
        ui.audio_ready(self.engine.sample_rate, MAX_BLOCK);
        if !self.engine.set_machine(slot, rt) {
            return Err("el motor no pudo recibir la máquina".into());
        }
        self.instances.push(Instance { id: id.clone(), slot });
        self.machines.push(ui);
        self.refresh_names();
        // Como en un proyecto nuevo: habla con todos los puertos y los escucha.
        for e in self.setup.external.clone() {
            if e.midi_out.is_some() {
                self.setup.routes.push(Route { from: id.clone(), to: e.name.clone() });
            }
            if e.midi_in.is_some() {
                self.setup.routes.push(Route { from: e.name.clone(), to: id.clone() });
            }
        }
        self.sync_routes();
        self.sync_clocks();
        if let Some(ch) = self.free_channel() {
            self.setup.channels[ch].input = id;
            self.push_routing_all();
        }
        let at = self.machines.len() - 1;
        self.home.focus = Focus::Machine(at);
        // Su miniatura va al primer lugar libre del lienzo, a la vista.
        self.settle_tiles();
        self.home.show_tile(at);
        self.history_reset();
        Ok(at)
    }

    /// Duplica la máquina que tiene el foco en el lienzo, si es una.
    pub(crate) fn duplicate_focused(&mut self) {
        let Focus::Machine(i) = self.home.focus else { return };
        self.message = match self.duplicate_machine(i) {
            Ok(at) => {
                let id = self.instances[at].id.clone();
                match self.channel_of(&id) {
                    Some(ch) => format!("duplicated into {id} on CH {:02}", ch + 1),
                    None => format!("duplicated into {id}: no free channel, give it one from its CH tag"),
                }
            }
            Err(e) => e,
        };
    }

    /// Una máquina nueva del mismo tipo, con todo lo de la número `i`, en el
    /// primer canal libre (con el volumen, el pan y los envíos del original).
    pub(crate) fn duplicate_machine(&mut self, i: usize) -> Result<usize, String> {
        let from = self.instances.get(i).map(|m| m.id.clone()).ok_or("no machine")?;
        let table = self.machines[i].save(&crate::project::base_dir(&self.project));
        let at = self.add_machine(kind_of(&from))?;
        let base = crate::project::base_dir(&self.project);
        self.machines[at].load(&table, &base)?;
        let (to, original) = (self.instances[at].id.clone(), self.channel_of(&from));
        // El reloj del original también.
        let clock = self.setup.clock_of(&from);
        self.setup.set_clock(&to, clock);
        self.sync_clocks();
        if let (Some(new), Some(old)) = (self.channel_of(&to), original) {
            let src = self.setup.channels[old].clone();
            let ch = &mut self.setup.channels[new];
            (ch.gain, ch.volume, ch.pan, ch.send_a, ch.send_b) = (src.gain, src.volume, src.pan, src.send_a, src.send_b);
            self.push_routing_all();
        }
        self.saved = false;
        // Agregarla ya empezó la historia, pero vacía: que deshacer no le
        // saque lo que se le acaba de cargar.
        self.history_reset();
        Ok(at)
    }

    /// Quita la máquina número `i`: su lugar del motor queda vacío, su canal
    /// sin entrada y sus rutas se van.
    pub(crate) fn remove_machine(&mut self, i: usize) {
        if i >= self.machines.len() {
            return;
        }
        let Instance { id, slot } = self.instances[i].clone();
        let thru = crate::setup::thru(&id);
        self.setup.routes.retain(|r| r.from != id && r.to != id && r.from != thru);
        self.setup.clock.remove(&id);
        self.setup.tiles.remove(&id);
        self.home.forget_tiles();
        self.midi_menu = None;
        for c in self.setup.channels.iter_mut().filter(|c| c.input == id || crate::setup::track_of(&c.input).is_some_and(|(m, _)| m == id)) {
            c.input.clear();
        }
        self.engine.set_machine(slot, Box::new(Silent));
        self.instances.remove(i);
        self.machines.remove(i);
        self.refresh_names();
        self.sync_routes();
        self.sync_clocks();
        self.push_routing_all();
        // El foco queda en la vecina, o en el + si no queda ninguna.
        self.focus = self.focus.min(self.machines.len().saturating_sub(1));
        self.home.focus = if self.machines.is_empty() { Focus::Plus } else { Focus::Machine(i.min(self.machines.len() - 1)) };
        self.history_reset();
    }

    /// Entradas, salidas y niveles de los 16 canales (lo que cambia al
    /// reasignar máquinas: también a quién deja sonar un solo).
    pub(crate) fn push_routing_all(&mut self) {
        for ch in 0..CHANNELS {
            self.push_routing(ch);
            self.push_levels(ch);
        }
    }

    /// Reemplaza todas las máquinas por las de `ids`, cada una con su tabla
    /// del proyecto. Con el motor andando: los lugares se vacían y se llenan.
    pub(crate) fn replace_machines(&mut self, ids: &[String], table: &toml::Table, base: &std::path::Path) -> Result<(), String> {
        for slot in 0..MACHINE_SLOTS {
            self.engine.set_machine(slot, Box::new(Silent));
        }
        self.instances.clear();
        // El candado del crossfader era de una máquina del proyecto que se va.
        self.apc.unlock_fader();
        self.machines.clear();
        for (slot, id) in ids.iter().take(MACHINE_SLOTS).enumerate() {
            let (mut rt, mut ui) = create(kind_of(id), &self.plugins, &[])?;
            rt.prepare(self.engine.sample_rate, MAX_BLOCK);
            ui.audio_ready(self.engine.sample_rate, MAX_BLOCK);
            if let Some(toml::Value::Table(t)) = table.get(id) {
                ui.load(t, base)?;
            }
            self.engine.set_machine(slot, rt);
            self.instances.push(Instance { id: id.clone(), slot });
            self.machines.push(ui);
        }
        self.focus = 0;
        self.home.focus = if self.machines.is_empty() { Focus::Plus } else { Focus::Machine(0) };
        self.home.forget_tiles();
        self.home.scroll = (0, 0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_count_up_for_repeated_kinds() {
        let ids = ["teletrack", "teledrumz", "teletrack-2"];
        assert_eq!(new_id("teletrack", ids.iter().copied()), "teletrack-3");
        assert_eq!(new_id("telefemme", ids.iter().copied()), "telefemme");
        assert_eq!(new_id("teletrack", ["teletrack-2"].iter().copied()), "teletrack");
        assert_eq!((kind_of("teletrack-3"), kind_of("teletaur")), ("teletrack", "teletaur"));
    }

    #[test]
    fn free_slots_have_their_own_names() {
        let names = slot_names(&[Instance { id: "teledrumz".into(), slot: 2 }]);
        assert_eq!(names.len(), MACHINE_SLOTS);
        assert_eq!((names[2].as_str(), names[0].as_str()), ("teledrumz", "free 1"));
        assert!(names.iter().filter(|n| n.starts_with(FREE)).count() == MACHINE_SLOTS - 1);
    }

    #[test]
    fn a_channel_is_free_when_it_has_no_input_and_is_not_a_return() {
        let mut ch = crate::setup::default_channels(&["teletrack".into()]);
        assert!(!is_free(&ch, 0), "ocupado");
        assert!(is_free(&ch, 1));
        // Los retornos de reverb y delay no cuentan aunque no tengan entrada.
        assert!(!is_free(&ch, 14) && !is_free(&ch, 15));
        ch[0].input.clear();
        assert!(is_free(&ch, 0), "sin entrada vuelve a estar libre");
        assert_eq!((1..14).find(|&c| is_free(&ch, c)), Some(1));
    }
}
