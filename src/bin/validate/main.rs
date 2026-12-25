//! Prüfprogramm: gleicht die eigenen Rechenteile mit den Modellpaketen ab, misst Genauigkeit und Tempo.
//!
//!   vellum-validate abgleich ORDNER [PROBE.wav]
//!   vellum-validate messen MODELL SATZ.tsv WAV-ORDNER AUSGABE.jsonl [ANZAHL]
//!   vellum-validate stufen COHERE-ORDNER KLANG WORT PROBE.wav...           (Zeit je Stufe; ane, gpu oder cpu)
//!   vellum-validate gross COHERE-ORDNER SATZ.tsv WAV-ORDNER ENTWURF.jsonl AUS.jsonl [n] [pause] [teil=S]
//!                                         (Cohere groß mit eigenem Wortteil; Entwurf - heißt ohne)
//!   vellum-validate echtzeit PARAKEET-ORDNER WAV-ORDNER TAKT-MS PAUSE-MS n [ORDNER]   (Diktate nachspielen: Wort bis Anzeige)
//!   vellum-validate zuschneiden COHERE-ORDNER SEKUNDEN                      (Fassung mit kürzerem Fenster, 5 oder 15)
//!   vellum-validate ruhe PARAKEET-ORDNER COHERE-ORDNER PROBE.wav...        (Speicher je Lage, Neuladen des schnellen Modells)
//!   vellum-validate packen VON.mlmodelc NACH.mlmodelc BIT                 (Gewichte mit 6 oder 4 statt 8 Bit)
//!   vellum-validate bilder ORDNER
//!   vellum-validate fenster ORDNER                                        (dasselbe im echten Fenster unter der Menüleiste)
//!   vellum-validate film ORDNER                                           (die Diktatanzeige Bild für Bild)
//!   vellum-validate word PROZESSNUMMER                                    (schreibt in Word in ein eigenes neues Dokument)
//!   vellum-validate korrigieren MODELLORDNER SAETZE.txt
//!   vellum-validate nachbessern MODELLORDNER ERGEBNIS.jsonl AUS.jsonl     (korrigiert jedes Diktat, ms kommen dazu)
//!   vellum-validate anfragen MODELLORDNER SAETZE.txt > anfragen.txt        (Eingabe für vergleich/korrektur1.cpp)
//!   vellum-validate gegenprobe MODELLORDNER antworten.txt                  (Ausgabe von vergleich/korrektur1.cpp)
//!   vellum-validate auswerten SATZ.tsv ERGEBNIS.jsonl...
use std::collections::BTreeMap;
use std::path::Path;
use vellum::wer::{abstand, normal};

#[derive(serde::Serialize, serde::Deserialize)]
struct Zeile {
    datei: String,
    sekunden: f64,
    ms: f64,
    text: String,
}

fn satz(tsv: &Path) -> Result<BTreeMap<String, String>, String> {
    let text = std::fs::read_to_string(tsv).map_err(|e| format!("{}: {e}", tsv.display()))?;
    let zeilen = text.lines().map(|z| z.split('\t').collect::<Vec<_>>());
    Ok(zeilen.filter(|s| s.len() > 2).map(|s| (s[1].to_string(), s[2].to_string())).collect())
}

fn auswerten(tsv: &Path, dateien: &[String]) -> Result<(), String> {
    let soll = satz(tsv)?;
    println!("{:<34}{:>6}{:>8}{:>16}{:>9}{:>9}{:>9}{:>9}{:>8}", "Lauf", "n", "WER %", "95 %", "bis 5 s", "5-15 s", "ab 15 s", "p95 ms", "x Echt");
    for datei in dateien {
        let roh = std::fs::read_to_string(datei).map_err(|e| format!("{datei}: {e}"))?;
        let zeilen: Vec<Zeile> = roh.lines().map(|z| serde_json::from_str(z).map_err(|e| format!("{datei}: {e}"))).collect::<Result<_, _>>()?;
        let mut fehler = Vec::new();
        for z in &zeilen {
            let s = normal(soll.get(&z.datei).ok_or_else(|| format!("{} fehlt im Satz", z.datei))?);
            fehler.push((abstand(&s, &normal(&z.text)), s.len()));
        }
        let rate = |f: &mut dyn Iterator<Item = (usize, usize)>| {
            let (a, b) = f.fold((0, 0), |s, f| (s.0 + f.0, s.1 + f.1));
            100.0 * a as f64 / b.max(1) as f64
        };
        // 95-%-Bereich durch Ziehen mit Zurücklegen, fester Startwert.
        let mut zufall = 0x9E37_79B9_7F4A_7C15u64;
        let mut proben: Vec<f64> = (0..2000)
            .map(|_| {
                rate(&mut (0..fehler.len()).map(|_| {
                    zufall ^= zufall << 13;
                    zufall ^= zufall >> 7;
                    zufall ^= zufall << 17;
                    fehler[(zufall % fehler.len() as u64) as usize]
                }))
            })
            .collect();
        proben.sort_by(f64::total_cmp);
        let mitte = |ab: f64, bis: f64| {
            let mut v: Vec<f64> = zeilen.iter().filter(|z| z.sekunden > ab && z.sekunden <= bis).map(|z| z.ms).collect();
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
        };
        let mut alle: Vec<f64> = zeilen.iter().map(|z| z.ms).collect();
        alle.sort_by(f64::total_cmp);
        let dauer: f64 = zeilen.iter().map(|z| z.sekunden).sum();
        println!(
            "{:<34}{:>6}{:>8.2}{:>8.2}-{:<7.2}{:>9.1}{:>9.1}{:>9.1}{:>9.1}{:>8.0}",
            Path::new(datei).file_stem().unwrap_or_default().to_string_lossy(),
            zeilen.len(),
            rate(&mut fehler.iter().copied()),
            proben[50],
            proben[1949],
            mitte(0.0, 5.0),
            mitte(5.0, 15.0),
            mitte(15.0, 1e9),
            alle[alle.len() * 95 / 100],
            dauer * 1000.0 / alle.iter().sum::<f64>()
        );
    }
    Ok(())
}

