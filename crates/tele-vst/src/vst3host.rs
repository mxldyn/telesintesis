//! Host de VST 3, sobre los bindings del crate `vst3`.
//!
//! Un plugin son dos mitades: el componente (el sonido, con su
//! `IAudioProcessor`) y el controlador (los parámetros y la ventana). El
//! host las crea, las conecta entre sí, les pasa los cambios de parámetros
//! de una a la otra y les da los objetos que piden (flujos de bytes para el
//! estado, mensajes, listas de cambios).

use crate::bundle::Bundle;
use crate::editor::EditorWindow;
use crate::{Backend, Format, Param, PluginInfo};
use std::cell::{RefCell, UnsafeCell};
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use teleplug::{Instance, Status, Transport};
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{Class, ComPtr, ComWrapper, Interface};

const AUDIO: i32 = MediaTypes_::kAudio as i32;
const EVENT: i32 = MediaTypes_::kEvent as i32;
const INPUT: i32 = BusDirections_::kInput as i32;
const OUTPUT: i32 = BusDirections_::kOutput as i32;

// ---------- textos ----------

fn cstr(chars: &[c_char]) -> String {
    let bytes: Vec<u8> = chars.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&bytes).trim().to_string()
}

fn utf16(chars: &[TChar]) -> String {
    let end = chars.iter().position(|&c| c == 0).unwrap_or(chars.len());
    String::from_utf16_lossy(&chars[..end]).trim().to_string()
}

fn hex(cid: &TUID) -> String {
    cid.iter().map(|b| format!("{:02X}", *b as u8)).collect()
}

fn unhex(text: &str) -> Option<TUID> {
    if text.len() != 32 || !text.is_ascii() {
        return None;
    }
    let mut cid = [0; 16];
    for (i, b) in cid.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()? as i8;
    }
    Some(cid)
}

fn same_id(tuid: *const TUID, guid: &[u8; 16]) -> bool {
    // SAFETY: quien llama pasa un TUID válido.
    !tuid.is_null() && unsafe { *tuid }.iter().zip(guid).all(|(a, b)| *a as u8 == *b)
}

// ---------- el módulo ----------

type GetFactory = unsafe extern "system" fn() -> *mut IPluginFactory;
type BundleEntry = unsafe extern "system" fn(*const c_void) -> bool;

static ENTERED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

fn factory(path: &Path) -> Result<ComPtr<IPluginFactory>, String> {
    let bundle = Bundle::load(path)?;
    let first = ENTERED.lock().map_err(|_| "módulos")?.get_or_insert_with(HashSet::new).insert(path.to_path_buf());
    if first && let Some(entry) = bundle.symbol("bundleEntry") {
        // SAFETY: la entrada que define el estándar para macOS.
        let entry: BundleEntry = unsafe { std::mem::transmute(entry) };
        if !unsafe { entry(bundle.handle) } {
            return Err("el plugin no arrancó".into());
        }
    }
    let get = bundle.symbol("GetPluginFactory").ok_or("no es un VST 3 (sin GetPluginFactory)")?;
    // SAFETY: ídem; devuelve una referencia que pasa a ser nuestra.
    unsafe {
        let get: GetFactory = std::mem::transmute(get);
        ComPtr::from_raw(get()).ok_or_else(|| "sin fábrica de plugins".to_string())
    }
}

pub fn scan(path: &Path) -> Result<Vec<PluginInfo>, String> {
    let factory = factory(path)?;
    // SAFETY: llamadas a la fábrica con estructuras nuestras.
    unsafe {
        let mut finfo: PFactoryInfo = std::mem::zeroed();
        factory.getFactoryInfo(&mut finfo);
        let maker = cstr(&finfo.vendor);
        let factory2 = factory.cast::<IPluginFactory2>();
        let mut found = Vec::new();
        for i in 0..factory.countClasses() {
            let (cid, category, name, subs, vendor) = match &factory2 {
                Some(f2) => {
                    let mut info: PClassInfo2 = std::mem::zeroed();
                    if f2.getClassInfo2(i, &mut info) != kResultOk {
                        continue;
                    }
                    (info.cid, cstr(&info.category), cstr(&info.name), cstr(&info.subCategories), cstr(&info.vendor))
                }
                None => {
                    let mut info: PClassInfo = std::mem::zeroed();
                    if factory.getClassInfo(i, &mut info) != kResultOk {
                        continue;
                    }
                    (info.cid, cstr(&info.category), cstr(&info.name), String::new(), String::new())
                }
            };
            if category != "Audio Module Class" {
                continue;
            }
            found.push(PluginInfo {
                format: Format::Vst3,
                path: path.to_path_buf(),
                uid: hex(&cid),
                name,
                vendor: if vendor.is_empty() { maker.clone() } else { vendor },
                instrument: subs.split('|').any(|s| s == "Instrument"),
            });
        }
        Ok(found)
    }
}

// ---------- objetos del host ----------

/// Un flujo de bytes en memoria: el estado va y viene por acá.
struct MemStream {
    inner: Mutex<(Vec<u8>, usize)>,
}

impl MemStream {
    fn new(data: Vec<u8>) -> ComWrapper<MemStream> {
        ComWrapper::new(MemStream { inner: Mutex::new((data, 0)) })
    }

    fn ptr(this: &ComWrapper<MemStream>) -> *mut IBStream {
        this.as_com_ref::<IBStream>().unwrap().as_ptr()
    }

    fn rewind(&self) {
        if let Ok(mut s) = self.inner.lock() {
            s.1 = 0;
        }
    }

    fn bytes(&self) -> Vec<u8> {
        self.inner.lock().map(|s| s.0.clone()).unwrap_or_default()
    }
}

impl Class for MemStream {
    type Interfaces = (IBStream,);
}

