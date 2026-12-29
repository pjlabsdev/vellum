//! Ein Affe an der Oberfläche: klickt zufällig auf alles, was es gibt, und stellt dazwischen beliebige Lagen her. Gemeldet werden Teile,
//! die seitlich aus dem Fenster ragen, langsame Schritte und wachsender Speicher. Ein Absturz nennt Saat und Schritt.
use super::bausteine::{Halter, ns};
use super::fenster::Fenster;
use super::flaeche::Flaeche;
use super::hud::{Bild, Hud};
use super::updatefenster::{Lage, Updatefenster};
use super::{Aktion, Geloescht, Seite, Stand, Tun, bilder, popover, seiten};
use crate::einstellungen::{AUFBEWAHRUNG, Kombination};
use crate::korrektur;
use crate::leistung::{Bilanz, Modelllage, Probe, Speicher, Verbrauch};
use crate::mac::aufnahme::Freigabe;
use crate::mac::diktat::Zustand;
use crate::update::Update;
use crate::verlauf::{Eintrag, jetzt};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{Bool, Imp, Sel};
use objc2::{ClassType, MainThreadMarker, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSDate, NSIndexSet, NSPoint, NSDefaultRunLoopMode, NSRunLoop, NSRunLoopCommonModes, NSTimer};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

struct Zufall(u64);

impl Zufall {
    fn zahl(&mut self, bis: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % bis
    }

    fn ja(&mut self) -> bool {
        self.zahl(2) == 0
    }

    fn text(&mut self) -> String {
        const TEXTE: [&str; 8] = ["", "Hallo", "Donaudampfschifffahrtsgesellschaftskapitänsmützenabzeichenverordnung", "👨‍👩‍👧 e\u{301} ß", "Zeile\nnoch eine\n\n", "https://beispiel.example/ein/sehr/langer/pfad/ohne/jedes/leerzeichen/darin/der/nicht/umbricht", "שלום مرحبا", "Ein ganzer Satz, der gesprochen wurde. "];
        let t = TEXTE[self.zahl(TEXTE.len())];
        if self.zahl(6) == 0 { t.repeat(200) } else { t.repeat(1 + self.zahl(3)) }
    }
}

