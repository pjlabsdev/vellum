//! Gesprochene Zahlen als Ziffern. Beide Modelle schreiben sie meist schon selbst („null Komma eins neun null“ wird 0,190), aber nicht
//! immer, vor allem nicht nach Pausen zwischen den Ziffern. Hier kommt nach, was als Wort stehen blieb. Bis zwölf bleiben Zahlen ohne
//! Komma Wörter, wie es im Deutschen üblich ist: „zwei Autos“, „ein Haus“.

const EINER: [&str; 13] = ["null", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf"];
const ZEHNER: [(&str, u32); 8] = [("zwanzig", 20), ("dreißig", 30), ("vierzig", 40), ("fünfzig", 50), ("sechzig", 60), ("siebzig", 70), ("achtzig", 80), ("neunzig", 90)];
const ZEHN_UND: [(&str, u32); 7] = [("dreizehn", 13), ("vierzehn", 14), ("fünfzehn", 15), ("sechzehn", 16), ("siebzehn", 17), ("achtzehn", 18), ("neunzehn", 19)];

fn bis_99(w: &str) -> Option<u32> {
    let einer = |w: &str| if w == "ein" { Some(1) } else { EINER.iter().position(|e| *e == w).map(|n| n as u32) };
    if let Some(n) = einer(w).or_else(|| ZEHN_UND.iter().chain(&ZEHNER).find(|z| z.0 == w).map(|z| z.1)) {
        return Some(n);
    }
    let (wort, zehner) = ZEHNER.iter().find(|z| w.ends_with(z.0))?;
    einer(w.strip_suffix(wort)?.strip_suffix("und")?).filter(|n| (1..10).contains(n)).map(|n| zehner + n)
}

/// Teilt an „hundert“ oder „tausend“: davor die Menge, ohne Angabe eins, dahinter der Rest.
fn stufe(w: &str, wort: &str, wert: u32, vorn: fn(&str) -> Option<u32>, hinten: fn(&str) -> Option<u32>) -> Option<u32> {
    let (a, b) = w.split_once(wort)?;
    let a = if a.is_empty() { 1 } else { vorn(a).filter(|n| *n > 0)? };
    let b = b.strip_prefix("und").unwrap_or(b);
    Some(a * wert + if b.is_empty() { 0 } else { hinten(b).filter(|n| *n > 0)? })
}

fn bis_999(w: &str) -> Option<u32> {
    stufe(w, "hundert", 100, bis_99, bis_99).or_else(|| bis_99(w))
}

fn wert(w: &str) -> Option<u32> {
    let w = w.to_lowercase().replace("dreissig", "dreißig");
    // Das schnelle Modell mischt manchmal beides: „zweihundert.000“.
    if let Some(n) = w.strip_suffix(".000").and_then(bis_999) {
        return Some(1000 * n);
    }
    stufe(&w, "tausend", 1000, bis_999, bis_999).or_else(|| bis_999(&w))
}

/// Ab 10.000 mit Punkt, wie beide Modelle es meist schreiben.
fn ziffern(n: u32) -> String {
    if n < 10_000 { n.to_string() } else { format!("{}.{:03}", n / 1000, n % 1000) }
}

/// Das Wort und die Satzzeichen dahinter.
fn trennen(w: &str) -> (&str, &str) {
    w.split_at(w.trim_end_matches(['.', ',', ';', ':', '?', '!', '…']).len())
}

fn nur_ziffern(w: &str) -> bool {
    !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit())
}

