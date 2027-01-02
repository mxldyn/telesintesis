//! Plugins VST en las cadenas de efectos de las pistas.
//!
//! Un VST puesto en un slot es una entrada más del catálogo de efectos (va
//! después de los de fábrica), con hasta `FX_PARAMS` perillas: las que se le
//! asignan tocando sus controles en su ventana. Cada perilla es un parámetro
//! de teletrack como cualquier otro (0..127, con p-locks, scenes y LFO).
//!
//! El plugin es uno solo aunque lo usen varias parts: cada part guarda los
//! valores de sus perillas y se los pone al pasar a sonar ella; lo que no es
//! una perilla (el resto del estado del plugin) es de todas.

use crate::fx::{FxEntry, FxRt};
use crate::model::{FX_PARAMS, FX_SLOTS, Param, TRACKS};
use crate::ui::TeletrackUi;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};
use tele_ui::i18n::t;
use tele_vst::shared::{PresetFile, preset_file_name};
use tele_vst::{Format, Plugin, PluginInfo, base64};
use teleplug::{Instance, ParamInfo, Status, Transport};

const FREE: u32 = u32::MAX;
const NO_ECHO: u8 = u8::MAX;

/// Lo que comparten la interfaz y las instancias de un VST en el hilo de audio.
pub(crate) struct KnobShare {
    /// Qué parámetro del plugin mueve cada perilla (`FREE` = ninguno).
    map: [AtomicU32; FX_PARAMS],
    /// El valor (0..127) que la interfaz le puso a una perilla porque el
    /// plugin ya lo tiene (se movió en su ventana): no hay que mandárselo de
    /// vuelta redondeado.
    echo: [AtomicU8; FX_PARAMS],
    /// La instancia que sonó última: otra que pase a sonar (cambió la part)
    /// le pone al plugin los valores de sus perillas.
    owner: AtomicU32,
}

impl Default for KnobShare {
    fn default() -> Self {
        Self { map: std::array::from_fn(|_| AtomicU32::new(FREE)), echo: std::array::from_fn(|_| AtomicU8::new(NO_ECHO)), owner: AtomicU32::new(0) }
    }
}

/// La instancia que ve el motor: traduce perillas a parámetros del plugin.
struct KnobInstance {
    inner: Box<dyn Instance>,
    share: Arc<KnobShare>,
    id: u32,
    /// Lo último que se le pidió a cada perilla (NaN = nada todavía).
    want: [f32; FX_PARAMS],
    fresh: bool,
}

impl KnobInstance {
    fn push(&mut self, n: usize) {
        let param = self.share.map[n].load(Relaxed);
        if param != FREE && self.want[n].is_finite() {
            self.inner.set_param(param as usize, self.want[n]);
        }
    }
}

impl Instance for KnobInstance {
    fn set_param(&mut self, n: usize, value: f32) {
        if n >= FX_PARAMS {
            return;
        }
        self.want[n] = value;
        if self.share.echo[n].swap(NO_ECHO, Relaxed) != (value * 127.0).round() as u8 {
            self.push(n);
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], transport: &Transport) -> Status {
        if self.share.owner.swap(self.id, Relaxed) != self.id && !self.fresh {
            for n in 0..FX_PARAMS {
                self.push(n);
            }
        }
        self.fresh = false;
        self.inner.process(left, right, transport)
    }

    fn reset(&mut self) {
        self.inner.reset();
    }
}

/// Un VST puesto en alguna cadena.
pub(crate) struct TtVst {
    /// Su número en el archivo del proyecto (`vst:<id>`).
    pub id: u32,
    pub info: PluginInfo,
    pub plugin: Option<Plugin>,
    /// Por qué no cargó.
    pub error: Option<String>,
    /// Las perillas: parámetro del plugin y su nombre.
    pub knobs: [Option<(u32, String)>; FX_PARAMS],
    /// El último preset elegido o guardado.
    pub preset: String,
    /// El estado a ponerle cuando cargue.
    pending: Option<Vec<u8>>,
    /// Asignando: lo que se toca en su ventana pasa a ser una perilla.
    pub assign: bool,
    share: Arc<KnobShare>,
    rate: f32,
    serial: u32,
    /// Era de un proyecto anterior: ya no se usa.
    dead: bool,
}

