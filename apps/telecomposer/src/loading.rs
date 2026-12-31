//! Abrir un proyecto por etapas, con una barra de avance.
//!
//! Los samples se leen en otro hilo (lo más lento) y el resto —armar las
//! máquinas y el mixer— se hace de a un paso por cuadro, para que entre uno y
//! otro la ventana pueda decir qué está pasando.

use crate::App;
use crate::home::{Rect, text_c};
use crate::save::sheet;
use crate::project::Loaded;
use crate::setup::Setup;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tele_gfx::Canvas;
use tele_gfx::skin::{self, tok};
use tele_ui::i18n::t;

/// Lo que va leyendo el hilo de samples.
struct Reader {
    total: usize,
    done: AtomicUsize,
    finished: AtomicBool,
    current: Mutex<String>,
}

enum Stage {
    Read,
    Samples,
    Build,
    Finish,
}

pub(crate) struct Loading {
    file: PathBuf,
    stage: Stage,
    /// La etapa ya se dibujó: en el próximo cuadro se hace su trabajo.
    shown: bool,
    loaded: Option<Loaded>,
    reader: Option<Arc<Reader>>,
    setup: Option<(Setup, String)>,
}

impl Loading {
    /// Qué está haciendo, y cuánto del total va (0..1).
    fn status(&self) -> (String, f32) {
        match self.stage {
            Stage::Read => ("reading the project file".into(), 0.02),
            Stage::Samples => match &self.reader {
                Some(r) => {
                    let done = r.done.load(Ordering::Relaxed);
                    let name = r.current.lock().map(|c| c.clone()).unwrap_or_default();
                    let frac = if r.total == 0 { 1.0 } else { done as f32 / r.total as f32 };
                    (format!("loading samples {done}/{} · {name}", r.total), 0.05 + 0.75 * frac)
                }
                None => ("loading samples".into(), 0.05),
            },
            Stage::Build => ("building the machines and their patterns".into(), 0.85),
            Stage::Finish => ("setting up the mixer and the routing".into(), 0.95),
        }
    }
}

impl App {
    /// Empieza a abrir `file`: lo que sigue pasa cuadro a cuadro en `advance_loading`.
    pub(crate) fn begin_loading(&mut self, file: PathBuf) {
        self.loading = Some(Loading { file, stage: Stage::Read, shown: false, loaded: None, reader: None, setup: None });
    }

    fn loading_failed(&mut self, error: String) {
        self.loading = None;
        tele_dsp::Sample::clear_preloaded();
        self.message = format!("{}: {error}", t("open.error"));
        self.toast = Some((Instant::now(), self.message.clone()));
    }

    /// Un paso del trabajo, después de que la etapa se vio en pantalla.
    pub(crate) fn advance_loading(&mut self) {
        let Some(job) = self.loading.as_mut() else { return };
        if !job.shown {
            job.shown = true;
            return;
        }
        let file = job.file.clone();
        match job.stage {
            Stage::Read => match self.load_read(&file) {
                Ok(loaded) => {
                    let paths = samples_of(&loaded);
                    let job = self.loading.as_mut().expect("abriendo");
                    job.reader = Some(start_reader(paths));
                    job.loaded = Some(loaded);
                    job.stage = Stage::Samples;
                    job.shown = false;
                }
                Err(e) => self.loading_failed(e),
            },
            Stage::Samples => {
                // Se espera a que el hilo termine, mirando cómo va cada cuadro.
                if job.reader.as_ref().is_none_or(|r| r.finished.load(Ordering::Acquire)) {
                    job.stage = Stage::Build;
                    job.shown = false;
                }
            }
            Stage::Build => {
                let loaded = job.loaded.take().expect("leído");
                match self.load_build(&file, &loaded) {
                    Ok(built) => {
                        let job = self.loading.as_mut().expect("abriendo");
                        job.setup = Some(built);
                        job.stage = Stage::Finish;
                        job.shown = false;
                    }
                    Err(e) => self.loading_failed(e),
                }
            }
            Stage::Finish => {
                let (setup, note) = job.setup.take().expect("armado");
                tele_dsp::Sample::clear_preloaded();
                self.message = self.load_finish(&file, setup, &note);
                self.toast = Some((Instant::now(), self.message.clone()));
                self.loading = None;
            }
        }
    }

    /// El cartel de avance, encima de todo: qué se está haciendo, en un
    /// visor, y una fila de luces que se va encendiendo.
    pub(crate) fn draw_loading(&self, c: &mut Canvas) {
        let Some(job) = &self.loading else { return };
        let (what, frac) = job.status();
        c.rect(0, 0, c.w as i32, c.h as i32, tok::back());
        let w = 560.min(c.w as i32 - 32);
        let r = Rect { x: (c.w as i32 - w) / 2, y: (c.h as i32 - 110) / 2, w, h: 110 };
        let name = job.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        sheet(c, r, &format!("opening {name}"));
        let fit = |s: &str| -> String { s.chars().take(((r.w - 40) / 8).max(1) as usize).collect() };
        skin::screen(c, Rect { x: r.x + 12, y: r.y + 32, w: r.w - 24, h: 22 });
        c.text(r.x + 20, r.y + 35, &fit(&what), tok::lit());
        let bar = Rect { x: r.x + 12, y: r.y + 66, w: r.w - 24, h: 16 };
        skin::inlay(c, bar, 2, tok::groove());
        let n = (bar.w - 6) / 6;
        let lit = (n as f32 * frac.clamp(0.0, 1.0)).round() as i32;
        for k in 0..n {
            c.rect(bar.x + 4 + k * 6, bar.y + 4, 4, bar.h - 8, if k < lit { tok::lit() } else { tok::unlit() });
        }
        text_c(c, r.cx(), r.y + 87, &format!("{}%", (frac * 100.0).round() as i32), tok::label_dim());
    }
}

/// Los archivos de audio que van a hacer falta, de todas las máquinas del proyecto.
fn samples_of(loaded: &Loaded) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for id in &loaded.ids {
        if crate::fleet::kind_of(id) != "teletrack" {
            continue;
        }
        if let Some(toml::Value::Table(t)) = loaded.table().get(id) {
            paths.extend(teletrack::pool_paths(t, loaded.dir()));
        }
    }
    paths
}

/// Lee los samples en otro hilo, de a uno, anotando por dónde va.
fn start_reader(paths: Vec<PathBuf>) -> Arc<Reader> {
    let reader = Arc::new(Reader { total: paths.len(), done: AtomicUsize::new(0), finished: AtomicBool::new(paths.is_empty()), current: Mutex::new(String::new()) });
    if !paths.is_empty() {
        let shared = Arc::clone(&reader);
        std::thread::spawn(move || {
            tele_core::thread::background();
            for path in paths {
                if let Ok(mut c) = shared.current.lock() {
                    *c = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                }
                // Un archivo que falta o no se lee se avisa después, al armar la máquina.
                let _ = tele_dsp::Sample::preload(&path);
                shared.done.fetch_add(1, Ordering::Relaxed);
            }
            shared.finished.store(true, Ordering::Release);
        });
    }
    reader
}
