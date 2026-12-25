//! Oberfläche nach dem Vorbild von TorBar: Systemschrift, SF Symbols, native Steuerelemente, Violett als einzige eigene Farbe.
pub mod app;
pub mod bausteine;
pub mod bilder;
pub mod fenster;
pub mod film;
pub mod flaeche;
pub mod hud;
pub mod kurve;
pub mod popover;
pub mod seiten;

use crate::einstellungen::Modus;
use std::rc::Rc;

/// Alles, was ein Klick auslösen kann. Die Ansichten kennen nur das, nicht den Ablauf dahinter.
#[derive(Clone, Debug, PartialEq)]
pub enum Aktion {
    StartStopp,
    Aktiv(bool),
    Modus(Modus),
    Kopieren(String),
    Seite(Seite),
    Beenden,
    Mikrofon,
    Bedienungshilfen,
    ModellHolen,
    KombinationAufnehmen(Wofuer),
    Auswahl(bool),
    KorrekturmodellHolen,
    Genau(bool),
    GenauesModellHolen,
    Live(bool),
    Sprachbefehle(bool),
    OhneFuellwoerter(bool),
    Anzeige(bool),
    Anmeldung(bool),
    VerlaufFuehren(bool),
    Aufbewahrung(u32),
    VerlaufLoeschen,
    /// Suchwort im Verlauf.
    Suche(String),
    Dock(bool),
    ModellLoeschen(Modell),
    /// Zeigt den Ordner mit Modellen, Verlauf und Einstellungen im Finder.
    OrdnerZeigen,
    EintragLoeschen(String),
    KorrekturNeu(String, String),
    KorrekturWeg(String),
}

/// Welche Seite das Hauptfenster gerade zeigt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Seite {
    #[default]
    Uebersicht,
    Diktat,
    Verlauf,
    Woerterbuch,
    Korrektur,
    Modelle,
    Allgemein,
}

/// Modelle, die sich wieder löschen lassen. Ohne das schnelle geht kein Diktat, deshalb fehlt es hier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modell {
    Genau,
    Korrektur,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wofuer {
    Diktat,
    Auswahl,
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
    pub auswahl_kombination: String,
    pub nimmt_kombination_auf: Option<Wofuer>,
    pub mikrofon: crate::mac::aufnahme::Freigabe,
    pub bedienungshilfen: bool,
    pub anmeldung: bool,
    pub laedt_modell: Option<f64>,
    pub korrekturmodell: bool,
    /// Es liegt im eigenen Ordner und wird nicht nur von Vellum 1 mitgelesen.
    pub korrekturmodell_eigen: bool,
    pub laedt_korrekturmodell: Option<f64>,
    pub genaues_modell: bool,
    pub laedt_genaues_modell: Option<f64>,
    /// Hinweis, der nicht vom Diktat kommt, etwa vom Speichern der Einstellungen.
    pub meldung: Option<String>,
}
