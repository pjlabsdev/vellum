//! „Markierten Text korrigieren“: was erlaubt ist, wann eine Korrektur zu weit geht und wie sie ins Feld kommt.
//! Im Zweifel bleibt der Text, wie er ist.
use crate::live::{Stand, Zielfeld, nur_text};
use crate::rechtschreibung::{self, Umfeld, satzende, umbruch};
use crate::zaehmen::zaehmen;
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

/// Längere Auswahlen verändert das Modell nicht mehr verlässlich.
pub const HOECHSTENS: usize = 2000;
/// Stücke je Anfrage samt Aufforderung und Endezeichen. Mit kurzen Anfragen wurde das Modell trainiert.
const JE_ANFRAGE: usize = 80;

#[derive(Clone, Debug, PartialEq)]
pub enum Ausgang {
    Laeuft,
    Ersetzt,
    /// Geschrieben, aber das Feld bestätigt es nicht. Es wird nie ein zweites Mal gesendet.
    Unbestaetigt,
    Unveraendert,
    /// Das Modell wollte mehr ändern, als eine Korrektur darf.
    Verworfen,
    NichtsMarkiert,
    ZuLang,
    OhneModell(Option<String>),
    OhneFreigabe,
    KeinFeld,
    /// Ein Umbruch könnte im Webeditor die Nachricht abschicken.
    MehrereZeilen,
    /// Text, Auswahl oder Fokus haben sich inzwischen geändert.
    Ueberholt,
}

impl Ausgang {
    /// Meldung für das Fenster; `None`, wenn alles gut ist.
    pub fn hinweis(&self) -> Option<String> {
        Some(match self {
            Self::Laeuft | Self::Ersetzt | Self::Unveraendert => return None,
            Self::Unbestaetigt => "Ob die Korrektur im Zielfeld ankam, ließ sich nicht prüfen.".into(),
            Self::Verworfen => "Die Korrektur hätte den Inhalt verändert und wurde verworfen. Dein Text ist unberührt.".into(),
            Self::NichtsMarkiert => "Markiere zuerst den Text, den Vellum korrigieren soll.".into(),
            Self::ZuLang => format!("Markiere höchstens {HOECHSTENS} Zeichen."),
            Self::OhneModell(None) => "Das Korrekturmodell fehlt. Laden kannst du es in Vellum unter „Modelle“.".into(),
            Self::OhneModell(Some(e)) => format!("Das Korrekturmodell lässt sich nicht laden: {e}"),
            Self::OhneFreigabe => "Zum Korrigieren fehlt die Freigabe. Klick im Vellum-Menü auf „Einfügen“.".into(),
            Self::KeinFeld => "Kein Textfeld ausgewählt. Setze den Cursor in ein Textfeld und markiere dort den Text.".into(),
            Self::MehrereZeilen => "In Webseiten korrigiert Vellum nur innerhalb einer Zeile. Markiere sie einzeln.".into(),
            Self::Ueberholt => "Text oder Auswahl haben sich während der Korrektur geändert. Es wurde nichts ersetzt.".into(),
        })
    }
}

// -------------------------------------------------------------------- Plausibilität

