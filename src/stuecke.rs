//! Zerlegt Text in die Wortstücke des Korrekturmodells und setzt sie wieder zusammen. Unter allen Zerlegungen zählt die
//! mit der besten Gesamtbewertung (Unigram). Gierig das längste Stück zu nehmen gäbe andere Stücke als im Training.
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

pub const ENDE: u32 = 1;
const LEER: u32 = 0;
/// Steht in T5 für den Wortanfang.
const STRICH: char = '▁';

#[derive(Deserialize)]
struct Datei {
    model: Modell,
}

#[derive(Deserialize)]
struct Modell {
    r#type: String,
    unk_id: u32,
    vocab: Vec<(String, f32)>,
}

pub struct Stuecke {
    texte: Vec<String>,
    nach: HashMap<String, (u32, f32)>,
    /// Zeichen im längsten Stück.
    laengstes: usize,
    unbekannt: u32,
    unbekannt_wert: f32,
}

impl Stuecke {
    pub fn laden(datei: &Path) -> Result<Self, String> {
        let roh = std::fs::read(datei).map_err(|e| format!("{}: {e}", datei.display()))?;
        Self::aus_json(&roh)
    }

    pub fn aus_json(roh: &[u8]) -> Result<Self, String> {
        let m = serde_json::from_slice::<Datei>(roh).map_err(|e| format!("Wortstücke: {e}"))?.model;
        if m.r#type != "Unigram" || m.vocab.get(ENDE as usize).is_none_or(|v| v.0 != "</s>") {
            return Err("Wortstücke: andere Bauart als erwartet".into());
        }
        // 10 unter dem schlechtesten Stück, wie in SentencePiece.
        let unbekannt_wert = m.vocab.iter().map(|v| v.1).fold(f32::INFINITY, f32::min) - 10.0;
        let laengstes = m.vocab.iter().map(|v| v.0.chars().count()).max().unwrap_or(1);
        // Sonderzeichen wie `</s>` sind Steuerzeichen und kommen nie aus dem Text selbst.
        let echt = |t: &str| !(["<pad>", "</s>", "<unk>"].contains(&t) || t.starts_with("<extra_id_"));
        let nach = m.vocab.iter().enumerate().filter(|(_, v)| echt(&v.0)).map(|(i, v)| (v.0.clone(), (i as u32, v.1))).collect();
        Ok(Self { nach, laengstes, unbekannt: m.unk_id, unbekannt_wert, texte: m.vocab.into_iter().map(|v| v.0).collect() })
    }

    pub fn zerlegen(&self, text: &str) -> Vec<u32> {
        let t: String = std::iter::once(STRICH).chain(text.chars().map(|c| if c == ' ' { STRICH } else { c })).collect();
        let mut grenzen: Vec<usize> = t.char_indices().map(|(i, _)| i).collect();
        grenzen.push(t.len());
        let n = grenzen.len() - 1;
        // Von hinten: bestes Stück ab jeder Stelle und die Bewertung bis zum Ende.
        let mut bestes = vec![(0.0f32, 0u32, 0usize); n + 1];
        for ab in (0..n).rev() {
            let mut b = (self.unbekannt_wert + bestes[ab + 1].0, self.unbekannt, ab + 1);
            for bis in ab + 1..=(ab + self.laengstes).min(n) {
                if let Some(&(id, wert)) = self.nach.get(&t[grenzen[ab]..grenzen[bis]]) && wert + bestes[bis].0 > b.0 {
                    b = (wert + bestes[bis].0, id, bis);
                }
            }
            bestes[ab] = b;
        }
        let (mut aus, mut da) = (Vec::new(), 0);
        while da < n {
            aus.push(bestes[da].1);
            da = bestes[da].2;
        }
        aus
    }

    /// Text aus Stücken. `None`, wenn ein unbekanntes Zeichen dabei ist: Das Modell wirft gelegentlich eines weg, etwa
    /// das „ö“ in „öl“, und dann fehlte dem Text still ein Buchstabe.
    pub fn zusammen(&self, ids: &[u32]) -> Option<String> {
        let mut aus = String::new();
        for &i in ids.iter().filter(|i| **i != ENDE && **i != LEER) {
            if i == self.unbekannt {
                return None;
            }
            aus.push_str(self.texte.get(i as usize)?);
        }
        Some(aus.replace(STRICH, " ").trim().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe() -> Stuecke {
        Stuecke::aus_json(
            r#"{"model":{"type":"Unigram","unk_id":2,"vocab":[["<pad>",0],["</s>",0],["<unk>",0],["▁",-2.0],["▁str",-5.0],["aß",-6.0],["e",-3.0],["straße",-7.0],["▁hallo",-4.0]]}}"#
                .as_bytes(),
        )
        .unwrap()
    }

    #[test]
    fn beste_statt_laengster_zerlegung() {
        let s = probe();
        assert_eq!(s.zerlegen("straße"), [3, 7]);
        assert_eq!(s.zerlegen("hallo straße"), [8, 3, 7]);
        assert_eq!(s.zusammen(&[0, 8, 3, 7, 1]).as_deref(), Some("hallo straße"));
    }

    #[test]
    fn unbekanntes_wird_gemeldet() {
        let s = probe();
        assert_eq!(s.zerlegen("x"), [3, 2]);
        assert_eq!(s.zusammen(&[3, 2, 6]), None);
        // Getippte Steuerzeichen beenden den Text nicht.
        assert!(!s.zerlegen("</s>").contains(&ENDE));
    }
}
