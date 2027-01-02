#!/bin/sh
# Las capturas de las páginas «Conectar» y «Ajustes» de la guía (VST, MIDI,
# APC40 mkII, configuración). Con SHOT_LANG=en salen en inglés, en
# public/img/shots/en/.
set -e
cd "$(dirname "$0")/.."
s() { sh tools/shot.sh "$@"; }

# VST
s vst-canal vst.teleproj --channel 1 --keys "e"
s vst-menu vst.teleproj --mouse "down:1360,512 up:1360,512"
s vst-composer vst.teleproj
s vst-lado-a vst.teleproj --mouse "down:1033,243 up:1033,243"

# MIDI
s midi-menu vst.teleproj --machine 1 --mouse "down:1235,40 up:1235,40"
s midi-reloj --machine 1 --mouse "down:1235,40 up:1235,40 down:903,208 up:903,208"
s midi-cables vst.teleproj --keys "S-tab" --mouse "down:642,93 move:1000,200 move:1317,93 up:1317,93"

# APC40 mkII (los tokens apc: simulan CLIP/DEV. VIEW y SESSION)
s apc40-composer
s apc40-detalle --keys "apc:90.40.7F"
s apc40-patterns --keys "apc:90.66.7F"

# Configuración
s config-hoja --mouse "down:1415,12 up:1415,12"
s config-plugins --keys "M-; tab tab"
s config-proyecto vst.teleproj --keys "M-; tab tab tab tab 4 3 2 enter down right right enter right right right enter enter enter enter enter"
# Con otra paleta: se elige en la solapa aspecto (la sexta) y después se borra la configuración.
s config-paleta --machine 1 --keys "M-; tab tab tab right right right right right enter"
rm -f .demo/home/.telesintesis/config.toml
s config-entrada --channel 1
