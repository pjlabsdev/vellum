//! Das Ende eines Diktats: den genauen Text holen, einsetzen und merken.
use super::super::genau::Zuhoeren;
use super::{Arbeiter, Befehl, MINDESTENS, ZURUECK_IM_WEB, Zustand, aufbereiten, ausfuehren, genauer};
use crate::abschluss;
use crate::anhang::ergaenzt;
use crate::leistung::{self, Bilanz};
use crate::live::{Sitzung, Zielfeld};
use crate::mitschrift::Mitschrift;
use crate::stille;
use crate::verlauf::{Verlauf, jetzt};
use std::time::{Duration, Instant};

/// So lange darf das genaue Modell nach dem Ende noch brauchen, etwa wenn es erst geladen wird. Danach bleibt der schnelle Text. Der steht
/// schon da, und so lange dreht sich die Pille.
const GEDULD: Duration = Duration::from_secs(2);
/// So lange wartet das Ende auf den genauen Text allein. Das meiste steht ja schon mitgeschrieben da; mit dem schnellen Modell noch einmal
/// zu hören, hielte den genauen nur auf. So kam er bei einem Diktat von 11,6 s erst nach 424 ms, während nebenher ein Genom gerechnet wurde.
const GLEICH: Duration = Duration::from_millis(500);

impl Arbeiter {
    /// Der genaue Text, falls er gleich da ist. Das schnelle Modell hört den Schluss dann gar nicht mehr: Beide teilen sich die Neural
    /// Engine, und sein Text stünde nur für einen Augenblick da.
    fn gleich_genau(&mut self, m: &Mitschrift, samples: &[f32], zuhoeren: &mut Option<Zuhoeren>) -> Option<String> {
        let (z, entwurf) = (zuhoeren.as_mut()?, m.text());
        if entwurf.is_empty() || z.steckt() {
            return None;
        }
        z.rest(samples, &entwurf);
        let genau = z.fertig(GLEICH)?;
        if std::env::var_os("VELLUM_ZEITEN").is_some() {
            let n = |t: &str| t.split_whitespace().count();
            eprintln!("genau: {:?}, fest bis {:.1} s", genau.as_ref().map(|g| (n(&entwurf), n(g), abschluss::waehlen(&entwurf, g, m.ungehoert(samples.len())))), m.bis() as f64 / 16_000.0);
        }
        // Ob gut oder verworfen, mehr kommt nicht.
        *zuhoeren = None;
        genauer(&self.e, &entwurf, aufbereiten(&self.e, &genau.ok()?), m.ungehoert(samples.len()))
    }

