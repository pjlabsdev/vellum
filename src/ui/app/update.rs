//! Suchen, laden und neu starten, im Ablauf wie Mindfrei: Einmal täglich sucht Vellum still und meldet sich nur bei einem Fund. Geladen und
//! neu gestartet wird erst nach einem Klick, nie während eines Diktats.
use super::*;
use crate::update::{Fund, neuer};
use super::super::updatefenster::{Lage, Updatefenster, lesbar};

const TAG: f64 = 86_400.0;
/// So oft wird nachgerechnet, ob ein Tag um ist. War das Netz weg, geht es damit bald noch einmal.
const TAKT: f64 = 3_600.0;
/// Nach dem Start haben Modelle und Diktat Vorrang.
const ANFANG: f64 = 120.0;
/// Kürzer wäre die Suche nur ein Flackern, und niemand sähe, dass gesucht wurde.
const SUCHE_ZEIGEN: Duration = Duration::from_millis(900);
pub(crate) const FREIGABEN: &str = "Diese App hast du selbst gebaut, GitHub signiert anders. macOS fragt danach einmal neu nach Mikrofon und Schreiben.";

/// Wie die App nach einem Update gestartet wurde.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Start {
    /// Bis 2.11 erneuerte sich Vellum auch ungefragt, dann soll kein Fenster aufgehen.
    Still,
    Offen,
}

