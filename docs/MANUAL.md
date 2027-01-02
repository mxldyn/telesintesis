# Manual de telesintesis

La referencia completa: cada tecla, cada botón y cada comportamiento. Es la fuente de la
[referencia del sitio](https://telesintesis.fly.dev/es/referencia), que parte este archivo por sus títulos `##`; la
versión en inglés vive en `website/content/en/reference/`. Para empezar, el [README](../README.md).

## Correr

```sh
cargo run --release -p telecomposer                          # demo (o telesintesis.teleproj si existe)
cargo run --release -p telecomposer -- tema.teleproj samples/    # proyecto + WAVs/carpetas al pool
cargo run --release -p telecomposer -- --lang es             # interfaz en español (por defecto inglés)
cargo run --release -p telecomposer -- --tui                 # en la terminal, sin ventana
cargo run --release -p telecomposer -- --snapshot p.png      # dibuja un cuadro a un PNG y sale
(con `--snapshot` también: `--keys "tab S-right M-c C-s enter"` (`S-` shift, `C-` control, `M-` el modificador de atajos: ⌘ o Ctrl), `--mouse "down:x,y up:x,y"` (entre los clics puede ir una tecla: `key:enter`) y `--drop archivo.wav` simulan teclas, ratón y archivos soltados)
```

Sin proyecto arranca con un beat de demo. **⌘S** en macOS / **Ctrl-S** en el resto (o el botón SAVE) guarda: la
primera vez pregunta dónde y después guarda directo en el mismo archivo. **⌘⇧S** / **Ctrl-Shift-S** (o el botón
SAVE AS) pregunta siempre, y avisa antes de pisar un archivo que ya existe. El diálogo de guardar es un navegador de carpetas para elegir dónde (`↑` `↓`, `Enter` o un clic entra, `←` sube), `N` o
el botón NEW FOLDER crean una carpeta ahí mismo, y abajo va el nombre. Un nombre con `.teleproj` se guarda tal cual en la
carpeta a la vista; sin extensión crea una carpeta propia (`live` → `live/live.teleproj`). Los proyectos son texto (TOML por dentro); los `.toml` de versiones anteriores se
siguen abriendo y guardando. Cada teletrack guarda además en qué pattern estaba (el último que sonó), y al abrir
el proyecto retoma desde ése; uno guardado antes de esto abre en A01. Si se deja marcado, los
samples que están fuera de la carpeta del proyecto se copian a `samples/` con sus slices. `Enter` (fuera de la
lista) o `⌘S` otra vez confirman. En la terminal (`--tui`) Ctrl-S guarda directo.

## Teclas

**Globales**

| Tecla | Acción |
|---|---|
| `espacio` (o un clic en el botón PLAY / STOP de la barra) | play / stop |
| `-` `=` / `_` `+` | tempo ±1 / ±10 |
| clic en el BPM (en la ventana) | abre el tempo en grande. La rueda sobre el número lo mueve: despacio de a 0,1; rodando, de a 0,5 y de a 1 BPM (cae en enteros); al cambiar de sentido o con `⌘` / `Ctrl`, otra vez de a 0,1. Doble clic en el número (o teclear) lo selecciona para escribirlo, con un decimal (`111.1`): `Enter` aplica, `Esc` cancela. Un clic afuera cierra |
| `nudge −` `nudge +` (en esa ventanita) | mientras se mantiene apretada, el transporte corre hasta un 3 % más lento o más rápido (con `⌘` / `Ctrl`, un 1 %) sin cambiar el tempo; no entra de golpe: acelera rápido al principio y se asienta en medio segundo, y al soltar vuelve igual: para poner a mano lo que suena a la par de algo de afuera que no está conectado por MIDI (un tocadiscos). Mientras dura, el BPM de la barra y el de la ventanita muestran a cuánto corre (a 120, `123.6` o `116.4`); al soltar vuelve a su tempo, corrido lo que se lo empujó. Siguiendo un clock de afuera (`EXT`) o `LINK` no hace nada |
| `CLICK` (en la barra de la ventana, a la izquierda de PLAY / STOP) | prende y apaga el **metrónomo**: con el transporte andando suena un clic corto en cada negra, más agudo y más fuerte en la primera de cada compás (de cuatro tiempos, como el `1.1` de la barra). Encendido, el botón late con cada negra. Por dónde sale (CUE o MAIN) y su nivel se eligen en CONFIG; queda guardado para todos los proyectos |
| `MIDI IN│OUT` (en la barra de la ventana) | indicadores: `IN` se enciende un momento con cada mensaje que entra por los puertos MIDI externos y `OUT` con cada uno que sale hacia ellos. El clock y el active sensing no cuentan (llegan sin parar) |
| `EXT` (al lado de `MIDI IN│OUT`) | el transporte sigue al MIDI clock que entra por el puerto de **MIDI CLOCK IN** (en CONFIG): play, stop, continue, song position y tempo vienen de afuera, y la barra espaciadora y el tempo de acá no hacen nada. Encendido, un punto late con el clock que llega. Sin puerto elegido, abre CONFIG en esa parte. Otro clic lo apaga: el transporte sigue desde donde iba, a su propio tempo |
| `1.1` (al lado de `EXT`) | compás y tiempo por donde va el transporte (apagado, detenido) |
| `CPU` (a la derecha) | cuánto del tiempo de cada bloque de audio se va en calcularlo (el pico, que baja despacio). Desde el 80 % se pone en rojo: cerca de ahí empiezan los cortes. Ver **Tamaño del buffer** en la configuración |
| `F1` `F2` `F3` (o `` ` ``) | vista máquina / mixer / ruteo; `F1` otra vez = siguiente máquina |
| `Shift-Tab` (en el composer, en ventana) | abre la **patchera** (y vuelve); en ventana `F3` también va ahí |
| `\|` | máquina siguiente (después de la última, la primera): en la vista de máquina la abre; en la pantalla principal lleva el foco a su miniatura |
| `Ctrl-S` / `Ctrl-Q` | guardar / salir |

**teletrack**

| Tecla | Acción |
|---|---|
| `1`–`8` | elegir pista; `n` alterna audio (T1–T8) / MIDI (M1–M8) |
| `q`…`i`, `a`…`k` | trigs de los pasos 1–8 y 9–16 |
| `Q`…`K` (Shift) | enfocar el paso para **p-lockear** (los cambios van al paso) |
| `Tab` / `Shift-Tab` | página de parámetros (SRC AMP FX · NOTE ARP CC CHAN) |
| `←` `→` · `↑` `↓` · `PgUp` `PgDn` | elegir parámetro · ±1 · ±8 |
| `⌫` / `Supr` | borrar el lock del parámetro / todos los locks del paso |
| `Enter` (en FX) | siguiente plugin del efecto elegido (Filter → Delay → Reverb → Chorus → Flanger → Dark Reverb → Plate Reverb → Spring Reverb → Tremolo → DJ EQ → Phaser → Comb Filter → Spatializer → Compressor → …) |
| `Shift-←` / `Shift-→` (en FX) | efecto anterior / siguiente de la cadena |
| `m` | mute de la pista (una pista de audio muteada sigue sonando por debajo: al desmutearla sigue por donde iba) |
| `p` + paso | cambiar de pattern (al final del actual si está sonando) |
| `o` + `1`–`4` | part del pattern |
| `l` + paso | largo del pattern (1–16) |
| `c` / `v` | copiar / pegar pattern |
| `z` / `x` + paso | elegir scene A / B |
| `Z` / `X` | editar scene A / B (los cambios van a la scene) |
| `,` `.` / `<` `>` | crossfader ∓8 / a fondo A o B (con la rueda: despacio de a 1 y más rápido cuanto más rápido gira, hasta 6 por vuelta; con `⌘`, de a 8) |
| `Esc` | salir del modo p-lock / scene |

**Botón MIDI** (en la barra de título de teletrack): un menú con los puertos de la máquina y
su reloj. **MIDI IN** marca los puertos de los que recibe y **MIDI OUT** a los que manda (de
a varios; es lo mismo que el ruteo de `F3`, y se guarda en el proyecto). **FUENTE DEL CLOCK**
elige de dónde toma el tiempo: `INT` es su propio tempo (aparece la fila **TEMPO**: `−` `+`,
la rueda, o `←` `→`; con `⌘` / `Shift`, de a 0,1), y arranca y para con el composer;
`EXT · COMPOSER` sigue al composer (lo de siempre); `EXT · <puerto>` sigue al clock que entra
por ese puerto. Al pasar a `INT` sonando, sigue desde donde iba. Sin seguir al composer, la barra lo dice al lado del
botón (`INT 128.0 BPM`, `EXT Digitakt`). `↑` `↓` y `Enter` también eligen; `Esc` o un clic
afuera lo cierran.

**teletrack en la ventana** (la tabla de arriba es la de la terminal). `Tab` va a la vista PATTERNS y, desde ahí, vuelve; `Shift+Tab` recorre las zonas: onda → perillas → secuenciador.
**El ROLL tiene dos modos** (`E DRAW` / `SELECT` en su barra, o `e`). En **DRAW** un clic pone o saca una nota. En
**SELECT**, arrastrar desde un lugar vacío dibuja un recuadro que elige las notas que toca (`Shift` las suma a las que
había, y `Shift`+clic suma o saca una); arrastrar una elegida las mueve a todas, en tiempo y en altura, cada una con sus
p-locks. Al soltar, la que cae en un paso ocupado reemplaza a la que estaba (hay un trig por paso); en los bordes del
largo de la pista el grupo frena entero. `Supr` o `⌫` borra las elegidas y `Esc` las suelta. En las pistas de audio es
lo mismo con los slices.
En los dos modos se enciende la **fila de lo que suena**: la nota que se toca en vivo (con el `THRU` de la pista
encendido) o la que toca la secuencia, y en las de audio el slice. Si queda fuera de la vista, lo avisa una raya en ese borde.
**`<< ROT` y `ROT >>`** (en STEP y ROLL, o `Shift+⌥+←→`) giran un paso los trigs de la pista elegida, con sus p-locks,
en círculo dentro de su largo: lo que sale por un borde entra por el otro.
**`Enter` dispara el RETRIG** (como el botón); lo que `Enter` hacía en cada zona (trig, slice, plugin del efecto, paso del
arpegio) pasó a `Shift+Enter`.
Abajo de los pasos, cada pista tiene un **deslizador de nivel** para mezclar sin salir de ahí: mueve el `VOL` de
la pista (el de la página AMP) y, en las MIDI, la velocidad (`VEL`). Se arrastra de costado (un clic solo no hace
saltar el nivel; todo el ancho es todo el recorrido) o se mueve de a uno con la rueda, que vale en toda la caja de
la pista y no sólo sobre el deslizador. La pista cuyo nivel se toca pasa a ser la elegida y, con la página AMP a la
vista, el cursor va a su `VOL`: la perilla se mueve junto con el deslizador. La línea de abajo dice el valor. Con el
deslizador tocado (un clic en él), `⌫` lo vuelve a su valor inicial (100).

La luz de la esquina de cada pista la mutea (encendida, celeste en las de audio y violeta en las MIDI = suena; apagada = muteada); **`⌘`+clic la pone en solo**: se callan todas las demás. `⌘`+clic en
otra la suma al grupo (sin sacar a la primera), así se arman grupos de pistas en solo, y en una que ya está la saca. El
su luz queda amarilla en las del grupo y apagada en las que calla el solo; al sacar la última vuelven los
mutes que había (el solo no se guarda con el proyecto). En modo solo, un clic simple en cualquiera de esas luces sale del
solo y desmutea todo.
Con un botón de pista recién tocado, **`⌫`** (o `Supr`) **resetea esa pista**: pregunta abajo y, con `Enter`, la deja
como viene de fábrica en el pattern y la part actuales: sin sample (las de audio), sin trigs, con los parámetros, los
efectos, el arpegio y el LFO dibujado iniciales y sin locks en las scenes. `⌘Z` lo deshace. En una pista de audio sin
sample, un clic en la onda vacía abre el navegador de samples.
`←` `→` cambian de pista (las de audio y después las MIDI) en cualquier zona; con `⌥` hacen lo de la zona (otra perilla, otro
paso, otro slice), y con `Shift` lo de siempre.

La **barra de título** dice el pattern (`A01 - NOMBRE`) y lo maneja. Esa leyenda es un botón: un clic abre
la **ficha del pattern**, con todo lo suyo en llaves de botones: el nombre (un campo para escribir: clic, `r` o
`Enter` en su fila), la part (`1` `2` `3` `4`), el largo (`AUTO` `16` `32` `64` `128` y, al lado, `-` y `+` de a
un paso; con `⌘`, de a 16), la velocidad (con la escala por pista cada pista tiene la suya: la llave la pone en
todas, y no muestra ninguna si van distinto), la escala (por pista / por pattern), cuándo cambia
y **RETRIG QUANT**: cuánto espera `RETRIG` para volver a empezar el pattern, con las mismas marcas
que el QUANT de los slices (`FREE` = en el próximo tick, `PLEN` = al terminar el pattern, `1` … `256` = la próxima
marca de tantos pasos; `-` `+`, `←` `→` o la rueda). El cambio al pattern en cola se hace al **fin** del pattern, en el próximo **compás**, en
la próxima **negra** (sigue a tiempo), **ya** (en el acto, a mitad de un tiempo si hace falta) o con **JUMP**: en la próxima negra y sin volver al paso 1; el secuenciador sigue por donde venía, y sólo si el pattern nuevo no llega hasta ese paso (es más corto) arranca desde el principio. Con las demás reglas el pattern que entra arranca siempre desde el paso 1 (la fila «arranca desde» ya no está: un proyecto de antes que cambiaba en la negra conservando la posición se abre con JUMP). Con el teclado, `↑` `↓` eligen la fila y `←` `→` su valor
(`Shift`: el largo de a 16); la rueda sobre una fila hace lo mismo, y valen las teclas de PATTERNS (`1`–`4`,
`9` `0`, `t`, `c`, `s`). `Esc`, `Enter` o un clic afuera la cierran. `<< PREV ({)` y `NEXT (}) >>` van al
pattern anterior y al siguiente (también con la ficha abierta) sin salir del banco: en el primero y en el último se
quedan. `TAB PATTERNS` (o la tecla `Tab`) abre la vista con todos los bancos (doble clic, o `Enter`, va a cualquiera).
A continuación van **los 16 patterns del banco que suena**: un clic elige uno (los vacíos se leen apagados, el que está
en cola titila) y un doble clic sobre el actual es `RETRIG`, como el de la miniatura o la tecla `Enter`: vuelve a
empezar el pattern que suena (según su RETRIG QUANT), y su botón titila mientras espera la marca. Si la ventana es
angosta y no entran, no se dibujan. Sonando, el cambio se encola según la regla
del pattern, y cada `}` más encola el que sigue. Al pasar a un pattern de **otro banco**, las pistas de audio que venían sonando se cortan (las parts son del banco); dentro del mismo banco, lo que sonaba termina de sonar. Los botones de un disparo (`RETRIG`, anterior, siguiente, `D ×2`, `CLEAR`, y los
de la miniatura) se encienden un instante al apretarlos; `RETRIG` titila mientras espera su marca, y anterior o
siguiente mientras hay un pattern en cola hacia su lado. Un slice tocado a mano que espera su QUANT titila con una
franja arriba en la onda. La part de cada pattern se elige en PATTERNS.

El panel **SCENES** (al lado de los p-locks) funciona como en el Octatrack: arriba, los 16 números de scene (la
que dice `A` o `B` es la que está en ese extremo); abajo, el crossfader entre dos botones grandes, **A** a la
izquierda y **B** a la derecha, con su scene encima. Para mandar una scene a un extremo se aprieta A o B y después
su número; el botón queda apretado, así se puede seguir cambiando la scene de ese extremo con otros números
(`Esc` o el mismo botón lo sueltan). Un número sin botón sólo elige la scene para ver y editar sus
p-locks (`S PLOCK` hace que las perillas escriban en ella). A la izquierda, la forma del crossfade. Con el panel
tocado, **`⌘C`** copia los p-locks de la pista elegida en esa scene y **`⌘V`** los pega sobre los de la pista
elegida en la scene elegida (los que tenía se pierden; `⌘Z` lo deshace): así se pasan de una pista a otra, eligiendo
la otra pista antes de pegar, o de una scene a otra. Los de una pista de audio no se pegan en una MIDI, ni al revés. Las teclas de
la terminal (`z` `x` + paso, `Z` `X`, `,` `.` `<` `>`) y el CC 1 siguen andando.

| Zona | Teclas |
|---|---|
| todas | `1`…`9` `0` tocan: en una pista de audio disparan sus slices 1 a 10 (como un clic en el slice); en una MIDI son un teclado, de C3 (`1`) a E4 (`0`) en las teclas blancas, y la nota suena mientras está apretada · `Bloq Mayús` (o la llave `⇪ KEYS` de la barra) prende el modo teclado (en macOS sigue a la luz de la tecla, en todas las máquinas): en una pista de audio, la fila `q` … `p` sigue con los slices 11 a 20; en una MIDI, `q` `w` `r` `t` `y` `i` `o` son los sostenidos (C#3, D#3, F#3, G#3, A#3, C#4, D#4) en lugar de sus atajos · `{` `}` pattern anterior / siguiente · `Tab` patterns (y vuelve) · `L` samples (navegador) · `n` pista · `m` mute · `k` PLOCK: tomar el paso para p-lockear · `v` STEP / ROLL / ALL · `PgUp` `PgDn` página de perillas |
| onda | `⌥←` `⌥→` slice · `↑` `↓` zoom · `Shift ←→` inicio · `Shift ↑↓` fin · `g` menú de rejillas (2…64) · `o` punto de loop del slice · `b` tempo del sample · `a` partir · `Supr` quitar · `Shift+Enter` la pista dispara ese slice · `⌘`+clic (Ctrl+clic fuera de macOS) agrega un slice ahí · `Shift`+arrastrar un borde lo mueve (el borde común de dos slices pegados mueve los dos) y lo deja en el cruce por cero más cercano, para que no haga clic; sólo con `Shift` apretado un borde se marca al pasar por encima · clic adentro de un slice lo hace sonar (y, con un paso tomado (`k`), ese paso pasa a dispararlo); un clic sobre el slice por donde va sonando lo detiene (con LEN de varios slices cuenta el slice por donde pasa la voz, no el que se disparó), y sobre otro pasa a ése sin cortar · `Shift`+arrastrar desde adentro lo mueve entero, sin sonar · adentro de un slice, `Shift` y desplazar de costado (dos dedos en el trackpad) lo corre entero, y para arriba o abajo cambia su largo moviendo a la vez el inicio y el fin, en sentidos opuestos, con el centro fijo (arriba lo agranda, abajo lo achica, con el desplazamiento natural de macOS); de a 4 píxeles, con `⌘` de a 1. La rueda de un ratón con `Shift` macOS la manda de costado: corre el slice · rueda zoom (donde está el cursor; cerca del inicio o del final del sample, si la vista está pegada a ese borde, sigue pegada) |
| secuenciador | `⌥←` `⌥→` paso · `←` `→` `↑` `↓` pista (fila, en ROLL) · en ROLL, `⌘`+clic (Ctrl+clic fuera de macOS) hace sonar esa fila sin tocar la secuencia: en una pista MIDI la nota sale a su destino mientras el botón está apretado (con la velocity del trig, si el clic es sobre una nota puesta) y arrastrar pasa por las demás filas; en una de audio dispara el slice · `Shift+Enter` trig · `[` `]` página · `Shift ←→` / `Shift ↑↓` largo ±1 / ±16 · arrastrar la marca del fin de la pista también cambia el largo · `t` escala por pista / por pattern · `D` duplicar · `⌥`+clic en un paso lo dispara como está, con todos sus p-locks y sin cambiarlo (en una pista MIDI la nota suena mientras el botón está apretado) · `⌘C` copia el paso del cursor (su trig con la condición, el microtiming y todos sus p-locks) y `⌘V` lo pega sobre el paso del cursor, de esa pista o de otra del mismo tipo; para copiar una **página** entera hay que elegirla antes (un clic en ella en la barra de páginas, o `[` `]`: queda con su contorno) y `⌘V` la pega en la página que se ve (`⌘V` pega lo último que se copió: un paso, una página, un efecto de la cadena FX o los p-locks de una scene) · `f` seguir · `r` zoom del ROLL · `e` ROLL en DRAW / SELECT · `Shift+⌥+←→` girar los trigs de la pista · p-locks: clic en uno de la lista del paso (o `(` / `)`) lo elige, `↑` `↓` (o la rueda) cambian su valor ahí mismo (`Shift` ×8), `⌫` o `Supr` lo borra y `Esc` lo suelta; clic en una fila de «P-LOCKS EN» lleva a ese paso |
| PATTERNS | flechas · `Enter` tocar / encolar · `Shift-Enter` agregar a la cadena · `⌫` quitar el último · `Shift-⌫` vaciar la cadena · `x` cadena sí / no · `1`–`4` part · `c` cuándo cambia · `{` `}` pattern anterior / siguiente · `s` cómo arranca el siguiente · `r` nombre · `⌘C` `⌘V` copiar / pegar · `Shift-Supr` vaciar · `b` otro banco · `i` / `e` importar / exportar un proyecto del Octatrack |
| navegador | escribir busca: la lista queda con los nombres que tienen lo escrito (varias palabras, en cualquier orden, sin mirar mayúsculas); `⌫` saca una letra y `Esc` borra la búsqueda (otro `Esc` cierra) · `↑` `↓` · `→` abrir · `←` volver · `Tab` lugares · `Espacio` escuchar por CUE · `Enter` cargar en la pista |

En PATTERNS la rejilla ocupa todo el ancho (cada pattern muestra su nombre y, si tiene algo, su part: `p1`…`p4`).
Un clic en un pattern (o `f`) abre un cajón con esa misma ficha, del lado que no lo tapa; `guardar` o `Esc` lo
cierran (los cambios se aplican al hacerlos) y el doble clic sigue eligiendo el pattern para tocar. En el cajón,
debajo de la ficha, está la cadena con su llave: `ON` toca la lista en orden (cada pattern sus vueltas) y vuelve a empezar; `OFF` la guarda pero
suena un pattern solo. Si se elige a mano un pattern que está en la cadena, la cadena sigue desde él.

**Nombres de banco.** Además de su letra, un banco puede llevar un nombre de hasta 8 letras:
`Shift`+`R` (el banco del pattern bajo el cursor) o dos clics en su letra, a la izquierda de la
fila, dejan escribirlo; `Enter` o un clic en otro lado lo pone, `Esc` lo deja como estaba y
vacío vuelve a ser sólo la letra. Se ve debajo de la letra: con algún banco con nombre, esa
columna se ensancha y los pads quedan apenas más angostos. Se guarda con el proyecto
(`[teletrack.bank_names]`, por letra). Los patterns se siguen llamando por letra y número.

**Varios patterns a la vez.** `Shift`+clic elige el rango desde el último que se tocó y `⌘`+clic suma o saca uno,
siempre dentro de un banco (un clic en otro banco empieza de nuevo con ése). La ficha se titula con los elegidos
(`PATTERNS B01-B10`, `PATTERNS B01,B04,B06-10`) y lo que se cambia en ella, o con sus teclas, va a todos: los valores
fijos iguales para todos, y los pasos de largo a cada uno desde el suyo; el nombre es sólo del pattern del cursor.
`ENCADENAR ELEGIDOS` (o `Shift-Enter`) hace la cadena con ellos, una vuelta cada uno, la enciende y la arranca desde
el primero (si está sonando, entra como el pattern que sigue); después quedan sin elegir, con su número en la cadena.
Un clic solo, las flechas o `Esc` dejan uno. `VACIAR CADENA` (o `Shift-⌫`) la vacía de una vez; `⌫` saca el último.

Las parts (samples, efectos, perillas y scenes) son de cada banco: cuatro por banco, y cada pattern usa una. Por eso
**copiar y pegar un pattern** lleva también su part. En el mismo banco la copia sigue con la misma part que el
original (la comparten). En otro banco, la part se copia a ese banco: si ya hay una igual se usa ésa, y si no va a
un lugar que no use ningún otro pattern (de preferencia, el mismo número). Si las cuatro parts del banco de destino
están en uso por otros patterns, no se pisa ninguna: el pattern se pega sin su part y un mensaje lo avisa.

Al copiar y al pegar, la celda del pattern lo avisa un momento: `copiado`, `pegado` en verde, `sin part` en amarillo o `no entra` en rojo.

**De una teletrack a otra** se copia igual: `⌘C` en PATTERNS de una y `⌘V` en PATTERNS de la otra. Además de la part viajan las
perillas de la miniatura, los samples que usa (con sus slices, tempo y QUANT; los que la otra ya tiene no se repiten, y siguen con los
slices que tenían ahí) y sus VST, como plugins aparte. Si los samples no entran en el pool no se pega nada, y un mensaje lo avisa.
También sirve para traer un pattern de otro proyecto: se copia, se abre el otro y se pega. Lo copiado se pierde al cerrar el programa.

**Abrir un proyecto**: botón OPEN o `⌘O` / `Ctrl-O`. Es un navegador de carpetas que arranca en la del proyecto actual
y muestra los proyectos de cada una (`↑` `↓`, `Enter` o un clic entra, `⌫` o `←` sube). Se abre en la última carpeta que se miró, y `Tab`, `R` o el
botón RECENT muestran los últimos proyectos abiertos o guardados (se recuerdan en `~/.telesintesis/recent.toml`). El proyecto se carga con el programa andando (el transporte se detiene). Los puertos MIDI
de sus externas se abren en el momento; las entradas de audio de las externas son las del arranque: si el proyecto trae otras, hay que reiniciar para aplicarlas.

En la ventana los atajos usan **⌘** en macOS y **Ctrl** en el resto: `⌘C` / `⌘V` copian y pegan, `⌘S` guarda y
`⌘Q` (o cerrar la ventana) sale; ahí Ctrl-C ya no cierra el programa. En la terminal se sigue saliendo con Ctrl-C o Ctrl-Q.

En las pistas MIDI el teclado ocupa todo el recuadro (se agranda con la ventana), lleva escrito el nombre de cada nota
de la pista sobre su tecla (`C4`, `C#4`) y se toca con el ratón: la tecla suena mientras se la mantiene apretada (se puede
deslizar a otras) y la última queda como nota de la pista, o del paso si hay uno tomado con `k`. Suena como un
trig: con las otras notas del acorde y, si está encendido, con su arpegio (también con el transporte detenido). Con
una escala puesta (`KEY`), las teclas que no son de ella se ven apagadas.

