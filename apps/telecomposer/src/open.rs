//! Abrir un proyecto desde la ventana: un navegador de carpetas que muestra
//! los proyectos que hay en cada una.

use crate::home::{Rect, text, text_r, text_w};
use crate::save::{focus_ring, glass, key_label, sheet};
use crate::setup::Setup;
use crate::{App, project};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::{Path, PathBuf};
use tele_engine::EngineCmd;
use tele_gfx::skin::{self, tok};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::i18n::t;

const ROWS: usize = 10;
const ROW_H: i32 = 18;
const HEIGHT: i32 = 122 + ROWS as i32 * ROW_H;

#[derive(Clone, Debug)]
struct Entry {
    name: String,
    folder: bool,
}

/// Navegador de carpetas: muestra las subcarpetas y los proyectos de `dir`.
pub(crate) struct OpenDialog {
    dir: PathBuf,
    entries: Vec<Entry>,
    cursor: usize,
    top: usize,
    /// Últimos proyectos (los que siguen existiendo), y si se está viendo
    /// esa lista en vez de la carpeta.
    recent: Vec<PathBuf>,
    show_recent: bool,
}

impl OpenDialog {
    /// Arranca en la última carpeta que se miró (o en la del proyecto
    /// actual), con el cursor sobre el proyecto si está ahí.
    fn new(project: &Path, recent: crate::recent::Recent) -> Self {
        let dir = match project.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let dir = recent.dir.filter(|d| d.is_dir()).unwrap_or(dir);
        let dir = dir.canonicalize().unwrap_or(dir);
        let recent = recent.projects.into_iter().filter(|p| p.is_file()).collect();
        let mut d = Self { dir, entries: Vec::new(), cursor: 0, top: 0, recent, show_recent: false };
        d.read();
        let name = project.file_name().map(|n| n.to_string_lossy().into_owned());
        if let Some(i) = name.and_then(|n| d.entries.iter().position(|e| !e.folder && e.name == n)) {
            d.set_cursor(i);
        }
        d
    }

    /// Cambia entre la carpeta y la lista de últimos proyectos.
    fn toggle_recent(&mut self) {
        self.show_recent = !self.show_recent;
        self.read();
    }

    /// Relee la carpeta: `..`, las subcarpetas y los proyectos que hay. O
    /// lista los últimos proyectos, con su ruta entera.
    fn read(&mut self) {
        (self.cursor, self.top) = (0, 0);
        if self.show_recent {
            self.entries = self.recent.iter().map(|p| Entry { name: p.to_string_lossy().into_owned(), folder: false }).collect();
            return;
        }
        let (mut folders, mut files) = (Vec::new(), Vec::new());
        for path in std::fs::read_dir(&self.dir).into_iter().flatten().filter_map(|e| e.ok().map(|e| e.path())) {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                folders.push(name);
            } else if crate::project::is_project_name(&path) && is_project(&path) {
                files.push(name);
            }
        }
        folders.sort_by_key(|n| n.to_lowercase());
        files.sort_by_key(|n| n.to_lowercase());
        self.entries.clear();
        if self.dir.parent().is_some() {
            self.entries.push(Entry { name: "..".into(), folder: true });
        }
        self.entries.extend(folders.into_iter().map(|name| Entry { name, folder: true }));
        self.entries.extend(files.into_iter().map(|name| Entry { name, folder: false }));
    }

    fn set_cursor(&mut self, i: usize) {
        self.cursor = i.min(self.entries.len().saturating_sub(1));
        self.top = self.top.min(self.cursor).max((self.cursor + 1).saturating_sub(ROWS));
    }

    fn go(&mut self, dir: PathBuf) {
        // La lista arranca siempre desde arriba.
        self.dir = dir;
        self.show_recent = false;
        self.read();
        crate::recent::note_dir(&self.dir);
    }

    fn up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            self.go(parent.to_path_buf());
        }
    }

    /// Entra a la carpeta de la fila; de un proyecto devuelve su archivo.
    fn enter(&mut self, i: usize) -> Option<PathBuf> {
        let e = self.entries.get(i).cloned()?;
        if self.show_recent {
            return Some(PathBuf::from(e.name));
        }
        if e.name == ".." {
            self.up();
        } else if e.folder {
            self.go(self.dir.join(&e.name));
        } else {
            return Some(self.dir.join(&e.name));
        }
        None
    }
}

