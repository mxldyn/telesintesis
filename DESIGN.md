# telesintesis — diseño

Suite de máquinas musicales que corren en la terminal. Un host común
(**telecomposer**) arma un setup de máquinas internas y externas, mezcla su audio
y rutea MIDI entre ellas.

| Producto | Qué es | Estado |
|---|---|---|
| **telecomposer** | Host: setup, transporte, mixer, ruteo audio/MIDI, máquinas externas | MVP |
| **teletrack** | Sampler/secuenciador de 8 pistas de audio + 8 MIDI (inspiración: Octatrack) | MVP |
| **teledrumz** | Caja de ritmos de 16 pads, con síntesis y samples (inspiración: Analog Rytm) | MVP |
| **telefemme** | Sintetizador FM de 4 operadores, 16 pistas / 16 voces (inspiración: Digitone II) | primera versión |
| **teletaur** | Sintetizador analógico monofónico de bajos (inspiración: Moog Minitaur) | MVP |

## 1. Decisiones de base

- **Rust, un solo proceso, un solo callback de audio.** Las máquinas son crates
  que implementan el trait `Machine` y se compilan dentro del host. Sin IPC, sin
  latencia entre máquinas, timing con precisión de sample.
- **Cada producto también corre solo:** el binario `teletrack` es telecomposer con
  un setup fijo de una máquina. Un único motor, dos formas de abrirlo.
- **Sin plugins VST/CLAP.** Estándar propio, **teleplug** (`docs/TELEPLUG.md`):
  plugins sin interfaz gráfica que declaran sus parámetros; la UI la pone la
  máquina. Los efectos de fábrica son plugins teleplug comunes.
- **Formato de archivos propio y legible** (TOML), diffeable con git. La
  importación de proyectos reales del OT (`bankNN.work`, `.ot`) es una fase
  posterior.

## 2. Arquitectura

```
┌───────────────────────── TUI (hilo principal, ratatui) ─────────────────────────┐
│ Setup · Mixer · Ruteo MIDI · [foco en una máquina → su propia vista]           │
└──────────┬───────────────────────────────────────────────────▲──────────────────┘
           │ Command (rtrb, lock-free)                         │ Snapshot (triple buffer)
           ▼                                                   │
┌──────────────────────────── Motor (callback de audio, RT) ──────────────────────┐
│ Transporte (tempo, ppq, play/stop, MIDI clock)                                  │
│   │                                                                             │
│   ▼  orden topológico del grafo                                                 │
│ [External in] → [teletrack] → [telefemme] → … → Mixer → [External out / Main]   │
│        MIDI router: eventos con timestamp en frames dentro del bloque           │
└─────────────────────────────────────────────────────────────────────────────────┘
           ▲                                                   │
           │ buffers de samples cargados                       │ buffers viejos a liberar
┌──────────┴──────── Hilo de carga (disco, decodificación) ────▼──────────────────┐
```

### Reglas de tiempo real (no negociables)
- En el callback de audio: **cero allocations, cero locks, cero I/O**.
- UI → motor: `Command` por cola SPSC (`rtrb`).
- Motor → UI: snapshot de estado (playhead, niveles, paso actual) por triple buffer.
- Los samples se cargan en otro hilo y entran al motor como `Arc<SampleBuffer>`;
  lo que el motor deja de usar vuelve por otra cola para liberarse fuera del RT.

### El trait `Machine` (borrador)
```rust
pub trait Machine: Send {
    fn info(&self) -> MachineInfo;              // nombre, puertos de audio y MIDI
    fn prepare(&mut self, sample_rate: f32, max_block: usize);
    fn handle(&mut self, cmd: MachineCommand);  // edición de estado, ya en el hilo RT
    fn process(&mut self, ctx: &mut ProcessContext); // audio in/out, MIDI in/out, transporte
    fn snapshot(&self, out: &mut MachineSnapshot);
}

pub trait MachineUi {                           // vive en el hilo de la UI
    fn render(&self, frame: &mut Frame, area: Rect, snap: &MachineSnapshot);
    fn key(&mut self, key: KeyEvent) -> Vec<MachineCommand>;
}
```
La máquina se divide en dos mitades: el **modelo editable** vive en la UI (fuente
de verdad, se guarda a disco) y la **mitad RT** recibe los cambios como comandos.

