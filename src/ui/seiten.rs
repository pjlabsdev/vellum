//! Die Seiten des Hauptfensters. Sie füllen die Breite, die das Fenster lässt; Rahmen, Seitenleiste und Suche stehen in `fenster.rs`.
use super::bausteine::*;
use super::schau::Schau;
use super::{Aktion, Geloescht, Modell, Seite, Stand, Tun, leistung, popover};
use crate::einstellungen::{AUFBEWAHRUNG, Form, Groesse, Modus};
use crate::mac::aufnahme::Freigabe;
use crate::mac::diktat::Zustand;
use crate::sprache::Sprache;
use crate::update::Update;
use crate::verlauf::Eintrag;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::*;
use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle};

/// Mehr Einträge auf einmal machen den Aufbau träge; ältere bleiben gespeichert.
const HOECHSTENS: usize = 50;
/// Breite der Spalte im Fenster.
pub const SPALTE: f64 = 585.0;

/// Reihenfolge, Name und Symbol in der Seitenleiste.
pub const ALLE: [(Seite, &str, &str); 8] = [
    (Seite::Uebersicht, "Übersicht", "square.grid.2x2.fill"),
    (Seite::Diktat, "Diktat", "mic.fill"),
    (Seite::Pille, "Anzeige", "capsule.fill"),
    (Seite::Verlauf, "Verlauf", "clock.fill"),
    (Seite::Woerterbuch, "Wörterbuch", "character.book.closed.fill"),
    (Seite::Modelle, "Modelle", "cpu"),
    (Seite::Allgemein, "Allgemein", "gearshape.fill"),
    (Seite::Leistung, "Leistung", "speedometer"),
];

/// Wie viele Seiten in der Seitenleiste jeweils beieinander stehen. Die letzte Gruppe gibt es nur im Entwicklermodus.
pub const GRUPPEN: [usize; 4] = [4, 2, 1, 1];

/// Die Seiten, die es gerade gibt.
pub fn sichtbar(entwickler: bool) -> &'static [(Seite, &'static str, &'static str)] {
    if entwickler { &ALLE } else { &ALLE[..ALLE.len() - 1] }
}

/// Farbe der Symbolkachel in der Seitenleiste.
pub fn farbe(seite: Seite) -> Farbe {
    match seite {
        Seite::Uebersicht => Farbe::Blau,
        Seite::Diktat => Farbe::Gruen,
        Seite::Pille => Farbe::Violett,
        Seite::Verlauf => Farbe::Orange,
        Seite::Woerterbuch => Farbe::Tuerkis,
        Seite::Modelle => Farbe::Indigo,
        Seite::Allgemein => Farbe::Grau,
        Seite::Leistung => Farbe::Gruen,
    }
}

pub fn name(seite: Seite) -> &'static str {
    ALLE.iter().find(|a| a.0 == seite).map_or("", |a| a.1)
}

/// Eingabefelder des Wörterbuchs. Sie überdauern jeden Neuaufbau, sonst wäre Getipptes beim nächsten Ereignis weg.
pub struct Felder {
    pub von: Retained<NSTextField>,
    pub nach: Retained<NSTextField>,
    /// Die Vorschau der Pille bewegt sich über jeden Neuaufbau hinweg weiter.
    pub schau: Schau,
}

impl Felder {
    pub fn neu(mtm: MainThreadMarker) -> Self {
        let feld = |platzhalter: &str| {
            let f = NSTextField::textFieldWithString(&ns(""), mtm);
            f.setPlaceholderString(Some(&ns(platzhalter)));
            f.setAccessibilityLabel(Some(&ns(platzhalter)));
            f
        };
        Self { von: feld("Was Vellum versteht"), nach: feld("So soll es geschrieben sein"), schau: Schau::neu(mtm) }
    }
}

pub type Teile = Vec<Retained<NSView>>;

pub fn bauen(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, felder: &Felder) -> Retained<NSView> {
    let mut teile: Teile = Vec::new();
    // Die Übersicht zeigt die Meldung schon unter ihren Hinweisen.
    if let Some(m) = s.meldung.as_ref().filter(|_| s.seite != Seite::Uebersicht) {
        teile.push(Retained::into_super(hinweis(mtm, m, None, None, SPALTE)));
    }
    teile.extend(match s.seite {
        Seite::Uebersicht => uebersicht(mtm, h, s, tun),
        Seite::Diktat => diktat(mtm, h, s, tun),
        Seite::Pille => pille(mtm, h, s, tun, &felder.schau),
        Seite::Verlauf => verlauf(mtm, h, s, tun),
        Seite::Woerterbuch => woerterbuch(mtm, h, s, tun, felder),
        Seite::Modelle => modelle(mtm, h, s, tun),
        Seite::Allgemein => allgemein(mtm, h, s, tun),
        Seite::Leistung => leistung::bauen(mtm, s),
    });
    let teile: Vec<&NSView> = teile.iter().map(|t| &**t).collect();
    Retained::into_super(volle_spalte(mtm, &teile, 10.0))
}

/// Kopf einer Seite mit farbiger Symbolkachel.
pub fn kopf(mtm: MainThreadMarker, bild: (&str, Farbe), titel: &str, satz: &str, rechts: Option<&NSView>) -> Retained<NSView> {
    seitenkopf(mtm, &zeichen(mtm, bild.0, bild.1, 44.0, 12.0, 22.0), titel, satz, rechts, SPALTE)
}