impl IBStreamTrait for MemStream {
    unsafe fn read(&self, buffer: *mut c_void, num: int32, read: *mut int32) -> tresult {
        let Ok(mut s) = self.inner.lock() else { return kResultFalse };
        let (data, pos) = &mut *s;
        let n = (num.max(0) as usize).min(data.len() - (*pos).min(data.len()));
        if n > 0 && !buffer.is_null() {
            unsafe { std::ptr::copy_nonoverlapping(data[*pos..].as_ptr(), buffer as *mut u8, n) };
        }
        *pos += n;
        if !read.is_null() {
            unsafe { *read = n as int32 };
        }
        kResultOk
    }

    unsafe fn write(&self, buffer: *mut c_void, num: int32, written: *mut int32) -> tresult {
        let Ok(mut s) = self.inner.lock() else { return kResultFalse };
        let (data, pos) = &mut *s;
        let n = num.max(0) as usize;
        if n > 0 && !buffer.is_null() {
            if data.len() < *pos + n {
                data.resize(*pos + n, 0);
            }
            unsafe { std::ptr::copy_nonoverlapping(buffer as *const u8, data[*pos..].as_mut_ptr(), n) };
            *pos += n;
        }
        if !written.is_null() {
            unsafe { *written = n as int32 };
        }
        kResultOk
    }

    unsafe fn seek(&self, to: int64, mode: int32, result: *mut int64) -> tresult {
        let Ok(mut s) = self.inner.lock() else { return kResultFalse };
        let (data, pos) = &mut *s;
        let base = match mode {
            0 => 0,
            1 => *pos as i64,
            _ => data.len() as i64,
        };
        *pos = (base + to).clamp(0, data.len() as i64) as usize;
        if !result.is_null() {
            unsafe { *result = *pos as int64 };
        }
        kResultOk
    }

    unsafe fn tell(&self, pos: *mut int64) -> tresult {
        let Ok(s) = self.inner.lock() else { return kResultFalse };
        if !pos.is_null() {
            unsafe { *pos = s.1 as int64 };
        }
        kResultOk
    }
}

enum Attr {
    Int(i64),
    Float(f64),
    Text(Vec<TChar>),
    Bytes(Vec<u8>),
}

/// Los datos de un mensaje entre las dos mitades de un plugin.
#[derive(Default)]
struct Attrs {
    map: Mutex<HashMap<String, Attr>>,
}

impl Attrs {
    fn put(&self, id: *const c_char, value: Attr) -> tresult {
        if id.is_null() {
            return kInvalidArgument;
        }
        let key = unsafe { CStr::from_ptr(id) }.to_string_lossy().into_owned();
        match self.map.lock() {
            Ok(mut map) => {
                map.insert(key, value);
                kResultOk
            }
            Err(_) => kResultFalse,
        }
    }

    fn with<R>(&self, id: *const c_char, f: impl FnOnce(&Attr) -> Option<R>) -> Option<R> {
        if id.is_null() {
            return None;
        }
        let key = unsafe { CStr::from_ptr(id) }.to_string_lossy();
        self.map.lock().ok()?.get(&*key).and_then(f)
    }
}

impl Class for Attrs {
    type Interfaces = (IAttributeList,);
}

impl IAttributeListTrait for Attrs {
    unsafe fn setInt(&self, id: *const c_char, value: int64) -> tresult {
        self.put(id, Attr::Int(value))
    }

    unsafe fn getInt(&self, id: *const c_char, value: *mut int64) -> tresult {
        match self.with(id, |a| if let Attr::Int(v) = a { Some(*v) } else { None }) {
            Some(v) if !value.is_null() => {
                unsafe { *value = v };
                kResultOk
            }
            _ => kResultFalse,
        }
    }

    unsafe fn setFloat(&self, id: *const c_char, value: f64) -> tresult {
        self.put(id, Attr::Float(value))
    }

    unsafe fn getFloat(&self, id: *const c_char, value: *mut f64) -> tresult {
        match self.with(id, |a| if let Attr::Float(v) = a { Some(*v) } else { None }) {
            Some(v) if !value.is_null() => {
                unsafe { *value = v };
                kResultOk
            }
            _ => kResultFalse,
        }
    }

    unsafe fn setString(&self, id: *const c_char, string: *const TChar) -> tresult {
        if string.is_null() {
            return kInvalidArgument;
        }
        let mut text = Vec::new();
        let mut p = string;
        // SAFETY: cadena UTF-16 terminada en cero.
        unsafe {
            while *p != 0 && text.len() < 1 << 16 {
                text.push(*p);
                p = p.add(1);
            }
        }
        self.put(id, Attr::Text(text))
    }

    unsafe fn getString(&self, id: *const c_char, string: *mut TChar, size: uint32) -> tresult {
        let room = (size as usize / 2).saturating_sub(1);
        let done = self.with(id, |a| {
            let Attr::Text(text) = a else { return None };
            if string.is_null() || size < 2 {
                return None;
            }
            let n = text.len().min(room);
            // SAFETY: el búfer tiene `size` bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(text.as_ptr(), string, n);
                *string.add(n) = 0;
            }
            Some(())
        });
        if done.is_some() { kResultOk } else { kResultFalse }
    }

    unsafe fn setBinary(&self, id: *const c_char, data: *const c_void, size: uint32) -> tresult {
        let bytes = if data.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(data as *const u8, size as usize) }.to_vec() };
        self.put(id, Attr::Bytes(bytes))
    }

    unsafe fn getBinary(&self, id: *const c_char, data: *mut *const c_void, size: *mut uint32) -> tresult {
        let found = self.with(id, |a| if let Attr::Bytes(b) = a { Some((b.as_ptr(), b.len())) } else { None });
        match found {
            Some((ptr, len)) if !data.is_null() && !size.is_null() => {
                // El puntero vale mientras no se vuelva a escribir ese dato.
                unsafe {
                    *data = ptr as *const c_void;
                    *size = len as uint32;
                }
                kResultOk
            }
            _ => kResultFalse,
        }
    }
}

struct Message {
    id: Mutex<CString>,
    attrs: ComWrapper<Attrs>,
}

impl Class for Message {
    type Interfaces = (IMessage,);
}