### Grafo, mixer y ruteo
- **Nodo** = instancia de máquina o máquina externa. Cada nodo expone N salidas
  estéreo (teletrack: main + 8 salidas de pista) y M entradas.
- **Mixer** del telecomposer: un canal por salida de nodo (volumen, pan, mute,
  solo), bus master. Sends a un bus de efectos: más adelante.
- **MIDI router**: matriz puerto → puerto (con filtro de canal). Los nodos se
  procesan en orden topológico; un evento de A hacia B llega en el mismo bloque
  si A va antes que B. Los ciclos se permiten con un bloque de retardo.
- **Transporte** único en el host. Las máquinas reciben tempo y posición por
  bloque. MIDI clock de entrada (slave) y de salida (master).

### Máquinas externas
Un nodo `External` con:
- entradas de audio = canales de entrada de la interfaz,
- salidas de audio = canales de salida de la interfaz,
- puertos MIDI in/out del sistema (`midir`).

Para el ruteo interno se comporta como cualquier otra máquina. La compensación de
latencia llega más tarde.

## 3. teletrack

- **8 pistas de audio + 8 pistas MIDI.**
- Proyecto → Banco → 16 patterns + 4 parts (el MVP usa 1 banco).
- **Pattern:** 16 pasos (después hasta 64), trigs con p-locks por paso.
- **Part:** máquina, parámetros, FX y scenes por pista.

### Máquina Stex (Static + Flex)
- Sample, slices, pitch, start/length, loop, envolvente AHR, volumen y pan.
- RAM o streaming desde disco según el tamaño, decidido por el motor (no se expone).
- MVP: pitch por remuestreo. Timestretch más adelante (Signalsmith Stretch, MIT).

### Efectos por pista
- Cadena de hasta 4 efectos por pista, cada uno cualquier plugin teleplug; de
  fábrica filtro HP+LP → delay (también hay reverb y bitcrush).
- Cada slot expone los primeros 8 parámetros del plugin como 0..127 (tablas
  precalculadas a unidades reales). Todos admiten p-lock y destino de scene.
- Una instancia por part, pista y slot: cambiar de part no crea nada en el hilo
  de audio. Las instancias reemplazadas vuelven a la UI para liberarse ahí.

### Scenes
16 por part, con crossfader A/B. Cada scene guarda valores destino de cualquier
parámetro. Crossfader desde el teclado y desde MIDI CC (controlador externo).

### Pistas MIDI
Nota, velocity, duración y CCs por paso (con p-lock). Salida a cualquier puerto
del router: una máquina interna o una externa.

## 4. Crates

```
telesintesis/
├── crates/
│   ├── tele-core     # Machine, Command, eventos MIDI, transporte, utilidades RT
│   ├── tele-dsp      # filtro, delay, reverb, voz de sampler, interpolación
│   ├── tele-engine   # grafo, mixer, MIDI router, audio IO (cpal), MIDI IO (midir)
│   └── tele-ui       # widgets compartidos (grilla de pasos, knobs, medidores)
├── machines/
│   └── teletrack
└── apps/
    ├── telecomposer  # binario principal
    └── teletrack     # binario standalone (setup de una máquina)
```

Dependencias: `cpal`, `midir`, `ratatui` + `crossterm`, `rtrb`, `triple_buffer`,
`symphonia`, `serde` + `toml`.

## 5. Plan y estado

