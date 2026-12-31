//! La miniatura de teletrack en el lienzo del host: el frente de un
//! Octatrack. A la izquierda MIDI (que pasa los ocho botones a las pistas
//! MIDI; el mute de todo el MIDI va en la cabecera, que es del host), BANK y
//! PTN y el cambio de pattern; en el medio, ocho botones de pista (cuatro de
//! cada lado) que mutean y eligen, alrededor de una pantalla con el pattern
//! que suena y la onda del sample (o el roll de la pista MIDI); a la derecha,
//! ocho perillas que se asignan a parámetros de las pistas y el crossfader
//! entre A y B; y abajo dieciséis teclas con PAGE: los trigs de la pista o,
//! con A, B, PTN o BANK apretada, las scenes, los patterns o los bancos.

use super::*;
use tele_ui::TileIo;

/// Tamaño de la miniatura entera (con su cabecera), para el host.
/// Dos entran a lo ancho de una ventana de 1456.
pub const TILE_SIZE: (i32, i32) = (704, 304);
/// Teclas de la fila de abajo.
const KEYS: usize = 16;
/// Fondo de una tecla encendida en verde.
use tele_gfx::skin::{self, Pad, hue, tok};

/// Lo que eligen las dieciséis teclas cuando no son los trigs ni las scenes
/// (eso lo dice `scene_arm`, el mismo A o B apretado de la ventana).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) enum TileMode {
    #[default]
    Grid,
    Ptn,
    Bank,
}

/// Qué son ahora las dieciséis teclas.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Keys {
    Grid,
    /// La scene del lado A (`false`) o B.
    Scene(bool),
    Ptn,
    Bank,
}

/// Lo que el ratón tiene agarrado en la miniatura: el crossfader, o una
/// perilla (cuál, dónde se la tomó y con qué valor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TileDrag {
    Xfade,
    Knob(usize, i32, i32, i32),
    /// El botón de grabar, apretado.
    Rec,
}

/// Dónde cae cada cosa dentro del cuerpo de la miniatura.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TileLayout {
    pub buttons: [Rect; 8],
    pub screen: Rect,
    pub midi: Rect,
    /// El transporte de la máquina: grabar, play y stop.
    pub rec: Rect,
    pub play: Rect,
    pub stop: Rect,
    pub bank: Rect,
    pub ptn: Rect,
    pub prev: Rect,
    pub retrig: Rect,
    pub next: Rect,
    /// La zona de cada perilla, con su rótulo.
    pub knobs: [Rect; MACROS],
    pub a: Rect,
    pub b: Rect,
    pub xfade: Rect,
    /// Dónde empieza el renglón que dice qué son las teclas.
    pub caption: (i32, i32),
    pub keys: [Rect; KEYS],
    pub page: Rect,
}

pub(crate) fn tile_layout(body: Rect) -> TileLayout {
    let (x0, y1) = (body.x + 9, body.y + 7);
    // Izquierda.
    let midi = Rect { x: x0, y: y1, w: 60, h: 30 };
    let [rec, play, stop] = std::array::from_fn(|i| Rect { x: x0 + i as i32 * 42, y: y1 + 98, w: 40, h: 30 });
    let bank = Rect { x: x0, y: y1 + 132, w: 60, h: 30 };
    let ptn = Rect { x: x0 + 64, y: y1 + 132, w: 60, h: 30 };
    let prev = Rect { x: x0, y: y1 + 166, w: 30, h: 30 };
    let retrig = Rect { x: x0 + 32, y: y1 + 166, w: 60, h: 30 };
    let next = Rect { x: x0 + 94, y: y1 + 166, w: 30, h: 30 };
    // Centro: cuatro pistas de cada lado de la pantalla.
    let tx = x0 + 136;
    let buttons = std::array::from_fn(|i| Rect { x: if i < 4 { tx } else { tx + 300 }, y: y1 + (i as i32 % 4) * 51, w: 48, h: 43 });
    let screen = Rect { x: tx + 56, y: y1, w: 236, h: 196 };
    // Derecha: dos filas de cuatro perillas y, abajo, A, el crossfader y B.
    let rx = x0 + 496;
    let knobs = std::array::from_fn(|i| Rect { x: rx + (i as i32 % 4) * 47, y: y1 + (i as i32 / 4) * 62, w: 47, h: 56 });
    let a = Rect { x: rx, y: y1 + 154, w: 30, h: 36 };
    let b = Rect { x: rx + 158, y: y1 + 154, w: 30, h: 36 };
    let xfade = Rect { x: rx + 34, y: y1 + 140, w: 120, h: 56 };
    // Abajo: las dieciséis teclas, todas a la misma distancia, y PAGE.
    let ky = y1 + 224;
    let keys = std::array::from_fn(|i| Rect { x: x0 + i as i32 * 578 / 15, y: ky, w: 34, h: 44 });
    let page = Rect { x: x0 + 624, y: ky, w: 60, h: 44 };
    TileLayout { buttons, screen, midi, rec, play, stop, bank, ptn, prev, retrig, next, knobs, a, b, xfade, caption: (x0, y1 + 203), keys, page }
}

/// Extremos del recorrido del crossfader dentro de su recuadro.
fn xfade_span(r: Rect) -> (i32, i32) {
    (r.x + 10, r.x + r.w - 10)
}

/// Una tecla con su lámpara: encendida (y apretada) de `color`.
fn button(c: &mut Canvas, r: Rect, label: &str, on: bool, color: u32) {
    let dy = skin::key(c, r, on);
    skin::lamp(c, r, on.then_some(color));
    // Leyenda chica y tenue; apretado, clara.
    tele_gfx::widgets::small_c(c, r.cx(), r.y + (r.h - 12) / 2 + 3 + dy, &label.to_lowercase(), if on { tok::ink() } else { tok::label_dim() });
}

/// Un medidor chico de luces: verdes, y rojas desde el 90 %.
fn level_bar(c: &mut Canvas, r: Rect, level: f32) {
    let n = r.w / 4;
    for k in 0..n {
        let pos = k as f32 / n as f32;
        let lit = level > 0.0 && pos < level.clamp(0.0, 1.0);
        let color = if !lit { tok::unlit() } else if pos >= 0.9 { tok::alert() } else { tok::go() };
        c.rect(r.x + k * 4, r.y, 3, r.h, color);
    }
}

/// Un disco lleno.
fn disc(c: &mut Canvas, cx: i32, cy: i32, r: i32, color: u32) {
    for dy in -r..=r {
        let half = (((r * r - dy * dy) as f32).sqrt() + 0.35) as i32;
        c.rect(cx - half, cy + dy, 2 * half + 1, 1, color);
    }
}

