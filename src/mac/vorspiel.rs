//! Diktate ohne Mikrofon und ohne fremde App: Das Prüfprogramm legt Ton und ein eigenes Textfeld bereit, alles dazwischen läuft wie sonst.
//! In der App ruft das niemand auf.
use super::einfuegen::Ziel;
use crate::live::{Stand, Zielfeld};
use std::sync::{Arc, Mutex, MutexGuard};

/// Ein Textfeld im Speicher, das mitzählt, wie viel wieder gelöscht wird.
#[derive(Clone, Default)]
pub struct Probefeld(Arc<Mutex<Inhalt>>);

#[derive(Default)]
struct Inhalt {
    stand: Option<Stand>,
    geloescht: usize,
}

impl Probefeld {
    pub fn neu(text: &str) -> Self {
        Self(Arc::new(Mutex::new(Inhalt { stand: Some(crate::live::nur_text(text)), geloescht: 0 })))
    }

    fn sperren(&self) -> MutexGuard<'_, Inhalt> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn text(&self) -> String {
        self.sperren().stand.as_ref().map_or(String::new(), |s| String::from_utf16_lossy(&s.text))
    }

    /// Gelöschte Zeichen seit dem Anfang.
    pub fn geloescht(&self) -> usize {
        self.sperren().geloescht
    }
}

impl Zielfeld for Probefeld {
    fn lesen(&mut self) -> Option<Stand> {
        self.sperren().stand.clone()
    }
    fn waehlen(&mut self, ab: usize, laenge: usize) -> bool {
        self.sperren().stand.as_mut().is_some_and(|s| {
            (s.ab, s.laenge) = (ab, laenge);
            ab + laenge <= s.text.len()
        })
    }
    fn mitten(&self) -> bool {
        true
    }
    fn schreiben(&mut self, text: &str, _: &Stand) -> Result<(), String> {
        let mut i = self.sperren();
        let Some(s) = i.stand.as_mut() else { return Err("kein Feld".into()) };
        let (ab, l) = (s.ab, s.laenge);
        s.text.splice(ab..ab + l, text.encode_utf16());
        (s.ab, s.laenge) = (ab + text.encode_utf16().count(), 0);
        i.geloescht += l;
        Ok(())
    }
}

#[derive(Clone)]
struct Vorspiel {
    ton: Arc<Vec<f32>>,
    feld: Probefeld,
    /// Wie ein Terminal oder ein virtueller Rechner: nur anhängen.
    nur_anhaengen: bool,
}

static VORSPIEL: Mutex<Option<Vorspiel>> = Mutex::new(None);

fn bereit() -> Option<Vorspiel> {
    VORSPIEL.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Ab jetzt hört jedes Diktat dieses Programms `ton` (16 kHz) und schreibt nach `feld`.
pub fn vorspielen(ton: Vec<f32>, feld: Probefeld, nur_anhaengen: bool) {
    *VORSPIEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(Vorspiel { ton: Arc::new(ton), feld, nur_anhaengen });
}

pub(super) fn ton() -> Option<Arc<Vec<f32>>> {
    bereit().map(|v| v.ton)
}

pub(super) fn ziel() -> Option<Ziel> {
    bereit().map(|v| Ziel { feld: Box::new(v.feld), app: "Probe".into(), pid: 0, nur_hinten: false, nur_anhaengen: v.nur_anhaengen })
}
