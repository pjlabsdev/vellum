//! Live-Text in einem Dokument, das eine App stückweise lesen und ändern lässt, etwa Word. Gelesen und geschrieben wird nur der eigene
//! Abschnitt, über seine Stelle im Dokument statt mit Tasten. Vor jeder Änderung muss dort noch genau der eigene Text stehen.
use crate::live::{Stand, Zielfeld};
use std::time::{Duration, Instant};

/// Word beantwortet eine Frage je Bildwechsel, also alle 17 ms. So lange nach dem Lesen wird deshalb nicht noch einmal gefragt.
const EBEN: Duration = Duration::from_millis(100);

/// Stellen zählen in UTF-16-Einheiten ab dem Anfang des Dokuments. Ein Absatz endet mit `\r`.
pub trait Dokument {
    /// Liegt es noch vorn, im selben Fenster wie zu Beginn?
    fn vorn(&self) -> bool;
    /// Anfang und Ende der Auswahl. `None` auch dann, wenn sie nicht im Haupttext liegt.
    fn auswahl(&self) -> Option<(usize, usize)>;
    fn text(&self, ab: usize, bis: usize) -> Option<String>;
    /// Setzt danach den Cursor auf `cursor`. Ob es gelang, zeigt erst das Zurücklesen.
    fn ersetzen(&self, ab: usize, bis: usize, text: &str, cursor: usize) -> Result<(), String>;
}

/// Was dieses Diktat ins Dokument geschrieben hat. Der echte Cursor steht immer dahinter; die Auswahl zum Ersetzen ist nur gedacht.
pub struct Abschnitt<D> {
    dok: D,
    anfang: usize,
    stand: Stand,
    gelesen: Option<Instant>,
    /// Seit dem Lesen wurde nur die gedachte Auswahl geändert.
    nur_gewaehlt: bool,
}

impl<D: Dokument> Abschnitt<D> {
    /// `None`, wenn etwas markiert ist: Beim Abbrechen käme es ohne seine Formatierung zurück.
    pub fn neu(dok: D) -> Option<Self> {
        let (ab, bis) = dok.auswahl()?;
        (ab == bis).then(|| Self { dok, anfang: ab, stand: Stand { text: Vec::new(), ab: 0, laenge: 0 }, gelesen: None, nur_gewaehlt: false })
    }

    fn eben_gelesen(&self) -> bool {
        self.gelesen.is_some_and(|t| t.elapsed() < EBEN)
    }

    fn lies(&self, ab: usize, laenge: usize) -> Option<Vec<u16>> {
        if laenge == 0 {
            return Some(Vec::new());
        }
        let ab = self.anfang + ab;
        Some(self.dok.text(ab, ab + laenge)?.replace('\r', "\n").encode_utf16().collect())
    }
}

impl<D: Dokument> Zielfeld for Abschnitt<D> {
    fn lesen(&mut self) -> Option<Stand> {
        if !self.dok.vorn() {
            return None;
        }
        if std::mem::take(&mut self.nur_gewaehlt) && self.eben_gelesen() {
            return Some(self.stand.clone());
        }
        let uhr = Instant::now();
        let (ab, bis) = self.dok.auswahl()?;
        let laenge = self.stand.text.len();
        let text = self.lies(0, laenge)?;
        let ende = self.anfang + laenge;
        self.gelesen = Some(uhr);
        if (ab, bis) == (ende, ende) {
            return Some(Stand { text, ..self.stand });
        }
        // Jemand hat den Cursor bewegt oder weitergeschrieben.
        Some(Stand { text, ab: ab.checked_sub(self.anfang)?, laenge: bis - ab })
    }

    fn waehlen(&mut self, ab: usize, laenge: usize) -> bool {
        let geht = ab + laenge <= self.stand.text.len();
        if geht {
            (self.stand.ab, self.stand.laenge) = (ab, laenge);
            self.nur_gewaehlt = true;
        }
        geht
    }

    /// Der Stand enthält nur den eigenen Abschnitt, deshalb wird das Dokument gefragt.
    fn davor(&mut self, _: &Stand) -> Option<char> {
        self.dok.text(self.anfang.checked_sub(1)?, self.anfang)?.chars().last()
    }

    fn mitten(&self) -> bool {
        true
    }

