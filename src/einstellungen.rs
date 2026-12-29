//! Einstellungen als lesbare JSON-Datei im eigenen Ordner von Vellum 2.
use crate::dateien;
use crate::korrektur::Korrektur;
use crate::schnell::Schnellmodell;
use crate::sprache::Sprache;
use serde::{Deserialize, Deserializer, Serialize};
use std::path::{Path, PathBuf};

pub const AUFBEWAHRUNG: [u32; 5] = [1, 7, 30, 90, 0];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modus {
    Halten,
    Umschalten,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Groesse {
    Klein,
    #[default]
    Mittel,
    Gross,
}

/// Was sich in der Diktatanzeige bewegt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    /// Eine fließende Linie.
    #[default]
    Linie,
    /// Dichte feine Balken.
    Balken,
    /// Mikrofonsymbol, laufende Tonspur und Zeit.
    Mikrofon,
    /// Ein kleiner leuchtender Kreis.
    Kreis,
}

impl Form {
    pub const ALLE: [Self; 4] = [Self::Linie, Self::Balken, Self::Mikrofon, Self::Kreis];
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
    /// Das Modell, das beim Sprechen mitschreibt. Kann es die Sprache nicht, springt Parakeet ein, siehe `schnelles`.
    pub schnell: Schnellmodell,
    /// Am Ende noch einmal mit dem genauen Modell hören.
    pub genau: bool,
    /// „neue Zeile“, „neuer Absatz“ und „lösch das“ ausführen statt hinschreiben.
    pub sprachbefehle: bool,
    /// „äh“ und „ähm“ weglassen.
    pub ohne_fuellwoerter: bool,
    pub anzeige: bool,
    pub form: Form,
    /// Wie matt das Glas der Anzeige ist, von 0 (klar) bis 100 (Milchglas). Bis 2.6 gab es nur diese beiden, unter dem Namen `glas`.
    #[serde(alias = "glas", deserialize_with = "frost")]
    pub frost: u8,
    pub groesse: Groesse,
    /// Symbol im Dock auch dann, wenn das Hauptfenster zu ist.
    pub dock: bool,
    /// Zeigt in der Seitenleiste zusätzlich die Seite „Leistung“.
    pub entwickler: bool,
    /// Einmal täglich still nach einer neuen Fassung suchen.
    pub updates: bool,
    /// Diese Fassung startete hier nicht. Von selbst kommt sie nicht noch einmal.
    pub update_ohne: String,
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
            schnell: Schnellmodell::Parakeet,
            genau: true,
            sprachbefehle: true,
            ohne_fuellwoerter: true,
            anzeige: true,
            form: Form::Linie,
            frost: 100,
            groesse: Groesse::Mittel,
            dock: true,
            entwickler: false,
            updates: true,
            update_ohne: String::new(),
            verlauf: true,
            aufbewahrung: 30,
            korrekturen: Vec::new(),
        }
    }
}

fn frost<'a, D: Deserializer<'a>>(d: D) -> Result<u8, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Wert {
        Zahl(u8),
        Wort(String),
    }
    Ok(match Wert::deserialize(d)? {
        Wert::Zahl(z) => z.min(100),
        Wert::Wort(w) => if w == "klar" { 0 } else { 100 },
    })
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

    /// Das Modell, das beim Sprechen wirklich mitschreibt.
    pub fn schnelles(&self) -> Schnellmodell {
        self.schnell.fuer(self.sprache)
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
        let e = Einstellungen { modus: Modus::Umschalten, sprache: Sprache::Franzoesisch, schnell: Schnellmodell::TinyAsr, form: Form::Kreis, frost: 35, groesse: Groesse::Gross, aufbewahrung: 0, ..Default::default() };
        e.sichern(&o).unwrap();
        assert_eq!(Einstellungen::laden(&o).unwrap(), e);
        std::fs::write(datei(&o), r#"{"live":false,"aufbewahrung":12,"auswahl":true}"#).unwrap();
        let t = Einstellungen::laden(&o).unwrap();
        // Schalter früherer Fassungen, hier der für die Korrektur, stören nicht.
        assert!(!t.live && t.sprache == Sprache::Deutsch && t.schnell == Schnellmodell::Parakeet && t.aufbewahrung == 30 && t.anzeige && t.form == Form::Linie && t.frost == 100 && t.groesse == Groesse::Mittel && t.dock && t.updates && !t.entwickler && t.sprachbefehle && t.ohne_fuellwoerter);
        for (alt, frost) in [("\"klar\"", 0), ("\"milch\"", 100)] {
            std::fs::write(datei(&o), format!(r#"{{"glas":{alt}}}"#)).unwrap();
            assert_eq!(Einstellungen::laden(&o).unwrap().frost, frost);
        }
        std::fs::write(datei(&o), "{").unwrap();
        assert!(Einstellungen::laden(&o).is_err());
        assert_eq!(std::fs::read(o.join("einstellungen.beschaedigt.json")).unwrap(), b"{");
    }
}
