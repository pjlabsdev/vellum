//! Die Seiten des Hauptfensters. Sie füllen eine Spalte fester Breite; Rahmen, Seitenleiste und Suche stehen in `fenster.rs`.
use super::bausteine::*;
use super::{Aktion, Modell, Seite, Stand, Tun, Wofuer, popover};
use crate::einstellungen::{AUFBEWAHRUNG, Modus};
use crate::mac::aufnahme::Freigabe;
use crate::mac::diktat::Zustand;
use crate::verlauf::Eintrag;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::*;
use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle};

/// Mehr Einträge auf einmal machen den Aufbau träge; ältere bleiben gespeichert.
const HOECHSTENS: usize = 200;
/// Breite der Spalte.
pub const SPALTE: f64 = 540.0;

/// Reihenfolge, Name und Symbol in der Seitenleiste.
pub const ALLE: [(Seite, &str, &str, Farbe); 7] = [
    (Seite::Uebersicht, "Übersicht", "house.fill", Farbe::Akzent),
    (Seite::Diktat, "Diktat", "mic.fill", Farbe::Rot),
    (Seite::Verlauf, "Verlauf", "clock.fill", Farbe::Orange),
    (Seite::Woerterbuch, "Wörterbuch", "character.book.closed.fill", Farbe::Tuerkis),
    (Seite::Korrektur, "Korrektur", "wand.and.stars", Farbe::Indigo),
    (Seite::Modelle, "Modelle", "cpu", Farbe::Blau),
    (Seite::Allgemein, "Allgemein", "gearshape.fill", Farbe::Grau),
];

pub fn name(seite: Seite) -> &'static str {
    ALLE.iter().find(|a| a.0 == seite).map_or("", |a| a.1)
}

/// Eingabefelder des Wörterbuchs. Sie überdauern jeden Neuaufbau, sonst wäre Getipptes beim nächsten Ereignis weg.
pub struct Felder {
    pub von: Retained<NSTextField>,
    pub nach: Retained<NSTextField>,
}

impl Felder {
    pub fn neu(mtm: MainThreadMarker) -> Self {
        let feld = |platzhalter: &str| {
            let f = NSTextField::textFieldWithString(&ns(""), mtm);
            f.setPlaceholderString(Some(&ns(platzhalter)));
            f.setAccessibilityLabel(Some(&ns(platzhalter)));
            f
        };
        Self { von: feld("Was Vellum versteht"), nach: feld("So soll es geschrieben sein") }
    }
}

type Teile = Vec<Retained<NSView>>;

pub fn bauen(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, felder: &Felder) -> Retained<NSView> {
    let mut teile: Teile = Vec::new();
    // Die Übersicht zeigt die Meldung schon unter ihren Hinweisen.
    if let Some(m) = s.meldung.as_ref().filter(|_| s.seite != Seite::Uebersicht) {
        teile.push(Retained::into_super(hinweis(mtm, m, None, None, SPALTE)));
    }
    teile.extend(match s.seite {
        Seite::Uebersicht => uebersicht(mtm, h, s, tun),
        Seite::Diktat => diktat(mtm, h, s, tun),
        Seite::Verlauf => verlauf(mtm, h, s, tun),
        Seite::Woerterbuch => woerterbuch(mtm, h, s, tun, felder),
        Seite::Korrektur => korrektur(mtm, h, s, tun),
        Seite::Modelle => modelle(mtm, h, s, tun),
        Seite::Allgemein => allgemein(mtm, h, s, tun),
    });
    let teile: Vec<&NSView> = teile.iter().map(|t| &**t).collect();
    let v = volle_spalte(mtm, &teile, 12.0);
    breite(&v, SPALTE);
    Retained::into_super(v)
}