#[cfg(target_os = "macos")]
mod mac;

/// Je Zeile ein Satz; Ausgabe: Millisekunden, ob die Antwort angenommen würde, und die Antwort des Modells.
fn korrigieren(ordner: &Path, saetze: &Path) -> Result<(), String> {
    use vellum::auswahl::{Verbesserer, plausibel};
    let uhr = std::time::Instant::now();
    let m = vellum::verbesserer::Korrekturmodell::laden(ordner)?;
    println!("geladen\t{:.0}", uhr.elapsed().as_secs_f64() * 1000.0);
    for satz in std::fs::read_to_string(saetze).map_err(|e| e.to_string())?.lines() {
        let uhr = std::time::Instant::now();
        let neu = m.verbessern(satz)?;
        let gut = neu.as_ref().is_some_and(|n| plausibel(n, satz));
        println!("{:.1}\t{}\t{}", uhr.elapsed().as_secs_f64() * 1000.0, if gut { "ja" } else { "nein" }, neu.as_deref().unwrap_or("-"));
    }
    Ok(())
}

fn nachbessern(ordner: &Path, ein: &str, aus: &str) -> Result<(), String> {
    let m = vellum::verbesserer::Korrekturmodell::laden(ordner)?;
    let mut zeilen = String::new();
    let mut anders = 0;
    for z in std::fs::read_to_string(ein).map_err(|e| e.to_string())?.lines() {
        let mut z: Zeile = serde_json::from_str(z).map_err(|e| e.to_string())?;
        let uhr = std::time::Instant::now();
        let neu = vellum::auswahl::ganzer_text(&z.text, &m);
        z.ms += uhr.elapsed().as_secs_f64() * 1000.0;
        if normal(&neu) != normal(&z.text) {
            anders += 1;
            println!("{}\n  vorher:  {}\n  nachher: {neu}", z.datei, z.text);
        }
        z.text = neu;
        zeilen += &(serde_json::to_string(&z).map_err(|e| e.to_string())? + "\n");
    }
    println!("{anders} Diktate mit anderen Wörtern");
    std::fs::write(aus, zeilen).map_err(|e| e.to_string())
}

fn anfragen(ordner: &Path, saetze: &Path) -> Result<(), String> {
    let m = vellum::verbesserer::Korrekturmodell::laden(ordner)?;
    for satz in std::fs::read_to_string(saetze).map_err(|e| e.to_string())?.lines() {
        println!("{}", m.anfrage(satz).iter().map(u32::to_string).collect::<Vec<_>>().join(" "));
    }
    Ok(())
}

