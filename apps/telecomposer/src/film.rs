//! Filmar la interfaz: `--film guion video.rgb audio.wav` sigue un guion con
//! tiempos y deja los cuadros (RGB de 8 bits, 30 por segundo) y el audio que
//! suena mientras tanto. No abre ventana ni interfaz de audio: el motor
//! calcula, por cada cuadro, justo lo que dura, así que imagen y sonido van
//! siempre juntos. Los videos del sitio salen de acá (`website/tools/film.sh`).
//!
//! El guion tiene una orden por línea (`#` es un comentario):
//!
//! | Orden | Qué hace |
//! |---|---|
//! | `strip` | agrega abajo una franja para las leyendas y las teclas |
//! | `roll` | empieza a filmar; lo de antes se prepara sin que se vea |
//! | `wait 1.5` | deja pasar segundos |
//! | `beat 32` | espera a que el transporte llegue a ese beat |
//! | `say es \|\| en` | la leyenda, en los dos idiomas (`say` solo la saca) |
//! | `step 2` | el número de paso que va con la leyenda |
//! | `cam x y zoom segundos` | lleva la cámara a ese centro |
//! | `move x,y [segundos]` | lleva el puntero |
//! | `click x,y` · `dclick x,y` | va hasta ahí y hace uno o dos clics |
//! | `drag x,y x,y [x,y…] [segundos]` | aprieta en el primero, pasa por los demás y suelta |
//! | `key S-tab` | una tecla, y la muestra en la franja |
//! | `type kick` | escribe letra por letra |
//! | `hide` · `show` | el puntero |

use crate::{WindowScreen, script_key};
use std::error::Error;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{Rect, text_big, text_w};
use tele_gfx::{Canvas, MouseEvent, MouseKind, Screen};

const FPS: usize = 30;
const RATE: usize = 48_000;
/// Alto de la franja de abajo.
const STRIP: usize = 72;
/// La salida de audio que se ve en la patchera y en el principal.
pub const DEVICE: &str = "speakers";

type Res<T> = Result<T, Box<dyn Error>>;

pub struct Film {
    script: Vec<(usize, String)>,
    video: PathBuf,
    audio: PathBuf,
}

/// La cámara: el centro de lo que se ve y cuánto se acerca.
#[derive(Clone, Copy, PartialEq)]
struct Cam {
    x: f32,
    y: f32,
    zoom: f32,
}

struct Set<'a> {
    screen: &'a mut WindowScreen,
    canvas: Canvas,
    out: Canvas,
    video: BufWriter<std::fs::File>,
    audio: Vec<f32>,
    bytes: Vec<u8>,
    rolling: bool,
    strip: bool,
    started: Instant,
    frames: u32,
    recorded: usize,
    pointer: (f32, f32),
    shown: bool,
    pressed: bool,
    /// Cuadros desde el último clic (la onda que se abre).
    ripple: Option<(u32, f32, f32)>,
    cam: Cam,
    /// Un viaje de cámara: de dónde, a dónde, cuadros hechos y totales.
    travel: Option<(Cam, Cam, usize, usize)>,
    caption: String,
    step: String,
    /// La tecla que se muestra y los cuadros que le quedan.
    cap: Option<(String, u32)>,
}

/// Arranca y frena de a poco.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn point(s: &str) -> Res<(f32, f32)> {
    let (x, y) = s.split_once(',').ok_or_else(|| format!("falta x,y en «{s}»"))?;
    Ok((x.parse()?, y.parse()?))
}

fn frames(seconds: f32) -> usize {
    (seconds * FPS as f32).round().max(1.0) as usize
}

/// Cómo se escribe una tecla en la franja.
fn key_label(token: &str) -> String {
    let mut rest = token;
    let mut parts = Vec::new();
    for (prefix, name) in [("C-", "ctrl"), ("M-", "cmd"), ("S-", "shift")] {
        if let Some(r) = rest.strip_prefix(prefix) {
            parts.push(name);
            rest = r;
        }
    }
    parts.push(match rest {
        "left" => "←",
        "right" => "→",
        "up" => "↑",
        "down" => "↓",
        other => other,
    });
    parts.join(" + ")
}

