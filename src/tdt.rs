//! Der Wortteil von Parakeet TDT, ganz in Rust: zwei LSTM-Schichten als Gedächtnis und das Netz, das aus Klang und
//! Gedächtnis das nächste Wortstück und seine Dauer wählt.
//!
//! Core ML bräuchte dafür zwei Aufrufe je Wortstück. Der Klangteil wird hier für alle Rahmen auf einmal umgerechnet,
//! damit bleibt je Schritt nur eine kleine Matrix übrig.
use crate::algebra::{groesster, mal_transponiert, mal_vektor};
use crate::gewichte::Gewichte;
use std::path::Path;

pub const KLANG: usize = 1024;
const H: usize = 640;
const STUECKE: usize = 8193;
pub const LEER: usize = 8192;
const AUSGANG: usize = STUECKE + 5;
/// Mehr Stücke in einem Rahmen (80 ms) gibt es in echter Sprache nicht; das schützt vor Endlosschleifen.
const HOECHSTENS_JE_RAHMEN: usize = 10;

struct Lstm {
    ein: Vec<f32>,
    rueck: Vec<f32>,
    schwelle: Vec<f32>,
}

#[derive(Clone)]
pub struct Zustand {
    h: [Vec<f32>; 2],
    c: [Vec<f32>; 2],
    /// Beitrag des Gedächtnisses zur Entscheidung, schon umgerechnet.
    vorhersage: Vec<f32>,
}

/// Was beim vorigen Lesen herauskam. Beim Mitschreiben hört das Modell dieselbe Aufnahme immer wieder, nur ein Stück länger, und entscheidet
/// fast überall gleich. Deshalb wird auf Verdacht gleich mehrfach gerechnet und nur übernommen, was wirklich so gekommen wäre.
pub struct Spur {
    anfang: Zustand,
    /// Jedes geschriebene Stück und das Gedächtnis danach. Es hängt nur von den Stücken ab, nicht vom Klang.
    da: Vec<(u32, Zustand)>,
    /// Wo entschieden wurde: nach wie vielen Stücken und in welchem Rahmen.
    stellen: Vec<(usize, usize)>,
}

/// So viele Stellen werden zugleich gerechnet. Die große Matrix muss dafür nur einmal durch den Speicher.
const ZUGLEICH: usize = 16;