impl IMessageTrait for Message {
    unsafe fn getMessageID(&self) -> FIDString {
        self.id.lock().map_or(std::ptr::null(), |id| id.as_ptr())
    }

    unsafe fn setMessageID(&self, id: FIDString) {
        if !id.is_null()
            && let Ok(mut mine) = self.id.lock()
        {
            *mine = unsafe { CStr::from_ptr(id) }.to_owned();
        }
    }

    unsafe fn getAttributes(&self) -> *mut IAttributeList {
        self.attrs.as_com_ref::<IAttributeList>().unwrap().as_ptr()
    }
}

/// Quién es el host, y de dónde salen los mensajes.
struct Host;

impl Class for Host {
    type Interfaces = (IHostApplication,);
}

impl IHostApplicationTrait for Host {
    unsafe fn getName(&self, name: *mut String128) -> tresult {
        if name.is_null() {
            return kInvalidArgument;
        }
        let out = unsafe { &mut *name };
        out.fill(0);
        for (o, c) in out.iter_mut().zip("telesintesis".encode_utf16()) {
            *o = c as TChar;
        }
        kResultOk
    }

    unsafe fn createInstance(&self, cid: *mut TUID, _iid: *mut TUID, obj: *mut *mut c_void) -> tresult {
        if obj.is_null() {
            return kInvalidArgument;
        }
        let made = if same_id(cid, &IMessage::IID) {
            let message = ComWrapper::new(Message { id: Mutex::new(CString::default()), attrs: ComWrapper::new(Attrs::default()) });
            message.to_com_ptr::<IMessage>().map(|p| p.into_raw() as *mut c_void)
        } else if same_id(cid, &IAttributeList::IID) {
            ComWrapper::new(Attrs::default()).to_com_ptr::<IAttributeList>().map(|p| p.into_raw() as *mut c_void)
        } else {
            None
        };
        match made {
            Some(ptr) => {
                unsafe { *obj = ptr };
                kResultOk
            }
            None => {
                unsafe { *obj = std::ptr::null_mut() };
                kNoInterface
            }
        }
    }
}

/// Lo que comparten el manejador de ediciones (interfaz) y el proceso.
struct Shared {
    /// Parámetros tocados en la ventana del plugin.
    touched: Mutex<Vec<u32>>,
    /// Cambios para el procesador: (id, valor).
    to_rt: Mutex<rtrb::Producer<(u32, f64)>>,
}

impl Shared {
    fn send(&self, id: u32, value: f64) {
        if let Ok(mut tx) = self.to_rt.lock() {
            let _ = tx.push((id, value));
        }
    }
}

/// Lo que el controlador le avisa al host: que en su ventana se movió algo.
struct Handler {
    shared: Arc<Shared>,
}

impl Class for Handler {
    type Interfaces = (IComponentHandler,);
}

impl Handler {
    fn touch(&self, id: u32) {
        if let Ok(mut touched) = self.shared.touched.lock()
            && touched.len() < 4096
        {
            touched.push(id);
        }
    }
}

impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, id: ParamID) -> tresult {
        self.touch(id);
        kResultOk
    }

    unsafe fn performEdit(&self, id: ParamID, value: ParamValue) -> tresult {
        self.touch(id);
        self.shared.send(id, value);
        kResultOk
    }

    unsafe fn endEdit(&self, _id: ParamID) -> tresult {
        kResultOk
    }

    unsafe fn restartComponent(&self, _flags: int32) -> tresult {
        kResultOk
    }
}

/// La cola de un parámetro en un bloque: se queda con el último punto.
#[derive(Default)]
struct Queue {
    id: AtomicU32,
    points: AtomicUsize,
    offset: AtomicI32,
    value: AtomicU64,
}

impl Class for Queue {
    type Interfaces = (IParamValueQueue,);
}

impl IParamValueQueueTrait for Queue {
    unsafe fn getParameterId(&self) -> ParamID {
        self.id.load(Ordering::Relaxed)
    }

    unsafe fn getPointCount(&self) -> int32 {
        self.points.load(Ordering::Relaxed) as int32
    }

    unsafe fn getPoint(&self, index: int32, offset: *mut int32, value: *mut ParamValue) -> tresult {
        if index != 0 || self.points.load(Ordering::Relaxed) == 0 || offset.is_null() || value.is_null() {
            return kResultFalse;
        }
        unsafe {
            *offset = self.offset.load(Ordering::Relaxed);
            *value = f64::from_bits(self.value.load(Ordering::Relaxed));
        }
        kResultOk
    }

    unsafe fn addPoint(&self, offset: int32, value: ParamValue, index: *mut int32) -> tresult {
        self.offset.store(offset, Ordering::Relaxed);
        self.value.store(value.to_bits(), Ordering::Relaxed);
        self.points.store(1, Ordering::Relaxed);
        if !index.is_null() {
            unsafe { *index = 0 };
        }
        kResultOk
    }
}

/// Los cambios de parámetros de un bloque, con lugar fijo: no pide memoria.
struct Changes {
    queues: Vec<ComWrapper<Queue>>,
    used: AtomicUsize,
}

impl Changes {
    fn new(room: usize) -> ComWrapper<Changes> {
        ComWrapper::new(Changes { queues: (0..room).map(|_| ComWrapper::new(Queue::default())).collect(), used: AtomicUsize::new(0) })
    }

    fn clear(&self) {
        self.used.store(0, Ordering::Relaxed);
    }

    /// La cola del parámetro `id` (nueva si no la había; `None` sin lugar).
    fn queue(&self, id: u32) -> Option<(usize, &ComWrapper<Queue>)> {
        let used = self.used.load(Ordering::Relaxed);
        if let Some(i) = self.queues[..used].iter().position(|q| q.id.load(Ordering::Relaxed) == id) {
            return Some((i, &self.queues[i]));
        }
        let q = self.queues.get(used)?;
        q.id.store(id, Ordering::Relaxed);
        q.points.store(0, Ordering::Relaxed);
        self.used.store(used + 1, Ordering::Relaxed);
        Some((used, q))
    }

