//! Puente entre los canales del proyecto (`setup.channels`) y el mixer del motor.

use crate::App;
use crate::home::{CHANNELS, MASTER, kind, short};
use crate::setup::{Channel, FxSetup, parse_dest};
use tele_engine::EngineCmd;
use tele_engine::mixer::{FX_SLOTS, OUT_PAIRS, Source};

impl App {
    /// La fuente del motor que corresponde a un nombre de máquina o externa.
    fn source_of(&self, name: &str) -> Source {
        let machines = self.engine.layout.machines;
        // Una pista de una teletrack, apartada de su salida.
        if let Some((machine, track)) = crate::setup::track_of(name) {
            return match self.names.channels.iter().position(|n| n == machine) {
                Some(slot) if slot < machines => self.engine.layout.sub_source(slot, track - 1),
                _ => Source::None,
            };
        }
        match self.names.channels.iter().position(|n| n == name) {
            Some(i) if i < machines => Source::Machine(i as u8),
            Some(i) => Source::ExtIn((i - machines) as u8),
            None => Source::None,
        }
    }

    /// El canal `ch` del proyecto; con [`MASTER`], el principal.
    pub(crate) fn chan(&self, ch: usize) -> &Channel {
        if ch == MASTER { &self.setup.main } else { &self.setup.channels[ch] }
    }

    pub(crate) fn chan_mut(&mut self, ch: usize) -> &mut Channel {
        if ch == MASTER { &mut self.setup.main } else { &mut self.setup.channels[ch] }
    }

    /// Manda al motor la ganancia de entrada, volumen, mute, pan y los envíos
    /// del canal (nivel y si salen antes del fader). Del principal, su
    /// ganancia de entrada y su volumen.
    pub(crate) fn push_levels(&mut self, ch: usize) {
        if ch == MASTER {
            let (gain, volume) = (crate::setup::gain_db(self.setup.main.gain), self.setup.main.volume);
            self.engine.send(EngineCmd::Gain { channel: MASTER, db: gain });
            self.engine.send(EngineCmd::Master(volume));
            return;
        }
        let silenced = crate::setup::solo_silenced(&self.setup.channels)[ch];
        let c = &self.setup.channels[ch];
        let (volume, mute, pan, gain) = (c.volume, c.mute || silenced, c.pan, crate::setup::gain_db(c.gain));
        let sends = [(c.send_a, c.send_a_pre), (c.send_b, c.send_b_pre)];
        self.engine.send(EngineCmd::Gain { channel: ch, db: gain });
        self.engine.send(EngineCmd::Volume { channel: ch, value: volume });
        self.engine.send(EngineCmd::Mute { channel: ch, on: mute });
        self.engine.send(EngineCmd::Pan { channel: ch, value: pan });
        for (band, value) in [c.eq_low, c.eq_mid, c.eq_high].into_iter().enumerate() {
            self.engine.send(EngineCmd::Eq { channel: ch, band, value });
        }
        self.engine.send(EngineCmd::EqCross { channel: ch, low: c.eq_xlo, high: c.eq_xhi });
        for (send, (value, pre)) in sends.into_iter().enumerate() {
            self.engine.send(EngineCmd::Send { channel: ch, send, value });
            self.engine.send(EngineCmd::SendPre { channel: ch, send, on: pre });
        }
    }

    /// Manda al motor la entrada, la salida y los destinos de los envíos. Del
    /// principal, el par de salidas físicas por el que sale.
    pub(crate) fn push_routing(&mut self, ch: usize) {
        if ch == MASTER {
            let dest = parse_dest(&self.setup.main.output);
            self.engine.send(EngineCmd::Output { channel: MASTER, dest });
            return;
        }
        self.push_splits();
        self.push_buses();
        let c = &self.setup.channels[ch];
        let source = self.source_of(&c.input);
        let (output, sends) = (parse_dest(&c.output), [parse_dest(&c.send_a_to), parse_dest(&c.send_b_to)]);
        self.engine.send(EngineCmd::Input { channel: ch, source });
        self.engine.send(EngineCmd::Output { channel: ch, dest: output });
        for (send, dest) in sends.into_iter().enumerate() {
            self.engine.send(EngineCmd::SendDest { channel: ch, send, dest });
        }
    }

    /// Le dice a cada máquina qué pistas suyas entran solas por algún canal:
    /// ésas dejan de sonar por su salida principal.
    pub(crate) fn push_splits(&mut self) {
        let mut masks = [0u32; tele_engine::MACHINE_SLOTS];
        for c in &self.setup.channels {
            let Some((machine, track)) = crate::setup::track_of(&c.input) else { continue };
            if let Some(slot) = self.names.channels.iter().position(|n| n == machine).filter(|s| *s < masks.len()) {
                masks[slot] |= 1 << (track - 1);
            }
        }
        for (slot, mask) in masks.into_iter().enumerate() {
            if self.splits_sent[slot] != mask {
                self.splits_sent[slot] = mask;
                self.engine.send(EngineCmd::Split { slot, mask });
            }
        }
    }

    /// Le dice al motor qué máquina trae cada bus (sólo lo que cambió: una
    /// que se saca, vuelve o cambia de lugar).
    pub(crate) fn push_buses(&mut self) {
        for bus in 0..tele_core::BUSES {
            let name = self.setup.buses.get(bus);
            let slot = name.and_then(|n| self.instances.iter().find(|i| i.id == *n)).map(|i| i.slot as u8);
            if self.buses_sent[bus] != slot {
                self.buses_sent[bus] = slot;
                self.engine.send(EngineCmd::Bus { bus, slot });
            }
        }
    }

