//! Lädt eine neue Fassung von GitHub, prüft sie und tauscht die App aus. Die laufende App wird erst angefasst, wenn die neue geprüft
//! daneben liegt; der Tausch selbst ist ein einziger Schritt des Dateisystems.
use super::holen;
use crate::dateien;
use crate::update::{Fassung, Fund, NEUSTART, lesen};
use objc2_foundation::NSBundle;
use std::ffi::{CString, OsStr, c_char, c_int, c_uint};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const REPO: &str = "pjlabsdev/vellum";
const AUSKUNFT: &str = "https://api.github.com/repos/pjlabsdev/vellum/releases/latest";
/// Diese Signatur muss jede neue Fassung tragen. Die Prüfsumme allein genügt nicht: Wer das Release fälscht, fälscht sie mit.
/// Zugleich ist es die Regel, an der macOS die Freigaben festmacht. `paket.yml` vergleicht sie mit dem Schlüssel bei GitHub.
const SIGNATUR: &str = include_str!("../../mac/Signatur.txt");
const NAME: &str = "Vellum 2.app";
/// Liegt neben der App, weil nur auf demselben Laufwerk getauscht werden kann.
const NEBENAN: &str = ".Vellum-Update";

unsafe extern "C" {
    fn renamex_np(von: *const c_char, nach: *const c_char, art: c_uint) -> c_int;
}
/// `RENAME_SWAP` aus `sys/stdio.h`: Beide Namen tauschen ihren Inhalt, ohne einen Moment dazwischen.
const TAUSCHEN: c_uint = 2;

/// Geprüft und bereit zum Tausch.
#[derive(Clone)]
pub struct Bereit {
    app: PathBuf,
    neu: PathBuf,
    pub version: String,
}

fn rufen(programm: &str, angaben: &[&OsStr]) -> Result<String, String> {
    let r = Command::new(programm).args(angaben).stdin(Stdio::null()).output().map_err(|e| format!("{programm}: {e}"))?;
    if r.status.success() { Ok(String::from_utf8_lossy(&r.stdout).trim().to_string()) } else { Err(String::from_utf8_lossy(&r.stderr).trim().to_string()) }
}

fn app() -> PathBuf {
    PathBuf::from(NSBundle::mainBundle().bundlePath().to_string())
}

/// Arbeitsordner für Auskunft und Abbild.
fn werkstatt(ordner: &Path) -> Result<PathBuf, String> {
    let o = ordner.join("Update");
    dateien::ordner(&o)?;
    Ok(o)
}

pub fn nachsehen(ordner: &Path) -> Result<Fund, String> {
    let datei = werkstatt(ordner)?.join("auskunft.json");
    // „Laden fehlgeschlagen“ passt hier nicht, geladen wird noch nichts.
    let status = holen::laden(AUSKUNFT, &datei, |_| {}).map_err(|f| f.trim_start_matches("Laden fehlgeschlagen: ").to_string())?;
    let r = match status {
        200 => lesen(&fs::read(&datei).map_err(|e| e.to_string())?, REPO, env!("CARGO_PKG_VERSION")),
        // Es gibt noch kein Release.
        404 => Ok(Fund::Nichts),
        403 | 429 => Err("GitHub nimmt gerade keine weiteren Anfragen an. Versuch es in einer Stunde wieder.".into()),
        c => Err(format!("GitHub antwortet mit {c}.")),
    };
    let _ = fs::remove_file(&datei);
    r
}

fn signiert(app: &Path) -> Result<(), String> {
    let regel = format!("-R={SIGNATUR}");
    rufen("/usr/bin/codesign", &["--verify".as_ref(), "--strict".as_ref(), "--deep".as_ref(), regel.as_ref(), app.as_ref()]).map(|_| ())
}

/// Ob die laufende App dieselbe Signatur trägt wie die Fassungen von GitHub. Bei einem eigenen Bau fragt macOS nach dem Tausch neu
/// nach den Freigaben, das soll nicht ungefragt geschehen.
pub fn gleiche_signatur() -> bool {
    signiert(&app()).is_ok()
}

/// Löst das Abbild auch dann, wenn unterwegs etwas scheitert.
struct Abbild(PathBuf);

impl Abbild {
    fn oeffnen(datei: &Path, ort: PathBuf) -> Result<Self, String> {
        dateien::ordner(&ort)?;
        let angaben: [&OsStr; 8] = ["attach".as_ref(), "-readonly".as_ref(), "-nobrowse".as_ref(), "-noautoopen".as_ref(), "-quiet".as_ref(), "-mountpoint".as_ref(), ort.as_ref(), datei.as_ref()];
        rufen("/usr/bin/hdiutil", &angaben).map_err(|e| format!("Das Update ließ sich nicht öffnen. {e}"))?;
        Ok(Self(ort))
    }
}

impl Drop for Abbild {
    fn drop(&mut self) {
        let _ = rufen("/usr/bin/hdiutil", &["detach".as_ref(), "-force".as_ref(), "-quiet".as_ref(), self.0.as_ref()]);
    }
}

