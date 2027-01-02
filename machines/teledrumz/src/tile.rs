//! La miniatura: los pads, las ocho perillas asignables, el crossfader y los
//! dieciséis pasos de una página, para tocar sin abrir la ventana.

use crate::draw::{clip, draw_side, draw_xfade, leaf, small_r};
use crate::gui::{DETENTS, Drag, Hit, View};
use crate::model::*;
use crate::ui::{Holder, PadMode, TeledrumzUi};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::{Duration, Instant};
use tele_gfx::Canvas;
use tele_gfx::skin::{self, Transport, tok};
use tele_gfx::widgets::{Rect, small_c, text_c};
use tele_gfx::{MouseEvent, MouseKind};
use tele_ui::HostView;
use tele_ui::i18n::t;

/// El tamaño de la miniatura, con su encabezado.
pub const TILE_SIZE: (i32, i32) = (604, 304);
/// Cuánto se ve en la pantalla la perilla recién movida.
const SHOWN: Duration = Duration::from_millis(1500);

/// Lo que eligen los pads en vez de sonar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pick {
    Bank,
    /// Un pattern de ese banco.
    Pattern(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum TileHit {
    Screen,
    Level,
    /// Un pad cuando elige banco o pattern.
    Pick(usize),
    Knob(usize),
    Play,
    Stop,
    Roll,
    /// Más lenta o más rápida, la repetición.
    RollRate(i32),
    Bank,
    Pattern,
    Page,
}

#[derive(Default)]
pub(crate) struct Tile {
    pub pick: Option<Pick>,
    /// La repetición que pone la tecla retrig.
    pub rate: usize,
    /// La última perilla movida, para mostrarla.
    pub touched: Option<(usize, Instant)>,
}

/// Las repeticiones de [`TeledrumzUi::roll`].
const ROLLS: [&str; 3] = ["1/8", "1/16", "1/32"];

impl TeledrumzUi {
    /// Una perilla de la miniatura se movió: su valor se ve un momento.
    pub(crate) fn touch_macro(&mut self, k: usize) {
        self.gui.tile.touched = Some((k, Instant::now()));
    }

    pub(crate) fn draw_tile_body(&mut self, c: &mut Canvas, b: Rect, host: &HostView) {
        self.poll();
        self.gui.playing = host.playing;
        self.gui.hits.clear();
        self.follow_page();
        // Todo se mide desde la esquina de la miniatura, con su encabezado.
        let (x, y) = (b.x - 1, b.y - 21);
        skin::panel(c, Rect { x: x + 4, y: y + 24, w: TILE_SIZE.0 - 8, h: TILE_SIZE.1 - 28 });

        let modes = [(PadMode::Play, "play"), (PadMode::Mute, "mute"), (PadMode::Chrom, "chrom"), (PadMode::Scene, "scene")];
        for (i, (m, label)) in modes.into_iter().enumerate() {
            let on = self.mode == m && self.gui.tile.pick.is_none();
            self.tile_key(c, Rect { x: x + 10, y: y + 32 + i as i32 * 29, w: 46, h: 26 }, label, on, Hit::Mode(m));
        }
        let vol = self.value(Param::Vol);
        let color = self.tint_of(self.pad);
        let at = (x + 33, y + 192, 17);
        self.knob_face(c, at, vol, 127, &format!("{} vol", PAD_NAMES[self.pad]), &vol.to_string(), color, false, None);
        self.zone(Rect { x: at.0 - 23, y: at.1 - 31, w: 46, h: 62 }, Hit::Tile(TileHit::Level));

        for n in 0..TRACKS {
            let (col, row) = pad_place(n);
            let cell = Rect { x: x + 62 + col * 51, y: y + 32 + row * 51, w: 51, h: 51 };
            self.draw_tile_pad(c, cell, n);
        }

        let sx = x + 274;
        self.draw_tile_screen(c, Rect { x: sx, y: y + 32, w: 154, h: 120 });
        for k in 0..MACROS {
            let at = (x + 454 + (k as i32 % 4) * 41, y + 62 + (k as i32 / 4) * 66, 14);
            self.draw_tile_knob(c, k, at);
        }

        let ty = y + 160;
        let armed = self.shared.armed.load(std::sync::atomic::Ordering::Relaxed);
        for (i, (kind, ink, on, hit)) in [
            (Transport::Rec, tok::alert(), self.rec, Hit::Rec),
            (Transport::Play, tok::go(), self.run && (!armed || self.gui_blink()), Hit::Tile(TileHit::Play)),
            (Transport::Stop, tok::label(), false, Hit::Tile(TileHit::Stop)),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect { x: sx + i as i32 * 36, y: ty, w: 33, h: 26 };
            let dy = skin::key(c, r, on);
            skin::transport(c, r.cx(), r.y + 13 + dy, kind, ink);
            self.zone(r, hit);
        }
        let roll = self.roll.map_or("retrig", |i| ROLLS[i]);
        self.tile_key(c, Rect { x: sx + 114, y: ty, w: 24, h: 26 }, "<", false, Hit::Tile(TileHit::RollRate(-1)));
        self.tile_key(c, Rect { x: sx + 140, y: ty, w: 48, h: 26 }, roll, self.roll.is_some(), Hit::Tile(TileHit::Roll));
        self.tile_key(c, Rect { x: sx + 190, y: ty, w: 24, h: 26 }, ">", false, Hit::Tile(TileHit::RollRate(1)));
        let pick = self.gui.tile.pick;
        self.tile_key(c, Rect { x: sx + 222, y: ty, w: 48, h: 26 }, "bank", pick == Some(Pick::Bank), Hit::Tile(TileHit::Bank));
        self.tile_key(c, Rect { x: sx + 272, y: ty, w: 48, h: 26 }, "ptn", matches!(pick, Some(Pick::Pattern(_))), Hit::Tile(TileHit::Pattern));

        let y2 = y + 200;
        self.tile_key(c, Rect { x: sx, y: y2, w: 48, h: 28 }, "fill", self.fill, Hit::Fill);
        // Las páginas: la que se ve, encendida.
        let pages = self.length(self.pad).div_ceil(PAGE);
        small_c(c, sx + 80, y2 - 4, &format!("{}:{pages}", self.gui.page + 1), tok::label_dim());
        for n in 0..MAX_PAGES {
            let lit = if n == self.gui.page { Some(color) } else if n < pages { Some(skin::mix(tok::groove(), color, 0.4)) } else { None };
            skin::led(c, Rect { x: sx + 58 + n as i32 * 12, y: y2 + 14, w: 9, h: 5 }, lit);
        }
        self.tile_key(c, Rect { x: sx + 112, y: y2, w: 42, h: 28 }, "page", false, Hit::Tile(TileHit::Page));
        let sides = self.kit().sides;
        for (b, sx) in [(false, sx + 164), (true, sx + 292)] {
            let r = Rect { x: sx, y: y + 194, w: 28, h: 42 };
            draw_side(c, r, b, &(sides[b as usize] + 1).to_string(), self.arm == Some(b));
            self.zone(r, Hit::Arm(b));
        }
        let rail = Rect { x: sx + 206, y: y + 196, w: 72, h: 42 };
        draw_xfade(c, rail, self.xfade);
        self.zone(Rect { x: rail.x - 8, w: rail.w + 16, ..rail }, Hit::Xfade(rail));

        self.draw_tile_steps(c, x, y + 253, color);
    }

    fn tile_key(&mut self, c: &mut Canvas, r: Rect, label: &str, on: bool, hit: Hit) {
        let dy = skin::key(c, r, on);
        small_c(c, r.cx(), r.y + (r.h - 12) / 2 + dy, label, if on { tok::ink() } else { tok::label_dim() });
        self.zone(r, hit);
    }

    fn draw_tile_pad(&mut self, c: &mut Canvas, cell: Rect, n: usize) {
        let r = Rect { x: cell.x + 1, y: cell.y + 1, w: 48, h: 48 };
        if let Some(pick) = self.gui.tile.pick {
            let (now, used) = match pick {
                Pick::Bank => (n == self.pattern_index() / BANK, n < PATTERNS / BANK),
                Pick::Pattern(bank) => (bank * BANK + n == self.pattern_index(), true),
            };
            let state = match pick {
                _ if now => skin::Pad::Lit,
                Pick::Pattern(bank) if self.queued() == Some(bank * BANK + n) && self.gui_blink() => skin::Pad::Lit,
                Pick::Pattern(bank) if !self.patterns[bank * BANK + n].is_empty() => skin::Pad::Dim,
                Pick::Bank if used => skin::Pad::Dim,
                Pick::Bank => skin::Pad::Dead,
                _ => skin::Pad::Off,
            };
            let ink = skin::pad(c, r, leaf(), state, false);
            let label = match pick {
                Pick::Bank if used => ((b'a' + n as u8) as char).to_string(),
                Pick::Bank => String::new(),
                Pick::Pattern(_) => (n + 1).to_string(),
            };
            text_c(c, r.cx(), r.y + 15, &label, ink);
            return self.zone(cell, Hit::Tile(TileHit::Pick(n)));
        }
        self.zone(cell, Hit::Pad(n, cell));
        match self.pad_mode() {
            PadMode::Scene => {
                let ink = self.scene_face(c, r, n);
                let [a, b] = self.kit().sides.map(|s| s as usize == n);
                text_c(c, r.cx(), r.y + if a || b { 7 } else { 15 }, &(n + 1).to_string(), ink);
                let side = format!("{}{}", if a { "A" } else { "" }, if b { "B" } else { "" });
                text_c(c, r.cx(), r.y + 25, &side, ink);
            }
            PadMode::Chrom | PadMode::Vel => {
                let chrom = self.mode == PadMode::Chrom;
                let by = self.chrom_note(n) as i32 - CENTER as i32;
                let (now, label) = if chrom { (by == 0, signed(by)) } else { (self.vel == level_of(n), level_of(n).to_string()) };
                let color = self.tint_of(self.pad);
                let face = if now { color } else { skin::mix(tok::key(), color, if chrom && n.is_multiple_of(12) { 0.35 } else { 0.14 }) };
                skin::round_fill(c, r, 4, face);
                text_c(c, r.cx(), r.y + 15, &label, skin::over(face));
            }
            mode => {
                let (color, off) = (self.tint_of(n), self.silenced(n));
                let glow = self.light(n);
                let hit = glow > 0.05 && !off;
                let face = if off { tok::well() } else if mode == PadMode::Mute { skin::mix(tok::key(), color, 0.14) } else { tok::key() };
                let face = if hit { skin::mix(face, color, 0.35 + 0.65 * glow) } else { face };
                skin::round_fill(c, r, 4, face);
                if off {
                    skin::round_frame(c, r, 4, tok::edge());
                } else if mode == PadMode::Mute {
                    skin::round_frame(c, r, 4, skin::mix(tok::key(), color, 0.5));
                }
                if n == self.pad {
                    skin::focus(c, r);
                }
                let over = skin::over(face);
                text_c(c, r.cx(), r.y + 10, PAD_NAMES[n], if hit { over } else if off { tok::off() } else { color });
                let (label, ink) = if off { ("mute".to_string(), tok::alert()) } else { ((n + 1).to_string(), if hit { over } else { tok::label_dim() }) };
                small_c(c, r.cx(), r.y + 28, &label, ink);
            }
        }
    }

    fn draw_tile_knob(&mut self, c: &mut Canvas, k: usize, at: (i32, i32, i32)) {
        let (cx, cy, r) = at;
        self.zone(Rect { x: cx - 20, y: cy - 30, w: 40, h: 62 }, Hit::Tile(TileHit::Knob(k)));
        let Some((pad, p)) = self.macros()[k].filter(|&(pad, p)| p.used(self.model(pad))) else {
            skin::knob(c, cx, cy, r, 0.0, tok::edge(), tok::off());
            return small_c(c, cx, cy - r - 14, &macro_name(k).to_string(), tok::off());
        };
        let m = self.model(pad);
        let v = self.value_on(pad, p);
        let lit = self.locked_on(pad, p).then(|| if self.in_scene() { tok::lit() } else { self.tint_of(pad) });
        self.knob_face(c, at, v, p.max(m), &format!("{} {}", PAD_NAMES[pad], p.label(m)), &clip(&p.show(m, v), 40, 6), self.tint_of(pad), false, lit);
    }

    /// La pantalla: el sonido elegido, lo que tiene la scene o la perilla que
    /// se acaba de mover.
    fn draw_tile_screen(&mut self, c: &mut Canvas, s: Rect) {
        skin::screen(c, s);
        self.zone(s, Hit::Tile(TileHit::Screen));
        let color = self.tint_of(self.pad);
        c.rect(s.x + 1, s.y + 1, s.w - 2, 18, color);
        let over = skin::over(color);
        let x = c.text_small(s.x + 7, s.y + 4, &pattern_name(self.pattern_index()), over);
        let scene = self.mode == PadMode::Scene;
        let right = if scene { format!("scene {}", self.scene + 1) } else { format!("{} {}", self.pad + 1, self.sound().model.name()) };
        small_r(c, s.x + s.w - 7, s.y + 4, &clip(&right, s.x + s.w - 14 - x, 6), over);

        if let Some((k, _)) = self.gui.tile.touched.filter(|t| t.1.elapsed() < SHOWN)
            && let Some((pad, p)) = self.macros()[k]
        {
            let m = self.model(pad);
            let v = self.value_on(pad, p);
            small_c(c, s.cx(), s.y + 32, &format!("{} {}", PAD_NAMES[pad], p.full_label(m)), tok::label());
            let value = p.show(m, v);
            tele_gfx::widgets::text_big(c, s.cx() - tele_gfx::widgets::text_w(&value), s.y + 48, &value, 2, tok::lit());
            c.rect(s.x + 12, s.y + 96, s.w - 24, 5, tok::groove());
            c.rect(s.x + 12, s.y + 96, (s.w - 24) * v as i32 / p.max(m).max(1) as i32, 5, self.tint_of(pad));
            return;
        }
        if scene {
            let locks = &self.kit().scenes[self.scene].locks;
            let list: Vec<(usize, Param)> = (0..TRACKS).flat_map(|pad| ALL_PARAMS.into_iter().map(move |p| (pad, p))).filter(|&(pad, p)| locks[pad][p as usize] != NO_LOCK).collect();
            for (i, &(pad, p)) in list.iter().take(4).enumerate() {
                let (m, y) = (self.model(pad), s.y + 26 + i as i32 * 18);
                c.text_small(s.x + 8, y, &format!("{} {}", PAD_NAMES[pad], p.label(m)), tok::label());
                small_r(c, s.x + 92, y, &p.show(m, self.kit().sounds[pad].values[p as usize]), tok::off());
                c.text_small(s.x + 98, y, ">", tok::label_dim());
                small_r(c, s.x + 146, y, &p.show(m, locks[pad][p as usize]), tok::lit());
            }
            let text = if list.len() > 4 { format!("+{}", list.len() - 4) } else { t("td.tile_scene").into() };
            c.text_small(s.x + 8, s.y + 102, &clip(&text, s.w - 12, 6), tok::label_dim());
            return;
        }
        self.draw_wave(c, Rect { x: s.x + 2, y: s.y + 20, w: s.w - 4, h: 78 }, color);
        // El rótulo de la onda no: acá van el kit y el volumen.
        c.rect(s.x + 2, s.y + 84, s.w - 4, 18, tok::screen());
        c.text_small(s.x + 8, s.y + 102, &clip(&self.kit_name(self.kit_index()), 90, 6), tok::label_dim());
        let (m, p) = (self.model(self.pad), Param::S1);
        small_r(c, s.x + s.w - 8, s.y + 102, &format!("{} {}", p.label(m), p.show(m, self.value(p))), tok::label_dim());
    }

    fn draw_tile_steps(&mut self, c: &mut Canvas, x: i32, y: i32, color: u32) {
        let head = self.pos(self.pad).map(|p| p as usize);
        let len = self.length(self.pad);
        for i in 0..PAGE {
            let s = self.gui.page * PAGE + i;
            let r = Rect { x: x + 11 + i as i32 * 366 / 10, y, w: 34, h: 40 };
            let g = *self.trig(self.pad, s);
            let face = match g.kind {
                _ if s >= len => tok::well(),
                TrigKind::Hit => color,
                TrigKind::Lock => skin::mix(tok::key(), color, 0.3),
                TrigKind::Off => tok::key(),
            };
            skin::round_fill(c, r, 3, face);
            if s >= len {
                continue;
            }
            let on = g.kind == TrigKind::Hit;
            let ink = if on { skin::over(face) } else if i % 4 == 0 { tok::ink() } else { tok::label_dim() };
            text_c(c, r.cx(), r.y + 5, &(s + 1).to_string(), ink);
            if on {
                c.rect(r.x + 7, r.y + 28, 20 * g.get(Param::Vel) as i32 / 127, 3, ink);
            }
            if g.has_locks() {
                c.rect(r.x + 4, r.y + 4, 4, 4, if on { ink } else { color });
            }
            if head == Some(s) {
                skin::round_frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 4, tok::ink());
            }
            self.zone(r, Hit::Step(self.pad, s));
        }
    }

    // ---------- lo que hace ----------

    pub(crate) fn tile_hit(&mut self, hit: TileHit, e: MouseEvent, twice: bool) {
        match hit {
            TileHit::Screen => {}
            TileHit::Level if twice => self.set_value(Param::Vol, Param::Vol.default_value() as i32),
            TileHit::Level => self.gui.drag = Some(Drag::Value { pad: self.pad, p: Param::Vol, x: e.x, y: e.y, from: self.value(Param::Vol) as i32, rate: 1.0, step: false }),
            TileHit::Pick(n) => match self.gui.tile.pick {
                Some(Pick::Bank) if n < PATTERNS / BANK => self.gui.tile.pick = Some(Pick::Pattern(n)),
                Some(Pick::Pattern(bank)) => {
                    self.select_pattern(bank * BANK + n);
                    self.gui.tile.pick = None;
                }
                _ => {}
            },
            TileHit::Knob(k) => {
                let Some((pad, p)) = self.macros()[k] else {
                    self.message = t("td.knob_free").into();
                    return;
                };
                self.touch_macro(k);
                if twice {
                    return self.reset_value_on(pad, p);
                }
                self.gui.drag = Some(Drag::Macro(k, e.x, e.y, self.value_on(pad, p) as i32));
            }
            TileHit::Play => {
                self.set_run(true);
                self.restart();
            }
            TileHit::Stop => self.set_run(false),
            TileHit::Roll => self.roll = if self.roll.is_some() { None } else { Some(self.gui.tile.rate) },
            TileHit::RollRate(by) => {
                let rate = (self.roll.unwrap_or(self.gui.tile.rate) as i32 + by).clamp(0, ROLLS.len() as i32 - 1) as usize;
                self.gui.tile.rate = rate;
                self.roll = Some(rate);
            }
            TileHit::Bank => self.gui.tile.pick = if self.gui.tile.pick == Some(Pick::Bank) { None } else { Some(Pick::Bank) },
            TileHit::Pattern => {
                self.gui.tile.pick = match self.gui.tile.pick {
                    Some(Pick::Pattern(_)) => None,
                    _ => Some(Pick::Pattern(self.pattern_index() / BANK)),
                }
            }
            TileHit::Page => {
                let pages = self.length(self.pad).div_ceil(PAGE);
                (self.gui.page, self.gui.follow) = ((self.gui.page + 1) % pages, false);
            }
        }
    }

    pub(crate) fn tile_wheel(&mut self, hit: TileHit, d: i32) {
        match hit {
            TileHit::Level => self.nudge(Param::Vol, d * 3),
            TileHit::Knob(k) => {
                if let Some((pad, p)) = self.macros()[k] {
                    self.touch_macro(k);
                    let by = if p.max(self.model(pad)) as i32 > DETENTS { d * 2 } else { d };
                    self.nudge_on(pad, p, by);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn gui_tile_mouse(&mut self, e: MouseEvent) -> bool {
        // Las listas y preguntas son de la ventana.
        (self.gui.menu, self.gui.ask, self.gui.naming, self.gui.sends) = (None, None, None, false);
        if self.gui.view == View::Browser {
            self.close_browser();
        }
        let hit = self.gui.hit(e.x, e.y);
        let busy = self.gui.drag.is_some() || !self.held.is_empty();
        if e.kind == MouseKind::Down {
            self.message.clear();
            // Un modo de los pads saca la elección de pattern.
            if matches!(hit, Some(Hit::Mode(_) | Hit::Arm(_))) {
                self.gui.tile.pick = None;
            }
        }
        self.gui_mouse(e);
        match e.kind {
            MouseKind::Down | MouseKind::Wheel(_) => hit.is_some_and(|h| h != Hit::Tile(TileHit::Screen)),
            _ => busy,
        }
    }

    /// Un doble clic abre la ventana donde no hay nada que tocar.
    pub(crate) fn gui_tile_opens(&self, x: i32, y: i32) -> bool {
        matches!(self.gui.hit(x, y), None | Some(Hit::Tile(TileHit::Screen)))
    }

    /// Con la miniatura elegida, las letras tocan los pads en la misma grilla.
    pub(crate) fn gui_tile_key(&mut self, key: KeyEvent) -> bool {
        // Soltar sólo importa si la tecla sostenía un pad.
        if key.kind == KeyEventKind::Release {
            return matches!(key.code, KeyCode::Char(c) if self.lift(Holder::Key(c.to_ascii_lowercase())));
        }
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT) {
            return false;
        }
        if self.play_key(&key, true) {
            return true;
        }
        match key.code {
            KeyCode::Char('[') => self.turn_page(-1),
            KeyCode::Char(']') => self.turn_page(1),
            _ => return false,
        }
        true
    }
}
