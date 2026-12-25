//! Erkennt Sprechpausen. Das genaue Modell hört in einer Pause schon einmal alles bis dahin; endet das Diktat dort, ist es fertig.

/// 20 ms.
const BLOCK: usize = 320;
/// Ab 300 ms Stille ist es eine Sprechpause: Dann darf sich der Text weiter vorn ändern.
pub const PAUSE: usize = 4800;
/// Schon nach 160 ms hört das genaue Modell auf Verdacht vor. Wer nach dem letzten Wort die Taste loslässt, wartet dann nur noch auf den
/// Rest dieses einen Durchgangs. Kürzer wären es oft bloß die Verschlüsse vor „p“, „t“ und „k“.
pub const VERDACHT: usize = 2560;
/// Leiser als gut ein Zwölftel (−22 dB) der lauten Stellen gilt als Pause.
const LEISE: f32 = 0.08;
/// Unter diesem Pegel ist noch gar nicht gesprochen worden.
const STIMME: f32 = 0.004;
/// Was nach dem Vorhören lauter ist als das Rauschen in der Pause, könnte ein leises Wort sein. Dann wird neu gehört.
const SPIEL: f32 = 1.6;
const RAUSCHEN: f32 = 0.0007;

fn pegel(samples: &[f32]) -> Vec<f32> {
    samples.chunks(BLOCK).map(|b| (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt()).collect()
}

/// Endet die Aufnahme mit mindestens `dauer` Stille? Dann deren höchster Pegel.
pub fn pause(samples: &[f32], dauer: usize) -> Option<f32> {
    let vorn = samples.len().checked_sub(dauer)?;
    let mut davor = pegel(&samples[..vorn]);
    if davor.is_empty() {
        return None;
    }
    davor.sort_by(f32::total_cmp);
    let laut = davor[(davor.len() - 1) * 95 / 100];
    let jetzt = pegel(&samples[vorn..]).into_iter().fold(0.0, f32::max);
    (laut > STIMME && jetzt < laut * LEISE).then_some(jetzt.max(RAUSCHEN))
}

/// Wurde schon gesprochen? Es genügen 100 ms am Stück; ein Klicken der Taste ist kürzer.
pub fn gesprochen(samples: &[f32]) -> bool {
    pegel(samples).windows(5).any(|f| f.iter().all(|p| *p > STIMME))
}

/// Der Ton bis zu einer eben begonnenen Pause, mit ihrem Rauschen verlängert, als hätte sie schon 300 ms gedauert. Bricht der Ton früher ab,
/// hört das genaue Modell etwas schlechter: 3,03 und 3,04 statt 3,01 und 2,98 % (Entwicklungs- und Prüfsatz).
pub fn verlaengert(samples: &[f32]) -> Vec<f32> {
    let mut s = samples.to_vec();
    // Rückwärts, damit es am Übergang nicht knackt.
    s.extend(samples.iter().rev().take(PAUSE - VERDACHT));
    s
}

/// Wie viele Werte am Ende still sind, zum Messen der Zeit seit dem letzten Wort.
pub fn still_am_ende(samples: &[f32]) -> usize {
    let mut alle = pegel(samples);
    let hinten: Vec<f32> = alle.iter().rev().copied().collect();
    alle.sort_by(f32::total_cmp);
    let laut = alle.get(alle.len().saturating_sub(1) * 95 / 100).copied().unwrap_or(0.0);
    hinten.iter().take_while(|p| **p < laut * LEISE).count() * BLOCK
}

/// Blieb es seit der Pause so still wie in ihr?
pub fn weiter_still(danach: &[f32], pause: f32) -> bool {
    pegel(danach).iter().all(|p| *p <= pause * SPIEL)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ton(dauer: f64, laut: f32) -> Vec<f32> {
        (0..(dauer * 16_000.0) as usize).map(|i| laut * (i as f32 * 0.17).sin()).collect()
    }

    #[test]
    fn pause_nur_nach_gesprochenem() {
        let mut s = ton(1.0, 0.1);
        assert_eq!(pause(&s, PAUSE), None);
        s.extend(ton(0.2, 0.002));
        assert_eq!(pause(&s, PAUSE), None);
        assert!(pause(&s, VERDACHT).is_some());
        assert_eq!(still_am_ende(&s), 3200);
        s.extend(ton(0.2, 0.002));
        let p = pause(&s, PAUSE).unwrap();
        assert!(weiter_still(&ton(1.0, 0.002), p) && weiter_still(&[], p));
        // Ein leise gemurmeltes Wort ist keine Stille.
        assert!(!weiter_still(&ton(0.05, 0.006), p));
        assert_eq!(pause(&ton(3.0, 0.001), PAUSE), None);
        assert!(gesprochen(&s) && !gesprochen(&ton(3.0, 0.001)) && !gesprochen(&ton(0.05, 0.1)));
    }
}
