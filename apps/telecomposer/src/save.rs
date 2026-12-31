//! Guardar el proyecto desde la ventana: dónde, y si los samples de afuera
//! se copian a la carpeta del proyecto.

use crate::home::{Rect, text, text_c, text_r, text_w};
use crate::{App, project};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::{Path, PathBuf};
use tele_gfx::skin::{self, tok};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::i18n::t;

/// Zonas de la barra de arriba: abrir, guardar, guardar como y la
/// configuración general.
pub(crate) fn header_zones(w: i32) -> (Rect, Rect, Rect, Rect) {
    let cw = text_w(t("config.button")) + 16;
    let config = Rect { x: w - 8 - cw, y: 4, w: cw, h: 17 };
    let aw = text_w(t("save.as_button")) + 16;
    let save_as = Rect { x: config.x - 14 - aw, y: 4, w: aw, h: 17 };
    let sw = text_w(t("save.button")) + 16;
    let save = Rect { x: save_as.x - 6 - sw, y: 4, w: sw, h: 17 };
    let ow = text_w(t("open.button")) + 16;
    let open = Rect { x: save.x - 6 - ow, y: 4, w: ow, h: 17 };
    (open, save, save_as, config)
}

const ROWS: usize = 9;
const ROW_H: i32 = 18;
const HEIGHT: i32 = 376;

/// Campo con el foco.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Focus {
    Name,
    Collect,
    List,
}

/// Una fila del navegador: una carpeta (o `..`) o un proyecto que ya existe.
#[derive(Clone, PartialEq, Debug)]
struct Entry {
    name: String,
    folder: bool,
}

pub(crate) struct SaveDialog {
    /// Carpeta que se está mirando: adentro va el proyecto.
    dir: PathBuf,
    entries: Vec<Entry>,
    cursor: usize,
    top: usize,
    /// Nombre del proyecto: `algo.teleproj` va tal cual; sin extensión es una
    /// carpeta nueva con su `.teleproj` adentro.
    name: String,
    /// Copiar a la carpeta del proyecto los samples que están afuera.
    collect: bool,
    focus: Focus,
    /// Nombre de la carpeta que se está por crear.
    new_folder: Option<String>,
    /// Archivo existente que ya se avisó que se va a pisar.
    overwrite: Option<PathBuf>,
    error: String,
}

impl SaveDialog {
    fn new(project: &Path) -> Self {
        let dir = match project.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let dir = dir.canonicalize().unwrap_or(dir);
        let name = project.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "telesintesis.teleproj".into());
        let mut d = Self { dir, entries: Vec::new(), cursor: 0, top: 0, name, collect: true, focus: Focus::Name, new_folder: None, overwrite: None, error: String::new() };
        d.read();
        d
    }

    /// Relee la carpeta: `..`, las subcarpetas y los proyectos que hay.
    fn read(&mut self) {
        let (mut folders, mut files) = (Vec::new(), Vec::new());
        for path in std::fs::read_dir(&self.dir).into_iter().flatten().filter_map(|e| e.ok().map(|e| e.path())) {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                folders.push(name);
            } else if crate::project::is_project_name(&path) {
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
        self.cursor = 0;
        self.top = 0;
    }

    fn go(&mut self, dir: PathBuf) {
        // La lista arranca siempre desde arriba.
        self.dir = dir;
        self.read();
    }

    /// Sube a la carpeta que contiene a ésta.
    fn up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            self.go(parent.to_path_buf());
        }
    }

    fn set_cursor(&mut self, i: usize) {
        self.cursor = i.min(self.entries.len().saturating_sub(1));
        self.top = self.top.min(self.cursor).max((self.cursor + 1).saturating_sub(ROWS));
    }

    /// Entra a la carpeta de la fila, o toma el nombre del proyecto que hay ahí.
    fn enter(&mut self, i: usize) {
        let Some(e) = self.entries.get(i).cloned() else { return };
        self.error.clear();
        if e.name == ".." {
            if let Some(parent) = self.dir.parent() {
                self.go(parent.to_path_buf());
            }
        } else if e.folder {
            self.go(self.dir.join(&e.name));
        } else {
            self.set_cursor(i);
            self.name = e.name;
        }
    }

    /// Crea la carpeta que se escribió y entra en ella.
    fn make_folder(&mut self) {
        let Some(name) = self.new_folder.take() else { return };
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let dir = self.dir.join(name);
        match std::fs::create_dir_all(&dir) {
            Ok(()) => self.go(dir),
            Err(e) => self.error = format!("{}: {e}", t("save.mkdir_error")),
        }
    }

    /// El archivo donde se va a guardar.
    pub(crate) fn file(&self) -> PathBuf {
        project_file(&self.dir.join(self.name.trim()).to_string_lossy())
    }
}

