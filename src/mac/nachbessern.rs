//! Führt „Markierten Text korrigieren“ auf einem eigenen Faden aus, damit ein Diktat nie darauf wartet.
use super::diktat::{Diktat, Zustand};
use super::einfuegen::{FremdesFeld, KeinFeld};
use crate::auswahl::{Ausgang, ausfuehren, vorab};
use crate::verbesserer::{Korrekturmodell, da};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// Das Modell belegt rund 1 GB, neu geladen ist es in einer knappen halben Sekunde. Darum bleibt es nur für die nächste Stelle gleich danach.
const BEHALTEN: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct Nachbessern(Sender<()>);

/// Übernimmt einmalig das Korrekturmodell von Vellum 1 als eigene Kopie. Dort wird nur gelesen; auf demselben Laufwerk teilen sich beide
/// Kopien den Platz. Danach nie wieder, sonst käme ein gelöschtes Modell beim nächsten Start zurück.
pub fn uebernehmen(eigener: &Path) -> Result<(), String> {
    let heim = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    uebernehmen_aus(&heim.join(".local/share/vellum/models/vellum-de-local-correction"), eigener, &super::holen::KORREKTUR)
}

/// Steht noch eine Übernahme aus?
pub fn uebernahme_offen(eigener: &Path) -> bool {
    !vermerk(eigener).exists()
}

fn vermerk(eigener: &Path) -> PathBuf {
    eigener.with_extension("uebernommen")
}

fn uebernehmen_aus(alter: &Path, eigener: &Path, paket: &super::holen::Paket) -> Result<(), String> {
    if !da(eigener) && da(alter) {
        super::holen::uebernehmen(paket, alter, eigener)?;
    }
    crate::dateien::schreiben(&vermerk(eigener), b"")
}

impl Nachbessern {
    /// `melden` läuft auf dem Faden der Korrektur, zuerst mit `Laeuft`, dann mit dem Ergebnis.
    pub fn starten(eigener: PathBuf, diktat: Diktat, melden: impl Fn(Ausgang) + Send + 'static) -> Result<Self, String> {
        let (los, kommt) = channel();
        std::thread::Builder::new().name("korrektur".into()).spawn(move || laufen(&kommt, &eigener, &diktat, melden)).map_err(|e| e.to_string())?;
        Ok(Self(los))
    }

    pub fn los(&self) {
        let _ = self.0.send(());
    }
}

fn laufen(kommt: &Receiver<()>, eigener: &Path, diktat: &Diktat, melden: impl Fn(Ausgang)) {
    let mut modell = None;
    loop {
        let r = if modell.is_some() { kommt.recv_timeout(BEHALTEN) } else { kommt.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        match r {
            Ok(()) => {}
            Err(RecvTimeoutError::Timeout) => {
                modell = None;
                crate::speicher::zurueckgeben();
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
        melden(einmal(&mut modell, eigener, diktat, &melden));
        // Wer während eines Laufs noch einmal drückt, will keinen zweiten.
        while kommt.try_recv().is_ok() {}
    }
}

fn einmal(modell: &mut Option<Korrekturmodell>, eigener: &Path, diktat: &Diktat, melden: &impl Fn(Ausgang)) -> Ausgang {
    let mut feld = match FremdesFeld::im_fokus() {
        Ok(f) => f,
        Err(KeinFeld::OhneFreigabe) => return Ausgang::OhneFreigabe,
        Err(KeinFeld::KeinTextfeld | KeinFeld::Kennwort) => return Ausgang::KeinFeld,
    };
    if let Some(a) = vorab(&mut feld) {
        return a;
    }
    if !da(eigener) {
        return Ausgang::OhneModell(None);
    }
    melden(Ausgang::Laeuft);
    let m = match modell {
        Some(m) => m,
        None => match Korrekturmodell::laden(eigener) {
            Ok(m) => modell.insert(m),
            Err(e) => return Ausgang::OhneModell(Some(e)),
        },
    };
    ausfuehren(&mut feld, m, || matches!(diktat.lage().zustand, Zustand::Aufnahme | Zustand::Erkennt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mac::holen::Paket;
    use std::fs;

    #[test]
    fn uebernimmt_genau_einmal_und_nur_geprueftes() {
        // Prüfsumme von „x“.
        const X: &str = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
        let liste: &'static str = Box::leak(super::super::super::verbesserer::TEILE.map(|t| format!("1 {X} {t}")).join("\n").into_boxed_str());
        let paket = Paket { quelle: "", liste };
        let o = crate::dateien::testordner("uebernahme");
        let (alter, eigener) = (o.join("alt"), o.join("Modelle/neu"));
        fs::create_dir_all(&alter).unwrap();
        crate::verbesserer::TEILE.iter().for_each(|t| fs::write(alter.join(t), "x").unwrap());

        fs::write(alter.join("config.json"), "y").unwrap();
        assert!(uebernehmen_aus(&alter, &eigener, &paket).is_err());
        assert!(!da(&eigener) && uebernahme_offen(&eigener));

        fs::write(alter.join("config.json"), "x").unwrap();
        uebernehmen_aus(&alter, &eigener, &paket).unwrap();
        assert!(da(&eigener) && da(&alter) && !uebernahme_offen(&eigener));
    }
}
