//! Zweites Hören: Am Ende eines Diktats prüft das genaue Modell, was das schnelle geschrieben hat.
use crate::wer::{abstand, normal};

/// Ab diesem Anteil abweichender Wörter gilt die zweite Fassung nicht mehr als dieselbe Aussage. Auf FLEURS weicht sie bei
/// 797 Aufnahmen höchstens zu 46 % ab; mehr entsteht, wenn sich ein Modell verrennt oder eine andere Sprache hört.
const HOECHSTENS: f64 = 0.6;
/// Bei wenigen Wörtern ist der Anteil schnell groß, ohne dass etwas nicht stimmt: Aus ein paar Silben rät das schnelle Modell leicht eine andere
/// Sprache, das genaue kennt sie.
const IMMER: usize = 4;

/// Welche Fassung gilt? Im Zweifel die erste, denn sie steht schon im Text.
pub fn waehlen(schnell: &str, genau: &str) -> bool {
    let (s, g) = (normal(schnell), normal(genau));
    !g.is_empty() && abstand(&s, &g) <= IMMER.max((HOECHSTENS * s.len() as f64) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nimmt_verbesserungen_und_verwirft_erfundenes() {
        assert!(waehlen("Wasser läuft über den Darm.", "Wasser läuft über den Damm."));
        assert!(waehlen("Hallo welum", "Hallo, Vellum."));
        assert!(waehlen("The mark of the", "Dem Markt aus dem"));
        assert!(!waehlen("Wasser läuft über den Darm.", ""));
        assert!(!waehlen("Please send me the report", "Bitte schicken Sie mir den Bericht heute noch zu"));
        assert!(!waehlen("Ja genau", "Ja genau ja genau ja genau ja genau"));
    }
}
