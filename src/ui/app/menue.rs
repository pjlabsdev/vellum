//! Kurzes Menü auf dem Symbol und das unsichtbare Hauptmenü.
use super::*;

impl Haupt {
    pub(super) fn menue_zeigen(&'static self) {
        let m = NSMenu::new(self.mtm);
        let laeuft = self.diktat.lage().zustand == Zustand::Aufnahme;
        for (name, taste, a) in [
            (if laeuft { "Diktat beenden" } else { "Diktat starten" }, "", Aktion::StartStopp),
            ("", "", Aktion::Beenden),
            ("Verlauf …", "", Aktion::Seite(Seite::Verlauf)),
            ("Einstellungen …", ",", Aktion::Seite(Seite::Einstellungen)),
            ("", "", Aktion::Beenden),
            ("Vellum beenden", "q", Aktion::Beenden),
        ] {
            if name.is_empty() {
                m.addItem(&NSMenuItem::separatorItem(self.mtm));
            } else {
                m.addItem(&self.menuepunkt(name, taste, a));
            }
        }
        self.status.setMenu(Some(&m));
        if let Some(k) = self.status.button(self.mtm) {
            // SAFETY: gewöhnlicher Klick, öffnet das eben gesetzte Menü.
            unsafe { k.performClick(None) };
        }
        self.status.setMenu(None);
    }

    pub(super) fn menuepunkt(&'static self, name: &str, taste: &str, a: Aktion) -> Retained<NSMenuItem> {
        let z = self.menue_halter.ziel(self.mtm, move |_| self.aktion(a.clone()));
        // SAFETY: `los:` nimmt den Absender entgegen, das Ziel hält `menue_halter`.
        unsafe {
            let p = NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(self.mtm), &ns(name), Some(sel!(los:)), &ns(taste));
            p.setTarget(Some(&z));
            p
        }
    }

    /// Ohne Hauptmenü gingen ⌘C, ⌘V und ⌘W in den Fenstern nicht.
    pub(super) fn hauptmenue(&'static self) {
        let mtm = self.mtm;
        let leiste = NSMenu::new(mtm);
        let menue = |titel: &str, punkte: Vec<Retained<NSMenuItem>>| {
            let m = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns(titel));
            punkte.iter().for_each(|p| m.addItem(p));
            let p = NSMenuItem::new(mtm);
            p.setSubmenu(Some(&m));
            leiste.addItem(&p);
        };
        let punkt = |name: &str, tat: objc2::runtime::Sel, taste: &str| {
            // SAFETY: Standardbefehle, die das Fenster mit dem Fokus beantwortet.
            unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(name), Some(tat), &ns(taste)) }
        };
        menue("Vellum", vec![self.menuepunkt("Einstellungen …", ",", Aktion::Seite(Seite::Einstellungen)), self.menuepunkt("Vellum beenden", "q", Aktion::Beenden)]);
        menue(
            "Bearbeiten",
            vec![
                punkt("Widerrufen", sel!(undo:), "z"),
                punkt("Ausschneiden", sel!(cut:), "x"),
                punkt("Kopieren", sel!(copy:), "c"),
                punkt("Einsetzen", sel!(paste:), "v"),
                punkt("Alles auswählen", sel!(selectAll:), "a"),
            ],
        );
        menue("Fenster", vec![punkt("Schließen", sel!(performClose:), "w")]);
        NSApplication::sharedApplication(mtm).setMainMenu(Some(&leiste));
    }
}
