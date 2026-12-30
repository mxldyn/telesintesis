//! Qué plugins hay: recorrer carpetas buscando bundles `.vst` y `.vst3` y
//! preguntarle a cada uno qué trae adentro.
//!
//! Preguntar es cargar el plugin, y uno roto puede colgar o tirar abajo el
//! proceso: por eso el host no llama a [`scan_file`] directo sino a
//! [`scan_in_child`], que lo hace en un proceso aparte (el mismo ejecutable
//! con [`SCAN_FLAG`], que llama a [`child_main`]) y lo corta si tarda.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Format {
    Vst2,
    Vst3,
}

impl Format {
    pub fn tag(self) -> &'static str {
        match self {
            Format::Vst2 => "vst2",
            Format::Vst3 => "vst3",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "vst2" => Some(Format::Vst2),
            "vst3" => Some(Format::Vst3),
            _ => None,
        }
    }

    fn of(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "vst" => Some(Format::Vst2),
            "vst3" => Some(Format::Vst3),
            _ => None,
        }
    }
}

/// Un plugin encontrado en un bundle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginInfo {
    pub format: Format,
    /// El bundle que lo trae.
    pub path: PathBuf,
    /// Cuál de los del bundle: el id de clase (VST 3, 32 dígitos hex) o el
    /// id único (VST 2, decimal).
    pub uid: String,
    pub name: String,
    /// La marca, para agrupar ("" si el plugin no la dice).
    pub vendor: String,
    /// Es un instrumento (si no, un efecto).
    pub instrument: bool,
}

impl PluginInfo {
    /// Cómo se nombra este plugin en un proyecto: `vst3:<uid>`.
    pub fn id(&self) -> String {
        format!("{}:{}", self.format.tag(), self.uid)
    }

    fn to_line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        format!("{}\t{}\t{}\t{}\t{}", self.format.tag(), clean(&self.uid), self.instrument as u8, clean(&self.vendor), clean(&self.name))
    }

    fn from_line(line: &str, path: &Path) -> Option<Self> {
        let mut f = line.split('\t');
        let (format, uid, instrument, vendor, name) = (Format::from_tag(f.next()?)?, f.next()?, f.next()?, f.next()?, f.next()?);
        Some(Self { format, path: path.to_path_buf(), uid: uid.into(), name: name.into(), vendor: vendor.into(), instrument: instrument == "1" })
    }
}

/// Las carpetas donde el sistema guarda los VST: las de todos los usuarios
/// y las del usuario.
pub fn system_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(target_os = "macos") {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        for kind in ["VST", "VST3"] {
            dirs.push(PathBuf::from("/Library/Audio/Plug-Ins").join(kind));
            if let Some(home) = &home {
                dirs.push(home.join("Library/Audio/Plug-Ins").join(kind));
            }
        }
    }
    dirs
}

