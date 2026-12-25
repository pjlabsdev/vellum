//! Glättet die Zwischenstände beim Mitschreiben. Das schnelle Modell hört alle 80 ms alles noch einmal, rät am Ende gern ein paar Wörter
//! voraus und springt weiter vorn zwischen Schreibweisen hin und her („antik“, „antique“). Ungefiltert wird so zweieinhalbmal so viel
//! gelöscht, wie am Ende dasteht.

/// Wörter, die so kurz vor dem Ende der Aufnahme enden, sind oft geraten und warten auf den nächsten Stand.
///
/// Über 27 nachgespielte Diktate erscheint ein Wort mit diesen beiden Werten im Mittel nach 90 statt 47 ms, gelöscht werden 65 statt 248 %.
pub const FRISCH: f64 = 0.16;
/// So viele Stände hintereinander müssen dieselbe Änderung weiter vorn im Text wollen. Das letzte Wort ändert sich sofort.
const BESTAETIGT: usize = 3;

#[derive(Default)]
pub struct Stabil {
    da: Vec<String>,
    /// Solange noch nichts dasteht: der letzte Stand.
    erster: Vec<String>,
    /// Gewünschte Änderung und wie oft sie in Folge kam.
    wunsch: (Vec<String>, usize),
    /// Was an dieser Stelle schon stand und ersetzt wurde.
    ersetzt: Vec<(usize, String)>,
}

