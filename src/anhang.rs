//! Mitschreiben, wo nichts zurückzulesen und die Rücktaste nicht sicher ist: Fernsteuerungen, virtuelle Rechner, eigene Oberflächen.
//! Hier wird nur angehängt und nie gelöscht. Geschrieben wird, was in einer Sprechpause feststeht oder schon weit genug zurückliegt.
//! Ändert sich danach noch etwas davor, bleibt es stehen; dafür kann nichts Fremdes verschwinden.
use crate::live::{Ende, Sitzung, Zielfeld};
use crate::wer::abstand;

/// So viele Wörter am Ende kann das schnelle Modell noch ändern. Meist kommt vorher eine Pause, und das genaue legt alles fest.
pub const VORLAEUFIG: usize = 12;
/// Beim genauen Modell mitten im Satz sind es weniger: In 99 von 100 Ständen bleiben alle bis auf die letzten vier.
pub const VORLAEUFIG_GENAU: usize = 5;
/// So weit zurück wird verglichen. Mehr ist nicht nötig, um die Stelle wiederzufinden.
const RUECKBLICK: usize = 40;
const SATZZEICHEN: [char; 7] = ['.', ',', ';', ':', '?', '!', '…'];

pub struct Anhang<F>(Sitzung<F>);

/// Wörter samt ihrer Stelle im Text.
fn woerter(t: &str) -> Vec<(usize, &str)> {
    t.split_whitespace().map(|w| (w.as_ptr() as usize - t.as_ptr() as usize, w)).collect()
}

/// Wie teuer ist es, wenn `a` jetzt `b` heißt? Ein ganz anderes Wort kostet mehr als ein weggefallenes.
fn tausch(a: &str, b: &str) -> f64 {
    let kern = |w: &str| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).map(String::from).collect::<Vec<_>>();
    let (a, b) = (kern(a), kern(b));
    if a == b { 0.0 } else { 0.25 + 0.9 * abstand(&a, &b) as f64 / a.len().max(b.len()) as f64 }
}

/// Was hinter `da` noch fehlt, damit dort `neu` steht. Weicht `neu` vorn ab, wird die Stelle gesucht, an der es weitergeht.
fn fehlt<'a>(da: &str, neu: &'a str) -> &'a str {
    if let Some(rest) = neu.strip_prefix(da) {
        return rest;
    }
    let (alt, neue) = (woerter(da), woerter(neu));
    let ab = alt.len().saturating_sub(RUECKBLICK);
    let von = if ab == 0 { 0 } else { ab.saturating_sub(RUECKBLICK / 2).min(neue.len()) };
    let fenster = &neue[von..neue.len().min(alt.len() + RUECKBLICK / 2).max(von)];
    // Kosten, die Wörter bis hier auf die ersten j des Fensters abzubilden. Liegt der Anfang weiter vorn, ist er beliebig.
    let mut kosten: Vec<f64> = (0..=fenster.len()).map(|j| if ab == 0 { j as f64 } else { 0.0 }).collect();
    for (_, a) in &alt[ab..] {
        let mut schraeg = kosten[0];
        kosten[0] += 1.0;
        for (j, (_, b)) in fenster.iter().enumerate() {
            let k = (schraeg + tausch(a, b)).min(kosten[j + 1] + 1.0).min(kosten[j] + 1.0);
            schraeg = std::mem::replace(&mut kosten[j + 1], k);
        }
    }
    let bis = (0..kosten.len()).min_by(|a, b| kosten[*a].total_cmp(&kosten[*b])).unwrap_or(0);
    let Some((ort, wort)) = (von + bis).checked_sub(1).map(|i| neue[i]) else { return neu };
    // Das Satzzeichen hinter dem letzten Wort kommt mitunter erst jetzt.
    let letztes = alt.last().map_or("", |w| w.1);
    let ganz = wort.strip_prefix(letztes).filter(|r| r.chars().all(|c| SATZZEICHEN.contains(&c))).map_or(wort.len(), |_| letztes.len());
    &neu[ort + ganz..]
}

/// `da` samt dem, was hinter ihm bis zum Ende von `text` noch fehlt.
pub fn ergaenzt(da: &str, text: &str) -> String {
    // Umbrüche am Ende stehen schon da und kommen nicht noch einmal.
    let worte = da.trim_end_matches('\n');
    let (mut rest, da_schon) = (fehlt(worte, text), da.len() - worte.len());
    for _ in 0..da_schon {
        rest = rest.strip_prefix('\n').unwrap_or(rest);
    }
    format!("{da}{rest}")
}

impl<F: Zielfeld> Anhang<F> {
    pub fn neu(s: Sitzung<F>) -> Self {
        Self(s)
    }

    pub fn hat_text(&self) -> bool {
        self.0.hat_text()
    }

