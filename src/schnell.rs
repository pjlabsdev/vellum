//! Welches Modell beim Sprechen mitschreibt, und was es dabei gehört hat.
use crate::sprache::Sprache;
use serde::{Deserialize, Serialize};

/// Was in einem Stück Aufnahme zu hören war.
pub struct Gehoert {
    pub text: String,
    /// Das Ende jedes Worts in Sekunden, bei Parakeet auf einen Rahmen (80 ms) genau.
    pub enden: Vec<f64>,
    /// So viele Wörter vorn stehen fest genug, um sie schon beim Sprechen zu zeigen.
    pub sicher: usize,
    /// Wie gewiss sich das Modell bei jedem Wort war, 0 bis 1.
    pub gewiss: Vec<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Schnellmodell {
    #[default]
    Parakeet,
    TinyAsr,
}

impl Schnellmodell {
    pub const ALLE: [Self; 2] = [Self::Parakeet, Self::TinyAsr];

    pub fn name(self) -> &'static str {
        match self {
            Self::Parakeet => "Parakeet Ultra",
            Self::TinyAsr => "TinyASR",
        }
    }

    /// Was zu laden ist.
    pub fn groesse(self) -> &'static str {
        match self {
            Self::Parakeet => "632 MB",
            Self::TinyAsr => "34 MB",
        }
    }

    /// Das Modell für diese Sprache: das gewählte, oder Parakeet, wenn es sie nicht kann.
    pub fn fuer(self, sprache: Sprache) -> Self {
        if self == Self::TinyAsr && crate::tinyasr::kennung(sprache).is_none() { Self::Parakeet } else { self }
    }
}

#[cfg(target_os = "macos")]
pub use laden::Schnell;

#[cfg(target_os = "macos")]
mod laden {
    use super::*;
    use crate::coreml::Einheit;
    use crate::parakeet::{self, Parakeet};
    use crate::tinyasr::{self, TinyAsr};
    use std::path::Path;

    /// Ein geladenes schnelles Modell, gleich welches.
    pub enum Schnell {
        Parakeet(Box<Parakeet>),
        TinyAsr(Box<TinyAsr>),
    }

    impl Schnell {
        pub fn laden(art: Schnellmodell, ordner: &Path) -> Result<Self, String> {
            Ok(match art {
                Schnellmodell::Parakeet => Self::Parakeet(Box::new(Parakeet::laden(ordner, Einheit::CpuUndNeuralEngine)?)),
                Schnellmodell::TinyAsr => Self::TinyAsr(Box::new(TinyAsr::laden(ordner)?)),
            })
        }

        pub fn sprache_setzen(&mut self, sprache: Sprache) {
            match self {
                Self::Parakeet(p) => p.sprache_setzen(sprache),
                Self::TinyAsr(t) => t.sprache_setzen(sprache),
            }
        }

        pub fn erkennen(&mut self, samples: &[f32]) -> Result<String, String> {
            match self {
                Self::Parakeet(p) => p.erkennen(samples),
                Self::TinyAsr(t) => t.mit_zeiten(samples).map(|g| g.text),
            }
        }

        /// Hört ein Stück von höchstens `parakeet::FENSTER`.
        pub fn mit_zeiten(&mut self, samples: &[f32]) -> Result<Gehoert, String> {
            match self {
                Self::Parakeet(p) => p.mit_zeiten(samples),
                Self::TinyAsr(t) => t.mit_zeiten(samples),
            }
        }

        /// Richtet ein, was beim ersten Diktat sonst Sekunden dauerte. TinyASR rechnet auf dem Prozessor und braucht das nicht.
        pub fn einrichten(&mut self) {
            if let Self::Parakeet(p) = self {
                p.einrichten();
            }
        }

        /// Nach einem Diktat bleibt nichts davon im Speicher. TinyASR behält von selbst nichts.
        pub fn vergessen(&mut self) {
            if let Self::Parakeet(p) = self {
                p.vergessen();
            }
        }

        pub fn ruhen(&mut self) {
            if let Self::Parakeet(p) = self {
                p.ruhen();
            }
        }

        pub fn fenster(&self) -> Option<usize> {
            match self {
                Self::Parakeet(p) => p.fenster(),
                Self::TinyAsr(_) => Some(parakeet::FENSTER / 16_000),
            }
        }

        /// So oft so lange wie der letzte Durchgang soll das Modell danach ruhen.
        pub fn musse(&self) -> u32 {
            match self {
                Self::Parakeet(_) => 0,
                Self::TinyAsr(_) => tinyasr::MUSSE,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn andere_sprachen_schreibt_parakeet() {
        use Schnellmodell::*;
        assert_eq!([Sprache::Deutsch, Sprache::Franzoesisch, Sprache::Englisch, Sprache::Automatisch].map(|s| TinyAsr.fuer(s)), [TinyAsr, TinyAsr, Parakeet, Parakeet]);
        assert!(Sprache::ALLE.iter().all(|s| Parakeet.fuer(*s) == Parakeet));
    }
}