impl TtVst {
    /// Como va en el archivo del proyecto, con su estado de ahora.
    fn file(&self) -> VstFile {
        VstFile {
            id: self.id,
            format: self.info.format.tag().to_string(),
            uid: self.info.uid.clone(),
            name: self.info.name.clone(),
            vendor: self.info.vendor.clone(),
            path: self.info.path.to_string_lossy().into_owned(),
            knobs: self.knobs.iter().enumerate().filter_map(|(n, k)| k.as_ref().map(|k| KnobFile { knob: n as u8 + 1, param: k.0, name: k.1.clone() })).collect(),
            preset: self.preset.clone(),
            state: self.plugin.as_ref().map(|p| p.state()).or_else(|| self.pending.clone()).map_or_else(String::new, |s| base64::encode(&s)),
        }
    }
}

/// Un VST en el archivo del proyecto.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
pub(crate) struct VstFile {
    pub id: u32,
    pub format: String,
    pub uid: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub vendor: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub knobs: Vec<KnobFile>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub preset: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub state: String,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
pub(crate) struct KnobFile {
    /// Qué perilla (1..12).
    pub knob: u8,
    pub param: u32,
    pub name: String,
}

fn entry_id(id: u32) -> String {
    format!("vst:{id}")
}

/// La entrada del catálogo de efectos de un VST: sus perillas.
fn entry(v: &TtVst) -> FxEntry {
    let params = (0..FX_PARAMS)
        .map(|n| {
            let name = v.knobs[n].as_ref().map_or("", |k| k.1.as_str());
            let label: String = name.to_uppercase().chars().take(12).collect();
            ParamInfo::linear(&format!("k{}", n + 1), if label.is_empty() { "—" } else { &label }, name, 0.0, 1.0, 0.0)
        })
        .collect();
    let mut tables = Box::new([[0.0; 128]; FX_PARAMS]);
    for table in tables.iter_mut() {
        for (v, out) in table.iter_mut().enumerate() {
            *out = v as f32 / 127.0;
        }
    }
    FxEntry { id: if v.dead { String::new() } else { entry_id(v.id) }, name: v.info.name.clone(), params, defaults: [0; FX_PARAMS], tables, graph: None, links: Vec::new(), vst: true }
}

fn to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 127.0).round() as u8
}

impl TeletrackUi {
    /// Cuál de los VST es el plugin número `plugin` del catálogo, si es uno.
    pub(crate) fn vst_of(&self, plugin: u16) -> Option<usize> {
        (plugin as usize).checked_sub(self.fx_native).filter(|&i| i < self.vsts.len())
    }

    /// El VST del slot `slot` de la pista y part actuales.
    pub(crate) fn vst_at(&self, slot: usize) -> Option<usize> {
        self.vst_of(self.part().tracks[self.track].fx[slot])
    }

    fn vst_push(&mut self, v: TtVst) -> u16 {
        self.catalog.entries.push(entry(&v));
        self.vsts.push(v);
        (self.fx_native + self.vsts.len() - 1) as u16
    }

    /// Un VST nuevo para poner en una cadena: su número de plugin.
    pub(crate) fn vst_new(&mut self, info: PluginInfo) -> u16 {
        let id = self.vsts.iter().map(|v| v.id + 1).max().unwrap_or(1);
        self.vst_push(TtVst { id, info, plugin: None, error: None, knobs: Default::default(), preset: String::new(), pending: None, assign: false, share: Arc::default(), rate: 0.0, serial: 0, dead: false })
    }

