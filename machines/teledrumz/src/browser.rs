//! El navegador de samples: se abre en lugar de los paneles del sonido y
//! carga en el pad elegido, con los pads siempre a la vista.

use crate::draw::{clip, inset};
use crate::gui::{DOUBLE, Hit, View};
use crate::model::*;
use crate::ui::TeledrumzUi;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tele_dsp::Sample;
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{Rect, text_r, text_w};
use tele_gfx::{Canvas, MouseEvent};
use tele_ui::files::{Entry, home_places, list, matches, size_text};
use tele_ui::i18n::t;

/// Un archivo más grande que esto no se carga sólo por pasarle por encima.
const PREVIEW_MAX: u64 = 200 << 20;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum BHit {
    Place(usize),
    File(usize),
    /// El resto de la lista: la rueda la mueve.
    List,
    Listen,
    Load,
    /// Tocar el pad con el sample puesto, sin cargarlo.
    Try,
}

#[derive(Default)]
pub(crate) struct Browser {
    /// `None` = los samples del proyecto.
    dir: Option<PathBuf>,
    last_dir: Option<PathBuf>,
    places: Vec<(String, Option<PathBuf>)>,
    place: usize,
    /// El cursor está en la columna de lugares.
    in_places: bool,
    /// Todo lo de la carpeta, y lo que deja ver la búsqueda.
    all: Vec<Entry>,
    entries: Vec<Entry>,
    cursor: usize,
    scroll: usize,
    rows: usize,
    search: String,
    /// El archivo bajo el cursor, ya leído; o por qué no se pudo.
    preview: Option<(PathBuf, Arc<Sample>)>,
    failed: Option<(PathBuf, String)>,
    peaks: Option<crate::gui::Peaks>,
    moved: Option<Instant>,
    clicked: Option<(usize, Instant)>,
}

impl TeledrumzUi {
    pub(crate) fn open_browser(&mut self) {
        let project = self.base_dir.clone().or_else(|| std::env::current_dir().ok()).unwrap_or_else(|| PathBuf::from("."));
        let mut places = vec![(t("tt.br.project").to_string(), Some(project.clone())), (t("tt.br.pool").to_string(), None)];
        places.extend(home_places().into_iter().map(|(name, dir)| (name.to_lowercase(), Some(dir))));
        let b = &mut self.gui.browser;
        b.places = places;
        b.in_places = false;
        let dir = b.last_dir.clone().filter(|d| d.is_dir()).unwrap_or(project);
        self.gui.view = View::Browser;
        // En los pads, elegir otro cambia a dónde se carga.
        self.arm = None;
        self.browse(Some(dir));
    }

    pub(crate) fn close_browser(&mut self) {
        if self.gui.view == View::Browser {
            self.browser_quiet();
            self.gui.browser.preview = None;
            self.gui.view = View::Main;
        }
    }

    /// Corta lo que se está escuchando.
    fn browser_quiet(&mut self) {
        if self.shared.listening.load(Ordering::Relaxed) {
            self.listen(None);
        }
    }

