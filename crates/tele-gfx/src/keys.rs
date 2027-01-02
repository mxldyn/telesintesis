//! Teclas de la ventana → el mismo `KeyEvent` que usan las pantallas de texto,
//! con `kind` Press / Repeat / Release (la terminal no avisa al soltar).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use winit::event::ElementState;
use winit::keyboard::{Key, ModifiersState, NamedKey};

pub(crate) fn convert(event: &winit::event::KeyEvent, mods: ModifiersState) -> Option<KeyEvent> {
    let mut modifiers = KeyModifiers::empty();
    for (on, m) in [
        (mods.shift_key(), KeyModifiers::SHIFT),
        (mods.control_key(), KeyModifiers::CONTROL),
        (mods.alt_key(), KeyModifiers::ALT),
        (mods.super_key(), KeyModifiers::SUPER),
    ] {
        if on {
            modifiers |= m;
        }
    }
    let code = match &event.logical_key {
        Key::Named(n) => match n {
            NamedKey::Space => KeyCode::Char(' '),
            NamedKey::Enter => KeyCode::Enter,
            NamedKey::Escape => KeyCode::Esc,
            NamedKey::Backspace => KeyCode::Backspace,
            NamedKey::Delete => KeyCode::Delete,
            NamedKey::Tab if mods.shift_key() => KeyCode::BackTab,
            NamedKey::Tab => KeyCode::Tab,
            NamedKey::ArrowLeft => KeyCode::Left,
            NamedKey::ArrowRight => KeyCode::Right,
            NamedKey::ArrowUp => KeyCode::Up,
            NamedKey::ArrowDown => KeyCode::Down,
            NamedKey::PageUp => KeyCode::PageUp,
            NamedKey::PageDown => KeyCode::PageDown,
            NamedKey::Home => KeyCode::Home,
            NamedKey::End => KeyCode::End,
            NamedKey::F1 => KeyCode::F(1),
            NamedKey::F2 => KeyCode::F(2),
            NamedKey::F3 => KeyCode::F(3),
            NamedKey::F4 => KeyCode::F(4),
            NamedKey::F5 => KeyCode::F(5),
            NamedKey::F6 => KeyCode::F(6),
            NamedKey::F7 => KeyCode::F(7),
            NamedKey::F8 => KeyCode::F(8),
            NamedKey::CapsLock => KeyCode::CapsLock,
            _ => return None,
        },
        Key::Character(s) => {
            // Con Option en macOS la tecla entrega otro símbolo (⌥Z da Ω): con un
            // atajo vale la letra que se apretó.
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
            let unmodified = if mods.alt_key() {
                use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
                match event.key_without_modifiers() {
                    Key::Character(plain) => Some(plain),
                    _ => None,
                }
            } else {
                None
            };
            #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
            let unmodified: Option<winit::keyboard::SmolStr> = None;
            let s = unmodified.as_ref().unwrap_or(s);
            let c = s.chars().next()?;
            // Con Ctrl algunos sistemas entregan el código de control (^S = 0x13).
            let c = if (c as u32) < 0x20 { (c as u8 + b'a' - 1) as char } else { c };
            KeyCode::Char(c)
        }
        _ => return None,
    };
    let kind = match (event.state, event.repeat) {
        (ElementState::Released, _) => KeyEventKind::Release,
        (ElementState::Pressed, true) => KeyEventKind::Repeat,
        (ElementState::Pressed, false) => KeyEventKind::Press,
    };
    Some(KeyEvent::new_with_kind(code, modifiers, kind))
}

/// Si Bloq Mayús está prendido (lo que enciende la luz de la tecla). En macOS
/// winit no avisa nada de esa tecla (la toma por un modificador que no
/// conoce y la descarta), así que se le pregunta al sistema; en el resto,
/// `None`: la tecla llega como cualquier otra.
#[cfg(target_os = "macos")]
pub(crate) fn caps_lock_on() -> Option<bool> {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }
    /// `kCGEventSourceStateCombinedSessionState`.
    const COMBINED_SESSION: i32 = 0;
    /// `kCGEventFlagMaskAlphaShift`: Bloq Mayús.
    const ALPHA_SHIFT: u64 = 0x0001_0000;
    // SAFETY: una consulta sin efectos, con un estado válido.
    Some(unsafe { CGEventSourceFlagsState(COMBINED_SESSION) } & ALPHA_SHIFT != 0)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn caps_lock_on() -> Option<bool> {
    None
}

/// Dónde está el ratón en la pantalla, en puntos desde arriba a la izquierda.
#[cfg(target_os = "macos")]
pub(crate) fn pointer_on_screen() -> Option<(f64, f64)> {
    use std::ffi::c_void;
    #[repr(C)]
    struct Point {
        x: f64,
        y: f64,
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreate(source: *const c_void) -> *const c_void;
        fn CGEventGetLocation(event: *const c_void) -> Point;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: *const c_void);
    }
    // SAFETY: un evento recién creado sin origen lleva la posición de ahora;
    // es nuestro, y se suelta una sola vez después de leerlo.
    unsafe {
        let event = CGEventCreate(std::ptr::null());
        if event.is_null() {
            return None;
        }
        let p = CGEventGetLocation(event);
        CFRelease(event);
        Some((p.x, p.y))
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn pointer_on_screen() -> Option<(f64, f64)> {
    None
}

/// Lo que se avisa cuando cambia Bloq Mayús: la tecla apretada al prenderlo
/// y soltada al apagarlo.
pub(crate) fn caps_lock_event(on: bool) -> KeyEvent {
    KeyEvent::new_with_kind(KeyCode::CapsLock, KeyModifiers::empty(), if on { KeyEventKind::Press } else { KeyEventKind::Release })
}

#[cfg(test)]
mod caps_tests {
    use super::*;

    #[test]
    fn caps_lock_is_asked_to_the_system_on_macos_and_reported_as_press_or_release() {
        // En macOS la consulta responde (prendido o no); en el resto no se pregunta.
        assert_eq!(caps_lock_on().is_some(), cfg!(target_os = "macos"));
        assert_eq!(caps_lock_event(true).kind, KeyEventKind::Press);
        assert_eq!(caps_lock_event(false).kind, KeyEventKind::Release);
        assert_eq!(caps_lock_event(true).code, KeyCode::CapsLock);
    }
}
