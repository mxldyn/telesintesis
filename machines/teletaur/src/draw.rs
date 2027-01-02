//! El dibujo de la ventana: la barra y todo el sonido a la vista, en el orden
//! en el que pasa la señal (osciladores, mezcla, filtro, envolventes, LFO y
//! salida). Se acomoda al tamaño: de 1200 × 800 píxeles para arriba.

use crate::gui::{Hit, Menu, MenuKind, Naming, Tab, View};
use crate::model::*;
use crate::synth;
use crate::ui::TeletaurUi;
use tele_gfx::Canvas;
use tele_gfx::skin::{self, hue, tok};
use tele_gfx::widgets::{Rect, small_c, small_w, text_c, text_r, text_w};
use tele_ui::HostView;
use tele_ui::i18n::t;

/// Un parámetro con hasta estos valores se dibuja con una muesca por valor.
const DETENTS: usize = 24;
/// El alto de los paneles del sonido para el que están pensadas sus medidas.
const TALL: i32 = 410;
/// Las envolventes: ataque, caída, sostén y final.
const FENV: [Param; 4] = [Param::Fatk, Param::Fdec, Param::Fsus, Param::Frel];
const AENV: [Param; 4] = [Param::Atk, Param::Dec, Param::Sus, Param::Rel];

/// El color de la máquina.
pub(crate) fn coral() -> u32 {
    hue::coral()
}

/// El coral apagado: un relleno que todavía deja leer.
pub(crate) fn ember() -> u32 {
    skin::mix(tok::screen(), coral(), 0.22)
}

/// Una curva de izquierda a derecha, con lo de abajo relleno.
fn curve(c: &mut Canvas, r: Rect, filled: bool, y: impl Fn(f32) -> f32) {
    let at = |i: i32| r.y + r.h - 1 - (y(i as f32 / (r.w - 1).max(1) as f32).clamp(0.0, 1.0) * (r.h - 2) as f32).round() as i32;
    let mut last = at(0);
    for i in 0..r.w {
        let now = at(i);
        if filled {
            c.rect(r.x + i, now, 1, r.y + r.h - now, ember());
        }
        let (top, bottom) = (last.min(now), last.max(now));
        c.rect(r.x + i, top, 1, bottom - top + 2, coral());
        last = now;
    }
}

/// Un punto que se agarra.
fn handle(c: &mut Canvas, x: i32, y: i32, color: u32) {
    c.rect(x - 2, y - 2, 5, 5, color);
}

/// La flecha de un slide, centrada.
pub(crate) fn arrow(c: &mut Canvas, x: i32, y: i32, color: u32) {
    c.rect(x - 5, y, 10, 2, color);
    for k in 0..4 {
        c.rect(x + 4 - k, y - k, 1, 2, color);
        c.rect(x + 4 - k, y + k, 1, 2, color);
    }
}

/// La perilla grande, con sus marcas alrededor.
pub(crate) fn big_knob(c: &mut Canvas, cx: i32, cy: i32, r: i32, v: f32) {
    for i in 0..=20 {
        let a = (135.0 + 270.0 * i as f32 / 20.0).to_radians();
        let (sin, cos) = a.sin_cos();
        let (from, to) = (r as f32 + 4.0, r as f32 + if i % 5 == 0 { 13.0 } else { 8.0 });
        let at = |d: f32| (cx + (cos * d).round() as i32, cy + (sin * d).round() as i32);
        let ((x0, y0), (x1, y1)) = (at(from), at(to));
        c.line(x0, y0, x1, y1, if i as f32 / 20.0 <= v { coral() } else { tok::edge() });
    }
    skin::knob(c, cx, cy, r, v, coral(), tok::ink());
}

/// Renglones por columna de una lista de `n`: las columnas, parejas.
pub(crate) fn menu_rows(n: usize) -> usize {
    n.div_ceil(n.div_ceil(24).max(1)).max(1)
}

/// El lugar `i` de `n` iguales a lo ancho de `r`: su centro.
fn slot(r: Rect, i: usize, n: usize) -> i32 {
    r.x + r.w * (2 * i as i32 + 1) / (2 * n as i32)
}

impl TeletaurUi {
    pub(crate) fn zone(&mut self, r: Rect, hit: Hit) {
        self.gui.hits.push((r, hit));
    }

