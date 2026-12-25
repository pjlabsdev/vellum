#!/bin/zsh
# Erzeugt ein selbst ausgestelltes Zertifikat, mit dem GitHub Vellum signiert. macOS merkt sich die Freigaben zu dieser Signatur; ohne feste
# Signatur müsste jeder nach jedem Update das Schreiben in andere Apps neu erlauben. Mit der Prüfung durch Apple hat es nichts zu tun.
#
#   scripts/signatur.sh hinterlegen      einmalig: legt Schlüssel und Kennwort als Geheimnisse im GitHub-Repository ab, sonst nirgends
#   scripts/signatur.sh erzeugen ORDNER  legt p12 und Kennwort in ORDNER, für den Probelauf bei GitHub
#
# Nicht ohne Not wiederholen: Mit einem neuen Schlüssel fragt macOS bei allen einmal neu, und installierte Fassungen nehmen keine Updates
# mehr an, denn sie kennen nur den Fingerabdruck in mac/Signatur.txt. Der neue gehört dann dort hinein.
set -euo pipefail
NAME="PJ Labs Vellum"
REPO=pjlabsdev/vellum
erzeugen() {
  local o=$1
  cat > $o/req.cnf <<C
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $NAME
O = PJ Labs
[ext]
basicConstraints = critical, CA:FALSE
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
C
  /usr/bin/openssl rand -hex 24 | tr -d '\n' > $o/kennwort
  /usr/bin/openssl req -x509 -newkey rsa:3072 -nodes -sha256 -days 7300 -config $o/req.cnf -keyout $o/key.pem -out $o/cert.pem 2>/dev/null
  /usr/bin/openssl pkcs12 -export -name "$NAME" -inkey $o/key.pem -in $o/cert.pem -passout file:$o/kennwort -out $o/signatur.p12
  rm $o/key.pem $o/req.cnf
}
umask 077
case ${1:-} in
  erzeugen) mkdir -p "${2:?Ordner fehlt}"; cd "$2"; erzeugen . ;;
  hinterlegen)
    if gh secret list --repo $REPO | grep -q '^SIGNATUR_P12'; then echo "Es ist schon ein Schlüssel hinterlegt."; exit 1; fi
    T=$(mktemp -d); trap 'rm -rf $T' EXIT
    erzeugen $T
    base64 -i $T/signatur.p12 | gh secret set SIGNATUR_P12 --repo $REPO
    gh secret set SIGNATUR_KENNWORT --repo $REPO < $T/kennwort
    echo "Hinterlegt. Fingerabdruck: $(/usr/bin/openssl x509 -in $T/cert.pem -noout -fingerprint -sha1)" ;;
  *) echo "Aufruf: scripts/signatur.sh hinterlegen | erzeugen ORDNER"; exit 1 ;;
esac