    fn push(&self, id: u32, value: f64) {
        if let Some((_, q)) = self.queue(id) {
            q.offset.store(0, Ordering::Relaxed);
            q.value.store(value.to_bits(), Ordering::Relaxed);
            q.points.store(1, Ordering::Relaxed);
        }
    }
}

impl Class for Changes {
    type Interfaces = (IParameterChanges,);
}

impl IParameterChangesTrait for Changes {
    unsafe fn getParameterCount(&self) -> int32 {
        self.used.load(Ordering::Relaxed) as int32
    }

    unsafe fn getParameterData(&self, index: int32) -> *mut IParamValueQueue {
        let used = self.used.load(Ordering::Relaxed);
        match self.queues.get(index.max(0) as usize).filter(|_| index >= 0 && (index as usize) < used) {
            Some(q) => q.as_com_ref::<IParamValueQueue>().unwrap().as_ptr(),
            None => std::ptr::null_mut(),
        }
    }

    unsafe fn addParameterData(&self, id: *const ParamID, index: *mut int32) -> *mut IParamValueQueue {
        if id.is_null() {
            return std::ptr::null_mut();
        }
        match self.queue(unsafe { *id }) {
            Some((i, q)) => {
                if !index.is_null() {
                    unsafe { *index = i as int32 };
                }
                q.as_com_ref::<IParamValueQueue>().unwrap().as_ptr()
            }
            None => std::ptr::null_mut(),
        }
    }
}

/// La lista de eventos (notas) de un bloque, con lugar fijo.
struct Events {
    /// Sólo del hilo de audio.
    list: UnsafeCell<Vec<Event>>,
}

/// Cuántos mensajes MIDI entran en un bloque.
const MIDI_ROOM: usize = 256;

impl Events {
    fn new() -> ComWrapper<Events> {
        ComWrapper::new(Events { list: UnsafeCell::new(Vec::with_capacity(MIDI_ROOM)) })
    }

    /// SAFETY: sólo desde el hilo de audio, fuera de `process` del plugin.
    #[allow(clippy::mut_from_ref)]
    unsafe fn list(&self) -> &mut Vec<Event> {
        unsafe { &mut *self.list.get() }
    }
}

impl Class for Events {
    type Interfaces = (IEventList,);
}

impl IEventListTrait for Events {
    unsafe fn getEventCount(&self) -> int32 {
        unsafe { (&*self.list.get()).len() as int32 }
    }

    unsafe fn getEvent(&self, index: int32, e: *mut Event) -> tresult {
        match unsafe { (&*self.list.get()).get(index as usize) } {
            Some(event) if !e.is_null() => {
                unsafe { *e = *event };
                kResultOk
            }
            _ => kResultFalse,
        }
    }

    unsafe fn addEvent(&self, _e: *mut Event) -> tresult {
        kResultOk
    }
}

/// El marco de la ventana: el plugin le pide cambiar de tamaño.
struct Frame {
    window: RefCell<Option<Rc<EditorWindow>>>,
}

impl Class for Frame {
    type Interfaces = (IPlugFrame,);
}

impl IPlugFrameTrait for Frame {
    unsafe fn resizeView(&self, view: *mut IPlugView, size: *mut ViewRect) -> tresult {
        let (Some(window), Some(rect)) = (self.window.borrow().clone(), unsafe { size.as_ref() }) else { return kResultFalse };
        window.resize(rect.right - rect.left, rect.bottom - rect.top);
        if !view.is_null() {
            unsafe { ((*(*view).vtbl).onSize)(view, size) };
        }
        kResultOk
    }
}

// ---------- el plugin ----------

/// Los búferes de un sentido (entrada o salida): por cada bus, sus canales.
struct Side {
    data: Vec<Vec<f32>>,
    ptrs: Vec<Vec<*mut f32>>,
    buses: Vec<AudioBusBuffers>,
    /// Canales del bus principal (el primero), 0 si no hay.
    main: usize,
}

impl Side {
    fn new(channels: &[usize], block: usize) -> Self {
        let mut data: Vec<Vec<f32>> = channels.iter().flat_map(|&c| (0..c).map(|_| vec![0.0; block])).collect();
        let mut ptrs = Vec::new();
        let mut at = 0;
        for &c in channels {
            ptrs.push(data[at..at + c].iter_mut().map(|b| b.as_mut_ptr()).collect::<Vec<_>>());
            at += c;
        }
        let buses = ptrs
            .iter_mut()
            .map(|p| AudioBusBuffers { numChannels: p.len() as int32, silenceFlags: 0, __field0: AudioBusBuffers__type0 { channelBuffers32: p.as_mut_ptr() } })
            .collect();
        Self { data, ptrs, buses, main: channels.first().copied().unwrap_or(0) }
    }

    fn channels(&self) -> Vec<usize> {
        self.ptrs.iter().map(Vec::len).collect()
    }
}

/// Lo del hilo de audio.
struct Rt {
    from_ui: rtrb::Consumer<(u32, f64)>,
    /// Cambios puestos desde el hilo de audio (`Instance::set_param`).
    pending: Vec<(u32, f64)>,
    in_changes: ComWrapper<Changes>,
    out_changes: ComWrapper<Changes>,
    events: ComWrapper<Events>,
    /// Lo que el plugin manda de vuelta: no se usa.
    out_events: ComWrapper<Events>,
    /// MIDI por mandar en el próximo bloque: (cuadro, mensaje).
    midi: Vec<(u32, [u8; 3])>,
    /// Lo que se corre cada nota que empieza, en centésimos de semitono.
    cents: f32,
    ins: Side,
    outs: Side,
    block: usize,
    context: ProcessContext,
    pos: i64,
}