impl Film {
    pub fn read(script: &Path, video: PathBuf, audio: PathBuf) -> Res<Self> {
        let text = std::fs::read_to_string(script).map_err(|e| format!("{}: {e}", script.display()))?;
        let script = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim().to_string())).filter(|(_, l)| !l.is_empty() && !l.starts_with('#')).collect();
        Ok(Self { script, video, audio })
    }

    pub fn shoot(self, screen: &mut WindowScreen, size: (usize, usize)) -> Res<()> {
        let mut set = Set {
            screen,
            canvas: Canvas::new(size.0, size.1),
            out: Canvas::new(size.0, size.1),
            video: BufWriter::new(std::fs::File::options().write(true).create(true).truncate(true).open(&self.video)?),
            audio: Vec::new(),
            bytes: Vec::new(),
            rolling: false,
            strip: false,
            started: Instant::now(),
            frames: 0,
            recorded: 0,
            pointer: (size.0 as f32 * 0.6, size.1 as f32 * 0.55),
            shown: true,
            pressed: false,
            ripple: None,
            cam: Cam { x: size.0 as f32 / 2.0, y: size.1 as f32 / 2.0, zoom: 1.0 },
            travel: None,
            caption: String::new(),
            step: String::new(),
            cap: None,
        };
        set.wait(0.2)?;
        for (n, line) in &self.script {
            set.run(line).map_err(|e| format!("guion, línea {n} («{line}»): {e}"))?;
        }
        set.video.flush()?;
        save_wav(&self.audio, &set.audio)?;
        eprintln!("{} cuadros · {:.2} s", set.recorded, set.recorded as f32 / FPS as f32);
        Ok(())
    }
}

