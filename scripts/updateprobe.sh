#!/bin/zsh
# Spielt Updates echt durch: eine Testkopie von Vellum mit eigener Kennung, eigenem Schlüssel und eigenem HOME holt sich ihre Fassungen von
# einem Server auf diesem Mac. Vellum selbst, seine Daten und der Schlüsselbund bleiben unberührt. Aufruf: scripts/updateprobe.sh [ORDNER]
set -euo pipefail
cd "$(dirname "$0")/.."
T=${1:-/tmp/vellum-updateprobe}; PORT=8765
APP="/Applications/Vellum Updateprobe.app"; KENNUNG=de.pjlabs.vellum2.updateprobe
[[ -e "$APP" ]] && { echo "$APP gibt es schon"; exit 1; }
mkdir -p $T/q $T/www $T/home "$T/home/Library/Application Support/Vellum 2"
rsync -a --delete --exclude .git --exclude 'target*' --exclude 'daten.nosync' ./ $T/q/
schluessel() {
  rm -rf $T/$1; scripts/signatur.sh erzeugen $T/$1
  security create-keychain -p probe $T/$1/bund.keychain-db
  security unlock-keychain -p probe $T/$1/bund.keychain-db
  security import $T/$1/signatur.p12 -k $T/$1/bund.keychain-db -P "$(cat $T/$1/kennwort)" -T /usr/bin/codesign > /dev/null
  security set-key-partition-list -S apple-tool:,apple: -s -k probe $T/$1/bund.keychain-db > /dev/null
}
schluessel echt; schluessel falsch
H=$(/usr/bin/openssl x509 -in $T/echt/cert.pem -noout -fingerprint -sha1 | sed 's/.*=//; s/://g')
ende() {
  pkill -f "^$APP/Contents/MacOS/" || true
  [[ -n ${SERVER:-} ]] && kill $SERVER 2>/dev/null
  rm -rf "$APP" /Applications/.Vellum-Update
  for s in echt falsch; do security delete-keychain $T/$s/bund.keychain-db 2>/dev/null || true; done
}
trap ende EXIT
(
  cd $T/q
  sed -i '' "s/de\.pjlabs\.vellum2\"/$KENNUNG\"/" src/ui/app.rs
  sed -i '' "s/fn fenster_zeigen(&'static self, seite: Seite) {/&  if seite != Seite::Leistung { return; }/" src/ui/app.rs
  printf 'identifier "%s" and certificate leaf = H"%s"' $KENNUNG $H > mac/Signatur.txt
  sed -i '' "s#https://api.github.com/repos/pjlabsdev/vellum/releases/latest#http://127.0.0.1:$PORT/latest#" src/mac/tausch.rs
  sed -i '' "s#https://github.com/{repo}/releases/download/{}/{PAKET}\", r.tag_name#http://127.0.0.1:$PORT/{}/{PAKET}?{repo}\", r.tag_name#" src/update.rs
  sed -i '' -e 's/^const ANFANG: f64 = .*/const ANFANG: f64 = 3.0;/' src/ui/app/update.rs
  # Vellum lädt und startet nur nach einem Klick. Hier klickt die Probe, und das Fenster „Updates“ bleibt zu.
  sed -i '' -e 's#// Updateprobe: Klick auf „Jetzt aktualisieren“.#self.update_einsetzen();#' -e 's#// Updateprobe: Klick auf „Jetzt neu starten“.#h.update_einsetzen();#' -e "s/fn updates_zeigen(&'static self, leise: bool) {/&  if !leise || leise { return; }/" src/ui/app/update.rs
  [[ $(grep -c '^ *\(self\|h\).update_einsetzen();$' src/ui/app/update.rs) == 2 ]] || { echo "Die Stellen für die Klicks fehlen"; exit 1; }
  sed -i '' -e "s#de.pjlabs.vellum2<#$KENNUNG<#" -e 's#^</dict>#<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict></dict>#' mac/Info.plist
)
# bauen VERSION SCHLUESSEL ZIEL [kaputt]
bauen() {
  sed -i '' "s/^version = \".*\"/version = \"$1\"/" $T/q/Cargo.toml
  (cd $T/q; CARGO_TARGET_DIR=$T/z nice cargo build --offline --bin vellum 2>&1 | grep -E "^error|Finished")
  rm -rf "$3"; mkdir -p "$3/Contents/MacOS"
  sed -e "s/BAUNUMMER/1/" -e "s/VERSION/$1/" $T/q/mac/Info.plist > "$3/Contents/Info.plist"
  cp $T/z/debug/vellum "$3/Contents/MacOS/vellum"
  [[ -n ${4:-} ]] && { echo 'int main(void){return 1;}' > $T/k.c; cc -o "$3/Contents/MacOS/vellum" $T/k.c; }
  codesign --force --options runtime --keychain $T/$2/bund.keychain-db -s "PJ Labs Vellum" "$3"
}
# anbieten VERSION SCHLUESSEL [kaputt|summe]
anbieten() {
  local w=$T/www/v$1; mkdir -p $w; rm -rf $T/abbild; mkdir $T/abbild
  bauen $1 $2 "$T/abbild/Vellum 2.app" ${${3:-}:#summe}
  rm -f $w/Vellum.dmg; hdiutil create -quiet -volname Probe -srcfolder $T/abbild -format UDZO $w/Vellum.dmg
  local s=$(shasum -a 256 $w/Vellum.dmg | cut -d' ' -f1); [[ ${3:-} == summe ]] && s=${s//[0-4]/7}
  echo "{\"tag_name\":\"v$1\",\"assets\":[{\"name\":\"Vellum.dmg\",\"state\":\"uploaded\",\"size\":$(stat -f %z $w/Vellum.dmg),\"digest\":\"sha256:$s\"}]}" > $T/www/latest
}
version() { plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist"; }
laeuft() { pgrep -f "^$APP/Contents/MacOS/" > /dev/null && echo läuft || echo "läuft nicht"; }
starten() {
  pkill -f "^$APP/Contents/MacOS/" || true; sleep 1; : > $T/meldungen
  echo '{"dock":false}' > "$T/home/Library/Application Support/Vellum 2/einstellungen.json"
  open -g --env HOME=$T/home --stderr $T/meldungen "$APP"
}
# erwarten NAME VERSION SEKUNDEN
FEHLER=0
erwarten() {
  sleep $3; local v=$(version) l=$(laeuft) r=$(ls -d /Applications/.Vellum-Update 2>/dev/null || true)
  if [[ $v == $2 && $l == läuft && -z $r ]]; then echo "GUT     $1: $v $l"; else echo "FALSCH  $1: $v statt $2, $l, Rest: ${r:-keiner}"; FEHLER=1; fi
  sed 's/^/        /' $T/meldungen
}
bauen 9.0.0 echt "$APP"
python3 -m http.server $PORT --bind 127.0.0.1 --directory $T/www > $T/server.log 2>&1 & SERVER=$!
starten; erwarten "kein Release (404)" 9.0.0 8
anbieten 9.0.1 falsch; starten; erwarten "fremde Signatur" 9.0.0 12
anbieten 9.0.1 echt summe; starten; erwarten "falsche Prüfsumme" 9.0.0 10
anbieten 9.0.1 echt kaputt; starten; erwarten "neue App startet nicht" 9.0.0 40
grep -o '"update_ohne": "[^"]*"' "$T/home/Library/Application Support/Vellum 2/einstellungen.json" || { echo "FALSCH  gescheiterte Version nicht gemerkt"; FEHLER=1; }
anbieten 9.0.1 echt; starten; erwarten "echtes Update" 9.0.1 20
echo "Regel: $(codesign -d -r- "$APP" 2>&1 | grep designated)"
exit $FEHLER