Las pistas MIDI tienen seis páginas, armadas como las del Octatrack:

- **NOTE**: `NOTE`, `VEL` y `LEN` (en ticks como en el OT y mostrado en pasos: 6 ticks = un paso de semicorchea, sea cual sea la velocidad de la pista; al máximo, `∞`, la nota dura hasta el trig que sigue), y hasta tres notas
  más para armar un acorde, `NOT2` `NOT3` `NOT4`: son distancias a NOTE en semitonos (−64 a +63, `OFF` = no suena), así
  que al mover NOTE el acorde entero la sigue. `TRAN` transpone todo lo que manda la pista y `LEG` es el legato: la
  nota que venía sonando se suelta después de atacar la nueva (un sinte monofónico las liga) en vez de antes.
- **ARP**: el arpegiador. La llave `ARP` lo enciende; `MODE` es el orden en que recorre el acorde (`TRUE` como se
  cargaron las notas, `UP`, `DOWN`, `CYCL` sube y baja, `SHFL` al azar sin repetir hasta tocarlas todas, `RND` al azar);
  `SPD`, cada cuántos ticks sale una nota (6 = semicorcheas, 12 = corcheas; al lado va la figura); `RNGE`, cuántas
  octavas recorre (cada vuelta sube una y al llegar vuelve a empezar); `NLEN`, lo que dura cada nota, en la
  misma unidad que `LEN`; `LEN`, cuántos pasos tiene su secuencia (1 a 16). El arpegio dura lo que la nota del trig (`LEN` de la
  página NOTE). `KEY` y `SCALE` llevan las notas a una escala: la tónica (`OFF` = ninguna) y el tipo, los doce de
  octamax (`MAJ MIN DOR PHR LYD MIX LOC BLU PHD MEL OCT HIR`, con su misma tabla). Como en el OT, la escala y la
  transposición valen para todas las notas de la pista, esté o no encendido el arpegiador.
  Debajo de las perillas está la **secuencia del arpegio**: una columna por paso con lo que ese paso corre la nota, en
  semitonos. Se dibuja con el ratón (clic, o un trazo arrastrando de costado; la rueda mueve de a un semitono y llega
  a ±24, más de lo que se ve) y la casilla de abajo de cada paso, que muestra su valor, lo apaga o enciende: apagado es
  un silencio. `<< ROT` y `ROT >>` la giran y `CLEAR` la deja en cero. Con `Shift+Tab` se entra con el teclado: `⌥←` `⌥→` el
  paso, `↑` `↓` el semitono (`Shift` = octava), `Shift+Enter` apaga o enciende, `Shift ←→` gira, `⌫` pone el paso en cero y
  `Shift ⌫` limpia todo. Sonando, se ve por qué paso va. La secuencia es de la part, como las perillas.
- **CC**: dos controles (`CC1#` `CC2#`) y su valor.
- **CHAN**: adónde va todo. `CHAN` es el canal (`OFF` = la pista no manda nada), y `BANK`, `PROG` y `SBNK` el banco
  (CC 0), el programa y el sub-banco (CC 32), de 0 a 127 como en el OT; `OFF` no manda nada. Salen al cambiarlos,
  cada vez que entra un pattern con otra part, al darle play (antes de la primera nota), y cuando
  se conecta una salida MIDI de la máquina (al arrancar, al abrir el proyecto o al marcar MIDI OUT); el banco sale siempre con el programa
  atrás, que es quien lo hace valer. Con un paso tomado (`k`) también se les puede poner p-lock.

**La llave de la salida MIDI** (al lado del botón `MIDI`, en la barra de arriba de la máquina y en la fila de abajo de
su miniatura; es la misma) cierra todo el MIDI de la máquina de una: apagada (borde rojo) no sale **ningún** mensaje
(ni notas de la secuencia o tocadas a mano, ni controles, ni bancos, ni programas) y las pistas MIDI se ven calladas,
sin tocar el mute de cada una. Al cerrarla se cortan las notas que estaban sonando; al abrirla salen otra vez los
bancos, programas y controles, antes que la primera nota. Se guarda con el proyecto: uno guardado con la llave
cerrada no manda nada al abrirlo, tampoco los programas del principio. El clock MIDI no pasa por acá: es del
composer (se apaga en CONFIG).

La página SRC de las pistas de audio tiene además:

- **RATE**: velocidad, de −64 a +64 (+64 normal, 0 detenida, negativa hacia atrás). Se sigue con la voz sonando:
  perilla, scenes y crossfader la cambian en vivo.
- **PTCH** también se sigue con la voz sonando (salvo en modo `CPLX`, donde vale desde el próximo trig).
- **MODE**: qué hace RATE. `PTCH` es como una cinta (velocidad y tono juntos). Los otros cuatro son timestretch:
  el sample sigue el tempo del proyecto (según su propio tempo), RATE cambia la velocidad sin tocar el tono y PTCH
  cambia el tono sin tocar la duración.
  - `CPLX`: espectral, para loops completos con batería y armonía. Se calcula aparte (ver abajo). Mantiene el
    tempo exacto (un loop largo no se va de la grilla); a cambio, según la razón de tempo, el sample puede sonar
    hasta 3,4 cents abajo.
  - `BEAT`: por golpes, para baterías y percusión. Cada golpe suena tal cual, en su nuevo lugar; los golpes son los
    inicios de los slices del sample, si tiene, y si no los que se detectan.
  - `TONE`: granular alineado, para voces, bajos y líneas con tono claro.
  - `TEXT`: granular de textura, para pads, ambientes y ruido; aguanta estirar mucho y congelar (RATE 0).
  BEAT, TONE y TEXT corren en tiempo real: suenan bien desde el primer golpe y siguen a RATE en vivo, también
  hacia atrás.
- **LEN**: cuánto suena, medido en slices. `1` (el valor inicial, la perilla al centro) es el slice entero: llega a su
  final y termina. Hacia la derecha suma los slices que siguen (`2`, `3`, … hasta `64`): suenan de corrido, del
  inicio del primero al fin del último. Hacia atrás (REV o RATE negativa) el slice elegido es donde arranca, desde
  su final, y LEN suma los que tiene **antes**, que es para donde va. Hacia la izquierda lo acorta, en 64avos del slice (`1/2`, `1/4`, `3/64`…;
  `0` no toca nada). Un sample sin slices (o una pista sin SLIC) cuenta como un solo slice: LEN sólo lo acorta.