impl Set<'_> {
    fn run(&mut self, line: &str) -> Res<()> {
        let (order, rest) = line.split_once(' ').map_or((line, ""), |(a, b)| (a, b.trim()));
        let words: Vec<&str> = rest.split_whitespace().collect();
        let word = |i: usize| words.get(i).copied().ok_or("faltan datos");
        match order {
            "strip" => {
                if self.rolling {
                    return Err("la franja va antes de `roll`".into());
                }
                self.strip = true;
                self.out = Canvas::new(self.canvas.w, self.canvas.h + STRIP);
            }
            "roll" => {
                self.rolling = true;
                self.cap = None;
                self.ripple = None;
            }
            "wait" => self.wait(word(0)?.parse()?)?,
            "beat" => {
                let to: f64 = word(0)?.parse()?;
                if !self.screen.app.engine.status().playing() {
                    return Err("el transporte está detenido".into());
                }
                let now = self.screen.app.engine.status().beat();
                if now > to {
                    return Err(format!("ya va por el beat {now:.1}").into());
                }
                while self.screen.app.engine.status().beat() < to {
                    self.frame()?;
                }
            }
            "say" => {
                let (es, en) = rest.split_once("||").unwrap_or((rest, rest));
                self.caption = if tele_ui::i18n::current() == tele_ui::i18n::Lang::Es { es } else { en }.trim().to_string();
                let room = (self.canvas.w as i32 - 340) / 16;
                if self.caption.chars().count() as i32 > room {
                    return Err(format!("leyenda de {} letras (entran {room})", self.caption.chars().count()).into());
                }
            }
            "step" => self.step = rest.to_string(),
            "cam" => {
                let to = Cam { x: word(0)?.parse()?, y: word(1)?.parse()?, zoom: word(2)?.parse::<f32>()?.max(1.0) };
                let to = self.inside(to);
                if self.rolling {
                    self.travel = Some((self.cam, to, 0, frames(word(3)?.parse()?)));
                } else {
                    self.cam = to;
                }
            }
            "move" => {
                let to = point(word(0)?)?;
                self.glide(to, words.get(1).map(|s| s.parse()).transpose()?)?;
            }
            "click" | "dclick" => {
                self.glide(point(word(0)?)?, None)?;
                self.hold(3)?;
                for _ in 0..if order == "dclick" { 2 } else { 1 } {
                    self.press(true)?;
                    self.hold(2)?;
                    self.press(false)?;
                    self.hold(2)?;
                }
                self.hold(4)?;
            }
            "drag" => {
                let last = *words.last().ok_or("faltan datos")?;
                let (points, seconds) = if last.contains(',') { (&words[..], 1.0) } else { (&words[..words.len() - 1], last.parse()?) };
                let points = points.iter().map(|p| point(p)).collect::<Res<Vec<_>>>()?;
                let [first, path @ ..] = &points[..] else { return Err("faltan puntos".into()) };
                self.glide(*first, None)?;
                self.hold(4)?;
                self.press(true)?;
                self.hold(3)?;
                for p in path {
                    self.glide(*p, Some(seconds / path.len() as f32))?;
                }
                self.hold(3)?;
                self.press(false)?;
                self.hold(4)?;
            }
            "key" => {
                self.cap = Some((key_label(word(0)?), FPS as u32 * 5 / 4));
                self.hold(3)?;
                self.screen.key(script_key(word(0)?));
                self.hold(5)?;
            }
            "type" => {
                for c in rest.chars() {
                    self.screen.key(script_key(&c.to_string()));
                    self.cap = Some((c.to_string(), FPS as u32));
                    self.hold(4)?;
                }
            }
            "hide" => self.shown = false,
            "show" => self.shown = true,
            _ => return Err("no conozco esa orden".into()),
        }
        Ok(())
    }

    /// La cámara no muestra nada de afuera del lienzo.
    fn inside(&self, c: Cam) -> Cam {
        let (w, h) = (self.canvas.w as f32, self.canvas.h as f32);
        let (hw, hh) = (w / c.zoom / 2.0, h / c.zoom / 2.0);
        Cam { x: c.x.clamp(hw, w - hw), y: c.y.clamp(hh, h - hh), zoom: c.zoom }
    }

    fn wait(&mut self, seconds: f32) -> Res<()> {
        self.hold(frames(seconds))
    }

    fn hold(&mut self, n: usize) -> Res<()> {
        for _ in 0..n {
            self.frame()?;
        }
        Ok(())
    }

    fn mouse(&mut self, kind: MouseKind) {
        let (x, y) = (self.pointer.0.round() as i32, self.pointer.1.round() as i32);
        self.screen.mouse(MouseEvent { x, y, kind, command: false, shift: false, alt: false });
    }

    fn press(&mut self, down: bool) -> Res<()> {
        self.pressed = down;
        if down {
            self.ripple = Some((0, self.pointer.0, self.pointer.1));
        }
        self.mouse(if down { MouseKind::Down } else { MouseKind::Up });
        self.frame()
    }

    /// Lleva el puntero a un lugar; sin `seconds`, según lo lejos que quede.
    fn glide(&mut self, to: (f32, f32), seconds: Option<f32>) -> Res<()> {
        let from = self.pointer;
        let far = (to.0 - from.0).hypot(to.1 - from.1);
        let n = frames(seconds.unwrap_or(0.18 + far / 1900.0));
        // Antes de filmar no hace falta pasear.
        let n = if self.rolling { n } else { n.min(3) };
        for i in 1..=n {
            let t = ease(i as f32 / n as f32);
            self.pointer = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            self.mouse(MouseKind::Move);
            self.frame()?;
        }
        Ok(())
    }

    /// Un cuadro: el audio que dura, la interfaz y lo que va encima.
    fn frame(&mut self) -> Res<()> {
        let mut block = [0f32; RATE / FPS * 2];
        self.screen.app.engine.render(&mut block, 2);
        self.screen.frame(&mut self.canvas);
        self.frames += 1;
        if let Some((from, to, done, total)) = self.travel {
            let done = done + 1;
            let t = ease(done as f32 / total as f32);
            // El acercamiento va en proporción: así la velocidad se ve pareja.
            let zoom = from.zoom * (to.zoom / from.zoom).powf(t);
            let along = if (to.zoom - from.zoom).abs() < 1e-3 { t } else { (1.0 / from.zoom - 1.0 / zoom) / (1.0 / from.zoom - 1.0 / to.zoom) };
            self.cam = self.inside(Cam { x: from.x + (to.x - from.x) * along, y: from.y + (to.y - from.y) * along, zoom });
            self.travel = (done < total).then_some((from, to, done, total));
        }
        if self.rolling {
            self.audio.extend_from_slice(&block);
            self.compose();
            self.bytes.clear();
            self.bytes.extend(self.out.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            self.video.write_all(&self.bytes)?;
            self.recorded += 1;
        }
        if let Some((age, ..)) = &mut self.ripple {
            *age += 1;
        }
        self.ripple = self.ripple.filter(|r| r.0 < 14);
        self.cap = self.cap.take().and_then(|(s, left)| (left > 1).then_some((s, left - 1)));
        // Lo que la interfaz anima con el reloj va a la velocidad de verdad.
        let due = self.started + Duration::from_secs_f64(self.frames as f64 / FPS as f64);
        match due.checked_duration_since(Instant::now()) {
            Some(early) => std::thread::sleep(early),
            None => self.started = Instant::now() - Duration::from_secs_f64(self.frames as f64 / FPS as f64),
        }
        Ok(())
    }

    fn compose(&mut self) {
        shoot_through(&self.canvas, &mut self.out, self.cam);
        let (w, h) = (self.canvas.w as f32, self.canvas.h as f32);
        let Cam { x, y, zoom } = self.cam;
        let place = |px: f32, py: f32| ((px - x) * zoom + w / 2.0, (py - y) * zoom + h / 2.0);
        if self.shown {
            if let Some((age, rx, ry)) = self.ripple {
                let (cx, cy) = place(rx, ry);
                ring(&mut self.out, cx, cy, 10.0 + age as f32 * 2.2, 1.0 - age as f32 / 14.0);
            }
            let (px, py) = place(self.pointer.0, self.pointer.1);
            arrow(&mut self.out, px.round() as i32, py.round() as i32, self.pressed);
        }
        if self.strip {
            self.draw_strip();
        }
    }

    fn draw_strip(&mut self) {
        let (w, y) = (self.canvas.w as i32, self.canvas.h as i32);
        let c = &mut self.out;
        skin::frame(c, Rect { x: 0, y, w, h: STRIP as i32 });
        c.rect(0, y, w, 1, 0x000000);
        let ty = y + (STRIP as i32 - 32) / 2;
        let mut x = 28;
        if !self.step.is_empty() {
            x = text_big(c, x, ty, &self.step, 2, tok::lit()) + 24;
        }
        text_big(c, x, ty, &self.caption, 2, tok::ink());
        if let Some((label, _)) = &self.cap {
            let tw = text_w(label) * 2;
            let r = Rect { x: w - 28 - tw - 36, y: y + 12, w: tw + 36, h: STRIP as i32 - 24 };
            skin::key(c, r, false);
            text_big(c, r.x + 18, ty, label, 2, tok::lit());
        }
    }
}

