//! Schreibt wie ein Diktat, von einem eigenen Faden aus, in Vellums eigene Textfelder. Das Fenster zeichnet sich dabei ständig neu.
use super::bausteine::ns;
use super::fenster::Fenster;
use super::{Aktion, Seite, Tun, bilder};
use crate::live::Sitzung;
use crate::mac::diktat::Zustand;
use crate::mac::einfuegen::FremdesFeld;
use objc2::MainThreadMarker;
use objc2_app_kit::*;
use objc2_foundation::{NSDate, NSDefaultRunLoopMode};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

const SCHRITTE: [&str; 4] = ["Pille", "Pille für die Größe", "Pille über die Größe\nund mehr", "Pille"];

/// Ein ganzes Diktat: mitschreiben, zurücknehmen und noch einmal. Zurück kommt die längste Zeit eines Schritts.
fn diktat() -> Result<Duration, String> {
    let mut laengste = Duration::ZERO;
    for zurueck in [true, false] {
        let feld = FremdesFeld::in_vellum().map_err(|e| format!("kein Feld: {e:?}"))?;
        let mut s = Sitzung::beginnen(feld).map_err(|e| format!("Beginn: {e:?}"))?;
        for t in SCHRITTE {
            let uhr = std::time::Instant::now();
            s.setzen(t).map_err(|e| format!("„{t}“: {e:?}"))?;
            laengste = laengste.max(uhr.elapsed());
            std::thread::sleep(Duration::from_millis(40));
        }
        if zurueck {
            s.zuruecknehmen().map_err(|e| format!("Zurücknehmen: {e:?}"))?;
        }
    }
    Ok(laengste)
}

pub fn diktieren() -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    app.finishLaunching();
    let s = RefCell::new(bilder::stand(Zustand::Aufnahme));
    let gesucht = Rc::new(RefCell::new(None));
    let merken = gesucht.clone();
    let tun: Tun = Rc::new(move |a| if let Aktion::Suche(t) = a { *merken.borrow_mut() = Some(t) });
    let f = Fenster::neu(mtm, &tun, || {});
    super::affe::als_waere_es_vorn();
    // macOS lässt immer eine Ecke auf dem Bildschirm stehen.
    f.fenster.setAlphaValue(0.0);
    f.fenster.orderFrontRegardless();
    let mut nr = 0;
    let mut weiter = || {
        nr += 1;
        s.borrow_mut().lage.text = format!("Stand {nr}");
        f.zeigen(&s.borrow(), &tun);
        // SAFETY: Konstante von Foundation.
        if let Some(e) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&NSDate::dateWithTimeIntervalSinceNow(0.005)), unsafe { NSDefaultRunLoopMode }, true) {
            app.sendEvent(&e);
        }
    };
    let (von, nach) = f.woerterfelder();
    let verlauf = f.verlaufssuche();
    let felder: [(&str, Seite, &NSTextField); 4] =
        [("Suche der Seitenleiste", Seite::Uebersicht, f.leiste.suchfeld()), ("Wörterbuch, gehört", Seite::Woerterbuch, von), ("Wörterbuch, geschrieben", Seite::Woerterbuch, nach), ("Suche im Verlauf", Seite::Verlauf, &verlauf)];
    let mut falsch = Vec::new();
    for (name, seite, feld) in felder {
        s.borrow_mut().seite = seite;
        for _ in 0..20 {
            weiter();
        }
        f.fenster.makeFirstResponder(Some(feld));
        let faden = std::thread::spawn(diktat);
        while !faden.is_finished() {
            weiter();
        }
        let r = faden.join().map_err(|_| "Der Faden brach ab")?;
        for _ in 0..200 {
            weiter();
        }
        let da = feld.stringValue().to_string();
        println!("{name}: {r:?}, im Feld „{da}“");
        if r.is_err() || da != "Pille" {
            falsch.push(name);
        }
    }
    let treffer = f.leiste.liste().numberOfRows();
    println!("Seitenleiste: {treffer} Zeilen, im Verlauf gesucht: {:?}", gesucht.borrow());
    f.leiste.suchfeld().setStringValue(&ns(""));
    weiter();
    let alle = f.leiste.liste().numberOfRows();
    if treffer >= alle || gesucht.borrow().as_deref() != Some("Pille") {
        falsch.push("Die Suche folgt dem Diktat nicht");
    }
    if falsch.is_empty() { Ok(()) } else { Err(format!("Falsch: {falsch:?}")) }
}
