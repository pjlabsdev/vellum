//! Der Text eines laufenden Diktats: vorn, was das genaue Modell in einer Sprechpause schon festgelegt hat, dahinter, was das schnelle
//! seitdem mitschreibt. Am Ende hört das genaue Modell trotzdem alles im Zusammenhang; hier geht es nur darum, wann der Text dasteht.
use crate::fortlaufend::Fortlaufend;
use crate::stabil::Stabil;

/// Kürzer ist nach der Pause noch nichts zu verstehen.
const ZU_KURZ: usize = 4800;

#[derive(Default)]
pub struct Mitschrift {
    schnell: Fortlaufend,
    stabil: Stabil,
    /// Bis wohin das genaue Modell gehört hat, und sein Text.
    bis: usize,
    fest: String,
    rest: String,
}

fn verbinden(a: &str, b: &str) -> String {
    [a.trim(), b.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}

impl Mitschrift {
    /// Hört mit dem schnellen Modell, was seit dem Festgelegten dazukam. `samples` ist immer die ganze Aufnahme bis jetzt.
    pub fn hoeren(&mut self, samples: &[f32], fenster: usize, stueck: impl FnMut(&[f32]) -> Result<String, String>, korrigieren: impl Fn(&str) -> String) -> Result<(), String> {
        let rest = &samples[self.bis.min(samples.len())..];
        if self.bis == 0 || rest.len() >= ZU_KURZ {
            self.rest = korrigieren(&self.schnell.text(rest, fenster, stueck)?);
        }
        Ok(())
    }

    pub fn text(&self) -> String {
        verbinden(&self.fest, &self.rest)
    }

    /// Neuer Text zum Anzeigen, siehe `Stabil::neu`.
    pub fn anzeige(&mut self, frisch: usize, vorn: bool) -> Option<String> {
        self.stabil.neu(&self.rest, frisch, vorn).map(|t| verbinden(&self.fest, &t))
    }

    /// Das genaue Modell hat alles bis `bis` gehört.
    pub fn festlegen(&mut self, bis: usize, text: String) {
        *self = Self { bis, fest: text, ..Self::default() };
    }

    pub fn bis(&self) -> usize {
        self.bis
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schreibt_hinter_dem_festgelegten_weiter() {
        let mut m = Mitschrift::default();
        let gleich = |t: &str| t.to_string();
        m.hoeren(&[0.0; 9000], 48_000, |s| Ok(format!("Wasser über den Darm {}", s.len())), gleich).unwrap();
        assert_eq!(m.anzeige(0, true), None);
        assert_eq!(m.anzeige(0, true).as_deref(), Some("Wasser über den Darm 9000"));
        m.festlegen(9000, "Wasser über den Damm.".into());
        // Gleich nach der Pause gibt es noch nichts zu hören.
        m.hoeren(&[0.0; 9100], 48_000, |_| panic!("zu früh"), gleich).unwrap();
        assert_eq!((m.text().as_str(), m.anzeige(0, true)), ("Wasser über den Damm.", None));
        m.hoeren(&[0.0; 15_000], 48_000, |s| Ok(format!(" Und {}", s.len())), gleich).unwrap();
        assert_eq!(m.anzeige(0, true), None);
        assert_eq!(m.anzeige(0, true).as_deref(), Some("Wasser über den Damm. Und 6000"));
        assert_eq!(m.text(), "Wasser über den Damm. Und 6000");
    }
}
