//! Host de VST 2: la interfaz binaria (una estructura `AEffect` con punteros
//! a funciones y un «dispatcher» de códigos de operación) escrita a mano,
//! sin el SDK.

use crate::bundle::Bundle;
use crate::editor::EditorWindow;
use crate::{Backend, Format, Param, PluginInfo};
use std::cell::{Cell, UnsafeCell};
use std::ffi::{CStr, c_char, c_void};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use teleplug::{Instance, Status, Transport};

type HostCallback = extern "C" fn(*mut AEffect, i32, i32, isize, *mut c_void, f32) -> isize;
type Main = extern "C" fn(HostCallback) -> *mut AEffect;

#[repr(C)]
struct AEffect {
    magic: i32,
    dispatcher: extern "C" fn(*mut AEffect, i32, i32, isize, *mut c_void, f32) -> isize,
    process: *const c_void,
    set_parameter: extern "C" fn(*mut AEffect, i32, f32),
    get_parameter: extern "C" fn(*mut AEffect, i32) -> f32,
    num_programs: i32,
    num_params: i32,
    num_inputs: i32,
    num_outputs: i32,
    flags: i32,
    resvd1: isize,
    /// Del host: acá va el puntero a [`HostData`].
    resvd2: isize,
    initial_delay: i32,
    real_qualities: i32,
    off_qualities: i32,
    io_ratio: f32,
    object: *mut c_void,
    user: *mut c_void,
    unique_id: i32,
    version: i32,
    process_replacing: Option<extern "C" fn(*mut AEffect, *const *const f32, *mut *mut f32, i32)>,
    process_double: *const c_void,
    future: [u8; 56],
}

