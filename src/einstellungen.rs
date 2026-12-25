//! Einstellungen als lesbare JSON-Datei im eigenen Ordner von Vellum 2.
use crate::dateien;
use crate::korrektur::Korrektur;
use crate::sprache::Sprache;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const AUFBEWAHRUNG: [u32; 5] = [1, 7, 30, 90, 0];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modus {
    Halten,
    Umschalten,
}

/// Woraus die kleine Diktatanzeige ist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glas {
    #[default]
    Milch,
    /// Durchsichtig: Der Untergrund bleibt zu erkennen.
    Klar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Groesse {
    Klein,
    #[default]
    Mittel,
    Gross,
}

impl Groesse {
    pub const ALLE: [Self; 3] = [Self::Klein, Self::Mittel, Self::Gross];

    /// Maßstab der Anzeige; die Höhen bleiben gerade Zahlen, damit die Kanten scharf sind.
    pub fn mass(self) -> f64 {
        match self {
            Self::Klein => 0.8,
            Self::Mittel => 1.0,
            Self::Gross => 1.35,
        }
    }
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
    pub sprache: Sprache,
    pub live: bool,
    /// Am Ende noch einmal mit dem genauen Modell hören.
    pub genau: bool,
    /// „neue Zeile“, „neuer Absatz“ und „lösch das“ ausführen statt hinschreiben.
    pub sprachbefehle: bool,
    /// „äh“ und „ähm“ weglassen.
    pub ohne_fuellwoerter: bool,
    pub anzeige: bool,
    pub glas: Glas,
    pub groesse: Groesse,
    /// Symbol im Dock auch dann, wenn das Hauptfenster zu ist.
    pub dock: bool,
    pub verlauf: bool,
    pub aufbewahrung: u32,
    pub korrekturen: Vec<Korrektur>,
}

impl Default for Einstellungen {
    fn default() -> Self {
        Self {
            kombination: Kombination { taste: 6, zusatz: WAHL },
            modus: Modus::Halten,
            sprache: Sprache::Deutsch,
            live: true,
            genau: true,
            sprachbefehle: true,
            ohne_fuellwoerter: true,
            anzeige: true,
            glas: Glas::Milch,
            groesse: Groesse::Mittel,
            dock: true,
            verlauf: true,
            aufbewahrung: 30,
            korrekturen: Vec::new(),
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
        let mut e: Self = serde_json::from_slice(&roh).map_err(|e| {
            // Die nächste Änderung schreibt die Datei neu. Das Wörterbuch darin soll dann nicht verloren sein.
            let _ = dateien::schreiben(&ordner.join("einstellungen.beschaedigt.json"), &roh);
            format!("Einstellungen unlesbar: {e}")
        })?;
        if !AUFBEWAHRUNG.contains(&e.aufbewahrung) {
            e.aufbewahrung = 30;
        }
        e.kombination.zusatz &= ZUSATZ;
        Ok(e)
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
        let e = Einstellungen { modus: Modus::Umschalten, sprache: Sprache::Franzoesisch, glas: Glas::Klar, groesse: Groesse::Gross, aufbewahrung: 0, ..Default::default() };
        e.sichern(&o).unwrap();
        assert_eq!(Einstellungen::laden(&o).unwrap(), e);
        std::fs::write(datei(&o), r#"{"live":false,"aufbewahrung":12,"auswahl":true}"#).unwrap();
        let t = Einstellungen::laden(&o).unwrap();
        // Schalter früherer Fassungen, hier der für die Korrektur, stören nicht.
        assert!(!t.live && t.sprache == Sprache::Deutsch && t.aufbewahrung == 30 && t.anzeige && t.glas == Glas::Milch && t.groesse == Groesse::Mittel && t.dock && t.sprachbefehle && t.ohne_fuellwoerter);
        std::fs::write(datei(&o), "{").unwrap();
        assert!(Einstellungen::laden(&o).is_err());
        assert_eq!(std::fs::read(o.join("einstellungen.beschaedigt.json")).unwrap(), b"{");
    }
}
