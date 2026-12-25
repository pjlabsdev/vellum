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

/// Ein Ordner mit vollständigem Modell: der eigene, sonst der von Vellum 1. Dort wird nur gelesen; das Gigabyte liegt so
/// nicht doppelt auf der Platte.
pub fn modellordner(eigener: &Path) -> Option<PathBuf> {
    let heim = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let alter = heim.join(".local/share/vellum/models/vellum-de-local-correction");
    [eigener.to_path_buf(), alter].into_iter().find(|o| da(o))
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
    let Some(ordner) = modellordner(eigener) else { return Ausgang::OhneModell(None) };
    melden(Ausgang::Laeuft);
    let m = match modell {
        Some(m) => m,
        None => match Korrekturmodell::laden(&ordner) {
            Ok(m) => modell.insert(m),
            Err(e) => return Ausgang::OhneModell(Some(e)),
        },
    };
    ausfuehren(&mut feld, m, || matches!(diktat.lage().zustand, Zustand::Aufnahme | Zustand::Erkennt))
}