    /// Una tecla chica con su leyenda. Devuelve la x que sigue.
    pub(crate) fn chip(&mut self, c: &mut Canvas, x: i32, y: i32, label: &str, on: bool, hit: Hit) -> i32 {
        let r = Rect { x, y, w: text_w(label) + 10, h: 18 };
        self.chip_w(c, r, label, on, hit);
        x + r.w + 4
    }

    pub(crate) fn chip_w(&mut self, c: &mut Canvas, r: Rect, label: &str, on: bool, hit: Hit) {
        skin::chip_label(c, r, label, on, tok::lit());
        self.zone(r, hit);
    }

    /// Las opciones de un parámetro, una tecla cada una, a lo ancho de `r`.
    /// Las que no entran con la letra grande van con la chica.
    fn options(&mut self, c: &mut Canvas, r: Rect, p: Param, names: &[&'static str], cols: usize) {
        let now = self.value(p) as usize;
        for (i, name) in names.iter().enumerate() {
            let w = (r.w + 4) / cols as i32;
            let cell = Rect { x: r.x + (i % cols) as i32 * w, y: r.y + (i / cols) as i32 * 22, w: w - 4, h: 18 };
            self.small_chip(c, cell, option_name(name), now == i, Hit::Set(p, i as u8));
        }
        if self.locked(p) {
            c.rect(r.x, r.y + 19 + 22 * ((names.len() - 1) / cols) as i32, r.w, 2, coral());
        }
    }

    /// Una tecla de ancho fijo: si la leyenda no entra, con la letra chica.
    fn small_chip(&mut self, c: &mut Canvas, r: Rect, label: &str, on: bool, hit: Hit) {
        if text_w(label) + 4 <= r.w {
            return self.chip_w(c, r, label, on, hit);
        }
        let dy = skin::chip(c, r, on);
        small_c(c, r.cx(), r.y + 3 + dy, label, if on { tok::lit() } else { tok::label() });
        self.zone(r, hit);
    }

    /// Una perilla con su leyenda arriba y su valor abajo. Con un lock en el
    /// paso tomado, el valor va sobre coral.
    fn knob(&mut self, c: &mut Canvas, p: Param, cx: i32, cy: i32, r: i32) {
        let v = self.value(p);
        let steps = p.max() as usize + 1;
        if steps <= DETENTS {
            skin::knob_steps(c, cx, cy, r, v as usize, steps, coral(), tok::ink());
        } else {
            skin::knob(c, cx, cy, r, v as f32 / p.max() as f32, coral(), tok::ink());
        }
        small_c(c, cx, cy - r - 14, p.name(), if self.gui.param == Some(p) { tok::lit() } else { tok::label_dim() });
        let value = self.shown(p, v);
        self.figure(c, p, cx, cy + r + 2, &value);
        self.letter(c, p, cx + r + 3, cy - r - 4);
        self.zone(Rect { x: cx - r - 6, y: cy - r - 14, w: 2 * r + 12, h: 2 * r + 30 }, Hit::Param(p));
    }

    /// El que también está en la miniatura lleva la letra de su perilla.
    fn letter(&self, c: &mut Canvas, p: Param, x: i32, y: i32) {
        if let Some(k) = self.macro_of(p) {
            c.text_small(x, y, &macro_name(k).to_string(), coral());
        }
    }

    /// El número de un parámetro, centrado.
    fn figure(&mut self, c: &mut Canvas, p: Param, cx: i32, y: i32, s: &str) {
        if self.locked(p) {
            let w = small_w(s) + 6;
            c.rect(cx - w / 2, y, w, 13, coral());
            small_c(c, cx, y, s, skin::over(coral()));
        } else {
            small_c(c, cx, y, s, tok::ink());
        }
    }

    /// Un número suelto que se arrastra, en su ventanita.
    fn number_chip(&mut self, c: &mut Canvas, r: Rect, p: Param, label: &str) {
        skin::screen(c, r);
        text_c(c, r.cx(), r.y + 1, label, if self.locked(p) { coral() } else { tok::lit() });
        self.zone(r, Hit::Param(p));
    }

    pub(crate) fn draw_window(&mut self, c: &mut Canvas, top: i32, host: &HostView) {
        self.poll();
        self.gui.playing = host.playing;
        let (w, h) = (c.w as i32, c.h as i32);
        c.rect(0, top, w, h - top, tok::back());
        self.gui.hits.clear();
        self.follow_page();
        self.draw_bar(c, top, w);
        let y = top + 34;
        if self.gui.view == View::Patterns {
            self.draw_patterns(c, Rect { x: 16, y, w: w - 32, h: h - 26 - y });
        } else {
            // Lo que sobra de alto se reparte entre el sonido y la secuencia.
            let tall = (TALL + (h - 900) / 2).clamp(356, 470);
            self.draw_sound(c, Rect { x: 16, y, w: w - 32, h: tall });
            self.draw_seq(c, Rect { x: 16, y: y + tall + 4, w: w - 32, h: h - 28 - (y + tall + 4) });
        }
        self.draw_footer(c, w, h);
        if let Some(m) = self.gui.menu {
            self.draw_menu(c, m, w, h);
        }
    }

    /// La página a la vista y el cursor, adentro del pattern.
    pub(crate) fn follow_page(&mut self) {
        if self.gui.follow
            && let Some(pos) = self.pos()
        {
            self.gui.page = pos as usize / PAGE;
        }
        self.gui.page = self.gui.page.min(self.length().div_ceil(PAGE) - 1);
        self.step = self.step.min(self.length() - 1);
    }

    fn draw_bar(&mut self, c: &mut Canvas, top: i32, w: i32) {
        c.rect(0, top, w, 28, tok::frame());
        let y = top + 5;
        c.rect(16, y + 3, 3, 11, coral());
        c.text(25, y + 1, "teletaur", tok::ink());
        let id = self.pattern_index();
        let name = self.patterns[id].name.as_str().to_string();
        let label = if name.is_empty() { pattern_name(id) } else { format!("{} {name}", pattern_name(id)) };
        let r = Rect { x: 106, y, w: text_w(&label) + 12, h: 18 };
        skin::screen(c, r);
        c.text(r.x + 6, r.y + 1, &label, tok::lit());
        self.zone(r, Hit::Patterns);
        let mut x = r.x + r.w + 14;
        if w >= 1400 {
            c.text(x, y + 1, "preset", tok::label_dim());
            x += 54;
        }
        x = self.draw_preset(c, x, y);

        // A la derecha: el teclado, el fill y de dónde la tocan.
        let back = if w >= 1400 { text_w(t("back")) + 12 } else { 0 };
        let channel = format!("{} ▾", crate::gui::channel_label(self.channel));
        let midi = text_w("midi") + 10;
        let right = [t("tf.keys"), "fill"].iter().map(|s| text_w(s) + 14).sum::<i32>() + midi + 2 + text_w(&channel) + 10;
        let end = w - 16 - back - right;
        let mut rx = self.chip(c, end, y, t("tf.keys"), self.gui.keys_mode, Hit::KeysMode);
        rx = self.chip(c, rx, y, "fill", self.fill, Hit::Fill);
        let r = Rect { x: rx, y, w: midi, h: 18 };
        skin::chip_label(c, r, "midi", false, tok::lit());
        self.gui.midi_chip = r;
        let at = Rect { x: rx + midi + 2, y, w: text_w(&channel) + 10, h: 18 };
        self.chip_w(c, at, &channel, false, Hit::Open(MenuKind::Channel, at));
        if back > 0 {
            text_r(c, w - 12, y + 1, t("back"), tok::off());
        }

        // Y en el medio, los patterns del banco.
        x = x.max(w * 29 / 100) + 4;
        x = self.chip(c, x, y, "<<", false, Hit::PatternStep(-1));
        x = self.chip(c, x, y, "patterns", self.gui.view == View::Patterns, Hit::Patterns);
        x = self.chip(c, x, y, ">>", false, Hit::PatternStep(1)) + 6;
        let (bank, queued, blink) = (id / BANK, self.queued(), self.gui_blink());
        let pitch = ((end - 8 - x) / BANK as i32).clamp(18, 30);
        for n in 0..BANK {
            let of = bank * BANK + n;
            let r = Rect { x: x + n as i32 * pitch, y, w: pitch - 3, h: 18 };
            let on = of == id || (queued == Some(of) && blink);
            let dy = skin::chip(c, r, on);
            let ink = if on { tok::lit() } else if self.patterns[of].is_empty() { tok::off() } else { tok::label() };
            small_c(c, r.cx(), r.y + 3 + dy, &(n + 1).to_string(), ink);
            self.zone(r, Hit::Pattern(n));
        }
    }

    /// El preset del pattern, o el nombre que se le está poniendo.
    fn draw_preset(&mut self, c: &mut Canvas, x: i32, y: i32) -> i32 {
        if let Some((Naming::Preset, typed)) = self.gui.naming.clone() {
            let r = Rect { x, y, w: 16 * 8 + 12, h: 18 };
            skin::screen(c, r);
            let end = c.text(r.x + 6, r.y + 1, &typed, tok::lit());
            if self.gui_blink() {
                c.rect(end, r.y + 3, 7, 12, tok::lit());
            }
            return self.chip(c, r.x + r.w + 4, y, t("tf.save"), true, Hit::Save);
        }
        let label = format!("{}{} ▾", self.pat().sound.as_str().to_lowercase(), if self.preset_touched() { " *" } else { "" });
        let at = Rect { x, y, w: text_w(&label) + 10, h: 18 };
        let x = self.chip(c, x, y, &label, false, Hit::Open(MenuKind::Presets, at));
        self.chip(c, x, y, t("tf.save"), false, Hit::Save)
    }

    pub(crate) fn gui_blink(&self) -> bool {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).is_ok_and(|d| d.subsec_millis() % 500 < 250)
    }

