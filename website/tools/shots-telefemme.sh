#!/bin/sh
# Las capturas de la página de telefemme de la guía, con su propio proyecto
# (`tools/telefemme.teleproj`). `SHOT_LANG=en sh tools/shots-telefemme.sh` las
# saca con la interfaz en inglés.
set -e
cd "$(dirname "$0")/.."
cp tools/telefemme.teleproj .demo/project/telefemme.teleproj
s() { name=$1; shift; sh tools/shot.sh "$name" telefemme.teleproj "$@"; }

s telefemme-miniatura
s telefemme --machine 1
s telefemme-plock --machine 1 --mouse "cmd:156,550 up:156,550 key:k"
s telefemme-roll --machine 1 --keys "right v"
s telefemme-presets --machine 1 --keys "l"
