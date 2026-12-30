---
title: Grabar y tocar
summary: El botón rojo de teletrack, las entradas de audio en una pista, tocar slices y notas con el teclado, disparar en sync y el retrig.
group: teletrack
---

## El botón rojo

teletrack graba desde su **miniatura** en el lienzo del composer. A la izquierda, debajo de `MIDI`, está el transporte de la máquina: grabar, play y stop.

![La miniatura de teletrack con la pista T8 elegida: como no tiene sample, la pantalla dice «no sample» y el botón rojo de grabar queda habilitado.](/img/shots/grabar-miniatura.png)

La regla que lo gobierna es simple: **graba en la pista elegida, y nunca encima de algo**. El botón sólo está habilitado si:

- la pista de audio **no tiene sample**, o
- la pista MIDI **no tiene trigs** en el pattern.

Mientras dura la toma, la pantalla de la miniatura se vuelve una casetera, con los carretes girando y el tiempo (o las notas) que lleva.

> **Nota:** ¿la pista ya tiene algo? Liberala con `CLEAR`: el de la barra de la onda saca el sample y el de la barra del secuenciador borra los trigs. Los dos preguntan antes, y `⌘Z` los deshace.

## Grabar audio

Una pista de audio graba lo que entra por la interfaz. Antes hay que decirle por dónde:

1. Entrá a teletrack y elegí una pista de audio vacía.
2. Apretá `i` (o el botón `INPUT` de la barra de la onda) y marcá las entradas: una sola graba en mono, dos en estéreo.
3. Volvé al lienzo y usá el botón rojo.

![El menú INPUT de una pista vacía. Acá no hay ninguna interfaz con entradas abierta, y el menú lo avisa: se eligen en la configuración.](/img/shots/grabar-input.png)

Las entradas que aparecen son las de la interfaz de audio elegida en la [configuración](/es/docs/configuracion). Si el menú sale vacío, como en la captura, es que todavía no hay ninguna abierta.

Al terminar, la toma queda cargada como sample de la pista. Es un archivo WAV en la carpeta `samples/` del proyecto.

### Guardar la toma

Una toma recién grabada es provisoria. Mientras está sin guardar, la barra de la onda dice `TAKE` y muestra el botón `SAVE TAKE`:

- `SAVE TAKE` abre un campo con un nombre propuesto. Escribí el tuyo y `Enter` se lo pone al archivo.
- Guardar el proyecto también la da por guardada, con su nombre provisorio.

Y hay una ventaja: sobre una toma sin guardar **se puede volver a grabar**. La nueva ocupa su lugar y el archivo de la anterior se borra. Así repetís hasta que salga, sin llenar el disco de intentos.

## Grabar notas MIDI

En una pista MIDI, el botón rojo graba las notas que llegan de un teclado o controlador. La pista necesita saber qué canal escuchar: apretá `i` en la barra del teclado.

![El menú INPUT de una pista MIDI: el canal que escucha (ninguno, 1 a 16 o todos) y, a la derecha, la llave THRU.](/img/shots/grabar-midi.png)

- Elegí un canal del `1` al `16`, o `ALL` para todos. `—` es ninguno.
- Cada nota que tocás enciende el trig del **paso más cercano**, con su nota, su velocity y su largo.
- Varias notas en el mismo paso forman un acorde, de hasta cuatro.
- Con **THRU** encendido, lo que tocás sale por el canal de la pista, para oírlo mientras grabás.

Para que las notas lleguen, el puerto del teclado tiene que estar ruteado a la máquina. Eso se hace desde el menú MIDI: está explicado en [MIDI](/es/docs/midi).

## Cuándo empieza y cuándo termina

El botón `U QUANT` (tecla `u`), al lado de `INPUT`, decide cómo se comporta el botón rojo.

![El menú U QUANT en una pista vacía: FREE, PLEN y una lista de pasos. 4 es un tiempo, 16 un compás y PLEN el pattern entero.](/img/shots/grabar-quant.png)

| Valor | Cómo graba |
|---|---|
| `FREE` | graba **mientras tenés el botón apretado** |
| un número | un clic arma la toma, que empieza en la próxima marca; otro clic la termina al llegar la siguiente |
| `PLEN` | lo mismo, con el largo del pattern como marca |

Los números son pasos: `4` es un tiempo y `16` un compás. Mientras espera la marca, el botón titila.

