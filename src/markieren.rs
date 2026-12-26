//! Markiert in einem Webeditor rückwärts mit Umschalt und Pfeil links, wo es geht mit der Wahltaste Wort für Wort. In Chrome sind so 1270
//! Zeichen nach 0,1 statt 0,6 s markiert, denn jeder Druck kostet gleich viel. Neu geschrieben ist dasselbe Stück in 35 ms. Der Editor zieht verschieden schnell nach, bei tausend Zeichen und
//! viel Betrieb auch einmal stockend. Neue Tasten gibt es darum erst, wenn die vorigen angekommen sind: Drückt man zu früh nach, ist am
//! Ende zu viel markiert, und das Diktat bleibt unfertig stehen.
use std::time::{Duration, Instant};

/// So viele Tasten gehen auf einmal hinaus.
const STOSS: usize = 100;
/// Wächst die Auswahl so lange nicht mehr, obwohl sie woanders steht als erwartet, ist wohl alles angekommen.
const STILL: Duration = Duration::from_millis(60);

pub trait Tastatur {
    /// Drückt so oft Umschalt und Pfeil links.
    fn druecken(&mut self, mal: usize) -> bool;
    /// Dasselbe mit der Wahltaste, also Wort für Wort.
    fn springen(&mut self, mal: usize) -> bool;
    /// Umschalt und Pfeil rechts: Die Auswahl wird vorn wieder kürzer.
    fn zurueck(&mut self, mal: usize) -> bool;
    /// Wie viel gerade markiert ist; `None`, wenn das Feld nicht mehr dran ist oder die Auswahl woanders endet.
    fn markiert(&mut self) -> Option<usize>;
    fn warten(&mut self);
}

/// Zählt dieses Zeichen genau einen Druck? Ein Emoji belegt mehrere Einheiten.
fn einfach(u: u16) -> bool {
    matches!(u, 0x20..0x7F | 0xA1..0x300 | 0x2010..0x2028 | 0x20AC)
}

/// Wie viel nach jedem Sprung markiert ist, wenn schon die letzten `da` Zeichen markiert sind. Chrome springt vor das nächste Wort, eine
/// Folge von Satzzeichen zählt als eines. Mit Chrome selbst verglichen am 26.12.2026, je Sprung, in Textfeld und Editor. Bis zum Anfang von `text` geht es nie.
fn spruenge(text: &[u16], da: usize) -> Vec<usize> {
    let zeichen = |i: usize| char::from_u32(text[i].into()).unwrap_or(' ');
    let beiderseits = |i: usize, art: fn(char) -> bool| i > 0 && i + 1 < text.len() && art(zeichen(i - 1)) && art(zeichen(i + 1));
    // „0,190“ und „geht's“ sind je ein Wort, „12:30“ und „pjlabs.dev“ nicht.
    let innen = |i: usize| match zeichen(i) {
        '_' => true,
        '\'' | '’' => beiderseits(i, char::is_numeric) || beiderseits(i, char::is_alphabetic),
        '.' | ',' | ';' => beiderseits(i, char::is_numeric),
        c => c.is_alphanumeric(),
    };
    let (mut i, mut aus) = (text.len() - da, Vec::new());
    while aus.len() < STOSS {
        while i > 0 && text[i - 1] == 0x20 {
            i -= 1;
        }
        let wort = i > 0 && innen(i - 1);
        while i > 0 && text[i - 1] != 0x20 && innen(i - 1) == wort {
            i -= 1;
        }
        if i == 0 || !text[i..text.len() - da].iter().all(|u| einfach(*u)) {
            break;
        }
        aus.push(text.len() - i);
    }
    // Dahinter kommt noch ein einzelner Schritt über ein Leerzeichen. Dort hält kein Sprung: Steht die Auswahl genau so, sind alle Tasten
    // angekommen, und keine läuft nur gerade vorbei.
    while aus.last().is_some_and(|&n| text[text.len() - n - 1] != 0x20) {
        aus.pop();
    }
    aus
}

