//! Sprachbefehle und Füllwörter. Bis hierher bleibt der Text, wie das Modell ihn hörte; erst was angezeigt und geschrieben wird, geht durch
//! `ausfuehren`. So erreicht „lösch das“ auch Sätze, die in einer früheren Pause schon festgelegt wurden, und die beiden Modelle
//! werden weiter Wort für Wort verglichen.
//!
//! Ein Befehl steht für sich: davor und dahinter ein Satzzeichen, das Ende des Diktats oder ein weiterer Befehl. Die Modelle setzen die
//! Zeichen dort, wo der Sprecher absetzt. „Ich habe eine neue Zeile eingefügt“ bleibt deshalb stehen. „Neue Zeile“ und „neuer Absatz“ gelten
//! auch in fließender Rede, wenn sie nicht zum Satz gehören können, siehe `fliessend`.
use crate::satzzeichen::{self, Zeichen};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Befehl {
    Zeile,
    Absatz,
    Loeschen,
}

/// Auch so, wie sich die Modelle in 78 gesprochenen Proben verhört haben: Aus „lösch das“ wurde oft „löscht das“, aus dem Absatz ein Aufsatz.
const BEFEHLE: [(&str, &str, Befehl); 10] = [
    ("neue", "zeile", Befehl::Zeile),
    ("neuer", "absatz", Befehl::Absatz),
    ("lösch", "das", Befehl::Loeschen),
    ("lösche", "das", Befehl::Loeschen),
    ("neuer", "aufsatz", Befehl::Absatz),
    ("löscht", "das", Befehl::Loeschen),
    ("lösch", "dass", Befehl::Loeschen),
    ("lösch", "es", Befehl::Loeschen),
    ("lösche", "es", Befehl::Loeschen),
    ("löscht", "es", Befehl::Loeschen),
];

/// Danach gehört „neue Zeile“ oder „neuer Absatz“ zum Satz, auch wenn der Sprecher dazwischen gestockt hat.
const ARTIKEL: [&str; 22] = [
    "ein", "eine", "der", "die", "das", "dieser", "diese", "jeder", "jede", "kein", "keine", "mein", "meine", "dein", "deine", "sein", "seine", "ihr", "ihre", "unser", "unsere", "als",
];
/// Davor steht im Deutschen immer ein Komma.
const NEBENSATZ: [&str; 15] = ["dass", "weil", "wenn", "ob", "aber", "sondern", "denn", "obwohl", "damit", "sodass", "nachdem", "bevor", "während", "falls", "sobald"];
/// Beginnt der Satz so, folgt nach dem Komma sein Hauptteil.
const BEDINGUNG: [&str; 7] = ["wenn", "falls", "sobald", "sofern", "bevor", "nachdem", "weil"];
const AUFTAKT: [&str; 11] = ["ja", "nein", "ok", "okay", "gut", "bitte", "also", "genau", "danke", "doch", "dann"];
/// So beginnt eine Anrede. Dahinter kommen nur Namen und die Wörter aus `IN_DER_ANREDE`: „Liebe Anna“, aber nicht „Liebe ist schön“.
const ANREDE: [&str; 13] = ["liebe", "lieber", "liebes", "hallo", "hi", "hey", "sehr", "guten", "servus", "moin", "grüß", "werte", "werter"];
const IN_DER_ANREDE: [&str; 9] = ["geehrte", "geehrter", "geehrtes", "liebe", "lieber", "und", "zusammen", "alle", "ihr"];
/// Nach der Anrede geht es klein weiter. Bei anderen Wörtern ist offen, ob sie auch dann groß sind.
const KLEIN: [&str; 20] = ["ich", "wir", "vielen", "danke", "anbei", "hiermit", "wie", "es", "mit", "für", "das", "der", "die", "ein", "eine", "heute", "hier", "bitte", "kannst", "könnten"];
/// Diese Wörter sind nach einem angesagten Komma oder Gedankenstrich klein, auch wenn das Modell dort einen neuen Satz hörte.
const KLEIN_WEITER: [&str; 40] = [
    "ich", "wir", "er", "es", "das", "der", "die", "den", "dem", "ein", "eine", "und", "oder", "aber", "denn", "wenn", "weil", "dass", "ob", "wie", "was", "wer", "wo", "wann", "warum", "mit", "für", "vielen", "danke", "bitte", "heute", "morgen", "dann",
    "also", "ja", "nein", "kannst", "können", "glaube", "sondern",
];
const KURZ: [&str; 18] = ["dr", "prof", "nr", "ca", "bzw", "str", "st", "mio", "mrd", "evtl", "inkl", "exkl", "ggf", "vgl", "abs", "art", "min", "max"];
const ORDNUNG: [&str; 14] = ["der", "die", "das", "den", "dem", "des", "am", "im", "vom", "zum", "zur", "beim", "ein", "bis"];

pub(crate) const ZEICHEN: [char; 7] = ['.', ',', ';', ':', '?', '!', '…'];

/// Das Wort und die Satzzeichen dahinter.
pub(crate) fn trennen(w: &str) -> (&str, &str) {
    w.split_at(w.trim_end_matches(ZEICHEN).len())
}

pub(crate) fn kern(w: &str) -> String {
    trennen(w).0.to_lowercase()
}

fn gross(w: &str) -> String {
    let mut z = w.chars();
    z.next().map_or_else(String::new, |c| c.to_uppercase().chain(z).collect())
}

fn ist_gross(w: &str) -> bool {
    w.chars().next().is_some_and(char::is_uppercase)
}

/// „äh“, „ähm“, „öhm“, auch gedehnt. „eh“ ist in Österreich ein richtiges Wort und „hm“ oft eine Antwort, beide bleiben.
fn fuellwort(w: &str) -> bool {
    let k = kern(w);
    if k == "ehm" {
        return true;
    }
    let rest = k.trim_start_matches(['ä', 'ö']);
    rest.len() < k.len() && !rest.is_empty() && rest.trim_start_matches('h').trim_start_matches('m').is_empty()
}

