//! Lo que comparten las máquinas que cargan samples: las listas de archivos del
//! navegador y cómo se nombran los samples en el proyecto.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    pub size: u64,
    /// Slot del pool, cuando la lista es el pool del proyecto.
    pub slot: Option<usize>,
}

/// Los lugares de la computadora donde se busca.
pub fn home_places() -> Vec<(String, PathBuf)> {
    let mut places = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for (name, sub) in [("HOME", ""), ("MUSIC", "Music"), ("DESKTOP", "Desktop"), ("DOWNLOADS", "Downloads")] {
            let dir = if sub.is_empty() { home.clone() } else { home.join(sub) };
            if dir.is_dir() {
                places.push((name.to_string(), dir));
            }
        }
    }
    if Path::new("/Volumes").is_dir() {
        places.push(("VOLUMES".to_string(), PathBuf::from("/Volumes")));
    }
    places
}

pub fn size_text(bytes: u64) -> String {
    if bytes >= 1 << 20 { format!("{:.1} MB", bytes as f64 / (1u64 << 20) as f64) } else { format!("{} kB", bytes.div_ceil(1024)) }
}

/// Carpetas y archivos de audio (.wav, .aif) de una carpeta, ordenados.
pub fn list(dir: &Path, audio: impl Fn(&Path) -> bool) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for e in std::fs::read_dir(dir)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = std::fs::metadata(e.path()) else { continue };
        let wav = audio(Path::new(&name));
        if meta.is_dir() || wav {
            entries.push(Entry { name, path: e.path(), dir: meta.is_dir(), size: meta.len(), slot: None });
        }
    }
    entries.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    if let Some(parent) = dir.parent() {
        entries.insert(0, Entry { name: "..".into(), path: parent.to_path_buf(), dir: true, size: 0, slot: None });
    }
    Ok(entries)
}

/// El nombre deja pasar la búsqueda: tiene todas sus palabras, en
/// cualquier orden y sin mirar mayúsculas.
pub fn matches(name: &str, search: &str) -> bool {
    let name = name.to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| name.contains(word))
}

/// Ruta del sample relativa al directorio del proyecto, si se puede.
/// Cómo se nombra un sample en el archivo: relativo a la carpeta del
/// proyecto, también cuando está en una carpeta vecina (`../AUDIO/x.wav`),
/// para que el proyecto se pueda mover con lo que usa. Lo que queda lejos
/// (otro disco, otra rama del árbol) va con la ruta entera.
pub fn relative_source(source: &str, base_dir: &Path) -> String {
    /// Cuántas carpetas se sube, como mucho, para llegar al sample.
    const UP: usize = 3;
    if source.starts_with("builtin:") {
        return source.to_string();
    }
    let path = PathBuf::from(source);
    // Un archivo que falta se nombra por su carpeta, que sí puede estar.
    let abs = std::fs::canonicalize(&path).unwrap_or_else(|_| match (path.parent().and_then(|d| std::fs::canonicalize(d).ok()), path.file_name()) {
        (Some(dir), Some(name)) => dir.join(name),
        _ => path.clone(),
    });
    let base = std::fs::canonicalize(base_dir).unwrap_or_else(|_| base_dir.to_path_buf());
    if let Ok(inside) = abs.strip_prefix(&base) {
        return inside.to_string_lossy().into_owned();
    }
    let common = abs.components().zip(base.components()).take_while(|(a, b)| a == b).count();
    let up = base.components().count() - common;
    // Compartir sólo la raíz no es estar cerca.
    if abs.is_absolute() && common > 1 && up <= UP {
        let mut out: PathBuf = std::iter::repeat_n("..", up).collect();
        out.extend(abs.components().skip(common));
        return out.to_string_lossy().into_owned();
    }
    abs.to_string_lossy().into_owned()
}

/// Un sample que no está donde dice el proyecto (se movió o se renombró
/// una carpeta): se busca por su nombre en la carpeta del proyecto, en la
/// de arriba y en las que tienen adentro.
pub fn find_moved(path: &Path, base_dir: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    let subdirs = |dir: &Path| {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        found.sort();
        found
    };
    let mut dirs = vec![base_dir.join("samples"), base_dir.to_path_buf()];
    dirs.extend(subdirs(base_dir));
    if let Some(parent) = base_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        dirs.push(parent.to_path_buf());
        dirs.extend(subdirs(parent));
    }
    dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file())
}

/// Nombre libre en `dir` para copiar `from`: el mismo si no existe o si ya es
/// una copia igual; si no, con un número.
pub fn free_name(dir: &Path, from: &Path) -> PathBuf {
    let name = from.file_name().unwrap_or_default();
    let size = std::fs::metadata(from).map(|m| m.len()).ok();
    let (stem, ext) = (
        from.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        from.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default(),
    );
    let mut to = dir.join(name);
    let mut n = 2;
    while to.exists() && std::fs::metadata(&to).map(|m| m.len()).ok() != size {
        to = dir.join(format!("{stem}-{n}{ext}"));
        n += 1;
    }
    to
}
