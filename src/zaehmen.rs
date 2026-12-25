//! Nimmt einzelne Wörter zurück, die das Korrekturmodell durch andere ersetzt hat. Es kennt viele Namen und Abkürzungen
//! nicht und schreibt dann etwas Bekanntes hin: „KI“ wurde zu „Öl“, „Kruger“ zu „Kreuzberg“.
//!
//! Wortfehler auf FLEURS dev und Prüfsatz (363 und 434 Texte): Texte mit künstlichen Tippfehlern 3,80 und 4,39 %, vom
//! Modell korrigiert 2,72 und 2,61 %, mit dieser Stufe 2,12 und 2,14 %. Fertige Diktate macht das Modell in jedem Fall
//! schlechter (4,61 zu 5,58 %, mit dieser Stufe 5,08 %). Deshalb korrigiert Vellum 2 nur auf Wunsch, nie jedes Diktat.
use std::ops::Range;

/// Wörter ohne Satzzeichen am Rand; Lage in Bytes.
fn worte(t: &str) -> Vec<Range<usize>> {
    let mut aus = Vec::new();
    let mut ab = None;
    for (i, c) in t.char_indices().chain([(t.len(), ' ')]) {
        match (ab, c.is_whitespace()) {
            (None, false) => ab = Some(i),
            (Some(a), true) => {
                let w = &t[a..i];
                let kern = w.trim_matches(|c: char| !c.is_alphanumeric());
                if !kern.is_empty() {
                    let von = a + w.find(kern).unwrap_or(0);
                    aus.push(von..von + kern.len());
                }
                ab = None;
            }
            _ => {}
        }
    }
    aus
}

/// Kleingeschrieben und Umlaute ausgeschrieben, damit „ueber“ und „über“ als gleich gelten.
fn grund(w: &str) -> Vec<char> {
    let mut aus = Vec::new();
    for c in w.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => aus.extend(['a', 'e']),
            'ö' => aus.extend(['o', 'e']),
            'ü' => aus.extend(['u', 'e']),
            'ß' => aus.extend(['s', 's']),
            c if c.is_alphanumeric() => aus.push(c),
            _ => {}
        }
    }
    aus
}

/// Zahl der Tippfehler zwischen zwei Wörtern; zwei vertauschte Nachbarn zählen als einer.
fn tippfehler(a: &[char], b: &[char]) -> usize {
    let mut z = vec![(0..=b.len()).collect::<Vec<_>>()];
    for i in 1..=a.len() {
        let mut n = vec![i];
        for j in 1..=b.len() {
            let mut w = (z[i - 1][j] + 1).min(n[j - 1] + 1).min(z[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                w = w.min(z[i - 2][j - 2] + 1);
            }
            n.push(w);
        }
        z.push(n);
    }
    z[a.len()][b.len()]
}

/// Darf aus `alt` das Wort `neu` werden?
fn erlaubt(alt: &str, neu: &str) -> bool {
    if alt == neu {
        return true;
    }
    // Abkürzungen und Eigennamen mit Großbuchstaben im Wort wie KI, WHO, iPhone, dazu „und/oder“.
    if alt.chars().skip(1).any(|c| c.is_uppercase() || c == '/') {
        return false;
    }
    let (a, n) = (grund(alt), grund(neu));
    let fehler = tippfehler(&a, &n);
    // Kleine Wörter beugt die Korrektur zu Recht auch stark („ist“ zu „sind“). Große sind oft Namen.
    let klein = alt.starts_with(char::is_lowercase) && neu.starts_with(char::is_lowercase);
    fehler <= if klein { (a.len() / 2).max(3) } else { (a.len() / 4).max(1) }
}

/// Paare gleicher Wörter in der richtigen Reihenfolge (längste gemeinsame Folge).
fn gleiche(a: &[Vec<char>], b: &[Vec<char>]) -> Vec<(usize, usize)> {
    let mut l = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            l[i][j] = if a[i] == b[j] { l[i + 1][j + 1] + 1 } else { l[i + 1][j].max(l[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut aus) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            aus.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if l[i + 1][j] >= l[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    aus
}

/// `neu` mit den Wörtern aus `alt`, wo die Korrektur zu weit ging. Satzzeichen bleiben, wie sie in `neu` stehen.
pub fn zaehmen(neu: &str, alt: &str) -> String {
    let (wa, wn) = (worte(alt), worte(neu));
    let kerne = |t: &str, w: &[Range<usize>]| w.iter().map(|r| grund(&t[r.clone()])).collect::<Vec<_>>();
    let mut paare = gleiche(&kerne(alt, &wa), &kerne(neu, &wn));
    paare.push((wa.len(), wn.len()));
    let mut aus = String::new();
    let mut bis = 0;
    let mut ersetzen = |ziel: Range<usize>, quelle: &str| {
        aus.push_str(&neu[bis..ziel.start]);
        aus.push_str(quelle);
        bis = ziel.end;
    };
    let (mut i, mut j) = (0, 0);
    for (pi, pj) in paare {
        if pi - i == pj - j {
            for (a, n) in wa[i..pi].iter().zip(&wn[j..pj]) {
                if !erlaubt(&alt[a.clone()], &neu[n.clone()]) {
                    ersetzen(n.clone(), &alt[a.clone()]);
                }
            }
        } else if pi > i && pj > j {
            // Getrennt oder zusammengeschrieben: im Ganzen vergleichen. Sonst muss jedes alte Wort noch zu erkennen sein.
            let (a, n) = (wa[i].start..wa[pi - 1].end, wn[j].start..wn[pj - 1].end);
            let wieder = |a: &Range<usize>| wn[j..pj].iter().any(|n| erlaubt(&alt[a.clone()], &neu[n.clone()]));
            if !erlaubt(&alt[a.clone()], &neu[n.clone()]) && !wa[i..pi].iter().all(wieder) {
                ersetzen(n, &alt[a]);
            }
        }
        if let (Some(a), Some(n)) = (wa.get(pi), wn.get(pj))
            && !erlaubt(&alt[a.clone()], &neu[n.clone()])
        {
            ersetzen(n.clone(), &alt[a.clone()]);
        }
        (i, j) = (pi + 1, pj + 1);
    }
    aus.push_str(&neu[bis..]);
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn behaelt_namen_und_laesst_korrekturen_durch() {
        let z = |alt: &str, neu: &str| zaehmen(neu, alt);
        assert_eq!(z("Forschung im Bereich KI umfasst viel", "Forschung im Bereich Öl umfasst viel."), "Forschung im Bereich KI umfasst viel.");
        assert_eq!(z("Der Kruger National Park KNP liegt dort", "Der Kreuzberg National Park Ölnui, liegt dort."), "Der Kruger National Park KNP, liegt dort.");
        assert_eq!(z("das ist flasch und wir ist da", "Das ist falsch, und wir sind da."), "Das ist falsch, und wir sind da.");
        assert_eq!(z("so das Holz teuer war", "sodass Holz teuer war"), "sodass Holz teuer war");
        assert_eq!(z("im Oldsland", "im Ausland."), "im Oldsland.");
        assert_eq!(z("er fuhr ueber die strasse", "Er fuhr über die Straße."), "Er fuhr über die Straße.");
        assert_eq!(z("meine KI hilft", "Meine Ki hilft."), "Meine KI hilft.");
        assert_eq!(z("wir gehen haus", "Wir gehen nach Hause."), "Wir gehen nach Hause.");
        assert_eq!(z("rot und/oder blau", "Rot undoder blau."), "Rot und/oder blau.");
        assert_eq!(z("", "a"), "a");
        assert_eq!(z("a", ""), "");
    }
}