    /// Ein Zwischenstand. Die letzten `offen` Wörter warten noch; 0 heißt, dass eine Pause ihn bestätigt hat.
    pub fn mitschreiben(&mut self, text: &str, offen: usize) -> Result<(), Ende> {
        if offen == 0 && text.ends_with('\n') {
            // Nach „neue Zeile“ ist auch der Satz davor zu Ende.
            return self.fertig(text);
        }
        let w = woerter(text);
        let n = w.len().saturating_sub(offen);
        let Some((ort, wort)) = n.checked_sub(1).map(|i| w[i]) else { return Ok(()) };
        // Ob dort ein Satz endet, zeigt erst, was danach kommt.
        self.fertig(&text[..ort + wort.trim_end_matches(SATZZEICHEN).len()])
    }

    /// Steht genau `text` da, oder ließ sich etwas nicht mehr ändern?
    pub fn gleicht(&self, text: &str) -> bool {
        self.0.eigenes().split_whitespace().eq(text.split_whitespace())
    }

    pub fn fertig(&mut self, text: &str) -> Result<(), Ende> {
        let ganz = ergaenzt(self.0.eigenes(), text);
        self.0.setzen(&ganz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::{Stand, nur_text};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Nimmt nur Text am Ende an, wie blind getippt.
    #[derive(Clone, Default)]
    struct Blind(Rc<RefCell<String>>);

    impl Zielfeld for Blind {
        fn lesen(&mut self) -> Option<Stand> {
            Some(nur_text(&self.0.borrow()))
        }
        fn waehlen(&mut self, _: usize, _: usize) -> bool {
            panic!("hier wird nie etwas ersetzt")
        }
        fn schreiben(&mut self, text: &str, _: &Stand) -> Result<(), String> {
            self.0.borrow_mut().push_str(text);
            Ok(())
        }
    }

    #[test]
    fn findet_die_stelle_wieder() {
        assert_eq!(fehlt("", "Das ist"), "Das ist");
        assert_eq!(fehlt("Das ist", "Das ist gut."), " gut.");
        assert_eq!(fehlt("Das Haus ist", "Das Maus ist, denke ich, grau."), ", denke ich, grau.");
        assert_eq!(fehlt("Wasser über den Darm", "Das Wasser über den Damm. Und"), " Und");
        assert_eq!(fehlt("Das ist gut so", "Das ist gut"), "");
        // Nach „lösch das“ geht es hinter dem ersten Satz weiter.
        assert_eq!(fehlt("Eins ist da. Falsch gesagt", "Eins ist da. Zwei"), " Zwei");
        let lang = (0..300).map(|i| format!("wort{i}")).collect::<Vec<_>>();
        let da = lang[..250].join(" ").replace("wort240", "Ort");
        assert_eq!(fehlt(&da, &lang.join(" ")), format!(" {}", lang[250..].join(" ")));
    }

    #[test]
    fn umbruch_am_ende_kommt_einmal() {
        let f = Blind::default();
        let mut a = Anhang::neu(Sitzung::beginnen(f.clone()).unwrap());
        a.mitschreiben("Eins ist da.\n", 0).unwrap();
        assert_eq!(*f.0.borrow(), "Eins ist da.\n");
        a.fertig("Eins ist da.\nZwei").unwrap();
        assert_eq!(*f.0.borrow(), "Eins ist da.\nZwei");
        assert_eq!(ergaenzt("Eins ist Darm.\n", "Eins ist Damm.\nZwei"), "Eins ist Darm.\nZwei");
        assert_eq!(ergaenzt("Eins\n", "Eins\n\nZwei"), "Eins\n\nZwei");
    }

    #[test]
    fn haengt_nur_an() {
        let f = Blind::default();
        let mut a = Anhang::neu(Sitzung::beginnen(f.clone()).unwrap());
        a.mitschreiben("Heute prüfen wir", VORLAEUFIG).unwrap();
        assert!(!a.hat_text());
        a.mitschreiben("Heute prüfen wir die Größe.", 0).unwrap();
        assert_eq!(*f.0.borrow(), "Heute prüfen wir die Größe");
        a.mitschreiben("Heute prüfen wir die Größe, und zwar von eins zwei drei vier fünf sechs sieben acht neun zehn", VORLAEUFIG).unwrap();
        assert_eq!(*f.0.borrow(), "Heute prüfen wir die Größe, und");
        a.fertig("Heute prüfe ich die Größe, und zwar jetzt.").unwrap();
        assert_eq!(*f.0.borrow(), "Heute prüfen wir die Größe, und zwar jetzt.");
        assert!(a.gleicht("Heute prüfen wir\ndie Größe, und zwar jetzt.") && !a.gleicht("Heute prüfe ich die Größe, und zwar jetzt."));
    }
}
