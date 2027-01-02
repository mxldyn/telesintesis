//! La secuencia: los pasos del pad elegido con todo lo que tiene uno, las
//! dieciséis pistas juntas, y la grilla de patterns.

use crate::draw::{clip, inset, leaf, small_r};
use crate::gui::{Hit, MenuKind, Naming, Tab};
use crate::model::*;
use crate::ui::{PadMode, TeledrumzUi};
use std::sync::Arc;
use tele_gfx::Canvas;
use tele_gfx::skin::{self, Pad, tok};
use tele_gfx::widgets::{Rect, small_c, small_w, text_c, text_r, text_w};
use tele_ui::i18n::t;

/// Cuántos pasos se ven juntos.
const SHOWN: usize = 2 * PAGE;

impl TeledrumzUi {
    pub(crate) fn draw_seq(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        self.draw_seq_head(c, Rect { x: a.x + 8, y: a.y + 5, w: a.w - 16, h: 18 });
        let inner = Rect { x: a.x + 8, y: a.y + 28, w: a.w - 16, h: a.h - 32 };
        match self.gui.tab {
            Tab::Step => self.draw_step(c, inner),
            Tab::All => self.draw_all(c, inner),
        }
    }

    /// Un nombre con su valor en una pantalla, que se arrastra. Devuelve
    /// dónde sigue lo próximo.
    #[allow(clippy::too_many_arguments)]
    fn figure_box(&mut self, c: &mut Canvas, x: i32, y: i32, name: &str, value: &str, digits: i32, hit: Hit) -> i32 {
        c.text(x, y + 1, name, tok::label_dim());
        let r = Rect { x: x + text_w(name) + 5, y, w: digits * 8 + 8, h: 18 };
        skin::screen(c, r);
        text_c(c, r.cx(), y + 1, value, tok::lit());
        self.zone(Rect { x, w: r.x + r.w - x, ..r }, hit);
        r.x + r.w + 8
    }

    /// Cuándo entra el pattern que sigue y cada cuánto vuelven juntas las
    /// pistas, del pattern `id`.
    fn draw_turns(&mut self, c: &mut Canvas, mut x: i32, y: i32, id: usize) -> i32 {
        let p = Arc::clone(&self.patterns[id]);
        if p.per_track {
            let master = if p.length == 0 { "inf".to_string() } else { p.length.to_string() };
            x = self.figure_box(c, x, y, "master", &master, 3, Hit::Master);
        }
        let change = match CHANGES[p.change as usize % CHANGES.len()] {
            0 => t("tf.at_end").to_string(),
            n => n.to_string(),
        };
        self.figure_box(c, x, y, t("tf.change"), &change, 5, Hit::Change)
    }

    fn draw_seq_head(&mut self, c: &mut Canvas, a: Rect) {
        let tab = self.gui.tab;
        let mut x = self.chip(c, a.x, a.y, &format!("step {}", PAD_NAMES[self.pad]), tab == Tab::Step, Hit::Tab(Tab::Step));
        x = self.chip(c, x, a.y, t("td.all"), tab == Tab::All, Hit::Tab(Tab::All)) + 6;
        x = self.chip(c, x, a.y, "<", false, Hit::Rotate(false)) - 1;
        x = self.chip(c, x, a.y, ">", false, Hit::Rotate(true)) + 4;
        let id = self.pattern_index();
        let p = Arc::clone(&self.patterns[id]);
        let (len, speed) = p.track_clock(self.pad);
        x = self.figure_box(c, x, a.y, t("tf.length"), &len.to_string(), 2, Hit::Length);
        x = self.figure_box(c, x, a.y, t("tf.speed"), SPEEDS[speed as usize].0, 3, Hit::Speed);
        x = self.chip(c, x, a.y, t("tf.per_track"), p.per_track, Hit::PerTrack) + 4;
        x = self.figure_box(c, x, a.y, "swing", &format!("{}%", p.swing), 3, Hit::Swing);
        x = self.figure_box(c, x, a.y, t("td.accent"), &p.accent.to_string(), 3, Hit::Accent);
        x = self.chip_menu(c, x, a.y, t("td.euclid"), false, MenuKind::Euclid) + 4;
        // A la derecha, grabar y lo que cambia la pista entera.
        let right = [
            (t("tf.record"), self.rec, Hit::Rec),
            (t("tf.quantize"), self.quantize, Hit::Quantize),
            ("follow", self.gui.follow, Hit::Follow),
            (t("tf.double"), false, Hit::Double),
            (t("tf.clear"), false, Hit::Clear),
        ];
        let from = a.x + a.w - right.iter().map(|r| text_w(r.0) + 14).sum::<i32>() + 4;
        // Lo que no entra está también en la vista de patterns.
        let wide = text_w(t("tf.change")) + 5 + 48 + 8 + if p.per_track { 48 + 5 + 32 + 8 } else { 0 };
        if from - x > wide {
            self.draw_turns(c, x, a.y, id);
        }
        let mut x = from;
        for (label, on, hit) in right {
            let r = Rect { x, y: a.y, w: text_w(label) + 10, h: 18 };
            skin::chip_label(c, r, label, on, if hit == Hit::Rec { tok::alert() } else { tok::lit() });
            self.zone(r, hit);
            x += r.w + 4;
        }
    }

