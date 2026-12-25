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

        /// Erneutes Öffnen zeigt das Fenster in der Menüleiste.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn wieder(&self, _: &NSApplication, _: bool) -> bool {
            if let Some(h) = HAUPT.get() && !h.pop.isShown() {
                h.popover_zeigen(Seite::Uebersicht);
            }
            false
        }
    }
);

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
        seite: Default::default(),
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
    h.hauptmenue();
    h.horchen();
    h.neu_zeichnen();
    // Beim ersten Start fehlen Modell und Freigaben; das Fenster zeigt, was zu tun ist.
    if !crate::mac::diktat::modell_da(&modellordner()) || !einfuegen::freigegeben(false) {
        spaeter(0.3, move || h.popover_zeigen(Seite::Uebersicht));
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
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    // SAFETY: gewöhnliches `init`.
    let v: Retained<Vertreter> = unsafe { msg_send![Vertreter::alloc(mtm), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*v)));
    app.run();
}
