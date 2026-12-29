//! Lädt die Modelle einmalig in fest benannter Fassung. Jede Datei wird an Größe und SHA-256 geprüft, bevor sie
//! ihren endgültigen Namen bekommt; schon Geprüftes wird nach einem Abbruch nicht noch einmal geladen.
use block2::RcBlock;
use objc2_foundation::{NSError, NSString, NSURL, NSURLResponse, NSURLSession};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

/// Ein Modell: Herkunft und Liste, zeilenweise Größe, SHA-256, Name.
pub struct Paket {
    quelle: &'static str,
    liste: &'static str,
}

pub const SPRACHE: Paket = Paket {
    quelle: "https://huggingface.co/FluidInference/parakeet-ultra-coreml/resolve/95eaa59a39d4394f047a4dc5cce480388a60d1b6/",
    liste: include_str!("../../daten/parakeet-ultra.liste"),
};
/// Cohere Transcribe 2 in der großen Fassung, für den genauen Abschluss. Schon mit 6 Bit gepackt, 1,7 statt 2,2 GB; siehe `packen::eng`.
pub const GENAU: Paket = Paket {
    quelle: "https://huggingface.co/PJlabs/cohere-transcribe-2.0-coreml-6bit/resolve/e6e51df892e1ba45791843d364a0aee79e781150/",
    liste: include_str!("../../daten/cohere-2.liste"),
};

/// TinyASR für Deutsch und Französisch, von Telegram, mit der Erkennung von Sprechpausen.
pub const TINYASR: Paket = Paket {
    quelle: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239/models/",
    liste: include_str!("../../daten/tinyasr.liste"),
};

impl Paket {
    fn dateien(&self) -> impl Iterator<Item = (u64, &'static str, &'static str)> {
        self.liste.lines().filter_map(|z| {
            let mut t = z.splitn(3, ' ');
            Some((t.next()?.parse().ok()?, t.next()?, t.next()?))
        })
    }
}

pub(super) fn pruefsumme(p: &Path) -> Result<String, String> {
    let mut f = fs::File::open(p).map_err(|e| e.to_string())?;
    let (mut h, mut puffer) = (Sha256::new(), vec![0u8; 1 << 20]);
    loop {
        let n = f.read(&mut puffer).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect());
        }
        h.update(&puffer[..n]);
    }
}

/// Lädt alles nach `ordner` und meldet den Anteil von 0 bis 1.
pub fn holen(paket: &Paket, ordner: &Path, fortschritt: impl Fn(f64)) -> Result<(), String> {
    let gesamt: u64 = paket.dateien().map(|d| d.0).sum();
    let mut fertig = 0;
    for (groesse, summe, name) in paket.dateien() {
        let ziel = ordner.join(name);
        // Unter dem endgültigen Namen steht nur Geprüftes.
        if fs::metadata(&ziel).is_ok_and(|m| m.len() == groesse) {
            fertig += groesse;
            continue;
        }
        crate::dateien::ordner(ziel.parent().ok_or("Pfad ohne Ordner")?)?;
        let teil = ordner.join(format!("{name}.teil"));
        let status = laden(&format!("{}{name}", paket.quelle), &teil, |n| fortschritt((fertig + n) as f64 / gesamt as f64))?;
        if status != 200 {
            return Err(format!("Laden fehlgeschlagen: Der Server antwortet mit {status}."));
        }
        if fs::metadata(&teil).map_err(|e| e.to_string())?.len() != groesse || pruefsumme(&teil)? != summe {
            let _ = fs::remove_file(&teil);
            return Err(format!("{name} kam beschädigt an. Bitte noch einmal laden."));
        }
        fs::rename(&teil, &ziel).map_err(|e| e.to_string())?;
        fertig += groesse;
        fortschritt(fertig as f64 / gesamt as f64);
    }
    Ok(())
}

/// Lädt eine Datei und gibt die Antwort des Servers zurück. Nur bei 200 liegt sie danach unter `ziel`.
pub(super) fn laden(url: &str, ziel: &Path, stand: impl Fn(u64)) -> Result<isize, String> {
    let (fertig, warten) = channel();
    let hin = ziel.to_path_buf();
    let block = RcBlock::new(move |ort: *mut NSURL, antwort: *mut NSURLResponse, fehler: *mut NSError| {
        // SAFETY: Das System übergibt gültige oder leere Verweise. Die Datei gibt es nur, solange der Block läuft.
        let r = unsafe {
            match (ort.as_ref(), antwort.as_ref(), fehler.as_ref()) {
                (_, _, Some(f)) => Err(f.localizedDescription().to_string()),
                (Some(o), Some(a), None) => match a.downcast_ref::<objc2_foundation::NSHTTPURLResponse>().map(|h| h.statusCode()) {
                    Some(200) => o.path().ok_or("Pfad fehlt".to_string()).and_then(|p| fs::rename(p.to_string(), &hin).or_else(|_| fs::copy(p.to_string(), &hin).map(|_| ())).map_err(|e| e.to_string())).map(|()| 200),
                    c => Ok(c.unwrap_or(0)),
                },
                _ => Err("Keine Antwort".into()),
            }
        };
        let _ = fertig.send(r);
    });
    let adresse = NSURL::URLWithString(&NSString::from_str(url)).ok_or("ungültige Adresse")?;
    // SAFETY: Der Block ist unabhängig vom aufrufenden Faden, er sendet nur über den Kanal.
    let auftrag = unsafe { NSURLSession::sharedSession().downloadTaskWithURL_completionHandler(&adresse, &block) };
    auftrag.resume();
    loop {
        match warten.recv_timeout(Duration::from_millis(300)) {
            Ok(r) => return r.map_err(|e| format!("Laden fehlgeschlagen: {e}")),
            Err(RecvTimeoutError::Timeout) => stand(auftrag.countOfBytesReceived().max(0) as u64),
            Err(RecvTimeoutError::Disconnected) => return Err("Laden abgebrochen".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn liste_ist_vollstaendig() {
        let namen: Vec<_> = super::GENAU.dateien().collect();
        assert!(super::super::genau::TEILE.iter().all(|t| namen.iter().any(|d| d.2.starts_with(t) && d.0 > 0 && d.1.len() == 64)));
        // `modell_vollstaendig` verlässt sich darauf, dass in jedem Teil die Gewichte zuletzt kommen.
        for paket in [super::GENAU, super::SPRACHE] {
            let namen: Vec<_> = paket.dateien().map(|d| d.2).collect();
            for (i, n) in namen.iter().enumerate().filter(|n| n.1.ends_with("weights/weight.bin")) {
                let teil = n.split('/').next().unwrap();
                assert!(namen[i + 1..].iter().all(|m| !m.starts_with(teil)), "{n}");
            }
        }
        let namen: Vec<_> = super::TINYASR.dateien().map(|d| (d.0 > 0 && d.1.len() == 64, d.2)).collect();
        assert_eq!(namen, [(true, "silero_vad.onnx.gz"), (true, "fr-de.tzf.gz")]);
        let namen: Vec<_> = super::SPRACHE.dateien().collect();
        assert!(namen.iter().all(|d| d.0 > 0 && d.1.len() == 64 && !d.2.contains("..")));
        for teil in ["Preprocessor.mlmodelc/weights/weight.bin", "Encoder.mlmodelc/weights/weight.bin", "Decoder.mlmodelc/", "JointDecisionv3.mlmodelc/", "parakeet_vocab.json"] {
            assert!(namen.iter().any(|d| d.2.starts_with(teil)), "{teil}");
        }
    }
}
