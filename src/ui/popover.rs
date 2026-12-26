//! Fenster unter dem Symbol in der Menüleiste, aufgebaut wie das des Studio Monitor: Kopf mit Zustand und Zahl, das Diktat, drei Knöpfe zum
//! Auslösen, Kacheln und Menüzeilen. Alles Weitere steht im Hauptfenster (`fenster.rs`), dessen Übersicht dieselben Teile zeigt.
use super::bausteine::*;
use super::{Aktion, Seite, Stand, Tun};
use crate::einstellungen::{Groesse, Modus};
use crate::mac::aufnahme::Freigabe;
use crate::mac::diktat::Zustand;
use crate::update::Update;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2::rc::Retained;
use objc2_app_kit::{NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSColor, NSControlSize, NSStackView, NSView};
use objc2_foundation::NSArray;

pub const BREITE: f64 = 340.0;
/// Höhe einer großen Kachel: zwei kleine samt Abstand.
const GROSS: f64 = 104.0;
/// Breite der Flächen, 10 Punkte Rand je Seite.
pub const INNEN: f64 = BREITE - 20.0;

pub fn titel(zustand: Zustand, aktiv: bool, holt: bool) -> &'static str {
    match zustand {
        Zustand::Laedt => "Modell wird geladen",
        Zustand::OhneModell if holt => "Modell wird geholt",
        Zustand::OhneModell => "Sprachmodell fehlt",
        Zustand::Bereit if !aktiv => "Ausgeschaltet",
        Zustand::Bereit => "Bereit",
        Zustand::Aufnahme => "Aufnahme läuft",
        Zustand::Erkennt => "Text wird erkannt",
    }
}

/// Zustand in wenigen Worten, für die Seitenleiste des Hauptfensters.
pub fn kurz(s: &Stand) -> String {
    match s.lage.zustand {
        Zustand::Bereit if s.aktiv => format!("Bereit, {}", s.kombination),
        _ => titel(s.lage.zustand, s.aktiv, s.laedt_modell.is_some()).into(),
    }
}

fn unterzeile(s: &Stand) -> String {
    match (s.lage.zustand, &s.lage.ziel) {
        (Zustand::Aufnahme | Zustand::Erkennt, Some(app)) => format!("Text geht an {app}"),
        (Zustand::OhneModell, _) => if s.laedt_modell.is_some() { "Danach arbeitet Vellum offline".into() } else { "Einmalig laden, dann offline".into() },
        (Zustand::Bereit | Zustand::Aufnahme, _) if s.aktiv => match s.e.modus {
            Modus::Halten => format!("{} halten und sprechen", s.kombination),
            Modus::Umschalten => format!("{} drücken und sprechen", s.kombination),
        },
        _ => "Vellum hört nicht zu".into(),
    }
}

pub fn statussymbol(zustand: Zustand, aktiv: bool) -> &'static str {
    match zustand {
        Zustand::Aufnahme => "waveform",
        Zustand::Erkennt => "ellipsis",
        Zustand::Bereit if aktiv => "mic.fill",
        Zustand::Bereit => "mic.slash.fill",
        _ => "arrow.down.circle",
    }
}

/// Millisekunden vom Ende des letzten Diktats bis zum Text.
fn tempo(s: &Stand) -> Option<String> {
    s.lage.erkennung_ms.filter(|_| s.lage.zustand == Zustand::Bereit).map(|ms| format!("{ms:.0}"))
}

/// Farbe und Symbol des Zustands; ohne Farbe ist Vellum nicht bereit.
pub fn zustandsbild(s: &Stand) -> (Option<Farbe>, &'static str) {
    let fehlt = s.mikrofon != Freigabe::Erteilt || !s.bedienungshilfen;
    match s.lage.zustand {
        Zustand::Aufnahme => (Some(Farbe::Rot), statussymbol(s.lage.zustand, s.aktiv)),
        Zustand::Erkennt => (Some(Farbe::Blau), statussymbol(s.lage.zustand, s.aktiv)),
        Zustand::Bereit if s.aktiv && fehlt => (Some(Farbe::Orange), "exclamationmark"),
        Zustand::Bereit if s.aktiv => (Some(Farbe::Gruen), statussymbol(s.lage.zustand, s.aktiv)),
        Zustand::OhneModell => (Some(Farbe::Orange), statussymbol(s.lage.zustand, s.aktiv)),
        _ => (None, statussymbol(s.lage.zustand, s.aktiv)),
    }
}

