//! La mitad de abajo de la ventana: la secuencia como pasos o como roll, y la
//! vista de los patterns.

use crate::draw::{arrow, coral, ember};
use crate::gui::{Drag, Hit, MenuKind, Naming, Number, Tab, cond_not};
use crate::model::*;
use crate::ui::{Field, Holder, TeletaurUi};
use std::sync::Arc;
use tele_gfx::skin::{self, Pad, hue, tok};
use tele_gfx::widgets::{Rect, small_c, small_w, text_c, text_w};
use tele_gfx::{Canvas, MouseEvent};
use tele_ui::i18n::t;

/// Alto de una fila del roll.
const ROW: i32 = 17;
/// Lo que se agarra del final de una nota para estirarla.
const EDGE: i32 = 7;
/// El ancho del teclado del roll.
const KEYS: i32 = 46;

/// Un gesto en el roll. Se calcula siempre desde `from`, el pattern como
/// estaba al empezar.
#[derive(Clone)]
pub(crate) enum RollDrag {
    Move { from: Arc<Pattern>, step: usize, x: i32, row: usize, copy: bool },
    /// Estirar la nota de un paso; `base` es lo que duraba.
    Len { from: Arc<Pattern>, step: usize, x: i32, base: f32 },
}

/// La cara de una tecla blanca y la de una negra, oscura también en una
/// paleta clara (como en teletrack).
fn piano_faces() -> (u32, u32) {
    (0xe4e4e4, if skin::is_light() { tok::ink() } else { tok::frame() })
}

fn is_black(n: u8) -> bool {
    matches!(n % 12, 1 | 3 | 6 | 8 | 10)
}

impl TeletaurUi {
    pub(crate) fn draw_seq(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        self.draw_seq_head(c, Rect { x: a.x + 8, y: a.y + 6, w: a.w - 16, h: 18 });
        self.draw_pages(c, Rect { x: a.x + 8, y: a.y + 28, w: a.w - 16, h: 13 });
        let body = Rect { x: a.x + 8, y: a.y + 46, w: a.w - 16, h: a.h - 54 };
        match self.gui.tab {
            Tab::Step => self.draw_step(c, body),
            Tab::Roll => self.draw_roll(c, body),
        }
    }

    fn draw_seq_head(&mut self, c: &mut Canvas, a: Rect) {
        let tab = self.gui.tab;
        let mut x = self.chip(c, a.x, a.y, "step", tab == Tab::Step, Hit::Tab(Tab::Step));
        x = self.chip(c, x, a.y, "roll", tab == Tab::Roll, Hit::Tab(Tab::Roll)) + 8;
        x = self.chip(c, x, a.y, "<", false, Hit::Rotate(false));
        x = self.chip(c, x, a.y, ">", false, Hit::Rotate(true)) + 6;
        let p = self.pat();
        let change = match CHANGES[p.change as usize % CHANGES.len()] {
            0 => t("tf.at_end").to_string(),
            n => n.to_string(),
        };
        let figures = [
            (t("tf.length"), p.length.to_string(), 2, Number::Length),
            (t("tf.speed"), SPEEDS[p.speed as usize % SPEEDS.len()].0.to_string(), 4, Number::Speed),
            ("swing", format!("{}%", p.swing), 3, Number::Swing),
            (t("td.accent"), p.accent.to_string(), 3, Number::Accent),
            (t("tf.change"), change, 5, Number::Change),
        ];
        // Lo que cambia el pattern entero, a la derecha; con poco ancho, los
        // números se juntan.
        let right = [
            (t("tf.record"), self.rec, Hit::Rec),
            (t("tf.quantize"), self.quantize, Hit::Quantize),
            ("follow", self.gui.follow, Hit::Follow),
            (t("tf.double"), false, Hit::Double),
            (t("tf.clear"), false, Hit::Clear),
        ];
        let from = a.x + a.w - right.iter().map(|r| text_w(r.0) + 14).sum::<i32>() - 4;
        let wide: i32 = figures.iter().map(|f| text_w(f.0) + 16 + f.2 * 8).sum();
        let gap = ((from - x - wide) / figures.len() as i32).clamp(4, 12);
        for (name, value, digits, n) in figures {
            c.text(x, a.y + 1, name, tok::label_dim());
            let r = Rect { x: x + text_w(name) + 5, y: a.y, w: digits * 8 + 10, h: 18 };
            skin::screen(c, r);
            text_c(c, r.cx(), a.y + 1, &value, tok::lit());
            self.zone(Rect { x, w: r.x + r.w - x, ..r }, Hit::Number(n));
            x = r.x + r.w + gap;
        }
        let mut x = from;
        for (i, (label, on, hit)) in right.into_iter().enumerate() {
            x = self.chip(c, x, a.y, label, on, hit) + if i == 1 { 8 } else { 0 };
            if i == 0 && on {
                c.rect(x - 9, a.y + 3, 3, 3, tok::alert());
            }
        }
    }