    /// Otro VST igual al `i` (mismo plugin, estado y perillas): el que se
    /// pega al copiar un efecto, para que cada cadena tenga el suyo.
    pub(crate) fn vst_clone(&mut self, i: usize) -> u16 {
        let v = &self.vsts[i];
        let (info, knobs, preset) = (v.info.clone(), v.knobs.clone(), v.preset.clone());
        let pending = v.plugin.as_ref().map(|p| p.state()).or_else(|| v.pending.clone());
        let share = KnobShare::default();
        for (n, k) in knobs.iter().enumerate() {
            share.map[n].store(k.as_ref().map_or(FREE, |k| k.0), Relaxed);
        }
        let plugin = self.vst_new(info);
        let new = self.vsts.last_mut().expect("recién agregado");
        (new.knobs, new.preset, new.pending, new.share) = (knobs, preset, pending, Arc::new(share));
        self.vst_sync_entry(self.vsts.len() - 1);
        plugin
    }

    fn vst_sync_entry(&mut self, i: usize) {
        self.catalog.entries[self.fx_native + i] = entry(&self.vsts[i]);
        self.clamp_cursor();
    }

    /// Carga el plugin si todavía no está (hace falta que el audio ande).
    fn vst_ensure(&mut self, i: usize) -> bool {
        let Some((sr, mb)) = self.audio else { return false };
        let v = &mut self.vsts[i];
        if v.plugin.is_none() && v.error.is_none() && !v.dead {
            match Plugin::load(&v.info, sr, mb) {
                Ok(mut plugin) => {
                    if let Some(state) = v.pending.take()
                        && let Err(e) = plugin.set_state(&state)
                    {
                        self.message = format!("{}: {e}", v.info.name);
                    }
                    (v.plugin, v.rate) = (Some(plugin), sr);
                }
                Err(e) => {
                    self.message = format!("{}: {e}", v.info.name);
                    v.error = Some(e);
                }
            }
        }
        v.plugin.is_some()
    }

    /// Una instancia del VST `i` para el motor.
    pub(crate) fn vst_instance(&mut self, i: usize) -> Option<Box<FxRt>> {
        if !self.vst_ensure(i) {
            return None;
        }
        let v = &mut self.vsts[i];
        v.serial += 1;
        let instance = KnobInstance { inner: v.plugin.as_ref()?.instance(), share: Arc::clone(&v.share), id: v.serial, want: [f32::NAN; FX_PARAMS], fresh: true };
        Some(Box::new(FxRt::new(Box::new(instance), self.catalog.get((self.fx_native + i) as u16)?)))
    }

    /// Las perillas de (`part`, `track`, `slot`) que ya valen lo que tiene
    /// el plugin no hace falta mandárselas (redondeadas) al empezar a sonar.
    pub(crate) fn vst_prime(&mut self, part: usize, track: usize, slot: usize) {
        if part != self.part_index() {
            return;
        }
        let params = self.song.part(part).tracks[track].params;
        let Some(v) = self.vst_of(self.song.part(part).tracks[track].fx[slot]).map(|i| &self.vsts[i]) else { return };
        let Some(plugin) = v.plugin.as_ref() else { return };
        for (n, knob) in v.knobs.iter().enumerate() {
            let value = params[Param::fx(slot, n) as usize];
            if knob.as_ref().is_some_and(|k| to_u8(plugin.get(k.0 as usize)) == value) {
                v.share.echo[n].store(value, Relaxed);
            }
        }
    }

    /// Dónde está puesto el VST `i` en la part actual: (pista, slot).
    fn vst_places(&self, i: usize) -> Vec<(usize, usize)> {
        let plugin = (self.fx_native + i) as u16;
        let part = self.part();
        (0..TRACKS).flat_map(|t| (0..FX_SLOTS).map(move |s| (t, s))).filter(|&(t, s)| part.tracks[t].fx[s] == plugin).collect()
    }

