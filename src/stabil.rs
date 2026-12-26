//! Glättet die Zwischenstände beim Mitschreiben. Das schnelle Modell hört alle 80 ms alles noch einmal, rät am Ende gern ein paar Wörter
//! voraus und springt weiter vorn zwischen Schreibweisen hin und her („antik“, „antique“). Ungefiltert wird so zweieinhalbmal so viel
//! gelöscht, wie am Ende dasteht.

/// Wörter, die so kurz vor dem Ende der Aufnahme enden, sind oft geraten und warten auf den nächsten Stand.
///
/// Über 27 nachgespielte Diktate erscheint ein Wort mit diesen beiden Werten im Mittel nach 90 statt 47 ms, gelöscht werden 65 statt 248 %.
pub const FRISCH: f64 = 0.16;

/// Bei so vielen Wörtern am Ende darf sich die Schreibung ohne eigene Bestätigung ändern.
pub fn wert(n: &str, sonst: usize) -> usize { std::env::var(n).ok().and_then(|w| w.parse().ok()).unwrap_or(sonst) }
const NAH: usize = 3;
/// Ein einzelnes anderes Wort, hinter dem noch so viele stehen, wartet ebenso auf Bestätigung.
const WEIT: usize = 12;

pub struct Stabil {
    /// So viele Stände hintereinander müssen die ersten Wörter hören.
    anfang: usize,
    /// So viele hintereinander müssen dieselbe Änderung weiter vorn im Text wollen. Das letzte Wort ändert sich sofort.
    bestaetigt: usize,
    da: Vec<String>,
    /// Solange noch nichts dasteht: die letzten Stände.
    erste: Vec<Vec<String>>,
    /// Gewünschte Änderung und wie oft sie in Folge kam.
    wunsch: (Vec<String>, usize),
    /// So viele hintereinander müssen dieselbe andere Schreibung weiter vorn wollen; bei 0 bleibt sie, wie sie dasteht.
    schreibung: usize,
    /// Gewünschte Schreibung bis zur ersten geänderten Stelle und wie oft sie in Folge kam.
    schreibweise: (Vec<String>, usize),
    /// Was an dieser Stelle schon stand und ersetzt wurde.
    ersetzt: Vec<(usize, String)>,
}

/// Für das schnelle Modell.
impl Default for Stabil {
    fn default() -> Self {
        Self { anfang: 2, bestaetigt: 3, da: Vec::new(), erste: Vec::new(), wunsch: Default::default(), schreibung: 3, schreibweise: Default::default(), ersetzt: Vec::new() }
    }
}

const SATZZEICHEN: [char; 7] = ['.', ',', ';', ':', '?', '!', '…'];