impl Haupt {
    /// Liest, was der Helfer beim Neustart mitgibt, und stellt die tägliche Suche.
    pub(super) fn updates_starten(&'static self) -> Option<Start> {
        let a: Vec<String> = std::env::args().skip(1).collect();
        spaeter(ANFANG, move || self.update_takt());
        match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["--nach-update", art] => {
                // Erst wenn die neue Fassung ein paar Sekunden läuft, ist die alte entbehrlich.
                spaeter(5.0, || _ = std::thread::spawn(tausch::aufraeumen));
                self.update.replace(Update::Erneuert);
                Some(if art == "still" { Start::Still } else { Start::Offen })
            }
            ["--update-gescheitert", v] => {
                tausch::aufraeumen();
                let v = v.to_string();
                self.update.replace(Update::Fehler(format!("Vellum {v} ließ sich nicht starten. Die bisherige Version ist zurück.")));
                self.aendern(|e| e.update_ohne = v);
                Some(Start::Offen)
            }
            _ => None,
        }
    }

    fn update_takt(&'static self) {
        let her = jetzt() - self.nachgesehen.get();
        // Kleiner als null: Die Uhr wurde zurückgestellt.
        if self.e.borrow().updates && !(0.0..TAG).contains(&her) {
            self.update_suchen(false);
        }
        spaeter(TAKT, move || self.update_takt());
    }

    fn update_melden(&'static self, u: Update) {
        if let Update::Fehler(f) | Update::OhneAntwort(f) = &u {
            eprintln!("Update: {f}");
        }
        self.update.replace(u);
        self.neu_zeichnen();
    }

    pub(super) fn updates_schalten(&'static self, an: bool) {
        self.aendern(|e| e.updates = an);
        if an {
            self.update_suchen(false);
        }
    }

    /// Zeigt das Fenster „Updates“. `leise`: Es kommt nach vorn, aber wer gerade tippt, tippt in seiner App weiter.
    pub(super) fn updates_zeigen(&'static self, leise: bool) {
        let f = self.updatefenster.get_or_init(|| Updatefenster::neu(self.mtm));
        f.zeigen(&self.update_lage(), &self.tun());
        if leise {
            let app = NSApplication::sharedApplication(self.mtm);
            if app.isHidden() {
                app.unhideWithoutActivation();
            }
            return f.fenster.orderFrontRegardless();
        }
        self.popover_schliessen();
        f.fenster.makeKeyAndOrderFront(None);
        NSApplication::sharedApplication(self.mtm).activate();
    }

    fn update_lage(&self) -> Lage {
        Lage { update: self.update.borrow().clone(), notizen: self.notizen.borrow().clone(), nachgesehen: self.nachgesehen.get(), von_selbst: self.e.borrow().updates, fassung: fassung() }
    }

    pub(super) fn updatefenster_nachziehen(&'static self) {
        if let Some(f) = self.updatefenster.get().filter(|f| f.offen()) {
            f.zeigen(&self.update_lage(), &self.tun());
        }
    }

    /// Meldet einen Fund der stillen Suche, aber nicht mitten in einem Diktat.
    fn fund_zeigen(&'static self) {
        if !matches!(*self.update.borrow(), Update::Neu(..)) {
            return;
        }
        if self.unbeschaeftigt() { self.updates_zeigen(true) } else { spaeter(5.0, move || self.fund_zeigen()) }
    }

    /// `gefragt`: Jemand hat geklickt und will auch wissen, dass es nichts Neues gibt.
    pub(super) fn update_suchen(&'static self, gefragt: bool) {
        if matches!(*self.update.borrow(), Update::Sucht | Update::Laedt(..) | Update::Bereit(_) | Update::Wartet(_)) {
            return;
        }
        let vorher = self.update.borrow().clone();
        self.update_melden(Update::Sucht);
        std::thread::spawn(move || {
            let seit = Instant::now();
            let r = tausch::nachsehen(&ordner());
            let eigen = matches!(r, Ok(Fund::Neu(_))) && tausch::gleiche_signatur();
            if gefragt {
                std::thread::sleep(SUCHE_ZEIGEN.saturating_sub(seit.elapsed()));
            }
            haupt(move |h| {
                if matches!(r, Ok(Fund::Nichts | Fund::Neu(_))) {
                    h.nachgesehen.set(jetzt());
                }
                match r.clone() {
                    Ok(Fund::Neu(f)) => h.update_gefunden(f, eigen, gefragt),
                    Ok(Fund::Nichts) if gefragt || vorher != Update::Erneuert => h.update_melden(Update::Aktuell),
                    Ok(Fund::Kommt(v)) if gefragt => h.update_melden(Update::Kommt(v)),
                    Err(f) if gefragt => h.update_melden(Update::OhneAntwort(f)),
                    // Eine ungefragte Suche ohne Fund ändert nichts an dem, was dasteht.
                    _ => h.update_melden(vorher.clone()),
                }
            });
        });
    }

    fn update_gefunden(&'static self, f: crate::update::Fassung, eigen: bool, gefragt: bool) {
        let ohne = self.e.borrow().update_ohne.clone();
        let gescheitert = !neuer(&f.version, &ohne) && !ohne.is_empty();
        let satz = if !eigen {
            FREIGABEN
        } else if gescheitert {
            "Diese Version ließ sich hier schon einmal nicht starten."
        } else {
            "Vellum lädt sie von GitHub und prüft die Signatur. Neu gestartet wird erst, wenn du es sagst."
        };
        self.notizen.replace(lesbar(&f.notizen));
        self.update_melden(Update::Neu(f.version.clone(), satz.into()));
        self.fund.replace(Some(f));
        if !gefragt && !gescheitert {
            self.fund_zeigen();
            // Updateprobe: Klick auf „Jetzt aktualisieren“.
        }
    }

    /// Klick auf „Jetzt aktualisieren“ oder „Jetzt neu starten“.
    pub(super) fn update_einsetzen(&'static self) {
        let lage = self.update.borrow().clone();
        match lage {
            Update::Neu(..) => self.update_laden(),
            Update::Bereit(_) => self.update_tauschen(),
            _ => {}
        }
    }

    fn update_laden(&'static self) {
        let Some(f) = self.fund.take() else { return };
        self.update_melden(Update::Laedt(f.version.clone(), 0.0));
        std::thread::spawn(move || {
            let v = f.version.clone();
            let r = tausch::vorbereiten(&f, &ordner(), |a| {
                let v = v.clone();
                haupt(move |h| {
                    let bisher = if let Update::Laedt(_, b) = *h.update.borrow() { b } else { return };
                    if (bisher * 100.0) as u32 != (a * 100.0) as u32 {
                        h.update_melden(Update::Laedt(v.clone(), a));
                    }
                })
            });
            haupt(move |h| match r.clone() {
                Ok(b) => {
                    let v = b.version.clone();
                    h.bereit.replace(Some(b));
                    h.update_melden(Update::Bereit(v));
                    // Updateprobe: Klick auf „Jetzt neu starten“.
                }
                Err(f) => h.update_melden(Update::Fehler(f)),
            });
        });
    }

    /// Nichts läuft, was der Neustart abbräche.
    fn unbeschaeftigt(&self) -> bool {
        !matches!(self.diktat.lage().zustand, Zustand::Aufnahme | Zustand::Erkennt) && self.laedt_modell.get().is_none() && self.laedt_tinyasr.get().is_none() && self.laedt_genau.get().is_none()
    }

    fn update_tauschen(&'static self) {
        if !self.unbeschaeftigt() {
            // Geklickt während eines Diktats: Es geht weiter, sobald der Text dasteht.
            if let Some(v) = self.bereit.borrow().as_ref().map(|b| b.version.clone()) {
                self.update_melden(Update::Wartet(v));
            }
            return spaeter(1.0, move || self.update_tauschen());
        }
        let Some(b) = self.bereit.take() else { return };
        match b.einsetzen() {
            Ok(()) => NSApplication::sharedApplication(self.mtm).terminate(None),
            Err(f) => {
                std::thread::spawn(tausch::aufraeumen);
                self.update_melden(Update::Fehler(f));
            }
        }
    }
}
