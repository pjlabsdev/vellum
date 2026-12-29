//! Was die Klicks bewirken.
use super::*;

pub(super) fn tastenname(code: u16) -> String {
    let fest = match code {
        49 => "Leertaste",
        36 => "⏎",
        48 => "⇥",
        51 => "⌫",
        123 => "←",
        124 => "→",
        125 => "↓",
        126 => "↑",
        _ => "",
    };
    if !fest.is_empty() {
        return fest.into();
    }
    // Die Beschriftung hängt von der Tastaturbelegung ab, deshalb fragt Vellum das System.
    let e = CGEvent::new_keyboard_event(None, code, true).and_then(|e| NSEvent::eventWithCGEvent(&e));
    let z = e.and_then(|e| e.charactersByApplyingModifiers(NSEventModifierFlags::empty())).map(|z| z.to_string()).unwrap_or_default();
    match z.chars().next() {
        Some(f @ '\u{F704}'..='\u{F726}') => format!("F{}", f as u32 - 0xF703),
        Some(c) if !c.is_control() => z,
        _ => format!("Taste {code}"),
    }
}

/// F-Tasten dürfen allein stehen, alles andere braucht eine Zusatztaste, sonst wäre die Taste beim Tippen weg.
fn erlaubt(k: Kombination) -> bool {
    k.zusatz & (ZUSATZ & !crate::einstellungen::UMSCHALT) != 0 || tastenname(k.taste).len() > 1 && tastenname(k.taste).starts_with('F')
}

/// ⌘ mit nur einem Zeichen gehört den Menüs der Apps. Als Kürzel ginge überall das Kopieren oder Sichern nicht mehr.
fn gehoert_den_apps(k: Kombination) -> bool {
    k.zusatz == crate::einstellungen::BEFEHL && tastenname(k.taste).chars().count() == 1
}

const FUER_APPS: &str = "⌘ mit nur einer Taste brauchen die Apps selbst, etwa ⌘C zum Kopieren. Nimm eine andere Kombination, zum Beispiel mit ⌥ oder ⌃.";

impl Haupt {
    pub(super) fn hud_zeigen(&'static self, b: Bild) {
        {
            let e = self.e.borrow();
            self.hud.einrichten(e.form, e.frost, e.groesse);
        }
        self.hud.zeigen(b);
        self.hud_bis.set((!matches!(b, Bild::Hoert | Bild::Erkennt)).then(|| Instant::now() + Duration::from_millis(1200)));
        self.takten();
    }

    pub(super) fn aendern(&'static self, tat: impl FnOnce(&mut Einstellungen)) {
        let e = {
            let mut e = self.e.borrow_mut();
            tat(&mut e);
            e.clone()
        };
        self.meldung.replace(e.sichern(&ordner()).err().map(|f| format!("Die Einstellung gilt, ließ sich aber nicht speichern: {f}")));
        {
            let mut k = self.sperren();
            (k.kombination, k.modus) = (e.kombination, e.modus);
        }
        self.diktat.einstellen(e);
        self.neu_zeichnen();
    }

    /// Öffnet eine Seite unter „Datenschutz & Sicherheit“. Das Fenster von Vellum läge sonst davor.
    fn systemeinstellungen(&'static self, seite: &str) {
        self.popover_schliessen();
        let adresse = format!("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?{seite}");
        if NSURL::URLWithString(&ns(&adresse)).is_none_or(|u| !NSWorkspace::sharedWorkspace().openURL(&u)) {
            self.meldung.replace(Some("Die Systemeinstellungen ließen sich nicht öffnen. Die Freigabe steht dort unter „Datenschutz & Sicherheit“.".into()));
            self.neu_zeichnen();
        }
    }

