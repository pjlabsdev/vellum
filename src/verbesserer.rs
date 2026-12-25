//! Das Korrekturmodell mit seinen Wortstücken, so wie es trainiert wurde: Aufforderung davor, Endezeichen dahinter.
use crate::auswahl::Verbesserer;
use crate::stuecke::{ENDE, Stuecke};
use crate::t5::T5;
use std::path::Path;

pub const TEILE: [&str; 4] = ["config.json", "tokenizer.json", "encoder_model.onnx", "decoder_model.onnx"];
/// Eine Anfrage hat höchstens 80 Stücke; braucht die Antwort deutlich mehr, ist sie keine Korrektur.
const ANTWORT: usize = 96;
const AUFFORDERUNG: &str = "correct:";

pub struct Korrekturmodell {
    t5: T5,
    stuecke: Stuecke,
    textanfang: usize,
}

pub fn da(ordner: &Path) -> bool {
    TEILE.iter().all(|t| ordner.join(t).is_file())
}

impl Korrekturmodell {
    pub fn laden(ordner: &Path) -> Result<Self, String> {
        let stuecke = Stuecke::laden(&ordner.join("tokenizer.json"))?;
        Ok(Self { textanfang: stuecke.zerlegen(AUFFORDERUNG).len(), stuecke, t5: T5::laden(ordner)? })
    }

    pub fn anfrage(&self, text: &str) -> Vec<u32> {
        let mut ids = self.stuecke.zerlegen(&format!("{AUFFORDERUNG} {text}"));
        ids.push(ENDE);
        ids
    }

    /// Antwort auf eine fertige Anfrage und ob das Modell selbst zu Ende kam.
    pub fn antwort(&self, anfrage: &[u32]) -> Result<(Vec<u32>, bool), String> {
        self.t5.schreiben(anfrage, self.textanfang, ANTWORT)
    }

    pub fn text(&self, ids: &[u32]) -> String {
        self.stuecke.zusammen(ids).unwrap_or_else(|| "(unbekanntes Zeichen)".into())
    }
}

impl Verbesserer for Korrekturmodell {
    fn stuecke(&self, text: &str) -> usize {
        self.anfrage(text).len()
    }

    fn verbessern(&self, text: &str) -> Result<Option<String>, String> {
        let (ids, fertig) = self.antwort(&self.anfrage(text))?;
        Ok(if fertig { self.stuecke.zusammen(&ids) } else { None })
    }
}
