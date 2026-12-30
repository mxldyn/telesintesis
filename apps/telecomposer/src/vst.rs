//! Los plugins VST en el composer: el catálogo de lo que hay instalado (lo
//! arma el escaneo que se dispara desde CONFIG y queda en
//! `~/.telesintesis/vst-plugins.toml`), los plugins cargados en las cadenas
//! de efectos y sus presets (`settings/<plugin>.telepresets`, al lado del
//! proyecto).
//!
//! Un plugin cargado se reconoce por la clave de su [`VstSetup`]: mientras
//! el proyecto lo nombre, sigue vivo aunque cambie de lugar en la cadena o
//! se lo quite y se deshaga. El que nadie nombra espera un momento (por si
//! vuelve) y se cierra, guardando su estado por si vuelve después.

use crate::App;
use crate::setup::{FxSetup, VstKnob, VstSetup};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tele_ui::i18n::t;
pub(crate) use tele_vst::shared::{PresetFile, of_vendor, preset_file_name, vendors};
use tele_vst::{Format, Plugin, PluginInfo, base64, scan};

/// Cuántas perillas puede tener el panel de un VST.
pub(crate) const MAX_KNOBS: usize = 12;
/// Cuánto espera un plugin que ya nadie nombra antes de cerrarse.
const LIMBO: Duration = Duration::from_secs(3);
/// Cuánto se espera a que un bundle conteste al escanearlo.
const SCAN_TIMEOUT: Duration = Duration::from_secs(25);
/// Bundles que se escanean a la vez.
const WORKERS: usize = 4;

/// Dónde se buscan los VST. No es del proyecto: va en la configuración.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct VstPrefs {
    /// Las carpetas donde el sistema los instala.
    pub(crate) system: bool,
    /// La carpeta elegida por el usuario.
    pub(crate) custom: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) folder: Option<String>,
}

impl Default for VstPrefs {
    fn default() -> Self {
        Self { system: true, custom: false, folder: None }
    }
}

impl VstPrefs {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Las carpetas que se escanean con lo elegido.
    pub(crate) fn dirs(&self) -> Vec<PathBuf> {
        let mut dirs = if self.system { scan::system_dirs() } else { Vec::new() };
        if let Some(folder) = self.folder.as_ref().filter(|_| self.custom) {
            dirs.push(PathBuf::from(folder));
        }
        dirs
    }
}

#[derive(Serialize, Deserialize, Default)]
struct CatalogFile {
    #[serde(default)]
    plugin: Vec<CatalogEntry>,
    /// Los bundles que no cargaron, con el motivo.
    #[serde(default)]
    failed: Vec<FailedEntry>,
}

#[derive(Serialize, Deserialize)]
struct CatalogEntry {
    format: String,
    path: String,
    uid: String,
    name: String,
    #[serde(default)]
    vendor: String,
    #[serde(default)]
    instrument: bool,
}

#[derive(Serialize, Deserialize)]
struct FailedEntry {
    path: String,
    why: String,
}

fn catalog_text(catalog: &[PluginInfo], failed: &[(PathBuf, String)]) -> String {
    let file = CatalogFile {
        plugin: catalog
            .iter()
            .map(|p| CatalogEntry {
                format: p.format.tag().into(),
                path: p.path.to_string_lossy().into_owned(),
                uid: p.uid.clone(),
                name: p.name.clone(),
                vendor: p.vendor.clone(),
                instrument: p.instrument,
            })
            .collect(),
        failed: failed.iter().map(|(p, why)| FailedEntry { path: p.to_string_lossy().into_owned(), why: why.clone() }).collect(),
    };
    toml::to_string(&file).unwrap_or_default()
}

fn catalog_from(text: &str) -> (Vec<PluginInfo>, usize) {
    let file: CatalogFile = toml::from_str(text).unwrap_or_default();
    let plugins = file
        .plugin
        .into_iter()
        .filter_map(|e| Some(PluginInfo { format: Format::from_tag(&e.format)?, path: e.path.into(), uid: e.uid, name: e.name, vendor: e.vendor, instrument: e.instrument }))
        .collect();
    (plugins, file.failed.len())
}

fn catalog_file() -> Option<PathBuf> {
    crate::config::file().map(|f| f.with_file_name("vst-plugins.toml"))
}