/// `zahl` zeigt rechts, wie schnell der letzte Text da war; die Übersicht im Hauptfenster hat dafür eine eigene Kachel und lässt den Rand
/// weg, damit der Kopf mit den Kacheln darunter abschließt.
pub fn kopf(mtm: MainThreadMarker, s: &Stand, zahl: bool) -> Retained<NSView> {
    let (farbe, sym) = zustandsbild(s);
    let kreis = Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&kreis(mtm, sym, farbe, 36.0, 16.0), 4.0, 4.0, 4.0);
    let worte = spalte(mtm, &[&text(mtm, titel(s.lage.zustand, s.aktiv, s.laedt_modell.is_some()), Schrift::Titel, false), &text(mtm, &unterzeile(s), Schrift::Unterzeile, true)], 1.0);
    let rechts = text(mtm, &tempo(s).filter(|_| zahl).map_or(String::new(), |ms| format!("{ms} ms")), Schrift::Titel, true);
    rechts.setToolTip(Some(&ns("Letztes Diktat, vom Ende bis zum Text")));
    let r = reihe(mtm, &[&kreis, &worte, &luft(mtm), &rechts], 12.0);
    if zahl {
        rand(&r, 16.0, 16.0, 12.0);
    } else {
        rand(&r, 0.0, 0.0, 2.0);
    }
    Retained::into_super(r)
}

/// Was gerade fehlt, jeweils mit dem Knopf, der es behebt.
fn hinweise(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, breit: f64) -> Vec<Retained<NSView>> {
    let mut alle = Vec::new();
    let mut dazu = |titel: &str, satz: Option<&str>, k: Option<(&str, Aktion)>| {
        let k = k.map(|(name, a)| {
            let t = tun.clone();
            let k = knopf(mtm, h, name, move || t(a.clone()));
            k.setControlSize(NSControlSize::Small);
            k
        });
        alle.push(Retained::into_super(hinweis(mtm, titel, satz, k.as_deref().map(|k| &***k), breit)));
    };
    if s.lage.zustand == Zustand::OhneModell && s.laedt_modell.is_none() {
        dazu("Das Sprachmodell fehlt", Some("Einmal 632 MB laden, danach arbeitet Vellum ohne Internet."), Some(("Laden", Aktion::ModellHolen)));
    }
    match s.mikrofon {
        Freigabe::Erteilt => {}
        Freigabe::Offen => dazu("Vellum darf noch nicht zuhören", Some("Ohne das Mikrofon geht kein Diktat."), Some(("Mikrofon freigeben", Aktion::Mikrofon))),
        Freigabe::Verweigert => dazu("Das Mikrofon ist gesperrt", Some("Schalte „Vellum 2“ in der Liste ein."), Some(("Systemeinstellungen öffnen", Aktion::Mikrofon))),
    }
    if !s.bedienungshilfen {
        dazu("Vellum darf noch nicht schreiben", Some("Schalte „Vellum 2“ in der Liste ein, die sich gleich öffnet. Erst dann kommt der Text in deine Apps."), Some(("Systemeinstellungen öffnen", Aktion::Bedienungshilfen)));
    }
    if let Update::Neu(v, _) | Update::Bereit(v) = &s.update {
        let (satz, k) = if let Update::Neu(..) = &s.update { ("Sieh dir an, was neu ist, und lade es mit einem Klick.", ("Ansehen …", Aktion::UpdateZeigen)) } else { ("Geladen und geprüft. Nach dem Neustart läuft die neue Version.", ("Jetzt neu starten", Aktion::UpdateEinsetzen)) };
        dazu(&format!("Vellum {v} ist da"), Some(satz), Some(k));
    }
    if let Update::Laedt(v, a) = &s.update {
        alle.push(Retained::into_super(if *a < 1.0 { fortschritt(mtm, &format!("Vellum {v} wird geladen"), &format!("{:.0} %", a * 100.0), *a) } else { fortschritt(mtm, &format!("Vellum {v} wird geprüft"), "Geladen", 1.0) }));
    }
    for (name, ganz, anteil) in [("Schnelles Modell", "632 MB", s.laedt_modell), ("Genaues Modell", "1,7 GB", s.laedt_genaues_modell)] {
        alle.extend(anteil.map(|a| Retained::into_super(fortschritt(mtm, name, &format!("{:.0} % von {ganz}", a * 100.0), a))));
    }
    let mut dazu = |titel: &str, satz: Option<&str>| alle.push(Retained::into_super(hinweis(mtm, titel, satz, None, breit)));
    for t in [&s.meldung, &s.lage.hinweis].into_iter().flatten() {
        dazu(t, None);
    }
    alle
}

