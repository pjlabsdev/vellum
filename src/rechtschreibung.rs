//! Feste Regeln für Zeichensetzung, Abstände und Satzanfänge. Sie fügen nie Wörter hinzu und nehmen nie welche weg.
//! Grammatik und Satzbau sind Sache des Korrekturmodells.

/// Leiten eindeutig einen Nebensatz ein. Mehrdeutige wie „damit“, „während“ und „seitdem“ fehlen mit Absicht.
const NEBENSATZ: [&str; 12] = ["dass", "obwohl", "sodass", "bevor", "nachdem", "sobald", "sofern", "falls", "indem", "wohingegen", "zumal", "wobei"];
/// Bilden mit dem folgenden Bindewort einen Ausdruck („ohne dass“). Das Komma gehört davor, nicht dazwischen.
const VORSPANN: [&str; 10] = ["ohne", "statt", "anstatt", "außer", "ausser", "so", "als", "geschweige", "es", "sei"];
/// Nach dem Punkt dieser Abkürzungen beginnt kein Satz. Einzelne Buchstaben zählen immer als Abkürzung.
const KURZ: [&str; 23] = [
    "dr", "nr", "bzw", "ca", "evtl", "ggf", "usw", "etc", "vgl", "sog", "abs", "art", "bzgl", "inkl", "max", "min", "mio", "mrd", "jh", "tel", "str", "plz", "prof",
];

/// Wo der Text steht: Ein mitten aus dem Satz markiertes Stück bekommt weder großen Anfang noch Punkt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Umfeld {
    pub satzanfang: bool,
    pub satzende: bool,
}