    pub(super) fn aktion(&'static self, a: Aktion) {
        match a {
            Aktion::StartStopp if self.diktat.ohne_modell() => self.modell_fehlt(),
            Aktion::StartStopp if self.diktat.laedt() => self.modell_laedt(),
            Aktion::StartStopp => {
                let laeuft = self.diktat.lage().zustand == Zustand::Aufnahme;
                self.sperren().laeuft(!laeuft);
                if laeuft {
                    self.diktat.stopp();
                } else {
                    // Das Zielfeld liegt in der App dahinter; erst muss sie wieder vorn sein.
                    self.popover_schliessen();
                    NSApplication::sharedApplication(self.mtm).hide(None);
                    spaeter(0.25, move || self.diktat.start());
                }
            }
            Aktion::Aktiv(an) => {
                self.aktiv.set(an);
                self.sperren().aktiv = an;
                self.neu_zeichnen();
            }
            Aktion::Modus(m) => {
                self.aktiv.set(true);
                self.sperren().aktiv = true;
                self.aendern(|e| e.modus = m);
            }
            Aktion::Kopieren(t) => {
                let p = NSPasteboard::generalPasteboard();
                let merken = self.e.borrow().verlauf;
                if merken {
                    p.clearContents();
                } else {
                    // Nicht auf andere Geräte, und Programme, die Kopiertes sammeln, sollen es auslassen (nspasteboard.org).
                    p.prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
                    p.setString_forType(&ns(""), &ns("org.nspasteboard.ConcealedType"));
                }
                // SAFETY: Konstante von AppKit.
                p.setString_forType(&ns(&t), unsafe { NSPasteboardTypeString });
                if !merken {
                    self.diktat.kopiert(&t);
                    self.neu_zeichnen();
                }
            }
            Aktion::Seite(seite) => self.fenster_zeigen(seite),
            Aktion::Zurueck | Aktion::Vor => {
                if let Some(seite) = self.fenster.get().filter(|_| self.fenster_offen.get()).and_then(|f| f.blaettern(a == Aktion::Vor)) {
                    self.fenster_zeigen(seite);
                }
            }
            Aktion::Suchen => {
                self.fenster_zeigen(self.seite.get());
                if let Some(f) = self.fenster.get() {
                    f.suchen();
                }
            }
            Aktion::Gesucht => self.neu_zeichnen(),
            Aktion::Suche(t) => {
                self.suche.replace(t);
                self.neu_zeichnen();
            }
            Aktion::Dock(an) => {
                self.aendern(|e| e.dock = an);
                self.dock_richten();
            }
            Aktion::Entwickler(an) => {
                self.aendern(|e| e.entwickler = an);
                // Die Seite „Leistung“ steht auch im Menü „Darstellung“.
                self.hauptmenue();
            }
            Aktion::Updates(an) => self.updates_schalten(an),
            Aktion::UpdateSuchen => {
                self.updates_zeigen(false);
                self.update_suchen(true);
            }
            Aktion::UpdateZeigen => self.updates_zeigen(false),
            Aktion::UpdateFensterZu => {
                if let Some(f) = self.updatefenster.get() {
                    f.fenster.close();
                }
            }
            Aktion::UpdateEinsetzen => self.update_einsetzen(),
            Aktion::Neuigkeiten(v) => {
                let adresse = format!("https://github.com/pjlabsdev/vellum/releases/tag/v{v}");
                if NSURL::URLWithString(&ns(&adresse)).is_none_or(|u| !NSWorkspace::sharedWorkspace().openURL(&u)) {
                    self.meldung.replace(Some(format!("Die Seite ließ sich nicht öffnen: {adresse}")));
                    self.neu_zeichnen();
                }
            }
            Aktion::Rueckgaengig => self.zurueckholen(),
            Aktion::ModellLoeschen(m) => self.modell_loeschen(m),
            Aktion::OrdnerZeigen => {
                let _ = crate::dateien::ordner(&ordner());
                let u = NSURL::fileURLWithPath(&ns(&ordner().to_string_lossy()));
                NSWorkspace::sharedWorkspace().openURL(&u);
            }
            Aktion::Beenden => NSApplication::sharedApplication(self.mtm).terminate(None),
            Aktion::Mikrofon if aufnahme::freigabe() == Freigabe::Offen => aufnahme::erbitten(|_| haupt(|h| h.neu_zeichnen())),
            Aktion::Mikrofon => self.systemeinstellungen("Privacy_Microphone"),
            Aktion::Bedienungshilfen => {
                // Trägt Vellum dort in die Liste ein. Den eigenen Hinweis zeigt macOS nur beim ersten Mal, danach passierte hier nichts.
                // Die Texte nennen die Seite nicht beim Namen: In macOS 27 heißt sie „Umgehen von Schutzfunktionen für System und Apps“,
                // und „Bedienungshilfen“ ist dort eine andere Seite, auf der Vellum nicht vorkommt.
                einfuegen::freigegeben(true);
                self.systemeinstellungen("Privacy_Accessibility");
            }
            Aktion::ModellHolen(m) => self.schnelles_holen(m),
            Aktion::Schnell(m) if schnellordner().da(m) => self.schnell_waehlen(m),
            Aktion::Schnell(m) => {
                self.umstellen.set(Some(m));
                self.schnelles_holen(m);
            }
            Aktion::GenauesModellHolen => self.holen(&holen::GENAU, genauordner(), |h| &h.laedt_genau, |h| h.diktat.laden()),
            Aktion::Genau(an) => self.aendern(|e| e.genau = an),
            Aktion::KombinationAufnehmen => self.kombination_aufnehmen(),
            Aktion::Live(an) => self.aendern(|e| e.live = an),
            Aktion::Sprache(s) => self.aendern(|e| e.sprache = s),
            Aktion::Sprachbefehle(an) => self.aendern(|e| e.sprachbefehle = an),
            Aktion::OhneFuellwoerter(an) => self.aendern(|e| e.ohne_fuellwoerter = an),
            Aktion::Anzeige(an) => self.aendern(|e| e.anzeige = an),
            Aktion::Form(f) => self.aendern(|e| e.form = f),
            Aktion::Groesse(g) => self.aendern(|e| e.groesse = g),
            // Beim Ziehen folgt nur die Pille auf der Seite, gespeichert wird beim Loslassen.
            Aktion::Frost(w, fertig) => {
                if let Some(f) = self.fenster.get() {
                    f.frost(w);
                }
                if fertig {
                    self.aendern(|e| e.frost = w);
                } else {
                    self.e.borrow_mut().frost = w;
                }
            }
            Aktion::Anmeldung(an) => {
                // SAFETY: betrifft nur diese App.
                let r = unsafe {
                    let s = SMAppService::mainAppService();
                    if an { s.registerAndReturnError() } else { s.unregisterAndReturnError() }
                };
                self.erfragt.take();
                self.meldung.replace(r.err().map(|f| format!("Der Start bei der Anmeldung ließ sich nicht ändern: {}", f.localizedDescription())));
                self.neu_zeichnen();
            }
            Aktion::VerlaufFuehren(an) => self.aendern(|e| e.verlauf = an),
            Aktion::Aufbewahrung(t) => self.aufbewahren(t),
            Aktion::VerlaufLoeschen => self.verlauf_loeschen(),
            Aktion::EintragLoeschen(id) => {
                let v = self.speicher();
                let weg = v.laden(jetzt()).ok().and_then(|e| e.into_iter().find(|e| e.id == id));
                let r = v.loeschen(&id, jetzt());
                self.geloescht.replace(weg.filter(|_| r.is_ok()).map(Geloescht::Diktat));
                self.meldung.replace(r.err());
                self.neu_zeichnen();
            }
            Aktion::KorrekturNeu(von, nach) => {
                let mut fehler = None;
                self.aendern(|e| fehler = korrektur::anlegen(&mut e.korrekturen, &von, &nach).err());
                if let Some(f) = fehler {
                    self.meldung.replace(Some(f.into()));
                    self.neu_zeichnen();
                } else if let Some(f) = self.fenster.get() {
                    f.felder_leeren();
                }
            }
            Aktion::KorrekturWeg(id) => {
                let ort = self.e.borrow().korrekturen.iter().position(|k| k.id == id);
                if let Some(i) = ort {
                    self.geloescht.replace(Some(Geloescht::Wort(i, self.e.borrow().korrekturen[i].clone())));
                    self.aendern(|e| _ = e.korrekturen.remove(i));
                }
            }
            Aktion::WoerterbuchAusgeben => self.woerterbuch_ausgeben(),
            Aktion::WoerterbuchEinlesen => self.woerterbuch_einlesen(),
        }
    }