/// Un carrete del casete: la cinta enrollada, su borde, y la maza clara con
/// seis dientes, girada `angle` radianes.
fn reel(c: &mut Canvas, cx: i32, cy: i32, r: i32, angle: f32, tan: u32) {
    disc(c, cx, cy, r, skin::mix(tok::groove(), tan, 0.25));
    disc(c, cx, cy, r - 2, skin::mix(tok::groove(), tan, 0.14));
    disc(c, cx, cy, r * 7 / 10, tok::well());
    disc(c, cx, cy, r * 7 / 10 - 2, tok::groove());
    let hub = r / 2;
    disc(c, cx, cy, hub, tan);
    // Los dientes: seis muescas oscuras que salen del centro.
    let core = hub * 5 / 11;
    for k in 0..6 {
        let a = angle + k as f32 * std::f32::consts::FRAC_PI_3;
        let (sin, cos) = a.sin_cos();
        for d in core..=hub * 8 / 11 {
            let (x, y) = (cx as f32 + cos * d as f32, cy as f32 + sin * d as f32);
            c.rect(x.round() as i32 - 1, y.round() as i32 - 1, 3, 3, tok::groove());
        }
    }
    disc(c, cx, cy, core, tok::groove());
}

/// Una letra una vez y media más grande que la del texto (12×24).
fn letter(c: &mut Canvas, x: i32, y: i32, ch: char, color: u32) {
    let g = tele_gfx::font::glyph(ch);
    for (dy, row) in g.rows.iter().enumerate() {
        for dx in (0..8).filter(|dx| row >> (15 - dx) & 1 != 0) {
            let (px, py) = (dx * 3 / 2, dy as i32 * 3 / 2);
            c.rect(x + px, y + py, (dx + 1) * 3 / 2 - px, (dy as i32 + 1) * 3 / 2 - py, color);
        }
    }
}

/// La letra de un banco: la de sus patterns ("A01" → "A").
fn bank_label(bank: usize) -> String {
    let label = pattern_label(bank * PATTERNS);
    label[..label.len().saturating_sub(2)].to_string()
}

impl TeletrackUi {
    /// Las ocho pistas que muestran los botones: las de audio o las MIDI.
    pub(crate) fn tile_base(&self) -> usize {
        if is_midi(self.track) { TRACKS } else { 0 }
    }

    fn tile_keys(&self) -> Keys {
        match (self.gui.scene_arm, self.gui.tile_mode) {
            (Some(side), _) => Keys::Scene(side),
            (None, TileMode::Grid) => Keys::Grid,
            (None, TileMode::Ptn) => Keys::Ptn,
            (None, TileMode::Bank) => Keys::Bank,
        }
    }

    /// Las teclas vuelven a ser los trigs (Esc, o después de elegir).
    pub(crate) fn tile_release(&mut self) -> bool {
        let held = self.gui.scene_arm.take().is_some() | (self.gui.tile_mode != TileMode::Grid);
        self.gui.tile_mode = TileMode::Grid;
        held
    }

    /// De la pista elegida: cuántas páginas de dieciséis pasos tiene y cuál
    /// se ve en las teclas.
    fn tile_pages(&self) -> (usize, usize) {
        let pages = self.pat().track_len(self.track).max(1).div_ceil(KEYS);
        (self.gui.tile_page.min(pages - 1), pages)
    }

    /// Páginas de dieciséis bancos, y cuál se ve.
    fn tile_bank_pages(&self) -> (usize, usize) {
        let pages = self.song.banks.max(1).div_ceil(KEYS);
        (self.gui.tile_bank_page.min(pages - 1), pages)
    }

    fn pattern_used(&self, id: usize) -> bool {
        self.song.patterns.get(id).is_some_and(|p| p.as_ref().is_some_and(|p| !p.is_empty()))
    }

    pub(crate) fn draw_tile_body(&mut self, c: &mut Canvas, body: Rect, host: &HostView, io: &TileIo) {
        let l = tile_layout(body);
        let (midi, base) = (is_midi(self.track), self.tile_base());
        for (i, &b) in l.buttons.iter().enumerate() {
            let track = base + i;
            let (color, _) = colors(track);
            let (selected, muted) = (track == self.track, self.silenced(track));
            // La elegida queda apretada. La lámpara: del matiz de la pista
            // (celeste las de audio, violeta las MIDI) si suena
            // (más viva con cada paso que tiene un trig), amarilla en solo y
            // apagada si está muteada.
            let step = self.shared.pos[track].load(Ordering::Relaxed);
            let lit = host.playing && step >= 0 && self.trig(track, step as usize).on;
            let dy = skin::key(c, b, selected);
            let lamp = if muted { None } else if self.solos[track] { Some(hue::sun()) } else { Some(if lit { skin::mix(color, tok::ink(), 0.45) } else { color }) };
            skin::lamp(c, b, lamp);
            let ink = if muted { tok::off() } else if selected { tok::ink() } else { tok::label() };
            text_c(c, b.cx(), b.y + (b.h - 16) / 2 + 2 + dy, &track_label(track).to_lowercase(), ink);
        }
        self.draw_tile_screen(c, l.screen, host, io);
        let keys = self.tile_keys();
        button(c, l.midi, "midi", midi, midi_tint().0);
        // El transporte de la máquina. Play: verde andando; esperando el
        // compás del host, titila. Grabar todavía no hace nada.
        let run = self.shared.run.load(Ordering::Relaxed);
        let blink = host.beat.fract() < 0.5;
        let (going, armed) = (run == crate::RUN_ON && host.playing, run == crate::RUN_ARMED);
        // Grabar: habilitado sólo si la pista no tiene nada que pisar (sin
        // sample la de audio, sin trigs la MIDI). Rojo grabando; titila
        // mientras espera su marca para empezar o terminar.
        let stage = self.rec_stage();
        let rec_lit = stage == crate::REC_ROLLING || (stage != crate::REC_IDLE && super::blink_on());
        let dy = skin::key(c, l.rec, stage != crate::REC_IDLE);
        skin::lamp(c, l.rec, rec_lit.then_some(tok::alert()));
        let ink = if rec_lit { tok::alert() } else { skin::mix(tok::key(), tok::alert(), if self.rec_open(self.track) { 0.7 } else { 0.22 }) };
        skin::transport(c, l.rec.cx(), l.rec.y + 18 + dy, skin::Transport::Rec, ink);
        // Al terminar una toma, el renglón cuenta qué quedó.
        let taking = self.take.is_some();
        if std::mem::replace(&mut self.gui.tile_had_take, taking) && !taking && !self.message.is_empty() {
            self.gui.tile_note = Some((self.message.clone(), std::time::Instant::now()));
        }
        let lit = going || (armed && blink);
        let dy = skin::key(c, l.play, run != crate::RUN_OFF);
        skin::lamp(c, l.play, lit.then_some(tok::go()));
        skin::transport(c, l.play.cx(), l.play.y + 18 + dy, skin::Transport::Play, if lit { tok::go() } else if run == crate::RUN_ON { skin::mix(tok::key(), tok::go(), 0.55) } else { tok::label_dim() });
        let dy = skin::key(c, l.stop, run == crate::RUN_OFF);
        skin::lamp(c, l.stop, None);
        skin::transport(c, l.stop.cx(), l.stop.y + 18 + dy, skin::Transport::Stop, if run == crate::RUN_OFF { tok::ink() } else { tok::label_dim() });
        // Qué banco y qué pattern suenan lo dice la pantalla.
        button(c, l.bank, "bank", keys == Keys::Bank, tok::lit());
        button(c, l.ptn, "ptn", keys == Keys::Ptn, tok::lit());
        // Se encienden al apretarlos y titilan mientras esperan.
        button(c, l.prev, "<", self.one_shot_lit(super::Button::Prev), tok::go());
        button(c, l.retrig, "retrig", self.one_shot_lit(super::Button::Retrig), tok::go());
        button(c, l.next, ">", self.one_shot_lit(super::Button::Next), tok::go());
        self.draw_tile_knobs(c, &l);
        // A y B, con la scene que tiene cada lado, y el crossfader entre los dos.
        for (r, label, side) in [(l.a, 'A', false), (l.b, 'B', true)] {
            let on = keys == Keys::Scene(side);
            let dy = skin::key(c, r, on);
            letter(c, r.cx() - 6, r.y + 5 + dy, label, if on { tok::lit() } else { tok::ink() });
        }
        let x = l.xfade;
        let dragged = self.gui.tile_drag == Some(TileDrag::Xfade);
        let (lo, hi) = xfade_span(x);
        let tick = skin::mix(tok::panel(), tok::label(), 0.25);
        for k in 0..=10 {
            c.rect(lo + k * (hi - lo) / 10, x.y + 4, 1, if k % 5 == 0 { 10 } else { 6 }, if k % 5 == 0 { tok::focus() } else { tick });
        }
        skin::slot(c, lo - 8, x.y + x.h / 2 + 6, hi - lo + 17, 4);
        let kx = lo + (self.xfade() as i32 * (hi - lo)) / 127;
        skin::fader_cap(c, kx, x.y + 18 + (x.h - 22) / 2, 15, x.h - 22, true, if dragged { tok::lit() } else { tok::ink() });
        self.draw_tile_keys(c, &l, keys, host);
    }

