//! Text in das Feld einer anderen App setzen: native Felder über die Bedienungshilfen, Webeditoren über Tasteneingaben,
//! die nur an diese App gehen. Ob etwas ankam, entscheidet das Zurücklesen; wo es kein lesbares Feld gibt, tippt (`tasten.rs`).
mod ziel;
pub(super) use ziel::befund;
pub use ziel::{Ziel, ziel};

use crate::live::{Stand, Umbruch, Zielfeld, nur_text, zeichen_davor};
use crate::markieren::{Tastatur, markieren};
use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_app_kit::NSWorkspace;
use objc2_application_services::{AXError, AXIsProcessTrustedWithOptions, AXUIElement, AXValue, AXValueType, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFHash, CFNumber, CFRange, CFRetained, CFString, CFType, ConcreteType};
use objc2_core_graphics::{CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventType};
use objc2_foundation::NSOperationQueue;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const LINKS: u16 = 123;
const RECHTS: u16 = 124;
/// So lange darf ein Webeditor beim Markieren stillstehen.
const STOCKEN: Duration = Duration::from_millis(600);
pub(super) const RUECKSCHRITT: u16 = 51;
pub(super) const ZEILENSCHALTER: u16 = 36;
/// Mehr Einheiten nimmt ein einzelnes Tastenereignis nicht zuverlässig mit.
const STUECK: usize = 20;

const ERWEITERT: &str = "AXEnhancedUserInterface";
const MANUELL: &str = "AXManualAccessibility";
/// Firefox fehlt hier: Aufgeweckt meldete es in der Schreibprobe die Webseite statt des Felds als Fokus, und nichts kam an.
const SCHLAEFER: [&str; 8] =
    ["com.google.Chrome", "org.chromium.Chromium", "com.microsoft.", "com.brave.Browser", "com.vivaldi.Vivaldi", "com.operasoftware.Opera", "company.thebrowser.", "com.openai.atlas"];
const ERWACHEN: Duration = Duration::from_millis(2500);
/// Welche App zuletzt geweckt wurde, und wann.
static GEWECKT: Mutex<Option<(i32, Instant)>> = Mutex::new(None);

/// Zählt jeden Tastendruck, der nicht Vellum gehört. Eigene Tasten gehen direkt an die App und kommen hier nicht vorbei.
static FREMD: AtomicU64 = AtomicU64::new(0);

pub(super) fn fremde_taste() {
    FREMD.fetch_add(1, Ordering::Relaxed);
}

pub(super) fn fremde_tasten() -> u64 {
    FREMD.load(Ordering::Relaxed)
}

/// Zählt jeden Mausklick außerhalb von Vellum. Er kann in einen anderen Tab, Bereich oder eine andere Zelle führen, ohne dass es sonst zu sehen ist.
static KLICKS: AtomicU64 = AtomicU64::new(0);

pub fn fremder_klick() {
    KLICKS.fetch_add(1, Ordering::Relaxed);
}

/// Merkt, ob seit dem Beginn jemand woanders hingeklickt hat.
pub(super) struct Maus {
    klicks: u64,
    unten: u32,
}

impl Maus {
    /// macOS zählt sofort, sagt aber nicht, wo der Klick war. Das meldet der Hauptfaden einen Augenblick später.
    const MELDUNG: u64 = 40;

    pub(super) fn jetzt() -> Self {
        Self { klicks: KLICKS.load(Ordering::Relaxed), unten: Self::unten() }
    }

    fn unten() -> u32 {
        [CGEventType::LeftMouseDown, CGEventType::RightMouseDown, CGEventType::OtherMouseDown]
            .into_iter()
            .fold(0, |n, art| n.wrapping_add(CGEventSource::counter_for_event_type(CGEventSourceStateID::HIDSystemState, art)))
    }

    pub(super) fn woanders(&mut self) -> bool {
        let unten = Self::unten();
        if std::mem::replace(&mut self.unten, unten) != unten {
            warten(Self::MELDUNG);
        }
        KLICKS.load(Ordering::Relaxed) != self.klicks
    }
}

fn warten(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Sind die Bedienungshilfen freigegeben? Mit `fragen` zeigt macOS bei Bedarf seinen Hinweis.
pub fn freigegeben(fragen: bool) -> bool {
    // SAFETY: Schlüssel und Wert haben die Typen, die die Schnittstelle verlangt.
    unsafe {
        let d = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(fragen)]);
        AXIsProcessTrustedWithOptions(Some(d.as_opaque()))
    }
}

