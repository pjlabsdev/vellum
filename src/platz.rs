//! Wo die Diktatanzeige steht: außen am Rand des Textfelds, möglichst nah an der Maus, nie auf dem Text und nie außerhalb
//! des Bildschirms. Reine Rechnung in Punkten, y nach oben.

/// Abstand zum Feld und zum Bildschirmrand.
const LUFT: f64 = 8.0;
/// So nah am Feld gilt die Maus noch als „beim Feld“.
const NAH: f64 = 80.0;
/// Ohne bekanntes Feld bleibt so viel Platz zu Maus oder Schreibmarke, damit die Zeile dort lesbar ist.
const ZEILE: f64 = 28.0;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Kasten {
    pub x: f64,
    pub y: f64,
    pub b: f64,
    pub h: f64,
}

impl Kasten {
    pub fn neu(x: f64, y: f64, b: f64, h: f64) -> Self {
        Kasten { x, y, b, h }
    }

    pub fn mitte(&self) -> (f64, f64) {
        (self.x + self.b / 2.0, self.y + self.h / 2.0)
    }

    pub fn groesser(&self, x: f64, y: f64) -> Self {
        Kasten::neu(self.x - x, self.y - y, self.b + 2.0 * x, self.h + 2.0 * y)
    }

    pub fn enthaelt(&self, p: (f64, f64)) -> bool {
        p.0 >= self.x && p.0 <= self.x + self.b && p.1 >= self.y && p.1 <= self.y + self.h
    }

    /// Gemeinsame Fläche, falls es eine gibt.
    pub fn schnitt(&self, a: &Kasten) -> Option<Kasten> {
        let (x, y) = (self.x.max(a.x), self.y.max(a.y));
        let (b, h) = ((self.x + self.b).min(a.x + a.b) - x, (self.y + self.h).min(a.y + a.h) - y);
        (b > 0.0 && h > 0.0).then_some(Kasten { x, y, b, h })
    }

    fn darin(&self, a: &Kasten) -> bool {
        self.x >= a.x && self.y >= a.y && self.x + self.b <= a.x + a.b && self.y + self.h <= a.y + a.h
    }

    /// Nächster Punkt des Kastens.
    fn naechster(&self, p: (f64, f64)) -> (f64, f64) {
        (p.0.clamp(self.x, self.x + self.b), p.1.clamp(self.y, self.y + self.h))
    }
}

/// Was über die Umgebung bekannt ist. Das Feld ist nur sein sichtbarer Teil.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Umgebung {
    pub feld: Option<Kasten>,
    pub marke: Option<Kasten>,
    pub maus: (f64, f64),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Platz {
    pub kasten: Kasten,
    /// Die Anzeige steht über dem, was sie nicht verdecken darf, und kommt darum von oben.
    pub oben: bool,
}

/// Was die Anzeige nicht verdecken darf: das Feld. Füllt es den Bildschirm, wenigstens die Zeile, in der gerade geschrieben wird.
fn tabu(u: &Umgebung, innen: bool) -> Option<Kasten> {
    match (u.feld, innen) {
        (Some(f), false) => Some(f),
        (Some(f), true) => Some(u.marke.map_or(Kasten::neu(f.x, u.maus.1 - 10.0, f.b, 20.0), |m| Kasten::neu(f.x, m.y, f.b, m.h)).groesser(0.0, 4.0)),
        (None, _) => u.marke.map(|m| m.groesser(0.0, 4.0)),
    }
}

/// Zeichnet sich ab, dass die Anzeige dort nicht bleiben kann, weil das Feld gewachsen oder das Fenster gewandert ist?
pub fn stoert(p: &Platz, u: &Umgebung) -> bool {
    let Some(f) = u.feld else { return tabu(u, false).is_some_and(|t| t.schnitt(&p.kasten).is_some()) };
    let innen = p.kasten.darin(&f);
    let weg = tabu(u, innen).is_some_and(|t| t.schnitt(&p.kasten).is_some());
    weg || f.groesser(6.0 * LUFT, 6.0 * LUFT).schnitt(&p.kasten).is_none()
}

/// Der Bildschirm, auf dem geschrieben wird.
pub fn schirm(u: &Umgebung, alle: &[Kasten]) -> Option<Kasten> {
    let anteil = |s: &Kasten| u.feld.or(u.marke).and_then(|f| f.schnitt(s)).map_or(0.0, |k| k.b * k.h);
    let groesster = alle.iter().copied().max_by(|a, b| anteil(a).total_cmp(&anteil(b)))?;
    if anteil(&groesster) > 0.0 {
        return Some(groesster);
    }
    let weg = |s: &Kasten| abstand(s.naechster(u.maus), u.maus);
    alle.iter().copied().min_by(|a, b| weg(a).total_cmp(&weg(b)))
}

