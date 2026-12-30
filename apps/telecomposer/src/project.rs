//! Archivo de proyecto del telecomposer: `[composer]` (setup) + una tabla por máquina.

use crate::fleet::{KINDS, kind_of};
use crate::setup::Setup;
use tele_engine::MACHINE_SLOTS;
use std::error::Error;
use std::path::{Path, PathBuf};
use tele_ui::MachineUi;

pub(crate) fn base_dir(project: &Path) -> PathBuf {
    match project.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// Lo que dice un archivo de proyecto, antes de armar las máquinas.
pub struct Loaded {
    pub setup: Option<Setup>,
    /// Las máquinas del proyecto, por id.
    pub ids: Vec<String>,
    table: toml::Table,
    dir: PathBuf,
}

/// Lee el proyecto: su setup y qué máquinas tiene. Un archivo sin lista de
/// máquinas (el formato de antes) tiene las que tengan tabla; sin ninguna,
/// una teletrack.
pub fn read(project: &Path) -> Result<Loaded, Box<dyn Error>> {
    let text = std::fs::read_to_string(project)?;
    let table: toml::Table = text.parse()?;
    let setup = match table.get("composer") {
        Some(toml::Value::Table(t)) => Some(t.clone().try_into::<Setup>().map_err(|e| format!("[composer]: {e}"))?),
        _ => None,
    };
    let ids = match setup.as_ref().and_then(|s| s.machines.clone()) {
        Some(listed) => {
            let mut ids: Vec<String> = Vec::new();
            for id in listed {
                if KINDS.contains(&kind_of(&id)) && !ids.contains(&id) && ids.len() < MACHINE_SLOTS {
                    ids.push(id);
                }
            }
            ids
        }
        None => {
            let present: Vec<String> = KINDS.iter().filter(|k| matches!(table.get(**k), Some(toml::Value::Table(_)))).map(|k| k.to_string()).collect();
            if present.is_empty() { vec!["teletrack".to_string()] } else { present }
        }
    };
    Ok(Loaded { setup, ids, table, dir: base_dir(project) })
}

impl Loaded {
    pub fn table(&self) -> &toml::Table {
        &self.table
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Carga la tabla de cada máquina (en el orden de `ids`) en la suya.
    pub fn fill(&self, machines: &mut [Box<dyn MachineUi>]) -> Result<(), Box<dyn Error>> {
        for (id, machine) in self.ids.iter().zip(machines.iter_mut()) {
            if let Some(toml::Value::Table(t)) = self.table.get(id) {
                machine.load(t, &self.dir)?;
            }
        }
        Ok(())
    }
}

pub fn save(project: &Path, setup: &Setup, ids: &[String], machines: &[Box<dyn MachineUi>]) -> Result<(), Box<dyn Error>> {
    let mut setup = setup.clone();
    setup.tempo = (setup.tempo * 10.0).round() / 10.0;
    setup.machines = Some(ids.to_vec());
    let mut root = toml::Table::new();
    root.insert("composer".into(), toml::Value::Table(toml::Table::try_from(&setup)?));
    for (id, machine) in ids.iter().zip(machines) {
        root.insert(id.clone(), toml::Value::Table(machine.save(&base_dir(project))));
    }
    // Escritura atómica: un corte a mitad no deja el proyecto roto.
    let mut tmp = project.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, toml::to_string(&root)?)?;
    std::fs::rename(&tmp, project)?;
    Ok(())
}

/// Expande carpetas a sus WAV (ordenados por nombre).
pub fn expand_samples(paths: &[PathBuf]) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            let mut wavs: Vec<PathBuf> = std::fs::read_dir(p)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|f| tele_dsp::Sample::is_audio(f))
                .collect();
            wavs.sort();
            out.extend(wavs);
        } else {
            out.push(p.clone());
        }
    }
    Ok(out)
}

/// Extensión de los archivos de proyecto (por dentro son TOML).
pub(crate) const EXTENSION: &str = "teleproj";

/// ¿El nombre es de un archivo de proyecto? Los `.toml` son los de antes de
/// que hubiera extensión propia: se siguen abriendo y guardando.
pub(crate) fn is_project_name(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == EXTENSION || e == "toml")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::create;
    use std::sync::Arc;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("teleproj-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("p.teleproj")
    }

    #[test]
    fn a_project_remembers_which_machines_it_has_even_two_of_a_kind() {
        let plugins = Arc::new(teleplug::Registry::default());
        let ids: Vec<String> = ["teletrack", "teledrumz", "teledrumz-2"].iter().map(|s| s.to_string()).collect();
        let mut machines: Vec<Box<dyn MachineUi>> = ids.iter().map(|id| create(kind_of(id), &plugins, &[]).unwrap().1).collect();
        let file = temp("roundtrip");
        let mut setup: Setup = toml::from_str("tempo = 100.0\n").unwrap();
        // Y dónde quedó cada miniatura que se movió en el lienzo.
        setup.tiles.insert("teledrumz-2".into(), [1408, 300]);
        save(&file, &setup, &ids, &machines).unwrap();
        let loaded = read(&file).unwrap();
        assert_eq!(loaded.ids, ids);
        assert_eq!(loaded.setup.as_ref().unwrap().tiles, setup.tiles);
        assert!(loaded.table().contains_key("teledrumz-2"));
        loaded.fill(&mut machines).unwrap();
        // Sin ninguna máquina se guarda eso mismo: no resucita una teletrack.
        save(&file, &setup, &[], &[]).unwrap();
        assert!(read(&file).unwrap().ids.is_empty());
    }

    #[test]
    fn old_projects_have_the_machines_that_have_a_table_and_empty_ones_a_teletrack() {
        let file = temp("old");
        std::fs::write(&file, "[composer]\ntempo = 90.0\n[teledrumz]\n[telefemme]\n").unwrap();
        assert_eq!(read(&file).unwrap().ids, ["teledrumz", "telefemme"]);
        std::fs::write(&file, "[composer]\ntempo = 90.0\n").unwrap();
        assert_eq!(read(&file).unwrap().ids, ["teletrack"]);
        // Una lista con ids raros o repetidos o de más se limpia.
        let many = (0..9).map(|i| format!("\"teletrack-{}\"", i + 2)).collect::<Vec<_>>().join(", ");
        std::fs::write(&file, format!("[composer]\nmachines = [\"teletrack\", \"teletrack\", \"nada\", {many}]\n")).unwrap();
        let ids = read(&file).unwrap().ids;
        assert_eq!(ids.len(), MACHINE_SLOTS);
        assert!(ids[0] == "teletrack" && ids.iter().all(|i| kind_of(i) == "teletrack"));
    }
}
