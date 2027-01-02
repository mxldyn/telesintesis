//! La mitad de abajo de la ventana: la secuencia como pasos, como roll o con
//! todas las pistas, y la vista de los patterns.

use crate::draw::{pink, rose};
use crate::gui::{Drag, Hit, MenuKind, Naming, Tab};
use crate::model::*;
use crate::ui::{Holder, TelefemmeUi};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tele_gfx::skin::{self, Pad, hue, tok};
use tele_gfx::widgets::{Rect, small_c, small_w, text_w};
use tele_gfx::{Canvas, MouseEvent};
use tele_ui::i18n::t;

/// Alto de una fila del roll.
const ROW: i32 = 11;
/// Lo que se agarra del final de una nota para estirarla.
const EDGE: i32 = 6;

/// Un gesto en el roll. Mover y estirar se calculan siempre desde `from`, la
/// pista como estaba al empezar.
#[derive(Clone)]
pub(crate) enum RollDrag {
    Move { from: Arc<Track>, items: Vec<(usize, u8)>, x: i32, row: usize, copy: bool, moved: bool, was: Option<(usize, u8)> },
    Len { from: Arc<Track>, items: Vec<(usize, u8)>, x: i32, base: f32 },
    /// Un recuadro para elegir, desde un punto.
    Box { x: i32, y: i32, now: (i32, i32), add: bool },
}

/// Cómo quedan los trigs al correr unas notas `ds` pasos y `dn` semitonos, y
/// dónde quedó cada una. Los p-locks van con la última nota que sale de su
/// paso, si donde cae no había nada.
fn shifted(from: &Track, items: &[(usize, u8)], ds: i32, dn: i32, copy: bool, len: usize) -> (Box<[Trig; STEPS]>, Vec<(usize, u8)>) {
    let (first, last) = items.iter().fold((usize::MAX, 0), |(a, b), i| (a.min(i.0), b.max(i.0)));
    let (low, high) = items.iter().fold((127, 0), |(a, b), i| (a.min(i.1), b.max(i.1)));
    let ds = ds.clamp(-(first.min(STEPS) as i32), len.saturating_sub(1) as i32 - last.min(len - 1) as i32);
    let dn = dn.clamp(-(low as i32), 127 - high as i32);
    let mut trigs = Box::new(from.trigs);
    let base = from.values[Param::Note as usize];
    let taken: Vec<(usize, NoteEv)> =
        items.iter().filter_map(|&(s, n)| from.trigs[s].notes().iter().find(|e| pitch(e, base) == n).map(|e| (s, NoteEv { note: n, ..*e }))).collect();
    if !copy {
        for &(s, ev) in &taken {
            if let Some(i) = trigs[s].notes().iter().position(|e| pitch(e, base) == ev.note) {
                trigs[s].remove(i);
            }
        }
    }
    // Los pasos que quedaron sin notas dejan sus locks para quien los lleve.
    let mut locks: Vec<(usize, Values)> = Vec::new();
    for &(s, _) in &taken {
        if (copy || trigs[s].kind == TrigKind::Lock) && from.trigs[s].has_locks() && !locks.iter().any(|l| l.0 == s) {
            locks.push((s, from.trigs[s].locks));
            if !copy {
                trigs[s] = Trig::default();
            }
        }
    }
    let mut now = Vec::with_capacity(taken.len());
    for (s, ev) in taken {
        let (to, note) = ((s as i32 + ds) as usize, (ev.note as i32 + dn) as u8);
        if trigs[to].kind == TrigKind::Off
            && let Some(l) = locks.iter().find(|l| l.0 == s)
        {
            trigs[to].locks = l.1;
        }
        trigs[to].add(NoteEv { note, ..ev });
        now.push((to, note));
    }
    (trigs, now)
}

/// La nota que suena: la suya o la de la pista.
fn pitch(ev: &NoteEv, base: u8) -> u8 {
    if ev.note == NO_LOCK { base } else { ev.note }
}

impl TelefemmeUi {
    /// Lo que dura una nota del paso, en pasos.
    fn note_len(&self, ev: &NoteEv) -> f32 {
        len_steps(if ev.len == NO_LOCK { self.tr().values[Param::Len as usize] } else { ev.len }).unwrap_or(STEPS as f32)
    }

    /// La cara de una tecla blanca y la de una negra, oscura también en una
    /// paleta clara (como en teletrack).
    fn piano_faces() -> (u32, u32) {
        (0xe4e4e4, if skin::is_light() { tok::ink() } else { tok::frame() })
    }

    pub(crate) fn draw_seq(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        self.draw_seq_head(c, Rect { x: a.x + 8, y: a.y + 4, w: a.w - 16, h: 18 });
        self.draw_pages(c, Rect { x: a.x + 8, y: a.y + 26, w: a.w - 16, h: 14 });
        let body = Rect { x: a.x + 8, y: a.y + 46, w: a.w - 16, h: a.h - 52 };
        match self.gui.tab {
            Tab::Step => self.draw_step(c, body),
            Tab::Roll => self.draw_roll(c, body),
            Tab::All => self.draw_all(c, body),
        }
    }