    // ---------- el sonido ----------

    fn draw_sound(&mut self, c: &mut Canvas, a: Rect) {
        // Lo mínimo de cada panel, y cómo se reparten lo que sobra.
        const WIDTHS: [(i32, i32); 5] = [(284, 34), (116, 34), (278, 126), (288, 30), (186, 32)];
        let extra = (a.w - 16 - WIDTHS.iter().map(|p| p.0).sum::<i32>()).max(0);
        let shared: i32 = WIDTHS.iter().map(|p| p.1).sum();
        let mut x = a.x;
        let [osc, mix, filter, envs, side] = WIDTHS.map(|(min, part)| {
            let r = Rect { x, w: min + extra * part / shared, ..a };
            x += r.w + 4;
            r
        });
        // El último llega hasta el borde.
        let side = Rect { w: a.x + a.w - side.x, ..side };
        self.draw_osc(c, osc);
        self.draw_mix(c, mix);
        self.draw_filter(c, filter);
        self.draw_envs(c, envs);
        let high = a.h * 246 / TALL;
        self.draw_lfo(c, Rect { h: high, ..side });
        self.draw_out(c, Rect { y: side.y + high + 4, h: a.h - high - 4, ..side });
    }

    fn draw_osc(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let at = |v: i32| a.y + v * a.h / TALL;
        let inner = Rect { x: a.x + 8, w: a.w - 16, ..a };
        c.text(inner.x, a.y + 6, t("ta.osc"), tok::label());
        self.chip(c, a.x + a.w - 50, a.y + 5, "init", false, Hit::Init);
        for (i, (p, name)) in [(Param::Wav1, "vco 1"), (Param::Wav2, "vco 2")].into_iter().enumerate() {
            let w = (inner.w - 4) / 2;
            let s = Rect { x: inner.x + i as i32 * (w + 4), y: at(30), w, h: at(110) - at(30) };
            skin::screen(c, s);
            let shape = self.value(p) as f32 / 127.0;
            curve(c, Rect { x: s.x + 9, y: s.y + 22, w: s.w - 18, h: s.h - 32 }, false, |x| 0.5 + 0.48 * synth::plain_osc((x * 3.0).fract(), shape));
            c.text_small(s.x + 6, s.y + 4, name, tok::label());
            self.zone(s, Hit::Param(p));
        }
        for (i, p) in [Param::Wav1, Param::Wav2, Param::Tun2, Param::Fin2].into_iter().enumerate() {
            self.knob(c, p, slot(inner, i, 4), at(150), 17);
        }
        // El sub y los sincronismos.
        let (left, room) = (inner.x + 40, inner.w - 40);
        let (y, half) = (at(196), room * 6 / 10);
        c.text(inner.x, y + 1, "sub", tok::label_dim());
        self.options(c, Rect { x: left, y, w: half - 4, h: 18 }, Param::Subw, &SUB_WAVES, 2);
        self.options(c, Rect { x: left + half, y, w: room - half, h: 18 }, Param::Subo, &SUB_OCTAVES, 2);
        let y = at(222);
        c.text(inner.x, y + 1, "sync", tok::label_dim());
        for (i, p) in [Param::Hsyn, Param::Nsyn].into_iter().enumerate() {
            let w = (room + 4) / 2;
            self.toggle(c, Rect { x: left + i as i32 * w, y, w: w - 4, h: 18 }, p, p.label());
        }
        c.rect(inner.x, at(250), inner.w, 1, skin::rule());
        // El glide.
        let y = at(258);
        c.text(inner.x, y, "glide", tok::label());
        let w = text_w("legato") + 16;
        self.toggle(c, Rect { x: inner.x + inner.w - w, y: y - 1, w, h: 18 }, Param::Gleg, "legato");
        self.knob(c, Param::Glid, inner.x + 34, at(318), 18);
        let (x, kind) = (inner.x + 84, self.value(Param::Gtyp));
        self.options(c, Rect { x, y: at(296), w: inner.x + inner.w - x, h: 18 }, Param::Gtyp, &GLIDES, 3);
        let [one, two] = [["ta.glide.lcr1", "ta.glide.lcr2"], ["ta.glide.lct1", "ta.glide.lct2"], ["ta.glide.exp1", "ta.glide.exp2"]][kind as usize % 3];
        c.text_small(x, at(296) + 24, t(one), tok::off());
        c.text_small(x, at(296) + 37, t(two), tok::off());
        // Hasta dónde llega la rueda, y la octava de todo.
        let y = at(378);
        c.text(inner.x, y + 1, "bend", tok::label_dim());
        let w = (inner.w - 40 - text_w(t("td.octave")) - 20 - 8) / 3;
        for (i, (p, mark)) in [(Param::Bndd, "▾"), (Param::Bndu, "▴")].into_iter().enumerate() {
            let label = format!("{mark} {}", self.value(p));
            self.number_chip(c, Rect { x: left + i as i32 * (w + 4), y, w, h: 18 }, p, &label);
        }
        text_r(c, inner.x + inner.w - w - 6, y + 1, t("td.octave"), tok::label_dim());
        let octave = self.shown(Param::Oct, self.value(Param::Oct));
        self.number_chip(c, Rect { x: inner.x + inner.w - w, y, w, h: 18 }, Param::Oct, &octave);
    }

