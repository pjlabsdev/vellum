//! Word gibt seinen Text nicht über die Bedienungshilfen her. Über seine eigene Schnittstelle (Apple Events) lässt sich dagegen jede Stelle
//! des Dokuments lesen und ersetzen, ohne Tasten und ohne dass die Autokorrektur dazwischenkommt. macOS fragt dafür einmal um Erlaubnis.
use super::einfuegen::{als, vorn};
use crate::dokument::Dokument;
use objc2::rc::Retained;
use objc2_application_services::AXUIElement;
use objc2_core_foundation::CFRetained;
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventSendOptions, NSString};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

pub const WORD: &str = "com.microsoft.Word";
/// Eine Antwort dauert wenige Millisekunden. Steht in Word ein Dialog offen, kommt keine.
const GEDULD: f64 = 1.0;

type Angabe = Retained<NSAppleEventDescriptor>;

/// Vier Zeichen, wie sie `Word.sdef` für jede Eigenschaft und jeden Befehl nennt.
const fn code(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}

const OBJEKT: u32 = code(b"obj ");
const DIREKT: u32 = code(b"----");
const HAUPTTEXT: u32 = 0x0230_0001;

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn AEDeterminePermissionToAutomateTarget(ziel: *const c_void, klasse: u32, id: u32, fragen: u8) -> i32;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Erlaubnis {
    Ja,
    Offen,
    Nein,
}

/// Darf Vellum Word steuern? Mit `fragen` zeigt macOS seinen Hinweis und wartet auf die Antwort.
pub fn erlaubnis(fragen: bool) -> Erlaubnis {
    let ziel = NSAppleEventDescriptor::descriptorWithBundleIdentifier(&NSString::from_str(WORD));
    let alle = code(b"****");
    // SAFETY: Der Zeiger gehört zu `ziel` und wird nur während des Aufrufs gelesen.
    match unsafe { AEDeterminePermissionToAutomateTarget(ziel.aeDesc().cast(), alle, alle, fragen.into()) } {
        0 => Erlaubnis::Ja,
        -1744 => Erlaubnis::Offen,
        _ => Erlaubnis::Nein,
    }
}

static OFFEN: AtomicBool = AtomicBool::new(false);

/// Nach dem Diktat, damit der Hinweis nicht mitten hinein platzt. Bis zur Antwort kommt der Text in Word erst am Ende.
pub fn nachfragen() {
    if OFFEN.swap(false, Ordering::Relaxed) {
        std::thread::spawn(|| erlaubnis(true));
    }
}

/// `eigenschaft` von `von`, ohne `von` die des Programms.
fn eigenschaft(name: &[u8; 4], von: Option<&NSAppleEventDescriptor>) -> Result<Angabe, String> {
    objekt(code(b"prop"), code(b"prop"), &NSAppleEventDescriptor::descriptorWithTypeCode(code(name)), von)
}

fn objekt(klasse: u32, form: u32, welches: &NSAppleEventDescriptor, von: Option<&NSAppleEventDescriptor>) -> Result<Angabe, String> {
    let r = NSAppleEventDescriptor::recordDescriptor();
    r.setDescriptor_forKeyword(&NSAppleEventDescriptor::descriptorWithTypeCode(klasse), code(b"want"));
    r.setDescriptor_forKeyword(&NSAppleEventDescriptor::descriptorWithEnumCode(form), code(b"form"));
    r.setDescriptor_forKeyword(welches, code(b"seld"));
    r.setDescriptor_forKeyword(von.unwrap_or(&NSAppleEventDescriptor::nullDescriptor()), code(b"from"));
    r.coerceToDescriptorType(OBJEKT).ok_or_else(|| "Angabe nicht möglich".into())
}

fn zahl(n: usize) -> Angabe {
    NSAppleEventDescriptor::descriptorWithInt32(n as i32)
}

pub struct Word {
    pid: i32,
    ziel: Angabe,
    anwendung: CFRetained<AXUIElement>,
    fenster: Option<CFRetained<AXUIElement>>,
    dokument: Angabe,
    /// Nur für die Probe: Sie läuft auch, wenn Word nicht vorn ist.
    pub ueberall: bool,
}