/// Dónde cae cada parte del diálogo (lo usan el dibujo y los clics).
struct Zones {
    r: Rect,
    list: Rect,
    folder: Rect,
    name: Rect,
    collect: Rect,
    cancel: Rect,
    confirm: Rect,
}

/// Dónde empieza el botón de subir de carpeta (a la derecha del de carpeta nueva).
fn up_x(z: &Zones) -> i32 {
    z.folder.x + text_w(t("save.new_folder")) + 16 + 8
}

fn zones(w: i32, h: i32) -> Zones {
    let dw = 640.min(w - 32);
    let r = Rect { x: (w - dw) / 2, y: ((h - HEIGHT) / 2).max(26), w: dw, h: HEIGHT };
    let cw = text_w(t("save.confirm")) + 24;
    Zones {
        r,
        list: Rect { x: r.x + 12, y: r.y + 52, w: r.w - 24, h: ROWS as i32 * ROW_H },
        folder: Rect { x: r.x + 12, y: r.y + 222, w: r.w - 24, h: 20 },
        name: Rect { x: r.x + 12, y: r.y + 252, w: r.w - 24, h: 24 },
        collect: Rect { x: r.x + 12, y: r.y + 302, w: r.w - 24, h: 36 },
        cancel: Rect { x: r.x + 12, y: r.y + r.h - 30, w: 200, h: 22 },
        confirm: Rect { x: r.x + r.w - 12 - cw, y: r.y + r.h - 30, w: cw, h: 22 },
    }
}

/// Lo último de un texto que entra en `w` píxeles.
fn tail(s: &str, w: i32) -> String {
    let max = (w / 8).max(4) as usize;
    let n = s.chars().count();
    if n > max { format!("…{}", s.chars().skip(n + 1 - max).collect::<String>()) } else { s.to_string() }
}

/// Dónde queda el archivo del proyecto para lo que se escribió: un `.teleproj`
/// tal cual; cualquier otra cosa es una carpeta con un `.teleproj` adentro.
pub(crate) fn project_file(typed: &str) -> PathBuf {
    let typed = typed.trim();
    let path = match (typed.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(typed),
    };
    if crate::project::is_project_name(&path) {
        return path;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "telesintesis".into());
    path.join(format!("{name}.{}", crate::project::EXTENSION))
}

impl App {
    /// Guardar: la primera vez pregunta dónde; después guarda directo en el
    /// mismo archivo, con la misma elección sobre copiar los samples.
    pub(crate) fn save_or_ask(&mut self, tempo: f64) {
        if !self.saved {
            return self.open_save();
        }
        let (file, collect) = (self.project.clone(), self.collect);
        self.message = match self.save_to(&file, collect, tempo) {
            Ok(m) => m,
            Err(e) => format!("{}: {e}", t("save.error")),
        };
        self.say();
    }

    /// Guardar como: siempre pregunta dónde.
    pub(crate) fn open_save(&mut self) {
        self.open_dialog = None;
        self.save_dialog = Some(SaveDialog::new(&self.project));
    }

