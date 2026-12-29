//! Zeichnet jede Ansicht hell und dunkel in PNG-Dateien, damit man sie prüfen kann, ohne Zustände von Hand herzustellen.
use super::bausteine::*;
use super::hud::{Bild, Hud};
use super::fenster::Fenster;
use super::{Geloescht, Seite, Stand, Tun, popover, seiten, updatefenster};
use crate::einstellungen::Einstellungen;
use crate::korrektur::Korrektur;
use crate::leistung::{Bilanz, Modelllage, PROBEN, Probe, Speicher, Verbrauch};
use crate::mac::aufnahme::{Freigabe, Ton};
use crate::mac::diktat::{Lage, Zustand};
use crate::update::Update;
use crate::verlauf::{Eintrag, jetzt};
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSBackingStoreType, NSColor, NSView, NSWindow, NSWindowStyleMask};
use objc2::MainThreadOnly;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::path::Path;
use std::rc::Rc;

pub(super) fn stand(zustand: Zustand) -> Stand {
    let lage = Lage { zustand, text: String::new(), ziel: None, hinweis: None, nicht_eingefuegt: false, erledigt: false, erkennung_ms: None, bilanz: None, ton: None, seit: None, versuche: 0 };
    Stand {
        seite: Seite::Uebersicht,
        fassung: concat!(env!("CARGO_PKG_VERSION"), " (Muster)").into(),
        suche: String::new(),
        eintraege: Ok(Vec::new()),
        lage,
        e: Einstellungen::default(),
        aktiv: true,
        kombination: "⌥Y".into(),
        nimmt_kombination_auf: false,
        mikrofon: Freigabe::Erteilt,
        bedienungshilfen: true,
        anmeldung: false,
        schnelle_da: [true, false],
        laedt_schnelle: [None; 2],
        genaues_modell: true,
        laedt_genaues_modell: None,
        proben: Vec::new(),
        modelle: Default::default(),
        update: Default::default(),
        nachgesehen: 0.0,
        geloescht: None,
        meldung: None,
    }
}

/// Sechs Sekunden, die wie gesprochene Silben an- und abschwellen.
fn stimme() -> Ton {
    let laut = |t: f32| (t * 7.0).sin().abs() * (0.4 + 0.6 * (t * 1.3).sin().abs());
    Ton::muster((0..96_000).map(|i| i as f32 / 16_000.0).map(|t| 0.3 * laut(t) * (t * 1_200.0).sin()).collect())
}

const BEISPIEL: &str = "Das ist ein Beispieltext, der gerade gesprochen wurde und über mehr als eine Zeile läuft, damit man den Umbruch sieht.";