/// Was Vellum bei dieser Aktion tut, soweit es die Anzeige betrifft. Nichts davon verlässt dieses Programm.
fn folgen(s: &mut Stand, a: Aktion) {
    match a {
        Aktion::StartStopp => s.lage.zustand = if s.lage.zustand == Zustand::Aufnahme { Zustand::Erkennt } else { Zustand::Aufnahme },
        Aktion::Aktiv(an) => s.aktiv = an,
        Aktion::Modus(m) => s.e.modus = m,
        Aktion::Seite(seite) => s.seite = seite,
        Aktion::Form(f) => s.e.form = f,
        Aktion::Frost(w, _) => s.e.frost = w,
        Aktion::Groesse(g) => s.e.groesse = g,
        Aktion::KombinationAufnehmen => s.nimmt_kombination_auf ^= true,
        Aktion::Genau(an) => s.e.genau = an,
        Aktion::Live(an) => s.e.live = an,
        Aktion::Sprache(x) => s.e.sprache = x,
        Aktion::Sprachbefehle(an) => s.e.sprachbefehle = an,
        Aktion::OhneFuellwoerter(an) => s.e.ohne_fuellwoerter = an,
        Aktion::Anzeige(an) => s.e.anzeige = an,
        Aktion::Anmeldung(an) => s.anmeldung = an,
        Aktion::VerlaufFuehren(an) => s.e.verlauf = an,
        Aktion::Aufbewahrung(t) => s.e.aufbewahrung = t,
        Aktion::VerlaufLoeschen => s.eintraege = Ok(Vec::new()),
        Aktion::Suche(t) => s.suche = t,
        Aktion::Dock(an) => s.e.dock = an,
        Aktion::Entwickler(an) => s.e.entwickler = an,
        Aktion::Updates(an) => s.e.updates = an,
        Aktion::UpdateSuchen => s.update = Update::Sucht,
        Aktion::UpdateEinsetzen => s.update = Update::Laedt("2.8.0".into(), 0.0),
        Aktion::EintragLoeschen(id) => {
            s.geloescht = s.eintraege.as_ref().ok().and_then(|e| e.iter().find(|e| e.id == id)).cloned().map(Geloescht::Diktat);
            _ = s.eintraege.as_mut().map(|e| e.retain(|e| e.id != id));
        }
        Aktion::Rueckgaengig => match s.geloescht.take() {
            Some(Geloescht::Diktat(e)) => _ = s.eintraege.as_mut().map(|alle| alle.push(e)),
            Some(Geloescht::Wort(i, k)) => korrektur::zurueckholen(&mut s.e.korrekturen, i, k),
            None => {}
        },
        Aktion::KorrekturNeu(von, nach) => s.meldung = korrektur::anlegen(&mut s.e.korrekturen, &von, &nach).err().map(String::from),
        Aktion::KorrekturWeg(id) => {
            if let Some(i) = s.e.korrekturen.iter().position(|k| k.id == id) {
                s.geloescht = Some(Geloescht::Wort(i, s.e.korrekturen.remove(i)));
            }
        }
        Aktion::ModellHolen(m) => s.laedt_schnelle[m as usize] = Some(0.0),
        Aktion::Schnell(m) if s.schnelle_da[m as usize] => s.e.schnell = m,
        Aktion::Schnell(m) => s.laedt_schnelle[m as usize] = Some(0.0),
        Aktion::GenauesModellHolen => s.laedt_genaues_modell = Some(0.0),
        Aktion::Neuigkeiten(_) | Aktion::UpdateZeigen | Aktion::UpdateFensterZu | Aktion::Zurueck | Aktion::Vor | Aktion::Suchen | Aktion::Gesucht | Aktion::Kopieren(_) | Aktion::Beenden | Aktion::Mikrofon | Aktion::Bedienungshilfen | Aktion::ModellLoeschen(_) | Aktion::OrdnerZeigen | Aktion::WoerterbuchAusgeben | Aktion::WoerterbuchEinlesen => {}
    }
}

/// Etwas, das von außen kommt: ein Zwischenstand, ein Fehler, ein Download.
fn geschehen(z: &mut Zufall, s: &mut Stand) {
    match z.zahl(11) {
        0 => s.lage.zustand = [Zustand::OhneModell, Zustand::Laedt, Zustand::Bereit, Zustand::Aufnahme, Zustand::Erkennt][z.zahl(5)],
        1 => s.lage.text = z.text(),
        2 => s.lage.hinweis = z.ja().then(|| z.text()),
        3 => (s.lage.ziel, s.lage.nicht_eingefuegt) = (z.ja().then(|| z.text()), z.ja()),
        4 => s.meldung = z.ja().then(|| z.text()),
        9 => {
            let v = String::from("2.8.0");
            s.update = [Update::Ruhe, Update::Aktuell, Update::Kommt(v.clone()), Update::Neu(v.clone(), z.text()), Update::Laedt(v.clone(), 0.4), Update::Bereit(v), Update::Fehler(z.text()), Update::Laedt("2.8.0".into(), 1.0), Update::Erneuert, Update::OhneAntwort(z.text()), Update::Wartet("2.8.0".into())][z.zahl(11)].clone();
        }
        5 => (s.laedt_schnelle, s.laedt_genaues_modell) = ([0, 1].map(|_| z.ja().then(|| z.zahl(101) as f64 / 100.0)), z.ja().then(|| z.zahl(101) as f64 / 100.0)),
        6 => (s.schnelle_da, s.mikrofon, s.bedienungshilfen, s.genaues_modell) = ([z.ja(), z.ja()], [Freigabe::Offen, Freigabe::Erteilt, Freigabe::Verweigert][z.zahl(3)], z.ja(), z.ja()),
        7 => {
            let n = if z.zahl(4) == 0 { 300 } else { z.zahl(6) };
            s.eintraege = if z.zahl(8) == 0 { Err(z.text()) } else { Ok((0..n).map(|i| Eintrag { id: i.to_string(), text: z.text(), zeit: jetzt() - z.zahl(9_000_000) as f64 }).collect()) };
        }
        8 => {
            let speicher = Speicher { belegt: z.0 >> z.zahl(64), spitze: z.0, neural: z.0 >> z.zahl(64) };
            s.proben.push(Probe { speicher, prozessor: z.ja().then(|| z.zahl(2000) as f64), watt: z.ja().then(|| z.zahl(100) as f64) });
            s.modelle = [0, 1].map(|_| Modelllage { fenster: z.ja().then_some(35), laedt: z.ja(), ms: z.ja().then(|| z.zahl(100_000) as f64) });
            s.lage.bilanz = z.ja().then(|| Bilanz { ton: z.zahl(4000) as f64, fertig_ms: z.zahl(9000) as f64, verbrauch: z.ja().then(|| Verbrauch { rechenzeit: z.zahl(9000) as f64, joule: z.ja().then_some(12.0) }) });
        }
        _ => {
            let k = Kombination { taste: z.zahl(128) as u16, zusatz: (z.zahl(16) as u64) << 17 };
            (s.e.kombination, s.kombination) = (k, crate::kuerzel::anzeige(k, "Y"));
            s.e.aufbewahrung = AUFBEWAHRUNG[z.zahl(AUFBEWAHRUNG.len())];
        }
    }
}

