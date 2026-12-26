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

/// Ein Eintrag braucht auf beiden Seiten einen kurzen Text ohne Umbruch.
fn gut(t: &str) -> bool {
    !t.is_empty() && t.chars().count() <= LAENGE && !t.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
}

/// Bleibt `von` leer, ist es ein Wort, auf das Vellum beim Zuhören achten soll.
pub fn anlegen(liste: &mut Vec<Korrektur>, von: &str, nach: &str) -> Result<(), &'static str> {
    let (von, nach) = (von.trim(), nach.trim());
    let von = if von.is_empty() { nach } else { von };
    if !gut(von) || !gut(nach) {
        return Err("Bitte gib das Wort ein, wie es geschrieben wird, in einer Zeile und mit höchstens 200 Zeichen.");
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

/// Stellt einen entfernten Eintrag an seinen alten Platz, außer er wurde inzwischen neu angelegt oder das Wörterbuch ist voll.
pub fn zurueckholen(liste: &mut Vec<Korrektur>, ort: usize, k: Korrektur) {
    if liste.len() < HOECHSTENS && liste.iter().all(|e| !gleich(&e.von, &k.von)) {
        liste.insert(ort.min(liste.len()), k);
    }
}

// ---------------------------------------------------------------- Ausgeben und einlesen

const KOPF: [&str; 2] = ["Erkannt", "Geschrieben"];

/// Das Wörterbuch als CSV-Tabelle, wie Numbers und ein deutsches Excel sie öffnen: Strichpunkte, und vorn die Marke, an der Excel UTF-8 erkennt.
pub fn als_tabelle(liste: &[Korrektur]) -> String {
    let feld = |t: &str| if t.contains([';', ',', '\t', '"', '\n', '\r']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.into() };
    let mut aus = format!("\u{FEFF}{};{}\r\n", KOPF[0], KOPF[1]);
    for e in liste {
        aus.push_str(&format!("{};{}\r\n", feld(&e.von), feld(&e.nach)));
    }
    aus
}

/// Was beim Einlesen aus den Zeilen der Datei wurde.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Eingelesen {
    pub neu: usize,
    /// Genau so schon da.
    pub gleich: usize,
    /// Für den erkannten Text gilt schon eine andere Schreibweise. Sie bleibt.
    pub anders: usize,
    /// Keine zwei brauchbaren Spalten.
    pub unbrauchbar: usize,
    /// Kein Platz mehr im Wörterbuch.
    pub zu_viel: usize,
}

impl Eingelesen {
    /// Überschrift und Erklärung für den Hinweis danach.
    pub fn worte(&self) -> (String, String) {
        let titel = match self.neu {
            0 => "Keine neuen Einträge".into(),
            1 => "1 Eintrag übernommen".into(),
            n => format!("{n} Einträge übernommen"),
        };
        let satz = |n: usize, einer: &str, viele: &str| match n {
            0 => None,
            1 => Some(einer.to_string()),
            n => Some(format!("{n} {viele}")),
        };
        let saetze = [
            satz(self.gleich, "1 Eintrag war schon da.", "Einträge waren schon da."),
            satz(self.anders, "1 Eintrag hat hier schon eine andere Schreibweise. Sie bleibt.", "Einträge haben hier schon eine andere Schreibweise. Sie bleibt."),
            satz(self.zu_viel, "1 Eintrag hatte keinen Platz mehr, höchstens 100 sind möglich.", "Einträge hatten keinen Platz mehr, höchstens 100 sind möglich."),
            satz(self.unbrauchbar, "1 Zeile war unbrauchbar und wurde ausgelassen.", "Zeilen waren unbrauchbar und wurden ausgelassen."),
        ];
        (titel, saetze.into_iter().flatten().collect::<Vec<_>>().join("\n"))
    }
}

