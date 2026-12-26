//! Bewegt die Schreibmarke in einem Webeditor und markiert dort rückwärts mit Umschalt und Pfeil links. Der Editor zieht verschieden schnell nach, bei tausend Zeichen und
//! viel Betrieb auch einmal stockend. Neue Tasten gibt es darum erst, wenn die vorigen angekommen sind: Drückt man zu früh nach, ist am
//! Ende zu viel markiert, und das Diktat bleibt unfertig stehen.
use std::time::{Duration, Instant};

/// So viele Tasten gehen auf einmal hinaus.
const STOSS: usize = 100;

/// Bewegt sich die Schreibmarke so lange nicht mehr, sind vermutlich alle Tasten angekommen. Chrome zeigt eine neue Stelle je Bildwechsel.
const STILL: Duration = Duration::from_millis(40);

pub trait Tastatur {
    /// Drückt so oft Umschalt und Pfeil links.
    fn druecken(&mut self, mal: usize) -> bool;
    /// Wie viel gerade markiert ist; `None`, wenn das Feld nicht mehr dran ist oder die Auswahl woanders endet.
    fn markiert(&mut self) -> Option<usize>;
    fn warten(&mut self);
}

/// Markiert `text` vom Ende her. Wo nicht jedes Zeichen genau einen Druck zählt, wird nach jedem nachgesehen: Ein Emoji belegt mehrere Einheiten.
/// `geduld`: So lange darf die Auswahl höchstens stillstehen.
pub fn markieren(t: &mut impl Tastatur, text: &[u16], geduld: Duration) -> bool {
    let (laenge, mut da, mut stoss) = (text.len(), 0, STOSS);
    while da < laenge {
        let (vorher, mal) = (da, text[..laenge - da].iter().rev().take(stoss).take_while(|u| einfach(&[**u])).count().max(1));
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

/// Zählt jedes dieser Zeichen genau einen Druck auf eine Pfeiltaste? Ein Emoji belegt mehrere Einheiten, ein Umbruch meldet sich je nach
/// Editor anders.
pub fn einfach(text: &[u16]) -> bool {
    text.iter().all(|u| matches!(*u, 0x20..0x7F | 0xA1..0x300 | 0x2010..0x2028 | 0x20AC))
}

pub trait Marke {
    /// Drückt so oft Pfeil links oder rechts, `wort`: mit der Wahltaste, also von Wort zu Wort.
    fn ruecken(&mut self, links: bool, wort: bool, mal: usize) -> bool;
    /// Wo die Schreibmarke steht; `None`, wenn das Feld nicht mehr dran ist.
    fn stelle(&mut self) -> Option<usize>;
    fn warten(&mut self);
}

/// Wo die Schreibmarke auf dem Weg von `von` nach `nach` nach jedem Sprung steht. Chrome springt nach links vor ein Wort und nach rechts dahinter,
/// ein Satzzeichen zählt als eigenes.
fn spruenge(text: &[u16], von: usize, nach: usize) -> Vec<usize> {
    let wort = |i: usize| char::from_u32(text[i].into()).is_some_and(char::is_alphanumeric);
    // „0,190“ und „geht's“ sind je ein Wort.
    let innen = |i: usize| wort(i) || i > 0 && i + 1 < text.len() && matches!(text[i], 0x27 | 0x2C | 0x2E | 0x3A | 0x5F | 0x2019) && wort(i - 1) && wort(i + 1);
    let (mut i, mut stellen) = (von, Vec::new());
    loop {
        if nach < von {
            while i > nach && text[i - 1] == 0x20 { i -= 1 }
            if i > nach && !innen(i - 1) { i -= 1 } else { while i > nach && innen(i - 1) { i -= 1 } }
            if i <= nach { return stellen }
        } else {
            while i < nach && text[i] == 0x20 { i += 1 }
            if i < nach && !innen(i) { i += 1 } else { while i < nach && innen(i) { i += 1 } }
            if i >= nach { return stellen }
        }
        stellen.push(i);
    }
}

/// Bringt die Schreibmarke nach `nach`: Wort für Wort bis kurz davor, dann Zeichen für Zeichen. Der letzte Schritt ist immer ein einzelner.
/// Steht sie danach genau richtig, sind alle Tasten davor angekommen. Zählt der Editor Wörter anders, geht der Rest in einzelnen Schritten.
/// `geduld`: So lange darf sie anfangs stillstehen.
pub fn gehen(m: &mut impl Marke, text: &[u16], nach: usize, geduld: Duration) -> bool {
    let Some(mut da) = m.stelle() else { return false };
    if nach > text.len() || da > text.len() || !einfach(&text[da.min(nach)..da.max(nach)]) {
        return false;
    }
    for runde in 0..4 {
        if da == nach {
            return true;
        }
        let s = if runde == 0 { spruenge(text, da, nach) } else { Vec::new() };
        let links = nach < da;
        let rest = s.last().unwrap_or(&da).abs_diff(nach);
        if !s.is_empty() && !m.ruecken(links, true, s.len()) || !m.ruecken(links, false, rest) {
            return false;
        }
        let (mut seit, mut still) = (Instant::now(), geduld);
        // Beim Nachbessern könnte sie an der richtigen Stelle nur vorbeikommen.
        while seit.elapsed() < if da != nach { still } else if runde > 0 { STILL } else { Duration::ZERO } {
            m.warten();
            match m.stelle() {
                Some(n) if n != da => (da, seit, still) = (n, Instant::now(), STILL),
                Some(_) => {}
                None => return false,
            }
        }
    }
    da == nach
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Führt Tasten nach und nach aus und springt wie Chrome. `eigen`: Dieser Editor übergeht Satzzeichen.
    struct Springer {
        text: Vec<u16>,
        da: usize,
        offen: std::collections::VecDeque<(bool, bool)>,
        gedrueckt: usize,
        eigen: bool,
    }

    impl Springer {
        fn neu(text: &str, eigen: bool) -> Self {
            let text: Vec<u16> = text.encode_utf16().collect();
            Self { da: text.len(), text, offen: Default::default(), gedrueckt: 0, eigen }
        }

        fn eine(&mut self) {
            let Some((links, wort)) = self.offen.pop_front() else { return };
            let ist = |c: u16| char::from_u32(c.into()).unwrap().is_alphanumeric();
            let leer = |c: u16| c == 0x20 || self.eigen && !ist(c);
            let (mut i, n) = (self.da, self.text.len());
            if !wort {
                i = if links { i.saturating_sub(1) } else { (i + 1).min(n) };
            } else if links {
                while i > 0 && leer(self.text[i - 1]) { i -= 1 }
                if i > 0 && !ist(self.text[i - 1]) { i -= 1 } else { while i > 0 && ist(self.text[i - 1]) { i -= 1 } }
            } else {
                while i < n && leer(self.text[i]) { i += 1 }
                if i < n && !ist(self.text[i]) { i += 1 } else { while i < n && ist(self.text[i]) { i += 1 } }
            }
            self.da = i;
        }
    }

    impl Marke for Springer {
        fn ruecken(&mut self, links: bool, wort: bool, mal: usize) -> bool {
            self.gedrueckt += mal;
            self.offen.extend(std::iter::repeat_n((links, wort), mal));
            true
        }
        fn stelle(&mut self) -> Option<usize> {
            (0..3).for_each(|_| self.eine());
            Some(self.da)
        }
        fn warten(&mut self) {}
    }

    #[test]
    fn geht_wortweise_hin_und_zurueck() {
        let text = "Heute, ja: die Größe war 12 und 7 Meter. ".repeat(20);
        for eigen in [false, true] {
            let mut s = Springer::neu(&text, eigen);
            let (t, ende) = (s.text.clone(), s.da);
            for ziel in [ende - 1, 7, 0, 11, 300, ende] {
                assert!(gehen(&mut s, &t, ziel, Duration::from_millis(2)));
                // Am Rand des Felds kann noch ein Druck unterwegs sein, der dort nichts mehr bewegt.
                while !s.offen.is_empty() { s.eine() }
                assert_eq!(s.da, ziel);
            }
            assert!(eigen || s.gedrueckt < 700, "{}", s.gedrueckt);
        }
        // Über ein Emoji hinweg ist nicht klar, wie oft zu drücken ist.
        let mut s = Springer::neu("eins 👋 zwei", false);
        let t = s.text.clone();
        assert!(!gehen(&mut s, &t, 0, Duration::from_millis(2)) && s.gedrueckt == 0);
    }

    #[test]
    fn kennt_die_wortgrenzen_von_chrome() {
        let t: Vec<u16> = "Es sind 0,190 m, geht's?".encode_utf16().collect();
        assert_eq!(spruenge(&t, t.len(), 0), [23, 17, 15, 14, 8, 3]);
        assert_eq!(spruenge(&t, 0, t.len()), [2, 7, 13, 15, 16, 23]);
    }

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
