//! Bewegung der Diktatanzeige als reine Rechnung: gleiche Zeit, gleiches Bild. So lässt sie sich prüfen und filmen, ohne
//! dass etwas auf dem Bildschirm steht. Zu sehen ist eine Welle, die mit der Stimme schwingt und am Ende in einen Haken fließt.
use std::f64::consts::{PI, TAU};

pub const HOCH: f64 = 40.0;
pub const BREIT: f64 = 144.0;
/// Breite, wenn nur noch ein Zeichen zu sehen ist.
const SCHMAL: f64 = 52.0;
/// So weit reicht die Linie von der Mitte nach beiden Seiten.
const HALB: f64 = 56.0;
const PUNKTE: usize = 72;
/// Dicke und Deckkraft: vorn die Hauptlinie, dahinter zwei feine Begleiter.
const FEIN: [(f64, f64); 3] = [(2.0, 1.0), (1.1, 0.5), (1.1, 0.28)];
const ZEICHENDICK: f64 = 2.8;
/// So lange fließt die Welle zum Zeichen, in Sekunden.
const FLUSS: f64 = 0.55;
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
    /// Wie weit das Zeichen ein Ausrufezeichen ist und kein Haken.
    ausruf: f64,
    /// Ausschlag der Welle. Sie schwingt weiter, während sie sich zum Zeichen biegt.
    hub: f64,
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

/// Punkt der Welle `nr`; `v` läuft von 0 bis 1 über ihre Länge.
fn welle(nr: usize, v: f64, uhr: f64, hub: f64) -> (f64, f64) {
    let (u, n) = (v * 2.0 - 1.0, nr as f64);
    // Zu den Enden hin läuft sie flach aus. Zwei gegenläufige Wellen, sonst wirkt sie mechanisch.
    let huelle = (u * PI / 2.0).cos().max(0.0).powf(1.6) * (1.0 - 0.3 * n);
    let welle = 0.75 * (u * (5.2 + 1.5 * n) + uhr * (6.2 + 1.3 * n) + 1.7 * n).sin() + 0.25 * (u * 9.5 - uhr * 4.4 + n).sin();
    (u * HALB, -hub * huelle * welle)
}

/// Richtung und Länge jedes Stücks und die Mitte aller Punkte. So lässt sich eine Linie biegen, ohne dass sie dabei zusammenfällt.
struct Zug {
    stuecke: Vec<(f64, f64)>,
    mitte: (f64, f64),
}

impl Zug {
    fn aus(punkte: &[(f64, f64)]) -> Self {
        let stuecke = punkte.windows(2).map(|e| (e[1].0 - e[0].0, e[1].1 - e[0].1)).map(|(x, y)| (y.atan2(x), x.hypot(y))).collect();
        let n = punkte.len() as f64;
        Zug { stuecke, mitte: punkte.iter().fold((0.0, 0.0), |m, p| (m.0 + p.0 / n, m.1 + p.1 / n)) }
    }

    /// Das Zeichen in gleich vielen Stücken, die Ecke genau zwischen zweien.
    fn zeichen(ecken: &[(f64, f64)]) -> Self {
        let laenge = |e: &[(f64, f64)]| (e[0].0 - e[1].0).hypot(e[0].1 - e[1].1);
        let ganz: f64 = ecken.windows(2).map(laenge).sum();
        let (mut punkte, mut bis, mut weg) = (vec![ecken[0]], 0, 0.0);
        for e in ecken.windows(2) {
            weg += laenge(e);
            let ende = (weg / ganz * PUNKTE as f64).round() as usize;
            punkte.extend((bis + 1..=ende).map(|i| dazwischen(e[0], e[1], (i - bis) as f64 / (ende - bis) as f64)));
            bis = ende;
        }
        Self::aus(&punkte)
    }

    /// Dreht und kürzt jedes Stück um den Anteil `k` zu `ziel` hin.
    fn biegen(&self, ziel: &Zug, k: f64) -> Self {
        let stuecke = self.stuecke.iter().zip(&ziel.stuecke).map(|(a, b)| (mischen(a.0, b.0, k), a.1.powf(1.0 - k) * b.1.powf(k))).collect();
        Zug { stuecke, mitte: dazwischen(self.mitte, ziel.mitte, k) }
    }

    fn punkte(&self) -> Vec<(f64, f64)> {
        let mut punkte = vec![(0.0, 0.0)];
        let mut p = (0.0, 0.0);
        for (w, l) in &self.stuecke {
            p = (p.0 + l * w.cos(), p.1 + l * w.sin());
            punkte.push(p);
        }
        let n = punkte.len() as f64;
        let m = punkte.iter().fold((0.0, 0.0), |m, p| (m.0 + p.0 / n, m.1 + p.1 / n));
        punkte.iter_mut().for_each(|p| *p = (p.0 - m.0 + self.mitte.0, p.1 - m.1 + self.mitte.1));
        punkte
    }
}

