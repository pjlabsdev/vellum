//! Bewegung der Diktatanzeige als reine Rechnung: gleiche Zeit, gleiches Bild. So lässt sie sich prüfen und filmen, ohne
//! dass etwas auf dem Bildschirm steht. Zu sehen ist eine Linie, die mit der Stimme schwingt und sich am Ende zum Haken biegt.
use std::f64::consts::{PI, TAU};

pub const HOCH: f64 = 40.0;
pub const BREIT: f64 = 144.0;
/// Breite, wenn nur noch ein Zeichen zu sehen ist.
const SCHMAL: f64 = 52.0;
/// So weit reicht die Linie von der Mitte nach beiden Seiten.
pub const HALB: f64 = 56.0;
const PUNKTE: usize = 72;
/// Dicke und Deckkraft: vorn die Hauptlinie, dahinter zwei feine Begleiter.
const FEIN: [(f64, f64); 3] = [(2.0, 1.0), (1.1, 0.5), (1.1, 0.28)];
const ZEICHENDICK: f64 = 2.8;
const HAKEN: [(f64, f64); 3] = [(-7.0, -0.3), (-2.2, -5.2), (7.4, 5.6)];
/// Strich des Ausrufezeichens; der Tupfer darunter wird eigens gezeichnet.
const AUSRUF: [(f64, f64); 2] = [(0.0, 6.5), (0.0, -1.5)];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Szene {
    /// Die Linie folgt der Stimme.
    Hoeren,
    /// Die Linie ruht, ein Licht läuft auf ihr hin und her: Es wird gerechnet.
    Warten,
    Haken,
    Ausruf,
}

