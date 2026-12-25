#!/bin/zsh
# Baut die App zum Weitergeben als .dmg nach target.nosync/. Aufruf: scripts/paket.sh Signaturname
# Der Name ist Pflicht: Ein Zertifikat „Apple Development“ trägt die E-Mail-Adresse des Entwicklers in die App.
set -euo pipefail
cd "$(dirname "$0")/.."
NAME=${1:?Signaturname fehlt, „-“ für keinen}
[[ $NAME == "Apple Development"* ]] && { echo "Dieses Zertifikat enthält eine E-Mail-Adresse und ist nicht zum Weitergeben."; exit 1; }
scripts/buendel.sh "$NAME"
Z=target.nosync; APP="$Z/Vellum 2.app"
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
D=$Z/dmg; DMG="$Z/Vellum-$V.dmg"
rm -rf $D "$DMG" && mkdir $D
ditto "$APP" "$D/Vellum 2.app"
ln -s /Applications $D/Applications
hdiutil create -quiet -volname "Vellum 2" -srcfolder $D -format UDZO "$DMG"
rm -rf $D
if grep -rqaE "/Users/[a-z]|@icloud|@gmail" "$APP"; then echo "Persönliche Angaben in der App"; exit 1; fi
shasum -a 256 "$DMG"
