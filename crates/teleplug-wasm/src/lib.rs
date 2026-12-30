//! Runtime WebAssembly de teleplug: carga plugins `.wasm` como `Factory` del
//! registro, con las garantías del estándar (ver `docs/TELEPLUG.md`):
//!
//! - **Aislamiento**: cada instancia tiene su propio `Store` y su propia
//!   memoria; un plugin no ve al host ni a otras instancias. Sin imports.
//! - **Memoria sellada**: después de `tp_new` la memoria no puede crecer, así
//!   `tp_process` nunca reserva (un `memory.grow` falla → trap → bypass).
//! - **Presupuesto de CPU**: un hilo vigía avanza una época por milisegundo;
//!   si un `tp_process` pasa de `BUDGET_MS`, wasmtime lo corta.
//! - **Bypass**: si una instancia falla (trap, tiempo, NaN) deja pasar el audio
//!   seco para siempre y suma uno a `Factory::faults`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::Ordering;
use std::time::Duration;
use teleplug::{ABI_VERSION, Descriptor, Factory, Faults, Instance, Registry, Status, Transport};
use wasmtime::{Config, Engine, Instance as WasmInstance, Memory, Module, ResourceLimiter, Store, TypedFunc};

/// Presupuesto por llamada a `tp_process`, en milisegundos (épocas).
pub const BUDGET_MS: u64 = 3;
/// Presupuesto para crear una instancia (fuera del hilo de audio).
const NEW_BUDGET_MS: u64 = 2_000;
/// Memoria máxima de una instancia.
const MAX_MEMORY: usize = 256 << 20;

/// Motor compartido por todos los plugins, con su hilo vigía.
fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let engine = Engine::new(&config).expect("configuración de wasmtime");
        let ticker = engine.clone();
        std::thread::Builder::new()
            .name("teleplug-epoch".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_millis(1));
                    ticker.increment_epoch();
                }
            })
            .expect("hilo vigía de teleplug");
        engine
    })
}

/// Deja crecer la memoria hasta `tp_new` inclusive; después, nunca.
struct Limits {
    sealed: bool,
}

impl ResourceLimiter for Limits {
    fn memory_growing(&mut self, _current: usize, desired: usize, _max: Option<usize>) -> wasmtime::Result<bool> {
        Ok(!self.sealed && desired <= MAX_MEMORY)
    }

    fn table_growing(&mut self, _current: usize, _desired: usize, _max: Option<usize>) -> wasmtime::Result<bool> {
        Ok(!self.sealed)
    }
}

/// Un plugin `.wasm` compilado (se compila una vez; las instancias son baratas).
#[derive(Clone)]
pub struct WasmPlugin {
    module: Module,
    pub descriptor: Descriptor,
}

impl std::fmt::Debug for WasmPlugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WasmPlugin({})", self.descriptor.id)
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

type Store_ = Store<Limits>;

