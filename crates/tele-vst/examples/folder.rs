//! Prueba a mano del diálogo de carpeta: `folder [segundos]` (con segundos,
//! se cancela solo).
#[cfg(target_os = "macos")]
use objc2::runtime::AnyObject;
#[cfg(target_os = "macos")]
use objc2::{class, msg_send, sel};

#[cfg(target_os = "macos")]
fn main() {
    let secs: Option<f64> = std::env::args().nth(1).and_then(|s| s.parse().ok());
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![app, setActivationPolicy: 0isize];
        if let Some(secs) = secs {
            let mode: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: c"NSModalPanelRunLoopMode".as_ptr()];
            let modes: *mut AnyObject = msg_send![class!(NSArray), arrayWithObject: mode];
            let _: () = msg_send![app, performSelector: sel!(abortModal), withObject: std::ptr::null::<AnyObject>(), afterDelay: secs, inModes: modes];
        }
    }
    println!("{:?}", tele_vst::choose_folder(Some(std::path::Path::new("/Library/Audio/Plug-Ins"))));
}

/// La ventana de un plugin es, por ahora, sólo de macOS.
#[cfg(not(target_os = "macos"))]
fn main() {}
