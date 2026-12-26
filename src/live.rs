//! Live-Text im Zielfeld: hält fest, welches Stück im Zielfeld dieser Aufnahme gehört.
//! Jede fremde Änderung an Text, Cursor oder Fokus beendet das endgültig.
use std::borrow::Cow;
use unicode_normalization::char::is_combining_mark;

/// Inhalt und Auswahl eines Textfelds, gezählt in UTF-16 wie bei den Bedienungshilfen.
#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub text: Vec<u16>,
    pub ab: usize,
    pub laenge: usize,
}

/// Was mit einem Zeilenumbruch im Text geschieht.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Umbruch {
    /// Er ist ein Zeichen wie jedes andere.
    Frei,
    /// Er geht nur als Taste. Dafür muss das Feld schon einmal bestätigt haben, dass Text ankommt: Ein Terminal im Browser, das sich als
    /// Textfeld ausgibt, schickte sonst den Befehl ab. Am Ende des Texts gilt `Sitzung::rand`.
    Taste,
    /// Das Feld kennt keine oder könnte dabei etwas abschicken. Stattdessen steht ein Leerzeichen.
    Nie,
}

pub trait Zielfeld {
    fn umbruch(&self) -> Umbruch {
        Umbruch::Frei
    }
    /// `None`, wenn das Feld nicht mehr den Fokus hat.
    fn lesen(&mut self) -> Option<Stand>;
    fn waehlen(&mut self, ab: usize, laenge: usize) -> bool;
    /// Webeditoren melden mitunter einen Platzhalter als Inhalt, der beim ersten Zeichen verschwindet.
    fn platzhalter_moeglich(&self) -> bool {
        false
    }
    /// Nimmt das Feld Zeilenumbrüche als Text an?
    fn mehrzeilig(&self) -> bool {
        true
    }
    /// Lässt sich eine Stelle mitten im Text so billig ändern wie am Ende?
    fn mitten(&self) -> bool {
        false
    }
    /// Das Zeichen vor der Schreibmarke, wenn `stand` es nicht enthält.
    fn davor(&mut self, stand: &Stand) -> Option<char> {
        zeichen_davor(stand)
    }
    /// Setzt Umbrüche hinter alles Geschriebene, wo sie nur als Taste gehen. Wartet kurz, bis das Feld etwas anderes meldet als `vorher`.
    fn umbrechen(&mut self, mal: usize, vorher: &Stand) -> Result<(), String> {
        self.schreiben(&"\n".repeat(mal), vorher)
    }
    /// Nimmt sie wieder weg, bis dort `soll` steht.
    fn umbruch_loeschen(&mut self, _mal: usize, _soll: &Stand) -> Result<(), String> {
        Err("geht hier nicht".into())
    }
    /// Ersetzt die Auswahl. Ob es angekommen ist, zeigt erst das Zurücklesen; `soll` ist der erwartete Stand.
    fn schreiben(&mut self, text: &str, soll: &Stand) -> Result<(), String>;
}

pub fn zeichen_davor(stand: &Stand) -> Option<char> {
    let vorn = &stand.text[..stand.ab.min(stand.text.len())];
    char::decode_utf16(vorn[vorn.len().saturating_sub(2)..].iter().copied()).last()?.ok()
}

