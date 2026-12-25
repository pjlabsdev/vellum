//! Word gibt seinen Text nicht über die Bedienungshilfen her. Über seine eigene Schnittstelle (Apple Events) lässt sich dagegen jede Stelle
//! des Dokuments lesen und ersetzen, ohne Tasten und ohne dass die Autokorrektur dazwischenkommt. macOS fragt dafür einmal um Erlaubnis.
use super::einfuegen::{als, vorn};
use crate::dokument::{Abschnitt, Dokument};
use objc2::rc::Retained;
use objc2_application_services::AXUIElement;
use objc2_core_foundation::CFRetained;
use objc2_foundation::{NSData, NSAppleEventDescriptor, NSAppleEventSendOptions, NSString};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

pub const WORD: &str = "com.microsoft.Word";
/// Eine Antwort dauert rund 17 ms. Steht in Word ein Dialog offen, kommt keine.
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
        w.auswahl().is_some().then_some(w)
    }

    /// Ohne auf eine Antwort zu warten. Was daraus wurde, zeigt das Zurücklesen.
    fn abschicken(&self, was: &NSAppleEventDescriptor, wert: &NSAppleEventDescriptor) -> Result<(), String> {
        let e = NSAppleEventDescriptor::appleEventWithEventClass_eventID_targetDescriptor_returnID_transactionID(code(b"core"), code(b"setd"), Some(&self.ziel), -1, 0);
        e.setParamDescriptor_forKeyword(was, DIREKT);
        e.setParamDescriptor_forKeyword(wert, code(b"data"));
        let art = NSAppleEventSendOptions::NoReply | NSAppleEventSendOptions::NeverInteract;
        e.sendEventWithOptions_timeout_error(art, GEDULD).map(|_| ()).map_err(|e| e.localizedDescription().to_string())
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

    /// Der Inhalt zwischen zwei Stellen des Dokuments. So benennt Word den Bereich, den „create range“ liefert; selbst gebaut spart das
    /// eine Anfrage. Verstünde eine künftige Fassung die Angabe nicht, schlüge schon das Lesen fehl.
    fn inhalt(&self, ab: usize, bis: usize) -> Result<Angabe, String> {
        let stellen: Vec<u8> = [ab, bis].iter().flat_map(|n| (*n as i32).to_le_bytes()).collect();
        let nummer = NSAppleEventDescriptor::descriptorWithDescriptorType_data(code(b"iWrg"), Some(&NSData::with_bytes(&stellen))).ok_or("keine Stelle")?;
        eigenschaft(b"1650", Some(&*objekt(code(b"w122"), code(b"ID  "), &nummer, Some(&self.dokument))?))
    }

    /// Alles über die Auswahl in einer Anfrage.
    fn cursor(&self) -> Result<Angabe, String> {
        self.lesen(&*eigenschaft(b"pALL", Some(&*eigenschaft(b"sele", None)?))?)
    }
}

impl Dokument for Word {
    fn vorn(&self) -> bool {
        self.ueberall || vorn().is_some_and(|v| v.pid == self.pid) && als::<AXUIElement>(&self.anwendung, "AXFocusedWindow") == self.fenster
    }

    fn auswahl(&self) -> Option<(usize, usize)> {
        let alles = self.cursor().ok()?;
        if alles.descriptorForKeyword(code(b"1545"))?.enumCodeValue() != HAUPTTEXT {
            return None;
        }
        let stelle = |name| usize::try_from(alles.descriptorForKeyword(code(name))?.int32Value()).ok();
        Some((stelle(b"2903")?, stelle(b"2905")?))
    }

    fn text(&self, ab: usize, bis: usize) -> Option<String> {
        Some(self.lesen(&*self.inhalt(ab, bis).ok()?).ok()?.stringValue()?.to_string())
    }

    fn ersetzen(&self, ab: usize, bis: usize, text: &str, cursor: usize) -> Result<(), String> {
        self.abschicken(&*self.inhalt(ab, bis)?, &NSAppleEventDescriptor::descriptorWithString(&NSString::from_str(text)))?;
        // Word lässt den Cursor vor dem Neuen stehen. Mit dem Anfang der Auswahl rückt auch ihr Ende dorthin.
        self.abschicken(&*eigenschaft(b"2903", Some(&*eigenschaft(b"sele", None)?))?, &zahl(cursor))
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
        w.ersetzen(0, 0, "Fremd davor 👋 (c) \rFremd danach", 19)?;
        println!("vorbereitet: {:?}, Cursor {:?}", w.text(0, 32), w.auswahl());
        let mut einzeln = Vec::new();
        for _ in 0..50 {
            let uhr = Instant::now();
            w.auswahl();
            let a = uhr.elapsed().as_secs_f64() * 1000.0;
            w.text(0, 19);
            einzeln.push((a, uhr.elapsed().as_secs_f64() * 1000.0 - a));
        }
        einzeln.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("Auswahl {:.1} ms, Text (nach Auswahl sortiert) {:.1} ms", einzeln[25].0, einzeln[25].1);
        let neue_sitzung = || {
            let mut z = Word::neu(pid).ok_or("nicht zugänglich")?;
            (z.dokument, z.ueberall) = (w.dokument.clone(), true);
            Sitzung::beginnen(Abschnitt::neu(z).ok_or("etwas ist markiert")?).map_err(|e| format!("{e:?}"))
        };
        let unveraendert = || {
            let da = w.text(0, 32);
            (da.as_deref() == Some("Fremd davor 👋 (c) \rFremd danach")).then_some(()).ok_or_else(|| format!("Fremder Text hat sich geändert: {da:?}"))
        };
        for verfolgen in [false, true] {
            println!("Änderungen nachverfolgen: {verfolgen}");
            w.abschicken(&*eigenschaft(b"1410", Some(&w.dokument))?, &NSAppleEventDescriptor::descriptorWithBoolean(verfolgen.into()))?;
            let mut s = neue_sitzung()?;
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
            unveraendert()?;
        }
        // Mitten im Diktat tippt jemand davor: Ab da darf nichts mehr geschehen.
        let mut s = neue_sitzung()?;
        s.setzen("eins zwei").map_err(|e| format!("{e:?}"))?;
        w.ersetzen(0, 0, "x", 29)?;
        println!("fremde Änderung: {:?}, {:?}", s.setzen("eins"), s.zuruecknehmen());
        let da = w.text(0, 42);
        (da.as_deref() == Some("xFremd davor 👋 (c) eins zwei\rFremd danach")).then_some(()).ok_or_else(|| format!("Nach fremder Änderung: {da:?}"))
    })();
    if aktiv()? == name {
        app.senden(b"core", b"clos", &[(DIREKT, &w.dokument), (code(b"savo"), &NSAppleEventDescriptor::descriptorWithEnumCode(code(b"no  ")))])?;
    }
    ergebnis
}
