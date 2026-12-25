//! Findet heraus, wo auf dem Bildschirm das Textfeld und die Schreibmarke stehen, damit die Diktatanzeige daneben Platz nimmt.
//! Liest nur. Gefragt wird auf einem eigenen Faden, denn eine hängende App darf weder Anzeige noch Diktat aufhalten.
use super::einfuegen::{als, freigegeben, verschlafen, vorn, zugreifen};
use crate::platz::Kasten;
use objc2::rc::autoreleasepool;
use objc2_application_services::{AXError, AXUIElement, AXValue, AXValueType};
use objc2_core_foundation::{CFArray, CFRange, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize, Type};
use std::ptr::NonNull;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

/// So oft wird nachgesehen, ob das Feld gewachsen oder das Fenster gewandert ist.
const TAKT: Duration = Duration::from_millis(100);
/// Kleinere Felder sind unsichtbare Hilfsfelder, wie sie Google Docs und Terminals im Browser benutzen.
const KLEIN: (f64, f64) = (24.0, 10.0);

/// Feld (sichtbarer Teil) und Schreibmarke, gemessen wie bei den Bedienungshilfen: vom oberen Rand des Hauptbildschirms nach unten.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Fund {
    pub feld: Option<Kasten>,
    pub marke: Option<Kasten>,
    /// Das Fenster, solange die App erst aufwacht und ihr Feld noch nicht nennt.
    pub fenster: Option<Kasten>,
}

fn kasten(v: &AXValue) -> Option<Kasten> {
    let mut r = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
    // SAFETY: Zeiger und Typangabe passen zusammen.
    let gut = unsafe { v.value(AXValueType::CGRect, NonNull::from(&mut r).cast()) };
    let k = Kasten::neu(r.origin.x, r.origin.y, r.size.width, r.size.height);
    (gut && [k.x, k.y, k.b, k.h].iter().all(|w| w.is_finite())).then_some(k)
}

fn rahmen(e: &AXUIElement) -> Option<Kasten> {
    kasten(&*als::<AXValue>(e, "AXFrame")?)
}

fn rolle(e: &AXUIElement) -> String {
    als::<CFString>(e, "AXRole").map(|r| r.to_string()).unwrap_or_default()
}

/// Rahmen von `laenge` Zeichen ab `ab`.
fn zeichen(e: &AXUIElement, ab: isize, laenge: isize) -> Option<Kasten> {
    let mut r = CFRange { location: ab, length: laenge };
    let mut aus: *const CFType = std::ptr::null();
    // SAFETY: Zeiger und Typangabe passen zusammen; bei Erfolg gehört uns der Verweis in `aus`.
    let v = unsafe {
        let r = AXValue::new(AXValueType::CFRange, NonNull::from(&mut r).cast())?;
        let f = zugreifen(e, || e.copy_parameterized_attribute_value(&CFString::from_str("AXBoundsForRange"), &r, NonNull::from(&mut aus)))?;
        (f == AXError::Success).then(|| NonNull::new(aus.cast_mut()).map(|p| CFRetained::from_raw(p))).flatten()?
    };
    // Manche Apps melden für eine leere Auswahl einen leeren Rahmen.
    kasten(&*v.downcast::<AXValue>().ok()?).filter(|k| (4.0..200.0).contains(&k.h))
}

