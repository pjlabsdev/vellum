//! Log-Mel-Spektrum wie in NeMo: Vorbetonung 0,97, Hann-Fenster 400, FFT 512, Schritt 160, 128 Bänder nach Slaney,
//! danach je Band auf Mittelwert 0 und Streuung 1 gebracht. Gerechnet in f32 statt in f16 wie das mitgelieferte
//! Core-ML-Vorprogramm, dessen Filter zudem auf 8 Bit gerundet sind.
use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex32};
use std::sync::Arc;

pub const RATE: usize = 16_000;
pub const SCHRITT: usize = 160;
pub const BAENDER: usize = 128;
const FFT: usize = 512;
const FENSTER: usize = 400;
const WACHE: f32 = 1.0 / 16_777_216.0;

pub struct Mel {
    fft: Arc<dyn RealToComplex<f32>>,
    fenster: Vec<f32>,
    /// Je Band: erste FFT-Zeile und Gewichte. Die Dreiecke sind schmal, der Rest der Matrix ist 0.
    filter: Vec<(usize, Vec<f32>)>,
    ein: Vec<f32>,
    aus: Vec<Complex32>,
    hilfe: Vec<Complex32>,
    leistung: Vec<f32>,
}

fn hz_zu_mel(hz: f64) -> f64 {
    if hz < 1000.0 { hz * 3.0 / 200.0 } else { 15.0 + (hz / 1000.0).ln() * 27.0 / 6.4f64.ln() }
}

fn mel_zu_hz(mel: f64) -> f64 {
    if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * ((mel - 15.0) * 6.4f64.ln() / 27.0).exp() }
}

impl Default for Mel {
    fn default() -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(FFT);
        let mut fenster = vec![0.0; FFT];
        let rand = (FFT - FENSTER) / 2;
        for i in 0..FENSTER {
            let w = 2.0 * std::f64::consts::PI * i as f64 / (FENSTER - 1) as f64;
            fenster[rand + i] = (0.5 - 0.5 * w.cos()) as f32;
        }
        let oben = hz_zu_mel(RATE as f64 / 2.0);
        let ecken: Vec<f64> = (0..BAENDER + 2).map(|i| mel_zu_hz(oben * i as f64 / (BAENDER + 1) as f64)).collect();
        let filter = ecken
            .windows(3)
            .map(|e| {
                let flaeche = 2.0 / (e[2] - e[0]);
                let werte: Vec<f32> = (0..=FFT / 2)
                    .map(|k| {
                        let hz = k as f64 * RATE as f64 / FFT as f64;
                        let w = ((hz - e[0]) / (e[1] - e[0])).min((e[2] - hz) / (e[2] - e[1]));
                        (w.max(0.0) * flaeche) as f32
                    })
                    .collect();
                let ab = werte.iter().position(|w| *w > 0.0).unwrap_or(0);
                let bis = werte.iter().rposition(|w| *w > 0.0).map_or(ab, |p| p + 1);
                (ab, werte[ab..bis].to_vec())
            })
            .collect();
        let (ein, aus, hilfe) = (fft.make_input_vec(), fft.make_output_vec(), fft.make_scratch_vec());
        Self { fft, fenster, filter, ein, aus, hilfe, leistung: vec![0.0; FFT / 2 + 1] }
    }
}

/// Zahl der gültigen Rahmen für so viele Abtastwerte.
pub fn rahmen(samples: usize) -> usize {
    samples / SCHRITT + 1
}

impl Mel {
    /// Filtermatrix, Band für Band. Dient dem Abgleich mit der Datei, die dem Cohere-Modell beiliegt.
    pub fn matrix(&self) -> Vec<f32> {
        let breite = FFT / 2 + 1;
        let mut m = vec![0.0; BAENDER * breite];
        for (b, (ab, werte)) in self.filter.iter().enumerate() {
            m[b * breite + ab..][..werte.len()].copy_from_slice(werte);
        }
        m
    }

    /// Spektrum aller gültigen Rahmen, Rahmen für Rahmen hintereinander (`rahmen * 128`), normalisiert.
    pub fn rechnen(&mut self, samples: &[f32], anzahl: usize) -> Vec<f32> {
        let mut mel = vec![0.0f32; anzahl * BAENDER];
        // Außerhalb der Aufnahme ist Stille; vorn wird gespiegelt, wie es das Training vorsieht.
        let betont = |i: isize| -> f32 {
            let i = i.unsigned_abs();
            let x = samples.get(i).copied().unwrap_or(0.0);
            if i == 0 { x } else { x - 0.97 * samples.get(i - 1).copied().unwrap_or(0.0) }
        };
        let rand = (FFT - FENSTER) / 2;
        for (r, zeile) in mel.chunks_exact_mut(BAENDER).enumerate() {
            let start = (r * SCHRITT) as isize - (FFT / 2) as isize;
            self.ein.fill(0.0);
            let innen = rand..rand + FENSTER;
            let ab = start + rand as isize;
            if ab >= 1 && ab as usize + FENSTER <= samples.len() {
                let q = &samples[ab as usize - 1..ab as usize + FENSTER];
                for ((e, w), p) in self.ein[innen.clone()].iter_mut().zip(&self.fenster[innen]).zip(q.windows(2)) {
                    *e = (p[1] - 0.97 * p[0]) * w;
                }
            } else {
                for i in innen {
                    self.ein[i] = betont(start + i as isize) * self.fenster[i];
                }
            }
            self.fft.process_with_scratch(&mut self.ein, &mut self.aus, &mut self.hilfe).expect("feste Längen");
            for (l, c) in self.leistung.iter_mut().zip(&self.aus) {
                *l = c.norm_sqr();
            }
            for (ziel, (ab, werte)) in zeile.iter_mut().zip(&self.filter) {
                let summe: f32 = self.leistung[*ab..].iter().zip(werte).map(|(l, w)| l * w).sum();
                *ziel = (summe + WACHE).ln();
            }
        }
        for b in 0..BAENDER {
            let n = anzahl as f64;
            let mittel = mel.iter().skip(b).step_by(BAENDER).map(|&x| x as f64).sum::<f64>() / n;
            let quadrat = mel.iter().skip(b).step_by(BAENDER).map(|&x| (x as f64 - mittel).powi(2)).sum::<f64>();
            let streuung = (quadrat / (n - 1.0).max(1.0)).sqrt() + 1e-5;
            for x in mel.iter_mut().skip(b).step_by(BAENDER) {
                *x = ((*x as f64 - mittel) / streuung) as f32;
            }
        }
        mel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalisiert_und_richtig_lang() {
        let ton: Vec<f32> = (0..RATE).map(|i| (i as f32 * 0.17).sin() * 0.3 + (i as f32 * 0.013).cos() * 0.1).collect();
        let n = rahmen(ton.len());
        assert_eq!(n, 101);
        let mel = Mel::default().rechnen(&ton, n);
        assert_eq!(mel.len(), n * BAENDER);
        for b in 0..BAENDER {
            let m: f32 = mel.iter().skip(b).step_by(BAENDER).sum::<f32>() / n as f32;
            assert!(m.abs() < 1e-3, "Band {b}: {m}");
        }
    }

    #[test]
    fn stille_und_kuerzeste_aufnahme_bleiben_endlich() {
        for n in [0usize, 1, 159, 400, 8000] {
            let mel = Mel::default().rechnen(&vec![0.0; n], rahmen(n));
            assert!(mel.iter().all(|x| x.is_finite()));
        }
    }
}