/// Aus, Halten und Umschalten als drei Kacheln nebeneinander.
fn modi(mtm: MainThreadMarker, s: &Stand, tun: &Tun, hoch: f64) -> Retained<NSStackView> {
    let wahl = |name: &str, sym: &str, farbe: Farbe, an: bool, a: Aktion| {
        let t = tun.clone();
        wahlkachel(mtm, name, sym, farbe, an, hoch, move || t(a.clone()))
    };
    let halten = s.aktiv && s.e.modus == Modus::Halten;
    gleich_breit(
        mtm,
        &[
            &wahl("Aus", "power", Farbe::Grau, !s.aktiv, Aktion::Aktiv(false)),
            &wahl("Halten", "hand.tap.fill", Farbe::Akzent, halten, Aktion::Modus(Modus::Halten)),
            &wahl("Umschalten", "repeat", Farbe::Akzent, s.aktiv && !halten, Aktion::Modus(Modus::Umschalten)),
        ],
        8.0,
    )
}

/// Der Pegel der letzten Sekunden, solange aufgenommen wird.
fn pegel(mtm: MainThreadMarker, s: &Stand, breit: f64, hoch: f64) -> Option<Retained<Kurve>> {
    let t = s.lage.ton.as_ref().filter(|_| s.lage.zustand == Zustand::Aufnahme)?;
    let k = Kurve::neu(mtm, &t.ende(16_000 * 6));
    breite(&k, breit);
    hoehe(&k, hoch);
    Some(k)
}