/// So lange darf eine App höchstens auf eine Abfrage warten lassen, Vellum selbst auch.
const GEDULD: Duration = Duration::from_secs(1);

/// Jeder Zugriff auf ein Element läuft hierdurch. Gehört es Vellum selbst, ruft macOS AppKit nicht über den Hauptfaden auf, sondern gleich
/// auf dem Faden, der fragt, und bricht das Programm beim Schreiben ab. Solche Zugriffe gehen darum auf den Hauptfaden.
pub(super) fn zugreifen<R>(e: &AXUIElement, tat: impl FnOnce() -> R) -> Option<R> {
    let mut pid = 0;
    // SAFETY: `pid` ist ein gültiges Ziel.
    let bekannt = unsafe { e.pid(NonNull::from(&mut pid)) } == AXError::Success;
    if !bekannt || pid != std::process::id() as i32 || MainThreadMarker::new().is_some() {
        return Some(tat());
    }
    // SAFETY: `tat` benutzt nur Core-Foundation-Objekte, die jeder Faden halten darf, und der Block läuft auf dem Hauptfaden.
    unsafe { crate::faden::ausfuehren(GEDULD, |a| NSOperationQueue::mainQueue().addOperationWithBlock(&RcBlock::new(a)), tat) }
}

fn wert(e: &AXUIElement, name: &str) -> Option<CFRetained<CFType>> {
    let mut aus: *const CFType = std::ptr::null();
    // SAFETY: `aus` ist ein gültiges Ziel; bei Erfolg gehört uns der Verweis.
    unsafe {
        let r = zugreifen(e, || e.copy_attribute_value(&CFString::from_str(name), NonNull::from(&mut aus)))?;
        (r == AXError::Success).then(|| NonNull::new(aus.cast_mut()).map(|p| CFRetained::from_raw(p)))?
    }
}

pub(super) fn als<T: ConcreteType>(e: &AXUIElement, name: &str) -> Option<CFRetained<T>> {
    wert(e, name)?.downcast::<T>().ok()
}

fn text(e: &AXUIElement, name: &str) -> Option<String> {
    Some(als::<CFString>(e, name)?.to_string())
}

fn setzen(e: &AXUIElement, name: &str, w: &CFType) -> bool {
    // SAFETY: `w` hat den Typ, den das Attribut erwartet.
    zugreifen(e, || unsafe { e.set_attribute_value(&CFString::from_str(name), w) }) == Some(AXError::Success)
}

fn setzbar(e: &AXUIElement, name: &str) -> bool {
    let mut ja = 0;
    // SAFETY: `ja` ist ein gültiges Ziel.
    let r = zugreifen(e, || unsafe { e.is_attribute_settable(&CFString::from_str(name), NonNull::from(&mut ja)) });
    r == Some(AXError::Success) && ja != 0
}

fn bereich(ab: usize, laenge: usize) -> Option<CFRetained<AXValue>> {
    let mut r = CFRange { location: ab as isize, length: laenge as isize };
    // SAFETY: Zeiger und Typangabe passen zusammen.
    unsafe { AXValue::new(AXValueType::CFRange, NonNull::from(&mut r).cast()) }
}

fn auswahl(e: &AXUIElement) -> Option<(usize, usize)> {
    let v = als::<AXValue>(e, "AXSelectedTextRange")?;
    let mut r = CFRange { location: 0, length: 0 };
    // SAFETY: Zeiger und Typangabe passen zusammen.
    let gut = unsafe { v.value(AXValueType::CFRange, NonNull::from(&mut r).cast()) };
    (gut && r.location >= 0 && r.length >= 0).then_some((r.location as usize, r.length as usize))
}

