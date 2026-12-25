//! Unterseiten im Fenster der Menüleiste, jede mit Zurück-Knopf wie bei TorBar.
use super::bausteine::*;
use super::popover::INNEN;
use super::{Aktion, Seite, Stand, Tun, Wofuer};
use crate::einstellungen::AUFBEWAHRUNG;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle, NSObjectProtocol};

/// Mehr Einträge auf einmal machen den Aufbau träge; ältere bleiben gespeichert.
const HOECHSTENS: usize = 200;
/// Höher wird eine Liste nicht, danach rollt sie.
const LISTE: f64 = 400.0;

define_class!(
    // SAFETY: Es wird nur die Zeichenrichtung geändert.
    #[unsafe(super(NSView, NSResponder, objc2::runtime::NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VellumBlatt"]
    struct Blatt;

    impl Blatt {
        /// Von oben nach unten, damit langer Inhalt oben beginnt.
        #[unsafe(method(isFlipped))]
        fn von_oben(&self) -> bool {
            true
        }
    }

    unsafe impl NSObjectProtocol for Blatt {}
);

fn rollend(mtm: MainThreadMarker, inhalt: &NSView) -> Retained<NSView> {
    inhalt.layoutSubtreeIfNeeded();
    let hoch = inhalt.fittingSize().height;
    if hoch <= LISTE {
        return inhalt.into();
    }
    // SAFETY: gewöhnliches `init`.
    let blatt: Retained<Blatt> = unsafe { msg_send![Blatt::alloc(mtm), init] };
    blatt.setTranslatesAutoresizingMaskIntoConstraints(false);
    blatt.addSubview(inhalt);
    let rollen = NSScrollView::new(mtm);
    rollen.setTranslatesAutoresizingMaskIntoConstraints(false);
    rollen.setHasVerticalScroller(true);
    rollen.setScrollerStyle(NSScrollerStyle::Overlay);
    rollen.setDrawsBackground(false);
    rollen.setDocumentView(Some(&blatt));
    breite(&blatt, INNEN);
    an(&inhalt.topAnchor().constraintEqualToAnchor(&blatt.topAnchor()));
    an(&inhalt.leadingAnchor().constraintEqualToAnchor(&blatt.leadingAnchor()));
    an(&inhalt.trailingAnchor().constraintEqualToAnchor(&blatt.trailingAnchor()));
    an(&inhalt.bottomAnchor().constraintEqualToAnchor(&blatt.bottomAnchor()));
    hoehe(&rollen, LISTE);
    Retained::into_super(rollen)
}

fn seite(mtm: MainThreadMarker, s: &Stand, tun: &Tun, titel: &str, rechts: Option<&NSView>, teile: &[&NSView]) -> Retained<NSView> {
    let t = tun.clone();
    let pfeil = Flaeche::neu(mtm, Fuellung::Leer, 6.0);
    mitte(&pfeil, &symbol(mtm, "chevron.left", 12.0, &NSColor::secondaryLabelColor()), 24.0);
    pfeil.knopf("Zurück", None, move || t(Aktion::Seite(Seite::Uebersicht)));
    let (name, luft) = (text(mtm, titel, Schrift::Betont, false), luft(mtm));
    let mut oben: Vec<&NSView> = vec![&pfeil, &name, &luft];
    oben.extend(rechts);
    let oben = reihe(mtm, &oben, 6.0);
    hoehe(&oben, 26.0);
    let warnung = s.meldung.as_ref().map(|m| hinweis(mtm, m, None, None, INNEN));
    let mut alle: Vec<&NSView> = vec![&oben];
    if let Some(w) = &warnung {
        alle.push(w);
    }
    alle.extend(teile);
    Retained::into_super(Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&volle_spalte(mtm, &alle, 10.0), 10.0, 10.0, 12.0))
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
        teile.push(Retained::into_super(Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(z, 9.0, 12.0, 9.0)));
    }
    let teile: Vec<&NSView> = teile.iter().map(|v| &**v).collect();
    Retained::into_super(Flaeche::neu(mtm, Fuellung::Kachel, 14.0).mit(&volle_spalte(mtm, &teile, 0.0), 0.0, 0.0, 0.0))
}

