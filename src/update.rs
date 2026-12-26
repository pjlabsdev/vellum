//! Neue Fassungen erkennen: Versionen vergleichen und die Auskunft von GitHub lesen. Laden, Prüfen und Tauschen stehen in `mac/tausch.rs`.
use serde::Deserialize;

/// So heißt die Datei an jedem Release, siehe `.github/workflows/paket.yml`.
const PAKET: &str = "Vellum.dmg";
/// Größer ist kein Vellum; die Modelle stecken nicht darin.
const HOECHSTENS: u64 = 500 << 20;
/// So viele Zeichen des Textes zum Release kommen höchstens in das Fenster.
const NOTIZEN: usize = 8_000;

/// „v2.8.0“ oder „2.8.0“. Alles andere ist keine Version von Vellum.
pub fn version(t: &str) -> Option<[u32; 3]> {
    let mut teile = t.strip_prefix('v').unwrap_or(t).split('.').map(|z| z.bytes().all(|b| b.is_ascii_digit()).then(|| z.parse().ok()).flatten());
    let v = [teile.next()??, teile.next()??, teile.next()??];
    teile.next().is_none().then_some(v)
}

/// Ob `neu` nach `alt` kommt. Unlesbares ist nie neuer.
pub fn neuer(neu: &str, alt: &str) -> bool {
    matches!((version(neu), version(alt)), (Some(n), Some(a)) if n > a)
}

/// Ein Release, das sich laden lässt.
#[derive(Clone, Debug, PartialEq)]
pub struct Fassung {
    /// Ohne das „v“ des Tags.
    pub version: String,
    pub adresse: String,
    pub groesse: u64,
    pub summe: String,
    /// Was zum Release geschrieben steht.
    pub notizen: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fund {
    /// Es gibt kein Release oder kein neueres.
    Nichts,
    /// Veröffentlicht, aber GitHub baut die App noch.
    Kommt(String),
    Neu(Fassung),
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Anhang>,
}

#[derive(Deserialize)]
struct Anhang {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
}

/// Liest die Antwort auf `releases/latest`. `jetzt` ist die laufende Version.
pub fn lesen(antwort: &[u8], repo: &str, jetzt: &str) -> Result<Fund, String> {
    let r: Release = serde_json::from_slice(antwort).map_err(|_| "Die Antwort von GitHub ist unlesbar.")?;
    if !neuer(&r.tag_name, jetzt) {
        return Ok(Fund::Nichts);
    }
    let version = r.tag_name.trim_start_matches('v').to_string();
    let summe = |a: &Anhang| a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).filter(|s| s.len() == 64).map(str::to_lowercase);
    let da = r.assets.iter().filter(|a| a.name == PAKET && a.state == "uploaded" && (1..=HOECHSTENS).contains(&a.size)).find_map(|a| Some((a.size, summe(a)?)));
    Ok(match da {
        None => Fund::Kommt(version),
        // Der Tag besteht nur aus Ziffern und Punkten, die Adresse führt also immer in dieses Repository.
        Some((groesse, summe)) => Fund::Neu(Fassung { version, adresse: format!("https://github.com/{repo}/releases/download/{}/{PAKET}", r.tag_name), groesse, summe, notizen: r.body.unwrap_or_default().chars().take(NOTIZEN).collect() }),
    })
}

/// Wie weit ein Update ist, für die Anzeige.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Update {
    #[default]
    Ruhe,
    Sucht,
    /// Gesucht, nichts Neueres gefunden.
    Aktuell,
    /// Die Suche selbst ging schief, etwa ohne Netz.
    OhneAntwort(String),
    /// Das Release gibt es, die App dazu noch nicht.
    Kommt(String),
    /// Wartet auf den Klick. Dazu ein Satz, was er bewirkt.
    Neu(String, String),
    /// Anteil von 0 bis 1. Bei 1 ist alles da und wird geprüft.
    Laedt(String, f64),
    /// Geprüft und bereitgelegt, wartet auf den Klick zum Neustart.
    Bereit(String),
    /// Der Klick ist da, aber ein Diktat oder ein Download läuft noch.
    Wartet(String),
    /// Diese Fassung läuft seit dem Neustart.
    Erneuert,
    Fehler(String),
}

/// Wartet auf das Ende der alten App, startet die neue und kehrt zur alten zurück, falls die neue nicht läuft.
/// Die neue App bestätigt sich, indem sie die beiseitegelegte alte löscht (`ALT`).
/// Aufruf: PID APP ALT VERSION ART [Angaben für `open` …]
pub const NEUSTART: &str = r#"
pid=$1 app=$2 alt=$3 version=$4 art=$5
shift 5
while kill -0 "$pid" 2>/dev/null; do sleep 0.1; done
starten() {
  for i in 1 2 3 4 5; do "${OPEN:-/usr/bin/open}" "$@" && return 0; sleep 1; done
  return 1
}
laeuft() { /bin/ps -axo command= | /usr/bin/awk -v p="$app/Contents/MacOS/" 'index($0, p) == 1 { da = 1 } END { exit !da }'; }
if [ "$art" = still ]; then vorn=-g; else vorn=-F; fi
if starten "$vorn" "$@" "$app" --args --nach-update "$art"; then
  n=0
  while [ -e "$alt" ] && [ $n -lt 240 ]; do
    sleep 0.5; n=$((n + 1))
    if [ $n -ge 30 ] && ! laeuft; then break; fi
  done
  if [ ! -e "$alt" ] || laeuft; then exit 0; fi
