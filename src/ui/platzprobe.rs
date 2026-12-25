//! `vellum --platzprobe KENNUNG DATEI`: zeigt die Diktatanzeige fünf Sekunden lang dort, wo sie bei einem Diktat in der App vorn stünde,
//! und notiert, was über das Feld bekannt war. Schreibt nichts in die App. Gezählt wird, sobald die App ihr Feld nennt, höchstens zehn
//! Sekunden nach dem Zeigen. Läuft in Vellum selbst, weil nur es die Freigabe dafür hat.
use super::hud::{Bild, Hud};
use crate::mac::{einfuegen, ort};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSWorkspace};
use objc2_foundation::{NSDate, NSRunLoop};
use std::fmt::Write;
use std::time::{Duration, Instant};

pub fn laufen(kennung: &str, datei: &str) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    let warten = |s: f64| NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(s));
    let vorn = || NSWorkspace::sharedWorkspace().frontmostApplication().and_then(|a| a.bundleIdentifier()).is_some_and(|k| k.to_string() == kennung);
    let uhr = Instant::now();
    while !vorn() && uhr.elapsed() < Duration::from_secs(8) {
        warten(0.05);
    }
    let mut b = format!("{kennung}: vorn {}\n", vorn());
    // Wie im Diktat: Das Suchen des Ziels weckt Chrome und Word.
    std::thread::spawn(|| drop(einfuegen::ziel()));
    let hud = Hud::neu(mtm);
    let uhr = Instant::now();
    hud.zeigen(Bild::Hoert);
    let _ = writeln!(b, "gezeigt nach {:.0} ms", uhr.elapsed().as_secs_f64() * 1000.0);
    let mut vorher = String::new();
    let mut bekannt = None;
    while uhr.elapsed() < Duration::from_secs(10) && bekannt.is_none_or(|b: Instant| b.elapsed() < Duration::from_secs(5)) {
        hud.takt(None);
        if bekannt.is_none() && hud.feld_bekannt() {
            bekannt = Some(Instant::now());
            let _ = writeln!(b, "Feld bekannt nach {:.0} ms", uhr.elapsed().as_secs_f64() * 1000.0);
        }
        let jetzt = hud.befund();
        // Nur Änderungen, sobald sie zur Ruhe gekommen sind.
        if jetzt != vorher {
            vorher = jetzt;
        } else if !b.ends_with(&format!("{vorher}\n")) {
            let _ = writeln!(b, "{:.0} ms: {vorher}", uhr.elapsed().as_secs_f64() * 1000.0);
        }
        warten(1.0 / 60.0);
    }
    let _ = writeln!(b, "{}", ort::befund());
    if let Err(e) = std::fs::write(datei, b) {
        eprintln!("{datei}: {e}");
    }
}