fn uebersicht(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Teile {
    let kopf = popover::kopf(mtm, s);
    let laeuft = s.lage.zustand == Zustand::Aufnahme;
    let oben = if laeuft || s.lage.zustand == Zustand::Bereit {
        let t = tun.clone();
        let k = knopf(mtm, h, if laeuft { "Diktat beenden" } else { "Diktat starten" }, move || t(Aktion::StartStopp));
        k.setBezelColor(Some(&Farbe::Akzent.ns()));
        k.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
        Retained::into_super(reihe(mtm, &[&kopf, &k], 8.0))
    } else {
        kopf
    };
    let mut teile = vec![oben];
    teile.extend(popover::mitte(mtm, h, s, tun, SPALTE));
    teile
}

fn klein(mtm: MainThreadMarker, t: &str) -> Retained<NSView> {
    Retained::into_super(Retained::into_super(absatz(mtm, t, Schrift::Unterzeile, true, SPALTE)))
}

/// Überschrift über einer Fläche.
fn abschnitt(mtm: MainThreadMarker, t: &str) -> Retained<NSView> {
    Retained::into_super(Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&text(mtm, t, Schrift::Betont, false), 6.0, 2.0, -4.0))
}

/// Zeilen auf einer gemeinsamen Fläche, durch feine Linien getrennt.
fn platte(mtm: MainThreadMarker, zeilen: &[&NSView]) -> Retained<NSView> {
    let mut teile: Vec<Retained<NSView>> = Vec::new();
    for (i, z) in zeilen.iter().enumerate() {
        if i > 0 {
            let l = Flaeche::neu(mtm, Fuellung::Linie, 0.0);
            hoehe(&l, 0.5);
            teile.push(Retained::into_super(Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&l, 0.0, 12.0, 0.0)));
        }
        teile.push(Retained::into_super(Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(z, 10.0, 12.0, 10.0)));
    }
    let teile: Vec<&NSView> = teile.iter().map(|v| &**v).collect();
    Retained::into_super(Flaeche::neu(mtm, Fuellung::Kachel, 14.0).mit(&volle_spalte(mtm, &teile, 0.0), 0.0, 0.0, 0.0))
}

/// Farbige Symbolkachel, Titel, Erklärung und rechts das Steuerelement, das `platz` Punkte braucht.
fn zeile(mtm: MainThreadMarker, bild: (&str, Farbe), worte: (&str, &str), rechts: Option<(&NSControl, f64)>) -> Retained<NSView> {
    let k = zeichen(mtm, bild.0, bild.1, 26.0, 7.0, 13.0);
    let breit = SPALTE - 24.0 - 36.0 - rechts.map_or(0.0, |r| r.1 + 10.0);
    let worte = spalte(mtm, &[&text(mtm, worte.0, Schrift::Koerper, false), &absatz(mtm, worte.1, Schrift::Unterzeile, true, breit)], 1.0);
    let links = reihe(mtm, &[&k, &worte], 10.0);
    let luft = luft(mtm);
    let mut teile: Vec<&NSView> = vec![&links, &luft];
    if let Some((r, _)) = rechts {
        r.setControlSize(NSControlSize::Small);
        r.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
        teile.push(r);
    }
    Retained::into_super(reihe(mtm, &teile, 0.0))
}

fn schalterzeile(mtm: MainThreadMarker, h: &Halter, tun: &Tun, bild: (&str, Farbe), worte: (&str, &str), an: bool, aktion: fn(bool) -> Aktion) -> Retained<NSView> {
    let t = tun.clone();
    zeile(mtm, bild, worte, Some((&schalter(mtm, h, worte.0, an, move |an| t(aktion(an))), 34.0)))
}

fn knopfzeile(mtm: MainThreadMarker, h: &Halter, tun: &Tun, bild: (&str, Farbe), worte: (&str, &str), knopftext: &str, a: Aktion) -> Retained<NSView> {
    let t = tun.clone();
    zeile(mtm, bild, worte, Some((&knopf(mtm, h, knopftext, move || t(a.clone())), 76.0)))
}

