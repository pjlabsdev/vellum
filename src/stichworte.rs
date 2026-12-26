//! Wörter, die jemand kennt und das Modell nicht: Namen, Marken, Fachbegriffe. Das genaue Modell nimmt keine Wortliste entgegen. Darum
//! schreibt es erst frei, und wo eine Stelle ähnlich klingt wie ein Stichwort, wird es gefragt, wie gut das Stichwort zum Ton passt.
//! Eingesetzt wird es nur, wenn es dort fast so wahrscheinlich ist wie das, was das Modell von sich aus schrieb.
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// So viel unwahrscheinlicher (als Logarithmus) darf ein Wort aus dem Wörterbuch sein, wenn es genauso klingt. Namen, die das Modell nicht kennt,
/// liegen meist 1 bis 9 darunter, Wörter, die nicht gesagt wurden, meist mehr als 15.
const WOERTERBUCH: f32 = 10.0;
/// Was nur schon im Textfeld steht, braucht mehr Beweise: Dort steht auch „Kunden“, wenn jemand „Kunde“ sagt, und vielleicht ein alter Fehler.
/// Von 2880 solchen Beugungen kam keine näher als 5.
const UMFELD: f32 = 5.0;
/// So viele Zeichen vor und nach der Schreibmarke zählen als Umfeld, und so viele Wörter daraus.
const DAVOR: usize = 4000;
const DANACH: usize = 1000;
const AUS_UMFELD: usize = 100;
/// Klingt es anders, muss der Ton umso deutlicher dafür sprechen.
const JE_ABSTAND: f32 = 20.0;
/// Ab diesem Abstand lohnt die Nachfrage nicht mehr.
const FERN: f32 = 0.3;
/// Alle Nachfragen zusammen kosten einen Durchgang des Wortteils, jede macht ihn etwas länger.
const HOECHSTENS: usize = 8;
/// Kürzere Lautfolgen passen auf zu vieles.
const MINDESTENS: usize = 3;
/// Ein Name steht mitunter als mehrere Wörter da: „Tor Bar“ statt „TorBar“.
const ZERFALLEN: usize = 1;
/// Mehr Wörter hat kein Name, dann ist es ein Textbaustein.
const WOERTER: usize = 3;

/// Ein Wort und wie es klingt.
#[derive(Clone, Debug, PartialEq)]
pub struct Stichwort {
    text: String,
    laute: Vec<char>,
    woerter: usize,
    nachsicht: f32,
}

impl Stichwort {
    /// `None`, wenn das kein Wort ist, nach dem man suchen könnte.
    fn neu(text: &str, nachsicht: f32) -> Option<Self> {
        let text = text.trim();
        let (laute, woerter) = (laute(text), text.split_whitespace().count());
        let gut = laute.len() >= MINDESTENS && woerter <= WOERTER && text.chars().all(|c| c.is_alphabetic() || is_combining_mark(c) || matches!(c, ' ' | '-' | '\'' | '’'));
        gut.then(|| Self { text: text.into(), laute, woerter, nachsicht })
    }
}

/// Alles, was in diesem Diktat vorkommen könnte: die Schreibweisen aus dem Wörterbuch und Hauptwörter und Namen, die im Textfeld schon stehen.
pub fn sammeln<'a>(woerterbuch: impl IntoIterator<Item = &'a str>, davor: &str, danach: &str) -> Vec<Stichwort> {
    let mut aus: Vec<Stichwort> = Vec::new();
    let mut dazu = |s: Option<Stichwort>| aus.extend(s.filter(|s| aus.iter().all(|a| a.text != s.text)));
    woerterbuch.into_iter().for_each(|w| dazu(Stichwort::neu(w, WOERTERBUCH)));
    let ab = davor.char_indices().rev().nth(DAVOR).map_or(0, |(i, _)| i);
    let bis = danach.char_indices().nth(DANACH).map_or(danach.len(), |(i, _)| i);
    // Am Rand des Ausschnitts kann ein halbes Wort stehen, das nächste an der Schreibmarke zuerst.
    let gross = |t: &str| -> Vec<String> {
        let gut = |w: &&str| w.chars().count() >= 4 && w.chars().next().is_some_and(char::is_uppercase) && w.chars().any(char::is_lowercase);
        woerter(t).into_iter().map(|(a, b)| &t[a..b]).filter(gut).map(String::from).collect()
    };
    let mut gesehen = std::collections::HashSet::new();
    let naechste = gross(&davor[ab..]).into_iter().rev().chain(gross(&danach[..bis])).filter(|w| gesehen.insert(w.clone()));
    naechste.take(AUS_UMFELD).for_each(|w| dazu(Stichwort::neu(&w, UMFELD)));
    aus
}

