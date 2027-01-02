---
title: MIDI y sincronía
summary: Rutas MIDI entre máquinas y aparatos, el reloj de cada máquina, MIDI clock, Ableton Link y MIDI por la red local.
group: Conectar
---

Las máquinas de telesintesis se hablan por MIDI entre ellas y con lo que tengas enchufado: sintes, cajas de ritmo, controladores, otra computadora. Esta página cuenta cómo se arman esas rutas y cómo se pone todo a tiempo.

## Rutas: quién le manda a quién

Hay dos lugares para lo mismo. Usá el que te quede más cómodo.

### El menú MIDI de la máquina

En la barra de título de teletrack y de telefemme está el botón **midi**. Abre un menú con las otras máquinas, los puertos y el reloj de esa máquina:

- **midi in**: las máquinas y los puertos de los que recibe.
- **midi out**: las máquinas y los puertos a los que manda.

Son los mismos cables de la patchera: lo que cambies acá cambia allá. Se marcan de a varios, y lo que elijas se guarda con el proyecto. `↑` `↓` y `Enter` eligen; `Esc` o un clic afuera lo cierran.

![El menú MIDI de una teletrack: las máquinas y los puertos de entrada y de salida arriba, y la fuente del clock abajo, siguiendo al composer.](/img/shots/midi-menu.png)

### La patchera

`Shift` + `Tab` abre la patchera, donde cada máquina tiene sus jacks **MIDI IN**, **OUT** y **THRU**. Arrastrá de una salida a una entrada y queda el cable.

![La patchera con un cable MIDI recién tendido: del MIDI OUT de la teletrack al MIDI IN de la máquina VST.](/img/shots/midi-cables.png)

Todo sobre los cables, en [La patchera](/es/docs/patchera).

> **Idea:** un aparato que enchufás con el programa andando aparece en las listas al abrir la configuración o el menú MIDI de una máquina. No hace falta reiniciar.

## Qué escucha teletrack

- **Notas en los canales 1 a 8**: disparan las pistas de audio 1 a 8. La nota, relativa a C4, es la transposición; la velocity, el volumen.
- **Pistas MIDI (M1 a M8)**: mandan por su canal (`CHAN`) acordes de hasta 4 notas, con velocity, largo, arpegiador, dos CC y banco/programa.
- **THRU**: una pista MIDI con un canal de entrada elegido reenvía en vivo por su `CHAN` las notas, controles y pitch bend que le llegan. Sirve para tocar un sinte externo con tu teclado sin grabar nada, incluso con el transporte detenido.

Con un controlador genérico, el **CC 1** es el crossfader y los **CC 70 a 77** son los ocho primeros parámetros de la página actual (en una telefemme, una teledrumz o una teletaur, las ocho perillas de su miniatura). Si tenés un APC40 mkII, mirá [su página](/es/docs/apc40).

## El reloj de cada máquina

En el mismo menú MIDI, la parte **fuente del clock** decide de dónde toma el tiempo esa máquina:

| Fuente | Qué hace |
|---|---|
| `int` | Va a su propio tempo. Aparece la fila **tempo**, que se ajusta con `−` `+`, la rueda o `←` `→`. Arranca y para con el composer. |
| `ext · composer` | Sigue al composer. Es lo de siempre. |
| `ext · <puerto>` | Sigue al clock que entra por ese puerto MIDI. |

![La misma teletrack con la fuente del clock en «int»: aparece la fila «tempo» con su propio valor, y la barra de título pasa a decirlo.](/img/shots/midi-reloj.png)

Si pasás a `int` mientras suena, la máquina sigue desde donde iba. Y cuando no sigue al composer, la barra lo avisa al lado del botón: `INT 128.0 BPM`, `EXT Digitakt`.

> **Idea:** dos teletrack a tempos distintos en el mismo proyecto: dejá una en `ext · composer` y poné la otra en `int`.

## MIDI clock: mandar y seguir

El clock general se arma en la [configuración](/es/docs/configuracion), en la solapa **midi**.

### Mandar el tempo a tus aparatos

En **midi clock de salida**, marcá los puertos que tienen que recibir el clock del composer (24 ppq con start/stop). Pueden ser varios, y valen para todos los proyectos.

### Seguir un clock de afuera

1. En **midi clock de entrada**, elegí el puerto por donde llega.
2. En **clock del transporte**, pasá a `ext`. Es lo mismo que el botón **ext** de la barra de arriba.

Desde ahí, el transporte sigue al clock de ese puerto.

## Ableton Link

La tercera opción de **clock del transporte** es `link`. El composer se suma a la sesión de **Ableton Link** de la red local: todos los programas que lo tengan prendido (otra computadora con telesintesis, Live…) comparten tempo, compás y play/stop. No hay puertos ni direcciones que elegir.

- El que da play arranca en el próximo compás de los demás. Si está solo, arranca enseguida.
- El tempo que cambia uno, cambia en todos.
- El que se suma toma el tempo de la sesión.

Al lado dice cuántos más hay, y el botón de la barra pasa a decir `LNK`: encendido cuando hay alguien más. Un clic lo apaga. El MIDI clock de salida sigue saliendo igual.

## MIDI por la red local

En todas las listas de entradas y salidas MIDI hay un puerto más: **telesintesis net**. Une a las computadoras con telesintesis que lo usen: lo que una manda por él, les llega a las demás. Pasan notas, CC, cambios de programa y clock, en los dos sentidos.

- Se encuentran solas, por la red que las una: el wifi, un cable de red o un cable Thunderbolt/USB4 directo entre las dos.
- Al lado del nombre dice cuántas hay conectadas (en las capturas de arriba, `0`).
- Nada sale a la red hasta que algo lo usa, y un proyecto nuevo no lo agrega solo.
- Si se corta, se vuelve a conectar.

> **Nota:** para compartir sólo el tempo entre computadoras, conviene `link` antes que el clock por la red.

## Máquinas externas

Un sinte o una caja de ritmos de verdad puede ser una máquina más del proyecto. Una máquina externa junta tres cosas:

- el puerto MIDI del que recibimos,
- el puerto MIDI al que le mandamos,
- y las entradas de la interfaz de audio por donde vuelve su sonido.

Se declaran en el archivo del proyecto:

```toml
[[composer.external]]
name = "digitone"
midi_in = "Elektron Digitone"
midi_out = "Elektron Digitone"
audio_in = [3, 4]
```

Cada externa con `audio_in` es un canal del mixer: la mezclás y le ponés efectos como a cualquier otra.

> **Ojo:** el audio entra por la interfaz de **entrada** elegida en la [configuración](/es/docs/configuracion). Sin una elegida, esos canales quedan en silencio. La primera vez, macOS pide permiso de micrófono.

Sin proyecto, cada puerto MIDI del sistema aparece como una máquina externa: las máquinas les mandan y las escuchan.

## Para seguir

- El detalle completo: [referencia de MIDI](/es/referencia/midi) y [máquinas externas](/es/referencia/maquinas-externas).
- Llevar el audio de una máquina a un canal: tutorial [Conectar al mixer](/es/tutoriales/conectar-al-mixer).
- Todas las teclas: [referencia de teclas](/es/referencia/teclas).