pub struct Tdt {
    einbettung: Vec<f32>,
    schichten: [Lstm; 2],
    klang: (Vec<f32>, Vec<f32>),
    gedaechtnis: (Vec<f32>, Vec<f32>),
    ausgang: (Vec<f32>, Vec<f32>),
    /// Je Wortstück 0, oder −∞ für die, die es in der gewählten Sprache nicht gibt.
    sperre: Vec<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Stueck {
    pub id: u32,
    pub rahmen: u32,
    /// Wie wahrscheinlich das Modell selbst dieses Stück fand, 0 bis 1.
    pub gewiss: f32,
}

impl PartialEq for Stueck {
    fn eq(&self, o: &Self) -> bool {
        (self.id, self.rahmen) == (o.id, o.rahmen)
    }
}

/// Anteil des gewählten Stücks an allen.
fn gewiss(wahl: &[f32], id: usize) -> f32 {
    1.0 / wahl[..STUECKE].iter().map(|w| (w - wahl[id]).exp()).sum::<f32>()
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

impl Lstm {
    fn schritt(&self, x: &[f32], h: &mut [f32], c: &mut [f32]) {
        let mut t = self.schwelle.clone();
        mal_vektor(&self.ein, x, &mut t);
        mal_vektor(&self.rueck, h, &mut t);
        // Reihenfolge im Core-ML-Paket: Eingang, Vergessen, Ausgang, Zelle.
        let (i, rest) = t.split_at(H);
        let (f, rest) = rest.split_at(H);
        let (o, z) = rest.split_at(H);
        for k in 0..H {
            c[k] = sigmoid(f[k]) * c[k] + sigmoid(i[k]) * z[k].tanh();
            h[k] = sigmoid(o[k]) * c[k].tanh();
        }
    }
}

impl Spur {
    pub fn neu(anfang: Zustand) -> Self {
        Self { anfang, da: Vec::new(), stellen: Vec::new() }
    }

    pub fn vergessen(&mut self) {
        self.da.clear();
        self.stellen.clear();
    }

    fn gedaechtnis(&self, n: usize) -> &Zustand {
        n.checked_sub(1).map_or(&self.anfang, |i| &self.da[i].1)
    }
}

impl Tdt {
    pub fn laden(ordner: &Path) -> Result<Self, String> {
        let d = Gewichte::laden(&ordner.join("Decoder.mlmodelc"))?;
        let j = Gewichte::laden(&ordner.join("JointDecisionv3.mlmodelc"))?;
        let lstm = |a: u8, b: u8, s: u8| -> Result<Lstm, String> {
            Ok(Lstm {
                ein: d.f16(&format!("concat_{a}_to_fp16"), &[4 * H, H])?,
                rueck: d.f16(&format!("concat_{b}_to_fp16"), &[4 * H, H])?,
                schwelle: d.f16(&format!("concat_{s}_to_fp16"), &[4 * H])?,
            })
        };
        let paar = |name: &str, aus: usize, ein: usize| -> Result<_, String> {
            Ok((
                j.f16(&format!("joint_module_{name}_weight_to_fp16"), &[aus, ein])?,
                j.f16(&format!("joint_module_{name}_bias_to_fp16"), &[aus])?,
            ))
        };
        Ok(Self {
            einbettung: d.f16("module_prediction_embed_weight_to_fp16", &[STUECKE, H])?,
            schichten: [lstm(1, 2, 0)?, lstm(4, 5, 3)?],
            klang: paar("enc", H, KLANG)?,
            gedaechtnis: paar("pred", H, H)?,
            ausgang: paar("joint_net_2", AUSGANG, H)?,
            sperre: vec![0.0; LEER],
        })
    }

    /// Schreibt künftig nur noch Stücke, die `erlaubt` durchlässt.
    pub fn einschraenken(&mut self, erlaubt: impl Fn(usize) -> bool) {
        self.sperre = (0..LEER).map(|i| if erlaubt(i) { 0.0 } else { f32::NEG_INFINITY }).collect();
    }

    pub fn anfang(&self) -> Zustand {
        let leer = || [vec![0.0; H], vec![0.0; H]];
        let mut z = Zustand { h: leer(), c: leer(), vorhersage: vec![0.0; H] };
        self.merken(&mut z, LEER);
        z
    }

    pub fn merken(&self, z: &mut Zustand, id: usize) {
        self.schichten[0].schritt(&self.einbettung[id * H..][..H], &mut z.h[0], &mut z.c[0]);
        let x = z.h[0].clone();
        self.schichten[1].schritt(&x, &mut z.h[1], &mut z.c[1]);
        z.vorhersage.copy_from_slice(&self.gedaechtnis.1);
        mal_vektor(&self.gedaechtnis.0, &z.h[1], &mut z.vorhersage);
    }

    /// Ausgabe der letzten Schicht, für den Abgleich mit dem Core-ML-Paket.
    pub fn letzte_schicht(z: &Zustand) -> &[f32] {
        &z.h[1]
    }

    /// Der Klang, umgerechnet für die Entscheidung.
    fn hoeren(&self, klang: &[f32]) -> Vec<f32> {
        let rahmen = klang.len() / KLANG;
        let mut hoeren = vec![0.0; rahmen * H];
        mal_transponiert(&klang[..rahmen * KLANG], &self.klang.0, KLANG, &mut hoeren);
        hoeren
    }

    fn innen(&self, hoeren: &[f32], t: usize, z: &Zustand, innen: &mut [f32]) {
        for (k, x) in innen.iter_mut().enumerate() {
            *x = (hoeren[t * H + k] + self.klang.1[k] + z.vorhersage[k]).max(0.0);
        }
    }

    /// Wortstück und Dauer.
    fn waehlen(&self, wahl: &mut [f32]) -> (usize, usize) {
        wahl.iter_mut().zip(&self.sperre).for_each(|(w, s)| *w += s);
        (groesster(&wahl[..STUECKE]), groesster(&wahl[STUECKE..]))
    }

    /// `klang`: Rahmen für Rahmen je 1024 Werte. Gibt die Stücke mit ihrem Rahmen zurück und führt den Zustand fort.
    pub fn lesen(&self, klang: &[f32], z: &mut Zustand) -> Vec<Stueck> {
        let hoeren = self.hoeren(klang);
        let mut stuecke = Vec::new();
        let mut ort = Ort::default();
        let mut innen = vec![0.0f32; H];
        let mut wahl = vec![0.0f32; AUSGANG];
        while ort.t < hoeren.len() / H {
            self.innen(&hoeren, ort.t, z, &mut innen);
            wahl.copy_from_slice(&self.ausgang.1);
            mal_vektor(&self.ausgang.0, &innen, &mut wahl);
            let (id, dauer) = self.waehlen(&mut wahl);
            if id != LEER {
                stuecke.push(Stueck { id: id as u32, rahmen: ort.t as u32, gewiss: gewiss(&wahl, id) });
                self.merken(z, id);
            }
            ort.weiter(id == LEER, dauer);
        }
        stuecke
    }

    /// Dasselbe Ergebnis wie `lesen` ab dem Anfang der Spur, aber schneller, wenn es dem vorigen ähnelt.
    pub fn nachlesen(&self, klang: &[f32], spur: &mut Spur) -> Vec<Stueck> {
        let hoeren = self.hoeren(klang);
        let rahmen = hoeren.len() / H;
        let vorige = std::mem::take(&mut spur.stellen);
        let mut stuecke: Vec<Stueck> = Vec::new();
        let mut ort = Ort::default();
        let mut stellen = Vec::with_capacity(ZUGLEICH);
        let mut innen = vec![0.0f32; ZUGLEICH * H];
        let mut wahl = vec![0.0f32; ZUGLEICH * AUSGANG];
        while ort.t < rahmen {
            let hier = (stuecke.len(), ort.t);
            stellen.clear();
            stellen.push(hier);
            let ab = vorige.partition_point(|s| *s <= hier);
            stellen.extend(vorige[ab..].iter().copied().take_while(|s| s.0 <= spur.da.len()).filter(|s| s.1 < rahmen).take(ZUGLEICH - 1));
            // Hinter dem Bekannten kommt am ehesten eine Weile nichts.
            let (n, t) = stellen[stellen.len() - 1];
            stellen.extend((t + 1..rahmen).take((ZUGLEICH - stellen.len()).min(3)).map(|t| (n, t)));
            let innen = &mut innen[..stellen.len() * H];
            let wahl = &mut wahl[..stellen.len() * AUSGANG];
            for (s, innen) in stellen.iter().zip(innen.chunks_exact_mut(H)) {
                self.innen(&hoeren, s.1, spur.gedaechtnis(s.0), innen);
            }
            mal_transponiert(innen, &self.ausgang.0, H, wahl);
            for (s, wahl) in stellen.iter().zip(wahl.chunks_exact_mut(AUSGANG)) {
                if *s != (stuecke.len(), ort.t) {
                    continue;
                }
                spur.stellen.push(*s);
                wahl.iter_mut().zip(&self.ausgang.1).for_each(|(w, b)| *w += b);
                let (id, dauer) = self.waehlen(wahl);
                ort.weiter(id == LEER, dauer);
                if id == LEER {
                    continue;
                }
                stuecke.push(Stueck { id: id as u32, rahmen: s.1 as u32, gewiss: gewiss(wahl, id) });
                if spur.da.get(s.0).is_none_or(|d| d.0 != id as u32) {
                    // Ab hier ist alles auf Verdacht Gerechnete hinfällig.
                    let mut z = spur.gedaechtnis(s.0).clone();
                    self.merken(&mut z, id);
                    spur.da.truncate(s.0);
                    spur.da.push((id as u32, z));
                    break;
                }
            }
        }
        stuecke
    }
}

/// Wo das Lesen steht.
#[derive(Default)]
struct Ort {
    t: usize,
    im_rahmen: usize,
}

impl Ort {
    fn weiter(&mut self, leer: bool, dauer: usize) {
        if leer {
            self.t += dauer.max(1);
            self.im_rahmen = 0;
            return;
        }
        self.t += dauer;
        self.im_rahmen = if dauer == 0 { self.im_rahmen + 1 } else { 0 };
        if self.im_rahmen >= HOECHSTENS_JE_RAHMEN {
            self.t += 1;
            self.im_rahmen = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nachlesen_wie_lesen() {
        let mut saat = 7u32;
        let mut zufall = |n: usize, s: f32| -> Vec<f32> {
            (0..n)
                .map(|_| {
                    saat = saat.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    ((saat >> 8) as f32 / 8_388_608.0 - 1.0) * s
                })
                .collect()
        };
        let mut lstm = || Lstm { ein: zufall(4 * H * H, 0.1), rueck: zufall(4 * H * H, 0.1), schwelle: zufall(4 * H, 0.1) };
        let schichten = [lstm(), lstm()];
        let mut t = Tdt {
            einbettung: zufall(STUECKE * H, 1.0),
            schichten,
            klang: (zufall(H * KLANG, 0.05), zufall(H, 0.1)),
            gedaechtnis: (zufall(H * H, 0.3), zufall(H, 0.1)),
            ausgang: (zufall(AUSGANG * H, 0.1), zufall(AUSGANG, 0.1)),
            sperre: vec![0.0; LEER],
        };
        // Oft genug kommt nichts, damit beide Fälle vorkommen.
        t.ausgang.1[LEER] = 2.7;
        let klang = zufall(40 * KLANG, 1.0);
        let anders = zufall(40 * KLANG, 1.0);
        let mut spur = Spur::neu(t.anfang());
        let (mut stuecke, mut leer) = (0, 0);
        for (k, bis) in [(&klang, 12), (&klang, 14), (&anders, 9), (&klang, 3), (&anders, 0), (&klang, 14)] {
            let k = &k[..bis * KLANG];
            let soll = t.lesen(k, &mut t.anfang());
            assert_eq!(t.nachlesen(k, &mut spur), soll);
            stuecke += soll.len();
            leer += spur.stellen.len() - soll.len();
        }
        assert!(stuecke > 10 && leer > 10, "{stuecke} {leer}");
        spur.vergessen();
        assert!(spur.da.is_empty() && spur.stellen.is_empty());
        assert_eq!(t.nachlesen(&klang[..14 * KLANG], &mut spur), t.lesen(&klang[..14 * KLANG], &mut t.anfang()));
    }
}