/// Orden del catálogo: por marca y nombre, sin distinguir mayúsculas.
fn sort_catalog(catalog: &mut [PluginInfo]) {
    catalog.sort_by_key(|p| (p.vendor.to_lowercase(), p.name.to_lowercase(), p.format != Format::Vst3, p.path.clone()));
}

/// El escaneo en marcha.
struct ScanJob {
    rx: Receiver<ScanMsg>,
    total: usize,
    done: usize,
    current: String,
    found: Vec<PluginInfo>,
    failed: Vec<(PathBuf, String)>,
}

enum ScanMsg {
    Total(usize),
    Start(String),
    Done(PathBuf, Result<Vec<PluginInfo>, String>),
}

/// Un plugin cargado.
pub(crate) struct Live {
    pub(crate) plugin: Plugin,
    /// En modo asignación: lo que se toca en su ventana pasa a ser perilla.
    pub(crate) assign: bool,
    /// La frecuencia de muestreo con la que se cargó.
    rate: f32,
}

#[derive(Default)]
pub(crate) struct VstHost {
    pub(crate) catalog: Vec<PluginInfo>,
    /// Bundles que no cargaron en el último escaneo.
    pub(crate) failed: usize,
    scan: Option<ScanJob>,
    pub(crate) live: HashMap<u32, Live>,
    /// Los que ya nadie nombra, con su clave (si pueden volver) y desde cuándo.
    limbo: Vec<(Option<u32>, Live, Instant)>,
    /// El estado de los que se cerraron, por si vuelven (deshacer).
    stash: HashMap<u32, Vec<u8>>,
    /// Por qué no cargó cada uno.
    pub(crate) errors: HashMap<u32, String>,
    /// Nombres de los presets de cada plugin, ya leídos del disco.
    presets: HashMap<String, Vec<String>>,
}

impl VstHost {
    pub(crate) fn load() -> Self {
        let (catalog, failed) = catalog_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|text| catalog_from(&text)).unwrap_or_default();
        tele_vst::shared::set_catalog(&catalog);
        Self { catalog, failed, ..Self::default() }
    }

    pub(crate) fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// Lo que se le dice al usuario del catálogo o del escaneo en marcha.
    pub(crate) fn status(&self) -> String {
        match &self.scan {
            Some(job) if job.total == 0 => t("vst.scanning").to_string(),
            Some(job) => format!("{} {}/{} · {}", t("vst.scanning"), job.done, job.total, job.current),
            None if self.catalog.is_empty() && self.failed == 0 => t("vst.never").to_string(),
            None => {
                let fx = self.catalog.iter().filter(|p| !p.instrument).count();
                let mut s = format!("{fx} {} · {} {}", t("vst.effects"), self.catalog.len() - fx, t("vst.instruments"));
                if self.failed > 0 {
                    s += &format!(" · {} {}", self.failed, t("vst.failed"));
                }
                s
            }
        }
    }

    /// El plugin de catálogo que nombra un efecto del proyecto (o lo que el
    /// proyecto sabe de él, si no se escaneó nunca).
    fn info_of(&self, fx: &FxSetup, v: &VstSetup) -> Option<PluginInfo> {
        let path = Path::new(&v.path);
        let known = self.catalog.iter().filter(|p| p.id() == fx.plugin);
        if let Some(p) = known.clone().find(|p| p.path == path).or_else(|| known.clone().next()) {
            return Some(p.clone());
        }
        let (format, uid) = fx.plugin.split_once(':')?;
        Some(PluginInfo { format: Format::from_tag(format)?, path: path.to_path_buf(), uid: uid.into(), name: v.name.clone(), vendor: v.vendor.clone(), instrument: false })
    }

    /// Una clave que no usa ningún plugin del proyecto.
    pub(crate) fn fresh_key(&self, used: &[u32]) -> u32 {
        let mut key = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32) | 1;
        while used.contains(&key) || self.live.contains_key(&key) || self.stash.contains_key(&key) || self.limbo.iter().any(|(k, ..)| *k == Some(key)) {
            key = key.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) | 1;
        }
        key
    }
}