pub(crate) fn satzende(w: &str) -> bool {
    w.trim_end_matches(['“', '”', '"', '»', '«', ')']).ends_with(['.', '?', '!', '…'])
}

/// So schreiben die Modelle ein „ähm“, das sie nicht als solches erkennen, etwa „Ich wollte, im, noch fragen“.
const VERHOERT: [&str; 9] = ["m", "hm", "em", "im", "ihm", "rim", "eh", "ehm", "eben"];
/// Davor steht auch dann ein Komma, wenn der Sprecher gestockt hat.
const RELATIV: [&str; 16] = ["der", "die", "das", "den", "dem", "dessen", "deren", "was", "wer", "wie", "wo", "warum", "um", "ohne", "statt", "als"];

/// Lässt das genaue Modell ein „ähm“ weg, bleibt oft das Komma stehen: „Ich wollte, noch fragen“. Hörte das schnelle an dieser Stelle etwas,
/// kommt hier wieder ein „ähm“ hin. Was danach geschrieben wird, geht ohnehin durch `ausfuehren`, und das nimmt es samt Komma weg.
pub fn stocken(schnell: &str, genau: &str) -> String {
    let s: Vec<String> = schnell.split_whitespace().map(kern).collect();
    let g: Vec<&str> = genau.split_whitespace().collect();
    let mut aus: Vec<&str> = Vec::with_capacity(g.len());
    let mut bedingung = false;
    for (i, &w) in g.iter().enumerate() {
        if i == 0 || satzende(g[i - 1]) {
            bedingung = BEDINGUNG.contains(&kern(w).as_str());
        }
        let nach_komma = i > 0 && g[i - 1].ends_with(',');
        // Zwischen zwei Kommas steht „im“ sonst nie.
        if nach_komma && kern(w) == "im" && w.ends_with(',') {
            aus.push("ähm,");
            continue;
        }
        if nach_komma && !bedingung {
            let (a, b) = (kern(g[i - 1]), kern(w));
            let gestockt = s.windows(3).any(|f| f[0] == a && f[2] == b && (fuellwort(&f[1]) || VERHOERT.contains(&f[1].as_str())));
            if gestockt && !fuellwort(w) && !NEBENSATZ.contains(&b.as_str()) && !RELATIV.contains(&b.as_str()) {
                aus.push("ähm,");
            }
        }
        aus.push(w);
    }
    aus.join(" ")
}

/// Nimmt Füllwörter samt den Kommas heraus, die nur ihretwegen dastehen.
fn ohne_fuellwoerter(woerter: Vec<String>) -> Vec<String> {
    let mut aus: Vec<String> = Vec::with_capacity(woerter.len());
    // Am Satzanfang fehlt nach dem Weglassen der große Buchstabe, mitten im Satz ist offen, ob das Komma bleibt.
    let (mut anfang, mut komma) = (false, false);
    let mut woerter = woerter.into_iter().peekable();
    while let Some(w) = woerter.next() {
        if !fuellwort(&w) {
            if std::mem::take(&mut komma) && let Some(v) = aus.last_mut() {
                let vor_befehl = woerter.peek().is_some_and(|n| befehl(&w, n).is_some());
                if vor_befehl || NEBENSATZ.contains(&kern(&w).as_str()) || ist_gross(v) && ist_gross(&w) {
                    v.push(',');
                }
            }
            aus.push(if std::mem::take(&mut anfang) { gross(&w) } else { w });
            continue;
        }
        let nach_befehl = matches!(aus.as_slice(), [.., a, b] if befehl(a, b).is_some());
        let Some(v) = aus.last_mut().filter(|v| !satzende(v)) else {
            anfang = true;
            continue;
        };
        let satz = trennen(&w).1;
        let vorher = v.ends_with(',');
        if vorher && nach_befehl {
            // Ohne das Komma wäre „neue Zeile, äh, hallo“ kein Befehl mehr.
            continue;
        }
        if matches!(satz, "." | "?" | "!") {
            v.truncate(v.trim_end_matches([',', ';', ':']).len());
            v.push_str(satz);
            komma = false;
        } else if vorher || !satz.is_empty() {
            v.truncate(v.trim_end_matches(',').len());
            komma = true;
        }
    }
    aus
}

fn befehl(a: &str, b: &str) -> Option<Befehl> {
    let (a, b) = (a.to_lowercase(), kern(b));
    BEFEHLE.iter().find(|x| x.0 == a && x.1 == b).map(|x| x.2)
}

pub(crate) fn ist_befehl(a: &str, b: &str) -> bool {
    befehl(a, b).is_some()
}

enum Teil {
    /// Mit `true` ist das Satzzeichen dahinter angesagt, dann ändert es niemand mehr.
    Wort(String, bool),
    Umbruch(usize),
}

/// Endet mit `w` ein Satz? Punkte hinter Abkürzungen und Ordnungszahlen zählen nicht.
fn trennt(vorher: Option<&Teil>, w: &str) -> bool {
    if !satzende(w) {
        return false;
    }
    let k = kern(w);
    if !w.ends_with('.') {
        return true;
    }
    let ordnung = k.len() <= 2 && k.bytes().all(|b| b.is_ascii_digit()) && matches!(vorher, Some(Teil::Wort(v, _)) if ORDNUNG.contains(&v.to_lowercase().as_str()));
    !(ordnung || k.chars().count() == 1 && k.chars().all(char::is_alphabetic) || k.contains('.') || KURZ.contains(&k.as_str()))
}