    /// Guarda todo: el composer y cada máquina. Con `collect`, antes copia a
    /// `samples/` (al lado del proyecto) los archivos que están afuera.
    pub(crate) fn save_to(&mut self, file: &Path, collect: bool, tempo: f64) -> Result<String, String> {
        let dir = match file.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut copied = 0;
        if collect {
            for m in self.machines.iter_mut() {
                copied += m.collect_samples(&dir)?;
            }
        }
        self.setup.tempo = tempo;
        self.vst_sync_states();
        project::save(file, &self.setup, &self.instances.iter().map(|i| i.id.clone()).collect::<Vec<_>>(), &self.machines).map_err(|e| e.to_string())?;
        self.project = file.to_path_buf();
        (self.saved, self.collect) = (true, collect);
        crate::recent::note_project(file);
        Ok(if copied > 0 {
            format!("{} {} · {copied} {}", t("save.saved"), file.display(), t("save.copied"))
        } else {
            format!("{} {}", t("save.saved"), file.display())
        })
    }

    pub(crate) fn confirm_save(&mut self, tempo: f64) {
        let Some(d) = self.save_dialog.take() else { return };
        if d.name.trim().is_empty() {
            self.save_dialog = Some(d);
            return;
        }
        // Pisar un archivo que ya existe pide confirmar otra vez.
        let file = d.file();
        if file.exists() && d.overwrite.as_ref() != Some(&file) {
            let mut d = d;
            d.error = t("save.overwrite").to_string();
            d.overwrite = Some(file);
            self.save_dialog = Some(d);
            return;
        }
        self.message = match self.save_to(&file, d.collect, tempo) {
            Ok(m) => m,
            Err(e) => format!("{}: {e}", t("save.error")),
        };
        self.say();
    }

    /// El mensaje también se ve en la pantalla de la máquina.
    fn say(&mut self) {
        self.toast = Some((std::time::Instant::now(), self.message.clone()));
    }

    /// Una tecla con el diálogo abierto.
    pub(crate) fn save_key(&mut self, key: KeyEvent, tempo: f64) {
        let Some(d) = self.save_dialog.as_mut() else { return };
        // Escribiendo el nombre de una carpeta nueva.
        if let Some(name) = d.new_folder.as_mut() {
            match key.code {
                KeyCode::Esc => d.new_folder = None,
                KeyCode::Enter => d.make_folder(),
                KeyCode::Backspace => {
                    name.pop();
                }
                KeyCode::Char(c) if !c.is_control() && c != '/' => name.push(c),
                _ => {}
            }
            return;
        }
        let shift = key.modifiers.contains(ratatui::crossterm::event::KeyModifiers::SHIFT);
        match (d.focus, key.code) {
            (_, KeyCode::Esc) => self.save_dialog = None,
            (_, KeyCode::Tab) if !shift => {
                d.focus = match d.focus {
                    Focus::Name => Focus::Collect,
                    Focus::Collect => Focus::List,
                    Focus::List => Focus::Name,
                }
            }
            (_, KeyCode::Tab | KeyCode::BackTab) => {
                d.focus = match d.focus {
                    Focus::Name => Focus::List,
                    Focus::Collect => Focus::Name,
                    Focus::List => Focus::Collect,
                }
            }
            (Focus::List, KeyCode::Up) => d.set_cursor(d.cursor.saturating_sub(1)),
            (Focus::List, KeyCode::Down) => d.set_cursor(d.cursor + 1),
            (Focus::List, KeyCode::Enter | KeyCode::Right) => d.enter(d.cursor),
            (Focus::List, KeyCode::Left) => d.up(),
            // Borrar sube a la carpeta anterior, salvo que se esté borrando el nombre.
            (Focus::List | Focus::Collect, KeyCode::Backspace) => d.up(),
            (Focus::Name, KeyCode::Backspace) if d.name.is_empty() => d.up(),
            (Focus::List, KeyCode::Char('n' | 'N')) => d.new_folder = Some(String::new()),
            // De los otros campos, las flechas llevan a la lista.
            (_, KeyCode::Up | KeyCode::Down) => d.focus = Focus::List,
            (_, KeyCode::Enter) => self.confirm_save(tempo),
            (Focus::Name, KeyCode::Backspace) => {
                d.name.pop();
            }
            (Focus::Name, KeyCode::Char(c)) if !c.is_control() && c != '/' => d.name.push(c),
            (Focus::Collect, KeyCode::Char(' ')) => d.collect = !d.collect,
            _ => {}
        }
    }