struct Core {
    component: ComPtr<IComponent>,
    processor: ComPtr<IAudioProcessor>,
    controller: Option<ComPtr<IEditController>>,
    /// El controlador es otro objeto (no el mismo componente).
    separate: bool,
    links: Option<(ComPtr<IConnectionPoint>, ComPtr<IConnectionPoint>)>,
    shared: Arc<Shared>,
    /// Id de cada parámetro, por número.
    ids: Vec<u32>,
    /// Qué parámetro mueve cada controlador MIDI (por canal; 128 = aftertouch,
    /// 129 = pitch bend), si el plugin lo dice. `u32::MAX` = ninguno.
    midi_map: Option<Box<[[u32; 130]; 16]>>,
    rt: UnsafeCell<Rt>,
    _host: ComWrapper<Host>,
    _handler: ComWrapper<Handler>,
    /// La fábrica de la que salió, viva hasta que se cierra y se suelta todo
    /// lo de arriba (por eso va última): hay plugins (los de Waves) que
    /// guardan punteros a cosas suyas sin contarlos, y saltan al cerrarse
    /// si ya no está.
    _factory: ComPtr<IPluginFactory>,
}

// SAFETY: el reparto de hilos es el del estándar: el controlador y el estado
// desde la interfaz, `process` desde el audio; `rt` sólo lo toca el audio.
unsafe impl Send for Core {}
unsafe impl Sync for Core {}

impl Drop for Core {
    fn drop(&mut self) {
        // SAFETY: objetos vivos; el orden es el inverso al de la carga.
        unsafe {
            self.processor.setProcessing(0);
            self.component.setActive(0);
            if let Some((a, b)) = &self.links {
                a.disconnect(b.as_ptr());
                b.disconnect(a.as_ptr());
            }
            if let Some(c) = &self.controller {
                c.setComponentHandler(std::ptr::null_mut());
                if self.separate {
                    c.terminate();
                }
            }
            self.component.terminate();
        }
    }
}

struct Proxy(Arc<Core>);

impl crate::Synth for Proxy {
    fn midi(&mut self, frame: u32, bytes: [u8; 3]) {
        // SAFETY: sólo el hilo de audio toca `rt`.
        let rt = unsafe { &mut *self.0.rt.get() };
        if rt.midi.len() < MIDI_ROOM {
            rt.midi.push((frame, bytes));
        }
    }

    fn detune(&mut self, cents: f32) {
        // SAFETY: sólo el hilo de audio toca `rt`.
        unsafe { &mut *self.0.rt.get() }.cents = cents;
    }
}

impl Instance for Proxy {
    fn set_param(&mut self, index: usize, value: f32) {
        // SAFETY: sólo el hilo de audio toca `rt`.
        let rt = unsafe { &mut *self.0.rt.get() };
        if let Some(&id) = self.0.ids.get(index)
            && rt.pending.len() < rt.pending.capacity()
        {
            rt.pending.push((id, value.clamp(0.0, 1.0) as f64));
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], t: &Transport) -> Status {
        let core = &self.0;
        // SAFETY: ídem.
        let rt = unsafe { &mut *core.rt.get() };
        rt.in_changes.clear();
        while let Ok((id, value)) = rt.from_ui.pop() {
            rt.in_changes.push(id, value);
        }
        for (id, value) in rt.pending.drain(..) {
            rt.in_changes.push(id, value);
        }
        let rate = t.sample_rate.max(1.0) as f64;
        let (mut done, total) = (0, left.len());
        while done < total {
            let n = (left.len() - done).min(rt.block);
            let (l, r) = (&mut left[done..done + n], &mut right[done..done + n]);
            match rt.ins.main {
                0 => {}
                1 => rt.ins.data[0][..n].iter_mut().zip(l.iter().zip(r.iter())).for_each(|(o, (a, b))| *o = (a + b) * 0.5),
                _ => {
                    rt.ins.data[0][..n].copy_from_slice(l);
                    rt.ins.data[1][..n].copy_from_slice(r);
                }
            }
            for bus in rt.ins.buses.iter_mut().chain(rt.outs.buses.iter_mut()) {
                bus.silenceFlags = 0;
            }
            // El MIDI que cae en este tramo: las notas son eventos y los
            // controladores, cambios de los parámetros que diga el plugin.
            // SAFETY: hilo de audio, fuera del `process` del plugin.
            let events = unsafe { rt.events.list() };
            events.clear();
            for &(frame, bytes) in rt.midi.iter() {
                let at = (frame as usize).min(total - 1);
                if at < done || at >= done + n {
                    continue;
                }
                let (kind, channel) = (bytes[0] & 0xF0, (bytes[0] & 0x0F) as usize);
                let control = |cc: usize, value: f64| {
                    if let Some(&id) = core.midi_map.as_ref().map(|m| &m[channel][cc]).filter(|&&id| id != u32::MAX) {
                        rt.in_changes.push(id, value);
                    }
                };
                // SAFETY: un `Event` es datos planos; se llena lo que hace falta.
                let mut e: Event = unsafe { std::mem::zeroed() };
                (e.sampleOffset, e.flags) = ((at - done) as int32, Event_::EventFlags_::kIsLive as uint16);
                match kind {
                    0x90 if bytes[2] > 0 => {
                        e.r#type = Event_::EventTypes_::kNoteOnEvent as uint16;
                        e.__field0.noteOn = NoteOnEvent { channel: channel as int16, pitch: bytes[1] as int16, tuning: rt.cents, velocity: bytes[2] as f32 / 127.0, length: 0, noteId: -1 };
                        events.push(e);
                    }
                    0x80 | 0x90 => {
                        e.r#type = Event_::EventTypes_::kNoteOffEvent as uint16;
                        e.__field0.noteOff = NoteOffEvent { channel: channel as int16, pitch: bytes[1] as int16, velocity: bytes[2] as f32 / 127.0, noteId: -1, tuning: 0.0 };
                        events.push(e);
                    }
                    0xB0 => control(bytes[1] as usize & 127, bytes[2] as f64 / 127.0),
                    0xD0 => control(128, bytes[1] as f64 / 127.0),
                    0xE0 => control(129, ((bytes[2] as u32) << 7 | bytes[1] as u32) as f64 / 16383.0),
                    _ => {}
                }
            }
            let beat = t.beat + done as f64 / rate * t.tempo / 60.0;
            let c = &mut rt.context;
            c.state = (if t.playing { ProcessContext_::StatesAndFlags_::kPlaying } else { 0 }
                | ProcessContext_::StatesAndFlags_::kTempoValid
                | ProcessContext_::StatesAndFlags_::kProjectTimeMusicValid
                | ProcessContext_::StatesAndFlags_::kBarPositionValid
                | ProcessContext_::StatesAndFlags_::kTimeSigValid) as uint32;
            c.sampleRate = rate;
            c.tempo = t.tempo;
            c.projectTimeMusic = beat;
            c.barPositionMusic = (beat / 4.0).floor() * 4.0;
            c.projectTimeSamples = (beat * 60.0 / t.tempo.max(1.0) * rate) as i64;
            c.continousTimeSamples = rt.pos;
            c.timeSigNumerator = 4;
            c.timeSigDenominator = 4;
            let mut data = ProcessData {
                processMode: ProcessModes_::kRealtime as int32,
                symbolicSampleSize: SymbolicSampleSizes_::kSample32 as int32,
                numSamples: n as int32,
                numInputs: rt.ins.buses.len() as int32,
                numOutputs: rt.outs.buses.len() as int32,
                inputs: if rt.ins.buses.is_empty() { std::ptr::null_mut() } else { rt.ins.buses.as_mut_ptr() },
                outputs: if rt.outs.buses.is_empty() { std::ptr::null_mut() } else { rt.outs.buses.as_mut_ptr() },
                inputParameterChanges: rt.in_changes.as_com_ref::<IParameterChanges>().unwrap().as_ptr(),
                outputParameterChanges: rt.out_changes.as_com_ref::<IParameterChanges>().unwrap().as_ptr(),
                inputEvents: rt.events.as_com_ref::<IEventList>().unwrap().as_ptr(),
                outputEvents: rt.out_events.as_com_ref::<IEventList>().unwrap().as_ptr(),
                processContext: &mut rt.context,
            };
            // SAFETY: todos los punteros de `data` viven durante la llamada.
            unsafe { core.processor.process(&mut data) };
            rt.in_changes.clear();
            rt.out_changes.clear();
            match rt.outs.main {
                0 => {}
                1 => {
                    l.copy_from_slice(&rt.outs.data[0][..n]);
                    r.copy_from_slice(&rt.outs.data[0][..n]);
                }
                _ => {
                    l.copy_from_slice(&rt.outs.data[0][..n]);
                    r.copy_from_slice(&rt.outs.data[1][..n]);
                }
            }
            for s in l.iter_mut().chain(r.iter_mut()) {
                if !s.is_finite() {
                    *s = 0.0;
                }
            }
            rt.pos += n as i64;
            done += n;
        }
        rt.midi.clear();
        Status::default()
    }

