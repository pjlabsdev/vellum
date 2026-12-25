//! Einstellungen als lesbare JSON-Datei im eigenen Ordner von Vellum 2.
use crate::dateien;
use crate::korrektur::Korrektur;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const AUFBEWAHRUNG: [u32; 5] = [1, 7, 30, 90, 0];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modus {
    Halten,
    Umschalten,
}

/// Tastencode nach Ort auf der Tastatur und die Zusatztasten (Bits von `NSEventModifierFlags`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kombination {
    pub taste: u16,
    pub zusatz: u64,
}

pub const UMSCHALT: u64 = 1 << 17;
pub const STEUERUNG: u64 = 1 << 18;
pub const WAHL: u64 = 1 << 19;
pub const BEFEHL: u64 = 1 << 20;
pub const ZUSATZ: u64 = UMSCHALT | STEUERUNG | WAHL | BEFEHL;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Einstellungen {
    pub kombination: Kombination,
    pub modus: Modus,
    pub live: bool,
    /// Am Ende noch einmal mit dem genauen Modell hören.
    pub genau: bool,
    /// „neue Zeile“, „neuer Absatz“ und „lösch das“ ausführen statt hinschreiben.
    pub sprachbefehle: bool,
    /// „äh“ und „ähm“ weglassen.
    pub ohne_fuellwoerter: bool,
    pub anzeige: bool,
    /// Symbol im Dock auch dann, wenn das Hauptfenster zu ist.
    pub dock: bool,
    pub verlauf: bool,
    pub aufbewahrung: u32,
    pub korrekturen: Vec<Korrektur>,
    /// Markierten Text auf Tastendruck korrigieren.
    pub auswahl: bool,
    pub auswahl_kombination: Kombination,
}

impl Default for Einstellungen {
    fn default() -> Self {
        Self {
            kombination: Kombination { taste: 6, zusatz: WAHL },
            modus: Modus::Halten,
            live: true,
            genau: true,
            sprachbefehle: true,
            ohne_fuellwoerter: true,
            anzeige: true,
            dock: true,
            verlauf: true,
            aufbewahrung: 30,
            korrekturen: Vec::new(),
            auswahl: true,
            auswahl_kombination: Kombination { taste: 6, zusatz: WAHL | UMSCHALT },
        }
    }
}

fn datei(ordner: &Path) -> PathBuf {
    ordner.join("einstellungen.json")
}

impl Einstellungen {
    /// Eine beschädigte Datei ist ein Fehler und wird nicht still durch Vorgaben ersetzt.
    pub fn laden(ordner: &Path) -> Result<Self, String> {
        let Some(roh) = dateien::lesen(&datei(ordner))? else { return Ok(Self::default()) };
        let mut e: Self = serde_json::from_slice(&roh).map_err(|e| format!("Einstellungen unlesbar: {e}"))?;
        if !AUFBEWAHRUNG.contains(&e.aufbewahrung) {
            e.aufbewahrung = 30;
        }
        e.kombination.zusatz &= ZUSATZ;
        e.auswahl_kombination.zusatz &= ZUSATZ;
        // Eine Kombination kann nicht beides auslösen; das Diktat geht vor.
        e.auswahl &= e.auswahl_kombination != e.kombination;
        Ok(e)
    }

    /// Kombination der Korrektur, wenn sie eingeschaltet ist.
    pub fn korrekturtaste(&self) -> Option<Kombination> {
        self.auswahl.then_some(self.auswahl_kombination)
    }

    pub fn sichern(&self, ordner: &Path) -> Result<(), String> {
        dateien::schreiben(&datei(ordner), &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck_und_beschaedigt() {
        let o = dateien::testordner("einstellungen");
        assert_eq!(Einstellungen::laden(&o).unwrap(), Einstellungen::default());
        let e = Einstellungen { modus: Modus::Umschalten, aufbewahrung: 0, ..Default::default() };
        e.sichern(&o).unwrap();
        assert_eq!(Einstellungen::laden(&o).unwrap(), e);
        std::fs::write(datei(&o), r#"{"live":false,"aufbewahrung":12}"#).unwrap();
        let t = Einstellungen::laden(&o).unwrap();
        assert!(!t.live && t.aufbewahrung == 30 && t.anzeige && t.dock && t.sprachbefehle && t.ohne_fuellwoerter);
        std::fs::write(datei(&o), "{").unwrap();
        assert!(Einstellungen::laden(&o).is_err());
    }
}
