//! La ventana flotante donde un plugin dibuja su interfaz (macOS): un panel
//! de AppKit con una vista vacía que se le entrega al plugin. Se cierra con
//! su botón o con Escape; quien la abrió se entera porque deja de estar
//! visible (ver [`EditorWindow::visible`]).
//!
//! Todo esto es del hilo principal.

use block2::RcBlock;
use objc2::encode::{Encode, Encoding};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::{Path, PathBuf};

// Las clases de AppKit tienen que estar cargadas para nombrarlas.
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Size {
    w: f64,
    h: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    origin: Point,
    size: Size,
}

// SAFETY: la misma forma que CGPoint, CGSize y CGRect en 64 bits.
unsafe impl Encode for Point {
    const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
}
unsafe impl Encode for Size {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
}
unsafe impl Encode for Rect {
    const ENCODING: Encoding = Encoding::Struct("CGRect", &[Point::ENCODING, Size::ENCODING]);
}

const ESCAPE: u16 = 53;
const KEY_DOWN_MASK: u64 = 1 << 10;
const TITLED: usize = 1;
const CLOSABLE: usize = 2;
const RESIZABLE: usize = 8;

thread_local! {
    /// Los paneles abiertos, para que Escape sepa cuáles son nuestros.
    static PANELS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static MONITOR: RefCell<bool> = const { RefCell::new(false) };
}

fn nsstring(text: &str) -> *mut AnyObject {
    let c = CString::new(text.replace('\0', " ")).unwrap_or_default();
    // SAFETY: mensaje a una clase de Foundation con una cadena C válida.
    unsafe { msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()] }
}

/// Escape con una ventana de plugin al frente la cierra, la tenga quien la
/// tenga adentro (las vistas de los plugins se quedan con las teclas).
fn install_escape() {
    if MONITOR.with(|m| m.replace(true)) {
        return;
    }
    let block = RcBlock::new(|event: *mut AnyObject| -> *mut AnyObject {
        // SAFETY: AppKit entrega un NSEvent válido en el hilo principal.
        unsafe {
            let code: u16 = msg_send![event, keyCode];
            let window: *mut AnyObject = msg_send![event, window];
            if code == ESCAPE && PANELS.with(|p| p.borrow().contains(&(window as usize))) {
                let _: () = msg_send![window, orderOut: std::ptr::null::<AnyObject>()];
                return std::ptr::null_mut();
            }
        }
        event
    });
    // SAFETY: el bloque vive para siempre (el monitor no se saca nunca).
    unsafe {
        let _: *mut AnyObject = msg_send![class!(NSEvent), addLocalMonitorForEventsMatchingMask: KEY_DOWN_MASK, handler: &*block];
    }
    std::mem::forget(block);
}

pub struct EditorWindow {
    panel: *mut AnyObject,
}

impl EditorWindow {
    pub fn new(title: &str, w: i32, h: i32, resizable: bool) -> Self {
        install_escape();
        let rect = Rect { origin: Point { x: 200.0, y: 200.0 }, size: Size { w: w.max(64) as f64, h: h.max(32) as f64 } };
        let mask = TITLED | CLOSABLE | if resizable { RESIZABLE } else { 0 };
        // SAFETY: mensajes de AppKit en el hilo principal con argumentos del tipo que declaran.
        let panel = unsafe {
            let panel: *mut AnyObject = msg_send![class!(NSPanel), alloc];
            let panel: *mut AnyObject = msg_send![panel, initWithContentRect: rect, styleMask: mask, backing: 2usize, defer: false];
            let _: () = msg_send![panel, setReleasedWhenClosed: false];
            let _: () = msg_send![panel, setFloatingPanel: true];
            let _: () = msg_send![panel, setHidesOnDeactivate: true];
            let _: () = msg_send![panel, setBecomesKeyOnlyIfNeeded: false];
            let _: () = msg_send![panel, setTitle: nsstring(title)];
            let _: () = msg_send![panel, center];
            panel
        };
        PANELS.with(|p| p.borrow_mut().push(panel as usize));
        Self { panel }
    }

    /// La vista (`NSView*`) que se le da al plugin.
    pub fn view(&self) -> *mut c_void {
        // SAFETY: el panel vive mientras viva `self`.
        let view: *mut AnyObject = unsafe { msg_send![self.panel, contentView] };
        view as *mut c_void
    }

    pub fn show(&self) {
        // SAFETY: ídem.
        unsafe {
            let _: () = msg_send![self.panel, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
        }
    }

    /// Sigue en pantalla: no la cerraron con su botón ni con Escape.
    pub fn visible(&self) -> bool {
        // SAFETY: ídem.
        unsafe { msg_send![self.panel, isVisible] }
    }

    pub fn size(&self) -> (i32, i32) {
        // SAFETY: ídem.
        let frame: Rect = unsafe {
            let view: *mut AnyObject = msg_send![self.panel, contentView];
            msg_send![view, frame]
        };
        (frame.size.w.round() as i32, frame.size.h.round() as i32)
    }

    pub fn resize(&self, w: i32, h: i32) {
        if self.size() == (w, h) || w < 1 || h < 1 {
            return;
        }
        // SAFETY: ídem.
        unsafe {
            let _: () = msg_send![self.panel, setContentSize: Size { w: w as f64, h: h as f64 }];
        }
    }
}

impl Drop for EditorWindow {
    fn drop(&mut self) {
        PANELS.with(|p| p.borrow_mut().retain(|&w| w != self.panel as usize));
        // SAFETY: el panel es nuestro (alloc/init) y se suelta una sola vez.
        unsafe {
            let _: () = msg_send![self.panel, orderOut: std::ptr::null::<AnyObject>()];
            let _: () = msg_send![self.panel, close];
            let _: () = msg_send![self.panel, release];
        }
    }
}

/// El diálogo de macOS para elegir una carpeta.
pub fn choose_folder(start: Option<&Path>) -> Option<PathBuf> {
    // SAFETY: mensajes de AppKit en el hilo principal.
    unsafe {
        let panel: *mut AnyObject = msg_send![class!(NSOpenPanel), openPanel];
        let _: () = msg_send![panel, setCanChooseDirectories: true];
        let _: () = msg_send![panel, setCanChooseFiles: false];
        let _: () = msg_send![panel, setAllowsMultipleSelection: false];
        if let Some(start) = start.and_then(|p| p.to_str()) {
            let url: *mut AnyObject = msg_send![class!(NSURL), fileURLWithPath: nsstring(start)];
            let _: () = msg_send![panel, setDirectoryURL: url];
        }
        let answer: isize = msg_send![panel, runModal];
        if answer != 1 {
            return None;
        }
        let url: *mut AnyObject = msg_send![panel, URL];
        if url.is_null() {
            return None;
        }
        let path: *mut AnyObject = msg_send![url, path];
        if path.is_null() {
            return None;
        }
        let text: *const c_char = msg_send![path, UTF8String];
        (!text.is_null()).then(|| PathBuf::from(CStr::from_ptr(text).to_string_lossy().into_owned()))
    }
}
