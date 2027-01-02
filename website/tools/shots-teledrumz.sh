#!/bin/sh
# Las capturas de la página de teledrumz de la guía, con su propio proyecto
# (`tools/teledrumz.teleproj`). `SHOT_LANG=en sh tools/shots-teledrumz.sh` las
# saca con la interfaz en inglés.
set -e
cd "$(dirname "$0")/.."
cp tools/teledrumz.teleproj .demo/project/teledrumz.teleproj
s() { name=$1; shift; sh tools/shot.sh "$name" teledrumz.teleproj "$@"; }

s teledrumz-miniatura
s teledrumz --machine 1
s teledrumz-samples --machine 1 --keys "l down right down down"
s teledrumz-scene --machine 1 --mouse "key:s down:357,373 up:357,373"
s teledrumz-16 --machine 1 --keys "v"
