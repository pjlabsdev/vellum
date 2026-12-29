//! Hält alles zusammen: Menüleiste, Fenster, Diktat und Einstellungen. Läuft nur auf dem Hauptfaden.
use super::bausteine::{Halter, bild, ns};
use super::hud::{Bild, Hud};
use super::fenster::Fenster;
use super::{Aktion, Geloescht, Modell, Seite, Stand, Tun, popover};
use crate::einstellungen::{Einstellungen, Kombination, ZUSATZ};
use crate::korrektur;
use crate::leistung::{self, Messer};
use crate::schnell::Schnellmodell;
use crate::kuerzel::{Kuerzel, Signal, anzeige};
use crate::mac::aufnahme::{self, Freigabe};
use crate::mac::diktat::{Diktat, Ordner, Zustand};
use crate::mac::{einfuegen, genau, holen, taste, tausch};
use crate::update::Update;
use crate::verlauf::{Eintrag, Verlauf, jetzt};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_graphics::CGEvent;
use objc2_foundation::*;
use objc2_quartz_core::{CAMediaTiming, CATransition};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod aktionen;
mod menue;
mod start;
mod update;
mod woerterbuch;

pub use start::starten;
pub(super) use update::FREIGABEN;

pub const KENNUNG: &str = "de.pjlabs.vellum2";

thread_local! {
    static HAUPT: Cell<Option<&'static Haupt>> = const { Cell::new(None) };
}

