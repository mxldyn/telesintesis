//! Pantalla para traer un proyecto del Octatrack o dejar armado uno: se
//! elige la carpeta y qué se hace con los samples.

use crate::file::{self, PartMacros};
use crate::gui::{View, panel};
use crate::model::*;
use crate::ot;
use crate::ot_out::{self, OutSample};
use crate::slices;
use crate::ui::{TeletrackUi, free_name};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{Rect, text, text_w};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::MachineUi;
use tele_ui::i18n::t;

const ROW: i32 = 20;
/// Lo que se lee en el visor, apagado.
const LIT_DIM: u32 = tok::LIT_DIM;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum OtMode {
    #[default]
    Import,
    Export,
    /// Un banco suelto de teletrack: traerlo de una carpeta, o llevarlo.
    BankIn,
    BankOut,
}

impl OtMode {
    fn bank(self) -> bool {
        matches!(self, OtMode::BankIn | OtMode::BankOut)
    }

    fn brings(self) -> bool {
        matches!(self, OtMode::Import | OtMode::BankIn)
    }

    /// Los dos modos entre los que se elige en la pantalla.
    fn pair(self) -> [OtMode; 2] {
        if self.bank() { [OtMode::BankIn, OtMode::BankOut] } else { [OtMode::Import, OtMode::Export] }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum OHit {
    Row(usize),
    Mode(OtMode),
    Samples,
    System,
    Go,
    /// Copiar el informe al portapapeles.
    Copy,
}

/// Cómo va el hilo que copia y lee los samples.
struct Progress {
    total: usize,
    done: AtomicUsize,
    finished: AtomicBool,
    copied: AtomicUsize,
    current: Mutex<String>,
    /// Dónde quedó cada sample, por su lugar en el pool.
    out: Mutex<Vec<(usize, String)>>,
    error: Mutex<Option<String>>,
}

impl Progress {
    fn new(total: usize) -> Arc<Self> {
        Arc::new(Self { total, done: AtomicUsize::new(0), finished: AtomicBool::new(false), copied: AtomicUsize::new(0), current: Mutex::default(), out: Mutex::default(), error: Mutex::default() })
    }

    fn now(&self, file: &Path) {
        if let Ok(mut c) = self.current.lock() {
            *c = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
    }

    fn placed(&self, i: usize, path: String) {
        self.out.lock().unwrap_or_else(|e| e.into_inner()).push((i, path));
        self.done.fetch_add(1, Ordering::Relaxed);
    }

    fn fail(&self, e: String) {
        *self.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
    }
}

enum Work {
    Import { got: Box<ot::Imported>, base: Option<PathBuf>, dir: PathBuf },
    Export { pool: Vec<Option<OutSample>>, dir: PathBuf, name: String, octamax: bool, builtin: usize },
    BankIn { file: Box<file::TeletrackFile>, dir: PathBuf, dest: usize },
    BankOut { bank: usize, out: PathBuf, name: String, used: Vec<usize> },
}

/// En otro hilo, deja cada sample en su lugar (copiado a `samples`, si se
/// dio una carpeta) y lo lee, para que la carga de después lo encuentre
/// hecho. Con `sidecars`, el archivo de slices viaja con la copia.
fn fetch(files: Vec<(usize, PathBuf)>, samples: Option<PathBuf>, sidecars: bool) -> Arc<Progress> {
    let progress = Progress::new(files.len());
    let shared = Arc::clone(&progress);
    std::thread::spawn(move || {
        tele_core::thread::background();
        for (i, file) in files {
            shared.now(&file);
            let placed = match &samples {
                Some(dir) if file.is_file() => std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display())).and_then(|()| {
                    let to = free_name(dir, &file);
                    if !to.exists() {
                        std::fs::copy(&file, &to).map_err(|e| format!("{}: {e}", file.display()))?;
                        shared.copied.fetch_add(1, Ordering::Relaxed);
                    }
                    let (from_side, to_side) = (slices::sidecar_path(&file), slices::sidecar_path(&to));
                    if sidecars && from_side.is_file() && !to_side.exists() {
                        let _ = std::fs::copy(&from_side, &to_side);
                    }
                    Ok(to)
                }),
                _ => Ok(file),
            };
            match placed {
                Ok(path) => {
                    let _ = tele_dsp::Sample::preload(&path);
                    shared.placed(i, path.to_string_lossy().into_owned());
                }
                Err(e) => {
                    shared.fail(e);
                    break;
                }
            }
        }
        shared.finished.store(true, Ordering::Release);
    });
    progress
}

/// Una importación o exportación en marcha.
pub(crate) struct OtJob {
    work: Work,
    progress: Arc<Progress>,
}

#[derive(Default)]
pub(crate) struct OtView {
    pub mode: OtMode,
    pub dir: PathBuf,
    /// Carpetas a la vista: nombre, ruta y si tiene un proyecto del Octatrack.
    entries: Vec<(String, PathBuf, bool)>,
    pub cursor: usize,
    scroll: usize,
    rows: usize,
    /// Los samples se copian (si no, quedan donde están).
    pub copy: bool,
    /// El proyecto que se arma es para octamax (sus doce escalas).
    pub octamax: bool,
    /// Lo que dejó la última operación.
    pub report: Vec<String>,
    pub(crate) job: Option<OtJob>,
    hits: Vec<(Rect, OHit)>,
    last_click: Option<(Instant, usize)>,
    last_dir: Option<PathBuf>,
}

fn folders(dir: &Path, bank: bool) -> Vec<(String, PathBuf, bool)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, _)| !name.starts_with('.'))
        .map(|(name, path)| {
            let project = if bank { crate::bank::bank_file(&path).is_some() } else { ot::is_project(&path) };
            (name, path, project)
        })
        .collect();
    out.sort_by_key(|a| a.0.to_lowercase());
    if let Some(parent) = dir.parent() {
        out.insert(0, ("..".into(), parent.to_path_buf(), false));
    }
    out
}

/// Deja un texto en el portapapeles del sistema.
fn to_clipboard(text: &str) -> Result<(), String> {
    // En las capturas y las pruebas no se toca el portapapeles de nadie.
    if cfg!(test) || slices::DRY_RUN.load(Ordering::Relaxed) {
        return Ok(());
    }
    use std::io::Write;
    let tool = if cfg!(target_os = "macos") { "pbcopy" } else if cfg!(target_os = "windows") { "clip" } else { "wl-copy" };
    let mut child = std::process::Command::new(tool).stdin(std::process::Stdio::piped()).spawn().map_err(|e| format!("{tool}: {e}"))?;
    child.stdin.take().ok_or_else(|| tool.to_string())?.write_all(text.as_bytes()).map_err(|e| format!("{tool}: {e}"))?;
    child.wait().map_err(|e| format!("{tool}: {e}"))?;
    Ok(())
}

