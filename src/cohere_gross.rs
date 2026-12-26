//! Cohere Transcribe 2 (groß), auf Tempo gebaut: Der Klangteil läuft auf der Neural Engine, je nach Länge der Aufnahme in der
//! passenden Fassung aus `zuschneiden`, und den Wortteil rechnet `schreiber` mit dem schnellen Text als Entwurf.
use crate::cohere::{Dauer, ENDE, STUECK, eingabe};
use crate::coreml::{Einheit, Feld, Modell};
use crate::mel::Mel;
use crate::schreiber::{Klang, Schreiber};
use crate::sprache::Sprache;
use crate::stichworte::{Stichwort, einsetzen};
use crate::wortschatz::{Wortschatz, Zerleger};
use crate::zuschneiden::{ordner_fuer, rahmen, zuschneiden};
use half::slice::HalfFloatSliceExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::ScopedJoinHandle;
use std::time::Instant;

/// Längen der Fenster in Sekunden. Wie lang jemand spricht, ist dem Klangteil gleich, es zählt nur das Fenster. Die Neural Engine hat
/// dabei Stufen bei je 128 Klangrahmen (gut 10 s): 8 s dauern 38 ms, 10 s 41, 11 s 67, 15 s 78, 20 s 87 und 35 s 177. Jedes Fenster
/// belegt rund 0,8 GB auf der Platte, weil macOS es eigens für die Neural Engine übersetzt.
const SEKUNDEN: [usize; 3] = [10, 20, 35];
/// Dasselbe in Klangwerten.
pub const FENSTER: [usize; 3] = [16_000 * 10, 16_000 * 20, STUECK];
const GANZ: usize = FENSTER.len() - 1;
const SCHICHTEN: usize = 8;
const KOEPFE: usize = 8;
const KOPF: usize = 128;
/// Dahinter folgt die Sprache.
const VORSPANN: [u32; 5] = [13764, 7, 4, 5, 222];

/// Kleinstes Fenster, in das `laenge` Werte passen und das auf der Platte liegt. Das längste gibt es immer.
fn fenster(ordner: &Path, laenge: usize) -> usize {
    (0..GANZ).find(|&i| laenge <= FENSTER[i] && ordner_fuer(ordner, SEKUNDEN[i]).exists()).unwrap_or(GANZ)
}

fn ordner_des(ordner: &Path, fenster: usize) -> PathBuf {
    if fenster == GANZ { ordner.into() } else { ordner_fuer(ordner, SEKUNDEN[fenster]) }
}

struct Hoerer {
    klang: Modell,
    quer: Modell,
}

impl Hoerer {
    /// Beide Teile zugleich, das Warten auf die Platte und auf macOS überschneidet sich dann.
    fn laden(ordner: &Path) -> Result<Self, String> {
        let laden = |n: &str| Modell::laden(&ordner.join(n), Einheit::CpuUndNeuralEngine);
        std::thread::scope(|s| {
            let quer = s.spawn(|| laden("CohereCrossKV.mlmodelc"));
            Ok(Self { klang: laden("CohereEncoder.mlmodelc")?, quer: fertig(quer)? })
        })
    }

    fn rechnen(&self, ein: &Feld, maske: &Feld) -> Result<[Feld; 2], String> {
        let [gehoert] = self.klang.rechnen(&[("features", ein), ("feature_mask", maske)], ["encoder_hidden"])?;
        self.quer.rechnen(&[("encoder_hidden", &gehoert)], ["cross_keys", "cross_values"])
    }
}

/// Wartet auf einen Teil, der nebenher lädt.
fn fertig<T>(faden: ScopedJoinHandle<Result<T, String>>) -> Result<T, String> {
    faden.join().unwrap_or_else(|_| Err("Modell nicht geladen".into()))
}

pub struct CohereGross {
    ordner: PathBuf,
    mel: Mel,
    /// Das geladene Fenster. Immer nur eines, denn jedes belegt 2,1 GB, die macOS nicht auslagern kann.
    hoerer: Option<(usize, Hoerer)>,
    schreiber: Schreiber,
    worte: Wortschatz,
    zerleger: Zerleger,
    pub dauer: Dauer,
    /// Gesetzt, wenn den Text niemand mehr braucht. Dann bleibt der Wortteil aus und das Wichtigere kommt früher dran.
    pub hinfaellig: Option<Arc<AtomicBool>>,
}

impl CohereGross {
    /// Lädt alles zugleich, das Fenster gleich passend für eine Aufnahme mit `laenge` Werten.
    pub fn laden(ordner: &Path, laenge: usize) -> Result<Self, String> {
        let ordner = &crate::packen::eng(ordner).unwrap_or_else(|_| ordner.into());
        // Auf 559 Aufnahmen bis 15 s schreibt das kurze Fenster denselben Text wie das lange, in einem Drittel der Zeit. Gelingt das
        // Zuschneiden nicht, geht es mit dem langen.
        for s in &SEKUNDEN[..GANZ] {
            let _ = zuschneiden(ordner, *s);
        }
        let liste = ordner.join("tokenizer.json");
        let i = fenster(ordner, laenge);
        std::thread::scope(|s| {
            let schreiber = s.spawn(|| Schreiber::laden(&ordner.join("CohereDecoderStep.mlmodelc")));
            let (worte, zerleger) = (s.spawn(|| Wortschatz::cohere(&liste)), s.spawn(|| Zerleger::laden(&liste)));
            let hoerer = Hoerer::laden(&ordner_des(ordner, i))?;
            let mut m = Self {
                ordner: ordner.into(),
                mel: Mel::default(),
                hoerer: None,
                schreiber: fertig(schreiber)?,
                worte: fertig(worte)?,
                zerleger: fertig(zerleger)?,
                dauer: Dauer::default(),
                hinfaellig: None,
            };
            m.aufwaermen(i, hoerer)?;
            Ok(m)
        })
    }

