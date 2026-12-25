//! Liest einzelne Gewichte direkt aus einem übersetzten Core-ML-Paket (`model.mil` und `weights/weight.bin`).
use half::{f16, slice::HalfFloatSliceExt};
use std::path::Path;

const KENNUNG: u32 = 0xDEAD_BEEF;

pub struct Gewichte {
    text: String,
    daten: Vec<u8>,
}

impl Gewichte {
    pub fn laden(paket: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(paket.join("model.mil")).map_err(|e| format!("model.mil: {e}"))?;
        let daten = std::fs::read(paket.join("weights/weight.bin")).map_err(|e| format!("weight.bin: {e}"))?;
        Ok(Self { text, daten })
    }

    /// f16-Gewicht als f32. Die Form muss genau so im Modelltext stehen, sonst passt das Modell nicht zum Programm.
    pub fn f16(&self, name: &str, form: &[usize]) -> Result<Vec<f32>, String> {
        Ok(self.f16_roh(name, form)?.to_f32_vec())
    }

    /// Wie `f16`, ohne auszupacken.
    pub fn f16_roh(&self, name: &str, form: &[usize]) -> Result<Vec<f16>, String> {
        let ort = orte(self.zeile(name, form, "const()")?).last().ok_or_else(|| format!("Gewicht {name}: Ort unlesbar"))?;
        self.halbe(name, ort, form.iter().product())
    }

    /// Gewicht mit einem Byte je Wert, das auf eine Tafel mit 256 Werten zeigt. Je 16 Zeilen haben ihre eigene Tafel.
    pub fn tafel(&self, name: &str, zeilen: usize, spalten: usize) -> Result<Vec<f16>, String> {
        let zeile = self.zeile(name, &[zeilen, spalten], "constexpr_lut_to_dense(")?;
        let tafeln = zeilen / 16;
        let (Some(ort), Some(ort_tafel), true) = (orte(zeile).next(), orte(zeile).nth(1), zeile.contains(&format!("[{tafeln}, 1, 256, 1]"))) else {
            return Err(format!("Gewicht {name}: Tafel anders als erwartet"));
        };
        let nummern = self.roh(name, ort, zeilen * spalten)?;
        let tafel = self.halbe(name, ort_tafel, tafeln * 256)?;
        let mut aus = Vec::with_capacity(zeilen * spalten);
        for (n, t) in nummern.chunks_exact(16 * spalten).zip(tafel.chunks_exact(256)) {
            aus.extend(n.iter().map(|&i| t[i as usize]));
        }
        Ok(aus)
    }

    fn zeile(&self, name: &str, form: &[usize], art: &str) -> Result<&str, String> {
        let form = form.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ");
        let anfang = format!("tensor<fp16, [{form}]> {name} = {art}");
        self.text.lines().find(|z| z.trim_start().starts_with(&anfang)).ok_or_else(|| format!("Gewicht {name} [{form}] fehlt"))
    }

    fn halbe(&self, name: &str, ort: usize, n: usize) -> Result<Vec<f16>, String> {
        Ok(self.roh(name, ort, n * 2)?.chunks_exact(2).map(|b| f16::from_le_bytes([b[0], b[1]])).collect())
    }

    /// Die Bytes hinter dem Kopf bei `ort`.
    fn roh(&self, name: &str, ort: usize, bytes: usize) -> Result<&[u8], String> {
        let kopf = ort.checked_add(24).and_then(|bis| self.daten.get(ort..bis)).ok_or("Kopf außerhalb der Datei")?;
        let u64_an = |o: usize| u64::from_le_bytes(kopf[o..o + 8].try_into().unwrap()) as usize;
        if kopf[..4] != KENNUNG.to_le_bytes() {
            return Err(format!("Gewicht {name}: Kennung falsch"));
        }
        let (laenge, ab) = (u64_an(8), u64_an(16));
        if laenge != bytes {
            return Err(format!("Gewicht {name}: {laenge} Bytes statt {bytes}"));
        }
        let ende = ab.checked_add(laenge).ok_or("Ort zu groß")?;
        self.daten.get(ab..ende).ok_or_else(|| "Gewicht außerhalb der Datei".into())
    }
}

/// Alle Orte in einer Zeile. Ältere Pakete schreiben `tensor<uint64, []>(…)`, neuere `uint64(…)`.
fn orte(zeile: &str) -> impl Iterator<Item = usize> {
    ["offset = tensor<uint64, []>(", "offset = uint64("]
        .into_iter()
        .flat_map(|a| zeile.split(a).skip(1))
        .filter_map(|r| r.split(')').next()?.parse().ok())
}
