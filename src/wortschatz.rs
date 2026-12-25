//! Wortstücke zurück in Text, bei Cohere auch umgekehrt.
use std::collections::HashMap;
use std::path::Path;

pub struct Wortschatz(Vec<String>);

impl Wortschatz {
    /// Parakeet: `{"0": "<unk>", …}`.
    pub fn parakeet(datei: &Path) -> Result<Self, String> {
        let v: HashMap<String, String> = lesen(datei)?;
        Self::ordnen(v.into_iter().map(|(k, s)| Ok((k.parse::<usize>().map_err(|e| e.to_string())?, s))).collect::<Result<_, String>>()?)
    }

    /// Cohere: `tokenizer.json`, Stücke unter `model.vocab`.
    pub fn cohere(datei: &Path) -> Result<Self, String> {
        let d: Datei = lesen(datei)?;
        Self::ordnen(d.model.vocab.into_iter().map(|(s, i)| (i as usize, s)).collect())
    }

    fn ordnen(paare: Vec<(usize, String)>) -> Result<Self, String> {
        let mut v = vec![String::new(); paare.len()];
        for (i, s) in paare {
            *v.get_mut(i).ok_or("Wortschatz hat Lücken")? = s;
        }
        Ok(Self(v))
    }

    pub fn stueck(&self, id: usize) -> &str {
        self.0.get(id).map_or("", String::as_str)
    }

    /// Zerlegt Text von vorn in die jeweils längsten Stücke. Das Modell selbst zerlegt feiner; um ihm eine Sprache vorzugeben, reicht es.
    pub fn grob_zerlegen(&self, text: &str) -> Vec<u32> {
        let ganz = format!("▁{}", text.replace(' ', "▁"));
        let (mut rest, mut ids) = (ganz.as_str(), Vec::new());
        while let Some(c) = rest.chars().next() {
            let laengstes = self.0.iter().enumerate().filter(|(_, s)| !s.is_empty() && rest.starts_with(s.as_str())).max_by_key(|(_, s)| s.len());
            ids.extend(laengstes.map(|(i, _)| i as u32));
            rest = &rest[laengstes.map_or(c.len_utf8(), |(_, s)| s.len())..];
        }
        ids
    }

    pub fn beginnt_wort(&self, id: u32) -> bool {
        self.0.get(id as usize).is_some_and(|s| s.starts_with(['▁', ' ']))
    }

    pub fn text(&self, ids: impl IntoIterator<Item = u32>) -> String {
        let mut bytes = Vec::new();
        for id in ids {
            let Some(s) = self.0.get(id as usize) else { continue };
            if let Some(b) = s.strip_prefix("<0x").and_then(|r| r.strip_suffix('>')).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                bytes.push(b);
            } else if !(s.starts_with('<') && s.ends_with('>') && s.len() > 2) {
                bytes.extend_from_slice(s.replace('▁', " ").as_bytes());
            }
        }
        String::from_utf8_lossy(&bytes).trim().to_string()
    }
}

/// Zerlegt Text in die Stücke von Cohere (BPE): Aus einzelnen Zeichen werden so lange Nachbarn zusammengefügt, wie es die Liste
/// im Paket vorgibt, die wichtigsten zuerst.
pub struct Zerleger {
    nach: HashMap<String, u32>,
    /// Zwei Stücke zu Rang und Ergebnis.
    paare: HashMap<(u32, u32), (u32, u32)>,
}

impl Zerleger {
    pub fn laden(datei: &Path) -> Result<Self, String> {
        lesen::<Datei>(datei)?.model.zerleger()
    }

    pub fn zerlegen(&self, text: &str) -> Vec<u32> {
        let mut ids: Vec<u32> = Vec::new();
        for c in std::iter::once('▁').chain(text.trim().chars().map(|c| if c == ' ' { '▁' } else { c })) {
            match self.nach.get(c.encode_utf8(&mut [0; 4])) {
                Some(&i) => ids.push(i),
                // Kein eigenes Stück: die einzelnen Bytes.
                None => ids.extend(c.to_string().bytes().filter_map(|b| self.nach.get(&format!("<0x{b:02X}>")))),
            }
        }
        while let Some((_, i, neu)) = ids.windows(2).enumerate().filter_map(|(i, p)| self.paare.get(&(p[0], p[1])).map(|&(rang, neu)| (rang, i, neu))).min() {
            ids[i] = neu;
            ids.remove(i + 1);
        }
        ids
    }
}

#[derive(serde::Deserialize)]
struct Datei {
    model: Modell,
}

#[derive(serde::Deserialize)]
struct Modell {
    vocab: HashMap<String, u32>,
    merges: Vec<(String, String)>,
}

impl Modell {
    fn zerleger(self) -> Result<Zerleger, String> {
        let id = |s: &str| self.vocab.get(s).copied().ok_or_else(|| format!("Wortstück {s} fehlt"));
        let paare = self.merges.iter().zip(0..).map(|((a, b), rang)| Ok(((id(a)?, id(b)?), (rang, id(&format!("{a}{b}"))?)))).collect::<Result<_, String>>()?;
        Ok(Zerleger { nach: self.vocab, paare })
    }
}

fn lesen<T: serde::de::DeserializeOwned>(datei: &Path) -> Result<T, String> {
    let roh = std::fs::read(datei).map_err(|e| format!("{}: {e}", datei.display()))?;
    serde_json::from_slice(&roh).map_err(|e| format!("{}: {e}", datei.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zerlegt_nach_rang() {
        let m = serde_json::from_str::<Modell>(r#"{"vocab":{"▁":0,"a":1,"b":2,"c":3,"bc":4,"▁a":5,"▁abc":6,"ab":7,"<0xC3>":8,"<0xB6>":9},"merges":[["b","c"],["a","b"],["▁","a"],["▁a","bc"]]}"#).unwrap();
        let z = m.zerleger().unwrap();
        assert_eq!(z.zerlegen("abc ab"), [6, 0, 7]);
        assert_eq!(z.zerlegen("ö"), [0, 8, 9]);
    }

    #[test]
    fn fuegt_stuecke_zusammen() {
        let w = Wortschatz(["<unk>", "▁Gr", "<0xC3>", "<0xBC>", "ße", ".", "<|de|>", "<"].map(String::from).to_vec());
        assert_eq!(w.text([6, 1, 2, 3, 4, 5, 99]), "Grüße.");
        assert_eq!(w.text([7]), "<");
        assert_eq!(w.grob_zerlegen("Größe."), [1, 4, 5]);
    }
}
