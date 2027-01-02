//! La ventana: muestra el lienzo con escala entera y entrega teclas y ratón.

use crate::canvas::{Canvas, blit_scaled};
use crate::grid::palette;
use crate::keys;
use crate::{HEIGHT, WIDTH};
use ratatui::crossterm::event::KeyEvent;
use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

/// El sistema tiene el desplazamiento "natural": los dedos hacia arriba
/// llegan como rueda hacia abajo. Lo pone [`run`]; en las pruebas, nunca.
static NATURAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// La rueda para mover un valor (una perilla, un fader): que el gesto hacia
/// arriba suba, igual que arrastrar hacia arriba, también con el
/// desplazamiento natural. Las listas y el lienzo usan las líneas tal cual.
pub fn turn(lines: f32) -> f32 {
    if NATURAL.load(std::sync::atomic::Ordering::Relaxed) { -lines } else { lines }
}

/// Si el sistema tiene el desplazamiento natural (macOS; por omisión, sí).
fn natural_scroll() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let out = std::process::Command::new("defaults").args(["read", "-g", "com.apple.swipescrolldirection"]).output();
    !out.is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "0")
}

/// Tiempo entre cuadros (60 por segundo).
const FRAME: Duration = Duration::from_micros(16_667);

/// Lo que devuelve [`Screen::frame`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Flow {
    Continue,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MouseKind {
    Move,
    /// Botón izquierdo.
    Down,
    Up,
    /// Rueda: positivo = hacia arriba, en "líneas".
    Wheel(f32),
    /// Rueda de costado (sólo con shift): positivo = hacia la derecha.
    HWheel(f32),
}

/// Evento de ratón en coordenadas del lienzo.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MouseEvent {
    pub x: i32,
    pub y: i32,
    pub kind: MouseKind,
    /// Con el modificador de atajos apretado: Command en macOS, Ctrl en el resto.
    pub command: bool,
    /// Con Shift apretado.
    pub shift: bool,
    /// Con Option (Alt) apretado.
    pub alt: bool,
}

/// Lo que corre dentro de la ventana.
pub trait Screen {
    /// Un cuadro: dibuja el lienzo (su tamaño puede cambiar entre cuadros).
    /// La ventana sólo se actualiza si el lienzo cambió.
    fn frame(&mut self, canvas: &mut Canvas) -> Flow;
    /// Una tecla (apretar, repetir o soltar).
    fn key(&mut self, key: KeyEvent);
    fn mouse(&mut self, _event: MouseEvent) {}
    /// Un trackpad desplazó `px` píxeles del lienzo en vertical sobre (`x`,
    /// `y`); positivo = el gesto hacia arriba. Para lo que quiere seguirlo
    /// píxel a píxel, igual que al arrastrar (una perilla). `true` = lo usó,
    /// y ese desplazamiento no llega además como rueda.
    fn scroll(&mut self, _x: i32, _y: i32, _px: f32) -> bool {
        false
    }
    /// Lo mismo de costado (dos dedos en el trackpad, o la rueda que se
    /// inclina), sin Shift; positivo = lo de la izquierda entra a la vista.
    /// Lo que no se usa se descarta: con Shift llega como [`MouseKind::HWheel`].
    fn swipe(&mut self, _x: i32, _y: i32, _px: f32) -> bool {
        false
    }
    /// Soltaron un archivo sobre la ventana.
    fn drop_file(&mut self, _path: &std::path::Path) {}
}

/// Tamaño del lienzo y escala para una ventana de `pw`×`ph` píxeles reales:
/// la mayor escala entera con la que el lienzo no baja del mínimo.
pub(crate) fn fit(pw: usize, ph: usize) -> (usize, usize, usize) {
    let scale = (pw / WIDTH).min(ph / HEIGHT).max(1);
    ((pw / scale).max(WIDTH), (ph / scale).max(HEIGHT), scale)
}

/// Qué eje de la rueda cuenta: sin shift, sólo el vertical (como siempre);
/// con shift, el que más se movió, y `true` si es el horizontal (deslizar de
/// costado en el trackpad, o la rueda de un ratón, que macOS manda de costado
/// con shift).
pub(crate) fn wheel_axis(x: f32, y: f32, shift: bool) -> (bool, f32) {
    if shift && x.abs() > y.abs() { (true, x) } else { (false, y) }
}

/// Junta el desplazamiento de la rueda (un trackpad manda muchos pedacitos,
/// también de cero: al deslizar de costado o al frenar) y avisa sólo cuando
/// se completa al menos una línea, con cuántas.
pub(crate) fn wheel_lines(pending: &mut f32, delta: f32) -> Option<f32> {
    if !delta.is_finite() || delta == 0.0 {
        return None;
    }
    // Al cambiar de sentido, lo que quedaba del otro no cuenta.
    if *pending * delta < 0.0 {
        *pending = 0.0;
    }
    *pending += delta;
    let whole = pending.trunc();
    *pending -= whole;
    (whole != 0.0).then_some(whole)
}

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

