//! Bewegung der Diktatanzeige als reine Rechnung: gleiche Zeit, gleiches Bild. So lässt sie sich prüfen und filmen, ohne
//! dass etwas auf dem Bildschirm steht.

pub const BALKEN: usize = 15;
pub const HOCH: f64 = 40.0;
const BREIT: f64 = 116.0;
/// Breite, wenn nur noch ein Zeichen zu sehen ist.
const SCHMAL: f64 = 56.0;
const SCHRITT: f64 = 5.6;
const STRICH: f64 = 3.0;
const HUB: f64 = 21.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Szene {
    /// Balken folgen der Stimme.
    Hoeren,
    /// Dieselben Balken als Welle: Es wird gerechnet.
    Warten,
    /// Ein Zeichen, etwa der Haken.
    Zeichen,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balken {
    /// Mitte, von der Mitte der Anzeige aus.
    pub x: f64,
    pub hoehe: f64,
    pub deckkraft: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bild {
    pub breite: f64,
    pub balken: Vec<Balken>,
    /// Größe des Zeichens, 1 ist voll. Es federt leicht über.
    pub zeichen: f64,
    /// Wie weit der Haken schon gezogen ist.
    pub strich: f64,
}

/// Weicher Übergang von 0 nach 1.
pub fn weich(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Feder von 0 nach 1, die einmal gut 6 % überschwingt und nach etwa 0,4 s ruht. `t` in Sekunden.
pub fn feder(t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    let (d, w) = (12.0, 14.0);
    1.0 - (-d * t).exp() * ((w * t).cos() + d / w * (w * t).sin())
}

fn mischen(a: f64, b: f64, k: f64) -> f64 {
    a + (b - a) * k
}

fn balken(s: Szene, i: usize, pegel: &[f64; BALKEN], uhr: f64, ruhig: bool) -> (f64, f64) {
    use std::f64::consts::TAU;
    match s {
        Szene::Hoeren => {
            // Ein ruhiges Atmen zeigt auch in der Stille, dass Vellum zuhört.
            let atem = if ruhig { 0.0 } else { 0.8 * (1.0 + (TAU * (uhr / 2.4 - i as f64 / 22.0)).sin()) };
            // Nachbarn schlagen verschieden weit aus, sonst wirkt die Reihe wie ein Block.
            let eigen = if ruhig { 1.0 } else { 0.72 + 0.28 * (TAU * uhr * 1.6 + i as f64 * 2.4).sin() };
            (STRICH + atem + pegel[i] * eigen * HUB, 0.55 + 0.45 * pegel[i].min(1.0).max(atem / 4.0))
        }
        _ => {
            let puls = (0.5 + 0.5 * (TAU * (uhr / 1.15 - i as f64 / BALKEN as f64)).cos()).powi(4);
            (STRICH + if ruhig { 0.0 } else { 7.0 * puls }, 0.3 + 0.7 * puls)
        }
    }
}

fn breite(s: Szene) -> f64 {
    if s == Szene::Zeichen { SCHMAL } else { BREIT }
}

/// `seit` Sekunden nach dem Wechsel von `von` nach `zu`; `uhr` läuft durch. `ruhig` heißt: Bewegung reduzieren.
pub fn bild(von: Option<Szene>, zu: Szene, seit: f64, uhr: f64, pegel: &[f64; BALKEN], ruhig: bool) -> Bild {
    let von = von.unwrap_or(zu);
    let seit = if ruhig { f64::INFINITY } else { seit };
    let fertig = seit > 1.2;
    let k = if fertig { 1.0 } else { weich(seit / 0.28) };
    let federnd = |ab: f64| if fertig { 1.0 } else { feder(seit - ab) };
    let zeichen = zu == Szene::Zeichen;
    let mitte = (BALKEN / 2) as f64;
    let alle = (0..BALKEN).filter_map(|i| {
        let x = (i as f64 - mitte) * SCHRITT;
        let (h, d) = balken(zu, i, pegel, uhr, ruhig);
        let (vh, vd) = balken(von, i, pegel, uhr, ruhig);
        // Zum Zeichen hin laufen die Balken in der Mitte zusammen, von dort kommen sie auch wieder.
        let (x, hoehe, deckkraft) = match (von == Szene::Zeichen, zeichen) {
            (true, true) => return None,
            (_, true) => (x * (1.0 - k), mischen(vh, STRICH, k), vd * (1.0 - k)),
            (true, _) => (x * k, mischen(STRICH, h, k), d * k),
            _ => (x, mischen(vh, h, k), mischen(vd, d, k)),
        };
        (deckkraft > 0.01).then_some(Balken { x, hoehe, deckkraft })
    });
    Bild {
        breite: mischen(breite(von), breite(zu), federnd(0.0)),
        balken: alle.collect(),
        zeichen: if zeichen { federnd(0.08) } else { 0.0 },
        strich: if zeichen && fertig { 1.0 } else if zeichen { weich((seit - 0.17) / 0.24) } else { 0.0 },
    }
}

/// Deckkraft und Höhe über dem Ruheplatz beim Erscheinen und Verschwinden.
pub fn auftritt(seit: f64, weg: bool, ruhig: bool) -> (f64, f64) {
    if weg {
        let k = weich(seit / 0.2);
        return (1.0 - k, if ruhig { 0.0 } else { -8.0 * k });
    }
    (weich(seit / 0.16), if ruhig || seit > 1.2 { 0.0 } else { -14.0 * (1.0 - feder(seit)) })
}

/// Geglättete Lautstärke je Balken. Der neueste Ton steht in der Mitte und läuft nach außen.
#[derive(Default)]
pub struct Pegel(pub [f64; BALKEN]);

/// Abstand des Balkens von der Mitte: So viel älter ist der Ton, den er zeigt.
pub fn verzug(i: usize) -> usize {
    i.abs_diff(BALKEN / 2)
}

impl Pegel {
    /// `laut` nennt die Lautstärke von 0 bis 1 für einen Verzug von 0 bis 7. Schnell hinauf, langsam hinunter.
    pub fn weiter(&mut self, dt: f64, laut: impl Fn(usize) -> f64) {
        for (i, w) in self.0.iter_mut().enumerate() {
            let d = verzug(i) as f64 / (BALKEN / 2) as f64;
            let ziel = laut(verzug(i)) * (1.0 - 0.5 * d * d);
            let traege = if ziel > *w { 0.035 } else { 0.13 };
            *w += (ziel - *w) * (1.0 - (-dt / traege).exp());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const STILL: [f64; BALKEN] = [0.0; BALKEN];

    #[test]
    fn uebergaenge_ohne_sprung_und_am_ziel_ruhig() {
        let paare = [(Szene::Hoeren, Szene::Warten), (Szene::Warten, Szene::Zeichen), (Szene::Zeichen, Szene::Hoeren), (Szene::Hoeren, Szene::Zeichen)];
        for (von, zu) in paare {
            let mut vorher = bild(None, von, 9.0, 5.0, &STILL, false);
            for n in 0..120 {
                let t = n as f64 / 60.0;
                let b = bild(Some(von), zu, t, 5.0 + t, &STILL, false);
                assert!((b.breite - vorher.breite).abs() < 9.0, "{von:?} {zu:?} {t} Breite");
                assert!((b.zeichen - vorher.zeichen).abs() < 0.2 || n == 0 && von == Szene::Zeichen, "{von:?} {zu:?} {t} Zeichen");
                if b.balken.len() == vorher.balken.len() {
                    assert!(b.balken.iter().zip(&vorher.balken).all(|(a, b)| (a.x - b.x).abs() < 5.0 && (a.hoehe - b.hoehe).abs() < 4.0));
                }
                assert!(b.balken.iter().all(|x| x.hoehe <= HOCH && x.x.abs() + STRICH < b.breite / 2.0 + 24.0));
                vorher = b;
            }
            assert_eq!(vorher.breite, breite(zu));
        }
    }

    #[test]
    fn reduzierte_bewegung_steht_sofort() {
        let b = bild(Some(Szene::Warten), Szene::Zeichen, 0.0, 3.0, &STILL, true);
        assert_eq!((b.breite, b.zeichen, b.strich, b.balken.len()), (SCHMAL, 1.0, 1.0, 0));
        assert_eq!(auftritt(0.0, false, true).1, 0.0);
    }

    #[test]
    fn pegel_schnell_hinauf_langsam_hinunter() {
        let mut p = Pegel::default();
        (0..6).for_each(|_| p.weiter(1.0 / 60.0, |_| 1.0));
        assert!(p.0[7] > 0.9 && p.0[0] < p.0[7]);
        (0..6).for_each(|_| p.weiter(1.0 / 60.0, |_| 0.0));
        assert!(p.0[7] > 0.3);
    }
}