fn kern(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn vorn_gleich(a: &[String], b: &[String], gleich: impl Fn(&str, &str) -> bool) -> usize {
    a.iter().zip(b).take_while(|(x, y)| gleich(x, y)).count()
}

/// Wie viele Wörter vorn in beiden Fassungen gleich lauten.
pub fn einig(a: &[String], b: &[String]) -> usize {
    vorn_gleich(a, b, |a, b| kern(a) == kern(b))
}

/// Wie viele der letzten Wörter zu frisch sind, wenn die Aufnahme `ende` Sekunden lang ist.
pub fn frisch(enden: &[f64], ende: f64) -> usize {
    enden.iter().rev().take_while(|e| **e > ende - FRISCH).count()
}

impl Stabil {
    /// Neuer Text zum Anzeigen, falls sich etwas ändert. `frisch` Wörter am Ende bleiben noch weg. Ohne `vorn` wartet jede
    /// Änderung vor dem letzten Wort, bis sie erlaubt ist. Die ersten Wörter erscheinen, wenn zwei Stände nacheinander sie hören: Ein „Yeah.“ aus
    /// dem Atemholen vor dem Satz ist im nächsten schon wieder weg.
    pub fn neu(&mut self, stand: &str, frisch: usize, vorn: bool) -> Option<String> {
        let mut neu: Vec<String> = stand.split_whitespace().map(String::from).collect();
        neu.truncate(neu.len().saturating_sub(frisch));
        // Satzzeichen hinter dem letzten Wort setzt das Modell erst einmal immer.
        if let Some(w) = neu.last_mut() {
            w.truncate(w.trim_end_matches(['.', ',', ';', ':', '?', '!', '…']).len());
        }
        neu.retain(|w| !w.is_empty());
        if self.da.is_empty() {
            let bestaetigt = einig(&self.erster, &neu);
            self.erster.clone_from(&neu);
            neu.truncate(bestaetigt);
        }
        let da = &mut self.da;
        // Das erste Wort springt gern zwischen groß und klein. Einmal groß, bleibt es groß, sonst würde jedes Mal alles neu geschrieben.
        if let (Some(alt), Some(w)) = (da.first(), neu.first_mut())
            && alt.starts_with(char::is_uppercase)
            && w.starts_with(char::is_lowercase)
            && alt.to_lowercase() == w.to_lowercase()
        {
            w.clone_from(alt);
        }
        let n = da.len();
        // Springt ein Wort zu einer Fassung zurück, die schon ersetzt wurde, bleibt es, wie es dasteht. Sonst schriebe sich alles dahinter bei
        // jedem Sprung neu. Am Ende entscheidet ohnehin das genaue Modell.
        for i in 1..n.min(neu.len()) {
            if neu[i - 1] != da[i - 1] && kern(&neu[i]) == kern(&da[i]) && self.ersetzt.iter().any(|(wo, w)| *wo == i - 1 && *w == neu[i - 1]) {
                neu[i - 1].clone_from(&da[i - 1]);
            }
        }
        let mut gleich = vorn_gleich(da, &neu, |a, b| kern(a) == kern(b));
        if gleich == n {
            // Nur Schreibung und Satzzeichen: am Ende sofort, weiter vorn mit Bestätigung.
            gleich = vorn_gleich(da, &neu, |a, b| a == b);
        }
        if gleich == neu.len() {
            return None;
        }
        if gleich + 1 < n {
            let wunsch = &neu[..=gleich];
            self.wunsch = (wunsch.to_vec(), if self.wunsch.0 == wunsch { self.wunsch.1 + 1 } else { 1 });
            if self.wunsch.1 < BESTAETIGT || !vorn {
                // Neues am Ende erscheint trotzdem.
                let dazu = neu.get(n..).unwrap_or_default();
                da.extend_from_slice(dazu);
                return (!dazu.is_empty()).then(|| da.join(" "));
            }
        }
        self.wunsch = Default::default();
        self.ersetzt.extend(da.iter().zip(&neu).take(n.saturating_sub(1)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, _))| (i, a.clone())));
        *da = neu;
        Some(da.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haelt_geratenes_zurueck_und_verlangt_bestaetigung() {
        let mut s = Stabil::default();
        assert_eq!(s.neu("Yeah.", 0, true), None);
        assert_eq!(s.neu(" Das ist. ", 0, true), None);
        assert_eq!(s.neu("Das ist so", 0, true).as_deref(), Some("Das ist"));
        assert_eq!(s.neu("Das ist", 0, true), None);
        assert_eq!(s.neu("Das ist nicht mehr.", 2, true), None);
        assert_eq!(s.neu("Das ist als antik bekannt.", 0, true).as_deref(), Some("Das ist als antik bekannt"));
        // Das letzte Wort sofort, eines davor erst beim dritten Mal.
        assert_eq!(s.neu("Das ist als antik benannt.", 0, true).as_deref(), Some("Das ist als antik benannt"));
        assert_eq!(s.neu("Das ist als antique benannt.", 0, true), None);
        assert_eq!(s.neu("Das ist als antique benannt, und.", 0, true).as_deref(), Some("Das ist als antik benannt und"));
        assert_eq!(s.neu("Das ist als antique benannt, und.", 0, true).as_deref(), Some("Das ist als antique benannt, und"));
        assert_eq!(s.neu("Das ist", 0, true), None);
        assert_eq!(s.neu("", 0, true), None);
    }

    #[test]
    fn aendert_vorn_nur_mit_erlaubnis() {
        let mut s = Stabil::default();
        (0..2).for_each(|_| drop(s.neu("Das ist antik und", 0, false)));
        for _ in 0..5 {
            assert_eq!(s.neu("Das ist antique und", 0, false), None);
        }
        assert_eq!(s.neu("Das ist antique und", 0, true).as_deref(), Some("Das ist antique und"));
    }

    #[test]
    fn erstes_wort_bleibt_gross() {
        let mut s = Stabil::default();
        (0..2).for_each(|_| drop(s.neu("Können wir das", 0, true)));
        assert_eq!(s.neu("können wir das Meeting", 0, true).as_deref(), Some("Können wir das Meeting"));
        for _ in 0..5 {
            assert_eq!(s.neu("können wir das Meeting", 0, true), None);
        }
        let mut s = Stabil::default();
        (0..2).for_each(|_| drop(s.neu("können wir das", 0, true)));
        assert_eq!((0..3).filter_map(|_| s.neu("Können wir das", 0, true)).collect::<Vec<_>>(), ["Können wir das"]);
    }

    #[test]
    fn springt_nicht_hin_und_her() {
        let mut s = Stabil::default();
        let mut zeigt = |t: &str| (0..4).filter_map(|_| s.neu(t, 0, true)).collect::<Vec<_>>();
        assert_eq!(zeigt("Die Arktik oder die"), ["Die Arktik oder die"]);
        assert_eq!(zeigt("Die Arktis oder die Gegend"), ["Die Arktik oder die Gegend", "Die Arktis oder die Gegend"]);
        // Einmal darf es sich ändern, zurück geht es nicht mehr. Neues kommt weiter dazu.
        assert_eq!(zeigt("Die Arktik oder die Gegend im"), ["Die Arktis oder die Gegend im"]);
        assert_eq!(zeigt("Die Antarktis oder die Gegend im"), ["Die Antarktis oder die Gegend im"]);
        // Fällt vorn ein Wort weg, stimmen die Stellen nicht mehr überein, dann gilt der neue Stand.
        assert_eq!(zeigt("Arktik oder die Gegend im"), ["Arktik oder die Gegend im"]);
    }

    #[test]
    fn zaehlt_gleiche() {
        let w = |t: &str| t.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert_eq!(einig(&w("The mark of the"), &w("dem Markt aus dem")), 0);
        assert_eq!(einig(&w("Das größte Trick"), &w("das größte, Turnier")), 2);
    }

    #[test]
    fn zaehlt_frische() {
        assert_eq!(frisch(&[0.4, 0.8, 0.96], 1.0), 1);
        assert_eq!(frisch(&[0.4, 0.8], 2.0), 0);
        assert_eq!(frisch(&[], 0.1), 0);
    }
}