    /// Las cuatro páginas: las dos a la vista, la que suena y lo que tienen.
    fn draw_pages(&mut self, c: &mut Canvas, a: Rect) {
        let (first, count) = self.window();
        let pages = self.length().div_ceil(PAGE);
        let head = self.pos().map(|p| p as usize / PAGE);
        for i in 0..MAX_PAGES {
            let r = Rect { x: a.x + a.w * i as i32 / MAX_PAGES as i32, y: a.y, w: a.w / MAX_PAGES as i32 - 4, h: a.h };
            let shown = (first..first + count).contains(&(i * PAGE)) && i < pages;
            c.rect(r.x, r.y, r.w, r.h, if shown { skin::cur() } else { tok::well() });
            c.text_small(r.x + 4, r.y, &(i + 1).to_string(), if head == Some(i) { tok::go() } else if shown { tok::lit() } else if i < pages { tok::label_dim() } else { tok::edge() });
            if i >= pages {
                continue;
            }
            for k in 0..PAGE {
                let ink = match self.trig(i * PAGE + k).kind {
                    TrigKind::Note => coral(),
                    TrigKind::Lock => hue::sun(),
                    TrigKind::Off => continue,
                };
                c.rect(r.x + 18 + k as i32 * (r.w - 22) / PAGE as i32, r.y + 4, 5, 5, ink);
            }
            self.zone(r, Hit::Page(i));
        }
    }

    // ---------- STEP ----------

