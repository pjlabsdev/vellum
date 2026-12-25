//! Cohere Transcribe 2 Nano: Klangteil in vier Stücken auf der Neural Engine, Fenster von 5, 15 oder 35 s, danach
//! ein Wortteil, der Stück für Stück schreibt. Die große Fassung hat denselben Aufbau, aber einen Klangteil am Stück, der
//! nur das Fenster von 35 s kennt und auf der Grafikeinheit läuft.
use crate::algebra::groesster;
use crate::coreml::{Einheit, Feld, Modell, Typ};
use crate::mel::{BAENDER, Mel, rahmen};
use crate::wortschatz::Wortschatz;
use half::f16;
use std::path::Path;
use std::time::Instant;

/// Klangwerte, Rahmen im Spektrum und Rahmen nach dem Klangteil.
pub const FENSTER: [(usize, usize, usize); 3] = [(80_000, 501, 63), (240_000, 1501, 188), (560_000, 3501, 438)];
/// Längstes Stück, das am Stück gehört wird.
pub const STUECK: usize = FENSTER[2].0;
const SPEICHER: usize = 352;
pub const ENDE: u32 = 3;
pub const DEUTSCH: i32 = 76;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Schreibweise {
    Woertlich,
    /// Ohne „äh“ und Wiederholungen.
    Sauber,
}

pub struct Cohere {
    mel: Mel,
    /// Vier Teile bei Nano, einer bei der großen Fassung.
    klang: Vec<Modell>,
    quer: Modell,
    wort: Modell,
    worte: Wortschatz,
    /// Fenster, die der Klangteil kennt, aufsteigend. Der Wortteil rechnet immer mit dem längsten.
    fenster: &'static [(usize, usize, usize)],
    pub schreibweise: Schreibweise,
    /// Klangbild für den Wortteil. Die große Fassung reicht es ohne Kopie durch.
    quer_k: Feld,
    quer_w: Feld,
    maske: Feld,
    selbst_k: Feld,
    selbst_w: Feld,
    stueck: Feld,
    platz: Feld,
    pub dauer: Dauer,
}

/// Wohin die Zeit der letzten Erkennung ging, in Millisekunden.
#[derive(Default, Clone, Copy, Debug)]
pub struct Dauer {
    pub mel: f64,
    pub klang: f64,
    pub quer: f64,
    pub wort: f64,
    pub schritte: usize,
}

impl Cohere {
    pub fn laden(ordner: &Path, klang: Einheit, wort: Einheit) -> Result<Self, String> {
        let gross = ordner.join("CohereEncoder.mlmodelc");
        let (teile, schichten, fenster) = if gross.exists() {
            // Zugeschnittene Fassungen aus `zuschneiden` tragen ihr Fenster im Namen des Ordners.
            let i = match ordner.file_name().and_then(|n| n.to_str()) {
                Some("fenster-5") => 0,
                Some("fenster-15") => 1,
                _ => 2,
            };
            (vec![gross], 8, &FENSTER[i..=i])
        } else {
            ((1..=4).map(|n| ordner.join(format!("CohereEncoder{n}.mlmodelc"))).collect(), 4, &FENSTER[..])
        };
        let lang = fenster[fenster.len() - 1].2;
        Ok(Self {
            mel: Mel::default(),
            klang: teile.iter().map(|t| Modell::laden(t, klang)).collect::<Result<_, _>>()?,
            quer: Modell::laden(&ordner.join("CohereCrossKV.mlmodelc"), klang)?,
            wort: Modell::laden(&ordner.join("CohereDecoderStep.mlmodelc"), wort)?,
            worte: Wortschatz::cohere(&ordner.join("tokenizer.json"))?,
            fenster,
            schreibweise: Schreibweise::Sauber,
            quer_k: Feld::neu(&[schichten, 8, 128, lang], Typ::F16)?,
            quer_w: Feld::neu(&[schichten, 8, lang, 128], Typ::F16)?,
            maske: Feld::neu(&[1, lang], Typ::F32)?,
            selbst_k: Feld::geteilt(&[schichten, 4, SPEICHER, 128])?,
            selbst_w: Feld::geteilt(&[schichten, 4, SPEICHER, 128])?,
            stueck: Feld::neu(&[1], Typ::I32)?,
            platz: Feld::neu(&[1], Typ::I32)?,
            dauer: Dauer::default(),
        })
    }

    pub fn erkennen(&mut self, samples: &[f32]) -> Result<String, String> {
        let mut texte = Vec::new();
        for teil in crate::schnitt::teilen(samples, self.fenster[self.fenster.len() - 1].0) {
            texte.push(self.stueck(&samples[teil])?);
        }
        texte.retain(|t| !t.is_empty());
        Ok(texte.join(" "))
    }

