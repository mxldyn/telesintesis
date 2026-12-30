//! Lo que el programa recuerda entre sesiones para el diálogo de abrir: los
//! últimos proyectos y la última carpeta que se miró. Vive en
//! `~/.telesintesis/recent.toml`.

use std::path::{Path, PathBuf};

const MAX: usize = 12;

#[derive(Default, Debug, PartialEq)]
pub(crate) struct Recent {
    /// Del más nuevo al más viejo.
    pub(crate) projects: Vec<PathBuf>,
    pub(crate) dir: Option<PathBuf>,
}

fn file() -> Option<PathBuf> {
    // Los tests no tocan la carpeta del usuario.
    if cfg!(test) {
        return None;
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".telesintesis").join("recent.toml"))
}

impl Recent {
    pub(crate) fn load() -> Self {
        file().map(|f| Self::load_from(&f)).unwrap_or_default()
    }

    pub(crate) fn load_from(file: &Path) -> Self {
        let Some(table) = std::fs::read_to_string(file).ok().and_then(|s| s.parse::<toml::Table>().ok()) else { return Self::default() };
        let projects = table.get("projects").and_then(|v| v.as_array()).into_iter().flatten();
        Self {
            projects: projects.filter_map(|v| v.as_str()).map(PathBuf::from).take(MAX).collect(),
            dir: table.get("dir").and_then(|v| v.as_str()).map(PathBuf::from),
        }
    }

    pub(crate) fn save_to(&self, file: &Path) -> std::io::Result<()> {
        let mut table = toml::Table::new();
        let text = |p: &PathBuf| toml::Value::String(p.to_string_lossy().into_owned());
        table.insert("projects".into(), toml::Value::Array(self.projects.iter().map(text).collect()));
        if let Some(dir) = &self.dir {
            table.insert("dir".into(), text(dir));
        }
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(file, table.to_string())
    }

    /// Pone el proyecto primero en la lista (sin repetirlo).
    pub(crate) fn add_project(&mut self, project: &Path) {
        let project = project.canonicalize().unwrap_or_else(|_| project.to_path_buf());
        self.projects.retain(|p| *p != project);
        self.projects.insert(0, project);
        self.projects.truncate(MAX);
    }
}

/// Anota un proyecto abierto o guardado. Si no se puede escribir, no pasa nada.
pub(crate) fn note_project(project: &Path) {
    let Some(file) = file() else { return };
    let mut recent = Recent::load_from(&file);
    recent.add_project(project);
    let _ = recent.save_to(&file);
}

/// Anota la última carpeta que se miró en el diálogo de abrir.
pub(crate) fn note_dir(dir: &Path) {
    let Some(file) = file() else { return };
    let mut recent = Recent::load_from(&file);
    if recent.dir.as_deref() != Some(dir) {
        recent.dir = Some(dir.to_path_buf());
        let _ = recent.save_to(&file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_are_kept_newest_first_without_repeats() {
        let dir = std::env::temp_dir().join(format!("tele-recent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("recent.toml");
        assert_eq!(Recent::load_from(&file), Recent::default());
        let mut r = Recent::default();
        for name in ["a", "b", "a", "c"] {
            r.add_project(Path::new(&format!("/x/{name}.teleproj")));
        }
        r.dir = Some("/x/sets".into());
        assert_eq!(r.projects, [PathBuf::from("/x/c.teleproj"), "/x/a.teleproj".into(), "/x/b.teleproj".into()]);
        r.save_to(&file).unwrap();
        assert_eq!(Recent::load_from(&file), r);
        for i in 0..20 {
            r.add_project(Path::new(&format!("/x/{i}.teleproj")));
        }
        assert_eq!(r.projects.len(), MAX);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