/// Beginnt bei `w[0]` eine Kommazahl? Dann ihr Text und wie viele Wörter sie umfasst.
fn kommazahl(w: &[&str]) -> Option<(String, usize)> {
    let ganz = if nur_ziffern(w[0]) { w[0].to_string() } else { wert(w[0])?.to_string() };
    if !w.get(1)?.trim_end_matches(',').eq_ignore_ascii_case("komma") {
        return None;
    }
    let (mut nach, mut n) = (String::new(), 2);
    while let Some((k, satz)) = w.get(n).map(|w| trennen(w)) {
        // „ein“ zählt hinter dem Komma nicht: „eins Komma ein Haus“.
        let z = match wert(k).filter(|_| !k.eq_ignore_ascii_case("ein")) {
            Some(z) if z < 10 || nach.is_empty() => z.to_string(),
            None if nur_ziffern(k) => k.to_string(),
            _ => break,
        };
        // Hinter „neunzehn“ oder „190“ kommt keine Nachkommastelle mehr.
        let weiter = z.len() == 1 && satz.is_empty();
        nach += &z;
        n += 1;
        if !weiter {
            return Some((format!("{ganz},{nach}{satz}"), n));
        }
    }
    // „eins Komma zwei Komma drei“ ist eine Aufzählung mit diktierten Kommas.
    (!nach.is_empty() && !w.get(n).is_some_and(|w| w.eq_ignore_ascii_case("komma"))).then(|| (format!("{ganz},{nach}"), n))
}

/// Beginnt bei `w[0]` eine Zahl wie „zwei Millionen dreihunderttausend“? Dann ihr Text, sie umfasst drei Wörter. Ohne den Rest bleibt
/// „zwei Millionen“ stehen, das liest sich leichter als sieben Ziffern.
fn millionen(w: &[&str]) -> Option<String> {
    let [a, m, rest, ..] = w else { return None };
    if !["million", "millionen"].contains(&m.to_lowercase().as_str()) {
        return None;
    }
    let menge = if a.eq_ignore_ascii_case("eine") { 1 } else { a.parse().ok().or_else(|| wert(a))? };
    let (rest, satz) = trennen(rest);
    let rest = if nur_ziffern(&rest.replace('.', "")) { rest.replace('.', "").parse().ok()? } else { wert(rest)? };
    // Kleineres gehört eher zum nächsten Satzteil: „eine Million zwei Jahre später“.
    ((1..1000).contains(&menge) && (1000..1_000_000).contains(&rest)).then(|| format!("{menge}.{:03}.{:03}{satz}", rest / 1000, rest % 1000))
}

/// Beginnt bei `w[0]` ein Datum wie „dritten März“? Dann der Tag als „3.“, der Monat bleibt.
fn tag(w: &[&str]) -> Option<String> {
    const MONATE: [&str; 13] = ["januar", "jänner", "februar", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "dezember"];
    if !MONATE.contains(&trennen(w.get(1)?).0.to_lowercase().as_str()) {
        return None;
    }
    let k = w[0].to_lowercase();
    let stamm = ["te", "ten", "ter", "tes"].iter().find_map(|e| k.strip_suffix(e))?;
    let n = match stamm {
        "ers" => 1,
        "drit" => 3,
        "sieb" => 7,
        "ach" => 8,
        // Bis 19 endet das Wort auf „te“, darüber auf „ste“.
        s => bis_99(s).filter(|n| (2..20).contains(n)).or_else(|| bis_99(&s.strip_suffix('s')?.replace("dreissig", "dreißig")).filter(|n| (20..32).contains(n)))?,
    };
    Some(format!("{n}."))
}

/// „14.30 Uhr“ schreibt das schnelle Modell, „14:30 Uhr“ das genaue. Mit einer Schreibweise springt der Text am Ende nicht um.
fn uhrzeit(w: &[&str]) -> Option<String> {
    let (h, m) = w[0].split_once('.')?;
    let passt = nur_ziffern(h) && h.len() < 3 && nur_ziffern(m) && m.len() == 2 && h.parse::<u32>().ok()? < 25 && m.parse::<u32>().ok()? < 60;
    (passt && trennen(w.get(1)?).0 == "Uhr").then(|| format!("{h}:{m}"))
}

