---
title: Conectarlo al mixer
summary: Tender cables en la patchera para que una máquina, o una sola de sus pistas, entre por el canal que quieras.
time: 5 min
level: básico
video: 02-conectar-al-mixer
cover: /img/shots/tut-patch-pista.png
---

Cada máquina que agregás entra sola por el primer canal libre del mixer, así que suena sin hacer nada. Pero muchas veces querés algo más fino: que el bajo tenga su propio canal, con su ecualizador y sus envíos. Para eso está la patchera.

## 1. Abrí la patchera

Desde el composer, apretá `Shift` + `Tab`. Es la parte de atrás del rack: arriba, un panel por máquina con sus salidas; abajo, el mixer con la entrada de cada canal y las interfaces de audio.

![La patchera: la salida MAIN de la teletrack va a la entrada del canal 01, y la salida MAIN del mixer a los parlantes.](/img/shots/tut-patchera.png)

Lo que ya está conectado se ve como un cable. Acá hay dos: el de la teletrack al canal 01 y el del mixer a la salida de audio.

## 2. Arrastrá de una salida a una entrada

Una teletrack tiene nueve salidas: **MAIN**, con todo mezclado, y una por pista, de **T1** a **T8**. Vamos a darle un canal propio a la pista 5, donde está el bajo.

Hacé clic en el jack **T5** y, sin soltar, arrastrá: sale un cable que cuelga del cursor.

![Arrastrando un cable desde la salida T5.](/img/shots/tut-patch-arrastrar.png)

## 3. Soltá sobre la entrada del canal

Llevá la ficha hasta la entrada **02** del mixer y soltá. El cable queda enchufado y la barra de abajo dice qué conectaste.

![La pista 5 enchufada al canal 02, con su cable de otro color.](/img/shots/tut-patch-pista.png)

> **Nota:** una pista enchufada por su cuenta deja de sonar por MAIN, para no escucharse dos veces. Las demás siguen saliendo por MAIN como antes.

## 4. Mirá el mixer

`Esc` (o `Shift` + `Tab` otra vez) vuelve al composer. El canal 02 ahora lleva el nombre de la pista y tiene su fader, su pan y sus envíos.

![De vuelta en el composer: el canal 02 recibe la pista 5.](/img/shots/tut-patch-mixer.png)

## Sacar o cambiar un cable

- **Sacarlo:** tirá de la ficha del lado de la entrada y soltala en el aire. O poné el cursor sobre el jack y apretá `⌫`.
- **Cambiarlo de lugar:** tirá de la ficha y soltala en otra entrada.
- **Una entrada de audio, un cable:** si enchufás algo donde ya había un cable, el nuevo lo reemplaza.

> **Idea:** todo se deshace con `⌘Z`, también los cables.

## Qué sigue

- En [la guía de la patchera](/es/docs/patchera) están los cables MIDI, las salidas directas del mixer y las interfaces de audio.
- El recorrido de la señal dentro de un canal está en [el mixer](/es/docs/mixer).
- Siguiente tutorial: [duplicar una máquina](/es/tutoriales/duplicar-una-maquina).
