//! Wo die Diktatanzeige steht: außen am Rand des Textfelds, möglichst nah an der Maus, nie auf dem Text und nie außerhalb
//! des Bildschirms. Reine Rechnung in Punkten, y nach oben.

/// Abstand zum Feld und zum Bildschirmrand.
const LUFT: f64 = 8.0;
/// So nah am Feld gilt die Maus noch als „beim Feld“.
const NAH: f64 = 80.0;
/// Ohne bekanntes Feld bleibt so viel Platz zu Maus oder Schreibmarke, damit die Zeile dort lesbar ist.
const ZEILE: f64 = 28.0;
/// So weit darf sich die Schreibmarke entfernen, bis die Anzeige neben dem Feld ihr nachrückt: rund drei Zeilen.
const DRIFT: f64 = 60.0;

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

/// Wo die Anzeige zum Feld steht. `Innen`, wenn es den Bildschirm füllt, `Frei`, wenn die App kein Feld verrät.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seite {
    Unten,
    Oben,
    Links,
    Rechts,
    Innen,
    Frei,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Platz {
    pub kasten: Kasten,
    pub seite: Seite,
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

/// Liegt die Anzeige auf Text, oder erreicht ihn die nächste Zeile? Dann muss sie sofort weg.
pub fn verdeckt(p: &Platz, u: &Umgebung) -> bool {
    let t = match tabu(u, p.seite == Seite::Innen) {
        // Im Feld kommt der Text von oben auf sie zu, darum schon eine Zeile vorher.
        Some(t) if p.seite == Seite::Innen => naechste(t),
        Some(t) => t,
        None => return false,
    };
    t.schnitt(&p.kasten).is_some()
}

/// Die Zeile samt der nächsten darunter.
fn naechste(t: Kasten) -> Kasten {
    let h = t.h.min(ZEILE);
    Kasten { y: t.y - h, h: t.h + h, ..t }
}

/// Der Platz, wenn sich die Umgebung seit `alt` geändert hat, als die Anzeige nach `p` kam. Sie bleibt auf ihrer Seite und geht mit dem
/// Rand des Felds mit; erst wenn dort kein Platz mehr ist, sucht sie einen neuen. Die Maus allein bewegt nichts.
pub fn folgen(p: &Platz, alt: &Umgebung, u: &Umgebung, schirm: Kasten) -> Platz {
    let Kasten { x, y, b, h } = p.kasten;
    let felder = alt.feld.and_then(|f| f.schnitt(&schirm)).zip(u.feld.and_then(|f| f.schnitt(&schirm)));
    let (Some((a, f)), false) = (felder, matches!(p.seite, Seite::Innen | Seite::Frei)) else {
        let anders = alt.feld.is_some() != u.feld.is_some() || !p.kasten.darin(&schirm);
        return if anders || verdeckt(p, u) { platz(u, schirm, (b, h)) } else { *p };
    };
    let quer = klemmen(x + (f.x - a.x), f.x, f.x + f.b - b);
    // Neben dem Feld zählt, wie weit die Zeile gewandert ist, sonst das Feld selbst.
    let weg = match (alt.marke, u.marke) {
        (Some(a), Some(m)) => m.mitte().1 - a.mitte().1,
        _ => (f.y + f.h) - (a.y + a.h),
    };
    let laengs = klemmen(if weg.abs() > DRIFT { y + weg } else { y }, f.y, f.y + f.h - h);
    let (x, y) = match p.seite {
        Seite::Unten => (quer, f.y - LUFT - h),
        Seite::Oben => (quer, f.y + f.h + LUFT),
        Seite::Links => (f.x - LUFT - b, laengs),
        _ => (f.x + f.b + LUFT, laengs),
    };
    let kasten = auf_schirm(schirm, x, y, (b, h));
    if kasten.schnitt(&f).is_none() { Platz { kasten, ..*p } } else { platz(u, schirm, (b, h)) }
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

fn auf_schirm(schirm: Kasten, x: f64, y: f64, (b, h): (f64, f64)) -> Kasten {
    let frei = schirm.groesser(-LUFT / 2.0, -LUFT / 2.0);
    Kasten::neu(klemmen(x, frei.x, frei.x + frei.b - b), klemmen(y, frei.y, frei.y + frei.h - h), b, h)
}

/// Bis eine aufwachende App ihr Feld nennt: oben am Fenster. Dort ist die Leiste, nie das Feld, das sonst wohl unter der Maus läge.
pub fn vorlaeufig(fenster: &Kasten, maus: (f64, f64), schirm: Kasten, (b, h): (f64, f64)) -> Platz {
    let x = klemmen(maus.0 - b / 2.0, fenster.x, fenster.x + fenster.b - b);
    Platz { kasten: auf_schirm(schirm, x, fenster.y + fenster.h - LUFT - h, (b, h)), seite: Seite::Frei, oben: false }
}

pub fn platz(u: &Umgebung, schirm: Kasten, (b, h): (f64, f64)) -> Platz {
    let frei = schirm.groesser(-LUFT / 2.0, -LUFT / 2.0);
    let auf_schirm = |x: f64, y: f64| auf_schirm(schirm, x, y, (b, h));
    let feld = u.feld.and_then(|f| f.schnitt(&schirm));
    let Some(f) = feld else {
        // Die App verrät ihr Feld nicht: unter die Schreibmarke oder die Maus, unten am Bildschirm darüber. Die nächste Zeile bleibt frei.
        let (x, unten, oben) = u.marke.map_or((u.maus.0, u.maus.1 - ZEILE, u.maus.1 + ZEILE), |m| (m.mitte().0, m.y - LUFT - m.h.min(ZEILE), m.y + m.h + LUFT));
        let drueber = unten - h < frei.y;
        return Platz { kasten: auf_schirm(x - b / 2.0, if drueber { oben } else { unten - h }), seite: Seite::Frei, oben: drueber };
    };
    let anker = if f.groesser(NAH, NAH).enthaelt(u.maus) { f.naechster(u.maus) } else { u.marke.map_or_else(|| f.naechster(u.maus), |m| f.naechster(m.mitte())) };
    let naechster = |k: &(Kasten, Seite), l: &(Kasten, Seite)| abstand(k.0.mitte(), anker).total_cmp(&abstand(l.0.mitte(), anker));

    let x = klemmen(anker.0 - b / 2.0, f.x, f.x + f.b - b);
    let y = klemmen(anker.1 - h / 2.0, f.y, f.y + f.h - h);
    let aussen = [(x, f.y - LUFT - h, Seite::Unten), (x, f.y + f.h + LUFT, Seite::Oben), (f.x - LUFT - b, y, Seite::Links), (f.x + f.b + LUFT, y, Seite::Rechts)]
        .map(|(x, y, seite)| (auf_schirm(x, y), seite))
        .into_iter()
        .filter(|(k, _)| k.darin(&frei) && k.schnitt(&f).is_none())
        .min_by(naechster);
    if let Some((kasten, seite)) = aussen {
        return Platz { kasten, seite, oben: seite == Seite::Oben };
    }
    // Das Feld füllt den Bildschirm. Am rechten Rand steht am seltensten Text; darunter bleiben ein paar Zeilen Platz zum Weiterschreiben.
    let zeile = tabu(&Umgebung { feld: Some(f), marke: u.marke.filter(|m| m.schnitt(&f).is_some()), maus: anker }, true).unwrap_or(f);
    let rechts = f.x + f.b - 2.0 * LUFT - b;
    let luft = 3.0 * zeile.h.min(ZEILE);
    let innen = [(zeile.y - luft - h, false), (f.y + 2.0 * LUFT, false), (zeile.y + zeile.h + LUFT, true), (f.y + f.h - 2.0 * LUFT - h, true)]
        .map(|(y, oben)| (auf_schirm(rechts, y), oben))
        .into_iter()
        .find(|(k, _)| k.darin(&f) && k.schnitt(&naechste(zeile)).is_none());
    let (kasten, oben) = innen.unwrap_or((auf_schirm(rechts, f.y), false));
    Platz { kasten, seite: Seite::Innen, oben }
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
            assert!(!passt || !verdeckt(&p, &u) && folgen(&p, &u, &u, SCHIRM) == p, "gleich wieder weg: {u:?} {p:?}");
        }
    }

    #[test]
    fn nah_an_der_maus() {
        let f = Kasten::neu(200.0, 400.0, 900.0, 60.0);
        // Maus unten im Feld: darunter, auf ihrer Höhe. Oben: darüber.
        assert_eq!(bei(f, None, (500.0, 410.0)), Platz { kasten: Kasten::neu(428.0, 352.0, 144.0, 40.0), seite: Seite::Unten, oben: false });
        assert_eq!(bei(f, None, (500.0, 455.0)), Platz { kasten: Kasten::neu(428.0, 468.0, 144.0, 40.0), seite: Seite::Oben, oben: true });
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
        assert!(p.kasten.darin(&SCHIRM) && p.kasten.x > 1300.0 && p.kasten.y + p.kasten.h < 500.0 && !verdeckt(&p, &u));
        // Der Text wächst bis zur Anzeige: Sie weicht aus und steht wieder frei.
        let u = Umgebung { marke: Some(Kasten { y: p.kasten.y + 10.0, ..marke }), ..u };
        assert!(verdeckt(&p, &u) && !verdeckt(&platz(&u, SCHIRM, PILLE), &u));
        // Ganz unten steht sie über der Zeile.
        let u = Umgebung { marke: Some(Kasten { y: 66.0, ..marke }), ..u };
        assert!(platz(&u, SCHIRM, PILLE).oben && !verdeckt(&platz(&u, SCHIRM, PILLE), &u));
    }

    /// Spielt ein Diktat nach: Das Feld wächst je Schritt um eine Zeile. Zurück kommt der letzte Platz.
    fn wachsen(feld: Kasten, maus: (f64, f64), zeilen: usize, schritt: impl Fn(Kasten) -> Kasten) -> Platz {
        let mut u = Umgebung { feld: Some(feld), marke: None, maus };
        let mut p = platz(&u, SCHIRM, PILLE);
        for _ in 0..zeilen {
            let neu = Umgebung { feld: u.feld.map(&schritt), ..u };
            let q = folgen(&p, &u, &neu, SCHIRM);
            assert!(!verdeckt(&q, &neu) && q.seite == p.seite, "{q:?} {neu:?}");
            assert!((q.kasten.y - p.kasten.y).abs() <= 18.0 && q.kasten.x == p.kasten.x, "springt: {p:?} {q:?}");
            (u, p) = (neu, q);
        }
        p
    }

    #[test]
    fn geht_mit_dem_wachsenden_feld() {
        // Eingabe eines Chats: unten fest, wächst nach oben. Die Anzeige darüber steigt mit, die darunter bleibt stehen.
        let chat = Kasten::neu(300.0, 140.0, 800.0, 40.0);
        let hoch = |f: Kasten| Kasten { h: f.h + 18.0, ..f };
        assert_eq!(wachsen(chat, (600.0, 175.0), 12, hoch).kasten.y, 140.0 + 40.0 + 12.0 * 18.0 + LUFT);
        assert_eq!(wachsen(chat, (600.0, 142.0), 12, hoch).kasten.y, 140.0 - LUFT - 40.0);
        // Feld auf einer Seite: oben fest, wächst nach unten.
        let runter = |f: Kasten| Kasten { y: f.y - 18.0, h: f.h + 18.0, ..f };
        assert_eq!(wachsen(Kasten::neu(300.0, 700.0, 800.0, 40.0), (600.0, 702.0), 12, runter).seite, Seite::Unten);
    }

    #[test]
    fn wechselt_erst_wenn_kein_platz_mehr_ist() {
        let f = Kasten::neu(300.0, 112.0, 800.0, 40.0);
        let u = Umgebung { feld: Some(f), marke: None, maus: (600.0, 114.0) };
        let p = platz(&u, SCHIRM, PILLE);
        assert_eq!(p.seite, Seite::Unten);
        // Die Maus allein bewegt nichts.
        assert_eq!(folgen(&p, &u, &Umgebung { maus: (1000.0, 900.0), ..u }, SCHIRM), p);
        let neu = Umgebung { feld: Some(Kasten { y: 94.0, h: 58.0, ..f }), ..u };
        assert!(verdeckt(&p, &neu));
        let q = folgen(&p, &u, &neu, SCHIRM);
        assert!(q.seite != Seite::Unten && !verdeckt(&q, &neu), "{q:?}");
    }

    #[test]
    fn neben_dem_feld_folgt_sie_der_zeile() {
        let f = Kasten::neu(200.0, 100.0, 900.0, 800.0);
        let marke = |y: f64| Some(Kasten::neu(210.0, y, 1.0, 18.0));
        let u = Umgebung { feld: Some(f), marke: marke(700.0), maus: (1500.0, 940.0) };
        let p = platz(&u, SCHIRM, PILLE);
        assert_eq!(p.seite, Seite::Links);
        // Zwei Zeilen hin und her lassen sie stehen, danach rückt sie nach.
        assert_eq!(folgen(&p, &u, &Umgebung { marke: marke(664.0), ..u }, SCHIRM), p);
        assert_eq!(folgen(&p, &u, &Umgebung { marke: marke(628.0), ..u }, SCHIRM).kasten.y, p.kasten.y - 72.0);
        // Das Fenster wandert: Sie wandert mit.
        let q = folgen(&p, &u, &Umgebung { feld: Some(Kasten { x: 300.0, ..f }), ..u }, SCHIRM);
        assert_eq!((q.seite, q.kasten.x), (Seite::Links, p.kasten.x + 100.0));
        // Auf einen anderen Bildschirm geht sie auch mit.
        let zweiter = Kasten::neu(1512.0, 0.0, 1920.0, 1055.0);
        let neu = Umgebung { feld: Some(Kasten { x: 2000.0, ..f }), marke: Some(Kasten::neu(2010.0, 700.0, 1.0, 18.0)), ..u };
        let q = folgen(&p, &u, &neu, zweiter);
        assert!(q.kasten.darin(&zweiter) && !verdeckt(&q, &neu), "{q:?}");
    }

    #[test]
    fn aufwachende_app() {
        // Das Feld liegt unter der Maus, die Anzeige wartet oben am Fenster und bleibt auch bei einem halb verschobenen auf dem Schirm.
        let p = vorlaeufig(&Kasten::neu(100.0, 100.0, 900.0, 700.0), (500.0, 300.0), SCHIRM, PILLE);
        assert_eq!(p.kasten, Kasten::neu(428.0, 752.0, 144.0, 40.0));
        assert!(vorlaeufig(&Kasten::neu(-600.0, 500.0, 900.0, 900.0), (-300.0, 700.0), SCHIRM, PILLE).kasten.darin(&SCHIRM));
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