/// Un nombre de carpeta para el proyecto: letras, números, guiones.
fn project_name(base: Option<&Path>) -> String {
    let raw = base.and_then(|b| b.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_uppercase() } else { '-' }).take(24).collect();
    if name.trim_matches('-').is_empty() { "TELETRACK".into() } else { name }
}

impl TeletrackUi {
    pub(crate) fn open_ot(&mut self, mode: OtMode) {
        let start = self.gui.ot.last_dir.clone().filter(|d| d.is_dir()).or_else(|| self.base_dir.clone()).or_else(|| std::env::var_os("HOME").map(PathBuf::from)).unwrap_or_else(|| PathBuf::from("/"));
        let v = &mut self.gui.ot;
        v.mode = mode;
        v.report.clear();
        self.gui.view = View::Ot;
        self.ot_browse(start);
    }

    fn ot_browse(&mut self, dir: PathBuf) {
        let v = &mut self.gui.ot;
        let from = std::mem::replace(&mut v.dir, dir);
        v.entries = folders(&v.dir, v.mode.bank());
        // Al volver, el cursor queda en la carpeta de la que se sale.
        v.cursor = v.entries.iter().position(|e| e.1 == from).unwrap_or(0);
        v.scroll = 0;
        v.last_dir = Some(v.dir.clone());
    }

    fn ot_enter(&mut self) {
        let v = &self.gui.ot;
        let Some((_, path, project)) = v.entries.get(v.cursor).cloned() else { return };
        if project && v.mode.brings() {
            self.ot_go();
        } else {
            self.ot_browse(path);
        }
    }

    /// Hace lo que dice la pantalla: trae el proyecto de la carpeta
    /// marcada (o de la que se está viendo), o arma uno en la que se ve.
    /// El trabajo sigue de fondo: `ot_poll` lo termina.
    fn ot_go(&mut self) {
        let v = &self.gui.ot;
        let (copy, octamax, here) = (v.copy, v.octamax, v.dir.clone());
        let result = match v.mode {
            OtMode::Import => {
                let marked = v.entries.get(v.cursor).filter(|e| e.2).map(|e| e.1.clone());
                match marked.or_else(|| ot::is_project(&here).then(|| here.clone())) {
                    Some(dir) => self.ot_start_import(&dir, copy),
                    None => Err(t("tt.ot.pick").to_string()),
                }
            }
            OtMode::Export => self.ot_start_export(&here, copy, octamax),
            OtMode::BankIn => {
                let marked = v.entries.get(v.cursor).filter(|e| e.2).map(|e| e.1.clone());
                match marked.or_else(|| crate::bank::bank_file(&here).map(|_| here.clone())) {
                    Some(dir) => self.bank_start_import(&dir, copy),
                    None => Err(t("tt.bank.pick").to_string()),
                }
            }
            OtMode::BankOut => self.bank_start_export(&here, copy),
        };
        match result {
            Ok(()) => self.gui.ot.report.clear(),
            Err(e) => self.ot_done(Err(e)),
        }
    }

    fn ot_done(&mut self, result: Result<Vec<String>, String>) {
        match result {
            Ok(report) => {
                self.message = report.first().cloned().unwrap_or_default();
                self.gui.ot.report = report;
                let dir = self.gui.ot.dir.clone();
                self.gui.ot.entries = folders(&dir, self.gui.ot.mode.bank());
            }
            Err(e) => {
                self.gui.ot.report = vec![e.clone()];
                self.message = e;
            }
        }
    }

