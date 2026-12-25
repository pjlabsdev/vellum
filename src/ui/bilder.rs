//! Zeichnet jede Ansicht hell und dunkel in PNG-Dateien, damit man sie prüfen kann, ohne Zustände von Hand herzustellen.
use super::bausteine::*;
use super::hud::{Bild, Hud};
use super::{Seite, Stand, Tun, popover};
use crate::einstellungen::Einstellungen;
use crate::korrektur::Korrektur;
use crate::mac::aufnahme::Freigabe;
use crate::mac::diktat::{Lage, Zustand};
use crate::verlauf::{Eintrag, jetzt};
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSBackingStoreType, NSColor, NSView, NSWindow, NSWindowStyleMask};
use objc2::MainThreadOnly;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::path::Path;
use std::rc::Rc;

fn stand(zustand: Zustand) -> Stand {
    let lage = Lage { zustand, text: String::new(), ziel: None, hinweis: None, nicht_eingefuegt: false, erledigt: false, erkennung_ms: None, ton: None, seit: None };
    Stand {
        seite: Seite::Uebersicht,
        fassung: "2.1.1 (20261224.2120)".into(),
        eintraege: Ok(Vec::new()),
        lage,
        e: Einstellungen::default(),
        aktiv: true,
        kombination: "⌥Y".into(),
        auswahl_kombination: "⌥⇧Y".into(),
        nimmt_kombination_auf: None,
        mikrofon: Freigabe::Erteilt,
        bedienungshilfen: true,
        anmeldung: false,
        laedt_modell: None,
        korrekturmodell: true,
        laedt_korrekturmodell: None,
        genaues_modell: true,
        laedt_genaues_modell: None,
        meldung: None,
    }
}

fn ansichten(mtm: MainThreadMarker, h: &Halter) -> Vec<(&'static str, Retained<NSView>)> {
    let tun: Tun = Rc::new(|_| {});

    let beispiel = "Das ist ein Beispieltext, der gerade gesprochen wurde und über mehr als eine Zeile läuft, damit man den Umbruch sieht.";
    let mut erster = stand(Zustand::OhneModell);
    (erster.mikrofon, erster.bedienungshilfen) = (Freigabe::Offen, false);
    let mut laden = stand(Zustand::OhneModell);
    laden.laedt_modell = Some(0.42);
    let mut nimmt = stand(Zustand::Aufnahme);
    (nimmt.lage.text, nimmt.lage.ziel) = (beispiel.into(), Some("TextEdit".into()));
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
    let mut e = stand(Zustand::Bereit);
    e.e.korrekturen = vec![Korrektur { id: "1".into(), von: "welum".into(), nach: "Vellum".into() }];
    for (name, seite) in [("seite-einstellungen", Seite::Einstellungen), ("seite-korrektur", Seite::Korrektur), ("seite-woerterbuch", Seite::Woerterbuch)] {
        e.seite = seite;
        ansichten.push((name, popover::bauen(mtm, h, &e, &tun)));
    }
    e.e.verlauf = false;
    e.seite = Seite::Einstellungen;
    ansichten.push(("seite-einstellungen-ohne-merken", popover::bauen(mtm, h, &e, &tun)));
    let mut ohne = stand(Zustand::Bereit);
    (ohne.korrekturmodell, ohne.genaues_modell) = (false, false);
    ohne.nimmt_kombination_auf = Some(super::Wofuer::Auswahl);
    ohne.seite = Seite::Korrektur;
    ansichten.push(("seite-korrektur-ohne-modell", popover::bauen(mtm, h, &ohne, &tun)));
    let j = jetzt();
    let eintraege = vec![
        Eintrag { id: "1".into(), text: "Ein kurzer Satz.".into(), zeit: j - 90_000.0 },
        Eintrag { id: "2".into(), text: beispiel.into(), zeit: j - 300.0 },
    ];
    let mut v = stand(Zustand::Bereit);
    v.seite = Seite::Verlauf;
    ansichten.push(("seite-verlauf-leer", popover::bauen(mtm, h, &v, &tun)));
    v.eintraege = Ok(eintraege.clone());
    ansichten.push(("seite-verlauf", popover::bauen(mtm, h, &v, &tun)));
    v.eintraege = Ok(eintraege.iter().cycle().take(12).cloned().collect());
    ansichten.push(("seite-verlauf-lang", popover::bauen(mtm, h, &v, &tun)));
    for (name, b) in [("anzeige-hoert", Bild::Hoert), ("anzeige-erkennt", Bild::Erkennt), ("anzeige-fertig", Bild::Fertig), ("anzeige-hinweis", Bild::Hinweis)] {
        ansichten.push((name, Hud::zum_pruefen(mtm, b)));
    }
    ansichten
}

/// Zeigt jede Ansicht kurz im echten Fenster unter der Menüleiste und nimmt nur dieses Fenster auf. Dort gelten andere Farben als in
/// `alle`: Das Glas mischt sie mit dem Hintergrund, und auf einem deckenden Grund werden sie schwarz (siehe `popover::ohne_glas`).
pub fn echt(ordner: &Path) -> Result<(), String> {
    use objc2_app_kit::*;
    use objc2_core_graphics::{CGWindowID, CGWindowImageOption, CGWindowListOption};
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
    let h = Halter::default();
    for (name, v) in ansichten(mtm, &h).into_iter().filter(|a| !a.0.starts_with("anzeige")) {
        for dunkel in [false, true] {
            // SAFETY: Name ist eine Konstante von AppKit.
            app.setAppearance(NSAppearance::appearanceNamed(unsafe { if dunkel { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } }).as_deref());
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
            // Das eigene Fenster darf jedes Programm aufnehmen, ohne Freigabe.
            #[allow(deprecated)]
            let bild = objc2_core_graphics::CGWindowListCreateImage(objc2_core_foundation::CGRect::new(objc2_core_foundation::CGPoint::new(f64::INFINITY, f64::INFINITY), objc2_core_foundation::CGSize::new(0.0, 0.0)), CGWindowListOption::OptionIncludingWindow, w.windowNumber() as CGWindowID, CGWindowImageOption::BoundsIgnoreFraming).ok_or("kein Bild")?;
            let b = NSBitmapImageRep::initWithCGImage(<NSBitmapImageRep as objc2::AnyThread>::alloc(), &bild);
            // SAFETY: leere Eigenschaften sind erlaubt.
            let png = unsafe { b.representationUsingType_properties(NSBitmapImageFileType::PNG, &objc2_foundation::NSDictionary::new()) }.ok_or("kein PNG")?;
            std::fs::write(ordner.join(format!("{name}-{}.png", if dunkel { "dunkel" } else { "hell" })), png.to_vec()).map_err(|e| e.to_string())?;
            pop.close();
            warten(0.05);
        }
    }
    Ok(())
}

pub fn alle(ordner: &Path) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    NSApplication::sharedApplication(mtm);
    std::fs::create_dir_all(ordner).map_err(|e| e.to_string())?;
    let h = Halter::default();
    for (name, v) in ansichten(mtm, &h) {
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
    let logo = zeichen(mtm, "waveform", Farbe::Akzent, 824.0, 186.0, 400.0);
    let zeichenflaeche = Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&logo, 100.0, 100.0, 100.0);
    als_png(&zeichenflaeche, false, NSSize::new(1024.0, 1024.0), &ordner.join("symbol.png"))
}