impl App {
    /// Todos los efectos VST del proyecto: (canal, lugar).
    fn vst_slots(&self) -> Vec<(usize, usize)> {
        let mut v = Vec::new();
        for ch in 0..=crate::home::CHANNELS {
            for (slot, fx) in self.chan(ch).fx.iter().enumerate() {
                if fx.vst.is_some() {
                    v.push((ch, slot));
                }
            }
        }
        v
    }

    fn vst_keys(&self) -> Vec<u32> {
        self.vst_slots().into_iter().filter_map(|(ch, slot)| self.chan(ch).fx[slot].vst.as_ref().map(|v| v.key)).collect()
    }

    /// El efecto del proyecto para un plugin del catálogo, listo para poner
    /// en una cadena.
    pub(crate) fn vst_setup(&self, info: &PluginInfo) -> FxSetup {
        let key = self.vst.fresh_key(&self.vst_keys());
        let vst = VstSetup { key, name: info.name.clone(), vendor: info.vendor.clone(), path: info.path.to_string_lossy().into_owned(), ..VstSetup::default() };
        FxSetup { plugin: info.id(), params: Default::default(), vst: Some(vst) }
    }

    /// La instancia para el motor del VST de un efecto: carga el plugin si
    /// hace falta (con su estado, si lo tiene guardado).
    pub(crate) fn vst_instance(&mut self, fx: &FxSetup) -> Option<Box<dyn teleplug::Instance>> {
        let v = fx.vst.as_ref()?;
        let rate = self.engine.sample_rate;
        // Estaba por cerrarse: vuelve.
        if let Some(at) = self.vst.limbo.iter().position(|(k, ..)| *k == Some(v.key)) {
            let (_, live, _) = self.vst.limbo.swap_remove(at);
            self.vst.live.insert(v.key, live);
        }
        // Con otra frecuencia de muestreo se carga de nuevo, con su estado: el
        // viejo sigue sonando hasta que el motor lo cambie.
        let mut state = None;
        if let Some(live) = self.vst.live.remove(&v.key) {
            if live.rate == rate {
                let instance = live.plugin.instance();
                self.vst.live.insert(v.key, live);
                return Some(instance);
            }
            state = Some(live.plugin.state());
            self.vst.limbo.push((None, live, Instant::now()));
        }
        let state = state.or_else(|| self.vst.stash.remove(&v.key)).or_else(|| base64::decode(&v.state).filter(|s| !s.is_empty()));
        let loaded = self.vst.info_of(fx, v).ok_or_else(|| "?".to_string()).and_then(|info| Plugin::load(&info, rate, tele_engine::MAX_BLOCK));
        match loaded {
            Ok(mut plugin) => {
                if let Some(Err(e)) = state.map(|s| plugin.set_state(&s)) {
                    self.message = format!("⚠ {}: {e}", v.name);
                }
                self.vst.errors.remove(&v.key);
                let instance = plugin.instance();
                self.vst.live.insert(v.key, Live { plugin, assign: false, rate });
                Some(instance)
            }
            Err(e) => {
                self.message = format!("⚠ {}: {e}", v.name);
                self.vst.errors.insert(v.key, e);
                None
            }
        }
    }

    /// Copia al proyecto el estado de cada plugin cargado (antes de guardar).
    pub(crate) fn vst_sync_states(&mut self) {
        for (ch, slot) in self.vst_slots() {
            let Some(key) = self.chan(ch).fx[slot].vst.as_ref().map(|v| v.key) else { continue };
            let Some(state) = self.vst.live.get(&key).map(|l| base64::encode(&l.plugin.state())) else { continue };
            if let Some(v) = self.chan_mut(ch).fx[slot].vst.as_mut() {
                v.state = state;
            }
        }
    }

    /// Otro proyecto: los plugins del anterior se cierran y no vuelven.
    pub(crate) fn vst_forget(&mut self) {
        let now = Instant::now();
        let live = std::mem::take(&mut self.vst.live);
        self.vst.limbo.extend(live.into_values().map(|l| (None, l, now)));
        for entry in self.vst.limbo.iter_mut() {
            entry.0 = None;
        }
        self.vst.stash.clear();
        self.vst.errors.clear();
        self.vst.presets.clear();
    }