- **DIR** (FWD / REV / PING, ida y vuelta) y **LOOP**, con tres posiciones:
  - `AUTO` (la inicial): da vueltas sólo el slice que tiene definido su **punto de loop** (ver abajo). La voz
    suena desde el inicio del slice, llega al final y repite desde el punto de loop, hasta que la envolvente o
    el próximo trig la corten. Un slice sin punto de loop suena una vez y termina. Con LEN mayor que 1 suenan
    todos los slices que cuenta, tengan o no punto de loop los del camino, y la voz se queda dando vueltas sólo
    en el **último al que llega**, si tiene punto de loop; si no tiene, termina ahí. Hacia atrás (REV o RATE
    negativa) arranca del final y el último al que llega es el primero del tramo; con PING va y viene dentro
    del loop.
  - `ON`: da vueltas siempre. Desde el punto de loop del último slice, si lo tiene; si no, el tramo entero (lo que
    hacía LOOP antes: los proyectos de antes suenan igual).
  - `OFF`: nunca, tengan o no punto de loop los slices.

  Con LEN menor que 1 la voz no llega al final del slice, así que su punto de loop no cuenta (con `ON` repite
  el pedazo). La onda muestra todo esto: el tramo que va a sonar, y más claro el pedazo donde se queda dando
  vueltas.

**El punto de loop de cada slice.** Cada slice puede tener (o no) un punto de loop, en cualquier lugar adentro
suyo; el loop va siempre desde ese punto hasta el fin del slice. Se ve en la onda como una raya punteada con una
`L` y una franja hasta el final del slice. Para ponerlo:

- **`O LOOP`** en la barra de la onda (`o`): un menú con el punto de loop del slice elegido, como fracción del
  slice: `START` (el slice entero), `1/8`, `1/4`, `1/3`, `3/8`, `1/2`, `5/8`, `2/3`, `3/4`, `7/8`, `15/16`, y
  `OFF` para sacarlo. Son puntos exactos: `1/2` repite justo la segunda mitad. Con `Shift`+clic, el mismo punto
  para todos los slices del sample. El botón muestra el del slice elegido (`O LOOP 1/2`, `O LOOP —`).
- **`Shift`+`⌘`+clic en la onda** (`Shift`+`Ctrl` fuera de macOS): el slice de ahí hace loop desde donde se
  clickeó (en el cruce por cero más cercano). Sobre una `L`, la quita.
- **`Shift`+arrastrar la `L`** la mueve, como un borde.

**Sin slices**, el punto de loop es del **sample entero** (por ejemplo, una toma recién grabada): `O LOOP` y
`Shift`+`⌘`+clic funcionan igual, con las fracciones medidas sobre todo el sample, y el loop va desde ese punto hasta
el final. Se guarda al lado del audio. Apenas el sample tiene slices, mandan los puntos de cada slice. (La `L` del
sample entero todavía no se arrastra: se mueve con otro `Shift`+`⌘`+clic.)

El punto se guarda como fracción del slice: si después se mueven sus bordes, sigue en la misma proporción (la
mitad sigue siendo la mitad). Va en el `.tele` al lado del audio, con los slices. La vuelta del loop no hace
clic aunque no caiga en un cruce por cero: en modo PTCH/TAPE el salto se suaviza en 3 ms.

La página FX es la cadena de efectos de la pista (sample → hasta 4 efectos → salida), dibujada como nodos: clic
en un nodo lo elige y muestra sus perillas en el recuadro de abajo; otro clic abre el menú para cambiar el
plugin; **×** lo quita (los que siguen se corren, con sus p-locks) y **+** agrega uno al final. Cada nodo tiene su
**switch**, la luz a la izquierda de la ×: un clic (o `o` con el foco en el nodo) apaga el efecto y otro lo prende.
Apagado, el sonido pasa de largo y el efecto queda en la cadena con sus perillas, p-locks y locks de scene, con el
nombre en gris; su cola se corta al apagarlo y no vuelve al prenderlo. Es de la part (se guarda con el proyecto) y
viaja con el efecto si se lo arrastra. **Arrastrar un
nodo** lo cambia de lugar en la cadena: mientras se arrastra, una marca dice entre cuáles va a quedar. Cada efecto
se lleva sus perillas, sus p-locks, sus locks de scene y los LFO que lo mueven, y sigue sonando sin cortarse (la
cola de un delay o de una reverb no se pierde); lo mismo los que se corren al quitar uno. Con el foco en el nodo (un
clic en él, o `Shift ←→`, que pasa al efecto anterior o siguiente: se le marcan las esquinas), **`⌫`** también lo
quita, pero pregunta antes: `Enter` confirma y cualquier otra tecla lo deja; `⌘Z` lo deshace. Con el foco en una
perilla (un clic en ella o `⌥←→`), `⌫` sigue siendo volverla a su valor inicial. Con un efecto elegido en la
cadena, **`⌘C`** lo copia (el plugin y cómo están sus perillas en la part; los p-locks y los locks de scene no viajan)
y **`⌘V`** lo pega en la pista en la que se esté, de este pattern o de otro: entra como un efecto más, justo después
del que está elegido en la cadena (los que siguen se corren un lugar), sin pisar ninguno, y queda elegido. Si se pega
desde otra página (SRC, AMP…), donde no hay ninguno elegido, va al final. Si los 4 lugares de esa pista ya están ocupados no se pega nada y la
línea de abajo lo avisa. El filtro muestra además su
curva de respuesta (20 Hz a 20 kHz), que sigue a las perillas, y **SLOP** elige la pendiente: 12 o 24 dB por octava (arranca en 24). El delay tiene un tiempo por
canal (**TM L**, **TM R**) que se pega a las fracciones musicales (1/16, 1/8, 3/16, 1/4, 1/3, …) al arrastrar y
entre una y otra muestra los milisegundos al tempo actual; con **SYNC** las dos perillas se mueven juntas.
**MODE** dice qué pasa al cambiar el tiempo (TAPE desliza y cambia el tono, JUMP salta, FADE funde) y **PING**
hace rebotar el eco de un canal al otro. Los interruptores y las opciones de un efecto se dibujan como llaves y
botones. El secuenciador
sigue debajo, con sus tres vistas; si en ALL no entran las 16 pistas, se ven las que rodean a la elegida.

La página AMP tiene la envolvente de volumen, un ADSR con HOLD: **ATK** (subida), **HOLD** (cuánto se queda a
pleno; al máximo, todo el sample), **DEC** (caída hasta el sustain), **SUS** (nivel al que cae; 0 = se apaga) y
**REL** (cuánto tarda en apagarse desde el sustain: en 0 se corta al llegar, al máximo —INF— se sostiene sin
fin), más VOL y PAN. Al lado de ATK, DEC y REL hay tres casillas con la forma de esa pendiente: **LIN** (recta), **EXP**
(al caer baja rápido y deja cola; al subir arranca despacio) o **LOG** (al caer aguanta arriba y baja al final;
al subir llega rápido). Un trig nuevo en la pista corta al anterior. Todas las perillas actúan sobre la voz que
está sonando. Al lado se dibuja la curva que resulta, con un cursor que la recorre. Doble clic en una perilla, o
la tecla de borrar, la vuelve a su valor inicial.

**Doble clic en la cifra** de cualquier perilla (las de teletrack, las de los efectos y las del canal en el composer)
deja escribir el valor: `12.5`, `6k`, `-7`, `L 50`, `C#3`, `FWD`… Va al valor más parecido de los que la perilla puede
mostrar (un nombre igual gana); `Enter` o un clic afuera lo confirman y `Esc` lo deja como estaba.

Sonando, una **barra de avance** de lado a lado, justo encima de la línea de atajos, muestra cuánto lleva el
pattern de su largo total: verde y, pasado el 75 %, roja y parpadeando (dos veces por negra) porque está por
volver a empezar.

Todos aceptan p-locks. El **tempo de cada sample** se adivina por su duración (se muestra `BPM ~120.0` en la
barra de la onda) y se puede definir: `]` lo dobla, `[` lo parte al medio y la rueda sobre el chip lo
mueve de a 1 BPM (`⌘`+rueda, de a 0,1). El definido a mano se guarda en el `.tele` del sample.

`■ STOP`, en la barra de la onda, corta el sample que está sonando en la pista (y lo que esperaba su QUANT).

**`I INPUT`** (o `i`), en la misma barra, mezcla entradas de la interfaz de audio (la que se elige en CONFIG) con la
pista de audio: un clic en un número la prende o la apaga, con una suena en mono y con dos en estéreo (la primera a la
izquierda); una tercera reemplaza a la más vieja y `—` las saca. Anda también en una pista sin sample. La entrada se
suma antes de los efectos de la pista (pasa por ellos, por su volumen, pan y mute) y la perilla **INP** de la página
AMP es la mezcla entre la pista y la entrada (0 % sólo la pista, 100 % sólo la entrada), de potencia constante para que
el nivel no caiga a mitad de camino; como las demás perillas, se puede p-lockear y llevar en las scenes. Las entradas
elegidas van en la part, como el sample, y el botón muestra cuáles son (`IN 3`, `IN 3+4`). Con una entrada elegida, la
cabecera de la ficha de la pista (arriba, donde está su nombre) se vuelve un medidor de lo que entra, antes de INP: de
-48 dB a 0 dB, verde, amarillo desde -12 y rojo desde -3, con una caída suave como una aguja.

Los botones de la **barra de la onda** abren un menú colgado de ellos (un clic afuera, `Esc` o el mismo
botón lo cierran):

- **GRID** (`g`): parte el sample en 2, 3, 4, 5, 8, 12, 16, 24, 32, 48 o 64 slices iguales. Clic en una, o las
  flechas y `Enter`.
- **LOOP** (`o`): el punto de loop del slice elegido (ver «El punto de loop de cada slice»).
- **BPM** (`b`): el tempo del sample en una ventanita como la del proyecto, más chica: la rueda sobre el número
  lo mueve, doble clic (o teclear) lo deja escribir y `Enter` aplica. Al lado, `÷2` y `×2` (también `[` `]`) y
  `~ AUTO`, que vuelve al adivinado.
  Al cambiar el tempo, los slices se corren en proporción: cada borde queda en el mismo tiempo musical
  contado desde el principio (con el doble de BPM, a la mitad). Lo que queda después del final se recorta o sale.

Lo que dice al lado, `zoom ×4`, es cuánto está acercada la onda (`×1` = el sample entero).

El modo CPLX (crate `timestretch`) no corre en el hilo de audio: las versiones estiradas se hacen aparte y se
guardan en un caché. La primera vez que una combinación de tempo, RATE y PTCH suena, todavía no está: se
escucha como cinta, con la duración correcta, y a la vuelta siguiente ya suena estirada (la barra de la onda
muestra `CPLX ok` / `CPLX …`). Límites del algoritmo: tempo entre 1/32 y 4×, ±24 semitonos. Las versiones hechas quedan en disco, en la carpeta
`nombre.wav.tele.cache/` al lado del audio y de su `.tele` (las 12 más nuevas por sample), así que al reabrir el
proyecto no hay que volver a calcularlas. Se puede borrar esa carpeta sin perder nada.

Todas las pistas (audio y MIDI) tienen además la página **TRIG**, con lo que es de cada trig. A la izquierda, `COND`, la
condición para que dispare, con las del Octatrack. Los botones de arriba van en grupos de a pares (una condición y su
negada): `ALWAYS`, `1ST` / `!1ST` (la primera vuelta del pattern), `PRE` / `!PRE` (según lo que pasó con la condición
anterior de esta pista), `NEI` / `!NEI` (lo mismo con la pista de arriba) y `FILL` / `!FILL` (no hay modo fill: la
primera nunca pasa). Las `A:B` se eligen en dos pasos: `EVERY` (cada cuántas vueltas, de 2 a 8) y `LAP` (en cuál
dispara; sólo se pueden elegir las que caben en el ciclo). Una tira dibuja el ciclo, con las vueltas donde dispara
llenas, y una frase lo dice con palabras («fires on lap 6 of every 8»). La perilla `PROB` es sólo de la probabilidad (de
`1%` a `99%`; al tope de abajo, `ALWAYS`). A la derecha, `MICRO`, el
microtiming, con su perilla y una regla al lado: la raya alta del centro es la rejilla, las rayas chicas son 24avos de
paso y las medianas, los medios; la marca muestra cuánto se corre el trig (hasta 23/24 de paso antes o después) y se
puede arrastrar. Con un paso tomado (`k`) se escriben como p-lock de ese trig; sin él, valen para todos los trigs de la
pista. Un paso con p-locks pero sin trig no dispara: cambia lo que la voz que suena sigue en vivo. La afinación fina de
las pistas de audio, `FINE` (±50 cents), está en SRC, al lado de `PTCH`.

La página **LFO** (también en todas las pistas) tiene una columna por cada uno de los tres LFO de la pista, como los del
Octatrack. En cada una: `SPD` y `DEP` (velocidad y profundidad, con p-locks y scenes), `PHS` (en qué punto de su vuelta
arranca la onda, de 0° a 357°), `DST` (una lista con el parámetro al que le suma: los de SRC y AMP, los de sus efectos
o, en las MIDI, nota, velocity, largo, acorde, TRAN, los dos CC y el arpegio; `—` = a ninguno), `WAV` (otra lista:
`TRI SAW SQR EXP RMP RND`, sus invertidas `ITRI`… y las ocho dibujadas `T1`–`T8`), `MUL` (botones: multiplica la
velocidad, de x1 a x64) y `TRG` (botones: qué hace con los trigs; `FREE` sigue de largo, `TRIG` vuelve a empezar,
`HOLD` queda fijo en el valor del momento, `ONE` y `HALF` dan una vuelta o media y paran, y `S.TRG` `S.ONE` `S.HLF`
hacen lo mismo con el arranque del pattern). Al lado de la lista de ondas, un recuadro dibuja la onda elegida, corrida
lo que diga `PHS`; con el transporte andando, un punto lo recorre y marca por dónde va la onda en cada momento. Si es una `T`, se dibuja ahí mismo con el ratón (16 pasos de −127 a 127; cerca del centro queda en
cero), y `RAMP` pone todos los pasos en rampa hacia el siguiente o los saca, y `CLEAR` la deja en cero. Cada pista tiene
su `T` (la de su número), y cualquier pista de su clase, de audio o MIDI, puede elegirla.

Van siempre con el tempo: un LFO da SPD × MUL / 128 vueltas por compás (SPD 32 con x4 = una por compás). Con `DEP` 127
llega de una punta a la otra del destino. El LFO 3 puede mover la velocidad y la profundidad del 1 y del 2, y el 2 las
del 1. Un CC movido por un LFO se manda cada vez que cambia, no sólo con el trig.

Se cargan `.wav` y `.aif`/`.aiff` (PCM de 16 a 32 bits y float). Los samples de más de 8 millones de frames (unos
3 minutos a 44,1 kHz) no se suben a memoria: se leen del disco mientras suenan, así que un proyecto con horas de
audio abre rápido. Esos no se pueden estirar con `CPLX` (suenan como cinta); `BEAT`, `TONE` y `TEXT` sí andan. Un
archivo del pool que no está deja su lugar en silencio y avisa en la barra de mensajes.

`tools/ot2tele/ot2tele.py <proyecto OT> <carpeta AUDIO> <carpeta de salida>` convierte un proyecto de Octatrack
(bancos, patterns, parts, pistas de audio y MIDI con sus arpegiadores, slices) en un `.teleproj`; no copia audio: el
pool apunta a los archivos donde están y los slices van a los `.tele` de al lado. Con `--dry` sólo informa.
Las scenes de cada part se traen como scene locks de las pistas de audio (pitch, rate, STRT, LFO, AMP, VOL y XVOL,
el filtro, el delay y la reverb), con las que van en A y B; `ot2tele.py <proyecto OT> <carpeta AUDIO> --scenes-into
<archivo .teleproj>` se las agrega a un proyecto ya importado, sin tocar lo demás (deja el original en `.bak`).

