//! Das Korrekturmodell: ein T5 mit Leser (Encoder) und Schreiber (Decoder), gerechnet mit den Gewichten aus den
//! ONNX-Dateien von Vellum 1. Der Schreiber merkt sich, was er schon gerechnet hat. Vellum 1 rechnete je Wort alles neu.
use crate::algebra::{mal, mal_transponiert};
use crate::onnx::Onnx;
use crate::stuecke::ENDE;
use crate::tafel::Tafel;
use crate::vorgriff::{self, Weite, orte, sichtbar};
use half::{f16, slice::HalfFloatSliceExt};
use serde::Deserialize;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

/// Der Schreiber beginnt mit diesem Stück.
const ANFANG: u32 = 0;
/// Über 491 Texte sind es damit im Mittel 6,1 Durchgänge, ohne Zweige 7,2 und mit nur 6 Stücken voraus 11,2. Vier Zweige bringen kaum mehr.
const WEITE: Weite = Weite { vor: 24, zweige: 2, je_zweig: 8, nachziehen: false };

#[derive(Deserialize)]
struct Masse {
    vocab_size: usize,
    d_model: usize,
    d_kv: usize,
    d_ff: usize,
    num_layers: usize,
    num_decoder_layers: usize,
    num_heads: usize,
    relative_attention_num_buckets: usize,
    relative_attention_max_distance: usize,
    layer_norm_epsilon: f32,
    feed_forward_proj: String,
    dense_act_fn: String,
    tie_word_embeddings: bool,
}

/// Matrizen liegen als `Tafel` halb so breit im Speicher wie in der Datei. Das ganze Modell belegt so 563 statt 1117 MB, und auf 491 Texte
/// antwortet es genauso.
struct Aufmerksam {
    norm: Vec<f32>,
    q: Tafel,
    k: Tafel,
    v: Tafel,
    o: Tafel,
}

struct Umformen {
    norm: Vec<f32>,
    tor: Tafel,
    wert: Tafel,
    aus: Tafel,
}

struct Schicht {
    selbst: Aufmerksam,
    vorlage: Option<Aufmerksam>,
    um: Umformen,
}

/// Leser oder Schreiber.
struct Turm {
    /// In diesem Modell haben beide Türme dieselbe Tafel, dann liegt sie nur einmal im Speicher.
    worte: Arc<Vec<f16>>,
    /// Zuschlag je Abstandsklasse und Kopf.
    abstand: Vec<f32>,
    schichten: Vec<Schicht>,
    norm: Vec<f32>,
}

/// Schlüssel und Werte, je Kopf hintereinander.
#[derive(Default, Clone)]
struct Gemerkt {
    k: Vec<Vec<f32>>,
    v: Vec<Vec<f32>>,
}

pub struct T5 {
    m: Masse,
    leser: Turm,
    schreiber: Turm,
    ausgabe: Tafel,
}

/// Laufender Zustand des Schreibers.
struct Stift<'a> {
    t: &'a T5,
    vorlage: Vec<Gemerkt>,
    selbst: Vec<Gemerkt>,
    da: usize,
}

impl Turm {
    fn laden(o: &mut Onnx, m: &Masse, schreiber: bool) -> Result<Self, String> {
        let (d, innen) = (m.d_model, m.num_heads * m.d_kv);
        let (p, s) = if schreiber { ("decoder.", "/decoder") } else { ("", "") };
        let aufmerksam = |o: &mut Onnx, b: usize, l: usize, art: &str| -> Result<Aufmerksam, String> {
            let mut w = |n: &str, form: [usize; 2]| o.von_schritt(&format!("{s}/block.{b}/layer.{l}/{art}/{n}/MatMul"), &form).map(|w| Tafel::aus_zeilen(w, form[0]));
            let (q, k, v, aus) = (w("q", [d, innen])?, w("k", [d, innen])?, w("v", [d, innen])?, w("o", [innen, d])?);
            Ok(Aufmerksam { norm: o.gewicht(&format!("{p}block.{b}.layer.{l}.layer_norm.weight"), &[d])?, q, k, v, o: aus })
        };
        let mut schichten = Vec::new();
        for b in 0..if schreiber { m.num_decoder_layers } else { m.num_layers } {
            let l = 1 + usize::from(schreiber);
            let selbst = aufmerksam(o, b, 0, "SelfAttention")?;
            let vorlage = if schreiber { Some(aufmerksam(o, b, 1, "EncDecAttention")?) } else { None };
            let mut w = |n: &str, form: [usize; 2]| o.von_schritt(&format!("{s}/block.{b}/layer.{l}/DenseReluDense/{n}/MatMul"), &form).map(|w| Tafel::aus_zeilen(w, form[0]));
            let (tor, wert, aus) = (w("wi_0", [d, m.d_ff])?, w("wi_1", [d, m.d_ff])?, w("wo", [m.d_ff, d])?);
            let um = Umformen { norm: o.gewicht(&format!("{p}block.{b}.layer.{l}.layer_norm.weight"), &[d])?, tor, wert, aus };
            schichten.push(Schicht { selbst, vorlage, um });
        }
        Ok(Self {
            worte: o.halb(if schreiber { "shared.weight" } else { "embed_tokens.weight" }, &[m.vocab_size, d])?.into(),
            abstand: o.gewicht(&format!("{p}block.0.layer.0.SelfAttention.relative_attention_bias.weight"), &[m.relative_attention_num_buckets, m.num_heads])?,
            schichten,
            norm: o.gewicht(&format!("{p}final_layer_norm.weight"), &[d])?,
        })
    }

