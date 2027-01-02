---
title: El composer
summary: El lienzo donde viven las máquinas, el transporte, el tempo y las teclas para moverse entre las vistas.
group: El composer
---

## La pantalla principal

El composer es la pantalla a la que siempre se vuelve. Arriba, la barra del transporte; en el medio, el **lienzo de máquinas**; abajo, el [mixer](/es/docs/mixer). Cada máquina del proyecto aparece en el lienzo como una **miniatura**: un frente chico con sus controles más usados, para tocarla sin tener que abrirla.

![El composer con dos máquinas: una teletrack y una máquina VST, cada una en su canal del mixer.](/img/shots/composer-dos-maquinas.png)

En la cabecera de cada miniatura están su nombre y el canal del mixer por el que entra (`→ ch 01`). La que tiene el borde celeste es la **elegida**: las teclas van a ella.

## Mover las miniaturas

El lienzo es tuyo: acomodá las máquinas como te quede cómodo.

- **Arrastrá** una miniatura de su cabecera, o de cualquier parte del cuerpo que no sea un botón.
- Se mueven de a pasitos de 8 píxeles y **pueden pisarse**: la última que tocaste queda encima.
- El lugar de cada una se guarda con el proyecto.

![Una miniatura arrastrada sobre otra: la última que se tocó queda encima.](/img/shots/composer-mover.png)

El lienzo no termina en la ventana. Si llevás una miniatura contra el borde derecho o el de abajo, se corre solo y sigue. Después lo recorrés con dos dedos en el trackpad, hacia cualquier lado, con la rueda (`Shift` + rueda, de costado) o arrastrando el fondo. La barra del borde te dice qué parte estás viendo, y también se arrastra.

## El foco y las flechas

Con el teclado, las **flechas** llevan el foco a la miniatura más cercana hacia ese lado, y el lienzo se corre para mostrarla.

| Tecla | Acción |
|---|---|
| flechas | foco a la miniatura de ese lado |
| `Enter` | abre la máquina elegida |
| un clic en la cabecera | sólo la elige; dos clics seguidos la abren |
| `\|` | máquina siguiente (después de la última, la primera) |
| `⌘D` | duplica la máquina elegida |
| `⌫` o `Supr` | quita la máquina elegida (pide confirmación) |

## Agregar una máquina

El botón `+ agregar máquina` está en la esquina de abajo a la derecha del lienzo, y no se mueve aunque corras el lienzo. Un clic (o `Enter` sobre él) abre la lista de tipos.

![La lista que abre el botón «+ agregar máquina», con los tipos disponibles.](/img/shots/composer-agregar.png)

Elegís una y listo: la máquina aparece en el primer lugar libre del lienzo y entra por el **primer canal del mixer que no tenga entrada** (y que no sea un retorno de envíos). No hay que conectar nada a mano.

- Puede haber hasta **seis máquinas** a la vez.
- Puede haber más de una del mismo tipo: la segunda teletrack se llama `teletrack-2`, y cada una tiene su canal.

Para un instrumento VST, mirá [Agregar un VSTi](/es/tutoriales/agregar-un-vsti).

## Duplicar y quitar

Con una máquina elegida, `⌘D` la **duplica**: aparece una máquina nueva con todo lo de la original, en el primer canal libre, y con el mismo volumen, pan y envíos que tenía su canal.

![Después de ⌘D: una teletrack-2 idéntica a la primera, ya conectada al canal 2.](/img/shots/composer-duplicar.png)

Está paso a paso en [Duplicar una máquina](/es/tutoriales/duplicar-una-maquina).

Para **quitar** una máquina, elegila y apretá `⌫` o `Supr`. Pide confirmación: `Enter` o `y` la elimina, `Esc` o `n` cancela. Su canal queda sin entrada y se le sacan las rutas MIDI.

> **Ojo:** agregar, duplicar o quitar una máquina empieza de cero la historia de deshacer. `⌘Z` no trae de vuelta una máquina quitada.

## El transporte

La barra espaciadora (o un clic en el botón `play` / `stop` de la barra) arranca y detiene todo. A su derecha, `1.1` muestra el compás y el tiempo por donde va.

### El tempo

| Tecla | Acción |
|---|---|
| `-` `=` | tempo −1 / +1 |
| `_` `+` | tempo −10 / +10 |
| clic en el BPM | abre el tempo en grande |

En la ventanita del tempo, la **rueda** sobre el número lo mueve: despacio, de a 0,1; rodando más rápido, de a 0,5 y de a 1 BPM. Con doble clic en el número (o empezando a teclear) lo escribís, con un decimal si querés (`111.1`): `Enter` aplica, `Esc` cancela. Un clic afuera cierra la ventana.

![La ventana del tempo: el número en grande y, debajo, los botones nudge − y nudge +.](/img/shots/composer-tempo.png)

### Nudge: empujar sin cambiar el tempo

Los botones `nudge −` y `nudge +` son para ponerse a la par de algo que suena afuera y no está conectado por MIDI, como un tocadiscos. Mientras mantenés apretado uno, el transporte corre hasta un 3 % más lento o más rápido (con `⌘`, un 1 %) **sin cambiar el tempo**. Entra y sale suave, y mientras dura el BPM muestra a cuánto corre de verdad. Al soltar vuelve a su tempo, corrido lo que lo empujaste.

### El metrónomo

`click`, a la izquierda de `play` / `stop`, prende y apaga el metrónomo. Con el transporte andando suena un clic corto en cada negra, más agudo y más fuerte en la primera de cada compás. Encendido, el botón late con cada negra.

Por dónde sale (la escucha `CUE` o el principal `MAIN`) y su nivel se eligen en la [configuración](/es/docs/configuracion), y quedan guardados para todos los proyectos.

### Seguir un clock de afuera

- **`ext`**: el transporte sigue al MIDI clock que entra por el puerto elegido como MIDI CLOCK IN. Play, stop y tempo vienen de afuera; la barra espaciadora y el tempo de acá no hacen nada. Otro clic lo apaga y el transporte sigue solo, a su propio tempo.
- **LINK**: en la configuración se puede elegir que el transporte vaya con una sesión de Ableton Link de la red local. Todos los programas que lo tengan prendido comparten tempo, compás y play/stop. El botón de la barra pasa a decir `lnk`.

> **Nota:** siguiendo un clock de afuera o Link, el nudge no hace nada.

Los detalles de los dos están en la [referencia de configuración](/es/referencia/configuracion) y en [MIDI](/es/docs/midi).

## Cambiar de vista

| Tecla | A dónde va |
|---|---|
| `F1` | vista de máquina; `F1` otra vez, la máquina siguiente |
| `` ` `` | pasa por las vistas, como `F1` `F2` `F3` |
| `Shift` + `Tab` | abre [la patchera](/es/docs/patchera) (y vuelve) |
| `Tab` | cambia la vista del [mixer](/es/docs/mixer): entero, perillas, colapsado |
| `Esc` | vuelve atrás |

La lista completa de atajos está en la [referencia de teclas](/es/referencia/teclas).