| Fase | Entregable | Estado |
|---|---|---|
| **M0** | Workspace, motor con cpal, `Machine` trait, teletrack 1 pista, TUI mínima. | ✅ |
| **M1** | teletrack: 8 pistas, p-locks, patterns, parts, guardar/cargar (TOML compacto). | ✅ |
| **M2** | Efectos: filtro HP+LP (SVF), delay sincronizado, reverb (Freeverb). | ✅ |
| **M3** | Scenes + crossfader + controlador MIDI de entrada. | ✅ |
| **M4** | 8 pistas MIDI, router MIDI, nodo External (MIDI + audio in), MIDI clock, mixer. | ✅ **fin del MVP** |
| **P1** | teleplug: estándar, registro, efectos de fábrica como plugins, slots genéricos en teletrack. | ✅ |
| **P2** | teleplug: runtime WebAssembly, plugin de ejemplo, validador. | ✅ |
| **D1** | teledrumz: 6 modelos de síntesis, secuenciador con acentos y p-locks, choke, MIDI canal 10 (GM); el host maneja varias máquinas. | ✅ |
| **F1** | telefemme: FM de 4 operadores y 8 algoritmos, 16 voces compartidas con robo, filtro, 2 LFOs, FX por voz, condiciones de trig, MIDI canal 11. | ✅ |
| **G1** | tele-gfx: lienzo de píxeles propio de 1200×800 (sin GPU), fuente bitmap 8×16, ventana con escala entera y teclas apretar/soltar. Las pantallas de texto se pintan en el lienzo por un puente (150×50 celdas, sólo las que cambian); `--tui` sigue corriendo en la terminal. | ✅ |
| **G2** | Pantalla principal nativa: lienzo de máquinas con foco (flechas y ratón) + mixer de 16 canales con volumen, pan, mute y medidores reales; el lienzo ocupa toda la ventana a escala entera; textos por tabla de idioma (en, es). Enter abre el detalle (todavía texto), esc vuelve. | ✅ |
| **G3** | Mixer nuevo en el motor: 16 canales con entrada (máquina o externa), salida (principal, otro canal o salidas físicas 3/4…), envíos A/B con destino por canal, hasta 4 efectos teleplug por canal, orden de proceso por dependencias (sin latencia; un ciclo llega 512 frames después). Retornos de fábrica: 15 reverb, 16 delay. Pantalla de detalle del canal. 0,8 % de un núcleo en el peor caso. | ✅ |
| **T1** | teletrack con pantalla gráfica: fichas de las 16 pistas, onda real del sample con el tramo STRT/LEN, perillas por página (teclado, arrastre, rueda), secuenciador STEP (carril + detalle del paso + lista de p-locks) y ALL, sostener un paso para escribir p-locks, patterns de hasta 64 pasos, soltar un .wav sobre la ventana. Las máquinas pueden dibujarse y recibir ratón y archivos (`MachineUi::draw/mouse/drop_file`). | ✅ |
| **T2** | Slices: hasta 64 por sample, con inicio y fin propios; se crean por rejilla (4…64), por golpes (detección con sensibilidad) o a mano (doble clic, arrastrar bordes); parámetro SLIC con p-lock; tira con el sample entero y zoom que sigue al slice elegido. Archivo acompañante `audio.wav.tele` al lado del audio, guardado solo en cada cambio y leído al cargar. | ✅ |
| **T3** | Patterns de hasta 8 páginas × 64 pasos (512), largo y velocidad por pista (1/8…2x) o por pattern, largo maestro automático, reloj de 24 ticks por negra; tira de páginas, seguir, copiar/pegar página, duplicar; pestaña ROLL (slices o notas contra el tiempo, zoom 1/2/4/8 páginas). | ✅ |
| **T4** | Vista PATTERNS: 16 bancos × 16 patterns (hasta 64 bancos), part por pattern (por defecto la 1; 4 parts por banco), nombre, regla de cambio por pattern (fin / próximo compás / próxima negra / ya; desde el paso 1 o conservando la posición) y cadena con repeticiones. | ✅ |
| **T5** | Navegador de samples en la ventana (lugares, pool del proyecto, vista previa) con escucha por la salida CUE del motor (`Machine::render_cue`; par físico y nivel en la barra de arriba). Confirmación antes de pisar pistas cargadas al soltar varios archivos. | ✅ |
| **P1** | Guardar proyecto desde la ventana (botón SAVE / Ctrl-S): ruta editable (un `.toml` o una carpeta) y copia opcional de los samples externos a `samples/` junto al proyecto, con sus acompañantes (`MachineUi::collect_samples`). | ✅ |
| **T6…** | teletrack, lo que sigue: grabar, LFO, arpegiador y escalas, AIFF. | — |
| **B1** | teletaur: 2 osciladores + sub, filtro escalera, envolventes, LFO, glide; secuenciador con acento y slide; MIDI canal 12 mono. | ✅ |
| **B2** | teletaur, de nuevo: 128 patterns con su sonido, hasta 64 pasos con condiciones, retrig y microtiming; hard sync, ruido, filtro de 12 dB, tres glides, prioridad de notas, entrada externa por la patchera; ventana con STEP y ROLL, presets y grabación. | ✅ |
| Después | Ver "Pendientes". | |

