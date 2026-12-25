//! Hört ein langes Diktat mit dem genauen Modell in gleitenden Fenstern. Bis 2.10 hörte es bei jeder Sprechpause alles noch einmal, bis zu
//! 35 s; das kostet mit jedem Satz mehr. Hier beginnt das Fenster, sobald es voll ist, an einer früheren Pause neu. Die Wörter dahinter hört
//! das Modell noch einmal mit, so hat jedes auf beiden Seiten Zusammenhang; was davor liegt, steht fest.
use crate::stabil::kern;
use crate::wer::abstand;

#[derive(Clone, Copy)]
pub struct Masse {
    /// So viel Ton passt höchstens in ein Fenster.
    pub fenster: usize,
    /// So viel hört das nächste Fenster mindestens noch einmal, wenn es eine passende Pause gibt.
    pub ueberlappt: usize,
}

#[derive(Default)]
pub struct Gleiten {
    /// Wo das Fenster beginnt.
    ab: usize,
    /// Der Text davor.
    davor: String,
    /// Der letzte Text des Fensters.
    text: String,
    /// Die Pausen im Fenster und der Text bis dahin.
    pausen: Vec<(usize, String)>,
}

fn worte(t: &str) -> Vec<&str> {
    t.split_whitespace().collect()
}

/// Wie viele Wörter von `text` zu `vorn` gehören, das nur seinen Anfang hörte.
fn trennen(text: &[&str], vorn: &str) -> usize {
    let kerne = |w: &[&str]| w.iter().map(|w| kern(w)).collect::<Vec<_>>();
    let (t, v) = (kerne(text), kerne(&worte(vorn)));
    let ab = v.len().saturating_sub(4);
    let bis = (v.len() + 4).min(t.len());
    // Bei Gleichstand dort, wo auch das letzte Wort stimmt.
    (ab.min(bis)..=bis).min_by_key(|&n| (2 * abstand(&v, &t[..n]) + usize::from(n == 0 || t.get(n - 1) != v.last()), n.abs_diff(v.len()))).unwrap_or(bis)
}

pub fn verbinden(a: &str, b: &str) -> String {
    [a.trim(), b.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}

impl Gleiten {
    pub fn ab(&self) -> usize {
        self.ab
    }

    /// Rückt das Fenster weiter, wenn die Aufnahme bis `laenge` nicht mehr hineinpasst. `false`, wenn dafür noch eine Stelle fehlt:
    /// Dann muss erst bis zu einer leisen Stelle gehört und mit `pause` gemeldet werden.
    pub fn ruecken(&mut self, laenge: usize, m: Masse) -> bool {
        if laenge - self.ab <= m.fenster {
            return true;
        }
        let passt = |p: &(usize, String)| laenge - p.0 <= m.fenster;
        let i = self.pausen.iter().rposition(|p| passt(p) && laenge - p.0 >= m.ueberlappt).or_else(|| self.pausen.iter().position(passt));
        let Some(i) = i else { return false };
        let alle = worte(&self.text);
        let n = trennen(&alle, &self.pausen[i].1);
        self.davor = verbinden(&self.davor, &alle[..n].join(" "));
        let rest = alle[n..].join(" ");
        self.ab = self.pausen[i].0;
        self.pausen = self.pausen.drain(i + 1..).map(|(wo, t)| (wo, { let w = worte(&t); w[n.min(w.len())..].join(" ") })).collect();
        self.text = rest;
        true
    }

    /// Das Modell hat das Fenster bis `bis` gehört.
    pub fn gehoert(&mut self, text: &str) {
        let mut neu: Vec<String> = worte(text).into_iter().map(String::from).collect();
        // Beginnt das Fenster mitten im Satz, schreibt das Modell das erste Wort trotzdem groß.
        if let (Some(w), Some(alt)) = (neu.first_mut(), worte(&self.text).first())
            && self.ab > 0
            && kern(w) == kern(alt)
            && let (Some(a), Some(b)) = (alt.chars().next(), w.chars().next())
            && a.is_lowercase()
        {
            *w = a.to_string() + &w[b.len_utf8()..];
        }
        self.text = neu.join(" ");
    }

    /// Bis hierher reicht der letzte Text, und hier ist es still.
    pub fn pause(&mut self, bis: usize) {
        if bis > self.ab {
            self.pausen.push((bis, self.text.clone()));
        }
    }

    pub fn fenstertext(&self) -> &str {
        &self.text
    }

    pub fn alles(&self) -> String {
        verbinden(&self.davor, &self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Masse = Masse { fenster: 100, ueberlappt: 30 };

    #[test]
    fn rueckt_an_eine_pause_und_behaelt_alles() {
        let mut g = Gleiten::default();
        g.gehoert("Das ist der Anfang.");
        g.pause(40);
        g.gehoert("Das ist der Anfang, und hier geht es weiter.");
        g.pause(80);
        assert!(g.ruecken(90, M) && g.ab() == 0);
        assert!(g.ruecken(110, M));
        assert_eq!((g.ab(), g.alles().as_str()), (80, "Das ist der Anfang, und hier geht es weiter."));
        let mut g = Gleiten::default();
        g.gehoert("Das ist der Anfang.");
        g.pause(40);
        g.gehoert("Das ist der Anfang, und hier geht es weiter.");
        assert!(g.ruecken(120, M));
        assert_eq!((g.ab(), g.fenstertext()), (40, "und hier geht es weiter."));
        g.gehoert("Und hier geht es weiter mit mehr.");
        assert_eq!(g.alles(), "Das ist der Anfang, und hier geht es weiter mit mehr.");
        assert!(!g.ruecken(300, M));
    }
}