fn alle(v: &NSView, aus: &mut Vec<Retained<NSView>>) {
    for k in v.subviews().iter().filter(|k| !k.isHidden()) {
        alle(&k, aus);
        aus.push(k);
    }
}

/// Betätigt ein Steuerelement so, wie es ein Klick täte. Menüs würden auf eine Auswahl warten, darum wählt der Affe dort selbst.
fn betaetigen(z: &mut Zufall, v: &NSView) {
    if let Some(p) = v.downcast_ref::<NSPopUpButton>() {
        p.selectItemAtIndex(z.zahl(p.numberOfItems().max(1) as usize) as isize);
        // SAFETY: genau das Ziel und die Aktion, die das Element selbst benutzt.
        unsafe { p.sendAction_to(p.action(), p.target().as_deref()) };
    } else if let Some(p) = v.downcast_ref::<NSSegmentedControl>() {
        p.setSelectedSegment(z.zahl(p.segmentCount().max(1) as usize) as isize);
        // SAFETY: wie oben.
        unsafe { p.sendAction_to(p.action(), p.target().as_deref()) };
    } else if let Some(r) = v.downcast_ref::<NSSlider>() {
        r.setDoubleValue(z.zahl(101) as f64);
        // SAFETY: wie oben.
        unsafe { r.sendAction_to(r.action(), r.target().as_deref()) };
    } else if let Some(f) = v.downcast_ref::<NSSearchField>() {
        f.setStringValue(&ns(["", "a", "Modell", "glas", "gibt es nicht"][z.zahl(5)]));
        // SAFETY: wie oben.
        unsafe { f.sendAction_to(f.action(), f.target().as_deref()) };
    } else if let Some(t) = v.downcast_ref::<NSTableView>() {
        // Wie die Pfeiltasten: wählt eine Zeile, die sich wählen lässt.
        t.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(z.zahl(t.numberOfRows().max(1) as usize)), false);
    } else if let Some(f) = v.downcast_ref::<NSTextField>() {
        f.setStringValue(&ns(&z.text()));
    } else if let Some(f) = v.downcast_ref::<Flaeche>() {
        f.accessibilityPerformPress();
    } else if let Some(c) = v.downcast_ref::<NSControl>() {
        // SAFETY: ein Klick ohne Maus.
        unsafe { c.performClick(None) };
    }
}

fn speicher() -> f64 {
    let aus = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output();
    aus.ok().and_then(|a| String::from_utf8_lossy(&a.stdout).trim().parse::<f64>().ok()).unwrap_or(f64::NAN) / 1024.0
}

