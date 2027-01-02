//! La pantalla para traer lo de un Digitone: a la izquierda los archivos; a
//! la derecha, lo que hay en el que se abrió. Nada entra solo: los patterns
//! y los sonidos se traen cada uno con su botón.

use crate::digitone::{self, Import};
use crate::gui::{Ask, Hit, View};
use crate::model::*;
use crate::presets;
use crate::ui::TelefemmeUi;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::{Path, PathBuf};
use tele_gfx::Canvas;
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{Rect, text_r, text_w};
use tele_ui::i18n::t;

const ROW: i32 = 20;
/// Un archivo más grande que esto no es de un Digitone.
const MAX_FILE: u64 = 64 << 20;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum DnHit {
    Row(usize),
    Patterns,
    Sounds,
    /// Poner uno en la pista elegida.
    Sound(usize),
}

struct Entry {
    name: String,
    path: PathBuf,
    folder: bool,
}

#[derive(Default)]
pub(crate) struct DnView {
    dir: PathBuf,
    entries: Vec<Entry>,
    cursor: usize,
    scroll: usize,
    rows: usize,
    /// El archivo abierto y lo que trae.
    open: Option<(String, Import)>,
    /// Primer renglón de sonidos a la vista.
    sounds_at: usize,
    report: Vec<String>,
    /// La vista desde la que se entró, a la que se vuelve.
    back: View,
}

fn is_ours(path: &Path) -> bool {
    path.extension().is_some_and(|e| digitone::EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn entries(dir: &Path) -> Vec<Entry> {
    let mut out: Vec<Entry> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| Entry { name: e.file_name().to_string_lossy().into_owned(), folder: e.path().is_dir(), path: e.path() })
        .filter(|e| !e.name.starts_with('.') && (e.folder || is_ours(&e.path)))
        .collect();
    // Los archivos primero: son lo que se busca.
    out.sort_by_key(|e| (e.folder, e.name.to_lowercase()));
    if let Some(parent) = dir.parent() {
        out.insert(0, Entry { name: "..".into(), path: parent.into(), folder: true });
    }
    out
}

/// Corta un texto en renglones de `max` letras, entre palabras.
fn wrap(s: &str, max: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in s.split(' ') {
        let line = out.last().map_or(0, |l| l.chars().count());
        if line > 0 && line + 1 + word.chars().count() > max {
            out.push(String::new());
        }
        if let Some(l) = out.last_mut() {
            if !l.is_empty() {
                l.push(' ');
            }
            l.push_str(word);
        }
    }
    out
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.into() } else { s.chars().take(max.saturating_sub(1)).chain(['…']).collect() }
}

impl TelefemmeUi {
    pub(crate) fn open_import(&mut self) {
        let dir = Some(self.gui.dn.dir.clone()).filter(|d| d.is_dir()).or_else(|| std::env::var_os("HOME").map(PathBuf::from)).unwrap_or_else(|| "/".into());
        if self.gui.view != View::Import {
            self.gui.dn.back = self.gui.view;
        }
        self.gui.view = View::Import;
        self.dn_browse(dir);
    }

    fn dn_browse(&mut self, dir: PathBuf) {
        let v = &mut self.gui.dn;
        let from = std::mem::replace(&mut v.dir, dir);
        v.entries = entries(&v.dir);
        // Al volver, el cursor queda en la carpeta de la que se sale.
        v.cursor = v.entries.iter().position(|e| e.path == from).unwrap_or(0);
        v.scroll = 0;
    }

    /// Un archivo soltado en la ventana: se abre y se muestra.
    pub(crate) fn dn_drop(&mut self, path: &Path) {
        if path.is_dir() || !is_ours(path) {
            self.message = t("tf.dn.not_one").into();
            return;
        }
        self.gui.dn.dir = path.parent().unwrap_or(Path::new("/")).into();
        self.open_import();
        let v = &mut self.gui.dn;
        v.cursor = v.entries.iter().position(|e| e.path == path).unwrap_or(0);
        self.dn_read(path);
    }

