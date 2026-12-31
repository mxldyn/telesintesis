//! Navegador de samples dentro de la ventana: lugares, archivos y una
//! escucha previa que sale por la salida CUE del mixer.

use crate::gui::{play_ink, View, panel};
use crate::model::*;
use crate::slices;
use crate::ui::{TeletrackUi, track_label};
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tele_dsp::Sample;
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{Rect, text, text_c, text_r};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::i18n::t;

/// Archivos más grandes no se cargan sólo para mostrarlos.
const PREVIEW_MAX: u64 = 200 << 20;
const ROW: i32 = 20;

#[derive(Clone, Debug)]
struct Entry {
    name: String,
    path: PathBuf,
    dir: bool,
    size: u64,
    /// Slot del pool, cuando la lista es el pool del proyecto.
    slot: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum BHit {
    Place(usize),
    File(usize),
    Listen,
}

/// Sample (por su dirección), ancho y picos por columna.
type WavePeaks = (usize, usize, Vec<(f32, f32)>);

struct Preview {
    path: PathBuf,
    sample: Arc<Sample>,
    slices: usize,
}

#[derive(Default)]
pub struct Browser {
    /// Lugares: nombre y carpeta (`None` = el pool del proyecto).
    places: Vec<(String, Option<PathBuf>)>,
    place: usize,
    in_places: bool,
    /// Carpeta a la vista (`None` = el pool).
    dir: Option<PathBuf>,
    /// Lo que hay en la carpeta, y lo que se ve de eso: lo que deja pasar
    /// la búsqueda.
    all: Vec<Entry>,
    entries: Vec<Entry>,
    /// Lo que se escribió para buscar.
    search: String,
    cursor: usize,
    scroll: usize,
    rows: usize,
    preview: Option<Preview>,
    failed: Option<(PathBuf, String)>,
    /// Cuándo se movió el cursor: la vista previa espera a que se quede quieto.
    moved: Option<Instant>,
    wave: Option<WavePeaks>,
    hits: Vec<(Rect, BHit)>,
    last_click: Option<(Instant, usize)>,
    /// Último clic en la onda (para el doble clic) y desde dónde se escucha.
    wave_click: Option<Instant>,
    from: f32,
    last_dir: Option<PathBuf>,
}

/// Lo que se lee en el visor, apagado.
fn lit_dim() -> u32 {
    tok::lit_dim()
}

/// Un renglón de una lista sobre el visor. El del cursor lleva su fondo
/// de color; más tenue si el foco está en la otra lista. Devuelve el color del
/// texto.
fn list_row(c: &mut Canvas, r: Rect, on: bool, focus: bool) -> u32 {
    let bar = Rect { x: r.x + 1, y: r.y, w: r.w - 2, h: r.h };
    if on && !focus {
        c.rect(bar.x, bar.y, bar.w, bar.h, skin::mix(tok::screen(), skin::cur(), 0.5));
    }
    skin::row(c, bar, on && focus)
}

fn size_text(bytes: u64) -> String {
    if bytes >= 1 << 20 { format!("{:.1} MB", bytes as f64 / (1u64 << 20) as f64) } else { format!("{} kB", bytes.div_ceil(1024)) }
}

/// Carpetas y archivos de audio (.wav, .aif) de una carpeta, ordenados.
fn list(dir: &Path) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for e in std::fs::read_dir(dir)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = std::fs::metadata(e.path()) else { continue };
        let wav = Sample::is_audio(Path::new(&name));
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
fn matches(name: &str, search: &str) -> bool {
    let name = name.to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| name.contains(word))
}

impl TeletrackUi {
    fn project_dir(&self) -> PathBuf {
        self.base_dir.clone().or_else(|| std::env::current_dir().ok()).unwrap_or_else(|| PathBuf::from("."))
    }