    fn worte(&self, ids: &[u32], d: usize) -> Result<Vec<f32>, String> {
        let mut x = vec![0.0; ids.len() * d];
        for (z, &i) in x.chunks_exact_mut(d).zip(ids) {
            let ab = i as usize * d;
            self.worte.get(ab..ab + d).ok_or("Wortstück außerhalb des Modells")?.convert_to_f32_slice(z);
        }
        Ok(x)
    }
}

/// Teilt durch die mittlere Größe der Zeile (RMS), dann mal `g`.
fn norm(x: &[f32], g: &[f32], klein: f32) -> Vec<f32> {
    let mut aus = Vec::with_capacity(x.len());
    for z in x.chunks_exact(g.len()) {
        let s = 1.0 / (z.iter().map(|a| a * a).sum::<f32>() / g.len() as f32 + klein).sqrt();
        aus.extend(z.iter().zip(g).map(|(a, g)| a * s * g));
    }
    aus
}

fn dazu(x: &mut [f32], y: &[f32]) {
    x.iter_mut().zip(y).for_each(|(a, b)| *a += b);
}

/// `tanh` als Bruch zweier Polynome (Beiwerte wie in Eigen), auf wenige 1e-7 genau. Anders als der Aufruf der
/// Systembibliothek rechnet der Übersetzer das für viele Werte zugleich; vorher ging hier ein Fünftel der Zeit hin.
#[inline(always)]
fn tanh(x: f32) -> f32 {
    let x = x.clamp(-7.905, 7.905);
    let q = x * x;
    let oben = [-2.760_768_5e-16, 2.000_188e-13, -8.604_672e-11, 5.122_297e-8, 1.485_722_4e-5, 6.372_619_3e-4, 4.893_525e-3];
    let unten = [1.198_258_4e-6, 1.185_347_1e-4, 2.268_434_6e-3, 4.893_525e-3];
    let reihe = |b: &[f32]| b.iter().fold(0.0, |s, b| s * q + b);
    x * reihe(&oben) / reihe(&unten)
}

/// Klasse des Abstands `da - hier`. Nahe Abstände haben je eine Klasse, weite teilen sich logarithmisch die übrigen.
fn klasse(abstand: isize, beide: bool, klassen: usize, weit: usize) -> usize {
    let (klassen, zuschlag) = if beide { (klassen / 2, if abstand > 0 { klassen / 2 } else { 0 }) } else { (klassen, 0) };
    let n = if beide { abstand.unsigned_abs() } else { (-abstand).max(0) as usize };
    let genau = klassen / 2;
    zuschlag
        + if n < genau {
            n
        } else {
            let l = (n as f32 / genau as f32).ln() / (weit as f32 / genau as f32).ln() * (klassen - genau) as f32;
            (genau + l as usize).min(klassen - 1)
        }
}

