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

impl Haupt {
    pub(super) fn hud_zeigen(&'static self, b: Bild) {
        self.hud.zeigen(b);
        self.hud_bis.set((!matches!(b, Bild::Hoert | Bild::Erkennt | Bild::Korrigiert)).then(|| Instant::now() + Duration::from_millis(1200)));
        self.takten();
    }

    /// Die Korrektur der Auswahl meldet, wie weit sie ist.
    pub(super) fn korrektur_neu(&'static self, a: &Ausgang) {
        self.meldung.replace(a.hinweis());
        // Ein Diktat hat die Anzeige für sich.
        let frei = !matches!(self.diktat.lage().zustand, Zustand::Aufnahme | Zustand::Erkennt);
        if frei && self.e.borrow().anzeige {
            self.hud_zeigen(match a {
                Ausgang::Laeuft => Bild::Korrigiert,
                Ausgang::Ersetzt => Bild::Verbessert,
                Ausgang::Unveraendert => Bild::Unveraendert,
                _ => Bild::Hinweis,
            });
        }
        self.neu_zeichnen();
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
            (k.kombination, k.modus, k.korrektur) = (e.kombination, e.modus, e.korrekturtaste());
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
            Aktion::Suche(t) => {
                self.suche.replace(t);
                self.neu_zeichnen();
            }
            Aktion::Dock(an) => {
                self.aendern(|e| e.dock = an);
                self.dock_richten();
            }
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
            Aktion::ModellHolen => self.holen(&holen::SPRACHE, modellordner(), |h| &h.laedt_modell, |h| h.diktat.laden()),
            Aktion::KorrekturmodellHolen => self.holen(&holen::KORREKTUR, korrekturordner(), |h| &h.laedt_korrektur, |_| {}),
            Aktion::GenauesModellHolen => self.holen(&holen::GENAU, genauordner(), |h| &h.laedt_genau, |h| h.diktat.laden()),
            Aktion::Genau(an) => self.aendern(|e| e.genau = an),
            Aktion::KombinationAufnehmen(f) => self.kombination_aufnehmen(f),
            Aktion::Auswahl(an) if an && self.e.borrow().auswahl_kombination == self.e.borrow().kombination => self.doppelt(),
            Aktion::Auswahl(an) => self.aendern(|e| e.auswahl = an),
            Aktion::Live(an) => self.aendern(|e| e.live = an),
            Aktion::Sprachbefehle(an) => self.aendern(|e| e.sprachbefehle = an),
            Aktion::OhneFuellwoerter(an) => self.aendern(|e| e.ohne_fuellwoerter = an),
            Aktion::Anzeige(an) => self.aendern(|e| e.anzeige = an),
            Aktion::Anmeldung(an) => {
                // SAFETY: betrifft nur diese App.
                let r = unsafe {
                    let s = SMAppService::mainAppService();
                    if an { s.registerAndReturnError() } else { s.unregisterAndReturnError() }
                };
                self.meldung.replace(r.err().map(|f| format!("Der Start bei der Anmeldung ließ sich nicht ändern: {}", f.localizedDescription())));
                self.neu_zeichnen();
            }
            Aktion::VerlaufFuehren(an) => self.aendern(|e| e.verlauf = an),
            Aktion::Aufbewahrung(t) => {
                self.aendern(|e| e.aufbewahrung = t);
                // Beim Laden fallen zu alte Einträge heraus.
                let _ = self.speicher().laden(jetzt());
            }
            Aktion::VerlaufLoeschen => self.verlauf_loeschen(),
            Aktion::EintragLoeschen(id) => {
                let _ = self.speicher().loeschen(&id, jetzt());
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
            Aktion::KorrekturWeg(id) => self.aendern(|e| e.korrekturen.retain(|k| k.id != id)),
        }
    }

    pub(super) fn verlauf_loeschen(&'static self) {
        let f = NSAlert::new(self.mtm);
        f.setMessageText(&ns("Alle gemerkten Diktate löschen?"));
        f.setInformativeText(&ns("Das lässt sich nicht rückgängig machen."));
        f.addButtonWithTitle(&ns("Abbrechen"));
        f.addButtonWithTitle(&ns("Löschen")).setHasDestructiveAction(true);
        if f.runModal() == NSAlertSecondButtonReturn {
            self.meldung.replace(self.speicher().alles_loeschen().err());
            self.neu_zeichnen();
        }
    }