/// Text einer Datei in UTF-8 oder, mit Marke am Anfang, in UTF-16 („Unicode-Text“ aus Excel).
fn entziffern(roh: &[u8]) -> Option<String> {
    let breit = |rest: &[u8], zahl: fn([u8; 2]) -> u16| {
        let (paare, uebrig) = rest.as_chunks::<2>();
        String::from_utf16(&paare.iter().map(|p| zahl(*p)).collect::<Vec<_>>()).ok().filter(|_| uebrig.is_empty())
    };
    match roh {
        [0xFF, 0xFE, rest @ ..] => breit(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => breit(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] | rest => String::from_utf8(rest.to_vec()).ok(),
    }
}

/// Zerlegt eine CSV-Tabelle in Zeilen und Felder. In Anführungszeichen darf alles stehen, ein doppeltes meint das Zeichen selbst.
fn zeilen(text: &str) -> Vec<Vec<String>> {
    // Was die erste Zeile trennt, trennt alle: Strichpunkt, sonst Tabulator, sonst Komma.
    let mut drin = false;
    let erste: String = text.trim_start().chars().take_while(|c| {
        drin ^= *c == '"';
        drin || !matches!(c, '\n' | '\r')
    }).collect();
    let frei: String = erste.split('"').step_by(2).collect();
    let trenner = [';', '\t'].into_iter().find(|t| frei.contains(*t)).unwrap_or(',');

    let (mut alle, mut zeile, mut feld, mut drin) = (Vec::new(), Vec::new(), String::new(), false);
    let mut z = text.chars().peekable();
    while let Some(c) = z.next() {
        match c {
            '"' if drin && z.peek() == Some(&'"') => feld.extend(z.next()),
            '"' if drin => drin = false,
            _ if drin => feld.push(c),
            '"' if feld.trim().is_empty() => (drin, feld) = (true, String::new()),
            '\n' | '\r' => {
                zeile.push(std::mem::take(&mut feld));
                alle.push(std::mem::take(&mut zeile));
            }
            _ if c == trenner => zeile.push(std::mem::take(&mut feld)),
            _ => feld.push(c),
        }
    }
    zeile.push(feld);
    alle.push(zeile);
    alle.retain(|z| z.iter().any(|f| !f.trim().is_empty()));
    alle
}

/// Ergänzt das Wörterbuch um die Einträge einer Tabelle. Was schon da ist, bleibt unverändert.
pub fn einlesen(liste: &mut Vec<Korrektur>, roh: &[u8]) -> Result<Eingelesen, &'static str> {
    let text = entziffern(roh).ok_or("Die Datei ist kein Text in UTF-8. Sichere sie in Excel als „CSV UTF-8“ oder exportiere sie aus Numbers als CSV.")?;
    let mut e = Eingelesen::default();
    for (i, z) in zeilen(&text).iter().enumerate() {
        let (von, nach) = (z[0].trim(), z.get(1).map_or("", |f| f.trim()));
        if i == 0 && gleich(von, KOPF[0]) && gleich(nach, KOPF[1]) {
            continue;
        }
        if !gut(von) || !gut(nach) || z.iter().skip(2).any(|f| !f.trim().is_empty()) {
            e.unbrauchbar += 1;
        } else if let Some(da) = liste.iter().find(|k| gleich(&k.von, von)) {
            *if da.nach == nach { &mut e.gleich } else { &mut e.anders } += 1;
        } else if anlegen(liste, von, nach).is_ok() {
            e.neu += 1;
        } else {
            e.zu_viel += 1;
        }
    }
    if e == (Eingelesen { unbrauchbar: e.unbrauchbar, ..Default::default() }) {
        return Err("In der Datei stehen keine Einträge. Vellum erwartet zwei Spalten: was es versteht und wie es geschrieben sein soll.");
    }
    Ok(e)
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
    fn entferntes_kommt_an_seinen_platz_zurueck() {
        let mut l = Vec::new();
        ["a", "b", "c"].iter().for_each(|w| anlegen(&mut l, w, "x").unwrap());
        let vorher = l.clone();
        let b = l.remove(1);
        zurueckholen(&mut l, 1, b.clone());
        assert_eq!(l, vorher);
        l.remove(1);
        anlegen(&mut l, "B", "neu").unwrap();
        zurueckholen(&mut l, 1, b);
        assert_eq!(l.iter().map(|e| e.von.as_str()).collect::<Vec<_>>(), ["a", "c", "B"]);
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
        assert!(anlegen(&mut l, "  ", " ").is_err());
        assert_eq!(l.len(), 1);
        // Nur ein Wort, ohne zu wissen, was Vellum stattdessen versteht.
        anlegen(&mut l, "", "Vellum").unwrap();
        assert_eq!(anwenden(&l, "Das ist vellum."), "Das ist Vellum.");
    }

    fn paare(l: &[Korrektur]) -> Vec<(&str, &str)> {
        l.iter().map(|k| (k.von.as_str(), k.nach.as_str())).collect()
    }

    #[test]
    fn tabelle_hin_und_zurueck() {
        let l = liste(&[("welum", "Vellum"), ("a; b", "sagt \"ja\", oder"), ("\"", "=1+1"), ("tab\tdrin", "👩‍👧 ß")]);
        let t = als_tabelle(&l);
        assert!(t.starts_with("\u{FEFF}Erkannt;Geschrieben\r\nwelum;Vellum\r\n"));
        let mut neu = Vec::new();
        assert_eq!(einlesen(&mut neu, t.as_bytes()), Ok(Eingelesen { neu: 4, ..Default::default() }));
        assert_eq!(paare(&neu), paare(&l));
        // Ein zweites Mal ändert nichts.
        assert_eq!(einlesen(&mut neu, t.as_bytes()), Ok(Eingelesen { gleich: 4, ..Default::default() }));
        assert_eq!(paare(&neu), paare(&l));
        assert!(einlesen(&mut neu, als_tabelle(&[]).as_bytes()).is_err());
    }

    #[test]
    fn einlesen_behaelt_vorhandenes() {
        let mut l = liste(&[("welum", "Vellum")]);
        let e = einlesen(&mut l, "WELUM;Velum\n\ntor bar;TorBar;\nallein\na;b;c\n;x\n\"zwei\nZeilen\";x\n".as_bytes()).unwrap();
        assert_eq!(e, Eingelesen { neu: 1, anders: 1, unbrauchbar: 4, ..Default::default() });
        assert_eq!(paare(&l), [("welum", "Vellum"), ("tor bar", "TorBar")]);
        let viele: String = (0..150).map(|i| format!("w{i};x\n")).collect();
        assert_eq!(einlesen(&mut l, viele.as_bytes()), Ok(Eingelesen { neu: 98, zu_viel: 52, ..Default::default() }));
        assert_eq!(l.len(), HOECHSTENS);
    }

    #[test]
    fn liest_was_andere_programme_schreiben() {
        let lies = |roh: &[u8]| {
            let mut l = Vec::new();
            einlesen(&mut l, roh).map(|_| l.into_iter().map(|k| (k.von, k.nach)).collect::<Vec<_>>())
        };
        let soll = Ok(vec![("größe".to_string(), "Größe, neu".to_string()), ("b".into(), "c".into())]);
        assert_eq!(lies("größe,\"Größe, neu\"\nb,c".as_bytes()), soll);
        assert_eq!(lies("größe\tGröße, neu\rb\tc\r".as_bytes()), soll);
        assert_eq!(lies("ERKANNT;geschrieben\r\n \"größe\" ; Größe, neu\r\nb;c".as_bytes()), soll);
        let utf16 = "\u{FEFF}größe\tGröße, neu\r\nb\tc\r\n";
        assert_eq!(lies(&utf16.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()), soll);
        assert_eq!(lies(&utf16.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<_>>()), soll);
        assert!(lies(b"gr\xF6\xDFe;x").is_err());
        assert!(lies(b"\xFF\xFEa").is_err());
        assert!(lies(b"").is_err());
        assert!(lies(b"nur ein Satz").is_err());
    }

    #[test]
    fn hinweis_nennt_alles() {
        assert_eq!(Eingelesen { neu: 1, ..Default::default() }.worte(), ("1 Eintrag übernommen".into(), String::new()));
        let (titel, satz) = Eingelesen { neu: 12, gleich: 3, anders: 1, ..Default::default() }.worte();
        assert_eq!((titel.as_str(), satz.lines().count()), ("12 Einträge übernommen", 2));
        assert!(satz.starts_with("3 Einträge waren schon da."));
    }
}