/// Eine Stelle, an der statt `text[ab..bis]` ein Stichwort stehen könnte.
#[derive(Clone, Debug, PartialEq)]
struct Stelle {
    ab: usize,
    bis: usize,
    neu: String,
    abstand: f32,
    nachsicht: f32,
}

/// Was gleich klingt, wird gleich geschrieben, nach deutschen Regeln und ein paar englischen. Großbuchstaben stehen für eigene Laute.
const REGELN: [(&str, &str); 34] = [
    ("ß", "ss"), ("ä", "e"), ("ö", "Q"), ("ü", "Y"), ("tsch", "C"), ("sch", "S"), ("sh", "S"), ("ph", "f"), ("th", "t"), ("dt", "t"), ("chs", "ks"), ("ch", "x"),
    ("ck", "k"), ("qu", "kv"), ("tz", "z"), ("ei", "A"), ("ai", "A"), ("ay", "A"), ("ey", "A"), ("eu", "O"), ("oi", "O"), ("oy", "O"), ("au", "W"), ("ie", "i"),
    ("ee", "i"), ("oo", "u"), ("ou", "u"), ("ce", "se"), ("ci", "si"), ("cy", "si"), ("c", "k"), ("w", "v"), ("j", "i"), ("y", "i"),
];
const NAHE: [&str; 13] = ["bp", "dt", "gk", "sz", "vf", "sS", "CS", "xk", "xS", "mn", "zC", "gx", "hx"];

fn selbstlaut(c: char) -> bool {
    "aeiouQYAOW".contains(c)
}

fn laute(wort: &str) -> Vec<char> {
    let mut w: String = wort.nfc().collect::<String>().to_lowercase();
    for (von, nach) in REGELN {
        w = w.replace(von, nach);
    }
    let mut aus: Vec<char> = Vec::new();
    for c in w.nfd().filter(char::is_ascii_alphabetic) {
        let davor = aus.last().copied();
        // Das h nach einem Selbstlaut dehnt nur, und doppelt klingt wie einfach.
        if davor != Some(c) && !(c == 'h' && davor.is_some_and(selbstlaut)) {
            aus.push(c);
        }
    }
    aus
}

/// Wie verschieden zwei Lautfolgen klingen: 0 gleich, 1 ganz anders. Über `FERN` nur noch ungefähr.
fn abstand(a: &[char], b: &[char]) -> f32 {
    let weg = |c: char| if selbstlaut(c) || c == 'h' { 0.6 } else { 0.9 };
    let tausch = |a: char, b: char| match () {
        () if a == b => 0.0,
        () if selbstlaut(a) && selbstlaut(b) => 0.5,
        () if NAHE.iter().any(|p| p.contains(a) && p.contains(b)) => 0.3,
        () => 1.0,
    };
    // Schon der Längenunterschied macht die meisten Paare zu verschieden.
    let laenger = a.len().max(b.len()).max(1) as f32;
    let mindestens = 0.6 * a.len().abs_diff(b.len()) as f32 / laenger;
    if mindestens > FERN {
        return mindestens;
    }
    let mut zeile = vec![0.0f32];
    for &c in b {
        zeile.push(zeile[zeile.len() - 1] + weg(c));
    }
    for &x in a {
        let mut schraeg = zeile[0];
        zeile[0] += weg(x);
        for (j, &y) in b.iter().enumerate() {
            let neu = (schraeg + tausch(x, y)).min(zeile[j + 1] + weg(x)).min(zeile[j] + weg(y));
            schraeg = std::mem::replace(&mut zeile[j + 1], neu);
        }
    }
    zeile[b.len()] / laenger
}