/// Un `.teleproj`, o un `.toml` con la tabla del composer (y no un
/// `Cargo.toml` cualquiera). Un `.teleproj` puede no tener esa tabla: abre
/// con el setup de fábrica.
fn is_project(file: &Path) -> bool {
    if file.extension().is_some_and(|e| e == crate::project::EXTENSION) {
        return true;
    }
    std::fs::metadata(file).is_ok_and(|m| m.len() < 64 << 20)
        && std::fs::read_to_string(file).is_ok_and(|s| s.lines().any(|l| l.trim_start().starts_with("[composer") || l.trim_start().starts_with("[[composer")))
}

fn dialog_rect(w: i32, h: i32) -> Rect {
    let dw = 640.min(w - 32);
    Rect { x: (w - dw) / 2, y: (h - HEIGHT) / 2, w: dw, h: HEIGHT }
}

impl App {
    pub(crate) fn open_open(&mut self) {
        self.save_dialog = None;
        self.open_dialog = Some(OpenDialog::new(&self.project, crate::recent::Recent::load()));
    }

    /// Primer paso de abrir un proyecto: lo lee y para el transporte.
    pub(crate) fn load_read(&mut self, file: &Path) -> Result<project::Loaded, String> {
        if !file.is_file() {
            return Err(format!("{}: {}", file.display(), t("open.missing")));
        }
        self.engine.send(EngineCmd::Stop);
        project::read(file).map_err(|e| e.to_string())
    }

    /// Segundo paso: cambia las máquinas por las del proyecto y arma su setup.
    pub(crate) fn load_build(&mut self, file: &Path, loaded: &project::Loaded) -> Result<(Setup, String), String> {
        // Las rutas de ahora se apagan antes de cambiar las máquinas.
        self.clear_routes();
        self.midi_menu = None;
        let mut setup = match loaded.setup.clone() {
            Some(s) => s,
            None => Setup::default_for(&loaded.ids.iter().map(String::as_str).collect::<Vec<_>>(), &tele_engine::midi::input_names(), &tele_engine::midi::output_names()),
        };
        self.replace_machines(&loaded.ids, loaded.table(), loaded.dir()).map_err(|e| e.to_string())?;
        self.project = file.to_path_buf();
        (self.saved, self.collect) = (true, false);
        crate::recent::note_project(file);
        let mut note = String::new();
        // Los puertos MIDI se abren cuando hacen falta, pero las entradas de
        // audio de las externas son las del arranque: si el proyecto trae
        // otras, siguen las de ahora.
        let audio = |s: &Setup| s.ext_audio().iter().map(|e| (e.name.clone(), e.audio_in)).collect::<Vec<_>>();
        if audio(&setup) != audio(&self.setup) {
            note = format!(" · {}", t("open.externals"));
            setup.external = self.setup.external.clone();
        }
        Ok((setup, note))
    }

    /// Último paso: el mixer, las rutas y el tempo del proyecto.
    pub(crate) fn load_finish(&mut self, file: &Path, mut setup: Setup, note: &str) -> String {
        self.instances_to_setup(&mut setup);
        self.refresh_names_for(&setup);
        setup.normalize(&self.names.project_sources());
        self.engine.send(EngineCmd::SetTempo(setup.tempo));
        let before = self.fx_counts();
        // Los VST del proyecto anterior no son los de éste, aunque se llamen igual.
        self.vst_forget();
        self.setup = setup;
        self.push_setup();
        self.drop_fx_since(&before);
        self.push_cue();
        self.settle_tiles();
        self.history_reset();
        format!("{} {}{note}", t("open.opened"), file.display())
    }

    /// Enter sobre la fila: entra a la carpeta, o abre el proyecto.
    fn open_enter(&mut self, i: usize) {
        let Some(d) = self.open_dialog.as_mut() else { return };
        let Some(file) = d.enter(i) else { return };
        self.open_dialog = None;
        // Se abre por etapas, un cuadro por vez, para ir mostrando el avance.
        self.begin_loading(file);
    }

