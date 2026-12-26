//! `vellum --schreibprobe KENNUNG DATEI`: schreibt mit demselben Weg wie ein Diktat in das Feld im Fokus und notiert, was ankam.
//! Läuft in der App selbst, weil nur sie die Freigabe dafür hat. In ein Feld, in dem schon etwas steht, schreibt die Probe nie.
use super::einfuegen::{self, vorn};
use crate::anhang::Anhang;
use crate::live::{Sitzung, Zielfeld};
use objc2_application_services::AXUIElement;
use objc2_core_graphics::CGEventFlags;
use std::fmt::Write;
use std::time::{Duration, Instant};

const SCHRITTE: [&str; 9] = [
    "Heute prüfen wir",
    "Heute prüfen wir die Größe von zwölf Übungen",
    "Heute prüfen wir die Größe von zwölf Übungen und",
    "Heute prüfen wir die Größe von zwei Übungen und schreiben",
    "Heute prüfen wir die Größe von zwei Übungen und schreiben sie auf.",
    // Nach „neue Zeile“ steht der Umbruch gleich da, auch ohne Text danach, und lässt sich wieder wegnehmen.
    "Heute prüfen wir die Größe von zwei Übungen und schreiben sie auf.\n",
    "Heute prüfen wir die Größe von zwei Übungen und schreiben sie auf.",
    "Heute prüfen wir die Größe von zwei Übungen und schreiben sie auf.\n",
    "Heute prüfen wir die Größe von zwei Übungen und schreiben sie auf.\nZweite Zeile\n\nNeuer Absatz",
];

/// Was die Probe als zweites Diktat hinter das erste schreibt.
const ANSCHLUSS: &str = "Und noch ein Satz.";

const TERMINAL: &str = "com.apple.Terminal";
/// T und W, mit der Befehlstaste.
const NEUER_TAB: u16 = 17;
const ZUMACHEN: u16 = 13;

pub fn laufen(kennung: &str, datei: &str) {
    let mut b = String::new();
    let r = proben(kennung, &mut b);
    let _ = writeln!(b, "{kennung}: {}", r.map_or_else(|e| format!("FEHLER {e}"), |()| "gut".into()));
    if let Err(e) = std::fs::write(datei, b) {
        eprintln!("{datei}: {e}");
    }
}