    // ---------- un pad ----------

    /// Las cuatro páginas: las que están a la vista, las que tienen pasos y
    /// la que suena.
    fn draw_pages(&mut self, c: &mut Canvas, a: Rect) {
        let pages = self.length(self.pad).div_ceil(PAGE);
        let (first, playing) = (self.window() / PAGE, self.pos(self.pad).map(|p| p as usize / PAGE));
        for n in 0..MAX_PAGES {
            let x = a.x + a.w * n as i32 / MAX_PAGES as i32;
            let r = Rect { x, y: a.y, w: a.x + a.w * (n as i32 + 1) / MAX_PAGES as i32 - x - 4, h: a.h };
            let seen = (first..first + 2).contains(&n);
            c.rect(r.x, r.y, r.w, r.h, if seen && n < pages { skin::cur() } else { tok::well() });
            c.text_small(r.x + 4, r.y, &(n + 1).to_string(), if n >= pages { tok::off() } else if seen { tok::lit() } else { tok::label() });
            if playing == Some(n) {
                c.rect(r.x + r.w - 9, r.y + 4, 5, 4, tok::go());
            }
            if n < pages {
                self.zone(r, Hit::Page(n));
            }
        }
    }

    /// Una casilla de la secuencia. Devuelve de qué color escribir en ella.
    fn step_face(&self, c: &mut Canvas, r: Rect, pad: usize, s: usize, color: u32) -> u32 {
        let dead = s >= self.length(pad);
        let face = match self.trig(pad, s).kind {
            _ if dead => tok::well(),
            TrigKind::Hit => color,
            TrigKind::Lock => skin::mix(tok::key(), color, 0.3),
            TrigKind::Off if s.is_multiple_of(4) => skin::mix(tok::key(), tok::panel_hi(), 0.6),
            TrigKind::Off => tok::key(),
        };
        skin::round_fill(c, r, 3, face);
        if !dead && self.trig(pad, s).kind == TrigKind::Lock {
            skin::round_frame(c, r, 3, color);
        }
        skin::over(face)
    }