    /// Algo que está o no está.
    fn toggle(&mut self, c: &mut Canvas, r: Rect, p: Param, label: &str) {
        self.small_chip(c, r, label, self.value(p) != 0, Hit::Flip(p));
        if self.locked(p) {
            c.rect(r.x, r.y + r.h + 1, r.w, 2, coral());
        }
    }

    fn draw_mix(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let at = |v: i32| a.y + v * a.h / TALL;
        let (x, w) = (a.x + 10, a.w - 20);
        c.text(a.x + 8, a.y + 6, t("ta.mix"), tok::label());
        for (i, p) in [Param::Vco1, Param::Vco2, Param::Sub, Param::Nois, Param::Ext].into_iter().enumerate() {
            let (y, v) = (at(44 + i as i32 * 56), self.value(p) as i32);
            let end = c.text(x, y, p.name(), if self.gui.param == Some(p) { tok::lit() } else { tok::label() });
            self.letter(c, p, end + 4, y + 2);
            let value = v.to_string();
            if self.locked(p) {
                c.rect(x + w - text_w(&value) - 4, y, text_w(&value) + 4, 15, coral());
                text_r(c, x + w - 2, y, &value, skin::over(coral()));
            } else {
                text_r(c, x + w, y, &value, if v > 0 { tok::ink() } else { tok::off() });
            }
            c.rect(x, y + 20, w, 6, tok::groove());
            let on = w * v / 127;
            c.rect(x, y + 20, on, 6, coral());
            c.rect(x + (on - 2).clamp(0, w - 5), y + 16, 5, 14, tok::ink());
            self.zone(Rect { x: x - 4, y: y - 2, w: w + 8, h: 36 }, Hit::Param(p));
        }
        // Lo que entra de afuera.
        let y = at(330);
        c.text(x, y, t("ta.input"), tok::label_dim());
        let now = self.sources.iter().find(|s| s.1).map(|s| s.0.clone());
        let room = ((w - 26) / 8).max(1) as usize;
        let name: String = now.as_deref().unwrap_or(t("tf.no_dest")).chars().take(room).collect();
        let r = Rect { x, y: at(350), w, h: 18 };
        self.chip_w(c, r, &format!("{name} ▾"), now.is_some(), Hit::Open(MenuKind::Input, r));
        c.text_small(x, at(350) + 24, t("ta.input1"), tok::off());
        c.text_small(x, at(350) + 37, t("ta.input2"), tok::off());
    }