    fn dn_read(&mut self, path: &Path) {
        let read = || -> Result<Import, String> {
            let fail = |e: std::io::Error| format!("{}: {e}", path.display());
            if std::fs::metadata(path).map_err(fail)?.len() > MAX_FILE {
                return Err(t("tf.dn.not_one").into());
            }
            digitone::read(&std::fs::read(path).map_err(fail)?).map_err(|e| t(e).into())
        };
        let got = read();
        // Una pregunta pendiente era sobre el archivo anterior.
        self.gui.ask = None;
        let v = &mut self.gui.dn;
        (v.open, v.sounds_at) = (None, 0);
        match got {
            Ok(import) => {
                v.report = import.misses.lines();
                v.open = Some((path.file_name().unwrap_or_default().to_string_lossy().into_owned(), import));
            }
            Err(e) => {
                v.report.clear();
                self.message = e;
            }
        }
    }

    fn dn_enter(&mut self) {
        let Some(e) = self.gui.dn.entries.get(self.gui.dn.cursor) else { return };
        let path = e.path.clone();
        if e.folder {
            self.dn_browse(path);
        } else {
            self.dn_read(&path);
        }
    }

    /// Dónde va cada pattern del archivo. Uno suelto entra en el que se está
    /// viendo; los de un proyecto, en su lugar, y los que no trae se vacían.
    fn dn_places(&self) -> Vec<(usize, std::sync::Arc<Pattern>)> {
        let Some((_, i)) = &self.gui.dn.open else { return Vec::new() };
        match &i.patterns[..] {
            [(_, p)] if !i.whole => vec![(self.pattern_index(), p.clone())],
            some if i.whole && !some.is_empty() => {
                let mut all = presets::blank_patterns();
                for (id, p) in some {
                    all[*id] = p.clone();
                }
                all.into_iter().enumerate().collect()
            }
            some => some.to_vec(),
        }
    }

    /// Pide los patterns: si pisan algo con trigs, primero pregunta.
    fn dn_ask_patterns(&mut self) {
        let lost = self.dn_places().iter().filter(|(id, _)| !self.patterns[*id].is_empty()).count();
        if lost > 0 {
            self.gui.ask = Some(Ask::Import(lost));
        } else {
            self.dn_patterns();
        }
    }

    pub(crate) fn dn_patterns(&mut self) {
        let Some((n, tempo)) = self.gui.dn.open.as_ref().map(|(_, i)| (i.patterns.len(), i.tempo)) else { return };
        if n == 0 {
            return;
        }
        for (id, p) in self.dn_places() {
            if *p != *self.patterns[id] {
                // Las perillas asignadas del lugar se quedan: el Digitone no trae.
                let p = std::sync::Arc::new(Pattern { macros: self.patterns[id].macros, ..(*p).clone() });
                self.put_pattern(id, p);
            }
        }
        self.message = t("tf.dn.brought").replace("{n}", &n.to_string());
        if let Some(tempo) = tempo {
            self.message += &format!(" · {}", t("tf.dn.tempo").replace("{tempo}", &format!("{tempo:.1}")));
        }
    }

    /// Guarda todos los sonidos del archivo como presets propios.
    pub(crate) fn dn_sounds(&mut self) {
        let Some((_, i)) = &self.gui.dn.open else { return };
        if i.sounds.is_empty() {
            return;
        }
        let sounds = i.sounds.clone();
        self.message = match self.add_presets(sounds) {
            Ok(n) => t("tf.dn.saved").replace("{n}", &n.to_string()),
            Err(e) => e,
        };
    }

    fn dn_sound(&mut self, k: usize) {
        let Some(p) = self.gui.dn.open.as_ref().and_then(|(_, i)| i.sounds.get(k)).cloned() else { return };
        self.put_sound(self.track, &p);
    }

    pub(crate) fn dn_hit(&mut self, hit: DnHit, twice: bool) {
        match hit {
            DnHit::Row(i) => {
                self.gui.dn.cursor = i;
                if twice {
                    self.dn_enter();
                }
            }
            DnHit::Patterns => self.dn_ask_patterns(),
            DnHit::Sounds => self.dn_sounds(),
            DnHit::Sound(k) => self.dn_sound(k),
        }
    }