    /// Clic con el diálogo abierto.
    pub(crate) fn save_mouse(&mut self, e: MouseEvent, canvas_size: (i32, i32), tempo: f64) {
        let z = zones(canvas_size.0, canvas_size.1);
        let Some(d) = self.save_dialog.as_mut() else { return };
        let on = |r: Rect| r.contains(e.x, e.y);
        match e.kind {
            MouseKind::Wheel(lines) if on(z.list) => {
                let max = d.entries.len().saturating_sub(ROWS) as i32;
                d.top = (d.top as i32 - if lines > 0.0 { 2 } else { -2 }).clamp(0, max) as usize;
            }
            MouseKind::Down if !on(z.r) => self.save_dialog = None,
            MouseKind::Down if on(z.list) => {
                // Un clic entra a la carpeta (o toma el proyecto que ya existe).
                d.focus = Focus::List;
                d.new_folder = None;
                d.enter(d.top + ((e.y - z.list.y) / ROW_H) as usize);
            }
            MouseKind::Down if on(z.folder) && d.new_folder.is_none() && e.x >= up_x(&z) => {
                d.focus = Focus::List;
                if e.x < up_x(&z) + text_w(t("save.up")) + 16 {
                    d.up();
                }
            }
            MouseKind::Down if on(z.folder) => {
                d.focus = Focus::List;
                if d.new_folder.is_none() {
                    d.new_folder = Some(String::new());
                }
            }
            MouseKind::Down if on(z.name) => {
                d.focus = Focus::Name;
                d.new_folder = None;
            }
            MouseKind::Down if on(z.collect) => {
                d.focus = Focus::Collect;
                d.collect = !d.collect;
            }
            MouseKind::Down if on(z.confirm) => {
                // Con una carpeta a medio escribir, primero se crea.
                if d.new_folder.is_some() { d.make_folder() } else { self.confirm_save(tempo) }
            }
            MouseKind::Down if on(z.cancel) => self.save_dialog = None,
            _ => {}
        }
    }

    /// Clic en la barra de arriba: play / stop, el tempo, abrir, guardar, o la
    /// configuración general.
    pub(crate) fn header_mouse(&mut self, e: MouseEvent, w: i32, tempo: f64) -> bool {
        let (open, save, save_as, config) = header_zones(w);
        match e.kind {
            // El nombre del programa vuelve al composer.
            MouseKind::Down if e.x < 112 => self.view = crate::View::Home,
            MouseKind::Down if open.contains(e.x, e.y) => self.open_open(),
            MouseKind::Down if save.contains(e.x, e.y) => self.save_or_ask(tempo),
            MouseKind::Down if save_as.contains(e.x, e.y) => self.open_save(),
            // El botón de play / stop hace lo mismo que la barra espaciadora.
            MouseKind::Down if crate::tempo::play_zone(self.transport_x(w)).contains(e.x, e.y) => self.toggle_play(),
            MouseKind::Down if crate::midimenu::ext_zone(self.transport_x(w)).contains(e.x, e.y) => self.toggle_sync(),
            MouseKind::Down if crate::tempo::metro_zone(self.transport_x(w)).contains(e.x, e.y) => self.toggle_metronome(),
            MouseKind::Down if crate::tempo::zone(self.transport_x(w)).contains(e.x, e.y) => self.open_tempo(tempo),
            MouseKind::Down if config.contains(e.x, e.y) => self.open_config(),
            _ => return false,
        }
        true
    }

