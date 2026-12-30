#!/bin/sh
# Arma el proyecto de demostración de las capturas en `website/.demo/`:
# samples sintetizados, un beat en una teletrack y un proyecto con una
# máquina VST. Todo con un HOME propio: no toca la configuración de nadie.
set -e
here=$(cd "$(dirname "$0")/.." && pwd)
bin=${TELECOMPOSER:-$here/../target/release/telecomposer}
demo=$here/.demo
rm -rf "$demo/project" "$demo/home"
mkdir -p "$demo/project" "$demo/home"
python3 "$here/tools/demo-samples.py" "$demo/project/samples"

# El beat: cada pista con su sample (se busca por nombre en el navegador) y
# sus trigs (un clic por paso); al final, ⌘S dos veces lo guarda.
steps() { for s in "$@"; do x=$((34 + 22 * (s - 1))); printf 'down:%s,493 up:%s,493 ' "$x" "$x"; done; }
track() { # número de pista (desde 0), nombre del sample, pasos
  n=$1; name=$2; shift 2
  x=$((58 + 88 * n))
  printf 'down:%s,90 up:%s,90 key:l ' "$x" "$x"
  [ "$n" = 0 ] && printf 'key:down key:right '
  printf '%s' "$name" | sed 's/./key:& /g'
  printf 'key:enter '
  steps "$@"
}
script="$(track 0 kick 1 5 9 13)$(track 1 snare 5 13)$(track 2 hat 3 7 11 15 16)$(track 3 clap 13)$(track 4 bassline 1)$(track 5 break)$(track 6 pad 1)down:58,90 up:58,90 key:M-s key:M-s"
(cd "$demo/project" && HOME="$demo/home" "$bin" --lang es --size 1456x900 --machine 1 --mouse "$script" --snapshot "$demo/build.png" demo.teleproj >/dev/null 2>&1)
test -f "$demo/project/demo.teleproj" || { echo "no se pudo armar el proyecto de demostración" >&2; exit 1; }

# Un proyecto con un instrumento VST (el plugin no existe: alcanza para ver
# su miniatura).
cat > "$demo/project/vst.teleproj" <<'TOML'
[composer]
machines = ["teletrack", "vst"]
tempo = 120.0

[vst]
format = "vst3"
uid = "00"
name = "Acid Bass"
path = "/no/AcidBass.vst3"

[[vst.knobs]]
param = 1
name = "cutoff"
a = 0.2
b = 0.9
base = 0.5

[[vst.knobs]]
param = 2
name = "resonance"
a = 0.3
base = 0.5

[[vst.knobs]]
param = 3
name = "env mod"

[[vst.knobs]]
param = 4
name = "decay"

[[vst.knobs]]
param = 5
name = "accent"

[[vst.knobs]]
param = 6
name = "wave"
TOML
echo "listo: $demo/project"