### Decisiones tomadas en la implementación
- **MIDI entre máquinas llega con un bloque de retardo** (mismo frame dentro del
  bloque). Más simple que el orden topológico y permite ciclos; el costo son ~5 ms.
- **MIDI externo**: el hilo de audio estampa cada evento con su hora de salida
  (ahora + un buffer) y un hilo dedicado lo envía. Medido: jitter < 0.3 ms.
- **Pool de samples que nunca se achica** durante la sesión: el hilo de audio
  nunca suelta la última referencia de un sample, así nunca libera memoria.
- **Pistas MIDI = pistas 9–16 del mismo modelo** (mismos trigs, locks y scenes):
  las scenes también mueven CCs de las pistas MIDI.
- **Master con soft-clip** (lineal hasta 0.9) y volumen por defecto 80.

### Pendientes
- Hot-plug de puertos MIDI: ya se abren cuando algo los usa, pero un puerto que se
  desenchufa y vuelve no se reabre solo, y no se cierran hasta salir (8 lugares de
  entrada y 8 de salida).
- Elegir dispositivo de audio y par de salidas.
- Navegador de samples en la TUI (hoy: por línea de comandos), slices, timestretch.
- Más de 16 pasos por pattern, más bancos, arpegiador, grabación (pickup).
- Mixer con sends a un bus de efectos.
- Importador de proyectos del OT.
- telefemme: más motores (FM de percusión, wavetable, "swarm" de osciladores), 3er LFO
  y matriz de modulación, acordes y arpegiador, modo teclado y grabación en vivo,
  portamento, envolventes por operador, más pasos, efectos de envío (teleplug).
- Interfaz gráfica: rediseñar cada pantalla con primitivas del lienzo (formas de onda,
  envolventes, perillas) en vez del puente de texto; usar soltar tecla (mantener un paso
  + girar parámetro); ratón; redibujado parcial de la ventana (hoy se copia entera cuando
  algo cambia); probar en Windows y Linux.
- teletaur: sobremuestreo del filtro (hoy sin oversampling; la saturación puede generar
  algo de aliasing en agudos), modo "un disparo" de envolventes.
- teledrumz: slots de efectos teleplug, song, cadena de patterns, salidas separadas.
- teleplug: parámetros más allá de los 6 de la página, presets, plugins
  instrumento (generan audio desde MIDI), cadena de más de dos slots, mostrar
  en la TUI qué instancia quedó en bypass (hoy: aviso al pie), firma o índice
  comunitario de plugins.

## 5b. Interfaz gráfica (en diseño, mockups en `docs/mockups/`)

Decisiones tomadas con los mockups 01–03:

- **Lienzo de máquinas + mixer fijo.** Arriba un lienzo donde se agregan máquinas con un
  recuadro **+**; abajo el mixer. Foco con flechas o ratón; enter entra al detalle, esc vuelve.
  Transporte y tempo siempre visibles arriba.
- **Mixer de 16 canales + principal, fijos** (el usuario no agrega canales). Por canal: volumen,
  pan, envíos A y B, medidor verde/amarillo/rojo, mute. El detalle del canal configura entrada,
  salida, destino de los envíos y cadena de efectos.
- **No hay un tipo "retorno":** cada envío de cada canal tiene su destino (otro canal o una
  salida física); un canal es retorno si recibe envíos. De fábrica todos mandan el envío A al
  15 (reverb) y el B al 16 (delay), y el delay puede mandarse a la reverb.
- **Una máquina entra por su salida estéreo principal**; teletrack además ofrece pistas sueltas.
- **Un color por máquina**, repetido en la etiqueta de su canal; celeste = foco y selección.
- **Multilenguaje:** todos los textos salen de una tabla por idioma con claves (inglés primero;
  después español, francés, alemán, italiano; si falta una clave se usa la inglesa). Los nombres
  de máquinas y las etiquetas cortas de parámetros (FREQ, RESO…) no se traducen. El diseño no
  puede depender del largo de un texto.
