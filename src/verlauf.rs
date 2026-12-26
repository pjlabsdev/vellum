//! Verschlüsselter Verlauf der Diktate. Aufbau wie in Vellum 1 (AES-256-GCM: Nonce, Text, Prüfwert; darin JSON),
//! aber in einem eigenen Ordner, damit der alte Verlauf unberührt bleibt.
use crate::dateien;
use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, rand_core::RngCore};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Sekunden vom 1.1.1970 bis zum 1.1.2001, dem Nullpunkt der Zeitangaben in Vellum 1.
const APPLE_NULL: f64 = 978_307_200.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eintrag {
    pub id: String,
    pub text: String,
    /// Sekunden seit dem 1.1.2001.
    #[serde(rename = "createdAt")]
    pub zeit: f64,
}

/// Das Diktat hängt an, während die Oberfläche lädt oder löscht. Gleichzeitig ginge ein Eintrag verloren.
static EINER: Mutex<()> = Mutex::new(());

fn allein() -> MutexGuard<'static, ()> {
    EINER.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn jetzt() -> f64 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    unix - APPLE_NULL
}

pub struct Verlauf {
    datei: PathBuf,
    schluessel: PathBuf,
    /// Aufbewahrung in Tagen, 0 heißt unbegrenzt.
    pub tage: u32,
}

impl Verlauf {
    pub fn neu(ordner: &Path, tage: u32) -> Self {
        Self { datei: ordner.join("verlauf.bin"), schluessel: ordner.join("verlauf.key"), tage }
    }

    /// Wann die Datei zuletzt geschrieben wurde; `None`, wenn es sie nicht gibt.
    pub fn geaendert(&self) -> Option<std::time::SystemTime> {
        std::fs::metadata(&self.datei).and_then(|m| m.modified()).ok()
    }

    fn schluessel_lesen(&self) -> Result<Option<Aes256Gcm>, String> {
        match dateien::lesen(&self.schluessel)? {
            None => Ok(None),
            Some(k) if k.len() == 32 => Ok(Some(Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&k)))),
            Some(_) => Err("Der Schlüssel des Verlaufs ist beschädigt.".into()),
        }
    }

    fn behalten(&self, eintraege: &mut Vec<Eintrag>, jetzt: f64) {
        if self.tage > 0 {
            let ab = jetzt - self.tage as f64 * 86_400.0;
            eintraege.retain(|e| e.zeit >= ab);
        }
    }

    pub fn laden(&self, jetzt: f64) -> Result<Vec<Eintrag>, String> {
        let _allein = allein();
        self.lesen(jetzt)
    }

    fn lesen(&self, jetzt: f64) -> Result<Vec<Eintrag>, String> {
        let Some(roh) = dateien::lesen(&self.datei)? else { return Ok(Vec::new()) };
        let chiffre = self.schluessel_lesen()?.ok_or("Der Schlüssel des Verlaufs fehlt.")?;
        if roh.len() < 28 {
            return Err("Der Verlauf ist beschädigt.".into());
        }
        let klar = chiffre.decrypt(Nonce::from_slice(&roh[..12]), &roh[12..]).map_err(|_| "Der Verlauf lässt sich nicht entschlüsseln.")?;
        let mut eintraege: Vec<Eintrag> = serde_json::from_slice(&klar).map_err(|_| "Der Verlauf ist beschädigt.")?;
        let vorher = eintraege.len();
        self.behalten(&mut eintraege, jetzt);
        if eintraege.len() != vorher {
            self.schreiben(&eintraege)?;
        }
        Ok(eintraege)
    }

    fn schreiben(&self, eintraege: &[Eintrag]) -> Result<(), String> {
        let chiffre = match self.schluessel_lesen()? {
            Some(c) => c,
            None => {
                let mut k = [0u8; 32];
                OsRng.fill_bytes(&mut k);
                dateien::schreiben(&self.schluessel, &k)?;
                Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&k))
            }
        };
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let klar = serde_json::to_vec(eintraege).map_err(|e| e.to_string())?;
        let mut aus = nonce.to_vec();
        aus.extend(chiffre.encrypt(&nonce, klar.as_slice()).map_err(|_| "Verschlüsseln fehlgeschlagen")?);
        dateien::schreiben(&self.datei, &aus)
    }

    /// Ein unlesbarer Verlauf wird nie überschrieben: `lesen` scheitert dann vorher.
    pub fn anfuegen(&self, text: &str, jetzt: f64) -> Result<(), String> {
        let _allein = allein();
        let mut alle = self.lesen(jetzt)?;
        alle.push(Eintrag { id: kennung(), text: text.into(), zeit: jetzt });
        self.schreiben(&alle)
    }

    pub fn loeschen(&self, id: &str, jetzt: f64) -> Result<(), String> {
        let _allein = allein();
        let mut alle = self.lesen(jetzt)?;
        alle.retain(|e| e.id != id);
        self.schreiben(&alle)
    }

    /// Stellt einen gelöschten Eintrag an seinen alten Platz zurück.
    pub fn zurueckholen(&self, e: Eintrag, jetzt: f64) -> Result<(), String> {
        let _allein = allein();
        let mut alle = self.lesen(jetzt)?;
        if alle.iter().all(|a| a.id != e.id) {
            alle.insert(alle.partition_point(|a| a.zeit <= e.zeit), e);
        }
        self.schreiben(&alle)
    }

    pub fn alles_loeschen(&self) -> Result<(), String> {
        let _allein = allein();
        for p in [&self.datei, &self.schluessel] {
            match std::fs::remove_file(p) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", p.display())),
                _ => {}
            }
        }
        Ok(())
    }
}