fn uebersicht(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Teile {
    let kopf = popover::kopf(mtm, s, false);
    let laeuft = s.lage.zustand == Zustand::Aufnahme;
    let oben = if laeuft || s.lage.zustand == Zustand::Bereit {
        let t = tun.clone();
        let k = knopf(mtm, h, if laeuft { "Diktat beenden" } else { "Diktat starten" }, move || t(Aktion::StartStopp));
        k.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
        Retained::into_super(reihe(mtm, &[&kopf, &k], 8.0))
    } else {
        kopf
    };
    let mitte = popover::mitte(mtm, h, s, tun, SPALTE, true);
    let mitte: Vec<&NSView> = mitte.iter().map(|v| &**v).collect();
    vec![oben, Retained::into_super(volle_spalte(mtm, &mitte, 8.0))]
}

/// Fußnote unter einer Fläche.
pub fn klein(mtm: MainThreadMarker, t: &str) -> Retained<NSView> {
    Retained::into_super(Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&absatz(mtm, t, Schrift::Zeile, true, SPALTE - 20.0), 0.0, 10.0, 0.0))
}

/// Überschrift über einer Fläche. Unter ihrem Namen findet das Fenster die Stelle, zu der die Suche springt.
pub fn abschnitt(mtm: MainThreadMarker, t: &str) -> Retained<NSView> {
    let f = Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&text(mtm, t, Schrift::Betont, false), 16.0, 10.0, -2.0);
    f.setIdentifier(Some(&ns(t)));
    Retained::into_super(f)
}

/// Zeilen auf einer gemeinsamen Fläche, durch feine Linien getrennt.
pub fn platte(mtm: MainThreadMarker, zeilen: &[&NSView]) -> Retained<NSView> {
    let mut teile: Vec<Retained<NSView>> = Vec::new();
    for (i, z) in zeilen.iter().enumerate() {
        if i > 0 {
            let l = Flaeche::neu(mtm, Fuellung::Linie, 0.0);
            hoehe(&l, 1.0);
            teile.push(Retained::into_super(Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&l, 0.0, 10.0, 0.0)));
        }
        teile.push(Retained::into_super(Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(z, 9.0, 10.0, 9.0)));
    }
    let teile: Vec<&NSView> = teile.iter().map(|v| &**v).collect();
    Retained::into_super(Flaeche::neu(mtm, Fuellung::Kachel, 12.0).mit(&volle_spalte(mtm, &teile, 0.0), 0.0, 0.0, 0.0))
}

/// Farbige Symbolkachel, Titel, Erklärung und rechts das Steuerelement, das `platz` Punkte braucht.
pub fn zeile(mtm: MainThreadMarker, bild: (&str, Farbe), worte: (&str, &str), rechts: Option<(&NSControl, f64)>) -> Retained<NSView> {
    let k = zeichen(mtm, bild.0, bild.1, 22.0, 6.0, 11.0);
    // Beschriftungen von Knöpfen sind verschieden lang, `platz` ist nur das Mindeste.
    let breit = SPALTE - 20.0 - 32.0 - rechts.map_or(0.0, |r| r.1.max(r.0.fittingSize().width) + 12.0);
    let worte = volle_spalte(mtm, &[&text(mtm, worte.0, Schrift::Koerper, false), &absatz(mtm, worte.1, Schrift::Zeile, true, breit)], 2.0);
    let r = fuellzeile(mtm, &k, &worte, rechts.map(|r| &**r.0), 10.0);
    if rechts.is_some() {
        r.setCustomSpacing_afterView(12.0, &worte);
    }
    Retained::into_super(r)
}

fn schalterzeile(mtm: MainThreadMarker, h: &Halter, tun: &Tun, bild: (&str, Farbe), worte: (&str, &str), an: bool, aktion: fn(bool) -> Aktion) -> Retained<NSView> {
    let t = tun.clone();
    zeile(mtm, bild, worte, Some((&schalter(mtm, h, worte.0, an, move |an| t(aktion(an))), 34.0)))
}

fn knopfzeile(mtm: MainThreadMarker, h: &Halter, tun: &Tun, bild: (&str, Farbe), worte: (&str, &str), knopftext: &str, a: Aktion) -> Retained<NSView> {
    let t = tun.clone();
    zeile(mtm, bild, worte, Some((&knopf(mtm, h, knopftext, move || t(a.clone())), 76.0)))
}

