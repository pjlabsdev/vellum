//! Bringt den Ton des Mikrofons auf 16 kHz: gefenstertes Sinc, fortlaufend über Stückgrenzen hinweg.
const ZIEL: u32 = 16_000;
/// Nulldurchgänge je Seite. Mit Kaiser-Fenster (Beta 9) liegt die Sperrdämpfung bei rund 90 dB.
const SEITE: f64 = 24.0;

pub struct Umtaster {
    /// Schritt von einem Ausgabewert zum nächsten als Bruch: `hinauf` Ausgabewerte je `hinab` Eingabewerte.
    hinauf: usize,
    hinab: usize,
    kerne: Vec<Vec<f32>>,
    halb: usize,
    puffer: Vec<f32>,
    /// Ort des nächsten Ausgabewerts: Eingabewert im Puffer und Bruchteil in `1 / hinauf`.
    ort: usize,
    phase: usize,
}

fn ggt(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { ggt(b, a % b) }
}

fn bessel(x: f64) -> f64 {
    let (mut summe, mut glied) = (1.0, 1.0);
    for k in 1..60 {
        glied *= (x / (2.0 * k as f64)).powi(2);
        summe += glied;
    }
    summe
}

impl Umtaster {
    pub fn neu(rate: u32) -> Self {
        let g = ggt(rate, ZIEL);
        let (hinauf, hinab) = ((ZIEL / g) as usize, (rate / g) as usize);
        // Etwas unter der Grenze, damit der Übergang vor 8 kHz liegt.
        let grenze = (ZIEL as f64 / rate as f64).min(1.0) * 0.94;
        let halb = (SEITE / grenze).ceil() as usize;
        let kerne = (0..hinauf)
            .map(|p| {
                let bruch = p as f64 / hinauf as f64;
                let mut k: Vec<f64> = (0..2 * halb)
                    .map(|i| {
                        let x = i as f64 - (halb as f64 - 1.0) - bruch;
                        let t = x * grenze * std::f64::consts::PI;
                        let sinc = if t.abs() < 1e-9 { 1.0 } else { t.sin() / t };
                        let r = (x / halb as f64).clamp(-1.0, 1.0);
                        sinc * bessel(9.0 * (1.0 - r * r).sqrt())
                    })
                    .collect();
                let summe: f64 = k.iter().sum();
                k.iter_mut().for_each(|w| *w /= summe);
                k.into_iter().map(|w| w as f32).collect()
            })
            .collect();
        // Der erste Ausgabewert sitzt genau auf dem ersten Eingabewert, davor ist Stille.
        Self { hinauf, hinab, kerne, halb, puffer: vec![0.0; halb - 1], ort: 0, phase: 0 }
    }

    pub fn weiter(&mut self, ein: &[f32], aus: &mut Vec<f32>) {
        if self.hinauf == self.hinab {
            aus.extend_from_slice(ein);
            return;
        }
        self.puffer.extend_from_slice(ein);
        while self.ort + 2 * self.halb <= self.puffer.len() {
            let stueck = &self.puffer[self.ort..self.ort + 2 * self.halb];
            aus.push(stueck.iter().zip(&self.kerne[self.phase]).map(|(x, k)| x * k).sum());
            self.phase += self.hinab;
            self.ort += self.phase / self.hinauf;
            self.phase %= self.hinauf;
        }
        let weg = self.ort.min(self.puffer.len());
        self.puffer.drain(..weg);
        self.ort -= weg;
    }

    /// Gibt den Rest aus, der noch auf Nachbarwerte gewartet hat.
    pub fn ende(&mut self, aus: &mut Vec<f32>) {
        if self.hinauf != self.hinab {
            self.weiter(&vec![0.0; self.halb], aus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ton(rate: u32, hz: f64) -> Vec<f32> {
        (0..rate).map(|i| (i as f64 * hz * std::f64::consts::TAU / rate as f64).sin() as f32).collect()
    }

    #[test]
    fn erhaelt_sprache_und_sperrt_hohes() {
        for rate in [24_000, 44_100, 48_000, 96_000, 8_000] {
            let mut aus = Vec::new();
            let mut u = Umtaster::neu(rate);
            u.weiter(&ton(rate, 1000.0), &mut aus);
            u.ende(&mut aus);
            assert!(aus.len().abs_diff(16_000) < 2, "{rate}: {}", aus.len());
            let soll = ton(16_000, 1000.0);
            let groesste = (400..15_600).map(|i| (aus[i] - soll[i]).abs()).fold(0.0, f32::max);
            assert!(groesste < 1e-3, "{rate}: {groesste}");
        }
        let mut aus = Vec::new();
        Umtaster::neu(48_000).weiter(&ton(48_000, 9000.0), &mut aus);
        assert!(aus[400..15_000].iter().all(|x| x.abs() < 1e-3));
    }

    #[test]
    fn stueckweise_gleich_wie_am_stueck() {
        let x = ton(44_100, 440.0);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        Umtaster::neu(44_100).weiter(&x, &mut a);
        let mut u = Umtaster::neu(44_100);
        x.chunks(777).for_each(|s| u.weiter(s, &mut b));
        assert_eq!(a, b);
    }
}