impl<F: Zielfeld + ?Sized> Zielfeld for Box<F> {
    fn umbruch(&self) -> Umbruch {
        (**self).umbruch()
    }
    fn lesen(&mut self) -> Option<Stand> {
        (**self).lesen()
    }
    fn waehlen(&mut self, ab: usize, laenge: usize) -> bool {
        (**self).waehlen(ab, laenge)
    }
    fn platzhalter_moeglich(&self) -> bool {
        (**self).platzhalter_moeglich()
    }
    fn mehrzeilig(&self) -> bool {
        (**self).mehrzeilig()
    }
    fn mitten(&self) -> bool {
        (**self).mitten()
    }
    fn davor(&mut self, stand: &Stand) -> Option<char> {
        (**self).davor(stand)
    }
    fn umbrechen(&mut self, mal: usize, vorher: &Stand) -> Result<(), String> {
        (**self).umbrechen(mal, vorher)
    }
    fn umbruch_loeschen(&mut self, mal: usize, soll: &Stand) -> Result<(), String> {
        (**self).umbruch_loeschen(mal, soll)
    }
    fn schreiben(&mut self, text: &str, soll: &Stand) -> Result<(), String> {
        (**self).schreiben(text, soll)
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Ende {
    Beendet,
    FokusFehlt,
    TextFremd,
    CursorFremd,
    AuswahlUnklar,
    /// Geschrieben, aber nicht bestätigt. Es wird nie ein zweites Mal gesendet.
    Unbestaetigt,
}

/// So oft darf sich eine Stelle in Folge nicht markieren lassen, dann endet die Sitzung.
const VERFEHLT: usize = 3;

pub struct Sitzung<F> {
    feld: F,
    anfang: Stand,
    /// Was das unberührte Feld meldete. Ein leeres Webfeld zeigt hier seinen Platzhalter oder eine leere Zeile.
    unberuehrt: Vec<u16>,
    erwartet: Stand,
    eigenes: String,
    /// So viele Umbrüche stehen hinter `eigenes`, wo sie nur als Taste gehen (`Umbruch::Taste`). Ein Umbruch ganz am Ende sieht in jedem
    /// Webeditor anders aus: Mal meldet er ihn doppelt, mal gar nicht. Bestätigt ist er darum erst mit dem Text danach.
    rand: usize,
    /// Wo das Feld die Schreibmarke gleich nach diesen Umbrüchen meldete.
    rand_marke: Option<usize>,
    /// So viele Umbrüche blieben beim Wegnehmen hinter der Schreibmarke zurück. Ein frei gestalteter Editor hält damit die leere Zeile offen
    /// und lässt sie weg, sobald nach einem neuen Umbruch Text folgt.
    uebrig: usize,
    /// Vor der Schreibmarke stand schon Text, der eigene beginnt deshalb mit einem Leerzeichen.
    luecke: bool,
    /// Es wurde schon etwas geschrieben, auch wenn davon nichts mehr dasteht.
    geschrieben: bool,
    beendet: bool,
    /// Wie oft in Folge sich die Stelle nicht markieren ließ, obwohl das Feld unverändert blieb.
    verfehlt: usize,
    unbestaetigt: bool,
    verschluckt: Option<String>,
}

/// Länge des gemeinsamen Anfangs in Bytes, nie mitten in einem zusammengesetzten Zeichen.
fn gemeinsam(a: &str, b: &str) -> usize {
    let mut bis = a.char_indices().zip(b.chars()).take_while(|((_, x), y)| x == y).last().map_or(0, |((i, c), _)| i + c.len_utf8());
    let klebt = |t: &str| t.chars().next().is_some_and(|c| is_combining_mark(c) || matches!(c, '\u{200D}' | '\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}'));
    while bis > 0 && (klebt(&a[bis..]) || klebt(&b[bis..]) || a[..bis].ends_with('\u{200D}')) {
        bis = a[..bis].char_indices().next_back().map_or(0, |(i, _)| i);
    }
    bis
}

/// Länge des gemeinsamen Endes in Bytes, ab einem Leerzeichen gezählt. So bleiben Wörter und zusammengesetzte Zeichen ganz.
fn gemeinsam_hinten(a: &str, b: &str) -> usize {
    let gleich = |((_, x), y): &((usize, char), char)| x == y;
    let paare = a.char_indices().rev().zip(b.chars().rev()).take_while(gleich);
    paare.filter(|((_, c), _)| *c == ' ').last().map_or(0, |((i, _), _)| a.len() - i)
}

/// Braucht ein neuer Satz hinter diesem Zeichen ein Leerzeichen? Nicht nach öffnenden Klammern, Schrägstrichen und dergleichen. Gerade
/// Anführungszeichen und Guillemets können beides sein, dort bleibt es, wie es ist.
fn braucht_luecke(davor: char) -> bool {
    davor.is_alphanumeric() || davor >= '\u{1F000}' || is_combining_mark(davor) || matches!(davor, '.' | ',' | ';' | ':' | '!' | '?' | '…' | ')' | ']' | '}' | '%' | '€' | '°' | '“')
}

/// Der Text, wie ihn ein Feld mit diesen Umbrüchen bekommt.
fn passend(text: &str, umbruch: Umbruch) -> Cow<'_, str> {
    match umbruch {
        Umbruch::Frei => text.into(),
        Umbruch::Taste => text.trim_end_matches('\n').into(),
        Umbruch::Nie if text.contains('\n') => text.split('\n').filter(|z| !z.is_empty()).collect::<Vec<_>>().join(" ").into(),
        Umbruch::Nie => text.into(),
    }
}

fn einheiten(t: &str) -> usize {
    t.encode_utf16().count()
}

/// Feld, in dem allein dieser Text steht, mit dem Cursor dahinter.
pub fn nur_text(text: &str) -> Stand {
    let text: Vec<u16> = text.encode_utf16().collect();
    Stand { ab: text.len(), laenge: 0, text }
}

impl<F: Zielfeld> Sitzung<F> {
    pub fn beginnen(mut feld: F) -> Result<Self, Ende> {
        let anfang = feld.lesen().ok_or(Ende::FokusFehlt)?;
        if anfang.ab + anfang.laenge > anfang.text.len() {
            return Err(Ende::AuswahlUnklar);
        }
        let luecke = feld.davor(&anfang).is_some_and(braucht_luecke);
        Ok(Self { feld, luecke, geschrieben: false, erwartet: anfang.clone(), unberuehrt: anfang.text.clone(), anfang, eigenes: String::new(), rand: 0, rand_marke: None, uebrig: 0, beendet: false, verfehlt: 0, unbestaetigt: false, verschluckt: None })
    }