    /// Botones de la barra de arriba (se dibujan sobre ella).
    pub(crate) fn draw_header_buttons(&self, c: &mut Canvas) {
        let (open, save, save_as, config) = header_zones(c.w as i32);
        for (z, label, down) in [(open, "open.button", false), (save, "save.button", false), (save_as, "save.as_button", false), (config, "config.button", self.config_sheet.is_some())] {
            let dy = skin::key(c, Rect { x: z.x, y: z.y - 2, w: z.w, h: z.h + 3 }, down);
            text_c(c, z.x + z.w / 2, z.y - 1 + dy, t(label), if down { tok::ink() } else { tok::label() });
        }
    }

    /// El diálogo de guardar y el último aviso, encima de lo que haya.
    pub(crate) fn draw_overlays(&mut self, c: &mut Canvas) {
        if let Some((when, msg)) = &self.toast {
            if when.elapsed().as_secs() >= 4 {
                self.toast = None;
            } else {
                // En la línea de abajo del todo, sobre la ayuda (arriba tapaba
                // las barras de las máquinas): un visor con el aviso encendido.
                let (w, y) = (c.w as i32, c.h as i32 - 20);
                c.rect(0, y, w, 20, tok::frame());
                skin::screen(c, Rect { x: 4, y: y + 1, w: w - 8, h: 17 });
                let shown: String = msg.chars().take(((w - 24) / 8).max(1) as usize).collect();
                c.text(12, y + 2, &shown, tok::lit());
            }
        }
        if self.view == crate::View::Machine {
            self.draw_machine_midi(c);
        }
        self.draw_tempo(c);
        self.draw_config(c);
        self.draw_open(c);
        self.draw_loading(c);
        let Some(d) = &self.save_dialog else { return };
        let z = zones(c.w as i32, c.h as i32);
        let r = z.r;
        sheet(c, r, t("save.title"));
        // Un visor con la carpeta a la vista arriba y, debajo de una raya, su
        // contenido. Con el foco, lleva el contorno.
        let listing = d.focus == Focus::List && d.new_folder.is_none();
        let glass_r = Rect { x: z.list.x - 2, y: r.y + 27, w: z.list.w + 4, h: z.list.y + z.list.h + 2 - (r.y + 27) };
        skin::screen(c, glass_r);
        if listing {
            focus_ring(c, glass_r);
        }
        text(c, r.x + 18, r.y + 30, &tail(&d.dir.to_string_lossy(), r.w - 40), glass(0.55));
        c.rect(z.list.x, z.list.y - 3, z.list.w, 1, glass(0.18));
        for (row, (i, e)) in d.entries.iter().enumerate().skip(d.top).take(ROWS).enumerate() {
            let y = z.list.y + row as i32 * ROW_H;
            let sel = i == d.cursor && d.focus == Focus::List;
            let ink = skin::row(c, Rect { x: z.list.x, y, w: z.list.w, h: ROW_H - 1 }, sel);
            let label = if e.folder { format!("{}/", e.name) } else { e.name.clone() };
            let label: String = label.chars().take(((z.list.w - 24) / 8).max(4) as usize).collect();
            // Las carpetas, que es por donde se anda, más encendidas.
            text(c, z.list.x + 10, y + 1, &label, if e.folder { ink } else { skin::mix(tok::screen(), ink, 0.6) });
        }
        if d.entries.len() > ROWS {
            let range = format!("{}–{} / {}", d.top + 1, (d.top + ROWS).min(d.entries.len()), d.entries.len());
            text_r(c, r.x + r.w - 12, r.y + 4, &range, tok::label_dim());
        }
        // Carpeta nueva: una tecla, o el campo mientras se escribe el nombre.
        match &d.new_folder {
            Some(name) => {
                skin::screen(c, z.folder);
                focus_ring(c, z.folder);
                let shown = tail(name, z.folder.w - 24 - text_w(t("save.folder_keys")) - 16);
                c.text(z.folder.x + 8, z.folder.y + 2, &shown, tok::lit());
                c.rect(z.folder.x + 8 + text_w(&shown) + 1, z.folder.y + 3, 2, 14, tok::lit());
                text_r(c, z.folder.x + z.folder.w - 8, z.folder.y + 2, t("save.folder_keys"), glass(0.4));
            }
            None => {
                let label = t("save.new_folder");
                let bw = text_w(label) + 16;
                skin::chip_label(c, Rect { x: z.folder.x, y: z.folder.y, w: bw, h: 19 }, label, false, tok::lit());
                // Y al lado, subir a la carpeta anterior.
                let (ux, uw) = (up_x(&z), text_w(t("save.up")) + 16);
                skin::chip_label(c, Rect { x: ux, y: z.folder.y, w: uw, h: 19 }, t("save.up"), false, tok::lit());
                let bw = ux + uw - z.folder.x;
                if !d.error.is_empty() {
                    text(c, z.folder.x + bw + 12, z.folder.y + 1, &tail(&d.error, z.folder.w - bw - 12), tok::alert());
                }
            }
        }
        // Nombre del proyecto, en su visor, y dónde termina.
        let naming = d.focus == Focus::Name && d.new_folder.is_none();
        let field = z.name;
        skin::screen(c, field);
        if naming {
            focus_ring(c, field);
        }
        let shown = tail(&d.name, field.w - 24);
        c.text(field.x + 8, field.y + 4, &shown, tok::lit());
        if naming {
            c.rect(field.x + 8 + text_w(&shown) + 1, field.y + 4, 2, 16, tok::lit());
        }
        text(c, r.x + 12, field.y + 27, &format!("→ {}", tail(&d.file().to_string_lossy(), r.w - 48)), tok::label_dim());
        // Copiar samples: una llave.
        let on = d.focus == Focus::Collect && d.new_folder.is_none();
        let sw = Rect { x: z.collect.x, y: z.collect.y, w: 22, h: 16 };
        skin::switch(c, sw, d.collect, tok::lit());
        if on {
            focus_ring(c, sw);
        }
        text(c, sw.x + 30, sw.y, t("save.collect"), if on { tok::ink() } else { tok::label() });
        text(c, sw.x + 30, sw.y + 18, t("save.collect_hint"), tok::label_dim());
        // Las ayudas (un clic ahí cancela) y la tecla de guardar.
        text(c, z.cancel.x, z.cancel.y + 3, t("save.cancel"), tok::label_dim());
        key_label(c, z.confirm, t("save.confirm"), false, tok::ink());
    }
}

