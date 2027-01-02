//! El dibujo de la ventana: la barra, las pistas y todo el sonido a la vista
//! (motor, LFO, filtro, amplitud y efectos). Se acomoda al ancho: de 1200
//! píxeles para arriba.

use crate::gui::{Hit, Menu, MenuKind, Naming, Tab, View};
use crate::model::*;
use crate::synth::{self, ALGOS, OP_A, OP_B1, OP_B2, OP_C, OP_NAMES};
use crate::ui::TelefemmeUi;
use tele_gfx::Canvas;
use tele_gfx::skin::{self, hue, tok};
use tele_gfx::widgets::{Rect, small_c, small_w, text_w};
use tele_ui::HostView;
use tele_ui::i18n::t;

/// Un parámetro con hasta estos valores se dibuja con una muesca por valor.
const DETENTS: usize = 24;

/// Dónde va cada operador en el dibujo de un algoritmo (columna y fila, en
/// el orden C, A, B1, B2).
const PLACES: [[(i32, i32); 4]; ALGORITHMS as usize] = [
    [(0, 3), (0, 2), (1, 2), (1, 1)],
    [(0, 3), (0, 2), (1, 3), (1, 2)],
    [(0, 3), (1, 2), (2, 3), (1, 3)],
    [(0, 3), (0, 2), (0, 1), (0, 0)],
    [(0, 3), (0, 2), (0, 1), (1, 1)],
    [(0, 3), (0, 2), (1, 3), (1, 2)],
    [(0, 3), (0, 2), (1, 3), (1, 2)],
    [(0, 3), (0, 2), (2, 3), (1, 3)],
];

pub(crate) fn pink() -> u32 {
    hue::pink()
}

/// El rosa apagado: un relleno que todavía deja leer.
pub(crate) fn rose() -> u32 {
    skin::mix(tok::screen(), pink(), 0.24)
}

/// Una línea de dos píxeles.
pub(crate) fn thick(c: &mut Canvas, a: (i32, i32), b: (i32, i32), color: u32) {
    c.line(a.0, a.1, b.0, b.1, color);
    if (b.0 - a.0).abs() > (b.1 - a.1).abs() {
        c.line(a.0, a.1 + 1, b.0, b.1 + 1, color);
    } else {
        c.line(a.0 + 1, a.1, b.0 + 1, b.1, color);
    }
}

/// Una curva de izquierda a derecha, con lo de abajo relleno.
fn curve(c: &mut Canvas, r: Rect, filled: bool, y: impl Fn(f32) -> f32) {
    let at = |i: i32| r.y + r.h - 1 - (y(i as f32 / (r.w - 1).max(1) as f32).clamp(0.0, 1.0) * (r.h - 2) as f32).round() as i32;
    let mut last = at(0);
    for i in 0..r.w {
        let now = at(i);
        if filled {
            c.rect(r.x + i, now, 1, r.y + r.h - now, rose());
        }
        let (top, bottom) = (last.min(now), last.max(now));
        c.rect(r.x + i, top, 1, bottom - top + 2, pink());
        last = now;
    }
}

/// Un punto que se agarra.
fn handle(c: &mut Canvas, x: i32, y: i32, color: u32) {
    c.rect(x - 2, y - 2, 5, 5, color);
}

/// El algoritmo `a` en chico, para elegirlo.
fn algo_icon(c: &mut Canvas, x: i32, y: i32, a: usize, on: bool) {
    let (algo, q) = (&ALGOS[a], 8);
    let line = if on { pink() } else { tok::label_dim() };
    let at = |op: usize| (x + PLACES[a][op].0 * q, y + PLACES[a][op].1 * q);
    for (op, mods) in algo.mods.into_iter().enumerate() {
        for m in (0..4).filter(|m| mods >> m & 1 != 0) {
            let (p, r) = (at(m), at(op));
            c.line(p.0 + 2, p.1 + 2, r.0 + 2, r.1 + 2, line);
        }
    }
    for op in 0..4 {
        let (px, py) = at(op);
        let out = (algo.x | algo.y) >> op & 1 != 0;
        c.rect(px, py, 5, 5, if out { line } else if on { skin::mix(tok::screen(), pink(), 0.5) } else { tok::off() });
    }
}

/// El algoritmo con sus operadores como cajas de `side` píxeles. Devuelve
/// dónde quedó cada uno.
pub(crate) fn algo_diagram(c: &mut Canvas, x: i32, y: i32, a: usize, side: i32, step: (i32, i32), labels: Option<[String; 4]>) -> [Rect; 4] {
    let algo = &ALGOS[a];
    let boxes: [Rect; 4] = std::array::from_fn(|op| Rect { x: x + PLACES[a][op].0 * step.0, y: y + PLACES[a][op].1 * step.1, w: side, h: side });
    let mid = |r: Rect| (r.cx(), r.y + r.h / 2);
    for (to, mods) in boxes.into_iter().zip(algo.mods) {
        for m in (0..4).filter(|m| mods >> m & 1 != 0) {
            thick(c, mid(boxes[m]), mid(to), pink());
        }
    }
    // La realimentación: una vuelta por arriba y por la izquierda.
    let f = boxes[algo.feedback];
    let (l, u, k) = (f.x - 5, f.y - 5, hue::coral());
    c.rect(l, u, side * 6 / 10 + 5, 2, k);
    c.rect(l, u, 2, side * 6 / 10 + 5, k);
    c.rect(l, u + side * 6 / 10 + 5, 5, 2, k);
    c.rect(l + side * 6 / 10 + 5, u, 2, 5, k);
    let bottom = y + 3 * step.1 + side;
    for (op, r) in boxes.into_iter().enumerate() {
        for (set, name) in [(algo.x, "x"), (algo.y, "y")] {
            if set >> op & 1 != 0 {
                let cx = r.cx();
                let solid = algo.shaped >> op & 1 != 0;
                for yy in (r.y + side..bottom + 4).filter(|yy| solid || yy % 4 < 2) {
                    c.rect(cx - 1, yy, 2, 1, tok::label());
                }
                // Con las dos salidas en la misma columna, una al lado de la otra.
                let other = if name == "x" { algo.y } else { algo.x };
                let shared = (0..4).any(|o| o != op && other >> o & 1 != 0 && boxes[o].x == r.x);
                let dx = if !shared { 0 } else if name == "x" { -5 } else { 5 };
                small_c(c, cx + dx, bottom + 4, name, tok::ink());
            }
        }
    }
    for (op, &r) in boxes.iter().enumerate() {
        let out = (algo.x | algo.y) >> op & 1 != 0;
        let fill = if out { pink() } else { rose() };
        skin::round_fill(c, r, 3, fill);
        skin::round_frame(c, r, 3, pink());
        let ink = if out { skin::over(fill) } else { tok::ink() };
        match &labels {
            Some(l) => {
                small_c(c, r.cx(), r.y + 2, OP_NAMES[op], ink);
                small_c(c, r.cx(), r.y + side - 14, &l[op], ink);
            }
            None => small_c(c, r.cx(), r.y + (side - 12) / 2, OP_NAMES[op], ink),
        }
    }
    boxes
}