    pub(crate) fn open_key(&mut self, key: KeyEvent) {
        let Some(d) = self.open_dialog.as_mut() else { return };
        let cursor = d.cursor;
        match key.code {
            KeyCode::Esc => self.open_dialog = None,
            KeyCode::Enter | KeyCode::Right => self.open_enter(cursor),
            KeyCode::Down => d.set_cursor(d.cursor + 1),
            KeyCode::Up => d.set_cursor(d.cursor.saturating_sub(1)),
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Char('r' | 'R') => d.toggle_recent(),
            KeyCode::PageDown => d.set_cursor(d.cursor + ROWS),
            KeyCode::PageUp => d.set_cursor(d.cursor.saturating_sub(ROWS)),
            KeyCode::Backspace | KeyCode::Left if d.show_recent => d.toggle_recent(),
            KeyCode::Backspace | KeyCode::Left => d.up(),
            _ => {}
        }
    }

    pub(crate) fn open_mouse(&mut self, e: MouseEvent, canvas_size: (i32, i32)) {
        let z = zones(canvas_size.0, canvas_size.1);
        let Some(d) = self.open_dialog.as_mut() else { return };
        let on = |r: Rect| r.contains(e.x, e.y);
        let cursor = d.cursor;
        match e.kind {
            MouseKind::Wheel(lines) => {
                let max = d.entries.len().saturating_sub(ROWS) as i32;
                d.top = (d.top as i32 - if lines > 0.0 { 2 } else { -2 }).clamp(0, max) as usize;
            }
            MouseKind::Down if !on(z.r) => self.open_dialog = None,
            MouseKind::Down if on(z.list) => {
                let i = d.top + ((e.y - z.list.y) / ROW_H) as usize;
                let Some(entry) = d.entries.get(i) else { return };
                // Un clic entra a la carpeta; a un proyecto lo elige, y otro
                // clic sobre el elegido lo abre.
                if entry.folder || d.cursor == i {
                    self.open_enter(i);
                } else {
                    d.set_cursor(i);
                }
            }
            MouseKind::Down if on(z.up) && !d.show_recent => d.up(),
            MouseKind::Down if on(z.recent) => d.toggle_recent(),
            MouseKind::Down if on(z.confirm) => self.open_enter(cursor),
            MouseKind::Down if on(z.cancel) => self.open_dialog = None,
            _ => {}
        }
    }

    pub(crate) fn draw_open(&self, c: &mut Canvas) {
        let Some(d) = &self.open_dialog else { return };
        let z = zones(c.w as i32, c.h as i32);
        let r = z.r;
        let chars = |w: i32| (w / 8).max(4) as usize;
        sheet(c, r, t("open.title"));
        // Un visor con la carpeta a la vista arriba (lo último, si no entra)
        // y, debajo de una raya, las carpetas y los proyectos.
        let glass_r = Rect { x: z.list.x - 2, y: r.y + 27, w: z.list.w + 4, h: z.list.y + z.list.h + 2 - (r.y + 27) };
        skin::screen(c, glass_r);
        focus_ring(c, glass_r);
        let dir = if d.show_recent { t("open.recent_title").into() } else { d.dir.to_string_lossy() };
        let (n, max) = (dir.chars().count(), chars(r.w - 40));
        let shown: String = if n > max { format!("…{}", dir.chars().skip(n + 1 - max).collect::<String>()) } else { dir.into_owned() };
        text(c, r.x + 18, r.y + 30, &shown, glass(0.55));
        c.rect(z.list.x, z.list.y - 3, z.list.w, 1, glass(0.18));
        if !d.entries.iter().any(|e| !e.folder) && d.entries.len() <= ROWS - 2 {
            text(c, z.list.x + 10, z.list.y + z.list.h - ROW_H, t(if d.show_recent { "open.no_recent" } else { "open.none" }), glass(0.35));
        }
        for (row, (i, e)) in d.entries.iter().enumerate().skip(d.top).take(ROWS).enumerate() {
            let y = z.list.y + row as i32 * ROW_H;
            let sel = d.cursor == i;
            let ink = skin::row(c, Rect { x: z.list.x, y, w: z.list.w, h: ROW_H - 1 }, sel);
            let label = if e.folder { format!("{}/", e.name) } else { e.name.clone() };
            // De una ruta larga se ve el final.
            let (n, max) = (label.chars().count(), chars(z.list.w - 24));
            let label: String = if n > max { format!("…{}", label.chars().skip(n + 1 - max).collect::<String>()) } else { label };
            // Los proyectos, que es lo que se busca, más encendidos.
            text(c, z.list.x + 10, y + 1, &label, if e.folder { skin::mix(tok::screen(), ink, 0.6) } else { ink });
        }
        if d.entries.len() > ROWS {
            text_r(c, r.x + r.w - 12, r.y + 4, &format!("{}–{} / {}", d.top + 1, (d.top + ROWS).min(d.entries.len()), d.entries.len()), tok::label_dim());
        }
        // Subir de carpeta (apagada en la lista de últimos proyectos), y esa
        // lista: su tecla queda apretada mientras se la ve.
        let dy = skin::chip(c, z.up, false);
        text(c, z.up.x + 8, z.up.y + 1 + dy, t("save.up"), if d.show_recent { tok::off() } else { tok::label() });
        skin::chip_label(c, z.recent, t("open.recent"), d.show_recent, tok::lit());
        // Las ayudas (un clic ahí cancela) y la tecla de abrir.
        text(c, z.cancel.x, z.cancel.y + 3, t("open.cancel"), tok::label_dim());
        key_label(c, z.confirm, t("open.confirm"), false, tok::ink());
    }
}