/// Jeder Schritt eines Updates.
fn updateschritte() -> [(&'static str, Update); 11] {
    let v = || String::from("2.13.0");
    [
        ("update-1-sucht", Update::Sucht),
        ("update-2-aktuell", Update::Aktuell),
        ("update-3-neu", Update::Neu(v(), "Vellum lädt sie von GitHub und prüft die Signatur. Neu gestartet wird erst, wenn du es sagst.".into())),
        ("update-4-laedt", Update::Laedt(v(), 0.42)),
        ("update-5-prueft", Update::Laedt(v(), 1.0)),
        ("update-6-bereit", Update::Bereit(v())),
        ("update-7-erneuert", Update::Erneuert),
        ("update-8-ohne-netz", Update::OhneAntwort("Es besteht anscheinend keine Verbindung zum Internet.".into())),
        ("update-9-eigener-bau", Update::Neu(v(), super::app::FREIGABEN.into())),
        ("update-kommt", Update::Kommt(v())),
        ("update-wartet", Update::Wartet(v())),
    ]
}

/// Die Seiten des Hauptfensters mit erfundenen Daten.
fn seitenstaende() -> Vec<(&'static str, Stand)> {
    let mut alle = Vec::new();
    let mut dazu = |name, seite, aendern: &dyn Fn(&mut Stand)| {
        let mut s = stand(Zustand::Bereit);
        s.seite = seite;
        aendern(&mut s);
        alle.push((name, s));
    };
    let j = jetzt();
    let eintraege = [
        Eintrag { id: "1".into(), text: "Ein kurzer Satz.".into(), zeit: j - 90_000.0 },
        Eintrag { id: "2".into(), text: BEISPIEL.into(), zeit: j - 300.0 },
    ];
    let wort = |id: &str, von: &str, nach: &str| Korrektur { id: id.into(), von: von.into(), nach: nach.into() };
    dazu("seite-uebersicht", Seite::Uebersicht, &|s| (s.lage.text, s.lage.erkennung_ms) = (BEISPIEL.into(), Some(48.0)));
    dazu("seite-uebersicht-aufnahme", Seite::Uebersicht, &|s| (s.lage.zustand, s.lage.text, s.lage.ziel, s.lage.ton) = (Zustand::Aufnahme, BEISPIEL.into(), Some("TextEdit".into()), Some(stimme())));
    dazu("seite-uebersicht-erster-start", Seite::Uebersicht, &|s| (s.lage.zustand, s.schnelle_da, s.mikrofon, s.bedienungshilfen, s.genaues_modell) = (Zustand::OhneModell, [false; 2], Freigabe::Offen, false, false));
    dazu("seite-diktat", Seite::Diktat, &|_| {});
    dazu("seite-pille", Seite::Pille, &|_| {});
    dazu("seite-pille-durchsichtig", Seite::Pille, &|s| (s.e.form, s.e.frost) = (crate::einstellungen::Form::Mikrofon, 35));
    dazu("seite-diktat-nimmt-auf", Seite::Diktat, &|s| (s.nimmt_kombination_auf, s.genaues_modell) = (true, false));
    dazu("seite-verlauf", Seite::Verlauf, &|s| s.eintraege = Ok(eintraege.to_vec()));
    dazu("seite-verlauf-lang", Seite::Verlauf, &|s| s.eintraege = Ok(eintraege.iter().cycle().take(12).cloned().collect()));
    dazu("seite-verlauf-suche", Seite::Verlauf, &|s| (s.eintraege, s.suche) = (Ok(eintraege.to_vec()), "Birne".into()));
    dazu("seite-verlauf-leer", Seite::Verlauf, &|_| {});
    dazu("seite-verlauf-ohne-merken", Seite::Verlauf, &|s| s.e.verlauf = false);
    dazu("seite-woerterbuch", Seite::Woerterbuch, &|s| s.e.korrekturen = vec![wort("1", "welum", "Vellum"), wort("2", "tor bar", "TorBar")]);
    dazu("seite-modelle", Seite::Modelle, &|_| {});
    dazu("seite-modelle-laden", Seite::Modelle, &|s| (s.genaues_modell, s.laedt_genaues_modell) = (false, Some(0.42)));
    let tiny = crate::schnell::Schnellmodell::TinyAsr;
    dazu("seite-modelle-tinyasr", Seite::Modelle, &|s| (s.e.schnell, s.schnelle_da) = (tiny, [true; 2]));
    dazu("seite-modelle-tinyasr-andere-sprache", Seite::Modelle, &|s| (s.e.schnell, s.e.sprache, s.schnelle_da) = (tiny, crate::sprache::Sprache::Englisch, [true; 2]));
    dazu("seite-modelle-tinyasr-laden", Seite::Modelle, &|s| s.laedt_schnelle[1] = Some(0.42));
    dazu("seite-verlauf-geloescht", Seite::Verlauf, &|s| (s.eintraege, s.geloescht) = (Ok(eintraege[1..].to_vec()), Some(Geloescht::Diktat(eintraege[0].clone()))));
    dazu("seite-woerterbuch-geloescht", Seite::Woerterbuch, &|s| (s.e.korrekturen, s.geloescht) = (vec![wort("1", "welum", "Vellum")], Some(Geloescht::Wort(1, wort("2", "tor bar", "TorBar")))));
    dazu("seite-allgemein", Seite::Allgemein, &|_| {});
    let v = || String::from("2.13.0");
    dazu("seite-update-sucht", Seite::Allgemein, &|s| s.update = Update::Sucht);
    dazu("seite-update-aktuell", Seite::Allgemein, &|s| (s.update, s.nachgesehen) = (Update::Aktuell, j - 60.0));
    dazu("seite-update-laedt", Seite::Allgemein, &|s| s.update = Update::Laedt(v(), 0.42));
    dazu("seite-uebersicht-laedt", Seite::Uebersicht, &|s| (s.update, s.laedt_genaues_modell, s.genaues_modell) = (Update::Laedt(v(), 0.42), Some(0.3), false));
    dazu("seite-allgemein-update", Seite::Allgemein, &|s| s.update = crate::update::Update::Neu("2.13.0".into(), "Vellum lädt sie von GitHub und prüft die Signatur.".into()));
    dazu("seite-uebersicht-update", Seite::Uebersicht, &|s| s.update = crate::update::Update::Bereit("2.8.0".into()));
    dazu("seite-allgemein-fehlt", Seite::Allgemein, &|s| (s.bedienungshilfen, s.e.dock, s.meldung) = (false, false, Some("Der Start bei der Anmeldung ließ sich nicht ändern.".into())));
    dazu("seite-leistung", Seite::Leistung, &|s| {
        s.e.entwickler = true;
        s.proben = proben();
        s.modelle = [Modelllage { fenster: Some(9), laedt: false, ms: Some(14.2) }, Modelllage { fenster: Some(10), laedt: false, ms: Some(52.0) }];
        s.lage.bilanz = Some(Bilanz { ton: 8.4, fertig_ms: 118.0, verbrauch: Some(Verbrauch { rechenzeit: 2.31, joule: Some(6.4) }) });
    });
    dazu("seite-leistung-anfang", Seite::Leistung, &|s| (s.e.entwickler, s.modelle[1].laedt) = (true, true));
    alle
}

/// Zwei Minuten mit einem Diktat in der Mitte.
fn proben() -> Vec<Probe> {
    (0..PROBEN).map(|i| {
        let (an, zappelt) = ((50..75).contains(&i), (i as f64 * 1.7).sin());
        let speicher = Speicher { belegt: if (50..110).contains(&i) { 2621 << 20 } else { 290 << 20 }, spitze: 2628 << 20, neural: if (50..110).contains(&i) { 2080 << 20 } else { 0 } };
        Probe { speicher, prozessor: (i > 0).then_some(if an { 38.0 + 9.0 * zappelt } else { 1.2 }), watt: (i > 0).then_some(if an { 1.4 + 0.3 * zappelt } else { 0.03 }) }
    }).collect()
}

fn ansichten(mtm: MainThreadMarker, h: &Halter) -> Vec<(&'static str, Retained<NSView>)> {
    let tun: Tun = Rc::new(|_| {});

    let beispiel = BEISPIEL;
    let mut erster = stand(Zustand::OhneModell);
    (erster.mikrofon, erster.bedienungshilfen) = (Freigabe::Offen, false);
    let mut laden = stand(Zustand::OhneModell);
    laden.laedt_schnelle[0] = Some(0.42);
    let mut nimmt = stand(Zustand::Aufnahme);
    (nimmt.lage.text, nimmt.lage.ziel, nimmt.lage.ton) = (beispiel.into(), Some("TextEdit".into()), Some(stimme()));
    let mut fertig = stand(Zustand::Bereit);
    (fertig.lage.text, fertig.lage.erkennung_ms) = (beispiel.into(), Some(48.0));
    let mut warnt = fertig.clone();
    warnt.lage.hinweis = Some("Kein Textfeld ausgewählt. Der Text bleibt hier und lässt sich kopieren.".into());
    let mut wartet = warnt.clone();
    (wartet.e.verlauf, wartet.lage.nicht_eingefuegt) = (false, true);
    let mut aus = stand(Zustand::Bereit);
    aus.aktiv = false;

    let mut ansichten: Vec<(&'static str, Retained<NSView>)> = Vec::new();
    for (name, s) in [("popover-erster-start", &erster), ("popover-laden", &laden), ("popover-aufnahme", &nimmt), ("popover-bereit", &fertig), ("popover-hinweis", &warnt), ("popover-wartet", &wartet), ("popover-aus", &aus)] {
        ansichten.push((name, popover::bauen(mtm, h, s, &tun)));
    }
    for (name, b) in [("anzeige-hoert", Bild::Hoert), ("anzeige-erkennt", Bild::Erkennt), ("anzeige-fertig", Bild::Fertig), ("anzeige-hinweis", Bild::Hinweis)] {
        ansichten.push((name, Hud::zum_pruefen(mtm, b)));
    }
    for (name, update) in updateschritte() {
        ansichten.push((name, updatefenster::inhalt(mtm, h, &updatelage(update), &tun)));
    }
    ansichten
}

fn updatelage(update: Update) -> updatefenster::Lage {
    updatefenster::Lage { update, notizen: "• Die Update-Suche zeigt jeden Schritt.\n• Gelöschte Diktate und Wörter lassen sich zurückholen.\n• Nach dem Kopieren erscheint ein Haken.".into(), nachgesehen: jetzt() - 60.0, von_selbst: true, fassung: concat!(env!("CARGO_PKG_VERSION"), " (Muster)").into() }
}

/// Zeigt jede Ansicht kurz im echten Fenster unter der Menüleiste und nimmt nur dieses Fenster auf. Dort gelten andere Farben als in
/// `alle`: Das Glas mischt sie mit dem Hintergrund, und auf einem deckenden Grund werden sie schwarz (siehe `popover::ohne_glas`).
pub fn echt(ordner: &Path) -> Result<(), String> {
    use objc2_app_kit::*;
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    std::fs::create_dir_all(ordner).map_err(|e| e.to_string())?;
    let warten = |s: f64| objc2_foundation::NSRunLoop::currentRunLoop().runUntilDate(&objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(s));
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
    let k = status.button(mtm).ok_or("kein Platz in der Menüleiste")?;
    k.setTitle(&ns("V"));
    warten(0.5);
    let datei = |name: &str, dunkel: bool| ordner.join(format!("{name}-{}.png", if dunkel { "dunkel" } else { "hell" }));
    let erscheinung = |dunkel: bool| {
        // SAFETY: Name ist eine Konstante von AppKit.
        app.setAppearance(NSAppearance::appearanceNamed(unsafe { if dunkel { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } }).as_deref());
    };
    let h = Halter::default();
    for (name, v) in ansichten(mtm, &h).into_iter().filter(|a| a.0.starts_with("popover")) {
        for dunkel in [false, true] {
            erscheinung(dunkel);
            let (pop, inhalt) = (NSPopover::new(mtm), NSViewController::new(mtm));
            pop.setAppearance(popover::ohne_glas(&v).as_deref());
            v.layoutSubtreeIfNeeded();
            inhalt.setView(&v);
            pop.setContentViewController(Some(&inhalt));
            pop.setContentSize(v.fittingSize());
            pop.setAnimates(false);
            pop.showRelativeToRect_ofView_preferredEdge(k.bounds(), &k, objc2_foundation::NSRectEdge::MinY);
            warten(0.35);
            let w = v.window().ok_or("Fenster fehlt")?;
            aufnehmen(&w, &datei(name, dunkel))?;
            pop.close();
            warten(0.05);
        }
    }
    // Das Hauptfenster, jede Seite wie in der App.
    let tun: Tun = Rc::new(|_| {});
    let f = Fenster::neu(mtm, &tun, || {});
    // Weit neben dem Bildschirm und ohne den Fokus, damit nebenher niemand gestört wird.
    f.fenster.orderFrontRegardless();
    f.fenster.setFrameOrigin(NSPoint::new(-20_000.0, 0.0));
    for dunkel in [false, true] {
        erscheinung(dunkel);
        for (name, s) in seitenstaende() {
            f.zeigen(&s, &tun);
            warten(0.35);
            aufnehmen(&f.fenster, &datei(&format!("haupt-{name}"), dunkel))?;
        }
        for (name, suche) in [("suche", "modell"), ("suche-leer", "Birne")] {
            f.leiste.suchfeld().setStringValue(&ns(suche));
            f.zeigen(&stand(Zustand::Bereit), &tun);
            warten(0.35);
            aufnehmen(&f.fenster, &datei(&format!("haupt-{name}"), dunkel))?;
        }
        f.leiste.leeren();
    }
    let u = updatefenster::Updatefenster::neu(mtm);
    u.fenster.orderFrontRegardless();
    u.fenster.setFrameOrigin(NSPoint::new(-20_000.0, 0.0));
    for dunkel in [false, true] {
        erscheinung(dunkel);
        for (name, schritt) in updateschritte() {
            u.zeigen(&updatelage(schritt), &tun);
            warten(0.35);
            aufnehmen(&u.fenster, &datei(&format!("fenster-{name}"), dunkel))?;
        }
    }
    u.fenster.close();
    // Niedrig, hoch und wieder zurück: Die Breite bleibt, der Inhalt rollt.
    let klein = f.fenster.contentMinSize();
    for (name, g) in [("niedrig", klein), ("hoch", NSSize::new(klein.width, 860.0)), ("zurueck", NSSize::new(klein.width, 680.0))] {
        f.fenster.setContentSize(g);
        for (seite, s) in seitenstaende().iter().filter(|s| ["seite-uebersicht", "seite-diktat", "seite-pille", "seite-verlauf", "seite-modelle"].contains(&s.0)) {
            f.zeigen(s, &tun);
            warten(0.35);
            aufnehmen(&f.fenster, &datei(&format!("hoehe-{name}-{seite}"), true))?;
        }
    }
    f.fenster.close();
    Ok(())
}

/// Das eigene Fenster darf jedes Programm aufnehmen, ohne Freigabe.
fn aufnehmen(w: &NSWindow, datei: &Path) -> Result<(), String> {
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{CGWindowID, CGWindowImageOption, CGWindowListOption};
    let ganz = CGRect::new(CGPoint::new(f64::INFINITY, f64::INFINITY), CGSize::new(0.0, 0.0));
    #[allow(deprecated)]
    let bild = objc2_core_graphics::CGWindowListCreateImage(ganz, CGWindowListOption::OptionIncludingWindow, w.windowNumber() as CGWindowID, CGWindowImageOption::BoundsIgnoreFraming).ok_or("kein Bild")?;
    let b = objc2_app_kit::NSBitmapImageRep::initWithCGImage(<objc2_app_kit::NSBitmapImageRep as objc2::AnyThread>::alloc(), &bild);
    // SAFETY: leere Eigenschaften sind erlaubt.
    let png = unsafe { b.representationUsingType_properties(objc2_app_kit::NSBitmapImageFileType::PNG, &objc2_foundation::NSDictionary::new()) }.ok_or("kein PNG")?;
    std::fs::write(datei, png.to_vec()).map_err(|e| e.to_string())
}

pub fn alle(ordner: &Path) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    NSApplication::sharedApplication(mtm);
    std::fs::create_dir_all(ordner).map_err(|e| e.to_string())?;
    let h = Halter::default();
    let (tun, felder): (Tun, _) = (Rc::new(|_| {}), seiten::Felder::neu(mtm));
    let mut alle = ansichten(mtm, &h);
    // Das Wörterbuch hat nur ein Paar Eingabefelder, deshalb steht es in genau einer Ansicht.
    alle.extend(seitenstaende().iter().map(|(name, s)| {
        let v = seiten::bauen(mtm, &h, s, &tun, &felder);
        breite(&v, seiten::SPALTE);
        (*name, v)
    }));
    for (name, v) in alle {
        for dunkel in [false, true] {
            // Erst in einem Fenster zeichnen Schalter und Knöpfe vollständig; es wird nie gezeigt.
            v.layoutSubtreeIfNeeded();
            let r = NSRect::new(NSPoint::ZERO, NSSize::new(v.fittingSize().width, v.fittingSize().height));
            // SAFETY: Das Fenster gehört uns und wird nicht geschlossen.
            let w = unsafe {
                let w = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), r, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false);
                w.setReleasedWhenClosed(false);
                w
            };
            let grund = objc2_app_kit::NSBox::new(mtm);
            grund.setBoxType(objc2_app_kit::NSBoxType::Custom);
            grund.setBorderWidth(0.0);
            grund.setFillColor(&NSColor::windowBackgroundColor());
            grund.setContentViewMargins(NSSize::ZERO);
            grund.setFrame(r);
            grund.setContentView(Some(&v));
            w.setContentView(Some(&grund));
            als_png(&grund, dunkel, r.size, &ordner.join(format!("{name}-{}.png", if dunkel { "dunkel" } else { "hell" })))?;
        }
    }
    Ok(())
}
