//! Cargar el código de un bundle de macOS (`Algo.vst/Contents/MacOS/Algo`)
//! con CoreFoundation, que es como los plugins esperan que se los cargue:
//! muchos buscan sus recursos a partir del `CFBundleRef`.
//!
//! Un bundle cargado no se descarga nunca: descargar código con clases de
//! Objective-C registradas es pedir un cuelgue.

use std::collections::HashMap;
use std::ffi::{CString, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

type CFRef = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(alloc: CFRef, buffer: *const u8, len: isize, is_dir: u8) -> CFRef;
    fn CFBundleCreate(alloc: CFRef, url: CFRef) -> CFRef;
    fn CFBundleLoadExecutable(bundle: CFRef) -> u8;
    fn CFBundleGetFunctionPointerForName(bundle: CFRef, name: CFRef) -> *const c_void;
    fn CFStringCreateWithCString(alloc: CFRef, text: *const c_char, encoding: u32) -> CFRef;
    fn CFRelease(obj: CFRef);
}

const UTF8: u32 = 0x0800_0100;

/// Un bundle cargado. Vive hasta que termina el proceso.
#[derive(Clone, Copy)]
pub struct Bundle {
    pub handle: *const c_void,
}

// El puntero es de sólo lectura y CoreFoundation lo deja usar entre hilos.
unsafe impl Send for Bundle {}
unsafe impl Sync for Bundle {}

static LOADED: Mutex<Option<HashMap<PathBuf, Bundle>>> = Mutex::new(None);

impl Bundle {
    /// Carga el bundle (una sola vez por ruta).
    pub fn load(path: &Path) -> Result<Bundle, String> {
        let mut loaded = LOADED.lock().map_err(|_| "bundles")?;
        let map = loaded.get_or_insert_with(HashMap::new);
        if let Some(b) = map.get(path) {
            return Ok(*b);
        }
        let bytes = path.as_os_str().as_bytes();
        // SAFETY: llamadas a CoreFoundation con punteros válidos durante la llamada.
        let bundle = unsafe {
            let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 1);
            if url.is_null() {
                return Err("ruta inválida".into());
            }
            let handle = CFBundleCreate(std::ptr::null(), url);
            CFRelease(url);
            if handle.is_null() {
                return Err("no es un bundle".into());
            }
            if CFBundleLoadExecutable(handle) == 0 {
                CFRelease(handle);
                return Err("no carga (¿es para otro procesador?)".into());
            }
            Bundle { handle }
        };
        map.insert(path.to_path_buf(), bundle);
        Ok(bundle)
    }

    /// La función exportada con ese nombre, si está.
    pub fn symbol(&self, name: &str) -> Option<*const c_void> {
        let name = CString::new(name).ok()?;
        // SAFETY: el bundle está cargado y la cadena vive durante la llamada.
        unsafe {
            let cf = CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), UTF8);
            let ptr = CFBundleGetFunctionPointerForName(self.handle, cf);
            CFRelease(cf);
            (!ptr.is_null()).then_some(ptr)
        }
    }
}