// ---------- piezas que comparten las hojas y los menús ----------

/// Una hoja que se abre encima (un diálogo, un menú): el marco con su
/// borde, el título arriba y, adentro, la cara.
pub(crate) fn sheet(c: &mut Canvas, r: Rect, title: &str) {
    skin::sheet(c, r);
    skin::panel(c, Rect { x: r.x + 3, y: r.y + 23, w: r.w - 6, h: r.h - 26 });
    skin::spaced(c, r.x + 12, r.y + 4, title, 1, tok::ink());
}

/// Una tecla con su leyenda centrada. Trabada (`on`) queda apretada y la
/// leyenda toma el color `lit`; si no, va en el color de las leyendas (o en `lit`, si es tinta:
/// la tecla que confirma).
pub(crate) fn key_label(c: &mut Canvas, r: Rect, label: &str, on: bool, lit: u32) {
    let dy = skin::key(c, r, on);
    text_c(c, r.cx(), r.y + (r.h - 16) / 2 - 1 + dy, label, if on || lit == tok::ink() { lit } else { tok::label() });
}

/// El contorno del foco, pegado a una pieza chica (una tecla, un visor).
pub(crate) fn focus_ring(c: &mut Canvas, r: Rect) {
    skin::round_frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 3, tok::focus());
}