fn abstand(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Wie `clamp`, nur steht der Wert mittig, wenn kein Platz ist.
fn klemmen(w: f64, von: f64, bis: f64) -> f64 {
    if von <= bis { w.clamp(von, bis) } else { (von + bis) / 2.0 }
}

pub fn platz(u: &Umgebung, schirm: Kasten, (b, h): (f64, f64)) -> Platz {
    let frei = schirm.groesser(-LUFT / 2.0, -LUFT / 2.0);
    let auf_schirm = |x: f64, y: f64| Kasten::neu(klemmen(x, frei.x, frei.x + frei.b - b), klemmen(y, frei.y, frei.y + frei.h - h), b, h);
    let feld = u.feld.and_then(|f| f.schnitt(&schirm));
    let Some(f) = feld else {
        // Die App verrät ihr Feld nicht: unter die Schreibmarke oder die Maus, unten am Bildschirm darüber.
        let (x, unten, oben) = u.marke.map_or((u.maus.0, u.maus.1 - ZEILE, u.maus.1 + ZEILE), |m| (m.mitte().0, m.y - LUFT, m.y + m.h + LUFT));
        let drueber = unten - h < frei.y;
        return Platz { kasten: auf_schirm(x - b / 2.0, if drueber { oben } else { unten - h }), oben: drueber };
    };
    let anker = if f.groesser(NAH, NAH).enthaelt(u.maus) { f.naechster(u.maus) } else { u.marke.map_or_else(|| f.naechster(u.maus), |m| f.naechster(m.mitte())) };
    let naechster = |k: &(Kasten, bool), l: &(Kasten, bool)| abstand(k.0.mitte(), anker).total_cmp(&abstand(l.0.mitte(), anker));

    let x = klemmen(anker.0 - b / 2.0, f.x, f.x + f.b - b);
    let y = klemmen(anker.1 - h / 2.0, f.y, f.y + f.h - h);
    let aussen = [(x, f.y - LUFT - h, false), (x, f.y + f.h + LUFT, true), (f.x - LUFT - b, y, false), (f.x + f.b + LUFT, y, false)]
        .map(|(x, y, oben)| (auf_schirm(x, y), oben))
        .into_iter()
        .filter(|(k, _)| k.darin(&frei) && k.schnitt(&f).is_none())
        .min_by(naechster);
    if let Some((kasten, oben)) = aussen {
        return Platz { kasten, oben };
    }
    // Das Feld füllt den Bildschirm. Am rechten Rand steht am seltensten Text; darunter bleiben ein paar Zeilen Platz zum Weiterschreiben.
    let zeile = tabu(&Umgebung { feld: Some(f), marke: u.marke.filter(|m| m.schnitt(&f).is_some()), maus: anker }, true).unwrap_or(f);
    let rechts = f.x + f.b - 2.0 * LUFT - b;
    let luft = 3.0 * zeile.h.min(ZEILE);
    let innen = [(zeile.y - luft - h, false), (f.y + 2.0 * LUFT, false), (zeile.y + zeile.h + LUFT, true), (f.y + f.h - 2.0 * LUFT - h, true)]
        .map(|(y, oben)| (auf_schirm(rechts, y), oben))
        .into_iter()
        .find(|(k, _)| k.darin(&f) && k.schnitt(&zeile).is_none());
    let (kasten, oben) = innen.unwrap_or((auf_schirm(rechts, f.y), false));
    Platz { kasten, oben }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::einstellungen::Groesse;
    const SCHIRM: Kasten = Kasten { x: 0.0, y: 60.0, b: 1512.0, h: 890.0 };
    const PILLE: (f64, f64) = (144.0, 40.0);

    fn bei(feld: Kasten, marke: Option<Kasten>, maus: (f64, f64)) -> Platz {
        platz(&Umgebung { feld: Some(feld), marke, maus }, SCHIRM, PILLE)
    }

    #[test]
    fn nie_auf_dem_feld_und_nie_ausserhalb() {
        // Viele Lagen, Größen und Mausorte; ein kleiner fester Zufall genügt.
        let mut z = 7u64;
        let mut wurf = |bis: f64| {
            z = z.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (z >> 33) as f64 / (1u64 << 31) as f64 * bis
        };
        for i in 0..20_000 {
            let m = Groesse::ALLE[i % 3].mass();
            let pille = (PILLE.0 * m, PILLE.1 * m);
            let (quer, hoch) = (pille.0 + 16.0, pille.1 + 20.0);
            let f = Kasten::neu(wurf(1600.0) - 100.0, wurf(1000.0) - 50.0, 20.0 + wurf(1500.0), 14.0 + wurf(900.0));
            let u = Umgebung { feld: Some(f), marke: None, maus: (wurf(1512.0), wurf(982.0)) };
            let p = platz(&u, SCHIRM, pille);
            assert!(p.kasten.darin(&SCHIRM), "{u:?} {p:?}");
            let Some(f) = f.schnitt(&SCHIRM) else { continue };
            let passt = f.x - SCHIRM.x > quer || SCHIRM.x + SCHIRM.b - f.x - f.b > quer || f.y - SCHIRM.y > hoch || SCHIRM.y + SCHIRM.h - f.y - f.h > hoch;
            assert!(!passt || p.kasten.schnitt(&f).is_none(), "{u:?} {p:?}");
            assert!(!passt || !stoert(&p, &u) || u.feld != Some(f), "gleich wieder weg: {u:?} {p:?}");
        }
    }

    #[test]
    fn nah_an_der_maus() {
        let f = Kasten::neu(200.0, 400.0, 900.0, 60.0);
        // Maus unten im Feld: darunter, auf ihrer Höhe. Oben: darüber.
        assert_eq!(bei(f, None, (500.0, 410.0)), Platz { kasten: Kasten::neu(428.0, 352.0, 144.0, 40.0), oben: false });
        assert_eq!(bei(f, None, (500.0, 455.0)), Platz { kasten: Kasten::neu(428.0, 468.0, 144.0, 40.0), oben: true });
        // Ist die Maus woanders, zählt die Schreibmarke.
        let p = bei(f, Some(Kasten::neu(900.0, 405.0, 1.0, 18.0)), (100.0, 900.0));
        assert_eq!(p.kasten.mitte().0, 900.5);
    }

    #[test]
    fn feld_unten_am_schirm() {
        let p = bei(Kasten::neu(300.0, 65.0, 800.0, 40.0), None, (600.0, 70.0));
        assert!(p.oben && p.kasten.y >= 105.0);
    }

    #[test]
    fn grosses_feld_weicht_der_zeile_aus() {
        let marke = Kasten::neu(300.0, 500.0, 1.0, 18.0);
        let u = Umgebung { feld: Some(SCHIRM), marke: Some(marke), maus: (320.0, 505.0) };
        let p = platz(&u, SCHIRM, PILLE);
        assert!(p.kasten.darin(&SCHIRM) && p.kasten.x > 1300.0 && p.kasten.y + p.kasten.h < 500.0 && !stoert(&p, &u));
        // Der Text wächst bis zur Anzeige: Sie weicht aus und steht wieder frei.
        let u = Umgebung { marke: Some(Kasten { y: p.kasten.y + 10.0, ..marke }), ..u };
        assert!(stoert(&p, &u) && !stoert(&platz(&u, SCHIRM, PILLE), &u));
        // Ganz unten steht sie über der Zeile.
        let u = Umgebung { marke: Some(Kasten { y: 66.0, ..marke }), ..u };
        assert!(platz(&u, SCHIRM, PILLE).oben && !stoert(&platz(&u, SCHIRM, PILLE), &u));
    }

    #[test]
    fn wachsendes_feld_und_ruhe() {
        let f = Kasten::neu(200.0, 400.0, 900.0, 40.0);
        let u = Umgebung { feld: Some(f), marke: None, maus: (500.0, 435.0) };
        let p = platz(&u, SCHIRM, PILLE);
        // Die Maus allein bewegt nichts, ein Feld, das in die Anzeige wächst, schon.
        assert!(!stoert(&p, &Umgebung { maus: (1000.0, 100.0), ..u }));
        let u = Umgebung { feld: Some(Kasten { h: 90.0, ..f }), ..u };
        assert!(stoert(&p, &u) && !stoert(&platz(&u, SCHIRM, PILLE), &u));
    }

    #[test]
    fn ohne_feld_bei_der_maus() {
        let p = platz(&Umgebung { maus: (700.0, 500.0), ..Umgebung::default() }, SCHIRM, PILLE);
        assert_eq!(p.kasten, Kasten::neu(628.0, 432.0, 144.0, 40.0));
        assert!(platz(&Umgebung { maus: (1511.0, 61.0), ..Umgebung::default() }, SCHIRM, PILLE).oben);
        let zweiter = Kasten::neu(1512.0, 0.0, 1920.0, 1055.0);
        assert_eq!(schirm(&Umgebung { maus: (2000.0, 300.0), ..Umgebung::default() }, &[SCHIRM, zweiter]), Some(zweiter));
        assert_eq!(schirm(&Umgebung { feld: Some(Kasten::neu(1400.0, 100.0, 400.0, 50.0)), ..Umgebung::default() }, &[SCHIRM, zweiter]), Some(zweiter));
    }
}