/// Gehört ein „lösch das“ hinter einem Komma zum Satz? „Wenn es dir nicht gefällt, lösch es.“ und „Ja, lösch das.“ sind Bitten an jemand
/// anderen. Als Befehl nähmen sie den ganzen Satz mit.
fn bitte(aus: &[Teil]) -> bool {
    let ab = (0..aus.len()).rev().find(|&i| match &aus[i] {
        Teil::Umbruch(_) => true,
        Teil::Wort(w, _) => trennt(i.checked_sub(1).map(|v| &aus[v]), w),
    });
    let satz = &aus[ab.map_or(0, |i| i + 1)..];
    let (Some(Teil::Wort(erstes, _)), Some(Teil::Wort(letztes, _))) = (satz.first(), satz.last()) else { return false };
    letztes.ends_with(',') && (BEDINGUNG.contains(&kern(erstes).as_str()) || satz.len() == 1 && AUFTAKT.contains(&kern(erstes).as_str()))
}

/// Löscht den letzten Satz oder, wenn zuletzt einer kam, den Umbruch.
fn loeschen(aus: &mut Vec<Teil>) {
    if matches!(aus.pop(), None | Some(Teil::Umbruch(_))) {
        return;
    }
    while let Some(Teil::Wort(w, _)) = aus.last() {
        if trennt(aus.len().checked_sub(2).map(|i| &aus[i]), w) {
            break;
        }
        aus.pop();
    }
}

fn anrede(zeile: &[Teil]) -> bool {
    let w: Vec<&str> = zeile.iter().filter_map(|t| if let Teil::Wort(w, _) = t { Some(w.as_str()) } else { None }).collect();
    let Some((erstes, rest)) = w.split_first().filter(|w| w.1.len() < 8) else { return false };
    ANREDE.contains(&kern(erstes).as_str()) && rest.iter().all(|w| ist_gross(w) || IN_DER_ANREDE.contains(&kern(w).as_str()))
}

/// Bringt Satzzeichen und Großschreibung um die Umbrüche in Ordnung. Ein Komma davor hört das Modell nur, weil der Sprecher absetzt. Nach
/// einer Anrede gehört es hin, auch statt eines Punkts, und dahinter geht es klein weiter. Das geschieht zuletzt, denn „lösch das“ kann
/// einen Umbruch zurücknehmen.
fn glaetten(aus: &mut [Teil]) {
    let mut ab = 0;
    for i in 0..aus.len() {
        if !matches!(aus[i], Teil::Umbruch(_)) {
            continue;
        }
        let anrede = anrede(&aus[ab..i]);
        if let Some(Teil::Wort(w, false)) = aus[ab..i].last_mut() {
            if anrede && w.ends_with('.') {
                w.pop();
                w.push(',');
            } else if !anrede {
                w.truncate(w.trim_end_matches(',').len());
            }
        }
        if let Some(Teil::Wort(w, _)) = aus.get_mut(i + 1) {
            if !anrede {
                *w = gross(w);
            } else if KLEIN.contains(&kern(w).as_str()) {
                *w = w.to_lowercase();
            }
        }
        ab = i + 1;
    }
}

fn umbrechen(aus: &mut Vec<Teil>, n: usize) {
    match aus.last_mut() {
        Some(Teil::Umbruch(da)) => *da += n,
        _ => aus.push(Teil::Umbruch(n)),
    }
}

/// Setzt gesprochene Satzzeichen in den Text dahinter und davor ein.
#[derive(Default)]
struct Satz {
    /// Hängt am nächsten Wort: „(“ oder „Müller-“.
    vorn: String,
    gross: bool,
    /// Nach einem Komma geht es klein weiter, auch wenn das Modell dort einen neuen Satz hörte.
    klein: bool,
    /// Ist ein Anführungszeichen offen?
    zitat: bool,
}

impl Satz {
    fn wort(&mut self, w: &str, aus: &mut Vec<Teil>) {
        let w = if std::mem::take(&mut self.gross) {
            gross(w)
        } else if self.klein && KLEIN_WEITER.contains(&kern(w).as_str()) {
            w.to_lowercase()
        } else {
            w.into()
        };
        self.klein = false;
        aus.push(Teil::Wort(std::mem::take(&mut self.vorn) + &w, false));
    }

    /// Was noch auf ein Wort wartet, steht dann allein.
    fn ablegen(&mut self, aus: &mut Vec<Teil>) {
        if !self.vorn.is_empty() {
            aus.push(Teil::Wort(std::mem::take(&mut self.vorn), true));
        }
    }

    /// Nimmt die Zeichen weg, die das Modell selbst hinter das letzte Wort gesetzt hat, aber nie den Punkt einer Abkürzung.
    fn kappen(aus: &mut [Teil], was: &[char]) {
        let n = aus.len();
        let abkuerzung = matches!(aus.last(), Some(Teil::Wort(w, _)) if w.ends_with('.') && (["usw", "etc"].contains(&kern(w).as_str()) || !trennt(n.checked_sub(2).map(|i| &aus[i]), w)));
        if let Some(Teil::Wort(w, false)) = aus.last_mut()
            && !abkuerzung
        {
            w.truncate(w.trim_end_matches(was).len());
        }
    }

