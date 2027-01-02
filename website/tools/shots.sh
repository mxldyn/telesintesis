#!/bin/sh
# Todas las capturas del sitio: las portadas, los tutoriales y la guía.
# `SHOT_LANG=en sh tools/shots.sh` las saca con la interfaz en inglés.
set -e
cd "$(dirname "$0")/.."
[ -f .demo/project/demo.teleproj ] || sh tools/demo.sh
s() { sh tools/shot.sh "$@"; }

# Portadas
s composer
s teletrack --machine 1
s canal --channel 1

# Tutorial 1: crear un teletrack
s tut-nuevo nuevo.teleproj
s tut-agregar nuevo.teleproj --mouse "down:1360,512 up:1360,512"
s tut-dos nuevo.teleproj --mouse "down:1360,512 up:1360,512 key:enter"
s tut-navegador nuevo.teleproj --machine 1 --mouse "key:l key:down key:right key:k key:i key:c key:k"
s tut-trigs nuevo.teleproj --machine 1 --mouse "key:l key:down key:right key:k key:i key:c key:k key:enter down:34,493 up:34,493 down:122,493 up:122,493 down:210,493 up:210,493 down:298,493 up:298,493"

# Tutorial 2: conectarlo al mixer
s tut-patchera --keys "S-tab"
s tut-patch-arrastrar --keys "S-tab" --mouse "down:335,151 move:300,480"
s tut-patch-pista --keys "S-tab" --mouse "down:335,151 move:300,480 up:241,783 move:241,783"
s tut-patch-mixer --keys "S-tab" --mouse "down:335,151 move:300,480 up:241,783 key:esc"

# Tutorial 3: duplicarlo
s tut-duplicar --keys "M-d"

# Tutorial 4: agregar un VSTi
s tut-vst-menu vst.teleproj --mouse "down:1360,512 up:1360,512 key:down"
s tut-vst-maquina vst.teleproj
s tut-vst-midi vst.teleproj --keys "S-tab" --mouse "down:642,94 move:900,400 up:1317,94 move:1317,94"

# Tutorial 5: crear un pattern
s tut-pattern-vista --machine 1 --keys "tab"
s tut-pattern-pegar --machine 1 --keys "tab M-c right M-v"
s tut-pattern-variar --machine 1 --mouse "key:tab key:M-c key:right key:M-v key:enter key:tab down:146,90 up:146,90 down:188,493 up:188,493 down:364,493 up:364,493"
s tut-pattern-cadena --machine 1 --keys "tab M-c right M-v left S-enter right S-enter"

# La guía
sh tools/shots-composer.sh
sh tools/shots-teletrack.sh
sh tools/shots-telefemme.sh
sh tools/shots-teledrumz.sh
sh tools/shots-teletaur.sh
sh tools/shots-conectar.sh