    fn zurueckholen(&'static self) {
        match self.geloescht.take() {
            Some(Geloescht::Diktat(e)) => {
                self.meldung.replace(self.speicher().zurueckholen(e, jetzt()).err());
                self.neu_zeichnen();
            }
            Some(Geloescht::Wort(i, k)) => self.aendern(|e| korrektur::zurueckholen(&mut e.korrekturen, i, k)),
            None => {}
        }
    }

    /// Kürzer aufbewahren löscht sofort, was älter ist. Davor fragt Vellum, sonst wären die Diktate nach einem falschen Klick weg.
    fn aufbewahren(&'static self, tage: u32) {
        let ab = jetzt() - f64::from(tage) * 86_400.0;
        let zu_alt = if tage == 0 { 0 } else { self.speicher().laden(jetzt()).map_or(0, |e| e.iter().filter(|e| e.zeit < ab).count()) };
        if zu_alt > 0 {
            let f = NSAlert::new(self.mtm);
            f.setMessageText(&ns(&if zu_alt == 1 { "Ein älteres Diktat löschen?".into() } else { format!("{zu_alt} ältere Diktate löschen?") }));
            f.setInformativeText(&ns("Sie sind älter als die neue Aufbewahrung. Das lässt sich nicht rückgängig machen."));
            f.addButtonWithTitle(&ns("Abbrechen"));
            f.addButtonWithTitle(&ns("Löschen")).setHasDestructiveAction(true);
            if f.runModal() != NSAlertSecondButtonReturn {
                // Das Menü zeigt schon die neue Dauer, die Seite muss es zurückstellen.
                if let Some(f) = self.fenster.get() {
                    f.neu_bauen();
                }
                return self.neu_zeichnen();
            }
        }
        self.aendern(|e| e.aufbewahrung = tage);
        // Beim Laden fallen zu alte Einträge heraus.
        if let Err(f) = self.speicher().laden(jetzt()) {
            self.meldung.replace(Some(f));
        }
        self.neu_zeichnen();
    }

