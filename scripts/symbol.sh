#!/bin/zsh
# Zeichnet mac/Vellum.icns neu, aus derselben Zeichnung wie die Oberfläche. Nur nötig, wenn sich das Symbol ändert.
set -euo pipefail
cd "$(dirname "$0")/.."
Z=target.nosync
nice cargo build --release --locked --bin vellum-validate
$Z/release/vellum-validate bilder $Z/bilder
S=$Z/Vellum.iconset; mkdir -p $S
for g in 16 32 128 256 512; do
  sips -z $g $g $Z/bilder/symbol.png --out $S/icon_${g}x${g}.png >/dev/null
  sips -z $((g*2)) $((g*2)) $Z/bilder/symbol.png --out $S/icon_${g}x${g}@2x.png >/dev/null
done
iconutil -c icns $S -o mac/Vellum.icns