    /// Was zu Beginn vor und nach der Schreibmarke stand.
    pub fn umfeld(&self) -> (String, String) {
        let a = &self.anfang;
        (String::from_utf16_lossy(&a.text[..a.ab]), String::from_utf16_lossy(&a.text[a.ab + a.laenge..]))
    }

    pub fn hat_text(&self) -> bool {
        !self.eigenes.is_empty()
    }

    /// Der eigene Text ohne das Leerzeichen davor.
    pub fn eigenes(&self) -> &str {
        self.eigenes.strip_prefix(' ').filter(|_| self.luecke).unwrap_or(&self.eigenes)
    }

    /// `text`, wie er in dieses Feld gehört. Satzzeichen und Umbrüche schließen ohne Leerzeichen an.
    fn gestalten(&self, text: &str) -> String {
        let umbruch = self.feld.umbruch();
        let text = passend(text, umbruch);
        let text = if umbruch == Umbruch::Taste && !self.umbruch_vorn() { text.trim_start_matches('\n') } else { &text };
        let luecke = self.luecke && text.starts_with(|c: char| !c.is_whitespace() && !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '…' | ')'));
        if luecke { format!(" {text}") } else { text.into() }
    }

    /// Darf das Diktat mit einem Umbruch beginnen? Nur hinter vorhandenem Text, denn der zeigt, dass es ein richtiges Feld ist. Steht die
    /// Schreibmarke ganz vorn, könnte es ein Platzhalter sein.
    fn umbruch_vorn(&self) -> bool {
        self.anfang.laenge == 0 && self.anfang.text[..self.anfang.ab].iter().any(|u| *u > 0x20)
    }

    pub fn unbestaetigt(&self) -> bool {
        self.unbestaetigt
    }

    /// Der erste Text, wenn er abgeschickt wurde und das Feld danach aussah wie zuvor. Terminals im Browser reichen Tasten so weiter.
    pub fn verschluckt(&mut self) -> Option<String> {
        self.verschluckt.take()
    }

    /// Schreibt mit einem anderen Feld weiter, in dem `text` schon steht.
    pub fn fortsetzen(mut feld: F, text: &str) -> Option<Self> {
        let erwartet = feld.lesen()?;
        let anfang = Stand { text: Vec::new(), ab: 0, laenge: 0 };
        Some(Self { feld, anfang, unberuehrt: Vec::new(), erwartet, eigenes: text.into(), rand: 0, rand_marke: None, uebrig: 0, luecke: text.starts_with(' '), geschrieben: true, beendet: false, verfehlt: 0, unbestaetigt: false, verschluckt: None })
    }

    /// Wie viele Zeichen `text` am Ende des eigenen Texts ersetzen würde.
    pub fn aufwand(&self, text: &str) -> usize {
        einheiten(&self.eigenes[gemeinsam(&self.eigenes, &self.gestalten(text))..])
    }

    pub fn beendet(&self) -> bool {
        self.beendet
    }

    pub fn abbrechen(&mut self) {
        self.beendet = true;
    }

    /// Stellt den Zustand vor der Aufnahme wieder her, unter denselben Bedingungen wie jede andere Änderung.
    pub fn zuruecknehmen(&mut self) -> Result<(), Ende> {
        if self.unbestaetigt {
            return Err(Ende::Unbestaetigt);
        }
        // Auch wenn vom Diktat nichts mehr dasteht: Was vorher markiert war, muss zurück.
        if !self.geschrieben {
            return Ok(());
        }
        self.umbruch_weg()?;
        let vorher = &self.anfang.text[self.anfang.ab..][..self.anfang.laenge];
        let vorher = String::from_utf16(vorher).map_err(|_| Ende::AuswahlUnklar)?;
        let e = self.versuchen(&vorher);
        self.beendet |= e.is_err();
        e
    }

    pub fn setzen(&mut self, text: &str) -> Result<(), Ende> {
        self.setzen_bis(text, true)
    }

    /// Ein Zwischenstand, der sich gleich noch ändern kann. Ein Umbruch am Ende, der nur als Taste geht, wartet dann.
    pub fn vorlaeufig(&mut self, text: &str) -> Result<(), Ende> {
        self.setzen_bis(text, false)
    }