    /// Si el trabajo de fondo terminó, lo cierra. Con `wait`, lo espera.
    pub(crate) fn ot_poll(&mut self, wait: bool) {
        let Some(job) = &self.gui.ot.job else { return };
        while wait && !job.progress.finished.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(2));
        }
        if job.progress.finished.load(Ordering::Acquire) {
            let result = self.ot_finish();
            self.ot_done(result);
        }
    }

    /// Empieza a traer el proyecto del Octatrack de `dir`: en otro hilo se
    /// copian (con `copy`) y se leen los samples.
    fn ot_start_import(&mut self, dir: &Path, copy: bool) -> Result<(), String> {
        let base = self.base_dir.clone();
        if copy && base.is_none() {
            return Err(t("tt.ot.save_first").to_string());
        }
        let got = ot::import(dir, &self.catalog)?;
        let files: Vec<(usize, PathBuf)> = got.pool.iter().map(|s| s.file.clone()).enumerate().collect();
        let samples = base.as_ref().filter(|_| copy).map(|b| b.join("samples"));
        let progress = fetch(files, samples, false);
        self.gui.ot.job = Some(OtJob { work: Work::Import { got: Box::new(got), base, dir: dir.to_path_buf() }, progress });
        Ok(())
    }

    /// Empieza a armar en `dir` un proyecto del Octatrack con lo que hay:
    /// en otro hilo se copian los samples.
    fn ot_start_export(&mut self, dir: &Path, copy: bool, octamax: bool) -> Result<(), String> {
        let mut builtin = 0;
        let pool: Vec<Option<OutSample>> = self
            .pool
            .iter()
            .map(|e| {
                if e.source.starts_with("builtin:") || !Path::new(&e.source).is_file() {
                    builtin += 1;
                    return None;
                }
                Some(OutSample { source: PathBuf::from(&e.source), frames: e.sample.len(), rate: e.sample.sample_rate, slices: e.slices.clone(), whole_loop: e.whole_loop, tempo: e.tempo, quant: e.quant })
            })
            .collect();
        let name = project_name(self.base_dir.as_deref());
        let files: Vec<(usize, PathBuf)> = pool.iter().enumerate().filter_map(|(i, s)| Some((i, s.as_ref()?.source.clone()))).collect();
        let progress = Progress::new(files.len());
        let shared = Arc::clone(&progress);
        let (to, folder) = (dir.to_path_buf(), name.clone());
        std::thread::spawn(move || {
            tele_core::thread::background();
            let mut taken = Default::default();
            for (i, file) in files {
                shared.now(&file);
                match ot_out::place(&to, &folder, &file, copy, &mut taken) {
                    Ok((path, fresh)) => {
                        shared.copied.fetch_add(fresh as usize, Ordering::Relaxed);
                        shared.placed(i, path);
                    }
                    Err(e) => {
                        shared.fail(e);
                        break;
                    }
                }
            }
            shared.finished.store(true, Ordering::Release);
        });
        self.gui.ot.job = Some(OtJob { work: Work::Export { pool, dir: dir.to_path_buf(), name, octamax, builtin }, progress });
        Ok(())
    }

    /// Con los samples ya en su lugar, lo que queda: rápido, en este hilo.
    fn ot_finish(&mut self) -> Result<Vec<String>, String> {
        let Some(job) = self.gui.ot.job.take() else { return Err(String::new()) };
        let error = job.progress.error.lock().unwrap_or_else(|e| e.into_inner()).take();
        let placed = std::mem::take(&mut *job.progress.out.lock().unwrap_or_else(|e| e.into_inner()));
        let copied = job.progress.copied.load(Ordering::Relaxed);
        if let Some(e) = error {
            tele_dsp::Sample::clear_preloaded();
            return Err(e);
        }
        match job.work {
            Work::Import { got, base, dir } => {
                let mut pool = vec![String::new(); got.pool.len()];
                for (i, path) in placed {
                    pool[i] = path;
                }
                let mut f = file::to_file(&got.song, &pool, &got.mutes, self.midi_off, got.last_pattern, &PartMacros::new(), &self.catalog);
                f.vst = self.vst_files();
                let table = toml::Table::try_from(f).map_err(|e| e.to_string())?;
                let home = base.clone().unwrap_or(dir);
                self.load(&table, &home)?;
                self.base_dir = base;
                // Recortes, slices y tempo de cada sample. Lo que ya tenía su
                // archivo al lado (de usarlo antes en teletrack) queda como estaba.
                let (mut kept, mut missing) = (0, 0);
                for (i, s) in got.pool.iter().enumerate() {
                    let Some(e) = self.pool.get_mut(i) else { break };
                    let path = PathBuf::from(&e.source);
                    if !path.is_file() {
                        missing += 1;
                        continue;
                    }
                    if slices::sidecar_path(&path).is_file() {
                        kept += 1;
                        continue;
                    }
                    let (found, whole) = s.slices(e.sample.len());
                    e.slices = slices::tidy(found);
                    e.whole_loop = whole;
                    e.tempo = s.tempo;
                    e.quant = s.quant;
                    self.save_sidecar(i);
                }
                self.sync_all();
                let mut report = vec![t("tt.ot.imported").replace("{patterns}", &got.song.patterns.iter().flatten().count().to_string()).replace("{samples}", &got.pool.len().to_string())];
                if let Some(tempo) = got.tempo {
                    report.push(format!("tempo {tempo:.1}"));
                }
                if copied > 0 {
                    report.push(t("tt.ot.copied").replace("{n}", &copied.to_string()));
                }
                if missing > 0 {
                    report.push(t("tt.ot.missing").replace("{n}", &missing.to_string()));
                }
                if kept > 0 {
                    report.push(t("tt.ot.kept").replace("{n}", &kept.to_string()));
                }
                report.extend(got.notes);
                Ok(report)
            }
            Work::Export { pool, dir, name, octamax, builtin } => {
                let paths = placed.into_iter().collect();
                let done = ot_out::export(&self.song, &pool, &self.mutes, self.pattern_index(), self.host_tempo as f32, &self.catalog, &dir, &name, &paths, copied, octamax)?;
                let mut report = vec![t("tt.ot.exported").replace("{dir}", &done.project.display().to_string()).replace("{patterns}", &done.patterns.to_string()).replace("{samples}", &done.samples.to_string())];
                if done.copied > 0 {
                    report.push(t("tt.ot.copied").replace("{n}", &done.copied.to_string()));
                }
                if builtin > 0 {
                    report.push(t("tt.ot.no_file").replace("{n}", &builtin.to_string()));
                }
                report.extend(done.notes);
                Ok(report)
            }
            Work::BankIn { file, dir, dest } => self.bank_finish_import(*file, &dir, dest, placed.into_iter().collect(), copied),
            Work::BankOut { bank, out, name, used } => self.bank_finish_export(bank, &out, &name, &used, placed.into_iter().collect(), copied),
        }
    }

    /// El banco al que va uno que se trae: el del cursor si está vacío;
    /// si no, el primero vacío.
    fn bank_dest(&self) -> Option<usize> {
        let at = self.gui.patterns.cursor / PATTERNS;
        std::iter::once(at).chain(0..MAX_BANKS).find(|&b| crate::bank::is_empty(&self.song, b))
    }

    /// Empieza a traer el banco de la carpeta `dir`.
    fn bank_start_import(&mut self, dir: &Path, copy: bool) -> Result<(), String> {
        let path = crate::bank::bank_file(dir).ok_or_else(|| t("tt.bank.pick").to_string())?;
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let f: file::TeletrackFile = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let base = self.base_dir.clone();
        if copy && base.is_none() {
            return Err(t("tt.ot.save_first").to_string());
        }
        let dest = self.bank_dest().ok_or_else(|| t("tt.bank.no_room").to_string())?;
        let files: Vec<(usize, PathBuf)> = f.pool.iter().enumerate().filter(|(_, s)| !s.starts_with("builtin:")).map(|(i, s)| (i, dir.join(s))).collect();
        // Lo que ya está en el pool no ocupa otro lugar.
        let fresh = f.pool.iter().filter(|s| !self.pool.iter().any(|e| e.source == **s || Path::new(&e.source) == dir.join(s))).count();
        if self.pool.len() + fresh > NO_SAMPLE as usize {
            return Err(t("tt.bank.pool_full").replace("{n}", &fresh.to_string()));
        }
        let samples = base.filter(|_| copy).map(|b| b.join("samples"));
        let progress = fetch(files, samples, true);
        self.gui.ot.job = Some(OtJob { work: Work::BankIn { file: Box::new(f), dir: dir.to_path_buf(), dest }, progress });
        Ok(())
    }

    fn bank_finish_import(&mut self, mut f: file::TeletrackFile, dir: &Path, dest: usize, placed: std::collections::BTreeMap<usize, String>, copied: usize) -> Result<Vec<String>, String> {
        let before = self.vst_merge(&mut f);
        let loaded = match file::from_file(&f, &self.catalog) {
            Ok(loaded) => loaded,
            Err(e) => {
                self.vst_loaded(before, false);
                return Err(e);
            }
        };
        // Cada sample del banco, a su lugar en el pool de este proyecto.
        let mut missing = 0;
        let mut slots = vec![NO_SAMPLE; f.pool.len()];
        for (i, source) in f.pool.iter().enumerate() {
            let slot = match source.strip_prefix("builtin:") {
                Some(name) => self.pool.iter().position(|e| e.source == *source).or_else(|| self.add_to_pool(source.clone(), tele_dsp::sample::builtin::by_name(name)?).ok()),
                None => {
                    let path = placed.get(&i).map(PathBuf::from).unwrap_or_else(|| dir.join(source));
                    let path = if path.is_file() { path } else { crate::ui::find_moved(&path, dir).unwrap_or(path) };
                    self.load_wav(&path).ok()
                }
            };
            match slot {
                Some(slot) => slots[i] = slot as u8,
                None => missing += 1,
            }
        }
        let mut song = loaded.song;
        crate::bank::remap(&mut song, 0, &|v| slots.get(v as usize).copied().unwrap_or(NO_SAMPLE));
        crate::bank::copy(&mut self.song, dest, &song, 0);
        for p in 0..PARTS {
            match loaded.macros.get(&p) {
                Some(m) => self.macros.insert(dest * PARTS + p, *m),
                None => self.macros.remove(&(dest * PARTS + p)),
            };
        }
        self.song.banks = self.song.banks.max(dest + 1);
        self.sync_bank(dest);
        self.gui.patterns.cursor = dest * PATTERNS;
        self.gui.patterns.sel.clear();
        let patterns = song.patterns[..PATTERNS].iter().flatten().count();
        let mut report = vec![t("tt.bank.imported").replace("{bank}", &file::bank_label(dest)).replace("{patterns}", &patterns.to_string()).replace("{samples}", &f.pool.len().to_string())];
        if copied > 0 {
            report.push(t("tt.ot.copied").replace("{n}", &copied.to_string()));
        }
        if missing > 0 {
            report.push(t("tt.ot.missing").replace("{n}", &missing.to_string()));
        }
        report.extend(loaded.warnings);
        Ok(report)
    }

    /// Empieza a llevar el banco del cursor a una carpeta propia dentro de
    /// `dir`: con `copy`, los samples van a su `samples/`.
    fn bank_start_export(&mut self, dir: &Path, copy: bool) -> Result<(), String> {
        let bank = self.gui.patterns.cursor / PATTERNS;
        if crate::bank::is_empty(&self.song, bank) {
            return Err(t("tt.bank.empty").replace("{bank}", &file::bank_label(bank)));
        }
        let used: Vec<usize> = crate::bank::used(&self.song, bank).into_iter().map(usize::from).filter(|&s| s < self.pool.len()).collect();
        let name = crate::bank::folder_name(&self.song, bank);
        let out = dir.join(&name);
        let files: Vec<(usize, PathBuf)> = used.iter().enumerate().map(|(k, &slot)| (k, PathBuf::from(&self.pool[slot].source))).filter(|(_, p)| p.is_file()).collect();
        let progress = Progress::new(files.len());
        let shared = Arc::clone(&progress);
        let (samples, to) = (out.join("samples"), out.clone());
        std::thread::spawn(move || {
            tele_core::thread::background();
            for (k, file) in files {
                shared.now(&file);
                if !copy {
                    // Nombrado desde la carpeta del banco, para moverlos juntos.
                    shared.placed(k, crate::ui::relative_source(&file.to_string_lossy(), &to));
                    continue;
                }
                let done = std::fs::create_dir_all(&samples).map_err(|e| format!("{}: {e}", samples.display())).and_then(|()| {
                    let to = free_name(&samples, &file);
                    if !to.exists() {
                        std::fs::copy(&file, &to).map_err(|e| format!("{}: {e}", file.display()))?;
                        shared.copied.fetch_add(1, Ordering::Relaxed);
                    }
                    // Los slices viajan con el sample.
                    let side = slices::sidecar_path(&file);
                    if side.is_file() {
                        let _ = std::fs::copy(&side, slices::sidecar_path(&to));
                    }
                    Ok(format!("samples/{}", to.file_name().unwrap_or_default().to_string_lossy()))
                });
                match done {
                    Ok(path) => shared.placed(k, path),
                    Err(e) => {
                        shared.fail(e);
                        break;
                    }
                }
            }
            shared.finished.store(true, Ordering::Release);
        });
        self.gui.ot.job = Some(OtJob { work: Work::BankOut { bank, out, name, used }, progress });
        Ok(())
    }

    fn bank_finish_export(&mut self, bank: usize, out: &Path, name: &str, used: &[usize], placed: std::collections::BTreeMap<usize, String>, copied: usize) -> Result<Vec<String>, String> {
        // Los samples sin archivo (de fábrica, o que faltan) van nombrados como están.
        let pool: Vec<String> = used.iter().enumerate().map(|(k, &slot)| placed.get(&k).cloned().unwrap_or_else(|| self.pool[slot].source.clone())).collect();
        let mut song = crate::bank::alone(&self.song, bank);
        crate::bank::remap(&mut song, 0, &|v| used.iter().position(|&s| s == v as usize).map_or(NO_SAMPLE, |k| k as u8));
        let macros: PartMacros = (0..PARTS).filter_map(|p| Some((p, *self.macros.get(&(bank * PARTS + p))?))).collect();
        let mut f = file::to_file(&song, &pool, &[false; ALL_TRACKS], false, 0, &macros, &self.catalog);
        let named: Vec<&String> = f.parts.iter().flat_map(|p| p.tracks.iter()).flat_map(|t| [&t.fx1, &t.fx2, &t.fx3, &t.fx4]).flatten().collect();
        f.vst = self.vst_files().into_iter().filter(|v| named.iter().any(|id| **id == format!("vst:{}", v.id))).collect();
        let text = toml::to_string(&f).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
        let path = out.join(format!("{name}.{}", crate::bank::EXT));
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut report = vec![t("tt.bank.exported").replace("{bank}", &file::bank_label(bank)).replace("{dir}", &out.display().to_string()).replace("{patterns}", &f.patterns.len().to_string()).replace("{samples}", &pool.len().to_string())];
        if copied > 0 {
            report.push(t("tt.ot.copied").replace("{n}", &copied.to_string()));
        }
        let missing = pool.iter().filter(|s| !s.starts_with("builtin:") && !out.join(s).is_file()).count();
        if missing > 0 {
            report.push(t("tt.ot.missing").replace("{n}", &missing.to_string()));
        }
        Ok(report)
    }

    /// De una vez, esperando: para las pruebas.
    #[cfg(test)]
    pub(crate) fn ot_import(&mut self, dir: &Path, copy: bool) -> Result<Vec<String>, String> {
        self.ot_start_import(dir, copy)?;
        let job = self.gui.ot.job.as_ref().expect("empezado");
        while !job.progress.finished.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(2));
        }
        self.ot_finish()
    }

    /// El informe de la última vez, al portapapeles: un renglón por nota.
    fn ot_copy(&mut self) {
        if self.gui.ot.report.is_empty() {
            return;
        }
        let text = self.gui.ot.report.join("\n");
        self.message = match to_clipboard(&text) {
            Ok(()) => t("tt.ot.copied_log").to_string(),
            Err(e) => e,
        };
    }

    fn ot_move(&mut self, by: i32) {
        let v = &mut self.gui.ot;
        v.cursor = (v.cursor as i32 + by).clamp(0, v.entries.len().saturating_sub(1) as i32) as usize;
    }

    pub(crate) fn ot_key(&mut self, key: KeyEvent) -> bool {
        // Mientras trabaja no se toca nada.
        if self.gui.ot.job.is_some() {
            return true;
        }
        let page = self.gui.ot.rows.max(2) as i32 - 1;
        match key.code {
            KeyCode::Esc => self.gui.view = View::Patterns,
            KeyCode::Up => self.ot_move(-1),
            KeyCode::Down => self.ot_move(1),
            KeyCode::PageUp => self.ot_move(-page),
            KeyCode::PageDown => self.ot_move(page),
            KeyCode::Home => self.ot_move(-100_000),
            KeyCode::End => self.ot_move(100_000),
            KeyCode::Left | KeyCode::Backspace => {
                if let Some(parent) = self.gui.ot.dir.parent().map(Path::to_path_buf) {
                    self.ot_browse(parent);
                }
            }
            KeyCode::Right => {
                let v = &self.gui.ot;
                if let Some(path) = v.entries.get(v.cursor).map(|e| e.1.clone()) {
                    self.ot_browse(path);
                }
            }
            KeyCode::Enter => self.ot_enter(),
            KeyCode::Tab | KeyCode::BackTab => {
                let v = &mut self.gui.ot;
                let [a, b] = v.mode.pair();
                v.mode = if v.mode == a { b } else { a };
                v.report.clear();
            }
            KeyCode::Char('s' | 'S') => self.gui.ot.copy = !self.gui.ot.copy,
            KeyCode::Char('o' | 'O') if self.gui.ot.mode == OtMode::Export => self.gui.ot.octamax = !self.gui.ot.octamax,
            KeyCode::Char('v' | 'V') if Path::new("/Volumes").is_dir() => self.ot_browse(PathBuf::from("/Volumes")),
            KeyCode::Char('g' | 'G') => self.ot_go(),
            KeyCode::Char('c' | 'C') => self.ot_copy(),
            _ => {}
        }
        true
    }

    pub(crate) fn ot_mouse(&mut self, e: MouseEvent) {
        if self.gui.ot.job.is_some() || self.gui_title_hit(e) || e.kind != MouseKind::Down {
            return;
        }
        let hit = self.gui.ot.hits.iter().rev().find(|(r, _)| r.contains(e.x, e.y)).map(|&(_, h)| h);
        match hit {
            Some(OHit::Row(i)) => {
                let now = Instant::now();
                let v = &mut self.gui.ot;
                let again = v.last_click.is_some_and(|(when, last)| last == i && now.duration_since(when) < Duration::from_millis(500));
                v.cursor = i;
                v.last_click = (!again).then_some((now, i));
                if again {
                    self.ot_enter();
                }
            }
            Some(OHit::Mode(m)) => {
                self.gui.ot.mode = m;
                self.gui.ot.report.clear();
            }
            Some(OHit::Samples) => self.gui.ot.copy = !self.gui.ot.copy,
            Some(OHit::System) => self.gui.ot.octamax = !self.gui.ot.octamax,
            Some(OHit::Go) => self.ot_go(),
            Some(OHit::Copy) => self.ot_copy(),
            None => {}
        }
    }

    pub(crate) fn ot_scroll(&mut self, rows: i32) {
        self.ot_move(rows);
    }

    pub(crate) fn draw_ot(&mut self, c: &mut Canvas, top: i32) {
        let (w, h) = (c.w as i32, c.h as i32);
        let body_h = h - 30 - (top + 10);
        let side_w = 460;
        let list = Rect { x: 16, y: top + 10, w: w - 32 - side_w - 10, h: body_h };
        let side = Rect { x: w - 16 - side_w, y: top + 10, w: side_w, h: body_h };
        let name = project_name(self.base_dir.as_deref());
        let v = &mut self.gui.ot;
        v.hits.clear();

        // La carpeta que se está viendo y lo que hay adentro.
        let full = v.dir.to_string_lossy();
        let max = ((list.w - 24) / 8).max(8) as usize;
        let n = full.chars().count();
        let title = if n > max { format!("…{}", full.chars().skip(n + 1 - max).collect::<String>()) } else { full.into_owned() };
        panel(c, list, "", true);
        text(c, list.x + 8, list.y + 3, &title, tok::LABEL);
        c.rect(list.x + 4, list.y + 20, list.w - 8, 1, skin::RULE);
        skin::screen(c, Rect { x: list.x + 4, y: list.y + 24, w: list.w - 8, h: list.h - 28 });
        let rows = ((list.h - 30) / ROW).max(1) as usize;
        v.rows = rows;
        v.cursor = v.cursor.min(v.entries.len().saturating_sub(1));
        if v.cursor < v.scroll {
            v.scroll = v.cursor;
        } else if v.cursor >= v.scroll + rows {
            v.scroll = v.cursor + 1 - rows;
        }
        let chars = ((list.w - 150) / 8).max(4) as usize;
        for (row, i) in (v.scroll..v.entries.len().min(v.scroll + rows)).enumerate() {
            let (name, _, project) = &v.entries[i];
            let r = Rect { x: list.x + 4, y: list.y + 26 + row as i32 * ROW, w: list.w - 8, h: ROW };
            let on = i == v.cursor;
            skin::row(c, Rect { x: r.x + 1, y: r.y, w: r.w - 2, h: r.h }, on);
            let label: String = name.chars().take(chars).collect();
            // Los proyectos del Octatrack resaltan entre las carpetas.
            let color = if on || *project { tok::LIT } else { skin::mix(tok::SCREEN, tok::LIT, 0.5) };
            text(c, r.x + 8, r.y + 2, &format!("{label}/"), if on { tok::LIT } else { color });
            if *project {
                tele_gfx::widgets::text_r(c, r.x + r.w - 8, r.y + 2, if v.mode.bank() { "bank" } else { "octatrack" }, if on { tok::LIT } else { LIT_DIM });
            }
            v.hits.push((r, OHit::Row(i)));
        }

        // Qué se hace y con qué opciones.
        let bank = v.mode.bank();
        let at = file::bank_label(self.gui.patterns.cursor / PATTERNS);
        panel(c, side, &if bank { format!("{} {at}", t("tt.bank.title")) } else { "octatrack".to_string() }, false);
        let mut y = side.y + 30;
        let half = (side.w - 30) / 2;
        for (k, (mode, label)) in v.mode.pair().into_iter().zip([t("tt.ot.import"), t("tt.ot.export")]).enumerate() {
            let r = Rect { x: side.x + 10 + k as i32 * (half + 10), y, w: half, h: 24 };
            skin::chip_label(c, r, label, v.mode == mode, tok::LIT);
            v.hits.push((r, OHit::Mode(mode)));
        }
        y += 38;
        let option = |c: &mut Canvas, hits: &mut Vec<(Rect, OHit)>, y: i32, key: &str, label: &str, value: &str, hit: OHit| {
            let r = Rect { x: side.x + 10, y, w: side.w - 20, h: 24 };
            skin::chip_label(c, Rect { x: r.x, y: r.y, w: 28, h: 24 }, key, false, tok::LIT);
            text(c, r.x + 38, r.y + 4, label, tok::LABEL);
            tele_gfx::widgets::text_r(c, r.x + r.w - 4, r.y + 4, value, tok::INK);
            hits.push((r, hit));
        };
        let samples = match (v.mode, v.copy) {
            (OtMode::Import | OtMode::BankIn, true) => t("tt.ot.copy_in"),
            (OtMode::Export, true) => t("tt.ot.copy_out"),
            (OtMode::BankOut, true) => t("tt.bank.copy_out"),
            (_, false) => t("tt.ot.keep"),
        };
        option(c, &mut v.hits, y, "S", t("tt.ot.samples"), samples, OHit::Samples);
        y += 30;
        if v.mode == OtMode::Export {
            option(c, &mut v.hits, y, "O", t("tt.ot.system"), if v.octamax { "octamax" } else { "OS 1.40" }, OHit::System);
            y += 30;
        }
        // Qué va a pasar al confirmar.
        let chars = ((side.w - 24) / 8) as usize;
        let marked = v.entries.get(v.cursor).filter(|e| e.2).map(|e| e.0.clone());
        let found = if bank { crate::bank::bank_file(&v.dir).is_some() } else { ot::is_project(&v.dir) };
        let here = found.then(|| v.dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        let (action, ready) = match v.mode {
            OtMode::Import => match marked.or(here) {
                Some(project) => (format!("{} {project}", t("tt.ot.import")), true),
                None => (t("tt.ot.pick").to_string(), false),
            },
            OtMode::Export => (format!("{} {name}/", t("tt.ot.export_as")), true),
            OtMode::BankIn => match marked.or(here) {
                Some(folder) => (format!("{} {folder}", t("tt.ot.import")), true),
                None => (t("tt.bank.pick").to_string(), false),
            },
            OtMode::BankOut => (format!("{} {}/", t("tt.ot.export_as"), crate::bank::folder_name(&self.song, self.gui.patterns.cursor / PATTERNS)), true),
        };
        let go = Rect { x: side.x + 10, y: y + 6, w: side.w - 20, h: 28 };
        skin::chip_label(c, go, &action.chars().take(chars - 2).collect::<String>(), ready, tok::GO);
        if ready {
            v.hits.push((go, OHit::Go));
        }
        y += 48;
        // Lo que dejó la última vez, renglón por renglón.
        let report = Rect { x: side.x + 10, y, w: side.w - 20, h: side.y + side.h - y - 10 };
        skin::screen(c, report);
        let width = ((report.w - 16) / 8).max(8) as usize;
        let mut line_y = report.y + 6;
        if let Some(job) = &v.job {
            // En marcha: qué archivo va y cuánto falta.
            let p = &job.progress;
            let frac = if p.total == 0 { 1.0 } else { p.done.load(Ordering::Relaxed) as f32 / p.total as f32 };
            let what = t(if matches!(job.work, Work::Import { .. } | Work::BankIn { .. }) { "tt.ot.working_in" } else { "tt.ot.working_out" });
            let file = p.current.lock().map(|c| c.clone()).unwrap_or_default();
            c.text(report.x + 8, line_y, &format!("{what} {}/{}", p.done.load(Ordering::Relaxed), p.total), tok::LIT);
            text(c, report.x + 8, line_y + 20, &file.chars().take(width).collect::<String>(), skin::mix(tok::SCREEN, tok::LIT, 0.7));
            let bar = Rect { x: report.x + 8, y: line_y + 46, w: report.w - 16, h: 16 };
            skin::inlay(c, bar, 2, tok::GROOVE);
            let n = (bar.w - 6) / 6;
            let lit = (n as f32 * frac.clamp(0.0, 1.0)).round() as i32;
            for k in 0..n {
                c.rect(bar.x + 4 + k * 6, bar.y + 4, 4, bar.h - 8, if k < lit { tok::LIT } else { tok::UNLIT });
            }
            return;
        }
        if !v.report.is_empty() {
            let label = t("tt.ot.copy");
            let r = Rect { x: report.x + report.w - text_w(label) - 22, y: report.y + report.h - 24, w: text_w(label) + 16, h: 18 };
            skin::chip_label(c, r, label, false, tok::LABEL);
            v.hits.push((r, OHit::Copy));
        }
        let lines: Vec<String> = if v.report.is_empty() {
            let help = match v.mode {
                OtMode::Import => "tt.ot.help_in",
                OtMode::Export => "tt.ot.help_out",
                OtMode::BankIn => "tt.bank.help_in",
                OtMode::BankOut => "tt.bank.help_out",
            };
            vec![t(help).to_string()]
        } else {
            v.report.clone()
        };
        'all: for (n, line) in lines.iter().enumerate() {
            let mut rest: &str = line;
            let mut first = true;
            while !rest.is_empty() {
                if line_y + 18 > report.y + report.h - 26 {
                    break 'all;
                }
                // Corta en el último espacio que entra.
                let take = rest.char_indices().nth(width - 2).map_or(rest.len(), |(at, _)| rest[..at].rfind(' ').filter(|&s| s > 0).unwrap_or(at));
                let (piece, tail) = rest.split_at(take);
                let color = if n == 0 && !v.report.is_empty() { tok::LIT } else { skin::mix(tok::SCREEN, tok::LIT, 0.7) };
                text(c, report.x + 8 + if first { 0 } else { 16 }, line_y, piece.trim_start(), color);
                line_y += 18;
                rest = tail.trim_start();
                first = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::tests::{key, ui, wav};

    fn shift(ui: &mut TeletrackUi, code: KeyCode) {
        tele_ui::MachineUi::key(ui, KeyEvent::new(code, ratatui::crossterm::event::KeyModifiers::SHIFT));
    }

    #[test]
    fn a_bank_goes_to_a_folder_is_deleted_and_comes_back_into_another() {
        let mut ui = ui();
        let dir = std::env::temp_dir().join(format!("teletrack-bank-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        ui.load_into(&wav("bk-kick.wav", 4410), 0);
        ui.load_into(&wav("bk-hat.wav", 2205), 1);
        let hat = ui.song.part(0).tracks[1].params[Param::Smpl as usize];
        let id = ui.pattern_index();
        assert_eq!(id, 0);
        {
            let p = ui.pat_mut(id);
            p.tracks[0].trigs[0].on = true;
            p.tracks[0].trigs[4].on = true;
            p.tracks[0].trigs[4].locks[Param::Smpl as usize] = hat;
            p.tracks[TRACKS].trigs[2].on = true;
        }
        ui.set_part_param(0, 0, Param::Ptch, 70);
        ui.song.names[0] = "UNO".into();
        ui.song.bank_names[0] = "Intro".into();
        ui.set_chain(&[(0, 2), (PATTERNS, 1)], true);
        let pool = ui.pool.len();

        // Shift+E desde PATTERNS: el banco del cursor a una carpeta, con sus samples.
        key(&mut ui, KeyCode::Tab);
        shift(&mut ui, KeyCode::Char('E'));
        assert_eq!((ui.gui.view, ui.gui.ot.mode), (View::Ot, OtMode::BankOut));
        key(&mut ui, KeyCode::Char('s'));
        ui.ot_browse(dir.clone());
        key(&mut ui, KeyCode::Char('g'));
        ui.ot_poll(true);
        let out = dir.join("Intro");
        assert!(out.join("Intro.telebank").is_file(), "{:?}", ui.gui.ot.report);
        assert!(out.join("samples/bk-kick.wav").is_file() && out.join("samples/bk-hat.wav").is_file());
        let text = std::fs::read_to_string(out.join("Intro.telebank")).unwrap();
        assert!(text.contains("samples/bk-kick.wav") && !text.contains("chain"), "{text}");
        // La carpeta se reconoce como un banco.
        assert!(ui.gui.ot.entries.iter().any(|e| e.0 == "Intro" && e.2));

        // Shift+D dos veces lo elimina; una sola, no.
        key(&mut ui, KeyCode::Esc);
        shift(&mut ui, KeyCode::Char('D'));
        assert!(ui.song.patterns[0].is_some());
        key(&mut ui, KeyCode::Right);
        key(&mut ui, KeyCode::Left);
        shift(&mut ui, KeyCode::Char('D'));
        assert!(ui.song.patterns[0].is_some(), "otra tecla en el medio lo deja sin efecto");
        shift(&mut ui, KeyCode::Char('D'));
        assert!(crate::bank::is_empty(&ui.song, 0));
        assert_eq!(ui.song.chain, vec![(0, 1)], "la cadena pierde los patterns del banco, y el que sigue sube con el suyo");
        assert_eq!(ui.song.banks, DEFAULT_BANKS);

        // Shift+I: vuelve al banco del cursor, que está vacío.
        key(&mut ui, KeyCode::Down);
        key(&mut ui, KeyCode::Down);
        shift(&mut ui, KeyCode::Char('I'));
        assert_eq!(ui.gui.ot.mode, OtMode::BankIn);
        assert!(!ui.gui.ot.copy || { key(&mut ui, KeyCode::Char('s')); true });
        ui.ot_browse(out.clone());
        key(&mut ui, KeyCode::Char('g'));
        ui.ot_poll(true);
        let first = 2 * PATTERNS;
        assert!(ui.gui.ot.report[0].contains('C'), "{:?}", ui.gui.ot.report);
        assert_eq!(ui.song.bank_names[2], "Intro");
        assert_eq!(ui.song.names[first], "UNO");
        let p = ui.song.pat(first);
        assert!(p.tracks[0].trigs[0].on && p.tracks[0].trigs[4].on && p.tracks[TRACKS].trigs[2].on);
        let part = ui.song.part(2 * PARTS);
        assert_eq!(part.tracks[0].params[Param::Ptch as usize], 70);
        // Los samples son los de la carpeta: dos lugares nuevos en el pool.
        assert_eq!(ui.pool.len(), pool + 2);
        let source = |slot: u8| ui.pool[slot as usize].source.clone();
        assert!(source(part.tracks[0].params[Param::Smpl as usize]).ends_with("Intro/samples/bk-kick.wav"));
        assert!(source(p.tracks[0].trigs[4].locks[Param::Smpl as usize]).ends_with("Intro/samples/bk-hat.wav"));
        assert_eq!(ui.gui.patterns.cursor, first);

        // Otra vez, con el banco ya ocupado: va al primero vacío, sin repetir samples.
        ui.ot_browse(out.clone());
        key(&mut ui, KeyCode::Char('g'));
        ui.ot_poll(true);
        assert_eq!(ui.song.bank_names[0], "Intro", "{:?}", ui.gui.ot.report);
        assert_eq!(ui.pool.len(), pool + 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_project_moved_with_its_neighbour_folder_or_missing_one_still_finds_its_samples() {
        use tele_ui::MachineUi;
        let root = std::env::temp_dir().join(format!("teletrack-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (project, audio) = (root.join("set/proyecto"), root.join("set/AUDIO"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&audio).unwrap();
        std::fs::create_dir_all(project.join("viejo/samples")).unwrap();
        std::fs::copy(wav("mv-kick.wav", 4410), audio.join("mv-kick.wav")).unwrap();
        std::fs::copy(wav("mv-hat.wav", 2205), audio.join("mv-hat.wav")).unwrap();
        std::fs::copy(wav("mv-hat.wav", 2205), project.join("viejo/samples/mv-in.wav")).unwrap();
        let mut ui = ui();
        ui.load_into(&audio.join("mv-kick.wav"), 0);
        ui.load_into(&project.join("viejo/samples/mv-in.wav"), 1);
        let table = ui.save(&project);
        let text = toml::to_string(&table).unwrap();
        // Lo de la carpeta vecina se nombra desde el proyecto; nada con la ruta entera.
        assert!(text.contains("../AUDIO/mv-kick.wav") && text.contains("viejo/samples/mv-in.wav"), "{text}");
        assert!(!text.contains(&*root.to_string_lossy()), "{text}");

        // El set entero se muda (y cambia de nombre): todo sigue en su lugar.
        let moved = root.join("otro/lugar");
        std::fs::create_dir_all(root.join("otro")).unwrap();
        std::fs::rename(root.join("set"), &moved).unwrap();
        let mut ui = self::ui();
        ui.load(&table, &moved.join("proyecto")).unwrap();
        assert!(ui.pool.iter().all(|e| Path::new(&e.source).is_file()), "{:?}", ui.pool.iter().map(|e| &e.source).collect::<Vec<_>>());
        assert!(ui.message.is_empty(), "{}", ui.message);

        // Una carpeta de samples que ya no está: se los busca por nombre al lado.
        std::fs::rename(moved.join("proyecto/viejo/samples/mv-in.wav"), moved.join("AUDIO/mv-in.wav")).unwrap();
        std::fs::remove_dir_all(moved.join("proyecto/viejo")).unwrap();
        let mut ui = self::ui();
        ui.load(&table, &moved.join("proyecto")).unwrap();
        assert!(ui.pool.iter().any(|e| e.source.ends_with("AUDIO/mv-in.wav")), "{:?}", ui.pool.iter().map(|e| &e.source).collect::<Vec<_>>());
        assert!(ui.message.contains('1'), "{}", ui.message);
        // Guardado otra vez, queda nombrado donde está ahora.
        let text = toml::to_string(&ui.save(&moved.join("proyecto"))).unwrap();
        assert!(text.contains("../AUDIO/mv-in.wav") && !text.contains("viejo"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_project_goes_to_the_octatrack_and_comes_back() {
        let mut ui = ui();
        let dir = std::env::temp_dir().join(format!("teletrack-ot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        ui.load_into(&wav("ot-kick.wav", 4410), 0);
        ui.load_into(&wav("ot-hat.wav", 4410), 1);
        let slot = ui.song.part(0).tracks[1].params[Param::Smpl as usize];
        let id = ui.pattern_index();
        {
            let p = ui.pat_mut(id);
            p.length = 32;
            p.part = 2;
            for t in p.tracks.iter_mut() {
                t.length = 32;
            }
            for step in [0, 4, 8, 12, 20] {
                p.tracks[0].trigs[step].on = true;
            }
            p.tracks[0].trigs[4].locks[Param::Ptch as usize] = 71;
            p.tracks[0].trigs[8].locks[Param::Smpl as usize] = slot;
            p.tracks[0].trigs[12].locks[Param::Micr as usize] = 70;
            p.tracks[0].trigs[12].locks[Param::Cond as usize] = 3;
            // Un paso con locks y sin disparo.
            p.tracks[0].trigs[17].locks[Param::Pan as usize] = 20;
            p.tracks[TRACKS].trigs[2].on = true;
            p.tracks[TRACKS].trigs[2].locks[Param::Note as usize] = 67;
        }
        let before = ui.song.pat(id).clone();

        // Desde PATTERNS, `e` abre la pantalla para exportar.
        key(&mut ui, KeyCode::Tab);
        key(&mut ui, KeyCode::Char('e'));
        assert_eq!((ui.gui.view, ui.gui.ot.mode), (View::Ot, OtMode::Export));
        assert!(ui.captures_keys());
        key(&mut ui, KeyCode::Char('s'));
        assert!(ui.gui.ot.copy);
        ui.ot_browse(dir.clone());
        key(&mut ui, KeyCode::Char('g'));
        assert!(ui.gui.ot.job.is_some());
        ui.ot_poll(true);
        let project = dir.join("TELETRACK");
        assert!(ot::is_project(&project), "{:?}", ui.gui.ot.report);
        for file in ["markers.work", "bank01.work", "bank16.work", "arr08.work"] {
            assert!(project.join(file).is_file(), "{file}");
        }
        assert!(dir.join("AUDIO/ot-kick.wav").is_file() && dir.join("AUDIO/ot-hat.wav").is_file());
        // La carpeta del proyecto aparece marcada en la lista.
        assert!(ui.gui.ot.entries.iter().any(|e| e.0 == "TELETRACK" && e.2));

        // Sin proyecto guardado no hay dónde copiar los samples.
        assert!(ui.ot_import(&project, true).is_err());
        // Se vacía lo que había y se trae de vuelta.
        *ui.pat_mut(id) = Pattern::default();
        key(&mut ui, KeyCode::Tab);
        assert_eq!(ui.gui.ot.mode, OtMode::Import);
        key(&mut ui, KeyCode::Char('s'));
        let at = ui.gui.ot.entries.iter().position(|e| e.0 == "TELETRACK").unwrap();
        ui.gui.ot.cursor = at;
        key(&mut ui, KeyCode::Enter);
        ui.ot_poll(true);
        assert!(ui.gui.ot.job.is_none());
        assert!(ui.gui.ot.report[0].contains('1'), "{:?}", ui.gui.ot.report);
        let after = ui.song.pat(id);
        assert_eq!((after.length, after.speed, after.part), (before.length, before.speed, 2));
        for step in 0..64 {
            let (a, b) = (&before.tracks[0].trigs[step], &after.tracks[0].trigs[step]);
            assert_eq!(a.on, b.on, "paso {step}");
            for p in [Param::Ptch, Param::Micr, Param::Cond, Param::Pan] {
                assert_eq!(a.locks[p as usize], b.locks[p as usize], "paso {step} {p:?}");
            }
        }
        assert_eq!(after.tracks[TRACKS].trigs[2].locks[Param::Note as usize], 67);
        // Los samples vuelven desde AUDIO/, cada pista con el suyo.
        let name = |ui: &TeletrackUi, v: u8| ui.pool[v as usize].source.rsplit('/').next().unwrap().to_string();
        assert_eq!(name(&ui, ui.song.part(0).tracks[0].params[Param::Smpl as usize]), "ot-kick.wav");
        assert_eq!(name(&ui, ui.song.part(0).tracks[1].params[Param::Smpl as usize]), "ot-hat.wav");
        assert_eq!(name(&ui, ui.song.pat(id).tracks[0].trigs[8].locks[Param::Smpl as usize]), "ot-hat.wav");
        assert!(ui.pool[0].source.contains("AUDIO"));
        key(&mut ui, KeyCode::Esc);
        assert_eq!(ui.gui.view, View::Patterns);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
