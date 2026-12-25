//! Der Wortteil von Cohere Transcribe 2, gerechnet mit den Gewichten aus dem Core-ML-Paket. Core ML rechnet immer nur ein Stück auf
//! einmal und braucht dafür 5 bis 9 ms. Hier werden viele Stücke gemeinsam gerechnet: Der Text des schnellen Modells dient als
//! Entwurf (siehe `vorgriff`), und nur wo das genaue Modell etwas anderes schreibt, kommt ein weiterer Durchgang dazu.
use crate::algebra::{anteile, hoch, mal, mal_transponiert};
use crate::gewichte::Gewichte;
use crate::tafel::Tafel;
use crate::vorgriff::{self, Weite, orte, sichtbar};
use std::ops::Range;
use std::path::Path;

#[derive(Clone, Copy)]
struct Masse {
    breite: usize,
    /// Köpfe für Fragen; je `teilen` von ihnen benutzen dieselben Schlüssel und Werte des schon Geschriebenen.
    koepfe: usize,
    teilen: usize,
    kopf: usize,
    innen: usize,
    schichten: usize,
    worte: usize,
    lang: usize,
}

/// Ein Durchgang kostet hier so viel wie 60 Stücke mehr, deshalb kommt meist die ganze Vorlage auf einmal dran.
const WEITE: Weite = Weite { vor: 96, zweige: 2, je_zweig: 8, nachziehen: true };

const GROSS: Masse = Masse { breite: 1024, koepfe: 8, teilen: 2, kopf: 128, innen: 3072, schichten: 8, worte: 16_384, lang: 352 };

/// Zusammen sind es 260 MB.
struct Schicht {
    norm_selbst: Vec<f32>,
    q: Tafel,
    q_norm: Vec<f32>,
    k: Tafel,
    k_norm: Vec<f32>,
    v: Tafel,
    o: Tafel,
    norm_klang: Vec<f32>,
    kq: Tafel,
    kq_norm: Vec<f32>,
    ko: Tafel,
    norm_um: Vec<f32>,
    tor: Tafel,
    wert: Tafel,
    aus: Tafel,
}

pub struct Schreiber {
    m: Masse,
    worte: Tafel,
    schichten: Vec<Schicht>,
    norm: Vec<f32>,
    neigung: Vec<f32>,
    /// Drehung je Stelle im Text.
    cos: Vec<f32>,
    sin: Vec<f32>,
}

/// Was der Klangteil für eine Schicht liefert: je Kopf Schlüssel und Werte, eine Zeile je Klangrahmen.
pub struct Klang {
    pub k: Vec<Vec<f32>>,
    pub v: Vec<Vec<f32>>,
}

struct Stift<'a> {
    s: &'a Schreiber,
    klang: &'a [Klang],
    /// Je Schicht und Kopfgruppe Schlüssel und Werte des schon Geschriebenen.
    k: Vec<Vec<Vec<f32>>>,
    v: Vec<Vec<Vec<f32>>>,
    da: usize,
    durchgaenge: usize,
}

/// Teilt jede Zeile durch ihre mittlere Größe (RMS), dann mal `g`.
fn norm(x: &[f32], g: &[f32]) -> Vec<f32> {
    let mut aus = Vec::with_capacity(x.len());
    for z in x.chunks_exact(g.len()) {
        // Nur gegen das Teilen durch 0; im Paket steht dieselbe Größenordnung.
        let s = 1.0 / (z.iter().map(|a| a * a).sum::<f32>() / g.len() as f32 + 1e-12).sqrt();
        aus.extend(z.iter().zip(g).map(|(a, g)| a * s * g));
    }
    aus
}

fn dazu(x: &mut [f32], y: &[f32]) {
    x.iter_mut().zip(y).for_each(|(a, b)| *a += b);
}

/// Aus Zeilen mit allen Köpfen nebeneinander: je Kopf seine Zeilen hintereinander.
fn je_kopf(x: &[f32], koepfe: usize, kopf: usize) -> Vec<Vec<f32>> {
    let mut aus = vec![Vec::with_capacity(x.len() / koepfe); koepfe];
    for z in x.chunks_exact(koepfe * kopf) {
        aus.iter_mut().zip(z.chunks_exact(kopf)).for_each(|(a, s)| a.extend_from_slice(s));
    }
    aus
}

impl Schreiber {
    pub fn laden(paket: &Path) -> Result<Self, String> {
        Self::aus(&Gewichte::laden(paket)?, GROSS)
    }