    fn setzen_bis(&mut self, text: &str, fest: bool) -> Result<(), Ende> {
        let n = if self.feld.umbruch() == Umbruch::Taste { text.len() - text.trim_end_matches('\n').len() } else { 0 };
        let da = self.rand;
        if da == 0 {
            self.ohne_rand(text)?;
        } else {
            self.rand_pruefen()?;
            let neu = self.gestalten(text);
            if neu == self.eigenes {
                if n < da && fest {
                    self.umbruch_weg()?;
                }
            } else if let Some(rest) = neu.strip_prefix(&self.eigenes).filter(|r| r.starts_with(&"\n".repeat(da))) {
                return self.weiter(&neu, &rest[da..]);
            } else {
                self.umbruch_weg()?;
                self.ohne_rand(text)?;
            }
        }
        if n > self.rand && (fest || da > 0) && (self.hat_text() || self.umbruch_vorn()) {
            self.geschrieben = true;
            // Ob er ankam, zeigt erst der Text danach.
            let _ = self.feld.umbrechen(n - self.rand, &self.erwartet);
            self.rand = n;
            self.rand_marke = self.feld.lesen().filter(|s| s.laenge == 0 && self.dazwischen(s).is_some()).map(|s| s.ab);
        }
        Ok(())
    }

    /// So viele Umbrüche meldet das Feld hinter dem Eigenen. `None`, wenn sonst noch etwas anders ist.
    fn dazwischen(&self, s: &Stand) -> Option<usize> {
        let (vor, nach) = self.erwartet.text.split_at(self.erwartet.ab);
        let mitte = s.text.strip_prefix(vor)?.strip_suffix(nach)?;
        mitte.iter().all(|u| *u == 10).then_some(mitte.len())
    }

    /// Steht im Feld noch genau das Eigene, dahinter höchstens Umbrüche und dort die Schreibmarke?
    fn rand_pruefen(&mut self) -> Result<(), Ende> {
        if self.beendet {
            return Err(Ende::Beendet);
        }
        let ende = self.erwartet.ab;
        let e = match self.feld.lesen() {
            None => Err(Ende::FokusFehlt),
            Some(s) => match self.dazwischen(&s) {
                Some(n) if s.laenge == 0 && ((ende..=ende + n).contains(&s.ab) || self.rand_marke == Some(s.ab)) => Ok(()),
                Some(_) => Err(Ende::CursorFremd),
                None => Err(Ende::TextFremd),
            },
        };
        self.beendet = e.is_err();
        e
    }

    /// Was nach dem Schreiben im Feld stehen sollte: zuerst das Wahrscheinliche, dann dasselbe mit oder ohne die übrigen Umbrüche.
    fn erwartungen(&self, soll: Stand, umbruch: bool) -> (Stand, Option<Stand>) {
        let hinter = soll.ab..soll.ab + self.uebrig;
        if self.uebrig == 0 || soll.text.get(hinter.clone()).is_none_or(|t| t.iter().any(|u| *u != 10)) {
            return (soll, None);
        }
        let mut ohne = soll.clone();
        ohne.text.drain(hinter);
        if umbruch { (ohne, Some(soll)) } else { (soll, Some(ohne)) }
    }

    /// Schreibt hinter den Umbrüchen am Ende weiter. Danach ist wieder alles genau zu lesen.
    fn weiter(&mut self, ganz: &str, rest: &str) -> Result<(), Ende> {
        let dazu = &ganz[self.eigenes.len()..];
        let mut soll = self.erwartet.text.clone();
        soll.splice(self.erwartet.ab..self.erwartet.ab, dazu.encode_utf16());
        let soll = Stand { text: soll, ab: self.erwartet.ab + einheiten(dazu), laenge: 0 };
        let (mut soll, sonst) = self.erwartungen(soll, true);
        self.unbestaetigt = true;
        let _ = self.feld.schreiben(rest, &soll);
        let danach = self.feld.lesen();
        if danach.as_ref() != Some(&soll) {
            let Some(s) = sonst.filter(|s| danach.as_ref() == Some(s)) else {
                self.beendet = true;
                return Err(Ende::Unbestaetigt);
            };
            soll = s;
        }
        self.uebrig = self.noch_uebrig(&soll);
        (self.unbestaetigt, self.rand, self.eigenes, self.erwartet) = (false, 0, ganz.into(), soll);
        Ok(())
    }

    /// Sind die übrigen Umbrüche noch da?
    fn noch_uebrig(&self, s: &Stand) -> usize {
        let nach = self.erwartet.text.len() - self.erwartet.ab - self.erwartet.laenge;
        if s.text.len() - s.ab == nach { self.uebrig } else { 0 }
    }

    /// Nimmt die Umbrüche am Ende wieder weg, damit sich davor etwas ändern lässt.
    fn umbruch_weg(&mut self) -> Result<(), Ende> {
        if self.rand == 0 {
            return Ok(());
        }
        self.rand_pruefen()?;
        let vorher = self.feld.lesen().and_then(|s| self.dazwischen(&s));
        let _ = self.feld.umbruch_loeschen(self.rand, &self.erwartet);
        self.rand = 0;
        if let Some(s) = self.feld.lesen() {
            // Ein frei gestalteter Editor behält einen Umbruch hinter der Schreibmarke zurück. Er gehört dann zum Feld.
            let weniger = self.dazwischen(&s).zip(vorher).is_some_and(|(n, v)| n < v);
            if s == self.erwartet || weniger && (s.ab, s.laenge) == (self.erwartet.ab, 0) {
                self.uebrig = s.text.len() - self.erwartet.text.len() + self.uebrig;
                self.erwartet = s;
                return Ok(());
            }
        }
        (self.beendet, self.unbestaetigt) = (true, true);
        Err(Ende::Unbestaetigt)
    }

