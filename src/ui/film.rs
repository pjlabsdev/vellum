//! Filmt die Diktatanzeige Bild für Bild in PNG-Dateien, damit man ihre Bewegung ansehen kann, ohne ein Diktat zu führen.
//! Gezeichnet wird mit derselben Ansicht wie in der App, nur viermal so groß und ohne das Glas dahinter.
use super::bausteine::als_png;
use super::hud::{Bild, Buehne, stimme};
use crate::bewegung::{HOCH, auftritt};
use crate::einstellungen::Form;
use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;
use objc2_foundation::NSSize;
use std::fmt::Write;
use std::path::Path;

const JE_SEKUNDE: f64 = 60.0;
const MASSSTAB: f64 = 4.0;

/// Je Auftritt die Zustände mit ihrer Dauer in Sekunden.
const FOLGE: [&[(Bild, f64)]; 2] = [
    &[(Bild::Hoert, 3.4), (Bild::Erkennt, 0.6), (Bild::Fertig, 1.2)],
    &[(Bild::Hinweis, 1.4)],
];

/// Rechenzeit und Energie je Bild, ohne etwas zu zeigen oder zu schreiben.
pub fn messen() -> Result<(), String> {
    use objc2_app_kit::NSView;
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    NSApplication::sharedApplication(mtm);
    for form in Form::ALLE {
        let buehne = Buehne::neu(mtm);
        buehne.formen(form);
        buehne.wechseln(Bild::Hoert);
        let v: &NSView = &buehne;
        v.setFrameSize(NSSize::new(form.breit() * 2.0, HOCH * 2.0));
        let b = v.bitmapImageRepForCachingDisplayInRect(v.bounds()).ok_or("kein Bildspeicher")?;
        for malen in [false, true] {
            let vor = crate::leistung::verbrauch().ok_or("kein Verbrauch")?;
            for i in 0..1200 {
                buehne.weiter(1.0 / JE_SEKUNDE, stimme(f64::from(i) / JE_SEKUNDE));
                if malen {
                    v.cacheDisplayInRect_toBitmapImageRep(v.bounds(), &b);
                }
            }
            let v = crate::leistung::verbrauch().ok_or("kein Verbrauch")?.seit(vor);
            println!("{form:?} malen {malen}: {:.1} ms je Sekunde Anzeige, {:?} J in 20 s", v.rechenzeit * 1000.0 / 20.0, v.joule);
        }
    }
    Ok(())
}

/// Schreibt `NNNN.png` und je Bild eine Zeile mit Zustand, Breite, Deckkraft und Höhe nach `bilder.txt`.
pub fn drehen(ordner: &Path, form: Form) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    NSApplication::sharedApplication(mtm);
    std::fs::create_dir_all(ordner).map_err(|e| e.to_string())?;
    let (mut n, mut liste) = (0, String::new());
    for teil in FOLGE {
        let buehne = Buehne::neu(mtm);
        buehne.formen(form);
        let dauer: f64 = teil.iter().map(|t| t.1).sum();
        let mut t = 0.0;
        let mut ab = 0.0;
        for &(b, lang) in teil {
            buehne.wechseln(b);
            // Der letzte Zustand bleibt stehen, während die Anzeige geht.
            let bis = ab + lang + if ab + lang >= dauer - 1e-9 { 0.2 } else { 0.0 };
            while t < bis - 1e-9 {
                let breite = buehne.weiter(1.0 / JE_SEKUNDE, if b == Bild::Hoert { stimme(t) } else { 0.0 });
                let (deckkraft, y) = if t > dauer { auftritt(t - dauer, true, false) } else { auftritt(t, false, false) };
                als_png(&buehne, false, NSSize::new(form.breit() * MASSSTAB, HOCH * MASSSTAB), &ordner.join(format!("{n:04}.png")))?;
                let _ = writeln!(liste, "{b:?} {breite:.3} {deckkraft:.3} {y:.3}");
                (n, t) = (n + 1, t + 1.0 / JE_SEKUNDE);
            }
            ab += lang;
        }
    }
    std::fs::write(ordner.join("bilder.txt"), liste).map_err(|e| e.to_string())
}