#[repr(C)]
#[derive(Default)]
struct VstTimeInfo {
    sample_pos: f64,
    sample_rate: f64,
    nanoseconds: f64,
    ppq_pos: f64,
    tempo: f64,
    bar_start: f64,
    cycle_start: f64,
    cycle_end: f64,
    sig_num: i32,
    sig_den: i32,
    smpte_offset: i32,
    smpte_rate: i32,
    to_next_clock: i32,
    flags: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct ERect {
    top: i16,
    left: i16,
    bottom: i16,
    right: i16,
}

const MAGIC: i32 = 0x5673_7450; // 'VstP'

mod op {
    pub const OPEN: i32 = 0;
    pub const CLOSE: i32 = 1;
    pub const PARAM_LABEL: i32 = 6;
    pub const PARAM_DISPLAY: i32 = 7;
    pub const PARAM_NAME: i32 = 8;
    pub const SET_RATE: i32 = 10;
    pub const SET_BLOCK: i32 = 11;
    pub const MAINS: i32 = 12;
    pub const EDIT_RECT: i32 = 13;
    pub const EDIT_OPEN: i32 = 14;
    pub const EDIT_CLOSE: i32 = 15;
    pub const EDIT_IDLE: i32 = 19;
    pub const GET_CHUNK: i32 = 23;
    pub const PROCESS_EVENTS: i32 = 25;
    pub const SET_CHUNK: i32 = 24;
    pub const CATEGORY: i32 = 35;
    pub const EFFECT_NAME: i32 = 45;
    pub const VENDOR: i32 = 47;
    pub const PRODUCT: i32 = 48;
    pub const BEGIN_SET_PROGRAM: i32 = 67;
    pub const END_SET_PROGRAM: i32 = 68;
    pub const SHELL_NEXT: i32 = 70;
    pub const START_PROCESS: i32 = 71;
    pub const STOP_PROCESS: i32 = 72;
}

mod master {
    pub const AUTOMATE: i32 = 0;
    pub const VERSION: i32 = 1;
    pub const CURRENT_ID: i32 = 2;
    pub const GET_TIME: i32 = 7;
    pub const SIZE_WINDOW: i32 = 15;
    pub const SAMPLE_RATE: i32 = 16;
    pub const BLOCK_SIZE: i32 = 17;
    pub const PROCESS_LEVEL: i32 = 23;
    pub const VENDOR: i32 = 32;
    pub const PRODUCT: i32 = 33;
    pub const VENDOR_VERSION: i32 = 34;
    pub const CAN_DO: i32 = 37;
    pub const LANGUAGE: i32 = 38;
}

const HAS_EDITOR: i32 = 1;
const CAN_REPLACING: i32 = 1 << 4;
const PROGRAM_CHUNKS: i32 = 1 << 5;
const IS_SYNTH: i32 = 1 << 8;
const CATEG_SYNTH: isize = 2;
const CATEG_SHELL: isize = 10;

thread_local! {
    /// Mientras se crea un plugin de un «shell» (un bundle con muchos
    /// adentro, como el de Waves), cuál de todos se pide.
    static SHELL_ID: Cell<i32> = const { Cell::new(0) };
}

/// Lo que el plugin le pregunta al host, por plugin.
struct HostData {
    tempo: AtomicU64,
    beat: AtomicU64,
    playing: AtomicBool,
    rate: AtomicU64,
    block: AtomicU64,
    /// Cuadros procesados desde que se cargó.
    pos: AtomicU64,
    time: UnsafeCell<VstTimeInfo>,
    edits: Mutex<Vec<(usize, f32)>>,
    /// Tamaño de ventana pedido: ancho << 32 | alto (0 = nada).
    resize: AtomicU64,
}

fn f(bits: &AtomicU64) -> f64 {
    f64::from_bits(bits.load(Ordering::Relaxed))
}

fn copy_text(ptr: *mut c_void, text: &str) {
    if ptr.is_null() {
        return;
    }
    // SAFETY: el plugin da un búfer de al menos 64 bytes para estos textos.
    unsafe {
        let dst = ptr as *mut u8;
        std::ptr::copy_nonoverlapping(text.as_ptr(), dst, text.len().min(63));
        *dst.add(text.len().min(63)) = 0;
    }
}

extern "C" fn host_callback(effect: *mut AEffect, opcode: i32, index: i32, value: isize, ptr: *mut c_void, opt: f32) -> isize {
    // SAFETY: `resvd2` es nuestro: 0 o un `HostData` que vive mientras viva el plugin.
    let host = unsafe { effect.as_ref().filter(|e| e.resvd2 != 0).map(|e| &*(e.resvd2 as *const HostData)) };
    match opcode {
        master::VERSION => 2400,
        master::CURRENT_ID => SHELL_ID.get() as isize,
        master::AUTOMATE => {
            // Sin esperar: puede llamarse desde el hilo de audio.
            if let Some(mut edits) = host.and_then(|h| h.edits.try_lock().ok())
                && edits.len() < 4096
            {
                edits.push((index.max(0) as usize, opt));
            }
            0
        }
        master::GET_TIME => {
            let Some(h) = host else { return 0 };
            // SAFETY: lo escribe quien pregunta; el plugin lo lee enseguida.
            let t = unsafe { &mut *h.time.get() };
            let beat = f(&h.beat);
            let playing = h.playing.load(Ordering::Relaxed);
            *t = VstTimeInfo {
                sample_pos: h.pos.load(Ordering::Relaxed) as f64,
                sample_rate: f(&h.rate),
                ppq_pos: beat,
                tempo: f(&h.tempo),
                bar_start: (beat / 4.0).floor() * 4.0,
                sig_num: 4,
                sig_den: 4,
                // tocando · ppq · tempo · compás · cifra de compás
                flags: (playing as i32) << 1 | 1 << 9 | 1 << 10 | 1 << 11 | 1 << 13,
                ..VstTimeInfo::default()
            };
            t as *mut VstTimeInfo as isize
        }
        master::SIZE_WINDOW => {
            if let Some(h) = host {
                h.resize.store((index.max(1) as u64) << 32 | value.max(1) as u64, Ordering::Relaxed);
            }
            1
        }
        master::SAMPLE_RATE => host.map_or(44_100, |h| f(&h.rate) as isize),
        master::BLOCK_SIZE => host.map_or(512, |h| h.block.load(Ordering::Relaxed) as isize),
        master::PROCESS_LEVEL => 0,
        master::VENDOR => {
            copy_text(ptr, "telesintesis");
            1
        }
        master::PRODUCT => {
            copy_text(ptr, "telecomposer");
            1
        }
        master::VENDOR_VERSION => 1000,
        master::CAN_DO => {
            if ptr.is_null() {
                return 0;
            }
            // SAFETY: el plugin pasa una cadena C.
            let what = unsafe { CStr::from_ptr(ptr as *const c_char) }.to_string_lossy();
            matches!(&*what, "sendVstEvents" | "sendVstMidiEvent" | "sendVstTimeInfo" | "sizeWindow" | "supplyIdle" | "supportShell" | "shellCategory") as isize
        }
        master::LANGUAGE => 1,
        _ => 0,
    }
}

/// Crea el `AEffect` del plugin `uid` del bundle (sin abrirlo).
fn create(path: &Path, uid: i32) -> Result<*mut AEffect, String> {
    let bundle = Bundle::load(path)?;
    let main = bundle.symbol("VSTPluginMain").or_else(|| bundle.symbol("main_macho")).ok_or("no es un VST 2 (sin VSTPluginMain)")?;
    // SAFETY: es la entrada que define el estándar, con esa firma.
    let main: Main = unsafe { std::mem::transmute(main) };
    SHELL_ID.set(uid);
    let effect = main(host_callback);
    SHELL_ID.set(0);
    // SAFETY: si no es nulo, el plugin devolvió su AEffect.
    if effect.is_null() || unsafe { (*effect).magic } != MAGIC {
        return Err("el plugin no se creó".into());
    }
    Ok(effect)
}

fn dispatch(effect: *mut AEffect, opcode: i32, index: i32, value: isize, ptr: *mut c_void, opt: f32) -> isize {
    // SAFETY: `effect` es un AEffect vivo.
    unsafe { ((*effect).dispatcher)(effect, opcode, index, value, ptr, opt) }
}

/// Un texto que el plugin escribe en un búfer.
fn ask_text(effect: *mut AEffect, opcode: i32, index: i32) -> String {
    let mut buf = [0u8; 512];
    dispatch(effect, opcode, index, 0, buf.as_mut_ptr() as *mut c_void, 0.0);
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len() - 1);
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

pub fn scan(path: &Path) -> Result<Vec<PluginInfo>, String> {
    let effect = create(path, 0)?;
    dispatch(effect, op::OPEN, 0, 0, std::ptr::null_mut(), 0.0);
    let stem = path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let vendor = ask_text(effect, op::VENDOR, 0);
    let category = dispatch(effect, op::CATEGORY, 0, 0, std::ptr::null_mut(), 0.0);
    let info = |uid: i32, name: String, instrument: bool| PluginInfo { format: Format::Vst2, path: path.to_path_buf(), uid: uid.to_string(), name, vendor: vendor.clone(), instrument };
    if category == CATEG_SHELL {
        // Un bundle con muchos plugins: los nombra de a uno.
        let mut found = Vec::new();
        loop {
            let mut buf = [0u8; 256];
            let id = dispatch(effect, op::SHELL_NEXT, 0, 0, buf.as_mut_ptr() as *mut c_void, 0.0) as i32;
            if id == 0 || found.len() > 4096 {
                break;
            }
            let end = buf.iter().position(|&b| b == 0).unwrap_or(0);
            let name = String::from_utf8_lossy(&buf[..end]).trim().to_string();
            if !name.is_empty() {
                found.push(info(id, name, false));
            }
        }
        return Ok(found);
    }
    // SAFETY: AEffect vivo.
    let (uid, flags) = unsafe { ((*effect).unique_id, (*effect).flags) };
    let mut name = ask_text(effect, op::EFFECT_NAME, 0);
    if name.is_empty() {
        name = ask_text(effect, op::PRODUCT, 0);
    }
    if name.is_empty() {
        name = stem;
    }
    Ok(vec![info(uid, name, flags & IS_SYNTH != 0 || category == CATEG_SYNTH)])
}

/// Búferes del hilo de audio.
/// Cuántos mensajes MIDI entran en un bloque.
const MIDI_ROOM: usize = 256;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VstMidiEvent {
    kind: i32,
    byte_size: i32,
    delta_frames: i32,
    flags: i32,
    note_length: i32,
    note_offset: i32,
    midi_data: [u8; 4],
    detune: i8,
    note_off_velocity: i8,
    reserved: [i8; 2],
}

#[repr(C)]
struct VstEvents {
    num_events: i32,
    reserved: isize,
    events: [*mut VstMidiEvent; MIDI_ROOM],
}

/// Un mensaje con la nota corrida `cents`. El evento de VST 2 no lleva más que
/// ±64 centésimos: lo que pasa de medio semitono va en el número de la nota.
fn retune(shifts: &mut [[i8; 128]; 16], cents: f32, bytes: [u8; 3]) -> ([u8; 3], i8) {
    let [status, note, value] = bytes;
    let Some(shift) = shifts[status as usize & 15].get_mut(note as usize) else { return (bytes, 0) };
    let moved = |shift: i8| (note as i32 + shift as i32).clamp(0, 127) as u8;
    match status & 0xF0 {
        0x90 if value > 0 => {
            let semis = (cents / 100.0).round();
            *shift = semis as i8;
            ([status, moved(*shift), value], (cents - semis * 100.0).round() as i8)
        }
        0x80 | 0x90 => ([status, moved(std::mem::take(shift)), value], 0),
        0xA0 => ([status, moved(*shift), value], 0),
        _ => (bytes, 0),
    }
}

struct Rt {
    /// MIDI por mandar en el próximo bloque: (cuadro, mensaje).
    midi: Vec<(u32, [u8; 3])>,
    /// Lo que se corre cada nota que empieza, en centésimos de semitono.
    cents: f32,
    /// Las notas que se mandaron corridas de semitono, por canal: se sueltan
    /// con el mismo número.
    shifts: Box<[[i8; 128]; 16]>,
    midi_store: Box<[VstMidiEvent; MIDI_ROOM]>,
    midi_list: Box<VstEvents>,
    ins: Vec<Vec<f32>>,
    outs: Vec<Vec<f32>>,
    in_ptrs: Vec<*const f32>,
    out_ptrs: Vec<*mut f32>,
    block: usize,
}

impl Rt {
    fn new(ins: usize, outs: usize, block: usize) -> Self {
        let ins: Vec<Vec<f32>> = (0..ins).map(|_| vec![0.0; block]).collect();
        let mut outs: Vec<Vec<f32>> = (0..outs).map(|_| vec![0.0; block]).collect();
        let in_ptrs = ins.iter().map(|b| b.as_ptr()).collect();
        let out_ptrs = outs.iter_mut().map(|b| b.as_mut_ptr()).collect();
        let mut midi_store = Box::new([VstMidiEvent::default(); MIDI_ROOM]);
        let base = midi_store.as_mut_ptr();
        // SAFETY: punteros a lugares de `midi_store`, que no se mueve (está en un Box).
        let midi_list = Box::new(VstEvents { num_events: 0, reserved: 0, events: std::array::from_fn(|i| unsafe { base.add(i) }) });
        Self { midi: Vec::with_capacity(MIDI_ROOM), cents: 0.0, shifts: Box::new([[0; 128]; 16]), midi_store, midi_list, ins, outs, in_ptrs, out_ptrs, block }
    }
}

/// El plugin, compartido entre la interfaz y el hilo de audio.
struct Core {
    effect: *mut AEffect,
    host: Box<HostData>,
    /// Sólo del hilo de audio (o de la interfaz con el plugin fuera de él).
    rt: UnsafeCell<Rt>,
}

// SAFETY: las llamadas a un VST 2 desde dos hilos (parámetros y estado desde
// la interfaz, proceso desde el audio) son las que el estándar prevé; `rt`
// sólo lo toca el hilo de audio.
unsafe impl Send for Core {}
unsafe impl Sync for Core {}

impl Core {
    fn call(&self, opcode: i32, index: i32, value: isize, ptr: *mut c_void, opt: f32) -> isize {
        dispatch(self.effect, opcode, index, value, ptr, opt)
    }

