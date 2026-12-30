#!/bin/sh
# Una captura de telesintesis para el sitio:
#
#   tools/shot.sh NOMBRE [PROYECTO.teleproj] [opciones de telecomposer…]
#
# Deja `public/img/shots/NOMBRE.png` (1456×900, interfaz en español). El
# proyecto es `demo.teleproj` si no se dice otro (`vst.teleproj`, o uno que
# no exista para arrancar de cero: `nuevo.teleproj`). Las opciones son las de
# `--snapshot`: `--machine 1`, `--channel 3`, `--keys "tab S-tab M-d"`,
# `--mouse "down:x,y up:x,y move:x,y key:enter"`.
# Necesita `tools/demo.sh` corrido antes y el binario release compilado.
set -e
here=$(cd "$(dirname "$0")/.." && pwd)
bin=${TELECOMPOSER:-$here/../target/release/telecomposer}
name=$1; shift
project=demo.teleproj
case "$1" in *.teleproj) project=$1; shift ;; esac
# `SHOT_LANG=en` saca la captura con la interfaz en inglés, a `shots/en/`.
lang=${SHOT_LANG:-es}
dir=$here/public/img/shots
[ "$lang" = es ] || dir=$dir/$lang
mkdir -p "$dir"
cd "$here/.demo/project"
# Un proyecto «nuevo» no deja nada atrás.
HOME="$here/.demo/home" "$bin" --lang "$lang" --size 1456x900 "$@" --snapshot "$dir/$name.png" "$project" >/dev/null 2>&1
echo "${dir#$here/}/$name.png"