/// Das laufende oder letzte Diktat: womit und wohin, der Pegel und der Text.
fn diktat(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, breit: f64, gross: bool) -> Retained<Flaeche> {
    let modelle = if s.e.genau && s.genaues_modell { "Parakeet Ultra und Cohere 2" } else { "Parakeet Ultra" };
    let (zeichen, titel, wert) = match (s.lage.zustand, &s.lage.ziel) {
        (Zustand::Aufnahme, Some(app)) => ("waveform", modelle, format!("Schreibt in {app}")),
        (Zustand::Aufnahme, None) => ("waveform", modelle, "Hört zu".into()),
        (Zustand::Erkennt, _) => ("ellipsis", modelle, "Hört noch einmal genau hin".into()),
        _ if s.lage.nicht_eingefuegt => ("text.quote", "Letztes Diktat", "Noch nicht eingefügt".into()),
        _ => ("text.quote", "Letztes Diktat", s.lage.ziel.as_ref().map_or("Fertig".into(), |app| format!("Steht in {app}"))),
    };
    let kopf = kachelkopf(mtm, (zeichen, Farbe::Violett), titel, &wert);
    let mut oben: Vec<Retained<NSView>> = vec![Retained::into_super(kopf), luft(mtm)];
    if s.lage.zustand == Zustand::Aufnahme {
        // Im Hauptfenster steht der Pegel schon groß in der Kachel darüber.
        oben.extend(pegel(mtm, s, 96.0, 24.0).filter(|_| !gross).map(Retained::into_super));
    } else if !s.lage.text.is_empty() {
        let (tun, inhalt) = (tun.clone(), s.lage.text.clone());
        let k = knopf(mtm, h, "Kopieren", || {});
        let da = k.clone();
        h.verbinden(&k, move |_| {
            tun(Aktion::Kopieren(inhalt.clone()));
            bestaetigen(&da, "Kopiert");
        });
        k.setControlSize(NSControlSize::Small);
        oben.push(Retained::into_super(Retained::into_super(k)));
    }
    let oben = reihe(mtm, &oben.iter().map(|v| &**v).collect::<Vec<_>>(), 8.0);
    let satz = match s.lage.zustand {
        Zustand::Aufnahme if s.e.live => "Der Text erscheint, während du sprichst.",
        Zustand::Aufnahme => "Der Text erscheint am Ende.",
        Zustand::Bereit if !s.e.verlauf => "Bleibt nur bis zum Kopieren.",
        _ => "Alles bleibt auf diesem Mac.",
    };
    let satz = text(mtm, satz, Schrift::Klein, true);
    let worte = absatz(mtm, &s.lage.text, Schrift::Zeile, false, breit - 20.0);
    worte.setMaximumNumberOfLines(6);
    let mut teile: Vec<&NSView> = vec![&oben];
    if !s.lage.text.is_empty() {
        teile.push(&worte);
    }
    teile.push(&satz);
    Flaeche::neu(mtm, Fuellung::Kachel, 14.0).mit(&volle_spalte(mtm, &teile, 8.0), 10.0, 10.0, 10.0)
}

/// Kachel mit großer Zahl: wie schnell der letzte Text da war, beim Sprechen der Pegel.
fn tempokachel(mtm: MainThreadMarker, s: &Stand) -> Retained<Flaeche> {
    let (sym, farbe, titel) = if s.lage.zustand == Zustand::Aufnahme { ("waveform", Farbe::Rot, "Aufnahme") } else { ("speedometer", Farbe::Tuerkis, "Tempo") };
    let kopf = reihe(mtm, &[&kreis(mtm, sym, Some(farbe), 28.0, 13.0), &text(mtm, titel, Schrift::ZeileMittel, true)], 8.0);
    let (wert, satz) = match (tempo(s), s.lage.zustand) {
        (Some(ms), _) => (grosswert(mtm, &ms, "ms"), "vom Ende bis zum Text"),
        (None, Zustand::Aufnahme) => (grosswert(mtm, "Hört zu", ""), "bis du fertig bist"),
        (None, Zustand::Erkennt) => (grosswert(mtm, "…", ""), "Text wird erkannt"),
        _ => (grosswert(mtm, "–", ""), "erscheint nach dem ersten Diktat"),
    };
    let unten = spalte(mtm, &[&wert, &text(mtm, satz, Schrift::Klein, true)], 0.0);
    let f = Flaeche::neu(mtm, Fuellung::Kachel, 14.0);
    for v in [&kopf, &unten] {
        f.addSubview(v);
        an(&v.leadingAnchor().constraintEqualToAnchor_constant(&f.leadingAnchor(), 12.0));
    }
    an(&kopf.topAnchor().constraintEqualToAnchor_constant(&f.topAnchor(), 12.0));
    an(&unten.bottomAnchor().constraintEqualToAnchor_constant(&f.bottomAnchor(), -10.0));
    if let Some(k) = pegel(mtm, s, 130.0, 56.0) {
        f.addSubview(&k);
        an(&k.trailingAnchor().constraintEqualToAnchor_constant(&f.trailingAnchor(), -12.0));
        an(&k.bottomAnchor().constraintEqualToAnchor_constant(&f.bottomAnchor(), -12.0));
    }
    hoehe(&f, GROSS);
    f
}

