//! Aufbau beim Programmstart.
use super::*;

define_class!(
    // SAFETY: NSObject stellt keine Bedingungen an Unterklassen.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VellumVertreter"]
    struct Vertreter;

    unsafe impl NSObjectProtocol for Vertreter {}

    unsafe impl NSApplicationDelegate for Vertreter {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn gestartet(&self, _: &NSNotification) {
            aufbauen(self.mtm());
        }

        #[unsafe(method_id(applicationDockMenu:))]
        fn dockmenue(&self, _: &NSApplication) -> Option<Retained<NSMenu>> {
            HAUPT.get().map(|h| h.kurzmenue(true))
        }

        /// Klick auf das Symbol im Dock oder erneutes Öffnen.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn wieder(&self, _: &NSApplication, _: bool) -> bool {
            if let Some(h) = HAUPT.get() {
                h.fenster_zeigen(h.seite.get());
            }
            false
        }
    }
);

/// macOS hat Vellum bei der Anmeldung gestartet, niemand hat es geöffnet.
fn bei_der_anmeldung() -> bool {
    let kennung = |k: &[u8; 4]| u32::from_be_bytes(*k);
    // Die Bindung zu dieser Methode verlangt eine weitere Bibliothek, der Aufruf selbst nicht.
    let angabe = |e: &NSAppleEventDescriptor| -> Option<Retained<NSAppleEventDescriptor>> {
        // SAFETY: Das Schlüsselwort ist eine Zahl mit 32 Bit, zurück kommt ein Objekt oder nichts.
        unsafe { msg_send![e, paramDescriptorForKeyword: kennung(b"prdt")] }
    };
    let e = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent();
    // `keyAEPropData` und `keyAELaunchedAsLogInItem`
    e.and_then(|e| angabe(&e)).is_some_and(|d| d.enumCodeValue() == kennung(b"lgit"))
}

fn aufbauen(mtm: MainThreadMarker) {
    let (e, meldung) = match Einstellungen::laden(&ordner()) {
        Ok(e) => (e, None),
        Err(f) => (Einstellungen::default(), Some(format!("{f}. Es gelten die Vorgaben."))),
    };
    let kuerzel = Arc::new(Mutex::new(Kuerzel::neu(e.kombination, e.modus, e.korrekturtaste())));
    let diktat = match genau::Genau::starten(genauordner()).and_then(|g| Diktat::starten(ordner(), modellordner(), g, e.clone(), || haupt(|h| h.lage_neu()))) {
        Ok(d) => d,
        Err(f) => {
            eprintln!("Vellum startet nicht: {f}");
            return NSApplication::sharedApplication(mtm).terminate(None);
        }
    };
    let nachbessern = match Nachbessern::starten(korrekturordner(), diktat.clone(), |a| haupt(move |h| h.korrektur_neu(&a))) {
        Ok(n) => n,
        Err(f) => {
            eprintln!("Vellum startet nicht: {f}");
            return NSApplication::sharedApplication(mtm).terminate(None);
        }
    };
    let pop = NSPopover::new(mtm);
    pop.setBehavior(NSPopoverBehavior::Transient);
    let pop_inhalt = NSViewController::new(mtm);
    pop_inhalt.setView(&NSView::new(mtm));
    pop.setContentViewController(Some(&pop_inhalt));
    let h: &'static Haupt = Box::leak(Box::new(Haupt {
        mtm,
        status: NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength),
        pop,
        pop_halter: Default::default(),
        pop_inhalt,
        fenster: OnceCell::new(),
        fenster_offen: Cell::new(false),
        seite: Default::default(),
        suche: Default::default(),
        gelesen: Default::default(),
        menue_halter: Default::default(),
        hud: Hud::neu(mtm),
        diktat,
        nachbessern,
        kuerzel,
        e: RefCell::new(e),
        aktiv: Cell::new(true),
        horcht: Cell::new(false),
        laedt_modell: Cell::new(None),
        laedt_korrektur: Cell::new(None),
        laedt_genau: Cell::new(None),
        meldung: RefCell::new(meldung),
        horcher: Default::default(),
        horcher_fuer: Cell::new(Wofuer::Diktat),
        klicks: Default::default(),
        takt: Default::default(),
        hud_bis: Cell::new(None),
        vorher: Cell::new(Zustand::Laedt),
    }));
    HAUPT.set(Some(h));
    if let Some(k) = h.status.button(mtm) {
        h.menue_halter.verbinden(&k, move |_| h.geklickt());
        k.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
    }
    let eigener = korrekturordner();
    if nachbessern::uebernahme_offen(&eigener) {
        h.laedt_korrektur.set(Some(0.0));
        std::thread::spawn(move || {
            if let Err(f) = nachbessern::uebernehmen(&eigener) {
                eprintln!("Das Korrekturmodell von Vellum 1 ließ sich nicht übernehmen: {f}");
            }
            haupt(|h| {
                h.laedt_korrektur.set(None);
                h.neu_zeichnen();
            });
        });
    }
    h.dock_richten();
    h.hauptmenue();
    h.horchen();
    h.neu_zeichnen();
    // Fehlen Modell oder Freigaben, zeigt die Übersicht, was zu tun ist, auch nach der Anmeldung.
    let fehlt = !crate::mac::diktat::modell_da(&modellordner()) || !einfuegen::freigegeben(false);
    if fehlt || !bei_der_anmeldung() {
        h.fenster_zeigen(Seite::Uebersicht);
    }
}

pub fn starten() {
    // Die Meldung von Rust selbst kann Text aus dem Diktat enthalten, der Ort genügt.
    std::panic::set_hook(Box::new(|p| eprintln!("Vellum bricht ab: {}", p.location().map_or_else(String::new, ToString::to_string))));
    let mtm = MainThreadMarker::new().expect("läuft auf dem Hauptfaden");
    let andere = NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns(KENNUNG));
    let ich = std::process::id() as i32;
    if andere.iter().any(|a| a.processIdentifier() != ich) {
        eprintln!("Vellum läuft schon.");
        return;
    }
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: gewöhnliches `init`.
    let v: Retained<Vertreter> = unsafe { msg_send![Vertreter::alloc(mtm), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*v)));
    app.run();
}