/// Inhalt des Felds. Webeditoren melden als Wert mitunter einen Platzhalter; dann zählt die gemeldete Zeichenzahl.
fn inhalt(e: &AXUIElement) -> Option<Vec<u16>> {
    let anzahl = als::<CFNumber>(e, "AXNumberOfCharacters").and_then(|n| n.as_i64()).and_then(|n| usize::try_from(n).ok());
    if anzahl == Some(0) {
        return Some(Vec::new());
    }
    if let Some(n) = anzahl {
        let r = bereich(0, n)?;
        let mut aus: *const CFType = std::ptr::null();
        // SAFETY: wie in `wert`.
        let t = unsafe {
            let r = zugreifen(e, || e.copy_parameterized_attribute_value(&CFString::from_str("AXStringForRange"), &r, NonNull::from(&mut aus)));
            (r == Some(AXError::Success)).then(|| NonNull::new(aus.cast_mut()).map(|p| CFRetained::from_raw(p))).flatten()
        };
        if let Some(Ok(t)) = t.map(|t| t.downcast::<CFString>()) {
            let t: Vec<u16> = t.to_string().encode_utf16().collect();
            if t.len() == n {
                return Some(t);
            }
        }
    }
    Some(text(e, "AXValue")?.encode_utf16().collect())
}

fn im_web(e: &AXUIElement) -> bool {
    let mut da = als::<AXUIElement>(e, "AXParent");
    for _ in 0..64 {
        let Some(x) = da else { return false };
        if text(&x, "AXRole").as_deref() == Some("AXWebArea") {
            return true;
        }
        da = als::<AXUIElement>(&x, "AXParent").filter(|p| **p != *x);
    }
    false
}

pub(super) struct Vorn {
    pub pid: i32,
    pub name: String,
    pub kennung: String,
}

/// Nur für das Prüfprogramm: Vellum selbst gilt als die App vorn.
static SELBST: AtomicBool = AtomicBool::new(false);

pub(super) fn vorn() -> Option<Vorn> {
    if SELBST.load(Ordering::Relaxed) {
        return Some(Vorn { pid: std::process::id() as i32, name: "Vellum".into(), kennung: String::new() });
    }
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let name = app.localizedName().map(|n| n.to_string()).unwrap_or_default();
    let kennung = app.bundleIdentifier().map(|n| n.to_string()).unwrap_or_default();
    Some(Vorn { pid: app.processIdentifier(), name, kennung })
}

pub(super) fn taste(pid: i32, code: u16, zusatz: CGEventFlags) -> Result<(), String> {
    let quelle = CGEventSource::new(CGEventSourceStateID::Private);
    for ab in [true, false] {
        let e = CGEvent::new_keyboard_event(quelle.as_deref(), code, ab).ok_or("Tastenereignis nicht möglich")?;
        CGEvent::set_flags(Some(&e), zusatz);
        CGEvent::post_to_pid(pid, Some(&e));
    }
    Ok(())
}

fn tippen(pid: i32, stueck: &[u16]) -> Result<(), String> {
    let quelle = CGEventSource::new(CGEventSourceStateID::Private);
    for ab in [true, false] {
        let e = CGEvent::new_keyboard_event(quelle.as_deref(), 0, ab).ok_or("Tastenereignis nicht möglich")?;
        CGEvent::set_flags(Some(&e), CGEventFlags(0));
        // SAFETY: Zeiger und Länge gehören zu `stueck`.
        unsafe { CGEvent::keyboard_set_unicode_string(Some(&e), stueck.len() as _, stueck.as_ptr()) };
        CGEvent::post_to_pid(pid, Some(&e));
    }
    Ok(())
}