    fn modell_loeschen(&'static self, m: Modell) {
        let (name, folge, wo) = match m {
            Modell::Sofort => ("Das schnelle Modell löschen?", "Ohne dieses Modell geht kein Diktat mehr, bis du es wieder lädst (632 MB).", modellordner()),
            Modell::Genau => ("Das genaue Modell löschen?", "Vellum schreibt dann nur mit dem schnellen Modell und macht mehr Fehler. Neu geladen werden müssen 1,7 GB.", genauordner()),
            Modell::Korrektur => ("Das Korrekturmodell löschen?", "Markierter Text lässt sich dann nicht mehr korrigieren, bis du es wieder lädst (1,1 GB).", korrekturordner()),
        };
        // Über `VELLUM_MODELL` und `VELLUM_GENAU` benutzt die Entwicklung fremde Ordner, dort hat Vellum nichts zu löschen.
        if !wo.starts_with(ordner()) {
            self.meldung.replace(Some(format!("Dieses Modell liegt nicht im Ordner von Vellum und bleibt deshalb stehen: {}", wo.display())));
            return self.neu_zeichnen();
        }
        let f = NSAlert::new(self.mtm);
        f.setMessageText(&ns(name));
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
            if m == Modell::Sofort {
                self.diktat.laden();
            }
            self.meldung.replace(r.err().map(|f| format!("Das Modell ließ sich nicht löschen: {}", f.localizedDescription())));
            self.neu_zeichnen();
        }
    }

    /// Lädt ein Modell im Hintergrund. `anteil` ist die zugehörige Anzeige, `danach` läuft auf dem Hauptfaden.
    fn holen(&'static self, paket: &'static holen::Paket, ziel: PathBuf, anteil: fn(&Haupt) -> &Cell<Option<f64>>, danach: fn(&Haupt)) {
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

    /// Beide Kombinationen gleich: Dann bliebe unklar, was der Druck auslöst.
    fn doppelt(&'static self) {
        self.meldung.replace(Some("Diktat und Korrektur brauchen verschiedene Tastenkombinationen.".into()));
        self.neu_zeichnen();
    }

    pub(super) fn kombination_aufnehmen(&'static self, fuer: Wofuer) {
        if self.horcher.borrow().is_some() {
            return self.kombination_fertig(None);
        }
        self.horcher_fuer.set(fuer);
        self.sperren().aktiv = false;
        let block = RcBlock::new(move |e: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit übergibt ein gültiges Ereignis.
            let ev = unsafe { e.as_ref() };
            let k = Kombination { taste: ev.keyCode(), zusatz: ev.modifierFlags().0 as u64 & ZUSATZ };
            if k.taste == 53 {
                self.kombination_fertig(None);
            } else if erlaubt(k) {
                self.kombination_fertig(Some(k));
            }
            std::ptr::null_mut()
        });
        // SAFETY: Der Block gibt immer leer zurück, verschluckt die Taste also.
        *self.horcher.borrow_mut() = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) };
        self.neu_zeichnen();
    }

    pub(super) fn kombination_fertig(&'static self, k: Option<Kombination>) {
        if let Some(m) = self.horcher.take() {
            // SAFETY: `m` stammt von `addLocalMonitor…` und wird genau einmal entfernt.
            unsafe { NSEvent::removeMonitor(&m) };
        }
        self.sperren().aktiv = self.aktiv.get();
        match k {
            Some(k) => {
                let fuer = self.horcher_fuer.get();
                let e = self.e.borrow().clone();
                if e.auswahl && k == (if fuer == Wofuer::Diktat { e.auswahl_kombination } else { e.kombination }) {
                    return self.doppelt();
                }
                self.aendern(|e| match fuer {
                    Wofuer::Diktat => e.kombination = k,
                    Wofuer::Auswahl => e.auswahl_kombination = k,
                });
            }
            None => self.neu_zeichnen(),
        }
    }
}
