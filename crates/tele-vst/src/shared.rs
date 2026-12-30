//! Lo que comparten los que alojan plugins (el mixer y las máquinas): el
//! catálogo del último escaneo, cómo se agrupa por marca y los archivos de
//! presets.

use crate::{Format, PluginInfo, base64};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

static CATALOG: Mutex<Vec<PluginInfo>> = Mutex::new(Vec::new());

/// Deja a la vista de todos el catálogo de plugins (el host lo pone al
/// arrancar y después de cada escaneo).
pub fn set_catalog(catalog: &[PluginInfo]) {
    if let Ok(mut c) = CATALOG.lock() {
        *c = catalog.to_vec();
    }
}

/// El catálogo del último escaneo.
pub fn catalog() -> Vec<PluginInfo> {
    CATALOG.lock().map(|c| c.clone()).unwrap_or_default()
}

/// Las marcas que tienen efectos, en orden alfabético ("" = sin marca, al final).
pub fn vendors(catalog: &[PluginInfo]) -> Vec<String> {
    vendors_of(catalog, false)
}

/// Lo mismo, para los efectos o para los instrumentos.
pub fn vendors_of(catalog: &[PluginInfo], instrument: bool) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for p in catalog.iter().filter(|p| p.instrument == instrument) {
        if !v.iter().any(|x| x.eq_ignore_ascii_case(&p.vendor)) {
            v.push(p.vendor.clone());
        }
    }
    v.sort_by_key(|x| (x.is_empty(), x.to_lowercase()));
    v
}

/// Los efectos de una marca (índices del catálogo), en orden alfabético. Si
/// un plugin está en los dos formatos con el mismo nombre, queda el VST 3.
pub fn of_vendor(catalog: &[PluginInfo], vendor: &str) -> Vec<usize> {
    of_vendor_kind(catalog, vendor, false)
}

/// Lo mismo, para los efectos o para los instrumentos de la marca.
pub fn of_vendor_kind(catalog: &[PluginInfo], vendor: &str, instrument: bool) -> Vec<usize> {
    let mut v: Vec<usize> = (0..catalog.len()).filter(|&i| catalog[i].instrument == instrument && catalog[i].vendor.eq_ignore_ascii_case(vendor)).collect();
    v.sort_by_key(|&i| (catalog[i].name.to_lowercase(), catalog[i].format != Format::Vst3));
    v.dedup_by(|b, a| catalog[*a].name.eq_ignore_ascii_case(&catalog[*b].name));
    // Las cadenas son estéreo: la versión «Mono» de un plugin que también
    // viene «Stereo» (los de Waves) está de más.
    let lower: Vec<String> = v.iter().map(|&i| catalog[i].name.to_lowercase()).collect();
    let mut k = 0;
    v.retain(|_| {
        k += 1;
        !lower[k - 1].strip_suffix(" mono").is_some_and(|base| lower.contains(&format!("{base} stereo")))
    });
    v
}

/// El archivo de presets de un plugin: varios estados con nombre.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct PresetFile {
    /// De qué plugin son (`vst3:<id>`): los de otro no se cargan.
    #[serde(default)]
    pub plugin: String,
    #[serde(default)]
    pub preset: Vec<Preset>,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub state: String,
}

impl PresetFile {
    pub fn read(file: &Path) -> Self {
        std::fs::read_to_string(file).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn write(&self, file: &Path) -> Result<(), String> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(file, toml::to_string(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    /// El primer `preset_NN` que no está.
    fn free_name(&self) -> String {
        (1..).map(|n| format!("preset_{n:02}")).find(|name| !self.preset.iter().any(|p| &p.name == name)).unwrap_or_default()
    }

    /// Guarda un estado con ese nombre (sin nombre, inventa uno). Si ya
    /// había uno que se llamaba igual, lo pisa. Devuelve el nombre.
    pub fn put(&mut self, name: &str, state: &[u8]) -> String {
        let name = if name.trim().is_empty() { self.free_name() } else { name.trim().to_string() };
        let state = base64::encode(state);
        match self.preset.iter_mut().find(|p| p.name == name) {
            Some(p) => p.state = state,
            None => self.preset.push(Preset { name: name.clone(), state }),
        }
        name
    }
}

/// El nombre de archivo de los presets de un plugin: su nombre, sin lo que
/// un nombre de archivo no puede llevar.
pub fn preset_file_name(plugin: &str) -> String {
    let clean: String = plugin.trim().chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')') { c } else { '_' }).collect();
    format!("{}.telepresets", if clean.is_empty() { "plugin".into() } else { clean })
}