pub fn klettern(saat: u64, schritte: usize) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    app.finishLaunching();
    let mut z = Zufall(saat.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut s = bilder::stand(Zustand::Bereit);
    let geklickt = Rc::new(RefCell::new(Vec::new()));
    let sammeln = geklickt.clone();
    let tun: Tun = Rc::new(move |a| sammeln.borrow_mut().push(a));
    let f = Fenster::neu(mtm, &tun, || {});
    // Weit neben dem Bildschirm: Es zeichnet wie sonst, stört aber niemanden.
    f.fenster.setFrameOrigin(NSPoint::new(-20_000.0, -20_000.0));
    let hud = Hud::neu(mtm);
    let (mut langsam, mut ragt, mut zahl, mut anfangs) = (0.0f64, std::collections::BTreeSet::new(), 0usize, 0.0);
    let mut je_seite = std::collections::BTreeMap::<String, (Vec<f64>, Vec<f64>)>::new();
    for schritt in 0..schritte {
        autoreleasepool(|_| -> Result<(), String> {
            let vorher = format!("Saat {saat}, Schritt {schritt}, Seite {:?}", s.seite);
            // Steht vor dem Absturz da, denn danach kommt nichts mehr.
            if std::env::var_os("VELLUM_SPUR").is_some() {
                eprintln!("{vorher}");
            }
            // Das Fenster unter der Menüleiste gehört dazu, auch wenn es zu ist.
            let (mut teile, klickbar) = (Vec::new(), Halter::default());
            let inhalt = f.fenster.contentView().ok_or("Fenster leer")?;
            alle(&inhalt, &mut teile);
            let popover = popover::bauen(mtm, &klickbar, &s, &tun);
            alle(&popover, &mut teile);
            teile.retain(|t| match t.downcast_ref::<NSTextField>() {
                Some(f) => f.isEditable(),
                None => t.downcast_ref::<Flaeche>().is_some_and(|f| f.acceptsFirstMouse(None) || f.isAccessibilityElement()) || t.downcast_ref::<NSControl>().is_some_and(NSControl::isEnabled),
            });
            match z.zahl(10) {
                0..5 if !teile.is_empty() => {
                    let t = teile.swap_remove(z.zahl(teile.len()));
                    betaetigen(&mut z, &t);
                }
                5 => {
                    let da = seiten::sichtbar(s.e.entwickler);
                    s.seite = da[z.zahl(da.len())].0;
                }
                6 => {
                    hud.einrichten(s.e.form, s.e.frost, s.e.groesse);
                    hud.zum_testen([Bild::Hoert, Bild::Erkennt, Bild::Fertig, Bild::Hinweis][z.zahl(4)]);
                }
                7 if z.zahl(10) == 0 => f.leeren(),
                _ => geschehen(&mut z, &mut s),
            }
            for a in geklickt.take() {
                zahl += 1;
                if matches!(a, Aktion::Zurueck | Aktion::Vor)
                    && let Some(seite) = f.blaettern(a == Aktion::Vor)
                {
                    s.seite = seite;
                }
                folgen(&mut s, a);
            }
            let uhr = Instant::now();
            f.zeigen(&s, &tun);
            let fenster = uhr.elapsed().as_secs_f64() * 1000.0;
            let h = Halter::default();
            let pop = popover::bauen(mtm, &h, &s, &tun);
            pop.layoutSubtreeIfNeeded();
            let ms = uhr.elapsed().as_secs_f64() * 1000.0;
            if ms > 200.0 {
                println!("{vorher}: {ms:.0} ms, davon Fenster {fenster:.0}, für {:?}, {} Diktate", s.seite, s.eintraege.as_ref().map_or(0, Vec::len));
            }
            langsam = langsam.max(ms);
            let (mitte, menue) = je_seite.entry(format!("{:?}", s.seite)).or_insert_with(|| (Vec::new(), Vec::new()));
            mitte.push(fenster);
            menue.push(ms - fenster);
            // Seitlich darf nichts über den Rand; nach unten rollt die Seite.
            for (wo, wurzel) in [("Fenster", f.fenster.contentView().ok_or("Fenster leer")?), ("Menüleiste", pop)] {
                let mut teile = Vec::new();
                alle(&wurzel, &mut teile);
                let grenze = wurzel.bounds();
                for t in teile.iter().filter(|t| t.downcast_ref::<NSTextField>().is_some() || t.downcast_ref::<NSButton>().is_some()) {
                    let r = t.convertRect_toView(t.bounds(), Some(&wurzel));
                    if r.origin.x < grenze.origin.x - 1.0 || r.origin.x + r.size.width > grenze.origin.x + grenze.size.width + 1.0 {
                        let was = t.downcast_ref::<NSControl>().map(|c| c.stringValue().to_string().chars().take(30).collect::<String>());
                        if ragt.len() < 20 && ragt.insert(format!("{wo} {:?} {was:?}", s.seite)) {
                            println!("{vorher}: ragt heraus in {wo}, {was:?}, {:.0} bis {:.0} von {:.0}", r.origin.x, r.origin.x + r.size.width, grenze.size.width);
                        }
                    }
                }
            }
            Ok(())
        })?;
        // Damit AppKit aufräumen kann wie zwischen zwei Klicks.
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.001));
        if schritt == schritte / 4 {
            anfangs = speicher();
        }
    }
    for (seite, (mut fenster, mut menue)) in je_seite {
        fenster.sort_by(f64::total_cmp);
        menue.sort_by(f64::total_cmp);
        let n = fenster.len();
        println!("{seite}: Fenster {:.1} ms, 90 % {:.1}, höchstens {:.1}; Menüleiste {:.1}, höchstens {:.1}", fenster[n / 2], fenster[n * 9 / 10], fenster[n - 1], menue[n / 2], menue[n - 1]);
    }
    println!("Saat {saat}: {schritte} Schritte, {zahl} Aktionen, langsamster Schritt {langsam:.0} ms, Speicher nach einem Viertel {anfangs:.0} MB, am Ende {:.0} MB, {} Stellen ragen heraus", speicher(), ragt.len());
    Ok(())
}