    fn draw_filter(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let at = |v: i32| a.y + v * a.h / TALL;
        let title = t("tf.filter");
        c.text(a.x + 8, a.y + 6, title, tok::label());
        self.options(c, Rect { x: a.x + 20 + text_w(title), y: a.y + 5, w: 132, h: 18 }, Param::Pole, &POLES, 2);
        let s = Rect { x: a.x + 8, y: at(30), w: a.w - 16, h: at(148) - at(30) };
        skin::screen(c, s);
        let inner = Rect { x: s.x + 6, y: s.y + 6, w: s.w - 12, h: s.h - 24 };
        let labels: Vec<(f32, &str)> = vec![(20.0, "20"), (80.0, "80"), (320.0, "320"), (1280.0, "1.2k"), (5120.0, "5k"), (20_000.0, "20k")];
        for (hz, label) in labels {
            let x = inner.x + (cutoff_at(hz) * (inner.w - 1) as f32) as i32;
            c.text_small(x.min(inner.x + inner.w - small_w(label)), s.y + s.h - 15, label, tok::off());
        }
        if self.value(Param::Fenv) != 64 {
            c.text_small(s.x + s.w - 6 - small_w(t("ta.with_env")), s.y + 4, t("ta.with_env"), tok::off());
        }
        self.draw_response(c, inner, true);

        // La perilla grande a la izquierda y las demás, de a dos, a la derecha.
        let pitch = if a.w >= 340 { 86 } else { 62 };
        let right = a.x + a.w - 12 - 2 * pitch;
        let r = ((right - a.x - 48) / 2).min((a.h - (at(156) - a.y) - 84) / 2).clamp(38, 64);
        let (cx, cy) = ((a.x + right) / 2, at(156) + 18 + r);
        let p = Param::Freq;
        let v = self.value(p);
        big_knob(c, cx, cy, r, v as f32 / 127.0);
        tele_gfx::skin::round_fill(c, Rect { x: cx - r / 2, y: cy - r / 2, w: r, h: r }, r / 2, tok::panel_hi());
        let hz = self.shown(p, v);
        if self.locked(p) {
            skin::round_frame(c, Rect { x: cx - 36, y: cy - 10, w: 72, h: 20 }, 2, coral());
            small_c(c, cx, cy + r + 24, &t("ta.locked").replace("{n}", &(self.step + 1).to_string()), coral());
        }
        text_c(c, cx, cy - 8, &hz, tok::ink());
        small_c(c, cx, cy + r + 9, p.name(), if self.gui.param == Some(p) { tok::lit() } else { tok::label() });
        self.letter(c, p, cx + small_w(p.name()) / 2 + 5, cy + r + 7);
        self.zone(Rect { x: cx - r - 12, y: cy - r - 12, w: 2 * r + 24, h: 2 * r + 46 }, Hit::Param(p));
        for (i, p) in [Param::Reso, Param::Fenv, Param::Ktrk, Param::Fvel, Param::Fdrv].into_iter().enumerate() {
            self.knob(c, p, right + pitch / 2 + (i as i32 % 2) * pitch, at(212 + (i as i32 / 2) * 80), 18);
        }
        let x = right + pitch + 2;
        if a.x + a.w - x > 78 {
            c.text_small(x, at(372) - 8, t("ta.drive1"), tok::off());
            c.text_small(x, at(372) + 5, t("ta.drive2"), tok::off());
        }
    }

