//! Das Fenster „Updates“, im Ablauf wie das von Mindfrei: installierte Version, Suche, Ergebnis mit dem Text zum Release, Laden, Neustart.
//! Jeder Schritt sieht anders aus, damit nie offen bleibt, ob etwas geschieht.
use super::bausteine::*;
use super::{Aktion, Tun};
use crate::update::Update;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle, NSPoint, NSRect, NSSize};
use std::cell::RefCell;

const BREITE: f64 = 440.0;
const RAND: f64 = 20.0;
const INNEN: f64 = BREITE - 2.0 * RAND;
/// Längere Texte zum Release rollen.
const NOTIZEN: f64 = 180.0;

/// Was das Fenster wissen muss.
#[derive(Clone, Debug, PartialEq)]
pub struct Lage {
    pub update: Update,
    /// Text zum gefundenen Release.
    pub notizen: String,
    pub nachgesehen: f64,
    pub von_selbst: bool,
    pub fassung: String,
}

/// Ein Schritt in Worten, für dieses Fenster und für die Seite „Allgemein“.
pub struct Schritt {
    pub bild: (&'static str, Farbe),
    pub titel: String,
    pub satz: String,
    /// Anteil von 0 bis 1, solange geladen wird.
    pub anteil: Option<f64>,
    /// Es läuft etwas, dessen Ende niemand kennt.
    pub dreht: bool,
    pub knopf: Option<(&'static str, Aktion)>,
}

/// „Heute, 06:45“ oder das Datum.
fn wann(zeit: f64) -> String {
    let f = NSDateFormatter::new();
    f.setDateStyle(NSDateFormatterStyle::ShortStyle);
    f.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    f.setDoesRelativeDateFormatting(true);
    f.stringFromDate(&NSDate::dateWithTimeIntervalSinceReferenceDate(zeit)).to_string()
}

pub fn schritt(u: &Update, nachgesehen: f64, fassung: &str) -> Schritt {
    let zuletzt = if nachgesehen > 0.0 { format!("Zuletzt gesucht: {}", wann(nachgesehen)) } else { "Seit dem Start noch nicht gesucht".into() };
    let s = |sym, farbe, titel: String, satz: String, knopf| Schritt { bild: (sym, farbe), titel, satz, anteil: None, dreht: false, knopf };
    let suchen = |name| Some((name, Aktion::UpdateSuchen));
    match u {
        Update::Ruhe => s("arrow.down.circle.fill", Farbe::Grau, "Nach Updates suchen".into(), zuletzt, suchen("Jetzt suchen")),
        Update::Sucht => Schritt { dreht: true, ..s("magnifyingglass", Farbe::Blau, "Suche nach Updates …".into(), "Vellum fragt bei GitHub nach einer neuen Version".into(), None) },
        Update::Aktuell => s("checkmark", Farbe::Gruen, "Vellum ist auf dem neuesten Stand".into(), zuletzt, suchen("Jetzt suchen")),
        Update::OhneAntwort(f) => s("wifi.exclamationmark", Farbe::Orange, "Die Suche hat nicht geklappt".into(), f.clone(), suchen("Erneut versuchen")),
        Update::Kommt(v) => s("clock.fill", Farbe::Blau, format!("Vellum {v} kommt gleich"), "GitHub baut die App noch. Versuch es in einer halben Stunde wieder.".into(), suchen("Erneut versuchen")),
        Update::Neu(v, satz) => s("arrow.down.circle.fill", Farbe::Orange, format!("Vellum {v} ist verfügbar"), satz.clone(), Some(("Jetzt aktualisieren", Aktion::UpdateEinsetzen))),
        Update::Laedt(v, a) if *a < 1.0 => Schritt { anteil: Some(a.max(0.0)), ..s("arrow.down", Farbe::Blau, format!("Vellum {v} wird geladen"), format!("{:.0} %", a.max(0.0) * 100.0), None) },
        Update::Laedt(v, _) => Schritt { dreht: true, ..s("checkmark.shield.fill", Farbe::Blau, format!("Vellum {v} wird geprüft"), "Geladen. Vellum prüft jetzt Signatur und Version".into(), None) },
        Update::Bereit(v) => s("arrow.clockwise", Farbe::Orange, format!("Vellum {v} ist bereit"), "Geladen und geprüft. Nach dem Neustart läuft die neue Version.".into(), Some(("Jetzt neu starten", Aktion::UpdateEinsetzen))),
        Update::Wartet(v) => Schritt { dreht: true, ..s("arrow.clockwise", Farbe::Blau, format!("Vellum {v} startet gleich"), "Sobald das Diktat oder das Laden des Modells fertig ist".into(), None) },
        Update::Erneuert => s("checkmark", Farbe::Gruen, "Vellum wurde aktualisiert".into(), format!("Jetzt läuft {fassung}"), suchen("Jetzt suchen")),
        Update::Fehler(f) => s("exclamationmark.triangle.fill", Farbe::Rot, "Das Update hat nicht geklappt".into(), f.clone(), suchen("Erneut versuchen")),
    }
}

/// Der Text zum Release, wie ihn jemand liest, der kein Markdown kennt.
pub fn lesbar(t: &str) -> String {
    let zeile = |z: &str| {
        let z = z.trim_end().replace("**", "").replace('`', "");
        let kern = z.trim_start();
        let tiefe = z.len() - kern.len();
        match kern.strip_prefix("- ").or_else(|| kern.strip_prefix("* ")) {
            Some(r) => format!("{}• {r}", " ".repeat(tiefe)),
            None if kern.starts_with('#') => kern.trim_start_matches('#').trim_start().to_string(),
            None => z,
        }
    };
    t.trim().lines().map(zeile).collect::<Vec<_>>().join("\n")
}

fn notizen(mtm: MainThreadMarker, t: &str) -> Retained<NSView> {
    let hoch = absatz(mtm, t, Schrift::Zeile, false, INNEN - 30.0).fittingSize().height + 8.0;
    let rollen = NSTextView::scrollableTextView(mtm);
    rollen.setDrawsBackground(false);
    if let Some(feld) = rollen.documentView().and_then(|d| d.downcast::<NSTextView>().ok()) {
        feld.setString(&ns(t));
        feld.setFont(Some(&Schrift::Zeile.ns()));
        feld.setTextColor(Some(&NSColor::labelColor()));
        feld.setEditable(false);
        feld.setDrawsBackground(false);
        feld.setAccessibilityLabel(Some(&ns("Was neu ist")));
    }
    hoehe(&rollen, hoch.min(NOTIZEN));
    Retained::into_super(Flaeche::neu(mtm, Fuellung::Kachel, 10.0).mit(&rollen, 8.0, 8.0, 8.0))
}

pub fn inhalt(mtm: MainThreadMarker, h: &Halter, l: &Lage, tun: &Tun) -> Retained<NSView> {
    let s = schritt(&l.update, l.nachgesehen, &l.fassung);
    let tat = |a: Aktion| {
        let t = tun.clone();
        move || t(a.clone())
    };
    let bild = zeichen(mtm, s.bild.0, s.bild.1, 44.0, 12.0, 22.0);
    let breit = INNEN - 44.0 - 14.0 - if s.dreht { 30.0 } else { 0.0 };
    let worte = volle_spalte(mtm, &[&absatz(mtm, &s.titel, Schrift::Titel, false, breit), &absatz(mtm, &s.satz, Schrift::Zeile, true, breit)], 3.0);
    let dreht = s.dreht.then(|| kreisel(mtm, &s.titel));
    let oben = fuellzeile(mtm, &bild, &worte, dreht.as_deref().map(|k| k as &NSView), 14.0);
    let mut teile: Vec<Retained<NSView>> = vec![Retained::into_super(oben)];
    if let Some(a) = s.anteil {
        teile.push(Retained::into_super(balken(mtm, &s.titel, a)));
    }
    if let Update::Neu(v, _) = &l.update {
        if !l.notizen.is_empty() {
            teile.push(notizen(mtm, &l.notizen));
        }
        let seite = knopf(mtm, h, "Release-Seite öffnen", tat(Aktion::Neuigkeiten(v.clone())));
        seite.setBordered(false);
        seite.setContentTintColor(Some(&NSColor::linkColor()));
        teile.push(Retained::into_super(reihe(mtm, &[&seite, &luft(mtm)], 0.0)));
    }
    teile.push(Retained::into_super(Retained::into_super(text(mtm, &format!("Installiert: Vellum {}", l.fassung), Schrift::Zeile, true))));
    // SAFETY: Ziel und Auslöser setzt `verbinden`.
    let haken = unsafe { NSButton::checkboxWithTitle_target_action(&ns("Einmal täglich nach Updates suchen"), None, None, mtm) };
    haken.setState(if l.von_selbst { NSControlStateValueOn } else { NSControlStateValueOff });
    let (t, da) = (tun.clone(), haken.clone());
    h.verbinden(&haken, move |_| t(Aktion::Updates(da.state() == NSControlStateValueOn)));
    teile.push(Retained::into_super(reihe(mtm, &[&haken, &luft(mtm)], 0.0)));
    let zu = knopf(mtm, h, "Schließen", tat(Aktion::UpdateFensterZu));
    zu.setKeyEquivalent(&ns("\u{1b}"));
    let mut unten: Vec<Retained<NSView>> = vec![luft(mtm), Retained::into_super(Retained::into_super(zu))];
    if let Some((name, a)) = s.knopf {
        let k = knopf(mtm, h, name, tat(a));
        // Die Eingabetaste gilt dem nächsten Schritt, aber nicht der bloßen Wiederholung der Suche.
        if !matches!(l.update, Update::Ruhe | Update::Aktuell | Update::Erneuert) {
            k.setKeyEquivalent(&ns("\r"));
        }
        unten.push(Retained::into_super(Retained::into_super(k)));
    }
    for k in &unten[1..] {
        k.setContentHuggingPriority_forOrientation(999.0, NSLayoutConstraintOrientation::Horizontal);
        k.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
    }
    teile.push(Retained::into_super(reihe(mtm, &unten.iter().map(|v| &**v).collect::<Vec<_>>(), 8.0)));
    let spalte = volle_spalte(mtm, &teile.iter().map(|v| &**v).collect::<Vec<_>>(), 14.0);
    let f = Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&spalte, RAND, RAND, RAND);
    breite(&f, BREITE);
    Retained::into_super(f)
}

pub struct Updatefenster {
    mtm: MainThreadMarker,
    pub fenster: Retained<NSWindow>,
    halter: RefCell<Halter>,
    zeigt: RefCell<Option<Lage>>,
}

impl Updatefenster {
    pub fn neu(mtm: MainThreadMarker) -> Self {
        // SAFETY: Das Fenster gehört uns und gibt sich beim Schließen nicht selbst frei.
        let fenster = unsafe {
            let r = NSRect::new(NSPoint::ZERO, NSSize::new(BREITE, 220.0));
            let f = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), r, NSWindowStyleMask::Titled | NSWindowStyleMask::Closable, NSBackingStoreType::Buffered, true);
            f.setReleasedWhenClosed(false);
            f
        };
        fenster.setTitle(&ns("Updates"));
        fenster.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::MoveToActiveSpace);
        fenster.center();
        Self { mtm, fenster, halter: RefCell::default(), zeigt: RefCell::default() }
    }

    pub fn offen(&self) -> bool {
        self.fenster.isVisible()
    }

    /// Baut nur neu, wenn sich etwas geändert hat. Die Oberkante bleibt, wo sie ist.
    pub fn zeigen(&self, l: &Lage, tun: &Tun) {
        if self.zeigt.borrow().as_ref() == Some(l) {
            return;
        }
        let h = Halter::default();
        let v = inhalt(self.mtm, &h, l, tun);
        v.layoutSubtreeIfNeeded();
        let g = NSSize::new(BREITE, v.fittingSize().height);
        let vorher = self.fenster.frame();
        self.fenster.setContentView(Some(&v));
        let mut r = self.fenster.frameRectForContentRect(NSRect::new(NSPoint::ZERO, g));
        r.origin = NSPoint::new(vorher.origin.x, vorher.origin.y + vorher.size.height - r.size.height);
        self.fenster.setFrame_display(r, true);
        self.halter.replace(h);
        self.zeigt.replace(Some(l.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_text_ohne_markdown() {
        assert_eq!(lesbar("## Neu\n- **Schneller** bei `langen` Diktaten\n  * genauer\n\nEnde \n"), "Neu\n• Schneller bei langen Diktaten\n  • genauer\n\nEnde");
    }
}