    /// La perilla `n` del VST `i` pasa a valer lo que tiene el plugin.
    fn vst_follow(&mut self, i: usize, n: usize, value: f32) {
        let (part, value) = (self.part_index(), to_u8(value));
        self.vsts[i].share.echo[n].store(value, Relaxed);
        for (track, slot) in self.vst_places(i) {
            if self.song.part(part).tracks[track].params[Param::fx(slot, n) as usize] != value {
                self.set_part_param(part, track, Param::fx(slot, n), value);
            }
        }
    }

    /// En cada cuadro: los plugins hacen lo suyo y lo que se movió en sus
    /// ventanas llega a las perillas (o, asignando, pasa a ser una).
    pub(crate) fn vst_tick(&mut self) {
        for i in 0..self.vsts.len() {
            let v = &mut self.vsts[i];
            let Some(plugin) = v.plugin.as_mut() else { continue };
            plugin.idle();
            let edits = plugin.take_edits();
            if !plugin.editor_open() {
                v.assign = false;
            }
            let mut renamed = false;
            for (param, value) in edits {
                let v = &mut self.vsts[i];
                let mut knob = v.knobs.iter().position(|k| k.as_ref().is_some_and(|k| k.0 == param as u32));
                if knob.is_none() && v.assign {
                    let info = v.plugin.as_ref().and_then(|p| p.params().get(param).filter(|p| p.usable).map(|p| p.name.clone()));
                    match (info, v.knobs.iter().position(Option::is_none)) {
                        (Some(name), Some(free)) => {
                            v.knobs[free] = Some((param as u32, name));
                            v.share.map[free].store(param as u32, Relaxed);
                            (knob, renamed) = (Some(free), true);
                        }
                        (Some(_), None) => self.message = t("vst.knobs_full").to_string(),
                        _ => {}
                    }
                }
                if let Some(n) = knob {
                    self.vst_follow(i, n, value);
                }
            }
            if renamed {
                self.vst_sync_entry(i);
            }
        }
    }

    /// Abre la ventana del plugin; con `assign`, además entra (o sale, si ya
    /// estaba) al modo de asignar perillas.
    pub(crate) fn vst_open(&mut self, i: usize, assign: bool) {
        if !self.vst_ensure(i) {
            if let Some(e) = &self.vsts[i].error {
                self.message = format!("{}: {e}", self.vsts[i].info.name);
            }
            return;
        }
        let v = &mut self.vsts[i];
        let Some(plugin) = v.plugin.as_mut() else { return };
        if assign && v.assign {
            v.assign = false;
            return;
        }
        match plugin.open_editor() {
            Ok(()) => {
                plugin.take_edits();
                v.assign = assign;
            }
            Err(e) => self.message = format!("{}: {e}", v.info.name),
        }
    }

    /// Quita la perilla `n` del VST `i`.
    pub(crate) fn vst_drop_knob(&mut self, i: usize, n: usize) {
        let v = &mut self.vsts[i];
        v.knobs[n] = None;
        v.share.map[n].store(FREE, Relaxed);
        self.vst_sync_entry(i);
    }

    /// El valor de la perilla `n` del VST `i` como lo escribe el plugin, si
    /// `value` es el que tiene ahora; si no, en por ciento.
    pub(crate) fn vst_text(&self, i: usize, n: usize, value: u8) -> String {
        let v = &self.vsts[i];
        match (v.plugin.as_ref(), v.knobs[n].as_ref()) {
            (Some(plugin), Some(k)) if to_u8(plugin.get(k.0 as usize)) == value => plugin.text(k.0 as usize),
            _ => format!("{:.0}%", value as f32 / 1.27),
        }
    }

    fn vst_preset_path(&self, i: usize) -> Option<PathBuf> {
        Some(self.base_dir.as_ref()?.join("settings").join(preset_file_name(&self.vsts[i].info.name)))
    }

    /// Los presets guardados del VST `i`.
    pub(crate) fn vst_presets(&self, i: usize) -> Vec<String> {
        let Some(path) = self.vst_preset_path(i) else { return Vec::new() };
        let file = PresetFile::read(&path);
        if !file.plugin.is_empty() && file.plugin != self.vsts[i].info.id() {
            return Vec::new();
        }
        file.preset.into_iter().map(|p| p.name).collect()
    }

