//! Fenster unter dem Symbol in der Menüleiste, aufgebaut wie das von TorBar: Kopf mit Zustand, runde Modusknöpfe, der Weg vom Mikrofon
//! bis in die App, Kacheln und Menüzeilen. Alles Weitere steht im Hauptfenster (`fenster.rs`), dessen Übersicht dieselben Teile zeigt.
use super::bausteine::*;
use super::{Aktion, Seite, Stand, Tun};
use crate::einstellungen::Modus;
use crate::mac::aufnahme::Freigabe;
use crate::mac::diktat::Zustand;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2::rc::Retained;
use objc2_app_kit::{NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSControlSize, NSView};
use objc2_foundation::NSArray;

pub const BREITE: f64 = 340.0;
/// Breite der Flächen, 10 Punkte Rand je Seite.
pub const INNEN: f64 = BREITE - 20.0;

pub fn titel(s: &Stand) -> &'static str {
    match s.lage.zustand {
        Zustand::Laedt => "Modell wird geladen",
        Zustand::OhneModell if s.laedt_modell.is_some() => "Modell wird geholt",
        Zustand::OhneModell => "Sprachmodell fehlt",
        Zustand::Bereit if !s.aktiv => "Ausgeschaltet",
        Zustand::Bereit => "Bereit",
        Zustand::Aufnahme => "Aufnahme läuft",
        Zustand::Erkennt => "Text wird erkannt",
    }
}

fn unterzeile(s: &Stand) -> String {
    match (s.lage.zustand, &s.lage.ziel) {
        (Zustand::Aufnahme | Zustand::Erkennt, Some(app)) => format!("Text geht an {app}"),
        (Zustand::OhneModell, _) => s.laedt_modell.map_or("Einmalig laden, dann offline".into(), |a| format!("{:.0} % von 632 MB", a * 100.0)),
        (Zustand::Bereit | Zustand::Aufnahme, _) if s.aktiv => match s.e.modus {
            Modus::Halten => format!("{} halten und sprechen", s.kombination),
            Modus::Umschalten => format!("{} drücken und sprechen", s.kombination),
        },
        _ => "Vellum hört nicht zu".into(),
    }
}

pub fn statussymbol(s: &Stand) -> &'static str {
    match s.lage.zustand {
        Zustand::Aufnahme => "waveform",
        Zustand::Erkennt => "ellipsis",
        Zustand::Bereit if s.aktiv => "mic.fill",
        Zustand::Bereit => "mic.slash.fill",
        _ => "arrow.down.circle",
    }
}

pub fn kopf(mtm: MainThreadMarker, s: &Stand) -> Retained<NSView> {
    let fehlt = s.mikrofon != Freigabe::Erteilt || !s.bedienungshilfen;
    let (farbe, sym) = match s.lage.zustand {
        Zustand::Aufnahme => (Some(Farbe::Rot), statussymbol(s)),
        Zustand::Erkennt => (Some(Farbe::Akzent), statussymbol(s)),
        Zustand::Bereit if s.aktiv && fehlt => (Some(Farbe::Orange), "exclamationmark"),
        Zustand::Bereit if s.aktiv => (Some(Farbe::Gruen), statussymbol(s)),
        Zustand::OhneModell => (Some(Farbe::Orange), statussymbol(s)),
        _ => (None, statussymbol(s)),
    };
    let kreis = kreis(mtm, sym, farbe, 36.0, 16.0);
    let worte = spalte(mtm, &[&text(mtm, titel(s), Schrift::Titel, false), &text(mtm, &unterzeile(s), Schrift::Unterzeile, true)], 1.0);
    let r = reihe(mtm, &[&kreis, &worte, &luft(mtm)], 12.0);
    rand(&r, 14.0, 16.0, 10.0);
    Retained::into_super(r)
}