/// Schreibmarke im sichtbaren Teil des Felds. Je nach App stimmt nur einer der Wege; ein Rahmen außerhalb des Felds zählt nicht.
fn marke(e: &AXUIElement, feld: &Kasten) -> Option<Kasten> {
    let v = als::<AXValue>(e, "AXSelectedTextRange")?;
    let mut r = CFRange { location: 0, length: 0 };
    // SAFETY: Zeiger und Typangabe passen zusammen.
    if !unsafe { v.value(AXValueType::CFRange, NonNull::from(&mut r).cast()) } || r.location < 0 {
        return None;
    }
    let ende = r.location + r.length.max(0);
    // Leere Auswahl, sonst rechts am Zeichen davor, sonst links am Zeichen danach.
    let wege = [(ende, 0, 1.0), (ende - 1, 1, 1.0), (ende, 1, 0.0)];
    wege.iter().filter(|w| w.0 >= 0).find_map(|&(ab, laenge, kante)| {
        let k = zeichen(e, ab, laenge)?;
        let m = Kasten::neu(k.x + k.b * kante, k.y, 1.0, k.h);
        feld.groesser(4.0, 4.0).enthaelt(m.mitte()).then_some(m)
    })
}

/// Word gibt den Fokus nur als Rahmen um das Dokument an. Die Fläche, auf der die Seiten liegen, steckt darin.
fn dokument(e: &AXUIElement, tief: usize) -> Option<CFRetained<AXUIElement>> {
    let kinder = als::<CFArray>(e, "AXChildren")?;
    (0..kinder.count().min(8)).find_map(|i| {
        // SAFETY: `AXChildren` enthält nur solche Elemente, und die Liste hält sie am Leben.
        let k = unsafe { kinder.value_at_index(i).cast::<AXUIElement>().as_ref()? };
        match rolle(k).as_str() {
            "AXLayoutArea" => Some(k.retain()),
            "AXSplitGroup" | "AXGroup" | "AXScrollArea" if tief > 1 => dokument(k, tief - 1),
            _ => None,
        }
    })
}

/// Das Feld, das beim Beginn den Fokus hatte, und was davon nur einen Ausschnitt zeigt: Rollbereiche und das Fenster.
struct Feld {
    feld: CFRetained<AXUIElement>,
    ausschnitte: Vec<CFRetained<AXUIElement>>,
}

impl Feld {
    fn suchen() -> Option<Self> {
        let v = vorn()?;
        // Sich selbst zu fragen hieße, auf den eigenen Hauptfaden zu warten.
        if v.pid == std::process::id() as i32 || !freigegeben(false) {
            return None;
        }
        // SAFETY: Eine beendete App führt nur zu Fehlern bei den Abfragen.
        let app = unsafe { AXUIElement::new_application(v.pid) };
        // SAFETY: Das Element ist gültig, die Zeit positiv.
        unsafe { app.set_messaging_timeout(0.5) };
        let feld = als::<AXUIElement>(&app, "AXFocusedUIElement")?;
        let feld = match rolle(&feld).as_str() {
            "AXTextArea" | "AXTextField" | "AXComboBox" => feld,
            "AXSplitGroup" | "AXGroup" | "AXScrollArea" => dokument(&feld, 4)?,
            _ => return None,
        };
        // SAFETY: wie oben.
        unsafe { feld.set_messaging_timeout(0.5) };
        let mut ausschnitte: Vec<_> = als::<AXUIElement>(&feld, "AXWindow").into_iter().collect();
        let mut da = als::<AXUIElement>(&feld, "AXParent");
        for _ in 0..40 {
            let Some(e) = da else { break };
            match rolle(&e).as_str() {
                "AXWindow" | "AXApplication" => break,
                "AXScrollArea" => ausschnitte.push(e.clone()),
                _ => {}
            }
            da = als::<AXUIElement>(&e, "AXParent").filter(|p| *p != e);
        }
        Some(Feld { feld, ausschnitte })
    }

    /// `None`, wenn das Feld nicht mehr antwortet.
    fn messen(&self) -> Option<Fund> {
        let ganz = rahmen(&self.feld)?;
        if ganz.b < KLEIN.0 || ganz.h < KLEIN.1 {
            return Some(Fund { marke: marke(&self.feld, &ganz.groesser(40.0, 40.0)).or((ganz.h > 0.0).then_some(ganz)), ..Fund::default() });
        }
        let sichtbar = self.ausschnitte.iter().filter_map(|a| rahmen(a)).try_fold(ganz, |f, a| f.schnitt(&a));
        Some(Fund { feld: sichtbar, marke: sichtbar.and_then(|f| marke(&self.feld, &f)), fenster: None })
    }
}