    pub(crate) fn open_browser(&mut self) {
        if is_midi(self.track) {
            self.message = t("tt.audio_only").into();
            return;
        }
        let project = self.project_dir();
        let mut places = vec![(t("tt.br.project").to_string(), Some(project.clone())), (t("tt.br.pool").to_string(), None)];
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            for (name, sub) in [("HOME", ""), ("MUSIC", "Music"), ("DESKTOP", "Desktop"), ("DOWNLOADS", "Downloads")] {
                let dir = if sub.is_empty() { home.clone() } else { home.join(sub) };
                if dir.is_dir() {
                    places.push((name.to_string(), Some(dir)));
                }
            }
        }
        if Path::new("/Volumes").is_dir() {
            places.push(("VOLUMES".to_string(), Some(PathBuf::from("/Volumes"))));
        }
        let b = &mut self.gui.browser;
        b.places = places;
        b.in_places = false;
        let dir = b.last_dir.clone().filter(|d| d.is_dir()).unwrap_or(project);
        self.gui.view = View::Browser;
        self.browse(Some(dir));
    }

    fn close_browser(&mut self) {
        self.release_audition();
        self.gui.browser.preview = None;
        self.gui.view = View::Main;
    }

    /// Muestra una carpeta (o el pool del proyecto).
    fn browse(&mut self, dir: Option<PathBuf>) {
        let from = self.gui.browser.dir.clone();
        let entries = match &dir {
            Some(d) => match list(d) {
                Ok(e) => e,
                Err(e) => {
                    self.message = format!("{}: {e}", d.display());
                    return;
                }
            },
            None => self
                .pool
                .iter()
                .enumerate()
                .map(|(slot, e)| Entry {
                    name: format!("{:02} {}", slot + 1, e.sample.name),
                    path: PathBuf::from(&e.source),
                    dir: false,
                    size: 0,
                    slot: Some(slot),
                })
                .collect(),
        };
        let b = &mut self.gui.browser;
        // Al subir, el cursor queda sobre la carpeta de la que se viene.
        b.cursor = from.and_then(|f| entries.iter().position(|e| e.path == f && e.name != "..")).unwrap_or(0);
        b.scroll = 0;
        // Otra carpeta: la búsqueda empieza de nuevo.
        b.search.clear();
        b.all = entries.clone();
        b.entries = entries;
        b.place = b.places.iter().position(|p| p.1 == dir).unwrap_or(b.place);
        if dir.is_some() {
            b.last_dir = dir.clone();
        }
        b.dir = dir;
        self.browser_moved();
    }

    /// Cambia lo que se busca: la lista queda con los nombres que lo tienen
    /// y el cursor sigue en el mismo archivo si todavía está; si no, va al
    /// primero.
    fn browser_search(&mut self, search: String) {
        let b = &mut self.gui.browser;
        let at = b.entries.get(b.cursor).map(|e| e.path.clone());
        // Buscando, «..» no cuenta: no es un nombre.
        b.entries = b.all.iter().filter(|e| search.trim().is_empty() || (e.name != ".." && matches(&e.name, &search))).cloned().collect();
        b.cursor = at.and_then(|p| b.entries.iter().position(|e| e.path == p)).unwrap_or(0);
        b.scroll = 0;
        b.search = search;
        b.in_places = false;
        self.browser_moved();
    }

    fn browser_moved(&mut self) {
        self.gui.browser.moved = Some(Instant::now());
        if self.shared.auditioning.load(Ordering::Relaxed) {
            self.release_audition();
        }
    }

    fn browser_move(&mut self, delta: i32) {
        let b = &mut self.gui.browser;
        if b.in_places {
            b.place = (b.place as i32 + delta).clamp(0, b.places.len() as i32 - 1) as usize;
        } else if !b.entries.is_empty() {
            b.cursor = (b.cursor as i32 + delta).clamp(0, b.entries.len() as i32 - 1) as usize;
            self.browser_moved();
        }
    }

    /// Enter: entra a la carpeta, o carga el archivo en la pista elegida.
    fn browser_enter(&mut self) {
        if self.gui.browser.in_places {
            let dir = self.gui.browser.places[self.gui.browser.place].1.clone();
            self.gui.browser.in_places = false;
            return self.browse(dir);
        }
        let Some(e) = self.gui.browser.entries.get(self.gui.browser.cursor).cloned() else { return };
        if e.dir {
            return self.browse(Some(e.path));
        }
        let track = self.track;
        match e.slot {
            Some(slot) => {
                self.assign(track, slot);
                self.message = format!("{} → {}", e.name, track_label(track));
            }
            None => self.load_into(&e.path, track),
        }
        self.close_browser();
    }

    fn browser_parent(&mut self) {
        if let Some(parent) = self.gui.browser.dir.as_ref().and_then(|d| d.parent()).map(Path::to_path_buf) {
            self.browse(Some(parent));
        }
    }

    /// Escucha (o corta) el archivo bajo el cursor.
    fn browser_listen(&mut self) {
        if self.shared.auditioning.load(Ordering::Relaxed) {
            return self.release_audition();
        }
        self.browser_load_preview(true);
        if let Some(p) = &self.gui.browser.preview {
            let sample = Arc::clone(&p.sample);
            self.gui.browser.from = 0.0;
            self.audition(Some(sample));
        }
    }

    /// Carga el archivo bajo el cursor para mostrarlo. Sin `now`, espera a
    /// que el cursor se quede quieto.
    fn browser_load_preview(&mut self, now: bool) {
        let b = &self.gui.browser;
        let Some(e) = b.entries.get(b.cursor).filter(|e| !e.dir && !b.in_places).cloned() else {
            self.gui.browser.preview = None;
            return;
        };
        if b.preview.as_ref().is_some_and(|p| p.path == e.path) || b.failed.as_ref().is_some_and(|f| f.0 == e.path) {
            return;
        }
        if !now && b.moved.is_some_and(|m| m.elapsed() < Duration::from_millis(120)) {
            return;
        }
        let loaded = match e.slot {
            Some(slot) => Ok((Arc::clone(&self.pool[slot].sample), self.pool[slot].slices.len())),
            None if e.size > PREVIEW_MAX => Err(t("tt.br.too_big").to_string()),
            None => Sample::load(&e.path).map(|s| (Arc::new(s), slices::load_sidecar(&e.path).len())).map_err(|err| err.to_string()),
        };
        let b = &mut self.gui.browser;
        match loaded {
            Ok((sample, slices)) => {
                b.preview = Some(Preview { path: e.path, sample, slices });
                b.failed = None;
            }
            Err(err) => {
                b.preview = None;
                b.failed = Some((e.path, err));
            }
        }
    }

    pub(crate) fn browser_key(&mut self, key: KeyEvent) -> bool {
        let page = self.gui.browser.rows.max(2) as i32 - 1;
        let searching = !self.gui.browser.search.is_empty();
        match key.code {
            // Esc primero borra la búsqueda; ⌫ le saca una letra.
            KeyCode::Esc if searching => self.browser_search(String::new()),
            KeyCode::Backspace if searching => {
                let mut search = self.gui.browser.search.clone();
                search.pop();
                self.browser_search(search);
            }
            // Escribir busca. El espacio sólo es parte de la búsqueda si ya
            // se empezó a escribir: suelto, escucha.
            KeyCode::Char(ch) if !ch.is_control() && (ch != ' ' || (searching && !self.gui.browser.search.ends_with(' '))) && self.gui.browser.search.chars().count() < 40 => {
                let mut search = self.gui.browser.search.clone();
                search.push(ch);
                self.browser_search(search);
            }
            KeyCode::Esc => self.close_browser(),
            KeyCode::Up => self.browser_move(-1),
            KeyCode::Down => self.browser_move(1),
            KeyCode::PageUp => self.browser_move(-page),
            KeyCode::PageDown => self.browser_move(page),
            KeyCode::Home => self.browser_move(-100_000),
            KeyCode::End => self.browser_move(100_000),
            KeyCode::Tab | KeyCode::BackTab => self.gui.browser.in_places = !self.gui.browser.in_places,
            KeyCode::Left | KeyCode::Backspace => {
                if self.gui.browser.in_places || self.gui.browser.dir.is_none() {
                    self.gui.browser.in_places = true;
                } else {
                    self.browser_parent();
                }
            }
            KeyCode::Right => {
                let b = &self.gui.browser;
                if b.in_places || b.entries.get(b.cursor).is_some_and(|e| e.dir) {
                    self.browser_enter();
                }
            }
            KeyCode::Enter => self.browser_enter(),
            KeyCode::Char(' ') => self.browser_listen(),
            _ => {}
        }
        true
    }

    pub(crate) fn browser_mouse(&mut self, e: MouseEvent) {
        let hit = self.gui.browser.hits.iter().rev().find(|(r, _)| r.contains(e.x, e.y)).map(|&(_, h)| h);
        if self.gui_title_hit(e) {
            return;
        }
        match (e.kind, hit) {
            (MouseKind::Down, Some(BHit::Place(i))) => {
                self.gui.browser.place = i;
                self.gui.browser.in_places = true;
                self.browser_enter();
            }
            (MouseKind::Down, Some(BHit::File(i))) => {
                let now = Instant::now();
                let b = &mut self.gui.browser;
                let again = b.last_click.is_some_and(|(when, last)| last == i && now.duration_since(when) < Duration::from_millis(500));
                b.in_places = false;
                b.last_click = Some((now, i));
                if again {
                    b.last_click = None;
                    self.browser_enter();
                } else if b.cursor != i {
                    b.cursor = i;
                    self.browser_moved();
                }
            }
            (MouseKind::Down, Some(BHit::Listen)) => {
                // Un clic en la onda escucha desde ahí; dos seguidos cargan el
                // sample, como enter.
                let now = Instant::now();
                let b = &mut self.gui.browser;
                let again = b.wave_click.is_some_and(|when| now.duration_since(when) < Duration::from_millis(500));
                b.wave_click = (!again).then_some(now);
                if again {
                    return self.browser_enter();
                }
                let Some(&(wave, _)) = b.hits.iter().rev().find(|(_, h)| *h == BHit::Listen) else { return };
                let from = ((e.x - wave.x - 1) as f32 / (wave.w - 2).max(1) as f32).clamp(0.0, 1.0);
                self.browser_load_preview(true);
                if let Some(p) = &self.gui.browser.preview {
                    let sample = Arc::clone(&p.sample);
                    self.gui.browser.from = from;
                    self.audition_from(Some(sample), from);
                }
            }
            (MouseKind::Wheel(lines), _) => {
                self.gui.browser.in_places = false;
                self.browser_move(if lines > 0.0 { -3 } else { 3 });
            }
            _ => {}
        }
    }

    pub(crate) fn draw_browser(&mut self, c: &mut Canvas, top: i32) {
        let (w, h) = (c.w as i32, c.h as i32);
        self.browser_load_preview(false);
        self.gui.browser.hits.clear();
        let body_h = h - 30 - (top + 10);
        let places = Rect { x: 16, y: top + 10, w: 190, h: body_h };
        let side_w = 380;
        let files = Rect { x: places.x + places.w + 10, y: top + 10, w: w - 32 - places.w - side_w - 20, h: body_h };
        let side = Rect { x: w - 16 - side_w, y: top + 10, w: side_w, h: body_h };
        let in_places = self.gui.browser.in_places;

        // Las dos listas van sobre un visor, dentro de su cara.
        panel(c, places, t("tt.br.places"), in_places);
        skin::screen(c, Rect { x: places.x + 4, y: places.y + 24, w: places.w - 8, h: places.h - 28 });
        for (i, (name, _)) in self.gui.browser.places.iter().enumerate() {
            let r = Rect { x: places.x + 4, y: places.y + 26 + i as i32 * ROW, w: places.w - 8, h: ROW };
            let on = i == self.gui.browser.place;
            let ink = list_row(c, r, on, in_places);
            // Los lugares son leyendas, no nombres de carpetas.
            text(c, r.x + 8, r.y + 2, &name.to_lowercase(), if on { tok::lit() } else { ink });
            self.gui.browser.hits.push((r, BHit::Place(i)));
        }

        let title = match &self.gui.browser.dir {
            Some(d) => {
                // Una ruta larga se corta por la izquierda.
                let full = d.to_string_lossy();
                let max = ((files.w - 24) / 8).max(8) as usize;
                let n = full.chars().count();
                if n > max { format!("…{}", full.chars().skip(n + 1 - max).collect::<String>()) } else { full.into_owned() }
            }
            None => t("tt.br.pool").to_string(),
        };
        // El título se escribe acá: es una ruta, con sus mayúsculas.
        panel(c, files, "", !in_places);
        text(c, files.x + 8, files.y + 3, &title, tok::label());
        c.rect(files.x + 4, files.y + 20, files.w - 8, 1, skin::rule());
        // La búsqueda: lo que se escribe, con su cursor.
        let search = Rect { x: files.x + 4, y: files.y + 24, w: files.w - 8, h: ROW + 2 };
        skin::screen(c, search);
        let label = t("tt.br.search");
        text(c, search.x + 8, search.y + 3, label, lit_dim());
        let sx = search.x + 16 + label.chars().count() as i32 * 8;
        let b = &self.gui.browser;
        if b.search.is_empty() {
            text(c, sx, search.y + 3, t("tt.br.search_hint"), skin::mix(tok::screen(), lit_dim(), 0.6));
        } else {
            c.text(sx, search.y + 3, &b.search, tok::lit());
            c.rect(sx + b.search.chars().count() as i32 * 8 + 1, search.y + 4, 7, 14, tok::lit());
            let found = t("tt.br.found").replace("{n}", &b.entries.len().to_string()).replace("{of}", &b.all.iter().filter(|e| e.name != "..").count().to_string());
            text_r(c, search.x + search.w - 8, search.y + 3, &found, lit_dim());
        }
        let list_top = search.y + search.h + 4;
        skin::screen(c, Rect { x: files.x + 4, y: list_top, w: files.w - 8, h: files.y + files.h - 4 - list_top });
        let rows = ((files.y + files.h - 6 - list_top) / ROW).max(1) as usize;
        let b = &mut self.gui.browser;
        b.rows = rows;
        b.cursor = b.cursor.min(b.entries.len().saturating_sub(1));
        if b.cursor < b.scroll {
            b.scroll = b.cursor;
        } else if b.cursor >= b.scroll + rows {
            b.scroll = b.cursor + 1 - rows;
        }
        let chars = ((files.w - 110) / 8).max(4) as usize;
        for (row, i) in (b.scroll..b.entries.len().min(b.scroll + rows)).enumerate() {
            let e = &b.entries[i];
            let r = Rect { x: files.x + 4, y: list_top + 2 + row as i32 * ROW, w: files.w - 8, h: ROW };
            let on = i == b.cursor;
            let ink = list_row(c, r, on, !in_places);
            let name: String = e.name.chars().take(chars).collect();
            if e.dir {
                // Las carpetas, más tenues que los archivos.
                text(c, r.x + 8, r.y + 2, &format!("{name}/"), if on { tok::lit() } else { skin::glass(0.5) });
            } else {
                text(c, r.x + 8, r.y + 2, &name, if on { tok::lit() } else { ink });
                if e.slot.is_none() {
                    text_r(c, r.x + r.w - 8, r.y + 2, &size_text(e.size), lit_dim());
                }
            }
            b.hits.push((r, BHit::File(i)));
        }
        if b.entries.is_empty() {
            text(c, files.x + 16, list_top + 6, t(if b.search.is_empty() { "tt.br.empty" } else { "tt.br.no_match" }), lit_dim());
        }

        // Vista previa: los datos del sample en un visor y la onda en otro.
        panel(c, side, t("tt.br.preview"), false);
        let playing = self.shared.auditioning.load(Ordering::Relaxed);
        skin::screen(c, Rect { x: side.x + 10, y: side.y + 26, w: side.w - 20, h: 64 });
        let wave = Rect { x: side.x + 10, y: side.y + 96, w: side.w - 20, h: 120 };
        skin::screen(c, wave);
        let b = &mut self.gui.browser;
        let chars = ((side.w - 32) / 8) as usize;
        if let Some(p) = &b.preview {
            let s = &p.sample;
            c.text(side.x + 16, side.y + 29, &s.name.chars().take(chars).collect::<String>(), tok::lit());
            let info = format!("{:.2} s · {:.1} kHz", s.len() as f32 / s.sample_rate.max(1.0), s.sample_rate / 1000.0);
            text(c, side.x + 16, side.y + 49, &info, skin::glass(0.7));
            if p.slices > 0 {
                text(c, side.x + 16, side.y + 69, &format!("{} slices", p.slices), lit_dim());
            }
            let key = (Arc::as_ptr(s) as usize, (wave.w - 2) as usize);
            if b.wave.as_ref().is_none_or(|w| (w.0, w.1) != key) {
                b.wave = Some((key.0, key.1, s.peaks(0, s.len(), key.1)));
            }
            let mid = wave.y + wave.h / 2;
            if let Some((_, _, cols)) = &b.wave {
                for (i, &(lo, hi)) in cols.iter().enumerate() {
                    let half = (wave.h / 2 - 4) as f32;
                    let (ya, yb) = (mid - (hi * half) as i32, mid - (lo * half) as i32);
                    // Mientras se escucha, la onda a pleno; si no, algo más tenue.
                    c.rect(wave.x + 1 + i as i32, ya, 1, (yb - ya).max(1), if playing { tok::lit() } else { skin::glass(0.75) });
                }
            }
            if playing {
                // Desde dónde se está escuchando.
                c.rect(wave.x + 1 + (b.from * (wave.w - 3) as f32) as i32, wave.y + 1, 1, wave.h - 2, tok::ink());
            }
            b.hits.push((wave, BHit::Listen));
        } else if let Some((_, err)) = &b.failed {
            text(c, side.x + 16, side.y + 29, &err.chars().take(chars).collect::<String>(), tok::alert());
        } else {
            text(c, side.x + 16, side.y + 29, "—", lit_dim());
            text_c(c, wave.x + wave.w / 2, wave.y + wave.h / 2 - 8, "—", lit_dim());
        }
        // Las ayudas; una luz verde mientras se escucha.
        let y = wave.y + wave.h + 12;
        skin::led(c, Rect { x: side.x + 12, y: y + 6, w: 5, h: 5 }, playing.then_some(play_ink()));
        text(c, side.x + 24, y, t("tt.br.listen"), if playing { tok::ink() } else { tok::label() });
        text(c, side.x + 24, y + 22, &format!("{} {}", t("tt.br.load_into"), track_label(self.track)).to_lowercase(), tok::label());
        text(c, side.x + 24, y + 44, t("tt.br.sidecar"), tok::label_dim());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::tests::{key, ui, wav};

    #[test]
    fn browsing_lists_folders_and_wavs_and_enter_loads_the_file() {
        let file = wav("browse-me.wav", 2_000);
        let dir = file.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        let mut ui = ui();
        ui.base_dir = Some(dir.clone());
        ui.select_track(3);
        key(&mut ui, KeyCode::Char('l'));
        assert_eq!(ui.gui.view, View::Browser);
        let names: Vec<String> = ui.gui.browser.entries.iter().map(|e| e.name.clone()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(&names[..2], ["..", "sub"], "primero las carpetas");
        assert!(names.contains(&"browse-me.wav") && !names.contains(&"notes.txt"));
        // Entrar a la subcarpeta y volver deja el cursor sobre ella.
        ui.gui.browser.cursor = 1;
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.gui.browser.dir.as_deref(), Some(dir.join("sub").as_path()));
        key(&mut ui, KeyCode::Left);
        assert_eq!(ui.gui.browser.cursor, 1);
        // La vista previa carga el archivo; enter lo pone en la pista elegida.
        // (La lista se releyó al volver y otros tests escriben en esta carpeta.)
        ui.gui.browser.cursor = ui.gui.browser.entries.iter().position(|e| e.name == "browse-me.wav").unwrap();
        ui.browser_load_preview(true);
        assert_eq!(ui.gui.browser.preview.as_ref().unwrap().sample.len(), 2_000);
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.gui.view, View::Main);
        assert_eq!(ui.track_sample(3).unwrap().len(), 2_000);
        // El pool del proyecto también se puede recorrer.
        ui.select_track(4);
        key(&mut ui, KeyCode::Char('l'));
        ui.browse(None);
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.track_slot(4), ui.track_slot(3));
    }

    #[test]
    fn clicking_the_preview_wave_listens_from_there_and_double_click_loads() {
        let file = wav("click-me.wav", 3_000);
        let mut ui = ui();
        ui.base_dir = Some(file.parent().unwrap().to_path_buf());
        ui.select_track(2);
        key(&mut ui, KeyCode::Char('l'));
        ui.gui.browser.cursor = ui.gui.browser.entries.iter().position(|e| e.name == "click-me.wav").unwrap();
        ui.browser_load_preview(true);
        let mut c = Canvas::new(1200, 800);
        ui.draw_browser(&mut c, 0);
        let wave = ui.gui.browser.hits.iter().find(|(_, h)| *h == BHit::Listen).unwrap().0;
        let (x, y) = (wave.x + wave.w * 3 / 4, wave.y + 10);
        ui.browser_mouse(MouseEvent { x, y, kind: MouseKind::Down, command: false, shift: false, alt: false });
        assert!((ui.gui.browser.from - 0.75).abs() < 0.01, "{}", ui.gui.browser.from);
        assert_eq!(ui.gui.view, View::Browser);
        assert!(ui.track_sample(2).is_none());
        // El segundo clic seguido lo carga en la pista, como enter.
        ui.browser_mouse(MouseEvent { x, y, kind: MouseKind::Down, command: false, shift: false, alt: false });
        assert_eq!(ui.gui.view, View::Main);
        assert_eq!(ui.track_sample(2).unwrap().len(), 3_000);
    }

    #[test]
    fn typing_filters_the_list_and_backspace_and_esc_take_it_back() {
        let file = wav("zz-search-kick.wav", 1_000);
        wav("zz-search-snare.wav", 1_000);
        let dir = file.parent().unwrap().to_path_buf();
        let mut ui = ui();
        ui.base_dir = Some(dir.clone());
        key(&mut ui, KeyCode::Char('l'));
        let all = ui.gui.browser.entries.len();
        let shown = |ui: &TeletrackUi| ui.gui.browser.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        let write = |ui: &mut TeletrackUi, s: &str| s.chars().for_each(|ch| key(ui, KeyCode::Char(ch)));
        // Las palabras, en cualquier orden y sin mirar mayúsculas; «..» se va.
        write(&mut ui, "KICK zz");
        assert_eq!(shown(&ui), ["zz-search-kick.wav"]);
        assert_eq!(ui.gui.browser.search.to_lowercase(), "kick zz");
        let mut c = Canvas::new(1200, 800);
        ui.draw_browser(&mut c, 0);
        // ⌫ saca letras: con «kick » sigue el único que lo tiene.
        for _ in 0..2 {
            key(&mut ui, KeyCode::Backspace);
        }
        assert_eq!((ui.gui.browser.search.to_lowercase().as_str(), shown(&ui).len()), ("kick ", 1));
        // Lo que no está en ningún nombre deja la lista vacía.
        write(&mut ui, "qqqq");
        assert!(shown(&ui).is_empty());
        ui.draw_browser(&mut c, 0);
        // Esc borra la búsqueda sin cerrar; otro esc cierra.
        key(&mut ui, KeyCode::Esc);
        assert_eq!((ui.gui.view, ui.gui.browser.search.as_str(), shown(&ui).len()), (View::Browser, "", all));
        // Enter carga el que quedó bajo el cursor; al volver a abrir no hay búsqueda.
        write(&mut ui, "snare");
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.gui.view, View::Main);
        assert_eq!(ui.track_sample(0).unwrap().len(), 1_000);
        key(&mut ui, KeyCode::Char('l'));
        assert!(ui.gui.browser.search.is_empty() && shown(&ui).len() >= all);
        // Sin búsqueda, ⌫ sigue subiendo de carpeta y el espacio escucha.
        key(&mut ui, KeyCode::Char(' '));
        assert!(ui.gui.browser.search.is_empty());
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.gui.browser.dir.as_deref(), dir.parent());
    }

    #[test]
    fn midi_tracks_do_not_open_the_browser() {
        let mut ui = ui();
        ui.select_track(TRACKS);
        key(&mut ui, KeyCode::Char('l'));
        assert_eq!(ui.gui.view, View::Main);
    }
}
