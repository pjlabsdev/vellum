//! Eigenes Wörterbuch: ersetzt erkannte Wörter und Wortfolgen, ohne auf Groß- und Kleinschreibung zu achten.
use serde::{Deserialize, Serialize};
use unicode_normalization::char::is_combining_mark;

pub const HOECHSTENS: usize = 100;
const LAENGE: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Korrektur {
    pub id: String,
    #[serde(rename = "source")]
    pub von: String,
    #[serde(rename = "replacement")]
    pub nach: String,
}

fn klein(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase()
}

fn wortzeichen(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_combining_mark(c)
}

fn gleich(a: &str, b: &str) -> bool {
    a.chars().flat_map(klein).eq(b.chars().flat_map(klein))
}

/// Ende der Fundstelle, wenn `muster` bei `ab` beginnt.
fn passt(text: &str, ab: usize, muster: &str) -> Option<usize> {
    let mut soll = muster.chars().flat_map(klein).peekable();
    for (i, c) in text[ab..].char_indices() {
        if soll.peek().is_none() {
            return Some(ab + i);
        }
        if !klein(c).all(|k| soll.next() == Some(k)) {
            return None;
        }
    }
    soll.peek().is_none().then_some(text.len())
}

/// Ersetzt jede Fundstelle genau einmal; bei Überschneidung gewinnt der längere Eintrag. Eingesetzter Text wird
/// nicht noch einmal durchsucht.
pub fn anwenden(eintraege: &[Korrektur], text: &str) -> String {
    let mut sortiert: Vec<&Korrektur> = eintraege.iter().filter(|e| !e.von.is_empty()).collect();
    sortiert.sort_by_key(|e| std::cmp::Reverse(e.von.encode_utf16().count()));
    let mut funde: Vec<(usize, usize, &str)> = Vec::new();
    for e in sortiert {
        let mut frei_ab = 0;
        for (ab, _) in text.char_indices() {
            if ab < frei_ab || text[..ab].chars().next_back().is_some_and(wortzeichen) {
                continue;
            }
            let Some(bis) = passt(text, ab, &e.von) else { continue };
            if text[bis..].chars().next().is_some_and(wortzeichen) {
                continue;
            }
            frei_ab = bis;
            if funde.iter().all(|f| bis <= f.0 || ab >= f.1) {
                funde.push((ab, bis, &e.nach));
            }
        }
    }
    funde.sort_unstable();
    let (mut aus, mut ort) = (String::with_capacity(text.len()), 0);
    for (ab, bis, nach) in funde {
        aus.push_str(&text[ort..ab]);
        aus.push_str(nach);
        ort = bis;
    }
    aus.push_str(&text[ort..]);
    aus
}

pub fn anlegen(liste: &mut Vec<Korrektur>, von: &str, nach: &str) -> Result<(), &'static str> {
    let (von, nach) = (von.trim(), nach.trim());
    let gut = |t: &str| !t.is_empty() && t.chars().count() <= LAENGE && !t.contains(['\n', '\r', '\u{2028}', '\u{2029}']);
    if !gut(von) || !gut(nach) {
        return Err("Bitte zwei einzeilige Texte mit jeweils 1 bis 200 Zeichen eingeben.");
    }
    if liste.len() >= HOECHSTENS {
        return Err("Das Wörterbuch enthält bereits 100 Einträge.");
    }
    if liste.iter().any(|e| gleich(&e.von, von)) {
        return Err("Für diesen erkannten Text besteht bereits eine Korrektur.");
    }
    liste.push(Korrektur { id: crate::verlauf::kennung(), von: von.into(), nach: nach.into() });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn liste(paare: &[(&str, &str)]) -> Vec<Korrektur> {
        let mut l = Vec::new();
        for (a, b) in paare {
            anlegen(&mut l, a, b).unwrap();
        }
        l
    }

    #[test]
    fn nur_ganze_woerter_und_laengere_zuerst() {
        let l = liste(&[("welum", "Vellum"), ("pj labs", "PJ Labs"), ("labs", "Labor"), ("Vellum", "falsch")]);
        assert_eq!(anwenden(&l, "Welum von pj LABS, nicht Welums. labs!"), "Vellum von PJ Labs, nicht Welums. Labor!");
        assert_eq!(anwenden(&liste(&[("über", "ueber")]), "Über, hinüber, ÜBER"), "ueber, hinüber, ueber");
        assert_eq!(anwenden(&l, ""), "");
    }

    #[test]
    fn prueft_eingaben() {
        let mut l = liste(&[("Größe", "x")]);
        assert!(anlegen(&mut l, " größe ", "y").is_err());
        assert!(anlegen(&mut l, "a\nb", "y").is_err());
        assert!(anlegen(&mut l, "  ", "y").is_err());
        assert_eq!(l.len(), 1);
    }
}