/// Un tono del visor: su color, más o menos encendido.
pub(crate) fn glass(alpha: f32) -> u32 {
    skin::glass(alpha)
}

/// Un visor chico, del ancho de lo que muestra, con el valor encendido de
/// `color`. Devuelve su ancho.
pub(crate) fn readout(c: &mut Canvas, x: i32, y: i32, value: &str, color: u32) -> i32 {
    let w = text_w(value) + 12;
    skin::screen(c, Rect { x, y, w, h: 18 });
    c.text(x + 6, y + 1, value, color);
    w
}

/// La marca de una opción de una lista sobre el visor: una luz verde si
/// está elegida. `many`: se marcan de a varias (casilla en vez de redondel).
pub(crate) fn mark(c: &mut Canvas, x: i32, y: i32, chosen: bool, many: bool) {
    let glyph = match (many, chosen) {
        (true, true) => "■",
        (true, false) => "□",
        (false, true) => "●",
        (false, false) => "○",
    };
    if chosen {
        c.text(x, y, glyph, tok::go());
    } else {
        text(c, x, y, glyph, glass(0.35));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_path_becomes_a_project_file() {
        assert_eq!(project_file("song.teleproj"), PathBuf::from("song.teleproj"));
        assert_eq!(project_file("sets/live"), PathBuf::from("sets/live/live.teleproj"));
        assert_eq!(project_file(" sets/live/ "), PathBuf::from("sets/live/live.teleproj"));
        if let Some(home) = std::env::var_os("HOME") {
            assert_eq!(project_file("~/x/y.teleproj"), PathBuf::from(home).join("x/y.teleproj"));
        }
    }

    #[test]
    fn the_save_dialog_browses_folders_and_creates_them() {
        let root = std::env::temp_dir().join(format!("tele-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("sets")).unwrap();
        std::fs::write(root.join("old.teleproj"), "[composer]\n").unwrap();
        std::fs::write(root.join("notes.txt"), "x").unwrap();
        let root = root.canonicalize().unwrap();
        let mut d = SaveDialog::new(&root.join("old.teleproj"));
        let names: Vec<&str> = d.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["..", "sets", "old.teleproj"]);
        assert_eq!((d.name.as_str(), d.file()), ("old.teleproj", root.join("old.teleproj")));
        // Entrar a una carpeta y crear otra adentro: se queda en la nueva.
        d.enter(1);
        assert_eq!(d.dir, root.join("sets"));
        d.new_folder = Some("live".into());
        d.make_folder();
        assert_eq!(d.dir, root.join("sets/live"));
        assert!(d.dir.is_dir());
        // Subir muestra la carpeta desde arriba.
        d.up();
        assert_eq!((d.dir.clone(), d.cursor, d.top), (root.join("sets"), 0, 0));
        d.enter(1);
        // Un nombre sin extensión es una carpeta con su .teleproj adentro.
        d.name = "noche".into();
        assert_eq!(d.file(), root.join("sets/live/noche/noche.teleproj"));
        d.name = "noche.teleproj".into();
        assert_eq!(d.file(), root.join("sets/live/noche.teleproj"));
        // La fila `..` sube, y la lista queda desde arriba.
        d.enter(0);
        assert_eq!((d.dir.clone(), d.cursor, d.top), (root.join("sets"), 0, 0));
        // Elegir un proyecto que ya existe toma su nombre.
        d.enter(0);
        d.enter(2);
        assert_eq!(d.name, "old.teleproj");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn header_buttons_do_not_overlap() {
        let (open, save, save_as, config) = header_zones(1200);
        assert!(open.x + open.w <= save.x && save.x + save.w <= save_as.x && save_as.x + save_as.w <= config.x && config.x + config.w <= 1200 - 8);
    }
}
