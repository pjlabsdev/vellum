//! Große Gewichtstafeln, halb so breit abgelegt wie gerechnet. Auf Macs mit Matrixrechenwerk (SME2, ab M4) rechnet ein eigener Kern
//! direkt mit den schmalen Zahlen. Accelerate müsste sie erst auspacken und noch einmal umlegen: 64 Tafeln mit 1024 mal 1024 Werten
//! mal 24 Zeilen brauchen so 2,9 statt 9,9 ms, beides auf einem Faden (M5).
use half::f16;
use half::vec::HalfFloatVecExt;

/// Spalten je Kachel und Zeilen je Aufruf des Kerns. Beides folgt aus Vektoren von 64 Bytes.
const SPALTEN: usize = 64;
const ZEILEN: usize = 16;

pub struct Tafel {
    /// Gekachelt: je 64 Spalten hintereinander, darin je zwei Zeilen verschränkt, wie der Kern sie liest. Sonst Zeile für Zeile.
    werte: Vec<f16>,
    innen: usize,
    breite: usize,
    gekachelt: bool,
}

/// Kann der Kern eine Tafel dieser Größe rechnen?
fn passt(innen: usize, breite: usize) -> bool {
    innen.is_multiple_of(2) && breite.is_multiple_of(SPALTEN) && kern::da()
}

impl Tafel {
    /// `w` hat eine Zeile mit `innen` Werten je Ausgabewert, so stehen die Gewichte im Modellpaket.
    pub fn neu(w: &[f16], innen: usize) -> Self {
        Self::in_form(w, innen, passt(innen, w.len() / innen))
    }

    /// `w` hat eine Zeile je Eingabewert, so stehen sie in den ONNX-Dateien.
    pub fn aus_zeilen(w: Vec<f16>, innen: usize) -> Self {
        let breite = w.len() / innen;
        if !passt(innen, breite) {
            return Self { werte: w, innen, breite, gekachelt: false };
        }
        let mut werte = vec![f16::ZERO; w.len()];
        for (k, kachel) in werte.chunks_exact_mut(SPALTEN * innen).enumerate() {
            for (aus, zwei) in kachel.chunks_exact_mut(2 * SPALTEN).zip(w.chunks_exact(2 * breite)) {
                let (a, b) = (&zwei[k * SPALTEN..][..SPALTEN], &zwei[breite + k * SPALTEN..][..SPALTEN]);
                aus.as_chunks_mut::<2>().0.iter_mut().zip(a.iter().zip(b)).for_each(|(z, (a, b))| *z = [*a, *b]);
            }
        }
        Self { werte, innen, breite, gekachelt: true }
    }

    fn in_form(w: &[f16], innen: usize, gekachelt: bool) -> Self {
        let breite = w.len() / innen;
        let mut t = Self { werte: vec![f16::ZERO; w.len()], innen, breite, gekachelt };
        // In Stücken, damit der Zwischenspeicher mitkommt.
        for ab in (0..innen).step_by(32) {
            for (s, z) in w.chunks_exact(innen).enumerate() {
                for (i, w) in z.iter().enumerate().skip(ab).take(32) {
                    let ort = t.ort(i, s);
                    t.werte[ort] = *w;
                }
            }
        }
        t
    }

    fn ort(&self, zeile: usize, spalte: usize) -> usize {
        if self.gekachelt {
            spalte / SPALTEN * SPALTEN * self.innen + zeile / 2 * 2 * SPALTEN + spalte % SPALTEN * 2 + zeile % 2
        } else {
            zeile * self.breite + spalte
        }
    }