    /// Muestra una carpeta (o los samples del proyecto).
    fn browse(&mut self, dir: Option<PathBuf>) {
        let from = self.gui.browser.dir.clone();
        let entries = match &dir {
            Some(d) => match list(d, Sample::is_audio) {
                Ok(e) => e,
                Err(e) => {
                    self.message = format!("{}: {e}", d.display());
                    return;
                }
            },
            None => (self.pool.iter().enumerate())
                .filter_map(|(slot, e)| {
                    let e = e.as_ref()?;
                    Some(Entry { name: format!("{:02} {}", slot + 1, e.name()), path: PathBuf::from(&e.source), dir: false, size: 0, slot: Some(slot) })
                })
                .collect(),
        };
        let b = &mut self.gui.browser;
        // Al subir, el cursor queda sobre la carpeta de la que se viene.
        b.cursor = from.and_then(|f| entries.iter().position(|e| e.path == f && e.name != "..")).unwrap_or(0);
        b.scroll = 0;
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

    /// Cambia lo que se busca: el cursor sigue en el mismo archivo si todavía
    /// está; si no, va al primero.
    fn browser_search(&mut self, search: String) {
        let b = &mut self.gui.browser;
        let at = b.entries.get(b.cursor).map(|e| e.path.clone());
        b.entries = b.all.iter().filter(|e| search.trim().is_empty() || (e.name != ".." && matches(&e.name, &search))).cloned().collect();
        b.cursor = at.and_then(|p| b.entries.iter().position(|e| e.path == p)).unwrap_or(0);
        b.scroll = 0;
        b.search = search;
        b.in_places = false;
        self.browser_moved();
    }

    fn browser_moved(&mut self) {
        self.gui.browser.moved = Some(Instant::now());
        self.browser_quiet();
    }

    pub(crate) fn browser_move(&mut self, by: i32) {
        let b = &mut self.gui.browser;
        if b.in_places {
            b.place = (b.place as i32 + by).clamp(0, b.places.len() as i32 - 1) as usize;
        } else if !b.entries.is_empty() {
            b.cursor = (b.cursor as i32 + by).clamp(0, b.entries.len() as i32 - 1) as usize;
            self.browser_moved();
        }
    }

    /// Entra a la carpeta, o carga el archivo en el pad elegido. El navegador
    /// queda abierto: se puede seguir con otro pad.
    fn browser_enter(&mut self) {
        let b = &mut self.gui.browser;
        if b.in_places {
            b.in_places = false;
            let dir = b.places[b.place].1.clone();
            return self.browse(dir);
        }
        let Some(e) = b.entries.get(b.cursor).cloned() else { return };
        if e.dir {
            return self.browse(Some(e.path));
        }
        let pad = self.pad;
        match (e.slot, self.gui.browser.preview.clone()) {
            (Some(slot), _) => {
                self.set_value_on(pad, Param::Smp, slot as i32 + 1);
                self.message = format!("{} > {}", e.name, PAD_NAMES[pad]);
            }
            // Ya se leyó para mostrarlo: no hace falta otra vez.
            (None, Some((path, sample))) if path == e.path => self.put_sample(&path, sample, pad),
            _ => self.load_into(&e.path, pad),
        }
        self.browser_quiet();
    }

    fn browser_listen(&mut self) {
        if self.shared.listening.load(Ordering::Relaxed) {
            return self.listen(None);
        }
        self.browser_read(true);
        if let Some((_, s)) = &self.gui.browser.preview {
            let s = Arc::clone(s);
            self.listen(Some(s));
        }
    }

    /// Lee el archivo bajo el cursor para mostrarlo. Sin `now`, espera a que
    /// el cursor se quede quieto.
    fn browser_read(&mut self, now: bool) {
        let b = &self.gui.browser;
        let Some(e) = b.entries.get(b.cursor).filter(|e| !e.dir && !b.in_places).cloned() else {
            self.gui.browser.preview = None;
            return;
        };
        if b.preview.as_ref().is_some_and(|p| p.0 == e.path) || b.failed.as_ref().is_some_and(|f| f.0 == e.path) {
            return;
        }
        if !now && b.moved.is_some_and(|m| m.elapsed() < Duration::from_millis(120)) {
            return;
        }
        let read = match e.slot {
            Some(slot) => self.pool[slot].as_ref().and_then(|p| p.sample.clone()).ok_or_else(|| t("td.missing").to_string()),
            None if e.size > PREVIEW_MAX => Err(t("tt.br.too_big").to_string()),
            None => Sample::load(&e.path).map(Arc::new).map_err(|err| err.to_string()),
        };
        let b = &mut self.gui.browser;
        (b.preview, b.failed) = match read {
            Ok(s) => (Some((e.path, s)), None),
            Err(err) => (None, Some((e.path, err))),
        };
    }

    pub(crate) fn browser_press(&mut self, hit: BHit, _e: MouseEvent) {
        match hit {
            BHit::Place(i) => {
                (self.gui.browser.place, self.gui.browser.in_places) = (i, true);
                self.browser_enter();
            }
            BHit::File(i) => {
                let b = &mut self.gui.browser;
                let again = b.clicked.is_some_and(|(last, at)| last == i && at.elapsed() < DOUBLE);
                b.in_places = false;
                b.clicked = (!again).then_some((i, Instant::now()));
                let same = b.cursor == i;
                b.cursor = i;
                if !same {
                    self.browser_moved();
                }
                if again {
                    self.browser_enter();
                }
            }
            BHit::List => {}
            BHit::Listen => self.browser_listen(),
            BHit::Load => self.browser_enter(),
            BHit::Try => {
                self.browser_read(true);
                if let Some((_, s)) = &self.gui.browser.preview {
                    let s = Arc::clone(s);
                    self.try_sample(s);
                }
            }
        }
    }

    pub(crate) fn browser_key(&mut self, key: KeyEvent) -> bool {
        let page = self.gui.browser.rows.max(2) as i32 - 1;
        let mut search = self.gui.browser.search.clone();
        let searching = !search.is_empty();
        match key.code {
            // Esc primero borra la búsqueda; ⌫ le saca una letra.
            KeyCode::Esc if searching => self.browser_search(String::new()),
            KeyCode::Backspace if searching => {
                search.pop();
                self.browser_search(search);
            }
            // Escribir busca. El espacio sólo es parte de la búsqueda si ya
            // se empezó a escribir: suelto, escucha.
            KeyCode::Char(ch) if !ch.is_control() && (ch != ' ' || (searching && !search.ends_with(' '))) && search.chars().count() < 40 => {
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
            KeyCode::Left | KeyCode::Backspace => match self.gui.browser.dir.as_deref().and_then(Path::parent) {
                Some(up) if !self.gui.browser.in_places => {
                    let up = up.to_path_buf();
                    self.browse(Some(up));
                }
                _ => self.gui.browser.in_places = true,
            },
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

    // ---------- dibujo ----------

    pub(crate) fn draw_browser(&mut self, c: &mut Canvas, a: Rect) {
        self.browser_read(false);
        let (left, right) = (a.w * 172 / 1000, a.w * 314 / 1000);
        let places = Rect { w: left, ..a };
        let files = Rect { x: a.x + left + 4, w: a.w - left - right - 8, ..a };
        let side = Rect { x: a.x + a.w - right, w: right, ..a };
        self.draw_places(c, places);
        self.draw_files(c, files);
        self.draw_preview(c, side);
        // El foco: la columna que mueven las flechas.
        skin::focus(c, inset(if self.gui.browser.in_places { places } else { files }, 1));
    }

    fn draw_places(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        c.text(a.x + 8, a.y + 6, t("td.places"), tok::ink());
        let (place, active) = (self.gui.browser.place, self.gui.browser.in_places);
        for i in 0..self.gui.browser.places.len() {
            let r = Rect { x: a.x + 4, y: a.y + 29 + i as i32 * 22, w: a.w - 8, h: 21 };
            let ink = skin::row(c, r, i == place);
            let name = clip(&self.gui.browser.places[i].0, r.w - 4, 8);
            c.text(r.x + 4, r.y + 2, &name, if i == place && active { ink } else if i == place { tok::ink() } else { tok::label() });
            self.zone(r, Hit::Browser(BHit::Place(i)));
        }
    }

    fn draw_files(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        self.zone(a, Hit::Browser(BHit::List));
        let title = self.gui.browser.dir.as_ref().map_or(t("tt.br.pool").to_string(), |d| d.display().to_string());
        // De una ruta larga importa el final.
        let skip = title.chars().count().saturating_sub(((a.w - 16) / 8) as usize);
        let title: String = title.chars().skip(skip).collect();
        c.text(a.x + 8, a.y + 6, &title, tok::ink());
        let s = Rect { x: a.x + 6, y: a.y + 28, w: a.w - 12, h: 22 };
        skin::screen(c, s);
        let b = &self.gui.browser;
        let x = c.text(s.x + 6, s.y + 3, t("tt.br.search"), tok::label_dim()) + 8;
        let end = c.text(x, s.y + 3, &b.search, tok::ink());
        if !b.in_places && self.gui_blink() {
            c.rect(end + 1, s.y + 4, 2, 14, tok::focus());
        }

        let top = s.y + s.h + 6;
        let rows = ((a.y + a.h - top - 4) / 22).max(1) as usize;
        let b = &mut self.gui.browser;
        b.rows = rows;
        b.scroll = b.scroll.min(b.cursor).max((b.cursor + 1).saturating_sub(rows));
        let (from, cursor) = (b.scroll, b.cursor);
        for (i, e) in b.entries.clone().into_iter().enumerate().skip(from).take(rows) {
            let r = Rect { x: a.x + 6, y: top + (i - from) as i32 * 22, w: a.w - 12, h: 21 };
            let ink = skin::row(c, r, i == cursor);
            let size = if e.dir || e.slot.is_some() { String::new() } else { size_text(e.size) };
            let name = if e.dir { format!("{}/", e.name) } else { e.name };
            c.text(r.x + 8, r.y + 2, &clip(&name, r.w - 24 - text_w(&size), 8), if i == cursor { ink } else if e.dir { tok::label_dim() } else { tok::label() });
            text_r(c, r.x + r.w - 8, r.y + 2, &size, tok::off());
            self.zone(r, Hit::Browser(BHit::File(i)));
        }
        if self.gui.browser.entries.is_empty() {
            let none = if self.gui.browser.search.is_empty() { "tt.br.empty" } else { "tt.br.no_match" };
            c.text(a.x + 14, top + 2, &clip(t(none), a.w - 24, 8), tok::label_dim());
        }
    }

    fn draw_preview(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        c.text(a.x + 8, a.y + 6, t("tt.br.preview"), tok::ink());
        let s = Rect { x: a.x + 6, y: a.y + 28, w: a.w - 12, h: 90 };
        skin::screen(c, s);
        self.zone(s, Hit::Browser(BHit::Listen));
        let wave = inset(s, 5);
        let playing = self.shared.listening.load(Ordering::Relaxed);
        let b = &mut self.gui.browser;
        let y = s.y + s.h + 8;
        if let Some((path, sample)) = &b.preview {
            let key = (Arc::as_ptr(sample) as usize, wave.w as usize);
            if b.peaks.as_ref().is_none_or(|p| (p.0, p.1) != key) {
                b.peaks = Some((key.0, key.1, sample.peaks(0, sample.len(), key.1)));
            }
            let mid = wave.y + wave.h / 2;
            for (i, &(lo, hi)) in b.peaks.iter().flat_map(|p| &p.2).enumerate() {
                let half = (wave.h / 2) as f32;
                let (ya, yb) = (mid - (hi.min(1.0) * half) as i32, mid - (lo.max(-1.0) * half) as i32);
                c.rect(wave.x + i as i32, ya, 1, (yb - ya).max(1), if playing { tok::lit() } else { skin::glass(0.75) });
            }
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            c.text(a.x + 8, y, &clip(&name, a.w - 16, 8), tok::ink());
            let info = format!("{:.2} s · {:.1} kHz", sample.len() as f32 / sample.sample_rate.max(1.0), sample.sample_rate / 1000.0);
            c.text(a.x + 8, y + 20, &info, tok::label_dim());
        } else if let Some((_, err)) = &b.failed {
            c.text(a.x + 8, y, &clip(err, a.w - 16, 8), tok::alert());
        }
        let y = y + 48;
        let load = format!("{} {}", t("td.load_into"), PAD_NAMES[self.pad]);
        let x = self.chip(c, a.x + 8, y, t("td.listen"), playing, Hit::Browser(BHit::Listen));
        self.chip(c, x, y, &load, false, Hit::Browser(BHit::Load));
        self.chip(c, a.x + 8, y + 26, t("td.listen_synth"), false, Hit::Browser(BHit::Try));
        for (i, line) in [t("td.br1"), t("td.br2"), t("td.br3")].into_iter().enumerate() {
            let y = y + 62 + i as i32 * 15;
            if y + 14 < a.y + a.h {
                c.text_small(a.x + 8, y, &clip(line, a.w - 12, 6), tok::label_dim());
            }
        }
    }
}
