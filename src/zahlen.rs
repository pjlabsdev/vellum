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
        if let Some(z) = millionen(&w[i..]) {
            aus.push(z);
            i += 3;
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
        ] {
            assert_eq!(schreiben(von), nach);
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
