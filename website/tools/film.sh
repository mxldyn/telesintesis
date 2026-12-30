#!/bin/sh
# Filma un guion de `films/`:
#
#   tools/film.sh NOMBRE [PROYECTO.teleproj] [opciones de telecomposer…]
#
# Deja `NOMBRE.mp4` (H.264 y AAC) y `NOMBRE.jpg` (el primer cuadro, o el del
# segundo $POSTER) en `public/video/`, o en `public/video/en/` con
# `SHOT_LANG=en`. No abre ventana ni toca la interfaz de audio.
#   LOOP=1       funde el primer segundo con el último, para que la vuelta no se note
#   AUDIO=no     sin sonido
# Hace falta ffmpeg, el binario release y `tools/demo.sh` corrido antes.
set -e
here=$(cd "$(dirname "$0")/.." && pwd)
bin=${TELECOMPOSER:-$here/../target/release/telecomposer}
name=$1; shift
project=demo.teleproj
case "$1" in *.teleproj) project=$1; shift ;; esac
lang=${SHOT_LANG:-es}
dir=$here/public/video
[ "$lang" = es ] || dir=$dir/$lang
mkdir -p "$dir"
# Corto: el navegador de samples muestra la carpeta.
work=$(mktemp -d /tmp/film.XXXXXX)
trap 'rm -rf "$work"' EXIT
python3 "$here/tools/film-project.py" "$here/.demo/project" "$work/project" "$project"
mkdir "$work/home"

size=1456x900
grep -q '^strip' "$here/films/$name.film" && size=1456x972
mkfifo "$work/video.rgb"
# Primero, casi sin pérdida y rápido: la filmación va a tiempo real.
ffmpeg -v error -y -f rawvideo -pix_fmt rgb24 -s $size -r 30 -i "$work/video.rgb" -c:v libx264rgb -preset ultrafast -crf 4 "$work/raw.mkv" &
encoder=$!
# Si el programa falla, el que espera del otro lado del tubo se cierra.
(cd "$work/project" && HOME="$work/home" "$bin" --lang "$lang" --size 1456x900 "$@" --film "$here/films/$name.film" "$work/video.rgb" "$work/audio.wav" "$project") || { kill $encoder 2>/dev/null; exit 1; }
wait $encoder

if [ -n "$LOOP" ]; then
  # El último segundo se funde con el de antes del principio, que está en el
  # mismo lugar del compás: imagen y sonido empalman. Dura segundos enteros.
  long=$(python3 "$here/tools/loop-wav.py" "$work/audio.wav")
  graph="[0:v]split[a][b];[a]trim=1:$((long + 1)),setpts=PTS-STARTPTS,fps=30[main];[b]trim=0:1,setpts=PTS-STARTPTS,fps=30[pre];[main][pre]xfade=duration=1:offset=$((long - 1)),format=yuv420p[v];[1:a]anull[s]"
else
  graph="[0:v]format=yuv420p[v];[1:a]anull[s]"
fi
sound="-map [s] -c:a aac -b:a 128k"
[ "$AUDIO" = no ] && { graph=$(printf '%s' "$graph" | sed 's/;\[1:a\].*//'); sound=-an; }
ffmpeg -v error -y -i "$work/raw.mkv" -i "$work/audio.wav" -filter_complex "$graph" -map '[v]' $sound \
  -c:v libx264 -preset slow -crf ${CRF:-24} -tune animation -g 120 -color_primaries bt709 -color_trc bt709 -colorspace bt709 -movflags +faststart "$dir/$name.mp4"
ffmpeg -v error -y -ss "${POSTER:-0}" -i "$dir/$name.mp4" -frames:v 1 -q:v 3 "$dir/$name.jpg"
echo "${dir#$here/}/$name.mp4 $(du -h "$dir/$name.mp4" | cut -f1)"
