//! Matrix mal Vektor und Matrix mal Matrix. Auf dem Mac rechnet Accelerate, das zum System gehört, sonst schlichtes Rust.
use half::f16;
#[cfg(not(target_os = "macos"))]
use half::slice::HalfFloatSliceExt;

#[cfg(target_os = "macos")]
#[link(name = "Accelerate", kind = "framework")]
unsafe extern "C" {
    fn cblas_sgemv(o: i32, t: i32, m: i32, n: i32, a: f32, x: *const f32, l: i32, v: *const f32, iv: i32, b: f32, y: *mut f32, iy: i32);
    #[allow(clippy::too_many_arguments)]
    fn cblas_sgemm(o: i32, ta: i32, tb: i32, m: i32, n: i32, k: i32, al: f32, a: *const f32, la: i32, b: *const f32, lb: i32, be: f32, c: *mut f32, lc: i32);
    fn vvexpf(aus: *mut f32, ein: *const f32, n: *const i32);
    fn vImageConvert_Planar16FtoPlanarF(von: *const Bild, nach: *const Bild, art: u32) -> isize;
}

/// `vImage_Buffer`
#[cfg(target_os = "macos")]
#[repr(C)]
struct Bild {
    daten: *mut std::ffi::c_void,
    hoehe: usize,
    breite: usize,
    zeile: usize,
}

/// `ziel += matrix * vektor`, Matrix zeilenweise.
pub fn mal_vektor(matrix: &[f32], vektor: &[f32], ziel: &mut [f32]) {
    assert_eq!(matrix.len(), vektor.len() * ziel.len());
    #[cfg(target_os = "macos")]
    // SAFETY: Längen oben geprüft.
    unsafe {
        let (m, n) = (ziel.len() as i32, vektor.len() as i32);
        cblas_sgemv(101, 111, m, n, 1.0, matrix.as_ptr(), n, vektor.as_ptr(), 1, 1.0, ziel.as_mut_ptr(), 1);
    }
    #[cfg(not(target_os = "macos"))]
    for (z, zeile) in ziel.iter_mut().zip(matrix.chunks_exact(vektor.len())) {
        *z += zeile.iter().zip(vektor).map(|(a, b)| a * b).sum::<f32>();
    }
}

/// `ziel = links * rechts^T`: `links` hat `zeilen` Zeilen, `rechts` eine Zeile je Ausgabewert.
pub fn mal_transponiert(links: &[f32], rechts: &[f32], innen: usize, ziel: &mut [f32]) {
    let (m, n) = (links.len() / innen, rechts.len() / innen);
    assert_eq!((links.len(), rechts.len(), ziel.len()), (m * innen, n * innen, m * n));
    #[cfg(target_os = "macos")]
    // SAFETY: Längen oben geprüft.
    unsafe {
        let k = innen as i32;
        cblas_sgemm(101, 111, 112, m as i32, n as i32, k, 1.0, links.as_ptr(), k, rechts.as_ptr(), k, 0.0, ziel.as_mut_ptr(), n as i32);
    }
    #[cfg(not(target_os = "macos"))]
    for (z, l) in ziel.chunks_exact_mut(n).zip(links.chunks_exact(innen)) {
        for (z, r) in z.iter_mut().zip(rechts.chunks_exact(innen)) {
            *z = l.iter().zip(r).map(|(a, b)| a * b).sum();
        }
    }
}

/// `ziel = links * rechts`: `links` hat `innen` Spalten, `rechts` `innen` Zeilen.
pub fn mal(links: &[f32], rechts: &[f32], innen: usize, ziel: &mut [f32]) {
    let (m, n) = (links.len() / innen, rechts.len() / innen);
    assert_eq!((links.len(), rechts.len(), ziel.len()), (m * innen, n * innen, m * n));
    #[cfg(target_os = "macos")]
    // SAFETY: Längen oben geprüft.
    unsafe {
        let (k, n) = (innen as i32, n as i32);
        cblas_sgemm(101, 111, 111, m as i32, n, k, 1.0, links.as_ptr(), k, rechts.as_ptr(), n, 0.0, ziel.as_mut_ptr(), n);
    }
    #[cfg(not(target_os = "macos"))]
    for (z, l) in ziel.chunks_exact_mut(n).zip(links.chunks_exact(innen)) {
        z.fill(0.0);
        for (a, r) in l.iter().zip(rechts.chunks_exact(n)) {
            z.iter_mut().zip(r).for_each(|(z, b)| *z += a * b);
        }
    }
}

/// Halbe Breite zu voller.
fn auspacken(halb: &[f16], voll: &mut [f32]) {
    assert_eq!(halb.len(), voll.len());
    #[cfg(target_os = "macos")]
    // SAFETY: Beide Puffer sind eine Zeile mit derselben Zahl von Werten; der erste wird nur gelesen.
    unsafe {
        /// `kvImageDoNotTile`: auf diesem Faden, ohne Aufteilen.
        const HIER: u32 = 16;
        let n = halb.len();
        let von = Bild { daten: halb.as_ptr().cast_mut().cast(), hoehe: 1, breite: n, zeile: n * 2 };
        let nach = Bild { daten: voll.as_mut_ptr().cast(), hoehe: 1, breite: n, zeile: n * 4 };
        let fehler = vImageConvert_Planar16FtoPlanarF(&von, &nach, HIER);
        assert_eq!(fehler, 0, "vImage");
    }
    #[cfg(not(target_os = "macos"))]
    halb.convert_to_f32_slice(voll);
}