/// Farbige Symbolkachel, Titel, Erklärung und rechts das Steuerelement, das `platz` Punkte braucht.
fn zeile(mtm: MainThreadMarker, bild: (&str, Farbe), worte: (&str, &str), rechts: Option<(&NSControl, f64)>) -> Retained<NSView> {
    let k = zeichen(mtm, bild.0, bild.1, 22.0, 6.0, 11.0);
    let breit = INNEN - 24.0 - 32.0 - rechts.map_or(0.0, |r| r.1 + 10.0);
    let worte = spalte(mtm, &[&text(mtm, worte.0, Schrift::ZeileMittel, false), &absatz(mtm, worte.1, Schrift::Klein, true, breit)], 1.0);
    let links = reihe(mtm, &[&k, &worte], 10.0);
    links.setAlignment(NSLayoutAttribute::Top);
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

pub fn einstellungen(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Retained<NSView> {
    let wahl = NSPopUpButton::new(mtm);
    for t in AUFBEWAHRUNG {
        wahl.addItemWithTitle(&ns(&tage(t)));
    }
    wahl.selectItemAtIndex(AUFBEWAHRUNG.iter().position(|t| *t == s.e.aufbewahrung).unwrap_or(2) as isize);
    wahl.setAccessibilityLabel(Some(&ns("Aufbewahren")));
    let (t, da) = (tun.clone(), wahl.clone());
    h.verbinden(&wahl, move |_| {
        if let Some(tage) = AUFBEWAHRUNG.get(da.indexOfSelectedItem().max(0) as usize) {
            t(Aktion::Aufbewahrung(*tage));
        }
    });
    let diktat = platte(
        mtm,
        &[
            &tastenzeile(mtm, h, s, tun, Wofuer::Diktat, "Gilt in allen Apps", &s.kombination),
            &schalterzeile(mtm, h, tun, ("waveform", Farbe::Rot), ("Aufnahme anzeigen", "Kleine Anzeige am unteren Bildschirmrand"), s.e.anzeige, Aktion::Anzeige),
            &schalterzeile(mtm, h, tun, ("power", Farbe::Gruen), ("Beim Anmelden starten", "Vellum steht dann gleich in der Menüleiste"), s.anmeldung, Aktion::Anmeldung),
        ],
    );
    let verlauf = platte(
        mtm,
        &[
            &schalterzeile(mtm, h, tun, ("clock.fill", Farbe::Orange), ("Diktate merken", if s.e.verlauf { "Verschlüsselt auf diesem Mac" } else { "Nach dem Einfügen bleibt nichts zurück" }), s.e.verlauf, Aktion::VerlaufFuehren),
            &zeile(mtm, ("calendar", Farbe::Blau), ("Aufbewahren", "Ältere Diktate löscht Vellum selbst"), Some((&wahl, 100.0))),
        ],
    );
    let fuss = format!(
        "Vellum {} · Sofort: Parakeet Ultra von NVIDIA, umgesetzt von FluidInference (CC BY 4.0) · Genau: Built by Cohere, quantized by FluidVoice, Transcribe 2 (Apache 2.0), enger gepackt von PJ Labs",
        s.fassung
    );
    seite(mtm, s, tun, "Einstellungen", None, &[&diktat, &verlauf, &absatz(mtm, &fuss, Schrift::Klein, true, INNEN)])
}

pub fn korrektur(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Retained<NSView> {
    let bild = ("cpu", Farbe::Violett);
    let modell = match s.laedt_korrekturmodell {
        Some(a) => zeile(mtm, bild, ("Korrekturmodell", &format!("Wird geholt, {:.0} % von 1,1 GB", a * 100.0)), None),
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
    seite(mtm, s, tun, "Korrektur", None, &[&p, &absatz(mtm, "Im Zweifel bleibt dein Text, wie er ist. Diktate ändert die Korrektur nie von selbst.", Schrift::Klein, true, INNEN)])
}

pub fn woerterbuch(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Retained<NSView> {
    let eingabe = |platzhalter: &str| {
        let f = NSTextField::textFieldWithString(&ns(""), mtm);
        f.setPlaceholderString(Some(&ns(platzhalter)));
        breite(&f, INNEN - 24.0);
        f
    };
    let (von, nach) = (eingabe("Was Vellum versteht"), eingabe("So soll es geschrieben sein"));
    let (t, a, b) = (tun.clone(), von.clone(), nach.clone());
    let k = betont(knopf(mtm, h, "Hinzufügen", move || t(Aktion::KorrekturNeu(a.stringValue().to_string(), b.stringValue().to_string()))));
    let neu = platte(mtm, &[&volle_spalte(mtm, &[&von, &nach, &reihe(mtm, &[&luft(mtm), &k], 0.0)], 8.0)]);
    let mut teile = vec![neu];
    let zeilen: Vec<Retained<NSView>> = s.e.korrekturen.iter().map(|e| {
        let (t, id) = (tun.clone(), e.id.clone());
        let weg = knopf(mtm, h, "Entfernen", move || t(Aktion::KorrekturWeg(id.clone())));
        weg.setControlSize(NSControlSize::Small);
        weg.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
        let worte = spalte(mtm, &[&text(mtm, &e.nach, Schrift::ZeileMittel, false), &text(mtm, &format!("statt „{}“", e.von), Schrift::Klein, true)], 1.0);
        Retained::into_super(reihe(mtm, &[&worte, &luft(mtm), &weg], 8.0))
    }).collect();
    if !zeilen.is_empty() {
        let zeilen: Vec<&NSView> = zeilen.iter().map(|z| &**z).collect();
        teile.push(rollend(mtm, &platte(mtm, &zeilen)));
    }
    teile.push(Retained::into_super(Retained::into_super(absatz(mtm, "Ersetzt ganze Wörter und Wortfolgen nach dem Erkennen, zum Beispiel Eigennamen.", Schrift::Klein, true, INNEN))));
    let teile: Vec<&NSView> = teile.iter().map(|z| &**z).collect();
    seite(mtm, s, tun, "Wörterbuch", None, &teile)
}

pub fn verlauf(mtm: MainThreadMarker, h: &Halter, s: &Stand, tun: &Tun) -> Retained<NSView> {
    let zeit = NSDateFormatter::new();
    zeit.setDateStyle(NSDateFormatterStyle::MediumStyle);
    zeit.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    zeit.setDoesRelativeDateFormatting(true);
    let leer = Vec::new();
    let (satz, alle) = match &s.eintraege {
        Ok(e) if e.is_empty() => ("Noch keine Diktate gemerkt.".into(), &leer),
        Ok(e) if e.len() > HOECHSTENS => (format!("{} Diktate, die neuesten {HOECHSTENS} werden gezeigt.", e.len()), e),
        Ok(e) => (if e.len() == 1 { "1 Diktat, verschlüsselt auf diesem Mac".into() } else { format!("{} Diktate, verschlüsselt auf diesem Mac", e.len()) }, e),
        Err(f) => (format!("{f} Die Datei bleibt unverändert."), &leer),
    };
    let klein = |name: &str, a: Aktion| {
        let t = tun.clone();
        let k = knopf(mtm, h, name, move || t(a.clone()));
        k.setControlSize(NSControlSize::Small);
        k.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
        k
    };
    let zeilen: Vec<Retained<NSView>> = alle.iter().rev().take(HOECHSTENS).map(|e| {
        let wann = zeit.stringFromDate(&NSDate::dateWithTimeIntervalSinceReferenceDate(e.zeit)).to_string();
        let oben = reihe(mtm, &[&text(mtm, &wann, Schrift::Klein, true), &luft(mtm), &klein("Kopieren", Aktion::Kopieren(e.text.clone())), &klein("Löschen", Aktion::EintragLoeschen(e.id.clone()))], 6.0);
        let worte = absatz(mtm, &e.text, Schrift::Zeile, false, INNEN - 24.0);
        worte.setSelectable(true);
        Retained::into_super(volle_spalte(mtm, &[&oben, &worte], 4.0))
    }).collect();
    let satz = absatz(mtm, &satz, Schrift::Klein, true, INNEN);
    if zeilen.is_empty() {
        return seite(mtm, s, tun, "Verlauf", None, &[&satz]);
    }
    let zeilen: Vec<&NSView> = zeilen.iter().map(|z| &**z).collect();
    seite(mtm, s, tun, "Verlauf", Some(&klein("Alle löschen …", Aktion::VerlaufLoeschen)), &[&rollend(mtm, &platte(mtm, &zeilen)), &satz])
}
