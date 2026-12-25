//! WAV lesen: PCM mit 16 Bit oder Fließkomma mit 32 Bit, 16 kHz, mehrere Kanäle werden gemittelt.
use std::path::Path;

pub fn lesen(datei: &Path) -> Result<Vec<f32>, String> {
    aus_bytes(&std::fs::read(datei).map_err(|e| format!("{}: {e}", datei.display()))?)
}

pub fn aus_bytes(b: &[u8]) -> Result<Vec<f32>, String> {
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("keine WAV-Datei".into());
    }
    let u16_an = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let u32_an = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize;
    let (mut ort, mut art) = (12, None);
    while ort + 8 <= b.len() {
        let (start, laenge) = (ort + 8, u32_an(ort + 4));
        let ende = start.saturating_add(laenge).min(b.len());
        match &b[ort..ort + 4] {
            b"fmt " if ende - start >= 16 => {
                let mut format = u16_an(start);
                if format == 0xFFFE && ende - start >= 26 {
                    format = u16_an(start + 24);
                }
                art = Some((format, u16_an(start + 2) as usize, u32_an(start + 4), u16_an(start + 14)));
            }
            b"data" => {
                let (format, kanaele, rate, bits) = art.ok_or("Formatangabe fehlt")?;
                if rate != 16_000 || kanaele == 0 {
                    return Err(format!("{rate} Hz, erwartet sind 16000 Hz"));
                }
                let d = &b[start..ende];
                let werte: Vec<f32> = match (format, bits) {
                    (1, 16) => d.chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]]) as f32 / 32768.0).collect(),
                    (3, 32) => d.chunks_exact(4).map(|x| f32::from_le_bytes([x[0], x[1], x[2], x[3]])).collect(),
                    _ => return Err(format!("Format {format} mit {bits} Bit wird nicht unterstützt")),
                };
                return Ok(werte.chunks_exact(kanaele).map(|k| k.iter().sum::<f32>() / kanaele as f32).collect());
            }
            _ => {}
        }
        ort = ende + (laenge & 1);
    }
    Err("keine Tondaten".into())
}

/// Schreibt 16 kHz mono als Fließkomma.
pub fn schreiben(samples: &[f32]) -> Vec<u8> {
    let n = (samples.len() * 4) as u32;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + n).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&[3, 0, 1, 0]);
    b.extend_from_slice(&16_000u32.to_le_bytes());
    b.extend_from_slice(&64_000u32.to_le_bytes());
    b.extend_from_slice(&[4, 0, 32, 0]);
    b.extend_from_slice(b"data");
    b.extend_from_slice(&n.to_le_bytes());
    samples.iter().for_each(|s| b.extend_from_slice(&s.to_le_bytes()));
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck() {
        let s = [0.0, 0.5, -1.0, 0.25];
        assert_eq!(aus_bytes(&schreiben(&s)).unwrap(), s);
    }

    #[test]
    fn kaputte_dateien_geben_fehler() {
        let gut = schreiben(&[0.1; 50]);
        for n in 0..44 {
            assert!(aus_bytes(&gut[..n]).is_err(), "{n}");
        }
        assert_eq!(aus_bytes(&gut[..60]).unwrap().len(), 4);
    }
}
