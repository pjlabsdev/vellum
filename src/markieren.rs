//! Markiert in einem Webeditor rückwärts mit Umschalt und Pfeil links. Der Editor zieht verschieden schnell nach, bei tausend Zeichen und
//! viel Betrieb auch einmal stockend. Neue Tasten gibt es darum erst, wenn die vorigen angekommen sind: Drückt man zu früh nach, ist am
//! Ende zu viel markiert, und das Diktat bleibt unfertig stehen.
use std::time::{Duration, Instant};

/// So viele Tasten gehen auf einmal hinaus.
const STOSS: usize = 100;

pub trait Tastatur {
    /// Drückt so oft Umschalt und Pfeil links.
    fn druecken(&mut self, mal: usize) -> bool;
    /// Wie viel gerade markiert ist; `None`, wenn das Feld nicht mehr dran ist oder die Auswahl woanders endet.
    fn markiert(&mut self) -> Option<usize>;
    fn warten(&mut self);
}

/// `einfach`: Jedes Zeichen zählt genau einen Druck. Sonst wird nach jedem nachgesehen, denn ein Emoji belegt mehrere Einheiten.
/// `geduld`: So lange darf die Auswahl höchstens stillstehen.
pub fn markieren(t: &mut impl Tastatur, laenge: usize, einfach: bool, geduld: Duration) -> bool {
    let (mut da, mut stoss) = (0, if einfach { STOSS } else { 1 });
    while da < laenge {
        let (vorher, mal) = (da, stoss.min(laenge - da));
        if !t.druecken(mal) {
            return false;
        }
        let mut seit = Instant::now();
        while da < vorher + mal && seit.elapsed() < geduld {
            t.warten();
            match t.markiert() {
                Some(n) if n > da => (da, seit) = (n, Instant::now()),
                Some(_) => {}
                None => return false,
            }
        }
        if da == vorher {
            return false;
        }
        if da < vorher + mal {
            // Ein paar Tasten gingen verloren, oder ein Zeichen zählt anders. Weiter mit Nachsehen nach jeder.
            stoss = 1;
        }
    }
    da == laenge
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Führt Tasten erst nach und nach aus. Alle `stockt` Zeichen steht er eine Weile.
    struct Traege {
        offen: usize,
        da: usize,
        stockt: usize,
        pause: usize,
        breite: usize,
    }

    impl Tastatur for Traege {
        fn druecken(&mut self, mal: usize) -> bool {
            self.offen += mal;
            true
        }
        fn markiert(&mut self) -> Option<usize> {
            if self.pause > 0 {
                self.pause -= 1;
            } else {
                for _ in 0..self.offen.min(7) {
                    (self.offen, self.da) = (self.offen - 1, self.da + self.breite);
                    if self.da.is_multiple_of(self.stockt) {
                        self.pause = 80;
                        break;
                    }
                }
            }
            Some(self.da)
        }
        fn warten(&mut self) {
            std::thread::sleep(Duration::from_micros(20));
        }
    }

    #[test]
    fn trifft_auch_bei_stockendem_editor_genau() {
        let mut t = Traege { offen: 0, da: 0, stockt: 90, pause: 0, breite: 1 };
        assert!(markieren(&mut t, 1156, true, Duration::from_millis(500)));
        assert_eq!((t.da, t.offen), (1156, 0));
    }

    #[test]
    fn sieht_bei_emojis_nach_jeder_taste_nach() {
        let mut t = Traege { offen: 0, da: 0, stockt: 1000, pause: 0, breite: 2 };
        assert!(markieren(&mut t, 12, false, Duration::from_millis(500)));
        assert_eq!((t.da, t.offen), (12, 0));
    }

    #[test]
    fn gibt_auf_wenn_nichts_ankommt() {
        let mut t = Traege { offen: 0, da: 0, stockt: 90, pause: usize::MAX, breite: 1 };
        assert!(!markieren(&mut t, 5, true, Duration::from_millis(5)));
    }
}