    /// Las ocho perillas: cada una con el nombre de lo que mueve y, en su
    /// esquina, el número de la pista. Las libres, apagadas.
    fn draw_tile_knobs(&mut self, c: &mut Canvas, l: &TileLayout) {
        for (k, z) in l.knobs.iter().enumerate() {
            let (cx, cy) = (z.cx(), z.y + 18);
            let dragged = matches!(self.gui.tile_drag, Some(TileDrag::Knob(d, ..)) if d == k);
            let (Some((track, p)), Some(value), Some(label)) = (self.macros()[k], self.macro_value(k), self.macro_label(k)) else {
                skin::knob(c, cx, cy, 16, 0.0, tok::edge(), tok::off());
                text_c(c, cx, cy + 20, &macro_name(k).to_lowercase().to_string(), tok::off());
                continue;
            };
            // El arco, del matiz de su pista; agarrada, la leyenda encendida.
            super::param_knob(c, cx, cy, 16, p, value, colors(track).0, tok::ink());
            text_c(c, cx, cy + 20, &label.chars().take(5).collect::<String>().to_lowercase(), if dragged { tok::lit() } else { tok::label() });
            // El número de su pista, chico y apartado del arco.
            c.text_small(cx - 25, z.y - 3, &(track % TRACKS + 1).to_string(), colors(track).0);
        }
    }

