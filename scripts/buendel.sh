#!/bin/zsh
# Baut „Vellum 2.app“ nach target.nosync/. Aufruf: scripts/buendel.sh [Signaturname]
set -euo pipefail
cd "$(dirname "$0")/.."
# Ohne das stünde der Benutzerordner dessen, der baut, im Programm.
export RUSTFLAGS="--remap-path-prefix=$HOME=~"
nice cargo build --release --locked
Z=target.nosync
APP="$Z/Vellum 2.app"
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp $Z/release/vellum "$APP/Contents/MacOS/"
# Die Baunummer steht in der App ganz unten im Fenster. So ist zu sehen, welche Fassung läuft.
BAU=$(date +%Y%m%d.%H%M)
sed -e "s/BAUNUMMER/$BAU/g" -e "s/VERSION/$V/g" mac/Info.plist > "$APP/Contents/Info.plist"
cp mac/Lizenzen.txt LICENSE "$APP/Contents/Resources/"
# Symbol aus derselben Zeichnung wie die Oberfläche.
$Z/release/vellum-validate bilder $Z/bilder
S=$Z/Vellum.iconset; mkdir -p $S
for g in 16 32 128 256 512; do
  sips -z $g $g $Z/bilder/symbol.png --out $S/icon_${g}x${g}.png >/dev/null
  sips -z $((g*2)) $((g*2)) $Z/bilder/symbol.png --out $S/icon_${g}x${g}@2x.png >/dev/null
done
iconutil -c icns $S -o "$APP/Contents/Resources/Vellum.icns"
# Eine feste Signatur, sonst vergisst macOS die Freigaben nach jedem Bau.
ID=${1:-$(security find-identity -v -p codesigning | sed -n 's/.*"\(Apple Development: [^"]*\)".*/\1/p' | head -1)}
codesign --force --options runtime --entitlements mac/Vellum.entitlements -s "${ID:--}" "$APP"
codesign --verify --strict "$APP" && echo "FERTIG $APP $V ($BAU)"
