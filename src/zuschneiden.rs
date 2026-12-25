//! Cohere Transcribe 2 rechnet immer 35 s, auch für einen kurzen Satz. Das Rechenprogramm im Modellpaket ist Text, und die
//! Fensterlänge steht darin nur als Zahl. Hier entsteht eine Fassung mit kürzerem Fenster und denselben Gewichten. Die Datei mit
//! den Gewichten wird geklont, sie belegt auf APFS also nicht noch einmal 2 GB.
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const TEILE: [&str; 3] = ["CohereEncoder.mlmodelc", "CohereCrossKV.mlmodelc", "CohereDecoderStep.mlmodelc"];
/// Rahmen im Spektrum, nach der ersten, zweiten und dritten Halbierung.
const VOLL: [usize; 4] = [3501, 1751, 876, 438];
/// Zahlen je Rahmen in den Tafeln für die Lage (Kosinus und Sinus), die einzigen Gewichte, die mit dem Fenster wachsen.
const LAGE: usize = 160;
const MARKE: u32 = 0xDEAD_BEEF;

/// Rahmen im Spektrum und nach jeder der drei Halbierungen.
pub fn rahmen(sekunden: usize) -> [usize; 4] {
    let mut n = [sekunden * 100 + 1; 4];
    for i in 1..4 {
        n[i] = n[i - 1].div_ceil(2);
    }
    n
}

/// Ersetzt alleinstehende Zahlen; Teile von Namen und längeren Zahlen bleiben.
fn zahlen_tauschen(text: &str, von: &[usize], nach: &[usize]) -> String {
    let mut aus = String::with_capacity(text.len());
    let mut wort = String::new();
    let ablegen = |wort: &mut String, aus: &mut String| {
        match von.iter().position(|v| *wort == v.to_string()) {
            Some(i) => aus.push_str(&nach[i].to_string()),
            None => aus.push_str(wort),
        }
        wort.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' || c == '.' {
            wort.push(c);
        } else {
            ablegen(&mut wort, &mut aus);
            aus.push(c);
        }
    }
    ablegen(&mut wort, &mut aus);
    aus
}

/// Zwei Bytes je Zahl, auch wo eines reichte: So behält die Beschreibung ihre Länge.
fn als_varint(n: usize) -> [u8; 2] {
    [(n & 127) as u8 | 128, (n >> 7) as u8]
}

/// Ein- und Ausgabeformen in der Beschreibung des Modells.
fn beschreibung(roh: &[u8], nach: &[usize; 4]) -> Vec<u8> {
    let mut aus = roh.to_vec();
    for (v, n) in VOLL.iter().zip(nach) {
        let (alt, neu) = (als_varint(*v), als_varint(*n));
        let mut i = 0;
        while i + 1 < aus.len() {
            if aus[i..i + 2] == alt {
                aus[i..i + 2].copy_from_slice(&neu);
                i += 1;
            }
            i += 1;
        }
    }
    aus
}

/// Orte der Lagetafeln im Programm.
fn tafeln(programm: &str) -> Result<Vec<usize>, String> {
    let form = format!("[1, {}, 1, {LAGE}]>(BLOBFILE(", VOLL[3]);
    programm
        .lines()
        .filter_map(|z| z.split_once(&form))
        .map(|(_, rest)| rest.split_once("offset = uint64(").and_then(|r| r.1.split(')').next()?.parse().ok()).ok_or_else(|| "Lagetafel ohne Ort".to_string()))
        .collect()
}

fn mit<T>(p: &Path, r: std::io::Result<T>) -> Result<T, String> {
    r.map_err(|e| format!("{}: {e}", p.display()))
}

/// Hängt den Anfang der Tafel als eigenes Gewicht an und gibt seinen Ort zurück.
fn anhaengen(f: &mut fs::File, ort: usize, klang: usize) -> std::io::Result<usize> {
    let kaputt = |t: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, t.to_string());
    let mut kopf = [0u8; 64];
    f.seek(SeekFrom::Start(ort as u64))?;
    f.read_exact(&mut kopf)?;
    let lang = |b: &[u8]| u64::from_le_bytes(b.try_into().expect("8 Bytes")) as usize;
    if kopf[..4] != MARKE.to_le_bytes() || lang(&kopf[8..16]) != VOLL[3] * LAGE * 2 {
        return Err(kaputt("Die Lagetafel sieht anders aus als erwartet"));
    }
    let mut werte = vec![0u8; klang * LAGE * 2];
    f.seek(SeekFrom::Start(lang(&kopf[16..24]) as u64))?;
    f.read_exact(&mut werte)?;
    let neu = (f.seek(SeekFrom::End(0))? as usize).next_multiple_of(64);
    kopf[8..16].copy_from_slice(&(werte.len() as u64).to_le_bytes());
    kopf[16..24].copy_from_slice(&(neu as u64 + 64).to_le_bytes());
    f.set_len(neu as u64)?;
    f.seek(SeekFrom::Start(neu as u64))?;
    f.write_all(&kopf)?;
    f.write_all(&werte)?;
    Ok(neu)
}

pub fn ordner_fuer(modell: &Path, sekunden: usize) -> PathBuf {
    modell.join(format!("fenster-{sekunden}"))
}