    /// `eigenes` ist, was das Modell hinter den Namen des Zeichens schrieb.
    fn zeichen(&mut self, z: Zeichen, eigenes: &str, weiter: bool, aus: &mut Vec<Teil>) {
        let z = match z {
            Zeichen::Mitte if self.zitat => Zeichen::Zu("“"),
            Zeichen::Mitte => Zeichen::Auf("„"),
            z => z,
        };
        match z {
            Zeichen::Schluss(s) => {
                self.ablegen(aus);
                // „Hallo? Fragezeichen.“ ist eines, „Fragezeichen Ausrufezeichen“ sind zwei.
                let angesagt = matches!(aus.last(), Some(Teil::Wort(w, true)) if w.ends_with(ZEICHEN));
                if angesagt {
                    if let Some(Teil::Wort(w, _)) = aus.last_mut() {
                        if !"?!".contains(s) {
                            w.truncate(trennen(w).0.len());
                        }
                        w.push_str(s);
                    }
                } else {
                    Self::kappen(aus, &ZEICHEN);
                    match aus.last_mut() {
                        Some(Teil::Wort(w, fest)) => {
                            if !(s == "." && w.ends_with('.')) {
                                w.push_str(s);
                            }
                            *fest = true;
                        }
                        _ => aus.push(Teil::Wort(s.into(), true)),
                    }
                }
                self.gross = matches!(s, "." | "?" | "!");
                self.klein = matches!(s, "," | ";");
            }
            Zeichen::Zu(s) => {
                self.ablegen(aus);
                Self::kappen(aus, if s == "“" { &[',', ';'] } else { &[',', ';', '.'] });
                // Den Punkt am Satzende setzt das Modell oft selbst.
                let ende = if satzende(eigenes) && !weiter { eigenes } else { "" };
                match aus.last_mut() {
                    Some(Teil::Wort(w, fest)) => {
                        // Zwischen Zahl und Prozentzeichen steht auch dann nichts, wenn das Wort davor schon ein Satzzeichen trägt.
                        w.push_str(s);
                        w.push_str(ende);
                        *fest = !ende.is_empty();
                    }
                    _ => aus.push(Teil::Wort(format!("{s}{ende}"), false)),
                }
                self.gross = !ende.is_empty();
                self.zitat = false;
            }
            Zeichen::Auf(s) => {
                Self::kappen(aus, &[',']);
                // Die wörtliche Rede nach dem Doppelpunkt beginnt groß.
                self.gross |= s == "„" && matches!(aus.last(), Some(Teil::Wort(w, _)) if w.ends_with(':'));
                self.vorn.push_str(s);
                self.zitat |= s == "„";
            }
            Zeichen::Verbindend(s) => {
                Self::kappen(aus, &ZEICHEN);
                if self.vorn.is_empty()
                    && let Some(Teil::Wort(..)) = aus.last()
                    && let Some(Teil::Wort(w, _)) = aus.pop()
                {
                    self.vorn = w;
                }
                self.vorn.push_str(s);
            }
            Zeichen::Strich => {
                self.ablegen(aus);
                Self::kappen(aus, &[',', ';', '.']);
                aus.push(Teil::Wort("–".into(), true));
                self.klein = true;
            }
            Zeichen::Wort(s) => {
                self.ablegen(aus);
                Self::kappen(aus, &[',']);
                aus.push(Teil::Wort(format!("{s}{eigenes}"), false));
            }
            Zeichen::Mitte => {}
        }
    }
}

/// Danach gehört „neue Zeile“ auch ohne Artikel davor zum Satz: „Text und neue Zeile“, „eine ganz neue Zeile“.
const VERBINDET: [&str; 24] = ["ganz", "völlig", "komplett", "weitere", "weiterer", "andere", "anderer", "zusätzliche", "zusätzlicher", "leere", "und", "oder", "sowie", "pro", "je", "ohne", "statt", "per", "weder", "noch", "bis", "heißt", "bedeutet", "befehl"];

/// Hier wird über den Befehl gesprochen: „Wenn ich sage neue Zeile, passiert nichts“.
const NENNT: [&str; 30] = [
    "sag", "sage", "sagst", "sagt", "sagen", "sagte", "gesagt", "schreib", "schreibe", "schreibst", "schreibt", "schreiben", "diktiere", "diktiert", "sprich", "spreche", "spricht", "meine",
    "meint", "damit", "einfach", "nicht", "nur", "welche", "welcher", "befehle", "sprachbefehl", "sprachbefehle", "kommando", "wort",
];

/// Davor gehört „neue Zeile“ auch nach einem Satzzeichen noch zum Satz, ebenso vor Wörtern auf „-en“ („neue Zeile einfügen“).
const GEHOERT_DAZU: [&str; 16] = ["im", "in", "mit", "und", "oder", "beginnt", "kommt", "folgt", "fehlt", "ist", "für", "am", "vor", "nach", "zu", "bei"];

/// Beginnt hinter dem Befehl etwas Neues? Ohne Satzzeichen dazwischen zeigen das nur große Buchstaben und typische erste Wörter.
fn beginnt_neu(w: Option<&String>) -> bool {
    w.is_none_or(|w| ist_gross(w) || satzzeichen::SATZANFANG.contains(&kern(w).as_str()) || ["zweitens", "drittens", "viertens", "fünftens"].contains(&kern(w).as_str()))
}

/// Ein Umbruch ohne Pause davor oder danach, dazu wie viele Wörter er umfasst. Ein Hauptwort in der Einzahl steht im Deutschen fast nie ohne
/// Artikel im Satz. Mit Artikel gilt es nur als eigener Einschub: „Das ist ein Satz, ein neuer Absatz. Wie geht es weiter?“
fn fliessend(w: &[String], i: usize) -> Option<(Befehl, usize)> {
    let an = |i: usize| w.get(i).zip(w.get(i + 1)).and_then(|(a, b)| befehl(a, b).filter(|b| *b != Befehl::Loeschen)).filter(|_| kern(&w[i + 1]) != "aufsatz");
    if let Some(b) = an(i) {
        let davor = i.checked_sub(1).map(|v| &w[v]);
        let frei = davor.is_none_or(|v| {
            let k = kern(v);
            // „Ein schöner neuer Absatz“, „eine kurze neue Zeile“.
            let beschrieben = i > 1 && ARTIKEL.contains(&kern(&w[i - 2]).as_str()) && !ist_gross(v) && (k.ends_with('e') || k.ends_with("er"));
            if !v.ends_with(ZEICHEN) && (beschrieben || NENNT.contains(&k.as_str())) {
                return false;
            }
            !ARTIKEL.contains(&k.as_str()) && !VERBINDET.contains(&k.as_str()) && !satzzeichen::eigenschaft(v, false)
        });
        // Nach einer Pause davor darf danach fast alles kommen: „Ich komme, neue Zeile bring Milch mit“, aber nicht „neue Zeile einfügen“.
        let gehoert_dazu = |d: &String| trennen(d).0.ends_with("en") || GEHOERT_DAZU.contains(&trennen(d).0);
        let nach_pause = davor.is_some_and(|v| v.ends_with(ZEICHEN)) && !w.get(i + 2).is_some_and(gehoert_dazu);
        return (frei && (w[i + 1].ends_with(ZEICHEN) || nach_pause || beginnt_neu(w.get(i + 2)))).then_some((b, 2));
    }
    if i == 0 || !["ein", "eine"].contains(&w[i].to_lowercase().as_str()) || !w[i - 1].ends_with([',', '.', '!', ';']) {
        return None;
    }
    let (b, danach) = (an(i + 1)?, w.get(i + 3));
    // In einer Aufzählung geht es klein weiter: „eine Überschrift, ein neuer Absatz, ein Bild“.
    let aufzaehlung = danach.is_some_and(|d| ["ein", "eine", "und", "der", "die", "das", "den", "dem"].contains(&kern(d).as_str()) && !ist_gross(d));
    // Als letzte Worte oder Frage ist es Teil des Satzes: „Es gibt eine Änderung, ein neuer Absatz.“
    let zu_ende = danach.is_some() && !w[i + 2].ends_with('?') && (satzende(&w[i + 2]) || w[i + 2].ends_with(ZEICHEN) && beginnt_neu(danach));
    (zu_ende && !aufzaehlung).then_some((b, 3))
}

