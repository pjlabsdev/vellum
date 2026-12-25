//! Der Text eines laufenden Diktats: vorn, was das genaue Modell in einer Sprechpause schon festgelegt hat, dahinter, was das schnelle
//! seitdem mitschreibt. Ist das genaue Modell geladen, hört es auch mitten im Satz mit; dann gilt sein Text, und das schnelle hängt nur an,
//! was seit dem letzten genauen Stand dazukam. Am Ende hört das genaue Modell trotzdem alles im Zusammenhang; hier geht es nur darum, wann der Text dasteht.
use crate::fortlaufend::Fortlaufend;
use crate::stabil::{Stabil, kern};
use crate::takt::{NEBENBEI, UEBERBRUECKEN, VERALTET};

/// Kürzer ist nach der Pause noch nichts zu verstehen.
const ZU_KURZ: usize = 4800;

/// Schneller spricht niemand, in Wörtern je Sekunde.
const HOECHSTENS: usize = 6;
/// So viele Wörter am Ende dürfen beide Modelle verschieden hören, und die Stelle zum Anhängen findet sich noch.
const SUCHEN: usize = 6;

#[derive(Default)]
pub struct Mitschrift {
    schnell: Fortlaufend,
    /// Wie viel Ton das schnelle Modell zuletzt gehört hat.
    gehoert: usize,
    stabil: Stabil,
    /// Bis wohin das genaue Modell gehört hat, und sein Text.
    bis: usize,
    fest: String,
    rest: String,
    /// Bis wohin das genaue Modell mitten im Satz mitgehört hat, und der ganze Text bis dahin.
    mitgehoert: Option<(usize, String)>,
    genau: Option<Stabil>,
    /// Was gerade angezeigt wird.
    gezeigt: String,
}

/// `genau` samt dem, was `schnell` danach noch hört; die ersten `davor` Wörter von `genau` kennt `schnell` nicht. `None`, wenn sich keine
/// gemeinsame Stelle findet.
fn anstuecken(genau: &str, schnell: &str, davor: usize) -> Option<String> {
    let (g, s): (Vec<&str>, Vec<&str>) = (genau.split_whitespace().collect(), schnell.split_whitespace().collect());
    let gleich = |a: &str, b: &str| kern(a) == kern(b);
    for weg in 0..SUCHEN.min(g.len().saturating_sub(1)) {
        let [.., a, b] = g[..g.len() - weg] else { break };
        // Zwei Wörter in Folge, möglichst dort, wo sie der Zahl nach stehen müssten. Weiter hinten kommen dieselben zwei in einem langen Text
        // leicht noch einmal vor, und alles dazwischen fiele weg.
        let etwa = (g.len() - weg - 2).saturating_sub(davor);
        let stellen = s.windows(2).enumerate().filter(|(_, f)| gleich(f[0], a) && gleich(f[1], b)).map(|(i, _)| i);
        if let Some(i) = stellen.min_by_key(|i| i.abs_diff(etwa)).filter(|i| i.abs_diff(etwa) <= SUCHEN + etwa / 8) {
            let neu = s.get(i + 2 + weg..).unwrap_or_default();
            // Den Satz schließt das genaue Modell immer erst einmal ab.
            let g = if neu.is_empty() { genau } else { genau.trim_end_matches(['.', '?', '!']) };
            return Some(verbinden(g, &neu.join(" ")));
        }
    }
    None
}