    /// El renglón que dice qué son las teclas, las dieciséis teclas y PAGE.
    fn draw_tile_keys(&mut self, c: &mut Canvas, l: &TileLayout, keys: Keys, host: &HostView) {
        let track = self.track;
        let (color, _) = colors(track);
        let (caption, ink) = match keys {
            // Sueltas son los trigs de la pista elegida: no hace falta decirlo.
            Keys::Grid => (String::new(), tok::label_dim()),
            Keys::Scene(side) => (t("tt.tile_scene").replace("{side}", if side { "B" } else { "A" }), tok::lit()),
            Keys::Ptn => (t("tt.tile_ptn").replace("{bank}", &bank_label(self.gui.tile_bank)), tok::lit()),
            Keys::Bank => (t("tt.tile_bank").to_string(), tok::lit()),
        };
        // Un aviso reciente (grabar) ocupa el renglón mientras está libre.
        let note = self.gui.tile_note.as_ref().filter(|(_, at)| at.elapsed() < std::time::Duration::from_secs(4)).map(|(text, _)| text.clone());
        let (caption, ink) = match note {
            Some(note) if caption.is_empty() => (note.chars().take(74).collect(), hue::sun()),
            _ => (caption, ink),
        };
        text(c, l.caption.0, l.caption.1, &caption.to_lowercase(), ink);
        // Con una perilla agarrada, a la derecha, qué mueve y cuánto vale.
        if let Some(TileDrag::Knob(k, ..)) = self.gui.tile_drag
            && let (Some((of, p)), Some(value), Some(label)) = (self.macros()[k], self.macro_value(k), self.macro_label(k))
        {
            text_r(c, l.page.x + l.page.w, l.caption.1, &format!("{} {label} {}", track_label(of), self.fmt_value(p, value)).to_lowercase(), tok::lit());
        }
        let (page, pages) = self.tile_pages();
        let (bank_page, bank_pages) = self.tile_bank_pages();
        let len = self.pat().track_len(track);
        let at = self.shared.pos[track].load(Ordering::Relaxed);
        let (pattern, queued) = (self.pattern_index(), self.shared.queued.load(Ordering::Relaxed));
        let (scene_a, scene_b) = (self.part().scene_a as usize, self.part().scene_b as usize);
        for (i, &r) in l.keys.iter().enumerate() {
            // Encendida, con algo adentro, su número y la marca de la esquina.
            let (lit, used, label, tag) = match keys {
                Keys::Grid => {
                    let step = page * KEYS + i;
                    if step >= len {
                        skin::pad(c, r, color, Pad::Dead, false);
                        continue;
                    }
                    let trig = self.trig(track, step);
                    (trig.on, trig.on, format!("{}", i + 1), if trig.on && trig.locks != EMPTY_LOCKS { "•" } else { "" })
                }
                Keys::Scene(side) => {
                    let used = self.part().scenes[i].iter().any(|locks| *locks != EMPTY_LOCKS);
                    let tag = if i == scene_a { "A" } else if i == scene_b { "B" } else { "" };
                    (i == if side { scene_b } else { scene_a }, used, format!("{}", i + 1), tag)
                }
                Keys::Ptn => {
                    let id = self.gui.tile_bank * PATTERNS + i;
                    (id == pattern, self.pattern_used(id), format!("{:02}", i + 1), if queued >= 0 && queued as usize == id && id != pattern { ">" } else { "" })
                }
                Keys::Bank => {
                    let bank = bank_page * KEYS + i;
                    if bank >= self.song.banks {
                        skin::pad(c, r, color, Pad::Dead, false);
                        continue;
                    }
                    let used = (0..PATTERNS).any(|n| self.pattern_used(bank * PATTERNS + n));
                    (bank == pattern / PATTERNS, used, bank_label(bank), "")
                }
            };
            // Pads de tres estados: los trigs, del matiz de la pista; lo
            // que se elige, encendida, y tenue lo que tiene algo adentro.
            let shade = if keys == Keys::Grid { color } else { hue::main() };
            let state = if lit { Pad::Lit } else if used { Pad::Dim } else { Pad::Off };
            let head = keys == Keys::Grid && host.playing && at >= 0 && at as usize == page * KEYS + i;
            let ink = skin::pad(c, r, shade, state, head);
            // Cada cuatro, el recuadro interno de las teclas del Octatrack.
            if i.is_multiple_of(4) {
                skin::pad_mark(c, r, state, ink);
            }
            // Más clara la leyenda de cada negra.
            let ink = if state == Pad::Off && i.is_multiple_of(4) { tok::label() } else { ink };
            let label = label.to_lowercase();
            text_c(c, r.cx(), r.y + 13, &label, ink);
            c.rect(r.cx() - text_w(&label) / 2 - 1, r.y + 31, text_w(&label) + 2, 1, ink);
            if !tag.is_empty() {
                text_r(c, r.x + r.w - 5, r.y + 1, &tag.to_lowercase(), if lit { ink } else { shade });
            }
        }
        // Debajo, cuánto lleva el pattern antes de volver a empezar.
        let (x, end) = (l.keys[0].x, l.page.x + l.page.w);
        self.draw_pattern_progress(c, x, l.page.y + l.page.h + 2, end - x, host);
        // PAGE: qué página se ve, de cuántas (como las luces del Octatrack).
        let (shown, of) = match keys {
            Keys::Grid => (page, pages),
            Keys::Bank => (bank_page, bank_pages),
            _ => (0, 1),
        };
        skin::key(c, l.page, false);
        text_c(c, l.page.cx(), l.page.y + 5, "page", if of > 1 { tok::label() } else { tok::off() });
        text_c(c, l.page.cx(), l.page.y + 21, &format!("{}:{of}", shown + 1), if of > 1 { tok::ink() } else { tok::off() });
    }

    /// La pantalla: arriba el pattern y los niveles, en el medio la onda o el
    /// roll, y abajo qué pista es.
    fn draw_tile_screen(&mut self, c: &mut Canvas, r: Rect, host: &HostView, io: &TileIo) {
        skin::screen(c, r);
        let track = self.track;
        let (color, _) = colors(track);
        // Cabecera: el pattern que suena, el que viene, y lo que entra y sale.
        let pattern = self.pattern_index();
        c.text(r.x + 6, r.y + 2, &format!("ptn {}", pattern_label(pattern).to_lowercase()), tok::lit());
        let queued = self.shared.queued.load(Ordering::Relaxed);
        if queued >= 0 && queued as usize != pattern && (host.beat.fract() < 0.5 || !host.playing) {
            text(c, r.x + 70, r.y + 2, &format!("> {}", pattern_label(queued as usize).to_lowercase()), glass(0.66));
        }
        let (bar, gap) = (28, 6);
        let mut x = r.x + r.w - 6;
        for (label, level) in [("out", io.level_out), ("in", io.level_in)] {
            x -= bar;
            level_bar(c, Rect { x, y: r.y + 7, w: bar, h: 6 }, level);
            x -= 4 + text_w(label);
            text(c, x, r.y + 2, label, glass(0.5));
            x -= gap;
        }
        c.rect(r.x + 2, r.y + 19, r.w - 4, 1, glass(0.2));
        let area = Rect { x: r.x + 4, y: r.y + 22, w: r.w - 8, h: r.h - 22 - 20 };
        // Grabando, la pantalla es la casetera.
        if let Some(of) = self.take.as_ref().map(|t| t.track) {
            return self.draw_tile_deck(c, r, area, of);
        }
        let muted = self.silenced(track);
        if is_midi(track) {
            self.draw_tile_roll(c, area, host, if muted { skin::mix(tok::screen(), color, 0.3) } else { color });
        } else {
            self.draw_tile_wave(c, area, if muted { skin::mix(tok::screen(), color, 0.3) } else { color });
        }
        // Pie: la pista y, a la derecha, qué se ve.
        let label = format!("{} {}", track_label(track), self.track_name(track).unwrap_or_else(|| "—".into()));
        let room = ((r.w - 12) / 8 - 12).max(4) as usize;
        text(c, r.x + 6, r.y + r.h - 18, &label.chars().take(room).collect::<String>().to_lowercase(), glass(if muted { 0.35 } else { 0.66 }));
        let right = if is_midi(track) {
            format!("len {}", self.pat().track_len(track))
        } else {
            // Una toma sin guardar: todavía se puede volver a grabar encima.
            match (self.track_slot(track).is_some_and(|s| self.pool[s].fresh.get()), self.shown_slice(track)) {
                (true, _) => "take".to_string(),
                (false, 0) => "all".to_string(),
                (false, n) => format!("sl {n}"),
            }
        };
        text_r(c, r.x + r.w - 6, r.y + r.h - 18, &right, glass(0.5));
    }

