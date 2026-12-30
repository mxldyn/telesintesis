//! Prueba a mano de la ventana: `window <bundle> [segundos]`.
#[cfg(target_os = "macos")]
use objc2::runtime::AnyObject;
#[cfg(target_os = "macos")]
use objc2::{class, msg_send};
#[cfg(target_os = "macos")]
use std::path::Path;
#[cfg(target_os = "macos")]
use tele_vst::{Plugin, scan};

#[cfg(target_os = "macos")]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let secs: f32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3.0);
    let found = scan::scan_file(Path::new(&args[1])).expect("scan");
    let mut p = Plugin::load(&found[0], 48_000.0, 512).expect("load");
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![app, setActivationPolicy: 0isize];
        let _: () = msg_send![app, finishLaunching];
        let _: () = msg_send![app, activateIgnoringOtherApps: true];
        println!("open: {:?}", p.open_editor());
        let start = std::time::Instant::now();
        let mode: *mut AnyObject = msg_send![class!(NSString), stringWithUTF8String: c"kCFRunLoopDefaultMode".as_ptr()];
        while start.elapsed().as_secs_f32() < secs && p.editor_open() {
            loop {
                let date: *mut AnyObject = msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.01f64];
                let event: *mut AnyObject = msg_send![app, nextEventMatchingMask: u64::MAX, untilDate: date, inMode: mode, dequeue: true];
                if event.is_null() {
                    break;
                }
                let _: () = msg_send![app, sendEvent: event];
            }
            p.idle();
            for (i, v) in p.take_edits() {
                println!("edit {i} {} = {v:.3} «{}»", p.params()[i].name, p.text(i));
            }
        }
        println!("still open: {}", p.editor_open());
        p.close_editor();
        println!("closed");
    }
}

/// La ventana de un plugin es, por ahora, sólo de macOS.
#[cfg(not(target_os = "macos"))]
fn main() {}
