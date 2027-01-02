---
title: La patchera
summary: La parte de atrás del rack: cables de audio y de MIDI entre las máquinas, el mixer y las interfaces.
group: El composer
---

## La parte de atrás del rack

Desde el [composer](/es/docs/composer), `Shift` + `Tab` da vuelta el rack y muestra **la patchera**: todos los jacks de todas las máquinas, y los cables que los unen. Otro `Shift` + `Tab` (o `Esc`) vuelve.

Todo lo que el programa conecta solo cuando agregás una máquina está acá, a la vista, y se puede cambiar tirando de un cable.

![La patchera con cuatro pistas de teletrack enchufadas a canales propios, la salida de la VST en el canal 2 y un cable MIDI entre las dos máquinas.](/img/shots/patchera.png)

## Qué hay en cada panel

De arriba abajo:

- **Un panel por máquina**, con sus salidas de audio y sus tres jacks MIDI. Una teletrack tiene además las entradas de audio de sus pistas.
- **Un panel por cada interfaz de audio** del sistema, con su nombre y sus pares de entradas y de salidas.
- **`CLOCK`**, con su salida MIDI.
- **Un panel por máquina externa**, si el proyecto tiene alguna.
- **El mixer**, abajo: en la fila de arriba la **entrada** de sus dieciséis canales y en la de abajo sus **salidas**, con la del principal (`MAIN`) al final.

Hay dos clases de jack, y no se mezclan:

| Jack | Lleva |
|---|---|
| redondo, de metal | audio (estéreo) |
| de cinco contactos | MIDI |

![Un proyecto recién armado: cada máquina va por su salida principal a un canal, y el MAIN del mixer a las salidas de la interfaz.](/img/shots/patchera-vacia.png)

## Tender un cable

**Arrastrá de una salida a una entrada** (o al revés, da igual). Mientras arrastrás se encienden los jacks donde ese cable puede ir.

![A mitad de camino: el cable sale de T1 y los jacks de entrada del mixer se encienden para mostrar dónde puede ir.](/img/shots/patchera-arrastrando.png)

El cable sale de un color al azar, cuelga y se balancea un rato hasta quedarse quieto. El color se guarda con el proyecto.

## Sacar un cable

- **Tirá de la ficha que está en la entrada** y soltala en cualquier lado. O llevala a otra entrada, para mudarla.
- `⌫` con el ratón sobre un jack le saca **todos** sus cables.

## Cuántos cables entran en un jack

La regla que ordena todo:

- A una **entrada de audio** llega un solo cable. Si enchufás otro, reemplaza al que estaba.
- A una **entrada MIDI** pueden llegar varios, por ejemplo dos teletracks a la misma interfaz, y lo que traen se mezcla. Al tirar de la ficha sale el último que enchufaste.
- Una **salida** puede ir a varias entradas.

> **Nota:** la entrada de un canal acá es la misma «entrada» de [su detalle en el mixer](/es/docs/mixer). Lo que cambiás en un lado se ve en el otro.

## Saber a dónde va un cable

Con muchos cables cruzados, dejá el ratón quieto sobre un jack: la barra de abajo dice a dónde va, y sus cables quedan encendidos sobre los demás.

![El ratón sobre la entrada del canal 3: su cable se enciende y abajo dice que viene de la pista 1 de la teletrack.](/img/shots/patchera-pista.png)

## Las pistas de teletrack, por separado

El panel de una teletrack tiene una salida por pista de audio (`T1`…`T8`) además de `MAIN`. Al principio todo sale junto por `MAIN`, a un solo canal.

Si enchufás una pista a un canal propio, esa pista **deja de sonar por `MAIN`**: sale sólo por su canal, con su volumen, su pan y sus efectos de pista. Así no se oye dos veces. Al desenchufarla, vuelve a `MAIN`.

> **Idea:** sacá el bombo y el bajo a canales propios para ecualizarlos por separado, y dejá el resto de las pistas juntas por `MAIN`.

