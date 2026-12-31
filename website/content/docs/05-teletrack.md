---
title: teletrack
summary: El sampler y secuenciador de telesintesis, con ocho pistas de audio y ocho MIDI, slices, p-locks, scenes y crossfader.
group: teletrack
---

## Qué es

**teletrack** es la máquina central de telesintesis: un sampler con secuenciador, pensado como un Octatrack. Tiene **ocho pistas de audio** (T1–T8), que tocan samples, y **ocho pistas MIDI** (M1–M8), que mandan notas a otros aparatos o plugins.

Un proyecto nuevo ya trae una teletrack vacía. Para entrar, hacé clic en la pantalla de su miniatura, o elegila y apretá `Enter`. `Esc` vuelve al composer.

![La ventana de teletrack con la pista «break» elegida: arriba las dieciséis pistas, después la onda partida en 16 slices, las perillas de la página SRC y el secuenciador.](/img/shots/teletrack.png)

La ventana se lee de arriba abajo: las pistas (celeste las de audio, violeta las MIDI), la onda del sample, las perillas y el secuenciador, con los p-locks y las scenes debajo. Un clic elige una pista y `←` `→` pasan a la de al lado. `Shift` + `Tab` recorre las zonas con el teclado.

## Cargar un sample

- **Soltá un archivo** `.wav` o `.aif` sobre la onda.
- **Hacé clic en la onda vacía** de una pista sin sample: abre el navegador.
- **Apretá `l`** (o el botón `samples`) en cualquier momento.

![El navegador de samples: a la izquierda los lugares, en el medio la carpeta y a la derecha la vista previa del archivo elegido.](/img/shots/teletrack-navegador.png)

En el navegador, escribir filtra la lista por nombre. `↑` `↓` mueven, `→` entra a una carpeta y `←` vuelve. `Espacio` escucha el archivo por la salida CUE y `Enter` (o doble clic) lo carga en la pista.

## La onda y los slices

Un **slice** es un pedazo del sample que se puede disparar por separado: cada golpe de un loop de batería, por ejemplo. La forma más rápida de crearlos es la rejilla: apretá `g` (o el botón `grid`) y elegí en cuántas partes iguales querés partir el sample, de 2 a 64.

![El menú de rejillas abierto sobre la onda del loop «break»: parte el sample en slices iguales, y «borrar slices» los quita.](/img/shots/teletrack-rejilla.png)

Después podés ajustarlos a mano:

| Gesto | Qué hace |
|---|---|
| clic adentro de un slice | lo hace sonar |
| `⌘` + clic en la onda | agrega un slice ahí |
| `Shift` + arrastrar un borde | lo mueve |
| `a` · `Supr` | partir el slice · quitarlo |
| `↑` `↓` o la rueda | zoom |

Las teclas `1` a `9` y `0` disparan los slices 1 a 10. Los slices se guardan solos, en un archivo `.tele` al lado del audio. En la misma barra están el **tempo del sample** (`b`), que teletrack adivina y podés corregir, y el **punto de loop** del slice (`o`).

## Las páginas de perillas

`PgUp` y `PgDn` (o un clic en la pestaña) cambian de página. Las pistas de audio tienen cinco:

| Página | Qué tiene |
|---|---|
| **SRC** | el sample: slice (`SLIC`), tono (`PTCH`, `FINE`), inicio, largo (`LEN`), velocidad (`RATE`), modo, dirección, loop y retrig |
| **AMP** | la envolvente de volumen, más `VOL` y `PAN` |
| **FX** | la cadena de efectos de la pista: está contada en [Efectos](/es/docs/efectos) |
| **LFO** | tres LFO por pista, cada uno con su destino, su onda y su velocidad |
| **TRIG** | lo que es de cada trig: la condición para que dispare, la probabilidad y el microtiming |

Las perillas se arrastran o se mueven con la rueda; doble clic en su cifra deja escribir el valor. Las pistas MIDI tienen sus propias páginas (NOTE, ARP, CC, CHAN, LFO y TRIG) y, en lugar de la onda, un teclado que se toca con el ratón.

> **Nota:** el detalle de cada perilla, de las condiciones de los trigs y de los LFO está en la [referencia de teclas](/es/referencia/teclas).

## Los modos de reproducción

En la página SRC, **MODE** decide qué hace la perilla `RATE` con el sample:

| Modo | Para qué |
|---|---|
| `PTCH` | como una cinta: velocidad y tono van juntos |
| `BEAT` | timestretch por golpes, para baterías y percusión |
| `TONE` | granular alineado, para voces, bajos y líneas con tono claro |
| `TEXT` | granular de textura, para pads y ambientes; aguanta estirar mucho y congelar |
| `CPLX` | espectral, para loops completos con batería y armonía |

