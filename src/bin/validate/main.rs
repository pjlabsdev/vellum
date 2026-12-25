//! Prüfprogramm: gleicht die eigenen Rechenteile mit den Modellpaketen ab, misst Genauigkeit und Tempo.
//!
//!   vellum-validate abgleich ORDNER [PROBE.wav]
//!   vellum-validate messen MODELL SATZ.tsv WAV-ORDNER AUSGABE.jsonl [ANZAHL]
//!   vellum-validate stufen COHERE-ORDNER KLANG WORT PROBE.wav...           (Zeit je Stufe; ane, gpu oder cpu)
//!   vellum-validate gross COHERE-ORDNER SATZ.tsv WAV-ORDNER ENTWURF.jsonl AUS.jsonl [n] [pause] [teil=S]
//!                                         (Cohere groß mit eigenem Wortteil; Entwurf - heißt ohne)
//!   vellum-validate echtzeit PARAKEET-ORDNER WAV-ORDNER TAKT-MS PAUSE-MS n [ORDNER]   (Diktate nachspielen: Wort bis Anzeige)
//!   vellum-validate stimmen PARAKEET-ORDNER COHERE-ORDNER ORDNER [ANFANG…] (Sätze mit den Stimmen des Mac, bis zum fertigen Text)
//!   vellum-validate mithoeren COHERE-ORDNER PARAKEET-ORDNER WAV-ORDNER TAKT-MS STILLE-MS ANZAHL ZIELORDNER  (alle Zwischenstände des genauen Modells)
//!   vellum-validate diktate PARAKEET-ORDNER COHERE-ORDNER ORDNER NAME...  (dieselben Sätze als ganze Diktate in Echtzeit; auch lang=300, affe=100)
//!   vellum-validate zuschneiden COHERE-ORDNER SEKUNDEN                      (Fassung mit kürzerem Fenster, 5 oder 15)
//!   vellum-validate ruhe PARAKEET-ORDNER COHERE-ORDNER PROBE.wav...        (Speicher je Lage, Neuladen des schnellen Modells)
//!   vellum-validate packen VON.mlmodelc NACH.mlmodelc BIT                 (Gewichte mit 6 oder 4 statt 8 Bit)
//!   vellum-validate bilder ORDNER
//!   vellum-validate fenster ORDNER                                        (dasselbe im echten Fenster unter der Menüleiste)
//!   vellum-validate regler                                              (zieht den Glasregler mit gedachter Maus)
//!   vellum-validate leiste                                              (bedient Seitenleiste und Suche mit gedachter Maus)
//!   vellum-validate eigen                                               (diktiert in Vellums eigene Felder, neben dem Bildschirm)
//!   vellum-validate affe SAAT SCHRITTE                                   (klickt zufällig durch die Oberfläche, neben dem Bildschirm)
//!   vellum-validate film ORDNER [linie|balken|mikrofon|kreis]              (die Diktatanzeige Bild für Bild)
//!   vellum-validate word PROZESSNUMMER                                    (schreibt in Word in ein eigenes neues Dokument)
//!   vellum-validate glas ORDNER                                           (die Diktatanzeige über Weiß, Dunkel und Bunt)
//!   vellum-validate auswerten SATZ.tsv ERGEBNIS.jsonl...
//!
//! `VELLUM_SPRACHE` legt die Sprache fest, etwa „Englisch“ oder „Automatisch“; sonst Deutsch.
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
#[cfg(target_os = "macos")]
mod stimmen;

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
        Some("zahlen") if a.len() == 3 => umschreiben(Path::new(&a[1]), Path::new(&a[2]), vellum::zahlen::schreiben),
        Some("befehle") if a.len() == 3 => umschreiben(Path::new(&a[1]), Path::new(&a[2]), |t| vellum::befehle::ausfuehren(t, true, true, false)),
        Some("packen") if a.len() == 4 => vellum::packen::packen(Path::new(&a[1]), Path::new(&a[2]), a[3].parse().unwrap_or(0)).map(|f| println!("Mittlerer Fehler {:.2} %", 100.0 * f)),
        #[cfg(target_os = "macos")]
        Some("ruhe") if a.len() > 3 => mac::ruhe(&a[1], &a[2], &a[3..]),
        #[cfg(target_os = "macos")]
        Some("stimmen") if a.len() >= 4 => stimmen::pruefen(&a[1], &a[2], Path::new(&a[3]), &a[4..]),
        #[cfg(target_os = "macos")]
        Some("diktate") if a.len() > 4 => stimmen::diktate(&a[1], &a[2], Path::new(&a[3]), &a[4..]),
        #[cfg(target_os = "macos")]
        Some("stufen") if a.len() > 4 => mac::stufen(&a[1], &a[2], &a[3], &a[4..]),
        #[cfg(target_os = "macos")]
        Some("echtzeit") if a.len() >= 6 => mac::echtzeit(&a[1], &a[2], &a[3..]),
        #[cfg(target_os = "macos")]
        Some("mithoeren") if a.len() == 8 => mac::mithoeren(&a[1], &a[2], &a[3], &a[4..]),
        #[cfg(target_os = "macos")]
        Some("gross") => mac::gross(&a[1..]),
        #[cfg(target_os = "macos")]
        Some("fensterzeit") if a.len() > 3 => mac::fensterzeit(&a[1], &a[2], &a[3..]),
        #[cfg(target_os = "macos")]
        Some("gleitend") if a.len() > 4 => mac::gleitend(&a[1], &a[2], a[3].parse().unwrap_or(1), &a[4..]),
        #[cfg(target_os = "macos")]
        Some("staende") if a.len() == 6 => mac::staende(&a[1], &a[2], &a[3], a[4].parse().unwrap_or(30), Path::new(&a[5])),
        #[cfg(target_os = "macos")]
        Some("holen") if a.len() == 2 => mac::holen(Path::new(&a[1])),
        #[cfg(target_os = "macos")]
        Some("messen") => mac::messen(&a[1..]),
        #[cfg(target_os = "macos")]
        Some("abgleich") if a.len() >= 2 => mac::abgleich(Path::new(&a[1]), a.get(2).map(Path::new)),
        #[cfg(target_os = "macos")]
        Some("bilder") if a.len() == 2 => vellum::ui::bilder::alle(Path::new(&a[1])),
        #[cfg(target_os = "macos")]
        Some("regler") => vellum::ui::affe::ziehen(),
        #[cfg(target_os = "macos")]
        Some("leiste") => vellum::ui::affe::leiste(),
        #[cfg(target_os = "macos")]
        Some("eigen") => vellum::ui::eigenprobe::diktieren(),
        #[cfg(target_os = "macos")]
        Some("affe") if a.len() == 3 => vellum::ui::affe::klettern(a[1].parse().unwrap_or(1), a[2].parse().unwrap_or(1000)),
        #[cfg(target_os = "macos")]
        Some("fenster") if a.len() == 2 => vellum::ui::bilder::echt(Path::new(&a[1])),
        #[cfg(target_os = "macos")]
        Some("word") if a.len() == 2 => a[1].parse().map_err(|_| "Prozessnummer fehlt".to_string()).and_then(vellum::mac::word::probe),
        #[cfg(target_os = "macos")]
        Some("film") if a.len() == 2 => vellum::ui::film::drehen(Path::new(&a[1]), Default::default()),
        #[cfg(target_os = "macos")]
        Some("film") if a.len() == 3 => match vellum::einstellungen::Form::ALLE.into_iter().find(|f| format!("{f:?}").eq_ignore_ascii_case(&a[2])) {
            Some(f) => vellum::ui::film::drehen(Path::new(&a[1]), f),
            None => Err("Form: linie, balken, mikrofon oder kreis".into()),
        },
        #[cfg(target_os = "macos")]
        Some("glas") if a.len() == 2 => vellum::ui::glasprobe::aufnehmen(Path::new(&a[1])),
        _ => Err("Aufruf: vellum-validate abgleich|holen|messen|ruhe|stufen|gross|echtzeit|stimmen|diktate|bilder|fenster|regler|leiste|affe|film|word|glas|zahlen|auswerten …".into()),
    };
    if let Err(e) = ergebnis {
        eprintln!("Fehler: {e}");
        std::process::exit(1);
    }
}
