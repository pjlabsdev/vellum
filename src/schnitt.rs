//! Lange Aufnahmen teilen, und zwar dort, wo es am leisesten ist.
use std::ops::Range;

const BLOCK: usize = 160;
/// Geglättet wird über 100 ms, damit ein einzelner Verschlusslaut nicht als Pause gilt.
const GLATT: usize = 10;

/// Teilt so, dass kein Stück länger als `hoechstens` ist. Gesucht wird die leiseste Stelle im letzten Drittel.
pub fn teilen(samples: &[f32], hoechstens: usize) -> Vec<Range<usize>> {
    let mut teile = Vec::new();
    let mut ab = 0;
    while samples.len() - ab > hoechstens {
        let bis = ab + leiseste(&samples[ab..ab + hoechstens], hoechstens * 2 / 3);
        teile.push(ab..bis);
        ab = bis;
    }
    teile.push(ab..samples.len());
    teile
}

fn leiseste(samples: &[f32], fruehestens: usize) -> usize {
    let energie: Vec<f32> = samples[fruehestens..].chunks_exact(BLOCK).map(|b| b.iter().map(|x| x * x).sum()).collect();
    let mut bester = (f32::INFINITY, energie.len() / 2);
    for (i, f) in energie.windows(GLATT).enumerate() {
        let s: f32 = f.iter().sum();
        // Bei Gleichstand die spätere Stelle: Das Stück wird länger, das Modell sieht mehr Zusammenhang.
        if s <= bester.0 {
            bester = (s, i + GLATT / 2);
        }
    }
    fruehestens + bester.1 * BLOCK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schneidet_in_der_pause_und_verliert_nichts() {
        let mut s = vec![0.5f32; 16_000 * 40];
        s[16_000 * 12..16_000 * 12 + 4800].fill(0.0);
        let teile = teilen(&s, 16_000 * 15);
        assert_eq!(teile[0].start, 0);
        assert!((16_000 * 12..16_000 * 12 + 4800).contains(&teile[0].end));
        assert!(teile.windows(2).all(|t| t[0].end == t[1].start));
        assert_eq!(teile.last().unwrap().end, s.len());
        assert!(teile.iter().all(|t| t.len() <= 16_000 * 15 && !t.is_empty()));
    }

    #[test]
    fn kurz_bleibt_ganz() {
        assert_eq!(teilen(&[0.0; 5], 10), vec![0..5]);
        assert_eq!(teilen(&[], 10), vec![0..0]);
    }
}
