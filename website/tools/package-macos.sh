#!/bin/sh
# Arma la imagen de disco de macOS: compila telecomposer, lo mete en
# `telesintesis.app` y deja `downloads/telesintesis-<versión>-macos-<arq>.dmg`
# con un acceso a Aplicaciones para arrastrarla.
#
# La aplicación no queda firmada con una cuenta de Apple ni notarizada: se
# firma «ad hoc» (lo mínimo para que corra en Apple Silicon) y macOS pide
# confirmación la primera vez. Con `CODESIGN_ID="Developer ID Application: …"`
# se firma con esa identidad.
set -e
here=$(cd "$(dirname "$0")/.." && pwd)
repo=$(cd "$here/.." && pwd)
version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$repo/apps/telecomposer/Cargo.toml" | head -1)
[ -n "$version" ] || version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$repo/Cargo.toml" | head -1)
[ -n "$version" ] || version=0.1.0
arch=$(uname -m)
out=$here/downloads
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

(cd "$repo" && cargo build --release -p telecomposer)

app=$work/dmg/telesintesis.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$repo/target/release/telecomposer" "$app/Contents/MacOS/telesintesis"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>telesintesis</string>
  <key>CFBundleDisplayName</key><string>telesintesis</string>
  <key>CFBundleIdentifier</key><string>org.telesintesis.telecomposer</string>
  <key>CFBundleExecutable</key><string>telesintesis</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>telesintesis usa las entradas de la interfaz de audio para grabar y para pasar instrumentos externos por el mixer.</string>
</dict>
</plist>
PLIST
codesign --force --sign "${CODESIGN_ID:--}" "$app" >/dev/null 2>&1 || echo "aviso: no se pudo firmar la aplicación" >&2

ln -s /Applications "$work/dmg/Aplicaciones"
mkdir -p "$out"
dmg=$out/telesintesis-$version-macos-$arch.dmg
rm -f "$dmg"
hdiutil create -volname "telesintesis $version" -srcfolder "$work/dmg" -ov -format UDZO "$dmg" >/dev/null
echo "$dmg"