/// Im Hauptfenster sind es vier schmale nebeneinander, unter der Menüleiste zwei.
fn kacheln(mtm: MainThreadMarker, s: &Stand, tun: &Tun, gross: bool) -> Vec<Retained<NSView>> {
    let k = |sym: &str, farbe: Farbe, titel: &str, wert: &str, an: bool, a: Aktion| {
        let t = tun.clone();
        kachel(mtm, sym, farbe, titel, wert, an, move || t(a.clone()))
    };
    let frei = s.mikrofon == Freigabe::Erteilt;
    let freigabe = |da: bool| match (da, gross) {
        (true, true) => "Erlaubt",
        (false, true) => "Fehlt",
        (true, false) => "Freigegeben",
        (false, false) => "Freigeben …",
    };
    let live = match (gross, s.e.live) {
        (true, an) => ("Mitschreiben", if an { "An" } else { "Aus" }),
        (false, true) => ("Beim Sprechen", "Mitschreiben"),
        (false, false) => ("Beim Sprechen", "Erst am Ende"),
    };
    let genau = match s.laedt_genaues_modell {
        Some(a) => (format!("Lädt, {:.0} %", a * 100.0), true, Aktion::GenauesModellHolen),
        None if !s.genaues_modell => (if gross { "Laden …" } else { "Laden, 1,7 GB" }.into(), false, Aktion::GenauesModellHolen),
        None => (if s.e.genau { "An" } else { "Aus" }.to_string(), s.e.genau, Aktion::Genau(!s.e.genau)),
    };
    let worte = match s.e.korrekturen.len() {
        0 => "Leer".into(),
        1 => "1 Eintrag".into(),
        n => format!("{n} Einträge"),
    };
    let mut paare = vec![
        [
            k("mic.fill", if frei { Farbe::Gruen } else { Farbe::Orange }, "Mikrofon", freigabe(frei), true, Aktion::Mikrofon),
            k("text.cursor", if s.bedienungshilfen { Farbe::Gruen } else { Farbe::Orange }, if gross { "Schreiben" } else { "Schreiben in Apps" }, freigabe(s.bedienungshilfen), true, Aktion::Bedienungshilfen),
        ],
        [
            k("bolt.fill", Farbe::Blau, live.0, live.1, s.e.live, Aktion::Live(!s.e.live)),
            k("checkmark.seal.fill", Farbe::Violett, "Genau hören", &genau.0, genau.1, genau.2),
        ],
        [
            k("clock.fill", Farbe::Orange, "Verlauf", if s.e.verlauf { "An" } else { "Aus" }, s.e.verlauf, Aktion::Seite(Seite::Verlauf)),
            k("character.book.closed.fill", Farbe::Tuerkis, "Wörterbuch", &worte, !s.e.korrekturen.is_empty(), Aktion::Seite(Seite::Woerterbuch)),
        ],
    ];
    if gross {
        let groesse = match s.e.groesse {
            _ if !s.e.anzeige => "Aus",
            Groesse::Klein => "Klein",
            Groesse::Mittel => "Mittel",
            Groesse::Gross => "Groß",
        };
        paare.push([
            k("globe", Farbe::Tuerkis, "Sprache", s.e.sprache.name(), true, Aktion::Seite(Seite::Diktat)),
            k("capsule.fill", Farbe::Violett, "Anzeige", groesse, s.e.anzeige, Aktion::Seite(Seite::Pille)),
        ]);
    }
    let alle: Vec<&NSView> = paare.iter().flatten().map(|k| &***k).collect();
    alle.chunks(if gross { 4 } else { 2 }).map(|r| Retained::into_super(gleich_breit(mtm, r, 8.0))).collect()
}