impl WasmPlugin {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let module = Module::from_binary(engine(), bytes).map_err(err)?;
        if let Some(i) = module.imports().next() {
            return Err(format!("el plugin importa {}::{} (no se permiten imports)", i.module(), i.name()));
        }
        // Una instancia descartable sólo para leer el descriptor.
        let (mut store, instance) = Self::instantiate_module(&module)?;
        let call = |store: &mut Store_, name: &str| -> Result<i32, String> {
            let f: TypedFunc<(), i32> = instance.get_typed_func(&mut *store, name).map_err(err)?;
            f.call(store, ()).map_err(err)
        };
        let abi = call(&mut store, "tp_abi")?;
        if abi != ABI_VERSION as i32 {
            return Err(format!("ABI {abi}; este host habla la {ABI_VERSION}"));
        }
        let ptr = call(&mut store, "tp_descriptor")? as u32 as usize;
        let len = call(&mut store, "tp_descriptor_len")? as u32 as usize;
        let memory = memory(&instance, &mut store)?;
        let bytes = memory.data(&store).get(ptr..ptr + len).ok_or("descriptor fuera de la memoria")?;
        let json = std::str::from_utf8(bytes).map_err(|_| "descriptor no es UTF-8")?;
        let descriptor = teleplug::from_json(json)?;
        descriptor.validate()?;
        Ok(Self { module, descriptor })
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(err)?;
        Self::from_bytes(&bytes)
    }

    fn instantiate_module(module: &Module) -> Result<(Store_, WasmInstance), String> {
        let mut store = Store::new(engine(), Limits { sealed: false });
        store.limiter(|l| l);
        store.set_epoch_deadline(NEW_BUDGET_MS);
        let instance = WasmInstance::new(&mut store, module, &[]).map_err(err)?;
        Ok((store, instance))
    }

    /// Crea una instancia lista para el hilo de audio.
    pub fn instantiate(&self, sample_rate: f32, max_block: usize, faults: &Faults) -> Result<WasmFx, String> {
        let (mut store, instance) = Self::instantiate_module(&self.module)?;
        let new: TypedFunc<(f32, i32), i32> = instance.get_typed_func(&mut store, "tp_new").map_err(err)?;
        let buffer: TypedFunc<(i32, i32), i32> = instance.get_typed_func(&mut store, "tp_buffer").map_err(err)?;
        let set_param = instance.get_typed_func(&mut store, "tp_set_param").map_err(err)?;
        let process = instance.get_typed_func(&mut store, "tp_process").map_err(err)?;
        let reset = instance.get_typed_func(&mut store, "tp_reset").map_err(err)?;
        let memory = memory(&instance, &mut store)?;

        let handle = new.call(&mut store, (sample_rate, max_block as i32)).map_err(err)?;
        if handle == 0 {
            return Err("tp_new devolvió 0".into());
        }
        let mut bufs = [0usize; 2];
        for (ch, b) in bufs.iter_mut().enumerate() {
            *b = buffer.call(&mut store, (handle, ch as i32)).map_err(err)? as u32 as usize;
            if *b % 4 != 0 || *b + 4 * max_block > memory.data_size(&store) {
                return Err("buffer de audio fuera de la memoria o desalineado".into());
            }
        }
        store.data_mut().sealed = true;
        Ok(WasmFx {
            store,
            memory,
            handle,
            bufs,
            max_block,
            set_param,
            process,
            reset,
            faults: faults.clone(),
            bypassed: false,
        })
    }

    /// Lo convierte en una entrada del registro.
    pub fn into_factory(self, origin: impl Into<String>) -> Factory {
        let descriptor = self.descriptor.clone();
        Factory::new(descriptor, origin, move |sr, mb, faults| {
            self.instantiate(sr, mb, faults).map(|fx| Box::new(fx) as Box<dyn Instance>)
        })
    }
}

fn memory(instance: &WasmInstance, store: &mut Store_) -> Result<Memory, String> {
    instance.get_memory(store, "memory").ok_or_else(|| "falta el export memory".into())
}

/// Instancia de un plugin WASM. Implementa `teleplug::Instance`, así que el
/// host la usa igual que a un plugin nativo.
pub struct WasmFx {
    store: Store_,
    memory: Memory,
    handle: i32,
    bufs: [usize; 2],
    max_block: usize,
    set_param: TypedFunc<(i32, i32, f32), ()>,
    process: TypedFunc<(i32, i32, f64, f64, i32), i32>,
    reset: TypedFunc<i32, ()>,
    faults: Faults,
    bypassed: bool,
}

impl WasmFx {
    pub fn bypassed(&self) -> bool {
        self.bypassed
    }

