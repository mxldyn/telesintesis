## 0.1.60 · 2 de enero de 2027

- **teletaur**, una máquina nueva: un sintetizador monofónico de bajos, con dos osciladores, sub, ruido y un corte bien grande. Trae 28 presets y 128 patterns, cada uno con su sonido.
- **El secuenciador de teletaur**: hasta 64 pasos con acento, slide, p-locks, condiciones y retrig, como pasos o en un roll donde se dibujan las notas.
- **Otra máquina por el filtro de teletaur**: se conecta desde su ventana o en la patchera. También puede entrar un par de la interfaz.
- **teletaur con el APC40**: los pads son sus patterns o sus pasos, y las perillas, las ocho de su miniatura.

## 0.1.50 · 2 de enero de 2027

- **teledrumz**, una máquina nueva: una caja de ritmos de 16 pads, con síntesis y un sample en cada uno, ocho kits de fábrica y secuenciador de hasta 64 pasos.
- **Scenes en teledrumz**: 16 por kit, con un crossfader que pasa de una a otra por todos los puntos intermedios.
- **teledrumz con el APC40**: los pads del aparato son los 16 sonidos, y a la derecha se elige con qué fuerza suenan o se ven los pasos.
- **Afinación del proyecto**: a cuántos Hz va el la. La siguen telefemme, la síntesis de teledrumz y, si querés, los instrumentos VST.
- **La configuración**, en solapas.
- **APC40**: el LED de un pad ya no queda apagado después de tocarlo.

## 0.1.45 · 2 de enero de 2027

- **APC40, selección de canal**: apretar otra vez el canal que ya está elegido entra al detalle de su máquina, y otra vez vuelve al composer.
- **APC40, los pads como mutes**: con el detalle de una teletrack o una telefemme abierto, DEV. ON/OFF convierte los pads en los mutes de sus dieciséis pistas.
- **APC40, los slices** pasan a CLIP/DEV. VIEW. Ese botón sigue entrando al detalle desde el composer, pero ya no sale de él.

## 0.1.44 · 2 de enero de 2027

- **Copiar patterns entre máquinas**: `⌘C` y `⌘V` en PATTERNS pasan un pattern de una teletrack a otra, con su part, sus samples y sus VST, y de una telefemme a otra.
- **Copiar bancos enteros** en teletrack: un clic en la letra del banco lo elige, y `⌘C` y `⌘V` lo copian. Para ponerle nombre, ahora son dos clics.
- Al copiar y pegar, el pattern o el banco lo avisa encendiéndose un momento.
- Pegar un pattern en otro banco ya no pisa un kit cargado en una part que todavía no tiene trigs, salvo que no quede otra libre.
- **Miniatura de telefemme** sin los dieciséis botones de las pistas: se eligen con TRK.
- La ventana de configuración dice qué versión está corriendo.

## 0.1.43 · 2 de enero de 2027

- **APC40, los pads como slices**: con el detalle de una teletrack abierto, DEV. ON/OFF cambia los pads del secuenciador a los slices de la pista elegida, y al revés. La fila de abajo elige entre las ocho pistas de audio.

## 0.1.42 · 1 de enero de 2027

- **APC40, los niveles**: con el detalle de una teletrack o una telefemme abierto, las ocho perillas de arriba son el nivel de sus pistas. Las flechas ← → de BANK SELECT pasan de las 1-8 a las 9-16.
- **APC40, DEV. LOCK**: deja el deslizador A-B en el crossfader de una máquina, aunque pases a otra.

Con el detalle abierto, los slices 9-16 de teletrack y la octava de telefemme se cambian ahora con SHIFT y las flechas ← →.

## 0.1.41 · 1 de enero de 2027

- **APC40, las scenes**: el botón A|B de un canal aprieta la `A` o la `B` del crossfader de su teletrack, y CLIP STOP 1-8 eligen la scene de ese lado. Las flechas ← → de BANK SELECT pasan a las scenes 9-16.

## 0.1.4 · 1 de enero de 2027

- **Una máquina adentro de otra**: en la patchera, la salida de una telefemme (o de cualquier máquina) va también a la entrada de una pista de teletrack, y pasa por sus efectos. En el panel de teletrack, `AUDIO IN` está ahora arriba y `AUDIO OUT` abajo.
- **Las ocho perillas de la miniatura de telefemme** se asignan en cada pattern, y van con él al copiarlo.
- **APC40, los canales**: TRACK SELECTION elige el canal y la máquina conectada a él. Las ocho perillas de la derecha son siempre las de la miniatura; las de arriba, el ecualizador, el pan y los envíos del canal.
- **APC40, los patterns**: SESSION lleva los pads a la fila del pattern que suena, y telefemme también muestra en la pantalla el recuadro de los pads.

En un proyecto anterior, las perillas asignadas de telefemme pasan a todos los patterns con algo y al elegido; los vacíos empiezan sin ninguna.

## 0.1.3 · 1 de enero de 2027

- **La miniatura de telefemme** tiene un selector con las 16 pistas y ocho perillas que se asignan a cualquier parámetro de cualquier pista. Las perillas del APC40 y los CC 70–77 mueven esas mismas.
- **Entradas de audio en la patchera**: los cables llevan una entrada de la interfaz a cada pista de audio de teletrack, igual que el botón `INPUT`.
- **El composer se desplaza también hacia los costados**, con el trackpad, arrastrando el fondo o con la barra del borde.
- **telefemme suena más parecida a un Digitone**: `dtun` llega hasta los mismos intervalos, los ecos del delay duran lo que tienen que durar y los filtros del delay y de la reverb cortan donde en el aparato.

Ese último cambio se oye también en lo que ya tenías hecho en telefemme: los sonidos con `dtun` alto, delay o reverb van a sonar distinto. Lo importado de un Digitone con la 0.1.2 no hace falta volver a importarlo.

## 0.1.2 · 1 de enero de 2027

- **Importar de un Digitone**: proyectos y sonidos de un Digitone o un Digitone II, y volcados SysEx, dentro de telefemme. La pantalla dice qué no pasa.
- **El motor de telefemme** sigue lo medido perilla por perilla en un Digitone: operadores, envolventes, filtros, overdrive y efectos. Los proyectos anteriores se convierten al abrirlos.
- **Un canal MIDI por pista** en telefemme, y voces fijas y unísono.
- **El menú MIDI de una máquina** muestra también los cables con las otras máquinas, con THRU y clock, igual que la patchera.
- **APC40**: DEVICE ← → van para el lado correcto, en el orden en que se ven las máquinas.

## 0.1.1 · 1 de enero de 2027

- **telefemme**, de nuevo desde cero: un sinte FM de cuatro operadores con 16 pistas, secuenciador propio, 128 patterns y presets.
- **Los pads del APC40** muestran y editan los pasos de la pista elegida con una teletrack o una telefemme abierta.

## 0.1.0 · 1 de enero de 2027

- La primera versión publicada: el composer, el mixer, la patchera, las máquinas, los plugins VST y los aparatos externos con un mismo clock.