    fn draw_seq_head(&mut self, c: &mut Canvas, a: Rect) {
        let tab = self.gui.tab;
        let mut x = self.chip(c, a.x, a.y, &format!("step t{}", self.track + 1), tab == Tab::Step, Hit::Tab(Tab::Step));
        x = self.chip(c, x, a.y, "roll", tab == Tab::Roll, Hit::Tab(Tab::Roll));
        x = self.chip(c, x, a.y, "all", tab == Tab::All, Hit::Tab(Tab::All)) + 12;
        x = self.chip(c, x, a.y, "<", false, Hit::Rotate(false));
        x = self.chip(c, x, a.y, ">", false, Hit::Rotate(true)) + 12;
        let p = Arc::clone(&self.patterns[self.pattern_index()]);
        let (len, speed) = p.track_clock(self.track);
        x = self.figure_box(c, x, a.y, t("tf.length"), &len.to_string(), 3, Hit::Length);
        x = self.figure_box(c, x, a.y, t("tf.speed"), SPEEDS[speed as usize].0, 3, Hit::Speed);
        x = self.chip(c, x, a.y, t("tf.per_track"), p.per_track, Hit::PerTrack);
        if p.per_track {
            let master = if p.length == 0 { "inf".to_string() } else { p.length.to_string() };
            x = self.figure_box(c, x + 4, a.y, "master", &master, 3, Hit::Master);
        }
        let change = match CHANGES[p.change as usize % CHANGES.len()] {
            0 => t("tf.at_end").to_string(),
            n => n.to_string(),
        };
        self.figure_box(c, x + 8, a.y, t("tf.change"), &change, 5, Hit::Change);
        // A la derecha, lo que cambia la pista entera.
        let right = [("follow", self.gui.follow, Hit::Follow), (t("tf.double"), false, Hit::Double), (t("tf.clear"), false, Hit::Clear)];
        let mut x = a.x + a.w - right.iter().map(|r| text_w(r.0) + 14).sum::<i32>() + 4;
        for (label, on, hit) in right {
            x = self.chip(c, x, a.y, label, on, hit);
        }
    }

    /// Un valor con su nombre, que se arrastra o se gira con la rueda.
    #[allow(clippy::too_many_arguments)]
    fn figure_box(&mut self, c: &mut Canvas, x: i32, y: i32, name: &str, value: &str, digits: i32, hit: Hit) -> i32 {
        c.text(x, y + 1, name, tok::label_dim());
        let r = Rect { x: x + text_w(name) + 6, y, w: digits * 8 + 10, h: 18 };
        skin::screen(c, r);
        tele_gfx::widgets::text_c(c, r.cx(), y + 1, value, tok::lit());
        self.zone(Rect { x, w: r.x + r.w - x, ..r }, hit);
        r.x + r.w + 10
    }

    /// Las ocho páginas: las dos a la vista, la que suena y lo que tienen.
    fn draw_pages(&mut self, c: &mut Canvas, a: Rect) {
        let (first, count) = self.window();
        let pages = self.length(self.track).div_ceil(PAGE);
        let head = self.pos(self.track).map(|p| p as usize / PAGE);
        for i in 0..MAX_PAGES {
            let r = Rect { x: a.x + a.w * i as i32 / MAX_PAGES as i32, y: a.y, w: a.w / MAX_PAGES as i32 - 4, h: a.h };
            let shown = (first..first + count).contains(&(i * PAGE));
            c.rect(r.x, r.y, r.w, r.h, if shown && i < pages { skin::cur() } else { tok::well() });
            if i >= pages {
                continue;
            }
            c.text_small(r.x + 4, r.y + 1, &(i + 1).to_string(), if head == Some(i) { tok::go() } else if shown { tok::lit() } else { tok::label_dim() });
            for k in 0..PAGE {
                let ink = match self.trig(self.track, i * PAGE + k).kind {
                    TrigKind::Note => pink(),
                    TrigKind::Lock => hue::sun(),
                    TrigKind::Off => continue,
                };
                c.rect(r.x + 18 + k as i32 * (r.w - 22) / PAGE as i32, r.y + 4, 4, 6, ink);
            }
            self.zone(r, Hit::Page(i));
        }
    }

    // ---------- STEP ----------