    fn flags(&self) -> i32 {
        // SAFETY: AEffect vivo.
        unsafe { (*self.effect).flags }
    }

    fn num_params(&self) -> usize {
        // SAFETY: ídem.
        unsafe { (*self.effect).num_params }.max(0) as usize
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        self.call(op::STOP_PROCESS, 0, 0, std::ptr::null_mut(), 0.0);
        self.call(op::MAINS, 0, 0, std::ptr::null_mut(), 0.0);
        self.call(op::CLOSE, 0, 0, std::ptr::null_mut(), 0.0);
    }
}

struct Proxy(Arc<Core>);

impl Instance for Proxy {
    fn set_param(&mut self, index: usize, value: f32) {
        let core = &self.0;
        if index < core.num_params() {
            // SAFETY: AEffect vivo; índice dentro de rango.
            unsafe { ((*core.effect).set_parameter)(core.effect, index as i32, value.clamp(0.0, 1.0)) };
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], t: &Transport) -> Status {
        let core = &self.0;
        // SAFETY: sólo el hilo de audio toca `rt`.
        let rt = unsafe { &mut *core.rt.get() };
        // SAFETY: AEffect vivo.
        let Some(run) = (unsafe { (*core.effect).process_replacing }) else { return Status::default() };
        let host = &core.host;
        host.tempo.store(t.tempo.to_bits(), Ordering::Relaxed);
        host.playing.store(t.playing, Ordering::Relaxed);
        let (mut done, total) = (0, left.len());
        while done < total {
            let n = (left.len() - done).min(rt.block);
            let (l, r) = (&mut left[done..done + n], &mut right[done..done + n]);
            host.beat.store((t.beat + done as f64 / t.sample_rate.max(1.0) as f64 * t.tempo / 60.0).to_bits(), Ordering::Relaxed);
            match rt.ins.len() {
                0 => {}
                1 => rt.ins[0][..n].iter_mut().zip(l.iter().zip(r.iter())).for_each(|(o, (a, b))| *o = (a + b) * 0.5),
                _ => {
                    rt.ins[0][..n].copy_from_slice(l);
                    rt.ins[1][..n].copy_from_slice(r);
                }
            }
            // El MIDI que cae en este tramo, con su lugar dentro de él.
            let mut count = 0;
            for &(frame, bytes) in rt.midi.iter() {
                let at = (frame as usize).min(total - 1);
                if at < done || at >= done + n {
                    continue;
                }
                let (bytes, detune) = retune(&mut rt.shifts, rt.cents, bytes);
                rt.midi_store[count] = VstMidiEvent { kind: 1, byte_size: std::mem::size_of::<VstMidiEvent>() as i32, delta_frames: (at - done) as i32, flags: 1, midi_data: [bytes[0], bytes[1], bytes[2], 0], detune, ..VstMidiEvent::default() };
                count += 1;
            }
            if count > 0 {
                rt.midi_list.num_events = count as i32;
                core.call(op::PROCESS_EVENTS, 0, 0, &mut *rt.midi_list as *mut VstEvents as *mut c_void, 0.0);
            }
            run(core.effect, rt.in_ptrs.as_ptr(), rt.out_ptrs.as_mut_ptr(), n as i32);
            match rt.outs.len() {
                0 => {}
                1 => {
                    l.copy_from_slice(&rt.outs[0][..n]);
                    r.copy_from_slice(&rt.outs[0][..n]);
                }
                _ => {
                    l.copy_from_slice(&rt.outs[0][..n]);
                    r.copy_from_slice(&rt.outs[1][..n]);
                }
            }
            for s in l.iter_mut().chain(r.iter_mut()) {
                if !s.is_finite() {
                    *s = 0.0;
                }
            }
            host.pos.fetch_add(n as u64, Ordering::Relaxed);
            done += n;
        }
        rt.midi.clear();
        Status::default()
    }

