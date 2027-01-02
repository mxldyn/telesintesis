---
title: teletaur
summary: Un sintetizador monofónico de bajos, con un corte bien grande, acento, slide y su propio secuenciador.
group: teletaur
---

**teletaur** es un sintetizador de bajos: una sola voz, dos osciladores, un sub y un filtro de los que silban. Trae su secuenciador, con acento y slide en cada paso. Está inspirado en el Minitaur.

![La miniatura de teletaur: la pantalla, la perilla grande del corte, las ocho perillas y los dieciséis pasos.](/img/shots/teletaur-miniatura.png)

## Empezar

1. Con **+ agregar máquina**, elegí `teletaur`.
2. Hacé clic en algunos de los dieciséis pasos: cada uno prende una nota.
3. Apretá `espacio` para escuchar, y girá el **cutoff**.

Para ver todo junto, abrila con doble clic en su pantalla.

![El detalle de teletaur: arriba el sonido, de los osciladores a la salida, y abajo la secuencia.](/img/shots/teletaur.png)

## El sonido

Está todo a la vista, de izquierda a derecha, en el orden en que pasa la señal.

| Panel | Qué hace |
|---|---|
| **osciladores** | Dos, que van de sierra a cuadrada. `freq 2` y `beat` separan el segundo del primero. El **sub** suena una o dos octavas abajo. |
| **glide** | Cómo se desliza de una nota a otra: siempre a la misma velocidad (`lcr`), siempre en el mismo tiempo (`lct`) o rápido y después lento (`exp`). |
| **mezcla** | Cuánto hay de cada uno, de ruido y de lo que entra de afuera. |
| **filtro** | El corte, la resonancia, cuánto lo mueve la envolvente y la saturación de antes. De 24 o 12 dB. |
| **envolventes** | Una para el filtro y otra para el volumen. Sus puntos se arrastran. |
| **lfo** | Mueve el tono o el filtro, al tempo o libre. |
| **salida** | El volumen, la saturación, y qué nota gana cuando apretás varias. |

**guardar** guarda el sonido con el nombre que le pongas, y queda disponible en todos tus proyectos. Para elegir otro, abrí la lista de **preset** (o `l`).

![La lista de presets, con los 28 de fábrica.](/img/shots/teletaur-presets.png)

## Los pasos

- Un clic pone o saca una nota.
- `a` le pone **acento**: suena más fuerte y con el filtro más abierto. El número `acento`, arriba de los pasos, dice cuánto.
- `s` le pone **slide**: la nota dura hasta la que sigue y se desliza a ella, con el glide.
- Abajo están la nota, la fuerza, el largo, el microtiming, la probabilidad, el retrig y la condición del paso elegido.
- **largo** llega a 64 pasos, y **duplicar** copia lo que hay a continuación.

Para que una perilla cambie en un solo paso, elegilo, apretá `k` y movela. La lista de **p-locks** dice qué cambia, de cuánto a cuánto. `k` otra vez lo suelta.

![Un paso tomado: el corte y la caída del filtro valen sólo ahí.](/img/shots/teletaur-plock.png)

> **Idea:** empezá con una sola nota repetida. Con dos o tres acentos, un slide a la octava y el corte moviéndose ya tenés una línea.

## El roll

`v` cambia a la vista **roll**, con las notas dibujadas contra el tiempo.

![El roll: las notas con slide están unidas por una línea a la que sigue.](/img/shots/teletaur-roll.png)

- Un clic dibuja una nota. Arrastrala para moverla, o con `⌥` para copiarla.
- Arrastrá su final para estirarla. Si llega hasta la siguiente, se ligan con slide.
- Doble clic la borra.
- Abajo está la fuerza de cada una; las que tienen acento van en blanco.

## Tocarla

Con las teclas `1` a `0`, o con más notas si prendés **teclado** (o `⇪`). `,` y `.` cambian de octava. Desde afuera, por el canal MIDI 12: se cambia arriba a la derecha, al lado de `midi`.

Con **grabar** (`g`) y el transporte andando, lo que tocás queda escrito. Lo que tocás ligado queda con slide.

## Pasar otra máquina por el filtro

1. En **mezcla**, abrí la lista de **entrada** y elegí otra máquina o un par de tu interfaz. También podés tender el cable en la [patchera](/es/docs/patchera).
2. Subí **ext**.
3. Tocá una nota, o poné una en la secuencia: lo que entra se oye mientras la nota suena.

El preset `filter in` viene preparado para esto, con los osciladores en cero.

> **Ojo:** la otra máquina sigue sonando también por su canal del mixer. Para oírla sólo por acá, sacale ese cable.

## Los patterns

`Tab` muestra los 128 patterns. Cada uno tiene su propio sonido y sus propias perillas en la miniatura, así que podés cambiar de bajo con cada parte del tema. `⌘C` copia el del cursor y `⌘V` lo pega, en la misma teletaur o en otra.

## Las perillas de la miniatura

El corte siempre tiene la suya. Las otras ocho mueven lo que vos elijas: en el detalle, doble clic en la perilla del parámetro, y elegí una de la `a` a la `h`. Las perillas de un [APC40 mkII](/es/docs/apc40) mueven estas mismas ocho.

Todas las teclas están en la [referencia](/es/referencia/teclas).
