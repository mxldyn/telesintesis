//! El dibujo de la ventana: la barra, los pads, los paneles del sonido y lo
//! que se abre encima. La secuencia y los patterns están en `seq`.

use crate::gui::{DETENTS, Hit, Menu, MenuKind, Naming, Tab, View};
use crate::model::*;
use crate::models::{Family, KNOBS, Model};
use crate::synth;
use crate::ui::{PadMode, TeledrumzUi};
use std::sync::atomic::Ordering;
use tele_dsp::parts::{Lfo, cutoff_hz, damping};
use tele_gfx::Canvas;
use tele_gfx::skin::{self, hue, tok};
use tele_gfx::widgets::{Rect, small_c, small_w, text_c, text_r, text_w};
use tele_ui::HostView;
use tele_ui::i18n::t;

/// El color de la máquina.
pub(crate) fn leaf() -> u32 {
    hue::leaf()
}

/// El de cada familia de sonidos.
pub(crate) fn tint(f: Family) -> u32 {
    match f {
        Family::Kick => hue::coral(),
        Family::Snare => hue::sun(),
        Family::Tom => hue::aqua(),
        Family::Cymbal => hue::indigo(),
        Family::Other => hue::pink(),
    }
}

/// Los de los dos lados del crossfader.
pub(crate) fn side_ink(b: bool) -> u32 {
    if b { tok::lit() } else { tok::ink() }
}

pub(crate) fn inset(r: Rect, by: i32) -> Rect {
    Rect { x: r.x + by, y: r.y + by, w: r.w - 2 * by, h: r.h - 2 * by }
}

/// Lo que entra de un texto en `w` píxeles, con letras de `each`.
pub(crate) fn clip(s: &str, w: i32, each: i32) -> String {
    s.chars().take((w / each).max(0) as usize).collect()
}

pub(crate) fn small_r(c: &mut Canvas, xr: i32, y: i32, s: &str, color: u32) {
    c.text_small(xr - small_w(s), y, s, color);
}

/// Una curva de dos píxeles: `y` va de 0 (abajo) a 1. Con `fill`, lo de abajo
/// va de ese color.
fn curve(c: &mut Canvas, r: Rect, color: u32, fill: Option<u32>, y: impl Fn(f32) -> f32) {
    let at = |i: i32| r.y + r.h - 1 - (y(i as f32 / (r.w - 1).max(1) as f32).clamp(0.0, 1.0) * (r.h - 2) as f32).round() as i32;
    let mut last = at(0);
    for i in 0..r.w {
        let now = at(i);
        if let Some(fill) = fill {
            c.rect(r.x + i, now, 1, r.y + r.h - now, fill);
        }
        let (top, bottom) = (last.min(now), last.max(now));
        c.rect(r.x + i, top, 1, bottom - top + 2, color);
        last = now;
    }
}

/// Cuántos renglones tiene cada columna de una lista de `n`.
pub(crate) fn menu_rows(n: usize) -> usize {
    n.div_ceil(n.div_ceil(24).max(1)).max(1)
}

/// El nombre de una de las tres puntas del A-B, con su scene.
pub(crate) fn draw_side(c: &mut Canvas, r: Rect, b: bool, scene: &str, armed: bool) {
    let ink = side_ink(b);
    skin::round_fill(c, r, 3, if armed { ink } else { tok::key() });
    let over = if armed { skin::over(ink) } else { ink };
    text_c(c, r.cx(), r.y + 4, if b { "B" } else { "A" }, over);
    small_c(c, r.cx(), r.y + r.h - 18, &clip(scene, r.w - 6, 6), if armed { over } else { tok::label() });
}

/// El crossfader: `r` es por donde va el centro de la tapa.
pub(crate) fn draw_xfade(c: &mut Canvas, r: Rect, v: u8) {
    let y = r.y + r.h / 2;
    for i in 0..=10 {
        let major = i % 5 == 0;
        c.rect(r.x + r.w * i / 10, y - 12, 1, if major { 8 } else { 4 }, if major { tok::focus() } else { tok::edge() });
    }
    skin::slot(c, r.x - 4, y - 1, r.w + 8, 3);
    skin::fader_cap(c, r.x + r.w * v as i32 / 127, y, 12, 26, false, tok::groove());
}

impl TeledrumzUi {
    /// Anota una zona que se puede tocar. Las últimas tapan a las primeras.
    pub(crate) fn zone(&mut self, r: Rect, hit: Hit) {
        self.gui.hits.push((r, hit));
    }

    /// El color del sonido de un pad.
    pub(crate) fn tint_of(&self, pad: usize) -> u32 {
        tint(self.model(pad).family())
    }

    /// Una tecla chica en la barra de un panel. Devuelve dónde sigue la próxima.
    pub(crate) fn chip(&mut self, c: &mut Canvas, x: i32, y: i32, label: &str, on: bool, hit: Hit) -> i32 {
        let r = Rect { x, y, w: text_w(label) + 10, h: 18 };
        skin::chip_label(c, r, label, on, tok::lit());
        self.zone(r, hit);
        x + r.w + 4
    }

