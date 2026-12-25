//! Entscheidet, was ein Tastendruck für das Diktat bedeutet. Ohne Bezug zum System, damit es prüfbar bleibt.
use crate::einstellungen::{Kombination, Modus, ZUSATZ};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    Start,
    Stopp,
    Abbruch,
    /// Markierten Text korrigieren.
    Korrektur,
}

const ESCAPE: u16 = 53;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Druck {
    Ab { wiederholt: bool },
    Auf,
}

pub struct Kuerzel {
    pub kombination: Kombination,
    pub modus: Modus,
    /// Kombination für die Korrektur; `None`, wenn sie ausgeschaltet ist.
    pub korrektur: Option<Kombination>,
    /// Ausgeschaltet oder während eine neue Kombination aufgenommen wird, gehen alle Tasten durch.
    pub aktiv: bool,
    gehalten: bool,
    laeuft: bool,
    korrektur_gehalten: bool,
}

impl Kuerzel {
    pub fn neu(kombination: Kombination, modus: Modus, korrektur: Option<Kombination>) -> Self {
        Self { kombination, modus, korrektur, aktiv: true, gehalten: false, laeuft: false, korrektur_gehalten: false }
    }

    /// Meldet eine Aufnahme, die anders begonnen oder beendet wurde, etwa über das Menü.
    pub fn laeuft(&mut self, ja: bool) {
        self.laeuft = ja;
    }

    /// Signal und ob die Taste verschluckt wird, damit sie nicht zusätzlich im Text landet.
    pub fn druck(&mut self, art: Druck, taste: u16, zusatz: u64) -> (Option<Signal>, bool) {
        if taste == ESCAPE && self.laeuft && art == (Druck::Ab { wiederholt: false }) {
            (self.laeuft, self.gehalten) = (false, false);
            return (Some(Signal::Abbruch), true);
        }
        if let Some(k) = self.korrektur.filter(|k| k.taste == taste) {
            match art {
                // Während einer Aufnahme bleibt der Druck ohne Wirkung, soll aber auch kein Zeichen in den Text setzen.
                Druck::Ab { wiederholt: false } if self.aktiv && !self.gehalten && zusatz & ZUSATZ == k.zusatz => {
                    self.korrektur_gehalten = true;
                    return ((!self.laeuft).then_some(Signal::Korrektur), true);
                }
                Druck::Ab { wiederholt: true } if self.korrektur_gehalten => return (None, true),
                Druck::Auf if self.korrektur_gehalten => {
                    self.korrektur_gehalten = false;
                    return (None, true);
                }
                _ => {}
            }
        }
        if taste != self.kombination.taste || !self.aktiv && !self.gehalten {
            return (None, false);
        }
        match art {
            Druck::Ab { wiederholt: true } => (None, self.gehalten),
            Druck::Ab { .. } if zusatz & ZUSATZ == self.kombination.zusatz && !self.gehalten => {
                self.gehalten = true;
                let signal = if self.laeuft { Signal::Stopp } else { Signal::Start };
                self.laeuft = !self.laeuft;
                (Some(signal), true)
            }
            Druck::Ab { .. } => (None, false),
            // Das Loslassen zählt auch, wenn die Zusatztaste zuerst losgelassen wurde.
            Druck::Auf if self.gehalten => {
                self.gehalten = false;
                let stopp = self.modus == Modus::Halten && self.laeuft;
                self.laeuft &= !stopp;
                (stopp.then_some(Signal::Stopp), true)
            }
            Druck::Auf => (None, false),
        }
    }

    /// Das System hat Ereignisse ausgelassen. Ein verpasstes Loslassen darf die Aufnahme nicht endlos laufen lassen.
    pub fn aussetzer(&mut self) -> Option<Signal> {
        let stopp = self.gehalten && self.modus == Modus::Halten && self.laeuft;
        (self.gehalten, self.korrektur_gehalten) = (false, false);
        self.laeuft &= !stopp;
        stopp.then_some(Signal::Stopp)
    }
}