fn worte(t: &str) -> Vec<String> {
    t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

fn saetze(t: &str) -> usize {
    t.split(|c| satzende(c) || umbruch(c)).filter(|s| !s.trim().is_empty()).count()
}

const EINHEITEN: [&str; 28] = [
    "mg", "g", "kg", "µg", "μg", "mcg", "ml", "l", "cl", "dl", "mm", "cm", "m", "km", "mmol", "mol", "iu", "ie", "bpm", "hz", "khz", "mhz", "ghz", "mb", "gb", "tb", "prozent",
    "promille",
];

/// Was eine Korrektur nie verändern darf: Zahlen, ihre Einheiten, Zeichen wie % und €, Verneinungen.
fn festes(t: &str) -> [Vec<String>; 4] {
    let w = worte(t);
    let zahl = |w: &str| w.contains(char::is_numeric);
    [
        w.iter().filter(|w| zahl(w)).cloned().collect(),
        w.windows(2).filter(|p| zahl(&p[0]) && EINHEITEN.contains(&p[1].as_str())).map(|p| p.join(" ")).collect(),
        t.chars().filter(|c| "%‰€$£".contains(*c)).map(String::from).collect(),
        w.into_iter().filter(|w| ["nicht", "nie", "niemals", "ohne", "weder", "noch", "nein", "ja"].contains(&w.as_str()) || w.starts_with("kein")).collect(),
    ]
}

/// Ist `neu` eine Korrektur von `alt` und kein anderer Text? Das Modell hat schon frei Erfundenes angehängt
/// („.Hurry Harry.“) und Wörter mit Umlaut zerlegt („Ölgemälde“ zu „Ägemälde“).
pub fn plausibel(neu: &str, alt: &str) -> bool {
    let neu = neu.trim();
    let (zeichen_neu, zeichen_alt) = (neu.chars().count(), alt.chars().count());
    let anzahl = |t: &str| t.split_whitespace().count();
    let (n, a) = (anzahl(neu), anzahl(alt));
    if neu.is_empty() || saetze(neu) != saetze(alt) || festes(neu) != festes(alt) || zeichen_neu as f64 > zeichen_alt as f64 * 1.35 || a > n + 2 || n > a + (a / 4).max(2) {
        return false;
    }
    let (worte_neu, worte_alt) = (worte(neu), worte(alt));
    if worte_alt.iter().any(|w| w.contains(['ä', 'ö', 'ü']) && !worte_neu.contains(w)) {
        return false;
    }
    let mut uebrig: HashMap<&str, usize> = HashMap::new();
    worte_alt.iter().for_each(|w| *uebrig.entry(w).or_default() += 1);
    let gemeinsam = worte_neu.iter().filter(|w| uebrig.get_mut(w.as_str()).is_some_and(|z| *z > 0 && { *z -= 1; true })).count();
    let noetig = match worte_alt.len() {
        0 | 1 => 0,
        2..5 => 1,
        l => l.div_ceil(2),
    };
    gemeinsam >= noetig
}

// -------------------------------------------------------------------- Ablauf

/// Zerlegt in Anfragen von höchstens `JE_ANFRAGE` Stücken, möglichst an Satzenden, immer an Zeilenumbrüchen: Das Modell
/// kennt keine und würde sie verschlucken. Liefert Text und den Leerraum danach. `None`, wenn ein Wort allein zu lang ist.
fn anfragen<'a>(text: &'a str, stuecke: &dyn Fn(&str) -> usize) -> Option<Vec<(&'a str, &'a str)>> {
    // Byte-Grenzen der Wörter; dazwischen liegt nur Leerraum.
    let mut worte = Vec::new();
    let mut ab = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (ab, c.is_whitespace()) {
            (None, false) => ab = Some(i),
            (Some(a), true) => {
                worte.push((a, i));
                ab = None;
            }
            _ => {}
        }
    }
    let mut aus: Vec<(usize, usize)> = Vec::new();
    let mut offen: Option<(usize, usize)> = None;
    for (i, &(a, b)) in worte.iter().enumerate() {
        if stuecke(&text[a..b]) > JE_ANFRAGE {
            return None;
        }
        let bisher = match offen {
            Some((von, bis)) if stuecke(&text[von..b]) > JE_ANFRAGE => {
                aus.push((von, bis));
                a
            }
            Some((von, _)) => von,
            None => a,
        };
        let naechstes = worte.get(i + 1).map_or(text.len(), |w| w.0);
        // Sehr kurze Sätze bleiben zusammen, damit das Modell Zusammenhang sieht.
        let satz = text[a..b].ends_with(satzende) && stuecke(&text[bisher..b]) >= 16;
        offen = if satz || text[b..naechstes].contains(umbruch) {
            aus.push((bisher, b));
            None
        } else {
            Some((bisher, b))
        };
    }
    aus.extend(offen);
    let enden: Vec<usize> = aus.iter().skip(1).map(|s| s.0).chain([text.len()]).collect();
    Some(aus.iter().zip(enden).map(|(&(a, b), e)| (&text[a..b], &text[b..e])).collect())
}

/// Das Modell, so weit der Ablauf es kennen muss.
pub trait Verbesserer {
    /// Stücke, die eine Anfrage mit diesem Text hat.
    fn stuecke(&self, text: &str) -> usize;
    /// `None`, wenn das Modell nicht zu Ende kam oder ein Zeichen verloren hat.
    fn verbessern(&self, text: &str) -> Result<Option<String>, String>;
}

/// Die Auswahl. Leerraum an ihrem Rand (`vorn`, `hinten`) bleibt, wie er ist.
struct Teile {
    vorn: String,
    kern: String,
    hinten: String,
    umfeld: Umfeld,
}

fn teilen(s: &Stand) -> Result<Teile, Ausgang> {
    let gewaehlt = s.text.get(s.ab..s.ab + s.laenge).ok_or(Ausgang::KeinFeld)?;
    let t = String::from_utf16(gewaehlt).map_err(|_| Ausgang::KeinFeld)?;
    if t.trim().is_empty() {
        return Err(Ausgang::NichtsMarkiert);
    }
    if t.chars().count() > HOECHSTENS {
        return Err(Ausgang::ZuLang);
    }
    let vorn = t[..t.len() - t.trim_start().len()].to_string();
    let hinten = t[t.trim_end().len()..].to_string();
    let davor = String::from_utf16_lossy(&s.text[..s.ab]) + &vorn;
    let danach = hinten.clone() + &String::from_utf16_lossy(&s.text[s.ab + s.laenge..]);
    // Klammern und Anführungszeichen vor dem Text sagen nichts über den Satz.
    let v = davor.trim_end_matches([' ', '\t', '(', '„', '"', '»', '‚']).chars().next_back();
    let h = danach.trim_start_matches([' ', '\t']).chars().next();
    let umfeld = Umfeld { satzanfang: v.is_none_or(|c| satzende(c) || umbruch(c)), satzende: h.is_none_or(umbruch) };
    Ok(Teile { kern: t.trim().into(), vorn, hinten, umfeld })
}

