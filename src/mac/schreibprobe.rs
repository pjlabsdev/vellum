//! `vellum --schreibprobe KENNUNG DATEI`: schreibt mit demselben Weg wie ein Diktat in das Feld im Fokus und notiert, was ankam.
//! Läuft in der App selbst, weil nur sie die Freigabe dafür hat. In ein Feld, in dem schon etwas steht, schreibt die Probe nie.
use super::einfuegen::{self, vorn};
use crate::anhang::Anhang;
use crate::live::{Sitzung, Zielfeld};
use std::fmt::Write;
use std::time::{Duration, Instant};

const SCHRITTE: [&str; 6] = [
    "Heute prüfen wir",
    "Heute prüfen wir die Größe von zwölf Übungen",
    "Heute prüfen wir die Größe von zwölf Übungen und",
    "Heute prüfen wir die Größe von zwei Übungen und schreiben",
    "Heute prüfen wir die Größe von zwei Übungen und schreiben sie auf.",
    "Heute prüfen wir die Größe von zwei Übungen und schreiben sie auf.\nZweite Zeile\n\nNeuer Absatz",
];

/// Was die Probe als zweites Diktat hinter das erste schreibt.
const ANSCHLUSS: &str = "Und noch ein Satz.";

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
            for t in SCHRITTE.into_iter().filter(|t| SCHRITTE[5].starts_with(t)) {
                let uhr = Instant::now();
                a.mitschreiben(t, true).map_err(|e| format!("„{t}“ {e:?}, {}", einfuegen::befund()))?;
                zeiten.push(format!("{:.1}", uhr.elapsed().as_secs_f64() * 1000.0));
                std::thread::sleep(Duration::from_millis(80));
            }
            a.fertig(SCHRITTE[5]).map_err(|e| format!("Schluss {e:?}"))?;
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
    Ok(())
}
