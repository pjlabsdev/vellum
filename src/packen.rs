//! Packt die Gewichte des Klangteils enger: 64 oder 16 statt 256 Werte je Tafel, also 6 oder 4 statt 8 Bit je Gewicht. Je 16 Zeilen haben ihre
//! eigene Tafel; aus deren 256 Werten werden die, die den Gewichten insgesamt am nächsten liegen. Das Rechenprogramm bleibt sonst dasselbe.
use crate::zuschneiden::TEILE;
use half::f16;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MARKE: u32 = 0xDEAD_BEEF;
/// Kennungen der Zahlenarten im Kopf eines Gewichts.
const ART_F16: u32 = 1;
const ART_U4: u32 = 11;
const ART_U6: u32 = 13;

/// `werte` Werte für eine Tafel, deren Werte unterschiedlich oft vorkommen, und zu jedem alten Wert die neue Nummer.
fn gruppen(werte: usize, tafel: &[f32], anzahl: &[usize]) -> (Vec<f32>, Vec<u8>) {
    let mut folge: Vec<usize> = (0..tafel.len()).filter(|&i| anzahl[i] > 0).collect();
    folge.sort_by(|&a, &b| tafel[a].total_cmp(&tafel[b]));
    // Start mit gleich vielen Werten je Gruppe, danach abwechselnd Mitten und Grenzen verbessern.
    let n = folge.len().max(1);
    let mut mitten: Vec<f64> = (0..werte).map(|g| folge.get((2 * g + 1) * n / (2 * werte)).map_or(0.0, |&i| tafel[i] as f64)).collect();
    let mut nummer = vec![0u8; tafel.len()];
    for _ in 0..60 {
        let (mut summe, mut menge) = (vec![0.0f64; werte], vec![0usize; werte]);
        let (mut g, mut neu) = (0, false);
        for &i in &folge {
            let w = tafel[i] as f64;
            while g + 1 < werte && (mitten[g + 1] - w).abs() <= (mitten[g] - w).abs() {
                g += 1;
            }
            neu |= nummer[i] != g as u8;
            nummer[i] = g as u8;
            summe[g] += w * anzahl[i] as f64;
            menge[g] += anzahl[i];
        }
        for g in 0..werte {
            if menge[g] > 0 {
                mitten[g] = summe[g] / menge[g] as f64;
            }
        }
        if !neu {
            break;
        }
    }
    (mitten.iter().map(|m| *m as f32).collect(), nummer)
}

/// Je `breit` Bit hintereinander, das niederwertigste zuerst.
fn dicht(breit: usize, werte: impl Iterator<Item = u8>) -> Vec<u8> {
    let (mut aus, mut rest, mut bits) = (Vec::new(), 0u32, 0);
    for w in werte {
        rest |= u32::from(w) << bits;
        bits += breit;
        while bits >= 8 {
            aus.push(rest as u8);
            rest >>= 8;
            bits -= 8;
        }
    }
    if bits > 0 {
        aus.push(rest as u8);
    }
    aus
}

/// Die eng gepackte Fassung des Modells, neben ihm angelegt, falls sie fehlt. Genauigkeit wie mit 8 Bit: 3,05 statt 3,01 % Wortfehler auf den
/// 363 Aufnahmen des Entwicklungssatzes, 2,95 statt 2,98 % auf den 434 des Prüfsatzes. `VELLUM_ENG=0` bleibt bei 8 Bit.
pub fn eng(modell: &Path) -> Result<PathBuf, String> {
    if std::env::var_os("VELLUM_ENG").is_some_and(|w| w == "0") {
        return Ok(modell.into());
    }
    let ziel = modell.join("sechs-bit");
    if ziel.exists() {
        return Ok(ziel);
    }
    // Neu geladen kommt das Modell schon eng gepackt; wer noch die Fassung mit 8 Bit hat, behält sie und packt selbst.
    if schon_eng(&modell.join(TEILE[0])) {
        return Ok(modell.into());
    }
    let m = |e: std::io::Error| e.to_string();
    let teil = modell.join("sechs-bit.teil");
    let _ = fs::remove_dir_all(&teil);
    packen(&modell.join(TEILE[0]), &teil.join(TEILE[0]), 6)?;
    // Klone, auf APFS belegen sie nichts.
    for name in &TEILE[1..] {
        fs::create_dir_all(teil.join(name).join("weights")).map_err(m)?;
        for d in ["model.mil", "coremldata.bin", "weights/weight.bin"] {
            fs::copy(modell.join(name).join(d), teil.join(name).join(d)).map_err(m)?;
        }
    }
    fs::copy(modell.join("tokenizer.json"), teil.join("tokenizer.json")).map_err(m)?;
    fs::rename(&teil, &ziel).map_err(m)?;
    Ok(ziel)
}

