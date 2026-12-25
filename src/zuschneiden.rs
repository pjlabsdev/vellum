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
fn beschreibung(roh: &[u8], von: &[usize; 4], nach: &[usize; 4]) -> Vec<u8> {
    let mut aus = roh.to_vec();
    for (v, n) in von.iter().zip(nach) {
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

fn kaputt(t: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, t.to_string())
}

/// Kopf und Werte des Gewichts an diesem Ort.
fn gewicht(f: &mut fs::File, ort: usize) -> std::io::Result<([u8; 64], Vec<u8>)> {
    let mut kopf = [0u8; 64];
    f.seek(SeekFrom::Start(ort as u64))?;
    f.read_exact(&mut kopf)?;
    let lang = |b: &[u8]| u64::from_le_bytes(b.try_into().expect("8 Bytes"));
    if kopf[..4] != MARKE.to_le_bytes() || lang(&kopf[8..16]) > f.metadata()?.len() {
        return Err(kaputt("Die Lagetafel sieht anders aus als erwartet"));
    }
    let mut werte = vec![0u8; lang(&kopf[8..16]) as usize];
    f.seek(SeekFrom::Start(lang(&kopf[16..24])))?;
    f.read_exact(&mut werte)?;
    Ok((kopf, werte))
}

/// Hängt ein Gewicht an und gibt seinen Ort zurück.
fn ablegen(f: &mut fs::File, mut kopf: [u8; 64], werte: &[u8]) -> std::io::Result<usize> {
    let neu = (f.seek(SeekFrom::End(0))? as usize).next_multiple_of(64);
    kopf[8..16].copy_from_slice(&(werte.len() as u64).to_le_bytes());
    kopf[16..24].copy_from_slice(&(neu as u64 + 64).to_le_bytes());
    f.set_len(neu as u64)?;
    f.seek(SeekFrom::Start(neu as u64))?;
    f.write_all(&kopf)?;
    f.write_all(werte)?;
    Ok(neu)
}

/// Hängt den Anfang der Tafel als eigenes Gewicht an und gibt seinen Ort zurück.
fn anhaengen(f: &mut fs::File, ort: usize, klang: usize) -> std::io::Result<usize> {
    let (kopf, werte) = gewicht(f, ort)?;
    if werte.len() != VOLL[3] * LAGE * 2 {
        return Err(kaputt("Die Lagetafel hat eine andere Größe als erwartet"));
    }
    ablegen(f, kopf, &werte[..klang * LAGE * 2])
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
        mit(&hin, fs::write(hin.join("coremldata.bin"), beschreibung(&roh, &VOLL, &nach)))?;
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

/// Dasselbe für den Klangteil von Parakeet Ultra. Er rechnet immer 15 s, beim Mitschreiben sind es meist nur ein paar.
pub mod parakeet {
    use super::*;

    const TEIL: &str = "Encoder.mlmodelc";
    /// Rahmen im Spektrum und nach jeder Halbierung.
    const VOLL: [usize; 4] = [1501, 751, 376, 188];
    /// Der Rand, den die Faltungen links und rechts zusammen brauchen.
    const RAND: usize = 8;
    /// Werte je Zeile in den Lagetafeln: eine für jeden Abstand zwischen zwei Rahmen, vorwärts und rückwärts.
    const ABSTAENDE: usize = 2 * VOLL[3] - 1;
    /// Zeilen je Lagetafel: 8 Köpfe mit 128 Werten.
    const ZEILEN: usize = 1024;

    /// Legt die Fassung für `sekunden` an, falls sie fehlt, und gibt ihren Klangteil zurück. Mit einer geraden Zahl geht eine Halbierung nicht auf.
    pub fn zuschneiden(modell: &Path, sekunden: usize) -> Result<PathBuf, String> {
        let ziel = ordner_fuer(modell, sekunden);
        if ziel.exists() {
            return Ok(ziel.join(TEIL));
        }
        let nach = rahmen(sekunden);
        if !nach[2].is_multiple_of(2) || nach[3] >= VOLL[3] {
            return Err(format!("Kein Fenster mit {sekunden} s"));
        }
        let teil = modell.join(format!("fenster-{sekunden}.teil"));
        let _ = fs::remove_dir_all(&teil);
        let (von, hin) = (modell.join(TEIL), teil.join(TEIL));
        mit(&hin, fs::create_dir_all(hin.join("weights")))?;
        let gewichte = hin.join("weights/weight.bin");
        mit(&von, fs::copy(von.join("weights/weight.bin"), &gewichte))?;
        let programm = mit(&von, fs::read_to_string(von.join("model.mil")))?;
        let mut f = mit(&gewichte, fs::OpenOptions::new().read(true).write(true).open(&gewichte))?;
        let (programm, dazu) = kuerzen(&programm, &nach, |ort, zeilen| mit(&gewichte, mitte(&mut f, ort, zeilen, nach[3])))?;
        mit(&gewichte, zaehlen(&mut f, dazu))?;
        mit(&hin, fs::write(hin.join("model.mil"), programm))?;
        let roh = mit(&von, fs::read(von.join("coremldata.bin")))?;
        mit(&hin, fs::write(hin.join("coremldata.bin"), beschreibung(&roh, &VOLL, &nach)))?;
        mit(&ziel, fs::rename(&teil, &ziel))?;
        Ok(ziel.join(TEIL))
    }

    /// Das Programm mit kürzerem Fenster. `tafel` schneidet ein Gewicht mit so vielen Zeilen zu und gibt seinen neuen Ort zurück.
    fn kuerzen(programm: &str, nach: &[usize; 4], mut tafel: impl FnMut(usize, usize) -> Result<usize, String>) -> Result<(String, u32), String> {
        let klang = nach[3];
        let (mut aus, mut dazu) = (Vec::new(), 0);
        let ausgeschrieben = [format!("tensor<int32, [1, {}]>([[", VOLL[3]), format!("tensor<bool, [1, {0}, {0}]>([[[", VOLL[3])];
        for zeile in programm.lines() {
            let mut zeile = zeile.to_string();
            if zeile.contains(&format!("[1, 8, 128, {ABSTAENDE}]>(BLOBFILE(")) {
                // Die Tafel selbst, dann je Spalte Maßstab und Nullpunkt.
                let orte: Vec<usize> = zeile.split("uint64, []>(").skip(1).filter_map(|r| r.split(')').next()?.parse().ok()).collect();
                let [a, b, c] = orte[..] else { return Err("Lagetafel ohne Ort".into()) };
                for (ort, zeilen) in [(a, ZEILEN), (b, 1), (c, 1)] {
                    zeile = zeile.replace(&format!("uint64, []>({ort})"), &format!("uint64, []>({})", tafel(ort, zeilen)?));
                    dazu += 1;
                }
            }
            // Zwei Felder stehen Wert für Wert im Text: die Nummern der Rahmen und eine Maske, die alles durchlässt.
            if let Some((vorn, rest)) = zeile.split_once(&ausgeschrieben[0]) {
                let (_, hinten) = rest.split_once("]]").ok_or("Rahmennummern ohne Ende")?;
                let nummern: Vec<String> = (0..klang).map(|i| i.to_string()).collect();
                zeile = format!("{vorn}tensor<int32, [1, {}]>([[{}]]{hinten}", VOLL[3], nummern.join(", "));
            }
            if let Some((vorn, rest)) = zeile.split_once(&ausgeschrieben[1]) {
                let (werte, hinten) = rest.split_once("]]]").ok_or("Maske ohne Ende")?;
                if werte.contains("false") {
                    return Err("Die Maske sieht anders aus als erwartet".into());
                }
                let reihe = vec!["true"; klang].join(", ");
                zeile = format!("{vorn}{}{}]]]{hinten}", ausgeschrieben[1], vec![reihe; klang].join("], ["));
            }
            aus.push(zeile);
        }
        if dazu == 0 {
            return Err("Keine Lagetafeln gefunden".into());
        }
        let von = [&VOLL[..], &[ABSTAENDE, VOLL[3] + RAND]].concat();
        let nach = [&nach[..], &[2 * klang - 1, klang + RAND]].concat();
        Ok((zahlen_tauschen(&(aus.join("\n") + "\n"), &von, &nach), dazu))
    }

    /// Hängt die mittleren Spalten eines Gewichts als eigenes an: In der Mitte liegt der Abstand 0.
    fn mitte(f: &mut fs::File, ort: usize, zeilen: usize, klang: usize) -> std::io::Result<usize> {
        let (kopf, alt) = gewicht(f, ort)?;
        let je = alt.len() / (zeilen * ABSTAENDE);
        if je == 0 || alt.len() != zeilen * ABSTAENDE * je {
            return Err(kaputt("Die Lagetafel hat eine andere Größe als erwartet"));
        }
        let neu: Vec<u8> = alt.chunks_exact(ABSTAENDE * je).flat_map(|z| &z[(VOLL[3] - klang) * je..][..(2 * klang - 1) * je]).copied().collect();
        ablegen(f, kopf, &neu)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn kleines_paket() {
            let o = crate::dateien::testordner("zuschneiden-parakeet");
            let p = o.join(TEIL);
            fs::create_dir_all(p.join("weights")).unwrap();
            let mut g = 3u32.to_le_bytes().to_vec();
            g.resize(64, 0);
            let mut orte = Vec::new();
            for (zeilen, je) in [(ZEILEN, 1), (1, 2), (1, 1)] {
                let ort = g.len().next_multiple_of(64);
                g.resize(ort, 0);
                let n = zeilen * ABSTAENDE * je;
                g.extend(MARKE.to_le_bytes());
                g.extend(1u32.to_le_bytes());
                g.extend((n as u64).to_le_bytes());
                g.extend((ort as u64 + 64).to_le_bytes());
                g.resize(ort + 64, 0);
                g.extend((0..n).map(|i| (i / je % ABSTAENDE % 251) as u8));
                orte.push(ort);
            }
            fs::write(p.join("weights/weight.bin"), &g).unwrap();
            let ort = |i: usize| format!("offset = tensor<uint64, []>({})", orte[i]);
            let mil = format!(
                "a = tensor<int8, [1, 8, 128, 375]>(BLOBFILE({})), scale = tensor<fp16, [375]>(BLOBFILE({})), z = tensor<int8, [375]>(BLOBFILE({}))\nb = tensor<int32, [1, 188]>([[0, 1, 2, 187]])\nc = tensor<bool, [1, 188, 188]>([[[true, true], [true, true]]])\nd = pad([1, 8, 188, 376], [1, 1024, 196])\n",
                ort(0), ort(1), ort(2)
            );
            fs::write(p.join("model.mil"), mil).unwrap();
            fs::write(p.join("coremldata.bin"), [1, 0xDD, 0x0B, 0xBC, 0x01, 9]).unwrap();
            assert!(zuschneiden(&o, 8).is_err());
            let z = zuschneiden(&o, 3).unwrap();
            assert_eq!(fs::read(z.join("coremldata.bin")).unwrap(), [1, 0xAD, 0x02, 0xA6, 0x00, 9]);
            let mil = fs::read_to_string(z.join("model.mil")).unwrap();
            assert!(mil.contains("[1, 8, 128, 75]") && mil.contains("[1, 8, 38, 76], [1, 1024, 46]") && mil.contains("36, 37]]"));
            assert_eq!(mil.matches("true").count(), 38 * 38);
            let neu = fs::read(z.join("weights/weight.bin")).unwrap();
            assert_eq!(neu[..4], 6u32.to_le_bytes());
            let ab: usize = mil.split("uint64, []>(").nth(1).unwrap().split(')').next().unwrap().parse().unwrap();
            let soll: Vec<u8> = (150..225).map(|i| i as u8).collect();
            assert!(neu[ab + 64..].chunks_exact(75).take(ZEILEN).all(|z| z == soll));
            fs::remove_dir_all(o).unwrap();
        }
    }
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
