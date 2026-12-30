---
title: El mixer
summary: Los dieciséis canales de la pantalla principal, los envíos a reverb y delay, el detalle de cada canal y el principal.
group: El composer
---

## Dieciséis canales y un principal

El mixer ocupa la parte de abajo del [composer](/es/docs/composer). Tiene **dieciséis canales** y, a la derecha, el **principal** (`master`), que es por donde sale todo.

Cada máquina que agregás entra sola por el primer canal libre, así que al principio no hay nada que conectar.

![El mixer entero: dieciséis tiras con pan, envíos, fader y medidor, y el principal a la derecha.](/img/shots/composer.png)

## Una tira, de arriba abajo

- **La cabecera**: el número del canal y su nombre (el de lo que le entra). Un clic en ella, o en sus tres puntos, abre el detalle del canal.
- **`pan`** y los envíos **`a`** y **`b`**: tres perillas.
- **El fader**, con su medidor al lado.
- **Al pie**: los dB, y las teclas **`M`** (mute, azul) y **`S`** (solo, roja).

Las perillas y los faders se arrastran o se mueven con la rueda: hacia arriba, sube.

| Tecla o gesto | Acción |
|---|---|
| `←` `→` | canal anterior / siguiente |
| `↑` `↓` · `PgUp` `PgDn` | volumen |
| `m` | mute |
| `Enter` | abre el detalle del canal |
| `⌫` o `Supr` | el fader vuelve a 0 dB |
| `⌫` después de tocar una perilla con el ratón | esa perilla vuelve a su lugar (el medio, o cero en los envíos) |
| clic en los dB | baja el canal al mínimo (`-inf`) |
| `1`…`0` · `Q`…`Y` (sin una máquina elegida) | mutean los canales 1 a 10 · 11 a 16 |

## Los envíos y los retornos

Los canales **15** y **16** vienen preparados como **retornos**: el 15 se llama `reverb` y el 16, `delay`. De entrada, el envío `a` de los canales va al 15 y el envío `b` al 16.

Así que para ponerle reverb a algo no hace falta armar nada: subí la perilla `a` de su tira. Para delay, la `b`. El fader del canal 15 o 16 dice cuánto de ese efecto vuelve a la mezcla.

![El canal 15 por dentro: sin entrada propia, con una reverb en la cadena y la salida al principal.](/img/shots/mixer-retorno.png)

> **Idea:** un retorno es un canal como cualquier otro. Podés cambiarle el efecto, sumarle otro detrás o usarlo para otra cosa.

## Las tres vistas

En la pantalla principal, `Tab` pasa por tres tamaños del mixer:

1. **Entero**: pan y envíos, y el fader con su medidor a lo alto. Es la vista de siempre.
2. **Perillas**: aparece el **ecualizador** en columna y más grande (`high`, `mid`, `low`), con las dos perillas de sus cruces debajo; después pan y envíos, y el fader acostado.
3. **Colapsado**: sólo las etiquetas de los canales. Le deja la ventana al lienzo.

![La vista de perillas: el ecualizador de tres bandas de cada canal, con sus cruces en 250 Hz y 2,5 kHz.](/img/shots/mixer-perillas.png)

![El mixer colapsado: sólo las cabeceras, y todo el lugar para las máquinas.](/img/shots/mixer-colapsado.png)

### El ecualizador

Es el de un mixer de DJ, pensado para tocar:

- Cada perilla, **en el medio, no actúa**.
- Al **mínimo** saca su banda del todo.
- Al **máximo** la sube 6 dB.
- Los cruces arrancan en 250 Hz y 2,5 kHz, y se mueven con las dos perillas chicas: de 80 a 800 Hz el de abajo y de 0,8 a 8 kHz el de arriba.

Va después de los efectos del canal y antes de los envíos y el fader. Las perillas se pegan solas al medio, para volver al punto neutro sin mirar.

## El detalle de un canal

`Enter` sobre un canal (o un clic en los tres puntos de su cabecera) abre su detalle. Arriba se ve el **recorrido de la señal** como una cadena de nodos:

**ENTRADA → hasta cuatro efectos → SALIDA**, y colgando más abajo, los dos **envíos**.

Un clic en un nodo muestra abajo sus controles.

### Entrada

De dónde viene el canal: una máquina, una máquina externa con audio o un par de entradas de la interfaz (`IN 1/2`, `IN 3/4`…). Al lado está la **ganancia** de entrada, de −24 a +23,6 dB (en 0 dB no actúa), y el medidor de lo que entra a la cadena, ya con esa ganancia.

> **Nota:** los pares de entradas aparecen cuando hay una interfaz de entrada elegida en la [configuración](/es/docs/configuracion).

### Efectos

El `+` de la cadena abre el menú para agregar un efecto; caben hasta cuatro. Otro clic sobre el efecto elegido lo cambia y `×` lo quita. Son los mismos efectos de teletrack, con las mismas perillas: están contados en [Efectos](/es/docs/efectos).

### Salida

A dónde va el canal: al principal, a otro canal o directo a un par de salidas físicas de la interfaz. Acá están también el **volumen**, el medidor de lo que sale, el pan, mute y solo.

### Envíos: PRE o POST

Cada envío dice a qué canal (o par de salidas) manda, cuánto, y de dónde se toma:

- **POST** (después del fader): sigue al volumen y al pan del canal. Si bajás el canal, baja el envío. Es lo normal para una reverb.
- **PRE** (antes del fader): el volumen y el pan no lo cambian; el mute sí lo calla. Sirve para armar una mezcla aparte, por ejemplo para auriculares.

El dibujo lo muestra: un envío POST cuelga del nodo de salida; uno PRE, del nodo anterior.

![El detalle del canal 1: arriba el recorrido de la señal y, elegido, el envío A, que va al canal 15 (reverb) POST fader.](/img/shots/mixer-envio.png)

### Con el teclado

`Tab` y `Shift` + `Tab` recorren los nodos, `←` `→` mueven la perilla del nodo, `f` cambia PRE / POST en un envío, `e` agrega un efecto y `Esc` vuelve al mixer. La tabla entera está en la [referencia del canal](/es/referencia/el-canal).

Doble clic en una perilla la vuelve a 0 dB (el pan, al centro). Arriba, en la barra de título, el visor `nombre` deja escribirle un nombre al canal.

## El principal

El `master` se abre igual: `Enter` sobre su tira o un clic en su cabecera. Es un canal más, **sin envíos**:

- Su **entrada** es lo que los canales le mandan. La lista los muestra, y elegir uno abre ese canal.
- Después van hasta cuatro efectos, para toda la mezcla.
- Su **salida** tiene el volumen, el medidor y el par de salidas de la interfaz por el que sale (`OUT 1/2`, `OUT 3/4`…).

![El principal por dentro: los canales que le llegan, su ganancia, y la salida por OUT 1/2.](/img/shots/mixer-master.png)

> **Ojo:** a los canales no se les ofrece como salida directa el par que usa el principal.

Todo lo que cambiás en la entrada o la salida de un canal se ve también como un cable en [la patchera](/es/docs/patchera): son dos maneras de mirar lo mismo. El tutorial [Conectar al mixer](/es/tutoriales/conectar-al-mixer) lo recorre paso a paso.