/// Lädt, prüft und legt die neue App neben die laufende. `fortschritt` geht von 0 bis 1.
pub fn vorbereiten(f: &Fassung, ordner: &Path, fortschritt: impl Fn(f64)) -> Result<Bereit, String> {
    let app = app();
    let eltern = app.parent().filter(|_| app.extension().is_some_and(|e| e == "app")).ok_or("Vellum läuft nicht als App.")?;
    // Aus dem geladenen Abbild gestartet, liegt die App an einem Ort, an den niemand schreiben kann.
    let fest = || format!("Vellum kann sich in „{}“ nicht erneuern. Leg die App in den Ordner „Programme“ und öffne sie dort.", eltern.display());
    if app.to_string_lossy().contains("/AppTranslocation/") {
        return Err("Leg Vellum in den Ordner „Programme“ und öffne es dort, dann kann es sich erneuern.".into());
    }
    let nebenan = eltern.join(NEBENAN);
    let _ = fs::remove_dir_all(&nebenan);
    dateien::ordner(&nebenan).map_err(|_| fest())?;
    let r = bereitlegen(f, &werkstatt(ordner)?, &nebenan.join(NAME), fortschritt);
    if r.is_err() {
        let _ = fs::remove_dir_all(&nebenan);
    }
    r.map(|()| Bereit { neu: nebenan.join(NAME), app: app.clone(), version: f.version.clone() })
}

fn bereitlegen(f: &Fassung, werkstatt: &Path, neu: &Path, fortschritt: impl Fn(f64)) -> Result<(), String> {
    let dmg = werkstatt.join("Vellum.dmg");
    let status = holen::laden(&f.adresse, &dmg, |n| fortschritt(n as f64 / f.groesse as f64))?;
    fortschritt(1.0);
    let geprueft = || -> Result<(), String> {
        if status != 200 {
            return Err(format!("GitHub antwortet mit {status}."));
        }
        if fs::metadata(&dmg).map_err(|e| e.to_string())?.len() != f.groesse || holen::pruefsumme(&dmg)? != f.summe {
            return Err("Das Update kam beschädigt an. Bitte noch einmal versuchen.".into());
        }
        let abbild = Abbild::oeffnen(&dmg, werkstatt.join("abbild"))?;
        rufen("/usr/bin/ditto", &[abbild.0.join(NAME).as_ref(), neu.as_ref()]).map_err(|e| format!("Das Update ließ sich nicht ablegen. {e}"))?;
        Ok(())
    };
    let r = geprueft();
    let _ = fs::remove_file(&dmg);
    r?;
    // Geprüft wird die Kopie, die später läuft, nicht das Abbild.
    if !fs::symlink_metadata(neu).is_ok_and(|m| m.is_dir()) {
        return Err("Im Update steckt keine App.".into());
    }
    signiert(neu).map_err(|e| format!("Das Update stammt nicht von PJ Labs und wurde verworfen. {e}"))?;
    let angabe = |name: &str| rufen("/usr/bin/plutil", &["-extract".as_ref(), name.as_ref(), "raw".as_ref(), neu.join("Contents/Info.plist").as_ref()]);
    // Die Version steht unter der Signatur. So kann niemand eine alte Fassung als neue ausgeben.
    if angabe("CFBundleShortVersionString")? != f.version {
        return Err("Im Update steckt eine andere Version als angekündigt.".into());
    }
    let braucht = angabe("LSMinimumSystemVersion")?;
    let zahl = |t: &str| t.split('.').map(|z| z.parse::<u32>().unwrap_or(0)).chain([0, 0]).take(2).collect::<Vec<_>>();
    if zahl(&rufen("/usr/bin/sw_vers", &["-productVersion".as_ref()])?) < zahl(&braucht) {
        return Err(format!("Vellum {} braucht macOS {braucht}.", f.version));
    }
    Ok(())
}

impl Bereit {
    fn tauschen(&self) -> Result<(), String> {
        let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(|e| e.to_string());
        let (neu, app) = (c(&self.neu)?, c(&self.app)?);
        // SAFETY: Beide Texte enden mit einer Null und leben bis nach dem Aufruf.
        if unsafe { renamex_np(neu.as_ptr(), app.as_ptr(), TAUSCHEN) } == 0 { Ok(()) } else { Err(format!("Die App ließ sich nicht austauschen, die bisherige läuft weiter. {}", std::io::Error::last_os_error())) }
    }

    /// Tauscht die App und stellt den Neustart bereit. Danach muss sich dieses Programm beenden. Bei einem Fehler ist alles wie vorher.
    pub fn einsetzen(&self, still: bool) -> Result<(), String> {
        self.tauschen()?;
        let mut b = Command::new("/bin/sh");
        b.args(["-c", NEUSTART, "vellum-neustart", &std::process::id().to_string()]);
        // Nach dem Tausch liegt die alte App dort, wo die neue lag.
        b.args([&self.app, &self.neu]).args([&*self.version, if still { "still" } else { "offen" }]);
        for (k, w) in std::env::vars_os().filter(|(k, _)| k == "HOME" || k.as_bytes().starts_with(b"VELLUM_")) {
            let mut angabe = k;
            angabe.push("=");
            angabe.push(w);
            b.arg("--env").arg(angabe);
        }
        // Eigene Gruppe, damit der Helfer das Ende von Vellum überlebt.
        b.env_remove("OPEN").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
        b.spawn().map(|_| ()).map_err(|e| match self.tauschen() {
            Ok(()) => format!("Der Neustart ließ sich nicht vorbereiten. {e}"),
            Err(f) => f,
        })
    }
}

/// Räumt weg, was neben der App liegt. Für die neue App heißt das auch: Sie läuft, der Helfer braucht die alte nicht mehr.
pub fn aufraeumen() {
    if let Some(eltern) = app().parent() {
        let _ = fs::remove_dir_all(eltern.join(NEBENAN));
    }
}
