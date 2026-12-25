#!/bin/zsh
# Endgültige Zeiten gegen Vellum 1: drei Runden, je 120 Aufnahmen aus dev und pruef, dazu 100 Korrekturen und der Start.
# Nur starten, wenn sonst nichts rechnet; was nebenher lief, steht in last.txt.
set -u
cd "$(dirname "$0")/.."
D=daten.nosync; V=target.nosync/release/vellum-validate; Z=target.nosync/tempo; M=~/.local/share/vellum/models
DYLIB=../Vellum/native/Vendor/sherpa-onnx/libsherpa-onnx-c-api.dylib
rm -rf $Z; mkdir -p $Z
last() { { date "+%T $1"; uptime; ps -Aro %cpu,comm | head -5; } >> $Z/last.txt; }
head -100 $D/anfragen.txt > $Z/anfragen.txt
for s in dev pruef; do head -120 $D/ergebnis/$s.liste > $Z/$s.liste; done
head -1 $Z/dev.liste > $Z/eine.liste
for r in 1 2 3; do
  for s in dev pruef; do
    last "$r $s"
    $V messen parakeet $D/fleurs/$s.tsv $D/fleurs/$s $Z/$s-parakeet-$r.jsonl 120 >/dev/null
    $V gross $D/cohere-2 $D/fleurs/$s.tsv $D/fleurs/$s $D/ergebnis/$s-parakeet.jsonl $Z/$s-genau-$r.jsonl 120 >/dev/null
    target.nosync/vellum1 $DYLIB $M/vellum-de-local-speech 6 $Z/$s.liste $D/fleurs/$s > $Z/$s-vellum1-$r.jsonl
  done
  last "$r korrektur"
  target.nosync/korrektur1 $M/vellum-de-local-correction 6 < $Z/anfragen.txt > $Z/antworten-$r.txt
  $V gegenprobe $M/vellum-de-local-correction $Z/antworten-$r.txt | tail -3 > $Z/korrektur-$r.txt
  # Start: Programm laden bis zum ersten fertigen Text
  { time $V messen parakeet $D/fleurs/dev.tsv $D/fleurs/dev $Z/eine.jsonl 1 >/dev/null; } 2>> $Z/start-neu.txt
  { time target.nosync/vellum1 $DYLIB $M/vellum-de-local-speech 6 $Z/eine.liste $D/fleurs/dev > /dev/null; } 2>> $Z/start-alt.txt
done
last ende
for s in dev pruef; do $V auswerten $D/fleurs/$s.tsv $Z/$s-*.jsonl; done
tail -n +1 $Z/korrektur-?.txt $Z/start-*.txt $Z/last.txt
echo FERTIG