    /// Lo que deja pasar el filtro y, punteado, hasta dónde lo lleva la
    /// envolvente. Mientras suena, una raya en el corte de ahora.
    pub(crate) fn draw_response(&mut self, c: &mut Canvas, r: Rect, grab: bool) {
        let (two, reso) = (self.value(Param::Pole) != 0, self.value(Param::Reso));
        let cut = synth::cutoff_hz(self.value(Param::Freq) as f32);
        // De -42 a +18 dB.
        let level = |cut: f32, x: f32| ((20.0 * synth::filter_gain(two, reso, cut, synth::cutoff_hz(x * 127.0)).max(1e-5).log10() + 42.0) / 60.0).clamp(0.0, 1.0);
        curve(c, r, true, |x| level(cut, x));
        let y = |v: f32| r.y + r.h - 1 - (v * (r.h - 2) as f32) as i32;
        let reach = (cut * 2f32.powf(synth::env_octaves(self.value(Param::Fenv)))).clamp(20.0, 20_000.0);
        if self.value(Param::Fenv) != 64 {
            let mut last = y(level(reach, 0.0));
            for i in 0..r.w {
                let now = y(level(reach, i as f32 / (r.w - 1) as f32));
                if i % 6 < 3 {
                    c.rect(r.x + i, last.min(now), 1, (last - now).abs() + 1, tok::label_dim());
                }
                last = now;
            }
        }
        if let Some(hz) = self.cutoff_now() {
            c.rect(r.x + (cutoff_at(hz).clamp(0.0, 1.0) * (r.w - 1) as f32) as i32, r.y, 1, r.h, tok::go());
        }
        if grab {
            let x = self.value(Param::Freq) as f32 / 127.0;
            let (fx, fy) = (r.x + (x * (r.w - 1) as f32) as i32, y(level(cut, x)));
            handle(c, fx, fy, tok::ink());
            self.zone(Rect { x: fx - 9, y: fy - 9, w: 19, h: 19 }, Hit::Point(Some(Param::Freq), Some(Param::Reso)));
        }
    }