pub(super) fn tippen_in_stuecken(pid: i32, text: &str, weiter: impl Fn() -> bool) -> Result<(), String> {
    let einheiten: Vec<u16> = text.encode_utf16().collect();
    let mut ab = 0;
    while ab < einheiten.len() {
        if !weiter() {
            return Err("Fokus gewechselt".into());
        }
        let mut bis = (ab + STUECK).min(einheiten.len());
        // Ein Ersatzpaar (Emoji) nie trennen.
        if bis < einheiten.len() && (0xD800..0xDC00).contains(&einheiten[bis - 1]) {
            bis -= 1;
        }
        tippen(pid, &einheiten[ab..bis])?;
        ab = bis;
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
pub enum KeinFeld {
    OhneFreigabe,
    KeinTextfeld,
    Kennwort,
}

/// Das Textfeld, das beim Beginn des Diktats den Fokus hatte.
pub struct FremdesFeld {
    pid: i32,
    pub app: String,
    anwendung: CFRetained<AXUIElement>,
    feld: CFRetained<AXUIElement>,
    fenster: CFRetained<AXUIElement>,
    pub web: bool,
    /// Suchfelder und Formularzeilen: Dort schickt ein Umbruch ab oder geht verloren.
    einzeilig: bool,
    /// Nennt sich selbst Terminal, etwa in VS Code. Dort schickte auch Umschalt mit dem Zeilenschalter den Befehl ab.
    terminal: bool,
    /// Ein geschriebener Text war schon einmal zurückzulesen.
    antwortet: bool,
}

/// Chrome und Office legen ihre Felder erst offen, wenn sich ein Hilfsprogramm meldet. Bis zum ersten Feld dauert es dann einen Moment,
/// aber nur beim ersten Diktat nach dem Start der App. `true`, wenn sie gerade erst geweckt wurde.
fn aufwecken(v: &Vorn) -> bool {
    if !SCHLAEFER.iter().any(|s| v.kennung.starts_with(s)) {
        return false;
    }
    // SAFETY: wie in `suchen`.
    let a = unsafe { AXUIElement::new_application(v.pid) };
    als::<CFBoolean>(&a, ERWEITERT).is_some_and(|b| !b.as_bool()) && { wecken(&a, v.pid, ERWEITERT); true }
}

fn wecken(a: &AXUIElement, pid: i32, schalter: &str) -> bool {
    // Erst merken, dann wecken: So sieht `verschlafen` keine Lücke dazwischen.
    *GEWECKT.lock().unwrap_or_else(PoisonError::into_inner) = Some((pid, Instant::now()));
    setzen(a, schalter, CFBoolean::new(true))
}

/// Legt die App ihre Felder noch nicht offen, weil sie schläft oder gerade erst geweckt wurde?
pub(super) fn verschlafen(v: &Vorn, a: &AXUIElement) -> bool {
    let aus = |schalter| als::<CFBoolean>(a, schalter).is_some_and(|b| !b.as_bool());
    SCHLAEFER.iter().any(|s| v.kennung.starts_with(s)) && aus(ERWEITERT)
        || aus(MANUELL)
        || GEWECKT.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|(pid, seit)| pid == v.pid && seit.elapsed() < ERWACHEN)
}

impl FremdesFeld {
    pub fn im_fokus() -> Result<Self, KeinFeld> {
        if !freigegeben(false) {
            return Err(KeinFeld::OhneFreigabe);
        }
        // Der Baum der Bedienungshilfen wird bei Webinhalten gelegentlich gerade neu aufgebaut, daher ein zweiter Versuch.
        let r = Self::suchen();
        if !matches!(r, Err(KeinFeld::KeinTextfeld)) {
            return r;
        }
        let bis = Instant::now() + if vorn().is_some_and(|v| aufwecken(&v)) { ERWACHEN } else { Duration::from_millis(150) };
        loop {
            warten(50);
            match Self::suchen() {
                Err(KeinFeld::KeinTextfeld) if Instant::now() < bis => {}
                r => return r,
            }
        }
    }

    /// Für das Prüfprogramm: das Feld im Fokus dieses Programms, auch wenn eine andere App vorn ist. Dafür braucht es keine Freigabe.
    pub fn in_vellum() -> Result<Self, KeinFeld> {
        SELBST.store(true, Ordering::Relaxed);
        Self::suchen()
    }

    fn suchen() -> Result<Self, KeinFeld> {
        let Vorn { pid, name: app, .. } = vorn().ok_or(KeinFeld::KeinTextfeld)?;
        // SAFETY: Eine beendete App führt nur zu Fehlern bei den Abfragen.
        let anwendung = unsafe { AXUIElement::new_application(pid) };
        // Eine hängende App darf das Diktat nicht sechs Sekunden je Abfrage aufhalten.
        unsafe { anwendung.set_messaging_timeout(GEDULD.as_secs_f32()) };
        // Electron legt die Felder erst offen, wenn ein Hilfsprogramm darum bittet.
        let wahr = |b: Option<CFRetained<CFBoolean>>| b.is_some_and(|b| b.as_bool());
        let manuell = als::<CFBoolean>(&anwendung, MANUELL);
        if manuell.is_some() && !wahr(manuell) && wecken(&anwendung, pid, MANUELL) {
            warten(100);
        }
        let feld = als::<AXUIElement>(&anwendung, "AXFocusedUIElement").ok_or(KeinFeld::KeinTextfeld)?;
        if text(&feld, "AXSubrole").as_deref() == Some("AXSecureTextField") {
            return Err(KeinFeld::Kennwort);
        }
        let rolle = text(&feld, "AXRole").unwrap_or_default();
        let aus = als::<CFBoolean>(&feld, "AXEnabled").is_some_and(|b| !b.as_bool());
        let fenster = als::<AXUIElement>(&feld, "AXWindow");
        let (true, false, Some(fenster)) = (matches!(rolle.as_str(), "AXTextArea" | "AXTextField" | "AXComboBox"), aus, fenster) else {
            return Err(KeinFeld::KeinTextfeld);
        };
        let web = im_web(&feld);
        // Reine Anzeigen melden sich auch als Textfeld, nehmen aber nichts an.
        if !web && !setzbar(&feld, "AXSelectedText") {
            return Err(KeinFeld::KeinTextfeld);
        }
        let terminal = web && ["AXDescription", "AXTitle"].iter().any(|n| text(&feld, n).is_some_and(|t| t.to_lowercase().contains("terminal")));
        Ok(Self { pid, app, anwendung, feld, fenster, web, einzeilig: rolle != "AXTextArea", terminal, antwortet: false })
    }

    fn warten_bis(&mut self, ms: u64, gut: impl Fn(&Stand) -> bool) -> Result<(), String> {
        let bis = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < bis {
            if gut(&self.lesen().ok_or("Fokus gewechselt")?) {
                return Ok(());
            }
            warten(4);
        }
        Err("nicht bestätigt".into())
    }

    fn noch_da(&self) -> bool {
        vorn().is_some_and(|v| v.pid == self.pid)
            && als::<AXUIElement>(&self.anwendung, "AXFocusedUIElement").is_some_and(|f| f == self.feld)
            && als::<AXUIElement>(&self.feld, "AXWindow").is_some_and(|f| f == self.fenster)
    }
}

/// Markiert in einem Webfeld von `ende` aus nach vorn.
struct Rueckwaerts<'a> {
    feld: &'a FremdesFeld,
    ende: usize,
}