fi
mv "$app" "$alt.defekt" && mv "$alt" "$app" && starten "$vorn" "$@" "$app" --args --update-gescheitert "$version"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versionen() {
        assert_eq!(version("v2.10.3"), Some([2, 10, 3]));
        for t in ["", "2", "2.1", "2.1.0.1", "v2.1.0-beta", "2.+1.0", "2..0", "2.1.x", "../2.1.0", "2.1.99999999999"] {
            assert_eq!(version(t), None, "{t}");
        }
        assert!(neuer("v2.10.0", "2.9.9") && neuer("3.0.0", "2.99.99"));
        assert!(!neuer("2.7.2", "2.7.2") && !neuer("2.7.1", "2.7.2") && !neuer("unsinn", "2.7.2"));
    }

    #[test]
    fn auskunft_von_github() {
        let s = "AB".repeat(32);
        let antwort = |tag: &str, name: &str, state: &str, digest: &str| format!(r#"{{"tag_name":"{tag}","body":"- Neu","html_url":"x","assets":[{{"name":"SHA256SUMS.txt","state":"uploaded","size":77,"digest":null}},{{"name":"{name}","state":"{state}","size":1500000,"digest":{digest}}}]}}"#);
        let fund = |t: &str| lesen(t.as_bytes(), "a/b", "2.7.2").unwrap();
        let gut = format!("\"sha256:{s}\"");
        let neu = Fassung { version: "2.8.0".into(), adresse: "https://github.com/a/b/releases/download/v2.8.0/Vellum.dmg".into(), groesse: 1_500_000, summe: s.to_lowercase(), notizen: "- Neu".into() };
        assert_eq!(fund(&antwort("v2.8.0", PAKET, "uploaded", &gut)), Fund::Neu(neu));
        for alt in ["v2.7.2", "v2.7.1", "nightly", "v2.8.0/../../x"] {
            assert_eq!(fund(&antwort(alt, PAKET, "uploaded", &gut)), Fund::Nichts);
        }
        // Noch nicht angehängt, noch nicht fertig hochgeladen, ohne Prüfsumme.
        for t in [antwort("v2.8.0", "Quelle.zip", "uploaded", &gut), antwort("v2.8.0", PAKET, "starter", &gut), antwort("v2.8.0", PAKET, "uploaded", "null"), r#"{"tag_name":"v2.8.0"}"#.into()] {
            assert_eq!(fund(&t), Fund::Kommt("2.8.0".into()));
        }
        assert!(lesen(b"<html>", "a/b", "2.7.2").is_err());
    }

    /// Spielt den Neustart mit gedachten Apps durch: Ordner statt Programmen und ein eigenes `open`.
    #[cfg(unix)]
    #[test]
    fn neustart_und_rueckkehr() {
        use std::os::unix::fs::PermissionsExt;
        for (gut, erwartet) in [(true, "neu"), (false, "alt")] {
            let o = crate::dateien::testordner(&format!("neustart {gut}"));
            let (app, alt, open) = (o.join("Vellum 2.app"), o.join("beiseite"), o.join("open"));
            for (p, was) in [(&app, "neu"), (&alt, "alt")] {
                std::fs::create_dir(p).unwrap();
                std::fs::write(p.join("wer"), was).unwrap();
            }
            // Die gute neue App räumt die alte weg, die schlechte startet nicht.
            let tat = if gut { "rm -r \"$ALT\"" } else { "case \"$*\" in *nach-update*) exit 1 ;; esac" };
            std::fs::write(&open, format!("#!/bin/sh\necho \"$*\" >> \"$PROTOKOLL\"\n{tat}\n")).unwrap();
            std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
            let mut fertig = std::process::Command::new("true").spawn().unwrap();
            fertig.wait().unwrap();
            let mut r = std::process::Command::new("/bin/sh");
            r.args(["-c", NEUSTART, "vellum-neustart", &fertig.id().to_string()]).args([&app, &alt]).args(["2.8.0", "still", "--env", "A=b c"]);
            let ok = r.env("OPEN", &open).env("ALT", &alt).env("PROTOKOLL", o.join("protokoll")).status().unwrap();
            assert!(ok.success());
            assert_eq!(std::fs::read_to_string(app.join("wer")).unwrap(), erwartet);
            assert!(!alt.exists());
            let p = std::fs::read_to_string(o.join("protokoll")).unwrap();
            let letzte = p.lines().last().unwrap();
            assert!(letzte.starts_with("-g --env A=b c ") && letzte.ends_with(if gut { "--nach-update still" } else { "--update-gescheitert 2.8.0" }), "{p}");
            std::fs::remove_dir_all(&o).unwrap();
        }
    }
}