impl Szene {
    pub fn zeichen(self) -> bool {
        matches!(self, Szene::Haken | Szene::Ausruf)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Linie {
    /// Von der Mitte der Anzeige aus, y nach oben.
    pub punkte: Vec<(f64, f64)>,
    pub dicke: f64,
    pub deckkraft: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bild {
    pub breite: f64,
    /// Die Hauptlinie zuerst.
    pub linien: [Linie; 3],
    /// Wie weit die Linie schon ein Zeichen ist, 1 ist ganz.
    pub zeichen: f64,
    /// Größe des Tupfers unter dem Ausrufezeichen, 1 ist voll. Er federt leicht über.
    pub tupfer: f64,
    /// Ort und Deckkraft des laufenden Lichts.
    pub licht: ((f64, f64), f64),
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

fn dazwischen(a: (f64, f64), b: (f64, f64), k: f64) -> (f64, f64) {
    (mischen(a.0, b.0, k), mischen(a.1, b.1, k))
}

/// Punkt auf dem Linienzug nach dem Anteil `v` seiner Länge.
fn entlang(zug: &[(f64, f64)], v: f64) -> (f64, f64) {
    let laenge = |e: &[(f64, f64)]| (e[0].0 - e[1].0).hypot(e[0].1 - e[1].1);
    let mut rest = v * zug.windows(2).map(laenge).sum::<f64>();
    for e in zug.windows(2) {
        let l = laenge(e);
        if rest <= l {
            return dazwischen(e[0], e[1], rest / l);
        }
        rest -= l;
    }
    zug[zug.len() - 1]
}

/// Punkt der Linie `nr` in der Ruhe von `s`; `v` läuft von 0 bis 1 über ihre Länge.
fn punkt(s: Szene, nr: usize, v: f64, uhr: f64, pegel: f64) -> (f64, f64) {
    // In der Stille atmet die Linie leicht: Vellum hört zu.
    let hub = match s {
        Szene::Hoeren => 1.6 + 10.5 * pegel,
        Szene::Warten => 1.5,
        Szene::Haken => return entlang(&HAKEN, v),
        Szene::Ausruf => return entlang(&AUSRUF, v),
    };
    let (u, n) = (v * 2.0 - 1.0, nr as f64);
    // Zu den Enden hin läuft sie flach aus. Zwei gegenläufige Wellen, sonst wirkt sie mechanisch.
    let huelle = (u * PI / 2.0).cos().max(0.0).powf(1.6) * (1.0 - 0.3 * n);
    let welle = 0.75 * (u * (5.2 + 1.5 * n) + uhr * (6.2 + 1.3 * n) + 1.7 * n).sin() + 0.25 * (u * 9.5 - uhr * 4.4 + n).sin();
    (u * HALB, -hub * huelle * welle)
}

/// Das Bild `seit` Sekunden nach dem Wechsel zu `zu`. `von` ist das Bild im Augenblick des Wechsels: Von dort geht es weiter,
/// auch wenn der vorige Übergang noch lief. `uhr` läuft durch. `ruhig` heißt: Bewegung reduzieren.
pub fn bild(von: Option<&Bild>, zu: Szene, seit: f64, uhr: f64, pegel: f64, ruhig: bool) -> Bild {
    let von = von.filter(|_| !ruhig && seit <= 1.2);
    let uhr = if ruhig { 0.0 } else { uhr };
    let zeichen = zu.zeichen();
    let k = if von.is_none() { 1.0 } else if zeichen { weich((seit - 0.02) / 0.3) } else { weich(seit / 0.35) };
    let ziel_zeichen = if zeichen { 1.0 } else { 0.0 };
    let linien = std::array::from_fn(|nr| {
        let alt = von.map(|b| &b.linien[nr]);
        let punkte = (0..=PUNKTE).map(|i| {
            let p = punkt(zu, nr, i as f64 / PUNKTE as f64, uhr, pegel);
            alt.map_or(p, |a| dazwischen(a.punkte[i], p, k))
        });
        let (dicke, deckkraft) = match (zeichen, nr) {
            (true, 0) => (ZEICHENDICK, 1.0),
            (true, _) => (FEIN[nr].0, 0.0),
            _ => FEIN[nr],
        };
        Linie { punkte: punkte.collect(), dicke: alt.map_or(dicke, |a| mischen(a.dicke, dicke, k)), deckkraft: alt.map_or(deckkraft, |a| mischen(a.deckkraft, deckkraft, k)) }
    });
    // Das Licht pendelt und bremst an den Enden.
    let v = if ruhig { 0.5 } else { 0.5 - 0.36 * (TAU * uhr / 1.7).cos() };
    let ort = v * PUNKTE as f64;
    let i = ort as usize;
    let hell = if zu == Szene::Warten { 1.0 } else { 0.0 };
    let breite = if zeichen { SCHMAL } else { BREIT };
    let tupfer = if zu == Szene::Ausruf { 1.0 } else { 0.0 };
    Bild {
        // Zum Zeichen hin wartet die Hülle einen Moment, bis die Linie schmal genug ist.
        breite: von.map_or(breite, |b| mischen(b.breite, breite, feder(seit - if zeichen { 0.12 } else { 0.0 }))),
        zeichen: von.map_or(ziel_zeichen, |b| mischen(b.zeichen, ziel_zeichen, k)),
        tupfer: von.map_or(tupfer, |b| mischen(b.tupfer, tupfer, if zu == Szene::Ausruf { feder(seit - 0.25) } else { k })),
        licht: (dazwischen(linien[0].punkte[i], linien[0].punkte[i + 1], ort.fract()), von.map_or(hell, |b| mischen(b.licht.1, hell, if zeichen { weich(seit / 0.12) } else { k }))),
        linien,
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

/// Geglättete Lautstärke von 0 bis 1.
#[derive(Default)]
pub struct Pegel(pub f64);

impl Pegel {
    /// Schnell hinauf, langsam hinunter.
    pub fn weiter(&mut self, dt: f64, laut: f64) {
        let traege = if laut > self.0 { 0.05 } else { 0.16 };
        self.0 += (laut - self.0) * (1.0 - (-dt / traege).exp());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALLE: [Szene; 4] = [Szene::Hoeren, Szene::Warten, Szene::Haken, Szene::Ausruf];

    /// Größter Weg eines Punktes der Hauptlinie zwischen zwei Bildern.
    fn sprung(a: &Bild, b: &Bild) -> f64 {
        a.linien[0].punkte.iter().zip(&b.linien[0].punkte).map(|(p, q)| (p.0 - q.0).hypot(p.1 - q.1)).fold(0.0, f64::max)
    }

    fn pruefen(b: &Bild, wo: &str) {
        for l in b.linien.iter().filter(|l| l.deckkraft > 0.01) {
            assert!(l.punkte.iter().all(|p| p.0.abs() + l.dicke / 2.0 < b.breite / 2.0 && p.1.abs() + l.dicke / 2.0 < HOCH / 2.0), "{wo}: Linie ragt aus der Anzeige");
        }
    }

    #[test]
    fn uebergaenge_ohne_sprung_auch_wenn_sie_unterbrochen_werden() {
        for a in ALLE {
            for b in ALLE {
                for c in ALLE {
                    // Das schnelle Modell braucht oft nur 60 ms: Dann kommt der Haken mitten im Übergang.
                    for nach in [1usize, 4, 9, 20, 90] {
                        let start = bild(None, a, 0.0, 5.0, 1.0, false);
                        let mut vorher = start.clone();
                        let mut mitte = None;
                        for n in 0..nach + 90 {
                            let uhr = 5.0 + n as f64 / 60.0;
                            let jetzt = if n < nach {
                                bild(Some(&start), b, n as f64 / 60.0, uhr, 1.0, false)
                            } else {
                                bild(Some(mitte.get_or_insert_with(|| vorher.clone())), c, (n - nach) as f64 / 60.0, uhr, 1.0, false)
                            };
                            let wo = format!("{a:?} {b:?} {c:?} {nach} {n}");
                            assert!(sprung(&vorher, &jetzt) < 6.0, "{wo}: Linie {}", sprung(&vorher, &jetzt));
                            assert!((vorher.breite - jetzt.breite).abs() < 16.0, "{wo}: Breite");
                            assert!((vorher.zeichen - jetzt.zeichen).abs() < 0.1 && (vorher.tupfer - jetzt.tupfer).abs() < 0.2, "{wo}: Zeichen");
                            pruefen(&jetzt, &wo);
                            vorher = jetzt;
                        }
                        assert_eq!(vorher.zeichen, if c.zeichen() { 1.0 } else { 0.0 });
                        assert_eq!(vorher.breite, if c.zeichen() { SCHMAL } else { BREIT });
                    }
                }
            }
        }
    }

    #[test]
    fn stimme_bewegt_die_linie() {
        let hoch = |p: f64| (0..60).flat_map(|n| bild(None, Szene::Hoeren, 9.0, n as f64 / 20.0, p, false).linien[0].punkte.clone()).fold(0.0f64, |m, p| m.max(p.1.abs()));
        assert!(hoch(0.0) > 0.8 && hoch(0.0) < 2.0);
        assert!(hoch(1.0) > 8.0);
    }

    #[test]
    fn reduzierte_bewegung_steht_sofort() {
        let von = bild(None, Szene::Warten, 9.0, 3.0, 0.0, true);
        assert_eq!(von, bild(None, Szene::Warten, 9.0, 4.0, 0.0, true));
        let b = bild(Some(&von), Szene::Haken, 0.0, 3.0, 0.0, true);
        assert_eq!((b.breite, b.zeichen, b.licht.1, b.linien[1].deckkraft), (SCHMAL, 1.0, 0.0, 0.0));
        assert_eq!(auftritt(0.0, false, true).1, 0.0);
    }

    #[test]
    fn pegel_schnell_hinauf_langsam_hinunter() {
        let mut p = Pegel::default();
        (0..6).for_each(|_| p.weiter(1.0 / 60.0, 1.0));
        assert!(p.0 > 0.8);
        (0..6).for_each(|_| p.weiter(1.0 / 60.0, 0.0));
        assert!(p.0 > 0.4);
    }
}