    /// La casetera: el casete con sus dos carretes, que giran mientras
    /// graba, y debajo cómo va la toma (esperando su marca, cuánto lleva).
    fn draw_tile_deck(&mut self, c: &mut Canvas, r: Rect, a: Rect, track: usize) {
        let Some(take) = self.take.as_ref() else { return };
        let stage = self.rec_stage();
        let rolling = matches!(stage, crate::REC_ROLLING | crate::REC_CLOSING);
        let count = self.shared.rec_count.load(Ordering::Relaxed);
        let rate = self.audio_rate();
        // Cuánto lleva: el audio, por lo grabado; el MIDI, por el reloj.
        let secs = if !rolling {
            0.0
        } else if is_midi(track) {
            take.since.elapsed().as_secs_f32()
        } else {
            count as f32 / rate.max(1.0)
        };
        let tan = if rolling { hue::coral() } else { skin::mix(tok::screen(), hue::coral(), 0.55) };
        // El casete, hundido en la pantalla.
        let k = Rect { x: a.x + 4, y: a.y + 4, w: a.w - 8, h: a.h - 8 };
        skin::inlay(c, k, 2, tok::groove());
        let win = Rect { x: k.x + 8, y: k.y + 8, w: k.w - 16, h: k.h - 16 };
        c.rect(win.x, win.y, win.w, win.h, tok::frame());
        c.frame(win.x, win.y, win.w, win.h, skin::mix(tok::frame(), tan, 0.55));
        // La cinta entre los carretes: clara arriba y abajo, oscura al medio.
        let cy = win.y + win.h / 2;
        let band = win.h * 3 / 10;
        c.rect(win.x + 1, cy - band, win.w - 2, 2 * band, tan);
        c.rect(win.x + 1, cy - band + 9, win.w - 2, 2 * band - 18, tok::well());
        let radius = (win.h / 2 - 2).min(win.w / 4 - 2);
        // Giran para el mismo lado, como en una casetera; quietos mientras espera.
        let angle = if rolling { take.since.elapsed().as_secs_f32() * 2.6 } else { 0.0 };
        for cx in [win.x + win.w / 4 + 2, win.x + win.w * 3 / 4 - 2] {
            reel(c, cx, cy, radius, angle, tan);
        }
        // Pie: la pista y cómo va.
        let y = r.y + r.h - 18;
        let blink = super::blink_on();
        let (dot, status) = match stage {
            crate::REC_ROLLING => (true, "rec".to_string()),
            crate::REC_CLOSING => (blink, format!("rec · end {}", quant_label(take.quant).to_lowercase())),
            // Sin espera arranca apenas el motor la toma.
            _ if take.quant == QUANT_DIRECT => (blink, "rec".to_string()),
            _ => (blink, format!("wait {}", quant_label(take.quant).to_lowercase())),
        };
        if dot {
            disc(c, r.x + 11, y + 8, 4, tok::alert());
        }
        text(c, r.x + 20, y, &format!("{} {status}", track_label(track).to_lowercase()), glass(0.8));
        let right = if is_midi(track) { format!("{count} notes") } else { format!("{:02}:{:04.1}", (secs / 60.0) as u32, secs % 60.0) };
        text_r(c, r.x + r.w - 6, y, &right, tok::lit());
    }

    /// El sample, o el slice de la pista si tiene SLIC, con una línea por
    /// donde va sonando.
    fn draw_tile_wave(&mut self, c: &mut Canvas, a: Rect, color: u32) {
        let track = self.track;
        let Some(slot) = self.track_slot(track) else {
            text_c(c, a.cx(), a.y + a.h / 2 - 8, "no sample", glass(0.4));
            return;
        };
        let sample = Arc::clone(&self.pool[slot].sample);
        let slices = &self.pool[slot].slices;
        let (from, to) = match self.shown_slice(track) {
            n @ 1.. if n <= slices.len() => (slices[n - 1].0, slices[n - 1].1),
            _ => (0.0, 1.0),
        };
        let len = sample.len();
        let (ia, ib) = ((from * len as f32) as usize, ((to * len as f32).ceil() as usize).min(len));
        let key = (Arc::as_ptr(&sample) as usize, a.w, ia, ib);
        if self.gui.tile_wave.as_ref().is_none_or(|w| w.0 != key) {
            self.gui.tile_wave = Some((key, sample.peaks(ia.min(ib), ib, a.w as usize)));
        }
        let (mid, half) = (a.y + a.h / 2, (a.h / 2 - 2) as f32);
        c.rect(a.x, mid, a.w, 1, glass(0.18));
        if let Some((_, cols)) = &self.gui.tile_wave {
            for (i, &(lo, hi)) in cols.iter().enumerate() {
                let (ya, yb) = (mid - (hi * half) as i32, mid - (lo * half) as i32);
                c.rect(a.x + i as i32, ya, 1, (yb - ya).max(1), color);
            }
        }
        // Con el sample entero, dónde empieza cada slice.
        if to - from > 0.999 {
            for &(s, ..) in slices.iter() {
                c.rect(a.x + (s * a.w as f32) as i32, a.y, 1, 4, col::mid());
            }
        }
        if let Some(at) = self.playing_at(track)
            && at >= from
            && at <= to
        {
            let x = a.x + ((at - from) / (to - from).max(1e-6) * (a.w - 1) as f32) as i32;
            c.rect(x, a.y, 1, a.h, col::bright());
        }
    }

    /// Los trigs de la pista MIDI contra el tiempo: una barra por paso, a la
    /// altura de su nota, y una línea en el paso que suena.
    fn draw_tile_roll(&mut self, c: &mut Canvas, a: Rect, host: &HostView, color: u32) {
        let track = self.track;
        let len = self.pat().track_len(track).max(1);
        let x_of = |i: usize| a.x + (i as i32 * a.w) / len as i32;
        // Las rayas de cada tiempo.
        for i in (0..len).step_by(4) {
            c.rect(x_of(i), a.y, 1, a.h, if i % 16 == 0 { col::line() } else { col::panel() });
        }
        let base = self.part().tracks[track].params[Param::Note as usize];
        let notes: Vec<Option<u8>> = (0..len)
            .map(|s| {
                let trig = self.trig(track, s);
                trig.on.then(|| if trig.locks[Param::Note as usize] == NO_LOCK { base } else { trig.locks[Param::Note as usize] })
            })
            .collect();
        let (lo, hi) = notes.iter().flatten().fold((u8::MAX, 0u8), |(lo, hi), &n| (lo.min(n), hi.max(n)));
        // Al menos una octava de alto, centrada en lo que haya.
        let (lo, hi) = if hi < lo { (base.saturating_sub(6), base.saturating_add(6)) } else { (lo.min(hi.saturating_sub(12)), hi) };
        let span = (hi - lo).max(1) as i32;
        for (s, note) in notes.iter().enumerate() {
            if let Some(&n) = note.as_ref() {
                let y = a.y + a.h - 4 - ((n - lo) as i32 * (a.h - 4)) / span;
                let w = (x_of(s + 1) - x_of(s) - 1).max(2);
                c.rect(x_of(s), y - 1, w.max(3), 4, color);
            }
        }
        let step = self.shared.pos[track].load(Ordering::Relaxed);
        if host.playing && step >= 0 {
            c.rect(x_of(step as usize % len), a.y, 1, a.h, col::bright());
        }
    }

