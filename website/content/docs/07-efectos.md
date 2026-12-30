---
title: Efectos
summary: La cadena de efectos de cada pista de teletrack, los plugins de fábrica, los p-locks de efectos y los plugins teleplug.
group: teletrack
---

## La cadena de una pista

Cada pista de audio de teletrack tiene su propia cadena de efectos: el sample entra por un lado, pasa por **hasta cuatro efectos** en orden y sale hacia el volumen y el pan de la pista.

La cadena vive en la página **FX**. Desde la ventana de teletrack, apretá `PgDn` hasta llegar a ella, o hacé clic en la pestaña `fx`.

![La página FX del kick: la cadena dibujada como nodos (sample, filter, delay, reverb, salida) y, debajo, las perillas del filtro con su curva de respuesta.](/img/shots/efectos.png)

La cadena se dibuja como una fila de **nodos**. A la izquierda, el sample; a la derecha, la salida; en el medio, los efectos. Debajo aparecen las perillas del efecto elegido.

## Agregar, cambiar y quitar

Todo se hace con el ratón sobre los nodos:

- **`+`** agrega un efecto al final: abre un menú con todos los disponibles.
- **Un clic en un nodo** lo elige y muestra sus perillas.
- **Otro clic** en el nodo ya elegido abre el menú para cambiarle el plugin.
- **`×`** lo quita. Los que siguen se corren un lugar, con todo lo suyo.

![El menú que abre el botón +: los catorce efectos de fábrica y, al final, la entrada para cargar un plugin VST.](/img/shots/efectos-agregar.png)

Con el teclado, `Shift` + `←` `→` pasa al efecto anterior o siguiente, y `⌫` con el foco en el nodo lo quita. Antes pregunta: `Enter` confirma. Si te arrepentís, `⌘Z` lo deshace.

> **Nota:** los efectos de fábrica arrancan con `MIX` en 0. Recién agregados no cambian nada: hay que subirles la mezcla para oírlos.

## Ordenar

El orden importa: un delay antes de un filtro no suena igual que después. Para cambiarlo, **arrastrá un nodo**: mientras lo movés, una marca dice entre cuáles va a quedar.

Cada efecto se lleva sus perillas, sus p-locks, sus locks de scene y los LFO que lo mueven. Y sigue sonando sin cortarse: la cola de un delay o de una reverb no se pierde al reordenar.

## Prender y apagar

Cada nodo tiene un **switch**: la luz a la izquierda de la `×`. Un clic la apaga y otro la prende (o la tecla `o`, con el foco en el nodo).

Apagado, el sonido pasa de largo. El efecto queda en la cadena, con el nombre en gris y todas sus perillas guardadas, listo para volver. Es la forma de comparar con y sin el efecto sin perder el ajuste.

## Copiar y pegar un efecto

Con un efecto elegido en la cadena:

- **`⌘C`** copia el plugin y cómo están sus perillas.
- **`⌘V`** lo pega en la pista en la que estés, de este pattern o de otro.

Entra como un efecto más, justo después del que está elegido, sin pisar ninguno. Si los cuatro lugares de la pista ya están ocupados, no se pega nada y la línea de abajo lo avisa.

> **Ojo:** lo que viaja es el plugin con sus valores de base. Los p-locks y los locks de scene no se copian.

## Los efectos de fábrica

teletrack trae catorce:

| Efecto | Para qué |
|---|---|
| **Filter** | pasa-altos y pasa-bajos con resonancia; `SLOP` elige la pendiente, 12 o 24 dB por octava |
| **Delay** | eco estéreo con un tiempo por canal |
| **Reverb** | la reverb general |
| **Dark Reverb** | amplia, estéreo y de colas largas |
| **Plate Reverb** | placa densa con compuerta |
| **Spring Reverb** | de resortes |
| **Chorus** y **Flanger** | modulación; copian los del Octatrack |
| **Phaser** | de 2 a 10 etapas |
| **Tremolo** | vintage, con cuatro formas de onda y sincronía al tempo |
| **Comb Filter** | filtro peine afinado a una nota |
| **Spatializer** | ensancha la imagen estéreo |
| **Compressor** | compresor con ataque, relajación, umbral y razón |
| **DJ EQ** | el ecualizador de tres bandas de los canales del mixer |

