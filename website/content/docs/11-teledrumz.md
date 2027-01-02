---
title: teledrumz
summary: Una caja de ritmos de 16 pads, con síntesis y samples en cada uno, scenes con crossfader y su propio secuenciador.
group: teledrumz
---

**teledrumz** es una caja de ritmos: 16 pads, cada uno con un sonido sintetizado y, si querés, un sample encima. Tiene su secuenciador, 16 scenes y un crossfader para pasar de una a otra. Está inspirada en el Analog Rytm.

![La miniatura de teledrumz: los 16 pads, la pantalla, las ocho perillas, el crossfader y los pasos.](/img/shots/teledrumz-miniatura.png)

## Empezar

1. Con **+ agregar máquina**, elegí `teledrumz`.
2. Hacé clic en un pad: suena, y queda elegido. Cuanto más arriba, más fuerte.
3. Abajo, los dieciséis pasos son los del pad elegido: un clic prende uno.
4. Apretá `espacio` para escuchar.

El pad 1 está abajo a la izquierda, y el color dice de qué familia es su sonido: bombos en coral, cajas en amarillo, toms en turquesa, platillos en violeta y el resto en rosa.

Para ver todo junto, abrila con doble clic en su pantalla.

![El detalle de teledrumz: a la izquierda los pads, a la derecha el sonido completo y abajo la secuencia.](/img/shots/teledrumz.png)

## Los modos de los pads

| Modo | Los pads… |
|---|---|
| **tocar** (`play`) | tocan los 16 sonidos |
| **mute** | callan o sueltan cada pista |
| **cromático** (`chrom`) | tocan el sonido elegido en 16 notas; `,` y `.` cambian de octava |
| **16 vel** | tocan el sonido elegido con 16 fuerzas (sólo en el detalle) |
| **scene** | son las 16 scenes |

Con el teclado, `1` `2` `3` `4` tocan la fila de arriba. Con **teclado** prendido (o `⇪`), también `q w e r`, `a s d f` y `z x c v`: las mismas cuatro filas que los pads.

## El sonido

Cada pad tiene una fuente sintetizada y un sample, que suenan juntos y pasan por el mismo filtro, la misma envolvente y el mismo LFO.

| Panel | Qué hace |
|---|---|
| **syn** | El modelo: bombos, cajas, toms, hi-hats, platillos, cencerros, sintes y ruido. Las ocho perillas cambian con cada uno. |
| **sample** | El archivo cargado: afinación, principio, final, loop y nivel. |
| **filtro** | Siete tipos, con su envolvente. |
| **amp** | La envolvente de volumen, la saturación, los envíos a delay y reverb, el pan y el volumen. |
| **lfo** | Uno por pad, a cualquier parámetro. |

**choke** junta pads que se cortan entre sí, como el hi-hat cerrado y el abierto.

**guardar** guarda el sonido del pad con el nombre que le pongas, y queda disponible en todos tus proyectos.

## Cargar un sample

1. Elegí un pad y apretá **l samples** (o `l`).
2. Entrá en una carpeta con `→` y salí con `←`. Escribir busca en la que está abierta.
3. `espacio` lo escucha. Con **escuchar con la síntesis**, lo oís junto al sonido del pad.
4. `Enter` lo carga. Un clic en otro pad cambia el destino, y podés seguir cargando.

![El navegador de samples ocupa el lugar del sonido; los pads siguen a la vista.](/img/shots/teledrumz-samples.png)

También podés soltar un archivo del Finder sobre un pad. Con **sacar**, el pad se queda sólo con la síntesis.

## Las scenes y el crossfader

Una **scene** es una lista de cambios sobre el kit: «la caja con más reverb, el hi-hat más corto». El crossfader pasa de la scene `A` a la `B`, con todos los puntos intermedios.

1. Apretá **scene** (o `s`) y elegí una con un clic.
2. Girá cualquier perilla, de cualquier pad: el valor queda en la scene, y el sonido del kit no cambia. Para mover otro pad, elegilo con las flechas.
3. Apretá **A** o **B** y después un pad: esa scene va a ese lado.
4. Mové el crossfader.

![El modo scene: la 1 en A, la 3 en B, y abajo lo que cambia la elegida.](/img/shots/teledrumz-scene.png)

La lista muestra el valor del kit (**base**), el de la scene y lo que suena **ahora**. Lo que no tiene puntos intermedios, como el tipo de filtro, cambia a mitad de camino.

> **Idea:** dejá una scene vacía en `A` y armá la otra en `B`. El crossfader va del kit como es a la versión cambiada.

## Los pasos

En la vista **step** están los del pad elegido; en **las 16** (`v`), los de todos.

![La vista las 16: una fila por pad.](/img/shots/teledrumz-16.png)

- Un clic pone o saca un trig, y arrastrar arriba o abajo cambia su fuerza.
- Cada paso puede tener acento, condición, probabilidad, retrig, microtiming, nota y largo.
- **euclidiano** reparte parejos los golpes que le pidas.
- **largo** llega a 64 pasos, y con **por pista** cada pad tiene el suyo y su velocidad.
- **duplicar** copia lo que hay a continuación y hace el doble de largo el pattern.

Para p-lockear, elegí el paso, apretá `k` y mové cualquier perilla: el valor queda sólo ahí. `k` otra vez lo suelta.

## Grabar tocando

Con **grabar** (`g`) y el transporte andando, lo que tocás queda en la secuencia: los golpes con su fuerza, las notas del modo cromático y los movimientos de las perillas, como p-locks. Con **cuantizar**, los golpes van justo al paso; sin él, quedan donde los tocaste.

## Kits y patterns

`Tab` muestra los 128 patterns. Un **kit** son los 16 sonidos, las scenes y las perillas de la miniatura, y cada pattern elige uno de los del proyecto. Varios pueden usar el mismo: si lo cambiás, cambia en todos.

> **Ojo:** para probar variaciones sin tocar los otros patterns, abrí la lista del kit y elegí **guardar una copia como…**.

Un proyecto nuevo trae ocho kits. `⌘C` copia el pattern del cursor y `⌘V` lo pega, en la misma teledrumz o en otra: va con su kit y sus samples.

## Las perillas de la miniatura

Las ocho perillas mueven lo que vos elijas, de cualquier pad: en el detalle, doble clic en la perilla del parámetro, y elegí una de la `a` a la `h`. Se guardan con el kit. Las perillas de un APC40 mueven estas mismas ocho.

## Con MIDI y con el APC40

- Los pads se tocan desde afuera por el canal 10, con el mapa de batería General MIDI. Ver [MIDI](/es/docs/midi).
- En un [APC40 mkII](/es/docs/apc40), con el detalle abierto, los pads de la izquierda son los 16 de teledrumz.

Todas las teclas están en la [referencia](/es/referencia/teclas).