    /// El trackpad sobre una perilla: la mueve como al arrastrarla, todo el
    /// recorrido en 127 px. Lo que no llega a un paso queda para el próximo.
    pub(crate) fn tile_scroll(&mut self, body: Rect, x: i32, y: i32, px: f32) -> bool {
        let l = tile_layout(body);
        let Some(k) = l.knobs.iter().position(|z| z.contains(x, y)) else { return false };
        let Some((value, (_, p))) = self.macro_value(k).zip(self.macros()[k]) else { return true };
        let range = (p.info().max - p.info().min) as f32;
        let pending = match self.gui.knob_scroll {
            Some((of, pending)) if of == k && pending * px >= 0.0 => pending,
            _ => 0.0,
        } + px * range / 127.0;
        let whole = pending.trunc();
        self.gui.knob_scroll = Some((k, pending - whole));
        if whole != 0.0 {
            self.set_macro(k, value as i32 + whole as i32);
        }
        true
    }

    /// Una de las dieciséis teclas: prende o apaga el trig de ese paso o,
    /// con A, B, PTN o BANK apretada, elige la scene, el pattern o el banco.
    pub(crate) fn tile_key_press(&mut self, i: usize) {
        match self.tile_keys() {
            Keys::Grid => {
                let step = self.tile_pages().0 * KEYS + i;
                if step < self.pat().track_len(self.track) {
                    self.toggle_trig(self.track, step);
                }
            }
            // A o B sigue apretada: se puede probar otra scene.
            Keys::Scene(side) => self.select_scene(side, i),
            Keys::Ptn => {
                self.select_pattern(self.gui.tile_bank * PATTERNS + i);
                self.gui.tile_mode = TileMode::Grid;
            }
            // Elegido el banco, las teclas pasan a ser sus patterns.
            Keys::Bank => {
                let bank = self.tile_bank_pages().0 * KEYS + i;
                if bank < self.song.banks {
                    self.gui.tile_bank = bank;
                    self.gui.tile_mode = TileMode::Ptn;
                }
            }
        }
    }

    /// Un evento del ratón sobre la miniatura. `false` = no era de un botón:
    /// el host abre la máquina (o la mueve).
    pub(crate) fn tile_click(&mut self, body: Rect, e: MouseEvent) -> bool {
        let l = tile_layout(body);
        let base = self.tile_base();
        let over = |rects: &[Rect]| rects.iter().position(|r| r.contains(e.x, e.y));
        let xfade_to = |ui: &mut Self, x: i32| {
            let (lo, hi) = xfade_span(l.xfade);
            ui.set_xfade(((x - lo) * 127 + (hi - lo) / 2) / (hi - lo).max(1));
        };
        match e.kind {
            MouseKind::Down => {
                let bank = self.pattern_index() / PATTERNS;
                if let Some(i) = over(&l.buttons) {
                    // Con ⌘ la mutea (como su número en el teclado); con Shift, solo.
                    let track = base + i;
                    if e.command {
                        self.toggle_mute(track);
                    } else if e.shift {
                        self.toggle_solo(track);
                    } else {
                        self.select_track(track);
                    }
                } else if l.midi.contains(e.x, e.y) {
                    // Los mismos ocho botones, ahora de las otras pistas.
                    let to = if is_midi(self.track) { self.track - TRACKS } else { self.track + TRACKS };
                    self.select_track(to);
                } else if l.play.contains(e.x, e.y) {
                    self.run(true);
                } else if l.stop.contains(e.x, e.y) {
                    self.run(false);
                } else if l.rec.contains(e.x, e.y) {
                    // Sin espera se graba mientras está apretado; con espera,
                    // un clic arma la toma y otro la termina (cada cosa en su marca).
                    if self.take.is_some() {
                        self.rec_stop();
                    } else if self.rec_start(self.track) {
                        self.gui.tile_note = None;
                        self.gui.tile_drag = Some(TileDrag::Rec);
                    } else {
                        self.gui.tile_note = Some((self.message.clone(), std::time::Instant::now()));
                    }
                } else if l.bank.contains(e.x, e.y) {
                    let on = self.tile_keys() == Keys::Bank;
                    self.tile_release();
                    if !on {
                        (self.gui.tile_mode, self.gui.tile_bank_page) = (TileMode::Bank, bank / KEYS);
                    }
                } else if l.ptn.contains(e.x, e.y) {
                    let on = self.tile_keys() == Keys::Ptn;
                    self.tile_release();
                    if !on {
                        (self.gui.tile_mode, self.gui.tile_bank) = (TileMode::Ptn, bank);
                    }
                } else if l.a.contains(e.x, e.y) || l.b.contains(e.x, e.y) {
                    let side = l.b.contains(e.x, e.y);
                    let on = self.gui.scene_arm == Some(side);
                    self.tile_release();
                    self.gui.scene_arm = (!on).then_some(side);
                } else if l.prev.contains(e.x, e.y) {
                    self.step_pattern(-1);
                } else if l.next.contains(e.x, e.y) {
                    self.step_pattern(1);
                } else if l.retrig.contains(e.x, e.y) {
                    self.gui.pressed = Some((super::Button::Retrig, std::time::Instant::now()));
                    self.retrigger();
                } else if l.page.contains(e.x, e.y) {
                    match self.tile_keys() {
                        Keys::Grid => {
                            let (page, pages) = self.tile_pages();
                            self.gui.tile_page = (page + 1) % pages;
                        }
                        Keys::Bank => {
                            let (page, pages) = self.tile_bank_pages();
                            self.gui.tile_bank_page = (page + 1) % pages;
                        }
                        _ => {}
                    }
                } else if let Some(i) = over(&l.keys) {
                    self.tile_key_press(i);
                } else if let Some(k) = over(&l.knobs) {
                    // Una perilla libre no hace nada (y no abre la máquina).
                    if let Some(value) = self.macro_value(k) {
                        self.gui.tile_drag = Some(TileDrag::Knob(k, e.x, e.y, value as i32));
                    }
                } else if l.xfade.contains(e.x, e.y) {
                    self.gui.tile_drag = Some(TileDrag::Xfade);
                    xfade_to(self, e.x);
                } else {
                    return false;
                }
                true
            }
            MouseKind::Move => match self.gui.tile_drag {
                Some(TileDrag::Xfade) => {
                    xfade_to(self, e.x);
                    true
                }
                // Hacia arriba o a la derecha sube; todo el recorrido en 127 px.
                Some(TileDrag::Knob(k, x, y, start)) => {
                    let range = self.macros()[k].map_or(127, |(_, p)| (p.info().max - p.info().min) as i32);
                    self.set_macro(k, start + ((e.x - x) - (e.y - y)) * range / 127);
                    true
                }
                Some(TileDrag::Rec) => true,
                None => false,
            },
            MouseKind::Up => {
                let held = self.gui.tile_drag.take();
                if held == Some(TileDrag::Rec) && self.take.as_ref().is_some_and(|t| t.hold) {
                    self.rec_stop();
                }
                held.is_some()
            }
            MouseKind::Wheel(lines) if l.xfade.contains(e.x, e.y) => {
                let step = self.gui.xfade_wheel.step(lines, e.command, std::time::Instant::now());
                // Mismo sentido que el slider de la ventana.
                self.set_xfade(self.xfade() as i32 - step);
                true
            }
            MouseKind::Wheel(lines) => {
                let Some(k) = over(&l.knobs) else { return false };
                let lines = tele_gfx::turn(lines);
                if let Some(value) = self.macro_value(k) {
                    let by = if e.command { 8 } else { 1 };
                    self.set_macro(k, value as i32 + if lines > 0.0 { by } else { -by });
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El cuerpo de la miniatura: su tamaño menos el borde y la cabecera.
    fn body() -> Rect {
        Rect { x: 101, y: 200 + 21, w: TILE_SIZE.0 - 2, h: TILE_SIZE.1 - 22 }
    }

    fn ui() -> TeletrackUi {
        crate::new(std::sync::Arc::new(teleplug::Registry::default())).1
    }

    fn at(ui: &mut TeletrackUi, r: Rect, kind: MouseKind) -> bool {
        ui.tile_click(body(), MouseEvent { x: r.x + r.w / 2, y: r.y + r.h / 2, kind, command: false, shift: false, alt: false })
    }

    fn click(ui: &mut TeletrackUi, r: Rect) {
        assert!(at(ui, r, MouseKind::Down), "{r:?} no es de nadie");
        at(ui, r, MouseKind::Up);
    }

    #[test]
    fn the_tile_fits_its_body_without_overlaps() {
        let (body, l) = (body(), tile_layout(body()));
        let all: Vec<Rect> = l.buttons.iter().chain(&l.knobs).chain(&l.keys).copied().chain([l.screen, l.midi, l.rec, l.play, l.stop, l.bank, l.ptn, l.prev, l.retrig, l.next, l.a, l.b, l.xfade, l.page]).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(a.x >= body.x && a.y >= body.y && a.x + a.w <= body.x + body.w && a.y + a.h <= body.y + body.h, "{a:?} se sale");
            for b in &all[i + 1..] {
                let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{a:?} pisa a {b:?}");
            }
        }
        // Cuatro botones de cada lado de la pantalla, y el renglón de las
        // teclas entre lo de arriba y ellas.
        assert!(l.buttons[..4].iter().all(|b| b.x < l.screen.x) && l.buttons[4..].iter().all(|b| b.x > l.screen.x));
        assert!(l.caption.1 >= l.screen.y + l.screen.h && l.caption.1 + 16 <= l.keys[0].y);
    }

    #[test]
    fn the_wheel_moves_the_tile_crossfader_the_same_way_as_the_window_slider() {
        let mut ui = ui();
        let x = tile_layout(body()).xfade;
        ui.set_xfade(64);
        at(&mut ui, x, MouseKind::Wheel(1.0));
        let tile = ui.xfade();
        ui.set_xfade(64);
        ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 120, h: 10 }, super::super::Hit::Xfade(0, 106))];
        ui.gui_mouse(MouseEvent { x: 5, y: 5, kind: MouseKind::Wheel(1.0), command: false, shift: false, alt: false });
        // (La segunda vuelta va acelerada: sólo importa el sentido.)
        assert!(tile < 64 && ui.xfade() < 64, "mismo sentido: {tile} {}", ui.xfade());
    }

