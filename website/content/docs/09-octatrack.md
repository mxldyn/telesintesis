---
title: El Octatrack
summary: Importar y exportar proyectos del Octatrack desde teletrack, qué viaja y qué no, y cómo mover o renombrar un proyecto.
group: teletrack
---

## Ida y vuelta

teletrack está pensada como un Octatrack, y por eso puede **leer y escribir sus proyectos**. Podés traer un set que armaste en la máquina para seguirlo en la computadora, o armar algo acá y llevártelo en la tarjeta.

Las dos cosas se hacen desde la vista PATTERNS. Entrá a teletrack y apretá `Tab`. Al pie de la vista están los dos botones:

![La vista PATTERNS: abajo a la derecha, los botones «i importar octatrack» y «e exportar octatrack».](/img/shots/patterns.png)

| Tecla | Qué abre |
|---|---|
| `i` | importar un proyecto del Octatrack |
| `e` | exportar este teletrack como proyecto del Octatrack |

Las dos abren la misma pantalla: una lista de carpetas a la izquierda y las opciones a la derecha. `Tab` pasa de importar a exportar.

## Moverse por las carpetas

| Tecla | Qué hace |
|---|---|
| `↑` `↓` | mover |
| `→` | entrar a la carpeta |
| `←` | volver |
| `v` | ir a los volúmenes (ahí aparece la tarjeta) |
| `s` | qué pasa con los samples |
| `g` | hacerlo: importar o exportar |
| `Tab` | pasar de importar a exportar |
| `Esc` | cerrar |

## Importar

![La pantalla de importar: la lista de carpetas a la izquierda y, a la derecha, la opción de los samples y el aviso de lo que se va a reemplazar.](/img/shots/octatrack-importar.png)

Buscá la carpeta del proyecto. Las que tienen un proyecto del Octatrack adentro (un archivo `project.work`) **aparecen marcadas**. Con el cursor sobre una, `Enter` o `g` lo importa.

> **Ojo:** importar **reemplaza lo que tiene ese teletrack**: sus bancos, parts, patterns, scenes y samples. Si querés conservar lo que había, guardá el proyecto antes, o importá en una teletrack nueva. `⌘Z` deshace.

### Qué se trae

Casi todo:

- **Los bancos** que tienen patterns usados.
- **Las parts**, como están ahora (no las guardadas).
- **Las scenes**.
- **El pool de samples**, con sus recortes, slices, punto de loop, tempo y espera.
- **Los trigs**, con sus locks, sus condiciones y su microtiming.
- **Las ocho pistas MIDI**, con su arpegiador.
- **Los efectos**, convertidos a los de telesintesis que los emulan: filtro, EQ DJ, phaser, flanger, chorus, spatializer, filtro peine, compresor, eco y las tres reverbs.
- **El retrig**: `RTRG` y `RTIM` pasan a las perillas de la página SRC.

Se leen los proyectos del sistema de fábrica y los de octamax.

### Qué no se trae

Algunas cosas no tienen equivalente y quedan afuera:

- el **EQ paramétrico**,
- el **lo-fi**,
- las máquinas **Pickup** y **Neighbor**,
- los **trigs de los grabadores**.

No hay que adivinar qué se perdió: el recuadro de la derecha **cuenta qué quedó afuera y dónde** (banco, part o pattern, y pista). Con `c` copiás ese informe al portapapeles, para revisarlo con calma.

> **Nota:** el tempo del proyecto del Octatrack se informa, pero no cambia el de telesintesis. Si hace falta, ponelo a mano en la barra de arriba.

### Los samples al importar

La tecla `s` elige entre dos caminos:

![La misma pantalla con la opción de samples en «copiar al proyecto».](/img/shots/octatrack-importar-copiar.png)

- **Dejarlos donde están**: el proyecto apunta a los archivos de la tarjeta o de la carpeta original. Es rápido y no duplica nada, pero necesita que esa carpeta siga ahí.
- **Copiar al proyecto**: los copia a la carpeta `samples/` del proyecto. Para esto el proyecto tiene que estar guardado.

Los slices se guardan junto a cada sample, salvo que el sample ya tuviera los suyos.

> **Idea:** si importás directo desde la tarjeta, elegí copiar. Cuando la saques, el proyecto va a seguir sonando.

## Exportar

![La pantalla de exportar: los samples, para qué sistema se arma y el botón que crea la carpeta del proyecto en el lugar elegido.](/img/shots/octatrack-exportar.png)

Navegá hasta la carpeta donde querés dejarlo y apretá `g`. Ahí adentro se arma una carpeta con el proyecto completo: `project.work`, `markers.work`, los bancos y los arreglos.

Hay dos opciones:

- **`s`, los samples**: se copian a una carpeta `AUDIO/` al lado, como en un set del Octatrack, o el proyecto los referencia donde están.
- **`o`, el sistema**: para qué sistema se arma, el de fábrica o octamax.

![Exportar con los samples copiados a AUDIO/ y el proyecto armado para octamax.](/img/shots/octatrack-exportar-set.png)

> **Ojo:** si no copiás los samples, el proyecto exportado sirve en la computadora pero **no en la tarjeta**: la máquina no va a encontrar los archivos. Para llevarlo al Octatrack, copialos.

### Los límites de la máquina

teletrack llega más lejos que el Octatrack en varias cosas, así que al exportar hay un recorte:

- Van **los primeros 16 bancos**.
- Van **64 pasos por pista**. Lo que una pista tenga más allá no viaja.
- Los samples de más de 30 segundos van a slots **STATIC** y el resto a **FLEX**.
- El Octatrack toca a **44,1 kHz**: lo que esté a otra frecuencia queda anotado en el informe.
- Las doce escalas del arpegiador son de octamax.

## Mover o renombrar un proyecto

Con o sin Octatrack de por medio, tarde o temprano vas a querer mudar un proyecto: a otro disco, a otra carpeta, con otro nombre. teletrack está preparada para eso.

El proyecto nombra sus samples **desde su propia carpeta**:

- los de adentro, como `samples/x.wav`;
- los de una carpeta vecina, como `../AUDIO/x.wav` (hasta tres carpetas hacia arriba);
- lo que está más lejos o en otro disco, con la ruta entera.

En la práctica, eso significa que podés:

- **renombrar** el archivo del proyecto o su carpeta, y
- **mudarlo**, siempre que lo muevas junto con las carpetas que usa.

### Si un sample no aparece

Si al abrir, un sample no está donde el proyecto dice, teletrack **lo busca por su nombre**: en la carpeta del proyecto, en la de arriba y en las que tienen adentro. Te avisa cuántos encontró así, y al guardar quedan nombrados en su lugar nuevo.

Un sample que no aparece por ningún lado deja su lugar en silencio y lo avisa en la barra de mensajes. El resto del proyecto abre igual.

> **Idea:** para que un proyecto sea fácil de mudar o de compartir, guardalo con los samples copiados adentro. Queda todo en una sola carpeta, y moverla es mover el proyecto entero.

## Para seguir

- [Octatrack: importar y exportar](/es/referencia/octatrack-importar-y-exportar-teletrack), con el detalle completo.
- [Mover o renombrar un proyecto](/es/referencia/mover-o-renombrar-un-proyecto-teletrack).
- [Patterns y bancos](/es/docs/patterns): para llevar un solo banco de un proyecto a otro no hace falta pasar por el Octatrack.
- [Primeros pasos](/es/docs/primeros-pasos), para guardar y abrir proyectos.
