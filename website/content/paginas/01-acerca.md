---
title: El proyecto
summary: Qué es telesintesis, de dónde viene y qué decisiones lo sostienen.
---

## Qué es

telesintesis es una suite de máquinas musicales. Un programa anfitrión, el **composer**, arma un estudio con ellas: las pone en un lienzo, mezcla su audio en un mixer de dieciséis canales y lleva el MIDI de una a otra con cables.

La máquina principal hoy es **teletrack**, un sampler y secuenciador de ocho pistas de audio y ocho MIDI. A su lado puede haber instrumentos VST, que entran como una máquina más, y aparatos externos que suenan por la interfaz de audio.

![El composer: las máquinas arriba, el mixer abajo.](/img/shots/composer.png)

## Por qué existe

Las grooveboxes de hardware tienen algo que el software suele perder: son un instrumento. Tienen un límite claro, cada control está siempre en el mismo lugar y, con el tiempo, las manos se las aprenden. La contracara es conocida: pantallas chicas, proyectos encerrados en una tarjeta, y nada de lo que hay en la computadora al alcance.

telesintesis quiere quedarse con lo mejor de los dos mundos:

- **La forma de trabajar del hardware.** Dieciséis teclas de trig, p-locks, scenes y un crossfader, patterns y bancos. Las inspiraciones están a la vista: el Octatrack para teletrack, el Digitone II para telefemme, y máquinas como el Minitaur para las que vienen.
- **Lo que una computadora hace bien.** Una pantalla grande donde se ve todo, deshacer para cada cosa, proyectos que son archivos de texto, tus plugins y tu interfaz de audio entera.
- **Un estudio, no un programa por máquina.** Todas las máquinas corren juntas, con el mismo reloj, y se conectan como se conectan los aparatos: con cables, en una patchera.

## Las decisiones de base

**Un solo proceso, un solo callback de audio.** Las máquinas se compilan dentro del anfitrión. No hay latencia entre ellas y el timing tiene precisión de sample.

**Tiempo real en serio.** En el camino del audio no se pide memoria, no se espera a nadie y no se toca el disco. La interfaz y el motor se hablan por colas que no bloquean.

**Proyectos legibles.** Un proyecto es un archivo `.teleproj` en TOML: se puede abrir con un editor, comparar entre versiones y guardar en git.

**Se ve como lo que es.** Un panel gris grafito, teclas grandes, pantallas encendidas y cables que cuelgan. Lo que se puede hacer está a la vista, y casi todo tiene su tecla.

**Escrito en Rust.** Por la seguridad en el código de tiempo real y porque el mismo código se puede llevar a macOS, Linux y Windows.

**Convive con lo que ya tenés.** Lee y escribe proyectos del Octatrack, carga plugins VST2 y VST3, habla MIDI clock y Ableton Link, y usa un APC40 mkII como superficie de control.

## Las máquinas

| Máquina | Qué es | Estado |
|---|---|---|
| **composer** | el anfitrión: lienzo, transporte, mixer, patchera | disponible |
| **teletrack** | sampler y secuenciador de 8 pistas de audio y 8 MIDI | disponible |
| **máquina VST** | cualquier instrumento VST, como una máquina más | disponible |
| **teledrumz** | caja de ritmos de 16 pads, con síntesis y samples | disponible |
| **telefemme** | sintetizador FM de cuatro operadores con 16 pistas | disponible |
| **teletaur** | sintetizador monofónico de bajos, con su secuenciador | disponible |

## Estado

telesintesis está en desarrollo activo y cambia seguido. Hoy se publica para macOS en Apple Silicon.

<p class="actions"><a class="cta" href="/es/descargar">Descargar para macOS</a> <a class="ghost" href="/es/docs/primeros-pasos">Primeros pasos</a></p>