    fn draw_step(&mut self, c: &mut Canvas, a: Rect) {
        let (first, count) = self.window();
        let (len, track) = (self.length(self.track), self.track);
        let pos = self.pos(track);
        let base = self.tr().values[Param::Note as usize];
        for i in 0..count {
            let s = first + i;
            let x = a.x + a.w * i as i32 / count as i32;
            let r = Rect { x, y: a.y, w: a.x + a.w * (i as i32 + 1) / count as i32 - x - 3, h: 56 };
            let trig = *self.trig(track, s);
            let state = if s >= len {
                Pad::Dead
            } else if trig.kind == TrigKind::Note {
                if self.mutes[track] { Pad::Dim } else { Pad::Lit }
            } else {
                Pad::Off
            };
            let head = pos.is_some_and(|p| p as usize == s);
            let ink = skin::pad(c, r, pink(), state, head);
            if s >= len {
                continue;
            }
            if i % 4 == 0 {
                skin::pad_mark(c, r, state, ink);
            }
            small_c(c, r.cx(), r.y + 6, &(s % PAGE + 1).to_string(), ink);
            match trig.kind {
                TrigKind::Note => {
                    let notes = trig.notes();
                    small_c(c, r.cx(), r.y + 22, &note_name(pitch(&notes[0], base)), ink);
                    if notes.len() > 1 {
                        small_c(c, r.cx(), r.y + 35, &format!("+{}", notes.len() - 1), ink);
                    }
                }
                TrigKind::Lock => {
                    skin::round_frame(c, Rect { x: r.x + 1, y: r.y + 1, w: r.w - 2, h: r.h - 2 }, 3, hue::sun());
                    small_c(c, r.cx(), r.y + 24, "lock", hue::sun());
                }
                TrigKind::Off => {}
            }
            // Abajo: que tiene locks y que tiene una condición.
            if trig.kind == TrigKind::Note {
                let dot = skin::mix(pink(), skin::over(pink()), 0.75);
                if trig.locks.iter().enumerate().any(|(p, &v)| v != NO_LOCK && p != Param::Cond as usize) {
                    c.rect(r.x + 6, r.y + r.h - 9, 4, 4, dot);
                }
                if trig.locks[Param::Cond as usize] != NO_LOCK {
                    c.rect(r.x + r.w - 10, r.y + r.h - 9, 4, 4, dot);
                }
            }
            if s == self.step {
                skin::round_frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 4, if self.hold { hue::sun() } else { tok::focus() });
            }
            self.zone(Rect { w: r.w + 3, ..r }, Hit::Step(track, s));
        }
        // Por dónde va, con su fracción de paso.
        c.rect(a.x, a.y + 61, a.w - 3, 3, tok::groove());
        if let Some(p) = pos.map(|p| p - first as f32).filter(|p| (0.0..count as f32).contains(p)) {
            c.rect(a.x, a.y + 61, (p / count as f32 * a.w as f32) as i32, 3, tok::go());
        }
        let low = Rect { x: a.x, y: a.y + 72, w: a.w, h: a.h - 72 };
        let (w1, w2, w3) = (low.w * 18 / 100, low.w * 23 / 100, low.w * 18 / 100);
        self.draw_notes(c, Rect { w: w1, ..low });
        self.draw_trig(c, Rect { x: low.x + w1 + 6, w: w2, ..low });
        self.draw_locks(c, Rect { x: low.x + w1 + w2 + 12, w: w3, ..low });
        let x = low.x + w1 + w2 + w3 + 18;
        self.draw_keyboard(c, Rect { x, w: low.x + low.w - x, ..low });
    }

    fn step_name(&self) -> String {
        format!("{} {}", t("tf.step"), self.step + 1)
    }

    /// Las notas del paso con el cursor.
    fn draw_notes(&mut self, c: &mut Canvas, a: Rect) {
        skin::screen(c, a);
        c.text(a.x + 8, a.y + 5, &self.step_name(), tok::ink());
        let label = format!("+ {}", t("tf.note"));
        self.chip(c, a.x + a.w - 14 - text_w(&label), a.y + 4, &label, false, Hit::AddNote);
        let cols = [0, 1, 2, 3].map(|i| a.x + 8 + (a.w - 30) * i / 4);
        for (x, name) in cols.into_iter().zip([t("tf.note"), "vel", t("tf.len"), "micro"]) {
            c.text_small(x, a.y + 27, name, tok::label_dim());
        }
        let trig = *self.trig(self.track, self.step);
        let values = self.tr().values;
        let rows = ((a.h - 46) / 17).max(0) as usize;
        for (i, ev) in trig.notes().iter().enumerate().take(rows) {
            let y = a.y + 42 + i as i32 * 17;
            // Lo que sigue a la pista va más tenue.
            let cell = |v: u8, p: Param| (p.show(if v == NO_LOCK { values[p as usize] } else { v }), v != NO_LOCK);
            let cells = [cell(ev.note, Param::Note), cell(ev.vel, Param::Vel), cell(ev.len, Param::Len), (format!("{:+}", ev.micro), ev.micro != 0)];
            for (k, (s, own)) in cells.into_iter().enumerate() {
                c.text_small(cols[k], y, &s, if own { tok::ink() } else { skin::glass(0.55) });
                self.zone(Rect { x: cols[k] - 2, y: y - 2, w: (a.w - 30) / 4, h: 17 }, Hit::NoteField(i, k));
            }
            let x = a.x + a.w - 17;
            c.text_small(x, y, "x", tok::label_dim());
            self.zone(Rect { x: x - 5, y: y - 2, w: 16, h: 17 }, Hit::NoteRemove(i));
        }
        if trig.notes().is_empty() {
            c.text_small(a.x + 8, a.y + 44, t("tf.no_notes"), tok::off());
        }
    }

    /// Cuándo y cómo dispara el paso: condición, probabilidad y retrig.
    fn draw_trig(&mut self, c: &mut Canvas, a: Rect) {
        skin::screen(c, a);
        c.text(a.x + 8, a.y + 5, t("tf.condition"), tok::label());
        let now = self.step_value(Param::Cond);
        let mut x = a.x + 8;
        let y = a.y + 26;
        for (name, code) in [("fill", COND_FILL), ("pre", 3), ("nei", 5), ("1st", 7), ("lst", COND_LAST)] {
            let not = if code == COND_LAST { COND_NOT_LAST } else { code + 1 };
            // Otro clic la da vuelta: con ! adelante.
            let label = if now == not { format!("!{name}") } else { name.to_string() };
            let r = Rect { x, y, w: (a.w - 16) / 6 - 3, h: 18 };
            skin::chip(c, r, now == code || now == not);
            small_c(c, r.cx(), r.y + 3, &label, if now == code || now == not { tok::lit() } else { tok::label() });
            self.zone(r, if now == not { Hit::StepSet(Param::Cond, 0) } else { Hit::Cond(code) });
            x += (a.w - 16) / 6;
        }
        let ratio = tele_seq::cond_ratio(now);
        let r = Rect { x, y, w: (a.w - 16) / 6, h: 18 };
        skin::chip(c, r, ratio.is_some());
        small_c(c, r.cx(), r.y + 3, &ratio.map_or("a:b".into(), |(p, q)| format!("{p}:{q}")), if ratio.is_some() { tok::lit() } else { tok::label() });
        self.zone(r, Hit::Open(MenuKind::Ratio, r));

        let pitch = (a.w - 16) / 4;
        let r = ((a.h - 110) / 4).clamp(10, 16);
        let cy = a.y + 62 + r;
        for (i, p) in [Param::Prob, Param::Rate, Param::Rlen, Param::Vfad].into_iter().enumerate() {
            self.step_knob(c, p, a.x + 8 + pitch / 2 + i as i32 * pitch, cy, r);
        }
        let y = cy + r + 22;
        let w = (a.w - 16) / 3;
        for (i, (p, label)) in [(Param::Rtrg, "retrig"), (Param::LfoT, "lfo trig"), (Param::FltT, "flt trig")].into_iter().enumerate() {
            let on = self.step_value(p) != 0;
            let r = Rect { x: a.x + 8 + i as i32 * w, y, w: w - 4, h: 18 };
            skin::chip(c, r, on);
            small_c(c, r.cx(), r.y + 3, label, if on { tok::lit() } else { tok::label() });
            self.zone(r, Hit::StepSet(p, !on as u8));
        }
    }

    /// Una perilla del paso con el cursor, esté tomado o no.
    fn step_knob(&mut self, c: &mut Canvas, p: Param, cx: i32, cy: i32, r: i32) {
        let v = self.step_value(p);
        let own = self.trig(self.track, self.step).locks[p as usize] != NO_LOCK;
        skin::knob(c, cx, cy, r, v as f32 / p.max() as f32, if own { pink() } else { tok::label_dim() }, tok::ink());
        small_c(c, cx, cy - r - 14, p.label(), tok::label_dim());
        small_c(c, cx, cy + r + 2, &p.show(v), if own { tok::ink() } else { skin::glass(0.55) });
        self.zone(Rect { x: cx - r - 8, y: cy - r - 14, w: 2 * r + 16, h: 2 * r + 30 }, Hit::StepParam(p));
    }

    /// Los p-locks del paso: qué cambia, desde qué valor y a cuál.
    fn draw_locks(&mut self, c: &mut Canvas, a: Rect) {
        skin::screen(c, a);
        c.text(a.x + 8, a.y + 5, "p-locks", tok::label());
        self.chip(c, a.x + a.w - 14 - 7 * 8, a.y + 4, "k plock", self.hold, Hit::Hold);
        let trig = *self.trig(self.track, self.step);
        let values = self.tr().values;
        let locks: Vec<Param> = ALL_PARAMS.into_iter().filter(|&p| trig.locks[p as usize] != NO_LOCK).collect();
        if locks.is_empty() {
            c.text_small(a.x + 8, a.y + 30, t(if self.hold { "tf.turn_a_knob" } else { "tf.no_locks" }), tok::off());
        }
        let rows = ((a.h - 30) / 17).max(1) as usize;
        for (i, &p) in locks.iter().enumerate().take(rows) {
            let y = a.y + 28 + i as i32 * 17;
            let r = Rect { x: a.x + 3, y: y - 2, w: a.w - 6, h: 17 };
            if i + 1 == rows && locks.len() > rows {
                c.text_small(a.x + 8, y, &format!("+{}", locks.len() - i), tok::label_dim());
                break;
            }
            let ink = skin::row(c, r, self.gui.param == Some(p));
            c.text_small(a.x + 8, y, &p.full_label(), ink);
            let now = p.show(trig.locks[p as usize]);
            let right = a.x + a.w - 8 - small_w(&now);
            c.text_small(right, y, &now, pink());
            let was = p.show(values[p as usize]);
            if a.w > 210 {
                c.text_small(right - 8 - small_w(&was), y, &was, tok::off());
            }
            self.zone(r, Hit::Lock(p));
        }
    }

    /// El teclado, y cómo toca la pista.
    fn draw_keyboard(&mut self, c: &mut Canvas, a: Rect) {
        skin::screen(c, a);
        let scale = format!("{} ▾", self.scale_label());
        let mut x = a.x + 8;
        x = self.chip(c, x, a.y + 4, "-", false, Hit::Octave(-1));
        c.text(x, a.y + 5, &format!("oct {}", self.octave), tok::label());
        x = self.chip(c, x + 46, a.y + 4, "+", false, Hit::Octave(1)) + 8;
        let at = Rect { x, y: a.y + 4, w: text_w(&scale) + 10, h: 18 };
        x = self.chip(c, x, a.y + 4, &scale, false, Hit::Open(MenuKind::Scale, at));
        x = self.chip(c, x + 8, a.y + 4, t("tf.record"), self.rec, Hit::Rec);
        if self.rec {
            c.rect(x - 9, a.y + 7, 3, 3, tok::alert());
        }
        self.chip(c, x, a.y + 4, t("tf.quantize"), self.quantize, Hit::Quantize);
        // El canal que toca esta pista desde afuera.
        let label = format!("midi {} ▾", crate::gui::channel_label(self.channels[self.track]));
        let at = Rect { x: a.x + a.w - 18 - text_w(&label), y: a.y + 4, w: text_w(&label) + 10, h: 18 };
        self.chip(c, at.x, at.y, &label, false, Hit::Open(MenuKind::Channel, at));

        // Las teclas: tres octavas desde la elegida.
        let keys = Rect { x: a.x + 8, y: a.y + 28, w: a.w - 16, h: (a.h - 28 - 84).max(34) };
        const WHITE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let whites = 21;
        let from = (self.octave as i32 + 1) * 12;
        let held: Vec<u8> = self.held.iter().filter(|h| h.1 == self.track).map(|h| h.2).collect();
        let base = self.tr().values[Param::Note as usize];
        let of_step: Vec<u8> = self.trig(self.track, self.step).notes().iter().map(|e| pitch(e, base)).collect();
        let color = |s: &Self, n: i32, off: u32| {
            let n = n as u8;
            if held.contains(&n) {
                pink()
            } else if of_step.contains(&n) {
                skin::mix(off, pink(), 0.45)
            } else if !s.in_scale(n) {
                skin::mix(off, tok::screen(), 0.6)
            } else {
                off
            }
        };
        let (white, dark) = Self::piano_faces();
        let kx = |i: i32| keys.x + keys.w * i / whites;
        for i in 0..whites {
            let n = from + i / 7 * 12 + WHITE[i as usize % 7];
            if n > 127 {
                break;
            }
            let r = Rect { x: kx(i), y: keys.y, w: kx(i + 1) - kx(i) - 2, h: keys.h };
            let fill = color(self, n, white);
            skin::round_fill(c, r, 2, fill);
            skin::round_frame(c, r, 2, skin::mix(fill, tok::groove(), 0.5));
            if i % 7 == 0 {
                small_c(c, r.cx(), r.y + r.h - 14, &note_name(n as u8), skin::over(fill));
            }
            self.zone(r, Hit::Piano(n as u8));
        }
        for i in 0..whites {
            let n = from + i / 7 * 12 + WHITE[i as usize % 7] + 1;
            if matches!(i % 7, 2 | 6) || n > 127 {
                continue;
            }
            let w = (keys.w / whites * 6 / 10).max(6);
            let r = Rect { x: kx(i + 1) - 1 - w / 2, y: keys.y, w, h: keys.h * 6 / 10 };
            skin::round_fill(c, Rect { x: r.x - 1, y: r.y, w: r.w + 2, h: r.h + 1 }, 2, tok::screen());
            let fill = color(self, n, dark);
            skin::round_fill(c, r, 2, fill);
            self.zone(r, Hit::Piano(n as u8));
        }

        // Cómo toca: los valores de sus trigs, las voces y el portamento.
        let y = keys.y + keys.h + 8;
        let cw = 58;
        for (i, name) in PLAY_MODES.iter().enumerate() {
            let on = self.value(Param::Play) as usize == i;
            self.chip_w(c, Rect { x: a.x + 8, y: y + i as i32 * 22, w: cw, h: 18 }, name, on, Hit::Set(Param::Play, i as u8));
        }
        let port = self.value(Param::Port) != 0;
        let params = [Param::Note, Param::Vel, Param::Len, Param::Vcs, Param::Uni, Param::Sprd, Param::Oct, Param::Velo, Param::Ptim];
        let pitch = (a.w - 24 - cw) / params.len() as i32;
        for (i, p) in params.into_iter().enumerate() {
            let cx = a.x + 16 + cw + pitch / 2 + i as i32 * pitch;
            self.knob(c, p, cx, y + 31, 14, p.label(), if p == Param::Ptim && !port { tok::label_dim() } else { pink() });
            if p == Param::Ptim {
                // Su luz prende el portamento.
                let r = Rect { x: cx + 14, y: y + 2, w: 12, h: 12 };
                skin::led(c, Rect { x: r.x + 4, y: r.y + 4, w: 5, h: 5 }, port.then(pink));
                self.zone(r, Hit::Flip(Param::Port));
            }
        }
    }

    // ---------- ALL ----------

    fn draw_all(&mut self, c: &mut Canvas, a: Rect) {
        let (first, count) = self.window();
        let h = a.h / TRACKS as i32;
        let x0 = a.x + 84;
        let w = a.w - 84;
        for track in 0..TRACKS {
            let y = a.y + track as i32 * h;
            let (len, pos, tr) = (self.length(track), self.pos(track), Arc::clone(&self.pat().tracks[track]));
            let muted = self.mutes[track];
            let name = format!("t{:<2} {}", track + 1, tr.name.as_str().to_lowercase());
            let name: String = name.chars().take(13).collect();
            c.text_small(a.x, y + (h - 14) / 2, &name, if track == self.track { tok::lit() } else if muted { tok::off() } else { tok::label() });
            self.zone(Rect { x: a.x, y, w: 80, h }, Hit::Track(track));
            for i in 0..count {
                let s = first + i;
                let x = x0 + w * i as i32 / count as i32;
                let r = Rect { x, y: y + 1, w: x0 + w * (i as i32 + 1) / count as i32 - x - 2, h: h - 3 };
                let fill = if s >= len {
                    tok::groove()
                } else {
                    match tr.trigs[s].kind {
                        TrigKind::Note if muted => rose(),
                        TrigKind::Note => pink(),
                        TrigKind::Lock => hue::sun(),
                        TrigKind::Off if i % 4 == 0 => tok::panel_hi(),
                        TrigKind::Off => tok::well(),
                    }
                };
                c.rect(r.x, r.y, r.w, r.h, fill);
                if pos.is_some_and(|p| p as usize == s) {
                    c.frame(r.x - 1, r.y - 1, r.w + 2, r.h + 2, tok::ink());
                }
                if track == self.track && s == self.step {
                    c.frame(r.x - 1, r.y - 1, r.w + 2, r.h + 2, tok::focus());
                }
                if s < len {
                    self.zone(Rect { x: r.x, y, w: r.w + 2, h }, Hit::Step(track, s));
                }
            }
        }
    }

    // ---------- ROLL ----------

    /// Las notas de las filas, de arriba hacia abajo.
    fn roll_rows(&self, rows: usize) -> Vec<u8> {
        let fold = self.gui.fold && self.key != 0;
        let down = |from: i32| (0..=from).rev().map(|n| n as u8).filter(|&n| !fold || self.in_scale(n));
        let mut notes: Vec<u8> = down(self.gui.roll_top.clamp(0, 127)).take(rows).collect();
        if notes.len() < rows {
            // Tocado el fondo, las de más abajo que haya.
            notes = down(127).collect();
            notes.drain(..notes.len().saturating_sub(rows));
        }
        notes
    }

    fn roll_rect(&self) -> Option<Rect> {
        self.gui.hits.iter().find(|h| h.1 == Hit::Roll).map(|h| h.0)
    }

    /// El paso (con su fracción) y la fila bajo un punto, aunque esté afuera.
    fn roll_at(&self, r: Rect, x: i32, y: i32) -> (f32, usize) {
        let (first, count) = self.window();
        let step = first as f32 + (x - r.x).clamp(0, r.w - 1) as f32 * count as f32 / r.w as f32;
        (step, ((y - r.y).clamp(0, r.h - 1) / ROW) as usize)
    }

    /// La nota de la pista que ocupa ese lugar; con varias, la que empieza última.
    fn roll_note(&self, step: f32, note: u8) -> Option<(usize, f32)> {
        let tr = self.tr();
        let base = tr.values[Param::Note as usize];
        (0..=(step as usize + 1).min(self.length(self.track) - 1)).rev().find_map(|s| {
            let ev = tr.trigs[s].notes().iter().find(|e| pitch(e, base) == note)?;
            let start = s as f32 + ev.micro as f32 / 24.0;
            let end = start + self.note_len(ev);
            (start <= step && step < end.max(start + 0.5)).then_some((s, end))
        })
    }

    fn draw_roll(&mut self, c: &mut Canvas, a: Rect) {
        let (first, count) = self.window();
        let tools = 24;
        let vel = 42;
        let g = Rect { x: a.x + 46, y: a.y, w: a.w - 46, h: (a.h - tools - vel - 8) / ROW * ROW };
        let notes = self.roll_rows((g.h / ROW) as usize);
        let sx = |s: f32| g.x + ((s - first as f32) / count as f32 * g.w as f32) as i32;
        let len = self.length(self.track);
        let (white, dark) = Self::piano_faces();
        for (i, &n) in notes.iter().enumerate() {
            let y = g.y + i as i32 * ROW;
            let black = matches!(n % 12, 1 | 3 | 6 | 8 | 10);
            c.rect(g.x, y, g.w, ROW - 1, if black || !self.in_scale(n) { tok::well() } else { skin::mix(tok::well(), tok::panel_hi(), 0.5) });
            let held = self.held.iter().any(|h| h.2 == n);
            c.rect(a.x, y, 42, ROW - 1, if held { pink() } else if black { dark } else { white });
            if n % 12 == 0 || self.gui.fold {
                c.text_small(a.x + 4, y - 1, &note_name(n), skin::over(if black { dark } else { white }));
            }
            self.zone(Rect { x: a.x, y, w: 42, h: ROW }, Hit::Piano(n));
        }
        for i in 0..=count {
            let ink = if i % PAGE == 0 { tok::label_dim() } else if i % 4 == 0 { tok::edge() } else { tok::back() };
            c.rect(sx((first + i) as f32).min(g.x + g.w - 1), g.y, 1, g.h, ink);
        }
        self.zone(g, Hit::Roll);
        let lane = Rect { x: g.x, y: g.y + g.h + 4, w: g.w, h: vel };
        c.rect(lane.x, lane.y, lane.w, lane.h, tok::well());
        c.text_small(a.x + 4, lane.y + 14, "vel", tok::label_dim());
        self.zone(lane, Hit::Velocity);

        let tr = Arc::clone(&self.pat().tracks[self.track]);
        let (base, base_vel) = (tr.values[Param::Note as usize], tr.values[Param::Vel as usize]);
        // Las que empezaron antes y siguen sonando también se ven.
        for (s, trig) in tr.trigs.iter().enumerate().take((first + count).min(len)) {
            for ev in trig.notes() {
                let start = s as f32 + ev.micro as f32 / 24.0;
                let (x0, x1) = (sx(start).max(g.x), sx(start + self.note_len(ev)).min(g.x + g.w));
                if x1 <= g.x {
                    continue;
                }
                let n = pitch(ev, base);
                let chosen = self.gui.chosen.contains(&(s, n));
                let v = if ev.vel == NO_LOCK { base_vel } else { ev.vel } as i32;
                if let Some(row) = notes.iter().position(|&m| m == n) {
                    let r = Rect { x: x0 + 1, y: g.y + row as i32 * ROW, w: (x1 - x0 - 1).max(4), h: ROW - 1 };
                    // Más fuerte, más lleno.
                    skin::round_fill(c, r, 2, skin::mix(tok::screen(), pink(), 0.45 + 0.55 * v as f32 / 127.0));
                    if chosen {
                        skin::round_frame(c, Rect { x: r.x - 1, y: r.y - 1, w: r.w + 2, h: r.h + 2 }, 2, tok::ink());
                    }
                }
                if s >= first {
                    let h = (v * (lane.h - 4) / 127).max(1);
                    c.rect(sx(s as f32) + 3, lane.y + lane.h - h - 1, 5, h, if chosen { tok::ink() } else { pink() });
                }
            }
        }
        // Fuera del largo de la pista no hay nada.
        if len < first + count {
            let x = sx(len as f32).max(g.x);
            skin::shade(c, x, g.y, g.x + g.w - x, lane.y + lane.h - g.y, tok::groove(), 0.7);
        }
        if let Some(p) = self.pos(self.track).filter(|p| (first as f32..(first + count) as f32).contains(p)) {
            c.rect(sx(p), g.y, 2, lane.y + lane.h - g.y, tok::go());
        }
        c.rect(sx(self.step as f32) + 1, g.y - 3, g.w / count as i32 - 1, 2, tok::focus());
        if let Some(Drag::Roll(RollDrag::Box { x, y, now, .. })) = self.gui.drag {
            c.frame(x.min(now.0), y.min(now.1), (x - now.0).abs() + 1, (y - now.1).abs() + 1, tok::ink());
        }

        let y = lane.y + lane.h + 6;
        let mut x = self.chip(c, a.x, y, t("tf.draw"), !self.gui.select, Hit::RollSelect(false));
        x = self.chip(c, x, y, t("tf.select"), self.gui.select, Hit::RollSelect(true)) + 12;
        let scale = format!("{} ▾", self.scale_label());
        let at = Rect { x, y, w: text_w(&scale) + 10, h: 18 };
        x = self.chip(c, x, y, &scale, false, Hit::Open(MenuKind::Scale, at));
        x = self.chip(c, x, y, t("tf.fold"), self.gui.fold, Hit::Fold) + 12;
        x = self.chip(c, x, y, t("tf.record"), self.rec, Hit::Rec);
        x = self.chip(c, x, y, t("tf.quantize"), self.quantize, Hit::Quantize) + 12;
        let note = match self.gui.chosen.as_slice() {
            [] => self.step_name(),
            [(s, n)] => format!("{} · {} {}", note_name(*n), t("tf.step"), s + 1),
            many => format!("{} {}", many.len(), t("tf.chosen")),
        };
        c.text(x, y + 1, &note, tok::label_dim());
    }

    fn put_trigs(&mut self, trigs: &[Trig; STEPS]) {
        self.edit_track(self.track, |t| t.trigs = *trigs);
    }

    pub(crate) fn roll_press(&mut self, e: MouseEvent) {
        let Some(r) = self.roll_rect() else { return };
        let (step, row) = self.roll_at(r, e.x, e.y);
        let Some(&note) = self.roll_rows((r.h / ROW) as usize).get(row) else { return };
        if e.command {
            // Sólo escuchar.
            self.press(Holder::Mouse, note);
            return;
        }
        let at = self.roll_note(step, note);
        let from = Arc::clone(&self.pat().tracks[self.track]);
        if let Some((s, end)) = at {
            self.step = s;
            let (_, count) = self.window();
            let close = ((end - step) * r.w as f32 / count as f32) as i32 <= EDGE;
            if !self.gui.chosen.contains(&(s, note)) {
                if !(self.gui.select && e.shift) {
                    self.gui.chosen.clear();
                }
                if self.gui.select {
                    self.gui.chosen.push((s, note));
                }
            }
            let items = if self.gui.chosen.is_empty() { vec![(s, note)] } else { self.gui.chosen.clone() };
            let drag = if close {
                RollDrag::Len { base: end - s as f32, from, items, x: e.x }
            } else {
                // En el modo de dibujar, un clic sin moverla la borra.
                RollDrag::Move { from, items, x: e.x, row, copy: e.alt, moved: false, was: (!self.gui.select).then_some((s, note)) }
            };
            self.gui.drag = Some(Drag::Roll(drag));
        } else if self.gui.select {
            if !e.shift {
                self.gui.chosen.clear();
            }
            self.gui.drag = Some(Drag::Roll(RollDrag::Box { x: e.x, y: e.y, now: (e.x, e.y), add: e.shift }));
        } else if (step as usize) < self.length(self.track) {
            let s = step as usize;
            let ev = NoteEv { len: len_from_steps(self.gui.last_len), ..NoteEv::new(note) };
            self.step = s;
            let mut fits = true;
            self.edit_trig(self.track, s, |t| fits = t.add(ev));
            if !fits {
                self.message = t("tf.chord_full").into();
                return;
            }
            // Arrastrando sin soltar, se le da el largo.
            let from = Arc::clone(&self.pat().tracks[self.track]);
            self.gui.drag = Some(Drag::Roll(RollDrag::Len { from, items: vec![(s, note)], x: e.x, base: self.gui.last_len }));
            if !self.hold {
                self.press(Holder::Mouse, note);
            }
        }
    }

    pub(crate) fn roll_drag(&mut self, d: RollDrag, e: MouseEvent) {
        let Some(r) = self.roll_rect() else { return };
        let (_, count) = self.window();
        let cell = r.w as f32 / count as f32;
        let len = self.length(self.track);
        match d {
            RollDrag::Move { from, items, x, row, copy, moved, was } => {
                let rows = self.roll_rows((r.h / ROW) as usize);
                let (_, now) = self.roll_at(r, e.x, e.y);
                let ds = ((e.x - x) as f32 / cell).round() as i32;
                let (Some(&a), Some(&b)) = (rows.get(row), rows.get(now)) else { return };
                let dn = b as i32 - a as i32;
                if !moved && (ds, dn) == (0, 0) {
                    return;
                }
                let (trigs, chosen) = shifted(&from, &items, ds, dn, copy, len);
                if self.gui.select {
                    self.gui.chosen = chosen;
                }
                self.put_trigs(&trigs);
                self.gui.drag = Some(Drag::Roll(RollDrag::Move { from, items, x, row, copy, moved: true, was }));
            }
            RollDrag::Len { from, items, x, base } => {
                let by = (e.x - x) as f32 / cell;
                if (e.x - x).abs() < 4 {
                    return;
                }
                // Con el modificador, libre; si no, de a pasos enteros.
                let to = if e.command { base + by } else { (base + by).round().max(1.0) };
                let diff = to - base;
                let root = from.values[Param::Note as usize];
                let mut trigs = from.trigs;
                for &(s, n) in &items {
                    let count = trigs[s].count as usize;
                    if let Some(ev) = trigs[s].notes[..count].iter_mut().find(|ev| pitch(ev, root) == n) {
                        let was = len_steps(if ev.len == NO_LOCK { from.values[Param::Len as usize] } else { ev.len }).unwrap_or(STEPS as f32);
                        ev.len = len_from_steps((was + diff).max(0.125));
                    }
                }
                self.gui.last_len = to.max(0.125);
                self.put_trigs(&trigs);
            }
            RollDrag::Box { x, y, add, .. } => self.gui.drag = Some(Drag::Roll(RollDrag::Box { x, y, now: (e.x, e.y), add })),
        }
    }

    pub(crate) fn roll_drop(&mut self, d: RollDrag, e: MouseEvent) {
        match d {
            RollDrag::Move { moved: false, was: Some((s, note)), .. } => {
                let base = self.tr().values[Param::Note as usize];
                self.edit_trig(self.track, s, |t| {
                    if let Some(i) = t.notes().iter().position(|ev| pitch(ev, base) == note) {
                        t.remove(i);
                    }
                });
            }
            RollDrag::Box { x, y, add, .. } => {
                let Some(r) = self.roll_rect() else { return };
                let (a, ra) = self.roll_at(r, x.min(e.x), y.min(e.y));
                let (b, rb) = self.roll_at(r, x.max(e.x), y.max(e.y));
                let rows = self.roll_rows((r.h / ROW) as usize);
                let rows = &rows[ra.min(rows.len())..(rb + 1).min(rows.len())];
                if !add {
                    self.gui.chosen.clear();
                }
                let tr = Arc::clone(&self.pat().tracks[self.track]);
                let base = tr.values[Param::Note as usize];
                for (s, trig) in tr.trigs.iter().enumerate().take(self.length(self.track)) {
                    for ev in trig.notes() {
                        let (n, start) = (pitch(ev, base), s as f32 + ev.micro as f32 / 24.0);
                        if rows.contains(&n) && start <= b && start + self.note_len(ev) > a && !self.gui.chosen.contains(&(s, n)) {
                            self.gui.chosen.push((s, n));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// El velocity del paso bajo el ratón: el de sus notas elegidas o el de todas.
    pub(crate) fn roll_velocity(&mut self, x: i32, y: i32) {
        let Some(r) = self.gui.hits.iter().find(|h| h.1 == Hit::Velocity).map(|h| h.0) else { return };
        let s = self.roll_at(r, x, r.y).0 as usize;
        let v = ((r.y + r.h - 2 - y) * 127 / (r.h - 4)).clamp(1, 127) as u8;
        if s >= self.length(self.track) || self.trig(self.track, s).kind != TrigKind::Note {
            return;
        }
        let base = self.tr().values[Param::Note as usize];
        let chosen: Vec<u8> = self.gui.chosen.iter().filter(|i| i.0 == s).map(|i| i.1).collect();
        self.edit_trig(self.track, s, |t| {
            let n = t.count as usize;
            for ev in t.notes[..n].iter_mut().filter(|ev| chosen.is_empty() || chosen.contains(&pitch(ev, base))) {
                ev.vel = v;
            }
        });
    }

    pub(crate) fn move_chosen(&mut self, ds: i32, dn: i32, copy: bool) {
        let from = Arc::clone(&self.pat().tracks[self.track]);
        let items = std::mem::take(&mut self.gui.chosen);
        let (trigs, now) = shifted(&from, &items, ds, dn, copy, self.length(self.track));
        self.gui.chosen = now;
        self.put_trigs(&trigs);
    }

    pub(crate) fn delete_chosen(&mut self) {
        let items = std::mem::take(&mut self.gui.chosen);
        let base = self.tr().values[Param::Note as usize];
        self.edit_track(self.track, |t| {
            for (s, n) in items {
                if let Some(i) = t.trigs[s].notes().iter().position(|ev| pitch(ev, base) == n) {
                    t.trigs[s].remove(i);
                }
            }
        });
    }

    pub(crate) fn chosen_notes(&self) -> Vec<(i32, NoteEv)> {
        let base = self.tr().values[Param::Note as usize];
        let first = self.gui.chosen.iter().map(|i| i.0).min().unwrap_or(0);
        let find = |&(s, n): &(usize, u8)| {
            let ev = self.trig(self.track, s).notes().iter().find(|ev| pitch(ev, base) == n)?;
            Some(((s - first) as i32, NoteEv { note: n, ..*ev }))
        };
        self.gui.chosen.iter().filter_map(find).collect()
    }

    /// Pega desde el paso con el cursor, y deja elegido lo pegado.
    pub(crate) fn paste_notes(&mut self, notes: &[(i32, NoteEv)]) {
        let (at, len) = (self.step, self.length(self.track));
        let mut now = Vec::new();
        self.edit_track(self.track, |t| {
            for (after, ev) in notes {
                let s = at + *after as usize;
                if s < len && t.trigs[s].add(*ev) {
                    now.push((s, ev.note));
                }
            }
        });
        self.gui.chosen = now;
    }

    // ---------- PATTERNS ----------

    pub(crate) fn draw_patterns(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let id = self.gui.cursor;
        c.text(a.x + 8, a.y + 6, &format!("patterns · {}", pattern_name(id)), tok::ink());
        let x = self.chip(c, a.x + 140, a.y + 5, t("tf.rename"), false, Hit::Rename);
        self.chip(c, x + 6, a.y + 5, t("tf.dn.import"), false, Hit::Import);
        let (rows, cols) = ((PATTERNS / BANK) as i32, BANK as i32);
        let g = Rect { x: a.x + 30, y: a.y + 32, w: a.w - 38, h: a.h - 40 };
        let blink = self.gui_blink();
        let mut notice = None;
        for bank in 0..rows {
            let y = g.y + g.h * bank / rows;
            let h = g.h * (bank + 1) / rows - g.h * bank / rows - 4;
            c.text(a.x + 12, y + h / 2 - 8, &((b'a' + bank as u8) as char).to_string(), tok::label_dim());
            for n in 0..cols {
                let p = (bank * cols + n) as usize;
                let x = g.x + g.w * n / cols;
                let r = Rect { x, y, w: g.x + g.w * (n + 1) / cols - x - 4, h };
                let pat = Arc::clone(&self.patterns[p]);
                let (now, queued, empty) = (p == self.pattern_index(), self.queued() == Some(p), pat.is_empty());
                let state = if now || queued && blink { Pad::Lit } else if empty { Pad::Off } else { Pad::Dim };
                let ink = skin::pad(c, r, pink(), state, false);
                c.text_small(r.x + 6, r.y + 4, &pattern_name(p), ink);
                if !empty {
                    let len = if pat.per_track { "x".into() } else { pat.length.to_string() };
                    c.text_small(r.x + r.w - 6 - small_w(&len), r.y + 4, &len, ink);
                    // Las pistas con algo, una raya cada una.
                    for k in (0..TRACKS).filter(|&k| !pat.tracks[k].is_silent()) {
                        c.rect(r.x + 6 + k as i32 * (r.w - 12) / TRACKS as i32, r.y + r.h - 9, 3, 4, ink);
                    }
                }
                match &self.gui.naming {
                    Some((Naming::Pattern(of), typed)) if *of == p => {
                        c.rect(r.x + 3, r.y + 18, r.w - 6, 16, tok::screen());
                        c.text_small(r.x + 5, r.y + 20, &format!("{typed}_"), tok::lit());
                    }
                    _ => {
                        let name: String = pat.name.as_str().chars().take(((r.w - 10) / 6).max(0) as usize).collect();
                        c.text_small(r.x + 6, r.y + 20, &name, ink);
                    }
                }
                if p == id {
                    skin::round_frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 5, tok::focus());
                }
                if let Some((_, pasted, at)) = self.gui.notice.filter(|n| n.0 == p) {
                    notice = Some((r, if pasted { ("tt.notice.pasted", tok::go()) } else { ("tt.notice.copied", tok::focus()) }, at.elapsed()));
                }
                self.zone(r, Hit::PatternCell(p));
            }
        }
        if let Some((r, (label, color), since)) = notice {
            skin::notice(c, r, t(label), color, since);
        }
        // Lo que una superficie conectada tiene en sus pads: un marco
        // alrededor de esos patterns.
        if let Some((w, h, when)) = self.gui.surface_seen.get()
            && when.elapsed() < std::time::Duration::from_secs(1)
        {
            let (bank, col) = self.surface_window(w);
            let (x, y) = (g.x + g.w * col as i32 / cols, g.y + g.h * bank as i32 / rows);
            let (right, bottom) = (g.x + g.w * ((col + w) as i32).min(cols) / cols, g.y + g.h * ((bank + h) as i32).min(rows) / rows);
            let r = Rect { x: x - 3, y: y - 3, w: right - x + 2, h: bottom - y + 2 };
            skin::round_frame(c, r, 4, tok::ink());
            skin::round_frame(c, Rect { x: r.x + 1, y: r.y + 1, w: r.w - 2, h: r.h - 2 }, 3, tok::ink());
            c.text_small(r.x + r.w - 26, r.y - 9, "pads", tok::ink());
        }
    }

    /// Lo último que sonó en la pista, para la pantalla de la miniatura.
    pub(crate) fn track_sounding(&self, track: usize) -> bool {
        self.shared.track_voices[track].load(Ordering::Relaxed) > 0
    }
}