/// Korrigiert `kern` und prüft das Ergebnis Stück für Stück und im Ganzen.
fn korrigieren(kern: &str, u: Umfeld, m: &dyn Verbesserer) -> Result<String, Ausgang> {
    // Zusammengesetzte Zeichen: Das Modell kennt „ö“ nur als ein Zeichen, macOS liefert mitunter zwei.
    let alt: String = kern.nfc().collect();
    let teile = anfragen(&alt, &|t| m.stuecke(t)).ok_or(Ausgang::Verworfen)?;
    let mut neu = String::new();
    for (i, (t, abstand)) in teile.iter().enumerate() {
        let mut v = m.verbessern(t).map_err(|e| Ausgang::OhneModell(Some(e)))?.ok_or(Ausgang::Verworfen)?;
        v = zaehmen(&v, t);
        if !plausibel(&v, t) {
            return Err(Ausgang::Verworfen);
        }
        // Das Modell schließt jede Anfrage gern mit einem Punkt ab, auch wenn der Satz dahinter weitergeht.
        let geht_weiter = i + 1 < teile.len() || !u.satzende;
        if geht_weiter && v.ends_with('.') && !t.ends_with(satzende) {
            v.pop();
        }
        neu.push_str(&v);
        neu.push_str(abstand);
    }
    let neu = rechtschreibung::anwenden(&neu, u);
    match () {
        _ if neu == alt => Err(Ausgang::Unveraendert),
        _ if !plausibel(&neu, &alt) => Err(Ausgang::Verworfen),
        _ => Ok(neu),
    }
}

/// Korrigiert einen ganzen Text, etwa ein Diktat. Geht die Korrektur schief oder zu weit, bleibt er, wie er ist.
pub fn ganzer_text(text: &str, m: &dyn Verbesserer) -> String {
    korrigieren(text.trim(), Umfeld { satzanfang: true, satzende: true }, m).unwrap_or_else(|_| text.into())
}

/// Woran die Korrektur scheitert, bevor überhaupt ein Modell geladen ist.
pub fn vorab<F: Zielfeld>(feld: &mut F) -> Option<Ausgang> {
    let Some(s) = feld.lesen() else { return Some(Ausgang::KeinFeld) };
    match teilen(&s) {
        Ok(t) if !feld.mehrzeilig() && [&t.vorn, &t.kern, &t.hinten].iter().any(|t| t.contains(umbruch)) => Some(Ausgang::MehrereZeilen),
        r => r.err(),
    }
}

/// Korrigiert die Auswahl in `feld`. Vorher muss `vorab` ohne Befund geblieben sein. `stoeren` meldet, ob inzwischen etwas Wichtigeres läuft, etwa ein Diktat.
pub fn ausfuehren<F: Zielfeld>(feld: &mut F, m: &dyn Verbesserer, stoeren: impl Fn() -> bool) -> Ausgang {
    let Some(vorher) = feld.lesen() else { return Ausgang::KeinFeld };
    let neu = match teilen(&vorher).and_then(|t| Ok(t.vorn + &korrigieren(&t.kern, t.umfeld, m)? + &t.hinten)) {
        Ok(t) => t,
        Err(a) => return a,
    };
    if stoeren() || feld.lesen().as_ref() != Some(&vorher) {
        return Ausgang::Ueberholt;
    }
    let einheiten: Vec<u16> = neu.encode_utf16().collect();
    let mut soll = vorher.text.clone();
    soll.splice(vorher.ab..vorher.ab + vorher.laenge, einheiten.iter().copied());
    let soll = Stand { text: soll, ab: vorher.ab + einheiten.len(), laenge: 0 };
    if feld.schreiben(&neu, &soll).is_err() {
        return Ausgang::Unbestaetigt;
    }
    // Manche Felder lassen den eingesetzten Text markiert; entscheidend ist der Text.
    match feld.lesen() {
        Some(s) if s.text == soll.text || feld.platzhalter_moeglich() && s == nur_text(&neu) => Ausgang::Ersetzt,
        _ => Ausgang::Unbestaetigt,
    }
}

#[cfg(test)]
#[path = "auswahl_tests.rs"]
mod tests;
