#!/bin/zsh
# Endgültige Zeiten: drei Runden, je 120 Aufnahmen aus dev und pruef, dazu der Start.
# Nur starten, wenn sonst nichts rechnet; was nebenher lief, steht in last.txt.
set -u
cd "$(dirname "$0")/.."
D=daten.nosync; V=target.nosync/release/vellum-validate; Z=target.nosync/tempo
rm -rf $Z; mkdir -p $Z
last() { { date "+%T $1"; uptime; ps -Aro %cpu,comm | head -5; } >> $Z/last.txt; }
for r in 1 2 3; do
  for s in dev pruef; do
    last "$r $s"
    $V messen parakeet $D/fleurs/$s.tsv $D/fleurs/$s $Z/$s-parakeet-$r.jsonl 120 >/dev/null
    $V gross $D/cohere-2 $D/fleurs/$s.tsv $D/fleurs/$s $D/ergebnis/$s-parakeet.jsonl $Z/$s-genau-$r.jsonl 120 >/dev/null
  done
  # Start: Programm laden bis zum ersten fertigen Text
  { time $V messen parakeet $D/fleurs/dev.tsv $D/fleurs/dev $Z/eine.jsonl 1 >/dev/null; } 2>> $Z/start-neu.txt
done
last ende
for s in dev pruef; do $V auswerten $D/fleurs/$s.tsv $Z/$s-*.jsonl; done
tail -n +1 $Z/start-*.txt $Z/last.txt
echo FERTIG