struct Runner<S> {
    title: String,
    screen: S,
    canvas: Canvas,
    /// Lo último que se mostró, para no tocar la ventana si nada cambió.
    shown: Vec<u32>,
    window: Option<Rc<Window>>,
    surface: Option<Surface>,
    mods: ModifiersState,
    cursor: (i32, i32),
    /// Desplazamiento de la rueda que todavía no llegó a una línea.
    wheel: f32,
    wheel_x: f32,
    /// Cómo estaba Bloq Mayús en el último cuadro (sólo donde se lo pregunta
    /// al sistema).
    caps: Option<bool>,
    next_frame: Instant,
    error: Option<Box<dyn Error>>,
}

impl<S: Screen> Runner<S> {
    fn open(&mut self, el: &ActiveEventLoop) -> Result<(), Box<dyn Error>> {
        let size = LogicalSize::new(WIDTH as f64, HEIGHT as f64);
        let attrs = Window::default_attributes().with_title(&self.title).with_inner_size(size).with_min_inner_size(size);
        let window = Rc::new(el.create_window(attrs)?);
        let context = softbuffer::Context::new(Rc::clone(&window))?;
        self.surface = Some(softbuffer::Surface::new(&context, Rc::clone(&window))?);
        self.window = Some(window);
        Ok(())
    }

    fn window_size(&self) -> (usize, usize) {
        self.window.as_ref().map_or((WIDTH, HEIGHT), |w| {
            let s = w.inner_size();
            (s.width as usize, s.height as usize)
        })
    }

    fn present(&mut self) -> Result<(), Box<dyn Error>> {
        let (pw, ph) = self.window_size();
        let Some(surface) = &mut self.surface else { return Ok(()) };
        let (Some(w), Some(h)) = (NonZeroU32::new(pw as u32), NonZeroU32::new(ph as u32)) else { return Ok(()) };
        surface.resize(w, h)?;
        let mut buffer = surface.buffer_mut()?;
        blit_scaled(&self.canvas, &mut buffer, pw, ph, palette::border());
        buffer.present()?;
        Ok(())
    }

    /// Posición del cursor (píxeles de la ventana) → coordenadas del lienzo.
    fn to_canvas(&self, x: f64, y: f64) -> (i32, i32) {
        let (pw, ph) = self.window_size();
        let (cw, ch, scale) = fit(pw, ph);
        let (ox, oy) = (pw.saturating_sub(cw * scale) / 2, ph.saturating_sub(ch * scale) / 2);
        (((x as i32) - ox as i32) / scale as i32, ((y as i32) - oy as i32) / scale as i32)
    }

    /// Dónde está el ratón ahora, si el sistema lo dice sin que haya un evento.
    fn pointer(&self) -> Option<(i32, i32)> {
        let (x, y) = keys::pointer_on_screen()?;
        let window = self.window.as_ref()?;
        let (from, scale) = (window.inner_position().ok()?, window.scale_factor());
        Some(self.to_canvas(x * scale - from.x as f64, y * scale - from.y as f64))
    }

    fn mouse(&mut self, kind: MouseKind) {
        let (x, y) = self.cursor;
        let command = if cfg!(target_os = "macos") { self.mods.super_key() } else { self.mods.control_key() };
        self.screen.mouse(MouseEvent { x, y, kind, command, shift: self.mods.shift_key(), alt: self.mods.alt_key() });
    }

    fn fail(&mut self, el: &ActiveEventLoop, e: Box<dyn Error>) {
        self.error = Some(e);
        el.exit();
    }
}