pub fn kern(w: &str) -> String {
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
    /// Für das genaue Modell, das mitten im Satz mithört; `da` steht schon da. Es ändert seltener etwas, rät aber aus den ersten Silben
    /// gern ein „Tschüss.“, darum müssen auch hier zwei Stände die ersten Wörter hören.
    pub fn genau(da: &str) -> Self {
        Self { anfang: 2, bestaetigt: 1, da: da.split_whitespace().map(String::from).collect(), ..Self::default() }
    }

    /// So viele Stände hintereinander müssen ab jetzt dieselbe Änderung weiter vorn wollen: andere Wörter, andere Schreibung derselben.
    pub fn bestaetigen(&mut self, woerter: usize, schreibung: usize) -> &mut Self {
        (self.bestaetigt, self.schreibung) = (woerter, schreibung);
        self
    }

    /// Lässt vorn stehen, was sich nur in Schreibung oder Satzzeichen unterscheidet, weit vorn auch einzelne Wörter, bis genug Stände
    /// dasselbe wollen. Sonst schriebe sich für einen Doppelpunkt, der kommt und geht, alles dahinter jedes Mal neu. `true`: bestätigt,
    /// `neu` gilt ganz.
    pub fn schreibung_halten(&mut self, neu: &mut [String], vorn: bool) -> bool {
        let (da, n) = (&self.da, self.da.len().min(neu.len()));
        let gleich = |i: usize| kern(&da[i]) == kern(&neu[i]);
        // Bei den letzten Wörtern lohnt das Warten nicht, dahinter steht kaum etwas.
        let bis = (0..n).take_while(|&i| gleich(i) || i + 1 < n && i + wert("WEIT", WEIT) < da.len() && gleich(i + 1)).count().min(da.len().saturating_sub(wert("NAH", NAH)));
        let erste = vorn_gleich(&self.da[..bis], &neu[..bis], |a, b| a == b);
        if erste == bis {
            if self.schreibung > 0 {
                self.schreibweise = Default::default();
            }
            return false;
        }
        if self.schreibung > 0 {
            let wunsch = &neu[..=erste];
            self.schreibweise = (wunsch.to_vec(), if self.schreibweise.0 == wunsch { self.schreibweise.1 + 1 } else { 1 });
            if vorn && self.schreibweise.1 >= self.schreibung {
                self.schreibweise = Default::default();
                return true;
            }
        }
        neu[..bis].clone_from_slice(&self.da[..bis]);
        false
    }

    pub fn leer(&self) -> bool {
        self.da.is_empty()
    }

    /// Neuer Text zum Anzeigen, falls sich etwas ändert. `frisch` Wörter am Ende bleiben noch weg. Ohne `vorn` wartet jede
    /// Änderung vor dem letzten Wort, bis sie erlaubt ist. Die ersten Wörter erscheinen, wenn zwei Stände nacheinander sie hören: Ein „Yeah.“ aus
    /// dem Atemholen vor dem Satz ist im nächsten schon wieder weg.
    pub fn neu(&mut self, stand: &str, frisch: usize, vorn: bool) -> Option<String> {
        let mut neu: Vec<String> = stand.split_whitespace().map(String::from).collect();
        neu.truncate(neu.len().saturating_sub(frisch));
        // Satzzeichen hinter dem letzten Wort setzt das Modell erst einmal immer.
        if let Some(w) = neu.last_mut() {
            w.truncate(w.trim_end_matches(SATZZEICHEN).len());
        }
        neu.retain(|w| !w.is_empty());
        if self.da.is_empty() {
            self.erste.push(neu.clone());
            let ab = self.erste.len().saturating_sub(self.anfang);
            self.erste.drain(..ab);
            let bestaetigt = if self.erste.len() < self.anfang { 0 } else { self.erste.iter().map(|e| einig(e, &neu)).min().unwrap_or(0) };
            neu.truncate(bestaetigt);
        }
        // Steht das Satzzeichen hinter dem letzten Wort schon da, bleibt es, bis etwas folgt.
        if neu.len() == self.da.len()
            && let (Some(alt), Some(w)) = (self.da.last(), neu.last_mut())
            && alt.trim_end_matches(SATZZEICHEN) == w
        {
            w.clone_from(alt);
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
        let sofort = self.schreibung_halten(&mut neu, vorn);
        let da = &mut self.da;
        let mut gleich = vorn_gleich(da, &neu, |a, b| kern(a) == kern(b));
        if gleich == n {
            // Nur Schreibung und Satzzeichen: am Ende sofort, weiter vorn mit Bestätigung.
            gleich = vorn_gleich(da, &neu, |a, b| a == b);
        }
        if gleich == neu.len() {
            return None;
        }
        if gleich + 1 < n && !sofort {
            let wunsch = &neu[..=gleich];
            self.wunsch = (wunsch.to_vec(), if self.wunsch.0 == wunsch { self.wunsch.1 + 1 } else { 1 });
            if self.wunsch.1 < self.bestaetigt || !vorn {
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
    fn genaues_schreibt_hinter_dem_festen_weiter() {
        let mut s = Stabil::genau("Wasser über den Damm.");
        assert_eq!(s.neu("Wasser über den Damm", 0, true), None);
        assert_eq!(s.neu("Wasser über den Damm.", 0, true), None);
        assert_eq!(s.neu("Wasser über den Damm, und.", 0, true).as_deref(), Some("Wasser über den Damm, und"));
        let mut s = Stabil::genau("");
        assert!(s.leer());
        assert_eq!([s.neu("Tschüss.", 0, true), s.neu("Das.", 0, true), s.neu("Dann", 0, true)], [None, None, None]);
        assert_eq!(s.neu("Das ist", 0, true), None);
        assert_eq!(s.neu("Das ist", 0, true).as_deref(), Some("Das ist"));
        assert_eq!(s.neu("Das ist so", 0, true).as_deref(), Some("Das ist so"));
    }

    #[test]
    fn satzzeichen_weit_vorn_wechseln_nicht_hin_und_her() {
        let mut s = Stabil::genau("da sagte Miller, Mike spricht sehr viel");
        s.bestaetigen(1, 2);
        // Kommt nur einmal, und hinten geht es trotzdem weiter.
        assert_eq!(s.neu("da sagte Miller: Mike spricht sehr viel dabei", 0, true).as_deref(), Some("da sagte Miller, Mike spricht sehr viel dabei"));
        assert_eq!(s.neu("da sagte Miller Mike spricht sehr viel daneben", 0, true).as_deref(), Some("da sagte Miller, Mike spricht sehr viel daneben"));
        // Dazwischen zählt der schnelle Text nicht mit.
        assert_eq!(s.neu("da sagte Miller. Mike spricht sehr viel daneben", 0, true), None);
        assert_eq!(s.bestaetigen(2, 0).neu("da sagte Miller. Mike spricht sehr viel daneben und", 0, true).as_deref(), Some("da sagte Miller, Mike spricht sehr viel daneben und"));
        assert_eq!(s.bestaetigen(1, 2).neu("da sagte Miller. Mike spricht sehr viel daneben und", 0, true).as_deref(), Some("da sagte Miller. Mike spricht sehr viel daneben und"));
        // Andere Wörter ändern sich wie bisher.
        assert_eq!(s.neu("da sagte Müller. Mike spricht sehr viel daneben und", 0, true).as_deref(), Some("da sagte Müller. Mike spricht sehr viel daneben und"));
    }

    #[test]
    fn weit_vorn_wartet_auch_ein_wort() {
        let satz = |w: &str| format!("Er war als {w} bekannt und hat seinen ganzen Urlaub rund um das Skifahren und die Hütte geplant");
        let mut s = Stabil::genau(&satz("Skippender"));
        s.bestaetigen(1, 2);
        assert_eq!([s.neu(&satz("Skippener"), 0, true), s.neu(&satz("Skipper"), 0, true)], [None, None]);
        assert_eq!(s.neu(&satz("Skipper"), 0, true), Some(satz("Skipper")));
        // Auch wenn das schnelle Modell allein schreibt und hinten gleichzeitig ein Wort anders hört, kommt die Änderung an.
        let mut s = Stabil::default();
        (0..2).for_each(|_| drop(s.neu(&satz("Skipper,"), 0, true)));
        let neu = satz("Skipper").replace("Hütte", "Mütze");
        assert_eq!((0..6).filter_map(|_| s.neu(&neu, 0, true)).last(), Some(neu));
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
