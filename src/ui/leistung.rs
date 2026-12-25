//! Die Seite „Leistung“ im Entwicklermodus: was Vellum gerade verbraucht, als Zahl und als Verlauf, dazu die Modelle und das letzte Diktat.
use super::Stand;
use super::bausteine::*;
use super::seiten::{Teile, abschnitt, klein, kopf, platte, zeile};
use crate::leistung::{Modelllage, PROBEN, Probe, groesse, komma};
use crate::mac::diktat::Zustand;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSView;

const HOCH: f64 = 104.0;
const GB: f64 = (1u64 << 30) as f64;

/// Höhen von 0 bis 1. Vorn fehlt, was noch nicht gemessen ist. `mindestens` hält die Kurve in Ruhe flach.
fn hoehen(proben: &[Probe], mindestens: f64, wert: impl Fn(&Probe) -> Option<f64>) -> Vec<f64> {
    let werte: Vec<f64> = proben.iter().map(|p| wert(p).unwrap_or(0.0)).collect();
    let hoch = werte.iter().fold(mindestens, |a, b| a.max(*b));
    std::iter::repeat_n(0.0, PROBEN.saturating_sub(werte.len())).chain(werte.into_iter().map(|w| w / hoch)).collect()
}

/// Kachel mit Name, großer Zahl, Verlauf und einem Satz dazu.
fn messkachel(mtm: MainThreadMarker, bild: (&str, Farbe), titel: &str, wert: Option<(String, &str)>, satz: &str, kurve: Vec<f64>) -> Retained<Flaeche> {
    let kopf = reihe(mtm, &[&kreis(mtm, bild.0, Some(bild.1), 28.0, 13.0), &text(mtm, titel, Schrift::ZeileMittel, true)], 8.0);
    let (zahl, einheit) = wert.unwrap_or(("–".into(), ""));
    let k = Kurve::aus(mtm, kurve, bild.1);
    hoehe(&k, 26.0);
    let oben = reihe(mtm, &[&kopf, &luft(mtm), &grosswert(mtm, &zahl, einheit)], 8.0);
    let f = Flaeche::neu(mtm, Fuellung::Kachel, 14.0).mit(&volle_spalte(mtm, &[&oben, &k, &text(mtm, satz, Schrift::Klein, true)], 6.0), 10.0, 12.0, 9.0);
    hoehe(&f, HOCH);
    f
}

fn modell(mtm: MainThreadMarker, bild: (&str, Farbe), name: &str, m: Modelllage, sonst: &str) -> Retained<NSView> {
    let satz = match m.fenster {
        _ if m.laedt => "Wird geladen".into(),
        Some(s) => format!("Geladen, hört bis zu {s} s am Stück"),
        None => sonst.into(),
    };
    let ms = text(mtm, &m.ms.map_or("–".into(), |ms| format!("{ms:.0} ms")), Schrift::Koerper, true);
    ms.setToolTip(Some(&ns("Dauer des letzten Durchgangs")));
    zeile(mtm, bild, (name, &satz), Some((&ms, 60.0)))
}

/// Warum ein Modell nicht geladen ist.
fn ruht(da: bool, an: bool) -> &'static str {
    match (da, an) {
        (false, _) => "Liegt nicht auf diesem Mac",
        (_, false) => "Nicht geladen, „Genau hören“ ist aus",
        _ => "Nicht geladen, kommt beim nächsten Diktat von selbst",
    }
}

pub fn bauen(mtm: MainThreadMarker, s: &Stand) -> Teile {
    let p = s.proben.last();
    let speicher = p.map(|p| p.speicher);
    let mit_einheit = |b| { let (z, e) = groesse(b); format!("{z} {e}") };
    let kacheln = [
        messkachel(
            mtm,
            ("memorychip.fill", Farbe::Violett),
            "Arbeitsspeicher",
            speicher.map(|s| groesse(s.belegt)),
            &speicher.map_or(String::new(), |s| format!("höchstens {} seit dem Start", mit_einheit(s.spitze))),
            hoehen(&s.proben, 0.5 * GB, |p| Some(p.speicher.belegt as f64)),
        ),
        messkachel(mtm, ("brain.fill", Farbe::Tuerkis), "Neural Engine", speicher.map(|s| groesse(s.neural)), &speicher.filter(|s| s.abrufbar > 0).map_or("Teil des Arbeitsspeichers".into(), |s| format!("Teil des Arbeitsspeichers, dazu {} freigebbar", mit_einheit(s.abrufbar))), hoehen(&s.proben, GB, |p| Some(p.speicher.neural as f64))),
        messkachel(mtm, ("cpu", Farbe::Blau), "Prozessor", p.and_then(|p| p.prozessor).map(|c| (format!("{c:.0}"), "%")), "100 % ist ein ganzer Kern", hoehen(&s.proben, 25.0, |p| p.prozessor)),
        messkachel(mtm, ("bolt.fill", Farbe::Orange), "Strom", p.and_then(|p| p.watt).map(|w| (komma(w, 2), "W")), "nur Prozessor, ohne Neural Engine", hoehen(&s.proben, 0.5, |p| p.watt)),
    ];
    let diktat = match s.lage.bilanz {
        Some(b) => {
            let v = b.verbrauch.map_or("Nicht gemessen".into(), |v| {
                let strom = v.joule.map_or(String::new(), |j| format!(", {} J Strom", komma(j, 1)));
                format!("{} s Rechenzeit{strom}, ohne Neural Engine", komma(v.rechenzeit, 1))
            });
            platte(
                mtm,
                &[
                    &zeile(mtm, ("speedometer", Farbe::Gruen), ("Tempo", &format!("{} s Aufnahme, fertig {:.0} ms nach dem Ende", komma(b.ton, 1), b.fertig_ms)), None),
                    &zeile(mtm, ("cpu", Farbe::Blau), ("Aufwand", &v), None),
                ],
            )
        }
        None => platte(mtm, &[&zeile(mtm, ("speedometer", Farbe::Grau), ("Noch nichts gemessen", if s.e.verlauf { "Die Werte kommen nach dem nächsten Diktat" } else { "Solange „Diktate merken“ aus ist, bleibt auch davon nichts zurück" }), None)]),
    };
    vec![
        kopf(mtm, ("speedometer", Farbe::Gruen), "Verbrauch von Vellum", "Jede Sekunde neu, die Kurven zeigen die letzten 2 Minuten. Gemessen wird nur, solange diese Seite offen ist.", None),
        Retained::into_super(gleich_breit(mtm, &[&kacheln[0], &kacheln[1]], 8.0)),
        Retained::into_super(gleich_breit(mtm, &[&kacheln[2], &kacheln[3]], 8.0)),
        abschnitt(mtm, "Modelle"),
        platte(mtm, &[&modell(mtm, ("hare.fill", Farbe::Blau), "Sofort: Parakeet Ultra", s.modelle[0], ruht(s.lage.zustand != Zustand::OhneModell, true)), &modell(mtm, ("checkmark.seal.fill", Farbe::Violett), "Genau: Cohere Transcribe 2", s.modelle[1], ruht(s.genaues_modell, s.e.genau))]),
        abschnitt(mtm, "Letztes Diktat"),
        diktat,
        klein(mtm, "Die Zahl rechts neben einem Modell ist die Dauer des letzten Durchgangs. Den Strom der Neural Engine zeigt macOS nur mit Verwalterrechten, deshalb fehlt er hier."),
    ]
}