impl Word {
    /// Das Dokument vorn. `None` ohne Erlaubnis und wenn der Cursor nicht im Haupttext steht, etwa in einer Fußnote.
    pub fn neu(pid: i32) -> Option<Self> {
        match erlaubnis(false) {
            Erlaubnis::Ja => {}
            Erlaubnis::Offen => {
                OFFEN.store(true, Ordering::Relaxed);
                return None;
            }
            Erlaubnis::Nein => return None,
        }
        // SAFETY: Eine beendete App führt nur zu Fehlern bei den Abfragen.
        let anwendung = unsafe { AXUIElement::new_application(pid) };
        unsafe { anwendung.set_messaging_timeout(1.0) };
        let fenster = als::<AXUIElement>(&anwendung, "AXFocusedWindow");
        let ziel = NSAppleEventDescriptor::descriptorWithProcessIdentifier(pid);
        let mut w = Self { pid, ziel, anwendung, fenster, dokument: NSAppleEventDescriptor::nullDescriptor(), ueberall: false };
        // Über den Namen, nicht als „aktives Dokument“: Das kann inzwischen ein anderes sein.
        let name = w.lesen(&*eigenschaft(b"pnam", Some(&*eigenschaft(b"1003", None).ok()?)).ok()?).ok()?;
        w.dokument = objekt(code(b"docu"), code(b"name"), &name, None).ok()?;
        let teil = w.lesen(&*eigenschaft(b"1545", Some(&*eigenschaft(b"sele", None).ok()?)).ok()?).ok()?;
        (teil.enumCodeValue() == HAUPTTEXT).then_some(w)
    }

    pub fn senden(&self, klasse: &[u8; 4], id: &[u8; 4], angaben: &[(u32, &NSAppleEventDescriptor)]) -> Result<Option<Angabe>, String> {
        let e = NSAppleEventDescriptor::appleEventWithEventClass_eventID_targetDescriptor_returnID_transactionID(code(klasse), code(id), Some(&self.ziel), -1, 0);
        for (name, wert) in angaben {
            e.setParamDescriptor_forKeyword(wert, *name);
        }
        let art = NSAppleEventSendOptions::WaitForReply | NSAppleEventSendOptions::NeverInteract;
        let a = e.sendEventWithOptions_timeout_error(art, GEDULD).map_err(|e| e.localizedDescription().to_string())?;
        match a.paramDescriptorForKeyword(code(b"errn")).map(|n| n.int32Value()) {
            Some(n) if n != 0 => Err(format!("Word meldet Fehler {n}")),
            _ => Ok(a.paramDescriptorForKeyword(DIREKT)),
        }
    }

    fn lesen(&self, was: &NSAppleEventDescriptor) -> Result<Angabe, String> {
        self.senden(b"core", b"getd", &[(DIREKT, was)])?.ok_or_else(|| "Word antwortet ohne Wert".into())
    }

    fn setzen(&self, was: &NSAppleEventDescriptor, wert: &NSAppleEventDescriptor) -> Result<(), String> {
        self.senden(b"core", b"setd", &[(DIREKT, was), (code(b"data"), wert)]).map(|_| ())
    }

    /// Der Inhalt zwischen zwei Stellen des Dokuments.
    fn inhalt(&self, ab: usize, bis: usize) -> Result<Angabe, String> {
        let bereich = self.senden(b"sWRD", b"1430", &[(DIREKT, &self.dokument), (code(b"5263"), &zahl(ab)), (code(b"5264"), &zahl(bis))])?;
        eigenschaft(b"1650", Some(&*bereich.ok_or("kein Bereich")?))
    }

    fn grenze(&self, name: &[u8; 4]) -> Result<Angabe, String> {
        eigenschaft(name, Some(&*eigenschaft(b"sele", None)?))
    }
}

impl Dokument for Word {
    fn vorn(&self) -> bool {
        self.ueberall || vorn().is_some_and(|v| v.pid == self.pid) && als::<AXUIElement>(&self.anwendung, "AXFocusedWindow") == self.fenster
    }

