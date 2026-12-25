//! Private Dateien sicher schreiben: erst vorläufig, dann umbenennen, nur für den Besitzer lesbar.
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

pub fn ordner(pfad: &Path) -> Result<(), String> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(pfad).map_err(|e| format!("{}: {e}", pfad.display()))
}

/// Liest eine Datei. `None`, wenn es sie nicht gibt; ein Verweis (Symlink) ist ein Fehler.
pub fn lesen(pfad: &Path) -> Result<Option<Vec<u8>>, String> {
    let fehler = |e: std::io::Error| format!("{}: {e}", pfad.display());
    match fs::symlink_metadata(pfad) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(fehler(e)),
        Ok(m) if !m.is_file() => return Err(format!("{}: keine gewöhnliche Datei", pfad.display())),
        Ok(_) => {}
    }
    let mut inhalt = Vec::new();
    fs::File::open(pfad).and_then(|mut f| f.read_to_end(&mut inhalt)).map_err(fehler)?;
    Ok(Some(inhalt))
}

pub fn schreiben(pfad: &Path, inhalt: &[u8]) -> Result<(), String> {
    let fehler = |e: std::io::Error| format!("{}: {e}", pfad.display());
    let eltern = pfad.parent().ok_or("Pfad ohne Ordner")?;
    ordner(eltern)?;
    let mut name = pfad.file_name().ok_or("Pfad ohne Namen")?.to_os_string();
    name.push(".teil");
    let teil = eltern.join(name);
    let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&teil).map_err(fehler)?;
    f.write_all(inhalt).and_then(|_| f.sync_all()).map_err(fehler)?;
    fs::rename(&teil, pfad).map_err(fehler)
}

/// Liegen alle Teile eines Modells vollständig da? Ein Teil ist schon als Ordner zu sehen, während seine Gewichte noch laden, und bliebe es, wenn
/// Vellum dabei beendet wird. Die Gewichte kommen als Letztes und bekommen ihren Namen erst, wenn sie geprüft sind.
pub fn modell_vollstaendig(wo: &Path, teile: &[&str]) -> bool {
    teile.iter().all(|t| if t.ends_with(".mlmodelc") { wo.join(t).join("weights/weight.bin").exists() } else { wo.join(t).exists() })
}

#[cfg(test)]
pub fn testordner(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("vellum-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&p);
    ordner(&p).unwrap();
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halb_geladenes_modell_zaehlt_nicht() {
        let o = testordner("halb");
        let teile = ["Encoder.mlmodelc", "worte.json"];
        schreiben(&o.join("worte.json"), b"{}").unwrap();
        schreiben(&o.join("Encoder.mlmodelc/model.mil"), b"x").unwrap();
        schreiben(&o.join("Encoder.mlmodelc/weights/weight.bin.teil"), b"x").unwrap();
        assert!(!modell_vollstaendig(&o, &teile));
        schreiben(&o.join("Encoder.mlmodelc/weights/weight.bin"), b"x").unwrap();
        assert!(modell_vollstaendig(&o, &teile));
        fs::remove_dir_all(o).unwrap();
    }
}