/// Zieht den Glasregler mit gedachten Mausereignissen, in einem Fenster neben dem Bildschirm. Während AppKit die Maus verfolgt, müssen
/// Zeitgeber der Anzeige weiterlaufen, der Regler muss jeden Wert melden und das Loslassen genau einmal; danach gelten auch die Pfeiltasten.
pub fn ziehen() -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    let mut s = bilder::stand(Zustand::Bereit);
    s.seite = Seite::Pille;
    let gemeldet = Rc::new(RefCell::new(Vec::new()));
    let sammeln = gemeldet.clone();
    let tun: Tun = Rc::new(move |a| {
        if let Aktion::Frost(w, los) = a {
            sammeln.borrow_mut().push((w, los));
        }
    });
    let f = Fenster::neu(mtm, &tun, || {});
    f.zeigen(&s, &tun);
    let mut teile = Vec::new();
    let inhalt = f.fenster.contentView().ok_or("Fenster leer")?;
    alle(&inhalt, &mut teile);
    let regler = teile.iter().find_map(|t| t.downcast_ref::<NSSlider>()).ok_or("Kein Regler auf der Seite")?;
    f.fenster.orderFrontRegardless();
    // Beim Zeigen holt macOS das Fenster auf den Bildschirm, deshalb erst danach.
    f.fenster.setFrameOrigin(NSPoint::new(-20_000.0, -20_000.0));
    inhalt.layoutSubtreeIfNeeded();
    regler.scrollRectToVisible(regler.bounds());
    NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.3));
    let takte = Rc::new(std::cell::Cell::new(0));
    let zaehler = takte.clone();
    let block = block2::RcBlock::new(move |_| {
        zaehler.set(zaehler.get() + 1);
    });
    // SAFETY: Zeitgeber und Block bleiben auf dem Hauptfaden; die Betriebsart ist eine Konstante von Foundation.
    unsafe {
        let t = NSTimer::timerWithTimeInterval_repeats_block(1.0 / 60.0, true, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes);
    }
    let r = regler.bounds().size;
    let maus = |art: NSEventType, anteil: f64| {
        let wo = regler.convertPoint_toView(NSPoint::new(r.width * anteil, r.height / 2.0), None);
        NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(art, wo, NSEventModifierFlags::empty(), 0.0, f.fenster.windowNumber(), None, 0, 1, 1.0).ok_or("Kein Mausereignis")
    };
    regler.setDoubleValue(0.0);
    // Drücken, ziehen, loslassen, nach und nach wie von einer Hand.
    let mut hand = vec![maus(NSEventType::LeftMouseDown, 0.1)?];
    for i in 0..=40 {
        hand.push(maus(NSEventType::LeftMouseDragged, 0.1 + 0.02 * f64::from(i))?);
    }
    hand.push(maus(NSEventType::LeftMouseUp, 0.9)?);
    let hand = RefCell::new(hand.into_iter());
    let block = block2::RcBlock::new(move |t: std::ptr::NonNull<NSTimer>| match hand.borrow_mut().next() {
        Some(e) => NSApplication::sharedApplication(MainThreadMarker::new().unwrap()).postEvent_atStart(&e, false),
        // SAFETY: Der Zeitgeber lebt, solange er seinen Block aufruft.
        None => unsafe { t.as_ref() }.invalidate(),
    });
    // SAFETY: wie oben.
    unsafe {
        let t = NSTimer::timerWithTimeInterval_repeats_block(0.02, true, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes);
    }
    let uhr = Instant::now();
    while uhr.elapsed().as_secs_f64() < 1.5 {
        let bis = NSDate::dateWithTimeIntervalSinceNow(0.05);
        // SAFETY: Konstante von Foundation.
        if let Some(e) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&bis), unsafe { NSDefaultRunLoopMode }, true) {
            app.sendEvent(&e);
        }
    }
    let (dauer, waehrend) = (uhr.elapsed().as_secs_f64(), takte.get());
    let werte = gemeldet.take();
    println!("Regler {:?}, an {}. Gezogen {dauer:.2} s, {} Werte von {:?} bis {:?}, Anzeige {waehrend} Bilder, Regler steht auf {:.0}", regler.convertRect_toView(regler.bounds(), None), regler.isEnabled(), werte.len(), werte.first(), werte.last(), regler.doubleValue());
    let geordnet = werte.windows(2).all(|w| w[0].0 <= w[1].0);
    let gut = werte.len() > 20 && geordnet && werte.iter().filter(|w| w.1).count() == 1 && werte.last().is_some_and(|w| w.1 && f64::from(w.0) == regler.doubleValue().round()) && waehrend as f64 > dauer * 40.0;
    if !gut {
        return Err(format!("Der Regler verhält sich falsch: {werte:?}"));
    }
    // Ohne Fokus lässt AppKit die Taste fallen.
    let nimmt = f.fenster.makeFirstResponder(Some(regler));
    let vorher = regler.doubleValue();
    for (zeichen, code) in [("\u{F703}", 124), ("\u{F702}", 123), ("\u{F702}", 123)] {
        let t = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(NSEventType::KeyDown, NSPoint::ZERO, NSEventModifierFlags::Function | NSEventModifierFlags::NumericPad, 0.0, f.fenster.windowNumber(), None, &ns(zeichen), &ns(zeichen), false, code).ok_or("Kein Tastenereignis")?;
        regler.keyDown(&t);
    }
    let werte = gemeldet.take();
    println!("Pfeiltasten (nimmt sie an: {nimmt}): von {vorher:.0} auf {:.0}, gemeldet {werte:?}", regler.doubleValue());
    if werte.len() != 3 || regler.doubleValue() >= vorher {
        return Err("Die Pfeiltasten bewegen den Regler nicht".into());
    }
    Ok(())
}