/// Rechnet jede Anfrage selbst und vergleicht Stück für Stück mit der Antwort, die ONNX Runtime auf dem Weg von Vellum 1 gibt.
fn gegenprobe(ordner: &Path, antworten: &Path) -> Result<(), String> {
    let m = vellum::verbesserer::Korrekturmodell::laden(ordner)?;
    let zahlen = |t: &str| t.split_whitespace().map(|z| z.parse::<u32>().map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>();
    let (mut gleich, mut alt, mut neu) = (0, Vec::new(), Vec::new());
    for zeile in std::fs::read_to_string(antworten).map_err(|e| e.to_string())?.lines() {
        let [vorlage, soll, ende, ms] = zeile.split('\t').collect::<Vec<_>>()[..] else { return Err("Zeile hat nicht vier Felder".into()) };
        let vorlage = zahlen(vorlage)?;
        // Die erste Rechnung zählt nicht: Sie holt das Modell erst in den Speicher.
        if neu.is_empty() {
            m.antwort(&vorlage)?;
        }
        let uhr = std::time::Instant::now();
        let (ist, fertig) = m.antwort(&vorlage)?;
        neu.push(uhr.elapsed().as_secs_f64() * 1000.0);
        alt.push(ms.parse::<f64>().map_err(|e| e.to_string())?);
        let soll = zahlen(soll)?;
        if ist == soll && fertig == (ende == "1") {
            gleich += 1;
        } else {
            println!("anders\n  Vellum 1: {}\n  Vellum 2: {}", m.text(&soll), m.text(&ist));
        }
    }
    let n = neu.len();
    let mitte = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    println!("{gleich} von {n} gleich, Median Vellum 1 {:.0} ms, Vellum 2 {:.0} ms", mitte(&mut alt), mitte(&mut neu));
    Ok(())
}

/// Schreibt die Texte in einem Ergebnis um und zeigt jede geänderte Zeile.
fn umschreiben(von: &Path, nach: &Path, wie: impl Fn(&str) -> String) -> Result<(), String> {
    let mut aus = String::new();
    for z in std::fs::read_to_string(von).map_err(|e| e.to_string())?.lines() {
        let mut z: Zeile = serde_json::from_str(z).map_err(|e| e.to_string())?;
        let neu = wie(&z.text);
        if neu != z.text {
            println!("- {}\n+ {neu}", z.text);
        }
        z.text = neu;
        aus += &(serde_json::to_string(&z).unwrap() + "\n");
    }
    std::fs::write(nach, aus).map_err(|e| e.to_string())
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let ergebnis = match a.first().map(String::as_str) {
        Some("auswerten") if a.len() > 2 => auswerten(Path::new(&a[1]), &a[2..]),
        Some("zuschneiden") if a.len() == 3 => a[2].parse().map_err(|_| "Sekunden fehlen".to_string()).and_then(|n| vellum::zuschneiden::zuschneiden(Path::new(&a[1]), n)).map(|p| println!("{}", p.display())),
        Some("korrigieren") if a.len() == 3 => korrigieren(Path::new(&a[1]), Path::new(&a[2])),
        Some("nachbessern") if a.len() == 4 => nachbessern(Path::new(&a[1]), &a[2], &a[3]),
        Some("anfragen") if a.len() == 3 => anfragen(Path::new(&a[1]), Path::new(&a[2])),
        Some("gegenprobe") if a.len() == 3 => gegenprobe(Path::new(&a[1]), Path::new(&a[2])),
        Some("zahlen") if a.len() == 3 => umschreiben(Path::new(&a[1]), Path::new(&a[2]), vellum::zahlen::schreiben),
        Some("befehle") if a.len() == 3 => umschreiben(Path::new(&a[1]), Path::new(&a[2]), |t| vellum::befehle::ausfuehren(t, true, true, false)),
        Some("packen") if a.len() == 4 => vellum::packen::packen(Path::new(&a[1]), Path::new(&a[2]), a[3].parse().unwrap_or(0)).map(|f| println!("Mittlerer Fehler {:.2} %", 100.0 * f)),
        #[cfg(target_os = "macos")]
        Some("ruhe") if a.len() > 3 => mac::ruhe(&a[1], &a[2], &a[3..]),
        #[cfg(target_os = "macos")]
        Some("stufen") if a.len() > 4 => mac::stufen(&a[1], &a[2], &a[3], &a[4..]),
        #[cfg(target_os = "macos")]
        Some("echtzeit") if a.len() >= 6 => mac::echtzeit(&a[1], &a[2], &a[3..]),
        #[cfg(target_os = "macos")]
        Some("gross") => mac::gross(&a[1..]),
        #[cfg(target_os = "macos")]
        Some("holen") if a.len() == 2 => mac::holen(Path::new(&a[1])),
        #[cfg(target_os = "macos")]
        Some("messen") => mac::messen(&a[1..]),
        #[cfg(target_os = "macos")]
        Some("abgleich") if a.len() >= 2 => mac::abgleich(Path::new(&a[1]), a.get(2).map(Path::new)),
        #[cfg(target_os = "macos")]
        Some("bilder") if a.len() == 2 => vellum::ui::bilder::alle(Path::new(&a[1])),
        #[cfg(target_os = "macos")]
        Some("fenster") if a.len() == 2 => vellum::ui::bilder::echt(Path::new(&a[1])),
        #[cfg(target_os = "macos")]
        Some("word") if a.len() == 2 => a[1].parse().map_err(|_| "Prozessnummer fehlt".to_string()).and_then(vellum::mac::word::probe),
        Some("film") if a.len() == 2 => vellum::ui::film::drehen(Path::new(&a[1])),
        _ => Err("Aufruf: vellum-validate abgleich|holen|messen|ruhe|stufen|gross|echtzeit|bilder|fenster|film|korrigieren|nachbessern|anfragen|gegenprobe|zahlen|auswerten …".into()),
    };
    if let Err(e) = ergebnis {
        eprintln!("Fehler: {e}");
        std::process::exit(1);
    }
}