    fn reset(&mut self) {}
}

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

pub struct Vst2 {
    core: Arc<Core>,
    params: Vec<Param>,
    window: Option<EditorWindow>,
}

pub fn load(info: &PluginInfo, sample_rate: f32, max_block: usize) -> Result<Vst2, String> {
    let uid: i32 = info.uid.parse().map_err(|_| "id inválido")?;
    let effect = create(&info.path, uid)?;
    let host = Box::new(HostData {
        tempo: AtomicU64::new(120f64.to_bits()),
        beat: AtomicU64::new(0),
        playing: AtomicBool::new(false),
        rate: AtomicU64::new((sample_rate as f64).to_bits()),
        block: AtomicU64::new(max_block as u64),
        pos: AtomicU64::new(0),
        time: UnsafeCell::new(VstTimeInfo::default()),
        edits: Mutex::new(Vec::new()),
        resize: AtomicU64::new(0),
    });
    // SAFETY: AEffect recién creado; `host` vive en el `Core` tanto como él.
    let (ins, outs) = unsafe {
        (*effect).resvd2 = &*host as *const HostData as isize;
        ((*effect).num_inputs.clamp(0, 64) as usize, (*effect).num_outputs.clamp(0, 64) as usize)
    };
    let core = Arc::new(Core { effect, host, rt: UnsafeCell::new(Rt::new(ins, outs, max_block.max(1))) });
    core.call(op::OPEN, 0, 0, std::ptr::null_mut(), 0.0);
    if core.flags() & CAN_REPLACING == 0 {
        return Err("demasiado viejo (sin processReplacing)".into());
    }
    core.call(op::SET_RATE, 0, 0, std::ptr::null_mut(), sample_rate);
    core.call(op::SET_BLOCK, 0, max_block as isize, std::ptr::null_mut(), 0.0);
    core.call(op::MAINS, 0, 1, std::ptr::null_mut(), 0.0);
    core.call(op::START_PROCESS, 0, 0, std::ptr::null_mut(), 0.0);
    let params = (0..core.num_params())
        .map(|i| {
            let name = ask_text(core.effect, op::PARAM_NAME, i as i32);
            Param { name: if name.is_empty() { format!("param {}", i + 1) } else { name }, usable: true }
        })
        .collect();
    Ok(Vst2 { core, params, window: None })
}

impl Backend for Vst2 {
    fn params(&self) -> &[Param] {
        &self.params
    }

