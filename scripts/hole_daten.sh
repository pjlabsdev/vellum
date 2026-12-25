#!/bin/bash
# Lädt Modelle und Testsatz mit festem Stand. Fortsetzbar: fertige Dateien (Größe stimmt) werden übersprungen.
set -u
cd "$(dirname "$0")/../daten.nosync" || exit 1
hole() { # repo-url revision zielordner
  local api="$1" rev="$2" ziel="$3"
  local base="https://huggingface.co/${api#models/}/resolve/$rev"
  curl -sfL "https://huggingface.co/api/$api/revision/$rev?blobs=true" -o "$ziel.liste.json" || return 1
  python3 -I -c 'import json,sys
for s in json.load(open(sys.argv[1]))["siblings"]: print(s["size"], s["rfilename"])' "$ziel.liste.json" |
  while read -r size name; do
    local f="$ziel/$name"; mkdir -p "$(dirname "$f")"
    [ "$(stat -f %z "$f" 2>/dev/null)" = "$size" ] && continue
    curl -sfL --retry 5 -C - "$base/$name" -o "$f.teil" </dev/null && [ "$(stat -f %z "$f.teil")" = "$size" ] && mv "$f.teil" "$f" || echo "FEHLER $name"
  done
}
hole models/FluidInference/parakeet-ultra-coreml 95eaa59a39d4394f047a4dc5cce480388a60d1b6 parakeet-ultra
hole models/FluidVoice-Labs/cohere-transcribe-2.0-nano-coreml-8bit 50e66994fb31ee6d32d3945ccde0690ecbdcb14f cohere-nano
(cd cohere-nano && shasum -a 256 -c SHA256SUMS | grep -v ': OK')
hole models/FluidVoice-Labs/cohere-transcribe-2.0-coreml-8bit 59bc2dd5f886afe08c6554777625effbc7124f9e cohere-2
(cd cohere-2 && shasum -a 256 -c SHA256SUMS | grep -v ': OK')
mkdir -p fleurs && cd fleurs
U=https://huggingface.co/datasets/google/fleurs/resolve/main/data/de_de
for f in dev.tsv test.tsv audio/dev.tar.gz audio/test.tar.gz; do
  o=$(basename "$f"); [ -f "$o" ] || { curl -sfL --retry 5 -C - "$U/$f" -o "$o.teil" && mv "$o.teil" "$o"; }
done
echo "72cac13bbddbddf674d8102a9e7b90a3b1db5d777ed92e88eccc5ae69cb8fc9d  dev.tar.gz
e86b42dfcdef749926cd92135045f87c25966c09e50d01c401adb04ee7d8628f  test.tar.gz" | shasum -a 256 -c && for s in dev test; do [ -d $s ] || tar xzf $s.tar.gz; done
echo FERTIG