/// Führt etwas auf dem Hauptfaden aus, von überall aufrufbar.
fn haupt(tat: impl Fn(&'static Haupt) + Send + 'static) {
    let block = RcBlock::new(move || {
        if let Some(h) = HAUPT.get() {
            tat(h);
        }
    });
    // SAFETY: `tat` ist `Send`; der Block läuft genau einmal auf dem Hauptfaden.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

/// Version aus dem Quelltext und Baunummer aus dem Bündel (Tag und Uhrzeit des Baus, von `scripts/buendel.sh`).
pub fn fassung() -> String {
    let bau = NSBundle::mainBundle().objectForInfoDictionaryKey(&ns("CFBundleVersion")).and_then(|b| b.downcast::<NSString>().ok());
    bau.map_or_else(|| env!("CARGO_PKG_VERSION").into(), |b| format!("{} ({b})", env!("CARGO_PKG_VERSION")))
}

pub fn ordner() -> PathBuf {
    let heim = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    heim.join("Library/Application Support/Vellum 2")
}

fn modellordner() -> PathBuf {
    std::env::var_os("VELLUM_MODELL").map_or_else(|| ordner().join("Modelle/parakeet-ultra"), PathBuf::from)
}

fn tinyordner() -> PathBuf {
    std::env::var_os("VELLUM_TINYASR").map_or_else(|| ordner().join("Modelle/tinyasr"), PathBuf::from)
}

fn schnellordner() -> Ordner {
    Ordner { parakeet: modellordner(), tinyasr: tinyordner() }
}

fn genauordner() -> PathBuf {
    std::env::var_os("VELLUM_GENAU").map_or_else(|| ordner().join("Modelle/cohere-2"), PathBuf::from)
}

/// Der zuletzt entschlüsselte Verlauf mit Änderungszeit der Datei und Aufbewahrung. Nur vorhanden, solange die Seite „Verlauf“ offen ist.
struct Gelesen {
    stand: (Option<std::time::SystemTime>, u32),
    eintraege: Result<Vec<Eintrag>, String>,
}

pub struct Haupt {
    mtm: MainThreadMarker,
    status: Retained<NSStatusItem>,
    pop: Retained<NSPopover>,
    pop_halter: RefCell<Halter>,
    pop_inhalt: Retained<NSViewController>,
    /// Das Hauptfenster; es entsteht beim ersten Öffnen.
    fenster: OnceCell<Fenster>,
    fenster_offen: Cell<bool>,
    seite: Cell<Seite>,
    suche: RefCell<String>,
    gelesen: RefCell<Option<Gelesen>>,
    menue_halter: Halter,
    hud: Hud,
    /// Symbol und Zustand, wie sie in der Menüleiste stehen.
    zeichen: Cell<Option<(&'static str, &'static str)>>,
    /// Freigabe fürs Mikrofon und Start bei der Anmeldung, wie sie beim Beginn der Aufnahme waren. Beides zu erfragen, dauert lange.
    erfragt: Cell<Option<(Freigabe, bool)>>,
    diktat: Diktat,
    kuerzel: Arc<Mutex<Kuerzel>>,
    e: RefCell<Einstellungen>,
    aktiv: Cell<bool>,
    horcht: Cell<bool>,
    laedt_modell: Cell<Option<f64>>,
    laedt_tinyasr: Cell<Option<f64>>,
    /// Sobald dieses Modell geladen ist, schreibt es mit.
    umstellen: Cell<Option<Schnellmodell>>,
    laedt_genau: Cell<Option<f64>>,
    meldung: RefCell<Option<String>>,
    update: RefCell<Update>,
    /// Das gefundene Release und, sobald sie geprüft daneben liegt, die neue App.
    fund: RefCell<Option<crate::update::Fassung>>,
    bereit: RefCell<Option<tausch::Bereit>>,
    /// Wann GitHub zuletzt geantwortet hat.
    nachgesehen: Cell<f64>,
    updatefenster: OnceCell<super::updatefenster::Updatefenster>,
    /// Text zum gefundenen Release.
    notizen: RefCell<String>,
    geloescht: RefCell<Option<Geloescht>>,
    horcher: RefCell<Option<Retained<AnyObject>>>,
    klicks: RefCell<Option<Retained<AnyObject>>>,
    takt: RefCell<Option<Retained<NSTimer>>>,
    /// Misst jede Sekunde, solange die Seite „Leistung“ offen ist.
    messer: RefCell<Messer>,
    messtakt: RefCell<Option<Retained<NSTimer>>>,
    hud_bis: Cell<Option<Instant>>,
    vorher: Cell<Zustand>,
    versuche: Cell<u64>,
}

impl Haupt {
    fn sperren(&self) -> std::sync::MutexGuard<'_, Kuerzel> {
        self.kuerzel.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn laedt(&self, m: Schnellmodell) -> &Cell<Option<f64>> {
        match m {
            Schnellmodell::Parakeet => &self.laedt_modell,
            Schnellmodell::TinyAsr => &self.laedt_tinyasr,
        }
    }

    fn stand(&self) -> Stand {
        let e = self.e.borrow().clone();
        let seite = self.seite.get();
        let lage = self.diktat.lage();
        // Während einer Aufnahme ändert sich beides nicht.
        let (mikrofon, anmeldung) = self.erfragt.get().filter(|_| lage.zustand == Zustand::Aufnahme).unwrap_or_else(|| {
            // SAFETY: reine Abfrage.
            (aufnahme::freigabe(), unsafe { SMAppService::mainAppService().status() } == SMAppServiceStatus::Enabled)
        });
        self.erfragt.set(Some((mikrofon, anmeldung)));
        Stand {
            seite,
            fassung: fassung(),
            suche: self.suche.borrow().clone(),
            eintraege: self.eintraege(),
            lage,
            aktiv: self.aktiv.get(),
            kombination: anzeige(e.kombination, &aktionen::tastenname(e.kombination.taste)),
            nimmt_kombination_auf: self.horcher.borrow().is_some(),
            mikrofon,
            bedienungshilfen: einfuegen::freigegeben(false),
            anmeldung,
            schnelle_da: Schnellmodell::ALLE.map(|m| schnellordner().da(m)),
            laedt_schnelle: [self.laedt_modell.get(), self.laedt_tinyasr.get()],
            genaues_modell: genau::da(&genauordner()),
            laedt_genaues_modell: self.laedt_genau.get(),
            proben: self.messer.borrow().proben.clone(),
            modelle: [&leistung::SCHNELL, &leistung::GENAU].map(leistung::Modellstand::lage),
            update: self.update.borrow().clone(),
            nachgesehen: self.nachgesehen.get(),
            geloescht: self.geloescht.borrow().clone(),
            meldung: self.meldung.borrow().clone(),
            e,
        }
    }

    /// Entschlüsselt den Verlauf nur, wenn er zu sehen ist und sich seit dem letzten Mal geändert hat.
    fn eintraege(&self) -> Result<Vec<Eintrag>, String> {
        if !self.fenster_offen.get() || self.seite.get() != Seite::Verlauf {
            self.gelesen.take();
            return Ok(Vec::new());
        }
        let v = self.speicher();
        let stand = (v.geaendert(), v.tage);
        let mut da = self.gelesen.borrow_mut();
        if da.as_ref().is_none_or(|g| g.stand != stand) {
            let eintraege = v.laden(jetzt());
            // Fielen beim Laden alte Einträge heraus, ist die Datei jetzt neuer.
            *da = Some(Gelesen { stand: (v.geaendert(), v.tage), eintraege });
        }
        da.as_ref().map_or_else(|| Ok(Vec::new()), |g| g.eintraege.clone())
    }

    fn tun(&'static self) -> Tun {
        Rc::new(move |a| self.aktion(a))
    }

    // ---------------------------------------------------------------- Anzeige

    fn neu_zeichnen(&'static self) {
        let schnelles = self.e.borrow().schnelles();
        let (zustand, aktiv, holt) = (self.diktat.lage().zustand, self.aktiv.get(), self.laedt(schnelles).get().is_some());
        let zeichen = (popover::statussymbol(zustand, aktiv), popover::titel(zustand, aktiv, holt));
        if self.zeichen.replace(Some(zeichen)) != Some(zeichen) && let Some(k) = self.status.button(self.mtm) {
            let b = bild(zeichen.0, 15.0);
            b.setTemplate(true);
            k.setImage(Some(&b));
            let t = format!("Vellum {}: {}", fassung(), zeichen.1);
            k.setToolTip(Some(&ns(&t)));
            k.setAccessibilityLabel(Some(&ns(&t)));
        }
        if !self.pop.isShown() && !self.e.borrow().verlauf {
            // Das geschlossene Fenster hielte sonst den Text, den es zuletzt zeigte.
            self.pop_inhalt.setView(&NSView::new(self.mtm));
            self.pop_halter.take();
        }
        self.updatefenster_nachziehen();
        // Den ganzen Stand zu erfragen, kostet 6 ms. Beim Mitschreiben geschieht das zwölfmal je Sekunde, und die Anzeige ruckelte.
        let fenster = self.fenster.get().filter(|_| self.fenster_offen.get());
        if !self.pop.isShown() && fenster.is_none() {
            self.gelesen.take();
            return;
        }
        let s = self.stand();
        if self.pop.isShown() {
            self.popover_bauen(&s);
        }
        if let Some(f) = fenster {
            f.zeigen(&s, &self.tun());
        }
    }

    // ---------------------------------------------------------------- Hauptfenster

    fn fenster_zeigen(&'static self, seite: Seite) {
        self.popover_schliessen();
        if self.seite.replace(seite) != seite {
            self.meldung.take();
            self.geloescht.take();
            // Die Zeile dafür ist weg, und der Horcher verschluckte sonst jede Taste, auch in der Suche.
            self.kombination_abbrechen();
        }
        let f = self.fenster.get_or_init(|| Fenster::neu(self.mtm, &self.tun(), || haupt(|h| h.fenster_zu())));
        self.fenster_offen.set(true);
        let app = NSApplication::sharedApplication(self.mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        self.messen();
        self.neu_zeichnen();
        if f.fenster.isMiniaturized() {
            f.fenster.deminiaturize(None);
        }
        f.fenster.makeKeyAndOrderFront(None);
        app.activate();
    }

    /// Ein Diktat war gewünscht, aber das schnelle Modell ist nicht da. Die Übersicht sagt es und bietet das Laden an.
    fn modell_fehlt(&'static self) {
        self.sperren().laeuft(false);
        self.fenster_zeigen(Seite::Uebersicht);
    }

    /// Beim Laden ist Vellum in einer Sekunde so weit, nach einer neuen Fassung dauert es länger.
    fn modell_laedt(&'static self) {
        self.sperren().laeuft(false);
        self.hud_zeigen(Bild::Hinweis);
    }

    fn fenster_zu(&'static self) {
        // Wieder geöffnet, bevor das Schließen verarbeitet war.
        if self.fenster.get().is_none_or(|f| f.fenster.isVisible()) {
            return;
        }
        self.fenster_offen.set(false);
        self.messen();
        if let Some(f) = self.fenster.get() {
            f.leeren();
        }
        self.suche.take();
        self.gelesen.take();
        self.geloescht.take();
        self.kombination_abbrechen();
        self.dock_richten();
    }

    /// Das Symbol im Dock bleibt, oder es geht mit dem Hauptfenster.
    fn dock_richten(&self) {
        let da = self.e.borrow().dock || self.fenster_offen.get();
        let art = if da { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
        NSApplication::sharedApplication(self.mtm).setActivationPolicy(art);
    }

    fn popover_bauen(&'static self, s: &Stand) {
        let h = Halter::default();
        let v = popover::bauen(self.mtm, &h, s, &self.tun());
        v.layoutSubtreeIfNeeded();
        let g = v.fittingSize();
        if self.pop.isShown() {
            ueberblenden(&self.pop_inhalt.view());
        }
        self.pop.setAppearance(popover::ohne_glas(&v).as_deref());
        self.pop_inhalt.setView(&v);
        self.pop_inhalt.setPreferredContentSize(g);
        self.pop.setContentSize(g);
        self.pop_halter.replace(h);
    }

    fn speicher(&self) -> Verlauf {
        Verlauf::neu(&ordner(), self.e.borrow().aufbewahrung)
    }

    /// Klick auf das Symbol: links das Fenster, rechts das kurze Menü.
    fn geklickt(&'static self) {
        let rechts = NSApplication::sharedApplication(self.mtm).currentEvent().is_some_and(|e| e.r#type() == NSEventType::RightMouseUp);
        if rechts {
            self.menue_zeigen();
        } else if self.pop.isShown() {
            self.popover_schliessen();
        } else {
            self.popover_zeigen();
        }
    }

    fn popover_zeigen(&'static self) {
        let Some(k) = self.status.button(self.mtm) else { return };
        // Schließt sich das Fenster von selbst, horcht der alte Klickwächter noch.
        self.popover_schliessen();
        self.meldung.take();
        self.popover_bauen(&self.stand());
        NSApplication::sharedApplication(self.mtm).activate();
        self.pop.showRelativeToRect_ofView_preferredEdge(k.bounds(), &k, NSRectEdge::MinY);
        if let Some(w) = self.pop_inhalt.view().window() {
            w.makeKeyWindow();
        }
        let block = RcBlock::new(move |_: NonNull<NSEvent>| self.popover_schliessen());
        *self.klicks.borrow_mut() = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown, &block);
    }

    fn popover_schliessen(&self) {
        self.pop.close();
        if let Some(m) = self.klicks.take() {
            // SAFETY: `m` stammt von `addGlobalMonitor…` und wird genau einmal entfernt.
            unsafe { NSEvent::removeMonitor(&m) };
        }
    }

    // ---------------------------------------------------------------- Ablauf

    /// Das Diktat meldet eine neue Lage.
    fn lage_neu(&'static self) {
        let l = self.diktat.lage();
        let vorher = self.vorher.replace(l.zustand);
        if self.versuche.replace(l.versuche) != l.versuche && l.zustand == Zustand::Bereit {
            self.sperren().laeuft(false);
            // Gescheitert, bevor die Aufnahme zu sehen war: Der Hinweis stünde sonst nur im Menü.
            if vorher == Zustand::Bereit && l.hinweis.is_some() && self.e.borrow().anzeige {
                self.hud_zeigen(Bild::Hinweis);
            }
        }
        if l.zustand != vorher {
            self.erfragt.take();
            if l.zustand == Zustand::Aufnahme {
                self.sperren().laeuft(true);
            }
            if self.e.borrow().anzeige {
                let b = match (vorher, l.zustand) {
                    (_, Zustand::Aufnahme) => Some(Bild::Hoert),
                    (_, Zustand::Erkennt) => Some(Bild::Erkennt),
                    (Zustand::Aufnahme | Zustand::Erkennt, _) => Some(if l.hinweis.is_some() { Bild::Hinweis } else { Bild::Fertig }),
                    _ => None,
                };
                if let Some(b) = b {
                    self.hud_zeigen(b);
                }
            }
        }
        self.neu_zeichnen();
    }

    /// 60 Bilder je Sekunde, aber nur solange die Anzeige zu sehen ist.
    fn takten(&'static self) {
        if self.takt.borrow().is_some() {
            return;
        }
        let block = RcBlock::new(move |t: NonNull<NSTimer>| {
            if self.hud_bis.get().is_some_and(|b| Instant::now() >= b) {
                self.hud_bis.set(None);
                self.hud.verbergen();
            }
            if !self.hud.takt(self.diktat.ton().as_ref()) {
                self.takt.take();
                // SAFETY: AppKit übergibt den laufenden Zeitgeber.
                unsafe { t.as_ref() }.invalidate();
            }
        });
        // SAFETY: Zeitgeber und Block laufen auf dem Hauptfaden.
        let t = unsafe { NSTimer::timerWithTimeInterval_repeats_block(1.0 / 60.0, true, &block) };
        // In allen Betriebsarten: Sonst stünde die Anzeige still, solange ein Regler gezogen wird oder ein Menü offen ist.
        // SAFETY: Konstante von Foundation.
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes) };
        *self.takt.borrow_mut() = Some(t);
    }

    /// Startet oder beendet das Messen, je nachdem, ob die Seite „Leistung“ offen ist. Sonst soll es nichts kosten.
    fn messen(&'static self) {
        let soll = self.fenster_offen.get() && self.seite.get() == Seite::Leistung;
        if soll == self.messtakt.borrow().is_some() {
            return;
        }
        if let Some(t) = self.messtakt.take() {
            t.invalidate();
            self.messer.take();
            return;
        }
        self.messer.borrow_mut().messen();
        let block = RcBlock::new(move |_: NonNull<NSTimer>| {
            self.messer.borrow_mut().messen();
            self.neu_zeichnen();
        });
        // SAFETY: Zeitgeber und Block laufen auf dem Hauptfaden.
        let t = unsafe { NSTimer::timerWithTimeInterval_repeats_block(1.0, true, &block) };
        // SAFETY: Konstante von Foundation.
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes) };
        *self.messtakt.borrow_mut() = Some(t);
    }

    /// Setzt den Abgriff der Tasten, sobald die Bedienungshilfen freigegeben sind.
    fn horchen(&'static self) {
        if !self.horcht.get() && einfuegen::freigegeben(false) {
            // Das Signal geht sofort an das Diktat, der Hauptfaden zieht nur die Anzeige nach.
            let d = self.diktat.clone();
            let ok = taste::horchen(self.kuerzel.clone(), move |s| match s {
                Signal::Start if d.ohne_modell() => haupt(|h| h.modell_fehlt()),
                Signal::Start if d.laedt() => haupt(|h| h.modell_laedt()),
                Signal::Start => d.start(),
                Signal::Stopp => d.stopp(),
                Signal::Abbruch => d.abbruch(),
            });
            self.horcht.set(ok.is_ok());
            self.neu_zeichnen();
        }
        if !self.horcht.get() {
            spaeter(2.0, move || self.horchen());
        }
    }
}

/// Der nächste Wechsel in dieser Ansicht blendet weich über, statt umzuspringen.
fn ueberblenden(v: &NSView) {
    let ruhig = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
    // SAFETY: Die Hülle des Fensters lebt, solange es gezeigt wird.
    let Some(huelle) = (unsafe { v.superview() }).filter(|_| !ruhig) else { return };
    huelle.setWantsLayer(true);
    if let Some(l) = huelle.layer() {
        let t = CATransition::animation();
        t.setDuration(0.18);
        l.addAnimation_forKey(&t, Some(&ns("wechsel")));
    }
}

fn spaeter(sekunden: f64, tat: impl Fn() + 'static) {
    let block = RcBlock::new(move |_: NonNull<NSTimer>| tat());
    // SAFETY: Der Zeitgeber läuft auf dem Hauptfaden, von dem aus er gestellt wird.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(sekunden, false, &block) };
}