    /// Länge des geladenen Fensters in Sekunden.
    pub fn geladen(&self) -> Option<usize> {
        self.hoerer.as_ref().map(|h| SEKUNDEN[h.0])
    }

    /// Lädt das Fenster, das für eine Aufnahme dieser Länge am schnellsten ist.
    pub fn bereithalten(&mut self, laenge: usize) -> Result<(), String> {
        let i = fenster(&self.ordner, laenge);
        if self.hoerer.as_ref().is_some_and(|h| h.0 == i) {
            return Ok(());
        }
        // Erst freigeben, dann laden, damit nie zwei zugleich im Speicher liegen.
        self.hoerer = None;
        let h = Hoerer::laden(&ordner_des(&self.ordner, i))?;
        self.aufwaermen(i, h)
    }

    fn aufwaermen(&mut self, i: usize, h: Hoerer) -> Result<(), String> {
        // Einmal mit Stille, damit nicht das erste Diktat das Einrichten bezahlt.
        let [mel_rahmen, .., klang_rahmen] = rahmen(SEKUNDEN[i]);
        let (ein, maske, _) = eingabe(&mut self.mel, &[0.0; 16_000], mel_rahmen, klang_rahmen)?;
        h.rechnen(&ein, &maske)?;
        self.hoerer = Some((i, h));
        Ok(())
    }

    /// `entwurf` ist der Text eines schnelleren Modells, auch wenn er früher beginnt oder weiter reicht. Er ändert nur die Dauer.
    /// `stichworte` sind Wörter, die vorkommen könnten.
    pub fn erkennen(&mut self, samples: &[f32], entwurf: &str, sprache: Sprache, stichworte: &[Stichwort]) -> Result<String, String> {
        let entwurf = self.zerleger.zerlegen(entwurf);
        let mut texte = Vec::new();
        for teil in crate::schnitt::teilen(samples, STUECK) {
            texte.push(self.stueck(&samples[teil], &entwurf, sprache, stichworte)?);
        }
        texte.retain(|t| !t.is_empty());
        Ok(texte.join(" "))
    }

    fn stueck(&mut self, samples: &[f32], entwurf: &[u32], sprache: Sprache, stichworte: &[Stichwort]) -> Result<String, String> {
        // Ein größeres, schon geladenes Fenster ist schneller als eines, das erst geladen werden muss.
        if self.hoerer.as_ref().is_none_or(|h| FENSTER[h.0] < samples.len()) {
            self.bereithalten(samples.len())?;
        }
        let (i, h) = self.hoerer.as_ref().ok_or("Klangteil fehlt")?;
        let ms = |u: Instant| u.elapsed().as_secs_f64() * 1000.0;
        let (uhr, [mel_rahmen, .., klang_rahmen]) = (Instant::now(), rahmen(SEKUNDEN[*i]));
        let (ein, maske, gueltig) = eingabe(&mut self.mel, samples, mel_rahmen, klang_rahmen)?;
        self.dauer.mel = ms(uhr);
        let uhr = Instant::now();
        let [k, v] = h.rechnen(&ein, &maske)?;
        self.dauer.klang = ms(uhr);
        if self.hinfaellig.as_ref().is_some_and(|h| h.load(Ordering::Relaxed)) {
            return Err("Nicht mehr gebraucht.".into());
        }
        let uhr = Instant::now();
        let klang = auspacken(&k, &v, gueltig);
        self.dauer.quer = ms(uhr);
        let uhr = Instant::now();
        let schrift = self.schreiber.schrift(&klang, &[&VORSPANN[..], &[sprache.cohere()]].concat(), entwurf, ENDE)?;
        self.dauer.schritte = schrift.durchgaenge();
        let text = self.worte.text(schrift.ids.iter().copied());
        let text = einsetzen(text, stichworte, |f| schrift.vergleichen(&f.iter().map(|t| self.zerleger.zerlegen(t)).collect::<Vec<_>>()))?;
        self.dauer.wort = ms(uhr);
        Ok(text)
    }
}

/// Aus den Feldern von Core ML je Schicht und Kopf die gültigen Rahmen, einer je Zeile. Die Schlüssel liegen dort spaltenweise.
fn auspacken(k: &Feld, v: &Feld, gueltig: usize) -> Vec<Klang> {
    let kopf = |s: usize, h: usize| {
        let (sk, sv) = (k.schritte(), v.schritte());
        let mut key = vec![0.0; gueltig * KOPF];
        let mut wert = Vec::with_capacity(gueltig * KOPF);
        k.lesen(|q| {
            for i in 0..KOPF {
                let ab = s * sk[0] + h * sk[1] + i * sk[2];
                for t in 0..gueltig {
                    key[t * KOPF + i] = q[ab + t * sk[3]].to_f32();
                }
            }
        });
        v.lesen(|q| {
            for t in 0..gueltig {
                let ab = s * sv[0] + h * sv[1] + t * sv[2];
                if sv[3] == 1 {
                    wert.extend(q[ab..ab + KOPF].to_f32_vec());
                } else {
                    wert.extend((0..KOPF).map(|i| q[ab + i * sv[3]].to_f32()));
                }
            }
        });
        (key, wert)
    };
    (0..SCHICHTEN)
        .map(|s| {
            let (k, v) = (0..KOEPFE).map(|h| kopf(s, h)).unzip();
            Klang { k, v }
        })
        .collect()
}