/// Legt die Fassung für `sekunden` neben dem Modell an, falls sie fehlt. Einen halben Stand gibt es unter dem Namen nie.
pub fn zuschneiden(modell: &Path, sekunden: usize) -> Result<PathBuf, String> {
    let ziel = ordner_fuer(modell, sekunden);
    if ziel.exists() {
        return Ok(ziel);
    }
    let nach = rahmen(sekunden);
    let teil = modell.join(format!("fenster-{sekunden}.teil"));
    let _ = fs::remove_dir_all(&teil);
    for name in TEILE {
        let (von, hin) = (modell.join(name), teil.join(name));
        mit(&hin, fs::create_dir_all(hin.join("weights")))?;
        let gewichte = hin.join("weights/weight.bin");
        mit(&von, fs::copy(von.join("weights/weight.bin"), &gewichte))?;
        let mut programm = mit(&von, fs::read_to_string(von.join("model.mil")))?;
        let orte = tafeln(&programm)?;
        programm = zahlen_tauschen(&programm, &VOLL, &nach);
        if !orte.is_empty() {
            let mut f = mit(&gewichte, fs::OpenOptions::new().read(true).write(true).open(&gewichte))?;
            for ort in orte {
                let neu = mit(&gewichte, anhaengen(&mut f, ort, nach[3]))?;
                programm = programm.replace(&format!("offset = uint64({ort})"), &format!("offset = uint64({neu})"));
            }
            mit(&gewichte, zaehlen(&mut f, 2))?;
        }
        mit(&hin, fs::write(hin.join("model.mil"), programm))?;
        let roh = mit(&von, fs::read(von.join("coremldata.bin")))?;
        mit(&hin, fs::write(hin.join("coremldata.bin"), beschreibung(&roh, &nach)))?;
    }
    mit(&teil, fs::copy(modell.join("tokenizer.json"), teil.join("tokenizer.json")))?;
    mit(&ziel, fs::rename(&teil, &ziel))?;
    Ok(ziel)
}

/// Im Kopf der Gewichte steht, wie viele es sind.
fn zaehlen(f: &mut fs::File, dazu: u32) -> std::io::Result<()> {
    let mut b = [0u8; 4];
    f.seek(SeekFrom::Start(0))?;
    f.read_exact(&mut b)?;
    f.seek(SeekFrom::Start(0))?;
    f.write_all(&(u32::from_le_bytes(b) + dazu).to_le_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rahmen_wie_im_paket() {
        assert_eq!(rahmen(35), VOLL);
        assert_eq!(rahmen(15), [1501, 751, 376, 188]);
        assert_eq!(rahmen(5), [501, 251, 126, 63]);
    }

    #[test]
    fn nur_ganze_zahlen() {
        let t = "tensor<fp16, [1, 438]> op_438 = f(x = var_438, n = 4380, o = 1.438, k = [438])[name = string(\"a_438_b\")]";
        let soll = "tensor<fp16, [1, 188]> op_438 = f(x = var_438, n = 4380, o = 1.438, k = [188])[name = string(\"a_438_b\")]";
        assert_eq!(zahlen_tauschen(t, &VOLL, &rahmen(15)), soll);
    }

    #[test]
    fn kleines_paket() {
        let o = crate::dateien::testordner("zuschneiden");
        for name in TEILE {
            let p = o.join(name);
            fs::create_dir_all(p.join("weights")).unwrap();
            let mut g = 1u32.to_le_bytes().to_vec();
            g.resize(64, 0);
            g.extend(MARKE.to_le_bytes());
            g.extend(1u32.to_le_bytes());
            g.extend(((VOLL[3] * LAGE * 2) as u64).to_le_bytes());
            g.extend(128u64.to_le_bytes());
            g.resize(128, 0);
            g.extend((0..VOLL[3] * LAGE * 2).map(|i| (i % 251) as u8));
            fs::write(p.join("weights/weight.bin"), g).unwrap();
            fs::write(p.join("model.mil"), "c = tensor<fp16, [1, 438, 1, 160]>(BLOBFILE(path = string(\"w\"), offset = uint64(64)))\n").unwrap();
            fs::write(p.join("coremldata.bin"), [1, 0xAD, 0x1B, 0xB6, 0x03, 9]).unwrap();
        }
        fs::write(o.join("tokenizer.json"), "{}").unwrap();
        let z = zuschneiden(&o, 5).unwrap();
        let p = z.join(TEILE[0]);
        assert_eq!(fs::read(p.join("coremldata.bin")).unwrap(), [1, 0xF5, 0x03, 0xBF, 0x00, 9]);
        let mil = fs::read_to_string(p.join("model.mil")).unwrap();
        let ort: usize = mil.split("uint64(").nth(1).unwrap().split(')').next().unwrap().parse().unwrap();
        assert!(mil.contains("[1, 63, 1, 160]") && ort.is_multiple_of(64));
        let g = fs::read(p.join("weights/weight.bin")).unwrap();
        assert_eq!(g.len(), ort + 64 + 63 * LAGE * 2);
        assert_eq!(g[ort + 64..], g[128..128 + 63 * LAGE * 2]);
        // Das Original bleibt unberührt.
        assert_eq!(fs::read(o.join(TEILE[0]).join("weights/weight.bin")).unwrap().len(), 128 + VOLL[3] * LAGE * 2);
    }
}
