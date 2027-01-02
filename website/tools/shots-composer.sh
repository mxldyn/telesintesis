#!/bin/sh
# Las capturas de las páginas «Primeros pasos», «El composer», «El mixer» y
# «La patchera» de la guía. Con `SHOT_LANG=en` salen en inglés, a `shots/en/`.
set -e
cd "$(dirname "$0")/.."
s() { sh tools/shot.sh "$@"; }

# Primeros pasos
s primeros-nuevo nuevo.teleproj
s primeros-guardar nuevo.teleproj --keys "M-s"
s primeros-abrir --keys "M-o"

# El composer
s composer-dos-maquinas vst.teleproj
s composer-mover vst.teleproj --mouse "down:900,56 move:800,100 move:560,196 up:560,196"
s composer-agregar --mouse "down:1360,512 up:1360,512"
s composer-duplicar --keys "M-d"
s composer-tempo --mouse "down:690,12 up:690,12"

# El mixer
s mixer-perillas --keys "tab"
s mixer-colapsado --keys "tab tab"
s mixer-retorno --channel 15
s mixer-envio --channel 1 --keys "tab tab"
s mixer-master --mouse "down:1380,562 up:1380,562"

# La patchera (la primera es la portada del sitio)
s patchera vst.teleproj --keys "S-tab" --mouse "down:151,151 move:300,400 up:318,784 down:197,151 move:300,400 up:394,784 down:243,151 move:300,400 up:470,784 down:289,151 move:300,400 up:546,784 down:643,93 move:900,200 up:1317,93 move:1000,420"
s patchera-vacia vst.teleproj --keys "S-tab"
s patchera-arrastrando vst.teleproj --keys "S-tab" --mouse "down:151,151 move:300,300 move:420,560"
s patchera-pista vst.teleproj --keys "S-tab" --mouse "down:151,151 move:300,400 up:318,784 move:318,784"
s patchera-midi vst.teleproj --keys "S-tab" --mouse "down:643,93 move:900,200 up:1317,93 move:1317,93"
s patchera-directa vst.teleproj --keys "S-tab" --mouse "down:242,848 move:300,760 up:103,686 move:242,848"
