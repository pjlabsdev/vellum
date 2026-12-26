//! Gesprochene Satzzeichen: „Komma“, „Fragezeichen“, „Klammer auf“. Die Namen sind die der Diktierfunktion von Apple, dazu die üblichen
//! Kurzformen. Oft setzen die Modelle das Zeichen schon selbst, schreiben das Wort daneben oder beides: „Wie geht es dir? Fragezeichen.“
//!
//! Dieselben Wörter kommen auch im Satz vor. „Der wichtigste Punkt“, „ein großes Fragezeichen“ und „Punkt acht Uhr“ bleiben deshalb stehen.
use crate::befehle::{ZEICHEN, kern, satzende, trennen};
use Genus::{M, N, W};
use Zeichen::{Auf, Mitte, Schluss, Strich, Verbindend, Wort, Zu};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zeichen {
    /// Hängt am Wort davor.
    Schluss(&'static str),
    /// Hängt am Wort dahinter.
    Auf(&'static str),
    Zu(&'static str),
    /// Steht ohne Leerzeichen zwischen zwei Wörtern.
    Verbindend(&'static str),
    Strich,
    /// Steht für sich wie ein Wort.
    Wort(&'static str),
    /// Anführungszeichen ohne Angabe, ob es auf- oder zugeht.
    Mitte,
}

#[derive(Clone, Copy, PartialEq)]
enum Genus {
    M,
    W,
    N,
}

/// Längere Namen stehen vor kürzeren, die in ihnen stecken.
const NAMEN: &[(&str, Zeichen, Genus)] = &[
    ("fragezeichen", Schluss("?"), N),
    ("ausrufezeichen", Schluss("!"), N),
    ("ausrufungszeichen", Schluss("!"), N),
    ("rufzeichen", Schluss("!"), N),
    // So verhören sich die Modelle.
    ("aus rufezeichen", Schluss("!"), N),
    ("aus ufezeichen", Schluss("!"), N),
    ("doppelpunkt", Schluss(":"), M),
    ("semikolon", Schluss(";"), N),
    ("strichpunkt", Schluss(";"), M),
    ("auslassungspunkte", Schluss("…"), M),
    ("punkt punkt punkt", Schluss("…"), M),
    ("punkt", Schluss("."), M),
    ("komma", Schluss(","), N),
    ("beistrich", Schluss(","), M),
    ("gedankenstrich", Strich, M),
    ("geviertstrich", Strich, M),
    ("bindestrich", Verbindend("-"), M),
    ("binde strich", Verbindend("-"), M),
    ("umgekehrter schrägstrich", Verbindend("\\"), M),
    ("schrägstrich", Verbindend("/"), M),
    ("unterstrich", Verbindend("_"), M),
    ("apostroph", Verbindend("’"), M),
    ("at-zeichen", Verbindend("@"), N),
    ("atzeichen", Verbindend("@"), N),
    ("einzelnes anführungszeichen unten", Auf("‚"), N),
    ("einzelnes anführungszeichen oben", Zu("‘"), N),
    ("anführungszeichen unten", Auf("„"), N),
    ("anführungszeichen auf", Auf("„"), N),
    ("anführungszeichen oben", Zu("“"), N),
    ("anführungszeichen zu", Zu("“"), N),
    ("anführungszeichen ende", Zu("“"), N),
    ("anführungszeichen", Mitte, N),
    ("linke eckige klammer", Auf("["), W),
    ("rechte eckige klammer", Zu("]"), W),
    ("eckige klammer auf", Auf("["), W),
    ("eckige klammer zu", Zu("]"), W),
    ("linke geschweifte klammer", Auf("{"), W),
    ("rechte geschweifte klammer", Zu("}"), W),
    ("geschweifte klammer auf", Auf("{"), W),
    ("geschweifte klammer zu", Zu("}"), W),
    ("linke spitze klammer", Auf("<"), W),
    ("rechte spitze klammer", Zu(">"), W),
    ("spitze klammer auf", Auf("<"), W),
    ("spitze klammer zu", Zu(">"), W),
    ("linke klammer", Auf("("), W),
    ("rechte klammer", Zu(")"), W),
    ("klammer auf", Auf("("), W),
    ("klammer zu", Zu(")"), W),
    ("prozentzeichen", Zu("%"), N),
    ("gradzeichen", Zu("°"), N),
    ("eurozeichen", Wort("€"), N),
    ("dollarzeichen", Wort("$"), N),
    ("kaufmännisches und", Wort("&"), N),
    ("pluszeichen", Wort("+"), N),
    ("gleichheitszeichen", Wort("="), N),
];

/// Danach ist das Wort ein Hauptwort. „Das“ passt nicht zu „Punkt“: „Ich glaube das Punkt.“
const BEGLEITER: [&str; 34] = [
    "ein", "kein", "einem", "keinem", "dem", "des", "eines", "diesem", "dieses", "jedem", "jedes", "meinem", "deinem", "seinem", "ihrem", "unserem", "im", "am", "zum", "vom", "beim", "welchem", "welches",
    "viele", "mehrere", "keine", "irgendein", "irgendeinem", "ohne", "statt", "als", "per", "mein", "dein",
];
const NUR_M: [&str; 18] = ["sein", "ihr", "unser", "euer", "der", "den", "einen", "keinen", "dieser", "diesen", "jeder", "jeden", "meinen", "deinen", "seinen", "ihren", "unseren", "welcher"];
const NUR_W: [&str; 15] = ["die", "der", "eine", "einer", "keiner", "diese", "dieser", "jede", "jeder", "meine", "meiner", "seine", "seiner", "ihre", "welche"];
const NUR_N: [&str; 6] = ["den", "das", "die", "diese", "in", "alle"];
/// So beginnen Eigenschaftswörter, die gern davor stehen: „der nächste Punkt“, „mit großem Fragezeichen“.
const EIGENSCHAFT: [&str; 30] = [
    "groß", "klein", "nächst", "letzt", "erst", "zweit", "dritt", "viert", "fünft", "neu", "gut", "ander", "best", "wichtigst", "fehlend", "entscheidend", "wund", "tot", "rot", "dick", "fett", "schwarz", "offen", "halb", "stark", "schwach",
    "höchst", "tiefst", "einzeln", "folgend",
];
/// Und danach: „Komma setzen“.
const DANACH: [&str; 9] = ["setzen", "setzt", "gesetzt", "fehlt", "fehlen", "vergessen", "weglassen", "entfernen", "machen"];
/// Beginnt danach ein Satz so, war „Punkt“ das Zeichen, auch wenn das Modell keines setzt.
pub(crate) const SATZANFANG: [&str; 38] = [
    "ich", "du", "er", "sie", "es", "wir", "ihr", "das", "der", "die", "den", "dem", "ein", "eine", "dann", "danach", "und", "aber", "ja", "nein", "wenn", "bitte", "danke", "heute", "morgen", "jetzt", "hier", "wie", "was", "wer", "wo", "kannst",
    "können", "außerdem", "vielen", "mein", "unser", "liebe",
];
/// „Ich möchte einen haben Punkt.“ Alle anderen Wörter auf „-en“ gelten hinter „einen“ als Eigenschaftswort: „einen interessanten Punkt“.
const TUN: [&str; 14] = ["haben", "machen", "sehen", "kaufen", "geben", "nehmen", "bekommen", "kennen", "finden", "holen", "bringen", "helfen", "danken", "können"];
const ZAHLEN: [&str; 13] = ["null", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf"];

fn zahl(w: &str) -> bool {
    w.starts_with(|c: char| c.is_ascii_digit()) || ZAHLEN.contains(&kern(w).as_str())
}

/// Gebeugt und klein geschrieben oder am Satzanfang: „nächster“, aber nicht „richtig“.
pub(crate) fn eigenschaft(w: &str, anfang: bool) -> bool {
    if !anfang && !w.starts_with(char::is_lowercase) {
        return false;
    }
    let k = w.to_lowercase();
    ["es", "er", "en", "em", "e"].iter().filter_map(|e| k.strip_suffix(e)).any(|s| EIGENSCHAFT.contains(&s) || s.len() > 4 && (s.ends_with("ig") || s.ends_with("lich") || s.ends_with("igst") || s.ends_with("lichst")))
}

/// „Ein sehr interessanter Punkt“, „der springende Punkt“: ein gebeugtes Wort und davor der passende Begleiter.
fn gebeugt(w: &[String], i: usize, genus: Genus) -> bool {
    let v = &w[i - 1];
    if !v.starts_with(char::is_lowercase) {
        return false;
    }
    let en = v.ends_with("en") && !TUN.contains(&v.as_str()) && !v.starts_with("ge") && !v.starts_with("ver");
    for d in w[..i - 1].iter().rev().take(4) {
        if d.ends_with(ZEICHEN) {
            return false;
        }
        match (d.to_lowercase().as_str(), genus) {
            ("ein" | "kein" | "mein" | "dein" | "sein" | "ihr" | "unser", M) => return v.ends_with("er"),
            ("ein" | "kein" | "mein" | "dein" | "sein" | "ihr" | "unser", N) => return v.ends_with("es"),
            ("der" | "dieser" | "jeder", M) => return v.ends_with('e'),
            ("den" | "einen" | "keinen" | "diesen" | "jeden", M) | ("dem" | "einem" | "diesem" | "jedem" | "im" | "am" | "zum" | "vom" | "beim", M | N) => return en,
            // „Ich habe einen Termin morgen Punkt.“
            _ if d.starts_with(char::is_uppercase) => return false,
            _ => {}
        }
    }
    false
}

/// Ist das Zeichen hier ein gewöhnliches Wort im Satz?
fn hauptwort(w: &[String], i: usize, n: usize, z: Zeichen, genus: Genus) -> bool {
    // „Sie unterstrich das.“
    if trennen(&w[i]).0 == "unterstrich" {
        return true;
    }
    if !w[i + n - 1].ends_with(ZEICHEN) && w.get(i + n).is_some_and(|d| DANACH.contains(&trennen(d).0)) {
        return true;
    }
    let Some(v) = i.checked_sub(1).map(|v| w[v].as_str()) else { return false };
    let anfang = i == 1 || satzende(&w[i - 2]);
    let (k, satz) = (kern(v), trennen(v).1);
    let nur: &[&str] = match genus {
        M => &NUR_M,
        W => &NUR_W,
        N => &NUR_N,
    };
    let begleiter = |k: &str| BEGLEITER.contains(&k) || nur.contains(&k);
    // Hinter „ein,“ hat der Sprecher nur gestockt.
    if !satz.is_empty() {
        return satz == "," && ["ein", "eine", "einen", "einem", "kein", "keinen"].contains(&k.as_str());
    }
    let und = matches!(z, Schluss(_)) && ["und", "oder"].contains(&k.as_str());
    let mit = matches!(z, Verbindend(_) | Mitte | Wort(_)) && ["mit", "durch", "von"].contains(&k.as_str());
    und || mit || begleiter(&k) || eigenschaft(v, anfang) || gebeugt(w, i, genus) || zahl(v) && i > 1 && trennen(&w[i - 2]).1.is_empty() && ["die", "den", "alle"].contains(&kern(&w[i - 2]).as_str())
}

/// „Punkt“ und „Komma“ sind auch im Satz häufig, darum müssen sie abgesetzt sein oder an einer Stelle stehen, wo nur das Zeichen passt.
fn passt(w: &[String], i: usize, z: Zeichen) -> bool {
    let danach = w.get(i + 1);
    let abgesetzt = danach.is_none() || w[i].ends_with(ZEICHEN);
    match z {
        Schluss(".") => {
            // „Punkt für Punkt.“
            abgesetzt && !(i > 0 && w[i - 1] == "für")
                || danach.is_some_and(|d| {
                    let k = kern(d);
                    let gross = d.starts_with(char::is_uppercase);
                    (gross || i > 0 && satzende(&w[i - 1])) && SATZANFANG.contains(&k.as_str())
                })
                || danach.zip(w.get(i + 2)).is_some_and(|(a, b)| crate::befehle::ist_befehl(a, b))
        }
        // Zwischen zwei Zahlen gehört es zur Zahl, und „in null Komma nichts“ ist eine Redensart.
        Schluss(",") => !(i > 0 && kern(&w[i - 1]) == "null" && danach.is_some_and(|d| ["nichts", "nix"].contains(&kern(d).as_str()))) && !(i > 0 && zahl(&w[i - 1]) && w[i - 1].ends_with(|c: char| c.is_alphanumeric()) && danach.is_some_and(|d| zahl(d))),
        // „Ausrufezeichen werden im Deutschen oft verwendet.“
        Schluss(_) if !abgesetzt && (i == 0 || satzende(&w[i - 1])) => danach.is_none_or(|d| {
            d.starts_with(char::is_uppercase) || SATZANFANG.contains(&d.as_str()) || lesen(w, i + 1).is_some() || w.get(i + 2).is_some_and(|b| crate::befehle::ist_befehl(d, b))
        }),
        Mitte => abgesetzt || w.iter().filter(|w| kern(w) == "anführungszeichen").count() > 1,
        _ => true,
    }
}

/// Beginnt bei `w[i]` ein gesprochenes Zeichen? Dann welches und wie viele Wörter es umfasst.
pub fn lesen(w: &[String], i: usize) -> Option<(Zeichen, usize)> {
    let &(name, z, genus) = NAMEN.iter().find(|(name, ..)| beginnt(w, i, name) == Some(true))?;
    let n = name.split(' ').count();
    // Nach einem Zeichen ist das nächste nie ein Hauptwort: „Klammer zu Punkt“.
    let nach_zeichen = (1..=4.min(i)).any(|n| NAMEN.iter().any(|(name, ..)| name.split(' ').count() == n && beginnt(w, i - n, name) == Some(true)));
    ((nach_zeichen || !hauptwort(w, i, n, z, genus)) && passt(w, i + n - 1, z)).then_some((z, n))
}

/// Steht dort dieser Name? `Some(false)`, wenn der Text mittendrin aufhört.
fn beginnt(w: &[String], i: usize, name: &str) -> Option<bool> {
    let teile = name.split(' ').count();
    for (k, t) in name.split(' ').enumerate() {
        let Some(da) = w.get(i + k) else { return (k > 0).then_some(false) };
        let (wort, satz) = trennen(da);
        // Zwischen „Punkt, Punkt, Punkt“ darf etwas stehen, mitten in „Klammer auf“ nicht.
        if wort.to_lowercase() != t || k + 1 < teile && !satz.is_empty() && t != "punkt" {
            return None;
        }
    }
    Some(true)
}

/// Beim Mitschreiben: Könnte der Text hier mitten in einem Zeichen aufhören, oder ändert das nächste Wort noch, ob es eines ist?
pub fn unfertig(w: &[String], i: usize) -> bool {
    let letztes = i + 1 == w.len() && !w[i].ends_with(ZEICHEN);
    letztes && ["punkt", "komma"].contains(&kern(&w[i]).as_str()) && lesen(w, i).is_some()
        || !w[w.len() - 1].ends_with(ZEICHEN) && NAMEN.iter().any(|(name, z, genus)| !name.starts_with("punkt") && !name.starts_with("aus ") && beginnt(w, i, name) == Some(false) && !hauptwort(w, i, w.len() - i, *z, *genus))
}

/// Zerlegt, was die Modelle ohne Pause zusammenschreiben: „Milchkomma“, „Neubauklammer zu“, „5 Euro Zeichen“. Bei „Punkt“ geht das nicht,
/// dafür gibt es zu viele Wörter wie „Standpunkt“.
pub fn zerlegen(w: Vec<String>) -> Vec<String> {
    let mut aus: Vec<String> = Vec::with_capacity(w.len());
    let mut w = w.into_iter().peekable();
    while let Some(x) = w.next() {
        if x.to_lowercase().starts_with("punkt,punkt") {
            aus.extend(x.split_inclusive(',').map(String::from));
            continue;
        }
        let (wort, satz) = trennen(&x);
        let k = wort.to_lowercase();
        // „Hilfe.neuer Absatz“, „Milchneue Zeile“.
        let neu = w.peek().and_then(|n| match kern(n).as_str() {
            "zeile" => Some("neue"),
            "absatz" => Some("neuer"),
            _ => None,
        });
        if let Some(n) = neu.filter(|n| satz.is_empty() && k.len() == wort.len() && k.ends_with(n)).map(|n| wort.len() - n.len())
            && wort[..n].chars().count() > 2
            && !["brand", "nagel", "funkelnagel", "ganz"].contains(&&k[..n])
        {
            aus.push(wort[..n].into());
            aus.push(wort[n..].into());
            continue;
        }
        if ["zeichen", "zeichenpunkt"].contains(&k.as_str()) && let Some(v) = aus.last_mut() {
            if v.ends_with('%') {
                if k == "zeichen" {
                    v.push_str(satz);
                } else {
                    aus.push(format!("Punkt{satz}"));
                }
                continue;
            }
            let menge = |a: &[String]| a.len() > 1 && zahl(&a[a.len() - 2]);
            if v == "Euro" && menge(&aus) {
                aus.pop();
                aus.push(format!("Eurozeichen{satz}"));
                continue;
            }
        }
        let ende = ["komma", "gedankenstrich"].into_iter().find(|e| k.ends_with(e)).or_else(|| {
            let auf_zu = w.peek().is_some_and(|n| ["auf", "zu"].contains(&kern(n).as_str()));
            (auf_zu && satz.is_empty() && k.ends_with("klammer")).then_some("klammer")
        });
        let ende = ende.or_else(|| ["großpunkt", "zeichenpunkt"].contains(&k.as_str()).then_some("punkt"));
        // Kleinschreiben ändert bei manchen Buchstaben die Länge.
        let vorn = ende.filter(|_| k.len() == wort.len()).map(|e| wort.len() - e.len()).filter(|n| wort.is_char_boundary(*n) && wort[..*n].chars().count() > 2);
        let echt = ["dezimalkomma", "beikomma", "büroklammer", "wäscheklammer", "heftklammer", "zahnklammer", "wundklammer", "haarklammer"].contains(&k.as_str()) || wort.contains('-');
        match vorn.filter(|_| !echt) {
            Some(n) => {
                let vorn = &wort[..n];
                aus.push(if vorn == "Groß" { "groß".into() } else { vorn.into() });
                let mut e: Vec<char> = wort[n..].chars().collect();
                e[0] = e[0].to_ascii_uppercase();
                aus.push(e.into_iter().collect::<String>() + satz);
            }
            None => aus.push(x),
        }
    }
    aus
}
