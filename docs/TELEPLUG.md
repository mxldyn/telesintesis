# teleplug — estándar de plugins de audio de telesintesis

**Versión del ABI: 1** · Estado: borrador implementado

teleplug es un formato de plugins de efectos de audio **sin interfaz gráfica**:
el plugin describe sus parámetros y la máquina que lo carga (teletrack, por
ejemplo) dibuja la interfaz, los mapea a perillas, p-locks, scenes y CCs.

## 1. Por qué otro estándar

| | VST2/VST3/AU | teleplug |
|---|---|---|
| Interfaz | El plugin trae su propia ventana | **La provee el host** a partir de la descripción de parámetros |
| Parámetros | Normalizados 0..1, el texto lo da el plugin | **Rango, curva y unidad declarados**: el host muestra y convierte; el plugin recibe valores en unidades reales (Hz, ms, pasos) |
| Automatización con precisión de sample | VST3 sí, con colas de eventos que el plugin interpreta | **El host parte el bloque** en el frame del cambio; el plugin sólo ve "parámetros fijos + tramo de audio" |
| Sincronía al tempo | Opcional, cada plugin lo resuelve | **Transporte en cada llamada** y unidad `steps` (semicorcheas) |
| Seguridad | Código nativo: un plugin con bugs tira el host | **WebAssembly en sandbox**: sin acceso a disco, red ni memoria del host |
| Tiempo real | Se pide, no se controla | **Se hace cumplir**: memoria fija tras crear la instancia y presupuesto de CPU por llamada (un plugin colgado se bypassea, el audio sigue) |
| Distribución | Un binario por plataforma, instaladores | **Un `.wasm`** para Mac, Linux y Windows; se copia a una carpeta |
| Estado / presets | Blob opaco | **Sólo valores de parámetros**: TOML legible y diffeable |
| Determinismo | No garantizado | Misma entrada + mismos parámetros = misma salida → tests y render offline confiables |

## 2. Modelo

Un plugin es un procesador **estéreo, en el lugar** (in-place): recibe dos
buffers (izquierdo y derecho), los transforma y devuelve un estado.

```
host                                   plugin
────                                   ──────
descriptor()           ───────────▶    nombre, autor, parámetros
new(sample_rate, max_block)            reserva TODA su memoria acá
set_param(i, valor)  (antes del 1er process: todos)
process(L, R, transporte) ─────────▶   transforma L y R, devuelve Status
set_param(...) / process(...) ...
reset()                                 borra colas (delay, reverb…)
```

### Garantías del host
1. Llama a `set_param` con **todos** los parámetros (valor por defecto o el del proyecto) antes del primer `process`.
2. Nunca llama a `process` con más de `max_block` frames.
3. Un cambio de parámetro rige **desde el primer sample** del siguiente `process`.
   Para cambios con precisión de sample, el host parte el bloque en ese frame.
4. Llama siempre desde el mismo hilo, de a una llamada por vez.
5. Los valores llegan **en unidades reales** y dentro del rango declarado.

### Obligaciones del plugin
1. No reservar memoria, no bloquear, no hacer I/O dentro de `set_param`, `process` ni `reset`.
2. Suavizar internamente los parámetros que lo necesiten (el host no lo hace).
3. Ser determinista: nada de relojes ni números aleatorios sin semilla.
4. Devolver `Status::silent = true` sólo si la salida es silencio **y** seguirá siéndolo mientras la entrada lo sea (sin cola pendiente). El host puede entonces saltear llamadas.

## 3. Descriptor

```json
{
  "id": "tele.delay",
  "name": "Delay",
  "version": "1.0.0",
  "author": "telesintesis",
  "description": "Delay estéreo sincronizado al tempo",
  "params": [
    { "id": "time", "label": "TIME", "name": "Tiempo",
      "kind": { "type": "linear", "min": 0.125, "max": 16 }, "unit": "steps", "default": 3 },
    { "id": "fb", "label": "FB", "name": "Realimentación",
      "kind": { "type": "linear", "min": 0, "max": 98 }, "unit": "percent", "default": 38 },
    { "id": "mode", "label": "MODE", "name": "Modo",
      "kind": { "type": "choice", "options": ["stereo", "pingpong"] }, "unit": "none", "default": 0 }
  ]
}
```

- `id`: único y estable; convención `autor.nombre` (minúsculas, puntos y guiones).
- `label`: hasta 4 caracteres, para pantallas chicas (estilo perilla de hardware).
- `kind`:
  - `linear {min, max}` — interpolación lineal;
  - `exp {min, max}` — exponencial (`min > 0`), para frecuencias y tiempos;
  - `choice {options}` — valor = índice;
  - `toggle` — 0 o 1.
- `unit`: `none`, `hz`, `ms`, `seconds`, `db`, `percent`, `semitones`, `steps`.
- `snaps` (opcional): valores con nombre a los que el control se pega, `[{ "value": 5.3333, "label": "1/3" }, …]`.
  Cuando la perilla cae a menos de medio paso de 7 bits de uno, el parámetro vale exactamente ese valor y el
  host muestra su `label`. El delay los usa para las fracciones musicales (tresillos incluidos).
- `links` (opcional, en el descriptor): parámetros que se mueven juntos mientras un interruptor está puesto,
  `[{ "toggle": "sync", "params": ["time", "timer"] }]`. El host, al mover uno, mueve los demás; al poner el
  interruptor, todos toman el valor del primero. El plugin igual tiene que usar el primero para todos mientras
  el interruptor esté puesto, por si un host no lo hace.