fn befehle(w: &[String], offen: bool) -> Vec<Teil> {
    let mut aus: Vec<Teil> = Vec::with_capacity(w.len());
    let mut satz = Satz::default();
    let (mut i, mut nach_befehl, mut nach_zeichen) = (0, false, false);
    while i < w.len() {
        let frei = nach_befehl || nach_zeichen || i == 0 || w[i - 1].ends_with(ZEICHEN) && !w[i - 1].strip_suffix(',').is_some_and(|v| ARTIKEL.contains(&v.to_lowercase().as_str()));
        if frei {
            let letztes = i + 1 == w.len() && BEFEHLE.iter().any(|b| b.0 == w[i].to_lowercase());
            let b = w.get(i + 1).and_then(|n| befehl(&w[i], n));
            let ende = i + 2 == w.len();
            // Beim Mitschreiben kann noch etwas folgen, das den Befehl zum gewöhnlichen Satz macht. So lange bleibt er unsichtbar.
            if offen && (letztes || b.is_some() && ende && !w[i + 1].ends_with(ZEICHEN)) {
                break;
            }
            let weiterer = || w.get(i + 2).zip(w.get(i + 3)).is_some_and(|(a, b)| befehl(a, b).is_some()) || satzzeichen::lesen(w, i + 2).is_some();
            let b = b.filter(|b| *b != Befehl::Loeschen || nach_befehl || !bitte(&aus));
            if let Some(b) = b.filter(|b| ende || w[i + 1].ends_with(ZEICHEN) || weiterer() || nach_zeichen && *b != Befehl::Loeschen) {
                satz.ablegen(&mut aus);
                match b {
                    Befehl::Zeile => umbrechen(&mut aus, 1),
                    Befehl::Absatz => umbrechen(&mut aus, 2),
                    Befehl::Loeschen => loeschen(&mut aus),
                }
                // Nach „lösch das“ beginnt ein neuer Satz.
                satz = Satz { gross: !matches!(aus.last(), Some(Teil::Umbruch(_))), ..Satz::default() };
                (i, nach_befehl, nach_zeichen) = (i + 2, true, false);
                continue;
            }
        }
        // Auch hier wartet beim Mitschreiben, was am Ende steht und noch weitergehen kann.
        if let Some((b, n)) = fliessend(w, i) {
            if offen && i + n == w.len() && !w[i + n - 1].ends_with(ZEICHEN) {
                break;
            }
            satz.ablegen(&mut aus);
            umbrechen(&mut aus, if b == Befehl::Zeile { 1 } else { 2 });
            satz = Satz::default();
            (i, nach_befehl, nach_zeichen) = (i + n, true, false);
            continue;
        }
        if offen && satzzeichen::unfertig(w, i) {
            break;
        }
        if let Some((z, n)) = satzzeichen::lesen(w, i) {
            // „Lösch das Punkt“: Der Punkt gehört zum Befehl.
            if !(nach_befehl && z == Zeichen::Schluss(".")) {
                let weiter = w.get(i + n).is_some_and(|d| !d.starts_with(char::is_uppercase)) || satzzeichen::lesen(w, i + n).is_some();
                satz.zeichen(z, trennen(&w[i + n - 1]).1, weiter, &mut aus);
                nach_zeichen = true;
            }
            i += n;
            continue;
        }
        satz.wort(&w[i], &mut aus);
        (i, nach_befehl, nach_zeichen) = (i + 1, false, false);
    }
    satz.ablegen(&mut aus);
    glaetten(&mut aus);
    aus
}