    /// Die Gewichte eines Ausgabewerts.
    pub fn spalte(&self, s: usize) -> impl Iterator<Item = f32> + '_ {
        (0..self.innen).map(move |i| self.werte[self.ort(i, s)].to_f32())
    }

    pub fn breite(&self) -> usize {
        self.breite
    }

    /// `x` mal Tafel; `x` hat `innen` Werte je Zeile und wird zum Rechnen halb so breit.
    pub fn mal(&self, x: &[f32]) -> Vec<f32> {
        self.rechnen(x, |x, y| self.kacheln(&Vec::<f16>::from_f32_slice(x), y, kern::rechnen))
    }

    /// Wie `mal`, ohne `x` zu runden. Das Korrekturmodell braucht das: Mit gerundetem `x` war eine von 491 Antworten anders.
    pub fn mal_breit(&self, x: &[f32]) -> Vec<f32> {
        self.rechnen(x, |x, y| self.kacheln(x, y, kern::rechnen_breit))
    }

    fn rechnen(&self, x: &[f32], kacheln: impl Fn(&[f32], &mut [f32])) -> Vec<f32> {
        assert!(x.len().is_multiple_of(self.innen));
        let mut y = vec![0.0; x.len() / self.innen * self.breite];
        if self.gekachelt {
            kacheln(x, &mut y);
        } else {
            crate::algebra::mal_halb(x, &self.werte, self.innen, &mut y);
        }
        y
    }

    fn kacheln<T: Copy + Default>(&self, x: &[T], y: &mut [f32], rechnen: fn(&[T], &[f16], usize, &mut [f32], usize)) {
        let (n, zeilen) = (self.innen, x.len() / self.innen);
        // Je 16 Zeilen: erst von allen die ersten beiden Werte, dann von allen die nächsten.
        let mut paare = vec![T::default(); zeilen.div_ceil(ZEILEN) * ZEILEN * n];
        for (block, z) in paare.chunks_exact_mut(ZEILEN * n).zip(x.chunks(ZEILEN * n)) {
            for (i, z) in z.chunks_exact(n).enumerate() {
                for (p, w) in block.chunks_exact_mut(2 * ZEILEN).zip(z.chunks_exact(2)) {
                    p[2 * i..2 * i + 2].copy_from_slice(w);
                }
            }
        }
        for (k, w) in self.werte.chunks_exact(SPALTEN * n).enumerate() {
            for (b, p) in paare.chunks_exact(ZEILEN * n).enumerate() {
                rechnen(p, w, (zeilen - b * ZEILEN).min(ZEILEN), &mut y[b * ZEILEN * self.breite + k * SPALTEN..], self.breite);
            }
        }
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod kern {
    use super::{SPALTEN, ZEILEN};
    use half::f16;
    use std::arch::asm;
    use std::sync::LazyLock;

    /// Gibt es SME2 mit Vektoren von 64 Bytes?
    pub fn da() -> bool {
        static DA: LazyLock<bool> = LazyLock::new(|| {
            unsafe extern "C" {
                fn sysctlbyname(name: *const std::ffi::c_char, aus: *mut i32, laenge: *mut usize, neu: *const u8, n: usize) -> i32;
            }
            let wert = |name: &std::ffi::CStr| {
                let (mut w, mut l) = (0i32, 4usize);
                // SAFETY: Name endet mit 0, `w` fasst die 4 Bytes, die `l` ankündigt.
                let fehler = unsafe { sysctlbyname(name.as_ptr(), &mut w, &mut l, std::ptr::null(), 0) };
                if fehler == 0 { w } else { 0 }
            };
            wert(c"hw.optional.arm.FEAT_SME2") == 1 && wert(c"hw.optional.arm.SME_F16F32") == 1 && wert(c"hw.optional.arm.sme_max_svl_b") == 64
        });
        *DA
    }

    /// Ein Kern: `$schritt` rechnet je zwei Zeilen der Gewichte, alles andere ist beiden gleich.
    macro_rules! kern {
        ($(#[$doku:meta])* $name:ident, $art:ty, $weiter:literal, [$($schritt:literal),+ $(,)?]) => {
            $(#[$doku])*
            pub fn $name(paare: &[$art], kachel: &[f16], zeilen: usize, y: &mut [f32], weit: usize) {
                let n = paare.len() / (2 * ZEILEN);
                assert!(da() && n > 0 && paare.len() == n * 2 * ZEILEN && kachel.len() == n * 2 * SPALTEN);
                assert!((1..=ZEILEN).contains(&zeilen) && y.len() >= (zeilen - 1) * weit + SPALTEN);
                // SAFETY: Alle Längen oben geprüft. `smstart` leert die Vektoren und Prädikate, deshalb gelten alle als überschrieben. Den
                // Speicher des Rechenwerks (ZA) benutzt außerhalb dieses Blocks niemand auf diesem Faden.
                unsafe {
                    asm!(
                        ".arch_extension sme2",
                        "smstart",
                        "ptrue p0.b",
                        "ptrue pn8.b",
                        "zero {{za}}",
                        // Vier Teiltafeln zu 16 mal 16; je Schritt kommen zu jeder die Produkte zweier Zeilen der Gewichte dazu.
                        "2:",
                        "ld1h {{z4.h-z7.h}}, pn8/z, [{w}]",
                        $($schritt,)+
                        $weiter,
                        "add {w}, {w}, #256",
                        "subs {n}, {n}, #1",
                        "b.ne 2b",
                        "mov w12, #0",
                        "3:",
                        "st1w {{za0h.s[w12, 0]}}, p0, [{y}]",
                        "add {t}, {y}, #64",
                        "st1w {{za1h.s[w12, 0]}}, p0, [{t}]",
                        "add {t}, {y}, #128",
                        "st1w {{za2h.s[w12, 0]}}, p0, [{t}]",
                        "add {t}, {y}, #192",
                        "st1w {{za3h.s[w12, 0]}}, p0, [{t}]",
                        "add {y}, {y}, {weit}",
                        "add w12, w12, #1",
                        "cmp w12, {zeilen:w}",
                        "b.lo 3b",
                        "smstop",
                        x = inout(reg) paare.as_ptr() => _,
                        w = inout(reg) kachel.as_ptr() => _,
                        n = inout(reg) n => _,
                        y = inout(reg) y.as_mut_ptr() => _,
                        weit = in(reg) weit * 4,
                        zeilen = in(reg) zeilen,
                        t = out(reg) _,
                        out("x12") _,
                        out("v0") _, out("v1") _, out("v2") _, out("v3") _, out("v4") _, out("v5") _, out("v6") _, out("v7") _,
                        out("v8") _, out("v9") _, out("v10") _, out("v11") _, out("v12") _, out("v13") _, out("v14") _, out("v15") _,
                        out("v16") _, out("v17") _, out("v18") _, out("v19") _, out("v20") _, out("v21") _, out("v22") _, out("v23") _,
                        out("v24") _, out("v25") _, out("v26") _, out("v27") _, out("v28") _, out("v29") _, out("v30") _, out("v31") _,
                        out("p0") _, out("p1") _, out("p2") _, out("p3") _, out("p4") _, out("p5") _, out("p6") _, out("p7") _,
                        out("p8") _, out("p9") _, out("p10") _, out("p11") _, out("p12") _, out("p13") _, out("p14") _, out("p15") _,
                        options(nostack)
                    );
                }
            }
        };
    }

    kern! {
        /// Bis zu 16 Zeilen aus `paare` mal eine Kachel, nach `y` mit `weit` Werten je Zeile.
        rechnen, f16, "add {x}, {x}, #64", [
            "ld1h {{z0.h}}, p0/z, [{x}]",
            "fmopa za0.s, p0/m, p0/m, z0.h, z4.h",
            "fmopa za1.s, p0/m, p0/m, z0.h, z5.h",
            "fmopa za2.s, p0/m, p0/m, z0.h, z6.h",
            "fmopa za3.s, p0/m, p0/m, z0.h, z7.h",
        ]
    }

    kern! {
        /// Dasselbe in voller Breite: Die Gewichte werden erst im Rechenwerk ausgepackt, je zwei verschränkte Zeilen zu zweimal 16 Werten.
        rechnen_breit, f32, "add {x}, {x}, #128", [
            "ld2w {{z0.s, z1.s}}, p0/z, [{x}]",
            "fcvt z16.s, p0/m, z4.h",
            "fcvt z17.s, p0/m, z5.h",
            "fcvt z18.s, p0/m, z6.h",
            "fcvt z19.s, p0/m, z7.h",
            "fcvtlt z20.s, p0/m, z4.h",
            "fcvtlt z21.s, p0/m, z5.h",
            "fcvtlt z22.s, p0/m, z6.h",
            "fcvtlt z23.s, p0/m, z7.h",
            "fmopa za0.s, p0/m, p0/m, z0.s, z16.s",
            "fmopa za1.s, p0/m, p0/m, z0.s, z17.s",
            "fmopa za2.s, p0/m, p0/m, z0.s, z18.s",
            "fmopa za3.s, p0/m, p0/m, z0.s, z19.s",
            "fmopa za0.s, p0/m, p0/m, z1.s, z20.s",
            "fmopa za1.s, p0/m, p0/m, z1.s, z21.s",
            "fmopa za2.s, p0/m, p0/m, z1.s, z22.s",
            "fmopa za3.s, p0/m, p0/m, z1.s, z23.s",
        ]
    }
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
mod kern {
    use super::{SPALTEN, ZEILEN};
    use half::{f16, slice::HalfFloatSliceExt};

    pub fn da() -> bool {
        false
    }

    /// Dasselbe in schlichtem Rust, für die Tests.
    pub fn rechnen_breit(paare: &[f32], kachel: &[f16], zeilen: usize, y: &mut [f32], weit: usize) {
        for z in 0..zeilen {
            for s in 0..SPALTEN {
                let schritte = paare.chunks_exact(2 * ZEILEN).zip(kachel.chunks_exact(2 * SPALTEN));
                y[z * weit + s] = schritte.map(|(p, w)| p[2 * z] * w[2 * s].to_f32() + p[2 * z + 1] * w[2 * s + 1].to_f32()).sum();
            }
        }
    }

    pub fn rechnen(paare: &[f16], kachel: &[f16], zeilen: usize, y: &mut [f32], weit: usize) {
        rechnen_breit(&paare.to_f32_vec(), kachel, zeilen, y, weit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use half::slice::HalfFloatSliceExt;

    #[test]
    fn beide_formen_rechnen_dasselbe() {
        // Kleine ganze Zahlen, damit nichts gerundet wird.
        let (innen, breite) = (40, 128);
        let w = Vec::<f16>::from_f32_slice(&(0..innen * breite).map(|i| (i * 7 % 23) as f32 - 11.0).collect::<Vec<_>>());
        for zeilen in [1, 16, 19] {
            let x: Vec<f32> = (0..zeilen * innen).map(|i| (i * 5 % 17) as f32 - 8.0).collect();
            let soll: Vec<f32> = x.chunks(innen).flat_map(|x| w.chunks(innen).map(|w| x.iter().zip(w).map(|(a, b)| a * b.to_f32()).sum::<f32>())).collect();
            for gekachelt in [false, cfg!(not(target_os = "macos")) || kern::da()] {
                let t = Tafel::in_form(&w, innen, gekachelt);
                assert_eq!(t.mal(&x), soll);
                assert_eq!(t.mal_breit(&x), soll);
                let gedreht = (0..innen).flat_map(|i| w.chunks(innen).map(move |z| z[i])).collect();
                assert!(gekachelt != kern::da() || Tafel::aus_zeilen(gedreht, innen).werte == t.werte);
                assert_eq!(t.spalte(70).collect::<Vec<_>>(), w[70 * innen..71 * innen].to_f32_vec());
            }
        }
    }
}