impl<S: Screen> ApplicationHandler for Runner<S> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none()
            && let Err(e) = self.open(el)
        {
            self.fail(el, e);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(key) = keys::convert(&event, self.mods) {
                    self.screen.key(key);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = self.to_canvas(position.x, position.y);
                self.mouse(MouseKind::Move);
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                self.mouse(if state == ElementState::Pressed { MouseKind::Down } else { MouseKind::Up });
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // Un trackpad, en vertical: primero se ofrece píxel a píxel.
                if let MouseScrollDelta::PixelDelta(p) = delta
                    && !self.mods.shift_key()
                    && p.y != 0.0
                    && p.y.abs() >= p.x.abs()
                {
                    let (pw, ph) = self.window_size();
                    let px = turn(p.y as f32) / fit(pw, ph).2 as f32;
                    if self.screen.scroll(self.cursor.0, self.cursor.1, px) {
                        (self.wheel, self.wheel_x) = (0.0, 0.0);
                        self.next_frame = Instant::now();
                        return;
                    }
                }
                let sideways = match delta {
                    MouseScrollDelta::PixelDelta(p) => {
                        let (pw, ph) = self.window_size();
                        (p.x as f32 / fit(pw, ph).2 as f32, p.y as f32 / fit(pw, ph).2 as f32)
                    }
                    MouseScrollDelta::LineDelta(x, y) => (x * 20.0, y * 20.0),
                };
                if !self.mods.shift_key() && sideways.0.abs() > sideways.1.abs() && self.screen.swipe(self.cursor.0, self.cursor.1, sideways.0) {
                    (self.wheel, self.wheel_x) = (0.0, 0.0);
                    self.next_frame = Instant::now();
                    return;
                }
                let (x, y) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32 / 20.0, p.y as f32 / 20.0),
                };
                let (side, lines) = wheel_axis(x, y, self.mods.shift_key());
                // Cada eje junta lo suyo; al pasar al otro, lo que quedaba no cuenta.
                let (pending, other) = if side { (&mut self.wheel_x, &mut self.wheel) } else { (&mut self.wheel, &mut self.wheel_x) };
                *other = 0.0;
                if let Some(lines) = wheel_lines(pending, lines) {
                    self.mouse(if side { MouseKind::HWheel(lines) } else { MouseKind::Wheel(lines) });
                }
            }
            WindowEvent::DroppedFile(path) => {
                // Mientras se arrastra un archivo la ventana no se entera del
                // ratón: se pregunta dónde quedó, para saber sobre qué cae.
                if let Some(at) = self.pointer() {
                    self.cursor = at;
                    self.mouse(MouseKind::Move);
                }
                self.screen.drop_file(&path);
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.present() {
                    self.fail(el, e);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next_frame {
            self.next_frame = now + FRAME;
            // Bloq Mayús: cuando cambia, como si se apretara (prendido) o se
            // soltara (apagado). Al arrancar sólo avisa si ya estaba prendido.
            if let Some(on) = keys::caps_lock_on()
                && self.caps != Some(on)
            {
                if self.caps.is_some() || on {
                    self.screen.key(keys::caps_lock_event(on));
                }
                self.caps = Some(on);
            }
            let (pw, ph) = self.window_size();
            let (cw, ch, _) = fit(pw, ph);
            self.canvas.resize(cw, ch);
            if self.screen.frame(&mut self.canvas) == Flow::Quit {
                el.exit();
            } else if self.canvas.px != self.shown {
                self.shown.clone_from(&self.canvas.px);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
    }
}

/// Abre la ventana y corre `screen` hasta que pida salir o se cierre.
pub fn run(title: &str, screen: impl Screen) -> Result<(), Box<dyn Error>> {
    NATURAL.store(natural_scroll(), std::sync::atomic::Ordering::Relaxed);
    let event_loop = EventLoop::new()?;
    let mut runner = Runner {
        title: title.to_string(),
        screen,
        canvas: Canvas::new(WIDTH, HEIGHT),
        shown: Vec::new(),
        window: None,
        surface: None,
        mods: ModifiersState::empty(),
        cursor: (0, 0),
        wheel: 0.0,
        wheel_x: 0.0,
        caps: None,
        next_frame: Instant::now(),
        error: None,
    };
    event_loop.run_app(&mut runner)?;
    runner.error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    #[test]
    fn with_shift_the_wheel_counts_whichever_axis_moved_more() {
        // Sin shift, sólo el vertical (deslizar de costado no hace nada).
        assert_eq!(wheel_axis(3.0, 0.5, false), (false, 0.5));
        // Con shift, el que más se movió, aunque traiga un resto del otro.
        assert_eq!(wheel_axis(-2.0, 0.0, true), (true, -2.0));
        assert_eq!(wheel_axis(1.5, 0.25, true), (true, 1.5));
        assert_eq!(wheel_axis(0.1, -1.0, true), (false, -1.0));
    }

    use super::*;

    #[test]
    fn the_wheel_reports_whole_lines_and_never_a_zero() {
        let mut pending = 0.0;
        // Un ratón: una línea por muesca.
        assert_eq!(wheel_lines(&mut pending, 1.0), Some(1.0));
        assert_eq!(wheel_lines(&mut pending, -3.0), Some(-3.0));
        // Un trackpad: pedacitos que se juntan; los ceros no mueven nada.
        assert_eq!(wheel_lines(&mut pending, 0.0), None);
        assert_eq!(wheel_lines(&mut pending, 0.4), None);
        assert_eq!(wheel_lines(&mut pending, 0.4), None);
        assert_eq!(wheel_lines(&mut pending, 0.4), Some(1.0));
        assert_eq!(wheel_lines(&mut pending, 0.0), None);
        // Al cambiar de sentido no arrastra el resto anterior.
        assert_eq!(wheel_lines(&mut pending, -0.9), None);
        assert_eq!(wheel_lines(&mut pending, -0.2), Some(-1.0));
    }

    #[test]
    fn canvas_fills_the_window_at_whole_pixel_scale() {
        // Retina 2×: 2400×1600 reales → 1200×800 a escala 2.
        assert_eq!(fit(2400, 1600), (1200, 800, 2));
        // Full HD a 1×: el lienzo crece en vez de dejar bordes.
        assert_eq!(fit(1920, 1080), (1920, 1080, 1));
        // 4K: escala 2 y lienzo de 1920×1080.
        assert_eq!(fit(3840, 2160), (1920, 1080, 2));
        // Pantalla de MacBook a pantalla completa.
        assert_eq!(fit(3456, 2234), (1728, 1117, 2));
        // Más chica que el mínimo: nunca baja de 1200×800.
        assert_eq!(fit(800, 600), (1200, 800, 1));
    }
}
