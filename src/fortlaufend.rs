//! Erkennt eine wachsende Aufnahme, ohne abgeschlossene Stücke noch einmal zu rechnen. Die Schnittstellen hängen nur
//! von schon Gehörtem ab, deshalb steht am Ende derselbe Text wie bei einer Erkennung am Stück.
use crate::schnitt::teilen;

#[derive(Default)]
pub struct Fortlaufend {
    ab: usize,
    fertig: Vec<String>,
}

impl Fortlaufend {
    /// `samples` ist immer die ganze Aufnahme bis jetzt.
    pub fn text(&mut self, samples: &[f32], fenster: usize, mut stueck: impl FnMut(&[f32]) -> Result<String, String>) -> Result<String, String> {
        let rest = &samples[self.ab.min(samples.len())..];
        let teile = teilen(rest, fenster);
        let (letztes, volle) = teile.split_last().expect("mindestens ein Stück");
        for t in volle {
            let text = stueck(&rest[t.clone()])?;
            self.ab += t.len();
            self.fertig.push(text);
        }
        let offen = stueck(&rest[letztes.clone()])?;
        let alle = self.fertig.iter().map(String::as_str).chain([offen.as_str()]);
        Ok(alle.map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wachsend_gleich_wie_am_stueck_und_ohne_wiederholung() {
        let ton: Vec<f32> = (0..200_000).map(|i| ((i * 7919) % 1000) as f32 / 1000.0 * ((i / 3000 % 3) as f32)).collect();
        let lesen = |s: &[f32]| Ok(format!("{}:{:.3}", s.len(), s.iter().map(|x| *x as f64).sum::<f64>()));
        let am_stueck = Fortlaufend::default().text(&ton, 48_000, lesen).unwrap();
        let mut f = Fortlaufend::default();
        let (mut gerechnet, mut letzter) = (0, String::new());
        for bis in (8000..=ton.len()).step_by(8000) {
            letzter = f.text(&ton[..bis], 48_000, |s| {
                gerechnet += s.len();
                lesen(s)
            }).unwrap();
        }
        assert_eq!(letzter, am_stueck);
        assert!(gerechnet < ton.len() / 8000 * 72_000, "{gerechnet}");
    }
}
