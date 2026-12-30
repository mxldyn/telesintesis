#!/bin/sh
# Todos los videos del sitio, en los dos idiomas, de a tres a la vez.
# `sh tools/films.sh 01` filma sólo los que empiezan con eso.
set -e
cd "$(dirname "$0")/.."
[ -f .demo/project/demo.teleproj ] || sh tools/demo.sh
{
  echo "hero hero.teleproj"
  echo "01-crear-un-teletrack nuevo.teleproj"
  echo "02-conectar-al-mixer demo.teleproj"
  echo "03-duplicar-una-maquina demo.teleproj"
  echo "04-agregar-un-vsti vst.teleproj"
  echo "05-crear-un-pattern demo.teleproj --machine 1"
} | grep "^${1:-}" | while read -r line; do
  for lang in ${SHOT_LANG:-es en}; do echo "$lang $line"; done
done | xargs -P 3 -L 1 sh -c '
  lang=$1; shift
  case $1 in
    hero) export LOOP=1 CRF=26 ;;
    03*|04*) export AUDIO=no ;;
  esac
  SHOT_LANG=$lang sh tools/film.sh "$@"' film