- `graph` (opcional): curva que el host puede dibujar al lado de las perillas, dicha con los `id` de los
  parámetros que la definen. Por ahora hay una: `{ "type": "filter", "hp": "…", "lp": "…", "reso": "…", "slope": "…" }`, la
  respuesta en frecuencia de un pasa-altos y un pasa-bajos de 2 polos en serie (cortes en Hz; el pasa-altos no
  actúa en su mínimo ni el pasa-bajos en su máximo; resonancia de 0 a 100 con `teleplug::damping`; `slope` es una opción, 0 = 12 dB por octava y 1 = 24). Los
  cuatro son opcionales.
  `steps` = semicorcheas al tempo actual (el plugin convierte con `transport.tempo`).
- `default`: en unidades reales.

El orden de `params` es su índice. Los **primeros 8** forman la página principal:
un host puede mostrar sólo esos (teletrack lo hace).

## 4. Transporte

```
sample_rate: f32    tempo: f64 (BPM)    beat: f64 (negras desde el play)    playing: bool
```

## 5. Formato binario (WebAssembly)

Un plugin es un módulo `wasm32` que exporta:

| Export | Firma | Uso |
|---|---|---|
| `memory` | memoria | memoria lineal |
| `tp_abi` | `() -> i32` | versión del ABI (1) |
| `tp_descriptor` | `() -> i32` | puntero al descriptor JSON (UTF-8) |
| `tp_descriptor_len` | `() -> i32` | largo en bytes |
| `tp_new` | `(sample_rate: f32, max_block: i32) -> i32` | crea la instancia; devuelve su puntero (0 = error) |
| `tp_buffer` | `(inst: i32, channel: i32) -> i32` | puntero al buffer `f32[max_block]` del canal 0 o 1 |
| `tp_set_param` | `(inst: i32, index: i32, value: f32)` | |
| `tp_process` | `(inst: i32, frames: i32, tempo: f64, beat: f64, playing: i32) -> i32` | procesa en el lugar; bit 0 del resultado = `silent` |
| `tp_reset` | `(inst: i32)` | |

El host escribe el audio en los buffers de `tp_buffer`, llama a `tp_process` y
lo lee de vuelta. Sin imports: un plugin no puede pedir nada al host.

**Reglas que el host hace cumplir:**
- Después de `tp_new`, la memoria **no puede crecer** (`memory.grow` falla).
- Cada `tp_process` tiene un presupuesto de tiempo; si se excede, la instancia
  queda en bypass y el host lo informa.

El SDK de Rust genera todo esto con `teleplug::export_plugin!(MiPlugin);`.

## 6. Instalación

Los `.wasm` van en `~/.telesintesis/plugins/`. El host los valida al arrancar
(ABI, descriptor, una pasada de proceso) y lista los que no cargan.

## 7. Cómo lo muestra teletrack

- Dos slots por pista (FX1, FX2); `Enter` en la página cicla los plugins.
- La página muestra los primeros **8 parámetros** del descriptor, con su
  `label` y su `format`. Conviene poner primero los que más se tocan.
- teletrack guarda cada parámetro como 0..127 (p-locks y scenes incluidos) y lo
  convierte a unidades reales con el mapeo del descriptor. Un `linear` de
  0.125 a 16 pasos queda en múltiplos exactos de 1/8.
- En el proyecto: `fx2 = "tele.reverb"` y `fx2_mix = 90` (id del parámetro).
  Si falta un plugin, el slot queda vacío y se avisa; el proyecto carga igual.

## 8. Escribir un plugin

El ejemplo completo es `plugins/bitcrush` (70 líneas). En Rust:

```toml
# Cargo.toml
[dependencies]
teleplug = { path = "…/crates/teleplug" }

[lib]
crate-type = ["cdylib", "rlib"]   # cdylib = el .wasm; rlib = tests nativos
```

```rust
use teleplug::{Descriptor, ParamInfo, Plugin, Status, Transport, Unit};

pub struct MiEfecto { /* estado */ }

impl Plugin for MiEfecto {
    fn descriptor() -> Descriptor { /* id, nombre, parámetros */ }
    fn new(sample_rate: f32, max_block: usize) -> Self { /* reservar TODO acá */ }
    fn set_param(&mut self, index: usize, value: f32) { /* value en unidades reales */ }
    fn process(&mut self, l: &mut [f32], r: &mut [f32], t: &Transport) -> Status { … }
}

teleplug::export_plugin!(MiEfecto);
```

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
teleplug check   target/wasm32-unknown-unknown/release/mi_efecto.wasm
teleplug install target/wasm32-unknown-unknown/release/mi_efecto.wasm
```

`teleplug check` hace lo mismo que el host al cargar: instancia, recorre cada
parámetro por todo su rango, procesa ruido y silencio, y falla si hay trap,
NaN, crecimiento de memoria o exceso de tiempo. Muestra el costo por bloque.

Cualquier lenguaje que compile a `wasm32` con esos exports sirve (C, Zig,
AssemblyScript…); el SDK de Rust es sólo la forma más corta.

**Costo del sandbox** (M-series, bloque de 256): ~1,3 µs fijos por llamada
(entrada al sandbox y copia del audio). El bitcrusher tarda 0,33 µs nativo y
1,64 µs en WASM; en un efecto pesado esa diferencia fija se diluye.

## 9. Versionado

- El ABI cambia de número sólo con cambios incompatibles.
- Un plugin conserva su `id` entre versiones; los proyectos guardan los valores
  por `id` de parámetro, así que agregar parámetros al final es compatible.
