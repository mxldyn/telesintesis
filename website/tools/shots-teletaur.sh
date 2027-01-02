#!/bin/sh
# Las capturas de la página de teletaur de la guía, con su propio proyecto
# (`tools/teletaur.teleproj`). `SHOT_LANG=en sh tools/shots-teletaur.sh` las
# saca con la interfaz en inglés.
set -e
cd "$(dirname "$0")/.."
cp tools/teletaur.teleproj .demo/project/teletaur.teleproj
s() { name=$1; shift; sh tools/shot.sh "$name" teletaur.teleproj "$@"; }

s teletaur-miniatura
s teletaur --machine 1
s teletaur-plock --machine 1 --keys "right right right right k"
s teletaur-roll --machine 1 --keys "v"
s teletaur-presets --machine 1 --keys "l"
