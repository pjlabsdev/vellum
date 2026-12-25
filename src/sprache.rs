//! Die Sprache, in der diktiert wird. Hört das schnelle Modell nur einen Augenblick Ton, rät es sonst auch die Sprache und schreibt
//! „The mark of the“, wo „dem Markt aus dem“ gemeint ist.
use serde::{Deserialize, Serialize};

/// Nur Sprachen, die beide Modelle können.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sprache {
    #[default]
    Deutsch,
    Englisch,
    Franzoesisch,
    Italienisch,
    Spanisch,
    Portugiesisch,
    Niederlaendisch,
    Polnisch,
    Griechisch,
    Automatisch,
}

use Sprache::*;

/// Für alle lateinisch geschriebenen Sprachen dieselben Zeichen, damit Namen wie „Šimić“ überall gehen. Hier beginnt danach die Lautschrift.
const LATEINISCH_BIS: char = '\u{250}';

impl Sprache {
    pub const ALLE: [Self; 10] = [Deutsch, Englisch, Franzoesisch, Italienisch, Spanisch, Portugiesisch, Niederlaendisch, Polnisch, Griechisch, Automatisch];

    pub fn name(self) -> &'static str {
        match self {
            Deutsch => "Deutsch",
            Englisch => "Englisch",
            Franzoesisch => "Französisch",
            Italienisch => "Italienisch",
            Spanisch => "Spanisch",
            Portugiesisch => "Portugiesisch",
            Niederlaendisch => "Niederländisch",
            Polnisch => "Polnisch",
            Griechisch => "Griechisch",
            Automatisch => "Automatisch",
        }
    }

    /// Die Kennung im Vorspann von Cohere Transcribe 2, aus dessen `cohere_v2.json`.
    pub fn cohere(self) -> u32 {
        match self {
            Deutsch => 76,
            Englisch => 62,
            Franzoesisch => 69,
            Italienisch => 97,
            Spanisch => 169,
            Portugiesisch => 149,
            Niederlaendisch => 60,
            Polnisch => 148,
            Griechisch => 77,
            Automatisch => 21,
        }
    }

    /// Ein Satz, den das schnelle Modell sich vorher geschrieben denkt. Dann erwartet es, dass es in derselben Sprache weitergeht.
    pub fn vorsatz(self) -> Option<&'static str> {
        Some(match self {
            Deutsch => "Das ist ein Satz.",
            Englisch => "This is a sentence.",
            Franzoesisch => "C'est une phrase.",
            Italienisch => "Questa è una frase.",
            Spanisch => "Esta es una frase.",
            Portugiesisch => "Esta é uma frase.",
            Niederlaendisch => "Dit is een zin.",
            Polnisch => "To jest zdanie.",
            Griechisch => "Αυτή είναι μια πρόταση.",
            Automatisch => return None,
        })
    }

    /// Kann dieses Wortstück in der Sprache vorkommen? Lateinische Buchstaben immer, denn Namen und Fremdwörter gibt es überall.
    pub fn erlaubt(self, stueck: &str) -> bool {
        self == Automatisch || stueck.chars().all(|c| !c.is_alphabetic() || c < LATEINISCH_BIS || self == Griechisch && matches!(c, '\u{370}'..='\u{3ff}' | '\u{1f00}'..='\u{1fff}'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laesst_nur_die_eigene_schrift_zu() {
        assert!(["▁Grüße", "▁Šimić", "—", "3", "<0xC3>", "▁"].iter().all(|s| Deutsch.erlaubt(s)));
        assert!(!Deutsch.erlaubt("▁Да") && !Deutsch.erlaubt("ναι") && !Griechisch.erlaubt("▁Да"));
        assert!(Griechisch.erlaubt("ναι") && Griechisch.erlaubt("▁Mac") && Automatisch.erlaubt("▁Да"));
        assert!(Sprache::ALLE.iter().all(|s| s.vorsatz().is_none_or(|v| s.erlaubt(v))));
    }
}