    fn get(&self, index: usize) -> f32 {
        if index >= self.params.len() {
            return 0.0;
        }
        // SAFETY: AEffect vivo; índice dentro de rango.
        unsafe { ((*self.core.effect).get_parameter)(self.core.effect, index as i32) }
    }

    fn set(&mut self, index: usize, value: f32) {
        if index < self.params.len() {
            // SAFETY: ídem.
            unsafe { ((*self.core.effect).set_parameter)(self.core.effect, index as i32, value) };
        }
    }

    fn text(&self, index: usize) -> String {
        if index >= self.params.len() {
            return String::new();
        }
        let shown = ask_text(self.core.effect, op::PARAM_DISPLAY, index as i32);
        let unit = ask_text(self.core.effect, op::PARAM_LABEL, index as i32);
        if unit.is_empty() { shown } else { format!("{shown} {unit}") }
    }

    fn state(&self) -> Vec<u8> {
        if self.core.flags() & PROGRAM_CHUNKS != 0 {
            let mut data: *mut u8 = std::ptr::null_mut();
            let len = self.core.call(op::GET_CHUNK, 0, 0, &mut data as *mut *mut u8 as *mut c_void, 0.0);
            if !data.is_null() && len > 0 {
                let mut out = vec![b'C'];
                // SAFETY: el plugin devolvió `len` bytes suyos, válidos hasta la próxima llamada.
                out.extend_from_slice(unsafe { std::slice::from_raw_parts(data, len as usize) });
                return out;
            }
        }
        let mut out = vec![b'P'];
        for i in 0..self.params.len() {
            out.extend_from_slice(&self.get(i).to_le_bytes());
        }
        out
    }

