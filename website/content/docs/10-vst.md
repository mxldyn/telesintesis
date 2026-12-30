---
title: Plugins VST
summary: Escaneá tus VST 2 y VST 3, usalos como efectos en el mixer y en teletrack, y sumá instrumentos como máquinas.
group: Conectar
---

telesintesis carga plugins **VST 2 y VST 3**. Los de efectos van en las cadenas de efectos, mezclados con los de fábrica. Los de instrumentos son una máquina más del proyecto: la **máquina VST**.

> **Nota:** por ahora, los VST funcionan sólo en macOS.

## Primero, escanear

El programa no busca plugins solo: hay que pedírselo una vez. Abrí la configuración (`⌘;` o el botón **config**) y andá a la parte **plugins vst**:

- `system folders` prende o apaga las carpetas donde el sistema instala los plugins: `/Library/Audio/Plug-Ins/VST` y `VST3`, y las mismas de tu usuario.
- `custom folder` prende o apaga una carpeta tuya, que elegís con `browse…`.
- `rescan` recorre esas carpetas y arma la lista.

Debajo queda cuántos efectos e instrumentos encontró y cuántos no cargaron. La lista se guarda, así que sólo hace falta volver a escanear cuando instalás o quitás plugins.

![La hoja de configuración: abajo a la derecha, la parte «plugins vst» con sus cuatro botones. Acá todavía no se escaneó nunca.](/img/shots/config-hoja.png)

> **Idea:** cada plugin se prueba en un proceso aparte. Si uno está roto o se cuelga, el escaneo lo deja de lado y sigue con el resto.

## Un VST como efecto

En la cadena de un canal del mixer (o del principal), tocá el `+` o la tecla `e`. La última fila del menú es `plugin vst…`.

![El detalle del canal 01 con el menú de efectos abierto: después de los de fábrica, la última fila es «plugin vst…».](/img/shots/vst-canal.png)

Al entrar, el menú muestra las **marcas** en orden alfabético y, dentro de cada una, sus **plugins**. `< ..`, `Esc` o `←` vuelven un nivel. Elegí uno: se carga, queda conectado en la cadena y se abre su ventana.

La ventana flota sobre la del programa. Cerrala con `Esc` o con su botón: el plugin sigue sonando.

### El panel del efecto

Debajo de la cadena, donde van las perillas de cualquier efecto, el VST tiene lo suyo:

| Control | Qué hace |
|---|---|
| `OPEN` | Abre la ventana del plugin. |
| `ASSIGN` | Entra en modo asignación: cada control que tocás en la ventana del plugin pasa a ser una perilla del panel. Hasta 12. |
| `SAVE` | Guarda el estado del plugin como un preset, con el nombre que le pongas. |
| El visor de al lado | Muestra el preset elegido; un clic abre la lista de los guardados. |

En modo asignación, un clic en una perilla la elige y `⌫` o `Supr` la quita. `ASSIGN` de nuevo, o cerrar la ventana, termina.

Los presets quedan en `settings/<nombre del plugin>.telepresets`, al lado del proyecto. Y aunque no guardes ninguno, el estado del plugin se guarda con el proyecto: al abrirlo, vuelve como estaba.

### En una pista de teletrack

El menú, la ventana y los presets son los mismos. Cambian tres cosas:

- Las perillas asignadas son parámetros de teletrack como cualquier otro: van de 0 a 127 y llevan p-locks y locks de scene. Los LFO llegan a las ocho primeras.
- El plugin de un slot es uno solo para todas las parts: cada part guarda los valores de sus perillas, y el resto del estado es compartido.
- `Enter` sobre un VST abre su ventana.

> **Ojo:** en teletrack los presets necesitan la carpeta `settings/` del proyecto, así que primero tenés que haberlo guardado una vez.

Más sobre las cadenas de efectos en [Efectos](/es/docs/efectos).

## Instrumentos: la máquina VST

Un instrumento VST se agrega como cualquier máquina. Tocá **+ agregar máquina** y elegí `vst machine`: entrás a las marcas de instrumentos y, dentro de cada una, a sus plugins. Al elegir uno, la máquina aparece en el primer canal libre del mixer, con el instrumento cargado y su ventana abierta.

![El menú «add a machine»: la segunda fila es «vst machine», un instrumento VST tocado por MIDI.](/img/shots/vst-menu.png)

### Todo está en la miniatura

La máquina VST **no tiene pantalla propia**. Su miniatura lleva el nombre del instrumento y ahí está todo: por eso `Enter` no entra a ningún detalle, sino que abre la ventana del plugin.

![A la derecha, una máquina VST llamada «acid bass»: OPEN, ASSIGN, SAVE y el visor de presets arriba; MIDI IN y CH; seis perillas asignadas; y A, el crossfader y B.](/img/shots/vst-composer.png)

| En la miniatura | Para qué |
|---|---|
| `OPEN` | Abre la ventana del plugin (`Esc` la cierra). |
| `ASSIGN` | Modo asignación: lo que tocás en el plugin pasa a ser una perilla. Hasta 9: seis arriba y tres abajo. |
| `SAVE` y el visor | Guardan y cargan presets. En la lista, cada uno lleva su número (`01`, `02`…). |
| `MIDI IN` | De dónde recibe las notas: otras máquinas del proyecto y puertos MIDI de entrada. Pueden ser varios. |
| `CH` | El canal MIDI que escucha: `ALL` o uno de los dieciséis. |
| `A`, crossfader, `B` | Dos versiones del sonido y el recorrido entre ellas. |

Las perillas se mueven arrastrando o con la rueda. Un clic en el número de abajo te deja **escribir el valor**: `Enter` lo pone, `Esc` lo deja como estaba.

> **Nota:** si el plugin de un proyecto no está instalado o no carga, la miniatura lo dice en rojo, como en la captura. Las perillas y lo demás quedan guardados.

### A, B y el crossfader

Funciona como en teletrack. Hacé clic en `A` (o en `B`): queda apretada. Desde ahí, lo que pongas en una perilla es **lo que vale de ese lado**, y mientras tanto suena ese lado. Otro clic, o `Esc`, la suelta.

Después, el crossfader lleva cada perilla de su valor en A a su valor en B. Las que no tienen nada fijado no se mueven.

![Con A apretada, las perillas que tienen algo fijado de ese lado se ven en rojo: acá, cutoff y resonancia.](/img/shots/vst-lado-a.png)

Sin ningún lado apretado, una lucecita al lado de la perilla avisa que tiene algo fijado. Con el lado apretado, `⌫` o `Supr` sueltan lo de la perilla elegida.

### Tocarla desde teletrack

1. En `MIDI IN` de la máquina VST, marcá la teletrack.
2. Poné el mismo canal en una pista MIDI de teletrack (`CHAN`) y en `CH`.

Un **program change** por ese canal carga el preset de ese número (el programa 1 es el `01`). Como es el `PROG` de la pista MIDI, el sonido puede cambiar con la part.

El paso a paso está en el tutorial [Agregar un VSTi](/es/tutoriales/agregar-un-vsti); los cables MIDI, en [MIDI](/es/docs/midi).

## Para tener en cuenta

- Los VST corren dentro del programa: uno que se cae, se lleva todo. Guardá seguido.
- Los VST 2 hechos sólo para Intel no cargan en una Mac con Apple Silicon. El escaneo los cuenta entre los que no cargaron.
- Si un plugin está en los dos formatos con el mismo nombre, el menú muestra el VST 3.

El detalle completo está en la [referencia de VST](/es/referencia/vst).