/// Das Bild `seit` Sekunden nach dem Wechsel zu `zu`. `von` ist das Bild im Augenblick des Wechsels: Von dort geht es weiter,
/// auch wenn der vorige Übergang noch lief. `uhr` läuft durch. `ruhig` heißt: Bewegung reduzieren.
pub fn bild(von: Option<&Bild>, zu: Szene, seit: f64, uhr: f64, pegel: f64, ruhig: bool) -> Bild {
    let von = von.filter(|_| !ruhig && seit <= 1.2);
    let uhr = if ruhig { 0.0 } else { uhr };
    let ist_zeichen = zu.zeichen();
    let k = weich(seit / if ist_zeichen { FLUSS } else { 0.35 });
    let ab = |alt: fn(&Bild) -> f64, ziel: f64, k: f64| von.map_or(ziel, |b| mischen(alt(b), ziel, k));
    let eins = |ja: bool| if ja { 1.0 } else { 0.0 };

    let hub = match zu {
        // In der Stille atmet die Linie leicht: Vellum hört zu.
        Szene::Hoeren => ab(|b| b.hub, 1.6 + 10.5 * pegel, k),
        Szene::Warten => ab(|b| b.hub, 2.6, k),
        // Aus der Ruhe holt die Welle noch einmal Schwung, sonst böge sich nur ein Strich.
        _ => ab(|b| b.hub, von.map_or(0.0, |b| b.hub.max(8.0)), weich(seit / 0.22)),
    };
    let zeichen = ab(|b| b.zeichen, eins(ist_zeichen), k);
    let ausruf = match zu {
        Szene::Ausruf | Szene::Haken if von.is_none_or(|b| b.zeichen <= 0.0) => eins(zu == Szene::Ausruf),
        Szene::Ausruf | Szene::Haken => ab(|b| b.ausruf, eins(zu == Szene::Ausruf), k),
        _ => von.map_or(0.0, |b| b.ausruf),
    };
    let ziel = Zug::zeichen(&HAKEN).biegen(&Zug::zeichen(&AUSRUF), ausruf);
    let linien = std::array::from_fn(|nr| {
        let welle: Vec<_> = (0..=PUNKTE).map(|i| welle(nr, i as f64 / PUNKTE as f64, uhr, hub)).collect();
        let punkte = if zeichen > 0.0 { Zug::aus(&welle).biegen(&ziel, zeichen).punkte() } else { welle };
        let (dicke, deckkraft) = FEIN[nr];
        // Die Begleiter gehen in der Hauptlinie auf.
        if nr == 0 { Linie { punkte, dicke: mischen(dicke, ZEICHENDICK, zeichen), deckkraft } } else { Linie { punkte, dicke, deckkraft: deckkraft * (1.0 - zeichen).powi(2) } }
    });
    // Das Licht pendelt und bremst an den Enden.
    let v = if ruhig { 0.5 } else { 0.5 - 0.36 * (TAU * uhr / 1.7).cos() };
    let ort = v * PUNKTE as f64;
    let i = ort as usize;
    let breite = if ist_zeichen { SCHMAL } else { BREIT };
    Bild {
        // Die Pille zieht sich mit der Linie zusammen, nie schneller als sie.
        breite: if ist_zeichen { ab(|b| b.breite, breite, feder(seit - 0.2)) } else { ab(|b| b.breite, breite, feder(seit)) },
        zeichen,
        ausruf,
        hub,
        tupfer: ab(|b| b.tupfer, eins(zu == Szene::Ausruf), if zu == Szene::Ausruf { feder(seit - FLUSS + 0.12) } else { k }),
        licht: (dazwischen(linien[0].punkte[i], linien[0].punkte[i + 1], ort.fract()), ab(|b| b.licht.1, eins(zu == Szene::Warten), if ist_zeichen { weich(seit / 0.12) } else { k })),
        linien,
    }
}

/// Anteil der Zeichenfarbe an der Stelle `v` der Linie: Die neue Farbe läuft von links nach rechts durch.
pub fn faerbung(v: f64, zeichen: f64) -> f64 {
    weich((1.5 * zeichen - v) / 0.5)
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
                            assert!(sprung(&vorher, &jetzt) < 7.0, "{wo}: Linie {}", sprung(&vorher, &jetzt));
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
    fn welle_fliesst_in_den_haken() {
        for szene in [Szene::Hoeren, Szene::Warten] {
            let von = bild(None, szene, 9.0, 5.0, 0.6, false);
            let laenge = |b: &Bild| b.linien[0].punkte.windows(2).map(|e| (e[0].0 - e[1].0).hypot(e[0].1 - e[1].1)).sum::<f64>();
            let mut vorher = von.clone();
            for n in 0..=60 {
                let t = n as f64 / 60.0;
                let b = bild(Some(&von), Szene::Haken, t, 5.0 + t, 0.0, false);
                // Die Linie wird stetig kürzer; anfangs darf sie wachsen, weil die Welle noch einmal Schwung holt.
                assert!(t < 0.25 || laenge(&b) <= laenge(&vorher) + 1e-9, "{szene:?} {t}");
                vorher = b;
            }
            for (ecke, i) in [(HAKEN[0], 0), (HAKEN[1], 23), (HAKEN[2], PUNKTE)] {
                let p = vorher.linien[0].punkte[i];
                assert!((p.0 - ecke.0).hypot(p.1 - ecke.1) < 1e-9, "{szene:?}: {p:?} statt {ecke:?}");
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