/// Anzeige der Kombination, etwa „⌥Z“. `zeichen` ist die Beschriftung der Taste in der aktuellen Tastaturbelegung.
pub fn anzeige(k: Kombination, zeichen: &str) -> String {
    use crate::einstellungen::{BEFEHL, STEUERUNG, UMSCHALT, WAHL};
    let mut t = String::new();
    for (bit, z) in [(STEUERUNG, '⌃'), (WAHL, '⌥'), (UMSCHALT, '⇧'), (BEFEHL, '⌘')] {
        if k.zusatz & bit != 0 {
            t.push(z);
        }
    }
    t + &zeichen.to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::einstellungen::{BEFEHL, UMSCHALT, WAHL};
    const K: Kombination = Kombination { taste: 6, zusatz: WAHL };
    const AB: Druck = Druck::Ab { wiederholt: false };

    #[test]
    fn halten() {
        let mut k = Kuerzel::neu(K, Modus::Halten, None);
        assert_eq!(k.druck(AB, 6, 0), (None, false));
        assert_eq!(k.druck(AB, 6, WAHL | BEFEHL), (None, false));
        assert_eq!(k.druck(AB, 6, WAHL | 0x100), (Some(Signal::Start), true));
        assert_eq!(k.druck(Druck::Ab { wiederholt: true }, 6, WAHL), (None, true));
        assert_eq!(k.druck(AB, 7, WAHL), (None, false));
        assert_eq!(k.druck(Druck::Auf, 6, 0), (Some(Signal::Stopp), true));
        assert_eq!(k.druck(Druck::Auf, 6, 0), (None, false));
    }

    #[test]
    fn escape_bricht_nur_eine_aufnahme_ab() {
        let mut k = Kuerzel::neu(K, Modus::Umschalten, None);
        assert_eq!(k.druck(AB, ESCAPE, 0), (None, false));
        k.druck(AB, 6, WAHL);
        k.druck(Druck::Auf, 6, 0);
        assert_eq!(k.druck(AB, ESCAPE, 0), (Some(Signal::Abbruch), true));
        assert_eq!(k.druck(AB, 6, WAHL).0, Some(Signal::Start));
    }

    #[test]
    fn ausgeschaltet_geht_alles_durch() {
        let mut k = Kuerzel::neu(K, Modus::Halten, None);
        k.aktiv = false;
        assert_eq!(k.druck(AB, 6, WAHL), (None, false));
    }

    #[test]
    fn umschalten_und_aussetzer() {
        let mut k = Kuerzel::neu(K, Modus::Umschalten, None);
        assert_eq!(k.druck(AB, 6, WAHL).0, Some(Signal::Start));
        assert_eq!(k.druck(Druck::Auf, 6, WAHL), (None, true));
        assert_eq!(k.druck(AB, 6, WAHL).0, Some(Signal::Stopp));
        assert_eq!(k.aussetzer(), None);
        let mut k = Kuerzel::neu(K, Modus::Halten, None);
        k.druck(AB, 6, WAHL);
        assert_eq!(k.aussetzer(), Some(Signal::Stopp));
        assert_eq!(anzeige(K, "z"), "⌥Z");
    }

    /// Beide Kombinationen liegen ab Werk auf derselben Taste.
    #[test]
    fn korrektur_einmal_je_druck() {
        let zusatz = WAHL | UMSCHALT;
        let mut k = Kuerzel::neu(K, Modus::Halten, Some(Kombination { taste: 6, zusatz }));
        assert_eq!(k.druck(AB, 6, zusatz), (Some(Signal::Korrektur), true));
        assert_eq!(k.druck(Druck::Ab { wiederholt: true }, 6, zusatz), (None, true));
        assert_eq!(k.druck(Druck::Auf, 6, 0), (None, true));
        assert_eq!(k.druck(AB, 6, WAHL), (Some(Signal::Start), true));
        assert_eq!(k.druck(Druck::Auf, 6, WAHL), (Some(Signal::Stopp), true));
        k.laeuft(true);
        assert_eq!(k.druck(AB, 6, zusatz), (None, true));
        k.druck(Druck::Auf, 6, 0);
        k.aktiv = false;
        assert_eq!(k.druck(AB, 6, zusatz), (None, false));
    }
}