impl T5 {
    /// `ordner` enthält `config.json`, `encoder_model.onnx` und `decoder_model.onnx`.
    pub fn laden(ordner: &Path) -> Result<Self, String> {
        let roh = std::fs::read(ordner.join("config.json")).map_err(|e| format!("config.json: {e}"))?;
        let m: Masse = serde_json::from_slice(&roh).map_err(|e| format!("config.json: {e}"))?;
        if m.feed_forward_proj != "gated-gelu" || m.dense_act_fn != "gelu_new" || m.tie_word_embeddings {
            return Err("Korrekturmodell: andere Bauart als erwartet".into());
        }
        // Beide Dateien gleichzeitig, das Lesen ist der längste Teil.
        let (leser, schreiber) = std::thread::scope(|s| {
            let l = s.spawn(|| Turm::laden(&mut Onnx::oeffnen(&ordner.join("encoder_model.onnx"))?, &m, false));
            let schreiber = Onnx::oeffnen(&ordner.join("decoder_model.onnx")).and_then(|mut o| {
                let t = Turm::laden(&mut o, &m, true)?;
                Ok((t, Tafel::aus_zeilen(o.von_schritt("/lm_head/MatMul", &[m.d_model, m.vocab_size])?, m.d_model)))
            });
            (l.join().unwrap_or(Err("Leser nicht geladen".into())), schreiber)
        });
        let (mut leser, (schreiber, ausgabe)) = (leser?, schreiber?);
        if leser.worte == schreiber.worte {
            leser.worte = schreiber.worte.clone();
        }
        Ok(Self { m, leser, schreiber, ausgabe })
    }

    /// `x * gewicht`, danach je Kopf zusammenhängend abgelegt und an `ziel` gehängt.
    fn koepfe(&self, x: &[f32], gewicht: &Tafel, ziel: &mut Vec<Vec<f32>>) {
        let (h, kv) = (self.m.num_heads, self.m.d_kv);
        let y = gewicht.mal_breit(x);
        ziel.resize(h, Vec::new());
        for zeile in y.chunks_exact(h * kv) {
            ziel.iter_mut().zip(zeile.chunks_exact(kv)).for_each(|(z, s)| z.extend_from_slice(s));
        }
    }

    /// Mischt je Zeile von `x` die gemerkten Werte. Anders als sonst üblich teilt T5 nicht durch die Wurzel der Breite.
    /// `zuschlag(kopf, zeile, spalte)` kommt vor dem Gewichten dazu.
    fn achten(&self, a: &Aufmerksam, x: &[f32], g: &Gemerkt, zuschlag: Option<&dyn Fn(usize, usize, usize) -> f32>) -> Vec<f32> {
        let (h, kv) = (self.m.num_heads, self.m.d_kv);
        let zeilen = x.len() / self.m.d_model;
        let mut q = Vec::new();
        self.koepfe(x, &a.q, &mut q);
        let mut alle = vec![0.0; zeilen * h * kv];
        for (kopf, q) in q.iter().enumerate() {
            let spalten = g.k[kopf].len() / kv;
            let mut p = vec![0.0; zeilen * spalten];
            mal_transponiert(q, &g.k[kopf], kv, &mut p);
            for (i, z) in p.chunks_exact_mut(spalten).enumerate() {
                for (j, w) in z.iter_mut().enumerate() {
                    *w += zuschlag.map_or(0.0, |f| f(kopf, i, j));
                }
                let max = z.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                z.iter_mut().for_each(|w| *w = (*w - max).exp());
                let s = 1.0 / z.iter().sum::<f32>();
                z.iter_mut().for_each(|w| *w *= s);
            }
            let mut y = vec![0.0; zeilen * kv];
            mal(&p, &g.v[kopf], spalten, &mut y);
            for (i, z) in y.chunks_exact(kv).enumerate() {
                let ab = (i * h + kopf) * kv;
                alle[ab..ab + kv].copy_from_slice(z);
            }
        }
        a.o.mal_breit(&alle)
    }

    fn umformen(&self, u: &Umformen, x: &mut [f32]) {
        let n = norm(x, &u.norm, self.m.layer_norm_epsilon);
        let (mut tor, wert) = (u.tor.mal_breit(&n), u.wert.mal_breit(&n));
        // GELU in der Näherung mit tanh, mit der das Modell trainiert wurde.
        let c = std::f32::consts::FRAC_2_PI.sqrt();
        tor.iter_mut().zip(&wert).for_each(|(t, w)| *t = 0.5 * *t * (1.0 + tanh(c * (*t + 0.044_715 * *t * *t * *t))) * w);
        dazu(x, &u.aus.mal_breit(&tor));
    }

    fn lesen(&self, ids: &[u32]) -> Result<Vec<f32>, String> {
        let m = &self.m;
        let mut x = self.leser.worte(ids, m.d_model)?;
        let zuschlag = |kopf: usize, i: usize, j: usize| {
            let k = klasse(j as isize - i as isize, true, m.relative_attention_num_buckets, m.relative_attention_max_distance);
            self.leser.abstand[k * m.num_heads + kopf]
        };
        for s in &self.leser.schichten {
            let n = norm(&x, &s.selbst.norm, m.layer_norm_epsilon);
            let mut g = Gemerkt::default();
            self.koepfe(&n, &s.selbst.k, &mut g.k);
            self.koepfe(&n, &s.selbst.v, &mut g.v);
            dazu(&mut x, &self.achten(&s.selbst, &n, &g, Some(&zuschlag)));
            self.umformen(&s.um, &mut x);
        }
        Ok(norm(&x, &self.leser.norm, m.layer_norm_epsilon))
    }