    fn auswahl(&self) -> Option<(usize, usize)> {
        let stelle = |name| usize::try_from(self.lesen(&*self.grenze(name).ok()?).ok()?.int32Value()).ok();
        Some((stelle(b"2903")?, stelle(b"2905")?))
    }

    fn text(&self, ab: usize, bis: usize) -> Option<String> {
        Some(self.lesen(&*self.inhalt(ab, bis).ok()?).ok()?.stringValue()?.to_string())
    }

    fn ersetzen(&self, ab: usize, bis: usize, text: &str) -> Result<(), String> {
        self.setzen(&*self.inhalt(ab, bis)?, &NSAppleEventDescriptor::descriptorWithString(&NSString::from_str(text)))
    }

    fn cursor(&self, ort: usize) -> Result<(), String> {
        self.setzen(&*self.grenze(b"2903")?, &zahl(ort))?;
        self.setzen(&*self.grenze(b"2905")?, &zahl(ort))
    }
}

/// `vellum-validate word`: schreibt in ein eigenes neues Dokument, misst jeden Schritt und schließt es ohne zu sichern.
/// Mit 0 fragt sie nur um Erlaubnis.
pub fn probe(pid: i32) -> Result<(), String> {
    use crate::live::Sitzung;
    use std::time::{Duration, Instant};
    println!("Erlaubnis: {:?}", erlaubnis(true));
    if pid == 0 {
        return Ok(());
    }
    let ziel = NSAppleEventDescriptor::descriptorWithProcessIdentifier(pid);
    let leer = NSAppleEventDescriptor::nullDescriptor();
    // SAFETY: wie in `neu`.
    let anwendung = unsafe { AXUIElement::new_application(pid) };
    let app = Word { pid, ziel, anwendung, fenster: None, dokument: leer, ueberall: true };
    let aktiv = || -> Result<String, String> {
        let n = app.lesen(&*eigenschaft(b"pnam", Some(&*eigenschaft(b"1003", None)?))?)?;
        Ok(n.stringValue().map(|n| n.to_string()).unwrap_or_default())
    };
    let vorher = aktiv().unwrap_or_default();
    app.senden(b"core", b"crel", &[(code(b"kocl"), &NSAppleEventDescriptor::descriptorWithTypeCode(code(b"docu")))])?;
    std::thread::sleep(Duration::from_millis(1500));
    let name = aktiv()?;
    let mut w = Word::neu(pid).ok_or("Dokument nicht zugänglich")?;
    w.ueberall = true;
    if name == vorher || w.text(0, 1).as_deref() != Some("\r") || w.text(0, 2).is_some_and(|t| t.len() > 1) {
        return Err("Das neue Dokument ist nicht vorn oder nicht leer".into());
    }
    let ergebnis = (|| {
        w.ersetzen(0, 0, "Fremd davor 👋 (c) \rFremd danach")?;
        w.cursor(19)?;
        println!("vorbereitet: {:?}, Cursor {:?}", w.text(0, 32), w.auswahl());
        let mut einzeln = Vec::new();
        for _ in 0..50 {
            let uhr = Instant::now();
            w.auswahl();
            let a = uhr.elapsed().as_secs_f64() * 1000.0;
            w.text(0, 19);
            einzeln.push((a, uhr.elapsed().as_secs_f64() * 1000.0 - a));
        }
        // VERSUCH
        let ber = |a: usize, b: usize| w.senden(b"sWRD", b"1430", &[(DIREKT, &w.dokument), (code(b"5263"), &zahl(a)), (code(b"5264"), &zahl(b))]);
        let r = ber(3, 7)?.ok_or("x")?;
        println!("Bereich: {r:?}");
        let ms = |name: &str, f: &dyn Fn()| { let mut z: Vec<f64> = (0..25).map(|_| { let u = Instant::now(); f(); u.elapsed().as_secs_f64() * 1000.0 }).collect(); z.sort_by(f64::total_cmp); println!("{name}: {:.1} ms (kürzeste {:.1})", z[12], z[0]); };
        ms("nur Bereich", &|| { let _ = ber(3, 7); });
        let i = w.inhalt(3, 7)?;
        ms("Inhalt lesen, Bereich schon da", &|| { let _ = w.lesen(&i); });
        ms("Name des Programms", &|| { let _ = eigenschaft(b"pnam", None).and_then(|n| w.lesen(&n)); });
        let g = |n| w.grenze(n).unwrap();
        ms("sieben gleichzeitig", &|| std::thread::scope(|s| {
            for _ in 0..7 { s.spawn(|| { let ziel = NSAppleEventDescriptor::descriptorWithProcessIdentifier(pid); let e = NSAppleEventDescriptor::appleEventWithEventClass_eventID_targetDescriptor_returnID_transactionID(code(b"core"), code(b"getd"), Some(&ziel), -1, 0);
                let sel = eigenschaft(b"2903", Some(&*eigenschaft(b"sele", None).unwrap())).unwrap();
                e.setParamDescriptor_forKeyword(&sel, DIREKT); e.sendEventWithOptions_timeout_error(NSAppleEventSendOptions::WaitForReply | NSAppleEventSendOptions::NeverInteract, 1.0).unwrap(); }); }
        }));
        let liste = NSAppleEventDescriptor::listDescriptor();
        liste.insertDescriptor_atIndex(&g(b"2903"), 1); liste.insertDescriptor_atIndex(&g(b"2905"), 2); liste.insertDescriptor_atIndex(&i, 3);
        println!("Liste: {:?}", w.lesen(&liste));
        println!("Eigenschaften: {:?}", eigenschaft(b"pALL", Some(&*eigenschaft(b"sele", None)?)).and_then(|p| w.lesen(&p)));
        for (a, b, t) in [(19, 19, "neu"), (19, 22, "längeres Wort"), (24, 28, "x"), (19, 29, ""), (0, 5, "Fremd")] {
            w.ersetzen(a, b, t)?;
            println!("ersetzt {a}..{b} durch {t:?}: Cursor {:?}", w.auswahl());
        }
        w.cursor(19)?;
        einzeln.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("Auswahl {:.1} ms, Text (nach Auswahl sortiert) {:.1} ms", einzeln[25].0, einzeln[25].1);
        let dokument = w.dokument.clone();
        let mut zweites = Word::neu(pid).ok_or("nicht zugänglich")?;
        (zweites.dokument, zweites.ueberall) = (dokument, true);
        let mut s = Sitzung::beginnen(crate::dokument::Abschnitt::neu(zweites).ok_or("etwas ist markiert")?).map_err(|e| format!("{e:?}"))?;
        for t in [
            "heute", "heute prüfen", "heute prüfen wir (c) die 👋", "Heute prüfen wir (c) die 👋 Größe...", "Heute prüfen wir (c) die Größe von zwölf Übungen -- und",
            "Heute prüfen wir (c) die Größe von zwei Übungen -- und \"mehr\".", "Heute prüfen wir (c) die Größe von zwei Übungen -- und \"mehr\".\nZweite Zeile\n\n1. Neuer Absatz",
            "Heute prüfen wir.",
        ] {
            let uhr = Instant::now();
            let r = s.setzen(t);
            println!("{:>6.1} ms {r:?} {:?} {:?}", uhr.elapsed().as_secs_f64() * 1000.0, w.auswahl(), t);
            r.map_err(|e| format!("{e:?}: {:?}", w.text(0, 60)))?;
            std::thread::sleep(Duration::from_millis(80));
        }
        println!("mitten im Text: {:?}", w.text(0, 49));
        s.zuruecknehmen().map_err(|e| format!("Zurücknehmen {e:?}"))?;
        let ende = w.text(0, 32);
        println!("zurückgenommen: {ende:?}");
        (ende.as_deref() == Some("Fremd davor 👋 (c) \rFremd danach")).then_some(()).ok_or_else(|| "Fremder Text hat sich geändert".to_string())
    })();
    if aktiv()? == name {
        app.senden(b"core", b"clos", &[(DIREKT, &w.dokument), (code(b"savo"), &NSAppleEventDescriptor::descriptorWithEnumCode(code(b"no  ")))])?;
    }
    ergebnis
}
