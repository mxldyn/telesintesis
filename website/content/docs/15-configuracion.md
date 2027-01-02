---
title: Configuración
summary: La hoja de configuración: interfaz de audio, frecuencia, buffer, escucha, metrónomo, MIDI clock, plugins y la afinación del proyecto, más qué mirar cuando el audio se corta.
group: Ajustes
---

La configuración es una sola hoja con cinco solapas: **audio**, **midi**, **plugins**, **aspecto** y **proyecto**. Las cuatro primeras valen para todos los proyectos; la última es del que tenés abierto.

## Abrirla

Tocá el botón **config** de la barra de arriba, o `⌘;` (también `⌘,`) desde cualquier pantalla. Si había algo abierto encima, lo cierra.

![La hoja de configuración, en la solapa audio: a la izquierda las interfaces; a la derecha la escucha y el metrónomo.](/img/shots/config-hoja.png)

Dos cosas para saber antes de tocar nada:

- **Cada cambio se aplica en el momento** y se guarda solo. No hay botón de aceptar.
- Se guarda en `~/.telesintesis/config.toml`; lo de la solapa **proyecto**, con el proyecto.

Abajo a la derecha ves la versión que está corriendo, para compararla con la de la [página de descarga](/es/descargar).

Con el teclado: `↑` `↓` `←` `→` mueven el foco, `Enter` elige, `Tab` pasa a la solapa siguiente y `Esc` cierra.

## El audio

### Salida y entrada

- **salida de audio**: la interfaz por donde suena todo.
- **entrada de audio**: la interfaz por donde entra el sonido de afuera. Puede ser `<ninguna>`.

> **Ojo:** al cambiar de interfaz o de frecuencia, el audio se corta un instante. Mejor no hacerlo en medio de un tema.

Si al arrancar la interfaz guardada no está conectada, el programa usa la salida del sistema y ninguna entrada. Lo guardado no se pisa: cuando la volvés a enchufar, se usa otra vez.

La entrada hace falta para los canales que reciben audio de afuera, como las [máquinas externas](/es/docs/midi). Sin una elegida, esos canales quedan en silencio, y el detalle del canal te lo recuerda:

![El detalle de un canal sin interfaz de entrada: abajo avisa que se elige en config para usar acá sus entradas.](/img/shots/config-entrada.png)

### Frecuencia de muestreo

Aparecen las que acepta la interfaz de salida, entre 44,1 y 192 kHz. En la captura, la interfaz ofrece cuatro y está en 44,1 kHz.

### Tamaño del buffer

Son los cuadros por bloque que se le piden a la interfaz: `auto` (los que tenga), 128, 256, 512, 1024 o 2048. Al lado se ve el que está usando y cuánto dura: en la captura, `512 · 11.6 ms`.

| Buffer | Qué ganás | Qué perdés |
|---|---|---|
| Más chico | Menos latencia: responde más rápido | Aguanta menos carga |
| Más grande | Aguanta más carga | Más latencia |

### Escucha (CUE)

- **salida de escucha (cue)**: el par de salidas físicas por donde sale la escucha.
- **nivel de escucha (cue)**: de 0 a 127; 100 es la unidad. Se mueve con un clic, arrastrando o con la rueda sobre la barra.

> **Idea:** con una interfaz de cuatro salidas o más, mandá la escucha a un par distinto del principal y tenés preescucha en los auriculares.

## Los colores

En la solapa **aspecto** hay nueve paletas. Tocá una y toda la interfaz cambia en el momento:

| Paleta | Cómo es |
|---|---|
| grafito | la de fábrica: gris neutro y celeste |
| petróleo | azul petróleo y menta |
| medianoche | violeta oscuro y rosa |
| bosque | verde oscuro y lima |
| vino | borravino y durazno |
| papel | clara y cálida, con tinta verde azulada |
| niebla | clara y fría, con tinta azul |
| alto contraste | negro, blanco y colores plenos |
| monocromo | sólo grises, del negro al blanco |

![La paleta «papel», con la hoja de configuración abierta.](/img/shots/config-paleta.png)

Cada color significa lo mismo en todas: lo encendido, lo MIDI, los loops, el solo y lo que graba se distinguen siempre (en monocromo, por su claridad). Esta guía los nombra como se ven en grafito.

> **Idea:** para tocar con mucha luz, probá una de las dos claras o la de alto contraste.

## El metrónomo

El metrónomo se prende y se apaga con el botón **click** de la barra de arriba. En la solapa **audio** elegís por dónde sale y cuán fuerte:

- **salida del metrónomo**:
  - `cue`: sale por la salida de escucha, con su nivel. Si la escucha va a otro par que el principal, lo oye sólo quien toca.
  - `main`: sale por las salidas del principal, sumado después del fader. El volumen del principal no lo mueve, y no aparece en sus medidores.
- **nivel del metrónomo**: de 0 a 127; 100 es la unidad.

## MIDI clock y sincronía

En la solapa **midi**:

- **midi clock de salida**: los puertos a los que va el clock del composer. Se marcan de a varios. Un puerto marcado que no está conectado sigue en la lista, para que lo puedas quitar.
- **midi clock de entrada**: el puerto por el que llega un clock de afuera, o `<ninguna>`.
- **clock del transporte**:

| Opción | El tempo lo marca… |
|---|---|
| `int` | El composer. |
| `ext` | El clock que entra por el puerto de midi clock de entrada. |
| `link` | La sesión de Ableton Link de la red local. |

Cómo se usa cada uno está en [MIDI y sincronía](/es/docs/midi).

## Plugins VST

En la solapa **plugins** le decís al programa dónde buscar los VST 2 y VST 3:

- `system folders`: las carpetas donde el sistema los instala.
- `custom folder`: una carpeta tuya, que elegís con `browse…` (sólo con `custom folder` prendido).
- `rescan`: recorre esas carpetas y arma la lista.

Debajo queda cuántos efectos e instrumentos encontró y cuántos no cargaron. La lista se guarda en `~/.telesintesis/vst-plugins.toml`: sólo hace falta escanear al instalar o quitar plugins. El resto, en [Plugins VST](/es/docs/vst).

## La afinación del proyecto

Casi todos los instrumentos están afinados con el la en 440 Hz. En la solapa **proyecto** podés cambiar esa base, de 400 a 480 Hz: arrastrá la barra, o tocá el número y escribilo.

![La solapa proyecto: la afinación y, abajo, cómo la sigue cada instrumento VST.](/img/shots/config-proyecto.png)

telefemme, teletaur y la síntesis de teledrumz la siguen siempre. Cada instrumento VST calcula su propia afinación, así que elegís cómo la sigue:

| Opción | Qué hace |
|---|---|
| `no` | Nada: suena como lo afine el plugin. |
| `por nota` | Cada nota lleva su corrimiento. Exacto, pero la mayoría de los plugins no lo lee. |
| `bend` | Un pitch bend fijo. Anda en casi todos, si el rango que ponés al lado con `−` y `+` es el mismo que tiene el plugin. |

Probá primero `por nota`. Si el plugin no cambia de altura, mirá en su ventana qué rango de pitch bend tiene, elegí `bend` y poné ese. Diva y ACE, por ejemplo, traen 7 semitonos para abajo.

> **Ojo:** los samples y los aparatos de afuera no la siguen. Con otra afinación, van a sonar corridos contra el resto.

## Dónde se guarda cada cosa

| Qué | Dónde |
|---|---|
| La configuración general | `~/.telesintesis/config.toml` |
| La lista de plugins escaneados | `~/.telesintesis/vst-plugins.toml` |
| Las rutas MIDI de cada máquina | En el proyecto |
| La afinación | En el proyecto |

## Diagnóstico: cuando algo no anda

### El audio se corta

Mirá el medidor **cpu** de la barra de arriba, al lado del compás. Después, la regla es simple:

- **Con la carga alta**, el cálculo no llega a tiempo: hay que aliviar el proyecto.
- **Con la carga baja**, conviene un buffer más grande.

Si abriste el programa desde una terminal, la consola escribe una línea por segundo mientras hay cortes: cuántos hubo, la carga más alta del hilo de audio y el buffer.

### El medidor se mueve pero no se oye nada

Revisá la **salida de audio**: fijate que sea la interfaz que tenés conectada a los parlantes o a los auriculares.

### No entra el audio de afuera

- ¿Hay una **entrada de audio** elegida? Con `<ninguna>`, los canales de entrada quedan en silencio.
- macOS pide permiso de micrófono la primera vez.

### No aparece un aparato MIDI

Los puertos se abren cuando algo los usa, también con el programa andando. Abrí la configuración o el menú MIDI de una máquina: las listas se actualizan ahí.

> **Nota:** para ir más a fondo hay herramientas de línea de comandos que prueban el audio, listan los puertos MIDI y miden la carga. Están en la [referencia de diagnóstico](/es/referencia/diagnostico).

El detalle de cada opción, en la [referencia de configuración](/es/referencia/configuracion).