/// Sonst nimmt die Liste keinen Klick an, und wirklich nach vorn darf eine Prüfung nicht: Dort arbeitet jemand.
pub(super) fn als_waere_es_vorn() {
    extern "C-unwind" fn vorn(_: &NSWindow, _: Sel) -> Bool {
        Bool::YES
    }
    if let Some(m) = NSWindow::class().instance_method(sel!(isKeyWindow)) {
        // SAFETY: Dieselbe Signatur wie das Original, und es gilt nur in diesem Prüfprogramm.
        unsafe { m.set_implementation(std::mem::transmute::<extern "C-unwind" fn(&NSWindow, Sel) -> Bool, Imp>(vorn)) };
    }
}

/// Spielt ein Update im echten Fenster durch, neben dem Bildschirm und ohne Netz: Zu jedem Schritt muss der passende Satz auf der Seite stehen.
pub fn updates() -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    app.finishLaunching();
    let tun: Tun = Rc::new(|_| {});
    let (f, u) = (Fenster::neu(mtm, &tun, || {}), Updatefenster::neu(mtm));
    let v = || String::from("3.0.0");
    let schritte = [
        (Update::Ruhe, "Nach Updates suchen"),
        (Update::Sucht, "Suche nach Updates …"),
        (Update::Aktuell, "Vellum ist auf dem neuesten Stand"),
        (Update::Sucht, "Suche nach Updates …"),
        (Update::OhneAntwort(v()), "Die Suche hat nicht geklappt"),
        (Update::Kommt(v()), "Vellum 3.0.0 kommt gleich"),
        (Update::Neu(v(), v()), "Vellum 3.0.0 ist verfügbar"),
        (Update::Laedt(v(), 0.0), "0 %"),
        (Update::Laedt(v(), 0.5), "50 %"),
        (Update::Laedt(v(), 1.0), "Vellum 3.0.0 wird geprüft"),
        (Update::Bereit(v()), "Vellum 3.0.0 ist bereit"),
        (Update::Wartet(v()), "Vellum 3.0.0 startet gleich"),
        (Update::Erneuert, "Vellum wurde aktualisiert"),
        (Update::Fehler(v()), "Das Update hat nicht geklappt"),
    ];
    let mut s = bilder::stand(Zustand::Bereit);
    s.seite = Seite::Allgemein;
    let mut falsch = 0;
    for (update, soll) in schritte {
        s.update = update;
        f.zeigen(&s, &tun);
        u.zeigen(&Lage { update: s.update.clone(), notizen: "• Neu".into(), nachgesehen: 0.0, von_selbst: true, fassung: v() }, &tun);
        for (wo, fenster) in [("Seite", &f.fenster), ("Fenster", &u.fenster)] {
            let mut teile = Vec::new();
            let inhalt = fenster.contentView().ok_or("Fenster leer")?;
            inhalt.layoutSubtreeIfNeeded();
            alle(&inhalt, &mut teile);
            let da = teile.iter().filter_map(|t| t.downcast_ref::<NSTextField>()).any(|t| t.stringValue().to_string() == soll);
            // Ein Knopf, der sich in die Breite zieht, drückt den Text daneben zusammen.
            let breit = teile.iter().filter_map(|t| t.downcast_ref::<NSButton>()).map(|k| k.frame().size.width - k.fittingSize().width).fold(0.0, f64::max);
            let gut = da && breit < 20.0;
            println!("{} {wo}: „{soll}“, breitester Überstand eines Knopfs {breit:.0}", if gut { "GUT    " } else { "FALSCH " });
            falsch += usize::from(!gut);
        }
    }
    if falsch > 0 { Err(format!("{falsch} Schritte sind nicht richtig zu sehen")) } else { Ok(()) }
}

