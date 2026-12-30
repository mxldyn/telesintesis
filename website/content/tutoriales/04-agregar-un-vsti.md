---
title: Agregar un VSTi
summary: Sumar un instrumento VST como una máquina más y tocarlo desde una pista MIDI de teletrack.
time: 8 min
level: intermedio
video: 04-agregar-un-vsti
cover: /img/shots/tut-vst-midi.png
---

En telesintesis un instrumento VST es una máquina más: tiene su miniatura en el lienzo, su canal en el mixer y sus jacks en la patchera.

## Antes de empezar

telesintesis tiene que conocer tus plugins. Abrí la configuración (`⌘;` o el botón `config`) y escaneá los VST una vez. Los detalles están en [la guía de VST](/es/docs/vst).

## 1. Agregá la máquina VST

Tocá `+ agregar máquina` y elegí **vst machine**.

![La lista de máquinas con «vst machine» elegida.](/img/shots/tut-vst-menu.png)

Se abre la lista de marcas y, dentro de cada una, sus instrumentos. Elegí uno con `Enter`. (`←` o `Esc` vuelven un nivel.)

## 2. Conocé la miniatura

La máquina aparece en el lienzo con el nombre del instrumento y se abre la ventana del plugin. No tiene pantalla propia: todo está en su miniatura.

![Una máquina VST («acid bass») al lado de una teletrack, cada una en su canal.](/img/shots/tut-vst-maquina.png)

> **Nota:** en esta captura el plugin es de ejemplo y no está instalado: por eso el aviso en rojo. Con un plugin real, en ese lugar no hay nada.

- `open` abre la ventana del plugin.
- `assign` abre la ventana y espera: cada control que toques ahí pasa a ser una perilla de la miniatura, hasta nueve.
- `A`, el crossfader y `B` guardan dos versiones de las perillas y pasan de una a otra, como las scenes de teletrack.

## 3. Mandale notas desde teletrack

Un instrumento necesita que alguien lo toque. Abrí la patchera con `Shift` + `Tab` y arrastrá un cable desde el **MIDI OUT** de la teletrack hasta el **MIDI IN** de la máquina VST.

![Un cable MIDI del OUT de la teletrack al IN del instrumento. El audio del VST ya entra por el canal 02.](/img/shots/tut-vst-midi.png)

Los jacks MIDI son los redondos de cinco patas; los de audio son los lisos. Un cable de audio no entra en un jack MIDI ni al revés.

## 4. Escribí las notas

Volvé al composer con `Esc` y abrí la teletrack. Las pistas `m1` a `m8` son las MIDI. Elegí una, poné trigs en el secuenciador y dale play con `Espacio`: el instrumento suena por su canal del mixer.

> **Idea:** con el botón `roll` del secuenciador ves la pista MIDI como un piano roll, con una fila por nota.

## 5. Ajustá el canal

El instrumento entra por el primer canal libre (acá, el 02). Desde ahí tiene fader, pan, envíos a la reverb y al delay, ecualizador y efectos, igual que cualquier otra máquina.

## Qué sigue

- Todo sobre plugins, perillas y presets: [VST](/es/docs/vst).
- Rutas, clock y aparatos externos: [MIDI](/es/docs/midi).
- Último tutorial: [crear un pattern](/es/tutoriales/crear-un-pattern).