impl Rueckwaerts<'_> {
    fn mal(&self, mal: usize, code: u16, zusatz: CGEventFlags) -> bool {
        self.feld.noch_da() && (0..mal).all(|_| taste(self.feld.pid, code, zusatz).is_ok())
    }
}

impl Tastatur for Rueckwaerts<'_> {
    fn druecken(&mut self, mal: usize) -> bool {
        self.mal(mal, LINKS, CGEventFlags::MaskShift)
    }

    fn springen(&mut self, mal: usize) -> bool {
        self.mal(mal, LINKS, CGEventFlags::MaskShift | CGEventFlags::MaskAlternate)
    }

    fn zurueck(&mut self, mal: usize) -> bool {
        self.mal(mal, RECHTS, CGEventFlags::MaskShift)
    }

    fn markiert(&mut self) -> Option<usize> {
        // Antwortet der Editor gerade nicht, zählt das als Stillstand.
        let Some((ab, laenge)) = auswahl(&self.feld.feld) else { return self.feld.noch_da().then_some(0) };
        (ab + laenge == self.ende).then_some(laenge)
    }

    fn warten(&mut self) {
        warten(2);
    }
}

/// Kennung des Webfelds, in dem das vorige Diktat begann.
static VORIGES: AtomicUsize = AtomicUsize::new(0);

impl Zielfeld for FremdesFeld {
    /// Ein Terminal im Browser reicht alles weiter, sein Feld ist immer leer. Endete das vorige Diktat genau dort, zählt, was es tippte.
    fn davor(&mut self, stand: &Stand) -> Option<char> {
        let kennung = if self.web { CFHash(Some(&self.feld)) } else { 0 };
        let dasselbe = VORIGES.swap(kennung, Ordering::Relaxed) == kennung && self.web;
        if stand.text.is_empty() { super::tasten::zuletzt(self.pid).filter(|_| dasselbe) } else { zeichen_davor(stand) }
    }

    fn lesen(&mut self) -> Option<Stand> {
        if !self.noch_da() {
            return None;
        }
        let (ab, laenge) = auswahl(&self.feld)?;
        Some(Stand { text: inhalt(&self.feld)?, ab, laenge })
    }