    fn set_state(&mut self, state: &[u8]) -> Result<(), String> {
        let null = std::ptr::null_mut();
        match state.split_first() {
            Some((b'C', chunk)) if self.core.flags() & PROGRAM_CHUNKS != 0 => {
                self.core.call(op::BEGIN_SET_PROGRAM, 0, 0, null, 0.0);
                self.core.call(op::SET_CHUNK, 0, chunk.len() as isize, chunk.as_ptr() as *mut c_void, 0.0);
                self.core.call(op::END_SET_PROGRAM, 0, 0, null, 0.0);
                Ok(())
            }
            Some((b'P', values)) => {
                for (i, v) in values.as_chunks::<4>().0.iter().enumerate() {
                    self.set(i, f32::from_le_bytes(*v));
                }
                Ok(())
            }
            _ => Err("el estado no es de este plugin".into()),
        }
    }

    fn take_edits(&mut self) -> Vec<(usize, f32)> {
        self.core.host.edits.lock().map(|mut e| std::mem::take(&mut *e)).unwrap_or_default()
    }

    fn has_editor(&self) -> bool {
        self.core.flags() & HAS_EDITOR != 0
    }

    fn open_editor(&mut self, title: &str) -> Result<(), String> {
        if let Some(w) = &self.window {
            w.show();
            return Ok(());
        }
        if !self.has_editor() {
            return Err("el plugin no tiene ventana".into());
        }
        let size = |core: &Core| {
            let mut rect: *mut ERect = std::ptr::null_mut();
            core.call(op::EDIT_RECT, 0, 0, &mut rect as *mut *mut ERect as *mut c_void, 0.0);
            // SAFETY: si no es nulo, apunta a un ERect del plugin.
            unsafe { rect.as_ref() }.map(|r| ((r.right - r.left) as i32, (r.bottom - r.top) as i32)).filter(|&(w, h)| w > 0 && h > 0)
        };
        let (w, h) = size(&self.core).unwrap_or((640, 400));
        let window = EditorWindow::new(title, w, h, false);
        self.core.host.resize.store(0, Ordering::Relaxed);
        self.core.call(op::EDIT_OPEN, 0, 0, window.view(), 0.0);
        // Hay plugins que recién saben su tamaño con la ventana abierta.
        if let Some((w, h)) = size(&self.core) {
            window.resize(w, h);
        }
        window.show();
        self.window = Some(window);
        Ok(())
    }

