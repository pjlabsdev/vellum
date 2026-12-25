//! Wie schnell erscheint ein Wort nach dem Sprechen? Wertet die Zwischenstände eines nachgespielten Diktats aus.

/// Ein Zwischenstand und wann er zu sehen war, in Sekunden seit Beginn der Aufnahme.
pub struct Stand {
    pub zeit: f64,
    pub text: String,
}

#[derive(Default)]
pub struct Bilanz {
    /// Je Wort des Endtexts: Sekunden vom Ende des Worts, bis es zum ersten Mal an seiner Stelle stand.
    pub erstes_mal: Vec<f64>,
    /// Dasselbe, bis es dort für immer stand, samt allem davor.
    pub fest: Vec<f64>,
    /// Zeichen, die wieder gelöscht wurden, und Zeichen am Ende.
    pub geloescht: usize,
    pub zeichen: usize,
    /// Diktate, deren Wörter sich den Zeiten nicht zuordnen ließen.
    pub ohne: usize,
}

fn woerter(t: &str) -> Vec<String> {
    let nur = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    t.split_whitespace().map(nur).filter(|w| !w.is_empty()).collect()
}

/// Vorn gleiche Einträge.
fn gleich<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

impl Bilanz {
    /// `enden` ist das Ende jedes Worts im letzten Stand; Satzzeichen und Großschreibung zählen nicht als Unterschied.
    pub fn dazu(&mut self, staende: &[Stand], enden: &[f64]) {
        let Some(letzter) = staende.last() else { return };
        let soll = woerter(&letzter.text);
        if soll.len() != enden.len() {
            self.ohne += 1;
            return;
        }
        let ist: Vec<Vec<String>> = staende.iter().map(|s| woerter(&s.text)).collect();
        for (i, ende) in enden.iter().enumerate() {
            let erst = ist.iter().position(|w| w.get(i) == Some(&soll[i])).unwrap_or(ist.len() - 1);
            let fest = ist.iter().rposition(|w| gleich(w, &soll) <= i).map_or(0, |j| j + 1).min(ist.len() - 1);
            self.erstes_mal.push(staende[erst].zeit - ende);
            self.fest.push(staende[fest].zeit - ende);
        }
        for p in staende.windows(2) {
            let (a, b): (Vec<char>, Vec<char>) = (p[0].text.chars().collect(), p[1].text.chars().collect());
            // Wie im Textfeld: Ersetzt wird nur die geänderte Mitte.
            let vorn = gleich(&a, &b);
            let hinten = a[vorn..].iter().rev().zip(b[vorn..].iter().rev()).take_while(|(x, y)| x == y).count();
            self.geloescht += a.len() - vorn - hinten;
        }
        self.zeichen += letzter.text.chars().count();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zaehlt_erstes_und_festes_erscheinen() {
        let s = |zeit, t: &str| Stand { zeit, text: t.into() };
        let mut b = Bilanz::default();
        b.dazu(&[s(0.5, "Der"), s(1.0, "Der Hunt"), s(1.5, "Der Hund bellt."), s(2.0, "Der Hund, bellt laut.")], &[0.25, 0.75, 1.25, 1.75]);
        assert_eq!(b.erstes_mal, [0.25, 0.75, 0.25, 0.25]);
        assert_eq!(b.fest, [0.25, 0.75, 0.25, 0.25]);
        // „t“, dann „ bell“
        assert_eq!((b.geloescht, b.zeichen), (6, 21));
    }
}
