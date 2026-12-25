//! Schreiben mit Entwurf. Ein Modell, das Stück für Stück schreibt, braucht je Stück einen Durchgang. Gibt es schon einen ähnlichen
//! Text, werden die Stücke, die dort als Nächstes stünden, gemeinsam gerechnet und nur so weit übernommen, wie das Modell sie selbst
//! gewählt hätte. Das Ergebnis ist dasselbe, mit einem Bruchteil der Durchgänge.
use crate::algebra::groesster;
use std::ops::Range;

/// Wie weit ein Durchgang auf Verdacht vorausrechnet. Das hängt davon ab, was ein Stück mehr kostet und was ein Durchgang mehr.
#[derive(Clone, Copy)]
pub struct Weite {
    /// So viele Stücke werden aus der Vorlage übernommen und gemeinsam geprüft.
    pub vor: usize,
    /// Nach einer Änderung werden zusätzlich so viele andere Einstiege mitgerechnet, je bis zu `je_zweig` Stücke.
    pub zweige: usize,
    pub je_zweig: usize,
    /// Hinter der ersten Änderung sagt das Modell auch schon, was es weiter hinten ändern würde. Damit wird die Vorlage gleich
    /// dort verbessert, statt für jede Stelle einen eigenen Durchgang zu brauchen.
    pub nachziehen: bool,
}

/// So weit voraus wird in der Vorlage gesucht, um nach einer geänderten Stelle wieder einzusteigen.
const SUCHE: usize = 8;

/// Laufender Zustand eines Schreibers.
pub trait Stift {
    /// Rechnet `vor` und danach mehrere Fortsetzungen nebeneinander; die Zweige sehen einander nicht. Liefert für das letzte
    /// Stück aus `vor` und für jedes Stück der Zweige der Reihe nach die Punkte aller möglichen Nachfolger. Was davon gilt,
    /// sagt danach `behalten`.
    fn weiter(&mut self, vor: &[u32], zweige: &[&[u32]]) -> Result<Vec<f32>, String>;

    /// Behält vom letzten `weiter` die Stücke in `vor` und die in `zweig`: gezählt über alle Zweige, 0 ist das letzte aus `vor`.
    fn behalten(&mut self, zweig: Range<usize>);
}

/// Schreibt nach `vorspann` immer mit dem wahrscheinlichsten Stück weiter, bis `ende` kommt oder `hoechstens` Stücke dastehen.
/// Das `bool` sagt, ob das Modell selbst zu Ende kam. `worte` ist die Größe des Wortschatzes.
pub fn schreiben(stift: &mut impl Stift, vorspann: &[u32], vorlage: &[u32], ende: u32, worte: usize, hoechstens: usize, weite: Weite) -> Result<(Vec<u32>, bool), String> {
    let mut aus = Vec::new();
    let mut vorlage = vorlage.to_vec();
    let mut hier = 0;
    // Nach einem Stück, das nicht in der Vorlage steht, ist offen, ob es dort etwas ersetzt oder dazukommt.
    let mut offen = false;
    while aus.len() < hoechstens {
        // Nie mehr, als noch Platz ist: Manche Modelle haben nur so viele Stellen.
        let platz = hoechstens - aus.len();
        let zweig = |ab: usize, n: usize| &vorlage[ab..vorlage.len().min(ab + n.min(platz))];
        let mut zweige = vec![zweig(hier, weite.vor)];
        if offen {
            zweige.extend((1..=weite.zweige).filter(|k| hier + k < vorlage.len()).map(|k| zweig(hier + k, weite.je_zweig)));
        }
        let punkte = stift.weiter(if aus.is_empty() { vorspann } else { &aus[aus.len() - 1..] }, &zweige)?;
        let wahl = |i: usize| groesster(&punkte[i * worte..(i + 1) * worte]) as u32;
        // Der Zweig, dem das Modell am weitesten folgt, und das Stück, das es danach selbst wählt.
        let erstes = wahl(0);
        let (mut bester, mut gut, mut danach) = (0..0, 0, erstes);
        let (mut ab, mut start) = (1, hier);
        for (k, z) in zweige.iter().enumerate() {
            let (mut n, mut w) = (0, erstes);
            while w != ende && z.get(n) == Some(&w) {
                w = wahl(ab + n);
                n += 1;
            }
            if n > gut {
                (bester, gut, danach, start) = (ab..ab + n, n, w, hier + k);
            }
            ab += z.len();
        }
        stift.behalten(bester.clone());
        let zweig = zweige.concat()[bester.start.max(1) - 1..bester.end.max(1) - 1].to_vec();
        if weite.nachziehen {
            // Nur der erste Zweig reicht weit genug. Folgt das Modell gar keinem, ist es auch er.
            let n = zweige[0].len();
            if start == hier && gut + 1 < n {
                let sagt: Vec<u32> = (gut + 1..n).map(|i| wahl(1 + i)).collect();
                nachziehen(&mut vorlage, hier + gut + 1, &sagt, ende);
            }
        }
        for w in zweig.into_iter().chain([danach]) {
            if w == ende {
                return Ok((aus, true));
            }
            if aus.len() >= hoechstens {
                break;
            }
            let vorher = aus.last().copied();
            aus.push(w);
            let neu = weiter_in(&vorlage, hier, vorher, w);
            offen = neu == hier;
            hier = neu;
        }
    }
    Ok((aus, false))
}