    fn close_editor(&mut self) {
        if let Some(window) = self.window.take() {
            self.core.call(op::EDIT_CLOSE, 0, 0, std::ptr::null_mut(), 0.0);
            drop(window);
        }
    }

    fn editor_open(&self) -> bool {
        self.window.is_some()
    }

    fn idle(&mut self) {
        let Some(window) = &self.window else { return };
        if !window.visible() {
            return self.close_editor();
        }
        let wanted = self.core.host.resize.swap(0, Ordering::Relaxed);
        if wanted != 0 {
            window.resize((wanted >> 32) as i32, (wanted & 0xffff_ffff) as i32);
        }
        self.core.call(op::EDIT_IDLE, 0, 0, std::ptr::null_mut(), 0.0);
    }

    fn instance(&self) -> Box<dyn Instance> {
        Box::new(Proxy(self.core.clone()))
    }

    fn synth(&self) -> Box<dyn crate::Synth> {
        Box::new(Proxy(self.core.clone()))
    }

    fn reconfigure(&mut self, sample_rate: f32, max_block: usize) {
        let null = std::ptr::null_mut();
        let core = &self.core;
        core.call(op::STOP_PROCESS, 0, 0, null, 0.0);
        core.call(op::MAINS, 0, 0, null, 0.0);
        core.host.rate.store((sample_rate as f64).to_bits(), Ordering::Relaxed);
        core.host.block.store(max_block as u64, Ordering::Relaxed);
        // SAFETY: quien llama garantiza que el plugin no está en el hilo de audio.
        unsafe {
            let rt = &mut *core.rt.get();
            *rt = Rt::new(rt.ins.len(), rt.outs.len(), max_block.max(1));
        }
        core.call(op::SET_RATE, 0, 0, null, sample_rate);
        core.call(op::SET_BLOCK, 0, max_block as isize, null, 0.0);
        core.call(op::MAINS, 0, 1, null, 0.0);
        core.call(op::START_PROCESS, 0, 0, null, 0.0);
    }
}

impl Drop for Vst2 {
    fn drop(&mut self) {
        self.close_editor();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retuned_note_is_let_go_with_the_number_it_was_sent_with() {
        let mut shifts = [[0; 128]; 16];
        assert_eq!(retune(&mut shifts, -32.0, [0x90, 69, 100]), ([0x90, 69, 100], -32));
        // 415 Hz: casi un semitono entero para abajo.
        assert_eq!(retune(&mut shifts, -101.0, [0x91, 69, 100]), ([0x91, 68, 100], -1));
        assert_eq!(retune(&mut shifts, 0.0, [0x81, 69, 0]), ([0x81, 68, 0], 0));
        assert_eq!(retune(&mut shifts, 0.0, [0x80, 69, 0]), ([0x80, 69, 0], 0));
        // Lo que no es una nota pasa como vino.
        assert_eq!(retune(&mut shifts, -101.0, [0xB0, 69, 100]), ([0xB0, 69, 100], 0));
    }
}