En los cuatro modos de timestretch el sample **sigue el tempo del proyecto**: `RATE` cambia la velocidad sin tocar el tono y `PTCH`, el tono sin tocar la duración. `CPLX` se calcula aparte: la primera vuelta suena como cinta y la siguiente, ya estirada.

## El secuenciador

Cada paso encendido es un **trig**: ahí la pista dispara su sample (o su nota). Un clic en un paso lo prende o lo apaga.

- **Páginas**: una pista puede ser mucho más larga que los 16 pasos que se ven. `[` y `]` cambian de página.
- **Largo**: `Shift` + `←` `→` lo cambian de a un paso y `Shift` + `↑` `↓` de a 16. También podés arrastrar la marca del fin de la pista.
- **Escala**: con `t`, cada pista tiene su propio largo y velocidad, o todas siguen al pattern.

El secuenciador tiene tres vistas, que se recorren con `v`: **STEP** (los pasos de la pista elegida), **ROLL** (una fila por slice o por nota, como un piano roll) y **ALL**, que muestra las dieciséis pistas juntas.

![La vista ALL del secuenciador: una fila por pista, las ocho de audio arriba y las ocho MIDI abajo, con el largo y la velocidad de cada una a la derecha.](/img/shots/teletrack-all.png)

En la caja de cada pista, arriba de todo, hay un deslizador de nivel para mezclar sin salir de ahí, y la luz de la esquina la mutea (`⌘` + clic: solo).

## P-locks: un valor distinto en cada paso

Un **p-lock** (*parameter lock*) fija el valor de una perilla **sólo para un paso**. Así un mismo sample puede sonar agudo en el paso 5 y grave en el 13.

1. Elegí el paso y apretá `k` (o el botón `PLOCK`): el paso queda tomado.
2. Mové cualquier perilla. El cambio va a ese paso, no a la pista.
3. `Esc` suelta el paso.

![El paso 5 del kick tomado para p-lockear: la perilla PTCH se pinta de rojo y el panel de abajo lista los p-locks del paso.](/img/shots/teletrack-plock.png)

El panel **P-LOCKS** lista lo que tiene el paso: un clic en una fila la elige, `↑` `↓` cambian su valor y `⌫` la borra. `⌘C` y `⌘V` copian y pegan un paso entero, con todos sus p-locks.

> **Idea:** un paso con p-locks pero sin trig no dispara nada: cambia lo que la voz que ya suena sigue en vivo.

## Scenes y crossfader

Una **scene** es un conjunto de valores de perillas. El **crossfader** lleva cada perilla de lo que vale en la scene A a lo que vale en la B.

El panel **SCENES** está al lado de los p-locks: arriba, los 16 números de scene; abajo, el crossfader entre los botones **A** y **B**.

- Para mandar una scene a un extremo: apretá **A** o **B** y después su número.
- Para editar una scene: elegí su número y prendé `S PLOCK`. Desde ahí las perillas escriben en ella.
- El crossfader se arrastra, o se mueve con `,` y `.` (y `<` `>` lo llevan a fondo).

## La miniatura en el lienzo

No hace falta abrir la ventana para tocar: la miniatura se maneja como el frente de un Octatrack.

![La miniatura de teletrack en el lienzo del composer: botones de pista a los lados de la pantalla, transporte a la izquierda, perillas A–H y crossfader a la derecha, y las dieciséis teclas abajo.](/img/shots/teletrack-miniatura.png)

- **Ocho botones de pista**: un clic elige, `⌘` + clic mutea y `Shift` + clic pone en solo. `MIDI` los pasa a las pistas M1–M8.
- **Las dieciséis teclas** son los trigs de la pista elegida. Con `PTN` apretado pasan a ser los patterns del banco; con `BANK`, los bancos; con `A` o `B`, las scenes de ese lado. `PAGE` cambia de página.
- **Ocho perillas** (`A`…`H`) que mueven lo que les asignes: en la ventana, doble clic en cualquier perilla abre el menú para dársela a una de las ocho. Debajo, el crossfader.

## Para seguir

- [Patterns y bancos](/es/docs/patterns), [Efectos](/es/docs/efectos), [Grabar y tocar](/es/docs/grabar) y [el Octatrack](/es/docs/octatrack).
- El tutorial [Crear un teletrack](/es/tutoriales/crear-un-teletrack), paso a paso.