/// Alles zwischen Kopf und Menü, `breit` Punkte breit. Im Hauptfenster (`gross`) stehen mehr Kacheln nebeneinander.
pub fn mitte(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, breit: f64, gross: bool) -> Vec<Retained<NSView>> {
    let mut mitte = hinweise(mtm, h, s, tun, breit);
    let diktat = (!s.lage.text.is_empty() || matches!(s.lage.zustand, Zustand::Aufnahme | Zustand::Erkennt)).then(|| Retained::into_super(diktat(mtm, h, s, tun, breit, gross)));
    if gross {
        mitte.push(Retained::into_super(gleich_breit(mtm, &[&tempokachel(mtm, s), &modi(mtm, s, tun, GROSS)], 8.0)));
        mitte.extend(diktat);
    } else {
        mitte.extend(diktat);
        mitte.push(Retained::into_super(modi(mtm, s, tun, 52.0)));
    }
    mitte.extend(kacheln(mtm, s, tun, gross));
    mitte
}

fn uebersicht(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Retained<NSView> {
    let mitte = mitte(mtm, h, s, tun, INNEN, false);
    let teile: Vec<&NSView> = mitte.iter().map(|v| &**v).collect();
    let mitte = Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&volle_spalte(mtm, &teile, 8.0), 0.0, 10.0, 8.0);
    let zeile = |name: &str, sym: &str, a: Aktion| {
        let t = tun.clone();
        menuezeile(mtm, name, sym, move || t(a.clone()))
    };
    let mut menue = Vec::new();
    match s.lage.zustand {
        Zustand::Aufnahme => menue.push(zeile("Diktat beenden", "stop.fill", Aktion::StartStopp)),
        Zustand::Bereit => menue.push(zeile("Diktat starten", "mic", Aktion::StartStopp)),
        _ => {}
    }
    menue.push(zeile("Vellum öffnen", "macwindow", Aktion::Seite(Seite::Uebersicht)));
    menue.push(zeile("Verlauf …", "clock.arrow.circlepath", Aktion::Seite(Seite::Verlauf)));
    menue.push(zeile("Einstellungen …", "gearshape", Aktion::Seite(Seite::Allgemein)));
    menue.push(zeile("Nach Updates suchen …", "arrow.triangle.2.circlepath", Aktion::UpdateSuchen));
    menue.push(zeile("Vellum beenden", "power", Aktion::Beenden));
    let menue: Vec<&NSView> = menue.iter().map(|v| &***v).collect();
    let menue = Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&volle_spalte(mtm, &menue, 0.0), 5.0, 5.0, 4.0);
    let fassung = text(mtm, &format!("Vellum {}", s.fassung), Schrift::Klein, true);
    fassung.setTextColor(Some(&NSColor::tertiaryLabelColor()));
    let fassung = Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&fassung, 0.0, 14.0, 10.0);
    Retained::into_super(volle_spalte(mtm, &[&kopf(mtm, s, true), &mitte, &trennlinie(mtm), &menue, &fassung], 0.0))
}

pub fn bauen(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Retained<NSView> {
    let inhalt = uebersicht(mtm, h, s, tun);
    // Das Glas des Fensters allein lässt helle Fenster dahinter durchscheinen, kleine Schrift wird dann unlesbar.
    let f = Flaeche::neu(mtm, Fuellung::Grund, 0.0).mit(&inhalt, 0.0, 0.0, 0.0);
    breite(&f, BREITE);
    ohne_glas(&f);
    Retained::into_super(f)
}

/// NSPopover setzt seinen Inhalt auf „Vibrant“. Die Füllfarben sind dort zum Mischen mit dem Glas gedacht und werden auf unserem deckenden
/// Grund zu schwarzen Flächen. Deshalb gelten hier die gewöhnlichen Farben, hell oder dunkel wie das System.
/// Zurück kommt die Erscheinung auch für das Fenster, das sonst der Menüleiste folgt.
pub fn ohne_glas(v: &NSView) -> Option<Retained<NSAppearance>> {
    // SAFETY: Die Namen sind Konstanten von AppKit.
    let (hell, dunkel) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let jetzt = NSApplication::sharedApplication(v.mtm()).effectiveAppearance();
    let name = jetzt.bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[hell, dunkel]));
    let gilt = name.and_then(|n| NSAppearance::appearanceNamed(&n));
    v.setAppearance(gilt.as_deref());
    gilt
}