    // ---------- envolventes ----------

    fn draw_envs(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let at = |v: i32| a.y + v * a.h / TALL;
        let title = t("ta.envs");
        c.text(a.x + 8, a.y + 6, title, tok::label());
        let x = a.x + 16 + text_w(title);
        self.options(c, Rect { x, y: a.y + 5, w: a.x + a.w - 8 - x, h: 18 }, Param::Trig, &TRIGGERS, 3);
        for (i, (name, e)) in [(t("tf.filter"), FENV), (t("ta.volume"), AENV)].into_iter().enumerate() {
            let top = 30 + i as i32 * 190;
            let s = Rect { x: a.x + 8, y: at(top), w: a.w - 16, h: at(top + 98) - at(top) };
            skin::screen(c, s);
            self.draw_env(c, Rect { x: s.x + 8, y: s.y + 16, w: s.w - 16, h: s.h - 22 }, e, true);
            c.text_small(s.x + 6, s.y + 3, name, tok::label());
            for (k, p) in e.into_iter().enumerate() {
                self.knob(c, p, slot(s, k, 4), at(top + 136), 17);
            }
        }
    }

    /// La que sea, para la pantalla de la miniatura.
    pub(crate) fn draw_env_of(&mut self, c: &mut Canvas, r: Rect, filter: bool) {
        self.draw_env(c, r, if filter { FENV } else { AENV }, false);
    }

    /// Una envolvente. Con `grab`, sus puntos se arrastran.
    fn draw_env(&mut self, c: &mut Canvas, r: Rect, [attack, decay, sustain, release]: [Param; 4], grab: bool) {
        let v = |p: Param| self.value(p) as f32 / 127.0;
        // Cada tramo ocupa hasta un tercio, según su perilla.
        let (w, parts) = ((r.w - 1) as f32, 3.6);
        let top = v(attack) * w / parts;
        let low = top + 4.0 + v(decay) * w / parts;
        let end = (w - 2.0 - (1.0 - v(release)) * w / parts).max(low + 4.0);
        let hold = (end - v(release) * w / parts).max(low);
        let level = v(sustain);
        curve(c, r, true, |x| {
            let x = x * w;
            if x < top {
                x / top
            } else if x < low {
                level + (1.0 - level) * (1.0 - (x - top) / (low - top)).powi(2)
            } else if x < hold {
                level
            } else {
                level * (1.0 - ((x - hold) / (end - hold).max(1.0)).min(1.0)).powi(2)
            }
        });
        if !grab {
            return;
        }
        for ((x, y), across, up) in [((top, 1.0), attack, None), ((low, level), decay, Some(sustain)), ((end, 0.0), release, None)] {
            let (x, y) = (r.x + x as i32, r.y + r.h - 1 - (y * (r.h - 2) as f32) as i32);
            handle(c, x, y, tok::ink());
            self.zone(Rect { x: x - 7, y: y - 7, w: 15, h: 15 }, Hit::Point(Some(across), up));
        }
    }