### Audio hacia una pista

Arriba de las salidas, `AUDIO IN` tiene una entrada por pista. Tendé un cable de un par de entradas de tu interfaz a `T7`, por ejemplo, y lo que tengas enchufado ahí se mezcla en la pista 7, con sus efectos.

Es lo mismo que elegir las entradas con el botón `I INPUT` de la pista: lo que cambiás en un lado se ve en el otro. Y como todo el sonido de una pista, es de la **part** en uso, que se lee al lado de `AUDIO IN`.

También puede entrar **otra máquina**: llevá el `OUT` de una telefemme a `T3` y pasa por la pista 3, con sus efectos, sus escenas y la grabación. La perilla `INP` de la pista dice cuánto entra.

- La máquina sigue sonando por su canal del mixer. Para oírla sólo por la pista, sacale ese cable.
- Dos teletracks no pueden escucharse entre sí: se realimentarían.
- Un cable trae los dos lados del par, en estéreo. Para uno solo, en mono, está el botón.

Una [teletaur](/es/docs/teletaur) también tiene su `AUDIO IN`, con una sola entrada: lo que enchufes ahí pasa por su filtro.

## MIDI: IN, OUT y THRU

Cada máquina tiene tres jacks MIDI:

- **`IN`**: lo que le llega.
- **`OUT`**: lo que la máquina toca.
- **`THRU`**: repite lo que le llega por `IN`. Sirve para encadenar aparatos.

Para que las pistas MIDI de una teletrack toquen un instrumento VST, por ejemplo, alcanza con un cable del `OUT` de una al `IN` del otro.

![Un cable MIDI del OUT de la teletrack al IN de la máquina VST; la barra de abajo lo confirma.](/img/shots/patchera-midi.png)

Una máquina externa muestra el `MIDI IN` y el `MIDI OUT` de sus puertos. Y una máquina no se enchufa a sí misma.

> **Nota:** son las mismas rutas del menú MIDI de cada máquina. Más sobre esto en [MIDI](/es/docs/midi).

## Las salidas del mixer

- **`MAIN`** va siempre a un par de salidas de la interfaz. Para cambiarlo, llevá su ficha a otro par.
- Un canal **sin cable** en su salida va al principal. No hace falta enchufar nada para que suene.
- Un canal **enchufado a un par de la interfaz** sale directo por ahí, sin pasar por el principal. Es la forma de mandar algo a otra salida física: un efecto externo, otra mesa, una grabadora.
- Al par que usa el principal no se enchufan canales.

![El ratón sobre la salida del canal 2, que no tiene cable: la barra de abajo dice que va al principal.](/img/shots/patchera-directa.png)

## Las interfaces de audio

La patchera muestra **todas** las interfaces de audio del sistema, no sólo la que estás usando. Las que no están abiertas se ven **apagadas**, con su nombre en gris.

Cuál se abre para la salida y cuál para la entrada se elige en la [configuración](/es/docs/configuracion).

### Los cables no se pierden

Los cables son de la interfaz con la que se hicieron. Si esa interfaz no está (la desenchufaste, o abrís el proyecto en otra computadora):

- sus cables **no se pierden**, ni pasan a la interfaz que haya;
- quedan guardados en el proyecto y se ven apagados en el panel de esa interfaz;
- **vuelven solos** cuando se la abre otra vez.

> **Ojo:** un cable nuevo en la misma entrada (o en la misma salida del mixer) reemplaza al que estaba guardado.

Así un proyecto armado en el estudio, con su placa de muchas salidas, se puede abrir en la notebook sin desarmar nada.

## Para seguir

- [Conectar al mixer](/es/tutoriales/conectar-al-mixer): el tutorial, paso a paso.
- [El mixer](/es/docs/mixer): lo mismo, visto desde las tiras de canal.
- [La referencia de la patchera](/es/referencia/la-patchera): todas las reglas, en detalle.