/// Wo es in der Vorlage nach dem geschriebenen Stück weitergeht: hinter seinem nächsten Vorkommen, sonst dort, wo es am nächsten
/// zusammen mit dem Stück davor steht. Steht es nirgends, hat das Modell etwas eingefügt oder ist mitten in einem geänderten
/// Wort; dann bleibt die Stelle.
fn weiter_in(vorlage: &[u32], hier: usize, vorher: Option<u32>, stueck: u32) -> usize {
    if let Some(i) = vorlage[hier..].iter().take(SUCHE).position(|&v| v == stueck) {
        return hier + i + 1;
    }
    let paare = vorlage.windows(2).enumerate().filter(|(_, p)| Some(p[0]) == vorher && p[1] == stueck);
    paare.map(|(i, _)| i + 2).min_by_key(|i| i.abs_diff(hier)).unwrap_or(hier)
}

/// Verbessert die Vorlage ab `ab` nach dem, was das Modell dort hinter jedem Stück selbst geschrieben hätte.
fn nachziehen(vorlage: &mut Vec<u32>, ab: usize, sagt: &[u32], ende: u32) {
    let (mut neu, mut i) = (Vec::new(), ab);
    while i < ab + sagt.len() {
        neu.push(vorlage[i]);
        let (w, rest) = (sagt[i - ab], &vorlage[i + 1..]);
        i += 1;
        if w == ende || rest.first().is_none_or(|v| *v == w) {
            continue;
        }
        match rest.iter().take(SUCHE).position(|v| *v == w) {
            Some(weg) => i += weg,
            None => {
                neu.push(w);
                i += 1;
            }
        }
    }
    let bis = i.min(vorlage.len());
    vorlage.splice(ab..bis, neu);
}

/// Je Stück eines Durchgangs sein Zweig (0 für `vor`) und seine Stelle im Text, wenn davor schon `da` Stücke stehen.
pub fn orte(da: usize, vor: usize, zweige: &[&[u32]]) -> Vec<(usize, usize)> {
    let mut ort: Vec<_> = (0..vor).map(|i| (0, da + i)).collect();
    for (z, stuecke) in zweige.iter().enumerate() {
        ort.extend((0..stuecke.len()).map(|i| (z + 1, da + vor + i)));
    }
    ort
}

/// Ob Zeile `i` des Durchgangs die Spalte `j` sieht: alles, was schon stand, und davor Liegendes aus dem eigenen Zweig.
pub fn sichtbar(ort: &[(usize, usize)], da: usize, i: usize, j: usize) -> bool {
    let (zweig, stelle) = ort[i];
    let (anderer, dort) = if j < da { (0, j) } else { ort[j - da] };
    dort <= stelle && (anderer == 0 || anderer == zweig)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zieht_die_vorlage_nach() {
        let mut v = vec![1, 2, 3, 4, 5, 6, 7];
        // Hinter 2 will das Modell 9 statt 3, hinter 4 gleich 6.
        nachziehen(&mut v, 1, &[9, 4, 6, 6], 0);
        assert_eq!(v, [1, 2, 9, 4, 6, 7]);
        let mut v = vec![1, 2, 3];
        nachziehen(&mut v, 1, &[8, 0], 0);
        assert_eq!(v, [1, 2, 8]);
    }

    #[test]
    fn findet_in_die_vorlage_zurueck() {
        let v = [9, 5, 6, 7, 5, 1];
        assert_eq!(weiter_in(&v, 1, None, 5), 2);
        assert_eq!(weiter_in(&v, 2, Some(9), 8), 2);
        assert_eq!(weiter_in(&v, 2, None, 5), 5);
        assert_eq!(weiter_in(&v, 6, Some(7), 1), 6);
        // Weit weg, aber mit demselben Stück davor.
        assert_eq!(weiter_in(&v, 6, Some(5), 6), 3);
    }
}