    fn aus(g: &Gewichte, m: Masse) -> Result<Self, String> {
        let (d, alle, geteilt) = (m.breite, m.koepfe * m.kopf, m.koepfe / m.teilen * m.kopf);
        let schicht = |i: usize| -> Result<Schicht, String> {
            let f = |n: &str, l: usize| g.f16(&format!("layers_{i}_{n}_weight_to_fp16"), &[l]);
            let t = |n: &str, aus: usize, ein: usize| g.tafel(&format!("layers_{i}_{n}_weight_to_fp16_palettized"), aus, ein).map(|w| Tafel::neu(&w, ein));
            Ok(Schicht {
                norm_selbst: f("norm_self", d)?,
                q: t("q", alle, d)?,
                q_norm: f("q_norm", m.kopf)?,
                k: t("k", geteilt, d)?,
                k_norm: f("k_norm", m.kopf)?,
                v: t("v", geteilt, d)?,
                o: t("o", d, alle)?,
                norm_klang: f("norm_cross", d)?,
                kq: t("cq", alle, d)?,
                kq_norm: f("cq_norm", m.kopf)?,
                ko: t("co", d, alle)?,
                norm_um: f("norm_ffn", d)?,
                tor: t("mlp_gate", m.innen, d)?,
                wert: t("mlp_up", m.innen, d)?,
                aus: t("mlp_down", d, m.innen)?,
            })
        };
        // Das Auspacken der Tafeln ist der längste Teil, deshalb alle Schichten gleichzeitig.
        let schichten = std::thread::scope(|s| {
            let faeden: Vec<_> = (0..m.schichten).map(|i| s.spawn(move || schicht(i))).collect();
            faeden.into_iter().map(|f| f.join().unwrap_or(Err("Schicht nicht geladen".into()))).collect::<Result<Vec<_>, _>>()
        })?;
        // Alle übrigen Zuschläge sind im Paket 0. Wäre das anders, passte dieses Programm nicht dazu.
        for (name, l) in [("linear_0_bias_0_to_fp16", d), ("linear_1_bias_0_to_fp16", geteilt), ("linear_6_bias_0_to_fp16", m.innen)] {
            if g.f16(name, &[l])?.iter().any(|&w| w != 0.0) {
                return Err("Wortteil: andere Bauart als erwartet".into());
            }
        }
        Ok(Self {
            m,
            worte: Tafel::neu(&g.f16_roh("embed_to_fp16", &[m.worte, d])?, d),
            schichten,
            norm: g.f16("norm_weight_to_fp16", &[d])?,
            neigung: g.f16(&format!("linear_{}_bias_0_to_fp16", 9 * m.schichten), &[m.worte])?,
            cos: g.f16("cos_to_fp16", &[m.lang, m.kopf])?,
            sin: g.f16("sin_to_fp16", &[m.lang, m.kopf])?,
        })
    }

    /// Schreibt nach `vorspann`, bis `ende` kommt. `entwurf` ist ein ähnlicher Text und ändert nur die Dauer, nie das Ergebnis.
    /// Die Zahl ist die der Durchgänge.
    pub fn schreiben(&self, klang: &[Klang], vorspann: &[u32], entwurf: &[u32], ende: u32) -> Result<(Vec<u32>, usize), String> {
        if vorspann.is_empty() || klang.len() != self.m.schichten {
            return Err("Wortteil: Angaben passen nicht zum Modell".into());
        }
        let gruppen = self.m.koepfe / self.m.teilen;
        let leer = vec![vec![Vec::new(); gruppen]; self.m.schichten];
        let mut stift = Stift { s: self, klang, k: leer.clone(), v: leer, da: 0, durchgaenge: 0 };
        let platz = self.m.lang - vorspann.len();
        let (ids, _) = vorgriff::schreiben(&mut stift, vorspann, entwurf, ende, self.m.worte, platz, WEITE)?;
        Ok((ids, stift.durchgaenge))
    }

    /// Dreht jede Zeile eines Kopfs nach ihrer Stelle im Text.
    fn drehen(&self, x: &mut [f32], ort: &[(usize, usize)]) {
        let (n, h) = (self.m.kopf, self.m.kopf / 2);
        for (z, &(_, stelle)) in x.chunks_exact_mut(n).zip(ort) {
            let (cos, sin) = (&self.cos[stelle * n..][..n], &self.sin[stelle * n..][..n]);
            let (a, b) = z.split_at_mut(h);
            for i in 0..h {
                (a[i], b[i]) = (a[i] * cos[i] - b[i] * sin[i], b[i] * cos[h + i] + a[i] * sin[h + i]);
            }
        }
    }