    fn reset(&mut self) {}
}

pub struct Vst3 {
    core: Arc<Core>,
    params: Vec<Param>,
    units: Vec<String>,
    index_of: HashMap<u32, usize>,
    frame: ComWrapper<Frame>,
    view: Option<ComPtr<IPlugView>>,
    window: Option<Rc<EditorWindow>>,
    /// Tamaño de la ventana la última vez que se miró.
    seen: (i32, i32),
}

/// Cuántos canales tiene cada bus de audio de un sentido.
unsafe fn bus_channels(component: &ComPtr<IComponent>, dir: i32) -> Vec<usize> {
    unsafe {
        (0..component.getBusCount(AUDIO as _, dir as _))
            .map(|i| {
                let mut info: BusInfo = std::mem::zeroed();
                component.getBusInfo(AUDIO as _, dir as _, i, &mut info);
                info.channelCount.clamp(0, 64) as usize
            })
            .collect()
    }
}

pub fn load(info: &PluginInfo, sample_rate: f32, max_block: usize) -> Result<Vst3, String> {
    let cid = unhex(&info.uid).ok_or("id inválido")?;
    let factory = factory(&info.path)?;
    let host = ComWrapper::new(Host);
    let context = host.as_com_ref::<IHostApplication>().unwrap().as_ptr() as *mut FUnknown;
    let block = max_block.max(1);
    // SAFETY: la secuencia de carga que define el estándar, con objetos vivos.
    unsafe {
        let mut obj: *mut c_void = std::ptr::null_mut();
        factory.createInstance(cid.as_ptr(), IComponent::IID.as_ptr() as FIDString, &mut obj);
        let component = ComPtr::from_raw(obj as *mut IComponent).ok_or("el plugin no se creó")?;
        if component.initialize(context) != kResultOk {
            return Err("el plugin no arrancó".into());
        }
        let Some(processor) = component.cast::<IAudioProcessor>() else {
            component.terminate();
            return Err("no procesa audio".into());
        };
        // El controlador: el mismo objeto o uno aparte.
        let mut separate = false;
        let controller = component.cast::<IEditController>().or_else(|| {
            let mut ccid: TUID = [0; 16];
            if component.getControllerClassId(&mut ccid) != kResultOk {
                return None;
            }
            let mut obj: *mut c_void = std::ptr::null_mut();
            factory.createInstance(ccid.as_ptr(), IEditController::IID.as_ptr() as FIDString, &mut obj);
            let c = ComPtr::from_raw(obj as *mut IEditController)?;
            if c.initialize(context) != kResultOk {
                return None;
            }
            separate = true;
            Some(c)
        });
        let links = match (&controller, separate) {
            (Some(c), true) => component.cast::<IConnectionPoint>().zip(c.cast::<IConnectionPoint>()),
            _ => None,
        };
        if let Some((a, b)) = &links {
            a.connect(b.as_ptr());
            b.connect(a.as_ptr());
        }
        let (to_rt, from_ui) = rtrb::RingBuffer::new(1024);
        let shared = Arc::new(Shared { touched: Mutex::new(Vec::new()), to_rt: Mutex::new(to_rt) });
        let handler = ComWrapper::new(Handler { shared: shared.clone() });
        if let Some(c) = &controller {
            c.setComponentHandler(handler.as_com_ref::<IComponentHandler>().unwrap().as_ptr());
        }

        // Buses: el principal de cada sentido en estéreo y prendido; el resto apagado.
        let arrangements = |dir: i32| -> Vec<SpeakerArrangement> {
            (0..component.getBusCount(AUDIO as _, dir as _))
                .map(|i| {
                    let mut arr: SpeakerArrangement = 0;
                    processor.getBusArrangement(dir as _, i, &mut arr);
                    if i == 0 { SpeakerArr::kStereo } else { arr }
                })
                .collect()
        };
        let (mut ins, mut outs) = (arrangements(INPUT), arrangements(OUTPUT));
        processor.setBusArrangements(ins.as_mut_ptr(), ins.len() as int32, outs.as_mut_ptr(), outs.len() as int32);
        for dir in [INPUT, OUTPUT] {
            for i in 0..component.getBusCount(AUDIO as _, dir as _) {
                component.activateBus(AUDIO as _, dir as _, i, (i == 0) as TBool);
            }
            for i in 0..component.getBusCount(EVENT as _, dir as _) {
                component.activateBus(EVENT as _, dir as _, i, (i == 0) as TBool);
            }
        }
        let mut setup = ProcessSetup {
            processMode: ProcessModes_::kRealtime as int32,
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as int32,
            maxSamplesPerBlock: block as int32,
            sampleRate: sample_rate as f64,
        };
        processor.setupProcessing(&mut setup);
        let rt = Rt {
            from_ui,
            pending: Vec::with_capacity(256),
            in_changes: Changes::new(128),
            out_changes: Changes::new(128),
            events: Events::new(),
            out_events: Events::new(),
            cents: 0.0,
            midi: Vec::with_capacity(MIDI_ROOM),
            ins: Side::new(&bus_channels(&component, INPUT), block),
            outs: Side::new(&bus_channels(&component, OUTPUT), block),
            block,
            context: std::mem::zeroed(),
            pos: 0,
        };
        component.setActive(1);
        processor.setProcessing(1);

        // El controlador arranca con el estado del componente.
        if let Some(c) = &controller {
            let stream = MemStream::new(Vec::new());
            if component.getState(MemStream::ptr(&stream)) == kResultOk {
                stream.rewind();
                c.setComponentState(MemStream::ptr(&stream));
            }
        }
        let (mut params, mut units, mut ids) = (Vec::new(), Vec::new(), Vec::new());
        if let Some(c) = &controller {
            for i in 0..c.getParameterCount().clamp(0, 100_000) {
                let mut p: ParameterInfo = std::mem::zeroed();
                c.getParameterInfo(i, &mut p);
                let hidden = p.flags & (ParameterInfo_::ParameterFlags_::kIsReadOnly | ParameterInfo_::ParameterFlags_::kIsHidden) != 0;
                let name = utf16(&p.title);
                params.push(Param { name: if name.is_empty() { format!("param {}", i + 1) } else { name }, usable: !hidden });
                units.push(utf16(&p.units));
                ids.push(p.id);
            }
        }
        let index_of = ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        // En VST 3 los controladores MIDI son parámetros: el plugin dice cuáles.
        let midi_map = controller.as_ref().and_then(|c| c.cast::<IMidiMapping>()).map(|m| {
            let mut map = Box::new([[u32::MAX; 130]; 16]);
            for (channel, row) in map.iter_mut().enumerate() {
                for (cc, id) in row.iter_mut().enumerate() {
                    let mut found: ParamID = 0;
                    if m.getMidiControllerAssignment(0, channel as int16, cc as CtrlNumber, &mut found) == kResultOk {
                        *id = found;
                    }
                }
            }
            map
        });
        let core = Arc::new(Core { component, processor, controller, separate, links, shared, ids, midi_map, rt: UnsafeCell::new(rt), _host: host, _handler: handler, _factory: factory });
        Ok(Vst3 { core, params, units, index_of, frame: ComWrapper::new(Frame { window: RefCell::new(None) }), view: None, window: None, seen: (0, 0) })
    }
}