/// „acht Uhr dreißig“ wird 8:30 Uhr und „drei Euro fünfzig“ 3,50 Euro. Sonst stünde nur die zweite Zahl als Ziffern da. Folgt ein
/// Hauptwort, zählt die Zahl dazu: „um acht Uhr 30 Leute“, „drei Euro 50 Cent“.
fn uhr_und_euro(w: &[&str]) -> Option<String> {
    let [a, mitte, b, rest @ ..] = w else { return None };
    let (trenner, bis) = match *mitte {
        "Uhr" => (':', (24, 59)),
        "Euro" => (',', (999, 99)),
        _ => return None,
    };
    let zahl = |w: &str| if nur_ziffern(w) { w.parse().ok() } else { wert(w) };
    let (b, satz) = trennen(b);
    let (vorn, hinten) = (zahl(a)?, zahl(b)?);
    let gehoert_weiter = satz.is_empty() && rest.first().is_some_and(|r| r.starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit()));
    (vorn <= bis.0 && (10..=bis.1).contains(&hinten) && !gehoert_weiter).then(|| format!("{vorn}{trenner}{hinten} {mitte}{satz}"))
}

/// Gesagt wurde „Prozent“, und so schreibt es das schnelle Modell. Das genaue macht daraus „8%“, dann spränge der Text am Ende um.
fn prozent(w: &str, davor: Option<&String>) -> Option<String> {
    let (k, satz) = trennen(w);
    let zahl = |z: &str| z.starts_with(|c: char| c.is_ascii_digit()) && z.chars().all(|c| c.is_ascii_digit() || ".,-–".contains(c));
    match k.strip_suffix('%')? {
        "" => davor.is_some_and(|d| zahl(d)).then(|| format!("Prozent{satz}")),
        z => zahl(z).then(|| format!("{z} Prozent{satz}")),
    }
}