    /// Mischt je Zeile von `q` die Werte `v` danach, wie gut die Schlüssel `k` passen.
    fn mischen(&self, q: &[f32], k: &[f32], v: &[f32], sicht: Option<&dyn Fn(usize, usize) -> bool>) -> Vec<f32> {
        let n = self.m.kopf;
        let spalten = k.len() / n;
        let mut p = vec![0.0; q.len() / n * spalten];
        mal_transponiert(q, k, n, &mut p);
        let teiler = 1.0 / (n as f32).sqrt();
        for (i, z) in p.chunks_exact_mut(spalten).enumerate() {
            z.iter_mut().for_each(|w| *w *= teiler);
            if let Some(f) = sicht {
                z.iter_mut().enumerate().filter(|(j, _)| !f(i, *j)).for_each(|(_, w)| *w = f32::NEG_INFINITY);
            }
            anteile(z);
        }
        let mut y = vec![0.0; q.len()];
        mal(&p, v, spalten, &mut y);
        y
    }

    /// Setzt die Köpfe wieder nebeneinander und führt sie zusammen.
    fn sammeln(&self, koepfe: &[Vec<f32>], o: &Tafel) -> Vec<f32> {
        let n = self.m.kopf;
        let zeilen = koepfe[0].len() / n;
        let mut alle = Vec::with_capacity(zeilen * n * koepfe.len());
        for i in 0..zeilen {
            koepfe.iter().for_each(|k| alle.extend_from_slice(&k[i * n..(i + 1) * n]));
        }
        o.mal(&alle)
    }
}