fn verbinden(a: &str, b: &str) -> String {
    [a.trim(), b.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}

impl Mitschrift {
    /// Hört mit dem schnellen Modell, was seit dem Festgelegten dazukam. `samples` ist immer die ganze Aufnahme bis jetzt.
    pub fn hoeren(&mut self, samples: &[f32], fenster: usize, stueck: impl FnMut(&[f32]) -> Result<String, String>, korrigieren: impl Fn(&str) -> String) -> Result<(), String> {
        self.gehoert = samples.len();
        let rest = &samples[self.bis.min(samples.len())..];
        if self.bis == 0 || rest.len() >= ZU_KURZ {
            self.rest = korrigieren(&self.schnell.text(rest, fenster, stueck)?);
        }
        Ok(())
    }

    pub fn text(&self) -> String {
        verbinden(&self.fest, &self.rest)
    }

    /// Der Text am Ende, wenn das genaue Modell nicht rechtzeitig fertig wird. So weit es schon mitgehört hat, bleibt seine Fassung, denn
    /// die steht bereits im Feld. Mit `text` würde dort alles ab dem ersten abweichenden Wort neu geschrieben.
    pub fn am_ende(&self) -> String {
        let davor = self.fest.split_whitespace().count();
        self.mitgehoert.as_ref().and_then(|(_, t)| anstuecken(t, &self.rest, davor)).unwrap_or_else(|| self.text())
    }

    /// So viele Wörter können in `text` noch fehlen, wenn die Aufnahme inzwischen `laenge` Werte lang ist.
    pub fn ungehoert(&self, laenge: usize) -> usize {
        (laenge.saturating_sub(self.gehoert.max(self.bis)) * HOECHSTENS).div_ceil(16_000)
    }

    /// Neuer Text zum Anzeigen, siehe `Stabil::neu`.
    pub fn anzeige(&mut self, laenge: usize, frisch: usize, vorn: bool) -> Option<String> {
        let neu = match (&self.mitgehoert, &mut self.genau) {
            (Some((bis, _)), _) if laenge < bis + VERALTET => None,
            (Some((_, t)), Some(s)) => anstuecken(t, &self.rest, self.fest.split_whitespace().count()).and_then(|t| s.neu(&t, frisch, false)),
            _ => self.stabil.neu(&self.rest, frisch, vorn).map(|t| verbinden(&self.fest, &t)),
        };
        self.zeigen(neu)
    }

    /// Das genaue Modell hat mitten im Satz alles bis `bis` gehört.
    pub fn mitgehoert(&mut self, bis: usize, text: String, vorn: bool) -> Option<String> {
        if bis <= self.bis {
            return None;
        }
        let neu = self.genau.get_or_insert_with(|| Stabil::genau(&self.gezeigt)).neu(&text, 0, vorn);
        self.mitgehoert = Some((bis, text));
        self.zeigen(neu)
    }

    /// Schreibt das genaue Modell gerade selbst mit?
    pub fn genau_dabei(&self, laenge: usize) -> bool {
        self.mitgehoert.as_ref().is_some_and(|m| laenge < m.0 + VERALTET)
    }

    /// Lohnt es, mit dem schnellen Modell weiterzuhören? Schreibt das genaue mit, genügt das ab und zu.
    pub fn schnell_faellig(&self, laenge: usize) -> bool {
        let abstand = if self.genau_dabei(laenge) { NEBENBEI } else if self.bis > 0 || self.mitgehoert.is_some() { UEBERBRUECKEN } else { 0 };
        laenge >= self.gehoert + abstand
    }

    fn zeigen(&mut self, neu: Option<String>) -> Option<String> {
        if let Some(t) = &neu {
            self.gezeigt.clone_from(t);
        }
        neu
    }

    /// Das genaue Modell hat alles bis `bis` gehört.
    pub fn festlegen(&mut self, bis: usize, text: String) {
        *self = Self { bis, gehoert: self.gehoert, gezeigt: text.clone(), fest: text, ..Self::default() };
    }

    pub fn bis(&self) -> usize {
        self.bis
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schreibt_hinter_dem_festgelegten_weiter() {
        let mut m = Mitschrift::default();
        let gleich = |t: &str| t.to_string();
        m.hoeren(&[0.0; 9000], 48_000, |s| Ok(format!("Wasser über den Darm {}", s.len())), gleich).unwrap();
        assert_eq!(m.anzeige(9000, 0, true), None);
        assert_eq!(m.anzeige(9000, 0, true).as_deref(), Some("Wasser über den Darm 9000"));
        m.festlegen(9000, "Wasser über den Damm.".into());
        // Gleich nach der Pause gibt es noch nichts zu hören.
        m.hoeren(&[0.0; 9100], 48_000, |_| panic!("zu früh"), gleich).unwrap();
        assert_eq!((m.text().as_str(), m.anzeige(9000, 0, true)), ("Wasser über den Damm.", None));
        m.hoeren(&[0.0; 15_000], 48_000, |s| Ok(format!(" Und {}", s.len())), gleich).unwrap();
        assert_eq!(m.anzeige(9000, 0, true), None);
        assert_eq!(m.anzeige(9000, 0, true).as_deref(), Some("Wasser über den Damm. Und 6000"));
        assert_eq!(m.text(), "Wasser über den Damm. Und 6000");
    }

    #[test]
    fn genaues_schreibt_mit_und_schnelles_ueberbrueckt() {
        let mut m = Mitschrift::default();
        let gleich = |t: &str| t.to_string();
        (0..2).for_each(|_| drop(m.mitgehoert(12_000, "Wasser läuft über.".into(), true)));
        assert_eq!(m.mitgehoert(14_000, "Wasser läuft über den".into(), true).as_deref(), Some("Wasser läuft über den"));
        assert_eq!(m.mitgehoert(16_000, "Wasser läuft über den Damm.".into(), true).as_deref(), Some("Wasser läuft über den Damm"));
        m.hoeren(&[0.0; 20_000], 48_000, |_| Ok("Wasser lauft über den Darm und dann".into()), gleich).unwrap();
        assert!(m.genau_dabei(20_000));
        assert_eq!(m.anzeige(20_000, 0, true), None);
        assert!(!m.schnell_faellig(23_000) && m.schnell_faellig(25_000));
        assert_eq!((m.ungehoert(20_000), m.ungehoert(24_000)), (0, 2));
        assert!(!m.genau_dabei(23_400));
        assert_eq!(m.anzeige(23_400, 0, true).as_deref(), Some("Wasser läuft über den Damm und dann"));
        m.festlegen(24_000, "Wasser läuft über den Damm und dann.".into());
        // Was vor der Pause gehört wurde, kommt zu spät.
        assert_eq!(m.mitgehoert(22_000, "Wasser".into(), true), None);
        assert_eq!(m.mitgehoert(30_000, "Wasser läuft über den Damm und dann ab.".into(), true).as_deref(), Some("Wasser läuft über den Damm und dann ab"));
    }

    #[test]
    fn stueckt_an_gemeinsamer_stelle_an() {
        assert_eq!(anstuecken("Das ist der", "das ist der Text", 0).as_deref(), Some("Das ist der Text"));
        assert_eq!(anstuecken("Geht das auf?", "geht das auf nächste", 0).as_deref(), Some("Geht das auf nächste"));
        assert_eq!(anstuecken("Das ist der", "ganz was anderes", 0), None);
        assert_eq!(anstuecken("Das", "Das ist", 0), None);
        assert_eq!(anstuecken("Das ist der", "das ist", 0).as_deref(), Some("Das ist der"));
    }

    #[test]
    fn kommt_ein_wortpaar_noch_einmal_vor_faellt_nichts_weg() {
        let lang = "wir gehen und dann reden wir noch lange über alles was heute wichtig war und dann essen wir";
        assert_eq!(anstuecken("Wir gehen und dann", lang, 0).as_deref(), Some("Wir gehen und dann reden wir noch lange über alles was heute wichtig war und dann essen wir"));
        // Nur weit weg vorhanden: lieber gar nicht anstücken.
        assert_eq!(anstuecken("Los und dann", "a b c d e f g h i j k l und dann", 0), None);
        // Was schon festliegt, hört das schnelle nicht noch einmal.
        assert_eq!(anstuecken("Eins zwei drei vier fünf sechs sieben acht neun. Und dann", "und dann weiter", 9).as_deref(), Some("Eins zwei drei vier fünf sechs sieben acht neun. Und dann weiter"));
    }

    #[test]
    fn am_ende_bleibt_was_das_genaue_schon_schrieb() {
        let mut m = Mitschrift::default();
        m.mitgehoert(14_000, "Wasser läuft über den".into(), true);
        m.hoeren(&[0.0; 40_000], 48_000, |_| Ok("Wasser lauft über den Darm und dann".into()), |t| t.into()).unwrap();
        assert_eq!(m.am_ende(), "Wasser läuft über den Darm und dann");
        assert_eq!(m.text(), "Wasser lauft über den Darm und dann");
    }
}