    /// La rueda: sobre los sonidos corre su lista; en el resto, el cursor.
    pub(crate) fn dn_wheel(&mut self, hit: Option<Hit>, by: i32) {
        if let Some(Hit::Dn(DnHit::Sound(_))) = hit {
            self.gui.dn.sounds_at = (self.gui.dn.sounds_at as i32 - by).max(0) as usize;
        } else {
            self.dn_move(-by);
        }
    }

    fn dn_move(&mut self, by: i32) {
        let v = &mut self.gui.dn;
        v.cursor = (v.cursor as i32 + by).clamp(0, v.entries.len().saturating_sub(1) as i32) as usize;
    }

    pub(crate) fn dn_key(&mut self, key: KeyEvent) -> bool {
        let page = self.gui.dn.rows.max(2) as i32 - 1;
        match key.code {
            KeyCode::Esc | KeyCode::Tab => self.gui.view = self.gui.dn.back,
            KeyCode::Up => self.dn_move(-1),
            KeyCode::Down => self.dn_move(1),
            KeyCode::PageUp => self.dn_move(-page),
            KeyCode::PageDown => self.dn_move(page),
            KeyCode::Home => self.dn_move(-100_000),
            KeyCode::End => self.dn_move(100_000),
            KeyCode::Left | KeyCode::Backspace => {
                if let Some(parent) = self.gui.dn.dir.parent().map(Path::to_path_buf) {
                    self.dn_browse(parent);
                }
            }
            KeyCode::Enter | KeyCode::Right => self.dn_enter(),
            KeyCode::Char('p' | 'P') => self.dn_ask_patterns(),
            KeyCode::Char('s' | 'S') => self.dn_sounds(),
            _ => {}
        }
        true
    }

    pub(crate) fn draw_import(&mut self, c: &mut Canvas, a: Rect) {
        let side = Rect { x: a.x + a.w - (a.w * 2 / 5).max(460), w: (a.w * 2 / 5).max(460), ..a };
        let list = Rect { w: a.w - side.w - 8, ..a };
        self.dn_files(c, list);
        self.dn_contents(c, side);
    }

    fn dn_files(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let v = &mut self.gui.dn;
        let max = ((a.w - 24) / 8).max(8) as usize;
        let full = v.dir.to_string_lossy();
        let n = full.chars().count();
        // De una ruta larga importa el final.
        let title = if n > max { ['…'].into_iter().chain(full.chars().skip(n + 1 - max)).collect() } else { full.into_owned() };
        c.text(a.x + 8, a.y + 6, &title, tok::label());
        let screen = Rect { x: a.x + 6, y: a.y + 28, w: a.w - 12, h: a.h - 34 };
        skin::screen(c, screen);
        let rows = ((screen.h - 6) / ROW).max(1) as usize;
        v.rows = rows;
        v.cursor = v.cursor.min(v.entries.len().saturating_sub(1));
        v.scroll = v.scroll.clamp((v.cursor + 1).saturating_sub(rows), v.cursor);
        let opened = v.open.as_ref().map(|o| o.0.clone());
        let mut zones = Vec::new();
        for (row, (i, e)) in v.entries.iter().enumerate().skip(v.scroll).take(rows).enumerate() {
            let r = Rect { x: screen.x + 2, y: screen.y + 3 + row as i32 * ROW, w: screen.w - 4, h: ROW };
            let on = i == v.cursor;
            skin::row(c, r, on);
            let name = cut(&e.name, ((r.w - 110) / 8).max(4) as usize);
            let ink = if on || !e.folder { tok::lit() } else { tok::lit_dim() };
            c.text(r.x + 8, r.y + 2, &if e.folder { format!("{name}/") } else { name }, ink);
            if opened.as_ref() == Some(&e.name) && !e.folder {
                text_r(c, r.x + r.w - 8, r.y + 2, t("tf.dn.open"), ink);
            }
            zones.push((r, Hit::Dn(DnHit::Row(i))));
        }
        self.gui.hits.extend(zones);
    }