    #[test]
    fn the_sixteen_keys_are_the_trigs_of_the_track_and_with_a_or_b_its_scene() {
        let (mut ui, l) = (ui(), tile_layout(body()));
        // Sueltas, cada tecla prende o apaga el trig de ese paso.
        click(&mut ui, l.keys[2]);
        assert!(ui.trig(0, 2).on && !ui.trig(0, 3).on);
        click(&mut ui, l.keys[2]);
        assert!(!ui.trig(0, 2).on);
        // Con A apretada eligen la scene de ese lado, y A sigue apretada.
        click(&mut ui, l.a);
        click(&mut ui, l.keys[4]);
        click(&mut ui, l.keys[6]);
        assert_eq!((ui.part().scene_a, ui.gui.scene_arm), (6, Some(false)));
        assert!(!ui.trig(0, 4).on, "no tocó los trigs");
        // B suelta A y toma su lado; otro clic en B la suelta.
        click(&mut ui, l.b);
        click(&mut ui, l.keys[9]);
        assert_eq!((ui.part().scene_a, ui.part().scene_b), (6, 9));
        click(&mut ui, l.b);
        assert_eq!(ui.tile_keys(), Keys::Grid);
        click(&mut ui, l.keys[9]);
        assert!(ui.trig(0, 9).on && ui.part().scene_b == 9);
    }

    #[test]
    fn bank_then_a_key_shows_its_patterns_and_a_pattern_key_goes_back_to_the_trigs() {
        let (mut ui, l) = (ui(), tile_layout(body()));
        click(&mut ui, l.bank);
        assert_eq!(ui.tile_keys(), Keys::Bank);
        click(&mut ui, l.keys[2]);
        assert_eq!((ui.tile_keys(), ui.gui.tile_bank), (Keys::Ptn, 2), "el banco C, y ahora sus patterns");
        click(&mut ui, l.keys[5]);
        assert_eq!(ui.tile_keys(), Keys::Grid);
        // PTN solo muestra los del banco que suena; otro clic lo suelta, y Esc también.
        click(&mut ui, l.ptn);
        assert_eq!((ui.tile_keys(), ui.gui.tile_bank), (Keys::Ptn, ui.pattern_index() / PATTERNS));
        click(&mut ui, l.ptn);
        assert_eq!(ui.tile_keys(), Keys::Grid);
        click(&mut ui, l.bank);
        assert!(ui.tile_release() && ui.tile_keys() == Keys::Grid && !ui.tile_release());
        // Con una pista de 16 pasos hay una sola página: PAGE no cambia nada.
        click(&mut ui, l.page);
        assert_eq!(ui.tile_pages(), (0, 1));
    }