/// Wo Wörter beginnen und enden. Ein Bindestrich trennt sie, damit auch „Welum-App“ gefunden wird.
fn woerter(text: &str) -> Vec<(usize, usize)> {
    let mut aus: Vec<(usize, usize)> = Vec::new();
    for (i, c) in text.char_indices().filter(|(_, c)| c.is_alphanumeric() || is_combining_mark(*c)) {
        match aus.last_mut() {
            Some(w) if w.1 == i => w.1 += c.len_utf8(),
            _ => aus.push((i, i + c.len_utf8())),
        }
    }
    aus
}

fn stellen(text: &str, liste: &[Stichwort]) -> Vec<Stelle> {
    let orte = woerter(text);
    let klang: Vec<Vec<char>> = orte.iter().map(|&(ab, bis)| laute(&text[ab..bis])).collect();
    // Über ein Satzzeichen hinweg geht kein Name.
    let zusammen: Vec<bool> = orte.windows(2).map(|p| matches!(&text[p[0].1..p[1].0], " " | "-" | "'" | "’")).collect();
    let mut aus = Vec::new();
    for s in liste {
        for i in 0..orte.len() {
            let mut folge: Vec<char> = Vec::new();
            for n in i..orte.len().min(i + s.woerter + ZERFALLEN + 1) {
                if n > i && !zusammen[n - 1] {
                    break;
                }
                folge.extend(&klang[n]);
                let (ab, bis) = (orte[i].0, orte[n].1);
                let da = &text[ab..bis];
                // Steht es schon da, wenn auch anders groß und klein, ist nichts zu tun, auch nicht mit einem Nachbarwort zusammen.
                if folge.is_empty() || da.to_lowercase().contains(&s.text.to_lowercase()) {
                    continue;
                }
                // „Vellums“ ist der Genitiv von „Vellum“.
                let zweiter = folge.last() == Some(&'s') && !matches!(s.laute.last(), Some('s' | 'z' | 'x' | 'S' | 'C'));
                let formen = [(s.laute.clone(), s.text.clone())].into_iter().chain(zweiter.then(|| ([&s.laute[..], &['s']].concat(), format!("{}s", s.text))));
                let beste = formen.map(|(l, neu)| Stelle { ab, bis, neu, abstand: abstand(&folge, &l), nachsicht: s.nachsicht }).min_by(|a, b| a.abstand.total_cmp(&b.abstand));
                aus.extend(beste.filter(|b| b.abstand <= FERN && b.neu != da));
            }
        }
    }
    aus.sort_by(|a, b| a.abstand.total_cmp(&b.abstand));
    aus.truncate(HOECHSTENS);
    aus
}

fn ersetzt(text: &str, s: &Stelle) -> String {
    [&text[..s.ab], &s.neu, &text[s.bis..]].concat()
}