fn tastenzeile(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, fuer: Wofuer, satz: &str, anzeige: &str) -> Retained<NSView> {
    let (satz, anzeige) = if s.nimmt_kombination_auf == Some(fuer) { ("Drücke jetzt die neue Kombination. Escape bricht ab.", "Warte …") } else { (satz, anzeige) };
    knopfzeile(mtm, h, tun, ("keyboard.fill", Farbe::Grau), ("Tastenkombination", satz), anzeige, Aktion::KombinationAufnehmen(fuer))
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
    let genau = ("checkmark.seal.fill", Farbe::Akzent);
    let genau = match s.laedt_genaues_modell {
        Some(a) => zeile(mtm, genau, ("Genau hören", &format!("Das genaue Modell wird geladen, {:.0} % von 1,7 GB", a * 100.0)), None),
        None if s.genaues_modell => schalterzeile(mtm, h, tun, genau, ("Genau hören", "Am Ende hört ein zweites, größeres Modell noch einmal hin"), s.e.genau, Aktion::Genau),
        None => knopfzeile(mtm, h, tun, genau, ("Genau hören", "Braucht das genaue Modell, einmalig 1,7 GB"), "Laden", Aktion::GenauesModellHolen),
    };
    vec![
        platte(
            mtm,
            &[
                &schalterzeile(mtm, h, tun, ("mic.fill", Farbe::Rot), ("Vellum hört auf die Tasten", if s.aktiv { "Gilt bis zum Beenden" } else { "Die Tastenkombination tut nichts" }), s.aktiv, Aktion::Aktiv),
                &tastenzeile(mtm, h, s, tun, Wofuer::Diktat, "Gilt in allen Apps", &s.kombination),
                &zeile(mtm, ("hand.tap.fill", Farbe::Violett), ("Auslösen", satz), Some((&modus, 120.0))),
            ],
        ),
        abschnitt(mtm, "Text"),
        platte(
            mtm,
            &[
                &schalterzeile(mtm, h, tun, ("bolt.fill", Farbe::Blau), ("Beim Sprechen mitschreiben", "Sonst erscheint der Text erst am Ende"), s.e.live, Aktion::Live),
                &genau,
                &schalterzeile(mtm, h, tun, ("text.bubble.fill", Farbe::Violett), ("Sprachbefehle", "„Neue Zeile“, „neuer Absatz“ und „lösch das“ mit kurzer Pause davor und danach"), s.e.sprachbefehle, Aktion::Sprachbefehle),
                &schalterzeile(mtm, h, tun, ("scissors", Farbe::Orange), ("Füllwörter weglassen", "„Äh“ und „ähm“ kommen nicht in den Text"), s.e.ohne_fuellwoerter, Aktion::OhneFuellwoerter),
            ],
        ),
        abschnitt(mtm, "Anzeige"),
        platte(mtm, &[&schalterzeile(mtm, h, tun, ("waveform", Farbe::Gruen), ("Aufnahme anzeigen", "Kleine Anzeige am unteren Bildschirmrand"), s.e.anzeige, Aktion::Anzeige)]),
    ]
}