impl Backend for Vst3 {
    fn params(&self) -> &[Param] {
        &self.params
    }

    fn get(&self, index: usize) -> f32 {
        match (&self.core.controller, self.core.ids.get(index)) {
            // SAFETY: controlador vivo.
            (Some(c), Some(&id)) => unsafe { c.getParamNormalized(id) as f32 },
            _ => 0.0,
        }
    }

    fn set(&mut self, index: usize, value: f32) {
        if let (Some(c), Some(&id)) = (&self.core.controller, self.core.ids.get(index)) {
            // SAFETY: ídem.
            unsafe { c.setParamNormalized(id, value as f64) };
            self.core.shared.send(id, value as f64);
        }
    }

    fn text(&self, index: usize) -> String {
        let (Some(c), Some(&id)) = (&self.core.controller, self.core.ids.get(index)) else { return String::new() };
        let mut out: String128 = [0; 128];
        // SAFETY: ídem; el búfer es del tamaño que pide la interfaz.
        unsafe { c.getParamStringByValue(id, c.getParamNormalized(id), &mut out) };
        let (shown, unit) = (utf16(&out), &self.units[index]);
        if unit.is_empty() || shown.ends_with(unit.as_str()) { shown } else { format!("{shown} {unit}") }
    }

    fn parse(&self, index: usize, text: &str) -> Option<f32> {
        let (c, &id) = (self.core.controller.as_ref()?, self.core.ids.get(index)?);
        let mut chars: Vec<TChar> = text.encode_utf16().map(|u| u as TChar).chain([0]).collect();
        let mut value = f64::NAN;
        // SAFETY: ídem; el texto termina en cero y vive durante la llamada.
        let ok = unsafe { c.getParamValueByString(id, chars.as_mut_ptr(), &mut value) } == kResultOk;
        (ok && (0.0..=1.0).contains(&value)).then_some(value as f32)
    }