    fn stift(&self, vorlage: &[u32]) -> Result<Stift<'_>, String> {
        let gelesen = self.lesen(vorlage)?;
        let mut gemerkt = Vec::new();
        for s in &self.schreiber.schichten {
            let a = s.vorlage.as_ref().ok_or("Schreiber ohne Vorlage")?;
            let mut g = Gemerkt::default();
            self.koepfe(&gelesen, &a.k, &mut g.k);
            self.koepfe(&gelesen, &a.v, &mut g.v);
            gemerkt.push(g);
        }
        Ok(Stift { t: self, vorlage: gemerkt, selbst: vec![Gemerkt::default(); self.schreiber.schichten.len()], da: 0 })
    }

    /// Schreibt immer mit dem wahrscheinlichsten Stück weiter, bis das Ende kommt oder `hoechstens` Stücke dastehen.
    /// Das `bool` sagt, ob das Modell selbst zu Ende kam. Eine Korrektur gleicht über weite Strecken der Vorlage, sie dient
    /// deshalb als Entwurf. `textanfang` ist die Stelle, an der dort hinter der Aufforderung der Text beginnt.
    pub fn schreiben(&self, vorlage: &[u32], textanfang: usize, hoechstens: usize) -> Result<(Vec<u32>, bool), String> {
        let entwurf = &vorlage[textanfang.min(vorlage.len())..];
        vorgriff::schreiben(&mut self.stift(vorlage)?, &[ANFANG], entwurf, ENDE, self.m.vocab_size, hoechstens, WEITE)
    }
}

impl vorgriff::Stift for Stift<'_> {
    fn weiter(&mut self, vor: &[u32], zweige: &[&[u32]]) -> Result<Vec<f32>, String> {
        let (t, m) = (self.t, &self.t.m);
        let ids = [vor, &zweige.concat()].concat();
        let ort = orte(self.da, vor.len(), zweige);
        let mut x = t.schreiber.worte(&ids, m.d_model)?;
        let da = self.da;
        let zuschlag = |kopf: usize, i: usize, j: usize| {
            if !sichtbar(&ort, da, i, j) {
                return f32::NEG_INFINITY;
            }
            let dort = if j < da { j } else { ort[j - da].1 };
            let k = klasse(dort as isize - ort[i].1 as isize, false, m.relative_attention_num_buckets, m.relative_attention_max_distance);
            t.schreiber.abstand[k * m.num_heads + kopf]
        };
        for ((s, g), v) in t.schreiber.schichten.iter().zip(&mut self.selbst).zip(&self.vorlage) {
            let n = norm(&x, &s.selbst.norm, m.layer_norm_epsilon);
            t.koepfe(&n, &s.selbst.k, &mut g.k);
            t.koepfe(&n, &s.selbst.v, &mut g.v);
            dazu(&mut x, &t.achten(&s.selbst, &n, g, Some(&zuschlag)));
            let a = s.vorlage.as_ref().ok_or("Schreiber ohne Vorlage")?;
            let n = norm(&x, &a.norm, m.layer_norm_epsilon);
            dazu(&mut x, &t.achten(a, &n, v, None));
            t.umformen(&s.um, &mut x);
        }
        self.da += vor.len();
        let x = norm(&x[(vor.len() - 1) * m.d_model..], &t.schreiber.norm, m.layer_norm_epsilon);
        Ok(t.ausgabe.mal_breit(&x))
    }

    fn behalten(&mut self, zweig: Range<usize>) {
        let kv = self.t.m.d_kv;
        // Vor den Zweigen, die ab 1 zählen, stehen schon alle Stücke aus `vor`.
        let (ab, n) = (self.da + zweig.start.max(1) - 1, zweig.len());
        for k in self.selbst.iter_mut().flat_map(|g| g.k.iter_mut().chain(&mut g.v)) {
            k.copy_within(ab * kv..(ab + n) * kv, self.da * kv);
            k.truncate((self.da + n) * kv);
        }
        self.da += n;
    }
}

#[cfg(test)]
#[path = "t5_tests.rs"]
mod tests;
