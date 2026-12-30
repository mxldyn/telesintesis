---
title: Primeros pasos
summary: Qué se ve al abrir telesintesis, cómo se guarda y se abre un proyecto, y por dónde seguir.
group: Empezar
---

## Lo que ves al abrir

telesintesis abre siempre en la misma pantalla: el **composer**. Es la mesa de trabajo, y tiene tres partes:

- **La barra de arriba**: el transporte, el tempo y los botones del proyecto.
- **El lienzo de máquinas**: el espacio grande del medio, donde vive cada máquina como una miniatura.
- **El mixer**: dieciséis canales y el principal (`master`), abajo.

Si lo abrís sin decirle qué proyecto querés, arranca con un beat de demostración para que haya algo que escuchar desde el primer minuto.

![El composer con el proyecto de demostración: arriba la barra, en el medio la miniatura de una teletrack con su beat, abajo el mixer.](/img/shots/composer.png)

El renglón de abajo de todo es una ayuda que cambia según dónde estés: te recuerda las teclas que sirven en esa pantalla. Cuando no sepas qué hacer, mirá ahí.

## Un proyecto nuevo

Un proyecto nuevo arranca con una sola máquina: una **teletrack** vacía, ya conectada al canal 1 del mixer. La pantalla dice `no sample` porque todavía no le cargaste ningún sonido.

![Un proyecto recién nacido: una teletrack vacía en el canal 1, y los retornos de reverb y delay esperando en los canales 15 y 16.](/img/shots/primeros-nuevo.png)

Desde acá hay dos caminos: abrir esa teletrack y empezar a cargarle samples, o sumar más máquinas con el botón `+ agregar máquina`. Las dos cosas están contadas en las páginas que siguen: la lista está al final de ésta.

## La barra de arriba

De izquierda a derecha:

| En la barra | Qué es |
|---|---|
| el nombre del proyecto | el archivo en el que estás trabajando |
| `click` | prende y apaga el metrónomo |
| `play` / `stop` | arranca y detiene el transporte (también con la barra espaciadora) |
| `120.0 bpm` | el tempo; un clic lo abre en grande |
| `midi in│out` | dos luces: se encienden cuando entra o sale MIDI por los puertos externos |
| `ext` | el transporte sigue a un MIDI clock de afuera |
| `1.1` | compás y tiempo por donde va la música |
| `cpu` | cuánto le cuesta el audio a la computadora; desde el 80 % se pone en rojo |
| `abrir` · `guardar` · `guardar como` | el proyecto |
| `config` | la configuración general (también `⌘;`) |

El tempo, el metrónomo y el botón `ext` tienen su explicación completa en [El composer](/es/docs/composer).

> **Nota:** la configuración (interfaz de audio, tamaño del buffer, puertos de clock, salida del metrónomo) no es del proyecto: vale para todos. Está contada en [Configuración](/es/docs/configuracion) y, entera, en la [referencia](/es/referencia/configuracion).

## Guardar

`⌘S` (o el botón `guardar`) guarda el proyecto. La primera vez pregunta dónde; después guarda directo en el mismo archivo, sin preguntar nada.

![El diálogo de guardar: arriba las carpetas, en el medio el nombre, y abajo la casilla para copiar los samples junto al proyecto.](/img/shots/primeros-guardar.png)

El diálogo es un navegador de carpetas:

- `↑` `↓` eligen; `Enter` o un clic entran a una carpeta; `←` sube.
- `N` (o el botón `nueva carpeta`) crea una carpeta ahí mismo.
- Abajo va el nombre. Con `.teleproj` se guarda tal cual en la carpeta que estás viendo. **Sin extensión** crea una carpeta propia: `live` termina en `live/live.teleproj`.
- `Enter` (fuera de la lista) o `⌘S` otra vez confirman.

Si dejás marcada la casilla **copiar los samples a la carpeta del proyecto**, los sonidos que estén en otro lado se copian a `samples/`, junto al proyecto, con sus slices. Es la manera de que el proyecto quede entero en una sola carpeta, listo para llevarlo a otra computadora.

`⌘⇧S` (o `guardar como`) pregunta siempre dónde, y avisa antes de pisar un archivo que ya existe.

> **Idea:** los proyectos son texto (TOML por dentro). Se pueden mirar con cualquier editor, comparar entre versiones y guardar en un repositorio.

## Abrir

`⌘O` (o el botón `abrir`) muestra otro navegador de carpetas, que arranca en la del proyecto actual y lista los proyectos de cada una.

![El diálogo de abrir, con los proyectos de la carpeta y el botón de recientes.](/img/shots/primeros-abrir.png)

- `↑` `↓` eligen, `Enter` o un clic abren, `⌫` o `←` suben una carpeta.
- `Tab`, `R` o el botón `recientes` muestran los últimos proyectos que abriste o guardaste.

El proyecto se carga con el programa andando: no hace falta cerrar nada, sólo se detiene el transporte. Cada teletrack recuerda en qué pattern estaba y retoma desde ahí.

## Deshacer y rehacer

Equivocarse es gratis. `⌘Z` deshace y `⌘⌥Z` rehace (también `⌘⇧Z` y `⌘Y`), en cualquier pantalla. Vale para el mixer, las rutas, el tempo y todo lo que se edita dentro de las máquinas.

Un «paso» es lo que pasa entre dos clics o teclas: arrastrar una perilla de punta a punta, o pintar varios trigs de un tirón, se deshacen de una sola vez. La historia es larga: hasta 2000 pasos.

> **Ojo:** la historia se empieza de cero al abrir otro proyecto y al agregar, duplicar o quitar una máquina. Eso no se deshace con `⌘Z`.

> **Nota:** fuera de macOS, todos los atajos con `⌘` van con `Ctrl`.

## A dónde ir después

- **[El composer](/es/docs/composer)**: mover las máquinas por el lienzo, agregar y duplicar, el tempo y el metrónomo.
- **[El mixer](/es/docs/mixer)**: los dieciséis canales, los envíos a reverb y delay, y el detalle de cada canal.
- **[La patchera](/es/docs/patchera)**: la parte de atrás del rack, con cables de verdad.
- **[teletrack](/es/docs/teletrack)**: la máquina principal, un sampler de ocho pistas con secuenciador.
- **[Crear un teletrack](/es/tutoriales/crear-un-teletrack)**: el tutorial para hacer sonar tu primer beat, paso a paso.

Y cuando quieras la lista completa de atajos, está en la [referencia de teclas](/es/referencia/teclas).