    pub(super) fn abschliessen(&mut self, samples: Vec<f32>, mut m: Mitschrift, mut sitzung: Option<Sitzung<Box<dyn Zielfeld>>>, web: bool, mut zuhoeren: Option<Zuhoeren>) {
        self.zeigen(|l| (l.zustand, l.ton) = (Zustand::Erkennt, None));
        let mut anhang = self.anhang.take();
        let uhr = Instant::now();
        let ms = || uhr.elapsed().as_secs_f64() * 1000.0;
        let kurz = samples.len() < MINDESTENS;
        let genau = if kurz { None } else { self.gleich_genau(&m, &samples, &mut zuhoeren) };
        let gleich = genau.is_some();
        let text = match genau {
            Some(t) => Ok(t),
            None if kurz => Ok(String::new()),
            None => self.erkennen(&mut m, &samples).map(|_| m.am_ende()),
        };
        let erkannt = ms();
        let text = match text {
            Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
            r => {
                if let Some(s) = sitzung.as_mut() {
                    let _ = s.zuruecknehmen();
                }
                return self.fertig(|l| {
                    l.text.clear();
                    l.hinweis = Some(r.err().map_or("Keine Sprache erkannt.".into(), |e| format!("Erkennung fehlgeschlagen: {e}")));
                });
            }
        };
        // Verglichen wird das Gehörte, geschrieben das Ausgeführte.
        let mut fertig = ausfuehren(&self.e, &text, false);
        let aufwand = sitzung.as_ref().map_or(0, |s| s.aufwand(&fertig));
        // Ließ sich nur die Stelle nicht markieren, lohnt ein zweiter Versuch.
        let mut eingefuegt = sitzung.as_mut().is_some_and(|s| s.setzen(&fertig).is_ok() || !s.beendet() && s.setzen(&fertig).is_ok()) || self.weitertippen(&mut sitzung, web, &fertig);
        let mut abweichend = false;
        if !eingefuegt && let Some(s) = sitzung.as_mut().filter(|s| !s.beendet()) {
            // Dann kommt wenigstens dazu, was hinten noch fehlt.
            let ganz = ergaenzt(s.eigenes(), &fertig);
            eingefuegt = s.setzen(&ganz).is_ok();
            abweichend = eingefuegt;
        }
        let drin = ms();
        let genau = zuhoeren.and_then(|mut z| {
            z.rest(&samples, &text);
            self.zeigen(|l| l.text = fertig.clone());
            self.abwarten(z)
        });
        if let Some(genau) = genau.and_then(|g| genauer(&self.e, &text, aufbereiten(&self.e, &g), m.ungehoert(samples.len()))).filter(|g| *g != text) {
            fertig = ausfuehren(&self.e, &genau, false);
            // Hat inzwischen jemand weitergeschrieben, lässt die Sitzung das Feld in Ruhe.
            if let Some(s) = sitzung.as_mut().filter(|s| eingefuegt && !(web && s.aufwand(&fertig) > ZURUECK_IM_WEB)) {
                abweichend &= s.setzen(&fertig).is_err();
            }
        }
        // „Lösch das“ nach dem einzigen Satz, oder nur ein „ähm“: Dann steht alles wieder wie vor dem Diktat.
        if fertig.trim().is_empty() && !fertig.contains('\n') {
            let steht = anhang.is_some_and(|a| a.hat_text()) || sitzung.is_some_and(|mut s| s.zuruecknehmen().is_err());
            return self.fertig(|l| {
                l.text.clear();
                l.hinweis = Some(if steht { "Gelöscht. Der bisherige Text steht noch im Zielfeld." } else { "Von diesem Diktat bleibt nichts übrig." }.into());
            });
        }
        if let Some(a) = anhang.as_mut() {
            eingefuegt = a.fertig(&fertig).is_ok();
            abweichend = eingefuegt && !a.gleicht(&fertig);
        }
        if std::env::var_os("VELLUM_ZEITEN").is_some() {
            let s = samples.len() as f64 / 16_000.0;
            let still = stille::still_am_ende(&samples) as f64 / 16.0;
            eprintln!("{s:.1} s Ton, davon am Ende {still:.0} ms still: erkannt {erkannt:.0} ms (gleich genau: {gleich}), im Feld {drin:.0} ms ({aufwand} Zeichen zurück, Web {web}), fertig {:.0} ms", ms());
        }
        let unklar = sitzung.as_ref().is_some_and(|s| s.unbestaetigt());
        let gemerkt = if self.e.verlauf && !fertig.trim().is_empty() { Verlauf::neu(&self.ordner, self.e.aufbewahrung).anfuegen(fertig.trim(), jetzt()) } else { Ok(()) };
        let merken = self.e.verlauf;
        let verbrauch = leistung::verbrauch().zip(self.davor).map(|(jetzt, davor)| jetzt.seit(davor));
        let bilanz = Bilanz { ton: samples.len() as f64 / 16_000.0, fertig_ms: ms(), verbrauch };
        self.fertig(|l| {
            l.text = fertig;
            l.erledigt = eingefuegt && !unklar && !abweichend;
            (l.erkennung_ms, l.bilanz) = (Some(erkannt), Some(bilanz));
            l.nicht_eingefuegt = !eingefuegt;
            if unklar {
                l.hinweis = Some("Ob der Text im Zielfeld ankam, ließ sich nicht prüfen. Hier steht er vollständig.".into());
            } else if abweichend {
                l.hinweis = Some("In dieser App kann Vellum nichts mehr ändern, was schon dasteht. Hier steht der verbesserte Text.".into());
            } else if !eingefuegt && l.hinweis.is_none() {
                l.hinweis = Some("Der Text wurde nicht eingefügt und lässt sich hier kopieren.".into());
            } else if let Err(e) = gemerkt {
                l.hinweis = Some(e);
            }
            // Nicht oder nicht sicher Eingefügtes wartet noch aufs Kopieren, sonst wäre es verloren.
            if !merken && l.erledigt {
                l.vergessen();
            }
        });
    }

    /// Wartet auf das genaue Modell. Escape oder ein neues Diktat beenden das Warten; der schnelle Text steht ja schon da.
    fn abwarten(&mut self, z: Zuhoeren) -> Option<String> {
        let bis = Instant::now() + GEDULD;
        while Instant::now() < bis && !z.steckt() {
            if let Some(r) = z.fertig(Duration::from_millis(15)) {
                return r.ok();
            }
            match self.kommt.try_recv() {
                Ok(b @ Befehl::Start) => {
                    self.vorgemerkt = Some(b);
                    return None;
                }
                Ok(Befehl::Abbruch) => return None,
                Ok(Befehl::Neu(e)) => self.e = *e,
                Ok(Befehl::Laden) => self.vorgemerkt = Some(Befehl::Laden),
                Ok(Befehl::Stopp) | Err(_) => {}
            }
        }
        None
    }
}