/// Zufällige Kennung in der Schreibweise einer UUID (Version 4).
pub fn kennung() -> String {
    let mut b = [0u8; 16];
    OsRng.fill_bytes(&mut b);
    b[6] = b[6] & 0x0F | 0x40;
    b[8] = b[8] & 0x3F | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02X}")).collect();
    [&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haelt_loescht_und_verfaellt() {
        let o = dateien::testordner("verlauf");
        let v = Verlauf::neu(&o, 30);
        let tag = 86_400.0;
        v.anfuegen("alt", 0.0).unwrap();
        v.anfuegen("Grüße 👋", 20.0 * tag).unwrap();
        assert_eq!(v.laden(20.0 * tag).unwrap().len(), 2);
        let da = v.laden(31.0 * tag).unwrap();
        assert_eq!(da.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(), ["Grüße 👋"]);
        let roh = std::fs::read(o.join("verlauf.bin")).unwrap();
        assert!(!roh.windows(4).any(|w| w == "Grü".as_bytes()));
        v.loeschen(&da[0].id, 31.0 * tag).unwrap();
        assert!(v.laden(31.0 * tag).unwrap().is_empty());
        v.alles_loeschen().unwrap();
        assert!(!o.join("verlauf.bin").exists() && !o.join("verlauf.key").exists());
    }

    #[test]
    fn geloeschtes_kommt_an_seinen_platz_zurueck() {
        let o = dateien::testordner("verlauf-zurueck");
        let v = Verlauf::neu(&o, 0);
        ["a", "b", "c"].iter().zip([1.0, 2.0, 3.0]).for_each(|(t, z)| v.anfuegen(t, z).unwrap());
        let b = v.laden(4.0).unwrap()[1].clone();
        v.loeschen(&b.id, 4.0).unwrap();
        v.zurueckholen(b.clone(), 4.0).unwrap();
        // Ein zweiter Klick verdoppelt nichts.
        v.zurueckholen(b, 4.0).unwrap();
        assert_eq!(v.laden(4.0).unwrap().iter().map(|e| e.text.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
    }

    #[test]
    fn gleichzeitig_geht_nichts_verloren() {
        let o = dateien::testordner("verlauf-zugleich");
        std::thread::scope(|s| {
            for i in 0..4 {
                let o = &o;
                s.spawn(move || (0..10).for_each(|n| Verlauf::neu(o, 0).anfuegen(&format!("{i}/{n}"), 1.0).unwrap()));
            }
        });
        assert_eq!(Verlauf::neu(&o, 0).laden(1.0).unwrap().len(), 40);
    }

    #[test]
    fn unlesbares_bleibt_erhalten() {
        let o = dateien::testordner("verlauf-kaputt");
        let v = Verlauf::neu(&o, 0);
        v.anfuegen("eins", 1.0).unwrap();
        let mut roh = std::fs::read(o.join("verlauf.bin")).unwrap();
        *roh.last_mut().unwrap() ^= 1;
        std::fs::write(o.join("verlauf.bin"), &roh).unwrap();
        assert!(v.anfuegen("zwei", 2.0).is_err());
        assert_eq!(std::fs::read(o.join("verlauf.bin")).unwrap(), roh);
        std::fs::remove_file(o.join("verlauf.key")).unwrap();
        assert!(v.anfuegen("drei", 3.0).is_err());
        assert_eq!(std::fs::read(o.join("verlauf.bin")).unwrap(), roh);
    }
}