    #[test]
    fn rec_tapes_while_held_or_latches_when_the_track_has_a_wait() {
        let (mut ui, l) = (ui(), tile_layout(body()));
        let at = |kind| MouseEvent { x: l.rec.cx(), y: l.rec.y + 5, kind, command: false, shift: false, alt: false };
        // Con un sample en la pista, el botón no hace nada (y lo dice).
        ui.select_track(0);
        if ui.track_slot(0).is_none() {
            let slot = ui.add_to_pool("builtin:kick", tele_dsp::sample::builtin::kick()).unwrap();
            ui.assign(0, slot);
        }
        assert!(ui.tile_click(body(), at(MouseKind::Down)));
        assert!(ui.take.is_none() && ui.gui.tile_note.is_some());
        ui.tile_click(body(), at(MouseKind::Up));
        // Libre y con entrada: graba mientras está apretado.
        ui.free_sample(0);
        ui.set_inputs(0, 1, 0);
        assert!(ui.tile_click(body(), at(MouseKind::Down)));
        assert!(ui.take.as_ref().is_some_and(|t| t.hold) && ui.gui.tile_drag == Some(TileDrag::Rec));
        // La pantalla pasa a ser la casetera (se dibuja sin romperse).
        let mut c = tele_gfx::Canvas::new(1456, 900);
        let host = HostView { playing: false, tempo: 120.0, beat: 0.0 };
        ui.draw_tile_body(&mut c, body(), &host, &TileIo::default());
        if let Some(path) = std::env::var_os("TELE_DECK_PNG") {
            c.save_png(std::path::Path::new(&path)).unwrap();
        }
        assert!(ui.tile_click(body(), at(MouseKind::Up)), "soltarlo termina la toma");
        assert!(ui.gui.tile_drag.is_none());
        // Sin motor de audio nadie la cierra: se da por perdida.
        ui.take = None;
        // Con una espera y el host andando, un clic la arma y soltar no la termina.
        ui.rec_quant[0] = QUANT_STEPS.iter().position(|&n| n == 16).unwrap() as u8 + 2;
        ui.host_playing = true;
        ui.tile_click(body(), at(MouseKind::Down));
        ui.tile_click(body(), at(MouseKind::Up));
        assert!(ui.take.as_ref().is_some_and(|t| !t.hold));
        ui.take = None;
    }

    #[test]
    fn two_fingers_on_a_tile_knob_move_it_as_far_as_dragging_it() {
        let (mut ui, l) = (ui(), tile_layout(body()));
        let value = |ui: &TeletrackUi| ui.part().tracks[2].params[Param::Ptch as usize] as i32;
        ui.assign_macro(1, Some((2, Param::Ptch)));
        let (k, before) = (l.knobs[1], value(&ui));
        let info = Param::Ptch.info();
        // Cuarenta píxeles, de a medio: lo mismo que arrastrarla cuarenta.
        for _ in 0..80 {
            assert!(ui.tile_scroll(body(), k.x + k.w / 2, k.y + 18, 0.5));
        }
        assert_eq!(value(&ui), before + 40 * (info.max - info.min) as i32 / 127);
        // Fuera de las perillas no lo usa; en una libre, sí, sin mover nada.
        assert!(!ui.tile_scroll(body(), l.screen.x + 5, l.screen.y + 5, 3.0));
        assert!(ui.tile_scroll(body(), l.knobs[0].x + 5, l.knobs[0].y + 18, 3.0));
    }

    #[test]
    fn two_rows_of_the_keyboard_are_the_sixteen_keys_and_each_part_has_its_knobs() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mut ui = ui();
        let has = |ui: &TeletrackUi, step: usize| ui.trig(ui.track, step).on;
        let key = |ui: &mut TeletrackUi, c: char| ui.gui_tile_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        let before = (has(&ui, 0), has(&ui, 15));
        assert!(key(&mut ui, 'a') && key(&mut ui, ','));
        assert_eq!((has(&ui, 0), has(&ui, 15)), (!before.0, !before.1));
        assert!(key(&mut ui, 'a') && has(&ui, 0) == before.0);
        // Las perillas se asignan en la part que suena; otra part tiene las suyas.
        ui.assign_macro(0, Some((2, Param::Ptch)));
        let part = ui.part_index();
        assert_eq!(ui.macros()[0], Some((2, Param::Ptch)));
        let other = (part + 1) % crate::model::PARTS;
        ui.set_pattern_part(ui.pattern_index(), other);
        assert_eq!((ui.part_index(), ui.macros()[0]), (other, None));
    }

    #[test]
    fn a_tile_knob_moves_the_parameter_it_was_assigned_and_a_free_one_does_nothing() {
        let (mut ui, l) = (ui(), tile_layout(body()));
        let value = |ui: &TeletrackUi| ui.part().tracks[2].params[Param::Ptch as usize];
        ui.assign_macro(1, Some((2, Param::Ptch)));
        let (k, before) = (l.knobs[1], value(&ui));
        let (x, y) = (k.x + k.w / 2, k.y + 18);
        let mouse = |ui: &mut TeletrackUi, x: i32, y: i32, kind| ui.tile_click(body(), MouseEvent { x, y, kind, command: false, shift: false, alt: false });
        // Arrastrada hacia arriba sube; es de la pista 3 aunque esté elegida la 1.
        assert!(mouse(&mut ui, x, y, MouseKind::Down));
        // (Todo el recorrido del parámetro entra en 127 px.)
        let info = Param::Ptch.info();
        let up = (40 * (info.max - info.min) as i32 / 127) as u8;
        mouse(&mut ui, x, y - 40, MouseKind::Move);
        assert!(up > 0 && (value(&ui), ui.track) == (before + up, 0), "{} {before} {up}", value(&ui));
        assert!(mouse(&mut ui, x, y - 40, MouseKind::Up));
        mouse(&mut ui, x, y, MouseKind::Wheel(-1.0));
        assert_eq!(value(&ui), before + up - 1);
        // Una perilla libre se queda con el clic pero no mueve nada.
        assert!(at(&mut ui, l.knobs[0], MouseKind::Down) && ui.gui.tile_drag.is_none());
        // El mismo parámetro en otra perilla: la primera lo suelta.
        ui.assign_macro(5, Some((2, Param::Ptch)));
        assert_eq!((ui.macros()[1], ui.macro_of(2, Param::Ptch)), (None, Some(5)));
        assert_eq!(ui.macro_label(5).as_deref(), Some("PTCH"));
    }
}
