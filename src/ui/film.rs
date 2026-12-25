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