    fn waehlen(&mut self, ab: usize, laenge: usize) -> bool {
        if self.web {
            // Webeditoren bestätigen eine gesetzte Auswahl, ohne sie zu übernehmen. Umschalt und Pfeil links wirken.
            // Ein Druck kann mehrere Einheiten überspringen (Emoji), deshalb wird nach jedem gelesen.
            let Some((da, 0)) = auswahl(&self.feld) else { return false };
            if da != ab + laenge {
                return false;
            }
            let Some(t) = inhalt(&self.feld).filter(|t| t.len() >= da) else { return false };
            let gut = markieren(&mut Rueckwaerts { feld: self, ende: da }, &t[ab..da], STOCKEN);
            // Bliebe etwas markiert, löschte die nächste Taste es. Pfeil rechts setzt die Schreibmarke wieder ans Ende.
            if !gut && self.noch_da() && auswahl(&self.feld).is_some_and(|(a, l)| l > 0 && a + l == da) {
                let _ = taste(self.pid, RECHTS, CGEventFlags(0));
                (0..100).any(|_| {
                    warten(2);
                    auswahl(&self.feld) == Some((da, 0))
                });
            }
            return gut;
        }
        let Some(r) = bereich(ab, laenge) else { return false };
        setzen(&self.feld, "AXSelectedTextRange", &r) && (0..20).any(|i| {
            if i > 0 {
                warten(2);
            }
            auswahl(&self.feld) == Some((ab, laenge))
        })
    }

    fn platzhalter_moeglich(&self) -> bool {
        self.web
    }

    /// In Webeditoren wandert der Cursor nur Taste für Taste.
    fn mitten(&self) -> bool {
        !self.web
    }

    /// Als Taste gesendet schickt ein Umbruch in manchem Webeditor die Nachricht ab.
    fn mehrzeilig(&self) -> bool {
        !self.web
    }

    fn umbruch(&self) -> Umbruch {
        match (self.einzeilig || self.terminal, self.web) {
            (true, _) => Umbruch::Nie,
            (_, true) => Umbruch::Taste,
            _ => Umbruch::Frei,
        }
    }

    fn umbrechen(&mut self, mal: usize, vorher: &Stand) -> Result<(), String> {
        for _ in 0..mal {
            if !self.noch_da() {
                return Err("Fokus gewechselt".into());
            }
            taste(self.pid, ZEILENSCHALTER, CGEventFlags::MaskShift)?;
        }
        // Mancher Editor meldet einen Umbruch am Ende gar nicht, darum nicht lange.
        self.warten_bis(200, |da| da != vorher)
    }

    fn umbruch_loeschen(&mut self, mal: usize, soll: &Stand) -> Result<(), String> {
        let vorher = self.lesen().ok_or("Fokus gewechselt")?.text.len();
        for _ in 0..mal {
            if !self.noch_da() {
                return Err("Fokus gewechselt".into());
            }
            taste(self.pid, RUECKSCHRITT, CGEventFlags(0))?;
        }
        // Ein frei gestalteter Editor behält einen Umbruch hinter der Schreibmarke zurück und meldet `soll` darum nie genau.
        self.warten_bis(1000, |da| da == soll || (da.ab, da.laenge) == (soll.ab, 0) && da.text.len() + mal <= vorher)
    }

    fn schreiben(&mut self, text: &str, soll: &Stand) -> Result<(), String> {
        if self.web {
            if text.is_empty() {
                taste(self.pid, RUECKSCHRITT, CGEventFlags(0))?;
            }
            for (i, zeile) in text.split('\n').enumerate() {
                // Mit Umschalt beginnt auch in Chats nur eine neue Zeile.
                if i > 0 && self.noch_da() {
                    taste(self.pid, ZEILENSCHALTER, CGEventFlags::MaskShift)?;
                }
                tippen_in_stuecken(self.pid, zeile, || self.noch_da())?;
            }
        } else {
            setzen(&self.feld, "AXSelectedText", &CFString::from_str(text));
        }
        // Chrome meldet Getipptes unter Last erst nach einer halben Sekunde. Hat das Feld schon einmal geantwortet, lohnt das Warten. Beim ersten
        // Text könnte es eines sein, das nie antwortet; dann geht es bald mit Tasten weiter.
        let bis = Instant::now() + Duration::from_millis(if self.web && self.antwortet { 2000 } else { 400 });
        loop {
            let da = self.lesen().ok_or("Fokus gewechselt")?;
            if da == *soll || self.web && (da == nur_text(text) || text.is_empty() && da.text == [10]) {
                self.antwortet = true;
                break;
            }
            if Instant::now() > bis {
                break;
            }
            warten(4);
        }
        Ok(())
    }
}
