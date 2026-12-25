//! Bewegung der Diktatanzeige als reine Rechnung: gleiche Zeit, gleiches Bild. So lässt sie sich prüfen und filmen, ohne
//! dass etwas auf dem Bildschirm steht. Es gibt vier Formen (`Form`). Jede schwingt mit der Stimme und fließt am Ende in einen Haken.
use crate::einstellungen::Form;
use std::collections::VecDeque;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

pub const HOCH: f64 = 40.0;
/// So weit reicht die Linie von der Mitte nach beiden Seiten.
const HALB: f64 = 56.0;
const PUNKTE: usize = 72;
/// Dicke und Deckkraft: vorn die Hauptlinie, dahinter zwei feine Begleiter.
const FEIN: [(f64, f64); 3] = [(2.0, 1.0), (1.1, 0.5), (1.1, 0.28)];
const ZEICHENDICK: f64 = 2.8;
const BALKENDICK: f64 = 2.2;
/// So lange fließt die Welle zum Zeichen, in Sekunden.
const FLUSS: f64 = 0.55;
const HAKEN: [(f64, f64); 3] = [(-7.0, -0.3), (-2.2, -5.2), (7.4, 5.6)];
/// Strich des Ausrufezeichens; der Tupfer darunter wird eigens gezeichnet.
const AUSRUF: [(f64, f64); 2] = [(0.0, 6.5), (0.0, -1.5)];

impl Form {
    pub fn breit(self) -> f64 {
        match self {
            Form::Linie | Form::Balken => 144.0,
            Form::Mikrofon => 164.0,
            Form::Kreis => HOCH,
        }
    }

    /// Breite, wenn nur noch ein Zeichen zu sehen ist.
    fn schmal(self) -> f64 {
        if self == Form::Kreis { HOCH } else { 52.0 }
    }
}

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
    /// Von hier nach dort läuft der Farbverlauf.
    pub achse: ((f64, f64), (f64, f64)),
    /// Wie fest die Enden sind: Bei 0 verlieren sie sich, bei 1 sind sie voll da.
    pub enden: f64,
}

/// Ein Balken der Tonspur, der sich am Ende als Stück in das Zeichen legt.
#[derive(Clone, Debug, PartialEq)]
pub struct Strich {
    pub von: (f64, f64),
    pub bis: (f64, f64),
    pub dicke: f64,
    pub deckkraft: f64,
    /// Seine Stelle in der Reihe, von 0 bis 1.
    pub stelle: f64,
}

/// Der leuchtende Kreis in der Mitte.
#[derive(Clone, Debug, PartialEq)]
pub struct Kugel {
    pub radius: f64,
    /// Radius des Scheins um ihn herum.
    pub schein: f64,
    pub deckkraft: f64,
    /// Drei Lichter wandern in ihm: Ort und Reichweite.
    pub lichter: [((f64, f64), f64); 3],
}