    /// Una que abre una lista: la lista cuelga de ella.
    pub(crate) fn chip_menu(&mut self, c: &mut Canvas, x: i32, y: i32, label: &str, on: bool, kind: MenuKind) -> i32 {
        let r = Rect { x, y, w: text_w(label) + 10, h: 18 };
        self.chip(c, x, y, label, on, Hit::Open(kind, r))
    }

    /// Lo que se está escribiendo, en lugar de `w` píxeles de un botón.
    pub(crate) fn typing(&mut self, c: &mut Canvas, x: i32, y: i32, typed: &str) -> i32 {
        let r = Rect { x, y, w: 16 * 8 + 12, h: 18 };
        skin::screen(c, r);
        let end = c.text(r.x + 6, r.y + 1, typed, tok::lit());
        if self.gui_blink() {
            c.rect(end, r.y + 3, 7, 12, tok::lit());
        }
        r.x + r.w + 4
    }

    pub(crate) fn gui_blink(&self) -> bool {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).is_ok_and(|d| d.subsec_millis() % 500 < 250)
    }

    /// Una perilla con su nombre arriba y su valor abajo. `lit` = el valor no
    /// es el del sonido: es del paso o de la scene.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn knob_face(&mut self, c: &mut Canvas, (cx, cy, r): (i32, i32, i32), v: u8, max: u8, label: &str, value: &str, color: u32, chosen: bool, lit: Option<u32>) {
        if (max as i32) < DETENTS {
            skin::knob_steps(c, cx, cy, r, v as usize, max as usize + 1, color, tok::ink());
        } else {
            skin::knob(c, cx, cy, r, v as f32 / max.max(1) as f32, color, tok::ink());
        }
        small_c(c, cx, cy - r - 14, label, if chosen { tok::lit() } else { tok::label_dim() });
        match lit {
            Some(fill) => {
                let w = small_w(value) + 6;
                c.rect(cx - w / 2, cy + r + 2, w, 13, fill);
                small_c(c, cx, cy + r + 2, value, skin::over(fill));
            }
            None => small_c(c, cx, cy + r + 2, value, tok::ink()),
        }
    }

    /// Una perilla del pad elegido.
    pub(crate) fn knob(&mut self, c: &mut Canvas, p: Param, at: (i32, i32, i32), color: u32) {
        let (pad, m) = (self.pad, self.model(self.pad));
        let (cx, cy, r) = at;
        if !p.used(m) {
            skin::knob(c, cx, cy, r, 0.0, tok::edge(), tok::off());
            return small_c(c, cx, cy - r - 14, "-", tok::off());
        }
        let v = self.value(p);
        // El acento de la scene es el de lo encendido; el de un paso, el del pad.
        let lit = self.locked_on(pad, p).then(|| if self.in_scene() { tok::lit() } else { color });
        let chosen = self.gui.param == Some((pad, p));
        self.knob_face(c, at, v, p.max(m), p.label(m), &p.show(m, v), color, chosen, lit);
        if let Some(k) = self.macro_of(p) {
            c.text_small(cx + r + 3, cy - r - 2, &macro_name(k).to_string(), color);
        }
        self.zone(Rect { x: cx - r - 6, y: cy - r - 14, w: 2 * r + 12, h: 2 * r + 30 }, Hit::Param(p));
    }

    /// Las ocho perillas de un panel, en dos filas dentro de `a`.
    fn knobs(&mut self, c: &mut Canvas, a: Rect, g: Group, color: u32, big: i32) {
        // Cada una con su nombre y su valor: 30 píxeles más que el disco.
        let r = ((a.h / 2 - 30) / 2).min(a.w / 8 - 6).clamp(9, big);
        for (i, p) in block(g).into_iter().enumerate() {
            let (col, row) = (i as i32 % 4, i as i32 / 4);
            let at = (a.x + a.w * (2 * col + 1) / 8, a.y + a.h * (2 * row + 1) / 4, r);
            self.knob(c, p, at, color);
        }
    }

    // ---------- la ventana ----------

    pub(crate) fn draw_window(&mut self, c: &mut Canvas, top: i32, host: &HostView) {
        self.poll();
        self.gui.playing = host.playing;
        let (w, h) = (c.w as i32, c.h as i32);
        c.rect(0, top, w, h - top, tok::back());
        self.gui.hits.clear();
        self.follow_page();

        self.draw_bar(c, top, w);
        if self.gui.view == View::Patterns {
            self.draw_patterns(c, Rect { x: 16, y: top + 36, w: w - 32, h: h - top - 62 });
        } else {
            let y = top + 34;
            let all = h - 28 - y;
            let upper = (all * 507 / 1000).max(384);
            let left = (w - 32) * 385 / 1000;
            self.draw_pads(c, Rect { x: 16, y, w: left, h: upper });
            let right = Rect { x: 16 + left + 4, y, w: w - 32 - left - 4, h: upper };
            if self.gui.view == View::Browser { self.draw_browser(c, right) } else { self.draw_sound(c, right) }
            self.draw_seq(c, Rect { x: 16, y: y + upper + 4, w: w - 32, h: all - upper - 4 });
        }
        self.draw_footer(c, w, h);
        if self.gui.sends {
            self.draw_sends(c, w, h);
        }
        if let Some(m) = self.gui.menu {
            self.draw_menu(c, m, w, h);
        }
    }

    /// La página a la vista sigue a lo que suena, y nada se pasa del largo.
    pub(crate) fn follow_page(&mut self) {
        if self.gui.follow
            && let Some(pos) = self.pos(self.pad)
        {
            self.gui.page = pos as usize / PAGE;
        }
        self.gui.page = self.gui.page.min(self.length(self.pad).div_ceil(PAGE) - 1);
        self.step = self.step.min(self.length(self.pad) - 1);
    }

    fn draw_bar(&mut self, c: &mut Canvas, top: i32, w: i32) {
        c.rect(0, top, w, 28, tok::frame());
        let y = top + 5;
        c.rect(16, y + 3, 3, 11, leaf());
        c.text(25, y + 1, "teledrumz", tok::ink());
        let id = self.pattern_index();
        let label = pattern_name(id);
        let r = Rect { x: 110, y, w: text_w(&label) + 12, h: 18 };
        skin::screen(c, r);
        c.text(r.x + 6, r.y + 1, &label, tok::lit());
        self.zone(r, Hit::Patterns);
        let mut x = r.x + r.w + 12;
        x = c.text(x, y + 1, "kit", tok::label_dim()) + 6;
        x = match self.gui.naming.clone() {
            Some((Naming::Kit | Naming::KitCopy, typed)) => {
                let x = self.typing(c, x, y, &typed);
                self.chip(c, x, y, t("tf.save"), true, Hit::Save)
            }
            _ => {
                let label = format!("{} ▾", self.kit_name(self.kit_index()));
                self.chip_menu(c, x, y, &label, false, MenuKind::Kits)
            }
        };
        // Lo de la derecha, medido desde el borde.
        let voices = self.shared.voices.load(Ordering::Relaxed);
        let voices = format!("{} {voices:>2}", t("tf.voices"));
        let samples = format!("l {}", t("tt.ot.samples"));
        let right = [samples.as_str(), t("tf.keys"), "fill", "midi"].iter().map(|s| text_w(s) + 14).sum::<i32>() + text_w(t("back")) + 20;
        let from = w - 12 - right;

        x = (x + 8).max(w * 23 / 100);
        x = self.chip(c, x, y, "<<", false, Hit::PatternStep(-1));
        x = self.chip(c, x, y, "patterns", self.gui.view == View::Patterns, Hit::Patterns);
        x = self.chip(c, x, y, ">>", false, Hit::PatternStep(1)) + 8;
        let (bank, queued) = (id / BANK, self.queued());
        let room = from - x - 8;
        // Las voces, si entran sin apretar los patterns.
        let show_voices = room - text_w(&voices) - 16 >= 22 * BANK as i32;
        let room = if show_voices { room - text_w(&voices) - 16 } else { room };
        let pitch = (room / BANK as i32).min(30);
        let blink = self.gui_blink();
        for n in (0..BANK).filter(|_| pitch >= 17) {
            let of = bank * BANK + n;
            let r = Rect { x: x + n as i32 * pitch, y, w: pitch - 3, h: 18 };
            let on = of == id || (queued == Some(of) && blink);
            let dy = skin::chip(c, r, on);
            let ink = if on { tok::lit() } else if self.patterns[of].is_empty() { tok::off() } else { tok::label() };
            small_c(c, r.cx(), r.y + 3 + dy, &(n + 1).to_string(), ink);
            self.zone(r, Hit::Pattern(n));
        }
        if show_voices {
            text_r(c, from - 12, y + 1, &voices, tok::label_dim());
        }
        let mut x = from;
        x = self.chip(c, x, y, &samples, self.gui.view == View::Browser, Hit::Samples);
        x = self.chip(c, x, y, t("tf.keys"), self.gui.keys_mode, Hit::KeysMode);
        x = self.chip(c, x, y, "fill", self.fill, Hit::Fill);
        let r = Rect { x, y, w: text_w("midi") + 10, h: 18 };
        skin::chip_label(c, r, "midi", false, tok::lit());
        self.gui.midi_chip = r;
        text_r(c, w - 12, y + 1, t("back"), tok::off());
    }

    // ---------- los pads ----------

    /// Lo que dicen las teclas de modo.
    pub(crate) fn mode_names() -> [(PadMode, &'static str); 5] {
        [(PadMode::Play, t("td.play")), (PadMode::Mute, "mute"), (PadMode::Chrom, t("td.chrom")), (PadMode::Vel, "16 vel"), (PadMode::Scene, "scene")]
    }

    fn draw_pads(&mut self, c: &mut Canvas, a: Rect) {
        skin::panel(c, a);
        let mode = self.pad_mode();
        let mut x = a.x + 8;
        for (m, label) in Self::mode_names() {
            x = self.chip(c, x, a.y + 5, label, self.mode == m, Hit::Mode(m));
        }
        let hint = match mode {
            _ if self.arm.is_some() => "td.pad_hint.arm",
            PadMode::Play => "td.pad_hint.play",
            PadMode::Mute => "td.pad_hint.mute",
            PadMode::Chrom => "td.pad_hint.chrom",
            PadMode::Vel => "td.pad_hint.vel",
            PadMode::Scene => "td.pad_hint.scene",
        };
        if small_w(t(hint)) <= a.x + a.w - 8 - x {
            small_r(c, a.x + a.w - 8, a.y + 9, t(hint), tok::label_dim());
        }

        let fader = 52;
        let g = Rect { x: a.x + 4, y: a.y + 28, w: a.w - 8, h: a.h - 32 - fader };
        for n in 0..TRACKS {
            let (col, row) = pad_place(n);
            let (x, y) = (g.x + g.w * col / 4, g.y + g.h * row / 4);
            let r = Rect { x, y, w: g.x + g.w * (col + 1) / 4 - x, h: g.y + g.h * (row + 1) / 4 - y };
            self.zone(r, Hit::Pad(n, r));
            let r = inset(r, 2);
            match mode {
                PadMode::Scene => self.draw_scene_pad(c, r, n),
                PadMode::Chrom | PadMode::Vel => self.draw_level_pad(c, r, n),
                _ => self.draw_sound_pad(c, r, n),
            }
        }

        let y = a.y + a.h - fader + 4;
        let sides = self.kit().sides;
        let label = |s: u8| {
            let name = self.kit().scenes[s as usize % SCENES].name;
            if name.as_str().is_empty() { format!("sc {}", s + 1) } else { format!("{} {}", s + 1, name.as_str()) }
        };
        let (left, right) = (Rect { x: a.x + 6, y, w: 66, h: 42 }, Rect { x: a.x + a.w - 72, y, w: 66, h: 42 });
        let labels = [label(sides[0]), label(sides[1])];
        draw_side(c, left, false, &labels[0], self.arm == Some(false));
        draw_side(c, right, true, &labels[1], self.arm == Some(true));
        self.zone(left, Hit::Arm(false));
        self.zone(right, Hit::Arm(true));
        let rail = Rect { x: left.x + left.w + 18, y, w: right.x - left.x - left.w - 36, h: 42 };
        draw_xfade(c, rail, self.xfade);
        self.zone(Rect { x: rail.x - 8, w: rail.w + 16, ..rail }, Hit::Xfade(rail));
    }

    /// Un pad con su sonido: nombre, modelo, ritmo y nivel.
    fn draw_sound_pad(&mut self, c: &mut Canvas, r: Rect, n: usize) {
        let color = self.tint_of(n);
        let (off, muting) = (self.silenced(n), self.pad_mode() == PadMode::Mute);
        let glow = self.light(n);
        let hit = glow > 0.05 && !off;
        let face = if off { tok::well() } else if muting { skin::mix(tok::key(), color, 0.14) } else { tok::key() };
        // Cuanto más fuerte suena, más se llena de su color.
        let face = if hit { skin::mix(face, color, 0.35 + 0.65 * glow) } else { face };
        skin::round_fill(c, r, 5, face);
        if off {
            skin::round_frame(c, r, 5, tok::edge());
        } else if muting {
            skin::round_frame(c, r, 5, skin::mix(tok::key(), color, 0.5));
        }
        if n == self.pad {
            skin::focus(c, r);
        }
        let over = skin::over(face);
        let name = if hit { over } else if off { tok::off() } else { color };
        let dim = if hit { over } else if off { tok::off() } else { tok::label_dim() };
        let (x, right) = (r.x + 9, r.x + r.w - 9);
        c.text(x, r.y + 5, PAD_NAMES[n], name);
        small_r(c, right, r.y + 7, &(n + 1).to_string(), dim);
        let s = &self.kit().sounds[n];
        let label = if s.name.as_str().is_empty() { s.model.name() } else { s.name.as_str() };
        c.text_small(x, r.y + 23, &clip(label, r.w - 18, 6), dim);

        // Su ritmo, en la página que suena.
        let w = r.w - 18;
        let page = self.pos(n).map_or(self.gui.page, |p| p as usize / PAGE) * PAGE;
        let head = self.pos(n).map(|p| p as usize);
        let (track, len) = (&self.pat().tracks[n], self.length(n));
        let y = r.y + r.h - 32;
        for k in 0..PAGE {
            let s = page + k;
            let on = s < len && track.trigs[s].kind == TrigKind::Hit;
            let dot = if head == Some(s) { tok::go() } else if on { name } else if hit { skin::mix(face, tok::groove(), 0.3) } else { tok::groove() };
            c.rect(x + w * k as i32 / PAGE as i32, y, 5, 5, dot);
        }
        let y = r.y + r.h - 16;
        if off {
            c.text_small(x, y - 3, if self.mutes[n] { "mute" } else { "-" }, tok::alert());
        } else {
            let vol = self.now(n, Param::Vol);
            let bar = w * 58 / 100;
            c.rect(x, y, bar, 3, if hit { skin::mix(face, tok::groove(), 0.3) } else { tok::groove() });
            c.rect(x, y, bar * vol as i32 / 127, 3, name);
        }
        let choke = s_choke(self.kit(), n);
        if choke > 0 {
            small_r(c, right, y - 4, &format!("chk {choke}"), dim);
        }
    }

    /// Un pad que toca el elegido con otra nota o con otra fuerza.
    fn draw_level_pad(&mut self, c: &mut Canvas, r: Rect, n: usize) {
        let color = self.tint_of(self.pad);
        let chrom = self.pad_mode() == PadMode::Chrom;
        // En cromático, la nota del sonido; en vel, la fuerza elegida.
        let (now, label) = if chrom {
            let by = self.chrom_note(n) as i32 - CENTER as i32;
            (by == 0, signed(by))
        } else {
            (self.vel == level_of(n), level_of(n).to_string())
        };
        let share = if chrom { if n.is_multiple_of(12) { 0.35 } else { 0.14 } } else { 0.05 + 0.6 * n as f32 / 15.0 };
        let face = if now { color } else { skin::mix(tok::key(), color, share) };
        skin::round_fill(c, r, 5, face);
        let over = skin::over(face);
        text_c(c, r.cx(), r.y + r.h / 2 - 16, &label, over);
        small_c(c, r.cx(), r.y + r.h / 2 + 4, if chrom { "st" } else { "vel" }, skin::mix(face, over, 0.6));
    }

    /// Un pad que es una scene. Devuelve con qué color escribir en él.
    pub(crate) fn scene_face(&self, c: &mut Canvas, r: Rect, n: usize) -> u32 {
        let [a, b] = self.kit().sides.map(|s| s as usize);
        let side = if n == a { Some(false) } else if n == b { Some(true) } else { None };
        let has = !self.kit().scenes[n].is_empty();
        let face = match side {
            Some(s) => side_ink(s),
            None if has => tok::key(),
            None => tok::well(),
        };
        skin::round_fill(c, r, 4, face);
        if side.is_none() && !has {
            skin::round_frame(c, r, 4, tok::edge());
        }
        if n == self.scene && self.mode == PadMode::Scene {
            skin::focus(c, r);
        }
        if side.is_some() { skin::over(face) } else if has { tok::ink() } else { tok::off() }
    }

    fn draw_scene_pad(&mut self, c: &mut Canvas, r: Rect, n: usize) {
        let ink = self.scene_face(c, r, n);
        let [a, b] = self.kit().sides.map(|s| s as usize);
        let scene = &self.kit().scenes[n];
        c.text(r.x + 9, r.y + 6, &(n + 1).to_string(), ink);
        c.text_small(r.x + 9, r.y + 27, &clip(scene.name.as_str(), r.w - 18, 6), ink);
        let count = match scene.count() {
            0 => String::new(),
            1 => t("td.change_one").into(),
            k => t("td.change_many").replace("{n}", &k.to_string()),
        };
        c.text_small(r.x + 9, r.y + r.h - 18, &count, ink);
        let sides = [(a, "A"), (b, "B")].iter().filter(|s| s.0 == n).map(|s| s.1).collect::<String>();
        text_r(c, r.x + r.w - 9, r.y + 6, &sides, ink);
    }

    // ---------- el sonido ----------

    fn draw_sound(&mut self, c: &mut Canvas, a: Rect) {
        let color = self.tint_of(self.pad);
        let h = (a.h - 4) / 2;
        let syn = (a.w - 4) * 645 / 1000;
        self.draw_syn(c, Rect { w: syn, h, ..a }, color);
        self.draw_sample(c, Rect { x: a.x + syn + 4, w: a.w - syn - 4, h, ..a }, color);
        let y = a.y + h + 4;
        let (h, third) = (a.h - h - 4, (a.w - 8) * 326 / 1000);
        self.draw_filter(c, Rect { x: a.x, y, w: third, h }, color);
        self.draw_amp(c, Rect { x: a.x + third + 4, y, w: third, h }, color);
        self.draw_lfo(c, Rect { x: a.x + 2 * third + 8, y, w: a.w - 2 * third - 8, h }, color);
    }

    fn draw_syn(&mut self, c: &mut Canvas, a: Rect, color: u32) {
        skin::panel(c, a);
        let y = a.y + 5;
        let model = self.sound().model;
        let mut x = c.text(a.x + 8, y + 1, "syn", tok::ink()) + 12;
        x = self.chip_menu(c, x, y, &format!("{} ▾", model.name()), false, MenuKind::Model) + 4;
        // El sonido guardado del que salió, si entra al lado.
        let wide = a.w > 500;
        if wide {
            x = c.text(x, y + 1, t("td.sound"), tok::label_dim()) + 6;
        }
        match self.gui.naming.clone() {
            Some((Naming::Sound, typed)) => {
                x = self.typing(c, x, y, &typed);
                self.chip(c, x, y, t("tf.save"), true, Hit::Save);
            }
            _ => {
                let name = self.sound().name;
                let name = if name.as_str().is_empty() { "-" } else { name.as_str() };
                let room = (a.x + a.w - 94 - x - 10 - text_w(t("tf.save")) - 14) / 8 - 2;
                let name: String = name.chars().take(room.max(1) as usize).collect();
                x = self.chip_menu(c, x, y, &format!("{name} ▾"), false, MenuKind::Sounds);
                self.chip(c, x, y, t("tf.save"), false, Hit::Save);
                let mut x = a.x + a.w - 90;
                x = self.chip(c, x, y, "<", false, Hit::ModelStep(-1));
                x = self.chip(c, x, y, ">", false, Hit::ModelStep(1));
                self.chip(c, x, y, "init", false, Hit::Init);
            }
        }
        let screen = Rect { x: a.x + 8, y: a.y + 30, w: a.w * 37 / 100, h: a.h - 38 };
        skin::screen(c, screen);
        self.draw_wave(c, screen, color);
        let left = screen.x + screen.w + 4;
        self.knobs(c, Rect { x: left, y: a.y + 30, w: a.x + a.w - left - 2, h: a.h - 34 }, Group::Syn, color, 24);
    }

    /// La onda que da el sintetizador con las perillas como están.
    pub(crate) fn draw_wave(&mut self, c: &mut Canvas, r: Rect, color: u32) {
        let model: Model = self.sound().model;
        let values: [u8; KNOBS] = block(Group::Syn).map(|p| self.value(p));
        let secs = 0.42;
        if self.gui.wave.as_ref().is_none_or(|w| (w.0, w.1) != (model, values)) {
            self.gui.wave = Some((model, values, synth::picture(model, values.map(|v| v as f32), secs)));
        }
        let Some((_, _, wave)) = &self.gui.wave else { return };
        let (w, mid, half) = (r.w - 12, r.y + r.h / 2 - 4, (r.h - 30) as f32 / 2.0);
        c.rect(r.x + 6, mid, w, 1, skin::glass(0.15));
        let top = wave.iter().fold(0.2f32, |a, v| a.max(v.abs()));
        let n = wave.len().max(1);
        let mut last = mid;
        for i in 0..w {
            let (from, to) = (n * i as usize / w as usize, (n * (i as usize + 1) / w as usize).min(n));
            let (lo, hi) = wave[from..to.max(from + 1).min(n)].iter().fold((1.0f32, -1.0f32), |(a, b), v| (a.min(v / top), b.max(v / top)));
            let (ya, yb) = (mid - (hi * half) as i32, mid - (lo * half) as i32);
            // Sin huecos entre una columna y la otra.
            let (ya, yb) = (ya.min(last), yb.max(last));
            c.rect(r.x + 6 + i, ya, 1, yb - ya + 2, color);
            last = mid - ((hi + lo) / 2.0 * half) as i32;
        }
        c.text_small(r.x + 8, r.y + r.h - 15, "0", tok::label_dim());
        small_r(c, r.x + r.w - 8, r.y + r.h - 15, &format!("{} ms", (secs * 1000.0) as i32), tok::label_dim());
    }

    fn draw_sample(&mut self, c: &mut Canvas, a: Rect, color: u32) {
        skin::panel(c, a);
        let y = a.y + 5;
        let x = c.text(a.x + 8, y + 1, "sample", tok::ink()) + 10;
        let entry = self.sample_of(self.pad).cloned();
        let out = text_w(t("td.unload")) + 10;
        let room = (a.x + a.w - 8 - x - 10 - if entry.is_some() { out + 4 } else { 0 }) / 8;
        let name = entry.as_ref().map_or(t("td.load").to_string(), |e| e.name());
        self.chip(c, x, y, &name.chars().take(room.max(1) as usize).collect::<String>(), false, Hit::Samples);
        if entry.is_some() {
            self.chip(c, a.x + a.w - 8 - out, y, t("td.unload"), false, Hit::Unload);
        }
        let screen = Rect { x: a.x + 8, y: a.y + 28, w: a.w - 16, h: (a.h - 28) * 32 / 100 };
        skin::screen(c, screen);
        self.zone(screen, Hit::Samples);
        let wave = inset(screen, 3);
        let mid = wave.y + wave.h / 2;
        match &entry {
            None => small_c(c, wave.cx(), mid - 6, &clip(t("td.no_sample"), wave.w, 6), tok::label_dim()),
            Some(e) if e.sample.is_none() => small_c(c, wave.cx(), mid - 6, &clip(t("td.missing"), wave.w, 6), tok::alert()),
            Some(e) => {
                let s = e.sample.as_ref().expect("recién mirado");
                let key = (std::sync::Arc::as_ptr(s) as usize, wave.w as usize);
                if self.gui.peaks.as_ref().is_none_or(|p| (p.0, p.1) != key) {
                    self.gui.peaks = Some((key.0, key.1, s.peaks(0, s.len(), key.1)));
                }
                let from = wave.x + (wave.w - 1) * self.value(Param::Ssta) as i32 / 127;
                let to = wave.x + (wave.w - 1) * self.value(Param::Send) as i32 / 127;
                let (low, high) = (from.min(to), from.max(to));
                if let Some((_, _, cols)) = &self.gui.peaks {
                    for (i, &(lo, hi)) in cols.iter().enumerate() {
                        let x = wave.x + i as i32;
                        let half = (wave.h / 2) as f32;
                        let (ya, yb) = (mid - (hi.min(1.0) * half) as i32, mid - (lo.max(-1.0) * half) as i32);
                        c.rect(x, ya, 1, (yb - ya).max(1), if (low..=high).contains(&x) { color } else { skin::mix(tok::screen(), color, 0.3) });
                    }
                }
                for (x, p) in [(from, Param::Ssta), (to, Param::Send)] {
                    c.rect(x, wave.y, 1, wave.h, tok::ink());
                    c.rect(x - 2, wave.y, 5, 4, tok::ink());
                    self.zone(Rect { x: x - 4, y: wave.y, w: 9, h: wave.h }, Hit::Point(p));
                }
            }
        }
        let y = screen.y + screen.h + 2;
        self.knobs(c, Rect { x: a.x + 2, y, w: a.w - 4, h: a.y + a.h - y - 2 }, Group::Smp, color, 20);
    }

    /// La cara de un panel de abajo: su pantalla y sus perillas.
    fn small_panel(&mut self, c: &mut Canvas, a: Rect, g: Group, color: u32) -> Rect {
        let screen = Rect { x: a.x + 8, y: a.y + 28, w: a.w - 16, h: (a.h - 28) * 35 / 100 };
        skin::screen(c, screen);
        let y = screen.y + screen.h + 2;
        self.knobs(c, Rect { x: a.x + 2, y, w: a.w - 4, h: a.y + a.h - y - 2 }, g, color, 20);
        inset(screen, 6)
    }

    fn draw_filter(&mut self, c: &mut Canvas, a: Rect, color: u32) {
        skin::panel(c, a);
        let x = c.text(a.x + 8, a.y + 6, t("tf.filter"), tok::ink()) + 10;
        let kind = self.value(Param::Type);
        self.chip_menu(c, x, a.y + 5, &format!("{} ▾", FILTERS[kind as usize]), false, MenuKind::Options(Param::Type));
        let r = self.small_panel(c, a, Group::Fltr, color);
        let (hz, k) = (cutoff_hz(self.value(Param::Freq) as f32), damping(self.value(Param::Reso) as f32));
        curve(c, r, color, None, |x| {
            // De 20 Hz a 20 kHz.
            let w = 20.0 * 1000f32.powf(x) / hz;
            let down = ((1.0 - w * w).powi(2) + (k * w).powi(2)).sqrt().max(1e-4);
            let gain = match kind {
                0 => 1.0 / down,
                1 => 1.0 / (1.0 + w * w).sqrt(),
                2 => k * w / down,
                3 => w / (1.0 + w * w).sqrt(),
                4 => w * w / down,
                5 => (1.0 - w * w).abs() / down,
                _ => ((1.0 - w * w).powi(2) + (2.0 * w).powi(2)).sqrt() / down,
            };
            0.62 + 20.0 * gain.max(1e-4).log10() / 60.0
        });
        let x = r.x + ((hz / 20.0).log10() / 3.0 * r.w as f32).clamp(0.0, r.w as f32) as i32;
        self.zone(Rect { x: x - 8, y: r.y, w: 17, h: r.h }, Hit::Point(Param::Freq));
    }

    fn draw_amp(&mut self, c: &mut Canvas, a: Rect, color: u32) {
        skin::panel(c, a);
        c.text(a.x + 8, a.y + 6, "amp", tok::ink());
        // El grupo de choke es del pad, no del sonido: va con la tecla de los envíos.
        let sends = t("tf.sends");
        let x = a.x + a.w - 8 - text_w(sends) - 10;
        self.chip(c, x, a.y + 5, sends, self.gui.sends, Hit::SendsEdit);
        let label = format!("choke {}", Param::Choke.show(self.model(self.pad), self.sound().values[Param::Choke as usize]));
        let x = x - text_w(&label) - 14;
        self.chip(c, x, a.y + 5, &label, self.sound().values[Param::Choke as usize] > 0, Hit::Flip(Param::Choke));
        let r = self.small_panel(c, a, Group::Amp, color);
        let v = |p: Param| self.value(p) as f32 / 127.0;
        let w = (r.w - 1) as f32;
        let attack = v(Param::Atk) * w / 3.2;
        let hold = attack + 3.0 + v(Param::Hold) * w / 3.2;
        let decay = hold + 3.0 + v(Param::Dec) * w / 3.2;
        let held = self.value(Param::Dec) == DEC_INF;
        curve(c, r, color, Some(skin::mix(tok::screen(), color, 0.24)), |x| {
            let x = x * w;
            if x < attack { x / attack } else if x < hold || held { 1.0 } else { (1.0 - (x - hold) / (decay - hold)).max(0.0).powi(2) }
        });
        for (x, y, p) in [(attack, r.y, Param::Atk), (hold, r.y, Param::Hold), (decay, if held { r.y } else { r.y + r.h - 1 }, Param::Dec)] {
            let x = r.x + x as i32;
            c.rect(x - 2, y - 2, 5, 5, tok::ink());
            self.zone(Rect { x: x - 7, y: y - 7, w: 15, h: 15 }, Hit::Point(p));
        }
    }

    fn draw_lfo(&mut self, c: &mut Canvas, a: Rect, color: u32) {
        skin::panel(c, a);
        let x = c.text(a.x + 8, a.y + 6, "lfo", tok::ink()) + 10;
        let m = self.model(self.pad);
        let to = lfo_target(m, self.value(Param::Dst)).map_or(t("tf.no_dest").to_string(), |p| p.full_label(m));
        let label = format!("> {} ▾", clip(&to, a.x + a.w - 8 - x - 42, 8));
        self.chip_menu(c, x, a.y + 5, &label, false, MenuKind::Options(Param::Dst));
        let r = self.small_panel(c, a, Group::Lfo, color);
        let (wave, shift, mode) = (self.value(Param::Wav), self.value(Param::Sph), self.value(Param::Mod));
        let depth = (self.value(Param::Dep) as f32 - CENTER as f32) / 64.0;
        let size = (0.25 + 0.75 * depth.abs()) * if depth < 0.0 { -1.0 } else { 1.0 };
        c.rect(r.x, r.y + r.h / 2, r.w, 1, skin::glass(0.18));
        curve(c, r, color, None, |x| {
            let mut l = Lfo::new(11);
            let turns = x * 2.0;
            for _ in 0..turns as usize {
                l.advance(1.0, 1.0);
            }
            l.advance(turns.fract(), 1.0);
            0.5 + 0.48 * size * l.shape(wave, shift as f32, if mode >= 3 { mode } else { 0 })
        });
    }

    // ---------- lo que se abre encima ----------

    /// Los efectos de envío del kit, en una hoja.
    fn draw_sends(&mut self, c: &mut Canvas, w: i32, h: i32) {
        const GROUPS: [(&str, &[Send]); 2] = [
            ("delay", &[Send::DelTime, Send::DelWidth, Send::DelFdbk, Send::DelHp, Send::DelLp, Send::DelRev, Send::DelVol]),
            ("reverb", &[Send::RevPre, Send::RevDec, Send::RevFreq, Send::RevDamp, Send::RevHp, Send::RevLp, Send::RevVol]),
        ];
        let r = Rect { x: w / 2 - 300, y: (h / 2 - 130).max(40), w: 600, h: 246 };
        skin::sheet(c, r);
        self.zone(r, Hit::Sheet);
        c.text(r.x + 12, r.y + 7, &format!("{} · {}", t("tf.sends"), self.kit_name(self.kit_index())), tok::ink());
        // El volumen de todo el kit, aparte.
        let side = Rect { x: r.x + r.w - 88, y: r.y + 30, w: 82, h: 208 };
        skin::panel(c, side);
        self.send_knob(c, Send::Level, side.cx(), side.y + 104, leaf());
        for (i, (name, list)) in GROUPS.into_iter().enumerate() {
            let p = Rect { x: r.x + 6, y: r.y + 30 + i as i32 * 106, w: r.w - 98, h: 102 };
            skin::panel(c, p);
            c.text(p.x + 8, p.y + 6, name, tok::label());
            if i == 0 {
                let on = self.kit().sends[Send::DelPing as usize] >= 64;
                self.chip(c, p.x + 8, p.y + 30, "ping", on, Hit::SendFlip(Send::DelPing));
            }
            for (k, &s) in list.iter().enumerate() {
                self.send_knob(c, s, p.x + 100 + k as i32 * 58, p.y + 50, hue::aqua());
            }
        }
    }

    fn send_knob(&mut self, c: &mut Canvas, s: Send, cx: i32, cy: i32, color: u32) {
        let v = self.kit().sends[s as usize];
        let value = if s == Send::DelTime {
            // En figuras: 16avos.
            let steps = delay_steps(v);
            if steps.fract() == 0.0 { format!("{steps}/16") } else { format!("{steps:.2}/16") }
        } else {
            v.to_string()
        };
        self.knob_face(c, (cx, cy, 17), v, 127, s.label(), &value, color, false, None);
        self.zone(Rect { x: cx - 24, y: cy - 31, w: 48, h: 64 }, Hit::SendKnob(s));
    }

    /// Una lista, en columnas, colgada de lo que la abrió.
    fn draw_menu(&mut self, c: &mut Canvas, m: Menu, w: i32, h: i32) {
        let items = self.menu_items(m.kind);
        let rows = menu_rows(items.len());
        let cols = items.len().div_ceil(rows);
        // La de las perillas dice arriba qué se está asignando.
        let title = match m.kind {
            MenuKind::Macro(p) => t("tt.macro_pick").replace("{param}", &format!("{} {}", PAD_NAMES[self.pad], p.full_label(self.model(self.pad)))),
            _ => String::new(),
        };
        let head = if title.is_empty() { 0 } else { 20 };
        let cw = items.iter().chain([&title]).map(|s| text_w(s)).max().unwrap_or(0) + 16;
        let fit = ((w - 24) / cw).max(1) as usize;
        // La columna del cursor siempre a la vista, salvo que se haya corrido la lista.
        let last = cols.saturating_sub(fit);
        let scroll = if m.scroll > 0 { m.scroll.min(last) } else { (m.cursor / rows + 1).saturating_sub(fit).min(last) };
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
        let (text, ink) = if let Some(ask) = self.ask_text() {
            (ask, hue::sun())
        } else if self.gui.naming.is_some() {
            (t("tf.hint.name").to_string(), hue::sun())
        } else if !self.message.is_empty() {
            (self.message.clone(), tok::label())
        } else {
            let hint = match (self.gui.view, self.gui.tab) {
                (View::Browser, _) => "td.hint.browser",
                (View::Patterns, _) => "td.hint.patterns",
                _ if self.arm.is_some() => "td.hint.arm",
                _ if self.mode == PadMode::Scene => "td.hint.scene",
                (_, Tab::All) => "td.hint.all",
                _ => "td.hint.step",
            };
            (t(hint).replace("{cmd}", tele_ui::COMMAND_LABEL), tok::label_dim())
        };
        c.text(12, h - 18, &clip(&text, w - 24, 8), ink);
    }
}

/// El grupo de choke de un pad (0 = ninguno).
fn s_choke(kit: &Kit, pad: usize) -> u8 {
    kit.sounds[pad].values[Param::Choke as usize]
}