Los slices de cada sample se guardan solos en `nombre.wav.tele`, al lado del audio. La escucha del navegador
sale por la salida CUE: el par físico y el nivel se eligen en la [configuración](#configuración).

**teledrumz** (caja de ritmos de 16 pads, con síntesis y sample en cada uno)

| Tecla | Acción |
|---|---|
| `1` `2` `3` `4`, y con `⇪` también `q w e r`, `a s d f`, `z x c v` | tocan los pads, en el mismo orden que se ven |
| `←` `→` · `⌥←` `⌥→` | pad · paso con el cursor |
| `↑` `↓` (con `Shift`, de a 8) | mueve la última perilla tocada; sin ninguna, cambia de fila de pads |
| `Shift-Enter` · `j` | pone o saca el trig del paso · lock trig (sólo cambia parámetros, sin golpe) |
| `k` | toma el paso para p-lockear: las perillas escriben en él. `k` o `Esc` lo sueltan |
| `⌫` | saca el lock de la última perilla; si no tiene, vacía el paso. En scene, saca el cambio o vacía la scene |
| `s` | modo scene · `Esc` vuelve a tocar |
| `l` | samples |
| `v` | vista STEP / LAS 16 |
| `[` `]` · `f` | página · seguir lo que suena |
| `{` `}` · `Tab` | pattern anterior / siguiente · vista PATTERNS (`n` renombra, `⌫` vacía) |
| `m` · `e` · `g` | mute del pad · FILL · grabar |
| `Enter` | la secuencia vuelve al principio |
| `,` `.` | octava del modo cromático |
| `⌥⇧←` `⌥⇧→` | corre los trigs de la pista un paso |
| `⌘C` `⌘V` | copia y pega el paso; en scene, la scene; en PATTERNS, el pattern con su kit y sus samples |

Con el ratón: un clic en un pad lo toca, más fuerte cuanto más arriba. Un clic en un paso lo pone o lo saca y arrastrar arriba o abajo
cambia su fuerza. Las perillas se arrastran (con `⌘`, fino), giran con la rueda y dos clics las asignan a una de la miniatura o las
vuelven a su valor inicial (con un paso tomado, sacan el lock).

- **Pads**: el 1 está abajo a la izquierda. Modos: `tocar`, `mute`, `cromático` (16 notas del elegido), `16 vel` (16 fuerzas) y `scene`.
- **Sonido**: cada pad suma un modelo de síntesis (`syn`, ocho perillas que cambian con él) y un `sample`; los dos pasan por el filtro
  (siete tipos), la envolvente, el `ovr` y un LFO a cualquier parámetro. `choke` (1-4) junta pads que se cortan entre sí. El delay y la
  reverb (`envíos`) son del kit.
- **Modelos**: 32, y seis más que terminan en `v1`: los de la primera teledrumz.
- **Sonidos**: 22 de fábrica. Los propios se guardan en `~/.telesintesis/teledrumz.presets` y están en todos los proyectos. No llevan el sample.
- **Samples**: hasta 127 por proyecto. Un archivo soltado sobre un pad se carga en él.
- **Kits**: hasta 128 por proyecto, ocho de fábrica. Un kit son los 16 sonidos, el delay y la reverb, las 16 scenes, los lados del crossfader y las ocho perillas de la
  miniatura. Cada pattern elige uno, y varios pueden compartirlo.
- **Scenes**: guardan los parámetros que se muevan en ellas, de cualquier pad. El crossfader va de la de `A` a la de `B`; lo que no es
  continuo (tipos, modelos de onda) cambia a mitad de camino.
- **Patterns**: 128 (A01–H16), de hasta 64 pasos, con swing, acento, reparto euclidiano y largo y velocidad por pista (`por pista`).
  Cada paso tiene fuerza, nota, largo, microtiming, probabilidad, condición y retrig; `dispara` dice qué arranca con él (la síntesis, el
  sample, la envolvente del filtro, el LFO).
- **Grabar**: los golpes con su fuerza, las notas del modo cromático y las perillas (como p-locks). `cuantizar` los lleva al paso.

Los proyectos hechos con la teledrumz anterior se abren y suenan igual: sus ocho pistas pasan a los pads bd, sd, cp, ch, oh, lt, ht y cb.

**telefemme** (sintetizador FM de cuatro operadores, 16 pistas y 16 voces)

| Tecla | Acción |
|---|---|
| `←` `→` · `⌥←` `⌥→` | pista · paso con el cursor |
| `Shift-Enter` · `j` | pone o saca el trig del paso · lock trig (sólo cambia parámetros, sin nota) |
| `k` | toma el paso para p-lockear: las perillas escriben en él, y las notas que se tocan quedan en él. `k` o `Esc` lo sueltan |
| `↑` `↓` (con `Shift`, de a 8) | mueve la última perilla tocada |
| `⌫` | saca el lock de esa perilla en el paso; si no tiene, vacía el paso |
| `v` | vista STEP / ROLL / ALL |
| `[` `]` · `f` | página · seguir lo que suena |
| `{` `}` · `Tab` | pattern anterior / siguiente · vista PATTERNS |
| `l` | presets (`⌫` sobre uno propio lo borra, con confirmación) |
| `m` · `e` · `g` | mute de la pista · FILL · grabar |
| `Enter` | la secuencia vuelve al principio |
| `1`…`0`, y con `⇪` también `q w r t y i o` · `,` `.` | tocan notas (blancas y negras) · octava |
| `⌥⇧←` `⌥⇧→` | corre los trigs de la pista un paso |
| `⌘C` `⌘V` | copia y pega el paso, las notas elegidas del roll o, en PATTERNS, el pattern |
| `i` | importar de un Digitone (ver **Digitone: importar proyectos y sonidos**) |

Con el ratón: un clic en un paso lo pone o lo saca y arrastrar pinta; `⌘`clic sólo lo elige; `⌥`clic lo escucha;
`Shift`-clic pone un lock trig. Las perillas se arrastran (con `⌘`, fino), giran con la rueda y dos clics las asignan a
una perilla de la miniatura o las vuelven a su valor de fábrica (con un paso tomado, sacan el lock). En las envolventes, el filtro y el algoritmo se arrastran sus puntos.

- **Motor** (FM TONE): `c`, `a`, `b1` y `b2` son las relaciones de los operadores; A modula con su envolvente (ENV A) y el
  grupo B con la suya (ENV B). Ocho algoritmos; en el dibujo, lo lleno es lo que se oye por las salidas X e Y, y la vuelta
  naranja, el operador que se realimenta. `harm` les suma armónicos (negativo, a C; positivo, a A y B1), `dtun` desafina A
  y B2 (casi nada hasta la mitad; en 127, la relación de A sube 0,5 y la de B2, 0,75), `mix x-y` cruza las dos salidas. `2/2` muestra los desplazamientos, el seguimiento de teclado y las demoras
  de las envolventes. `lev` es cuánto modula un operador, no cuánto se oye: en los algoritmos 7 y 8, el volumen de A y B
  lo lleva sólo su envolvente.
- **Filtro**: `multi` (de pasabajos a pasaaltos con `type`) o `lp4`, su envolvente, y antes o después (`b-w pre` / `post`)
  una banda con `base` y `wdth`. **Amp**: `adsr` o `ahd`. **Fx**: saturación, bits y frecuencia de muestreo.
- **LFO**: tres por pista, a cualquier parámetro del sonido; `bpm` los ata al tempo. En `free` no empieza con la nota, y `fade` no lo toca.
- **Voces** (debajo del teclado): `voices` es cuántas tiene la pista (`all`, las que haya): al tocar una de más se corta la más vieja.
  `unison` toca varias por nota, sin pasarse de ésas, y `spread` las desafina y las abre.
- **Envíos**: delay, reverb y chorus de la máquina, uno de cada para todo el pattern (`editar`). Cada pista manda lo suyo. En el
  delay y en la reverb, `lpf` se cuenta desde `hpf`, como `wdth` desde `base`: si juntos llegan a 127, los agudos pasan enteros.
  `fdbk` en 64 repite igual de fuerte; más arriba, los ecos crecen.
- **Copiar patterns**: `⌘C` y `⌘V` en PATTERNS, en la misma telefemme o de una a otra; van con sus sonidos, sus efectos y las perillas de la miniatura.
- **Patterns**: 128 (A01–H16), cada uno con sus 16 sonidos, hasta 128 pasos y largo y velocidad por pista
  (`por pista`; `master` es cada cuánto vuelven todas a empezar). `cambio` dice cuándo entra el pattern pedido.
- **Trigs**: hasta ocho notas por paso, cada una con su velocity, largo y microtiming; condición (FILL, PRE, NEI, 1ST, LST, A:B;
  otro clic la da vuelta), probabilidad y retrig.
- **Presets**: 26 de fábrica. Los propios se guardan en `~/.telesintesis/telefemme.presets` y están en todos los proyectos.
- **En la miniatura**: las dieciséis teclas son los pasos, o lo que elijan PRESET, MUTE, KEYS, TRK, PTN y BANK: con TRK eligen la
  pista y con MUTE la mutean.
  En el teclado, `a`…`k` y `z`…`,` son esas dieciséis, y `1`–`8` mutean.
- **Las ocho perillas de la miniatura** (`a`…`h`) mueven lo que les asignes de cualquier pista, y siguen ahí al elegir otra. En la
  ventana, doble clic en una perilla abre la lista de las ocho: un clic en una fila la asigna (en la que ya la tiene, la suelta) y la
  última vuelve el parámetro a su valor inicial. La asignada lleva su letra al lado; en la miniatura muestra el nombre, el valor y el
  número de su pista. Un parámetro va en una sola. Son de cada pattern: al cambiar de pattern cambian, y al copiarlo van con él. Con un paso tomado, las de la pista elegida
  escriben en él, y el doble clic en la ventana saca el lock. Se guardan con el pattern (`macros`); las de un proyecto de la 0.1.3, que valían para todos, pasan a los patterns con
  algo y al elegido.

Los proyectos hechos con la telefemme anterior se abren y se convierten; el sonido puede cambiar un poco. Los guardados hasta la versión 0.1.1 también se convierten: las escalas son ahora las de un Digitone, y los números de muchas perillas (tiempos, niveles, filtro, overdrive, efectos) cambian para que el sonido siga lo más parecido posible.

**teletaur** (sintetizador monofónico de bajos)

| Tecla | Acción |
|---|---|
| `←` `→` | paso con el cursor |
| `Shift-Enter` · `j` | pone o saca la nota del paso · lock trig (sólo cambia parámetros, sin nota) |
| `a` · `s` | acento · slide del paso |
| `k` | toma el paso para p-lockear: las perillas escriben en él. `k` o `Esc` lo sueltan |
| `↑` `↓` (con `Shift`, de a 8) | mueve la última perilla tocada; sin ninguna, la nota del paso (con `Shift`, de a octavas) |
| `⌫` | saca el lock de esa perilla en el paso; si no tiene, vacía el paso |
| `v` | vista STEP / ROLL |
| `[` `]` · `f` | página · seguir lo que suena |
| `{` `}` · `Tab` | pattern anterior / siguiente · vista PATTERNS |
| `l` | presets (`⌫` sobre uno propio lo borra, con confirmación) |
| `m` · `e` · `g` | mute · FILL · grabar |
| `Enter` | la secuencia vuelve al principio |
| `1`…`0`, y con `⇪` también `q w r t y i o` · `,` `.` | tocan notas (blancas y negras) · octava |
| `⌥⇧←` `⌥⇧→` | corre la secuencia un paso |
| `⌘C` `⌘V` | copia y pega el paso o, en PATTERNS, el pattern |

Con el ratón: un clic en un paso lo pone o lo saca; `⌘`clic sólo lo elige; `⌥`clic lo escucha; `Shift`-clic pone un lock trig. Las
perillas se arrastran (con `⌘`, fino), giran con la rueda y dos clics las asignan a una perilla de la miniatura o las vuelven a su
valor de fábrica (con un paso tomado, sacan el lock). Los puntos del filtro y de las envolventes se arrastran. En el roll: un clic dibuja
una nota y arrastrar sin soltar la estira; arrastrarla la mueve (con `⌥`, la copia), arrastrar su final cambia el largo y, hasta tocar la que
sigue, la liga con slide; dos clics la borran; `⌘`clic escucha la altura.

- **Osciladores**: dos, de sierra a cuadrada sin saltos (`onda 1`, `onda 2`). `freq 2` corre el segundo hasta dos octavas, en semitonos, y `beat`
  lo desafina hasta medio semitono. `hard sync` lo reinicia con el primero; `note sync` hace que los dos empiecen juntos en cada nota. El **sub** es un
  seno o una cuadrada, una o dos octavas abajo del primero. `octava` corre todo.
- **Glide**: `lcr` va siempre a la misma velocidad, `lct` tarda siempre lo mismo y `exp` sale rápido y llega despacio. Con `legato`, sólo entre notas ligadas.
- **Bend**: cuántos semitonos baja (`▾`) y sube (`▴`) la rueda del teclado.
- **Mezcla**: los dos osciladores, el sub, ruido y `ext`, lo que entra de afuera. Se conecta con `entrada` o en la patchera (`AUDIO IN`): otra máquina,
  o un par de la interfaz, en mono. Pasa por el filtro y la envolvente de volumen: se oye mientras suena una nota.
- **Filtro**: pasabajos de 24 o 12 dB por octava, que con `reso` a tope silba solo. `env` es cuánto lo mueve su envolvente (negativo, lo
  cierra), `key` cuánto sigue a la nota, `vel` cuánto depende de la fuerza, y `drive` satura antes de entrar.
- **Envolventes**: `legato` no las reinicia entre notas ligadas, `cada` las dispara con cada nota desde donde están, y `de cero`, desde cero.
- **LFO**: triángulo, cuadrada, sierra, rampa, al azar (`s&h`) o la envolvente del filtro (`env`), al tono y al filtro. `bpm` lo ata al tempo; `sólo vco 2` no le mueve el
  tono al primero; `con nota` lo reinicia con cada una. Sin eso sigue andando también en silencio.
- **Salida**: volumen, cuánto depende de la fuerza, saturación, y la **prioridad**: con varias teclas apretadas, si suena la más grave, la más aguda o la última.
- **Patterns**: 128 (A01–H16), cada uno con su sonido y las perillas de su miniatura. Hasta 64 pasos, con velocidad, swing y `cambio`, que dice cuándo entra el pattern pedido.
  `⌘C` y `⌘V` en PATTERNS los copian, también de una teletaur a otra.
- **Cada paso**: nota, fuerza, largo, microtiming, condición (otro clic la da vuelta), probabilidad y retrig. El **acento** suena más fuerte y abre más el filtro; cuánto, lo
  dice el `acento` del pattern. El **slide** sostiene la nota hasta la que sigue y va a ella con el glide.
- **Grabar**: lo que se toca queda escrito con su fuerza y su largo; lo que se toca ligado, con slide. `cuantizar` lo lleva al paso.
- **Presets**: 28 de fábrica. Los propios se guardan en `~/.telesintesis/teletaur.presets` y están en todos los proyectos.
- **En la miniatura**: las dieciséis teclas son los pasos, o lo que elijan PRESET, KEYS, PTN y BANK. En el teclado son `a`…`k` y `z`…`,`. El corte tiene su perilla; las otras ocho
  (`a`…`h`) mueven lo que les asignes, con doble clic en la ventana, y son de cada pattern.

Los proyectos hechos con la teletaur anterior se abren y suenan igual: su sonido pasa a cada uno de sus patterns.

**Las máquinas del proyecto.** Un proyecto nuevo arranca con una sola, una teletrack vacía. Con `+ AGREGAR MÁQUINA` (el botón
chico de la esquina de abajo a la derecha del lienzo; clic, o `Enter` sobre él) se abre una lista de tipos —teletrack, teledrumz, telefemme, teletaur— y la que elijas se agrega y entra por el primer canal
del mixer que no tenga entrada y no sea un retorno de envíos. Puede haber hasta seis a la vez y más de una del mismo tipo
(`teletrack-2`…, cada una con su archivo y su canal). Para quitar una, se la elige en el lienzo y `Backspace` o `Supr`: pide
confirmación (`Enter` o `y` elimina, `Esc` o `n` cancela), deja su canal sin entrada y le saca las rutas MIDI. Un clic en la cabecera de una miniatura sólo la deja elegida (dos seguidos la abren); con una elegida, `⌘D` la duplica: una máquina
nueva con todo lo de la original, en el primer canal libre y con el volumen, el pan y los envíos de su canal. Las
miniaturas miden lo mismo, salvo la de teletrack, que es casi el doble de ancha (dos entran lado a lado en una ventana de 1456). El proyecto guarda la lista de máquinas en `[composer]` (`machines = [...]`); los de antes, sin
esa lista, tienen las máquinas que tengan tabla en el archivo.

**El lienzo de máquinas.** Las miniaturas se acomodan donde quieras: se arrastran de la cabecera, o de cualquier parte del
cuerpo que no sea un botón (soltar sin haber movido sigue siendo un clic: abre la máquina). Se mueven de a 8 píxeles, pueden
pisarse (la última que se tocó queda encima) y el lugar de cada una se guarda con el proyecto (`[composer.tiles]`); una
máquina nueva, o las de un proyecto de antes, van al primer lugar libre. El lienzo no termina en la ventana: llevando una
miniatura contra el borde derecho o el de abajo se corre solo y sigue, y después se recorre con la rueda (`Shift` + rueda, de
costado), con dos dedos en el trackpad hacia cualquier lado, o arrastrando el fondo; la barra del borde dice qué parte se está viendo, y también se arrastra (un clic fuera de ella lleva ahí). Las flechas van a la miniatura
más cercana hacia ese lado y el lienzo se corre para mostrarla. El botón `+` no se mueve con el lienzo y va siempre encima:
si una miniatura queda debajo, se la sigue pudiendo sacar de ahí corriendo el lienzo.

**Disparar samples a mano en sync.** En la onda, un clic toca el sample (o el slice) desde el principio y `⌘`+clic desde donde se
clickeó. El botón `U QUANT` de cada sample dice cuánto espera antes de sonar, como el QUANTIZED TRIG del Octatrack: `FREE` (ya),
`PLEN` (al empezar el pattern) o 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256 pasos (4 = un tiempo, 16 = un compás).
Con `⌘`+clic también se ajusta **desde dónde** suena: el punto va a la marca más cercana de ese QUANT, medida al tempo del sample y contada desde el inicio del slice (con 16, de compás en compás); `FREE` y `PLEN` lo dejan donde se clickeó.
Con el transporte detenido suena siempre ya; la secuencia nunca se cuantiza. Se guarda en el `.tele` al lado del audio, y
`tools/ot2tele/ot2quant.py` lo trae del proyecto de Octatrack.

**Deshacer y rehacer.** `⌘Z` deshace y `⌘⌥Z` rehace (también `⌘⇧Z` y `⌘Y`; `Ctrl` en vez de `⌘` fuera de macOS), en cualquier
pantalla. Vale para el mixer, las rutas, el tempo y todo lo que se edita en las cuatro máquinas. Una acción es lo que pasa entre
dos clics o teclas, o hasta 400 ms sin tocar nada: arrastrar una perilla, pintar trigs o girar la rueda son un solo paso. Los
pasos comparten lo que no cambió, así que cada uno cuesta sólo lo que se editó, y la historia llega hasta 2000 pasos o unos
384 MB de copias viejas, lo que ocurra primero. Se empieza de cero al abrir otro proyecto y al agregar, duplicar o quitar una máquina.

**La miniatura de teletrack** (en el lienzo de máquinas) se maneja con el ratón, como el frente de un Octatrack: ocho
botones de pista (T1–T4 a la izquierda, T5–T8 a la derecha); un clic elige la pista, `⌘`+clic (o su número, `1`…`8`, en el teclado) la
mutea o la desmutea y `Shift`+clic la pone en solo (la elegida queda apretada; encendida lleva la luz celeste (violeta en las MIDI); muteada, la luz y la leyenda apagadas; en solo, la luz amarilla); `MIDI` pasa los ocho botones a las pistas MIDI (M1–M8) y vuelve. Un botón se enciende con cada
trig de su pista. La pantalla del medio muestra el pattern que suena (y, titilando, el que está en cola), los niveles de
lo que **entra** (`IN`) y **sale** (`OUT`) del canal, y la onda del sample de la pista elegida (o de su slice, si tiene
`SLIC`, o el slice que está sonando, también si se lo toca con el teclado) o, si es MIDI, el roll de sus trigs, con una línea que marca por dónde pasa. En la cabecera, al lado de la luz del matiz de la máquina que mutea el canal, una índigo calla todo el MIDI de la máquina (apagada = callado; es la misma llave de la ventana). A la izquierda: `MIDI`, el **transporte de la máquina** (grabar, play y stop, como en el Octatrack: stop detiene su secuenciador aunque el del host siga, y play lo arranca desde el principio del pattern en el próximo compás del host —mientras espera, titila—; con el host detenido, arranca con él; grabar, ver **Grabar** más abajo), `BANK` y `PTN` (el banco y el pattern que suenan los dice la pantalla), y `<` y `>`, que van al pattern
anterior o siguiente, con `RETRIG` en el medio, que hace volver a empezar el pattern que suena (según su RETRIG QUANT). Sólo un clic en la pantalla abre la máquina, como `Enter` (o dos clics seguidos en la cabecera); el resto del frente que no es un botón sirve para agarrarla y moverla.

Abajo están las **dieciséis teclas** y `PAGE`, como en el Octatrack; un renglón encima dice qué son cuando no son los trigs. Con la miniatura elegida, las teclas `A`…`K` y `Z`…`,` del teclado son esas dieciséis.
Sueltas, son los trigs de la pista elegida: un clic prende o apaga el paso (cada tecla es un pad que se enciende del matiz de la pista, con un punto si tiene p-locks), la que suena
se marca y el número de cada negra va más claro. Debajo de las teclas corre la misma barra de avance del pattern que en la ventana: verde y, pasado el 75 %, roja y parpadeando. `PAGE` pasa a la página siguiente de la pista y muestra cuál se ve y de
cuántas (`2:4`), en vez de las cuatro luces del original, porque acá una pista llega a 512 pasos. Las otras teclas se
aprietan con un clic y quedan apretadas (otro clic en la misma, o `Esc`, las suelta):
- **`A` o `B`** (a los costados del crossfader): las teclas eligen la
  scene de ese lado. La de A y la de B van marcadas y las que tienen algo se ven más claras. La tecla sigue apretada,
  para probar otra scene.
- **`PTN`**: las teclas son los dieciséis patterns del banco; un clic pasa a ese pattern (o lo deja en cola, `>`) y
  las teclas vuelven a ser los trigs.
- **`BANK`**: las teclas son los bancos (con más de dieciséis, `PAGE` pasa a los siguientes); elegido uno, las teclas
  pasan a ser sus patterns.

A la derecha hay **ocho perillas** (`A`…`H`) que mueven lo que les asignes de cualquier pista: en la ventana de
teletrack, doble clic en una perilla abre un menú con las ocho y lo que tiene cada una (la fila bajo el ratón queda apretada, en celeste); un clic en una fila la asigna
(en la que ya la tiene, la suelta), y la última fila vuelve la perilla a su valor inicial. Un parámetro va en una sola
perilla, y las asignaciones son de cada part (se guardan con ella; las de un proyecto de antes valen para todas). La perilla asignada lleva su letra al lado en la ventana; en la miniatura muestra el nombre del parámetro y, en
la esquina, el número de su pista. Se arrastran (hacia arriba o a la derecha suben; mientras tanto se lee el valor
sobre las teclas) o se mueven con la rueda (`⌘`: de a 8), y mueven el valor de base de la part que suena. La asignación
se guarda con el proyecto (`[[teletrack.macros]]`). Debajo, el crossfader entre las
scenes A y B se arrastra (o se mueve con la rueda, en el mismo sentido que el de la ventana).
Con la miniatura elegida, `1`…`8` mutean las pistas; con `Bloq Mayús`, la fila `q` … `p`
dispara los slices o toca las notas de la pista elegida, como en la ventana, y `{` `}` van al pattern anterior o siguiente.

**Mixer**: `←` `→` canal · `↑` `↓` `PgUp` `PgDn` volumen · `⌫` o `Supr` el fader vuelve a 0 dB · `m` mute.
Cada tira tiene, de arriba abajo: `PAN` y los envíos `A` y `B`, el fader con su medidor y, al pie, los dB y las teclas
`M` (mute, azul) y `S` (solo, roja); el ecualizador está en la vista de perillas (`Tab`). Un clic en los dB baja el canal
al mínimo (`-inf`). El ecualizador es el de un mixer de DJ: cada perilla, en el medio, no actúa; al mínimo saca su banda
del todo y al máximo la sube 6 dB (los cruces están en 250 Hz y 2,5 kHz, a 24 dB por octava). Va después de los efectos del
canal y antes de los envíos y el fader. Las perillas se arrastran o se mueven con la rueda, y se pegan al medio.
**Ruteo**: flechas para moverse, `Enter` conecta/desconecta.

En la pantalla principal, `Tab` pasa por las tres vistas del mixer: **entero** (pan y envíos, y el fader con
su medidor a lo alto), **perillas** (el ecualizador en columna y más grande —`HIGH`, `MID`, `LOW`—, debajo las dos perillas
de sus cruces, que muestran los Hz: de 80 a 800 el de abajo y de 0,8 a 8 kHz el de arriba; después pan y envíos, y el
medidor y el fader acostados sobre los dB, `M` y `S`) y **colapsado** (sólo las etiquetas de los canales). Un clic en la
cabecera de un canal abre su configuración. Después de tocar una perilla de una tira con el ratón (arrastre o rueda), `⌫`
la vuelve a su lugar: el medio, o cero los envíos; si lo último que se tocó no fue una perilla, `⌫` deja el fader en 0 dB.
En la configuración del canal, el visor `NOMBRE` de la barra de título deja escribirle un nombre (`Enter` o un clic afuera
lo confirma, `Esc` lo deja como estaba; vacío, vuelve a mostrar el de su entrada). Sin una
máquina elegida, `1`…`0` mutean o desmutean los canales 1 a 10 y `Q`…`Y` los 11 a 16. La rueda o los dos dedos sobre una
perilla o un fader van como arrastrarlos: hacia arriba, sube. En las perillas de teletrack (las de la ventana y las de la
miniatura) los dos dedos las mueven además lo mismo que arrastrarlas: un paso por píxel en la ventana (las de pocas
opciones, una cada 24) y todo el recorrido en 127 px en la miniatura.

## El canal

`Enter` sobre un canal del mixer (o un clic en los tres puntos de su cabecera) abre su detalle. Arriba está el **recorrido de la
señal** como una cadena de nodos: ENTRADA → hasta cuatro efectos → SALIDA, y en una línea más
abajo los dos envíos, cada uno colgando del nodo del que se toma. Un clic en un nodo muestra
abajo sus controles:

- **ENTRADA**: de dónde viene el canal (una máquina, una externa con audio o un par de entradas
  de la interfaz: `IN 1/2`, `IN 3/4`…, los que tenga la interfaz de entrada elegida en la
  [configuración](#configuración)), la **ganancia** de entrada (de −24 a +23,6 dB; en 0 dB no
  actúa) y el medidor de lo que entra a la cadena, ya con esa ganancia.
- **SALIDA**: a dónde va (el principal, otro canal o un par de salidas físicas), el **volumen**,
  el medidor de lo que sale, el pan, mute y solo.
- **ENVÍO A / B**: a qué canal o par de salidas manda, cuánto, y si se toma **PRE** o **POST**
  fader. PRE sale antes del volumen y el pan (no lo cambian; el mute sí lo calla) y se dibuja
  colgando del nodo anterior a la salida; POST los sigue y cuelga de la salida.
- **Efectos**: `+` abre el menú para agregar uno, otro clic sobre el efecto elegido lo cambia y
  `×` lo quita. Sus perillas, llaves y opciones son las de la página FX de teletrack (la curva
  del filtro incluida), con una tabla que dice qué es cada parámetro.

Las perillas se arrastran o se mueven con la rueda; doble clic las vuelve a 0 dB (el pan, al
centro; las de un efecto, a su valor inicial). Los medidores retienen el pico un momento. Las dos barras de cada medidor son la izquierda y la derecha: el de salida (también el de la tira del mixer y el del principal) se mide después del fader y el pan, así que el pan se ve ahí.

El **master** se abre igual (`Enter` sobre su tira, o un clic en su cabecera) y es un canal
más, sin envíos: su ENTRADA es lo que los canales le mandan (la lista los muestra y elegir uno
abre ese canal), con su ganancia y su medidor; después van hasta cuatro efectos; y su SALIDA
tiene el volumen, el medidor y el par de salidas de la interfaz por el que sale (`OUT 1/2`,
`OUT 3/4`…). A los canales no se les ofrece como salida directa el par que usa el master.

| Tecla | Acción |
|---|---|
| `Tab` / `Shift-Tab` | nodo siguiente / anterior |
| `↑` `↓` · `Enter` | elegir en la lista del nodo · confirmar |
| `←` `→` (con `Shift`, de a 8) | la perilla del nodo: ganancia, pan o nivel del envío |
| `f` (en un envío) | PRE / POST |
| `⌫` | la perilla vuelve a su punto de partida |
| `PgUp` `PgDn` · `m` · `s` | volumen · mute · solo |
| `e` | agregar un efecto |
| en un efecto: `←` `→` · `↑` `↓` · `Enter` · `x` | elegir parámetro · moverlo · cambiar de plugin · quitarlo |
| `Esc` | volver al mixer |

En el proyecto, cada canal guarda sólo lo que se aparta de lo normal:

```toml
[[composer.channels]]
ch = 3
input = "in 2"          # entradas 3/4 de la interfaz (o el nombre de una máquina o externa)
gain = 80               # 0..127; 64 = 0 dB, cada paso 3/8 de dB
eq_low = 0              # ecualizador (eq_low, eq_mid, eq_high): 0..127; 64 = no actúa, 0 = sin esa banda
eq_xlo = 64             # cruces del ecualizador (eq_xlo, eq_xhi): 0..127; 64 = 250 Hz y 2,5 kHz
send_a = 100            # nivel del envío A (100 = 0 dB)
send_a_to = "ch 15"     # "ch N", "out K" (par de salidas K) o "none"
send_a_pre = true       # PRE fader; sin esto, POST
output = "master"       # "master", "ch N", "out K" o "none"

[composer.main]         # el master: como un canal, sin entrada ni envíos
volume = 80
gain = 64
output = "out 2"        # sale por las salidas 3/4 (sin esto, por las 1/2)

[[composer.main.fx]]
plugin = "tele.filter"
```

## La patchera

`Shift-Tab` desde el composer (o `F3`) abre la patchera: la parte de atrás del rack. Hay un panel por
máquina, uno por cada interfaz de audio del sistema (con su nombre, sus pares de entradas y de salidas; las que no están abiertas se ven apagadas), uno del `CLOCK`, uno por máquina externa y,
abajo, el mixer: arriba la entrada de sus 16 canales y abajo sus salidas, con la del principal (`MAIN`) al final. Los jacks redondos de metal son de audio (estéreo) y los
de cinco contactos, de MIDI.

- **Tender un cable**: arrastrar de una salida a una entrada (o al revés). Mientras se arrastra se encienden
  los jacks donde puede ir; el cable sale de un color al azar, cuelga y se balancea hasta quedarse quieto.
  El color se guarda en el proyecto.
- **Sacarlo**: tirar de la ficha que está en la entrada y soltarla en cualquier lado (o llevarla a otra
  entrada). `⌫` con el ratón sobre un jack le saca todos sus cables.
- **Una entrada de audio, un cable**: el nuevo reemplaza al que estaba. **A una entrada MIDI pueden llegar varios**
  (por ejemplo, dos teletracks a la misma interfaz) y todo lo que traen se mezcla; si las dos usan los mismos canales,
  el aparato recibe las notas y los programas de ambas. Al tirar de la ficha sale el último que se enchufó, y `⌫` los
  saca a todos. Una salida puede ir a varias entradas. Es lo mismo que la entrada del canal: lo que se cambia acá se ve allá.
- **teletrack** tiene una salida por pista de audio (`T1`…`T8`) además de `MAIN`. Una pista enchufada a un
  canal **deja de sonar por `MAIN`**: sale sólo por su canal, con su volumen, pan y efectos de pista, para
  no oírse dos veces. Al desenchufarla vuelve a `MAIN`.
- **Entrada de teletaur** (`AUDIO IN`, `IN`): lo que pasa por su filtro, de la interfaz o de otra máquina. Cuánto entra lo dice `ext`, en su mezcla.
- **Entradas de teletrack** (`AUDIO IN`, `T1`…`T8`, arriba de las salidas): lo que se mezcla en cada pista de audio. Les llegan entradas
  de la interfaz, o la salida de otra máquina: una telefemme enchufada a `T3` pasa por la pista 3, con sus efectos, y `INP` dice
  cuánto entra. Sigue sonando también por su canal del mixer, si tiene: para oírla sólo por la pista, sacale ese cable. Una
  pista suelta (`T1`…`T8`) de otra teletrack no entra, ni dos teletracks que se escuchen en ronda: se realimentarían.
  Son las mismas del botón `I INPUT` de la pista, y como él valen para la **part** de ahora, que se lee
  al lado (`PART 1`): con otra, se ven los cables de esa otra. Un cable lleva el par entero, en estéreo; para tomar un solo lado
  (mono) está el botón (que dice qué máquina entra, pero sólo elige las de la interfaz), y la patchera lo muestra igual y lo dice abajo.
- **Salidas del mixer**: `MAIN` va siempre a un par de salidas de la interfaz (se lo cambia llevando su ficha
  a otro par). Un canal sin cable en su salida va al principal; enchufado a un par de la interfaz sale
  directo por ahí, sin pasar por el principal. Al par del principal no se enchufan canales.
- **Los cables son de la interfaz con la que se hicieron.** Si esa interfaz no está (se desenchufó, o el
  proyecto se abre en otra máquina), sus cables no se pierden ni pasan a la que haya: quedan guardados en
  el proyecto, se ven apagados en el panel de esa interfaz y vuelven solos cuando se la abre otra vez. Un
  cable nuevo en la misma entrada (o en la misma salida del mixer) reemplaza al guardado.
- **MIDI**: cada máquina tiene `IN`, `OUT` y `THRU`. `OUT` es lo que la máquina toca; `THRU` repite lo que
  le llega por `IN` (así se encadenan aparatos). Una externa muestra el `MIDI IN` y el `MIDI OUT` de sus
  puertos. Son las mismas rutas del menú MIDI de cada máquina, que lista las otras máquinas y los puertos, y desde el que también se ponen y se sacan (los de un `THRU` y el del clock aparecen ahí cuando están puestos). Una máquina no se enchufa a sí misma.
- Con el ratón sobre un jack, abajo dice a dónde va, y sus cables quedan encendidos sobre los demás.

## MIDI

- **Controlador**: CC 1 = crossfader; CC 70–77 = los ocho primeros parámetros de la página actual (en una telefemme, una teledrumz o una teletaur, las ocho perillas de su miniatura).
- **teletrack recibe** notas en los canales 1–8: disparan las pistas de audio 1–8
  (nota relativa a C4 como transposición, velocity como volumen), salvo las que reenvía una pista MIDI.
- **THRU**: una pista MIDI con un canal de entrada elegido (`I INPUT`, en la barra del teclado) reenvía en vivo por su
  `CHAN` las notas, controles y pitch bend que le llegan, sin grabar y también con el transporte detenido. La llave
  `THRU` de ese menú (o `t`) lo apaga; viene encendida y se guarda con la part.
- **teledrumz recibe** notas en el canal 10 con el mapa de batería General MIDI
  (36 bd, 38 sd, 37 rs, 39 cp, 41 bt, 45 lt, 47 mt, 50 ht, 42 ch, 46 oh, 49 cy, 56 cb, 70 sh, 75 cl, 80 sy, 58 sm), con su velocity. Un cambio de programa en el canal 11 elige el pattern.
- **telefemme recibe** cada pista por su canal: de fábrica, la pista 1 por el 1, la 2 por el 2, y así hasta la 16. Se cambia con `midi`, arriba a la derecha del teclado de su detalle (clic para la lista, o la rueda): de 1 a 16, u `off` para que la pista no reciba. Vale para todos los patterns y se guarda con el proyecto. Dos pistas con el mismo canal suenan juntas. Un cambio de programa en el canal 11 elige el pattern.
- **teletaur recibe** notas y pitch bend en el canal 12, o el que se elija arriba a la derecha de su detalle (al lado de `midi`; `off` para ninguno). Tocar ligado hace glide, y una nota
  muy fuerte (velocity de más de 110) lleva acento. Un cambio de programa en el canal 11 elige el pattern.
- **Pistas MIDI** M1–M8: acordes de hasta 4 notas, velocity, largo, arpegiador, dos CC y banco/programa, por su
  canal (`CHAN`, OFF = mudo).
- **MIDI por la red** (`telesintesis net`): un puerto más en todas las listas de entradas y
  de salidas MIDI, que une a las computadoras con telesintesis que lo usen. Lo que una manda
  por él le llega a las demás por el suyo: notas, CC, cambios de programa y clock, en los dos
  sentidos. Se encuentran solas (Bonjour), sin direcciones ni Configuración de Audio MIDI,
  por la red que las una: el wifi, un cable de red o un cable Thunderbolt/USB4 directo entre
  las dos (el Puente Thunderbolt de macOS). Al lado del nombre dice cuántas hay conectadas.
  Nada sale a la red hasta que algo lo usa (un ruteo, el clock), y un proyecto nuevo no lo
  agrega solo. Si se corta, se vuelve a conectar. Para el tempo conviene `LINK`.
- **Clock**: la fuente `clock` del ruteo manda 24 ppq + start/stop; los puertos de MIDI CLOCK OUT
  (en CONFIG) lo reciben en todos los proyectos. Con `EXT`, el transporte sigue al clock de
  MIDI CLOCK IN; y cada máquina puede tener su propio reloj (ver el botón MIDI de teletrack).
- Sin proyecto, cada puerto MIDI del sistema aparece como máquina externa; las máquinas les
  mandan y las escuchan. El MIDI externo sale con un buffer de retardo y jitter < 1 ms.

## APC40 mkII

Con un Akai APC40 mkII enchufado, el composer lo toma solo (no hay que elegirlo en ningún lado, ni ocupa un puerto MIDI del proyecto) y maneja sus luces. Al salir lo deja como estaba.

Del composer, siempre:

- **Faders 1-8 y MASTER**: el volumen de los canales 1-8 del mixer y el del principal.
- **Botones 1-8 (ACTIVATOR) y SOLO**: mute y solo de esos canales. El número encendido = el canal suena.
- **DEVICE ← →** (1 y 2): la máquina anterior y la siguiente en la pantalla principal, en el orden en que se ven (por filas, de izquierda a derecha). Dentro del detalle de una teletrack recorren sus pistas: las ocho de audio y después las ocho MIDI, dando la vuelta; en el de una telefemme o una teledrumz, sus dieciséis (en las otras máquinas, pasan a la máquina de al lado). Con la vista PATTERNS abierta, pasan a la vista PATTERNS de la teletrack de al lado (las máquinas que no tienen esa vista se saltean).
- **DETAIL VIEW** (8): la vista siguiente del mixer, como `Tab`.
- **SESSION**: va a la vista PATTERNS de la teletrack, telefemme, teledrumz o teletaur elegida (entra a la máquina si hace falta), con los pads desde la fila del pattern que suena: el recuadro blanco `pads` los marca en la pantalla. Otra vez, vuelve a su vista principal. Encendido = se ve PATTERNS.
- **PLAY**: play / stop.
- **La perilla TEMPO**: el tempo general, de a 1 bpm; con **SHIFT** apretado, de a 0,1.
- **NUDGE −** y **NUDGE +**: como las teclas `nudge −` `nudge +` de la ventanita del tempo: mientras se
  aprietan, el transporte corre un 3 % más lento o más rápido (con **SHIFT**, un 1 %).
- **TRACK SELECTION 1-8**: elige ese canal del mixer y la máquina que entra por él (con un detalle abierto, pasa al de ella). Encendido = el canal elegido: apretarlo de nuevo entra al detalle de su máquina, y otra vez vuelve al composer. En un canal sin máquina elige sólo el canal. Si la máquina se elige de otro modo, el canal pasa a ser el de ella.
- **Las ocho perillas de arriba** (una sobre cada canal): el canal elegido. 1, 2 y 3 son los graves, medios y agudos de su ecualizador, la 4 el pan, y la 5 y la 6 los envíos A y B (el ecualizador y el pan se pegan al centro). La 7 y la 8 no hacen nada.
  **Con el detalle de una teletrack o una telefemme abierto** son el nivel de sus pistas, sin cambiar la elegida: las flechas ← → de BANK SELECT pasan de las 1-8 a las 9-16. En teletrack, las 9-16 son las pistas MIDI M1-M8 y su nivel es la velocity.

De la máquina elegida (la que se ve o, en la pantalla principal, la del foco; con el foco en el mixer, la última que lo tuvo). Con una teletrack:

- **Los pads**: los patterns, una fila por banco (arriba el primero) y ocho por fila. Apretar uno pasa a ese pattern, como `Enter` en la grilla (si suena, según su regla de cambio). Cada pad lleva el color de su pattern: a media luz los que tienen algo, encendido el elegido, latiendo el que suena y parpadeando el que está en cola. Las flechas de **BANK SELECT** corren la grilla: ← → entre los patterns 1-8 y 9-16, ↑ ↓ de a un banco.
- **Los pads, con el detalle abierto** (teletrack o telefemme): la secuencia de la pista elegida, sea de audio o MIDI. Las cuatro filas de arriba son 32 pasos: encendidos los que tienen trig (azul en las pistas de audio, violeta en las MIDI, rosa en telefemme), amarillos los que sólo tienen p-locks, apagados los vacíos, y en verde el que va sonando. Apretar uno lo enciende o lo apaga. La fila de abajo son los tramos de 32 pasos: blanco fuerte el que se ve, latiendo el que suena; apretar uno (o las flechas ↑ ↓ de **BANK SELECT**) lleva a él y deja de seguir lo que suena (`f` vuelve a seguirlo). **DEVICE ← →** cambian de pista. Con la vista PATTERNS (**SESSION**), y desde la pantalla principal, los pads son los patterns.
- **DEV. ON/OFF** (5), con el detalle de una teletrack o una telefemme abierto: los pads son los **mutes** de sus dieciséis pistas, y apretarlo otra vez los devuelve a lo que eran. Encendido = mutes. La fila de arriba son las pistas 1-8 y la segunda las 9-16 (en teletrack, las MIDI M1-M8): encendida la que suena, en rojo a media luz la muteada. En teletrack, con alguna en solo, apretar un pad saca los solos y los mutes.
- **CLIP/DEV. VIEW** (7): en el composer, entra al detalle de la máquina elegida (para volver, TRACK SELECTION). Con el detalle de una teletrack abierto, los pads pasan de la secuencia a los **slices** de la pista elegida, y al revés. Encendido = slices. Las cuatro filas de arriba son 32 slices, en orden desde arriba a la izquierda: en azul los que hay, en verde el que suena (sin slices, el primero toca el sample entero); las flechas ↑ ↓ de BANK SELECT pasan a los 33-64. La fila de abajo son las ocho pistas de audio: apretar una la elige; blanco fuerte la elegida, latiendo las que suenan, a media luz las que tienen sample. Los slices disparados no se graban en la secuencia.
- **CLIP STOP 1-8**: disparan los slices 1-8 del sample de la pista elegida (sin slices, el 1 toca el sample entero). Encendidos donde hay un slice; parpadea el que suena. Las flechas ← → de BANK SELECT pasan a los slices 9-16 y a los que sigan (las mismas flechas corren los patterns de la grilla); con el detalle abierto, con **SHIFT** apretado. **STOP ALL CLIPS** detiene lo que suena en esa pista.
- **A|B** (uno por canal, al lado de ACTIVATOR): aprieta la `A` del crossfader de la teletrack conectada a ese canal (amarillo), otra vez la `B` (naranja) y otra, ninguna. Es el mismo `A` o `B` de la miniatura. Con uno apretado, **CLIP STOP 1-8** eligen la scene de ese lado: parpadea la que tiene y se encienden las que tienen algo; las flechas ← → de BANK SELECT pasan de las scenes 1-8 a las 9-16 (en la vista PATTERNS siguen corriendo los patterns). Si la teletrack no era la máquina elegida, también la elige.
- **Las ocho perillas de DEVICE CONTROL** (a la derecha): las ocho de la miniatura; el anillo muestra el valor, y queda apagado en las que no tienen nada asignado.
- **El deslizador A-B**: el crossfader.
- **DEV. LOCK** (6): ata el deslizador A-B al crossfader de la máquina elegida. Mientras está encendido la sigue moviendo a ella, aunque pases a otra; todo lo demás (pads, perillas, A|B) va a la que elijas. Otra vez, lo suelta. En una máquina sin crossfader no hace nada. No se guarda con el proyecto.

Con una telefemme, los pads y las perillas hacen lo mismo con sus patterns y las ocho perillas asignadas de su miniatura; **CLIP STOP 1-8** tocan las notas de la escala desde la octava elegida, y en su detalle **SHIFT** + las flechas ← → de BANK SELECT la cambian. **STOP ALL CLIPS** calla todo.

Con una teletaur es igual que con una telefemme: con su detalle abierto, los pads son su secuencia, con los pasos en rojo.

Con una teledrumz, los pads son los patterns en la pantalla principal y en PATTERNS. Con su detalle abierto:

- **Los 4×4 de abajo a la izquierda**: los 16 pads, con el color de su sonido. En modo scene, las 16 scenes.
- **Los 4×4 de abajo a la derecha**: con qué fuerza suenan (los pads del aparato no la miden), de la más suave abajo a la izquierda a la más fuerte arriba a la derecha. **CLIP/DEV. VIEW** los cambia por los 16 pasos del pad elegido.
- **La fila de arriba**: repetir el pad que se aprieta a 1/8, 1/16 o 1/32; tresillos; acento; FILL; elegir el pad sin tocarlo; fuerza fija.
- **DEV. ON/OFF**: los 16 pads son los mutes. **A|B** aprieta la `A` o la `B` del crossfader: los pads, o CLIP STOP 1-8, eligen la scene de ese lado.
- **CLIP STOP 1-8** tocan los pads 1-8. Las flechas ← → de BANK SELECT cambian de pad (en cromático, de octava) y ↑ ↓ de página. Las perillas de arriba son el volumen de los 16 pads, como en las otras.

El color de un pattern se elige en su ficha (vista PATTERNS, fila COLOR; con varios elegidos va a todos). Se guarda con el proyecto.

## Máquinas externas

En el proyecto, una por entrada:

```toml
[[composer.external]]
name = "digitone"
midi_in = "Elektron Digitone"    # puerto del que recibimos
midi_out = "Elektron Digitone"   # puerto al que mandamos
audio_in = [3, 4]                # entradas de la interfaz por donde vuelve su audio
```

Cada externa con `audio_in` es un canal del mixer. Su audio entra por la interfaz de
entrada elegida en la [configuración](#configuración) (macOS pedirá permiso de micrófono
a la terminal); sin una elegida, esos canales quedan en silencio.

## Configuración

El botón **CONFIG** de la barra de arriba, o `⌘;` (también `⌘,`) desde cualquier pantalla (cierra lo que
esté abierto encima), abre la configuración, repartida en solapas: **AUDIO**, **MIDI**, **PLUGINS**, **ASPECTO** y
**PROYECTO**. Las cuatro primeras no son del proyecto: valen para todos y se guardan en
`~/.telesintesis/config.toml`. La última es del proyecto abierto y se guarda con él. Cada cambio se
aplica en el momento (el audio se corta un instante al cambiar de interfaz o de
frecuencia) y se guarda solo. Abajo a la derecha dice la versión que está corriendo.

**AUDIO**

- **Salida de audio** e **entrada de audio**: la interfaz de cada una (la entrada puede
  ser `<ninguna>`).
- **Frecuencia de muestreo**: las que acepta la interfaz de salida (44,1 · 48 · 88,2 ·
  96 · 176,4 · 192 kHz).
- **Tamaño del buffer**: cuadros por bloque que se le piden a la interfaz (`AUTO` = los que
  tenga; 128 · 256 · 512 · 1024 · 2048). Al lado, el que está usando y cuánto dura. Más grande
  aguanta más carga, con más latencia. Si hay cortes, la consola escribe una línea por segundo
  con cuántos hubo, la carga más alta del hilo de audio y el buffer: con la carga alta, el
  cálculo no llega a tiempo; con la carga baja, conviene un buffer más grande. Lo caro de
  arrancar una voz CPLX (posicionar y cebar el estirado: varios milisegundos si empieza lejos
  del principio del sample) se hace de antemano, de a poco y con el tiempo que sobra de cada
  bloque, para el próximo trig de cada pista y para su primer trig en el pattern que viene (el
  pedido, el siguiente de la cadena o el mismo con RETRIG): así no se juntan todas en el bloque
  en que el pattern vuelve al paso 1 o cambia. Una voz CPLX que igual arranca sin preparar (a
  mano, por MIDI, con un cambio inmediato) reparte ese trabajo en los bloques siguientes y
  entra unos milisegundos tarde, en vez de cortar el audio de todo. El hilo que manda el MIDI corre en tiempo real, como el
  de audio, y los trabajos pesados de fondo (estirar samples, leerlos) en segundo plano.
- **Escucha (CUE)**: el par de salidas físicas por donde sale y su nivel (0–127, 100 =
  unidad; clic, arrastre o rueda sobre la barra).
- **SALIDA DEL METRÓNOMO**: `CUE`, el clic sale por la salida de escucha (con el nivel de la
  escucha: lo oye sólo quien toca, si la escucha va a otro par que el principal); `MAIN`, sale
  por el par de salidas del principal, sumado a la mezcla después del fader del principal (su
  volumen no lo mueve y no aparece en sus medidores).
- **NIVEL DEL METRÓNOMO**: 0–127, 100 = unidad (clic, arrastre o rueda sobre la barra). Se
  prende y se apaga con el botón `CLICK` de la barra de arriba.

**MIDI**

- **MIDI CLOCK OUT**: los puertos de salida a los que va el MIDI
  clock del composer (24 ppq con start/stop); se marcan de a varios. Un puerto marcado que
  no está conectado sigue en la lista, para poder quitarlo.
- **MIDI CLOCK IN**: el puerto de entrada por el que llega un clock de afuera (o `<ninguna>`).
- **CLOCK DEL TRANSPORTE**: `INT`, el composer marca su tempo; `EXT`, lo sigue al clock de
  MIDI CLOCK IN (lo mismo que el botón `EXT` de la barra); `LINK`, va con la sesión de
  **Ableton Link** de la red local: todos los programas que lo tengan prendido (otra
  computadora con telesintesis, Live…) comparten tempo, compás y play/stop, sin elegir puertos
  ni direcciones. El que da play arranca en el próximo compás de cuatro de los demás
  (enseguida si está solo); el tempo que cambia uno cambia en todos, y el que se suma toma
  el de la sesión. Al lado dice cuántos más hay, y el botón de la barra pasa a decir `LNK`
  (encendido cuando hay alguien más; un clic lo apaga). El MIDI CLOCK OUT sigue saliendo.
  Link es GPL v2 (o posterior).

**PLUGINS**

- **PLUGINS VST**: dónde se buscan los VST 2 y VST 3. `SYSTEM FOLDERS` prende o apaga las
  carpetas donde el sistema los instala (`/Library/Audio/Plug-Ins/VST` y `VST3`, y las mismas
  del usuario); `CUSTOM FOLDER` prende o apaga una carpeta propia, que se elige con `BROWSE…`
  (el diálogo del sistema; sólo con `CUSTOM FOLDER` prendido). `RESCAN` recorre esas carpetas
  y arma la lista de plugins: cada bundle se carga en un proceso aparte, así uno roto o que se
  cuelga no se lleva puesto al programa (a los 25 s sin contestar se lo deja de lado). Debajo
  queda cuántos efectos e instrumentos encontró y cuántos no cargaron. La lista se guarda en
  `~/.telesintesis/vst-plugins.toml`: no hace falta escanear en cada arranque, sólo al instalar
  o quitar plugins. Ver [VST](#vst).

**ASPECTO**

- **PALETA DE COLORES**: los colores de toda la interfaz. Hay nueve, cada una con su muestra:
  grafito (la de fábrica), petróleo, medianoche, bosque, vino, papel y niebla (las dos claras),
  alto contraste y monocromo (sólo grises: ahí las cosas se distinguen por su claridad). La puesta tiene el nombre encendido. Cada color significa lo mismo en todas; este manual los nombra como se ven en grafito
  (lo encendido, celeste; lo MIDI, violeta; los loops, coral). No cambian los cables de la patchera,
  los colores que se les ponen a los patterns ni las luces del APC40.

**PROYECTO**

- **AFINACIÓN (LA 4)**: a cuántos Hz va el la de referencia, de 400 a 480 (440 de fábrica). Se
  mueve con clic, arrastre, la rueda o `←` `→` (de a 1 Hz), y se escribe con decimales tocando el
  número o tecleándolo (`432`, `442.5`; `Enter` confirma). Al lado, cuánto es eso en centésimos de
  semitono. La siguen siempre telefemme, teletaur y la síntesis de teledrumz, también las notas que están
  sonando. No la siguen los samples, las notas del efecto COMB ni los aparatos de afuera.
  Se deshace con `⌘Z`.
- **INSTRUMENTOS VST**: cada plugin calcula su propia afinación, así que se elige cómo la sigue
  cada uno:
  - `NO` (de fábrica): suena como lo afine el plugin.
  - `POR NOTA`: cada nota lleva su corrimiento. Es exacto, pero sólo sirve en los plugins que lo
    leen; en los demás (Diva y ACE, por ejemplo) no cambia nada. Rige para las notas que empiezan después del cambio.
  - `BEND`: un pitch bend fijo. Anda en casi todos, si el rango de al lado (`−` `+`, de 1 a 48
    semitonos) es el mismo que tiene el plugin en su ventana; con otro, desafina. Si el plugin
    tiene uno para bajar y otro para subir, con una afinación de menos de 440 vale el de bajar.
    Diva y ACE traen 7 para abajo. El bend que se toque se suma.

Los puertos MIDI se abren cuando algo los usa, también con el programa andando: un
aparato enchufado después de arrancar aparece en las listas al abrir CONFIG o el menú MIDI
de una máquina.

`↑` `↓` `←` `→` mueven el foco, `Enter` elige, `Tab` pasa a la solapa siguiente (`⇧Tab`, a la
anterior) y `Esc` cierra. Si al arrancar la interfaz guardada no está conectada, se usa la salida del
sistema (a la frecuencia que tenga) y ninguna entrada; lo guardado no se pisa, así que
al volver a enchufarla se usa otra vez.

## Plugins

Los efectos son plugins [teleplug](TELEPLUG.md): sin interfaz propia, la
pantalla la arma teletrack con los parámetros que el plugin declara. De
fábrica vienen Filter, Delay, Reverb, Chorus, Flanger, Dark Reverb, Plate Reverb, Spring Reverb, Tremolo, DJ EQ, Phaser, Comb Filter, Spatializer y Compressor (nativos). Chorus, Flanger
y las tres reverbs con nombre copian las del Octatrack:
el MIX de los dos es de potencia constante (el nivel no cae a mitad de camino, como con una mezcla lineal) y el
chorus conserva el estéreo de lo que entra; el **Flanger** tiene `DEL` (retardo), `DEP` (profundidad), `SPD` (velocidad), `FB` (realimentación; negativa da el
flanger hueco), `WID` (corre la fase del barrido del canal derecho) y `MIX`; el **Chorus** (de 2 a 10 taps) tiene los
mismos seis y, como el setup del OT, `TAPS` (cuántos taps) y `FBLP` (pasa-bajos de la realimentación).

- **Dark Reverb**: amplia, estéreo y de colas largas. `TIME` (0,3 a 30 s), `SHVG` (cuánto duran los agudos: al máximo
  como los graves, más abajo se apagan antes), `SHVF` (dónde empiezan esos agudos), `HP` y `LP` (filtran lo que entra),
  `MIX`, `SEND` y, del setup, `PRE` (retardo antes de la reverb) y `MONO` (de estéreo a mono).
- **Plate Reverb** (la Gatebox, aproximada): placa densa con compuerta. `TIME`, `DAMP` (paredes blandas: más alto, se
  apaga antes), `GATE` (cuánto espera para cortar la cola cuando la entrada queda por debajo de `GVOL`; en `INF` no
  corta), `HP` y `LP` (filtran la reverb), `MIX`, `SEND`, `GVOL` y `MONO`.
- **Tremolo**, vintage: `RATE` (0,5 a 15 Hz), `DEP` (cuánto baja el volumen), `WAVE` (`SINE` y `TRI` como los de
  válvula, `SQR` picado y `OPTO`, el óptico de los Fender: sube rápido, baja lento y «respira»), `SYNC` (una vuelta por
  `1/1` … `1/16T` del tempo, siempre a tiempo; en `FREE` va por `RATE`), `WID` (corre la fase del canal derecho; al 100 %
  va de lado a lado), `WARM` (saturación suave y agudos apagados, como una válvula) y `MIX` (el seco con el trémolo; arranca
  en 100). Con `DEP` y `WARM` en 0 no cambia nada.
- **Phaser**: de 2 a 10 etapas (`NUM`), como el del Octatrack: `CNTR` centro del barrido, `DEP`, `SPD`, `FB`, `WID`
  y `MIX`.
- **Comb Filter**: filtro peine afinado: `PTCH` la nota en que resuena, `TUNE` ±2 semitonos, `LP` apaga la
  resonancia, `FB` (negativa: una octava abajo) y `MIX`.
- **Spatializer**: ensancha la imagen estéreo (o se la inventa a un sample mono) sin dañar la suma a mono: `INP`,
  `DPTH`, `WDTH`, `HP`, `LP`, `SEND`; `PHSE` invierte la fase de lo agregado y `M/S` deja pesar centro (`MG`) y
  costados (`SG`).
- **Compressor**: `ATK` (0,5–100 ms), `REL` (50 ms–5 s), `THRS`, `RAT` (1:1 a 1:255), `GAIN`, `MIX`, y `RMS` (qué
  mira: picos o energía). Con `THRS` en 0 dB no actúa.
- **DJ EQ**: el ecualizador de los canales del mixer, para cualquier cadena. `LOW`, `MID` y `HIGH` van de 0 % (`KILL`: la
  banda desaparece) a 100 % (+6 dB), con 50 % (`FLAT`) sin actuar; `XLO` (80 a 800 Hz) y `XHI` (1 a 8 kHz) corren los
  cruces. Con las tres bandas en 50 % no cambia nada.
- **Spring Reverb** (aproximada): dos resortes por lado. `TIME`, `HP`, `LP`, `MIX`, `SEND`, `TYPE` (1 casi transparente, 3 bien
  resortero) y `BAL`.

**La llave `SEND`** (al lado de `MIX` en las cuatro reverbs y en el Delay) es el `MIXF` = SEND del Octatrack: `MIX`
pasa a ser el envío de una consola. El seco pasa entero, `MIX` dice cuánto **entra** al efecto y lo que sale de él va
entero, así que al cerrar `MIX` la cola (o los ecos) que ya estaba sonando sigue hasta apagarse sola, en vez de
cortarse. Sirve para mandar un golpe suelto a la reverb con un lock o una scene. Sin la llave, `MIX` es lo de siempre:
el nivel de lo que sale del efecto. No confundir con `WET` del Delay y la Reverb, que saca el seco (para canales de
retorno).

Un efecto de teletrack tiene hasta nueve controles, así que `BAL` de la Dark y la Plate no está (para usar una de esas
reverbs en un canal de retorno, `MIX` en 100 sin `SEND` deja sólo la reverb). Un LFO puede mover los ocho primeros. Como todos los de
fábrica, arrancan con `MIX` en 0: no cambian nada hasta subirlo. Los de la comunidad son
archivos `.wasm` en `~/.telesintesis/plugins/`, que corren en sandbox: un
plugin que se cuelga o falla queda en bypass y el audio sigue.

```sh
cargo build -p tele-bitcrush --release --target wasm32-unknown-unknown
cargo run --release -p teleplug-wasm --bin teleplug -- install \
    target/wasm32-unknown-unknown/release/tele_bitcrush.wasm
cargo run --release -p teleplug-wasm --bin teleplug -- list
```

## VST

Los plugins VST 2 y VST 3 de efectos se usan en la cadena de un canal del mixer (o del
principal) y en la de una pista de teletrack, mezclados con los de fábrica; los de instrumentos son máquinas (ver más abajo). Por ahora,
sólo en macOS. Lo que sigue vale para los dos lugares de efectos; lo propio de teletrack está
al final.

- **Agregar uno**: en el menú de efectos de la cadena (el `+`, o `e`), la última fila es
  `VST PLUGIN…`. Al entrar, el menú pasa a mostrar las **marcas** en orden alfabético (con
  cuántos plugins tiene cada una) y, al entrar a una marca, **sus plugins**, también en orden
  alfabético y con su formato al lado. `< ..` (o `Esc`, o `←`) vuelve un nivel; las listas
  largas corren con la rueda, las flechas y `PgUp`/`PgDn`. Si un plugin está en los dos
  formatos con el mismo nombre se muestra el VST 3, y de los que vienen `Mono` y `Stereo`
  (los de Waves), el estéreo. Al elegirlo se carga, queda conectado en la cadena y se abre
  su ventana.
- **La ventana del plugin** flota sobre la del programa. Se cierra con `Esc` o con su botón;
  el plugin sigue sonando.
- **El panel del efecto** (debajo de la cadena, donde van las perillas de los demás):
  - `OPEN` abre la ventana del plugin.
  - `ASSIGN` la abre si no lo está y entra en modo asignación: cada control que se toca en la
    ventana del plugin pasa a ser una perilla del panel, con el nombre que le da el plugin
    (como el *Configure* de Ableton Live). Hasta 12. En este modo, un clic en una perilla la
    elige y `⌫` o `Supr` la quita. `ASSIGN` de nuevo (o cerrar la ventana) termina.
  - Las perillas se mueven arrastrando, con la rueda o con `↑` `↓` (`←` `→` eligen cuál); el
    valor se lee como lo escribe el plugin, y lo que se mueve en su ventana se ve acá.
  - `SAVE` guarda el estado del plugin como un **preset**: pide un nombre (`Enter` guarda,
    `Esc` cancela) y, sin nombre, inventa uno (`preset_01`, `preset_02`…). Un nombre que ya
    existe pisa ese preset.
  - El visor de al lado muestra el preset elegido; un clic abre la lista de los guardados y
    elegir uno lo pone en el plugin.
- **Dónde quedan los presets**: en `settings/<nombre del plugin>.telepresets`, al lado del
  proyecto. Es un archivo de texto con todos los presets de ese plugin, cada uno con su nombre.
- **El estado se guarda con el proyecto**, se haya guardado un preset o no: al guardar, cada
  plugin escribe su estado en el `.teleproj` (junto con sus perillas asignadas), y al abrirlo
  vuelve como estaba.

El plugin es el mismo aunque cambie de lugar en la cadena, y quitar un efecto se deshace con
su estado. Si al abrir un proyecto un plugin no está instalado o no carga, su lugar queda en
la cadena (deja pasar el audio) y el panel dice por qué. Con otra frecuencia de muestreo los
plugins se cargan de nuevo con su estado (la ventana se cierra).

### Instrumentos: la máquina VST

Un instrumento VST es una máquina más. En **ADD MACHINE**, `VST MACHINE` entra a las marcas
de instrumentos y, dentro de cada una, a sus plugins (`< ..`, `Esc` o `←` vuelven; la rueda,
las flechas y `PgUp`/`PgDn` corren las listas). Al elegir uno se agrega la máquina en el
primer canal libre del mixer, con ese instrumento cargado, y se abre su ventana.

La máquina no tiene pantalla propia: todo está en su miniatura, que lleva el nombre del
instrumento. Por eso no se abre con `Enter`, y `|`, `` ` `` y `F1` la saltean al recorrer las
pantallas de las máquinas.

- `OPEN` (o `Enter` con la miniatura elegida) abre la ventana del plugin; `Esc` la cierra.
- `ASSIGN` la abre y entra en modo asignación: cada control que se toca ahí pasa a ser una
  perilla de la miniatura, hasta 9: seis arriba y tres abajo. En ese modo, un clic en una
  perilla y `⌫` o `Supr` la quita. Las perillas se mueven arrastrando o con la rueda.
  Un clic en el número de abajo de una perilla deja **escribir el valor**: `Enter` (o un clic
  en otro lado) lo pone y `Esc` lo deja como estaba. Vale un número (`12`, `-3.5`; queda el
  más cercano que el plugin tenga) o el comienzo de una palabra en los controles con
  opciones (`mo` → `mono`). Mientras se escribe, las teclas no hacen de atajos.
- **`A`, el crossfader y `B`**, al lado de las tres perillas de abajo, como en teletrack. Un clic en
  `A` (o en `B`) la deja apretada: desde ahí, lo que se ponga en una perilla es **lo que vale de ese
  lado**, y mientras tanto suena ese lado, esté donde esté el crossfader. Otro clic (o `Esc`) la
  suelta. El crossfader lleva cada perilla de lo que vale en A a lo que vale en B; una perilla fijada
  de un solo lado vale, del otro, lo que valía antes de fijarla, y las que no tienen nada fijado no
  se mueven. Con `A` o `B` apretada, las perillas que tienen algo fijado de ese lado se ven en rojo (la
  perilla y su valor), como los p-locks de teletrack; sin apretar, una luz al lado de la perilla
  dice que tiene algo fijado de algún lado; con el lado apretado, `⌫` o `Supr` sueltan lo de la perilla elegida. El
  crossfader se arrastra o se mueve con la rueda, y todo se guarda con el proyecto. Cargar un preset
  no cambia lo fijado. Con el APC40, eligiendo la máquina, las perillas mueven las ocho primeras y
  el deslizador A-B, el crossfader.
- `SAVE` guarda un preset con nombre (vacío: `preset_01`…) y el visor de al lado abre la lista
  de los guardados, en `settings/<instrumento>.telepresets` al lado del proyecto. En la
  lista cada preset lleva adelante su número (`01`, `02`…, en el orden en que se guardaron).
- Un **program change** que llega por el canal que escucha (`CH`) carga el preset de ese
  número: el programa 1 es el `01`. Es el `PROG` de una pista MIDI de teletrack, así que el
  sonido puede cambiar con la part. Si no hay preset con ese número, lo dice la línea de
  estado y no cambia nada. El mensaje no se le pasa al plugin.
- `MIDI IN` es de dónde recibe las notas: un desplegable con las demás máquinas del proyecto
  (`teletrack`, `teletrack-2`…) y los puertos MIDI de entrada, cada uno con su luz. Un clic
  marca o desmarca una fuente (pueden ser varias; la lista queda abierta hasta hacer clic
  afuera). Para tocarla desde una pista MIDI de teletrack: marcar acá esa teletrack y poner
  el mismo canal en la pista y en `CH`.
- `CH` es el canal MIDI que escucha: un desplegable con `ALL` y los dieciséis canales.
- En la cabecera, como en toda máquina: a qué canal del mixer va (`→ CH 02`, un clic lo
  cambia), el cuadradito del canal (mute) y el del MIDI (apagado, no le llega ninguna nota
  y se sueltan las que sonaban).

El instrumento, su estado, sus perillas, el canal MIDI y el preset elegido se guardan con el
proyecto.

**En teletrack** el menú, la ventana y los presets son los mismos; los botones `OPEN`,
`ASSIGN`, `SAVE` y el visor del preset van en la cabecera del panel del efecto. Además:

- Las perillas asignadas (hasta 12) son parámetros de teletrack como los de cualquier
  efecto: van de 0 a 127 y llevan p-locks y locks de scene; los LFO llegan a las ocho
  primeras. Mover el control en la ventana del plugin mueve la perilla, y al revés.
- El plugin de un slot es **uno solo para todas las parts** que lo usan: cada part guarda los
  valores de sus perillas (y se los pone al plugin cuando pasa a sonar), pero lo demás del
  estado del plugin es de todas.
- `Enter` sobre un VST abre su ventana (no pasa al efecto siguiente, como con los de fábrica).
- Un VST copiado y pegado en otra pista es otro plugin, con el mismo estado y las mismas
  perillas.
- Los presets van en `settings/` al lado del proyecto, así que hace falta haberlo guardado
  una vez. El estado y las perillas se guardan con el proyecto, dentro de la parte de teletrack.

Los VST corren dentro del programa, no en sandbox como los `.wasm`: uno que se cae, se lleva
todo. Los VST 2 hechos sólo para Intel no cargan en una Mac con Apple Silicon (el escaneo
los cuenta entre los que no cargaron).

## Diagnóstico

```sh
cargo run -p telecomposer --example probe       # 3 s de kick, reporta pico y callbacks
cargo run -p telecomposer --example midi_ports  # puertos MIDI visibles
cargo run -p telecomposer --example midi_sink   # puerto virtual que imprime lo que recibe
cargo run -p telecomposer --example midi_send -- 2 1=127   # puerto virtual que manda CCs
cargo run --release -p telecomposer --example bench        # CPU de teletrack a full
cargo run --release -p telecomposer --example blocks -- proyecto.teleproj 30 128   # bloques más lentos de un proyecto
cargo run --release -p telecomposer --example blocks -- proyecto.teleproj 80 128 9 6   # ídem, cambiando de pattern cada 9 s entre los 6 primeros
cargo run --release -p teledrumz --example bench           # CPU de teledrumz, un kit de fábrica (1,0 %; con todo encendido, 5,2 %)
cargo run --release -p tele-engine --example bench          # CPU del mixer, 16 canales con efectos (0,8 %)
cargo run --release -p telefemme --example bench           # CPU de telefemme, 16 voces (1,6 %; con todo encendido, 3,6 %)
cargo run --release -p teletaur --example bench            # CPU de teletaur (0,15 %)
```

Si el medidor de la barra superior se mueve pero no se oye nada, revisá la interfaz:
teletrack sale por las salidas 1-2 del dispositivo de salida por defecto de macOS.


## Grabar (el botón rojo de la miniatura de teletrack)

Graba en la **pista elegida**, y nunca encima de algo: el botón sólo está habilitado si la pista de audio **no tiene
sample** o si la pista MIDI **no tiene trigs** en el pattern. Mientras dura la toma, la pantalla de la miniatura es una
casetera (sus carretes giran mientras graba) con el tiempo o las notas que lleva.
La excepción es una **toma recién grabada y todavía sin guardar**: se puede volver a grabar encima, y la nueva ocupa su
lugar (el archivo de la anterior se borra). Mientras está sin guardar, la barra de la onda dice `TAKE` y muestra
`SAVE TAKE`: abre un campo con un nombre propuesto (`t1-take-01`; lo primero que se escribe lo reemplaza), `Enter` le
pone ese nombre al archivo (no pisa uno que exista) y `Esc` cancela. Guardar el proyecto también la da por guardada,
con su nombre provisorio.

- **Pista de audio**: graba la entrada de la interfaz elegida en su `INPUT` (una = mono, dos = estéreo). Al terminar,
  la toma queda como sample en el slot libre de la pista: un WAV en `samples/` del proyecto (sin proyecto guardado,
  en `~/.telesintesis/recordings/`).
- **Pista MIDI**: graba las notas que llegan por el canal elegido en su `INPUT` (en la barra del teclado: `—`,
  `1` … `16` o `ALL`; el puerto se rutea a la máquina desde el menú MIDI del composer). Cada nota enciende el trig del
  paso más cercano con su nota, velocity y largo; varias en el mismo paso forman el acorde (hasta cuatro). Lo que se
  toca sale por el canal de la pista, para oírlo, si su `THRU` está encendido.
- **Cuándo empieza y termina** lo dice `U QUANT` (el mismo menú de siempre; en una pista sin sample y en las MIDI es
  la espera de grabar, y se guarda con el proyecto). En `FREE` graba **mientras el botón está apretado**. Con un
  valor (`16` = un compás, `PLEN` = el pattern) un clic arma la toma, que empieza en la próxima marca, y otro clic la
  termina al llegar la siguiente: el botón titila mientras espera. Con el transporte detenido no hay marcas: graba
  como en `FREE`. El sample grabado hereda esa espera.
- **CLEAR**: el de la barra de la onda libera el slot de sample de la pista y el de la barra del secuenciador borra
  todos los trigs de la pista en el pattern; los dos preguntan antes (`Enter` confirma) y se deshacen con `⌘Z`.
  Borrar los slices de un sample pasó al menú `G GRID` (`CLEAR SLICES`, o `⌫` con el menú abierto).

## Retrig (teletrack)

En la página SRC, `RTRG` es cuántas veces más vuelve a sonar el sample después de cada trig (`OFF` = ninguna) y
`RTIM` cada cuánto, en pasos (de `1/16` de paso a 8 pasos; `1` = un paso). Valen los de la part, o los del trig si
tiene un lock. Un trig nuevo corta los retrigs que quedaban del anterior.

## Mover o renombrar un proyecto (teletrack)

El proyecto nombra sus samples desde su propia carpeta: los de adentro como `samples/x.wav` y los de una carpeta
vecina como `../AUDIO/x.wav` (hasta tres carpetas hacia arriba; lo que está más lejos o en otro disco va con la
ruta entera). Así se puede renombrar el archivo o la carpeta del proyecto, o mudarlo junto con las carpetas que
usa. Si al abrir un sample no está donde dice, se lo busca por su nombre en la carpeta del proyecto, en la de
arriba y en las que tienen adentro; se avisa cuántos aparecieron así, y al guardar quedan nombrados donde están.

## Bancos: eliminar, exportar e importar (teletrack)

**Copiar un banco**, en la misma teletrack o de una a otra: un clic en su letra (o `Shift+B`, el del cursor) lo elige, y su fila queda
marcada; `⌘C` lo copia. Después, con el banco de destino elegido (o el cursor en él), `⌘V` lo pega. Van sus 16 patterns, sus 4 parts, los
nombres y colores, las perillas de la miniatura, los samples con sus slices y los VST, como plugins aparte. Si el destino no está
vacío hay que apretar `⌘V` dos veces seguidas: reemplaza todo el banco, y deshacer trae de vuelta sus patterns y parts. La cadena no cambia.

En PATTERNS, sobre el banco donde está el cursor (también con los botones de abajo):

| Tecla | Qué hace |
| --- | --- |
| `Shift+D` | elimina el banco: sus 16 patterns, sus 4 parts y su nombre. Hay que apretarlo dos veces seguidas; deshacer lo trae de vuelta. La fila se va entera y los bancos de abajo suben un lugar, con sus patterns, parts, nombre y lugar en la cadena (el que estaba en C pasa a ser el B). Nunca quedan menos de 16: sin bancos agregados, la última fila queda vacía |
| `Shift+E` | exporta el banco: se elige una carpeta y queda adentro una carpeta propia (el nombre del banco, o `bank-A`) con un archivo `.telebank` |
| `Shift+I` | importa un banco: se elige la carpeta que tiene el `.telebank` (aparece marcada `bank`) |

Para cambiar el orden, se arrastra un banco de su letra (o su nombre) hacia arriba o abajo: toda la fila pasa
al lugar donde se suelta y las del medio se corren. Las letras son del lugar, así que siguen en orden (a, b,
c…); lo que suena, la cadena y el cursor siguen a su banco. Un clic sin arrastrar sigue abriendo el nombre.

En la pantalla de carpetas, `S` decide qué pasa con los samples. Al exportar: copiarlos a `samples/` dentro de la
carpeta del banco (con sus slices), o dejar que el archivo los nombre donde están. Al importar: copiarlos a la
carpeta del proyecto, o usarlos desde donde están. El banco importado va al banco del cursor si está vacío y, si
no, al primero vacío: nunca reemplaza nada. Los samples que el proyecto ya tiene no se cargan dos veces. Viajan
también las perillas de la miniatura de sus parts y los VST de sus cadenas; la cadena de patterns y los mutes no.

## Octatrack: importar y exportar (teletrack)

En PATTERNS, `i` (o el botón `i importar octatrack`) abre una lista de carpetas: las que tienen un proyecto del
Octatrack (`project.work`) aparecen marcadas. `↑` `↓` mueven, `→` entra, `←` vuelve, `v` va a los volúmenes (la
tarjeta), `Tab` pasa de importar a exportar y `Esc` cierra.

**Importar** (`Enter` sobre un proyecto, o `g`) reemplaza lo que tiene ese teletrack: los bancos con patterns
usados, las parts (como están ahora, no las guardadas), las scenes, el pool de samples con sus recortes, slices,
loop, tempo y espera, los trigs con sus locks, condiciones y microtiming, y las ocho pistas MIDI con su arpegiador.
Con `s` se elige qué pasa con los samples: quedan donde están, o se copian a `samples/` del proyecto (que tiene que
estar guardado). Los slices se guardan junto a cada sample, salvo que ya tuviera los suyos. Se leen los proyectos
del sistema de fábrica y los de octamax (256 slots STATIC). Los efectos se pasan a los de tele-fx que los emulan
(filtro, EQ DJ, phaser, flanger, chorus, spatializer, filtro peine, compresor, eco, las tres reverbs), y RTRG y RTIM
al retrig de la página SRC. El EQ paramétrico, el lo-fi, las máquinas Pickup y Neighbor y los trigs de los
grabadores no pasan: el recuadro de la derecha cuenta qué quedó afuera y dónde (banco, part o pattern, pista), y
`c` copia ese informe al portapapeles. El tempo del proyecto se
informa, pero no cambia el del host.

**Exportar** (`g`) arma, en la carpeta que se está viendo, una carpeta con el proyecto (`project.work`,
`markers.work`, `bank01`–`16.work`, `arr01`–`08.work`). Con `s`, los samples se copian a `AUDIO/` al lado, como en
un set; si no, el proyecto los referencia donde están (sirve en la computadora, no en la tarjeta). `o` elige para
qué sistema se arma (las doce escalas del arpegiador son de octamax). Van los primeros 16 bancos y 64 pasos por
pista; los samples de más de 30 s van a slots STATIC y el resto a FLEX. El Octatrack toca a 44,1 kHz: lo que esté a
otra frecuencia queda anotado.

La lectura y escritura de los archivos usa la biblioteca [ot-tools-io](https://crates.io/crates/ot-tools-io), de
licencia GPL-3.0.

## Digitone: importar proyectos y sonidos (telefemme)

En el detalle o en PATTERNS, `i` (o el botón `i importar digitone`, al lado del preset) abre una lista de carpetas y archivos. Se leen los del Digitone, el Digitone
Keys y el Digitone II: los proyectos (`.dnprj`, `.dn2prj`) y los sonidos que Elektron Transfer guarda en la computadora, y los
volcados SysEx (`.syx`) de patterns, de sonidos o del proyecto entero. `↑` `↓` mueven, `→` o `Enter` abre, `←` sube de
carpeta y `Esc` cierra. Con `⇪` prendido `i` toca una nota: usá el botón. Un archivo soltado sobre el detalle de telefemme se abre directamente.

Abrir un archivo no cambia nada: el recuadro de la derecha dice qué trae, y cada cosa tiene su botón.

- **`p` trae los patterns.** Los de un proyecto van a sus lugares, de A01 a H16, y reemplazan los 128 de esa telefemme; uno suelto
  va al pattern en el que estás, y varios sueltos, a los lugares que tenían. Si eso pisa patterns con pasos, antes pregunta. `⌘Z`
  deshace toda la importación.
- **`s` guarda los sonidos** como presets propios, que están en todos los proyectos. Los que ya tenías no se repiten, y un sonido
  distinto con un nombre ya usado recibe un número.
- **Un clic en un sonido** lo pone en la pista elegida.

**Qué pasa**: los sonidos FM con sus operadores, envolventes, filtro, amp, efectos y LFO; los pasos con hasta
ocho notas, cada una con su velocity, largo y microtiming; los p-locks (los sound locks llegan como p-locks), las condiciones y
probabilidades, los lock trigs; el largo y la velocidad de cada pista, y el delay, la reverb y el chorus del pattern. El tempo del
proyecto se informa, pero no cambia el del host.

**Qué no**: las pistas MIDI y las máquinas del Digitone II que no son FM TONE (FM DRUM, WAVETONE, SWARMER) llegan con
sus pasos pero sin su sonido; el arpegiador, los filtros que telefemme no tiene, las notas después de la octava de un paso y las songs
quedan afuera. El recuadro cuenta qué quedó afuera y dónde (pattern, pista, paso); las songs no se cuentan. Tampoco se leen, ni se
cuentan, los retrigs, el swing y si un sonido es mono.

Del menú VOICE de un Digitone de la primera generación vienen las voces fijas (`voices`), el unísono y cuánto se abre: una pista con una
voz, o con dos en unísono, toca una nota por vez. De un Digitone II no se leen.

El motor sigue las leyes de un Digitone, medidas perilla por perilla sobre un aparato de la primera generación: cuánto modula cada
nivel y cómo lo baja su envolvente, HARM, FDBK, DTUN, el filtro con su resonancia, BASE y WDTH, el overdrive, los tiempos, el paneo, el
delay, el chorus, la reverb y cuánto desafina el unísono (hasta medio semitono, con el cuadrado de `spread`) (los tiempos del volumen y el fade de los LFO, según las mediciones que publica ChoralRoot FM-1). La
reverb es la que más se aparta: dura y se apaga igual, pero no es la misma sala. Tampoco están medidos LEV de B por encima de 96 ni
cuánto mueve un LFO a cada destino. Un LFO en `free` no arranca con la nota: cada una cae en otro punto de su vuelta, también en el aparato, y su `fade` no hace nada.

Lo importado con la versión 0.1.1 o una anterior se hizo con otras escalas, y suena distinto: hay que volver a importarlo.

Elektron no publica estos formatos. Lo que se sabe de ellos viene del trabajo de [DNX](https://github.com/NoiseAndMatter/DNX),
[SYXGRID](https://github.com/xrcstrecords/syxgrid-digitone-ii), [libdigitone](https://github.com/d-huck/libdigitone),
[digitone-syx-toolkit](https://github.com/emnyeca/digitone-syx-toolkit) y [ChoralRoot FM-1](https://github.com/Quixotic7/ChoralRootFM1);
el lector de telefemme es propio.