El **filtro** dibuja su curva de respuesta, de 20 Hz a 20 kHz, que sigue a las perillas mientras las movés.

El **delay** merece una mirada aparte:

![Las perillas del delay: un tiempo por canal (TM L, TM R), SYNC, realimentación, mezcla, la llave SEND, el modo (tape, jump, fade), PING y WET.](/img/shots/efectos-delay.png)

- **TM L** y **TM R** son el tiempo de cada canal. Se pegan a las fracciones musicales (1/16, 1/8, 3/16, 1/4…), y con **SYNC** las dos se mueven juntas.
- **MODE** dice qué pasa al cambiar el tiempo: `TAPE` desliza y cambia el tono, `JUMP` salta y `FADE` funde.
- **PING** hace rebotar el eco de un canal al otro.

### La llave SEND

El delay y las cuatro reverbs tienen, al lado de `MIX`, una llave **SEND**. Con ella, `MIX` pasa a ser el envío de una consola: dice cuánto **entra** al efecto, y lo que sale de él va entero.

La diferencia se oye al cerrar `MIX`: sin la llave, la cola se corta; con ella, los ecos que ya estaban sonando siguen hasta apagarse solos.

> **Idea:** `SEND` más un p-lock es la receta para mandar un solo golpe a la reverb y dejar que su cola se pierda sobre el resto del compás.

La descripción perilla por perilla de cada efecto está en la [referencia de plugins](/es/referencia/plugins).

## P-locks de efectos

Las perillas de los efectos aceptan **p-locks**, igual que las del sample: un valor distinto para un solo paso.

1. En el secuenciador, elegí el paso y apretá `k` para tomarlo.
2. Mové las perillas del efecto. Se pintan de rojo: el cambio es de ese paso.
3. `Esc` suelta el paso.

![El paso 5 del kick tomado, con el pasa-bajos y la resonancia del filtro p-lockeados: las dos perillas en rojo, y el panel de abajo las lista como «fx1 lp» y «fx1 reso».](/img/shots/efectos-plock.png)

Con esto un filtro se cierra en un golpe y se abre en el siguiente, o un delay aparece sólo en la última nota del compás.

Las perillas de los efectos también se pueden llevar en las **scenes**, para barrerlas con el crossfader, y ser el destino de un **LFO** (un LFO puede mover las ocho primeras perillas de un efecto). Las dos cosas están contadas en la página de [teletrack](/es/docs/teletrack).

## Qué es un plugin teleplug

Todos los efectos de teletrack son plugins **teleplug**, el formato propio de telesintesis. Tienen una particularidad: **no traen interfaz propia**. El plugin declara sus parámetros y teletrack arma la pantalla con perillas, llaves y botones. Por eso todos se ven y se manejan igual, y todos aceptan p-locks, scenes y LFO sin hacer nada especial.

Un efecto de teletrack tiene hasta nueve controles.

Hay dos clases:

- **Nativos**: los catorce de fábrica, que vienen dentro del programa.
- **De la comunidad**: archivos `.wasm` que se copian en la carpeta `~/.telesintesis/plugins/`.

Los plugins `.wasm` corren aislados, en un *sandbox*. Si uno se cuelga o falla, queda en bypass y **el audio sigue**: un plugin roto no tira abajo la sesión.

> **Nota:** cómo se compila y se instala un plugin `.wasm` está en la [referencia de plugins](/es/referencia/plugins).

## Efectos en otros lados

La cadena de la pista no es el único lugar donde hay efectos:

- **El mixer** también tiene efectos por canal, que actúan sobre la máquina entera en lugar de una pista sola. Está contado en [El mixer](/es/docs/mixer).
- **Los VST** se pueden cargar desde el mismo menú de efectos (la última entrada, `plugin vst…`). Cómo funcionan está en [VST](/es/docs/vst).

Una regla práctica: lo que es de un sonido (el filtro del bajo, el eco de un redoblante) va en la cadena de su pista, donde se puede p-lockear. Lo que es del conjunto (una reverb compartida, un compresor general) va en el mixer.