/// Los bundles de plugins que hay en `dirs` y en sus subcarpetas, ordenados
/// y sin repetir.
pub fn find_bundles(dirs: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if Format::of(&path).is_some() {
                out.push(path);
            } else if depth < 4 && path.is_dir() {
                walk(&path, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    for dir in dirs {
        walk(dir, 0, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// Los plugins de un bundle. Lo carga en este proceso: ver [`scan_in_child`].
pub fn scan_file(path: &Path) -> Result<Vec<PluginInfo>, String> {
    #[cfg(target_os = "macos")]
    {
        match Format::of(path) {
            Some(Format::Vst2) => crate::vst2::scan(path),
            Some(Format::Vst3) => crate::vst3host::scan(path),
            None => Err("no es un plugin VST".into()),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err("VST: todavía sólo en macOS".into())
    }
}

/// El argumento con el que el ejecutable del host se llama a sí mismo para
/// escanear un bundle: `<exe> --vst-scan <bundle>`.
pub const SCAN_FLAG: &str = "--vst-scan";

const OK_LINE: &str = "tele-vst ok";
const ERR_PREFIX: &str = "tele-vst error\t";

/// Lo que hace el proceso hijo: escanea, escribe el resultado y termina sin
/// descargar nada (hay plugins que se cuelgan al salir).
pub fn child_main(path: &Path) -> ! {
    use std::io::Write;
    let mut text = String::new();
    match scan_file(path) {
        Ok(found) => {
            for info in found {
                text += &info.to_line();
                text.push('\n');
            }
            text += OK_LINE;
        }
        Err(e) => text = format!("{ERR_PREFIX}{}", e.replace('\n', " ")),
    }
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
    // Sin destructores: el plugin queda como esté.
    unsafe extern "C" {
        fn _exit(code: i32) -> !;
    }
    unsafe { _exit(0) }
}

/// Escanea un bundle en un proceso aparte (`exe --vst-scan <bundle>`) y lo
/// mata si pasa de `timeout`.
pub fn scan_in_child(exe: &Path, bundle: &Path, timeout: Duration) -> Result<Vec<PluginInfo>, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut child = Command::new(exe)
        .arg(SCAN_FLAG)
        .arg(bundle)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    // Se lee en otro hilo: un plugin que escribe mucho no traba al hijo.
    let mut pipe = child.stdout.take().ok_or("sin salida")?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = pipe.read_to_string(&mut text);
        text
    });
    let start = Instant::now();
    let finished = loop {
        match child.try_wait() {
            Ok(Some(_)) => break true,
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let text = reader.join().unwrap_or_default();
    parse_child(&text, bundle, finished)
}

/// Lo que dijo el hijo. Los plugins pueden haber escrito cosas propias en
/// la salida: sólo cuentan las líneas que se entienden.
fn parse_child(text: &str, bundle: &Path, finished: bool) -> Result<Vec<PluginInfo>, String> {
    if let Some(e) = text.lines().find_map(|l| l.strip_prefix(ERR_PREFIX)) {
        return Err(e.to_string());
    }
    if !text.lines().any(|l| l == OK_LINE) {
        return Err(if finished { "se cerró al cargarlo".into() } else { "no respondió".into() });
    }
    Ok(text.lines().filter_map(|l| PluginInfo::from_line(l, bundle)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_child_answer_survives_what_plugins_print() {
        let path = Path::new("/x/Some.vst3");
        let a = PluginInfo { format: Format::Vst3, path: path.into(), uid: "00FF".into(), name: "Big\tVerb".into(), vendor: "ACME".into(), instrument: false };
        let b = PluginInfo { format: Format::Vst2, path: path.into(), uid: "1234".into(), name: "Synth".into(), vendor: String::new(), instrument: true };
        let text = format!("license ok!\n{}\n{}\n{OK_LINE}\n", a.to_line(), b.to_line());
        let found = parse_child(&text, path, true).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].name.as_str(), found[0].vendor.as_str(), found[0].instrument), ("Big Verb", "ACME", false));
        assert_eq!(found[1], b);
        assert_eq!((a.id(), b.id()), ("vst3:00FF".into(), "vst2:1234".into()));
        // Sin la línea final, el hijo no terminó de escanear.
        assert_eq!(parse_child(&a.to_line(), path, true), Err("se cerró al cargarlo".into()));
        assert_eq!(parse_child("", path, false), Err("no respondió".into()));
        assert_eq!(parse_child(&format!("{ERR_PREFIX}no carga\n"), path, true), Err("no carga".into()));
    }

    #[test]
    fn bundles_are_found_in_subfolders_and_only_bundles() {
        let dir = std::env::temp_dir().join(format!("tele-vst-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["A.vst3/Contents", "Brand/B.vst/Contents", "Brand/notes", ".hidden/C.vst3"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        std::fs::write(dir.join("readme.txt"), "x").unwrap();
        let found = find_bundles(&[dir.clone(), dir.clone()]);
        assert_eq!(found, [dir.join("A.vst3"), dir.join("Brand/B.vst")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