    fn schreiben(&mut self, text: &str, soll: &Stand) -> Result<(), String> {
        let Stand { ab, laenge, .. } = self.stand;
        if !self.eben_gelesen() && self.lies(ab, laenge).as_deref() != Some(&self.stand.text[ab..ab + laenge]) {
            return Err("Dort steht nicht mehr der eigene Text".into());
        }
        let von = self.anfang + ab;
        (self.gelesen, self.nur_gewaehlt, self.stand) = (None, false, soll.clone());
        self.dok.ersetzen(von, von + laenge, &text.replace('\n', "\r"), self.anfang + soll.text.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{Ende, Sitzung};
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Papier {
        text: Vec<u16>,
        auswahl: (usize, usize),
        vorn: bool,
        ersetzt: Vec<(usize, usize, String)>,
    }

    impl Dokument for Rc<RefCell<Papier>> {
        fn vorn(&self) -> bool {
            self.borrow().vorn
        }
        fn auswahl(&self) -> Option<(usize, usize)> {
            Some(self.borrow().auswahl)
        }
        fn text(&self, ab: usize, bis: usize) -> Option<String> {
            String::from_utf16(self.borrow().text.get(ab..bis)?).ok()
        }
        fn ersetzen(&self, ab: usize, bis: usize, text: &str, cursor: usize) -> Result<(), String> {
            let mut p = self.borrow_mut();
            p.text.splice(ab..bis, text.encode_utf16());
            p.ersetzt.push((ab, bis, text.into()));
            p.auswahl = (cursor, cursor);
            Ok(())
        }
    }

    fn papier(vor: &str, nach: &str) -> Rc<RefCell<Papier>> {
        let ort = vor.encode_utf16().count();
        Rc::new(RefCell::new(Papier { text: format!("{vor}{nach}").encode_utf16().collect(), auswahl: (ort, ort), vorn: true, ersetzt: Vec::new() }))
    }

    fn inhalt(p: &Rc<RefCell<Papier>>) -> String {
        String::from_utf16(&p.borrow().text).unwrap()
    }

    #[test]
    fn aendert_nur_den_eigenen_abschnitt() {
        let p = papier("Davor 👋 ", " danach\r");
        let mut s = Sitzung::beginnen(Abschnitt::neu(p.clone()).unwrap()).unwrap();
        s.setzen("die Größe von zwölf Übungen").unwrap();
        s.setzen("die Größe von zwei Übungen\nund mehr").unwrap();
        assert_eq!(inhalt(&p), "Davor 👋 die Größe von zwei Übungen\rund mehr danach\r");
        s.setzen("die Größe von drei Übungen\nund mehr").unwrap();
        assert_eq!(p.borrow().ersetzt.last().unwrap(), &(23, 27, "drei".into()));
        assert_eq!(p.borrow().auswahl, (44, 44));
        s.zuruecknehmen().unwrap();
        assert_eq!(inhalt(&p), "Davor 👋  danach\r");
    }

    #[test]
    fn fremdes_beendet_ohne_zu_loeschen() {
        type Eingriff = fn(&mut Papier);
        let faelle: [(Eingriff, Ende); 4] = [
            // Weitergeschrieben, davor etwas eingefügt, woanders hingeklickt, Fenster gewechselt.
            (|p| { p.text.splice(9..9, [120]); p.auswahl = (10, 10) }, Ende::CursorFremd),
            (|p| { p.text.splice(0..0, [120]); p.auswahl = (10, 10) }, Ende::TextFremd),
            (|p| p.auswahl = (1, 1), Ende::FokusFehlt),
            (|p| p.vorn = false, Ende::FokusFehlt),
        ];
        for (eingriff, ende) in faelle {
            let p = papier("Alt: ", " Rest");
            let mut s = Sitzung::beginnen(Abschnitt::neu(p.clone()).unwrap()).unwrap();
            s.setzen("eins").unwrap();
            eingriff(&mut p.borrow_mut());
            let vorher = inhalt(&p);
            assert_eq!(s.setzen("zwei"), Err(ende));
            assert_eq!(s.zuruecknehmen(), Err(Ende::Beendet));
            assert_eq!(inhalt(&p), vorher);
        }
    }

    #[test]
    fn markiertes_bleibt_unberuehrt() {
        let p = papier("Hallo Welt", "");
        p.borrow_mut().auswahl = (0, 5);
        assert!(Abschnitt::neu(p).is_none());
    }
}