- **Resolución:** el lienzo deja de ser fijo en 1200×800. Toma el tamaño de la ventana dividido
  por una escala entera (píxeles nítidos) y el diseño se reacomoda; 1200×800 es el mínimo.
- **Varias ventanas:** cualquier vista (mixer, detalle de máquina o de canal) se puede abrir en
  otra ventana para otro monitor. Cada ventana tiene su lienzo; el motor de audio es uno solo.
- **Cada máquina tiene su propio clock** y por defecto sigue al clock principal de
  telecomposer; se puede soltar durante la reproducción para que use su propio tempo (como
  con máquinas reales), o seguir al clock de un puerto MIDI. Vale para todas, no sólo
  teledj: el motor le da a cada lugar su transporte. Hecho; el menú (botón MIDI) por ahora
  sólo está en teletrack.
- **Falta:** agregar y quitar máquinas en caliente, pistas sueltas de teletrack como entrada,
  mandar un canal a la entrada de audio de una máquina, renombrar canales desde la pantalla,
  varias ventanas, medidores estéreo.
- **teletrack, vista de detalle** (mockups `docs/mockups/teletrack-01…04.html`, en discusión):
  16 pistas siempre a la vista (8 audio + 8 MIDI, sin tecla MIDI) como fichas arriba; onda de la
  pista elegida (baja, con tira del sample entero y zoom); una fila de 8 perillas con páginas;
  secuenciador que alterna entre TRACK (la pista elegida) y ALL (las 16 como carriles).
  - **Slices:** tramo con inicio y fin propios (pueden ser desparejos); se cortan por grilla, por
    golpes o a mano; hasta 64.
  - **Sidecar por sample:** slices y demás atributos del sample se autoguardan en un archivo al
    lado del audio (siempre el último estado). Al cargar un sample, si tiene sidecar se usan sus
    atributos; si no, la interfaz arranca en limpio. Reemplazar el sample de una pista no toca el
    sidecar del anterior.
  - **Cargar:** arrastrar el archivo sobre la onda (pista elegida) o sobre una ficha (esa pista);
    varios archivos llenan pistas seguidas, pidiendo confirmación antes de pisar pistas que ya
    tienen sample. `L` abre un explorador propio con escucha previa.
  - **Secuenciador:** tres pestañas: STEP (un carril + detalle del paso), ROLL (rollo de slices
    o de notas, sobre todo para MIDI) y ALL (las 16 pistas).
  - **Patrones largos:** hasta 8 páginas de 64 pasos (512). Tira de páginas con miniatura; el
    carril muestra una página; copiar/pegar página y duplicar largo.
  - **Escala:** largo y velocidad (1/8, 1/4, 1/2, 3/4, 1x, 3/2, 2x) por pista (de fábrica) o por
    patrón; largo maestro del patrón.
  - **Cambio de patrón:** cuándo (fin del patrón, próximo compás, próximo tiempo, ya) y desde
    dónde arranca el siguiente (paso 1 o conservar la posición); cadenas con repeticiones.
  - **Vista PATTERNS:** 16 bancos × 16 patrones en una grilla, con el que suena, el que está en
    cola y el orden de la cadena.
  - **Escucha previa → salida CUE del mixer** (por hacer en el mixer).
  - **Parts:** de fábrica todos los patterns de un banco usan la PART 1; en la vista PATTERNS se
    elige la part de cada pattern. **Bancos:** 16 de arranque, se pueden agregar más.
  - **Sidecar:** sólo lo que es del sample (slices, inicio/fin, loop, tempo, ganancia); lo de la
    pista queda en el proyecto. La regla de cambio de pattern es por pattern.
  - **Guardar proyecto:** opción de recolectar en la carpeta del proyecto todos los samples usados.
- **teledj** (máquina nueva, por hacer): deck tipo CDJ. Carga temas enteros; pitch/tempo, cue,
  saltos a tempo, loops, sync con el transporte. Un deck por máquina.

## 6. Preguntas abiertas
- Audio multicanal en macOS: ¿alcanza con un único dispositivo (o un aggregate
  device de CoreAudio) para las máquinas externas?
- ¿Las máquinas internas pueden recibir audio de otras (teletrack sampleando la
  salida de telefemme)? El grafo lo permite; falta definir la UX.
- Teclado: mapa de teclas inspirado en el OT (16 pasos en dos filas del teclado).