fn schon_eng(teil: &Path) -> bool {
    fs::read_to_string(teil.join("model.mil")).is_ok_and(|p| p.contains("constexpr_lut_to_dense(") && p.contains("tensor<uint6, ["))
}

struct Datei {
    f: fs::File,
    ort: usize,
    anzahl: u32,
}

impl Datei {
    fn dazu(&mut self, art: u32, luecke: u64, werte: &[u8]) -> std::io::Result<usize> {
        let ort = self.ort;
        let mut kopf = [0u8; 64];
        kopf[..4].copy_from_slice(&MARKE.to_le_bytes());
        kopf[4..8].copy_from_slice(&art.to_le_bytes());
        kopf[8..16].copy_from_slice(&(werte.len() as u64).to_le_bytes());
        kopf[16..24].copy_from_slice(&(ort as u64 + 64).to_le_bytes());
        kopf[24..32].copy_from_slice(&luecke.to_le_bytes());
        self.f.write_all(&kopf)?;
        self.f.write_all(werte)?;
        self.ort = (ort + 64 + werte.len()).next_multiple_of(64);
        self.f.write_all(&vec![0; self.ort - ort - 64 - werte.len()])?;
        self.anzahl += 1;
        Ok(ort)
    }
}

/// Ein Gewicht aus der alten Datei: Art, Bytes und die ungenutzten Bits am Ende. Einzeln gelesen, die Datei ist 2 GB groß.
fn gewicht(f: &mut fs::File, ort: usize) -> Result<(u32, Vec<u8>, u64), String> {
    let m = |e: std::io::Error| e.to_string();
    let mut k = [0u8; 64];
    f.seek(SeekFrom::Start(ort as u64)).and_then(|_| f.read_exact(&mut k)).map_err(m)?;
    let lang = |a: usize| u64::from_le_bytes(k[a..a + 8].try_into().expect("8 Bytes"));
    if k[..4] != MARKE.to_le_bytes() || lang(16) + lang(8) > f.metadata().map_err(m)?.len() {
        return Err("Gewicht ohne Kopf oder außerhalb der Datei".into());
    }
    let mut werte = vec![0; lang(8) as usize];
    f.seek(SeekFrom::Start(lang(16))).and_then(|_| f.read_exact(&mut werte)).map_err(m)?;
    Ok((u32::from_le_bytes([k[4], k[5], k[6], k[7]]), werte, lang(24)))
}

fn zahl_nach<'a>(z: &'a str, vorn: &str) -> Vec<&'a str> {
    z.split(vorn).skip(1).filter_map(|r| r.split(')').next()).collect()
}