impl vorgriff::Stift for Stift<'_> {
    fn weiter(&mut self, vor: &[u32], zweige: &[&[u32]]) -> Result<Vec<f32>, String> {
        let (s, m, da) = (self.s, self.s.m, self.da);
        let ort = orte(da, vor.len(), zweige);
        let mut x = Vec::with_capacity(ort.len() * m.breite);
        for &i in vor.iter().chain(zweige.iter().copied().flatten()) {
            if i as usize >= m.worte {
                return Err("Wortstück außerhalb des Modells".into());
            }
            x.extend(s.worte.spalte(i as usize));
        }
        let sicht = |i: usize, j: usize| sichtbar(&ort, da, i, j);
        for (((sch, klang), k), v) in s.schichten.iter().zip(self.klang).zip(&mut self.k).zip(&mut self.v) {
            let n = norm(&x, &sch.norm_selbst);
            let mut q = je_kopf(&norm(&sch.q.mal(&n), &sch.q_norm), m.koepfe, m.kopf);
            q.iter_mut().for_each(|q| s.drehen(q, &ort));
            let gruppen = m.koepfe / m.teilen;
            let mut neu = je_kopf(&norm(&sch.k.mal(&n), &sch.k_norm), gruppen, m.kopf);
            neu.iter_mut().for_each(|k| s.drehen(k, &ort));
            k.iter_mut().zip(&neu).for_each(|(k, n)| k.extend_from_slice(n));
            v.iter_mut().zip(je_kopf(&sch.v.mal(&n), gruppen, m.kopf)).for_each(|(v, n)| v.extend(n));
            let y: Vec<_> = q.iter().enumerate().map(|(i, q)| s.mischen(q, &k[i / m.teilen], &v[i / m.teilen], Some(&sicht))).collect();
            dazu(&mut x, &s.sammeln(&y, &sch.o));

            let n = norm(&x, &sch.norm_klang);
            let q = je_kopf(&norm(&sch.kq.mal(&n), &sch.kq_norm), m.koepfe, m.kopf);
            let y: Vec<_> = q.iter().zip(klang.k.iter().zip(&klang.v)).map(|(q, (k, v))| s.mischen(q, k, v, None)).collect();
            dazu(&mut x, &s.sammeln(&y, &sch.ko));

            let n = norm(&x, &sch.norm_um);
            let (mut tor, wert) = (sch.tor.mal(&n), sch.wert.mal(&n));
            // SiLU: x / (1 + e^-x)
            let mut e: Vec<f32> = tor.iter().map(|t| -t).collect();
            hoch(&mut e);
            tor.iter_mut().zip(e).zip(wert).for_each(|((t, e), w)| *t = *t / (1.0 + e) * w);
            dazu(&mut x, &sch.aus.mal(&tor));
        }
        self.da += vor.len();
        self.durchgaenge += 1;
        let mut punkte = s.worte.mal(&norm(&x[(vor.len() - 1) * m.breite..], &s.norm));
        punkte.chunks_exact_mut(m.worte).for_each(|z| dazu(z, &s.neigung));
        Ok(punkte)
    }

    fn behalten(&mut self, zweig: Range<usize>) {
        let kopf = self.s.m.kopf;
        // Vor den Zweigen, die ab 1 zählen, stehen schon alle Stücke aus `vor`.
        let (ab, n) = (self.da + zweig.start.max(1) - 1, zweig.len());
        for k in self.k.iter_mut().chain(&mut self.v).flatten() {
            k.copy_within(ab * kopf..(ab + n) * kopf, self.da * kopf);
            k.truncate((self.da + n) * kopf);
        }
        self.da += n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use half::vec::HalfFloatVecExt;
    use vorgriff::Stift as _;

    /// Zufallsmodell, denn die echten Gewichte sind zu groß für das Projekt. Gegen das Original prüft `vellum-validate schreiber`.
    fn klein() -> (Schreiber, Vec<Klang>) {
        let m = Masse { breite: 24, koepfe: 4, teilen: 2, kopf: 8, innen: 32, schichten: 2, worte: 40, lang: 32 };
        let mut z = 1u64;
        let mut w = move |n: usize| -> Vec<f32> {
            (0..n)
                .map(|_| {
                    z ^= z << 13;
                    z ^= z >> 7;
                    z ^= z << 17;
                    (z % 2000) as f32 / 1000.0 - 1.0
                })
                .collect()
        };
        let tafel = |w: &[f32], innen| Tafel::neu(&Vec::from_f32_slice(w), innen);
        let winkel = |f: fn(f32) -> f32| (0..m.lang * m.kopf).map(|i| f((i / m.kopf) as f32 / (1 + i % (m.kopf / 2)) as f32)).collect();
        let schichten = (0..m.schichten)
            .map(|_| Schicht {
                norm_selbst: w(24),
                q: tafel(&w(32 * 24), 24),
                q_norm: w(8),
                k: tafel(&w(16 * 24), 24),
                k_norm: w(8),
                v: tafel(&w(16 * 24), 24),
                o: tafel(&w(24 * 32), 32),
                norm_klang: w(24),
                kq: tafel(&w(32 * 24), 24),
                kq_norm: w(8),
                ko: tafel(&w(24 * 32), 32),
                norm_um: w(24),
                tor: tafel(&w(32 * 24), 24),
                wert: tafel(&w(32 * 24), 24),
                aus: tafel(&w(24 * 32), 32),
            })
            .collect();
        let s = Schreiber { m, worte: tafel(&w(40 * 24), 24), schichten, norm: w(24), neigung: w(40), cos: winkel(f32::cos), sin: winkel(f32::sin) };
        let klang = (0..2).map(|_| Klang { k: (0..4).map(|_| w(5 * 8)).collect(), v: (0..4).map(|_| w(5 * 8)).collect() }).collect();
        (s, klang)
    }

    #[test]
    fn der_entwurf_aendert_nichts() {
        let (s, klang) = klein();
        // 99 gibt es nicht: Geschrieben wird, bis der Platz voll ist.
        let (ohne, langsam) = s.schreiben(&klang, &[3, 1, 4], &[], 99).unwrap();
        assert_eq!((ohne.len(), langsam), (29, 29));
        for entwurf in [ohne.clone(), ohne[2..].to_vec(), [&ohne[..5], &[7, 7], &ohne[8..]].concat(), vec![9; 12]] {
            let (mit, durchgaenge) = s.schreiben(&klang, &[3, 1, 4], &entwurf, 99).unwrap();
            assert_eq!(mit, ohne);
            assert!(durchgaenge <= langsam);
        }
        assert!(s.schreiben(&klang, &[3, 1, 4], &ohne, 99).unwrap().1 < 10);
        let (kurz, _) = s.schreiben(&klang, &[3, 1, 4], &ohne, ohne[6]).unwrap();
        assert_eq!(kurz, ohne[..ohne.iter().position(|w| *w == ohne[6]).unwrap()]);
    }

    #[test]
    fn zweige_sehen_einander_nicht() {
        let (s, klang) = klein();
        let leer = vec![vec![Vec::new(); 2]; 2];
        let mut a = Stift { s: &s, klang: &klang, k: leer.clone(), v: leer, da: 0, durchgaenge: 0 };
        let zusammen = a.weiter(&[3, 1], &[&[5, 6], &[8, 9]]).unwrap();
        a.behalten(3..5);
        let danach = a.weiter(&[2], &[]).unwrap();
        let leer = vec![vec![Vec::new(); 2]; 2];
        let mut b = Stift { s: &s, klang: &klang, k: leer.clone(), v: leer, da: 0, durchgaenge: 0 };
        for (id, soll) in [(3, None), (1, Some(&zusammen[..40])), (8, Some(&zusammen[120..160])), (9, Some(&zusammen[160..])), (2, Some(&danach[..]))] {
            let ist = b.weiter(&[id], &[]).unwrap();
            b.behalten(0..0);
            for (i, s) in ist.iter().zip(soll.unwrap_or(&ist)) {
                assert!((i - s).abs() < 1e-3, "{i} statt {s}");
            }
        }
    }
}