/// Copia en `out` (arriba) lo que ve la cámara. Los píxeles agrandados quedan
/// nítidos: sólo se mezclan en el borde entre dos.
fn shoot_through(src: &Canvas, out: &mut Canvas, cam: Cam) {
    let (w, h) = (src.w, src.h);
    if cam.zoom <= 1.0001 {
        out.px[..w * h].copy_from_slice(&src.px);
        return;
    }
    let axis = |n: usize, center: f32| -> Vec<(usize, usize, u32)> {
        (0..n)
            .map(|i| {
                let at = (i as f32 + 0.5 - n as f32 / 2.0) / cam.zoom + center - 0.5;
                let base = at.floor();
                let part = ((at - base - 0.5) * cam.zoom + 0.5).clamp(0.0, 1.0);
                let a = (base.max(0.0) as usize).min(n - 1);
                (a, (a + 1).min(n - 1), (part * 256.0) as u32)
            })
            .collect()
    };
    let (xs, ys) = (axis(w, cam.x), axis(h, cam.y));
    // Dos canales por vez, en un solo entero.
    let blend = |a: u32, b: u32, t: u32| {
        let rb = ((a & 0xff00ff) * (256 - t) + (b & 0xff00ff) * t) >> 8 & 0xff00ff;
        let g = ((a & 0x00ff00) * (256 - t) + (b & 0x00ff00) * t) >> 8 & 0x00ff00;
        rb | g
    };
    for (row, &(y0, y1, ty)) in out.px[..w * h].chunks_exact_mut(w).zip(&ys) {
        let (top, bottom) = (&src.px[y0 * w..][..w], &src.px[y1 * w..][..w]);
        for (p, &(x0, x1, tx)) in row.iter_mut().zip(&xs) {
            *p = blend(blend(top[x0], top[x1], tx), blend(bottom[x0], bottom[x1], tx), ty);
        }
    }
}