/// Liest das Paket `von` und schreibt es enger gepackt nach `nach`. Zurück kommt der mittlere Fehler gegenüber der Größe der Gewichte.
pub fn packen(von: &Path, nach: &Path, breit: usize) -> Result<f64, String> {
    let art = match breit {
        4 => ART_U4,
        6 => ART_U6,
        _ => return Err("4 oder 6 Bit".into()),
    };
    let werte = 1 << breit;
    let m = |e: std::io::Error| e.to_string();
    fs::create_dir_all(nach.join("weights")).map_err(m)?;
    let programm = fs::read_to_string(von.join("model.mil")).map_err(m)?;
    let mut alt = fs::File::open(von.join("weights/weight.bin")).map_err(m)?;
    let mut anfang = [0u8; 64];
    alt.read_exact(&mut anfang).map_err(m)?;
    let mut d = Datei { f: fs::File::create(nach.join("weights/weight.bin")).map_err(m)?, ort: 64, anzahl: 0 };
    d.f.write_all(&anfang).map_err(m)?;
    let (mut fehler, mut groesse) = (0.0f64, 0.0f64);
    let mut aus = String::with_capacity(programm.len());
    for z in programm.split_inclusive('\n') {
        let orte = zahl_nach(z, "offset = uint64(");
        if orte.is_empty() {
            aus.push_str(z);
            continue;
        }
        let orte: Vec<usize> = orte.iter().map(|o| o.parse().map_err(|_| "Ort unlesbar".to_string())).collect::<Result<_, _>>()?;
        let mut neu = z.to_string();
        let setzen = |neu: &mut String, alt: usize, ort: usize| *neu = neu.replace(&format!("offset = uint64({alt})"), &format!("offset = uint64(#{ort})"));
        if z.contains("constexpr_lut_to_dense(") && z.contains("tensor<uint8, [") && orte.len() == 2 {
            let (_, nummern, _) = gewicht(&mut alt, orte[0])?;
            let (_, tafeln, _) = gewicht(&mut alt, orte[1])?;
            let tafeln: Vec<f32> = tafeln.chunks_exact(2).map(|b| f16::from_le_bytes([b[0], b[1]]).to_f32()).collect();
            let je = nummern.len() / (tafeln.len() / 256);
            let teile: Vec<_> = nummern.chunks_exact(je).zip(tafeln.chunks_exact(256)).collect();
            let kerne = std::thread::available_parallelism().map_or(4, |n| n.get());
            let fertig: Vec<(Vec<f32>, Vec<u8>, f64, f64)> = std::thread::scope(|s| {
                let faeden: Vec<_> = teile.chunks(teile.len().div_ceil(kerne)).map(|t| s.spawn(move || t.iter().map(|(n, t)| {
                    let mut anzahl = [0usize; 256];
                    n.iter().for_each(|&i| anzahl[i as usize] += 1);
                    let (mitten, nummer) = gruppen(werte, t, &anzahl);
                    let summe = |f: &dyn Fn(usize) -> f64| (0..256).map(|i| anzahl[i] as f64 * f(i)).sum::<f64>();
                    let ab = summe(&|i| (t[i] as f64 - mitten[nummer[i] as usize] as f64).powi(2));
                    (mitten, n.iter().map(|&i| nummer[i as usize]).collect(), ab, summe(&|i| (t[i] as f64).powi(2)))
                }).collect::<Vec<_>>())).collect();
                faeden.into_iter().flat_map(|f| f.join().expect("Packen")).collect()
            });
            fehler += fertig.iter().map(|f| f.2).sum::<f64>();
            groesse += fertig.iter().map(|f| f.3).sum::<f64>();
            let bits = dicht(breit, fertig.iter().flat_map(|f| f.1.iter().copied()));
            let leer = (bits.len() * 8 - nummern.len() * breit) as u64;
            let a = d.dazu(art, leer, &bits).map_err(m)?;
            let zahlen: Vec<u8> = fertig.iter().flat_map(|f| f.0.iter().flat_map(|w| f16::from_f32(*w).to_le_bytes())).collect();
            let b = d.dazu(ART_F16, 0, &zahlen).map_err(m)?;
            setzen(&mut neu, orte[0], a);
            setzen(&mut neu, orte[1], b);
            neu = neu.replace("tensor<uint8, [", &format!("tensor<uint{breit}, [")).replace(", 256, 1]>(BLOBFILE", &format!(", {werte}, 1]>(BLOBFILE"));
        } else {
            for o in orte {
                let (art, werte, leer) = gewicht(&mut alt, o)?;
                let ort = d.dazu(art, leer, &werte).map_err(m)?;
                setzen(&mut neu, o, ort);
            }
        }
        aus.push_str(&neu.replace("uint64(#", "uint64("));
    }
    d.f.seek(SeekFrom::Start(0)).map_err(m)?;
    d.f.write_all(&d.anzahl.to_le_bytes()).map_err(m)?;
    fs::write(nach.join("model.mil"), aus).map_err(m)?;
    fs::copy(von.join("coremldata.bin"), nach.join("coremldata.bin")).map_err(m)?;
    Ok((fehler / groesse.max(f64::MIN_POSITIVE)).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_liegen_dicht() {
        assert_eq!(super::dicht(6, [1, 2, 3, 63].into_iter()), [0b1000_0001, 0b0011_0000, 0b1111_1100]);
        assert_eq!(super::dicht(4, [1, 2, 15].into_iter()), [0x21, 0x0F]);
    }

    #[test]
    fn geladenes_enges_modell_bleibt_wie_es_ist() {
        let o = crate::dateien::testordner("eng");
        let p = o.join(TEILE[0]);
        fs::create_dir_all(&p).unwrap();
        let programm = |art: &str| format!("tensor<fp16, [16, 4]> w = constexpr_lut_to_dense(indices = tensor<{art}, [16, 4]>(BLOBFILE()))");
        fs::write(p.join("model.mil"), programm("uint8")).unwrap();
        assert!(!schon_eng(&p));
        fs::write(p.join("model.mil"), programm("uint6")).unwrap();
        assert!(schon_eng(&p));
        assert_eq!(eng(&o).unwrap(), o);
    }

    #[test]
    fn wenige_werte_bleiben_genau() {
        let tafel: Vec<f32> = (0..256).map(|i| ((i * 37) % 256) as f32 / 7.0).collect();
        let anzahl: Vec<usize> = (0..256).map(|i| usize::from(i % 4 == 1) * (i + 1)).collect();
        let (mitten, nummer) = gruppen(64, &tafel, &anzahl);
        assert!((0..256).filter(|i| anzahl[*i] > 0).all(|i| (mitten[nummer[i] as usize] - tafel[i]).abs() < 1e-5));
    }
}