    pub(super) fn verlauf_loeschen(&'static self) {
        let f = NSAlert::new(self.mtm);
        f.setMessageText(&ns("Alle gemerkten Diktate löschen?"));
        f.setInformativeText(&ns("Das lässt sich nicht rückgängig machen."));
        f.addButtonWithTitle(&ns("Abbrechen"));
        f.addButtonWithTitle(&ns("Löschen")).setHasDestructiveAction(true);
        if f.runModal() == NSAlertSecondButtonReturn {
            self.geloescht.take();
            self.meldung.replace(self.speicher().alles_loeschen().err());
            self.neu_zeichnen();
        }
    }

    fn modell_loeschen(&'static self, m: Modell) {
        // Das andere schnelle Modell, falls es da ist.
        let ersatz = if let Modell::Sofort(m) = m { Schnellmodell::ALLE.into_iter().find(|a| *a != m && schnellordner().da(*a)) } else { None };
        let (name, folge, wo) = match m {
            Modell::Sofort(m) => {
                let folge = match (m, ersatz) {
                    (_, None) => format!("Ohne dieses Modell geht kein Diktat mehr, bis du es wieder lädst ({}).", m.groesse()),
                    (Schnellmodell::Parakeet, _) => "Dann schreibt TinyASR mit, aber nur auf Deutsch und Französisch. In anderen Sprachen geht kein Diktat mehr.".into(),
                    (Schnellmodell::TinyAsr, _) => "Dann schreibt Parakeet Ultra mit.".into(),
                };
                (format!("{} löschen?", m.name()), folge, schnellordner().von(m).to_path_buf())
            }
            Modell::Genau => ("Das genaue Modell löschen?".into(), "Vellum schreibt dann nur mit dem schnellen Modell und macht mehr Fehler. Neu geladen werden müssen 1,7 GB.".into(), genauordner()),
        };
        // Über `VELLUM_MODELL` und `VELLUM_GENAU` benutzt die Entwicklung fremde Ordner, dort hat Vellum nichts zu löschen.
        if !wo.starts_with(ordner()) {
            self.meldung.replace(Some(format!("Dieses Modell liegt nicht im Ordner von Vellum und bleibt deshalb stehen: {}", wo.display())));
            return self.neu_zeichnen();
        }
        let f = NSAlert::new(self.mtm);
        f.setMessageText(&ns(&name));
        f.setInformativeText(&ns(&format!("{folge} Es kommt in den Papierkorb. Der Platz wird erst frei, wenn du ihn leerst.")));
        f.addButtonWithTitle(&ns("Abbrechen"));
        f.addButtonWithTitle(&ns("Löschen")).setHasDestructiveAction(true);
        if f.runModal() == NSAlertSecondButtonReturn {
            if matches!(self.diktat.lage().zustand, Zustand::Aufnahme | Zustand::Erkennt) {
                self.meldung.replace(Some("Während eines Diktats lässt sich kein Modell löschen.".into()));
                return self.neu_zeichnen();
            }
            let u = NSURL::fileURLWithPath(&ns(&wo.to_string_lossy()));
            let r = NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&u, None);
            if let Modell::Sofort(m) = m {
                if let Some(a) = ersatz.filter(|_| r.is_ok() && self.e.borrow().schnell == m) {
                    self.aendern(|e| e.schnell = a);
                }
                self.diktat.laden();
            }
            self.meldung.replace(r.err().map(|f| format!("Das Modell ließ sich nicht löschen: {}", f.localizedDescription())));
            self.neu_zeichnen();
        }
    }

    /// Dieses Modell schreibt ab dem nächsten Diktat mit.
    fn schnell_waehlen(&'static self, m: Schnellmodell) {
        self.umstellen.set(None);
        self.aendern(|e| e.schnell = m);
    }

    fn schnelles_holen(&'static self, m: Schnellmodell) {
        match m {
            Schnellmodell::Parakeet => self.holen(&holen::SPRACHE, modellordner(), |h| &h.laedt_modell, |h| h.schnelles_geholt(Schnellmodell::Parakeet)),
            Schnellmodell::TinyAsr => self.holen(&holen::TINYASR, tinyordner(), |h| &h.laedt_tinyasr, |h| h.schnelles_geholt(Schnellmodell::TinyAsr)),
        }
    }

    /// Das Laden ist zu Ende, auch wenn es scheiterte.
    fn schnelles_geholt(&'static self, m: Schnellmodell) {
        let umstellen = self.umstellen.get() == Some(m);
        if umstellen {
            self.umstellen.set(None);
        }
        if !schnellordner().da(m) {
            return;
        }
        let (passt, schreibt) = (m.fuer(self.e.borrow().sprache) == m, self.e.borrow().schnelles());
        // Ist es das einzige und kann die Sprache, geht es mit diesem los.
        let einziges = passt && !schnellordner().da(schreibt) && self.laedt(schreibt).get().is_none();
        if schreibt == m && self.diktat.ohne_modell() {
            self.diktat.laden();
        } else if umstellen || einziges {
            self.schnell_waehlen(m);
        }
    }

    /// Lädt ein Modell im Hintergrund. `anteil` ist die zugehörige Anzeige, `danach` läuft auf dem Hauptfaden.
    fn holen(&'static self, paket: &'static holen::Paket, ziel: PathBuf, anteil: fn(&Haupt) -> &Cell<Option<f64>>, danach: fn(&'static Haupt)) {
        if anteil(self).replace(Some(0.0)).is_some() {
            return;
        }
        self.meldung.take();
        self.neu_zeichnen();
        let gestartet = std::thread::Builder::new().name("modell".into()).spawn(move || {
            let r = holen::holen(paket, &ziel, |a| {
                haupt(move |h| {
                    // Nur bei neuem ganzem Prozent neu zeichnen.
                    if anteil(h).replace(Some(a)).is_none_or(|b| (b * 100.0) as u32 != (a * 100.0) as u32) {
                        h.neu_zeichnen();
                    }
                })
            });
            haupt(move |h| {
                anteil(h).set(None);
                h.meldung.replace(r.clone().err());
                danach(h);
                h.neu_zeichnen();
            });
        });
        if gestartet.is_err() {
            anteil(self).set(None);
        }
    }

    pub(super) fn kombination_aufnehmen(&'static self) {
        if self.horcher.borrow().is_some() {
            return self.kombination_fertig(None);
        }
        self.sperren().aktiv = false;
        let block = RcBlock::new(move |e: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit übergibt ein gültiges Ereignis.
            let ev = unsafe { e.as_ref() };
            let k = Kombination { taste: ev.keyCode(), zusatz: ev.modifierFlags().0 as u64 & ZUSATZ };
            if k.taste == 53 {
                self.kombination_fertig(None);
            } else if gehoert_den_apps(k) {
                self.meldung.replace(Some(FUER_APPS.into()));
                self.neu_zeichnen();
            } else if erlaubt(k) {
                self.kombination_fertig(Some(k));
            }
            std::ptr::null_mut()
        });
        // SAFETY: Der Block gibt immer leer zurück, verschluckt die Taste also.
        *self.horcher.borrow_mut() = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) };
        self.neu_zeichnen();
    }

    pub(super) fn kombination_abbrechen(&'static self) {
        if self.horcher.borrow().is_some() {
            self.kombination_fertig(None);
        }
    }

    pub(super) fn kombination_fertig(&'static self, k: Option<Kombination>) {
        if let Some(m) = self.horcher.take() {
            // SAFETY: `m` stammt von `addLocalMonitor…` und wird genau einmal entfernt.
            unsafe { NSEvent::removeMonitor(&m) };
        }
        self.sperren().aktiv = self.aktiv.get();
        if self.meldung.borrow().as_deref() == Some(FUER_APPS) {
            self.meldung.replace(None);
        }
        match k {
            Some(k) => self.aendern(|e| e.kombination = k),
            None => self.neu_zeichnen(),
        }
    }
}
