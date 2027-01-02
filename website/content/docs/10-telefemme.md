---
title: telefemme
summary: Un sintetizador FM de cuatro operadores con 16 pistas y su propio secuenciador, pensado a partir del Digitone II.
group: telefemme
---

**telefemme** es un sintetizador FM de cuatro operadores con secuenciador: 16 pistas, 16 voces que se reparten entre todas y 128 patterns. Está inspirada en el Digitone II: pocos controles que dan mucho, y todo se puede p-lockear.

![La miniatura de telefemme: la pantalla con el algoritmo, las ocho perillas y las dieciséis teclas.](/img/shots/telefemme-miniatura.png)

## Empezar

1. Con **+ agregar máquina**, elegí `telefemme`.
2. En la miniatura, las dieciséis teclas son los pasos: un clic prende uno.
3. Apretá `espacio` para escuchar.

Cada pista ya viene con un sonido: bajo, teclado, campana, pad, bombo, caja, hi-hat… Los botones **1** a **16** eligen la pista, y con **keys** las dieciséis teclas la tocan.

Para ver todo junto, abrila con doble clic en su pantalla.

![El detalle de telefemme: arriba las 16 pistas, en el medio el sonido completo y abajo la secuencia.](/img/shots/telefemme.png)

## Las perillas de la miniatura

Las ocho perillas mueven lo que vos elijas, de cualquier pista:

1. En el detalle, hacé doble clic en la perilla del parámetro que querés tener a mano.
2. En la lista, elegí una de las ocho, de la `a` a la `h`.

En la miniatura muestra el nombre del parámetro y el número de su pista, y sigue ahí aunque elijas otra. Para soltarla, elegí la misma fila otra vez. Cada pattern tiene sus asignaciones: si copiás uno, van con él. Las perillas de un APC40 mueven estas mismas ocho.

## El sonido

En FM, un oscilador (el **modulador**) mueve la frecuencia de otro (el que se oye). Cuanto más fuerte lo mueve, más brillante suena.

| Control | Qué hace |
|---|---|
| **Algoritmo** | Quién modula a quién. En el dibujo, las cajas llenas se oyen y las otras modulan. |
| `c` `a` `b1` `b2` | La relación de cada operador con la nota. Números enteros suenan afinados; los demás, metálicos. |
| `lev` de **env a** y **env b** | Cuánto modulan A y el grupo B: el brillo. |
| `atk` `dec` `end` | Cómo cambia ese brillo con el tiempo. |
| `harm` | Suma armónicos a los operadores. |
| `fdbk` | Un operador que se modula a sí mismo: de un seno a casi ruido. |
| `mix x-y` | Cuánto se oye de cada una de las dos salidas. |

> **Idea:** para empezar, elegí un preset parecido a lo que buscás y mové sólo `lev` y `dec` de las dos envolventes. Con eso va la mitad del camino.

Después vienen el filtro, la envolvente de volumen, los efectos y tres LFO que pueden mover cualquier parámetro. Los puntos de las curvas también se arrastran.

## Los presets

Un clic en el nombre del preset (o `l`) abre la lista. **guardar** guarda el sonido de la pista con el nombre que le pongas, y queda disponible en todos tus proyectos.

![La lista de presets abierta sobre el detalle.](/img/shots/telefemme-presets.png)

## Los pasos

En la vista **step**, un clic prende o apaga un paso. Abajo se ve lo que tiene el que elegiste (`⌘`clic lo elige sin tocarlo):

- **Las notas**: hasta ocho, cada una con su volumen, su largo y su corrimiento.
- **La condición**: que toque sólo la primera vuelta, una de cada cuatro, con cierta probabilidad…
- **Los p-locks**: los parámetros que cambian sólo en ese paso.

Para p-lockear, apretá `k` y mové cualquier perilla: el valor queda en ese paso. `k` otra vez lo suelta.

![Un paso tomado: las perillas con p-lock muestran su valor sobre rosa, y abajo está la lista.](/img/shots/telefemme-plock.png)

Con `j`, un paso sin nota también puede cambiar parámetros: es un **lock trig**, y se ve amarillo.

## El roll

`v` pasa al roll. Un clic en lo vacío dibuja una nota, arrastrarla la mueve y arrastrar su final la estira. Con **elegir** marcás varias para moverlas juntas.

![El roll con los acordes de la pista de teclado.](/img/shots/telefemme-roll.png)

Elegí una escala y prendé **sólo la escala** para que no haya notas equivocadas.

## Los patterns

`Tab` muestra los 128. Cada pattern guarda sus 16 sonidos, así que cambiar de pattern puede cambiar todo. Si está sonando, entra al final del que suena, o cada tantos pasos si se lo decís en **cambio**.

`⌘C` copia el pattern del cursor y `⌘V` lo pega, en la misma telefemme o en otra: va con sus sonidos, sus efectos y las perillas de la miniatura.

Con **por pista**, cada pista tiene su largo y su velocidad.

## Traer lo de un Digitone

Si tenés un Digitone o un Digitone II, podés traer sus proyectos y sus sonidos:

1. Guardalos en la computadora con Elektron Transfer, o como un volcado SysEx.
2. Apretá `i` (o el botón **importar digitone**, al lado del preset), o soltá el archivo sobre el detalle de telefemme.
3. A la derecha ves qué trae. Con `p` entran los patterns; con `s`, los sonidos quedan entre tus presets; y un clic en un sonido lo pone en la pista elegida.

Abrir el archivo no cambia nada, y si traer los patterns pisa los tuyos, antes pregunta.

Abajo ves lo que no pasa, como el arpegiador o las pistas MIDI. El motor está medido perilla por perilla contra un Digitone real; lo que más se aparta es la reverb. El detalle está en la [referencia](/es/referencia/digitone-importar-proyectos-y-sonidos-telefemme).

## Con MIDI y con el APC40

- Cada pista se toca desde afuera por su canal MIDI: la 1 por el 1, la 2 por el 2… Se cambia en **midi**, arriba del teclado. Ver [MIDI](/es/docs/midi).
- En un [APC40 mkII](/es/docs/apc40), con el detalle abierto, los pads son los pasos de la pista.

Todas las teclas están en la [referencia](/es/referencia/teclas).