/// Der Text, wie er dastehen soll. `offen` heißt, der Sprecher ist mitten im Satz und das Ende kann sich noch ändern.
pub fn ausfuehren(text: &str, sprachbefehle: bool, fuellwoerter_weg: bool, offen: bool) -> String {
    if !sprachbefehle && !fuellwoerter_weg {
        return text.into();
    }
    let mut w: Vec<String> = text.split_whitespace().map(String::from).collect();
    if fuellwoerter_weg {
        w = ohne_fuellwoerter(w);
    }
    if !sprachbefehle {
        return w.join(" ");
    }
    w = satzzeichen::zerlegen(w);
    let (mut aus, mut wort) = (String::with_capacity(text.len()), false);
    for t in befehle(&w, offen) {
        match t {
            Teil::Wort(w, _) => {
                if std::mem::replace(&mut wort, true) {
                    aus.push(' ');
                }
                aus += &w;
            }
            Teil::Umbruch(n) => {
                aus.extend(std::iter::repeat_n('\n', n));
                wort = false;
            }
        }
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alle(faelle: &[(&str, &str)], offen: bool) {
        for (von, nach) in faelle {
            assert_eq!(ausfuehren(von, true, true, offen), *nach, "{von}");
        }
    }

    #[test]
    fn umbrueche() {
        alle(
            &[
                ("Liebe Anna, neue Zeile, vielen Dank für alles.", "Liebe Anna,\nvielen Dank für alles."),
                ("Das war gut. Neuer Absatz. Jetzt weiter.", "Das war gut.\n\nJetzt weiter."),
                ("Milch, neue Zeile, Eier, neue Zeile, zwei Brote", "Milch\nEier\nZwei Brote"),
                ("Fertig. Neue Zeile. Neue Zeile. Und los", "Fertig.\n\nUnd los"),
                ("Fertig. Neue Zeile neue Zeile, und los", "Fertig.\n\nUnd los"),
                ("Neue Zeile. Hallo", "\nHallo"),
                ("Fertig. Neue Zeile.", "Fertig.\n"),
                // So schrieben die Modelle gesprochene Proben.
                ("Sehr geehrter Herr Müller. Neuer Aufsatz. Ich melde mich wegen der Rechnung. Neue Zeile: Mit freundlichen Grüßen.", "Sehr geehrter Herr Müller,\n\nich melde mich wegen der Rechnung.\nMit freundlichen Grüßen."),
                ("Sehr geehrter Herr Müller, neuer Absatz: Ich melde mich.", "Sehr geehrter Herr Müller,\n\nich melde mich."),
                ("Liebe ist schön. Neue Zeile. Ich weiß.", "Liebe ist schön.\nIch weiß."),
            ],
            false,
        );
    }

    #[test]
    fn umbrueche_in_fliessender_rede() {
        alle(
            &[
                // So kam es bei einem echten Diktat an.
                ("Das ist ein neuer Satz, ein neuer Absatz. Wie könnten wir das noch verbessern?", "Das ist ein neuer Satz\n\nWie könnten wir das noch verbessern?"),
                // So schrieben die Modelle gesprochene Proben ohne Pause.
                ("Das ist ein neuer Satz, ein neuer Absatz, wie könnten wir das noch verbessern?", "Das ist ein neuer Satz\n\nWie könnten wir das noch verbessern?"),
                ("Wir sehen uns am Montag neuer Absatz Liebe Grüße neue Zeile Peter.", "Wir sehen uns am Montag\n\nLiebe Grüße\nPeter."),
                ("Vielen Dank für die Hilfe.neuer Absatz bis bald.", "Vielen Dank für die Hilfe.\n\nBis bald."),
                ("Vielen Dank für die Hilfe.neuer Absatz Bis bald.", "Vielen Dank für die Hilfe.\n\nBis bald."),
                ("Erstens Milch neue Zeile, zweitens Eierneue Zeile, drittens Butter.", "Erstens Milch\nZweitens Eier\nDrittens Butter."),
                ("Ich komme morgen neue Zeile", "Ich komme morgen\n"),
                ("Ich komme morgen vorbei, neue Zeile bring bitte Milch mit.", "Ich komme morgen vorbei\nBring bitte Milch mit."),
            ],
            false,
        );
        alle(&[("Ich komme morgen neue Zeile", "Ich komme morgen"), ("Ich komme morgen neue Zeile Bring", "Ich komme morgen\nBring")], true);
    }

    #[test]
    fn loescht_nur_den_letzten_satz() {
        alle(
            &[
                ("Hallo Tom. Wir kommen um drei. Lösch das. Wir kommen um vier.", "Hallo Tom. Wir kommen um vier."),
                ("Hallo Tom. Wir kommen um drei, lösch das, wir kommen um vier.", "Hallo Tom. Wir kommen um vier."),
                ("Hallo Tom. Wir kommen um drei. Lösch das? Wir kommen um vier.", "Hallo Tom. Wir kommen um vier."),
                ("Der Termin ist am Dienstag, löscht das, der Termin ist am Mittwoch.", "Der Termin ist am Mittwoch."),
                ("Eins. Zwei. Drei. Lösch das. Lösche das.", "Eins."),
                ("Hallo. Neue Zeile. Wie geht es? Lösch das. Bis bald.", "Hallo,\nBis bald."),
                ("Hallo. Neue Zeile. Lösch das. Bis bald.", "Hallo. Bis bald."),
                ("Gut. Dr. Meier kommt am 3. Mai, z. B. um 9. Lösch das.", "Gut."),
                ("Nur das. Lösch das.", ""),
                ("Lösch das. Lösch das. Hallo.", "Hallo."),
            ],
            false,
        );
    }

    #[test]
    fn satzzeichen_nach_ansage() {
        alle(
            &[
                // So schrieben die Modelle gesprochene Proben.
                ("Hallo Anna Komma, wie geht es dir? Fragezeichen.", "Hallo Anna, wie geht es dir?"),
                ("Hallo Anna. Komma. Wie geht es dir? Fragezeichen.", "Hallo Anna, wie geht es dir?"),
                ("Das ist gut. Punkt, wir sehen uns morgen aus Rufezeichen.", "Das ist gut. Wir sehen uns morgen!"),
                ("Das ist gut Punkt. Wir sehen uns morgen Ausrufezeichen.", "Das ist gut. Wir sehen uns morgen!"),
                ("Wir brauchen Doppelpunkt, Milchkomma, Butterkomma und Brot.", "Wir brauchen: Milch, Butter, und Brot."),
                ("Wir brauchen Doppelpunkt, Milch, Komma, Butter, Komma, und Brot, Punkt.", "Wir brauchen: Milch, Butter, und Brot."),
                ("Er sagte Doppelpunkt Anführungszeichen unten ich komme Anführungszeichen oben Punkt.", "Er sagte: „Ich komme“."),
                ("Er sagte, Doppelpunkt, Anführungszeichen unten, ich komme, Anführungszeichen oben, Punkt.", "Er sagte: „Ich komme“."),
                ("Das Haus, Klammer auf, ein Neubau, Klammer zu, ist groß, Punkt.", "Das Haus (ein Neubau) ist groß."),
                ("Das Haus Klammer auf ein Neubauklammer zu ist Großpunkt.", "Das Haus (ein Neubau) ist groß."),
                ("Ich komme später. Semikolon. Er bleibt hier. Punkt.", "Ich komme später; er bleibt hier."),
                ("Das ist wahr, Gedankenstrich, glaube ich, Punkt.", "Das ist wahr – glaube ich."),
                ("Das ist wahrgedankenstrich, glaube ich. Punkt,punkt, punkt.", "Das ist wahr – glaube ich…"),
                ("Müller Schrägstrich Meyer Binde Strich Schulze.", "Müller/Meyer-Schulze."),
                ("Kommst du morgen? Fragezeichen, neue Zeile, ich freue mich, Ausrufezeichen.", "Kommst du morgen?\nIch freue mich!"),
                ("Kommst du morgen? Fragezeichen? Neue Zeile? Ich freue mich! Ausrufezeichen.", "Kommst du morgen?\nIch freue mich!"),
                ("Liebe Anna komma neuer Absatz, vielen Dank für deine Nachricht.", "Liebe Anna,\n\nvielen Dank für deine Nachricht."),
                ("Das kostet 5 Euro Zeichen und 10% Zeichenpunkt.", "Das kostet 5 € und 10%."),
                ("Ja, Komma, das stimmt. Punkt. Nein, Komma, das stimmt nicht. Punkt.", "Ja, das stimmt. Nein, das stimmt nicht."),
                ("Ja, das stimmt. Punkt nein, das stimmt nicht. Punkt.", "Ja, das stimmt. Nein, das stimmt nicht."),
                ("Der Termin ist um drei Punkt löscht das. Der Termin ist um vier Punkt.", "Der Termin ist um vier."),
                // Mehrere hintereinander, am Rand und neben anderen Befehlen.
                ("Wirklich Fragezeichen Ausrufezeichen", "Wirklich?!"),
                ("Fragezeichen.", "?"),
                ("Milch Komma neue Zeile Eier", "Milch,\nEier"),
                ("Milch Komma neue Zeile, Eier", "Milch,\nEier"),
                ("Eins. Zwei. Lösch das Punkt. Drei", "Eins. Drei"),
                ("Er kommt Klammer auf vielleicht Klammer zu.", "Er kommt (vielleicht)."),
                ("Er kommt um 9 usw. Komma dann geht er.", "Er kommt um 9 usw., dann geht er."),
                ("Das Wort Anführungszeichen Haus Anführungszeichen ist kurz.", "Das Wort „Haus“ ist kurz."),
                ("Äh, gut, äh, Komma, ähm, danke Punkt", "Gut, danke."),
                ("Klammer auf", "("),
                ("Ich habe einen Termin morgen Punkt.", "Ich habe einen Termin morgen."),
            ],
            false,
        );
        assert_eq!(ausfuehren("Gut Punkt. Kommst du Fragezeichen", false, true, false), "Gut Punkt. Kommst du Fragezeichen");
    }

    #[test]
    fn satzzeichen_warten_beim_mitschreiben() {
        alle(
            &[
                ("Das ist gut Punkt", "Das ist gut"),
                ("Das ist gut Komma", "Das ist gut"),
                ("Das ist gut Punkt.", "Das ist gut."),
                ("Das Haus Klammer", "Das Haus"),
                ("Er sagte Anführungszeichen", "Er sagte"),
                ("Kommst du Fragezeichen", "Kommst du?"),
                ("Das ist der Punkt", "Das ist der Punkt"),
                ("Das ist die Klammer", "Das ist die Klammer"),
            ],
            true,
        );
    }

    #[test]
    fn satzzeichen_im_satz_bleiben_woerter() {
        for t in [
            "Das ist der wichtigste Punkt in der Liste.",
            "Der Punkt ist, dass wir keine Zeit haben.",
            "Setze hier bitte ein Komma.",
            "Am Ende fehlt ein Punkt.",
            "Wir treffen uns Punkt 8 Uhr am Bahnhof.",
            "Hinter dem Satz steht ein großes Fragezeichen.",
            "Punkt für Punkt gehen wir die Liste durch.",
            "Gut. Punkt für Punkt gehen wir die Liste durch.",
            "Zu diesem Punkt habe ich noch eine Frage.",
            "Nächster Punkt. Das Budget.",
            "Guter Punkt!",
            "Das ist ein sehr interessanter Punkt.",
            "Das ist der springende Punkt.",
            "Er hat da einen wunden Punkt.",
            "Er redet ohne Punkt und Komma.",
            "Bitte Komma setzen.",
            "Mach die Klammer auf.",
            "Die drei Fragezeichen ermitteln.",
            "Schreib das in Anführungszeichen.",
            "Von Punkt A nach Punkt B.",
            "Der Standpunkt ist klar, der Zeitpunkt auch.",
            "Die Büroklammer auf dem Tisch.",
            "Das war sein Punkt.",
            "Sie unterstrich die Bedeutung der Praxis.",
            "Er unterstrich, dass er kommt.",
            "Das mache ich in null Komma nichts.",
            "Er erklärte es mir Punkt für Punkt.",
            "Jetzt kommt der entscheidende und interessante Punkt.",
            "Schreibt man das mit Bindestrich?",
            "Ausrufezeichen werden im Deutschen oft verwendet.",
            "Bitte französische Anführungszeichen verwenden.",
        ] {
            assert_eq!(ausfuehren(t, true, true, false), t);
            assert_eq!(ausfuehren(t, true, true, true), t);
        }
    }

    #[test]
    fn im_satz_bleibt_alles_stehen() {
        for t in [
            "Ich habe eine neue Zeile eingefügt.",
            "Hier beginnt ein neuer Absatz.",
            "Hier beginnt ein, neuer Absatz.",
            "Kannst du mal schauen? Lösch das Bild bitte.",
            "Bitte lösch das.",
            "Bitte lösch das nicht, ich brauche es noch.",
            "Dann, neue Zeile einfügen und speichern.",
            "Neue Zeilen sind gut. Neue Autos auch.",
            "Hier beginnt ein neuer Absatz im Text.",
            "Nach der Überschrift folgt eine neue Zeile.",
            "Füge bitte eine neue Zeile ein und speichere.",
            "Das ist kein neuer Satz, sondern ein neuer Absatz.",
            "Mit der Eingabetaste entsteht ein neuer Absatz.",
            "Eine Überschrift, ein neuer Absatz, ein Bild.",
            "Eine Überschrift, ein neuer Absatz und ein Bild.",
            "Was ist das? Ein neuer Absatz.",
            "Hier neue Zeile einfügen und speichern.",
            "Text und neue Zeile.",
            "Das geht so: neue Zeile einfügen, dann speichern.",
            "Das ist eine ganz neue Zeile.",
            "Das ist eine brandneue Zeile.",
            "Das ist ein weiterer neuer Absatz.",
            "Ein neuer Absatz.",
            "Im Gesetz gibt es eine Änderung, ein neuer Absatz.",
            "Was brauchst du, eine neue Zeile? Ja.",
            "Beispielsweise, wenn ich sage neue Zeile, dann sehe ich es nicht gleich.",
            "Die Befehle neue Zeile und neuer Absatz gehen nicht.",
            "Ein schöner neuer Absatz. Eine kurze neue Zeile.",
            "Hallo Anna. Wenn dir das Bild nicht gefällt, lösch es.",
            "Sobald du fertig bist, lösche das.",
            "Ist gut. Ja, lösch das.",
            "",
        ] {
            assert_eq!(ausfuehren(t, true, true, false), t);
            assert_eq!(ausfuehren(t, true, true, true), t);
        }
        assert_eq!(ausfuehren("Äh, gut. Neue Zeile. Ja", false, false, false), "Äh, gut. Neue Zeile. Ja");
        assert_eq!(ausfuehren("Äh, gut. Neue Zeile. Ja", false, true, false), "Gut. Neue Zeile. Ja");
        assert_eq!(ausfuehren("Äh, gut. Neue Zeile. Ja", true, false, false), "Äh, gut.\nJa");
    }

    #[test]
    fn beim_mitschreiben_wartet_der_befehl() {
        alle(
            &[
                ("Wir kommen. Lösch", "Wir kommen."),
                ("Wir kommen. Lösch das", "Wir kommen."),
                ("Wir kommen. Lösch das Bild", "Wir kommen. Lösch das Bild"),
                ("Wir kommen. Lösch das.", ""),
                ("Wir kommen. Neue Zeile, dann", "Wir kommen.\nDann"),
                ("Er hat neue", "Er hat neue"),
            ],
            true,
        );
    }

    #[test]
    fn fuellwoerter() {
        alle(
            &[
                ("Ähm, ich komme später.", "Ich komme später."),
                ("Ich, äh, komme äh später.", "Ich komme später."),
                ("Ich komme, ähm, wenn es geht.", "Ich komme, wenn es geht."),
                ("Ich komme äh, aber spät.", "Ich komme, aber spät."),
                ("Wir kaufen Birnen, äh, Bananen.", "Wir kaufen Birnen, Bananen."),
                ("Das war gut, äh. Ähm, ja, öhm... gut.", "Das war gut. Ja gut."),
                ("Das war gut. Äh.", "Das war gut."),
                ("Das ist eh gut, hm, und ähnlich. Ehm, ja.", "Das ist eh gut, hm, und ähnlich. Ja."),
                ("Hallo Anna, äh, neue Zeile, wie geht es?", "Hallo Anna,\nwie geht es?"),
                ("Gut. Neue Zeile, äh, hallo.", "Gut.\nHallo."),
                ("Hier beginnt ein, äh, neuer Absatz.", "Hier beginnt ein, neuer Absatz."),
                ("Äh", ""),
            ],
            false,
        );
    }

    #[test]
    fn stockt_der_sprecher_faellt_das_komma_weg() {
        for (schnell, genau, soll) in [
            // So schrieben die Modelle gesprochene Proben.
            ("Ich wollte, Rim, noch fragen, ob du Zeit hast.", "Ich wollte, im, noch fragen, ob du Zeit hast.", "Ich wollte noch fragen, ob du Zeit hast."),
            ("Ich wollte, M, noch fragen.", "Ich wollte, noch fragen.", "Ich wollte noch fragen."),
            ("Das ist eben eigentlich gut.", "Das ist, eigentlich gut.", "Das ist eigentlich gut."),
            ("Er sagte ihm, dass er kommt.", "Er sagte, dass er kommt.", "Er sagte, dass er kommt."),
            ("Der Mann äh der dort steht.", "Der Mann, der dort steht.", "Der Mann, der dort steht."),
            ("Wenn du kommst eh gehe ich.", "Wenn du kommst, gehe ich.", "Wenn du kommst, gehe ich."),
            ("Er kam und sah.", "Er kam, sah.", "Er kam, sah."),
            ("Er ist im Haus.", "Er ist im Haus.", "Er ist im Haus."),
            ("", "", ""),
        ] {
            let mal = stocken(schnell, genau);
            assert_eq!(ausfuehren(&mal, true, true, false), soll, "{genau}");
            // In der nächsten Pause hört das genaue Modell alles noch einmal, verglichen wird dann mit diesem Text.
            assert_eq!(stocken(&mal, genau), mal);
        }
    }
}
