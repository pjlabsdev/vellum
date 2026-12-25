#!/bin/zsh
# Packt mac/Vellum.icon, die Vorlage aus Icon Composer mit heller und dunkler Fassung, nach mac/Assets.car und mac/Vellum.icns.
# Nur nötig, wenn sich das Symbol ändert. Braucht Xcode ab 26. macOS wählt daraus selbst die Fassung; ältere Systeme nehmen Vellum.icns.
set -euo pipefail
cd "$(dirname "$0")/.."
T=$(mktemp -d); trap 'rm -rf $T' EXIT
# actool arbeitet in einem anderen Ordner, deshalb volle Pfade.
xcrun actool "$PWD/mac/Vellum.icon" --compile "$T" --app-icon Vellum --platform macosx --minimum-deployment-target 15.0 --output-partial-info-plist "$T/teil.plist" > /dev/null
cp "$T/Assets.car" "$T/Vellum.icns" mac/
