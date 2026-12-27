//! Wann die Modelle in der Ruhe neu geladen werden sollen. Wird der Platz auf dem Mac knapp, löscht macOS Zwischenspeicher, darunter die für
//! die Neural Engine übersetzten Modelle. Das nächste Diktat müsste sie dann neu übersetzen lassen: Am 27.12.2026 kam das schnelle so erst
//! nach 6 s und das genaue nach 90. Sagen kann einem das macOS nicht, aber der freie Platz macht dabei einen Sprung nach oben.
use std::time::{Duration, Instant};

const GB: u64 = 1_000_000_000;
/// Am 26.12.2026 gab macOS auf einmal 4,2 GB frei, eines der drei Fenster des genauen Modells belegt 1,4.
const SPRUNG: u64 = GB;
/// Beim Übersetzen des genauen Modells fallen vorübergehend einige GB an. Ist es dafür zu eng, räumte macOS gleich wieder auf; auf pjs Mac
/// mit 494 GB geschah das unter 11,8 GB.
const FUER_EINES: u64 = 16 * GB;
const FUER_ALLE: u64 = 20 * GB;
/// Auch ohne Sprung wird so oft nachgesehen, etwa weil der Platz inzwischen wieder belegt ist. Sind die Modelle noch da, dauert das eine Sekunde.
const SPAETESTENS: Duration = Duration::from_secs(6 * 3600);

/// Was geladen werden soll. Jede Stufe schließt die davor ein.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Umfang {
    Schnelles,
    /// Dazu das genaue mit dem kleinsten Fenster.
    Kurzes,
    Alles,
}

pub struct Frische {
    frei: Option<u64>,
    seit: Instant,
}

impl Frische {
    pub fn neu(frei: Option<u64>, jetzt: Instant) -> Self {
        Self { frei, seit: jetzt }
    }

    /// Bekommt immer wieder den freien Platz und sagt, ob jetzt geladen werden soll.
    pub fn pruefen(&mut self, frei: Option<u64>, jetzt: Instant) -> Option<Umfang> {
        let sprung = self.frei.zip(frei).is_some_and(|(v, f)| f >= v + SPRUNG);
        self.frei = frei.or(self.frei);
        if !sprung && jetzt.duration_since(self.seit) < SPAETESTENS {
            return None;
        }
        self.seit = jetzt;
        Some(match frei {
            Some(f) if f >= FUER_ALLE => Umfang::Alles,
            Some(f) if f >= FUER_EINES => Umfang::Kurzes,
            _ => Umfang::Schnelles,
        })
    }
}

/// So viele Bytes sind dort, wo `pfad` liegt, wirklich frei. Was macOS erst löschen müsste, zählt nicht mit.
#[cfg(target_os = "macos")]
pub fn frei(pfad: &std::path::Path) -> Option<u64> {
    use objc2_foundation::{NSFileManager, NSFileSystemFreeSize, NSNumber, NSString};
    objc2::rc::autoreleasepool(|_| {
        let a = NSFileManager::defaultManager().attributesOfFileSystemForPath_error(&NSString::from_str(&pfad.to_string_lossy())).ok()?;
        // SAFETY: eine Konstante von Foundation.
        let wert = a.objectForKey(unsafe { NSFileSystemFreeSize })?;
        Some(wert.downcast::<NSNumber>().ok()?.unsignedLongLongValue())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laedt_neu_wenn_macos_platz_geschaffen_hat() {
        let t = Instant::now();
        let mut f = Frische::neu(Some(12 * GB), t);
        // Voller werden und kleine Schwankungen bedeuten nichts.
        assert_eq!(f.pruefen(Some(118 * GB / 10), t), None);
        assert_eq!(f.pruefen(Some(125 * GB / 10), t), None);
        assert_eq!(f.pruefen(Some(167 * GB / 10), t), Some(Umfang::Kurzes));
        assert_eq!(f.pruefen(Some(167 * GB / 10), t), None);
        assert_eq!(f.pruefen(Some(25 * GB), t), Some(Umfang::Alles));
        assert_eq!(f.pruefen(Some(10 * GB), t), None);
        assert_eq!(f.pruefen(Some(12 * GB), t), Some(Umfang::Schnelles));
    }

    #[test]
    fn sieht_auch_ohne_sprung_ab_und_zu_nach() {
        let t = Instant::now();
        let mut f = Frische::neu(Some(30 * GB), t);
        assert_eq!(f.pruefen(None, t + SPAETESTENS / 2), None);
        assert_eq!(f.pruefen(Some(30 * GB), t + SPAETESTENS), Some(Umfang::Alles));
        assert_eq!(f.pruefen(Some(30 * GB), t + SPAETESTENS + SPAETESTENS / 2), None);
        // Ohne Auskunft nur das kleinste.
        assert_eq!(f.pruefen(None, t + 2 * SPAETESTENS), Some(Umfang::Schnelles));
    }
}