    fn dn_contents(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let max = ((a.w - 24) / 8) as usize;
        let (x, mut y) = (a.x + 12, a.y + 8);
        let Some((name, i)) = &self.gui.dn.open else {
            for line in wrap(t("tf.dn.help"), max) {
                c.text(x, y, &line, tok::label());
                y += 18;
            }
            return;
        };
        let (patterns, sounds, whole) = (i.patterns.len(), i.sounds.len(), i.whole);
        let names: Vec<String> = i.sounds.iter().map(|p| p.name.clone()).collect();
        c.text(x, y, &cut(name, max), tok::ink());
        y += 18;
        let mut about = i.model.name().to_string();
        if let Some(tempo) = i.tempo {
            about += &format!(" · {}", t("tf.dn.tempo").replace("{tempo}", &format!("{tempo:.1}")));
        }
        c.text(x, y, &about, tok::label_dim());
        y += 24;
        for (n, text, hit, key) in [(patterns, "tf.dn.patterns", DnHit::Patterns, "p"), (sounds, "tf.dn.sounds", DnHit::Sounds, "s")] {
            if n > 0 {
                let label = format!("{key}  {}", t(text).replace("{n}", &n.to_string()));
                self.chip_w(c, Rect { x, y, w: text_w(&label) + 16, h: 22 }, &label, false, Hit::Dn(hit));
                y += 28;
            }
        }
        if patterns > 0 {
            let where_to = if whole { t("tf.dn.to_all").into() } else if patterns == 1 { t("tf.dn.to_one").replace("{pattern}", &pattern_name(self.pattern_index())) } else { t("tf.dn.to_same").into() };
            for line in wrap(&where_to, max) {
                c.text(x, y, &line, tok::label_dim());
                y += 17;
            }
            y += 6;
        }

        // Abajo, lo que no pasa: los sonidos se quedan con lo que sobra.
        let lines: Vec<String> = self.gui.dn.report.iter().flat_map(|l| wrap(l, max - 2).into_iter().enumerate().map(|(k, s)| if k == 0 { format!("· {s}") } else { format!("  {s}") }).collect::<Vec<_>>()).collect();
        let room = (((a.y + a.h - y) * if sounds > 0 { 1 } else { 2 } / 2 - 30) / 17).max(0) as usize;
        let shown = lines.len().min(room);
        let mut bottom = a.y + a.h - 8;
        if shown > 0 {
            bottom -= shown as i32 * 17 + 22;
            c.text(x, bottom + 2, t("tf.dn.left_out"), tok::label());
            for (k, line) in lines.iter().take(shown).enumerate() {
                let line = if k + 1 == shown && shown < lines.len() { "…" } else { line };
                c.text(x, bottom + 22 + k as i32 * 17, line, tok::label_dim());
            }
            bottom -= 8;
        }
        if names.is_empty() {
            return;
        }
        c.text(x, y, &t("tf.dn.put").replace("{track}", &(self.track + 1).to_string()), tok::label());
        y += 20;
        let screen = Rect { x: a.x + 6, y, w: a.w - 12, h: bottom - y };
        let cols = (screen.w / 150).max(1) as usize;
        let rows = ((screen.h - 6) / ROW).max(1) as usize;
        skin::screen(c, screen);
        let v = &mut self.gui.dn;
        v.sounds_at = v.sounds_at.min(names.len().div_ceil(cols).saturating_sub(rows));
        let (from, now) = (v.sounds_at * cols, self.tr().name.as_str().to_string());
        let w = (screen.w - 4) / cols as i32;
        for (k, name) in names.iter().enumerate().skip(from).take(rows * cols) {
            let (row, col) = ((k - from) / cols, (k - from) % cols);
            let r = Rect { x: screen.x + 2 + col as i32 * w, y: screen.y + 3 + row as i32 * ROW, w, h: ROW };
            let on = *name == now;
            skin::row(c, r, on);
            c.text(r.x + 6, r.y + 2, name, tok::lit());
            self.zone(r, Hit::Dn(DnHit::Sound(k)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::digitone::tests::sample_project;
    use ratatui::crossterm::event::KeyModifiers;
    use tele_gfx::{MouseEvent, MouseKind};
    use tele_ui::{HostView, MachineUi};

    fn key(ui: &mut TelefemmeUi, code: KeyCode) {
        ui.gui_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn draw(ui: &mut TelefemmeUi) {
        ui.draw_window(&mut Canvas::new(1200, 800), 26, &HostView { playing: false, tempo: 120.0, beat: 0.0 });
    }

    fn click(ui: &mut TelefemmeUi, hit: DnHit) {
        draw(ui);
        let r = ui.gui.hits.iter().find(|h| h.1 == Hit::Dn(hit)).unwrap_or_else(|| panic!("no está {hit:?}")).0;
        ui.gui_mouse(MouseEvent { x: r.x + 4, y: r.y + 4, kind: MouseKind::Down, command: false, shift: false, alt: false });
    }

    #[test]
    fn a_project_dropped_on_the_window_comes_in_by_parts_and_undoes_whole() {
        let dir = std::env::temp_dir().join(format!("telefemme-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("otra")).unwrap();
        std::fs::write(dir.join("SONG.dn2prj"), sample_project()).unwrap();
        std::fs::write(dir.join("roto.syx"), b"nada").unwrap();
        std::fs::write(dir.join("notas.txt"), b"nada").unwrap();
        let (_rt, mut ui) = crate::new();
        ui.demo();
        ui.presets_at(dir.join("telefemme.presets"));
        let before = ui.undo_snapshot().unwrap();

        ui.drop_file(&dir.join("SONG.dn2prj"));
        assert!(ui.gui.view == View::Import && ui.captures_keys());
        assert!(!ui.undo_changed(&*before), "abrirlo no cambia nada");
        assert_eq!(ui.gui.dn.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["..", "roto.syx", "SONG.dn2prj", "otra"]);

        // El primer pattern tiene pasos: pregunta, y otra tecla lo deja.
        key(&mut ui, KeyCode::Char('p'));
        assert_eq!(ui.gui.ask, Some(Ask::Import(1)));
        key(&mut ui, KeyCode::Char('x'));
        assert!(!ui.undo_changed(&*before));
        click(&mut ui, DnHit::Patterns);
        key(&mut ui, KeyCode::Enter);
        assert!(ui.patterns[0].is_empty() && ui.patterns[17].name.as_str() == "SONG", "es el proyecto entero");

        // Un sonido, a la pista elegida.
        ui.select_track(3);
        click(&mut ui, DnHit::Sound(1));
        assert_eq!((ui.tr().name.as_str(), ui.tr().values[Param::Freq as usize]), ("LEAD", 90));
        ui.undo_restore(before);
        assert!(!ui.patterns[0].is_empty() && ui.patterns[17].is_empty());

        // Y todos a los presets, una sola vez.
        for _ in 0..2 {
            click(&mut ui, DnHit::Sounds);
            assert_eq!(ui.own.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["PAD", "LEAD", "BASS"]);
        }

        // Uno que no es deja la pantalla sin nada para traer.
        ui.gui.dn.cursor = 1;
        key(&mut ui, KeyCode::Enter);
        assert!(ui.gui.dn.open.is_none() && !ui.message.is_empty());
        key(&mut ui, KeyCode::Char('p'));
        key(&mut ui, KeyCode::Esc);
        assert!(ui.gui.view == View::Main && ui.gui.ask.is_none());

        // `i` la abre desde las dos vistas, y se vuelve a la misma.
        for back in [View::Main, View::Patterns] {
            ui.gui.view = back;
            key(&mut ui, KeyCode::Char('i'));
            assert!(ui.gui.view == View::Import && ui.gui.dn.dir == dir);
            key(&mut ui, KeyCode::Esc);
            assert_eq!(ui.gui.view, back);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