/// `VELLUM_ZAHLEN=0` lässt alles, wie das Modell es schreibt.
pub fn schreiben(text: &str) -> String {
    if std::env::var_os("VELLUM_ZAHLEN").is_some_and(|w| w == "0") {
        return text.into();
    }
    let w: Vec<&str> = text.split(' ').collect();
    let (mut aus, mut i) = (Vec::with_capacity(w.len()), 0);
    while i < w.len() {
        let in_aufzaehlung = i > 0 && w[i - 1].eq_ignore_ascii_case("komma");
        if let Some((z, n)) = kommazahl(&w[i..]).filter(|_| !in_aufzaehlung) {
            aus.push(z);
            i += n;
            continue;
        }
        if let Some(z) = millionen(&w[i..]).or_else(|| uhr_und_euro(&w[i..])) {
            aus.push(z);
            i += 3;
            continue;
        }
        // „im ersten Mai nach der Wahl“ meint keinen Tag.
        let zaehlt = i > 0 && w[i - 1].eq_ignore_ascii_case("im");
        if let Some(z) = tag(&w[i..]).filter(|_| !zaehlt).or_else(|| uhrzeit(&w[i..])) {
            aus.push(z);
            i += 1;
            continue;
        }
        if let Some(z) = prozent(w[i], aus.last()) {
            aus.push(z);
            i += 1;
            continue;
        }
        let (k, satz) = trennen(w[i]);
        // „hundert“ und „tausend“ allein sind oft Redensart.
        aus.push(match wert(k).filter(|n| *n > 12 && !["hundert", "tausend"].contains(&k.to_lowercase().as_str())) {
            Some(n) => ziffern(n) + satz,
            None => w[i].into(),
        });
        i += 1;
    }
    aus.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kommazahlen_behalten_jede_null() {
        for (von, nach) in [
            ("Der Wert ist null Komma eins neun null.", "Der Wert ist 0,190."),
            ("Null Komma null null fünf Milligramm", "0,005 Milligramm"),
            ("0 Komma 190 und 4 Komma eins, dann", "0,190 und 4,1, dann"),
            ("null Komma, einhundertneunzig", "0,190"),
            ("zwölf Komma fünf Prozent", "12,5 Prozent"),
            ("ein Komma fünf Liter", "1,5 Liter"),
        ] {
            assert_eq!(schreiben(von), nach);
        }
    }

    #[test]
    fn prozent_wie_gesprochen() {
        for (von, nach) in [
            ("Es sind 12,5%, also viel.", "Es sind 12,5 Prozent, also viel."),
            ("Rund 80 % der Leute, 5-10%.", "Rund 80 Prozent der Leute, 5-10 Prozent."),
            ("Zu 100%ig sicher, das Zeichen %", "Zu 100%ig sicher, das Zeichen %"),
        ] {
            assert_eq!(schreiben(von), nach);
        }
    }

    #[test]
    fn uhrzeit_und_preis_am_stueck() {
        for (von, nach) in [
            ("Um acht Uhr dreißig geht es los.", "Um 8:30 Uhr geht es los."),
            ("Um 14 Uhr 15.", "Um 14:15 Uhr."),
            ("Das kostet drei Euro fünfzig.", "Das kostet 3,50 Euro."),
            ("Ein Euro zwanzig, bitte", "1,20 Euro, bitte"),
            ("Um acht Uhr 30 Leute", "Um acht Uhr 30 Leute"),
            ("Drei Euro fünfzig Cent", "Drei Euro 50 Cent"),
            ("Um acht Uhr zwei", "Um acht Uhr zwei"),
            ("Ab 30 Uhr 70", "Ab 30 Uhr 70"),
        ] {
            assert_eq!(schreiben(von), nach);
        }
    }

    #[test]
    fn grosse_zahlen_als_ziffern() {
        for (von, nach) in [
            ("vierundzwanzig Stunden", "24 Stunden"),
            ("einhundertdreiundzwanzig Leute, siebzehn Fälle.", "123 Leute, 17 Fälle."),
            ("Im Jahr zweitausendsechsundzwanzig", "Im Jahr 2026"),
            ("siebentausend und fünfundzwanzigtausendzweihundert", "7000 und 25.200"),
            ("eine Million zweihunderttausend Euro, zwei Millionen", "1.200.000 Euro, zwei Millionen"),
            ("3 Millionen 500.000.", "3.500.000."),
            ("eine Million zwei Jahre später", "eine Million zwei Jahre später"),
            ("hunderteins, neunzehnhundertneunundachtzig", "101, 1989"),
            ("eine Million zweihundert.000 Euro, fünfzig.000", "1.200.000 Euro, 50.000"),
        ] {
            assert_eq!(schreiben(von), nach);
        }
    }

    #[test]
    fn datum_und_uhrzeit() {
        for (von, nach) in [
            ("am dritten März um 14.30 Uhr.", "am 3. März um 14:30 Uhr."),
            ("Der erste Mai, der siebte Juli, der achte August", "Der 1. Mai, der 7. Juli, der 8. August"),
            ("bis zum einunddreißigsten Dezember, ab zwanzigsten Jänner.", "bis zum 31. Dezember, ab 20. Jänner."),
            ("am zwölften und am neunzehnten April", "am zwölften und am 19. April"),
        ] {
            assert_eq!(schreiben(von), nach);
        }
        for t in ["im ersten Mai nach der Wahl", "der dritte Mann", "Version 14.30 läuft", "am 3. März um 8:15 Uhr", "guten März", "sein letzter August"] {
            assert_eq!(schreiben(t), t);
        }
    }

    #[test]
    fn woerter_bleiben_woerter() {
        for t in [
            "Ich habe ein Haus und zwei Autos.",
            "Einer kam, Komma, der andere ging.",
            "Das Haus Komma das eins Komma ein Haus",
            "eins Komma zwei Komma drei",
            "um halb drei,  der achtzehnte, Achtung, hundert Leute, Tausend Dank, undzwanzig",
            "Der Wert ist 0,190 und 3500 Meter.",
            "null Komma",
            "",
        ] {
            assert_eq!(schreiben(t), t);
        }
    }
}