    fn ohne_rand(&mut self, text: &str) -> Result<(), Ende> {
        let umbruch = self.feld.umbruch();
        let text = self.gestalten(text);
        let e = match text.split_once('\n') {
            // Die erste Zeile allein zeigt, ob das Feld wirklich eines ist.
            Some((erste, _)) if umbruch == Umbruch::Taste && !self.hat_text() => self.versuchen(erste).and_then(|()| self.versuchen(&text)),
            _ => self.versuchen(&text),
        };
        // Kam nur die Auswahl nicht zustande und steht alles noch wie zuvor, darf der nächste Stand es wieder versuchen.
        self.verfehlt = if e == Err(Ende::AuswahlUnklar) { self.verfehlt + 1 } else { 0 };
        let unberuehrt = (1..VERFEHLT).contains(&self.verfehlt) && !self.unbestaetigt && self.feld.lesen().as_ref() == Some(&self.erwartet);
        self.beendet |= e.is_err() && !unberuehrt;
        e
    }

    fn versuchen(&mut self, text: &str) -> Result<(), Ende> {
        if self.beendet {
            return Err(Ende::Beendet);
        }
        let da = self.feld.lesen().ok_or(Ende::FokusFehlt)?;
        if da.text != self.erwartet.text {
            return Err(Ende::TextFremd);
        }
        if da != self.erwartet {
            return Err(Ende::CursorFremd);
        }
        if text == self.eigenes {
            return Ok(());
        }
        // Beim ersten Mal wird die Auswahl des Nutzers ersetzt, danach nur der geänderte Schluss des eigenen Texts.
        let erstes = self.eigenes.is_empty();
        let gleich = gemeinsam(&self.eigenes, text);
        let hinten = if erstes || !self.feld.mitten() { 0 } else { gemeinsam_hinten(&self.eigenes[gleich..], &text[gleich..]) };
        let neu = &text[gleich..text.len() - hinten];
        let (ab, laenge) = if erstes {
            (self.erwartet.ab, self.erwartet.laenge)
        } else {
            (self.anfang.ab + einheiten(&self.eigenes[..gleich]), einheiten(&self.eigenes[gleich..self.eigenes.len() - hinten]))
        };
        if (self.erwartet.ab, self.erwartet.laenge) != (ab, laenge) {
            let gewaehlt = Stand { text: da.text, ab, laenge };
            if !self.feld.waehlen(ab, laenge) || self.feld.lesen().as_ref() != Some(&gewaehlt) {
                return Err(Ende::AuswahlUnklar);
            }
        }
        let mut soll = self.erwartet.text.clone();
        soll.splice(ab..ab + laenge, neu.encode_utf16());
        let soll = Stand { text: soll, ab: ab + einheiten(neu), laenge: 0 };
        let (soll, sonst) = self.erwartungen(soll, neu.contains('\n'));
        (self.unbestaetigt, self.geschrieben) = (true, true);
        // Ein gemeldeter Fehler heißt nicht, dass nichts ankam. Es zählt nur, was im Feld steht.
        let _ = self.feld.schreiben(neu, &soll);
        let danach = self.feld.lesen();
        let mut soll = soll;
        if let Some(s) = sonst.filter(|s| danach.as_ref() == Some(s)) {
            soll = s;
        }
        if danach.as_ref() != Some(&soll) {
            // Nur der erste Text in einem unberührten Webfeld, und nur, wenn genau er samt Cursor dort steht.
            let nur_text = nur_text(text);
            let vorn = erstes && (self.anfang.ab, self.anfang.laenge) == (0, 0) && self.feld.platzhalter_moeglich();
            // Ganz geleert zeigt ein Webeditor wieder, was er am Anfang zeigte.
            let geleert = text.is_empty() && self.anfang.text.is_empty() && self.feld.platzhalter_moeglich();
            if geleert && let Some(d) = danach.as_ref().filter(|d| d.laenge == 0 && (d.text == self.unberuehrt || d.text == [10])) {
                self.unbestaetigt = false;
                self.eigenes.clear();
                self.erwartet = d.clone();
                return Ok(());
            }
            if !vorn || danach.as_ref() != Some(&nur_text) {
                self.verschluckt = (erstes && danach.as_ref() == Some(&self.erwartet)).then(|| text.into());
                return Err(Ende::Unbestaetigt);
            }
            self.anfang.text.clear();
            soll = nur_text;
        }
        if hinten == 0 {
            self.uebrig = self.noch_uebrig(&soll);
        }
        self.unbestaetigt = false;
        self.eigenes = text.into();
        if hinten > 0 {
            // Der Cursor gehört wieder hinter den ganzen Text.
            soll.ab = self.anfang.ab + einheiten(text);
            if !self.feld.waehlen(soll.ab, 0) || self.feld.lesen().as_ref() != Some(&soll) {
                return Err(Ende::AuswahlUnklar);
            }
        }
        self.erwartet = soll;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone)]
    struct Probe(Rc<RefCell<(Stand, bool, Vec<String>)>>);

    impl Zielfeld for Probe {
        fn lesen(&mut self) -> Option<Stand> {
            Some(self.0.borrow().0.clone())
        }
        fn waehlen(&mut self, ab: usize, laenge: usize) -> bool {
            let mut p = self.0.borrow_mut();
            (p.0.ab, p.0.laenge) = (ab, laenge);
            true
        }
        fn mitten(&self) -> bool {
            true
        }
        fn schreiben(&mut self, text: &str, _: &Stand) -> Result<(), String> {
            let mut p = self.0.borrow_mut();
            p.2.push(text.into());
            if p.1 {
                return Err("verschluckt".into());
            }
            let (ab, l) = (p.0.ab, p.0.laenge);
            p.0.text.splice(ab..ab + l, text.encode_utf16());
            (p.0.ab, p.0.laenge) = (ab + einheiten(text), 0);
            Ok(())
        }
    }

    fn feld(text: &str, ab: usize, laenge: usize) -> Probe {
        Probe(Rc::new(RefCell::new((Stand { text: text.encode_utf16().collect(), ab, laenge }, false, Vec::new()))))
    }

    fn inhalt(p: &Probe) -> String {
        String::from_utf16(&p.0.borrow().0.text).unwrap()
    }

    #[test]
    fn ersetzt_nur_den_geaenderten_schluss() {
        let p = feld("Hallo alt!", 6, 3);
        let mut s = Sitzung::beginnen(p.clone()).unwrap();
        s.setzen("schöne 👋 Welle").unwrap();
        s.setzen("schöne 👋 Welt, ja").unwrap();
        assert_eq!(inhalt(&p), "Hallo schöne 👋 Welt, ja!");
        assert_eq!(p.0.borrow().2[1], "t, ja");
        s.zuruecknehmen().unwrap();
        assert_eq!(inhalt(&p), "Hallo alt!");
    }

    #[test]
    fn geloeschtes_diktat_gibt_das_markierte_zurueck() {
        let p = feld("Hallo alt!", 6, 3);
        let mut s = Sitzung::beginnen(p.clone()).unwrap();
        s.setzen("neu").unwrap();
        s.setzen("").unwrap();
        s.zuruecknehmen().unwrap();
        assert_eq!(inhalt(&p), "Hallo alt!");
    }

    #[test]
    fn haelt_abstand_zum_text_davor() {
        for (vor, text, soll) in [
            ("Satz eins.", "Satz zwei.", "Satz eins. Satz zwei."),
            ("Größe", "ist", "Größe ist"),
            ("Satz eins. ", "Zwei", "Satz eins. Zwei"),
            ("Zeile\n", "Zwei", "Zeile\nZwei"),
            ("(", "siehe", "(siehe"),
            ("Ja", ", genau", "Ja, genau"),
            ("Ja.", "\nNein", "Ja.\nNein"),
            ("Ja 👋", "gut", "Ja 👋 gut"),
            ("", "Eins", "Eins"),
        ] {
            let p = feld(vor, einheiten(vor), 0);
            let mut s = Sitzung::beginnen(p.clone()).unwrap();
            s.setzen("Vorab").unwrap();
            s.setzen(text).unwrap();
            assert_eq!((inhalt(&p).as_str(), s.eigenes()), (soll, text));
            s.zuruecknehmen().unwrap();
            assert_eq!(inhalt(&p), vor);
        }
    }

    #[test]
    fn aendert_mitten_im_text_nur_das_wort() {
        let p = feld("A  Z", 2, 0);
        let mut s = Sitzung::beginnen(p.clone()).unwrap();
        s.setzen("als antik bezeichnet werden").unwrap();
        s.setzen("als Antiquität bezeichnet werden.").unwrap();
        s.setzen("als antik bezeichnet werden.").unwrap();
        s.setzen("als bezeichnet werden. Ja").unwrap();
        assert_eq!(inhalt(&p), "A als bezeichnet werden. Ja Z");
        assert_eq!(p.0.borrow().2[1..], ["Antiquität bezeichnet werden.", "antik", "bezeichnet werden. Ja"]);
        assert_eq!(p.0.borrow().0.ab, 27);
        assert_eq!((gemeinsam_hinten("aße ist", "ie ist"), gemeinsam_hinten("ab", "ab"), gemeinsam_hinten("", "x")), (4, 0, 0));
    }

    #[test]
    fn fremde_aenderung_beendet_endgueltig() {
        let p = feld("", 0, 0);
        let mut s = Sitzung::beginnen(p.clone()).unwrap();
        s.setzen("eins").unwrap();
        p.0.borrow_mut().0.ab = 1;
        assert_eq!(s.setzen("eins zwei"), Err(Ende::CursorFremd));
        p.0.borrow_mut().0.ab = 4;
        assert_eq!(s.setzen("eins zwei"), Err(Ende::Beendet));
        assert_eq!(inhalt(&p), "eins");
    }

    #[test]
    fn unbestaetigtes_wird_nie_doppelt_gesendet() {
        let p = feld("", 0, 0);
        p.0.borrow_mut().1 = true;
        let mut s = Sitzung::beginnen(p.clone()).unwrap();
        assert_eq!(s.setzen("eins"), Err(Ende::Unbestaetigt));
        assert_eq!(s.setzen("eins"), Err(Ende::Beendet));
        assert_eq!(s.zuruecknehmen(), Err(Ende::Unbestaetigt));
        assert_eq!(p.0.borrow().2.len(), 1);
    }

    #[test]
    fn verschluckter_anfang_laesst_sich_fortsetzen() {
        let p = feld("", 0, 0);
        p.0.borrow_mut().1 = true;
        let mut s = Sitzung::beginnen(p).unwrap();
        assert_eq!(s.setzen("eins"), Err(Ende::Unbestaetigt));
        assert_eq!((s.verschluckt().as_deref(), s.verschluckt()), (Some("eins"), None));
        let p = feld("eins", 4, 0);
        let mut s = Sitzung::fortsetzen(p.clone(), "eins").unwrap();
        s.setzen("einst war").unwrap();
        assert_eq!((inhalt(&p).as_str(), p.0.borrow().2.join("|").as_str()), ("einst war", "t war"));
    }

    /// Frei gestaltete Editoren im Browser melden geleert eine leere Zeile statt nichts.
    struct Editor(Probe);

    impl Zielfeld for Editor {
        fn lesen(&mut self) -> Option<Stand> {
            self.0.lesen().map(|s| if s.text.is_empty() { Stand { text: vec![10], ab: 0, laenge: 0 } } else { s })
        }
        fn waehlen(&mut self, ab: usize, laenge: usize) -> bool {
            self.0.waehlen(ab, laenge)
        }
        fn platzhalter_moeglich(&self) -> bool {
            true
        }
        fn schreiben(&mut self, text: &str, soll: &Stand) -> Result<(), String> {
            self.0.schreiben(text, soll)
        }
    }

    #[test]
    fn geleerter_webeditor_gilt_als_zurueckgenommen() {
        let p = feld("", 0, 0);
        let mut s = Sitzung::beginnen(Editor(p.clone())).unwrap();
        s.setzen("eins").unwrap();
        s.zuruecknehmen().unwrap();
        assert_eq!((inhalt(&p).as_str(), s.unbestaetigt()), ("", false));
    }

    struct Web(Probe, Umbruch);

    impl Zielfeld for Web {
        fn umbruch(&self) -> Umbruch {
            self.1
        }
        fn lesen(&mut self) -> Option<Stand> {
            self.0.lesen()
        }
        fn waehlen(&mut self, ab: usize, laenge: usize) -> bool {
            self.0.waehlen(ab, laenge)
        }
        fn schreiben(&mut self, text: &str, soll: &Stand) -> Result<(), String> {
            self.0.schreiben(text, soll)
        }
        fn umbruch_loeschen(&mut self, mal: usize, _: &Stand) -> Result<(), String> {
            let mut p = self.0.0.borrow_mut();
            let ab = p.0.ab;
            p.0.text.drain(ab - mal..ab);
            p.0.ab -= mal;
            Ok(())
        }
    }

    fn web(vor: &str) -> (Probe, Sitzung<Web>) {
        let p = feld(vor, einheiten(vor), 0);
        (p.clone(), Sitzung::beginnen(Web(p, Umbruch::Taste)).unwrap())
    }

    #[test]
    fn umbruch_am_ende_steht_sofort_da() {
        let (p, mut s) = web("");
        // Solange sich der Stand noch ändern kann, wartet der Umbruch.
        s.vorlaeufig("Eins\n").unwrap();
        assert_eq!(inhalt(&p), "Eins");
        s.setzen("Eins.\n").unwrap();
        assert_eq!(inhalt(&p), "Eins.\n");
        s.vorlaeufig("Eins.").unwrap();
        s.setzen("Eins.\n\n").unwrap();
        assert_eq!(inhalt(&p), "Eins.\n\n");
        s.vorlaeufig("Eins.\n\nZwei").unwrap();
        assert_eq!((inhalt(&p).as_str(), p.0.borrow().2.join("|").as_str()), ("Eins.\n\nZwei", "Eins|.|\n|\n|Zwei"));
        // „Lösch das“ nach einem Umbruch, eine Änderung davor und das Zurücknehmen.
        s.setzen("Eins.\n\nZwei\n").unwrap();
        s.setzen("Eins.\n\nZwei").unwrap();
        assert_eq!(inhalt(&p), "Eins.\n\nZwei");
        s.setzen("Eins.\n\nZwei\n").unwrap();
        s.setzen("Eins.\n\nDrei\n").unwrap();
        assert_eq!(inhalt(&p), "Eins.\n\nDrei\n");
        s.zuruecknehmen().unwrap();
        assert_eq!(inhalt(&p), "");
    }

    #[test]
    fn uebriger_umbruch_haelt_nicht_an() {
        let (p, mut s) = web("");
        s.setzen("Eins\n").unwrap();
        // So meldet Chrome ein bloßes contenteditable: hinter dem Umbruch steht noch einer, und er bleibt beim Löschen stehen.
        p.0.borrow_mut().0.text.push(10);
        s.setzen("Eins").unwrap();
        assert_eq!(inhalt(&p), "Eins\n");
        s.setzen("Eins Zwei").unwrap();
        assert_eq!(inhalt(&p), "Eins Zwei\n");
        // Folgt nach einem neuen Umbruch Text, lässt Chrome den übrigen weg. In der Schreibprobe hielt die Live-Eingabe dort an.
        s.setzen("Eins Zwei\n").unwrap();
        p.0.borrow_mut().0.text.pop();
        s.setzen("Eins Zwei\nDrei\n\nVier").unwrap();
        assert_eq!(inhalt(&p), "Eins Zwei\nDrei\n\nVier");
        s.zuruecknehmen().unwrap();
        assert_eq!(inhalt(&p), "");
    }

    #[test]
    fn umbruch_am_anfang_nur_hinter_text() {
        let (p, mut s) = web("Schon da.");
        s.setzen("\n").unwrap();
        assert_eq!(inhalt(&p), "Schon da.\n");
        s.setzen("\nNeu").unwrap();
        assert_eq!(inhalt(&p), "Schon da.\nNeu");
        let (p, mut s) = web("");
        s.setzen("\n").unwrap();
        assert_eq!(inhalt(&p), "");
    }

    #[test]
    fn nach_dem_umbruch_haelt_fremdes_an() {
        let (p, mut s) = web("");
        s.setzen("Eins\n").unwrap();
        // Doppelt gemeldet ist noch keine fremde Änderung.
        p.0.borrow_mut().0.text.push(10);
        s.setzen("Eins\n").unwrap();
        p.0.borrow_mut().0.text = "fremd".encode_utf16().collect();
        assert_eq!(s.setzen("Eins\nZwei"), Err(Ende::TextFremd));
        assert_eq!((s.setzen("Eins\nZwei"), inhalt(&p).as_str()), (Err(Ende::Beendet), "fremd"));
    }

    #[test]
    fn umbruch_nur_wo_er_nichts_abschickt() {
        let p = feld("", 0, 0);
        Sitzung::beginnen(p.clone()).unwrap().setzen("a\n\nb\n").unwrap();
        assert_eq!(inhalt(&p), "a\n\nb\n");
        let p = feld("", 0, 0);
        let mut s = Sitzung::beginnen(Web(p.clone(), Umbruch::Nie)).unwrap();
        s.setzen("a\n\nb\n").unwrap();
        assert_eq!((inhalt(&p).as_str(), s.aufwand("a\n\nb")), ("a b", 0));
        let p = feld("", 0, 0);
        let mut s = Sitzung::beginnen(Web(p.clone(), Umbruch::Taste)).unwrap();
        s.setzen("\na\nb\n").unwrap();
        assert_eq!((inhalt(&p).as_str(), p.0.borrow().2.join("|").as_str()), ("a\nb\n", "a|\nb|\n"));
        // Antwortet das Feld nicht, geht nie ein Umbruch hin.
        let p = feld("", 0, 0);
        p.0.borrow_mut().1 = true;
        let mut s = Sitzung::beginnen(Web(p.clone(), Umbruch::Taste)).unwrap();
        assert_eq!(s.setzen("a\nb"), Err(Ende::Unbestaetigt));
        assert_eq!((p.0.borrow().2.join("|").as_str(), s.verschluckt().as_deref()), ("a", Some("a")));
    }

    #[test]
    fn zusammengesetzte_zeichen_bleiben_ganz() {
        assert_eq!(gemeinsam("👍", "👍🏽"), 0);
        assert_eq!(gemeinsam("au", "au\u{308}"), 1);
        assert_eq!(gemeinsam("abc", "abd"), 2);
    }
}