fn allgemein(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Teile {
    let freigabe = |bild, titel, wofuer: &str, da: bool, a: Aktion| {
        let satz = if da { format!("Freigegeben. {wofuer}") } else { format!("Fehlt noch. {wofuer}") };
        knopfzeile(mtm, h, tun, bild, (titel, &satz), if da { "Ansehen …" } else { "Freigeben …" }, a)
    };
    let farbe = |da: bool| if da { Farbe::Gruen } else { Farbe::Orange };
    let mikrofon = s.mikrofon == Freigabe::Erteilt;
    vec![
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
        klein(mtm, &format!("Vellum {} · PJ Labs · Alles rechnet auf diesem Mac.", s.fassung)),
    ]
}

fn modelle(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Teile {
    // Name, Aufgabe und Herkunft, Größe, liegt vor, wird geholt, holen, löschen.
    let modell = |bild, name: &str, wozu: &str, groesse: &str, da: bool, laedt: Option<f64>, holen: Aktion, weg: Option<Aktion>| match laedt {
        Some(a) => zeile(mtm, bild, (name, &format!("{wozu}\nWird geladen, {:.0} % von {groesse}", a * 100.0)), None),
        None if !da => knopfzeile(mtm, h, tun, bild, (name, &format!("{wozu}\nNicht geladen, {groesse}")), "Laden", holen),
        None => {
            let satz = format!("{wozu}\nBereit, {groesse}");
            match weg {
                Some(weg) => knopfzeile(mtm, h, tun, bild, (name, &satz), "Löschen …", weg),
                None => zeile(mtm, bild, (name, &satz), None),
            }
        }
    };
    let schnell = s.lage.zustand != Zustand::OhneModell;
    vec![
        platte(
            mtm,
            &[
                &modell(("hare.fill", Farbe::Blau), "Sofort: Parakeet Ultra", "Schreibt mit, während du sprichst. Ohne dieses Modell geht kein Diktat.", "632 MB", schnell, s.laedt_modell, Aktion::ModellHolen, None),
                &modell(("checkmark.seal.fill", Farbe::Akzent), "Genau: Cohere Transcribe 2", "Hört am Ende noch einmal hin und verbessert den Text.", "1,7 GB", s.genaues_modell, s.laedt_genaues_modell, Aktion::GenauesModellHolen, Some(Aktion::ModellLoeschen(Modell::Genau))),
                &modell(
                    ("wand.and.stars", Farbe::Indigo),
                    "Korrektur: Vellum Deutsch Lokal",
                    if s.korrekturmodell && !s.korrekturmodell_eigen { "Verbessert markierten Text. Vellum 2 nutzt die Kopie von Vellum 1 mit." } else { "Verbessert markierten Text auf Tastendruck." },
                    "1,1 GB",
                    s.korrekturmodell,
                    s.laedt_korrekturmodell,
                    Aktion::KorrekturmodellHolen,
                    s.korrekturmodell_eigen.then_some(Aktion::ModellLoeschen(Modell::Korrektur)),
                ),
            ],
        ),
        klein(mtm, "Geladen wird einmal, danach arbeiten alle Modelle ohne Internet."),
        klein(mtm, "Parakeet Ultra von NVIDIA, umgesetzt von FluidInference (CC BY 4.0). Transcribe 2: Built by Cohere, quantized by FluidVoice (Apache 2.0), enger gepackt von PJ Labs. Vellum Deutsch Lokal von PJ Labs."),
    ]
}

fn korrektur(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Teile {
    let bild = ("cpu", Farbe::Blau);
    let modell = match s.laedt_korrekturmodell {
        Some(a) => zeile(mtm, bild, ("Korrekturmodell", &format!("Wird geladen, {:.0} % von 1,1 GB", a * 100.0)), None),
        None if s.korrekturmodell => zeile(mtm, bild, ("Korrekturmodell", "Bereit, rechnet nur auf diesem Mac"), None),
        None => knopfzeile(mtm, h, tun, bild, ("Korrekturmodell", "Einmalig 1,1 GB laden, danach ohne Internet"), "Laden", Aktion::KorrekturmodellHolen),
    };
    let p = platte(
        mtm,
        &[
            &schalterzeile(mtm, h, tun, ("wand.and.stars", Farbe::Indigo), ("Markierten Text korrigieren", "Rechtschreibung, Grammatik und Zeichensetzung"), s.e.auswahl, Aktion::Auswahl),
            &tastenzeile(mtm, h, s, tun, Wofuer::Auswahl, "Text markieren, dann drücken", &s.auswahl_kombination),
            &modell,
        ],
    );
    vec![p, klein(mtm, "Im Zweifel bleibt dein Text, wie er ist. Diktate ändert die Korrektur nie von selbst.")]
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
    k.setBezelColor(Some(&Farbe::Akzent.ns()));
    k.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
    let felder = gleich_breit(mtm, &[&f.von, &f.nach], 8.0);
    let mut teile = vec![platte(mtm, &[&reihe(mtm, &[&felder, &k], 8.0)])];
    let zeilen: Teile = s.e.korrekturen.iter().map(|e| {
        let weg = listenknopf(mtm, h, tun, "Entfernen", Aktion::KorrekturWeg(e.id.clone()));
        let worte = spalte(mtm, &[&text(mtm, &e.nach, Schrift::Koerper, false), &text(mtm, &format!("statt „{}“", e.von), Schrift::Unterzeile, true)], 1.0);
        Retained::into_super(reihe(mtm, &[&worte, &luft(mtm), &weg], 8.0))
    }).collect();
    if !zeilen.is_empty() {
        teile.push(platte(mtm, &zeilen.iter().map(|z| &**z).collect::<Vec<_>>()));
    }
    teile.push(klein(mtm, "Ersetzt ganze Wörter und Wortfolgen nach dem Erkennen, zum Beispiel Eigennamen."));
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
    let mut oben = vec![
        schalterzeile(mtm, h, tun, ("clock.fill", Farbe::Orange), ("Diktate merken", if s.e.verlauf { "Verschlüsselt auf diesem Mac" } else { "Nach dem Einfügen bleibt nichts zurück" }), s.e.verlauf, Aktion::VerlaufFuehren),
        zeile(mtm, ("calendar", Farbe::Blau), ("Aufbewahren", "Ältere Diktate löscht Vellum selbst"), Some((&dauer, 120.0))),
    ];
    let zeit = NSDateFormatter::new();
    zeit.setDateStyle(NSDateFormatterStyle::MediumStyle);
    zeit.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    zeit.setDoesRelativeDateFormatting(true);
    let (alle, fehler) = match &s.eintraege {
        Ok(e) => (e.as_slice(), None),
        Err(f) => (&[][..], Some(format!("{f} Die Datei bleibt unverändert."))),
    };
    let funde = gefunden(alle, &s.suche);
    let anzahl = |n: usize| if n == 1 { "1 Diktat".to_string() } else { format!("{n} Diktate") };
    let satz = match fehler {
        Some(f) => f,
        None if alle.is_empty() => "Noch keine Diktate gemerkt.".into(),
        None if funde.is_empty() => format!("Kein Diktat enthält „{}“.", s.suche.trim()),
        None if funde.len() > HOECHSTENS => format!("{}, die neuesten {HOECHSTENS} werden gezeigt. Ältere findest du mit der Suche.", anzahl(funde.len())),
        None if s.suche.trim().is_empty() => anzahl(alle.len()),
        None => format!("{} von {} gefunden", funde.len(), anzahl(alle.len())),
    };
    if !alle.is_empty() {
        oben.push(knopfzeile(mtm, h, tun, ("trash.fill", Farbe::Rot), ("Alle Diktate löschen", "Lässt sich nicht rückgängig machen"), "Alle löschen …", Aktion::VerlaufLoeschen));
    }
    let mut teile = vec![platte(mtm, &oben.iter().map(|z| &**z).collect::<Vec<_>>()), klein(mtm, &satz)];
    let zeilen: Teile = funde.iter().take(HOECHSTENS).map(|e| {
        let wann = zeit.stringFromDate(&NSDate::dateWithTimeIntervalSinceReferenceDate(e.zeit)).to_string();
        let kopieren = listenknopf(mtm, h, tun, "Kopieren", Aktion::Kopieren(e.text.clone()));
        let weg = listenknopf(mtm, h, tun, "Löschen", Aktion::EintragLoeschen(e.id.clone()));
        let oben = reihe(mtm, &[&text(mtm, &wann, Schrift::Unterzeile, true), &luft(mtm), &kopieren, &weg], 6.0);
        let worte = absatz(mtm, &e.text, Schrift::Koerper, false, SPALTE - 24.0);
        worte.setSelectable(true);
        Retained::into_super(volle_spalte(mtm, &[&oben, &worte], 4.0))
    }).collect();
    if !zeilen.is_empty() {
        teile.push(platte(mtm, &zeilen.iter().map(|z| &**z).collect::<Vec<_>>()));
    }
    teile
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
