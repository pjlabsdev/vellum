//! Entscheidet, was ein Tastendruck für das Diktat bedeutet. Ohne Bezug zum System, damit es prüfbar bleibt.
use crate::einstellungen::{Kombination, Modus, ZUSATZ};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    Start,
    Stopp,
    Abbruch,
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
    /// Ausgeschaltet oder während eine neue Kombination aufgenommen wird, gehen alle Tasten durch.
    pub aktiv: bool,
    gehalten: bool,
    /// Dieser Druck hat die Aufnahme begonnen. Dann beendet sein Loslassen sie, auch wenn inzwischen das Ende des vorigen Diktats gemeldet wurde.
    begonnen: bool,
    /// Escape ist nach dem Abbrechen noch unten. Seine Wiederholungen schlössen sonst in der App davor etwas.
    escape: bool,
    laeuft: bool,
}

impl Kuerzel {
    pub fn neu(kombination: Kombination, modus: Modus) -> Self {
        Self { kombination, modus, aktiv: true, gehalten: false, begonnen: false, escape: false, laeuft: false }
    }

    /// Meldet eine Aufnahme, die anders begonnen oder beendet wurde, etwa über das Menü.
    pub fn laeuft(&mut self, ja: bool) {
        self.laeuft = ja;
    }

    /// Signal und ob die Taste verschluckt wird, damit sie nicht zusätzlich im Text landet.
    pub fn druck(&mut self, art: Druck, taste: u16, zusatz: u64) -> (Option<Signal>, bool) {
        if taste == ESCAPE && self.laeuft && art == (Druck::Ab { wiederholt: false }) {
            (self.laeuft, self.gehalten, self.begonnen, self.escape) = (false, false, false, true);
            return (Some(Signal::Abbruch), true);
        }
        if taste == ESCAPE && self.escape {
            self.escape = matches!(art, Druck::Ab { wiederholt: true });
            return (None, self.escape);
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
                self.begonnen = self.laeuft;
                (Some(signal), true)
            }
            Druck::Ab { .. } => (None, false),
            // Das Loslassen zählt auch, wenn die Zusatztaste zuerst losgelassen wurde.
            Druck::Auf if self.gehalten => {
                self.gehalten = false;
                let stopp = self.losgelassen();
                (stopp.then_some(Signal::Stopp), true)
            }
            Druck::Auf => (None, false),
        }
    }

    /// Das System hat Ereignisse ausgelassen. Ein verpasstes Loslassen darf die Aufnahme nicht endlos laufen lassen.
    pub fn aussetzer(&mut self) -> Option<Signal> {
        let stopp = self.gehalten && self.losgelassen();
        self.gehalten = false;
        stopp.then_some(Signal::Stopp)
    }

    /// Beendet das Loslassen die Aufnahme?
    fn losgelassen(&mut self) -> bool {
        let stopp = self.modus == Modus::Halten && (self.laeuft || self.begonnen);
        self.begonnen = false;
        self.laeuft &= !stopp;
        stopp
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
    use crate::einstellungen::{BEFEHL, WAHL};
    const K: Kombination = Kombination { taste: 6, zusatz: WAHL };
    const AB: Druck = Druck::Ab { wiederholt: false };

    #[test]
    fn halten() {
        let mut k = Kuerzel::neu(K, Modus::Halten);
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
        let mut k = Kuerzel::neu(K, Modus::Umschalten);
        assert_eq!(k.druck(AB, ESCAPE, 0), (None, false));
        k.druck(AB, 6, WAHL);
        k.druck(Druck::Auf, 6, 0);
        assert_eq!(k.druck(AB, ESCAPE, 0), (Some(Signal::Abbruch), true));
        assert_eq!(k.druck(AB, 6, WAHL).0, Some(Signal::Start));
    }

    #[test]
    fn schnelles_zweites_diktat_endet_beim_loslassen() {
        let mut k = Kuerzel::neu(K, Modus::Halten);
        k.druck(AB, 6, WAHL);
        k.druck(Druck::Auf, 6, WAHL);
        // Das zweite Diktat beginnt, dann erst meldet die Oberfläche das Ende des ersten.
        assert_eq!(k.druck(AB, 6, WAHL).0, Some(Signal::Start));
        k.laeuft(false);
        assert_eq!(k.druck(Druck::Auf, 6, WAHL), (Some(Signal::Stopp), true));
    }

    #[test]
    fn gehaltenes_escape_bricht_nur_das_diktat_ab() {
        let mut k = Kuerzel::neu(K, Modus::Umschalten);
        k.druck(AB, 6, WAHL);
        assert_eq!(k.druck(AB, ESCAPE, 0), (Some(Signal::Abbruch), true));
        assert_eq!(k.druck(Druck::Ab { wiederholt: true }, ESCAPE, 0), (None, true));
        assert_eq!(k.druck(Druck::Auf, ESCAPE, 0), (None, false));
        assert_eq!(k.druck(AB, ESCAPE, 0), (None, false));
        // Ging das Loslassen verloren, gehört der nächste Druck trotzdem der App.
        k.druck(AB, 6, WAHL);
        k.druck(AB, ESCAPE, 0);
        assert_eq!(k.druck(AB, ESCAPE, 0), (None, false));
    }

    #[test]
    fn ausgeschaltet_geht_alles_durch() {
        let mut k = Kuerzel::neu(K, Modus::Halten);
        k.aktiv = false;
        assert_eq!(k.druck(AB, 6, WAHL), (None, false));
    }

    #[test]
    fn umschalten_und_aussetzer() {
        let mut k = Kuerzel::neu(K, Modus::Umschalten);
        assert_eq!(k.druck(AB, 6, WAHL).0, Some(Signal::Start));
        assert_eq!(k.druck(Druck::Auf, 6, WAHL), (None, true));
        assert_eq!(k.druck(AB, 6, WAHL).0, Some(Signal::Stopp));
        assert_eq!(k.aussetzer(), None);
        let mut k = Kuerzel::neu(K, Modus::Halten);
        k.druck(AB, 6, WAHL);
        assert_eq!(k.aussetzer(), Some(Signal::Stopp));
        assert_eq!(anzeige(K, "z"), "⌥Z");
    }
}