    /// Valor (en unidades reales) de un parámetro de un efecto del proyecto.
    pub(crate) fn fx_value(&self, fx: &FxSetup, param: usize) -> f32 {
        let Some(factory) = self.plugins.find(&fx.plugin).and_then(|i| self.plugins.get(i)) else { return 0.0 };
        let Some(info) = factory.descriptor.params.get(param) else { return 0.0 };
        fx.params.get(&info.id).copied().unwrap_or(info.default)
    }

    /// Crea la instancia del efecto de `slot` con sus parámetros y la manda al
    /// motor (o lo vacía si el canal no tiene efecto ahí).
    pub(crate) fn push_fx_slot(&mut self, ch: usize, slot: usize) {
        let fx = self.chan(ch).fx.get(slot).cloned();
        // Un VST: el plugin ya cargado (o se carga ahora), no una instancia nueva.
        if let Some(fx) = fx.as_ref().filter(|fx| fx.vst.is_some()) {
            let instance = self.vst_instance(fx);
            self.engine.set_fx(ch, slot, instance);
            return;
        }
        let instance = fx.as_ref().and_then(|fx| {
            let Some(factory) = self.plugins.find(&fx.plugin).and_then(|i| self.plugins.get(i)) else {
                self.message = format!("⚠ plugin {} not found (channel {})", fx.plugin, ch + 1);
                return None;
            };
            match factory.instantiate(self.engine.sample_rate, tele_engine::MAX_BLOCK) {
                Ok(mut inst) => {
                    for (i, info) in factory.descriptor.params.iter().enumerate() {
                        inst.set_param(i, fx.params.get(&info.id).copied().unwrap_or(info.default));
                    }
                    Some(inst)
                }
                Err(e) => {
                    self.message = format!("⚠ {}: {e}", fx.plugin);
                    None
                }
            }
        });
        self.engine.set_fx(ch, slot, instance);
    }

    /// Todo el mixer del proyecto → motor: los canales y el principal.
    pub(crate) fn push_mixer(&mut self) {
        for ch in 0..=CHANNELS {
            self.push_routing(ch);
            self.push_levels(ch);
            for slot in 0..self.chan(ch).fx.len().min(FX_SLOTS) {
                self.push_fx_slot(ch, slot);
            }
        }
        self.push_cue();
    }

    /// Cuántos efectos tiene cada canal (y el principal, al final).
    pub(crate) fn fx_counts(&self) -> Vec<usize> {
        (0..=CHANNELS).map(|ch| self.chan(ch).fx.len()).collect()
    }

    /// Saca del motor los efectos que quedaron de más respecto de `before`
    /// (lo que había antes de cambiar de proyecto).
    pub(crate) fn drop_fx_since(&mut self, before: &[usize]) {
        for (ch, &had) in before.iter().enumerate() {
            for slot in self.chan(ch).fx.len()..had.min(FX_SLOTS) {
                self.engine.set_fx(ch, slot, None);
            }
        }
    }

    /// El par de salidas físicas (desde 1) por el que sale el principal.
    pub(crate) fn main_pair(&self) -> usize {
        match parse_dest(&self.setup.main.output) {
            tele_engine::mixer::Dest::Out(k) => k as usize + 1,
            _ => 1,
        }
    }

    /// Qué envíos (A, B) de otros canales llegan a `ch`.
    pub(crate) fn receives(&self, ch: usize) -> [bool; 2] {
        let me = format!("ch {}", ch + 1);
        [0, 1].map(|k| self.setup.channels.iter().enumerate().any(|(i, c)| i != ch && c.send_to(k) == me))
    }

    /// El canal tiene algo que mostrar: una entrada, un nombre o efectos.
    pub(crate) fn channel_live(&self, ch: usize) -> bool {
        let c = self.chan(ch);
        !c.input.is_empty() || !c.name.is_empty() || !c.fx.is_empty()
    }

    pub(crate) fn channel_label(&self, ch: usize, max: usize) -> String {
        let c = self.chan(ch);
        if !c.name.is_empty() {
            c.name.chars().take(max).collect()
        } else if let Some((machine, track)) = crate::setup::track_of(&c.input) {
            // `TRACK T3`: la máquina, recortada para que entre la pista.
            let tail = format!(" T{track}");
            format!("{}{tail}", short(machine, max.saturating_sub(tail.len())))
        } else if let Some(k) = crate::setup::in_pair(&c.input) {
            crate::setup::in_label(k).chars().take(max).collect()
        } else {
            short(&c.input, max)
        }
    }

    /// Color del canal: el de su máquina, o el de la tinta si no tiene entrada.
    pub(crate) fn channel_color(&self, ch: usize) -> u32 {
        let c = self.chan(ch);
        if c.input.is_empty() { tele_gfx::skin::tok::ink() } else { kind(&c.input).2 }
    }

    /// Canal por el que entra una máquina, si entra por alguno.
    pub(crate) fn channel_of(&self, machine: &str) -> Option<usize> {
        self.setup.channels.iter().position(|c| c.input == machine)
    }

    /// Pares de salidas físicas del dispositivo (1 = sólo el principal).
    pub(crate) fn out_pairs(&self) -> usize {
        (self.engine.status().channels() as usize / 2).clamp(1, OUT_PAIRS)
    }
}