/// Was gerade fehlt, jeweils mit dem Knopf, der es behebt.
fn hinweise(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, breit: f64) -> Vec<Retained<NSView>> {
    let mut alle = Vec::new();
    let mut dazu = |titel: &str, satz: Option<&str>, k: Option<(&str, Aktion)>| {
        let k = k.map(|(name, a)| {
            let t = tun.clone();
            betont(knopf(mtm, h, name, move || t(a.clone())))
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
    for t in [&s.meldung, &s.lage.hinweis].into_iter().flatten() {
        dazu(t, None, None);
    }
    alle
}

fn modi(mtm: MainThreadMarker, s: &Stand, tun: &Tun) -> Retained<Flaeche> {
    let wahl = |name: &str, sym: &str, farbe: Farbe, an: bool, a: Aktion| {
        let t = tun.clone();
        modusknopf(mtm, name, sym, farbe, an, move || t(a.clone()))
    };
    let halten = s.aktiv && s.e.modus == Modus::Halten;
    let knoepfe = gleich_breit(
        mtm,
        &[
            &wahl("Aus", "power", Farbe::Grau, !s.aktiv, Aktion::Aktiv(false)),
            &wahl("Halten", "hand.tap.fill", Farbe::Akzent, halten, Aktion::Modus(Modus::Halten)),
            &wahl("Umschalten", "repeat", Farbe::Akzent, s.aktiv && !halten, Aktion::Modus(Modus::Umschalten)),
        ],
        0.0,
    );
    let satz = match (s.aktiv, s.e.modus) {
        (false, _) => "Die Tastenkombination tut nichts.".to_string(),
        (_, Modus::Halten) => format!("Vellum hört zu, solange du {} hältst.", s.kombination),
        (_, Modus::Umschalten) => format!("{} startet, noch einmal {} beendet.", s.kombination, s.kombination),
    };
    let satz = mittig(text(mtm, &satz, Schrift::Klein, true));
    Flaeche::neu(mtm, Fuellung::Kachel, 14.0).mit(&volle_spalte(mtm, &[&knoepfe, &satz], 8.0), 12.0, 12.0, 12.0)
}

/// Vom Mikrofon über beide Modelle in die App. Hervorgehoben ist, wo der Text gerade steckt.
fn weg(mtm: MainThreadMarker, s: &Stand) -> Retained<Flaeche> {
    let (nimmt_auf, erkennt) = (s.lage.zustand == Zustand::Aufnahme, s.lage.zustand == Zustand::Erkennt);
    let fertig = !nimmt_auf && !erkennt;
    let app = s.lage.ziel.as_deref().unwrap_or("Vorschau");
    let genau = s.e.genau && s.genaues_modell;
    let mut halte = vec![station(mtm, "mic.fill", "Du", "Mikrofon", nimmt_auf), station(mtm, "hare.fill", "Sofort", "Parakeet", nimmt_auf || erkennt && !genau)];
    if genau {
        halte.push(station(mtm, "checkmark.seal.fill", "Genau", "Cohere 2", erkennt));
    }
    halte.push(station(mtm, "text.cursor", "Ziel", if s.lage.nicht_eingefuegt { "Vorschau" } else { app }, fertig));
    let halte: Vec<&NSView> = halte.iter().map(|v| &***v).collect();
    let reihe = gleich_breit(mtm, &halte, 0.0);
    let linie = Flaeche::neu(mtm, Fuellung::Linie, 0.0);
    hoehe(&linie, 1.5);
    let satz = match s.lage.erkennung_ms {
        Some(ms) if fertig => format!("Zuletzt {ms:.0} ms vom Ende bis zum Text"),
        _ if nimmt_auf => "Der Text erscheint, während du sprichst".into(),
        _ => "Alles bleibt auf diesem Mac".into(),
    };
    let inhalt = volle_spalte(mtm, &[&reihe, &mittig(text(mtm, &satz, Schrift::Klein, true))], 8.0);
    let f = Flaeche::neu(mtm, Fuellung::Kachel, 14.0);
    f.addSubview(&linie);
    an(&linie.leadingAnchor().constraintEqualToAnchor_constant(&f.leadingAnchor(), 40.0));
    an(&linie.trailingAnchor().constraintEqualToAnchor_constant(&f.trailingAnchor(), -40.0));
    an(&linie.topAnchor().constraintEqualToAnchor_constant(&f.topAnchor(), 28.0));
    f.mit(&inhalt, 12.0, 6.0, 9.0)
}

/// Das laufende oder letzte Diktat.
fn textfeld(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, breit: f64) -> Retained<Flaeche> {
    let t = absatz(mtm, &s.lage.text, Schrift::Zeile, false, breit - 24.0);
    t.setMaximumNumberOfLines(6);
    let (tun, inhalt) = (tun.clone(), s.lage.text.clone());
    let k = knopf(mtm, h, "Kopieren", move || tun(Aktion::Kopieren(inhalt.clone())));
    k.setControlSize(NSControlSize::Small);
    let kopf = match s.lage.zustand {
        Zustand::Aufnahme => "Live-Text",
        Zustand::Bereit if !s.e.verlauf => "Bleibt nur bis zum Kopieren",
        _ => "Letztes Diktat",
    };
    let kopf = text(mtm, kopf, Schrift::Klein, true);
    let oben = reihe(mtm, &[&kopf, &luft(mtm), &k], 8.0);
    Flaeche::neu(mtm, Fuellung::Kachel, 14.0).mit(&volle_spalte(mtm, &[&oben, &t], 6.0), 10.0, 12.0, 10.0)
}

fn kacheln(mtm: MainThreadMarker, s: &Stand, tun: &Tun) -> Vec<Retained<NSView>> {
    let k = |sym: &str, farbe: Farbe, titel: &str, wert: &str, an: bool, a: Aktion| {
        let t = tun.clone();
        kachel(mtm, sym, farbe, titel, wert, an, move || t(a.clone()))
    };
    let frei = s.mikrofon == Freigabe::Erteilt;
    let genau = match s.laedt_genaues_modell {
        Some(a) => (format!("Lädt, {:.0} %", a * 100.0), true, Aktion::GenauesModellHolen),
        None if !s.genaues_modell => ("Laden, 1,7 GB".into(), false, Aktion::GenauesModellHolen),
        None => (if s.e.genau { "An" } else { "Aus" }.to_string(), s.e.genau, Aktion::Genau(!s.e.genau)),
    };
    let worte = match s.e.korrekturen.len() {
        0 => "Leer".into(),
        1 => "1 Eintrag".into(),
        n => format!("{n} Einträge"),
    };
    let paare = [
        [
            k("mic.fill", if frei { Farbe::Gruen } else { Farbe::Orange }, "Mikrofon", if frei { "Freigegeben" } else { "Freigeben …" }, true, Aktion::Mikrofon),
            k("text.cursor", if s.bedienungshilfen { Farbe::Gruen } else { Farbe::Orange }, "Schreiben in Apps", if s.bedienungshilfen { "Freigegeben" } else { "Freigeben …" }, true, Aktion::Bedienungshilfen),
        ],
        [
            k("bolt.fill", Farbe::Blau, "Beim Sprechen", if s.e.live { "Mitschreiben" } else { "Erst am Ende" }, s.e.live, Aktion::Live(!s.e.live)),
            k("checkmark.seal.fill", Farbe::Akzent, "Genau hören", &genau.0, genau.1, genau.2),
        ],
        [
            k("wand.and.stars", Farbe::Indigo, "Korrektur", if s.e.auswahl { &s.auswahl_kombination } else { "Aus" }, s.e.auswahl, Aktion::Seite(Seite::Korrektur)),
            k("character.book.closed.fill", Farbe::Tuerkis, "Wörterbuch", &worte, !s.e.korrekturen.is_empty(), Aktion::Seite(Seite::Woerterbuch)),
        ],
    ];
    paare.iter().map(|[a, b]| Retained::into_super(gleich_breit(mtm, &[a, b], 8.0))).collect()
}

/// Alles zwischen Kopf und Menü, `breit` Punkte breit.
pub fn mitte(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun, breit: f64) -> Vec<Retained<NSView>> {
    let mut mitte = hinweise(mtm, h, s, tun, breit);
    mitte.push(Retained::into_super(modi(mtm, s, tun)));
    if !s.lage.text.is_empty() || matches!(s.lage.zustand, Zustand::Aufnahme | Zustand::Erkennt) {
        mitte.push(Retained::into_super(weg(mtm, s)));
    }
    if s.lage.zustand == Zustand::Aufnahme && let Some(t) = &s.lage.ton {
        let k = Kurve::neu(mtm, &t.ende(16_000 * 6));
        hoehe(&k, 34.0);
        mitte.push(Retained::into_super(Flaeche::neu(mtm, Fuellung::Kachel, 14.0).mit(&k, 10.0, 12.0, 10.0)));
    }
    if !s.lage.text.is_empty() {
        mitte.push(Retained::into_super(textfeld(mtm, h, s, tun, breit)));
    }
    mitte.extend(kacheln(mtm, s, tun));
    mitte
}

fn uebersicht(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Retained<NSView> {
    let mitte = mitte(mtm, h, s, tun, INNEN);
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
    menue.push(zeile("Vellum beenden", "power", Aktion::Beenden));
    let menue: Vec<&NSView> = menue.iter().map(|v| &***v).collect();
    let menue = Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&volle_spalte(mtm, &menue, 0.0), 5.0, 5.0, 5.0);
    let fassung = mittig(text(mtm, &format!("Vellum {}", s.fassung), Schrift::Winzig, true));
    let fassung = Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&fassung, 0.0, 10.0, 8.0);
    Retained::into_super(volle_spalte(mtm, &[&kopf(mtm, s), &mitte, &trennlinie(mtm), &menue, &fassung], 0.0))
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