struct Zones {
    r: Rect,
    list: Rect,
    up: Rect,
    recent: Rect,
    cancel: Rect,
    confirm: Rect,
}

fn zones(w: i32, h: i32) -> Zones {
    let r = dialog_rect(w, h);
    let list = Rect { x: r.x + 12, y: r.y + 52, w: r.w - 24, h: ROWS as i32 * ROW_H };
    let cw = text_w(t("open.confirm")) + 24;
    Zones {
        r,
        list,
        up: Rect { x: r.x + 12, y: list.y + list.h + 8, w: text_w(t("save.up")) + 16, h: 19 },
        recent: Rect { x: r.x + 12 + text_w(t("save.up")) + 24, y: list.y + list.h + 8, w: text_w(t("open.recent")) + 16, h: 19 },
        cancel: Rect { x: r.x + 12, y: r.y + r.h - 30, w: 200, h: 22 },
        confirm: Rect { x: r.x + r.w - 12 - cw, y: r.y + r.h - 30, w: cw, h: 22 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_dialog_browses_folders_and_lists_only_projects() {
        let dir = std::env::temp_dir().join(format!("tele-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sets/live")).unwrap();
        std::fs::write(dir.join("a.toml"), "[composer]\ntempo = 120.0\n").unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        std::fs::write(dir.join("sets/live/live.teleproj"), "[[composer.channels]]\nch = 1\n").unwrap();
        // Sin tabla del composer (sólo máquinas) también es un proyecto.
        std::fs::write(dir.join("sets/live/bare.teleproj"), "[teletrack]\nversion = 5\n").unwrap();
        let dir = dir.canonicalize().unwrap();
        let names = |d: &OpenDialog| d.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        // Arranca en la carpeta del proyecto actual, con el cursor sobre él.
        let recent = crate::recent::Recent { projects: vec![dir.join("sets/live/live.teleproj"), dir.join("gone.teleproj")], dir: None };
        let mut d = OpenDialog::new(&dir.join("a.toml"), recent);
        assert_eq!(names(&d), ["..", "sets", "a.toml"]);
        assert_eq!(d.entries[d.cursor].name, "a.toml");
        // Entrar a las carpetas; un proyecto devuelve su archivo.
        assert_eq!(d.enter(1), None);
        assert_eq!(d.dir, dir.join("sets"));
        assert_eq!(d.enter(1), None);
        assert_eq!(names(&d), ["..", "bare.teleproj", "live.teleproj"]);
        assert_eq!(d.enter(2), Some(dir.join("sets/live/live.teleproj")));
        // Los últimos proyectos: sólo los que siguen existiendo, con su ruta.
        d.toggle_recent();
        assert_eq!(names(&d), [dir.join("sets/live/live.teleproj").to_string_lossy()]);
        assert_eq!(d.enter(0), Some(dir.join("sets/live/live.teleproj")));
        d.toggle_recent();
        // La próxima vez se abre en la última carpeta que se miró.
        let again = OpenDialog::new(&dir.join("a.toml"), crate::recent::Recent { projects: Vec::new(), dir: Some(dir.join("sets")) });
        assert_eq!(again.dir, dir.join("sets"));
        // Subir muestra la carpeta desde arriba.
        d.up();
        assert_eq!((d.dir.clone(), d.cursor, d.top), (dir.join("sets"), 0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