    fn draw_step(&mut self, c: &mut Canvas, a: Rect) {
        let (first, count) = self.window();
        let (len, pos) = (self.length(), self.pos());
        for i in 0..count {
            let s = first + i;
            let x = a.x + a.w * i as i32 / count as i32;
            let r = Rect { x, y: a.y, w: a.x + a.w * (i as i32 + 1) / count as i32 - x - 3, h: 62 };
            let trig = *self.trig(s);
            let state = if s >= len {
                Pad::Dead
            } else if trig.is_note() {
                if self.mute { Pad::Dim } else { Pad::Lit }
            } else {
                Pad::Off
            };
            let head = pos.is_some_and(|p| p as usize == s);
            let ink = skin::pad(c, r, coral(), state, head);
            if s >= len {
                continue;
            }
            // El acento va en la esquina donde va la marca de cada negra.
            if trig.accent {
                c.rect(r.x + 4, r.y + 5, 6, 6, ink);
            } else if i % 4 == 0 {
                skin::pad_mark(c, r, state, ink);
            }
            small_c(c, r.cx() + 1, r.y + 4, &(s % PAGE + 1).to_string(), ink);
            match trig.kind {
                TrigKind::Note => {
                    small_c(c, r.cx(), r.y + 20, &note_name(trig.note), ink);
                    if trig.slide {
                        arrow(c, r.cx(), r.y + 43, ink);
                    }
                    // Abajo, con cuánta fuerza.
                    c.rect(r.x + 5, r.y + 54, ((r.w - 10) * trig.vel as i32 / 127).max(1), 3, ink);
                    if trig.has_locks() {
                        c.rect(r.x + r.w - 8, r.y + 5, 4, 4, ink);
                    }
                }
                TrigKind::Lock => {
                    skin::round_frame(c, Rect { x: r.x + 1, y: r.y + 1, w: r.w - 2, h: r.h - 2 }, 3, hue::sun());
                    small_c(c, r.cx(), r.y + 24, "lock", hue::sun());
                }
                TrigKind::Off => {}
            }
            if s == self.step {
                skin::round_frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 4, if self.hold { hue::sun() } else { tok::focus() });
            }
            self.zone(Rect { w: r.w + 3, ..r }, Hit::Step(s));
        }
        let low = Rect { x: a.x, y: a.y + 70, w: a.w, h: a.h - 70 };
        let (w1, w2) = ((low.w * 285 / 1000).max(330), low.w * 23 / 100);
        self.draw_trig(c, Rect { w: w1, ..low });
        self.draw_locks(c, Rect { x: low.x + w1 + 8, w: w2, ..low });
        let x = low.x + w1 + w2 + 16;
        self.draw_keyboard(c, Rect { x, w: low.x + low.w - x, ..low });
    }

    /// La nota del paso con el cursor, y cuándo y cómo suena.
    fn draw_trig(&mut self, c: &mut Canvas, a: Rect) {
        skin::screen(c, a);
        let trig = *self.trig(self.step);
        c.text(a.x + 8, a.y + 6, &format!("{} {}", t("tf.step"), self.step + 1), tok::ink());
        let (one, two) = (t("td.accent"), "slide →");
        let x = a.x + a.w - 8 - text_w(one) - text_w(two) - 24;
        let x = self.chip(c, x, a.y + 5, one, trig.accent, Hit::StepAccent);
        self.chip(c, x, a.y + 5, two, trig.slide, Hit::StepSlide);

        let on = trig.is_note();
        // Con poco alto, las dos filas de perillas se juntan.
        let pitch = (a.h - 160).clamp(64, 78);
        let cx = |i: usize| a.x + 8 + (a.w - 16) * (2 * i as i32 + 1) / 8;
        let cy = a.y + 61;
        for (i, (f, label)) in [(Field::Note, t("tf.note")), (Field::Vel, "vel"), (Field::Len, t("tf.len")), (Field::Micro, "micro")].into_iter().enumerate() {
            let v = self.field(f);
            let (part, text) = match f {
                Field::Note => (v as f32 / 127.0, note_name(v as u8)),
                Field::Vel => (v as f32 / 127.0, v.to_string()),
                // Con slide dura hasta la que sigue, diga lo que diga.
                Field::Len if trig.slide => (v as f32 / LEN_INF as f32, "→".into()),
                Field::Len => (v as f32 / LEN_INF as f32, len_text(v as u8)),
                Field::Micro => ((v + MICRO_MAX as i32) as f32 / (2 * MICRO_MAX as i32) as f32, if v == 0 { "0".into() } else { format!("{v:+}") }),
            };
            self.trig_knob(c, (cx(i), cy), part, label, &text, on, Hit::Field(f));
            if text == "→" {
                arrow(c, cx(i), cy + 25, tok::ink());
            }
        }
        for (i, p) in [Param::Prob, Param::Rtrg, Param::Rlen, Param::Vfad].into_iter().enumerate() {
            let v = self.step_value(p);
            self.trig_knob(c, (cx(i), cy + pitch), v as f32 / p.max() as f32, p.label(), &self.shown(p, v), on, Hit::StepParam(p));
        }

        let y = cy + pitch + 38;
        c.text_small(a.x + 8, y, t("tf.condition"), tok::label_dim());
        let (y, now) = (y + 14, self.step_value(Param::Cond));
        let w = (a.w - 12) / 6;
        let cell = |i: i32| Rect { x: a.x + 8 + i * w, y, w: w - 4, h: 18 };
        for (i, (name, code)) in [("fill", COND_FILL), ("pre", 3), ("nei", 5), ("1st", 7), ("lst", COND_LAST)].into_iter().enumerate() {
            // Otro clic la da vuelta: con ! adelante.
            let not = now == cond_not(code);
            let label = if not { format!("!{name}") } else { name.to_string() };
            self.chip_w(c, cell(i as i32), &label, now == code || not, Hit::Cond(code));
        }
        let (r, ratio) = (cell(5), cond_ratio(now));
        self.chip_w(c, r, &ratio.map_or("a:b".into(), |(p, q)| format!("{p}:{q}")), ratio.is_some(), Hit::Open(MenuKind::Ratio, r));
        if y + 36 < a.y + a.h {
            let text = t(if on { "ta.slide_hint" } else { "ta.no_note" });
            c.text_small(a.x + 8, y + 24, text, tok::off());
        }
    }

    /// Una perilla del paso. Sin nota, apagada.
    #[allow(clippy::too_many_arguments)]
    fn trig_knob(&mut self, c: &mut Canvas, (cx, cy): (i32, i32), part: f32, label: &str, text: &str, on: bool, hit: Hit) {
        let r = 16;
        skin::knob(c, cx, cy, r, part, if on { coral() } else { tok::edge() }, if on { tok::ink() } else { tok::off() });
        small_c(c, cx, cy - r - 14, label, tok::label_dim());
        // La fuente chica no tiene la flecha: la dibuja quien llama.
        if text != "→" {
            small_c(c, cx, cy + r + 2, text, if on { tok::ink() } else { tok::off() });
        }
        self.zone(Rect { x: cx - r - 10, y: cy - r - 14, w: 2 * r + 20, h: 2 * r + 30 }, hit);
    }

    /// Los p-locks del paso: qué cambia, desde qué valor y a cuál.
    fn draw_locks(&mut self, c: &mut Canvas, a: Rect) {
        skin::screen(c, a);
        c.text(a.x + 8, a.y + 6, "p-locks", tok::label());
        self.chip(c, a.x + a.w - 14 - text_w("k plock"), a.y + 5, "k plock", self.hold, Hit::Hold);
        let trig = *self.trig(self.step);
        let values = self.pat().values;
        let locks: Vec<Param> = ALL_PARAMS.into_iter().filter(|&p| p.is_sound() && trig.locks[p as usize] != NO_LOCK).collect();
        if locks.is_empty() {
            c.text_small(a.x + 10, a.y + 34, t(if self.hold { "tf.turn_a_knob" } else { "tf.no_locks" }), tok::off());
        }
        let rows = ((a.h - 54) / 22).max(1) as usize;
        for (i, &p) in locks.iter().enumerate().take(rows) {
            let y = a.y + 32 + i as i32 * 22;
            if i + 1 == rows && locks.len() > rows {
                c.text_small(a.x + 14, y + 3, &format!("+{}", locks.len() - i), tok::label_dim());
                break;
            }
            let r = Rect { x: a.x + 4, y, w: a.w - 8, h: 20 };
            let ink = skin::row(c, r, self.gui.param == Some(p));
            c.rect(r.x, r.y, 2, r.h, coral());
            c.text_small(a.x + 12, y + 4, &p.full_label(), ink);
            // A la derecha, cuánto es; con lugar, de cuánto viene y una raya.
            let mut right = a.x + a.w - 10;
            if a.w > 300 {
                let rail = Rect { x: right - 50, y: y + 7, w: 50, h: 6 };
                c.rect(rail.x, rail.y, rail.w, rail.h, tok::groove());
                c.rect(rail.x, rail.y, rail.w * trig.locks[p as usize] as i32 / p.max().max(1) as i32, rail.h, coral());
                right = rail.x - 10;
            }
            let now = self.shown(p, trig.locks[p as usize]);
            c.text_small(right - small_w(&now), y + 4, &now, coral());
            let was = format!("{} >", self.shown(p, values[p as usize]));
            let left = right - small_w(&now) - 6 - small_w(&was);
            if left > a.x + 20 + small_w(&p.full_label()) {
                c.text_small(left, y + 4, &was, tok::off());
            }
            self.zone(r, Hit::Lock(p));
        }
        let hint = t("ta.lock_hint");
        if small_w(hint) + 16 < a.w {
            c.text_small(a.x + 10, a.y + a.h - 18, hint, tok::off());
        }
    }

    fn draw_keyboard(&mut self, c: &mut Canvas, a: Rect) {
        skin::screen(c, a);
        let mut x = self.chip(c, a.x + 8, a.y + 5, "-", false, Hit::Octave(-1));
        c.text(x + 2, a.y + 6, &format!("oct {}", self.octave), tok::label());
        x = self.chip(c, x + 50, a.y + 5, "+", false, Hit::Octave(1)) + 8;
        let scale = format!("{} ▾", self.scale_label());
        let at = Rect { x, y: a.y + 5, w: text_w(&scale) + 10, h: 18 };
        self.chip_w(c, at, &scale, false, Hit::Open(MenuKind::Scale, at));

        // Dos octavas desde la elegida.
        const WHITE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        const WHITES: i32 = 14;
        let keys = Rect { x: a.x + 8, y: a.y + 30, w: a.w - 16, h: a.h - 38 };
        let from = (self.octave as i32 + 1) * 12;
        let held: Vec<u8> = self.held.iter().map(|h| h.1).chain(self.sounding()).collect();
        let of_step = Some(self.trig(self.step)).filter(|t| t.is_note()).map(|t| t.note);
        let color = |s: &Self, n: u8, off: u32| {
            if held.contains(&n) {
                coral()
            } else if of_step == Some(n) {
                skin::mix(off, coral(), 0.45)
            } else if !s.in_scale(n) {
                skin::mix(off, tok::screen(), 0.6)
            } else {
                off
            }
        };
        let (white, dark) = piano_faces();
        let kx = |i: i32| keys.x + keys.w * i / WHITES;
        for i in 0..WHITES {
            let n = from + i / 7 * 12 + WHITE[i as usize % 7];
            if n > 127 {
                break;
            }
            let r = Rect { x: kx(i), y: keys.y, w: kx(i + 1) - kx(i) - 2, h: keys.h };
            let fill = color(self, n as u8, white);
            skin::round_fill(c, r, 2, fill);
            if i % 7 == 0 {
                c.text_small(r.x + 5, r.y + r.h - 16, &note_name(n as u8), skin::over(fill));
            }
            self.zone(r, Hit::Piano(n as u8));
        }
        for i in 0..WHITES {
            let n = from + i / 7 * 12 + WHITE[i as usize % 7] + 1;
            if matches!(i % 7, 2 | 6) || n > 127 {
                continue;
            }
            let w = (keys.w / WHITES * 6 / 10).max(6);
            // La última no se sale del teclado.
            let r = Rect { x: (kx(i + 1) - 1 - w / 2).min(keys.x + keys.w - w), y: keys.y, w, h: keys.h * 6 / 10 };
            skin::round_fill(c, Rect { x: r.x - 1, y: r.y, w: r.w + 2, h: r.h + 1 }, 2, tok::screen());
            let fill = color(self, n as u8, dark);
            skin::round_fill(c, r, 2, fill);
            self.zone(r, Hit::Piano(n as u8));
        }
    }

    // ---------- ROLL ----------

    /// Las notas de las filas, de arriba hacia abajo.
    fn roll_rows(&self, rows: usize) -> Vec<u8> {
        let top = self.gui.roll_top.clamp(rows as i32 - 1, 127);
        (0..rows as i32).map(|i| (top - i).max(0) as u8).collect()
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

    /// La nota que ocupa ese lugar, y dónde termina.
    fn roll_note(&self, step: f32, note: u8) -> Option<(usize, f32)> {
        (0..=(step as usize + 1).min(self.length() - 1)).rev().find_map(|s| {
            let trig = self.trig(s);
            let start = s as f32 + trig.micro as f32 / 24.0;
            let end = start + self.pat().note_steps(s);
            (trig.is_note() && trig.note == note && start <= step && step < end.max(start + 0.5)).then_some((s, end))
        })
    }

    fn draw_roll(&mut self, c: &mut Canvas, a: Rect) {
        let (first, count) = self.window();
        let vel = 50;
        let g = Rect { x: a.x + KEYS, y: a.y, w: a.w - KEYS, h: (a.h - vel - 8) / ROW * ROW };
        let notes = self.roll_rows((g.h / ROW) as usize);
        let sx = |s: f32| g.x + ((s - first as f32) / count as f32 * g.w as f32) as i32;
        let len = self.length();
        let (white, dark) = piano_faces();
        let sounding = self.sounding();
        for (i, &n) in notes.iter().enumerate() {
            let y = g.y + i as i32 * ROW;
            let black = is_black(n);
            for beat in 0..count as i32 / 4 {
                let (x0, x1) = (sx((first as i32 + beat * 4) as f32), sx((first as i32 + beat * 4 + 1) as f32));
                let row = if black || !self.in_scale(n) { tok::well() } else { skin::mix(tok::well(), tok::panel_hi(), 0.55) };
                c.rect(x0, y, sx((first as i32 + beat * 4 + 4) as f32) - x0, ROW - 1, row);
                // La primera de cada negra, un poco más clara.
                c.rect(x0, y, x1 - x0, ROW - 1, skin::mix(row, tok::panel_hi(), 0.35));
            }
            let held = sounding == Some(n) || self.held.iter().any(|h| h.1 == n);
            c.rect(a.x, y, KEYS - 4, ROW - 1, if held { coral() } else if black { dark } else { white });
            if n.is_multiple_of(12) || i + 1 == notes.len() {
                c.text_small(a.x + 5, y + 2, &note_name(n), skin::over(if black { dark } else { white }));
            }
            self.zone(Rect { x: a.x, y, w: KEYS - 4, h: ROW }, Hit::Piano(n));
        }
        for i in 1..count {
            c.rect(sx((first + i) as f32), g.y, 1, g.h, if i % PAGE == 0 { tok::label_dim() } else if i % 4 == 0 { tok::edge() } else { tok::back() });
        }
        self.zone(g, Hit::Roll);
        let lane = Rect { x: g.x, y: g.y + g.h + 6, w: g.w, h: vel };
        c.rect(a.x, lane.y, a.w, lane.h, tok::well());
        c.text_small(a.x + 5, lane.y + 4, "vel", tok::label_dim());
        c.text_small(a.x + 5, lane.y + lane.h - 17, t("td.accent"), tok::ink());
        self.zone(lane, Hit::Velocity);

        let p = Arc::clone(&self.patterns[self.pattern_index()]);
        let row_of = |n: u8| notes.iter().position(|&m| m == n).map(|i| g.y + i as i32 * ROW);
        // Las que empezaron antes y siguen sonando también se ven.
        for (s, trig) in p.trigs.iter().enumerate().take((first + count).min(len)).filter(|t| t.1.is_note()) {
            let start = s as f32 + trig.micro as f32 / 24.0;
            let (x0, x1) = (sx(start).max(g.x), sx(start + p.note_steps(s)).min(g.x + g.w));
            if s >= first {
                let h = (trig.vel as i32 * (lane.h - 6) / 127).max(1);
                c.rect(sx(s as f32) + 3, lane.y + lane.h - h - 2, 8, h, if trig.accent { tok::ink() } else { coral() });
            }
            let Some(y) = row_of(trig.note).filter(|_| x1 > g.x) else { continue };
            let r = Rect { x: x0 + 1, y, w: (x1 - x0 - 1).max(4), h: ROW - 1 };
            // Más fuerte, más lleno.
            let fill = if self.mute { ember() } else { skin::mix(tok::screen(), coral(), 0.5 + 0.5 * trig.vel as f32 / 127.0) };
            skin::round_fill(c, r, 2, fill);
            let ink = skin::over(fill);
            if r.w > small_w(&note_name(trig.note)) + 6 {
                c.text_small(r.x + 4, r.y + 2, &note_name(trig.note), ink);
            }
            if trig.accent && r.w > 34 {
                c.rect(r.x + r.w - 9, r.y + 5, 5, 5, ink);
            }
            if trig.has_locks() && r.w > 42 {
                c.rect(r.x + r.w - 17, r.y + 6, 3, 3, ink);
            }
            if s == self.step {
                skin::round_frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 3, if self.hold { hue::sun() } else { tok::focus() });
            }
        }
        // El slide: una línea que va a la nota que sigue, por encima de todo.
        for (s, trig) in p.trigs.iter().enumerate().take((first + count).min(len)).skip(first).filter(|t| t.1.is_note() && t.1.slide) {
            let Some(gap) = p.gap(s) else { continue };
            let next = p.trigs[(s + gap) % len].note;
            let x = sx((s + gap) as f32).min(g.x + g.w - 4);
            if let (Some(y0), Some(y1)) = (row_of(trig.note), row_of(next)) {
                for dy in 0..2 {
                    c.line(x - 12, y0 + ROW / 2 + dy, x + 3, y1 + ROW / 2 + dy, tok::ink());
                }
            }
        }
        // Fuera del largo del pattern no hay nada.
        if len < first + count {
            let x = sx(len as f32).max(g.x);
            skin::shade(c, x, g.y, g.x + g.w - x, lane.y + lane.h - g.y, tok::groove(), 0.7);
        }
        if let Some(p) = self.pos().filter(|p| (first as f32..(first + count) as f32).contains(p)) {
            c.rect(sx(p), g.y, 2, lane.y + lane.h - g.y, tok::go());
        }
        // El cursor, también en un paso vacío.
        if (first..first + count).contains(&self.step) {
            c.rect(sx(self.step as f32) + 1, g.y - 3, g.w / count as i32 - 1, 2, tok::focus());
        }
    }

    pub(crate) fn roll_press(&mut self, e: MouseEvent, twice: bool) {
        let Some(r) = self.roll_rect() else { return };
        let (at, row) = self.roll_at(r, e.x, e.y);
        let Some(&note) = self.roll_rows((r.h / ROW) as usize).get(row) else { return };
        if e.command {
            // Sólo escuchar.
            self.press(Holder::Mouse, note);
            return;
        }
        if let Some((step, end)) = self.roll_note(at, note) {
            self.step = step;
            if twice {
                self.set_trig(step, false);
                return;
            }
            let from = Arc::clone(&self.patterns[self.pattern_index()]);
            let close = ((end - at) * r.w as f32 / self.window().1 as f32) as i32 <= EDGE;
            self.gui.drag = Some(Drag::Roll(if close {
                RollDrag::Len { base: from.note_steps(step), from, step, x: e.x }
            } else {
                RollDrag::Move { from, step, x: e.x, row, copy: e.alt }
            }));
        } else if (at as usize) < self.length() {
            // Una nota nueva, o la del paso en otra altura: suena de a una.
            let step = at as usize;
            self.step = step;
            self.put_note(step, note);
            // Arrastrando sin soltar, se le da el largo.
            let from = Arc::clone(&self.patterns[self.pattern_index()]);
            self.gui.drag = Some(Drag::Roll(RollDrag::Len { base: from.note_steps(step), from, step, x: e.x }));
            if !self.hold {
                self.press(Holder::Mouse, note);
            }
        }
    }

    pub(crate) fn roll_drag(&mut self, d: RollDrag, e: MouseEvent) {
        let Some(r) = self.roll_rect() else { return };
        let cell = r.w as f32 / self.window().1 as f32;
        let len = self.length();
        match d {
            RollDrag::Move { from, step, x, row, copy } => {
                let rows = self.roll_rows((r.h / ROW) as usize);
                let now = self.roll_at(r, e.x, e.y).1;
                let (Some(&a), Some(&b)) = (rows.get(row), rows.get(now)) else { return };
                let to = (step as i32 + ((e.x - x) as f32 / cell).round() as i32).clamp(0, len as i32 - 1) as usize;
                let mut trigs = from.trigs;
                let trig = trigs[step];
                if !copy {
                    trigs[step] = Trig::default();
                }
                trigs[to] = Trig { note: (trig.note as i32 + b as i32 - a as i32).clamp(0, 127) as u8, ..trig };
                self.step = to;
                self.edit_pattern(|p| p.trigs = trigs);
            }
            RollDrag::Len { from, step, x, base } => {
                if (e.x - x).abs() < 4 {
                    return;
                }
                // Con el modificador, libre; si no, de a pasos enteros.
                let to = base + (e.x - x) as f32 / cell;
                let to = if e.command { to.max(0.125) } else { to.round().max(1.0) };
                // Hasta tocar la que sigue: se liga con ella.
                let slide = from.gap(step).is_some_and(|gap| to >= gap as f32);
                let fixed = len_from_steps(to);
                self.edit_trig(step, |t| {
                    t.slide = slide;
                    if !slide {
                        t.len = fixed;
                    }
                });
                if !slide {
                    self.last.2 = fixed;
                }
            }
        }
    }

    /// La fuerza de la nota del paso bajo el ratón.
    pub(crate) fn roll_velocity(&mut self, x: i32, y: i32) {
        let Some(r) = self.gui.hits.iter().find(|h| h.1 == Hit::Velocity).map(|h| h.0) else { return };
        let s = self.roll_at(r, x, r.y).0 as usize;
        if s < self.length() && self.trig(s).is_note() {
            self.step = s;
            self.set_field(Field::Vel, (r.y + r.h - 2 - y) * 127 / (r.h - 6));
        }
    }

    // ---------- PATTERNS ----------

    pub(crate) fn draw_patterns(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let id = self.gui.cursor;
        c.text(a.x + 8, a.y + 6, &format!("patterns · {}", pattern_name(id)), tok::ink());
        self.chip(c, a.x + 140, a.y + 5, t("tf.rename"), false, Hit::Rename);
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
                let ink = skin::pad(c, r, coral(), state, false);
                c.text_small(r.x + 6, r.y + 4, &pattern_name(p), ink);
                if !empty {
                    let len = pat.length.to_string();
                    c.text_small(r.x + r.w - 6 - small_w(&len), r.y + 4, &len, ink);
                    draw_line(c, Rect { x: r.x + 6, y: r.y + 36, w: r.w - 12, h: r.h - 42 }, &pat, ink);
                }
                match &self.gui.naming {
                    Some((Naming::Pattern(of), typed)) if *of == p => {
                        c.rect(r.x + 3, r.y + 18, r.w - 6, 16, tok::screen());
                        c.text_small(r.x + 5, r.y + 20, &format!("{typed}_"), tok::lit());
                    }
                    _ => {
                        // Sin nombre, el de su sonido.
                        let name = if pat.name.as_str().is_empty() && !empty { pat.sound } else { pat.name };
                        let name: String = name.as_str().chars().take(((r.w - 10) / 6).max(0) as usize).collect();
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
}

/// La línea de un pattern en chico: sus notas, de grave a aguda.
fn draw_line(c: &mut Canvas, r: Rect, p: &Pattern, ink: u32) {
    if r.h < 6 {
        return;
    }
    let notes = || p.trigs[..p.len()].iter().enumerate().filter(|t| t.1.is_note());
    let (low, high) = notes().fold((127, 0), |(a, b), (_, t)| (t.note.min(a), t.note.max(b)));
    let span = (high.saturating_sub(low)).max(1) as i32;
    for (s, t) in notes() {
        let x = r.x + r.w * s as i32 / p.len() as i32;
        let end = r.x + ((s as f32 + p.note_steps(s)) / p.len() as f32 * r.w as f32) as i32;
        let y = r.y + r.h - 3 - (t.note - low) as i32 * (r.h - 3) / span;
        c.rect(x, y, (end.min(r.x + r.w) - x - 1).max(2), 2, ink);
    }
}