fn tastenzeile(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Retained<NSView> {
    let (satz, anzeige) = if s.nimmt_kombination_auf { ("Drücke jetzt die neue Kombination. Escape bricht ab.", "Warte …") } else { ("Gilt in allen Apps", &*s.kombination) };
    knopfzeile(mtm, h, tun, ("keyboard.fill", Farbe::Grau), ("Tastenkombination", satz), anzeige, Aktion::KombinationAufnehmen)
}

fn tage(t: u32) -> String {
    match t {
        0 => "Unbegrenzt".into(),
        1 => "1 Tag".into(),
        t => format!("{t} Tage"),
    }
}

/// Auswahlmenü für eine Zeile.
fn wahl(mtm: MainThreadMarker, h: &Halter, name: &str, werte: &[String], jetzt: usize, tat: impl Fn(usize) + 'static) -> Retained<NSPopUpButton> {
    let w = NSPopUpButton::new(mtm);
    werte.iter().for_each(|t| w.addItemWithTitle(&ns(t)));
    w.selectItemAtIndex(jetzt as isize);
    w.setAccessibilityLabel(Some(&ns(name)));
    let da = w.clone();
    h.verbinden(&w, move |_| tat(da.indexOfSelectedItem().max(0) as usize));
    w
}

fn diktat(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Teile {
    let t = tun.clone();
    let modus = wahl(mtm, h, "Auslösen", &["Halten".into(), "Umschalten".into()], (s.e.modus == Modus::Umschalten) as usize, move |i| t(Aktion::Modus(if i == 0 { Modus::Halten } else { Modus::Umschalten })));
    let satz = if s.e.modus == Modus::Halten { "Vellum hört zu, solange du die Tasten hältst" } else { "Einmal drücken startet, noch einmal beendet" };
    let t = tun.clone();
    let sprachen = Sprache::ALLE.map(|s| s.name().to_string());
    let sprache = wahl(mtm, h, "Sprache", &sprachen, Sprache::ALLE.iter().position(|x| *x == s.e.sprache).unwrap_or(0), move |i| t(Aktion::Sprache(Sprache::ALLE[i])));
    let deutsch = s.e.sprache == Sprache::Deutsch;
    let satz_sprache = if s.e.sprache == Sprache::Automatisch { "Verwechselt am Anfang manchmal die Sprache" } else { "Fremdwörter und Namen gehen trotzdem" };
    let nur_deutsch = |satz| if deutsch { satz } else { "Gibt es nur auf Deutsch" };
    let genau = ("checkmark.seal.fill", Farbe::Violett);
    let genau = match s.laedt_genaues_modell {
        Some(a) => ladezeile(mtm, genau, "Genau hören", a, "1,7 GB"),
        None if s.genaues_modell => schalterzeile(mtm, h, tun, genau, ("Genau hören", "Am Ende hört ein zweites, größeres Modell noch einmal hin"), s.e.genau, Aktion::Genau),
        None => knopfzeile(mtm, h, tun, genau, ("Genau hören", "Braucht das genaue Modell, einmalig 1,7 GB"), "Laden", Aktion::GenauesModellHolen),
    };
    let t = tun.clone();
    let hoert = schalter(mtm, h, "Vellum hört auf die Tasten", s.aktiv, move |an| t(Aktion::Aktiv(an)));
    let titel = if s.aktiv { format!("Vellum hört auf {}", s.kombination) } else { "Ausgeschaltet".into() };
    vec![
        kopf(mtm, ("mic.fill", if s.aktiv { Farbe::Gruen } else { Farbe::Grau }), &titel, if s.aktiv { "Der Schalter gilt, bis du Vellum beendest." } else { "Die Tastenkombination tut nichts." }, Some(&hoert)),
        abschnitt(mtm, "Tasten"),
        platte(
            mtm,
            &[
                &tastenzeile(mtm, h, s, tun),
                &zeile(mtm, ("hand.tap.fill", Farbe::Violett), ("Auslösen", satz), Some((&modus, 120.0))),
            ],
        ),
        abschnitt(mtm, "Text"),
        platte(
            mtm,
            &[
                &zeile(mtm, ("globe", Farbe::Tuerkis), ("Sprache", satz_sprache), Some((&sprache, 130.0))),
                &schalterzeile(mtm, h, tun, ("bolt.fill", Farbe::Blau), ("Beim Sprechen mitschreiben", "Sonst erscheint der Text erst am Ende"), s.e.live, Aktion::Live),
                &genau,
                &schalterzeile(mtm, h, tun, ("text.bubble.fill", Farbe::Violett), ("Sprachbefehle", nur_deutsch("„Neue Zeile“, „neuer Absatz“ und „lösch das“ mit kurzer Pause davor und danach")), s.e.sprachbefehle, Aktion::Sprachbefehle),
                &schalterzeile(mtm, h, tun, ("scissors", Farbe::Orange), ("Füllwörter weglassen", nur_deutsch("„Äh“ und „ähm“ kommen nicht in den Text")), s.e.ohne_fuellwoerter, Aktion::OhneFuellwoerter),
            ],
        ),
    ]
}

/// Name einer Animation, wie er auf ihrer Kachel steht.
fn formname(f: Form) -> &'static str {
    match f {
        Form::Linie => "Fließende Linie",
        Form::Balken => "Feine Balken",
        Form::Mikrofon => "Mikrofon und Zeit",
        Form::Kreis => "Leuchtender Kreis",
    }
}

fn pille(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, schau: &Schau) -> Teile {
    let (gross, muster) = schau.zeigen(&s.e);
    let kacheln: Vec<Retained<Flaeche>> = Form::ALLE
        .into_iter()
        .zip(&muster)
        .map(|(form, m)| {
            let (gewaehlt, name) = (form == s.e.form, formname(form));
            let worte = text(mtm, name, if gewaehlt { Schrift::UnterzeileMittel } else { Schrift::Unterzeile }, !gewaehlt);
            worte.setAlignment(NSTextAlignment::Center);
            let k = Flaeche::neu(mtm, Fuellung::Kachel, 14.0).mit(&volle_spalte(mtm, &[m, &worte], 0.0), 4.0, 4.0, 10.0);
            if gewaehlt {
                k.rahmen(Farbe::Akzent);
            }
            let t = tun.clone();
            k.knopf(name, Some(gewaehlt), move || t(Aktion::Form(form)));
            k
        })
        .collect();
    let kacheln: Vec<&NSView> = kacheln.iter().map(|k| &***k).collect();
    let t = tun.clone();
    let frost = regler(mtm, h, "Glas der Pille, von klar bis frostig", s.e.frost, move |w, fertig| t(Aktion::Frost(w, fertig)));
    breite(&frost, 240.0);
    let t = tun.clone();
    let jetzt = Groesse::ALLE.iter().position(|g| *g == s.e.groesse).unwrap_or(1);
    let groesse = wahl(mtm, h, "Größe der Pille", &["Klein".into(), "Mittel".into(), "Groß".into()], jetzt, move |i| t(Aktion::Groesse(Groesse::ALLE[i.min(2)])));
    let t = tun.clone();
    let an = schalter(mtm, h, "Pille beim Diktieren zeigen", s.e.anzeige, move |an| t(Aktion::Anzeige(an)));
    let (farbe, titel, satz) = if s.e.anzeige { (Farbe::Violett, "So sieht deine Pille aus", "Sie steht beim Diktieren am Rand des Textfelds.") } else { (Farbe::Grau, "Die Pille ist ausgeschaltet", "Beim Diktieren erscheint keine Anzeige.") };
    vec![
        kopf(mtm, ("capsule.fill", farbe), titel, satz, Some(&an)),
        gross,
        abschnitt(mtm, "Animation"),
        Retained::into_super(gleich_breit(mtm, &kacheln, 8.0)),
        abschnitt(mtm, "Aussehen"),
        platte(
            mtm,
            &[
                &zeile(mtm, ("drop.fill", Farbe::Blau), ("Glas", "Links klar, rechts frostig"), Some((&frost, 240.0))),
                &zeile(mtm, ("arrow.up.left.and.arrow.down.right", Farbe::Violett), ("Größe", "Gilt ab dem nächsten Diktat"), Some((&groesse, 120.0))),
            ],
        ),
    ]
}

fn allgemein(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Teile {
    let freigabe = |bild, titel, wofuer: &str, da: bool, a: Aktion| {
        let satz = if da { format!("Freigegeben. {wofuer}") } else { format!("Fehlt noch. {wofuer}") };
        knopfzeile(mtm, h, tun, bild, (titel, &satz), if da { "Ansehen …" } else { "Freigeben …" }, a)
    };
    let farbe = |da: bool| if da { Farbe::Gruen } else { Farbe::Orange };
    let mikrofon = s.mikrofon == Freigabe::Erteilt;
    let bild = NSImageView::imageViewWithImage(&NSApplication::sharedApplication(mtm).applicationIconImage().unwrap_or_default(), mtm);
    bild.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    bild.setAccessibilityElement(false);
    breite(&bild, 56.0);
    hoehe(&bild, 56.0);
    vec![
        seitenkopf(mtm, &bild, "Vellum", &format!("Version {}, PJ Labs. Alles rechnet auf diesem Mac.", s.fassung), None, SPALTE),
        abschnitt(mtm, "Updates"),
        platte(
            mtm,
            &[
                &update(mtm, h, s, tun),
                &schalterzeile(mtm, h, tun, ("arrow.triangle.2.circlepath", Farbe::Tuerkis), ("Automatisch aktualisieren", "Sieht täglich bei GitHub nach und erneuert sich in einer Pause"), s.e.updates, Aktion::Updates),
            ],
        ),
        abschnitt(mtm, "Start"),
        platte(
            mtm,
            &[
                &schalterzeile(mtm, h, tun, ("power", Farbe::Gruen), ("Beim Anmelden starten", "Vellum steht dann gleich in der Menüleiste"), s.anmeldung, Aktion::Anmeldung),
                &schalterzeile(mtm, h, tun, ("dock.rectangle", Farbe::Blau), ("Immer im Dock zeigen", if s.e.dock { "Ein Klick auf das Symbol öffnet dieses Fenster" } else { "Das Symbol ist nur da, solange dieses Fenster offen ist" }), s.e.dock, Aktion::Dock),
            ],
        ),
        abschnitt(mtm, "Freigaben"),
        platte(
            mtm,
            &[
                &freigabe(("mic.fill", farbe(mikrofon)), "Mikrofon", "Ohne das Mikrofon geht kein Diktat.", mikrofon, Aktion::Mikrofon),
                &freigabe(("text.cursor", farbe(s.bedienungshilfen)), "Schreiben in Apps", "Damit kommt der Text in deine Apps.", s.bedienungshilfen, Aktion::Bedienungshilfen),
            ],
        ),
        abschnitt(mtm, "Daten"),
        platte(mtm, &[&knopfzeile(mtm, h, tun, ("folder.fill", Farbe::Blau), ("Ordner von Vellum", "Modelle, Einstellungen und der verschlüsselte Verlauf"), "Im Finder zeigen", Aktion::OrdnerZeigen)]),
        abschnitt(mtm, "Entwicklung"),
        platte(mtm, &[&schalterzeile(mtm, h, tun, ("hammer.fill", Farbe::Grau), ("Entwicklermodus", "Zeigt links die Seite „Leistung“ mit Arbeitsspeicher, Prozessor und Modellen"), s.e.entwickler, Aktion::Entwickler)]),
    ]
}

/// „heute, 06:45“ oder das Datum.
fn wann(zeit: f64) -> String {
    let f = NSDateFormatter::new();
    f.setDateStyle(NSDateFormatterStyle::ShortStyle);
    f.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    f.setDoesRelativeDateFormatting(true);
    f.stringFromDate(&NSDate::dateWithTimeIntervalSinceReferenceDate(zeit)).to_string()
}

/// Wie weit das Update ist, mit dem Knopf für den nächsten Schritt. Jeder Schritt sieht anders aus, damit nie offen bleibt, ob etwas geschieht.
fn update(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Retained<NSView> {
    let suchen = |name| Some((name, Aktion::UpdateSuchen));
    let zuletzt = if s.nachgesehen > 0.0 { format!("Zuletzt gesucht: {}", wann(s.nachgesehen)) } else { "Seit dem Start noch nicht gesucht".into() };
    let (sym, farbe, titel, satz, k, neu) = match &s.update {
        Update::Ruhe => ("arrow.down.circle.fill", Farbe::Grau, "Nach Updates suchen".into(), zuletzt, suchen("Jetzt suchen"), None),
        Update::Sucht => ("magnifyingglass", Farbe::Blau, "Vellum sucht nach Updates …".into(), "Fragt bei GitHub nach der neuesten Version".into(), None, None),
        Update::Aktuell => ("checkmark", Farbe::Gruen, "Vellum ist aktuell".into(), format!("Es gibt keine neuere Version. {zuletzt}"), suchen("Jetzt suchen"), None),
        Update::OhneAntwort(f) => ("wifi.exclamationmark", Farbe::Orange, "Die Suche hat nicht geklappt".into(), f.clone(), suchen("Noch einmal"), None),
        Update::Kommt(v) => ("clock.fill", Farbe::Blau, format!("Vellum {v} kommt gleich"), "GitHub baut die App noch. Versuch es in einer halben Stunde wieder.".into(), suchen("Noch einmal"), Some(v.as_str())),
        Update::Neu(v, satz) => ("arrow.down.circle.fill", Farbe::Orange, format!("Vellum {v} ist da"), satz.clone(), Some(("Aktualisieren", Aktion::UpdateEinsetzen)), Some(v.as_str())),
        Update::Laedt(v, a) if *a < 1.0 => ("arrow.down", Farbe::Blau, format!("Vellum {v} wird geladen"), format!("{:.0} %", a.max(0.0) * 100.0), None, None),
        Update::Laedt(v, _) => ("checkmark.shield.fill", Farbe::Blau, format!("Vellum {v} wird geprüft"), "Geladen. Vellum prüft jetzt Signatur und Version".into(), None, None),
        Update::Bereit(v) => {
            let satz = if s.e.updates { "Geladen und geprüft. Kommt in der nächsten Pause, sobald dieses Fenster zu ist" } else { "Geladen und geprüft. Vellum startet dafür einmal neu" };
            ("arrow.clockwise", Farbe::Orange, format!("Vellum {v} ist bereit"), satz.into(), Some(("Jetzt neu starten", Aktion::UpdateEinsetzen)), Some(v.as_str()))
        }
        Update::Erneuert => ("checkmark", Farbe::Gruen, "Vellum wurde aktualisiert".into(), format!("Jetzt läuft {}", s.fassung), suchen("Jetzt suchen"), Some(env!("CARGO_PKG_VERSION"))),
        Update::Fehler(f) => ("exclamationmark.triangle.fill", Farbe::Rot, "Das Update hat nicht geklappt".into(), f.clone(), suchen("Noch einmal"), None),
    };
    let mut rechts: Teile = Vec::new();
    if let Some(v) = neu {
        rechts.push(Retained::into_super(Retained::into_super(knopf(mtm, h, "Was ist neu", { let (t, v) = (tun.clone(), v.to_string()); move || t(Aktion::Neuigkeiten(v.clone())) }))));
    }
    if let Some((name, a)) = k {
        rechts.push(Retained::into_super(Retained::into_super(knopf(mtm, h, name, { let t = tun.clone(); move || t(a.clone()) }))));
    }
    let laedt = if let Update::Laedt(_, a) = s.update { Some(a) } else { None };
    if s.update == Update::Sucht || laedt.is_some_and(|a| a >= 1.0) {
        rechts.push(Retained::into_super(kreisel(mtm, &titel)));
    }
    for r in &rechts {
        // Sonst zieht die Reihe den ersten Knopf in die Breite.
        r.setContentHuggingPriority_forOrientation(999.0, NSLayoutConstraintOrientation::Horizontal);
        r.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
    }
    let rechts = (!rechts.is_empty()).then(|| {
        let r = reihe(mtm, &rechts.iter().map(|v| &**v).collect::<Vec<_>>(), 8.0);
        r.setHuggingPriority_forOrientation(999.0, NSLayoutConstraintOrientation::Horizontal);
        r
    });
    let breit = SPALTE - 20.0 - 32.0 - rechts.as_ref().map_or(0.0, |r| r.fittingSize().width + 12.0);
    let (titel_, satz) = (text(mtm, &titel, Schrift::Koerper, false), absatz(mtm, &satz, Schrift::Zeile, true, breit));
    let b = laedt.filter(|a| *a < 1.0).map(|a| balken(mtm, &titel, a));
    let mut worte: Vec<&NSView> = vec![&titel_, &satz];
    worte.extend(b.as_deref().map(|b| b as &NSView));
    let z = fuellzeile(mtm, &zeichen(mtm, sym, farbe, 22.0, 6.0, 11.0), &volle_spalte(mtm, &worte, 2.0), rechts.as_deref().map(|r| r as &NSView), 10.0);
    Retained::into_super(z)
}

/// Ein Modell lädt: Anteil, Menge und Balken unter dem Namen.
fn ladezeile(mtm: MainThreadMarker, bild: (&str, Farbe), titel: &str, anteil: f64, ganz: &str) -> Retained<NSView> {
    let satz = text(mtm, &format!("Wird geladen, {:.0} % von {ganz}", anteil * 100.0), Schrift::Zeile, true);
    let worte = volle_spalte(mtm, &[&text(mtm, titel, Schrift::Koerper, false), &satz, &balken(mtm, titel, anteil)], 2.0);
    Retained::into_super(fuellzeile(mtm, &zeichen(mtm, bild.0, bild.1, 22.0, 6.0, 11.0), &worte, None, 10.0))
}

/// Steht dort, wo eben noch das Gelöschte stand.
fn geloeschtzeile(mtm: MainThreadMarker, h: &Halter, tun: &Tun, was: &str) -> Retained<NSView> {
    let k = listenknopf(mtm, h, tun, "Rückgängig", Aktion::Rueckgaengig);
    Retained::into_super(reihe(mtm, &[&text(mtm, was, Schrift::Koerper, true), &luft(mtm), &k], 8.0))
}

fn modelle(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Teile {
    // Name, Aufgabe und Herkunft, Größe, liegt vor, wird geholt, holen, löschen.
    let modell = |bild, name: &str, wozu: &str, groesse: &str, da: bool, laedt: Option<f64>, holen: Aktion, weg: Modell| match laedt {
        Some(a) => ladezeile(mtm, bild, name, a, groesse),
        None if !da => knopfzeile(mtm, h, tun, bild, (name, &format!("{wozu}\nNicht geladen, {groesse}")), "Laden", holen),
        None => knopfzeile(mtm, h, tun, bild, (name, &format!("{wozu}\nBereit, {groesse}")), "Löschen …", Aktion::ModellLoeschen(weg)),
    };
    let schnell = s.lage.zustand != Zustand::OhneModell;
    let (sym, farbe, titel) = match (schnell, s.genaues_modell) {
        _ if s.laedt_modell.is_some() || s.laedt_genaues_modell.is_some() => ("arrow.down", Farbe::Blau, "Ein Modell wird geladen"),
        (true, true) => ("checkmark", Farbe::Gruen, "Beide Modelle sind bereit"),
        (true, false) => ("checkmark", Farbe::Gruen, "Das schnelle Modell ist bereit"),
        (false, _) => ("exclamationmark.triangle.fill", Farbe::Orange, "Das Sprachmodell fehlt"),
    };
    vec![
        kopf(mtm, (sym, farbe), titel, "Geladen wird einmal, danach arbeiten beide ohne Internet.", None),
        platte(
            mtm,
            &[
                &modell(("hare.fill", Farbe::Blau), "Sofort: Parakeet Ultra", "Schreibt mit, während du sprichst. Ohne dieses Modell geht kein Diktat.", "632 MB", schnell, s.laedt_modell, Aktion::ModellHolen, Modell::Sofort),
                &modell(("checkmark.seal.fill", Farbe::Violett), "Genau: Cohere Transcribe 2", "Hört am Ende noch einmal hin und verbessert den Text.", "1,7 GB", s.genaues_modell, s.laedt_genaues_modell, Aktion::GenauesModellHolen, Modell::Genau),
            ],
        ),
        klein(mtm, "Parakeet Ultra von NVIDIA, umgesetzt von FluidInference (CC BY 4.0). Transcribe 2: Built by Cohere, quantized by FluidVoice (Apache 2.0), enger gepackt von PJ Labs."),
    ]
}

/// Kopiert einen Text und zeigt danach kurz einen Haken.
fn kopierknopf(mtm: MainThreadMarker, h: &Halter, tun: &Tun, inhalt: &str) -> Retained<NSButton> {
    let k = symbolknopf(mtm, h, "doc.on.doc", "Kopieren", || {});
    let (t, inhalt, da) = (tun.clone(), inhalt.to_string(), k.clone());
    h.verbinden(&k, move |_| {
        t(Aktion::Kopieren(inhalt.clone()));
        bestaetigen(&da, "Kopiert");
    });
    k
}

/// Knopf am Ende einer Listenzeile.
fn listenknopf(mtm: MainThreadMarker, h: &Halter, tun: &Tun, name: &str, a: Aktion) -> Retained<NSButton> {
    let t = tun.clone();
    let k = knopf(mtm, h, name, move || t(a.clone()));
    k.setControlSize(NSControlSize::Small);
    k.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
    k
}

fn woerterbuch(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, f: &Felder) -> Teile {
    let hinzu = {
        let (t, a, b) = (tun.clone(), f.von.clone(), f.nach.clone());
        move || t(Aktion::KorrekturNeu(a.stringValue().to_string(), b.stringValue().to_string()))
    };
    // Eingabetaste im zweiten Feld wirkt wie der Knopf.
    f.nach.cell().inspect(|c| c.setSendsActionOnEndEditing(false));
    h.verbinden(&f.nach, { let hinzu = hinzu.clone(); move |_| hinzu() });
    let k = knopf(mtm, h, "Hinzufügen", hinzu);
    k.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
    let felder = gleich_breit(mtm, &[&f.von, &f.nach], 8.0);
    let titel = match s.e.korrekturen.len() {
        0 => "Noch keine Einträge".into(),
        1 => "1 Eintrag".into(),
        n => format!("{n} Einträge"),
    };
    let mut tabelle = vec![knopfzeile(mtm, h, tun, ("square.and.arrow.down.fill", Farbe::Blau), ("Importieren", "Ergänzt Einträge aus einer CSV-Datei, vorhandene bleiben"), "Auswählen …", Aktion::WoerterbuchEinlesen)];
    if !s.e.korrekturen.is_empty() {
        tabelle.push(knopfzeile(mtm, h, tun, ("square.and.arrow.up.fill", Farbe::Gruen), ("Exportieren", "Als CSV-Datei, auch für Numbers und Excel"), "Sichern …", Aktion::WoerterbuchAusgeben));
    }
    let mut teile = vec![
        kopf(mtm, ("character.book.closed.fill", Farbe::Tuerkis), &titel, "Ersetzt ganze Wörter und Wortfolgen nach dem Erkennen, zum Beispiel Eigennamen.", None),
        platte(mtm, &[&reihe(mtm, &[&felder, &k], 8.0)]),
        platte(mtm, &tabelle.iter().map(|z| &**z).collect::<Vec<_>>()),
    ];
    let mut zeilen: Teile = s.e.korrekturen.iter().map(|e| {
        let weg = listenknopf(mtm, h, tun, "Entfernen", Aktion::KorrekturWeg(e.id.clone()));
        let worte = spalte(mtm, &[&text(mtm, &e.nach, Schrift::Koerper, false), &text(mtm, &format!("statt „{}“", e.von), Schrift::Zeile, true)], 2.0);
        Retained::into_super(reihe(mtm, &[&worte, &luft(mtm), &weg], 8.0))
    }).collect();
    if let Some(Geloescht::Wort(i, k)) = &s.geloescht {
        zeilen.insert((*i).min(zeilen.len()), geloeschtzeile(mtm, h, tun, &format!("„{}“ entfernt", k.nach)));
    }
    if !zeilen.is_empty() {
        teile.push(platte(mtm, &zeilen.iter().map(|z| &**z).collect::<Vec<_>>()));
    }
    teile
}

fn verlauf(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Teile {
    let t = tun.clone();
    let dauer: Vec<String> = AUFBEWAHRUNG.iter().map(|t| tage(*t)).collect();
    let jetzt = AUFBEWAHRUNG.iter().position(|t| *t == s.e.aufbewahrung).unwrap_or(2);
    let dauer = wahl(mtm, h, "Aufbewahren", &dauer, jetzt, move |i| {
        if let Some(tage) = AUFBEWAHRUNG.get(i) {
            t(Aktion::Aufbewahrung(*tage));
        }
    });
    let suche = s.suche.trim();
    let (alle, fehler) = match &s.eintraege {
        Ok(e) => (e.as_slice(), None),
        Err(f) => (&[][..], Some(format!("{f} Die Datei bleibt unverändert."))),
    };
    let funde = gefunden(alle, suche);
    let anzahl_funde = funde.len();
    // Das eben gelöschte Diktat behält seinen Platz, dort steht „Rückgängig“.
    let weg = if let Some(Geloescht::Diktat(e)) = &s.geloescht { Some(e) } else { None };
    let mut reihen = funde.clone();
    if let Some(e) = weg {
        reihen.insert(reihen.partition_point(|f| f.zeit > e.zeit), e);
    }
    let anzahl = |n: usize| if n == 1 { "1 Diktat".to_string() } else { format!("{n} Diktate") };
    let mut teile = Teile::new();
    if let Some(f) = &fehler {
        teile.push(Retained::into_super(hinweis(mtm, f, None, None, SPALTE)));
    }
    if !funde.is_empty() {
        let titel = if suche.is_empty() { anzahl(alle.len()) } else { format!("{anzahl_funde} von {}", anzahl(alle.len())) };
        let satz = if anzahl_funde > HOECHSTENS {
            format!("Die neuesten {HOECHSTENS} werden gezeigt. Ältere findest du mit der Suche.")
        } else if suche.is_empty() {
            "Verschlüsselt auf diesem Mac, die neuesten zuerst.".into()
        } else {
            format!("Mit „{suche}“ im Text")
        };
        teile.push(kopf(mtm, ("clock.fill", Farbe::Orange), &titel, &satz, None));
    }
    // Wer sucht, will nur die Funde sehen.
    if suche.is_empty() {
        let mut oben = vec![
            schalterzeile(mtm, h, tun, ("lock.fill", Farbe::Gruen), ("Diktate merken", if s.e.verlauf { "Verschlüsselt auf diesem Mac" } else { "Nach dem Einfügen bleibt nichts zurück" }), s.e.verlauf, Aktion::VerlaufFuehren),
            zeile(mtm, ("calendar", Farbe::Blau), ("Aufbewahren", "Ältere Diktate löscht Vellum selbst"), Some((&dauer, 120.0))),
        ];
        if !alle.is_empty() {
            oben.push(knopfzeile(mtm, h, tun, ("trash.fill", Farbe::Rot), ("Alle Diktate löschen", "Lässt sich nicht rückgängig machen"), "Alle löschen …", Aktion::VerlaufLoeschen));
        }
        teile.push(platte(mtm, &oben.iter().map(|z| &**z).collect::<Vec<_>>()));
    }
    if reihen.is_empty() && fehler.is_none() {
        teile.push(if !suche.is_empty() {
            leere(mtm, "magnifyingglass", "Keine Ergebnisse", &format!("Kein Diktat enthält „{suche}“."), SPALTE)
        } else if s.e.verlauf {
            leere(mtm, "clock", "Keine Diktate", "Neue Diktate erscheinen hier.", SPALTE)
        } else {
            leere(mtm, "clock", "Verlauf ist aus", "Nach dem Einfügen bleibt nichts zurück.", SPALTE)
        });
    }
    let format = |tag, uhr| {
        let f = NSDateFormatter::new();
        f.setDateStyle(tag);
        f.setTimeStyle(uhr);
        f.setDoesRelativeDateFormatting(true);
        f
    };
    let (tag, uhr) = (format(NSDateFormatterStyle::FullStyle, NSDateFormatterStyle::NoStyle), format(NSDateFormatterStyle::NoStyle, NSDateFormatterStyle::ShortStyle));
    // Nach Tagen gegliedert: „Heute“, „Gestern“, dann das Datum.
    let mut tage: Vec<(String, Teile)> = Vec::new();
    for e in reihen.iter().take(HOECHSTENS) {
        let geloescht = weg.is_some_and(|w| w.id == e.id);
        let wann = NSDate::dateWithTimeIntervalSinceReferenceDate(e.zeit);
        let zeit = text(mtm, &uhr.stringFromDate(&wann).to_string(), Schrift::Zeile, true);
        zeit.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
        let tat = |a: Aktion| {
            let t = tun.clone();
            move || t(a.clone())
        };
        let kopieren = kopierknopf(mtm, h, tun, &e.text);
        let weg = symbolknopf(mtm, h, "trash", "Löschen", tat(Aktion::EintragLoeschen(e.id.clone())));
        let rechts = reihe(mtm, &[&zeit, &kopieren, &weg], 6.0);
        rechts.setHuggingPriority_forOrientation(999.0, NSLayoutConstraintOrientation::Horizontal);
        let worte = absatz(mtm, &e.text, Schrift::Koerper, false, SPALTE - 20.0 - 32.0 - 10.0 - rechts.fittingSize().width);
        worte.setSelectable(true);
        worte.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
        let zeile = fuellzeile(mtm, &zeichen(mtm, "text.quote", Farbe::Violett, 22.0, 6.0, 11.0), &volle_spalte(mtm, &[&worte], 0.0), Some(&rechts), 10.0);
        let zeile = if geloescht { geloeschtzeile(mtm, h, tun, "Diktat gelöscht") } else { Retained::into_super(zeile) };
        let name = gross_vorn(&tag.stringFromDate(&wann).to_string());
        match tage.last_mut().filter(|t| t.0 == name) {
            Some(t) => t.1.push(zeile),
            None => tage.push((name, vec![zeile])),
        }
    }
    for (name, zeilen) in &tage {
        teile.push(abschnitt(mtm, name));
        teile.push(platte(mtm, &zeilen.iter().map(|z| &**z).collect::<Vec<_>>()));
    }
    teile
}

/// „heute“ steht hier als Überschrift, also groß.
fn gross_vorn(t: &str) -> String {
    let mut z = t.chars();
    z.next().map_or(String::new(), |c| c.to_uppercase().chain(z).collect())
}

/// Einträge mit dem Suchwort, die neuesten zuerst. Groß und klein ist gleich.
fn gefunden<'a>(alle: &'a [Eintrag], suche: &str) -> Vec<&'a Eintrag> {
    let suche = suche.trim().to_lowercase();
    alle.iter().rev().filter(|e| suche.is_empty() || e.text.to_lowercase().contains(&suche)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suche_findet_ohne_gross_und_klein() {
        let e = |id: &str, text: &str| Eintrag { id: id.into(), text: text.into(), zeit: 0.0 };
        let alle = [e("1", "Äpfel kaufen"), e("2", "Termin am Montag"), e("3", "Zwei äpfel")];
        let ids = |suche: &str| gefunden(&alle, suche).iter().map(|e| e.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(" ÄPFEL "), ["3", "1"]);
        assert_eq!(ids(""), ["3", "2", "1"]);
        assert!(ids("Birne").is_empty());
    }
}
