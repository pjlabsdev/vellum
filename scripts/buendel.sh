#!/bin/zsh
# Baut „Vellum 2.app“ nach target.nosync/. Aufruf: scripts/buendel.sh [Signaturname]
set -euo pipefail
cd "$(dirname "$0")/.."
# Ohne das stünde der Benutzerordner dessen, der baut, im Programm.
export RUSTFLAGS="--remap-path-prefix=$HOME=~"
ZIEL=aarch64-apple-darwin
nice cargo build --release --locked --target $ZIEL --bin vellum
Z=target.nosync
APP="$Z/Vellum 2.app"
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp $Z/$ZIEL/release/vellum "$APP/Contents/MacOS/"
# Die Baunummer steht in der App ganz unten im Fenster. So ist zu sehen, welche Fassung läuft.
BAU=${BAU:-$(date +%Y%m%d.%H%M)}
sed -e "s/BAUNUMMER/$BAU/g" -e "s/VERSION/$V/g" mac/Info.plist > "$APP/Contents/Info.plist"
cp mac/Lizenzen.txt mac/Vellum.icns LICENSE "$APP/Contents/Resources/"
# Eine feste Signatur, sonst vergisst macOS die Freigaben nach jedem Bau.
ID=${1:-$(security find-identity -v -p codesigning | sed -n 's/.*"\(Apple Development: [^"]*\)".*/\1/p' | head -1)}
codesign --force ${SCHLUESSELBUND:+--keychain "$SCHLUESSELBUND"} --options runtime --entitlements mac/Vellum.entitlements -s "${ID:--}" "$APP"
codesign --verify --strict "$APP" && echo "FERTIG $APP $V ($BAU)"
