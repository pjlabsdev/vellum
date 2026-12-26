//! Live-Text im Zielfeld: hält fest, welches Stück im Zielfeld dieser Aufnahme gehört.
//! Jede fremde Änderung an Text, Cursor oder Fokus beendet das endgültig.
use crate::markieren::einfach;
use std::borrow::Cow;
use std::ops::Range;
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
    /// Textfeld ausgibt, schickte sonst den Befehl ab. Am Rand des Texts melden ihn Webeditoren verschieden, dort entfällt er.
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
    /// Kommt die Schreibmarke mit Tasten zu einer Stelle mitten im Text? Das kostet weniger, als alles dahinter neu zu schreiben.
    fn springt(&self) -> bool {
        false
    }
    /// Das Zeichen vor der Schreibmarke, wenn `stand` es nicht enthält.
    fn davor(&mut self, stand: &Stand) -> Option<char> {
        zeichen_davor(stand)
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
    fn springt(&self) -> bool {
        (**self).springt()
    }
    fn davor(&mut self, stand: &Stand) -> Option<char> {
        (**self).davor(stand)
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

/// Ein Stück des eigenen Texts und was an seine Stelle kommt, beides in Bytes.
#[derive(Clone, Debug, PartialEq)]
struct Tausch {
    alt: Range<usize>,
    neu: Range<usize>,
}

/// Liegt zwischen zwei geänderten Stellen weniger, wird es mitgeschrieben. Jede eigene Stelle kostet mehrere Rückfragen an die App.
const NAH: usize = 30;
/// Mehr Wörter vergleicht `unterschiede` nicht miteinander, das dauerte zu lange.
const WOERTER: usize = 1500;

/// Alles, worin sich `b` von `a` unterscheidet, wortweise und von vorn nach hinten.
fn unterschiede(a: &str, b: &str) -> Vec<Tausch> {
    let vorn = gemeinsam(a, b);
    // Am Anfang eines Worts beginnen, sonst passte der angebrochene Rest zu keinem.
    let vorn = a[..vorn].rfind(' ').map_or(0, |i| i + 1);
    let hinten = gemeinsam_hinten(&a[vorn..], &b[vorn..]);
    let teile = |t: &str| -> Vec<Range<usize>> {
        let mut ab = vorn;
        t[vorn..t.len() - hinten].split_inclusive(' ').map(|w| (ab, ab += w.len()).0..ab).collect()
    };
    let (wa, wb) = (teile(a), teile(b));
    let mut aus = Vec::<Tausch>::new();
    if wa.len().max(wb.len()) > WOERTER {
        aus.push(Tausch { alt: vorn..a.len() - hinten, neu: vorn..b.len() - hinten });
    } else {
        // Längste gemeinsame Wortfolge, von hinten aufgebaut.
        let breit = wb.len() + 1;
        let mut lang = vec![0u16; (wa.len() + 1) * breit];
        for i in (0..wa.len()).rev() {
            for j in (0..wb.len()).rev() {
                lang[i * breit + j] = if a[wa[i].clone()] == b[wb[j].clone()] { lang[(i + 1) * breit + j + 1] + 1 } else { lang[(i + 1) * breit + j].max(lang[i * breit + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        let anfang = |w: &[Range<usize>], i: usize, ende: usize| w.get(i).map_or(ende, |w| w.start);
        while i < wa.len() || j < wb.len() {
            if i < wa.len() && j < wb.len() && a[wa[i].clone()] == b[wb[j].clone()] {
                (i, j) = (i + 1, j + 1);
                continue;
            }
            let (x, y) = (anfang(&wa, i, a.len() - hinten), anfang(&wb, j, b.len() - hinten));
            if j == wb.len() || i < wa.len() && lang[(i + 1) * breit + j] >= lang[i * breit + j + 1] { i += 1 } else { j += 1 }
            let (bis_a, bis_b) = (anfang(&wa, i, a.len() - hinten), anfang(&wb, j, b.len() - hinten));
            match aus.last_mut().filter(|t| x - t.alt.end < NAH) {
                Some(t) => (t.alt.end, t.neu.end) = (bis_a, bis_b),
                None => aus.push(Tausch { alt: x..bis_a, neu: y..bis_b }),
            }
        }
    }
    // Von jedem Stück nur, was wirklich anders ist.
    for t in &mut aus {
        let n = gemeinsam(&a[t.alt.clone()], &b[t.neu.clone()]);
        (t.alt.start, t.neu.start) = (t.alt.start + n, t.neu.start + n);
        let n = gemeinsam_hinten(&a[t.alt.clone()], &b[t.neu.clone()]);
        (t.alt.end, t.neu.end) = (t.alt.end - n, t.neu.end - n);
    }
    aus.retain(|t| !t.alt.is_empty() || !t.neu.is_empty());
    aus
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
        Umbruch::Taste => text.trim_matches('\n').into(),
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
        Ok(Self { feld, luecke, geschrieben: false, erwartet: anfang.clone(), unberuehrt: anfang.text.clone(), anfang, eigenes: String::new(), beendet: false, verfehlt: 0, unbestaetigt: false, verschluckt: None })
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
        let text = passend(text, self.feld.umbruch());
        let luecke = self.luecke && text.starts_with(|c: char| !c.is_whitespace() && !matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '…' | ')'));
        if luecke { format!(" {text}") } else { text.into_owned() }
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
        Some(Self { feld, anfang, unberuehrt: Vec::new(), erwartet, eigenes: text.into(), luecke: text.starts_with(' '), geschrieben: true, beendet: false, verfehlt: 0, unbestaetigt: false, verschluckt: None })
    }

    /// Wie viele Zeichen des eigenen Texts für `text` weichen müssten.
    pub fn aufwand(&self, text: &str) -> usize {
        let text = self.gestalten(text);
        match self.stellen(&text) {
            Some(s) => s.iter().map(|t| einheiten(&self.eigenes[t.alt.clone()])).sum(),
            None => einheiten(&self.eigenes[gemeinsam(&self.eigenes, &text)..]),
        }
    }

    /// Die einzelnen Stellen, an denen sich `text` unterscheidet, wenn es sich lohnt, nur sie auszutauschen.
    fn stellen(&self, text: &str) -> Option<Vec<Tausch>> {
        if !self.feld.springt() || self.eigenes.is_empty() || text.is_empty() {
            return None;
        }
        let gleich = gemeinsam(&self.eigenes, text);
        let hinten = &self.eigenes[gleich..];
        // Nur dort, wo jeder Druck auf eine Pfeiltaste genau ein Zeichen zählt.
        if hinten.is_empty() || !einfach(&hinten.encode_utf16().collect::<Vec<_>>()) {
            return None;
        }
        let s = unterschiede(&self.eigenes, text);
        // Grob in geschriebenen Zeichen: Eine Stelle kostet so viel wie 40, der Weg dorthin und zurück ein Drittel seiner Länge.
        let einzeln: usize = s.iter().map(|t| t.alt.len() + t.neu.len() + 40).sum::<usize>() + hinten.len() / 3;
        (einzeln < hinten.len() + text.len() - gleich).then_some(s)
    }

    /// Wie `setzen`, lässt aber stehen, was weiter als `weit` Zeichen vor dem Ende liegt. Es fällt mitten im Diktat mehr auf, als es nützt.
    pub fn nachziehen(&mut self, text: &str, weit: usize) -> Result<(), Ende> {
        let neu = self.gestalten(text);
        let gleich = gemeinsam(&self.eigenes, &neu);
        if einheiten(&self.eigenes[gleich..]) <= weit {
            return self.setzen(text);
        }
        if !self.feld.springt() {
            return Ok(());
        }
        let mut ziel = self.eigenes.clone();
        for t in unterschiede(&self.eigenes, &neu).iter().rev().take_while(|t| einheiten(&self.eigenes[t.alt.start..]) <= weit) {
            ziel.replace_range(t.alt.clone(), &neu[t.neu.clone()]);
        }
        self.schreiben(&ziel)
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
        let vorher = &self.anfang.text[self.anfang.ab..][..self.anfang.laenge];
        let vorher = String::from_utf16(vorher).map_err(|_| Ende::AuswahlUnklar)?;
        let e = self.versuchen(&vorher);
        self.beendet |= e.is_err();
        e
    }

    pub fn setzen(&mut self, text: &str) -> Result<(), Ende> {
        self.schreiben(&self.gestalten(text))
    }

    fn schreiben(&mut self, text: &str) -> Result<(), Ende> {
        let umbruch = self.feld.umbruch();
        let e = match text.split_once('\n') {
            // Die erste Zeile allein zeigt, ob das Feld wirklich eines ist.
            Some((erste, _)) if umbruch == Umbruch::Taste && !self.hat_text() => self.versuchen(erste).and_then(|()| self.versuchen(text)),
            _ => self.versuchen(text),
        };
        // Kam nur die Auswahl nicht zustande und steht alles noch wie zuvor, darf der nächste Stand es wieder versuchen.
        self.verfehlt = if e == Err(Ende::AuswahlUnklar) { self.verfehlt + 1 } else { 0 };
        let unberuehrt = (1..VERFEHLT).contains(&self.verfehlt) && !self.unbestaetigt && self.feld.lesen().as_ref() == Some(&self.erwartet);
        self.beendet |= e.is_err() && !unberuehrt;
        e
    }

    fn versuchen(&mut self, text: &str) -> Result<(), Ende> {
        let Some(stellen) = self.stellen(text).filter(|_| !self.beendet) else {
            // Beim ersten Mal wird die Auswahl des Nutzers ersetzt, danach nur der geänderte Schluss des eigenen Texts.
            let gleich = gemeinsam(&self.eigenes, text);
            let hinten = if self.eigenes.is_empty() || !self.feld.mitten() { 0 } else { gemeinsam_hinten(&self.eigenes[gleich..], &text[gleich..]) };
            self.tauschen(text, gleich, hinten)?;
            return self.ans_ende(false);
        };
        // Von hinten nach vorn, so bleiben die Stellen davor, wo sie sind.
        let r = stellen.iter().rev().try_for_each(|t| {
            let mut ziel = self.eigenes.clone();
            ziel.replace_range(t.alt.clone(), &text[t.neu.clone()]);
            self.tauschen(&ziel, t.alt.start, self.eigenes.len() - t.alt.end)
        });
        match r {
            // Der Text steht noch, nur die Schreibmarke kam nicht hin. Sie soll nicht mitten darin stehen bleiben.
            Err(Ende::AuswahlUnklar) => self.ans_ende(true).and(r),
            r => r.and_then(|()| self.ans_ende(false)),
        }
    }

    /// Der Cursor gehört hinter den ganzen Text. `unklar`: Vielleicht steht er nicht mehr, wo er zuletzt stand.
    fn ans_ende(&mut self, unklar: bool) -> Result<(), Ende> {
        let ende = self.anfang.ab + einheiten(&self.eigenes);
        if self.erwartet.ab == ende && !unklar {
            return Ok(());
        }
        let da = Stand { ab: ende, laenge: 0, text: self.erwartet.text.clone() };
        if !self.feld.waehlen(ende, 0) || self.feld.lesen().as_ref() != Some(&da) {
            return Err(Ende::AuswahlUnklar);
        }
        self.erwartet = da;
        Ok(())
    }

    /// Macht aus dem eigenen Text `text`; die ersten `gleich` und die letzten `hinten` Bytes stimmen schon.
    fn tauschen(&mut self, text: &str, gleich: usize, hinten: usize) -> Result<(), Ende> {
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
        let erstes = self.eigenes.is_empty();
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
        (self.unbestaetigt, self.geschrieben) = (true, true);
        // Ein gemeldeter Fehler heißt nicht, dass nichts ankam. Es zählt nur, was im Feld steht.
        let _ = self.feld.schreiben(neu, &soll);
        let danach = self.feld.lesen();
        let mut soll = soll;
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
        self.unbestaetigt = false;
        self.eigenes = text.into();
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
    }

    /// Ein Webeditor, in dem die Schreibmarke mit Tasten wandert.
    struct Springt(Probe);

    impl Zielfeld for Springt {
        fn springt(&self) -> bool {
            true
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
    }

    #[test]
    fn tauscht_im_web_nur_die_geaenderten_woerter() {
        let p = feld("A  Z", 2, 0);
        let mut s = Sitzung::beginnen(Springt(p.clone())).unwrap();
        let lang = |a: &str, b: &str| format!("Wir {a} einen ziemlich langen Text über Übungen, Größen und Straßen, wie er beim Reden entsteht, und {b} ihn danach noch einmal genau durch.");
        s.setzen(&lang("schreiben", "lesen")).unwrap();
        assert_eq!(s.aufwand(&lang("schrieben", "sehen")), 10);
        s.setzen(&lang("schrieben", "sehen")).unwrap();
        assert_eq!((inhalt(&p), p.0.borrow().2[1..].join("|")), (format!("A {} Z", lang("schrieben", "sehen")), "sehen|ieben".into()));
        assert_eq!(p.0.borrow().0.ab, 2 + einheiten(&lang("schrieben", "sehen")));
        // Nah beieinander lohnt sich der Weg nicht, ein Emoji macht ihn unsicher.
        s.setzen("eins zwei 👋 drei vier").unwrap();
        s.setzen("acht zwei 👋 drei vier").unwrap();
        assert_eq!(p.0.borrow().2.last().unwrap(), "acht zwei 👋 drei vier");
        s.zuruecknehmen().unwrap();
        assert_eq!(inhalt(&p), "A  Z");
    }

    #[test]
    fn laesst_weit_vorn_stehen_was_dort_steht() {
        let p = feld("", 0, 0);
        let mut s = Sitzung::beginnen(Springt(p.clone())).unwrap();
        let rest = " und so weiter".repeat(30);
        s.setzen(&format!("Ein Satz{rest} bis hier")).unwrap();
        s.nachziehen(&format!("Kein Satz{rest} bis dort und weiter"), 300).unwrap();
        assert_eq!(inhalt(&p), format!("Ein Satz{rest} bis dort und weiter"));
        s.setzen(&format!("Kein Satz{rest} bis dort und weiter")).unwrap();
        assert_eq!((inhalt(&p), p.0.borrow().2.last().unwrap().as_str()), (format!("Kein Satz{rest} bis dort und weiter"), "Kein"));
    }

    #[test]
    fn unterschiede_fuehren_immer_zum_neuen_text() {
        let worte = ["der", "Text", "über", "0,190", "ja.", "Größe,", "👋", "", "a\nb"];
        let mut z = 7u64;
        let mut wuerfel = |n: usize| {
            z = z.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (z >> 33) as usize % n
        };
        for _ in 0..3000 {
            let a: Vec<&str> = (0..wuerfel(40)).map(|_| worte[wuerfel(9)]).collect();
            let mut b = a.clone();
            for _ in 0..wuerfel(6) {
                let i = wuerfel(b.len() + 1);
                if wuerfel(2) == 0 { b.insert(i, worte[wuerfel(9)]) } else if i < b.len() { b.remove(i); }
            }
            let (a, b) = (a.join(" "), b.join(" "));
            let mut t = a.clone();
            for x in unterschiede(&a, &b).iter().rev() {
                t.replace_range(x.alt.clone(), &b[x.neu.clone()]);
            }
            assert_eq!(t, b, "aus „{a}“");
            let p = feld("", 0, 0);
            let mut s = Sitzung::beginnen(Springt(p.clone())).unwrap();
            s.setzen(&a).unwrap();
            s.setzen(&b).unwrap();
            assert_eq!((inhalt(&p), p.0.borrow().0.ab), (b.clone(), einheiten(&b)));
        }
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
        assert_eq!((inhalt(&p).as_str(), p.0.borrow().2.join("|").as_str()), ("a\nb", "a|\nb"));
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