    /// Arranca el escaneo de las carpetas elegidas, en otro hilo y con cada
    /// bundle en un proceso aparte.
    pub(crate) fn vst_rescan(&mut self) {
        if self.vst.scan.is_some() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let dirs = self.config.vst.dirs();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let bundles = scan::find_bundles(&dirs);
            let _ = tx.send(ScanMsg::Total(bundles.len()));
            let queue = Arc::new(Mutex::new(VecDeque::from(bundles)));
            let workers: Vec<_> = (0..WORKERS)
                .map(|_| {
                    let (queue, tx, exe) = (queue.clone(), tx.clone(), exe.clone());
                    std::thread::spawn(move || {
                        while let Some(bundle) = queue.lock().ok().and_then(|mut q| q.pop_front()) {
                            let name = bundle.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                            let _ = tx.send(ScanMsg::Start(name));
                            let result = scan::scan_in_child(&exe, &bundle, SCAN_TIMEOUT);
                            if tx.send(ScanMsg::Done(bundle, result)).is_err() {
                                break;
                            }
                        }
                    })
                })
                .collect();
            for w in workers {
                let _ = w.join();
            }
        });
        self.vst.scan = Some(ScanJob { rx, total: 0, done: 0, current: String::new(), found: Vec::new(), failed: Vec::new() });
    }

    /// Cada cuadro: el escaneo, las ventanas de los plugins, el modo
    /// asignación y los plugins que ya nadie nombra.
    pub(crate) fn vst_tick(&mut self) {
        self.vst_scan_tick();
        if self.vst.live.is_empty() && self.vst.limbo.is_empty() {
            return;
        }
        let slots = self.vst_slots();
        let keys: Vec<u32> = slots.iter().filter_map(|&(ch, slot)| self.chan(ch).fx[slot].vst.as_ref().map(|v| v.key)).collect();
        // Lo que se tocó en la ventana de un plugin en modo asignación pasa a
        // ser una perilla de su panel.
        for (&(ch, slot), key) in slots.iter().zip(&keys) {
            let Some(live) = self.vst.live.get_mut(key) else { continue };
            live.plugin.idle();
            let edits = live.plugin.take_edits();
            if live.assign && !live.plugin.editor_open() {
                live.assign = false;
            }
            if !live.assign {
                continue;
            }
            let names: Vec<(u32, String)> = edits.iter().filter_map(|&(i, _)| live.plugin.params().get(i).filter(|p| p.usable).map(|p| (i as u32, p.name.clone()))).collect();
            let Some(v) = self.chan_mut(ch).fx[slot].vst.as_mut() else { continue };
            for (param, name) in names {
                if v.knobs.iter().any(|k| k.param == param) {
                    continue;
                }
                if v.knobs.len() >= MAX_KNOBS {
                    self.message = t("vst.knobs_full").to_string();
                    break;
                }
                v.knobs.push(VstKnob { param, name });
            }
        }
        // Los que el proyecto dejó de nombrar esperan un momento y se cierran.
        let now = Instant::now();
        let gone: Vec<u32> = self.vst.live.keys().copied().filter(|k| !keys.contains(k)).collect();
        for key in gone {
            if let Some(mut live) = self.vst.live.remove(&key) {
                live.plugin.close_editor();
                live.assign = false;
                self.vst.limbo.push((Some(key), live, now));
            }
        }
        let mut waiting = Vec::new();
        for (key, live, since) in std::mem::take(&mut self.vst.limbo) {
            match key {
                Some(k) if keys.contains(&k) => {
                    self.vst.live.insert(k, live);
                }
                _ if now.duration_since(since) < LIMBO => waiting.push((key, live, since)),
                Some(k) => {
                    self.vst.stash.insert(k, live.plugin.state());
                }
                None => {}
            }
        }
        self.vst.limbo = waiting;
    }

    fn vst_scan_tick(&mut self) {
        let Some(job) = self.vst.scan.as_mut() else { return };
        let mut over = false;
        loop {
            match job.rx.try_recv() {
                Ok(ScanMsg::Total(n)) => job.total = n,
                Ok(ScanMsg::Start(name)) => job.current = name,
                Ok(ScanMsg::Done(_, Ok(found))) => {
                    job.done += 1;
                    job.found.extend(found);
                }
                Ok(ScanMsg::Done(path, Err(why))) => {
                    job.done += 1;
                    job.failed.push((path, why));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    over = true;
                    break;
                }
            }
        }
        if !over {
            return;
        }
        let Some(mut job) = self.vst.scan.take() else { return };
        sort_catalog(&mut job.found);
        if let Some(file) = catalog_file() {
            let _ = std::fs::write(file, catalog_text(&job.found, &job.failed));
        }
        (self.vst.catalog, self.vst.failed) = (job.found, job.failed.len());
        tele_vst::shared::set_catalog(&self.vst.catalog);
        self.message = format!("vst: {}", self.vst.status());
        self.toast = Some((Instant::now(), self.message.clone()));
    }

    /// Dónde van los presets de un plugin: `settings/` al lado del proyecto.
    fn vst_preset_file(&self, plugin: &str) -> PathBuf {
        let dir = match self.project.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        dir.join("settings").join(preset_file_name(plugin))
    }

    /// Los nombres de los presets guardados del plugin de un efecto.
    pub(crate) fn vst_presets(&mut self, fx: &FxSetup) -> Vec<String> {
        let Some(v) = &fx.vst else { return Vec::new() };
        if let Some(names) = self.vst.presets.get(&v.name) {
            return names.clone();
        }
        let file = PresetFile::read(&self.vst_preset_file(&v.name));
        let names: Vec<String> = if file.plugin.is_empty() || file.plugin == fx.plugin { file.preset.into_iter().map(|p| p.name).collect() } else { Vec::new() };
        self.vst.presets.insert(v.name.clone(), names.clone());
        names
    }

    /// Guarda el estado del plugin de (`ch`, `slot`) como un preset con ese
    /// nombre (o uno inventado) y lo deja elegido.
    pub(crate) fn vst_save_preset(&mut self, ch: usize, slot: usize, typed: &str) {
        let Some(fx) = self.chan(ch).fx.get(slot).cloned() else { return };
        let Some(v) = &fx.vst else { return };
        let Some(state) = self.vst.live.get(&v.key).map(|l| l.plugin.state()) else { return };
        let path = self.vst_preset_file(&v.name);
        let mut file = PresetFile::read(&path);
        // Un archivo de otro plugin con el mismo nombre no se mezcla: se pisa.
        if !file.plugin.is_empty() && file.plugin != fx.plugin {
            file = PresetFile::default();
        }
        file.plugin = fx.plugin.clone();
        let name = file.put(typed, &state);
        self.message = match file.write(&path) {
            Ok(()) => format!("{} «{name}» → {}", t("vst.saved"), path.display()),
            Err(e) => format!("{}: {e}", t("save.error")),
        };
        self.vst.presets.remove(&v.name);
        if let Some(v) = self.chan_mut(ch).fx[slot].vst.as_mut() {
            v.preset = name;
        }
    }

    /// Pone en el plugin el preset número `index` de su archivo.
    pub(crate) fn vst_load_preset(&mut self, ch: usize, slot: usize, index: usize) {
        let Some(fx) = self.chan(ch).fx.get(slot).cloned() else { return };
        let Some(v) = &fx.vst else { return };
        let file = PresetFile::read(&self.vst_preset_file(&v.name));
        let Some(preset) = file.preset.get(index) else { return };
        let Some(live) = self.vst.live.get_mut(&v.key) else { return };
        match base64::decode(&preset.state).ok_or_else(|| "?".to_string()).and_then(|s| live.plugin.set_state(&s)) {
            Ok(()) => {
                let name = preset.name.clone();
                if let Some(v) = self.chan_mut(ch).fx[slot].vst.as_mut() {
                    v.preset = name;
                }
            }
            Err(e) => self.message = format!("⚠ {}: {e}", preset.name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(format: Format, name: &str, vendor: &str, instrument: bool) -> PluginInfo {
        PluginInfo { format, path: format!("/p/{name}.{}", format.tag()).into(), uid: name.len().to_string(), name: name.into(), vendor: vendor.into(), instrument }
    }

    #[test]
    fn the_menu_groups_effects_by_brand_in_alphabetical_order() {
        let mut catalog = vec![
            info(Format::Vst2, "ValhallaRoom", "Valhalla DSP", false),
            info(Format::Vst3, "Pro-Q 3", "FabFilter", false),
            info(Format::Vst3, "ValhallaRoom", "Valhalla DSP", false),
            info(Format::Vst3, "Diva", "u-he", true),
            info(Format::Vst2, "FabFilter Pro-L 2", "fabfilter", false),
            info(Format::Vst2, "Old Thing", "", false),
            info(Format::Vst3, "arturia verb", "Arturia", false),
        ];
        sort_catalog(&mut catalog);
        // Sólo las marcas con efectos; la que no tiene nombre, al final.
        assert_eq!(vendors(&catalog), ["Arturia", "fabfilter", "Valhalla DSP", ""], "una sola vez cada marca, como se la vio primero");
        let names = |vendor: &str| of_vendor(&catalog, vendor).into_iter().map(|i| (catalog[i].name.clone(), catalog[i].format)).collect::<Vec<_>>();
        // La marca no distingue mayúsculas, y los de adentro van por nombre.
        assert_eq!(names("FabFilter"), [("FabFilter Pro-L 2".to_string(), Format::Vst2), ("Pro-Q 3".to_string(), Format::Vst3)]);
        // En los dos formatos con el mismo nombre: queda el VST 3.
        assert_eq!(names("Valhalla DSP"), [("ValhallaRoom".to_string(), Format::Vst3)]);
        assert!(names("u-he").is_empty(), "los instrumentos no van en el menú de efectos");
        // De un plugin que viene mono y estéreo, queda el estéreo; el que sólo viene mono, queda.
        let waves = vec![info(Format::Vst3, "CLA-76 Mono", "Waves", false), info(Format::Vst3, "CLA-76 Stereo", "Waves", false), info(Format::Vst3, "Tune Mono", "Waves", false)];
        assert_eq!(of_vendor(&waves, "waves").into_iter().map(|i| waves[i].name.as_str()).collect::<Vec<_>>(), ["CLA-76 Stereo", "Tune Mono"]);
    }

    #[test]
    fn the_catalog_round_trips_through_its_file() {
        let catalog = vec![info(Format::Vst3, "Pro-Q 3", "FabFilter", false), info(Format::Vst2, "Diva", "u-he", true)];
        let text = catalog_text(&catalog, &[("/p/Broken.vst".into(), "no carga".into())]);
        assert_eq!(catalog_from(&text), (catalog, 1));
        assert_eq!(catalog_from("esto no es toml ["), (Vec::new(), 0));
    }

    #[test]
    fn the_scan_folders_follow_the_two_switches() {
        let prefs = VstPrefs::default();
        assert!(prefs.system && !prefs.custom && prefs.is_default());
        assert_eq!(prefs.dirs(), scan::system_dirs());
        let custom = VstPrefs { system: false, custom: true, folder: Some("/my/vsts".into()) };
        assert_eq!(custom.dirs(), [PathBuf::from("/my/vsts")]);
        // La carpeta elegida no cuenta con su interruptor apagado.
        assert!(VstPrefs { custom: false, ..custom.clone() }.dirs().is_empty());
        assert_eq!(VstPrefs { system: true, ..custom }.dirs().last(), Some(&PathBuf::from("/my/vsts")));
    }

    #[test]
    fn a_presets_file_keeps_several_named_states() {
        let dir = std::env::temp_dir().join(format!("tele-presets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings").join(preset_file_name("Valhalla/Room: 2"));
        assert_eq!(path.file_name().unwrap().to_str(), Some("Valhalla_Room_ 2.telepresets"));
        let mut file = PresetFile::read(&path);
        assert!(file.preset.is_empty());
        file.plugin = "vst3:AB".into();
        // Sin nombre se inventa uno; el siguiente no lo repite.
        assert_eq!(file.put("  ", b"uno"), "preset_01");
        assert_eq!(file.put("reverb espacial", b"dos"), "reverb espacial");
        assert_eq!(file.put("", b"tres"), "preset_02");
        // El mismo nombre pisa el estado, no agrega otro.
        assert_eq!(file.put("reverb espacial", b"cuatro"), "reverb espacial");
        file.write(&path).unwrap();
        let back = PresetFile::read(&path);
        assert_eq!(back, file);
        assert_eq!(back.preset.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["preset_01", "reverb espacial", "preset_02"]);
        assert_eq!(base64::decode(&back.preset[1].state), Some(b"cuatro".to_vec()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