    fn fault(&mut self) {
        if !self.bypassed {
            self.bypassed = true;
            self.faults.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Procesa un tramo ≤ max_block. `Err` = trap, tiempo excedido o NaN.
    fn run(&mut self, left: &mut [f32], right: &mut [f32], t: &Transport) -> Result<bool, ()> {
        let n = left.len();
        let mem = self.memory.data_mut(&mut self.store);
        for (buf, src) in self.bufs.iter().zip([&*left, &*right]) {
            for (dst, x) in mem[*buf..*buf + 4 * n].as_chunks_mut::<4>().0.iter_mut().zip(src) {
                *dst = x.to_le_bytes();
            }
        }
        self.store.set_epoch_deadline(BUDGET_MS);
        let args = (self.handle, n as i32, t.tempo, t.beat, t.playing as i32);
        let silent = self.process.call(&mut self.store, args).map_err(|_| ())? & 1 != 0;
        let mem = self.memory.data(&self.store);
        let mut finite = true;
        for (buf, dst) in self.bufs.iter().zip([left, right]) {
            for (x, src) in dst.iter_mut().zip(mem[*buf..*buf + 4 * n].as_chunks::<4>().0) {
                *x = f32::from_le_bytes(*src);
                finite &= x.is_finite();
            }
        }
        if finite { Ok(silent) } else { Err(()) }
    }
}

impl Instance for WasmFx {
    fn set_param(&mut self, index: usize, value: f32) {
        if self.bypassed {
            return;
        }
        self.store.set_epoch_deadline(BUDGET_MS);
        if self.set_param.call(&mut self.store, (self.handle, index as i32, value)).is_err() {
            self.fault();
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], t: &Transport) -> Status {
        if self.bypassed {
            return Status { silent: false };
        }
        // El host promete bloques ≤ max_block, pero por las dudas se parte.
        let mut silent = true;
        let mut from = 0;
        while from < left.len() {
            let to = (from + self.max_block).min(left.len());
            match self.run(&mut left[from..to], &mut right[from..to], t) {
                Ok(s) => silent &= s,
                Err(()) => {
                    // El tramo pudo quedar a medio escribir con basura: silencio.
                    left[from..to].fill(0.0);
                    right[from..to].fill(0.0);
                    self.fault();
                    return Status { silent: false };
                }
            }
            from = to;
        }
        Status { silent }
    }

    fn reset(&mut self) {
        if self.bypassed {
            return;
        }
        self.store.set_epoch_deadline(BUDGET_MS);
        if self.reset.call(&mut self.store, self.handle).is_err() {
            self.fault();
        }
    }
}

/// Carpeta de plugins del usuario: `~/.telesintesis/plugins`.
pub fn user_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".telesintesis").join("plugins"))
}

/// Carga los `.wasm` de `dir` en el registro (probándolos antes con `check`).
/// Devuelve los que no cargaron y por qué.
pub fn load_dir(dir: &Path, reg: &mut Registry) -> Vec<(PathBuf, String)> {
    let mut failed = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return failed };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "wasm"))
        .collect();
    paths.sort();
    for path in paths {
        let result = WasmPlugin::from_file(&path)
            .and_then(|p| check(&p).map(|_| p))
            .and_then(|p| reg.add(p.into_factory(path.display().to_string())).map(|_| ()));
        if let Err(e) = result {
            failed.push((path, e));
        }
    }
    failed
}

/// Resultado de la prueba de un plugin.
#[derive(Debug)]
pub struct Report {
    /// Microsegundos por bloque de `CHECK_BLOCK` frames.
    pub worst_us: f64,
    pub mean_us: f64,
}

pub const CHECK_BLOCK: usize = 256;

/// Prueba un plugin como lo hace el host al cargarlo: lo instancia, mueve
/// cada parámetro por todo su rango y procesa ruido y silencio. Falla si
/// hace trap, se pasa del tiempo, crece la memoria o devuelve NaN.
pub fn check(p: &WasmPlugin) -> Result<Report, String> {
    let faults = Faults::default();
    let mut fx = p.instantiate(48_000.0, CHECK_BLOCK, &faults)?;
    let t = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1 << 23) as f32 - 1.0
    };
    let steps = [0.0, 0.25, 0.5, 0.75, 1.0];
    let mut times = Vec::new();
    for round in 0..steps.len() * 8 {
        for (i, info) in p.descriptor.params.iter().enumerate() {
            fx.set_param(i, info.to_plain(steps[(round + i) % steps.len()]));
        }
        let quiet = round % 4 == 3;
        let (mut l, mut r): (Vec<f32>, Vec<f32>) = (0..CHECK_BLOCK)
            .map(|_| if quiet { (0.0, 0.0) } else { (noise() * 0.5, noise() * 0.5) })
            .unzip();
        let start = std::time::Instant::now();
        fx.process(&mut l, &mut r, &t);
        times.push(start.elapsed().as_secs_f64() * 1e6);
        if fx.bypassed() {
            return Err(format!("falló procesando (ronda {round}): trap, tiempo excedido o NaN"));
        }
    }
    fx.reset();
    if fx.bypassed() {
        return Err("falló en tp_reset".into());
    }
    // La primera pasada incluye el calentamiento: se descarta.
    let rest = &times[1..];
    Ok(Report {
        worst_us: rest.iter().cloned().fold(0.0, f64::max),
        mean_us: rest.iter().sum::<f64>() / rest.len() as f64,
    })
}