> **Idea:** para grabar un loop que cierre justo, poné `U QUANT` en `16` o en `PLEN` y dale play. La toma empieza y termina en el compás, y queda lista para repetirse sin editar nada.

Con el transporte detenido no hay marcas: graba siempre como en `FREE`.

## Entradas en vivo: la perilla INP

`INPUT` no sirve sólo para grabar. Una entrada elegida **se mezcla en vivo con la pista**, y así teletrack procesa un sinte, un micrófono o una bandeja como si fueran un sample más.

- La entrada se suma **antes de los efectos**: pasa por la cadena FX de la pista, por su volumen, su pan y su mute.
- Anda también en una pista sin sample.
- La perilla **INP**, en la página AMP, es la mezcla: en 0 % suena sólo la pista y en 100 % sólo la entrada.

`INP` se puede p-lockear y llevar en las scenes, como cualquier otra perilla. Con el crossfader podés fundir de un loop grabado a la entrada en vivo.

Con una entrada elegida, la cabecera de la pista (donde está su nombre) se vuelve un medidor de lo que entra: verde, amarillo desde −12 dB y rojo desde −3.

## Tocar con el teclado de la computadora

Las teclas `1` a `9` y `0` tocan siempre la pista elegida:

- En una **pista de audio**, disparan sus slices 1 a 10.
- En una **pista MIDI**, son un teclado: las teclas blancas de C3 (`1`) a E4 (`0`). La nota suena mientras la tecla está apretada.

Para tener más, prendé el **modo teclado** con `Bloq Mayús` (o la llave `KEYS` de la barra de título):

| Pista | Qué suma la fila `q` … `p` |
|---|---|
| audio | los slices 11 a 20 |
| MIDI | los sostenidos: `q` `w` `r` `t` `y` `i` `o` |

> **Ojo:** con el modo teclado prendido, esas letras dejan de ser atajos. Si de golpe `t` o `r` no hacen lo de siempre, mirá si quedó encendido.

Con la miniatura elegida en el lienzo funciona igual, sin abrir la ventana.

## Disparar samples a mano, en sync

Un clic en la onda toca el sample (o el slice) desde el principio. Con `⌘` + clic, desde donde hiciste clic.

Sobre una pista **con** sample, el mismo `U QUANT` hace otra cosa: dice **cuánto espera el sample antes de sonar** cuando lo disparás a mano. Es el *quantized trig* del Octatrack.

- `FREE`: suena ya.
- `PLEN`: al empezar el pattern.
- Un número de pasos: en la próxima marca (`4` = un tiempo, `16` = un compás).

Con un valor puesto, podés disparar un loop sin puntería: apretás cuando querés y entra en el compás. Mientras espera, el slice titila con una franja en la onda. `■ STOP`, en la misma barra, corta lo que suena en la pista y lo que estaba esperando.

Dos detalles: esto vale sólo para lo que tocás a mano (la secuencia nunca se cuantiza), y con el transporte detenido suena siempre ya. Un sample recién grabado hereda la espera con la que se grabó.

## Retrig: repetir el golpe

**Retrig** hace que un sample vuelva a sonar varias veces después de cada trig: redobles, ráfagas de hi-hat, tartamudeos.

Está en la página SRC, en dos perillas:

- **RTRG**: cuántas veces más suena (`OFF` = ninguna).
- **RTIM**: cada cuánto, en pasos. Va de `1/16` de paso a 8 pasos.

![La página SRC del hi-hat con RTRG en 6: después de cada trig, el sample se repite seis veces más, con la separación que marca RTIM.](/img/shots/grabar-retrig.png)

Un trig nuevo corta los retrigs que quedaban del anterior. Y como son perillas comunes, aceptan p-locks: tomá un paso con `k`, subí `RTRG` y el redoble aparece sólo ahí.

> **Nota:** no lo confundas con el botón `RETRIG` de la miniatura (o la tecla `Enter`), que vuelve a empezar **el pattern entero**.

## Para seguir

- [Grabar (el botón rojo)](/es/referencia/grabar-el-boton-rojo-de-la-miniatura-de-teletrack) y [Retrig](/es/referencia/retrig-teletrack), en la referencia.
- [Todas las teclas de teletrack](/es/referencia/teclas).
- [Efectos](/es/docs/efectos), para procesar lo que entra en vivo.