pub fn umbruch(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

pub fn satzende(c: char) -> bool {
    matches!(c, '.' | '!' | '?')
}

pub fn anwenden(text: &str, u: Umfeld) -> String {
    let t = kommas(&satzanfaenge(&abstaende(text), u.satzanfang));
    match t.chars().next_back() {
        Some(c) if u.satzende && c.is_alphanumeric() => t + ".",
        _ => t,
    }
}

/// Ein Leerzeichen statt mehrerer, keines vor und eines nach Satzzeichen. Zeilenumbrüche bleiben.
fn abstaende(text: &str) -> String {
    let mut enger = String::new();
    let mut z = text.trim().chars().peekable();
    while let Some(c) = z.next() {
        let leer = |c: &char| *c == ' ' || *c == '\t';
        if umbruch(c) {
            enger.truncate(enger.trim_end_matches([' ', '\t']).len());
            enger.push(c);
            while z.next_if(leer).is_some() {}
        } else if leer(&c) {
            while z.next_if(leer).is_some() {}
            if z.peek().is_none_or(|n| !",;:!?.".contains(*n)) {
                enger.push(' ');
            }
        } else {
            enger.push(c);
        }
    }
    let (mut aus, mut davor) = (String::new(), None::<char>);
    let mut z = enger.chars().peekable();
    while let Some(c) = z.next() {
        aus.push(c);
        if let Some(n) = z.peek().filter(|n| ",;:!?".contains(c) && n.is_alphanumeric()) {
            // 3,5 und 10:30 bleiben zusammen.
            let zahl = matches!(c, ',' | ':') && davor.is_some_and(char::is_numeric) && n.is_numeric();
            if !zahl {
                aus.push(' ');
            }
        }
        davor = Some(c);
    }
    aus
}

fn satzanfaenge(text: &str, erster: bool) -> String {
    let (mut aus, mut wort) = (String::new(), String::new());
    let mut anfang = erster;
    for c in text.chars() {
        if c.is_alphabetic() {
            // Manche Zeichen werden beim Großschreiben zu mehreren (ﬀ zu FF); die bleiben, wie sie sind.
            let mut gross = c.to_uppercase();
            match (anfang && c.is_lowercase(), gross.next(), gross.next()) {
                (true, _, _) if c == 'ß' => aus.push('ẞ'),
                (true, Some(g), None) => aus.push(g),
                _ => aus.push(c),
            }
            anfang = false;
            wort.push(c);
            continue;
        }
        if umbruch(c) {
            // Eine neue Zeile beginnt nur nach einem Satzzeichen einen neuen Satz.
            anfang = aus.trim_end().chars().next_back().map_or(erster, satzende);
        } else if satzende(c) {
            let kurz = c == '.' && (wort.chars().count() == 1 || KURZ.contains(&wort.to_lowercase().as_str()));
            anfang = !kurz;
        } else if !",;:()[]\"'„“”»«‚‘’ ".contains(c) {
            anfang = false;
        }
        if !",;:()[]\"'„“”»«‚‘’".contains(c) {
            wort.clear();
        }
        aus.push(c);
    }
    aus
}

fn kommas(text: &str) -> String {
    let (mut aus, mut davor, mut wort) = (String::new(), String::new(), String::new());
    for (i, c) in text.char_indices() {
        if c.is_alphabetic() {
            wort.push(c);
        } else {
            if !wort.is_empty() {
                davor = std::mem::take(&mut wort).to_lowercase();
            }
            if c == ' ' && !davor.is_empty() && !aus.ends_with([',', ';', ':', '.', '!', '?']) {
                let rest = &text[i + 1..];
                let naechstes = rest[..rest.find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len())].to_lowercase();
                if NEBENSATZ.contains(&naechstes.as_str()) && !VORSPANN.contains(&davor.as_str()) {
                    aus.push(',');
                }
            }
        }
        aus.push(c);
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ganz(t: &str) -> String {
        anwenden(t, Umfeld { satzanfang: true, satzende: true })
    }

    /// Die Fälle aus den Tests von Vellum 1.
    #[test]
    fn wie_vellum_1() {
        for (ein, soll) in [
            ("Ich glaube dass du recht hast", "Ich glaube, dass du recht hast."),
            ("Er wartet nachdem sie angerufen hat", "Er wartet, nachdem sie angerufen hat."),
            ("Ich mag Äpfel und Birnen", "Ich mag Äpfel und Birnen."),
            ("Wir treffen uns wenn es passt", "Wir treffen uns wenn es passt."),
            ("Er schlief während des Films", "Er schlief während des Films."),
            ("Ich gehe ohne dass du es merkst", "Ich gehe ohne dass du es merkst."),
            ("Ich glaube; dass du recht hast", "Ich glaube; dass du recht hast."),
            ("hallo welt. wie geht es dir", "Hallo welt. Wie geht es dir."),
            ("er kam an! dann ging er", "Er kam an! Dann ging er."),
            ("hallo. ß ist ein buchstabe", "Hallo. ẞ ist ein buchstabe."),
            ("ﬀ ist eine ligatur", "ﬀ ist eine ligatur."),
            ("Wir treffen uns um 8 Uhr z. B. bei mir", "Wir treffen uns um 8 Uhr z. B. bei mir."),
            ("Es dauert ca. drei Stunden", "Es dauert ca. drei Stunden."),
            ("hallo,wie geht es dir", "Hallo, wie geht es dir."),
            ("das ist gut !", "Das ist gut!"),
            ("wir  sind  hier", "Wir sind hier."),
            ("hallo .", "Hallo."),
            ("wir treffen uns um 10:30 uhr", "Wir treffen uns um 10:30 uhr."),
            ("das kostet 3 ,50 euro", "Das kostet 3,50 euro."),
            ("das ist ein test?", "Das ist ein test?"),
            ("erster satz\nzweiter satz", "Erster satz\nzweiter satz."),
            ("erster absatz.\n\nzweiter absatz", "Erster absatz.\n\nZweiter absatz."),
            ("3,5 euro bitte", "3,5 euro bitte."),
            ("Das ist ein korrekter Satz.", "Das ist ein korrekter Satz."),
        ] {
            assert_eq!(ganz(ein), soll);
        }
    }

    #[test]
    fn mitten_im_satz() {
        let u = Umfeld { satzanfang: false, satzende: false };
        assert_eq!(anwenden("der brief  den ich", u), "der brief den ich");
        assert_eq!(anwenden("erst so. dann so", u), "erst so. Dann so");
        assert_eq!(ganz("„hallo“, sagte er"), "„Hallo“, sagte er.");
        assert_eq!(ganz(""), "");
    }
}