/// Renglones por columna de una lista de `n`: las columnas, parejas.
pub(crate) fn menu_rows(n: usize) -> usize {
    n.div_ceil(n.div_ceil(24).max(1)).max(1)
}

impl TelefemmeUi {
    pub(crate) fn zone(&mut self, r: Rect, hit: Hit) {
        self.gui.hits.push((r, hit));
    }

    /// Una tecla chica con su leyenda. Devuelve la x que sigue.
    pub(crate) fn chip(&mut self, c: &mut Canvas, x: i32, y: i32, label: &str, on: bool, hit: Hit) -> i32 {
        let r = Rect { x, y, w: text_w(label) + 10, h: 18 };
        skin::chip_label(c, r, label, on, tok::lit());
        self.zone(r, hit);
        x + r.w + 4
    }

    pub(crate) fn chip_w(&mut self, c: &mut Canvas, r: Rect, label: &str, on: bool, hit: Hit) {
        skin::chip_label(c, r, label, on, tok::lit());
        self.zone(r, hit);
    }

    /// Una perilla con su leyenda arriba y su valor abajo. Con un lock en el
    /// paso tomado, el valor va sobre rosa.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn knob(&mut self, c: &mut Canvas, p: Param, cx: i32, cy: i32, r: i32, label: &str, color: u32) {
        let value = p.show(self.value(p));
        self.knob_with(c, p, cx, cy, r, label, color, &value);
    }

    /// La misma, con el valor escrito de otra manera.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn knob_with(&mut self, c: &mut Canvas, p: Param, cx: i32, cy: i32, r: i32, label: &str, color: u32, value: &str) {
        let v = self.value(p);
        let chosen = self.gui.param == Some(p);
        let steps = p.max() as usize + 1;
        if steps <= DETENTS {
            skin::knob_steps(c, cx, cy, r, v as usize, steps, color, tok::ink());
        } else {
            skin::knob(c, cx, cy, r, v as f32 / p.max() as f32, color, tok::ink());
        }
        small_c(c, cx, cy - r - 14, label, if chosen { tok::lit() } else { tok::label_dim() });
        self.figure(c, p, cx, cy + r + 2, value);
        // La que también está en la miniatura lleva su letra.
        if let Some(k) = self.macro_of(p) {
            c.text_small(cx - r - 6, cy + r - 8, &macro_name(k).to_string(), pink());
        }
        self.zone(Rect { x: cx - r - 6, y: cy - r - 14, w: 2 * r + 12, h: 2 * r + 30 }, Hit::Param(p));
    }

    /// El número de un parámetro, centrado.
    fn figure(&mut self, c: &mut Canvas, p: Param, cx: i32, y: i32, s: &str) {
        if self.locked(p) {
            let w = small_w(s) + 6;
            c.rect(cx - w / 2, y, w, 13, pink());
            small_c(c, cx, y, s, skin::over(pink()));
        } else {
            small_c(c, cx, y, s, tok::ink());
        }
    }

    pub(crate) fn draw_window(&mut self, c: &mut Canvas, top: i32, host: &HostView) {
        self.poll();
        self.gui.playing = host.playing;
        let (w, h) = (c.w as i32, c.h as i32);
        c.rect(0, top, w, h - top, tok::back());
        self.gui.hits.clear();
        if self.gui.follow
            && let Some(pos) = self.pos(self.track)
        {
            self.gui.page = pos as usize / PAGE;
        }
        self.gui.page = self.gui.page.min(self.length(self.track).div_ceil(PAGE) - 1);
        self.step = self.step.min(self.length(self.track) - 1);

        self.draw_bar(c, top, w);
        if self.gui.view == View::Patterns {
            self.draw_patterns(c, Rect { x: 16, y: top + 36, w: w - 32, h: h - top - 62 });
        } else if self.gui.view == View::Import {
            self.draw_import(c, Rect { x: 16, y: top + 36, w: w - 32, h: h - top - 62 });
        } else {
            self.draw_tracks(c, Rect { x: 16, y: top + 34, w: w - 32, h: 58 });
            // A lo ancho, el motor y los filtros llevan dos tercios.
            let (x, full) = (16, w - 32);
            let left = (full - 8) * 645 / 1000;
            let y = top + 100;
            self.draw_syn(c, Rect { x, y, w: left, h: 196 });
            self.draw_lfo(c, Rect { x: x + left + 8, y, w: full - left - 8, h: 196 });
            let y = y + 204;
            let fltr = (left - 8) * 66 / 100;
            self.draw_filter(c, Rect { x, y, w: fltr, h: 136 });
            self.draw_amp(c, Rect { x: x + fltr + 8, y, w: left - fltr - 8, h: 136 });
            self.draw_fx(c, Rect { x: x + left + 8, y, w: full - left - 8, h: 136 });
            let y = y + 146;
            self.draw_seq(c, Rect { x: 16, y, w: w - 32, h: h - 28 - y });
        }
        self.draw_footer(c, w, h);
        if self.gui.sends {
            self.draw_sends(c, w, h);
        }
        if let Some(m) = self.gui.menu {
            self.draw_menu(c, m, w, h);
        }
    }

    fn draw_bar(&mut self, c: &mut Canvas, top: i32, w: i32) {
        c.rect(0, top, w, 28, tok::frame());
        let y = top + 5;
        c.rect(16, y + 3, 3, 11, pink());
        c.text(25, y + 1, "telefemme", tok::ink());
        let id = self.pattern_index();
        let name = self.patterns[id].name.as_str().to_string();
        let label = if name.is_empty() { format!("pattern {}", pattern_name(id)) } else { format!("{} {name}", pattern_name(id)) };
        let r = Rect { x: 110, y, w: text_w(&label).max(88) + 12, h: 18 };
        skin::screen(c, r);
        c.text(r.x + 6, r.y + 1, &label, tok::lit());
        self.zone(r, Hit::Patterns);
        let mut x = (r.x + r.w + 12).max(w * 23 / 100);
        x = self.chip(c, x, y, "<<", false, Hit::PatternStep(-1));
        x = self.chip(c, x, y, "patterns", self.gui.view == View::Patterns, Hit::Patterns);
        x = self.chip(c, x, y, ">>", false, Hit::PatternStep(1)) + 8;
        let (bank, queued) = (id / BANK, self.queued());
        let pitch = ((w - x - 400) / BANK as i32).clamp(20, 30);
        let blink = self.gui_blink();
        for n in 0..BANK {
            let of = bank * BANK + n;
            let r = Rect { x: x + n as i32 * pitch, y, w: pitch - 4, h: 18 };
            let on = of == id || (queued == Some(of) && blink);
            let dy = skin::chip(c, r, on);
            let ink = if on { tok::lit() } else if self.patterns[of].is_empty() { tok::off() } else { tok::label() };
            small_c(c, r.cx(), r.y + 3 + dy, &(n + 1).to_string(), ink);
            self.zone(r, Hit::Pattern(n));
        }
        let voices = self.shared.voices.load(std::sync::atomic::Ordering::Relaxed);
        let mut x = w - 400 + 12;
        c.text(x, y + 1, &format!("{} {voices:>2}/{VOICES}", t("tf.voices")), tok::label_dim());
        x += text_w(t("tf.voices")) + 60;
        x = self.chip(c, x, y, t("tf.keys"), self.gui.keys_mode, Hit::KeysMode);
        x = self.chip(c, x, y, "fill", self.fill, Hit::Fill);
        let r = Rect { x, y, w: text_w("midi") + 10, h: 18 };
        skin::chip_label(c, r, "midi", false, tok::lit());
        self.gui.midi_chip = r;
        tele_gfx::widgets::text_r(c, w - 12, y + 1, t("back"), tok::off());
    }

    pub(crate) fn gui_blink(&self) -> bool {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).is_ok_and(|d| d.subsec_millis() % 500 < 250)
    }

    fn draw_tracks(&mut self, c: &mut Canvas, a: Rect) {
        for i in 0..TRACKS {
            let x = a.x + a.w * i as i32 / TRACKS as i32;
            let next = a.x + a.w * (i as i32 + 1) / TRACKS as i32;
            let r = Rect { x, y: a.y, w: next - x - 4, h: a.h - 2 };
            let (selected, muted) = (i == self.track, self.mutes[i]);
            let track = std::sync::Arc::clone(&self.pat().tracks[i]);
            let used = !track.is_silent();
            skin::round_fill(c, r, 3, if selected { tok::well() } else if used { tok::key() } else { tok::panel() });
            if selected {
                skin::round_frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 4, tok::focus());
            }
            self.zone(r, Hit::Track(i));
            let tint = if muted { tok::off() } else if used { pink() } else { tok::off() };
            c.rect(r.x + 4, r.y + 5, 2, 11, tint);
            c.text(r.x + 9, r.y + 3, &format!("t{}", i + 1), if selected { tok::ink() } else { tok::label() });
            // La luz dice si suena; un clic en ella calla la pista.
            let sounding = self.shared.track_voices[i].load(std::sync::atomic::Ordering::Relaxed) > 0;
            let led = Rect { x: r.x + r.w - 13, y: r.y + 6, w: 8, h: 4 };
            if muted {
                small_c(c, r.x + r.w - 9, r.y + 2, "m", tok::alert());
            } else {
                skin::led(c, led, Some(if sounding { pink() } else { skin::mix(tok::groove(), pink(), 0.25) }));
            }
            self.zone(Rect { x: led.x - 5, y: r.y, w: 18, h: 16 }, Hit::Mute(i));
            let room = ((r.w - 12) / 8).max(1) as usize;
            let name: String = if track.name.as_str().is_empty() { "—".into() } else { track.name.as_str().to_lowercase().chars().take(room).collect() };
            c.text(r.x + 9, r.y + 19, &name, if muted { tok::off() } else if used || selected { tok::label() } else { tok::label_dim() });
            // La página que suena, en chico.
            let page = self.pos(i).map_or(0, |p| p as usize / PAGE);
            let head = self.pos(i).map(|p| p as usize % PAGE);
            for k in 0..PAGE {
                let kx = r.x + 5 + (r.w - 10) * k as i32 / PAGE as i32;
                let on = track.trigs.get(page * PAGE + k).is_some_and(|t| t.kind != TrigKind::Off);
                c.rect(kx, r.y + 37, 3, 4, if head == Some(k) { tok::go() } else if on { tint } else { tok::groove() });
            }
            let rail = Rect { x: r.x + 5, y: r.y + 47, w: r.w - 10, h: 3 };
            c.rect(rail.x, rail.y, rail.w, rail.h, tok::groove());
            let at = rail.w * track.level as i32 / 127;
            c.rect(rail.x, rail.y, at, rail.h, tint);
            c.rect(rail.x + at - 1, rail.y - 2, 3, 7, tok::ink());
            self.zone(Rect { x: rail.x, y: rail.y - 5, w: rail.w, h: 13 }, Hit::Level(i, rail));
        }
    }

    // ---------- el motor ----------

    fn draw_syn(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let y = a.y + 5;
        c.text(a.x + 8, y + 1, "fm tone", tok::ink());
        let name = self.tr().name.as_str().to_lowercase();
        let star = if self.preset_touched(self.track) { " *" } else { "" };
        let mut x = a.x + 76;
        c.text(x, y + 1, "preset", tok::label_dim());
        x += 54;
        match self.gui.naming.clone() {
            Some((Naming::Preset, typed)) => {
                let r = Rect { x, y, w: 16 * 8 + 12, h: 18 };
                skin::screen(c, r);
                let end = c.text(r.x + 6, r.y + 1, &typed, tok::lit());
                if self.gui_blink() {
                    c.rect(end, r.y + 3, 7, 12, tok::lit());
                }
                x = self.chip(c, r.x + r.w + 4, y, t("tf.save"), true, Hit::Save);
            }
            _ => {
                let label = format!("{name}{star} ▾");
                let at = Rect { x, y, w: text_w(&label) + 10, h: 18 };
                x = self.chip(c, x, y, &label, false, Hit::Open(MenuKind::Presets, at));
                x = self.chip(c, x, y, t("tf.save"), false, Hit::Save);
                x = self.chip(c, x, y, t("tf.dn.import"), false, Hit::Import);
            }
        }
        // A la derecha, la fase y la otra página.
        let phase = format!("{} {}", t("tf.phase"), Param::Phrt.show(self.value(Param::Phrt)));
        let more = if self.gui.more { "2/2" } else { "1/2" };
        let right = [(phase, false, Hit::Flip(Param::Phrt)), ("init".into(), false, Hit::Init), (more.into(), self.gui.more, Hit::More)];
        let width: i32 = right.iter().map(|r| text_w(&r.0) + 14).sum();
        x = x.max(a.x + a.w - 4 - width);
        for (label, on, hit) in right {
            x = self.chip(c, x, y, &label, on, hit);
        }

        let algo = self.value(Param::Algo) as usize;
        for i in 0..ALGORITHMS as usize {
            let r = Rect { x: a.x + 8 + (i as i32 % 2) * 40, y: a.y + 32 + (i as i32 / 2) * 39, w: 37, h: 36 };
            skin::round_fill(c, r, 3, if i == algo { rose() } else { tok::well() });
            if i == algo {
                skin::round_frame(c, r, 3, pink());
            }
            algo_icon(c, r.x + 8, r.y + 2, i, i == algo);
            self.zone(r, Hit::Set(Param::Algo, i as u8));
        }

        // El algoritmo con sus relaciones y, si hay ancho, cómo suena.
        let wide = a.w >= 860;
        let s = Rect { x: a.x + 92, y: a.y + 32, w: if wide { 176 } else { 122 }, h: 153 };
        skin::screen(c, s);
        const RATIOS: [(Param, Param); 4] = [(Param::RatC, Param::OfsC), (Param::RatA, Param::OfsA), (Param::RatB1, Param::OfsB1), (Param::RatB2, Param::OfsB2)];
        let labels = RATIOS.map(|(ratio, offset)| {
            let base: f32 = ratio.show(self.value(ratio)).parse().unwrap_or(0.0);
            format!("{:.2}", (base + (self.value(offset) as f32 - 64.0) / 64.0).max(0.0))
        });
        let spread = if PLACES[algo].iter().any(|p| p.0 == 2) { 34 } else { 56 };
        let boxes = algo_diagram(c, s.x + 12, s.y + 8, algo, 30, (spread, 34), Some(labels));
        for (r, (p, _)) in boxes.into_iter().zip(RATIOS) {
            self.zone(r, Hit::Param(p));
        }
        if wide {
            let r = Rect { x: s.x + s.w - 56, y: s.y + 8, w: 48, h: 34 };
            self.draw_wave(c, r);
        }

        // Ocho perillas y las dos envolventes.
        let kx = s.x + s.w + 30;
        let rest = a.x + a.w - 8 - kx;
        let pitch = if wide { 62 } else { 47 };
        let knobs: [(Param, &str); 8] = if self.gui.more {
            [(Param::OfsC, "ofs c"), (Param::OfsA, "ofs a"), (Param::OfsB1, "ofs b1"), (Param::OfsB2, "ofs b2"), (Param::Tune, "tune"), (Param::KeyA, "key a"), (Param::KeyB1, "key b1"), (Param::KeyB2, "key b2")]
        } else {
            [(Param::RatC, "c"), (Param::RatA, "a"), (Param::RatB1, "b1"), (Param::RatB2, "b2"), (Param::Harm, "harm"), (Param::Dtun, "dtun"), (Param::Fdbk, "fdbk"), (Param::Mix, "mix x-y")]
        };
        for (i, (p, label)) in knobs.into_iter().enumerate() {
            self.knob(c, p, kx + (i as i32 % 4) * pitch, a.y + 72 + (i as i32 / 4) * 76, if wide { 18 } else { 16 }, label, pink());
        }
        let ex = kx + 4 * pitch - 18;
        let ew = (rest - (ex - kx) - 8) / 2;
        let a_params = [Param::AtkA, Param::DecA, Param::EndA, Param::LevA, Param::DelA, Param::TrgA, Param::RstA];
        let b_params = [Param::AtkB, Param::DecB, Param::EndB, Param::LevB, Param::DelB, Param::TrgB, Param::RstB];
        for (i, (name, e)) in [("env a", a_params), ("env b", b_params)].into_iter().enumerate() {
            let r = Rect { x: ex + i as i32 * (ew + 8), y: a.y + 32, w: ew, h: 76 };
            skin::screen(c, r);
            let inner = Rect { x: r.x + 6, y: r.y + 12, w: r.w - 12, h: r.h - 16 };
            self.draw_env(c, inner, EnvShape { attack: e[0], decay: e[1], end: e[2], release: None, peak: Some(e[3]) });
            c.text_small(r.x + r.w - small_w(name) - 5, r.y + 2, name, tok::label());
            let y = r.y + r.h;
            if self.gui.more {
                self.knob(c, e[4], r.x + 24, y + 42, 15, "del", pink());
                for (k, (p, label)) in [(e[5], "trig"), (e[6], "reset")].into_iter().enumerate() {
                    let on = self.value(p) != 0;
                    self.chip_w(c, Rect { x: r.x + 54, y: y + 24 + k as i32 * 24, w: (r.w - 56).min(64), h: 18 }, label, on, Hit::Flip(p));
                }
            } else {
                for (k, p) in e[..4].iter().enumerate() {
                    self.knob(c, *p, r.x + ew * (2 * k as i32 + 1) / 8, y + 42, if wide { 15 } else { 13 }, p.label(), pink());
                }
            }
        }
    }

    /// Un ciclo y medio de lo que da el motor, con la voz de verdad.
    pub(crate) fn draw_wave(&mut self, c: &mut Canvas, r: Rect) {
        let mut values = self.tr().values;
        for p in ALL_PARAMS.into_iter().filter(|p| p.lockable()) {
            values[p as usize] = self.value(p);
        }
        if self.gui.wave.as_ref().is_none_or(|w| w.0 != values) {
            use synth::{BlockCtx, CONTROL, Lfo, Mix, NoteOn, Voice};
            // Sólo el motor: sin filtro, efectos ni modulación.
            let mut v = values;
            for p in ALL_PARAMS.into_iter().filter(|p| !matches!(p.group(), Group::Syn)) {
                v[p as usize] = p.default_value();
            }
            v[Param::Tune as usize] = TUNE_MAX;
            let mut voice = Voice::default();
            voice.start(&NoteOn::new(0, 45, 1.0, u32::MAX), &v, &EMPTY_LOCKS, &[Lfo::new(1); LFOS], None, 48_000.0);
            let mut out = Vec::with_capacity(4096);
            while out.len() < 3_000 {
                let mut mix = Mix::SILENT;
                voice.render(&mut mix, CONTROL, &BlockCtx { tempo: 120.0, level: 1.0 });
                out.extend_from_slice(&mix.main[0]);
            }
            // 110 Hz: una vuelta son 436 muestras.
            let wave = out[2_182..2_836].to_vec();
            self.gui.wave = Some((values, wave));
        }
        let Some((_, wave)) = &self.gui.wave else { return };
        let peak = wave.iter().fold(0.01f32, |a, x| a.max(x.abs()));
        let y = |i: i32| r.y + r.h / 2 - (wave[(i as usize * (wave.len() - 1)) / (r.w - 1) as usize] / peak * (r.h / 2 - 1) as f32) as i32;
        for i in 1..r.w {
            c.line(r.x + i - 1, y(i - 1), r.x + i, y(i), pink());
        }
    }

    // ---------- envolventes ----------

    /// Una envolvente con sus puntos, que se arrastran.
    pub(crate) fn draw_env(&mut self, c: &mut Canvas, r: Rect, e: EnvShape) {
        let v = |p: Param| self.value(p) as f32 / 127.0;
        // Cada tramo ocupa hasta un tercio, según su perilla.
        let parts = if e.release.is_some() { 3.6 } else { 3.0 };
        let w = (r.w - 1) as f32;
        let attack = v(e.attack) * w / parts;
        let decay = attack + 4.0 + v(e.decay) * w / parts;
        let release = e.release.map(|p| (w - 2.0 - (1.0 - v(p)) * w / parts).max(decay + 4.0));
        let hold = release.map_or(w, |x| (x - v(e.release.unwrap_or(e.attack)) * w / parts).max(decay));
        // Un nivel chico baja el dibujo, pero nunca del todo.
        let peak = e.peak.map_or(1.0, |p| 0.25 + 0.75 * v(p));
        let end = v(e.end) * peak;
        curve(c, r, true, |x| {
            let x = x * w;
            if x < attack {
                x / attack * peak
            } else if x < decay {
                let f = (x - attack) / (decay - attack);
                end + (peak - end) * (1.0 - f).powi(2)
            } else if x < hold || release.is_none() {
                end
            } else {
                let f = ((x - hold) / (release.unwrap_or(w) - hold).max(1.0)).min(1.0);
                end * (1.0 - f).powi(2)
            }
        });
        let at = |x: f32, y: f32| (r.x + x as i32, r.y + r.h - 1 - (y * (r.h - 2) as f32) as i32);
        let mut points = vec![(at(attack, peak), Some(e.attack), e.peak), (at(decay, end), Some(e.decay), Some(e.end))];
        if let (Some(p), Some(x)) = (e.release, release) {
            points.push((at(x, 0.0), Some(p), None));
        }
        for ((x, y), across, up) in points {
            handle(c, x, y, tok::ink());
            self.zone(Rect { x: x - 7, y: y - 7, w: 15, h: 15 }, Hit::Point(across, up));
        }
    }

    // ---------- LFO ----------

    fn draw_lfo(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let n = self.gui.lfo;
        let p = |f: usize| ALL_PARAMS[lfo(n, f)];
        let y = a.y + 5;
        c.text(a.x + 8, y + 1, "lfo", tok::ink());
        let mut x = a.x + 40;
        for k in 0..LFOS {
            let r = Rect { x, y, w: 18, h: 18 };
            self.chip_w(c, r, &(k + 1).to_string(), k == n, Hit::Lfo(k));
            // Un punto en los que mueven algo.
            if self.value(ALL_PARAMS[lfo(k, LFO_DEST)]) != 0 {
                c.rect(r.x + 13, r.y + 2, 3, 3, pink());
            }
            x += 22;
        }
        let dest = self.value(p(LFO_DEST));
        let label = format!("→ {} ▾", if dest == 0 { t("tf.no_dest").to_string() } else { p(LFO_DEST).show(dest) });
        let w = text_w(&label) + 10;
        let at = Rect { x: a.x + a.w - 8 - w, y, w, h: 18 };
        skin::chip_label(c, at, &label, false, tok::lit());
        if dest != 0 {
            c.text(at.x + 5, at.y, &label, pink());
        }
        self.zone(at, Hit::Open(MenuKind::Dest(n), at));

        let sw = (a.w * 42 / 100).min(a.w - 262);
        let s = Rect { x: a.x + 8, y: a.y + 32, w: sw, h: 76 };
        skin::screen(c, s);
        let (wave, mode) = (self.value(p(LFO_WAVE)), self.value(p(LFO_MODE)));
        self.draw_lfo_wave(c, Rect { x: s.x + 6, y: s.y + 6, w: s.w - 12, h: s.h - 12 }, n);

        let cx = s.x + s.w + 10;
        let cw = (a.x + a.w - 8 - cx + 4) / 4;
        for (i, name) in LFO_WAVES.iter().enumerate() {
            let r = Rect { x: cx + (i as i32 % 4) * cw, y: a.y + 34 + (i as i32 / 4) * 22, w: cw - 4, h: 18 };
            self.chip_w(c, r, name, wave as usize == i, Hit::Set(p(LFO_WAVE), i as u8));
        }
        let cw = (a.x + a.w - 8 - cx + 4) / 5;
        for (i, name) in LFO_MODES.iter().enumerate() {
            let r = Rect { x: cx + i as i32 * cw, y: a.y + 86, w: cw - 4, h: 18 };
            self.chip_w(c, r, name, mode as usize == i, Hit::Set(p(LFO_MODE), i as u8));
        }
        let pitch = (a.w - 16) / 5;
        for (i, f) in [LFO_SPD, LFO_MULT, LFO_FADE, LFO_PHASE, LFO_DEPTH].into_iter().enumerate() {
            let label = if f == LFO_PHASE && wave == 6 { "slew" } else { p(f).label() };
            self.knob(c, p(f), a.x + 8 + pitch / 2 + i as i32 * pitch, a.y + 148, 18, label, pink());
        }
    }

    /// Dos vueltas del LFO `n`, del alto de su profundidad. Los modos que
    /// paran se quedan donde terminan.
    pub(crate) fn draw_lfo_wave(&self, c: &mut Canvas, r: Rect, n: usize) {
        let v = |f: usize| self.value(ALL_PARAMS[lfo(n, f)]);
        let (wave, shift, mode) = (v(LFO_WAVE), v(LFO_PHASE), v(LFO_MODE));
        let depth = (v(LFO_DEPTH) as f32 - 64.0) / 64.0;
        let size = (0.25 + 0.75 * depth.abs()) * if depth < 0.0 { -1.0 } else { 1.0 };
        c.rect(r.x, r.y + r.h / 2, r.w, 1, skin::glass(0.18));
        curve(c, r, false, |x| {
            let mut l = synth::Lfo::new(11);
            let turns = x * 2.0;
            for _ in 0..turns as usize {
                l.advance(1.0, 1.0);
            }
            l.advance(turns.fract(), 1.0);
            0.5 + 0.48 * size * l.shape(wave, shift as f32, if mode >= 3 { mode } else { 0 })
        });
    }

    // ---------- filtro, amplitud y efectos ----------

    fn draw_filter(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let y = a.y + 5;
        c.text(a.x + 8, y + 1, t("tf.filter"), tok::ink());
        let four = self.value(Param::Filt) != 0;
        let x = a.x + 16 + text_w(t("tf.filter"));
        let x = self.chip(c, x, y, "multi", !four, Hit::Set(Param::Filt, 0));
        self.chip(c, x, y, "lp4", four, Hit::Set(Param::Filt, 1));
        let post = PRE_POST[self.value(Param::Bwrt) as usize];
        let label = format!("b-w {post}");
        let x = a.x + a.w - 8 - text_w(&label) - 10;
        self.chip(c, x, y, &label, false, Hit::Flip(Param::Bwrt));
        let reset = self.value(Param::Frst) != 0;
        self.chip(c, x - 54, y, "reset", reset, Hit::Flip(Param::Frst));

        // La curva, con sus tres manijas: el corte, BASE y WDTH.
        let s = Rect { x: a.x + 8, y: a.y + 30, w: (a.w * 45 / 100).min(a.w - 296), h: 98 };
        skin::screen(c, s);
        let inner = Rect { x: s.x + 6, y: s.y + 6, w: s.w - 12, h: s.h - 12 };
        let v = |p: Param| self.value(p) as f32;
        let (freq, reso, kind, base, width) = (v(Param::Freq), v(Param::Reso), v(Param::Type), v(Param::Base), v(Param::Wdth));
        let high = (base + width).min(127.0);
        // De -30 a +18 dB.
        let level = |g: f32| ((20.0 * g.max(1e-4).log10() + 30.0) / 48.0).clamp(0.0, 1.0);
        let gain = |x: f32| {
            let hz = synth::cutoff_hz(x * 127.0);
            let mut g = synth::filter_gain(four, kind, freq, reso, hz);
            let side = |cut: f32, up: bool| {
                let w = hz / synth::edge_hz(cut);
                (if up { w } else { 1.0 }) / (1.0 + w * w).sqrt()
            };
            if base > 0.0 {
                g *= side(base, true);
            }
            if width < 127.0 {
                g *= side(high, false);
            }
            level(g)
        };
        curve(c, inner, true, gain);
        let at = |x: f32| inner.x + (x / 127.0 * (inner.w - 1) as f32) as i32;
        let aqua = hue::aqua();
        for (x, p, name) in [(at(base), Param::Base, "base"), (at(high), Param::Wdth, "wdth")] {
            for yy in (inner.y..inner.y + inner.h).filter(|yy| yy % 4 < 2) {
                c.rect(x, yy, 1, 1, aqua);
            }
            let left = p == Param::Wdth;
            c.text_small(if left { x - small_w(name) - 4 } else { x + 4 }, inner.y - 2, name, aqua);
            self.zone(Rect { x: x - 6, y: inner.y, w: 13, h: inner.h }, Hit::Point(Some(p), None));
        }
        let (fx, fy) = (at(freq), inner.y + inner.h - 1 - (gain(freq / 127.0) * (inner.h - 2) as f32) as i32);
        handle(c, fx, fy, tok::ink());
        self.zone(Rect { x: fx - 9, y: fy - 9, w: 19, h: 19 }, Hit::Point(Some(Param::Freq), Some(Param::Reso)));

        // La envolvente, con sus cuatro números.
        let right = 3 * 46;
        let e = Rect { x: s.x + s.w + 12, y: a.y + 34, w: a.x + a.w - 8 - right - (s.x + s.w + 24), h: 50 };
        self.draw_env(c, e, EnvShape { attack: Param::Fatk, decay: Param::Fdec, end: Param::Fsus, release: Some(Param::Frel), peak: None });
        for (i, p) in [Param::Fatk, Param::Fdec, Param::Fsus, Param::Frel].into_iter().enumerate() {
            let cell = Rect { x: e.x + e.w * i as i32 / 4, y: e.y + 54, w: e.w / 4, h: 36 };
            self.number(c, cell, p);
        }
        let kx = a.x + a.w - 8 - right + 23;
        for (i, (p, label)) in [(Param::Freq, "freq"), (Param::Reso, "reso"), (Param::Type, "type"), (Param::Fenv, "env"), (Param::Fkey, "key"), (Param::Fdel, "del")].into_iter().enumerate() {
            if p == Param::Type && four {
                continue;
            }
            self.knob(c, p, kx + (i as i32 % 3) * 46, a.y + 54 + (i as i32 / 3) * 52, 12, label, pink());
        }
    }

    /// Un parámetro como número que se arrastra, con una raya de cuánto es.
    fn number(&mut self, c: &mut Canvas, r: Rect, p: Param) {
        let v = self.value(p);
        let chosen = self.gui.param == Some(p);
        small_c(c, r.cx(), r.y, p.label(), if chosen { tok::lit() } else { tok::label_dim() });
        self.figure(c, p, r.cx(), r.y + 13, &p.show(v));
        let rail = Rect { x: r.x + 3, y: r.y + 28, w: r.w - 6, h: 3 };
        c.rect(rail.x, rail.y, rail.w, rail.h, tok::groove());
        c.rect(rail.x, rail.y, rail.w * v as i32 / p.max().max(1) as i32, rail.h, pink());
        self.zone(r, Hit::Param(p));
    }

    fn draw_amp(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let y = a.y + 5;
        c.text(a.x + 8, y + 1, "amp", tok::ink());
        let ahd = self.value(Param::Mode) != 0;
        let x = self.chip(c, a.x + 40, y, "adsr", !ahd, Hit::Set(Param::Mode, 0));
        self.chip(c, x, y, "ahd", ahd, Hit::Set(Param::Mode, 1));
        let reset = self.value(Param::Arst) != 0;
        self.chip(c, a.x + a.w - 58, y, "reset", reset, Hit::Flip(Param::Arst));
        let right = 3 * 44;
        let s = Rect { x: a.x + 8, y: a.y + 30, w: a.w - right - 20, h: 98 };
        skin::screen(c, s);
        let inner = Rect { x: s.x + 6, y: s.y + 8, w: s.w - 12, h: s.h - 14 };
        if ahd {
            self.draw_ahd(c, inner);
        } else {
            self.draw_env(c, inner, EnvShape { attack: Param::Atk, decay: Param::Dec, end: Param::Sus, release: Some(Param::Rel), peak: None });
        }
        let knobs = if ahd { [Some(Param::Atk), Some(Param::Hold), Some(Param::Dec), None, Some(Param::Vol), Some(Param::Pan)] } else { [Some(Param::Atk), Some(Param::Dec), Some(Param::Sus), Some(Param::Rel), Some(Param::Vol), Some(Param::Pan)] };
        for (i, p) in knobs.into_iter().enumerate() {
            if let Some(p) = p {
                self.knob(c, p, s.x + s.w + 26 + (i as i32 % 3) * 44, a.y + 54 + (i as i32 / 3) * 52, 12, p.label(), pink());
            }
        }
    }

    pub(crate) fn draw_ahd(&mut self, c: &mut Canvas, r: Rect) {
        let v = |p: Param| self.value(p) as f32 / 127.0;
        let w = (r.w - 1) as f32;
        let attack = v(Param::Atk) * w / 3.2;
        let hold = attack + 3.0 + v(Param::Hold) * w / 3.2;
        let decay = hold + 3.0 + v(Param::Dec) * w / 3.2;
        curve(c, r, true, |x| {
            let x = x * w;
            if x < attack { x / attack } else if x < hold { 1.0 } else { (1.0 - (x - hold) / (decay - hold)).max(0.0).powi(2) }
        });
        for (x, y, p) in [(attack, r.y, Param::Atk), (hold, r.y, Param::Hold), (decay, r.y + r.h - 1, Param::Dec)] {
            let x = r.x + x as i32;
            handle(c, x, y, tok::ink());
            self.zone(Rect { x: x - 7, y: y - 7, w: 15, h: 15 }, Hit::Point(Some(p), None));
        }
    }

    fn draw_fx(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let y = a.y + 5;
        c.text(a.x + 8, y + 1, "fx", tok::ink());
        let half = a.w / 2;
        let pitch = (half - 12) / 3;
        for (i, (p, route)) in [(Param::Over, Some(Param::Odrt)), (Param::Bits, None), (Param::Srr, Some(Param::Srrt))].into_iter().enumerate() {
            let cx = a.x + 8 + pitch / 2 + i as i32 * pitch;
            self.knob(c, p, cx, a.y + 60, 17, p.label(), pink());
            if let Some(route) = route {
                let r = Rect { x: cx - 23, y: a.y + 110, w: 46, h: 18 };
                let v = self.value(route);
                self.chip_w(c, r, PRE_POST[v as usize], false, Hit::Flip(route));
            }
        }
        c.rect(a.x + half, a.y + 12, 1, a.h - 24, skin::rule());
        let x = a.x + half + 10;
        c.text(x, y + 1, t("tf.sends"), tok::ink());
        let label = t("tf.edit");
        self.chip(c, a.x + a.w - 18 - text_w(label), y, label, self.gui.sends, Hit::SendsEdit);
        for (i, p) in [Param::SndD, Param::SndR, Param::SndC].into_iter().enumerate() {
            self.knob(c, p, x + pitch / 2 + i as i32 * pitch, a.y + 60, 17, p.label(), hue::aqua());
        }
        c.text_small(x, a.y + 113, t("tf.shared"), tok::off());
    }

    // ---------- hojas ----------

    /// Los efectos de envío: del pattern, para todas las pistas.
    fn draw_sends(&mut self, c: &mut Canvas, w: i32, h: i32) {
        const GROUPS: [(&str, &[Send]); 3] = [
            ("delay", &[Send::DelTime, Send::DelWidth, Send::DelFdbk, Send::DelHp, Send::DelLp, Send::DelRev, Send::DelVol]),
            ("reverb", &[Send::RevPre, Send::RevDec, Send::RevFreq, Send::RevDamp, Send::RevHp, Send::RevLp, Send::RevVol]),
            ("chorus", &[Send::ChoDepth, Send::ChoSpd, Send::ChoHp, Send::ChoWidth, Send::ChoDel, Send::ChoRev, Send::ChoVol]),
        ];
        let r = Rect { x: w / 2 - 300, y: (h / 2 - 190).max(40), w: 600, h: 352 };
        skin::sheet(c, r);
        self.zone(r, Hit::Sheet);
        c.text(r.x + 12, r.y + 7, &format!("{} · {}", t("tf.sends"), pattern_name(self.pattern_index())), tok::ink());
        // El volumen de todo el pattern, aparte.
        let side = Rect { x: r.x + r.w - 88, y: r.y + 30, w: 82, h: 314 };
        skin::panel(c, side);
        self.send_knob(c, Send::Level, side.cx(), side.y + 156, pink());
        for (i, (name, list)) in GROUPS.into_iter().enumerate() {
            let p = Rect { x: r.x + 6, y: r.y + 30 + i as i32 * 106, w: r.w - 98, h: 102 };
            skin::panel(c, p);
            c.text(p.x + 8, p.y + 6, name, tok::label());
            if i == 0 {
                let on = self.pat().sends[Send::DelPing as usize] >= 64;
                self.chip(c, p.x + 8, p.y + 30, "ping", on, Hit::SendFlip(Send::DelPing));
            }
            for (k, &s) in list.iter().enumerate() {
                self.send_knob(c, s, p.x + 100 + k as i32 * 58, p.y + 50, hue::aqua());
            }
        }
    }

    fn send_knob(&mut self, c: &mut Canvas, s: Send, cx: i32, cy: i32, color: u32) {
        let v = self.pat().sends[s as usize];
        skin::knob(c, cx, cy, 17, v as f32 / 127.0, color, tok::ink());
        small_c(c, cx, cy - 31, s.label(), tok::label_dim());
        let value = if s == Send::DelTime {
            // En figuras: 16avos.
            let steps = delay_steps(v);
            if steps.fract() == 0.0 { format!("{steps}/16") } else { format!("{steps:.2}/16") }
        } else {
            v.to_string()
        };
        small_c(c, cx, cy + 19, &value, tok::ink());
        self.zone(Rect { x: cx - 24, y: cy - 31, w: 48, h: 64 }, Hit::SendKnob(s));
    }

    fn draw_menu(&mut self, c: &mut Canvas, m: Menu, w: i32, h: i32) {
        let items = self.menu_items(m.kind);
        let rows = menu_rows(items.len());
        let cols = items.len().div_ceil(rows);
        // La de las perillas dice arriba qué se está asignando.
        let title = match m.kind {
            MenuKind::Macro(p) => t("tt.macro_pick").replace("{param}", &p.full_label()),
            _ => String::new(),
        };
        let head = if title.is_empty() { 0 } else { 20 };
        let cw = items.iter().chain([&title]).map(|s| text_w(s)).max().unwrap_or(0) + 16;
        let fit = ((w - 24) / cw).max(1) as usize;
        // La columna del cursor siempre a la vista, salvo que se haya corrido la lista.
        let last = cols.saturating_sub(fit);
        let scroll = m.scroll.min(last).max((m.cursor / rows + 1).saturating_sub(fit).min(if m.scroll > 0 { 0 } else { last }));
        let shown = cols.min(fit);
        let (bw, bh) = (shown as i32 * cw + 8, head + rows as i32 * 18 + 8);
        let r = Rect { x: m.at.x.min(w - bw - 8).max(4), y: if m.at.y + 20 + bh < h - 4 { m.at.y + 20 } else { (h - bh - 8).max(4) }, w: bw, h: bh };
        skin::sheet(c, r);
        self.zone(r, Hit::Sheet);
        c.text(r.x + 10, r.y + 4, &title, tok::ink());
        for (i, item) in items.iter().enumerate() {
            let (col, row) = (i / rows, (i % rows) as i32);
            if col < scroll || col >= scroll + shown {
                continue;
            }
            let z = Rect { x: r.x + 4 + (col - scroll) as i32 * cw, y: r.y + 4 + head + row * 18, w: cw, h: 18 };
            let ink = skin::row(c, z, i == m.cursor);
            c.text(z.x + 6, z.y + 1, item, ink);
            self.zone(z, Hit::MenuItem(i));
        }
    }

    fn draw_footer(&mut self, c: &mut Canvas, w: i32, h: i32) {
        skin::footer(c, Rect { x: 4, y: h - 19, w: w - 8, h: 17 });
        if let Some(ask) = self.ask_text() {
            c.text(12, h - 18, &ask, hue::sun());
        } else if self.gui.naming.is_some() {
            c.text(12, h - 18, t("tf.hint.name"), hue::sun());
        } else if !self.message.is_empty() {
            c.text(12, h - 18, &self.message, tok::label());
        } else {
            let hint = match (self.gui.view, self.gui.tab) {
                (View::Patterns, _) => "tf.hint.patterns",
                (View::Import, _) => "tf.hint.import",
                (_, Tab::Roll) => "tf.hint.roll",
                _ => "tf.hint.step",
            };
            c.text(12, h - 18, &t(hint).replace("{cmd}", tele_ui::COMMAND_LABEL), tok::label_dim());
        }
    }
}

/// Las perillas de una envolvente.
pub(crate) struct EnvShape {
    pub attack: Param,
    pub decay: Param,
    /// Dónde queda: END o SUS.
    pub end: Param,
    pub release: Option<Param>,
    /// El nivel del operador.
    pub peak: Option<Param>,
}

// El orden de las cajas del diagrama es el de los operadores del motor.
const _: () = assert!(OP_C == 0 && OP_A == 1 && OP_B1 == 2 && OP_B2 == 3);