/// Markiert `text` von hinten. Zählt darin nicht jedes Zeichen genau einen Druck, wird nach jedem nachgesehen.
/// `geduld`: So lange darf die Auswahl höchstens stillstehen.
pub fn markieren(t: &mut impl Tastatur, text: &[u16], geduld: Duration) -> bool {
    let (laenge, mut da, mut stoss, mut springt) = (text.len(), 0, STOSS, true);
    while da < laenge {
        let s = if springt { spruenge(text, da) } else { Vec::new() };
        // Ein oder zwei Wörter lohnen das zusätzliche Nachsehen nicht.
        if let Some(soll) = s.last().filter(|_| s.len() > 2).map(|n| n + 1) {
            if !t.springen(s.len()) || !t.druecken(1) {
                return false;
            }
            let (mut seit, mut still) = (Instant::now(), geduld);
            while da != soll && seit.elapsed() < still {
                t.warten();
                match t.markiert() {
                    Some(n) if n != da => (da, seit, still) = (n, Instant::now(), STILL),
                    Some(_) => {}
                    None => return false,
                }
            }
            // Dieser Editor trennt Wörter anders. Dann geht es ohne Sprünge weiter.
            springt = da == soll;
            if da > laenge && !t.zurueck(da - laenge) {
                return false;
            }
            while da > laenge {
                t.warten();
                match t.markiert() {
                    Some(n) if n != da => (da, seit) = (n, Instant::now()),
                    Some(_) if seit.elapsed() < geduld => {}
                    _ => return false,
                }
            }
            continue;
        }
        let am_stueck = text[..laenge - da].iter().rev().take_while(|u| einfach(**u)).count();
        let (vorher, mal) = (da, stoss.min(am_stueck).max(1));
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
    if springt {
        return da == laenge;
    }
    // Vielleicht war doch noch ein Sprung unterwegs.
    let seit = Instant::now();
    while da == laenge && seit.elapsed() < STILL {
        t.warten();
        da = t.markiert().unwrap_or(0);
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
        fn springen(&mut self, _: usize) -> bool {
            true
        }
        fn zurueck(&mut self, _: usize) -> bool {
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

    /// Führt drei Tasten je Nachsehen aus und springt wie Chrome. `eigen`: Dieser Editor übergeht Satzzeichen.
    struct Springer {
        text: Vec<u16>,
        ab: usize,
        offen: std::collections::VecDeque<char>,
        gedrueckt: usize,
        eigen: bool,
    }

    impl Springer {
        fn legen(&mut self, taste: char, mal: usize) -> bool {
            self.gedrueckt += mal;
            self.offen.extend(std::iter::repeat_n(taste, mal));
            true
        }

        fn eine(&mut self) {
            let wort = |i: usize| char::from_u32(self.text[i].into()).unwrap().is_alphanumeric();
            let mut i = self.ab;
            match self.offen.pop_front() {
                Some('w') => {
                    while i > 0 && (self.text[i - 1] == 0x20 || self.eigen && !wort(i - 1)) { i -= 1 }
                    if i > 0 && !wort(i - 1) { i -= 1 } else { while i > 0 && wort(i - 1) { i -= 1 } }
                }
                Some('l') => i = i.saturating_sub(1),
                Some(_) => i += 1,
                None => {}
            }
            self.ab = i;
        }
    }

    impl Tastatur for Springer {
        fn druecken(&mut self, mal: usize) -> bool {
            self.legen('l', mal)
        }
        fn springen(&mut self, mal: usize) -> bool {
            self.legen('w', mal)
        }
        fn zurueck(&mut self, mal: usize) -> bool {
            self.legen('r', mal)
        }
        fn markiert(&mut self) -> Option<usize> {
            (0..3).for_each(|_| self.eine());
            Some(self.text.len() - self.ab)
        }
        fn warten(&mut self) {}
    }

    #[test]
    fn springt_wort_fuer_wort_und_trifft_genau() {
        let text: Vec<u16> = "Heute, ja: die Größe war 12 und 7 Meter. ".repeat(20).encode_utf16().collect();
        for eigen in [false, true] {
            for ab in [0, 1, 7, 300, 640, 790, 815] {
                let mut t = Springer { text: text.clone(), ab: text.len(), offen: Default::default(), gedrueckt: 0, eigen };
                assert!(markieren(&mut t, &text[ab..], Duration::from_millis(500)));
                assert_eq!((t.ab, t.offen.len()), (ab, 0));
                assert!(eigen || t.gedrueckt < 260, "{ab}: {}", t.gedrueckt);
            }
        }
    }

    #[test]
    fn kennt_die_wortgrenzen_von_chrome() {
        let t: Vec<u16> = "Es sind 0,190 m, geht's?".encode_utf16().collect();
        assert_eq!(spruenge(&t, 0), [1, 7, 9, 10, 16, 21]);
        let t: Vec<u16> = "x um 12:30 bei pjlabs.dev, ja?? ".encode_utf16().collect();
        assert_eq!(spruenge(&t, 0), [3, 5, 7, 10, 11, 17, 21, 24, 25, 27, 30]);
        assert_eq!(spruenge(&"a 👋 b c".encode_utf16().collect::<Vec<_>>(), 0), [1, 3]);
    }

    #[test]
    fn trifft_auch_bei_stockendem_editor_genau() {
        let mut t = Traege { offen: 0, da: 0, stockt: 90, pause: 0, breite: 1 };
        assert!(markieren(&mut t, &[97; 1156], Duration::from_millis(500)));
        assert_eq!((t.da, t.offen), (1156, 0));
    }

    #[test]
    fn sieht_bei_emojis_nach_jeder_taste_nach() {
        let mut t = Traege { offen: 0, da: 0, stockt: 1000, pause: 0, breite: 2 };
        assert!(markieren(&mut t, &[0xD83D; 12], Duration::from_millis(500)));
        assert_eq!((t.da, t.offen), (12, 0));
    }

    #[test]
    fn gibt_auf_wenn_nichts_ankommt() {
        let mut t = Traege { offen: 0, da: 0, stockt: 90, pause: usize::MAX, breite: 1 };
        assert!(!markieren(&mut t, &[97; 5], Duration::from_millis(5)));
    }
}