/// Setzt Stichwörter ein, wo sie besser zum Ton passen könnten. `fragen` sagt zu jeder Fassung, wie viel wahrscheinlicher (als Logarithmus) sie ist
/// als `text`.
pub fn einsetzen(text: String, liste: &[Stichwort], fragen: impl FnOnce(&[String]) -> Result<Vec<f32>, String>) -> Result<String, String> {
    let stellen = stellen(&text, liste);
    if stellen.is_empty() {
        return Ok(text);
    }
    let gewinne = fragen(&stellen.iter().map(|s| ersetzt(&text, s)).collect::<Vec<_>>())?;
    let mut gut: Vec<(f32, Stelle)> = gewinne.into_iter().zip(stellen).map(|(g, s)| (g + s.nachsicht - JE_ABSTAND * s.abstand, s)).filter(|g| g.0 > 0.0).collect();
    gut.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut nehmen: Vec<Stelle> = Vec::new();
    for (_, s) in gut {
        if nehmen.iter().all(|n| s.bis <= n.ab || s.ab >= n.bis) {
            nehmen.push(s);
        }
    }
    // Von hinten, damit die Orte davor stimmen.
    nehmen.sort_by_key(|s| std::cmp::Reverse(s.ab));
    Ok(nehmen.iter().fold(text, |t, s| ersetzt(&t, s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn liste(w: &[&str]) -> Vec<Stichwort> {
        w.iter().filter_map(|w| Stichwort::neu(w, WOERTERBUCH)).collect()
    }

    /// Setzt alles ein, was ähnlich genug klingt.
    fn mit(text: &str, w: &[&str]) -> String {
        einsetzen(text.into(), &liste(w), |f| Ok(vec![0.0; f.len()])).unwrap()
    }

    #[test]
    fn klingt_gleich() {
        for (a, b) in [("Meier", "Mayer"), ("Philipp", "Filip"), ("Schmidt", "Schmitt"), ("Uthappa", "Utapa"), ("Café", "Kafe"), ("Stahl", "Stal")] {
            assert_eq!(laute(a), laute(b), "{a} {b}");
        }
        assert_ne!(laute("Müller"), laute("Miller"));
        assert_eq!(abstand(&laute("Haus"), &laute("Haus")), 0.0);
        assert!(abstand(&laute("Vellum"), &laute("Welum")) < 0.01);
        assert!(abstand(&laute("Klöcker"), &laute("Glöckner")) < 0.25);
        assert!(abstand(&laute("Vellum"), &laute("Bericht")) > 0.6);
        assert!(abstand(&laute("Vellum"), &laute("Verwaltungsgericht")) > FERN);
    }

    #[test]
    fn setzt_ein() {
        assert_eq!(mit("Ich öffne Welum, dann die Welum-App.", &["Vellum"]), "Ich öffne Vellum, dann die Vellum-App.");
        assert_eq!(mit("Die Tor Bar läuft.", &["TorBar"]), "Die TorBar läuft.");
        assert_eq!(mit("Die Farbe Welums ist grau.", &["Vellum"]), "Die Farbe Vellums ist grau.");
        assert_eq!(mit("Fragt Anna Leena Meier.", &["Annalena Maier"]), "Fragt Annalena Maier.");
    }

    #[test]
    fn laesst_stehen() {
        for t in ["Vellum ist da.", "Vellum, um neun.", "Das Tor. Bar bezahlt.", "", "…", "Ein ganz anderer Satz."] {
            assert_eq!(mit(t, &["Vellum", "TorBar"]), t);
        }
        // Der Ton spricht deutlich dagegen.
        assert_eq!(einsetzen("Ich öffne Welum.".into(), &liste(&["Vellum"]), |f| Ok(vec![-12.0; f.len()])).unwrap(), "Ich öffne Welum.");
        assert_eq!(einsetzen("Nichts.".into(), &liste(&["Vellum"]), |_| panic!("keine Frage nötig")).unwrap(), "Nichts.");
    }

    #[test]
    fn nimmt_nur_woerter() {
        assert_eq!(liste(&["KI", "", "ab", "Tel. 0190", "Mit ganz vielen freundlichen Grüßen", "a\nb"]), []);
        assert_eq!(liste(&["Vellum", "PJ Labs", "O’Neill", "Coaster-Bus"]).len(), 4);
    }

    #[test]
    fn sammelt_aus_woerterbuch_und_umfeld() {
        let namen = |s: &[Stichwort]| s.iter().map(|s| (s.text.clone(), s.nachsicht)).collect::<Vec<_>>();
        let s = sammeln(["Vellum", "0190"], "Hallo Frau Uthappa, das Vellum und die ABC", "von Özil");
        assert_eq!(namen(&s), [("Vellum", WOERTERBUCH), ("Uthappa", UMFELD), ("Frau", UMFELD), ("Hallo", UMFELD), ("Özil", UMFELD)].map(|(t, n)| (t.to_string(), n)));
        let lang = format!("Erstes {} Letztes", "ü ".repeat(DAVOR));
        assert_eq!(namen(&sammeln([], &lang, &lang)), [("Letztes".to_string(), UMFELD), ("Erstes".to_string(), UMFELD)]);
        // Was im Feld steht, zieht weniger als das Wörterbuch.
        let welum = |l: &[Stichwort]| einsetzen("Ich öffne Welum.".into(), l, |f| Ok(vec![-7.0; f.len()])).unwrap();
        assert_eq!(welum(&sammeln(["Vellum"], "", "")), "Ich öffne Vellum.");
        assert_eq!(welum(&sammeln([], "Vellum", "")), "Ich öffne Welum.");
    }

    #[test]
    fn das_wahrscheinlichere_gewinnt() {
        let l = liste(&["Meier", "Maier"]);
        let t = einsetzen("Frau Meyer kommt.".into(), &l, |f| Ok(f.iter().map(|t| if t.contains("Maier") { -1.0 } else { -3.0 }).collect())).unwrap();
        assert_eq!(t, "Frau Maier kommt.");
    }
}
