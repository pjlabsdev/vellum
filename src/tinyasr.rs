//! TinyASR von Telegram als schnelles Modell: 34 MB statt 632, dafür rund anderthalbmal so viele Wortfehler auf Deutsch. Auf FLEURS 7,72 statt
//! 4,61 % (dev, 363 Aufnahmen) und 7,12 statt 4,86 % (Prüfsatz, 434). Es rechnet auf dem Prozessor, der Quelltext liegt in `fremd/tinyasr`.
use crate::dateien;
use crate::schnell::Gehoert;
use crate::sprache::Sprache;
use std::io::Read;
use std::path::Path;

/// Auf dem M5 brauchen vier Fäden für dasselbe die 1,7-fache Rechenzeit von einem.
const FAEDEN: usize = 2;
/// Jeder Stand hört das ganze Fenster von vorn. Nach einem Durchgang ruht das Modell dreimal so lange, rechnet also höchstens ein Viertel der Zeit.
pub const MUSSE: u32 = 3;
const TEILE: [&str; 2] = ["fr-de.tzf", "silero_vad.onnx"];

/// Der Name der Sprache in diesem Modell. Für andere hat Telegram eigene Pakete, Vellum lädt nur dieses.
pub fn kennung(sprache: Sprache) -> Option<&'static str> {
    match sprache {
        Sprache::Deutsch => Some("de"),
        Sprache::Franzoesisch => Some("fr"),
        _ => None,
    }
}

/// Liegen alle Teile vor, ausgepackt oder noch so, wie sie geladen wurden?
pub fn modell_da(ordner: &Path) -> bool {
    TEILE.iter().all(|t| ordner.join(t).exists() || ordner.join(format!("{t}.gz")).exists())
}

/// Packt einmal aus, was nach dem Laden noch gepackt ist. Sonst kostete das bei jedem Start Zeit.
fn auspacken(ordner: &Path) -> Result<(), String> {
    for t in TEILE {
        let (ziel, gepackt) = (ordner.join(t), ordner.join(format!("{t}.gz")));
        if !ziel.exists() {
            let roh = dateien::lesen(&gepackt)?.ok_or_else(|| format!("{t} fehlt"))?;
            let mut inhalt = Vec::new();
            flate2::read::GzDecoder::new(&roh[..]).read_to_end(&mut inhalt).map_err(|e| format!("{t}: {e}"))?;
            dateien::schreiben(&ziel, &inhalt)?;
        }
        let _ = std::fs::remove_file(gepackt);
    }
    Ok(())
}

pub struct TinyAsr {
    modelle: tinyasr::Models,
    sprache: &'static str,
}

impl TinyAsr {
    pub fn laden(ordner: &Path) -> Result<Self, String> {
        auspacken(ordner)?;
        let mut modelle = tinyasr::Models::load_file(ordner.join(TEILE[0]), ordner.join(TEILE[1]))?;
        modelle.set_threads(FAEDEN);
        Ok(Self { modelle, sprache: "de" })
    }

    /// Eine Sprache, die das Modell nicht kann, ändert nichts.
    pub fn sprache_setzen(&mut self, sprache: Sprache) {
        self.sprache = kennung(sprache).unwrap_or(self.sprache);
    }

    pub fn mit_zeiten(&mut self, samples: &[f32]) -> Result<Gehoert, String> {
        let mut t = tinyasr::Transcription::new(&self.modelle, self.sprache, tinyasr::DEFAULT_BEAM)?;
        t.push(samples);
        t.finish();
        let (mut worte, mut enden) = (Vec::<String>::new(), Vec::new());
        for w in t.by_ref().flatten() {
            let neu = w.text.trim();
            if neu.is_empty() {
                continue;
            }
            // Zu jedem Wort im Text gehört genau ein Ende.
            match worte.last_mut().filter(|_| w.join || !neu.contains(char::is_alphanumeric)) {
                Some(l) => l.push_str(neu),
                None => {
                    worte.push(neu.into());
                    enden.push(0.0);
                }
            }
            if let Some(e) = enden.last_mut() {
                *e = f64::from(w.end);
            }
        }
        // Wie gewiss es sich ist, sagt das Modell nicht. Neue Wörter warten darum immer, bis sie nicht mehr frisch sind.
        Ok(Gehoert { text: worte.join(" "), sicher: worte.len(), gewiss: vec![0.0; worte.len()], enden })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn packt_einmal_aus() {
        let o = dateien::testordner("tinyasr");
        assert!(!modell_da(&o) && auspacken(&o).is_err());
        for t in TEILE {
            let mut g = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            g.write_all(t.as_bytes()).unwrap();
            dateien::schreiben(&o.join(format!("{t}.gz")), &g.finish().unwrap()).unwrap();
        }
        assert!(modell_da(&o));
        for _ in 0..2 {
            auspacken(&o).unwrap();
            assert!(modell_da(&o));
            for t in TEILE {
                assert_eq!(std::fs::read(o.join(t)).unwrap(), t.as_bytes());
                assert!(!o.join(format!("{t}.gz")).exists());
            }
        }
        std::fs::write(o.join("fr-de.tzf.gz"), b"kaputt").unwrap();
        std::fs::remove_file(o.join(TEILE[0])).unwrap();
        assert!(auspacken(&o).is_err() && !o.join(TEILE[0]).exists());
        std::fs::remove_dir_all(o).unwrap();
    }

    /// Mit dem echten Modell, das nicht im Quelltext liegt: `VELLUM_TINYASR=ORDNER cargo test --release --lib tinyasr -- --ignored`
    #[test]
    #[ignore = "braucht das Modell"]
    fn jedes_stueck_ton_geht() {
        let mut t = TinyAsr::laden(Path::new(&std::env::var_os("VELLUM_TINYASR").expect("VELLUM_TINYASR fehlt"))).unwrap();
        let mut z = 88_172_645_463_325_252u64;
        let mut zufall = || {
            z ^= z << 13;
            z ^= z >> 7;
            z ^= z << 17;
            z
        };
        for i in 0..60 {
            let n = [0, 1, 159, 640, 641, 4_800, 16_000, 100_001, 240_000][i % 9] + (zufall() % 500) as usize * usize::from(i > 8);
            let staerke = [0.0, 0.002, 0.3, 1.0, 50.0][i % 5];
            let ton: Vec<f32> = (0..n).map(|k| ((zufall() >> 40) as f32 / 8_388_608.0 - 1.0) * staerke * (k as f32 * 0.0007).sin()).collect();
            t.sprache_setzen(if i % 2 == 0 { Sprache::Deutsch } else { Sprache::Franzoesisch });
            let g = t.mit_zeiten(&ton).unwrap();
            let worte = g.text.split_whitespace().count();
            assert_eq!([g.enden.len(), g.gewiss.len(), g.sicher], [worte; 3], "{n}: {:?}", g.text);
        }
    }
}