    /// Guarda el estado del VST `i` como un preset (sin nombre, inventa uno).
    pub(crate) fn vst_save_preset(&mut self, i: usize, typed: &str) {
        let Some(path) = self.vst_preset_path(i) else {
            self.message = t("vst.save_first").to_string();
            return;
        };
        let Some(state) = self.vsts[i].plugin.as_ref().map(|p| p.state()) else { return };
        let mut file = PresetFile::read(&path);
        let id = self.vsts[i].info.id();
        if file.plugin != id {
            file = PresetFile { plugin: id, ..PresetFile::default() };
        }
        let name = file.put(typed, &state);
        self.message = match file.write(&path) {
            Ok(()) => {
                self.vsts[i].preset = name.clone();
                format!("{}: {name}", t("vst.saved"))
            }
            Err(e) => format!("{}: {e}", path.display()),
        };
    }

    /// Pone en el VST `i` su preset número `index`.
    pub(crate) fn vst_load_preset(&mut self, i: usize, index: usize) {
        let Some(path) = self.vst_preset_path(i) else { return };
        let file = PresetFile::read(&path);
        let Some(preset) = file.preset.get(index) else { return };
        let Some(state) = base64::decode(&preset.state) else { return };
        let v = &mut self.vsts[i];
        let Some(plugin) = v.plugin.as_mut() else { return };
        if let Err(e) = plugin.set_state(&state) {
            self.message = format!("{}: {e}", preset.name);
            return;
        }
        v.preset = preset.name.clone();
        // Las perillas pasan a valer lo que trajo el preset.
        let values: Vec<(usize, f32)> = v.knobs.iter().enumerate().filter_map(|(n, k)| k.as_ref().map(|k| (n, plugin.get(k.0 as usize)))).collect();
        for (n, value) in values {
            self.vst_follow(i, n, value);
        }
    }

    /// Los VST que alguna part usa, para el archivo del proyecto.
    pub(crate) fn vst_files(&self) -> Vec<VstFile> {
        let mut used = vec![false; self.vsts.len()];
        let parts = self.song.parts.iter().flatten().map(|p| &**p).chain(std::iter::once(&self.song.default_part));
        for part in parts {
            for i in part.tracks.iter().flat_map(|t| t.fx).filter_map(|p| self.vst_of(p)) {
                used[i] = true;
            }
        }
        self.vsts
            .iter()
            .zip(used)
            .filter(|(v, used)| *used && !v.dead)
            .map(|(v, _)| v.file())
            .collect()
    }