/// Bedient die Seitenleiste mit gedachter Maus und Tastatur, in einem Fenster neben dem Bildschirm: Kopf, Hinweis, Seite, Suche mit
/// Eingabetaste und Klick auf einen Fund. Jeder Schritt muss auf der richtigen Seite landen, der Fund auch am richtigen Abschnitt.
pub fn leiste() -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    app.finishLaunching();
    let s = RefCell::new(bilder::stand(Zustand::OhneModell));
    (s.borrow_mut().seite, s.borrow_mut().bedienungshilfen) = (Seite::Diktat, false);
    let geklickt = Rc::new(RefCell::new(Vec::new()));
    let sammeln = geklickt.clone();
    let tun: Tun = Rc::new(move |a| sammeln.borrow_mut().push(a));
    let f = Fenster::neu(mtm, &tun, || {});
    // So niedrig, dass zu jedem Abschnitt gerollt werden muss.
    f.fenster.setContentSize(f.fenster.contentMinSize());
    f.zeigen(&s.borrow(), &tun);
    als_waere_es_vorn();
    // macOS lässt immer eine Ecke auf dem Bildschirm stehen.
    f.fenster.setAlphaValue(0.0);
    f.fenster.orderFrontRegardless();
    let warten = || {
        let uhr = Instant::now();
        while uhr.elapsed().as_secs_f64() < 0.3 {
            // SAFETY: Konstante von Foundation.
            if let Some(e) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&NSDate::dateWithTimeIntervalSinceNow(0.03)), unsafe { NSDefaultRunLoopMode }, true) {
                app.sendEvent(&e);
            }
            for a in geklickt.take() {
                folgen(&mut s.borrow_mut(), a);
                f.zeigen(&s.borrow(), &tun);
            }
        }
        (s.borrow().seite, f.rollstand())
    };
    warten();
    let liste = f.leiste.liste();
    let klick = |zeile: isize| {
        let r = liste.rectOfRow(zeile);
        let wo = liste.convertPoint_toView(NSPoint::new(r.origin.x + r.size.width / 2.0, r.origin.y + r.size.height / 2.0), None);
        let maus = |art| NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(art, wo, NSEventModifierFlags::empty(), 0.0, f.fenster.windowNumber(), None, 0, 1, 1.0);
        // Nicht über das Fenster: Im Hintergrund nimmt macOS den ersten Klick nur, um es nach vorn zu holen.
        let getroffen = f.fenster.contentView().and_then(|v| v.hitTest(wo));
        if let (Some(v), Some(ab), Some(auf)) = (getroffen, maus(NSEventType::LeftMouseDown), maus(NSEventType::LeftMouseUp)) {
            // Die Liste wartet nach dem Drücken selbst auf das Loslassen, die Flächen bekommen es wie gewohnt danach.
            app.postEvent_atStart(&auf, false);
            v.mouseDown(&ab);
            // SAFETY: Konstante von Foundation.
            if let Some(e) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::LeftMouseUp, None, unsafe { NSDefaultRunLoopMode }, true) {
                v.mouseUp(&e);
            }
        }
        warten()
    };
    let tippen = |zeichen: &str, code: u16| {
        let e = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(NSEventType::KeyDown, NSPoint::ZERO, NSEventModifierFlags::empty(), 0.0, f.fenster.windowNumber(), None, &ns(zeichen), &ns(zeichen), false, code);
        e.inspect(|e| f.fenster.sendEvent(e));
        warten()
    };
    let mut falsch = Vec::new();
    let mut pruefen = |was: &str, da: (Seite, f64), soll: Seite, gerollt: bool| {
        println!("{was}: {:?}, {:.0} Punkte gerollt", da.0, da.1);
        if da.0 != soll || (da.1 > 1.0) != gerollt {
            falsch.push(was.to_string());
        }
    };
    pruefen("Klick auf den Kopf", klick(0), Seite::Uebersicht, false);
    pruefen("Klick auf „Freigabe fehlt“", klick(2), Seite::Allgemein, false);
    pruefen("Klick auf „Sprachmodell fehlt“", klick(3), Seite::Modelle, false);
    pruefen("Klick auf „Übersicht“", klick(5), Seite::Uebersicht, false);
    f.suchen();
    for z in ["g", "l", "a", "s"] {
        tippen(z, 0);
    }
    let zeilen = liste.numberOfRows();
    pruefen(&format!("Suche „{}“, {zeilen} Treffer", f.leiste.suchfeld().stringValue()), warten(), Seite::Uebersicht, false);
    pruefen("Eingabetaste", tippen("\r", 36), Seite::Pille, true);
    f.nach_oben();
    pruefen("Klick auf den Fund", klick(0), Seite::Pille, true);
    f.nach_oben();
    pruefen("Noch ein Klick auf den Fund", klick(0), Seite::Pille, true);
    println!("Zurück und vorwärts möglich: {:?}", f.pfeile());
    if !falsch.is_empty() || f.pfeile() != (true, false) {
        return Err(format!("Die Seitenleiste verhält sich falsch: {falsch:?}"));
    }
    Ok(())
}
