//! Kurzes Menü auf den Symbolen in Menüleiste und Dock, dazu das Hauptmenü.
use super::*;

impl Haupt {
    /// Für das Dock ohne „Beenden“, das setzt macOS dort selbst dazu.
    pub(super) fn kurzmenue(&'static self, dock: bool) -> Retained<NSMenu> {
        let m = NSMenu::new(self.mtm);
        let laeuft = self.diktat.lage().zustand == Zustand::Aufnahme;
        for (name, taste, a) in [
            (if laeuft { "Diktat beenden" } else { "Diktat starten" }, "", Aktion::StartStopp),
            ("", "", Aktion::Beenden),
            ("Vellum öffnen", "", Aktion::Seite(Seite::Uebersicht)),
            ("Verlauf …", "", Aktion::Seite(Seite::Verlauf)),
            ("Einstellungen …", ",", Aktion::Seite(Seite::Allgemein)),
            ("Nach Updates suchen …", "", Aktion::UpdateSuchen),
            ("", "", Aktion::Beenden),
            ("Vellum beenden", "q", Aktion::Beenden),
        ].into_iter().take(if dock { 6 } else { 8 }) {
            if name.is_empty() {
                m.addItem(&NSMenuItem::separatorItem(self.mtm));
            } else {
                m.addItem(&self.menuepunkt(name, taste, a));
            }
        }
        m
    }

    pub(super) fn menue_zeigen(&'static self) {
        self.status.setMenu(Some(&self.kurzmenue(false)));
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
        let strich = || NSMenuItem::separatorItem(mtm);
        menue(
            "Vellum",
            vec![
                punkt("Über Vellum", sel!(orderFrontStandardAboutPanel:), ""),
                self.menuepunkt("Nach Updates suchen …", "", Aktion::UpdateSuchen),
                strich(),
                self.menuepunkt("Einstellungen …", ",", Aktion::Seite(Seite::Allgemein)),
                strich(),
                punkt("Vellum ausblenden", sel!(hide:), "h"),
                punkt("Andere ausblenden", sel!(hideOtherApplications:), ""),
                strich(),
                self.menuepunkt("Vellum beenden", "q", Aktion::Beenden),
            ],
        );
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
        // Aufbau und Tasten wie in den Systemeinstellungen, dazu ⌘1 und weiter für die Seiten.
        let mut darstellung = vec![self.menuepunkt("Zurück", "[", Aktion::Zurueck), self.menuepunkt("Vorwärts", "]", Aktion::Vor), strich()];
        darstellung.extend(super::super::seiten::sichtbar(self.e.borrow().entwickler).iter().enumerate().map(|(i, s)| self.menuepunkt(s.1, &(i + 1).to_string(), Aktion::Seite(s.0))));
        darstellung.extend([strich(), self.menuepunkt("Suchen", "f", Aktion::Suchen)]);
        menue("Darstellung", darstellung);
        menue("Fenster", vec![punkt("Schließen", sel!(performClose:), "w"), punkt("Im Dock ablegen", sel!(performMiniaturize:), "m"), punkt("Zoomen", sel!(performZoom:), "")]);
        NSApplication::sharedApplication(mtm).setMainMenu(Some(&leiste));
    }
}