    fn draw_step(&mut self, c: &mut Canvas, a: Rect) {
        let color = self.tint_of(self.pad);
        self.draw_pages(c, Rect { h: 12, ..a });
        let first = self.window();
        let head = self.pos(self.pad).map(|p| p as usize);
        let y = a.y + 18;
        let h = ((a.h - 18) * 17 / 100).clamp(44, 74);
        for i in 0..SHOWN {
            let s = first + i;
            let x = a.x + a.w * i as i32 / SHOWN as i32;
            let r = Rect { x, y, w: a.x + a.w * (i as i32 + 1) / SHOWN as i32 - x - 4, h };
            let over = self.step_face(c, r, self.pad, s, color);
            if s >= self.length(self.pad) {
                continue;
            }
            let g = *self.trig(self.pad, s);
            let on = g.kind == TrigKind::Hit;
            let ink = if on { over } else { tok::label_dim() };
            text_c(c, r.cx(), r.y + 3, &(s + 1).to_string(), ink);
            if on {
                let vel = g.get(Param::Vel);
                small_c(c, r.cx(), r.y + 20, &vel.to_string(), over);
                c.rect(r.x + 5, r.y + r.h - 7, (r.w - 10) * vel as i32 / 127, 3, over);
                let cond = g.get(Param::Cond);
                if cond > 0 && r.h >= 54 {
                    small_c(c, r.cx(), r.y + 33, &cond_label(cond).to_lowercase(), over);
                }
            }
            // Un punto si tiene p-locks; una raya arriba si lleva acento.
            if g.has_locks() {
                c.rect(r.x + 4, r.y + 5, 5, 5, if on { over } else { color });
            }
            if g.accent {
                c.rect(r.x + 4, r.y + 1, r.w - 8, 2, over);
            }
            let around = Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 };
            if s == self.step {
                skin::round_frame(c, around, 4, tok::focus());
            }
            if head == Some(s) {
                skin::round_frame(c, around, 4, tok::ink());
            }
            self.zone(Rect { w: r.w + 4, ..r }, Hit::Step(self.pad, s));
        }
        let y = y + h + 8;
        let b = Rect { x: a.x, y, w: a.w, h: a.y + a.h - y };
        let (one, two) = (b.w * 274 / 1000, b.w * 232 / 1000);
        self.draw_trig(c, Rect { w: one, ..b }, color);
        let middle = Rect { x: b.x + one + 8, w: two, ..b };
        if self.mode == PadMode::Scene { self.draw_scene(c, middle) } else { self.draw_locks(c, middle, color) }
        self.draw_overview(c, Rect { x: b.x + one + two + 16, w: b.w - one - two - 16, ..b });
    }

    /// Todo lo que tiene el paso con el cursor.
    fn draw_trig(&mut self, c: &mut Canvas, a: Rect, color: u32) {
        skin::screen(c, a);
        let g = *self.trig(self.pad, self.step);
        let x = c.text(a.x + 8, a.y + 5, &format!("{} {}", t("tf.step"), self.step + 1), tok::ink());
        c.text(x + 10, a.y + 5, PAD_NAMES[self.pad], color);
        let accent = t("td.accent");
        self.chip(c, a.x + a.w - 18 - text_w(accent), a.y + 4, accent, g.accent, Hit::StepAccent);

        // Dos filas de perillas; abajo, la condición y lo que dispara.
        let foot = 62;
        let k = Rect { x: a.x + 2, y: a.y + 26, w: a.w - 4, h: a.h - 26 - foot };
        let r = ((k.h / 2 - 30) / 2).min(k.w / 8 - 6).clamp(9, 20);
        let list = [Some(Param::Vel), Some(Param::Note), Some(Param::Len), None, Some(Param::Prob), Some(Param::Rate), Some(Param::Rlen), Some(Param::Vfad)];
        for (i, p) in list.into_iter().enumerate() {
            let at = (k.x + k.w * (2 * (i as i32 % 4) + 1) / 8, k.y + k.h * (2 * (i as i32 / 4) + 1) / 4, r);
            let zone = Rect { x: at.0 - r - 6, y: at.1 - r - 14, w: 2 * r + 12, h: 2 * r + 30 };
            let Some(p) = p else {
                // El microtiming: cuánto se corre, en 24avos de paso.
                self.knob_face(c, at, (g.micro + MICRO_MAX) as u8, 2 * MICRO_MAX as u8, "micro", &signed(g.micro as i32), color, false, None);
                self.zone(zone, Hit::Micro);
                continue;
            };
            let m = self.model(self.pad);
            let v = self.step_value(p);
            self.knob_face(c, at, v, p.max(m), p.shown_label(m), &p.show(m, v), color, false, None);
            self.zone(zone, Hit::StepParam(p));
        }

        let y = a.y + a.h - foot + 2;
        c.text_small(a.x + 10, y, t("tf.condition"), tok::label_dim());
        let now = self.step_value(Param::Cond);
        let y = y + 14;
        let pitch = (a.w - 16) / 6;
        for (i, (name, code)) in [("fill", COND_FILL), ("pre", 3), ("nei", 5), ("1st", 7), ("lst", COND_LAST)].into_iter().enumerate() {
            let not = if code == COND_LAST { COND_NOT_LAST } else { code + 1 };
            // Otro clic la da vuelta, con ! adelante; otro más, la saca.
            let label = if now == not { format!("!{name}") } else { name.to_string() };
            let hit = if now == not { Hit::StepSet(Param::Cond, 0) } else { Hit::Cond(code) };
            self.small_chip(c, Rect { x: a.x + 8 + i as i32 * pitch, y, w: pitch - 4, h: 17 }, &label, now == code || now == not, hit);
        }
        let ratio = cond_ratio(now);
        let r = Rect { x: a.x + 8 + 5 * pitch, y, w: pitch - 4, h: 17 };
        self.small_chip(c, r, &ratio.map_or("a:b".into(), |(p, q)| format!("{p}:{q}")), ratio.is_some(), Hit::Open(MenuKind::Ratio, r));

        // Qué vuelve a empezar con el golpe.
        let y = y + 23;
        let x = a.x + 10;
        c.text_small(x, y + 3, t("td.fires"), tok::label_dim());
        let x = x + small_w(t("td.fires")) + 8;
        let pitch = (a.x + a.w - 4 - x) / 4;
        let m = self.model(self.pad);
        for (i, p) in [Param::Tsyn, Param::Tsmp, Param::Tflt, Param::Tlfo].into_iter().enumerate() {
            self.small_chip(c, Rect { x: x + i as i32 * pitch, y, w: pitch - 4, h: 17 }, p.shown_label(m), self.step_value(p) != 0, Hit::StepFlip(p));
        }
    }

    fn small_chip(&mut self, c: &mut Canvas, r: Rect, label: &str, on: bool, hit: Hit) {
        skin::chip(c, r, on);
        small_c(c, r.cx(), r.y + 3, &clip(label, r.w - 2, 6), if on { tok::lit() } else { tok::label() });
        self.zone(r, hit);
    }

    /// Lo que el paso cambia del sonido, con cuánto.
    fn draw_locks(&mut self, c: &mut Canvas, a: Rect, color: u32) {
        skin::screen(c, a);
        let k = "k plock";
        c.text(a.x + 8, a.y + 5, "p-locks", tok::label());
        self.chip(c, a.x + a.w - 18 - text_w(k), a.y + 4, k, self.hold, Hit::Hold);
        let locks = self.trig(self.pad, self.step).locks;
        let (m, sound) = (self.model(self.pad), *self.sound());
        let list: Vec<Param> = ALL_PARAMS.into_iter().filter(|&p| p.in_scene() && p.used(m) && locks[p as usize] != NO_LOCK).collect();
        let (top, row) = (a.y + 30, 22);
        let rows = ((a.h - 30 - 34) / row).max(1) as usize;
        for (i, &p) in list.iter().take(rows).enumerate() {
            let r = Rect { x: a.x + 4, y: top + i as i32 * row, w: a.w - 8, h: row - 1 };
            if self.gui.param == Some((self.pad, p)) {
                c.rect(r.x, r.y, r.w, r.h, skin::cur());
            }
            c.rect(r.x, r.y, 2, r.h, color);
            let v = locks[p as usize];
            c.text(r.x + 8, r.y + 2, &clip(&p.full_label(m), r.w * 42 / 100, 8), tok::label());
            let x = r.x + r.w * 62 / 100;
            text_r(c, x - 10, r.y + 2, &p.show(m, sound.values[p as usize]), tok::off());
            c.text(x - 6, r.y + 2, ">", tok::label_dim());
            c.text(x + 8, r.y + 2, &p.show(m, v), color);
            let bar = Rect { x: r.x + r.w * 78 / 100, y: r.y + 8, w: r.w * 20 / 100, h: 5 };
            c.rect(bar.x, bar.y, bar.w, bar.h, tok::groove());
            c.rect(bar.x, bar.y, bar.w * v as i32 / p.max(m).max(1) as i32, bar.h, color);
            self.zone(r, Hit::Lock(p));
        }
        if list.len() > rows {
            small_r(c, a.x + a.w - 10, a.y + a.h - 46, &format!("+{}", list.len() - rows), tok::label_dim());
        }
        let y = a.y + a.h - 32;
        for (i, line) in [t("td.lock_hint1"), t("td.lock_hint2")].into_iter().enumerate() {
            c.text_small(a.x + 10, y + i as i32 * 14, &clip(line, a.w - 16, 6), tok::label_dim());
        }
    }

    /// Lo que cambia la scene que se edita: lo de siempre, lo de ella y lo
    /// que suena con el crossfader donde está.
    fn draw_scene(&mut self, c: &mut Canvas, a: Rect) {
        skin::screen(c, a);
        let n = self.scene;
        let scene = Arc::clone(&self.kit().scenes[n]);
        let x = c.text(a.x + 8, a.y + 5, &format!("scene {}", n + 1), tok::lit()) + 8;
        let clear = t("tf.clear");
        let right = a.x + a.w - 18 - text_w(clear);
        match self.gui.naming.clone() {
            Some((Naming::Scene(of), typed)) if of == n => {
                self.typing(c, x, a.y + 4, &typed);
            }
            _ => {
                let name = if scene.name.as_str().is_empty() { t("tf.rename") } else { scene.name.as_str() };
                let r = Rect { x, y: a.y + 4, w: right - x - 6, h: 18 };
                c.text(x, a.y + 5, &clip(name, r.w, 8), if scene.name.as_str().is_empty() { tok::off() } else { tok::label() });
                self.zone(r, Hit::Rename);
                self.chip(c, right, a.y + 4, clear, false, Hit::SceneClear);
            }
        }
        let cols = [a.w * 58 / 100, a.w * 78 / 100, a.w - 8].map(|x| a.x + x);
        for (x, label) in cols.into_iter().zip([t("td.base"), "scene", t("td.now")]) {
            small_r(c, x, a.y + 26, label, tok::label_dim());
        }
        let list: Vec<(usize, Param)> = (0..TRACKS).flat_map(|pad| ALL_PARAMS.into_iter().map(move |p| (pad, p))).filter(|&(pad, p)| scene.locks[pad][p as usize] != NO_LOCK && p.used(self.model(pad))).collect();
        let (top, row) = (a.y + 42, 22);
        let rows = ((a.h - 42 - 34) / row).max(1) as usize;
        // La última tocada, siempre a la vista.
        let at = list.iter().position(|&l| self.gui.param == Some(l)).unwrap_or(0);
        let from = (at + 1).saturating_sub(rows);
        for (i, &(pad, p)) in list.iter().skip(from).take(rows).enumerate() {
            let m = self.model(pad);
            let r = Rect { x: a.x + 4, y: top + i as i32 * row, w: a.w - 8, h: row - 1 };
            if self.gui.param == Some((pad, p)) {
                c.rect(r.x, r.y, r.w, r.h, skin::cur());
            }
            let color = self.tint_of(pad);
            c.rect(r.x, r.y, 2, r.h, color);
            let base = self.kit().sounds[pad].values[p as usize];
            c.text(r.x + 8, r.y + 2, &clip(&format!("{} {}", PAD_NAMES[pad], p.full_label(m)), cols[0] - r.x - 40, 8), tok::label());
            text_r(c, cols[0], r.y + 2, &p.show(m, base), tok::off());
            text_r(c, cols[1], r.y + 2, &p.show(m, scene.locks[pad][p as usize]), tok::lit());
            text_r(c, cols[2], r.y + 2, &p.show(m, self.now(pad, p)), color);
            self.zone(r, Hit::SceneRow(pad, p));
        }
        let y = a.y + a.h - 32;
        let lines = if list.is_empty() {
            [t("td.scene_hint1").to_string(), t("td.scene_hint2").to_string()]
        } else {
            [t("td.now_hint1").to_string(), t("td.now_hint2").replace("{n}", &(self.xfade as u32 * 100 / 127).to_string())]
        };
        for (i, line) in lines.iter().enumerate() {
            c.text_small(a.x + 10, y + i as i32 * 14, &clip(line, a.w - 16, 6), tok::label_dim());
        }
    }

    /// Las dieciséis pistas en chico, para verlas y tocarlas sin cambiar de vista.
    fn draw_overview(&mut self, c: &mut Canvas, a: Rect) {
        skin::screen(c, a);
        c.text(a.x + 8, a.y + 5, t("td.all"), tok::label());
        small_r(c, a.x + a.w - 8, a.y + 8, t("td.all_hint"), tok::off());
        let first = self.window();
        let g = Rect { x: a.x + 56, y: a.y + 26, w: a.w - 64, h: a.h - 30 };
        for (n, name) in PAD_NAMES.iter().enumerate() {
            let y = g.y + g.h * n as i32 / TRACKS as i32;
            let h = g.y + g.h * (n as i32 + 1) / TRACKS as i32 - y;
            let (color, off) = (self.tint_of(n), self.silenced(n));
            let row = Rect { x: a.x + 4, y, w: a.w - 8, h };
            if n == self.pad {
                c.rect(row.x, row.y, row.w, row.h, skin::cur());
            }
            self.zone(Rect { w: 52, ..row }, Hit::Pad(n, row));
            let ty = y + (h - 12) / 2;
            c.text_small(a.x + 10, ty, &format!("{:>2}", n + 1), tok::off());
            c.text_small(a.x + 30, ty, name, if off { tok::off() } else { tok::label() });
            for k in 0..SHOWN {
                let s = first + k;
                let x = g.x + g.w * k as i32 / SHOWN as i32;
                let r = Rect { x, y: y + 1, w: g.x + g.w * (k as i32 + 1) / SHOWN as i32 - x - 2, h: (h - 3).max(4) };
                let dead = s >= self.length(n);
                let face = match self.trig(n, s).kind {
                    _ if dead => tok::screen(),
                    TrigKind::Hit if off => tok::off(),
                    TrigKind::Hit => color,
                    TrigKind::Lock => skin::mix(tok::unlit(), color, 0.35),
                    TrigKind::Off if k % 4 == 0 => skin::mix(tok::unlit(), tok::key(), 0.6),
                    TrigKind::Off => tok::unlit(),
                };
                c.rect(r.x, r.y, r.w, r.h, face);
                if !dead {
                    self.zone(Rect { x, y, w: r.w + 2, h }, Hit::Step(n, s));
                }
            }
            if let Some(k) = self.pos(n).map(|p| p as usize).filter(|p| (first..first + SHOWN).contains(p)) {
                c.rect(g.x + g.w * (k - first) as i32 / SHOWN as i32 - 2, y, 1, h, tok::ink());
            }
        }
    }

    // ---------- las dieciséis ----------

    fn draw_all(&mut self, c: &mut Canvas, a: Rect) {
        self.draw_pages(c, Rect { h: 12, ..a });
        let first = self.window();
        let g = Rect { x: a.x + 180, y: a.y + 16, w: a.w - 180, h: a.h - 16 };
        for n in 0..TRACKS {
            let y = g.y + g.h * n as i32 / TRACKS as i32;
            let h = g.y + g.h * (n as i32 + 1) / TRACKS as i32 - y;
            let (color, off) = (self.tint_of(n), self.silenced(n));
            if n == self.pad {
                c.rect(a.x - 4, y, a.w + 8, h, skin::cur());
            }
            let row = Rect { x: a.x - 4, y, w: 124, h };
            self.zone(row, Hit::Pad(n, row));
            let ty = y + (h - 16) / 2;
            c.text_small(a.x + 2, ty + 2, &format!("{:>2}", n + 1), tok::off());
            c.text(a.x + 22, ty, PAD_NAMES[n], if off { tok::off() } else { color });
            let name = self.kit().sounds[n].model.name();
            c.text_small(a.x + 46, ty + 2, &clip(name, 74, 6), tok::label_dim());
            let key = Rect { x: a.x + 124, y: y + 1, w: 22, h: (h - 2).min(18) };
            self.small_chip(c, key, "m", self.mutes[n], Hit::Mute(n));
            self.small_chip(c, Rect { x: key.x + 26, ..key }, "s", self.solos[n], Hit::Solo(n));
            let head = self.pos(n).map(|p| p as usize);
            for k in 0..SHOWN {
                let s = first + k;
                let x = g.x + g.w * k as i32 / SHOWN as i32;
                let r = Rect { x, y: y + 1, w: g.x + g.w * (k as i32 + 1) / SHOWN as i32 - x - 3, h: h - 3 };
                let over = self.step_face(c, r, n, s, if off { tok::off() } else { color });
                if s >= self.length(n) {
                    continue;
                }
                let trig = self.trig(n, s);
                if trig.kind == TrigKind::Hit {
                    c.rect(r.x + 3, r.y + r.h - 4, (r.w - 6) * trig.get(Param::Vel) as i32 / 127, 2, over);
                }
                if trig.has_locks() {
                    c.rect(r.x + 3, r.y + 3, 4, 4, if trig.kind == TrigKind::Hit { over } else { color });
                }
                if n == self.pad && s == self.step {
                    skin::round_frame(c, inset(r, -1), 3, tok::focus());
                }
                if head == Some(s) {
                    skin::round_frame(c, inset(r, -1), 3, tok::ink());
                }
                self.zone(Rect { x, y, w: r.w + 3, h }, Hit::Step(n, s));
            }
        }
    }

    // ---------- patterns ----------

    /// Los 128 patterns, un banco por fila.
    pub(crate) fn draw_patterns(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let id = self.gui.cursor;
        let kit = self.kit_name((self.patterns[id].kit as usize).min(KITS - 1));
        let x = c.text(a.x + 8, a.y + 6, &format!("patterns · {} · {kit}", pattern_name(id)), tok::ink()) + 14;
        let x = self.chip(c, x, a.y + 5, t("tf.rename"), false, Hit::Rename);
        self.draw_turns(c, x + 10, a.y + 5, id);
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
                let ink = skin::pad(c, r, leaf(), state, false);
                c.text_small(r.x + 6, r.y + 4, &pattern_name(p), ink);
                if !empty {
                    let len = if pat.per_track { "x".into() } else { pat.length.to_string() };
                    small_r(c, r.x + r.w - 6, r.y + 4, &len, ink);
                    // Los pads con algo, una raya cada uno.
                    for k in (0..TRACKS).filter(|&k| !pat.tracks[k].is_silent()) {
                        c.rect(r.x + 6 + k as i32 * (r.w - 12) / TRACKS as i32, r.y + r.h - 9, 2, 4, ink);
                    }
                    if r.h >= 58 {
                        c.text_small(r.x + 6, r.y + 34, &clip(&self.kit_name((pat.kit as usize).min(KITS - 1)), r.w - 10, 6), ink);
                    }
                }
                match &self.gui.naming {
                    Some((Naming::Pattern(of), typed)) if *of == p => {
                        c.rect(r.x + 3, r.y + 18, r.w - 6, 16, tok::screen());
                        c.text_small(r.x + 5, r.y + 20, &clip(&format!("{typed}_"), r.w - 10, 6), tok::lit());
                    }
                    _ => {
                        c.text_small(r.x + 6, r.y + 19, &clip(pat.name.as_str(), r.w - 10, 6), ink);
                    }
                }
                if p == id {
                    skin::round_frame(c, inset(r, -2), 5, tok::focus());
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
            skin::round_frame(c, inset(r, 1), 3, tok::ink());
            c.text_small(r.x + r.w - 26, r.y - 9, "pads", tok::ink());
        }
    }
}