/// El puntero, agrandado: `#` es el borde y `.` el relleno.
const ARROW: [&str; 17] = [
    "#", "##", "#.#", "#..#", "#...#", "#....#", "#.....#", "#......#", "#.......#", "#........#", "#.....#####", "#..#..#", "#.# #..#", "##  #..#", "#    #..#", "     #..#", "      ##",
];

fn arrow(c: &mut Canvas, x: i32, y: i32, pressed: bool) {
    let fill = if pressed { tok::lit() } else { tok::ink() };
    for pass in 0..2 {
        for (dy, row) in ARROW.iter().enumerate() {
            for (dx, ch) in row.chars().enumerate().filter(|(_, ch)| *ch != ' ') {
                let (px, py) = (x + dx as i32 * 2, y + dy as i32 * 2);
                if pass == 0 {
                    skin::shade(c, px + 3, py + 4, 2, 2, 0, 0.45);
                } else {
                    c.rect(px, py, 2, 2, if ch == '#' { tok::groove() } else { fill });
                }
            }
        }
    }
}

/// La onda de un clic.
fn ring(c: &mut Canvas, cx: f32, cy: f32, r: f32, alpha: f32) {
    let reach = r as i32 + 3;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let off = ((dx as f32).hypot(dy as f32) - r).abs();
            c.blend(cx as i32 + dx, cy as i32 + dy, tok::lit(), (2.0 - off).clamp(0.0, 1.0) * alpha);
        }
    }
}

/// WAV estéreo de 16 bits.
fn save_wav(path: &Path, data: &[f32]) -> Res<()> {
    let mut f = BufWriter::new(std::fs::File::create(path)?);
    let bytes = data.len() as u32 * 2;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    for v in [1u16, 2] {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(&(RATE as u32).to_le_bytes())?;
    f.write_all(&(RATE as u32 * 4).to_le_bytes())?;
    for v in [4u16, 16] {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(b"data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for x in data {
        f.write_all(&((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    Ok(f.flush()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_keeps_pixels_sharp_at_whole_zooms() {
        let mut src = Canvas::new(8, 8);
        for (i, p) in src.px.iter_mut().enumerate() {
            *p = i as u32 * 0x010203;
        }
        let mut out = Canvas::new(8, 8);
        shoot_through(&src, &mut out, Cam { x: 4.0, y: 4.0, zoom: 2.0 });
        for y in 0..8 {
            for x in 0..8 {
                assert_eq!(out.px[y * 8 + x], src.px[(2 + y / 2) * 8 + 2 + x / 2]);
            }
        }
    }

    #[test]
    fn keys_read_like_on_the_keyboard() {
        assert_eq!(key_label("S-tab"), "shift + tab");
        assert_eq!(key_label("M-d"), "cmd + d");
        assert_eq!(key_label("right"), "→");
    }
}