    fn state(&self) -> Vec<u8> {
        let (comp, ctrl) = (MemStream::new(Vec::new()), MemStream::new(Vec::new()));
        // SAFETY: objetos vivos; los flujos viven durante las llamadas.
        unsafe {
            self.core.component.getState(MemStream::ptr(&comp));
            if let Some(c) = &self.core.controller {
                c.getState(MemStream::ptr(&ctrl));
            }
        }
        let (comp, ctrl) = (comp.bytes(), ctrl.bytes());
        let mut out = b"T3".to_vec();
        out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&comp);
        out.extend_from_slice(&ctrl);
        out
    }

    fn set_state(&mut self, state: &[u8]) -> Result<(), String> {
        let bad = || "el estado no es de este plugin".to_string();
        let body = state.strip_prefix(b"T3").ok_or_else(bad)?;
        let (len, rest) = body.split_first_chunk::<4>().ok_or_else(bad)?;
        let len = u32::from_le_bytes(*len) as usize;
        if len > rest.len() {
            return Err(bad());
        }
        let (comp, ctrl) = rest.split_at(len);
        let stream = MemStream::new(comp.to_vec());
        // SAFETY: ídem.
        unsafe {
            self.core.component.setState(MemStream::ptr(&stream));
            if let Some(c) = &self.core.controller {
                stream.rewind();
                c.setComponentState(MemStream::ptr(&stream));
                if !ctrl.is_empty() {
                    let stream = MemStream::new(ctrl.to_vec());
                    c.setState(MemStream::ptr(&stream));
                }
            }
        }
        Ok(())
    }

    fn take_edits(&mut self) -> Vec<(usize, f32)> {
        let touched = self.core.shared.touched.lock().map(|mut t| std::mem::take(&mut *t)).unwrap_or_default();
        let mut out: Vec<(usize, f32)> = Vec::new();
        for id in touched {
            if let Some(&i) = self.index_of.get(&id)
                && !out.iter().any(|(k, _)| *k == i)
            {
                out.push((i, self.get(i)));
            }
        }
        out
    }

    fn has_editor(&self) -> bool {
        self.core.controller.is_some()
    }

    fn open_editor(&mut self, title: &str) -> Result<(), String> {
        if let Some(w) = &self.window {
            w.show();
            return Ok(());
        }
        let controller = self.core.controller.as_ref().ok_or("el plugin no tiene ventana")?;
        // SAFETY: llamadas a la vista del plugin en el hilo principal.
        unsafe {
            let view = ComPtr::from_raw(controller.createView(ViewType::kEditor)).ok_or("el plugin no tiene ventana")?;
            if view.isPlatformTypeSupported(kPlatformTypeNSView) != kResultOk {
                return Err("la ventana del plugin no es para este sistema".into());
            }
            let size = |view: &ComPtr<IPlugView>| {
                let mut rect = ViewRect { left: 0, top: 0, right: 0, bottom: 0 };
                view.getSize(&mut rect);
                Some((rect.right - rect.left, rect.bottom - rect.top)).filter(|&(w, h)| w > 0 && h > 0)
            };
            let (w, h) = size(&view).unwrap_or((640, 400));
            let window = Rc::new(EditorWindow::new(title, w, h, view.canResize() == kResultOk));
            *self.frame.window.borrow_mut() = Some(window.clone());
            view.setFrame(self.frame.as_com_ref::<IPlugFrame>().unwrap().as_ptr());
            if view.attached(window.view(), kPlatformTypeNSView) != kResultOk {
                view.setFrame(std::ptr::null_mut());
                *self.frame.window.borrow_mut() = None;
                return Err("la ventana del plugin no abrió".into());
            }
            if let Some((w, h)) = size(&view) {
                window.resize(w, h);
            }
            window.show();
            self.seen = window.size();
            (self.view, self.window) = (Some(view), Some(window));
        }
        Ok(())
    }

    fn close_editor(&mut self) {
        if let Some(view) = self.view.take() {
            // SAFETY: la vista sigue viva hasta soltarla acá.
            unsafe {
                view.setFrame(std::ptr::null_mut());
                view.removed();
            }
        }
        *self.frame.window.borrow_mut() = None;
        self.window = None;
    }

    fn editor_open(&self) -> bool {
        self.window.is_some()
    }

    fn idle(&mut self) {
        let (Some(window), Some(view)) = (&self.window, &self.view) else { return };
        if !window.visible() {
            return self.close_editor();
        }
        // Estiraron la ventana: la vista se acomoda (o dice hasta dónde puede).
        let now = window.size();
        if now != self.seen {
            let mut rect = ViewRect { left: 0, top: 0, right: now.0, bottom: now.1 };
            // SAFETY: vista viva.
            unsafe {
                view.checkSizeConstraint(&mut rect);
                view.onSize(&mut rect);
            }
            window.resize(rect.right - rect.left, rect.bottom - rect.top);
            self.seen = window.size();
        }
    }

    fn instance(&self) -> Box<dyn Instance> {
        Box::new(Proxy(self.core.clone()))
    }

    fn synth(&self) -> Box<dyn crate::Synth> {
        Box::new(Proxy(self.core.clone()))
    }

    fn reconfigure(&mut self, sample_rate: f32, max_block: usize) {
        let core = &self.core;
        let block = max_block.max(1);
        // SAFETY: quien llama garantiza que el plugin no está en el hilo de audio.
        unsafe {
            core.processor.setProcessing(0);
            core.component.setActive(0);
            let mut setup = ProcessSetup {
                processMode: ProcessModes_::kRealtime as int32,
                symbolicSampleSize: SymbolicSampleSizes_::kSample32 as int32,
                maxSamplesPerBlock: block as int32,
                sampleRate: sample_rate as f64,
            };
            core.processor.setupProcessing(&mut setup);
            let rt = &mut *core.rt.get();
            rt.ins = Side::new(&rt.ins.channels(), block);
            rt.outs = Side::new(&rt.outs.channels(), block);
            rt.block = block;
            core.component.setActive(1);
            core.processor.setProcessing(1);
        }
    }
}

impl Drop for Vst3 {
    fn drop(&mut self) {
        self.close_editor();
    }
}
