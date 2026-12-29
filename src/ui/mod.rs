//! Oberfläche nach dem Vorbild des Studio Monitor: Systemschrift, SF Symbols, native Steuerelemente, flache Kacheln, die Akzentfarbe des Systems.
pub mod affe;
pub mod app;
pub mod bausteine;
pub mod bilder;
pub mod eigenprobe;
pub mod fenster;
pub mod film;
pub mod glasprobe;
pub mod flaeche;
pub mod hud;
pub mod kurve;
pub mod leiste;
pub mod leistung;
pub mod platzprobe;
pub mod popover;
pub mod schau;
pub mod seiten;
pub mod updatefenster;

use crate::einstellungen::{Form, Groesse, Modus};
use crate::leistung::{Modelllage, Probe};
use crate::schnell::Schnellmodell;
use crate::sprache::Sprache;
use std::rc::Rc;

/// Alles, was ein Klick auslösen kann. Die Ansichten kennen nur das, nicht den Ablauf dahinter.
#[derive(Clone, Debug, PartialEq)]
pub enum Aktion {
    StartStopp,
    Aktiv(bool),
    Modus(Modus),
    Kopieren(String),
    Seite(Seite),
    /// Zur vorigen Seite oder wieder vor.
    Zurueck,
    Vor,
    /// Setzt die Schreibmarke in die Suche der Seitenleiste.
    Suchen,
    /// In der Suche der Seitenleiste steht etwas anderes.
    Gesucht,
    Beenden,
    Mikrofon,
    Bedienungshilfen,
    /// Lädt ein schnelles Modell.
    ModellHolen(Schnellmodell),
    /// Dieses Modell soll mitschreiben. Fehlt es noch, wird es erst geladen.
    Schnell(Schnellmodell),
    KombinationAufnehmen,
    Genau(bool),
    GenauesModellHolen,
    Live(bool),
    Sprache(Sprache),
    Sprachbefehle(bool),
    OhneFuellwoerter(bool),
    Anzeige(bool),
    Form(Form),
    /// Wie matt das Glas ist, und ob der Regler losgelassen wurde.
    Frost(u8, bool),
    Groesse(Groesse),
    Anmeldung(bool),
    VerlaufFuehren(bool),
    Aufbewahrung(u32),
    VerlaufLoeschen,
    /// Suchwort im Verlauf.
    Suche(String),
    Dock(bool),
    Entwickler(bool),
    Updates(bool),
    /// Sucht und zeigt dabei das Fenster „Updates“.
    UpdateSuchen,
    UpdateZeigen,
    UpdateFensterZu,
    /// Lädt die gefundene Fassung oder startet mit der bereitgelegten neu.
    UpdateEinsetzen,
    /// Öffnet im Browser, was in dieser Version neu ist.
    Neuigkeiten(String),
    /// Holt zurück, was zuletzt gelöscht wurde.
    Rueckgaengig,
    ModellLoeschen(Modell),
    /// Zeigt den Ordner mit Modellen, Verlauf und Einstellungen im Finder.
    OrdnerZeigen,
    EintragLoeschen(String),
    KorrekturNeu(String, String),
    KorrekturWeg(String),
    /// Wörterbuch als CSV-Tabelle sichern oder um die Einträge einer solchen ergänzen.
    WoerterbuchAusgeben,
    WoerterbuchEinlesen,
}

/// Welche Seite das Hauptfenster gerade zeigt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Seite {
    #[default]
    Uebersicht,
    Diktat,
    Pille,
    Verlauf,
    Woerterbuch,
    Modelle,
    Allgemein,
    /// Nur im Entwicklermodus.
    Leistung,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modell {
    Sofort(Schnellmodell),
    Genau,
}

/// Das zuletzt Gelöschte. Seine Zeile bietet „Rückgängig“ an, bis die Seite wechselt.
#[derive(Clone, Debug, PartialEq)]
pub enum Geloescht {
    Diktat(crate::verlauf::Eintrag),
    /// Mit dem Platz in der Liste.
    Wort(usize, crate::korrektur::Korrektur),
}

pub type Tun = Rc<dyn Fn(Aktion)>;

/// Was die Ansichten über den Zustand des Programms wissen müssen.
#[derive(Clone)]
pub struct Stand {
    pub seite: Seite,
    /// Version und Baunummer, zum Beispiel „2.1.0 (20261224.2110)“.
    pub fassung: String,
    /// Suchwort im Verlauf, leer für alles.
    pub suche: String,
    /// Nur für die Seite „Verlauf“ geladen, sonst leer.
    pub eintraege: Result<Vec<crate::verlauf::Eintrag>, String>,
    pub lage: crate::mac::diktat::Lage,
    pub e: crate::einstellungen::Einstellungen,
    pub aktiv: bool,
    pub kombination: String,
    pub nimmt_kombination_auf: bool,
    pub mikrofon: crate::mac::aufnahme::Freigabe,
    pub bedienungshilfen: bool,
    pub anmeldung: bool,
    /// Welche schnellen Modelle auf dem Mac liegen, in der Reihenfolge von `Schnellmodell::ALLE`.
    pub schnelle_da: [bool; 2],
    /// Wie weit das Laden der schnellen Modelle ist.
    pub laedt_schnelle: [Option<f64>; 2],
    pub genaues_modell: bool,
    pub laedt_genaues_modell: Option<f64>,
    /// Nur für die Seite „Leistung“ gefüllt, das Neueste zuletzt.
    pub proben: Vec<Probe>,
    /// Lage des schnellen und des genauen Modells.
    pub modelle: [Modelllage; 2],
    pub update: crate::update::Update,
    /// Wann GitHub zuletzt geantwortet hat, 0 für noch nie seit dem Start.
    pub nachgesehen: f64,
    pub geloescht: Option<Geloescht>,
    /// Hinweis, der nicht vom Diktat kommt, etwa vom Speichern der Einstellungen.
    pub meldung: Option<String>,
}

impl Stand {
    /// Wie weit das Modell geladen ist, das mitschreiben soll.
    pub fn laedt_modell(&self) -> Option<f64> {
        self.laedt_schnelle[self.e.schnelles() as usize]
    }

    /// Alle Modelle, die gerade geladen werden.
    pub fn downloads(&self) -> impl Iterator<Item = (&'static str, &'static str, f64)> {
        let schnelle = Schnellmodell::ALLE.into_iter().zip(self.laedt_schnelle).map(|(m, a)| (m.name(), m.groesse(), a));
        schnelle.chain([("Genaues Modell", "1,7 GB", self.laedt_genaues_modell)]).filter_map(|(name, groesse, a)| Some((name, groesse, a?)))
    }
}