/// Das Fenster der App vorn, wenn sie erst aufwacht.
fn aufwachend() -> Option<Fund> {
    let v = vorn().filter(|v| v.pid != std::process::id() as i32 && freigegeben(false))?;
    // SAFETY: wie in `suchen`.
    let app = unsafe { AXUIElement::new_application(v.pid) };
    // SAFETY: wie in `suchen`.
    unsafe { app.set_messaging_timeout(0.5) };
    let fenster = verschlafen(&v, &app).then(|| als::<AXUIElement>(&app, "AXFocusedWindow")).flatten()?;
    Some(Fund { fenster: rahmen(&fenster), ..Fund::default() })
}

#[derive(Default)]
struct Geteilt {
    /// Einmal wurde schon gefragt.
    gefragt: bool,
    fund: Option<Fund>,
    ende: bool,
}

/// Sieht nach, solange es lebt.
pub struct Beobachter(Arc<(Mutex<Geteilt>, Condvar)>);

impl Beobachter {
    pub fn starten() -> Self {
        let g: Arc<(Mutex<Geteilt>, Condvar)> = Arc::default();
        let fern = g.clone();
        std::thread::spawn(move || {
            let (daten, klingel) = &*fern;
            let (mut feld, mut gefunden) = (None, false);
            loop {
                let fund = autoreleasepool(|_| {
                    // Chrome und Word legen ihr Feld beim ersten Diktat erst nach einem Moment offen, darum weitersuchen.
                    feld = feld.take().or_else(Feld::suchen);
                    let fund = feld.as_ref().and_then(Feld::messen);
                    gefunden |= fund.is_some();
                    if gefunden { fund } else { aufwachend() }
                });
                let mut d = daten.lock().unwrap_or_else(PoisonError::into_inner);
                d.gefragt = true;
                if fund.is_some() {
                    d.fund = fund;
                }
                klingel.notify_all();
                let (d, _) = klingel.wait_timeout_while(d, TAKT, |d| !d.ende).unwrap_or_else(PoisonError::into_inner);
                if d.ende {
                    return;
                }
            }
        });
        Beobachter(g)
    }

    /// Der letzte Fund; auf den ersten wird höchstens `frist` gewartet.
    pub fn fund(&self, frist: Duration) -> Option<Fund> {
        let (daten, klingel) = &*self.0;
        let d = daten.lock().unwrap_or_else(PoisonError::into_inner);
        klingel.wait_timeout_while(d, frist, |d| !d.gefragt).unwrap_or_else(PoisonError::into_inner).0.fund
    }
}

impl Drop for Beobachter {
    fn drop(&mut self) {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner).ende = true;
        self.0.1.notify_all();
    }
}

/// Rohe Antworten der App, für die Platzprobe.
pub fn befund() -> String {
    let Some(v) = vorn() else { return "nichts vorn".into() };
    // SAFETY: wie in `suchen`.
    let app = unsafe { AXUIElement::new_application(v.pid) };
    let Some(f) = als::<AXUIElement>(&app, "AXFocusedUIElement") else { return "kein Fokus".into() };
    let mut b = format!("{} {:?}", rolle(&f), rahmen(&f));
    let mut da = als::<AXUIElement>(&f, "AXParent");
    for _ in 0..12 {
        let Some(e) = da else { break };
        b += &format!("\n  in {} {:?}", rolle(&e), rahmen(&e));
        da = als::<AXUIElement>(&e, "AXParent").filter(|p| *p != e);
    }
    b + &format!("\n  Zeichen 0+0 {:?}, 0+1 {:?}", zeichen(&f, 0, 0), zeichen(&f, 0, 1))
}