/// Wie `mal`, mit halb so breit abgelegtem `rechts`. Kachel für Kachel wird es erst kurz vor dem Rechnen ausgepackt, dort liegt es dann
/// schon im schnellen Zwischenspeicher. Das spart die Hälfte des Speichers und des Lesens daraus.
pub fn mal_halb(links: &[f32], rechts: &[f16], innen: usize, ziel: &mut [f32]) {
    let (m, n) = (links.len() / innen, rechts.len() / innen);
    // Zeilen je Kachel: höchstens 3 MB, bei 3072 Spalten sind das 256.
    let hoehe = (786_432 / n).clamp(1, 256);
    assert_eq!((links.len(), rechts.len(), ziel.len()), (m * innen, n * innen, m * n));
    ziel.fill(0.0);
    let mut kachel = vec![0.0; hoehe.min(innen) * n];
    for (t, halb) in rechts.chunks(hoehe * n).enumerate() {
        let (ab, zeilen) = (t * hoehe, halb.len() / n);
        let voll = &mut kachel[..halb.len()];
        auspacken(halb, voll);
        #[cfg(target_os = "macos")]
        // SAFETY: Längen oben geprüft; ab `ab` liest jede der `m` Zeilen `zeilen` Werte, also nie über ihr Ende hinaus.
        unsafe {
            let von = links.as_ptr().add(ab);
            cblas_sgemm(101, 111, 111, m as i32, n as i32, zeilen as i32, 1.0, von, innen as i32, voll.as_ptr(), n as i32, 1.0, ziel.as_mut_ptr(), n as i32);
        }
        #[cfg(not(target_os = "macos"))]
        for (z, l) in ziel.chunks_exact_mut(n).zip(links.chunks_exact(innen)) {
            for (a, r) in l[ab..ab + zeilen].iter().zip(voll.chunks_exact(n)) {
                z.iter_mut().zip(r).for_each(|(z, b)| *z += a * b);
            }
        }
    }
}

/// `e` hoch jeden Wert.
pub fn hoch(werte: &mut [f32]) {
    #[cfg(target_os = "macos")]
    // SAFETY: Ein- und Ausgabe sind derselbe Puffer, das erlaubt vForce ausdrücklich.
    unsafe {
        vvexpf(werte.as_mut_ptr(), werte.as_ptr(), &(werte.len() as i32));
    }
    #[cfg(not(target_os = "macos"))]
    werte.iter_mut().for_each(|w| *w = w.exp());
}

/// Macht aus Punkten Anteile, die zusammen 1 ergeben.
pub fn anteile(z: &mut [f32]) {
    let max = z.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    z.iter_mut().for_each(|w| *w -= max);
    hoch(z);
    let s = 1.0 / z.iter().sum::<f32>();
    z.iter_mut().for_each(|w| *w *= s);
}

/// Stelle des größten Werts; bei Gleichstand gewinnt die erste.
pub fn groesster(werte: &[f32]) -> usize {
    let mut max = f32::NEG_INFINITY;
    for block in werte.chunks(16) {
        max = block.iter().fold(max, |a, &b| if b > a { b } else { a });
    }
    werte.iter().position(|&w| w == max).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use half::vec::HalfFloatVecExt;

    #[test]
    fn rechnet_richtig() {
        let m = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let mut z = [1.0, 0.0];
        mal_vektor(&m, &[1.0, 0.0, -1.0], &mut z);
        assert_eq!(z, [-1.0, -2.0]);
        let mut z = [0.0; 4];
        mal_transponiert(&m, &[1.0, 1.0, 1.0, 0.0, 1.0, 0.0], 3, &mut z);
        assert_eq!(z, [6.0, 2.0, 15.0, 5.0]);
        let mut z = [9.0; 4];
        mal(&m, &[1.0, 0.0, 0.0, 1.0, 1.0, 1.0], 3, &mut z);
        assert_eq!(z, [4.0, 5.0, 10.0, 11.0]);
        let (l, r): (Vec<f32>, Vec<f32>) = ((0..2 * 300).map(|i| (i % 7) as f32).collect(), (0..300 * 3).map(|i| (i % 5) as f32).collect());
        // Mehr Zeilen als eine Kachel.
        let (mut a, mut b) = ([0.0; 6], [1.0; 6]);
        mal(&l, &r, 300, &mut a);
        mal_halb(&l, &Vec::from_f32_slice(&r), 300, &mut b);
        assert_eq!(a, b);
        assert_eq!(groesster(&[0.0, 3.0, 3.0, -1.0]), 1);
        assert_eq!(groesster(&[]), 0);
    }
}