    /// Los VST de unas parts, para llevarlas a otro lado: su número de
    /// plugin acá y cómo están.
    pub(crate) fn vst_of_parts<'a>(&self, parts: impl IntoIterator<Item = &'a crate::model::Part>) -> Vec<(u16, VstFile)> {
        let used: std::collections::BTreeSet<u16> = parts.into_iter().flat_map(|p| p.tracks.iter().flat_map(|t| t.fx)).collect();
        used.into_iter().filter_map(|p| Some((p, self.vsts[self.vst_of(p)?].file()))).collect()
    }

    /// Los VST de acá que están igual que ésos: su número de plugin, si
    /// están todos.
    pub(crate) fn vst_same(&self, files: &[(u16, VstFile)]) -> Option<Vec<(u16, u16)>> {
        if files.is_empty() {
            return Some(Vec::new());
        }
        let here: Vec<VstFile> = self.vsts.iter().map(|v| if v.dead { VstFile::default() } else { v.file() }).collect();
        files.iter().map(|(p, f)| here.iter().position(|h| VstFile { id: f.id, ..h.clone() } == *f).map(|i| (*p, (self.fx_native + i) as u16))).collect()
    }

    /// Agrega esos VST, cada uno con un número libre: el plugin que era y
    /// el que es acá.
    pub(crate) fn vst_bring(&mut self, files: &[(u16, VstFile)]) -> Vec<(u16, u16)> {
        let first = self.vsts.iter().map(|v| v.id + 1).max().unwrap_or(1);
        let fresh: Vec<VstFile> = (first..).zip(files).map(|(id, (_, f))| VstFile { id, ..f.clone() }).collect();
        let before = self.vst_from_files(&fresh);
        files.iter().enumerate().map(|(i, (p, _))| (*p, (self.fx_native + before + i) as u16)).collect()
    }

    /// Los VST de un archivo que se suma a lo que hay (un banco): toman
    /// números que no choquen con los del proyecto, y el archivo pasa a
    /// nombrarlos así. Devuelve cuántos había antes, para `vst_loaded`.
    pub(crate) fn vst_merge(&mut self, f: &mut crate::file::TeletrackFile) -> usize {
        let first = self.vsts.iter().map(|v| v.id + 1).max().unwrap_or(1);
        let mut renamed = std::collections::BTreeMap::new();
        for (next, v) in (first..).zip(f.vst.iter_mut()) {
            renamed.insert(entry_id(v.id), entry_id(next));
            v.id = next;
        }
        for track in f.parts.iter_mut().flat_map(|p| p.tracks.iter_mut()) {
            for fx in [&mut track.fx1, &mut track.fx2, &mut track.fx3, &mut track.fx4] {
                if let Some(new) = fx.as_ref().and_then(|id| renamed.get(id)) {
                    *fx = Some(new.clone());
                }
            }
        }
        self.vst_from_files(&f.vst)
    }

    /// Agrega al catálogo los VST de un proyecto que se está abriendo.
    /// Devuelve cuántos había antes, para `vst_loaded`.
    pub(crate) fn vst_from_files(&mut self, files: &[VstFile]) -> usize {
        let before = self.vsts.len();
        for f in files {
            let info = PluginInfo { format: Format::from_tag(&f.format).unwrap_or(Format::Vst3), path: PathBuf::from(&f.path), uid: f.uid.clone(), name: f.name.clone(), vendor: f.vendor.clone(), instrument: false };
            let mut knobs: [Option<(u32, String)>; FX_PARAMS] = Default::default();
            let share = KnobShare::default();
            for k in &f.knobs {
                if let Some(n) = (k.knob as usize).checked_sub(1).filter(|&n| n < FX_PARAMS) {
                    knobs[n] = Some((k.param, k.name.clone()));
                    share.map[n].store(k.param, Relaxed);
                }
            }
            let pending = base64::decode(&f.state).filter(|s| !s.is_empty());
            self.vst_push(TtVst { id: f.id, info, plugin: None, error: None, knobs, preset: f.preset.clone(), pending, assign: false, share: Arc::new(share), rate: 0.0, serial: 0, dead: false });
        }
        before
    }

    /// El proyecto abrió (`ok`): los VST del anterior se cierran. Si no
    /// abrió, se sacan los que se habían agregado para él.
    pub(crate) fn vst_loaded(&mut self, before: usize, ok: bool) {
        if !ok {
            self.vsts.truncate(before);
            self.catalog.entries.truncate(self.fx_native + before);
            return;
        }
        for i in 0..before {
            let v = &mut self.vsts[i];
            (v.plugin, v.pending, v.assign, v.dead) = (None, None, false, true);
            self.catalog.entries[self.fx_native + i].id.clear();
        }
    }

    /// El audio arrancó a `rate`: los plugins que estaban a otra frecuencia
    /// se cargan de nuevo, con su estado.
    pub(crate) fn vst_rate(&mut self, rate: f32) {
        for v in self.vsts.iter_mut() {
            v.error = None;
            if v.rate != rate
                && let Some(plugin) = v.plugin.take()
            {
                (v.pending, v.assign) = (Some(plugin.state()), false);
            }
        }
    }
}
