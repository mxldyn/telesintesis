#!/bin/sh
# Las capturas de las páginas de teletrack de la guía (teletrack, patterns,
# efectos, grabar, octatrack). `SHOT_LANG=en sh tools/shots-teletrack.sh` las
# saca con la interfaz en inglés, a `public/img/shots/en/`.
# Ninguna aprieta play ni grabar.
set -e
cd "$(dirname "$0")/.."
s() { sh tools/shot.sh "$@"; }

# Un clic (down + up) en cada punto `x,y`.
clicks() { for at in "$@"; do printf 'down:%s up:%s ' "$at" "$at"; done; }
# Escribir un nombre: la tecla que abre el campo, las letras y enter.
typed() { printf 'key:%s ' $(printf '%s' "$1" | fold -w1); printf 'key:enter '; }

# --- teletrack ---------------------------------------------------------------
# La pista 6 («break») y su menú de rejillas; con 16, queda partida en slices.
BREAK=$(clicks 498,90 1230,147)
SLICED="$BREAK $(clicks 1120,230)"
# Trigs en los pasos 1, 4, 7, 9, 11 y 14.
TRIGS=$(clicks 34,493 100,493 166,493 210,493 254,493 320,493)
s teletrack --machine 1 --mouse "$SLICED $TRIGS"
s teletrack-navegador --machine 1 --keys "l down right down down"
s teletrack-rejilla --machine 1 --mouse "$BREAK"
s teletrack-all --machine 1 --keys "v v"
# Paso 5 tomado con el botón PLOCK y la perilla PTCH arrastrada.
s teletrack-plock --machine 1 --mouse "$(clicks 122,493 686,551) down:216,362 move:216,340 move:216,330 up:216,330"
s teletrack-miniatura

# --- patterns ----------------------------------------------------------------
# Seis patterns con nombre y color (el color se elige en la ficha, y=289) y
# los bancos A y B con nombre (dos clics en su letra dejan escribirlo).
col() { clicks "$1,289"; }
PAT="key:tab key:r $(typed intro) key:M-c \
key:right key:M-v key:r $(typed base) $(col 1328) \
key:right key:M-v key:r $(typed fill) $(col 1202) \
key:right key:M-v key:r $(typed break) $(col 1265) \
key:down key:M-v key:r $(typed outro) $(col 1349) \
key:left key:left key:left key:M-v key:r $(typed dub) $(col 1307) \
key:esc $(clicks 32,165 32,165) $(typed live) $(clicks 32,127 32,127) $(typed demo) key:esc"
# Con nombres de banco la rejilla se corre: A01 en 151,125 y A04 en 397,125.
RANGE="$(clicks 151,125) shift:397,125 up:397,125"
s patterns --machine 1 --mouse "$PAT"
s patterns-ficha --machine 1 --mouse "$PAT $(clicks 233,125)"
s patterns-varios --machine 1 --mouse "$PAT $RANGE"
s patterns-cadena --machine 1 --mouse "$PAT $RANGE key:S-enter"
s patterns-exportar --machine 1 --mouse "$PAT key:S-E"

# --- efectos -----------------------------------------------------------------
FX="key:pgdn key:pgdn"
# Bajar el pasa-bajos y subir la resonancia del filtro.
LP="down:216,468 move:216,485 move:216,505 up:216,505 down:344,468 move:344,450 move:344,430 up:344,430"
# `+` y «reverb» en su menú; después, el filtro elegido otra vez.
s efectos --machine 1 --mouse "$FX $(clicks 572,346 660,438 250,350) $LP"
s efectos-agregar --machine 1 --mouse "$FX $(clicks 572,346)"
s efectos-delay --machine 1 --mouse "$FX $(clicks 430,350)"
s efectos-plock --machine 1 --mouse "$FX $(clicks 122,599 686,657) $LP"

# --- grabar ------------------------------------------------------------------
# T8 (vacía) elegida en la miniatura: el botón rojo queda habilitado.
s grabar-miniatura --mouse "$(clicks 486,247)"
s grabar-input --machine 1 --mouse "$(clicks 674,90 1291,147)"
s grabar-quant --machine 1 --mouse "$(clicks 674,90 1376,147)"
s grabar-midi --machine 1 --mouse "$(clicks 778,90 1291,147)"
s grabar-retrig --machine 1 --mouse "$(clicks 234,90) down:1240,362 move:1240,358 move:1240,356 up:1240,356"

# --- octatrack ---------------------------------------------------------------
s octatrack-importar --machine 1 --keys "tab i"
s octatrack-importar-copiar --machine 1 --keys "tab i s"
s octatrack-exportar --machine 1 --keys "tab e"
s octatrack-exportar-set --machine 1 --keys "tab e s o"