/// Rundes Mikrofonsymbol und Zeit neben der Tonspur.
#[derive(Clone, Debug, PartialEq)]
pub struct Mikrofon {
    pub mitte: (f64, f64),
    pub radius: f64,
    pub schein: f64,
    pub deckkraft: f64,
    /// Wie weit statt des Mikrofons ein laufender Bogen zu sehen ist, und wo er beginnt.
    pub bogen: (f64, f64),
    /// Rechter Rand und Deckkraft der Zeit.
    pub zeit: (f64, f64),
    pub sekunden: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bild {
    pub breite: f64,
    /// Die Hauptlinie zuerst.
    pub linien: Vec<Linie>,
    pub striche: Vec<Strich>,
    pub kugel: Option<Kugel>,
    pub mikrofon: Option<Mikrofon>,
    /// Wie weit die Linie schon ein Zeichen ist, 1 ist ganz.
    pub zeichen: f64,
    /// Wie weit das Zeichen ein Ausrufezeichen ist und kein Haken.
    ausruf: f64,
    /// Ausschlag der Welle. Sie schwingt weiter, während sie sich zum Zeichen biegt.
    hub: f64,
    /// Wie weit gerade zugehört wird.
    hoert: f64,
    /// Wie weit gerade gerechnet wird.
    wartet: f64,
    /// Form des Rings um den Kreis: 0 ist geschlossen und liegt auf ihm, 1 ist der laufende Bogen. Beim Übergang zum Zeichen bleibt sie.
    bogen: f64,
    /// Richtung des Rings in seiner Mitte.
    winkel: f64,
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
    fn zeichen(ecken: &[(f64, f64)], stuecke: usize) -> Self {
        let laenge = |e: &[(f64, f64)]| (e[0].0 - e[1].0).hypot(e[0].1 - e[1].1);
        let ganz: f64 = ecken.windows(2).map(laenge).sum();
        let (mut punkte, mut bis, mut weg) = (vec![ecken[0]], 0, 0.0);
        for e in ecken.windows(2) {
            weg += laenge(e);
            let ende = (weg / ganz * stuecke as f64).round() as usize;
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

/// Was außer der Szene bestimmt, wie die Anzeige aussieht.
#[derive(Clone, Copy)]
pub struct Lage<'a> {
    pub form: Form,
    /// Läuft durch, in Sekunden.
    pub uhr: f64,
    pub pegel: &'a Pegel,
    /// Bewegung reduzieren.
    pub ruhig: bool,
}

/// Das Bild `seit` Sekunden nach dem Wechsel zu `zu`. `von` ist das Bild im Augenblick des Wechsels: Von dort geht es weiter,
/// auch wenn der vorige Übergang noch lief.
pub fn bild(von: Option<&Bild>, zu: Szene, seit: f64, lage: Lage) -> Bild {
    let Lage { form, pegel, ruhig, .. } = lage;
    let anfang = von.filter(|_| !ruhig);
    let von = anfang.filter(|_| seit <= 1.2);
    let uhr = if ruhig { 0.0 } else { lage.uhr };
    let ist_zeichen = zu.zeichen();
    let k = weich(seit / if ist_zeichen { FLUSS } else { 0.35 });
    let ab = |alt: fn(&Bild) -> f64, ziel: f64, k: f64| von.map_or(ziel, |b| mischen(alt(b), ziel, k));
    let eins = |ja: bool| if ja { 1.0 } else { 0.0 };

    let hub = match zu {
        // In der Stille atmet die Linie leicht: Vellum hört zu.
        Szene::Hoeren => ab(|b| b.hub, 1.6 + 10.5 * pegel.wert, k),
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
    let wartet = ab(|b| b.wartet, eins(zu == Szene::Warten), if ist_zeichen { weich(seit / 0.12) } else { k });
    let breite = if ist_zeichen { form.schmal() } else { form.breit() };
    let mut b = Bild {
        // Die Pille zieht sich mit der Linie zusammen, nie schneller als sie.
        breite: ab(|b| b.breite, breite, feder(if ist_zeichen { seit - 0.2 } else { seit })),
        linien: Vec::new(),
        striche: Vec::new(),
        kugel: None,
        mikrofon: None,
        zeichen,
        ausruf,
        hub,
        hoert: ab(|b| b.hoert, eins(zu == Szene::Hoeren), k),
        wartet,
        bogen: if ist_zeichen { von.map_or(0.0, |b| b.bogen) } else { ab(|b| b.bogen, eins(zu == Szene::Warten), k) },
        winkel: anfang.map_or(0.0, |b| {
            // Volle Drehungen fallen weg, solange noch kein Zeichen zu sehen ist: Sonst drehte sich der Ring beim Aufbiegen mehrmals.
            let w = if b.zeichen > 0.0 { b.winkel } else { (b.winkel + PI).rem_euclid(TAU) - PI };
            if zu == Szene::Warten { w + 5.5 * seit } else { w }
        }),
        tupfer: ab(|b| b.tupfer, eins(zu == Szene::Ausruf), if zu == Szene::Ausruf { feder(seit - FLUSS + 0.12) } else { k }),
        licht: ((0.0, 0.0), 0.0),
    };
    match form {
        Form::Linie => b.wellen(uhr, ruhig),
        Form::Balken => b.balken(uhr, pegel),
        Form::Mikrofon => b.tonspur(uhr, pegel),
        Form::Kreis => b.kreis(uhr),
    }
    b
}

impl Bild {
    fn ziel(&self, stuecke: usize) -> Zug {
        Zug::zeichen(&HAKEN, stuecke).biegen(&Zug::zeichen(&AUSRUF, stuecke), self.ausruf)
    }

    fn wellen(&mut self, uhr: f64, ruhig: bool) {
        let (zeichen, ziel) = (self.zeichen, self.ziel(PUNKTE));
        for (nr, (dicke, deckkraft)) in FEIN.into_iter().enumerate() {
            let welle: Vec<_> = (0..=PUNKTE).map(|i| welle(nr, i as f64 / PUNKTE as f64, uhr, self.hub)).collect();
            let punkte = if zeichen > 0.0 { Zug::aus(&welle).biegen(&ziel, zeichen).punkte() } else { welle };
            let achse = (punkte[0], punkte[PUNKTE]);
            // Die Begleiter gehen in der Hauptlinie auf.
            let (dicke, deckkraft) = if nr == 0 { (mischen(dicke, ZEICHENDICK, zeichen), deckkraft) } else { (dicke, deckkraft * (1.0 - zeichen).powi(2)) };
            self.linien.push(Linie { punkte, dicke, deckkraft, achse, enden: zeichen });
        }
        // Das Licht pendelt und bremst an den Enden.
        let ort = if ruhig { 0.5 } else { 0.5 - 0.36 * (TAU * uhr / 1.7).cos() } * PUNKTE as f64;
        let (i, p) = (ort as usize, &self.linien[0].punkte);
        self.licht = (dazwischen(p[i], p[i + 1], ort.fract()), self.wartet);
    }

    /// Legt senkrechte Balken (Ort, Höhe, Deckkraft) in das Zeichen: die äußeren zuerst, jeder als ein Stück davon.
    fn striche(&mut self, balken: Vec<(f64, f64, f64)>) {
        let n = balken.len();
        let ziel = self.ziel(n);
        let ecken = ziel.punkte();
        for (i, (x, hoehe, deckkraft)) in balken.into_iter().enumerate() {
            let stelle = (i as f64 + 0.5) / n as f64;
            let k = weich(1.3 * self.zeichen - 0.3 * (1.0 - (2.0 * stelle - 1.0).abs()));
            let (richtung, laenge) = ziel.stuecke[i];
            let mitte = dazwischen((x, 0.0), dazwischen(ecken[i], ecken[i + 1], 0.5), k);
            // Auf dem kürzeren Weg herum: nach unten geneigte Stücke kommen von unten.
            let w = mischen(if richtung < 0.0 { -FRAC_PI_2 } else { FRAC_PI_2 }, richtung, k);
            let dicke = mischen(BALKENDICK, ZEICHENDICK, k);
            let halb = mischen((hoehe - BALKENDICK).max(0.0), laenge, k) / 2.0;
            let (dx, dy) = (halb * w.cos(), halb * w.sin());
            self.striche.push(Strich { von: (mitte.0 - dx, mitte.1 - dy), bis: (mitte.0 + dx, mitte.1 + dy), dicke, deckkraft: mischen(deckkraft, 1.0, k), stelle });
        }
    }

    /// Dichte feine Balken. Die Stimme läuft von der Mitte nach außen, beim Rechnen zieht ein Lichtstreif durch.
    fn balken(&mut self, uhr: f64, pegel: &Pegel) {
        const N: usize = 27;
        let balken = (0..N).map(|i| {
            let (nr, d) = (i as f64, (i as f64 - 13.0).abs() / 13.0);
            let l = pegel.vor(d * 0.36) * (0.62 + 0.38 * (nr * 2.1 + uhr * 5.0).sin()) * (1.0 - 0.55 * d * d);
            let rand = 1.0 - d.powf(2.6);
            let streif = streif(nr / 26.0, uhr);
            let hoehe = BALKENDICK + self.hoert * (22.0 * l + 0.5 * (1.0 + (uhr * 2.6 - nr * 0.5).sin())) + self.wartet * 4.5 * streif;
            let hoert = (0.5 + 0.5 * (l * 2.0).min(1.0)) * (0.25 + 0.75 * rand);
            let wartet = (0.28 + 0.72 * streif) * (0.35 + 0.65 * rand);
            ((nr - 13.0) * 4.2, hoehe, mischen(hoert, wartet, 1.0 - self.hoert))
        });
        let balken = balken.collect();
        self.striche(balken);
    }

    /// Rundes Mikrofonsymbol, daneben die letzten anderthalb Sekunden als Tonspur und die Zeit.
    fn tonspur(&mut self, uhr: f64, pegel: &Pegel) {
        const N: usize = 19;
        let balken = (0..N).map(|i| {
            let (nr, alt) = (i as f64, (N - 1 - i) as f64);
            let l = pegel.vor(alt * 0.075) * (0.75 + 0.25 * (nr * 2.2).sin()) * ((alt + 1.0) / 2.0).min(1.0);
            let streif = streif(nr / 18.0, uhr);
            let hoehe = BALKENDICK + 18.0 * l * (self.hoert + 0.4 * (1.0 - self.hoert)) + self.wartet * 4.0 * streif;
            let deckkraft = mischen(0.55 + 0.45 * (l * 2.0).min(1.0), 0.35 + 0.65 * streif, 1.0 - self.hoert) * (0.15 + nr / 5.5).min(1.0);
            (nr * 4.0 - 37.0, hoehe, deckkraft)
        });
        let balken = balken.collect();
        self.striche(balken);
        // Symbol und Zeit sind fort, ehe die Pille sie einholt.
        let da = 1.0 - weich(self.zeichen / 0.4);
        if da > 0.0 {
            let radius = 14.0 * da;
            self.mikrofon = Some(Mikrofon {
                mitte: (-self.breite / 2.0 + 20.0, 0.0),
                radius,
                schein: radius + 4.5 * da * self.hoert * (self.hub - 1.6).max(0.0) / 10.5,
                deckkraft: da,
                bogen: (self.wartet, self.winkel),
                zeit: (self.breite / 2.0 - 12.0, 1.0 - weich(self.zeichen / 0.2)),
                sekunden: pegel.zeit as u32,
            });
        }
    }

    /// Ein Kreis, der mit der Stimme wächst. Beim Rechnen läuft ein Bogen um ihn, und sein Rand biegt sich zum Zeichen auf.
    fn kreis(&mut self, uhr: f64) {
        let z = self.zeichen;
        let radius = mischen(6.5 + 8.0 * ((self.hub - 1.6) / 10.5).clamp(0.0, 1.0), 5.0, self.bogen);
        let da = 1.0 - weich(z / 0.6);
        if da > 0.0 {
            let r = radius * da;
            let lichter = [0.0, 1.0, 2.0].map(|i| {
                let a = uhr * (1.1 + 0.5 * i) + 2.1 * i;
                ((a.cos() * r * 0.5, (a * 1.2).sin() * r * 0.5), r * 0.9)
            });
            self.kugel = Some(Kugel { radius: r, schein: (r + 4.0 * da).min(18.5), deckkraft: da, lichter });
        }
        let ring = 1.0 - (1.0 - self.bogen) * (1.0 - weich(z / 0.25));
        if ring > 0.0 {
            let (r, lang) = (mischen(radius, 14.5, self.bogen), mischen(TAU, 1.8, self.bogen));
            let rund: Vec<_> = (0..=PUNKTE).map(|i| self.winkel + (i as f64 / PUNKTE as f64 - 0.5) * lang - FRAC_PI_2).map(|a| (r * a.cos(), r * a.sin())).collect();
            let stueck = lang * r / PUNKTE as f64;
            // Aus den Winkeln selbst statt aus den Punkten: So läuft die Richtung ohne Sprung einmal ganz herum.
            let stuecke = (0..PUNKTE).map(|i| (self.winkel + ((i as f64 + 0.5) / PUNKTE as f64 - 0.5) * lang, stueck)).collect();
            let mitte = rund.iter().fold((0.0, 0.0), |m, p| (m.0 + p.0 / rund.len() as f64, m.1 + p.1 / rund.len() as f64));
            let punkte = if z > 0.0 { Zug { stuecke, mitte }.biegen(&self.ziel(PUNKTE), z).punkte() } else { rund };
            let achse = (dazwischen((-r, 0.0), punkte[0], z), dazwischen((r, 0.0), punkte[PUNKTE], z));
            self.linien.push(Linie { punkte, dicke: mischen(BALKENDICK, ZEICHENDICK, z), deckkraft: ring, achse, enden: 1.0 });
        }
    }
}

/// Helligkeit des Lichtstreifs an der Stelle `v`, der alle 1,25 s von links nach rechts zieht.
fn streif(v: f64, uhr: f64) -> f64 {
    (-((v - (uhr / 1.25).fract() * 1.5 + 0.25) / 0.13).powi(2)).exp()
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

/// Geglättete Lautstärke von 0 bis 1 und ihr Verlauf.
#[derive(Clone, Default)]
pub struct Pegel {
    pub wert: f64,
    /// Länge der Aufnahme in Sekunden.
    pub zeit: f64,
    /// Zuletzt gehört. Danach fällt `wert` weiter, der Verlauf aber steht.
    jetzt: f64,
    /// Alle `SCHRITT` Sekunden ein Wert, der neueste vorn. `alt` ist dessen Alter in Schritten.
    spur: VecDeque<f64>,
    alt: f64,
}

const SCHRITT: f64 = 0.025;

impl Pegel {
    /// Schnell hinauf, langsam hinunter. Verlauf und Zeit stehen still, sobald nicht mehr zugehört wird.
    pub fn weiter(&mut self, dt: f64, laut: f64, hoert: bool) {
        let traege = if laut > self.wert { 0.05 } else { 0.16 };
        self.wert += (laut - self.wert) * (1.0 - (-dt / traege).exp());
        if !hoert {
            return;
        }
        (self.jetzt, self.zeit, self.alt) = (self.wert, self.zeit + dt, self.alt + dt / SCHRITT);
        while self.alt >= 1.0 {
            self.alt -= 1.0;
            self.spur.push_front(self.wert);
        }
        self.spur.truncate(64);
    }

    /// Lautstärke vor `s` Sekunden, 0 vor dem Anfang. Zwischen den Schritten gleitet sie, sonst ruckte die Tonspur.
    fn vor(&self, s: f64) -> f64 {
        let ort = s / SCHRITT - self.alt;
        let wert = |i: usize| self.spur.get(i).copied().unwrap_or(0.0);
        if ort < 0.0 { mischen(wert(0), self.jetzt, -ort / self.alt) } else { mischen(wert(ort as usize), wert(ort as usize + 1), ort.fract()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALLE: [Szene; 4] = [Szene::Hoeren, Szene::Warten, Szene::Haken, Szene::Ausruf];

    /// Zwei Sekunden Silben.
    fn stimme(laut: f64) -> Pegel {
        let mut p = Pegel::default();
        (0..120).for_each(|n| p.weiter(1.0 / 60.0, laut * (0.4 + 0.6 * (n as f64 * 0.22).sin().abs()), true));
        p
    }

    fn lage(form: Form, uhr: f64, pegel: &Pegel) -> Lage<'_> {
        Lage { form, uhr, pegel, ruhig: false }
    }

    fn weg(a: (f64, f64), b: (f64, f64)) -> f64 {
        (a.0 - b.0).hypot(a.1 - b.1)
    }

    /// Größter Weg eines sichtbaren Punktes zwischen zwei Bildern.
    fn sprung(a: &Bild, b: &Bild) -> f64 {
        let linien = a.linien.iter().zip(&b.linien).filter(|(a, b)| a.deckkraft.min(b.deckkraft) > 0.02).flat_map(|(a, b)| a.punkte.iter().zip(&b.punkte)).map(|(p, q)| weg(*p, *q));
        // Ein Balken sieht umgedreht genauso aus.
        let striche = a.striche.iter().zip(&b.striche).map(|(p, q)| weg(p.von, q.von).max(weg(p.bis, q.bis)).min(weg(p.von, q.bis).max(weg(p.bis, q.von))));
        let rund = |b: &Bild| b.kugel.as_ref().map_or(0.0, |k| k.radius) + b.mikrofon.as_ref().map_or(0.0, |m| m.radius);
        linien.chain(striche).fold((rund(a) - rund(b)).abs(), f64::max)
    }

    fn pruefen(b: &Bild, wo: &str) {
        let drin = |p: &(f64, f64), r: f64| p.0.abs() + r <= b.breite / 2.0 && p.1.abs() + r <= HOCH / 2.0;
        for l in b.linien.iter().filter(|l| l.deckkraft > 0.01) {
            assert!(l.punkte.iter().all(|p| drin(p, l.dicke / 2.0)), "{wo}: Linie ragt aus der Anzeige");
        }
        for s in &b.striche {
            assert!(drin(&s.von, s.dicke / 2.0) && drin(&s.bis, s.dicke / 2.0), "{wo}: Balken ragt aus der Anzeige: {s:?} {}", b.breite);
        }
        if let Some(k) = &b.kugel {
            assert!(drin(&(0.0, 0.0), k.schein), "{wo}: Kreis ragt aus der Anzeige");
        }
        if let Some(m) = &b.mikrofon {
            assert!(drin(&m.mitte, m.schein), "{wo}: Mikrofon ragt aus der Anzeige");
            // 26 Punkte braucht die Zeit bis 9:59.
            let frei = b.striche.iter().filter(|_| b.zeichen == 0.0).all(|s| s.von.0 - 1.1 > m.mitte.0 + m.schein && s.von.0 + 1.1 < m.zeit.0 - 26.0 || b.breite < Form::Mikrofon.breit() - 1.0);
            assert!(frei, "{wo}: Balken liegt unter Mikrofon oder Zeit");
        }
    }

    #[test]
    fn uebergaenge_ohne_sprung_auch_wenn_sie_unterbrochen_werden() {
        let pegel = stimme(1.0);
        for form in Form::ALLE {
            for a in ALLE {
                for b in ALLE {
                    for c in ALLE {
                        // Das schnelle Modell braucht oft nur 60 ms: Dann kommt der Haken mitten im Übergang.
                        for nach in [1usize, 4, 9, 20, 90] {
                            let start = bild(None, a, 0.0, lage(form, 5.0, &pegel));
                            let mut vorher = start.clone();
                            let mut mitte = None;
                            for n in 0..nach + 90 {
                                let l = lage(form, 5.0 + n as f64 / 60.0, &pegel);
                                let jetzt = if n < nach {
                                    bild(Some(&start), b, n as f64 / 60.0, l)
                                } else {
                                    bild(Some(mitte.get_or_insert_with(|| vorher.clone())), c, (n - nach) as f64 / 60.0, l)
                                };
                                let wo = format!("{form:?} {a:?} {b:?} {c:?} {nach} {n}");
                                assert!(sprung(&vorher, &jetzt) < 9.0, "{wo}: Sprung {}", sprung(&vorher, &jetzt));
                                assert!((vorher.breite - jetzt.breite).abs() < 18.0, "{wo}: Breite");
                                assert!((vorher.zeichen - jetzt.zeichen).abs() < 0.1 && (vorher.tupfer - jetzt.tupfer).abs() < 0.2, "{wo}: Zeichen");
                                pruefen(&jetzt, &wo);
                                vorher = jetzt;
                            }
                            assert_eq!(vorher.zeichen, if c.zeichen() { 1.0 } else { 0.0 });
                            assert_eq!(vorher.breite, if c.zeichen() { form.schmal() } else { form.breit() });
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn jede_form_fliesst_in_denselben_haken() {
        let pegel = stimme(0.6);
        for form in Form::ALLE {
            for szene in [Szene::Hoeren, Szene::Warten] {
                let von = bild(None, szene, 9.0, lage(form, 5.0, &pegel));
                let b = bild(Some(&von), Szene::Haken, 1.0, lage(form, 6.0, &pegel));
                assert!(b.kugel.is_none() && b.mikrofon.is_none(), "{form:?}");
                let punkte: Vec<_> = if b.striche.is_empty() { b.linien[0].punkte.clone() } else { b.striche.iter().flat_map(|s| [s.von, s.bis]).collect() };
                for ecke in HAKEN {
                    assert!(punkte.iter().any(|p| weg(*p, ecke) < 1e-9), "{form:?} {szene:?}: {ecke:?} fehlt");
                }
                // Ohne Lücke von einem Ende zum anderen.
                assert!(b.striche.windows(2).all(|s| weg(s[0].bis, s[1].von) < 1e-9), "{form:?}");
            }
        }
    }

    #[test]
    fn welle_wird_stetig_kuerzer() {
        let pegel = stimme(0.6);
        for szene in [Szene::Hoeren, Szene::Warten] {
            let von = bild(None, szene, 9.0, lage(Form::Linie, 5.0, &pegel));
            let laenge = |b: &Bild| b.linien[0].punkte.windows(2).map(|e| weg(e[0], e[1])).sum::<f64>();
            let mut vorher = von.clone();
            for n in 0..=60 {
                let t = n as f64 / 60.0;
                let b = bild(Some(&von), Szene::Haken, t, lage(Form::Linie, 5.0 + t, &pegel));
                // Anfangs darf sie wachsen, weil die Welle noch einmal Schwung holt.
                assert!(t < 0.25 || laenge(&b) <= laenge(&vorher) + 1e-9, "{szene:?} {t}");
                vorher = b;
            }
        }
    }

    #[test]
    fn stimme_bewegt_jede_form() {
        let hoch = |form, laut: f64| {
            let pegel = stimme(laut);
            (0..60).map(|n| bild(None, Szene::Hoeren, 9.0, lage(form, n as f64 / 20.0, &pegel))).fold(0.0f64, |m, b| {
                let linien = b.linien.iter().flat_map(|l| &l.punkte).map(|p| p.1.abs());
                let kugel = b.kugel.iter().map(|k| k.radius);
                linien.chain(b.striche.iter().map(|s| s.bis.1.abs())).chain(kugel).fold(m, f64::max)
            })
        };
        for form in Form::ALLE {
            assert!(hoch(form, 1.0) > hoch(form, 0.0) + 5.0, "{form:?}: {} {}", hoch(form, 0.0), hoch(form, 1.0));
        }
    }

    #[test]
    fn reduzierte_bewegung_steht_sofort() {
        let pegel = Pegel::default();
        for form in Form::ALLE {
            let ruhig = |uhr| Lage { ruhig: true, ..lage(form, uhr, &pegel) };
            let von = bild(None, Szene::Warten, 9.0, ruhig(3.0));
            assert_eq!(von, bild(None, Szene::Warten, 9.0, ruhig(4.0)));
            let b = bild(Some(&von), Szene::Haken, 0.0, ruhig(3.0));
            assert_eq!((b.breite, b.zeichen, b.licht.1), (form.schmal(), 1.0, 0.0));
        }
        assert_eq!(auftritt(0.0, false, true).1, 0.0);
    }

    #[test]
    fn pegel_schnell_hinauf_langsam_hinunter() {
        let mut p = Pegel::default();
        (0..6).for_each(|_| p.weiter(1.0 / 60.0, 1.0, true));
        assert!(p.wert > 0.8);
        (0..6).for_each(|_| p.weiter(1.0 / 60.0, 0.0, true));
        assert!(p.wert > 0.4);
    }

    #[test]
    fn verlauf_gleitet_und_steht_nach_dem_ende() {
        let mut p = stimme(1.0);
        for n in 0..60 {
            let vorher = p.vor(0.5);
            p.weiter(1.0 / 60.0, (n % 9) as f64 / 9.0, true);
            assert!((p.vor(0.5) - vorher).abs() < 0.35);
        }
        let (steht, zeit) = (p.vor(0.0), p.zeit);
        p.weiter(1.0, 0.0, false);
        assert_eq!((p.vor(0.0), p.zeit), (steht, zeit));
        assert!(p.wert < 0.01 && p.vor(60.0) == 0.0);
    }
}