    // ---------- LFO y salida ----------

    fn draw_lfo(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let at = |v: i32| a.y + v * a.h / 246;
        let inner = Rect { x: a.x + 8, w: a.w - 16, ..a };
        c.text(inner.x, a.y + 6, "lfo", tok::label());
        // Al tempo, o libre.
        let synced = self.value(Param::Lsyn) != 0;
        let label = if synced { format!("bpm {}", division(self.value(Param::Rate)).0) } else { "bpm".into() };
        let w = text_w(&label) + 12;
        self.toggle(c, Rect { x: inner.x + inner.w - w, y: a.y + 5, w, h: 18 }, Param::Lsyn, &label);
        let s = Rect { x: inner.x, y: at(30), w: inner.w, h: at(84) - at(30) };
        skin::screen(c, s);
        self.draw_lfo_wave(c, Rect { x: s.x + 6, y: s.y + 7, w: s.w - 12, h: s.h - 14 });
        self.options(c, Rect { y: at(90), h: 18, ..inner }, Param::Wave, &LFO_WAVES, 3);
        for (i, p) in [Param::Rate, Param::Lpit, Param::Lflt].into_iter().enumerate() {
            self.knob(c, p, slot(inner, i, 3), at(220) - 40, 17);
        }
        let w = (inner.w + 4) / 2;
        for (i, p) in [Param::Lvc2, Param::Lkey].into_iter().enumerate() {
            self.toggle(c, Rect { x: inner.x + i as i32 * w, y: at(220), w: w - 4, h: 18 }, p, p.name());
        }
    }

    /// Tres vueltas del LFO.
    pub(crate) fn draw_lfo_wave(&mut self, c: &mut Canvas, r: Rect) {
        let wave = self.value(Param::Wave);
        if wave == LFO_ENV {
            return self.draw_env(c, r, FENV, false);
        }
        c.rect(r.x, r.y + r.h / 2, r.w, 1, skin::glass(0.18));
        curve(c, r, false, |x| {
            // Las del muestreo, al azar pero siempre las mismas.
            const HELD: [f32; 9] = [0.3, -0.7, 0.8, -0.2, 0.1, -0.9, 0.6, -0.4, 0.9];
            let (turn, ph) = ((x * 9.0) as usize, (x * 3.0).fract());
            0.5 + 0.48
                * match wave {
                    0 => 1.0 - 4.0 * (ph - 0.5).abs(),
                    1 => if ph < 0.5 { 1.0 } else { -1.0 },
                    2 => 1.0 - 2.0 * ph,
                    3 => 2.0 * ph - 1.0,
                    _ => HELD[turn.min(8)],
                }
        });
    }

    fn draw_out(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let at = |v: i32| a.y + v * a.h / 160;
        let inner = Rect { x: a.x + 8, w: a.w - 16, ..a };
        c.text(inner.x, a.y + 6, t("ta.out"), tok::label());
        let w = text_w("mute") + 10;
        self.chip_w(c, Rect { x: inner.x + inner.w - w, y: a.y + 5, w, h: 18 }, "mute", self.mute, Hit::Mute);
        for (i, p) in [Param::Vol, Param::Vvel, Param::Drv].into_iter().enumerate() {
            self.knob(c, p, slot(inner, i, 3), at(62), 16);
        }
        let y = a.y + a.h - 24;
        c.text(inner.x, y - 21, Param::Prio.name(), tok::label_dim());
        self.options(c, Rect { y, h: 18, ..inner }, Param::Prio, &PRIORITIES, 3);
    }

    // ---------- listas y pie ----------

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
                (_, Tab::Roll) => "ta.hint.roll",
                _ => "ta.hint.step",
            };
            c.text(12, h - 18, &t(hint).replace("{cmd}", tele_ui::COMMAND_LABEL), tok::label_dim());
        }
    }
}

/// Dónde cae una frecuencia a lo ancho del dibujo del filtro (0 a 1).
fn cutoff_at(hz: f32) -> f32 {
    (hz / 20.0).ln() / 1000f32.ln()
}