    fn stueck(&mut self, samples: &[f32]) -> Result<String, String> {
        let uhr = Instant::now();
        let ms = |u: Instant| u.elapsed().as_secs_f64() * 1000.0;
        let &(_, mel_rahmen, klang_rahmen) = self.fenster.iter().find(|f| samples.len() <= f.0).expect("vorher geteilt");
        let (ein, mel_maske, gueltig) = eingabe(&mut self.mel, samples, mel_rahmen, klang_rahmen)?;
        let mut klang_maske = Feld::neu(&[1, klang_rahmen], Typ::F32)?;
        klang_maske.f32_mut()[..gueltig].fill(1.0);

        self.dauer.mel = ms(uhr);
        let uhr = Instant::now();
        let (erster, weitere) = self.klang.split_first().ok_or("Klangteil fehlt")?;
        let [mut h] = erster.rechnen(&[("features", &ein), ("feature_mask", &mel_maske)], [if weitere.is_empty() { "encoder_hidden" } else { "hidden_out" }])?;
        for (i, teil) in weitere.iter().enumerate() {
            let aus = if i + 1 == weitere.len() { "encoder_hidden" } else { "hidden_out" };
            [h] = teil.rechnen(&[("hidden_in", &h), ("frame_mask", &klang_maske)], [aus])?;
        }
        self.dauer.klang = ms(uhr);
        let uhr = Instant::now();
        let [k, w] = self.quer.rechnen(&[("encoder_hidden", &h)], ["cross_keys", "cross_values"])?;
        // Der Wortteil kennt nur das lange Fenster; der Rest bleibt 0 und ist durch die Maske verdeckt.
        if klang_rahmen == self.fenster[self.fenster.len() - 1].2 {
            (self.quer_k, self.quer_w) = (k, w);
        } else {
            self.quer_k.leeren();
            self.quer_w.leeren();
            kopieren(&k, &mut self.quer_k, [0; 4]);
            kopieren(&w, &mut self.quer_w, [0; 4]);
        }
        self.maske.f32_mut().fill(0.0);
        self.maske.f32_mut()[..gueltig].fill(1.0);
        self.selbst_k.leeren();
        self.selbst_w.leeren();
        self.dauer.quer = ms(uhr);
        let uhr = Instant::now();
        let text = self.schreiben();
        self.dauer.wort = ms(uhr);
        text
    }

    fn schreiben(&mut self) -> Result<String, String> {
        let art = if self.schreibweise == Schreibweise::Sauber { 222 } else { 221 };
        let vorspann = [13764, 7, 4, 5, art, DEUTSCH];
        let mut ids = Vec::new();
        let mut naechstes = vorspann[0];
        for platz in 0..SPEICHER {
            self.stueck.i32_mut()[0] = naechstes;
            self.platz.i32_mut()[0] = platz as i32;
            self.dauer.schritte = platz + 1;
            let [wahl, k, w] = self.wort.rechnen(
                &[
                    ("token", &self.stueck),
                    ("position", &self.platz),
                    ("self_keys", &self.selbst_k),
                    ("self_values", &self.selbst_w),
                    ("cross_keys", &self.quer_k),
                    ("cross_values", &self.quer_w),
                    ("cross_mask", &self.maske),
                ],
                ["logits", "new_keys", "new_values"],
            )?;
            kopieren(&k, &mut self.selbst_k, [0, 0, platz, 0]);
            kopieren(&w, &mut self.selbst_w, [0, 0, platz, 0]);
            if let Some(&v) = vorspann.get(platz + 1) {
                naechstes = v;
                continue;
            }
            let id = groesster(wahl.f32()) as u32;
            if id == ENDE {
                break;
            }
            ids.push(id);
            naechstes = id as i32;
        }
        Ok(self.worte.text(ids))
    }
}

/// Spektrum und seine Maske für den Klangteil, dazu die Zahl gültiger Rahmen danach.
pub fn eingabe(mel: &mut Mel, samples: &[f32], mel_rahmen: usize, klang_rahmen: usize) -> Result<(Feld, Feld, usize), String> {
    let n = rahmen(samples.len()).min(mel_rahmen);
    let werte = mel.rechnen(samples, n);
    let mut ein = Feld::neu(&[1, mel_rahmen, BAENDER], Typ::F32)?;
    let schritt = ein.schritte()[1];
    for (z, r) in ein.f32_mut().chunks_mut(schritt).zip(werte.chunks_exact(BAENDER)) {
        z[..BAENDER].copy_from_slice(r);
    }
    let mut maske = Feld::neu(&[1, mel_rahmen], Typ::F32)?;
    maske.f32_mut()[..n].fill(1.0);
    // Dreimal jeder zweite Rahmen: gültig ist jeder achte ab dem ersten.
    Ok((ein, maske, n.div_ceil(8).min(klang_rahmen)))
}

/// Kopiert ein vierdimensionales f16-Feld an eine Stelle eines größeren.
fn kopieren(von: &Feld, nach: &mut Feld, ort: [usize; 4]) {
    let form: [usize; 4] = von.form().try_into().expect("vier Achsen");
    let sv: [usize; 4] = von.schritte().try_into().expect("vier Achsen");
    let sn: [usize; 4] = nach.schritte().try_into().expect("vier Achsen");
    von.lesen(|quelle| nach.schreiben(|ziel| umfuellen(quelle, ziel, form, sv, sn, ort)));
}

fn umfuellen(quelle: &[f16], ziel: &mut [f16], form: [usize; 4], sv: [usize; 4], sn: [usize; 4], ort: [usize; 4]) {
    for a in 0..form[0] {
        for b in 0..form[1] {
            for c in 0..form[2] {
                let q = a * sv[0] + b * sv[1] + c * sv[2];
                let z = (a + ort[0]) * sn[0] + (b + ort[1]) * sn[1] + (c + ort[2]) * sn[2] + ort[3] * sn[3];
                if sv[3] == 1 && sn[3] == 1 {
                    ziel[z..z + form[3]].copy_from_slice(&quelle[q..q + form[3]]);
                } else {
                    for d in 0..form[3] {
                        ziel[z + d * sn[3]] = quelle[q + d * sv[3]];
                    }
                }
            }
        }
    }
}