fn proben(kennung: &str, b: &mut String) -> Result<(), String> {
    let bis = Instant::now() + Duration::from_secs(8);
    while vorn().is_none_or(|v| v.kennung != kennung) {
        if Instant::now() > bis {
            return Err("App nicht vorn".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    for (runde, zurueck) in [("zurücknehmen", true), ("stehen lassen", false)] {
        let uhr = Instant::now();
        let z = einfuegen::ziel().map_err(|e| format!("kein Ziel: {e:?}, {}", einfuegen::befund()))?;
        let _ = writeln!(b, "{kennung}: Feld gefunden nach {:.0} ms", uhr.elapsed().as_secs_f64() * 1000.0);
        let mut feld = z.feld;
        if feld.lesen().is_none_or(|s| s.text.iter().any(|c| *c != 10)) {
            return Err(format!("Feld nicht leer oder nicht lesbar, {}", einfuegen::befund()));
        }
        let mut s = Sitzung::beginnen(feld).map_err(|e| format!("{runde}: Beginn {e:?}"))?;
        let mut zeiten = Vec::new();
        if z.nur_anhaengen {
            let mut a = Anhang::neu(s);
            for t in SCHRITTE.into_iter().filter(|t| SCHRITTE[8].starts_with(t)) {
                let uhr = Instant::now();
                a.mitschreiben(t, 0).map_err(|e| format!("„{t}“ {e:?}, {}", einfuegen::befund()))?;
                zeiten.push(format!("{:.1}", uhr.elapsed().as_secs_f64() * 1000.0));
                std::thread::sleep(Duration::from_millis(80));
            }
            a.fertig(SCHRITTE[8]).map_err(|e| format!("Schluss {e:?}"))?;
            // Ohne Rücktaste lässt sich nichts zurücknehmen, darum nur diese eine Runde.
            let _ = writeln!(b, "{kennung}: nur anhängend, ms je Schritt {}", zeiten.join(" "));
            break;
        }
        for t in SCHRITTE {
            let uhr = Instant::now();
            if let Err(e) = s.setzen(t) {
                // Derselbe Ausweg wie im Diktat, wenn ein Webfeld alles nur weiterreicht.
                let schon = s.verschluckt().filter(|_| z.nur_hinten).ok_or_else(|| format!("{runde}: „{t}“ {e:?}, {}", einfuegen::befund()))?;
                let _ = writeln!(b, "{kennung}: verschluckt, weiter mit Tasten");
                let feld: Box<dyn Zielfeld> = Box::new(super::tasten::Tasten::neu(z.pid, true, &schon));
                s = Sitzung::fortsetzen(feld, &schon).ok_or("Fenster gewechselt")?;
                s.setzen(t).map_err(|e| format!("{runde}: weiter mit Tasten {e:?}"))?;
            }
            zeiten.push(format!("{:.1}", uhr.elapsed().as_secs_f64() * 1000.0));
            // So viel Abstand wie zwischen zwei Zwischenständen.
            std::thread::sleep(Duration::from_millis(80));
        }
        let _ = writeln!(b, "{kennung}: {runde}, nur hinten {}, ms je Schritt {}", z.nur_hinten, zeiten.join(" "));
        if zurueck && z.nur_hinten {
            lang(b, kennung, &mut s)?;
        }
        if zurueck {
            s.zuruecknehmen().map_err(|e| format!("Zurücknehmen {e:?}"))?;
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    // Ein zweites Diktat gleich dahinter muss mit einem Leerzeichen anschließen.
    std::thread::sleep(Duration::from_millis(200));
    let z = einfuegen::ziel().map_err(|e| format!("Anschluss: kein Ziel: {e:?}"))?;
    let mut s = Sitzung::beginnen(z.feld).map_err(|e| format!("Anschluss: Beginn {e:?}"))?;
    if let Err(e) = s.setzen(ANSCHLUSS) {
        let schon = s.verschluckt().filter(|_| z.nur_hinten).ok_or_else(|| format!("Anschluss: {e:?}"))?;
        let _ = writeln!(b, "{kennung}: Anschluss verschluckt, „{schon}“ ist getippt");
    }
    if kennung == TERMINAL { wechsel(b, z.pid) } else { Ok(()) }
}

/// Ein langes Diktat, bei dem sich am Ende etwas weit vorn ändert. In einem Webeditor muss dafür alles dahinter markiert und neu
/// geschrieben werden. Mit Emoji und Zahlen darin zählen Wörter und Zeichen anders.
fn lang(b: &mut String, kennung: &str, s: &mut Sitzung<Box<dyn Zielfeld>>) -> Result<(), String> {
    let rest = " schreiben wir einen ziemlich langen Text über Übungen, Größen und Straßen, so wie er beim Reden entsteht.".repeat(12);
    let mut zeiten = Vec::new();
    let heikel = rest.replacen("ziemlich langen Text", "0,190 m langen 👋 E-Mail-Text (geht's?) um 12:30 Uhr", 3);
    for t in ["Zuerst", "Zuletzt", "Zuerst"].map(|a| format!("{a}{rest}")).into_iter().chain(["Zuletzt", "Zuerst"].map(|a| format!("{a}{heikel}"))) {
        let uhr = Instant::now();
        s.setzen(&t).map_err(|e| format!("langer Text: {e:?}"))?;
        zeiten.push(format!("{:.0}", uhr.elapsed().as_secs_f64() * 1000.0));
    }
    let _ = writeln!(b, "{kennung}: {} Zeichen ganz neu geschrieben, ms {}", rest.chars().count(), zeiten.join(" "));
    Ok(())
}

/// Klickt jemand während des Diktats oder wechselt den Tab, darf danach nichts mehr ankommen. Der neue Tab schließt sich am Ende wieder.
fn wechsel(b: &mut String, pid: i32) -> Result<(), String> {
    let ziel = || einfuegen::ziel().map_err(|e| format!("Wechsel: kein Ziel: {e:?}")).and_then(|z| Sitzung::beginnen(z.feld).map_err(|e| format!("Wechsel: Beginn {e:?}")));
    let mut s = ziel()?;
    einfuegen::fremder_klick();
    if s.setzen("NACH DEM KLICK").is_ok() {
        return Err("schreibt nach einem Klick weiter".into());
    }
    // SAFETY: Eine beendete App führt nur zu Fehlern bei den Abfragen.
    let app = unsafe { AXUIElement::new_application(pid) };
    let fokus = || einfuegen::als::<AXUIElement>(&app, "AXFocusedUIElement");
    let (mut s, vorher) = (ziel()?, fokus());
    einfuegen::taste(pid, NEUER_TAB, CGEventFlags::MaskCommand)?;
    std::thread::sleep(Duration::from_secs(2));
    if fokus() == vorher || vorn().is_none_or(|v| v.pid != pid) {
        return Err("Es ging kein neuer Tab auf".into());
    }
    let r = s.setzen("NACH DEM WECHSEL");
    // Ein leerer Tab geht ohne Rückfrage zu. Steht doch etwas darin, bleibt er offen und zeigt den Fehler.
    if r.is_ok() {
        return Err("schreibt in den neuen Tab".into());
    }
    einfuegen::taste(pid, ZUMACHEN, CGEventFlags::MaskCommand)?;
    std::thread::sleep(Duration::from_secs(1));
    let _ = writeln!(b, "{TERMINAL}: hält nach Klick und Tabwechsel an, alter Tab wieder vorn: {}", fokus() == vorher);
    Ok(())
}
