//! Hört das Diktat mit Cohere Transcribe 2 noch einmal, auf einem eigenen Faden und auf der Neural Engine. Damit am Ende nur
//! der Schluss fehlt, hört es volle Stücke schon während der Aufnahme und in jeder Sprechpause alles bis dahin. Dazwischen hört es mitten im
//! Satz mit, für den Live-Text. Der Text des schnellen Modells oder der eigene von eben dient ihm als Entwurf, das spart die meisten
//! Durchgänge beim Schreiben.
use crate::cohere::STUECK;
use crate::cohere_gross::{CohereGross, FENSTER};
use crate::leistung::GENAU;
use crate::schnitt::teilen;
use crate::sprache::Sprache;
use crate::stichworte::Stichwort;
use crate::stille;
use crate::takt::{ANFANG, ATEMPAUSE, EILIG, LUFT, MITTEN, MUSSE, STEHT};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

pub const TEILE: [&str; 4] = ["CohereEncoder.mlmodelc", "CohereCrossKV.mlmodelc", "CohereDecoderStep.mlmodelc", "tokenizer.json"];
/// Nach dieser Pause gibt Vellum das Modell frei, denn geladen belegt es 2,4 GB. Neu geladen ist es in unter 1 s, während das nächste
/// Diktat schon läuft; nur beim allerersten Mal richtet macOS es minutenlang ein.
const BEHALTEN: Duration = Duration::from_secs(60);
/// Ist das geladene Fenster zu diesem Teil gefüllt, kommt das nächste. Das dauert unter 1 s. Früher hieße, dass ein Diktat, das gerade noch
/// gepasst hätte, im größeren und langsameren Fenster gehört wird. Stattdessen in Stücken von 10 s zu hören, wäre schneller, macht aber mehr
/// Fehler, weil der Zusammenhang fehlt: 3,86 statt 3,01 % auf den 363 Aufnahmen des Entwicklungssatzes.
const VOLL: f64 = 0.9;

/// Arbeitet das Modell so lange an einem einzigen Auftrag, lädt macOS es gerade ungewöhnlich langsam oder richtet es doch neu ein. Am
/// 25.12. dauerte das bei einem Diktat 86 s statt einer halben. Darauf zu warten, lohnt nicht.
const STECKT: Duration = Duration::from_millis(1500);

/// Seit wann das Modell am laufenden Auftrag arbeitet.
#[derive(Clone, Default)]
struct Arbeit(Arc<Mutex<Option<Instant>>>);

impl Arbeit {
    fn setzen(&self, seit: Option<Instant>) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = seit;
    }

    fn steckt(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|s| s.elapsed() > STECKT)
    }
}

type Antwort = Result<String, String>;

enum Auftrag {
    Hoeren(Stueck),
    /// Das Modell für Aufnahmen dieser Längen bereithalten.
    Bereit(&'static [usize]),
}

struct Stueck {
    ton: Vec<f32>,
    entwurf: String,
    sprache: Sprache,
    stichworte: Arc<[Stichwort]>,
    an: Sender<Antwort>,
    /// Gesetzt, wenn die Antwort niemanden mehr interessiert, bevor sie an der Reihe ist.
    hinfaellig: Arc<AtomicBool>,
}

struct Offen {
    antwort: Receiver<Antwort>,
    hinfaellig: Arc<AtomicBool>,
}

impl Drop for Offen {
    fn drop(&mut self) {
        self.hinfaellig.store(true, Ordering::Relaxed);
    }
}

pub struct Genau {
    ordner: PathBuf,
    los: Sender<Auftrag>,
    /// macOS richtet das Modell gerade ein, das dauert Minuten. So lange hörte es kein Diktat rechtzeitig zu Ende.
    richtet_ein: Arc<AtomicBool>,
    arbeit: Arbeit,
}

pub fn da(ordner: &Path) -> bool {
    crate::dateien::modell_vollstaendig(ordner, &TEILE)
}

impl Genau {
    pub fn starten(ordner: PathBuf) -> Result<Self, String> {
        let (los, kommt) = channel();
        let (wo, richtet_ein) = (ordner.clone(), Arc::<AtomicBool>::default());
        let (r, arbeit) = (richtet_ein.clone(), Arbeit::default());
        let a = arbeit.clone();
        std::thread::Builder::new().name("genau".into()).spawn(move || laufen(&kommt, &wo, &r, &a)).map_err(|e| e.to_string())?;
        Ok(Self { ordner, los, richtet_ein, arbeit })
    }

    /// Lädt alle Fenster im Hintergrund, eines nach dem anderen. Beim ersten Mal nach der Installation richtet macOS sie dabei ein, das dauert
    /// Minuten. Danach ist es bei jedem Start unnötig und belegte nur für eine gute Minute bis zu 3 GB.
    pub fn vorbereiten(&self) {
        if da(&self.ordner) && !eingerichtet(&self.ordner) && !self.richtet_ein.swap(true, Ordering::Relaxed) {
            let _ = self.los.send(Auftrag::Bereit(&FENSTER));
        }
    }

    /// Lädt es in der Ruhe einmal, falls macOS es gelöscht hat: alle Fenster oder nur das kleinste.
    pub fn auffrischen(&self, alle: bool) {
        if !da(&self.ordner) || self.richtet_ein() {
            return;
        }
        if alle {
            self.richtet_ein.store(true, Ordering::Relaxed);
        }
        let _ = self.los.send(Auftrag::Bereit(if alle { &FENSTER } else { &FENSTER[..1] }));
    }

    pub fn richtet_ein(&self) -> bool {
        self.richtet_ein.load(Ordering::Relaxed) || self.arbeit.steckt()
    }

    /// Beginnt ein Diktat; `None`, wenn das Modell nicht auf der Platte liegt oder macOS es erst einrichtet. Dann bleibt es beim schnellen
    /// Text. Darauf zu warten, hielte jedes Diktat nach einem Update sechs Sekunden auf und brächte doch nichts.
    pub fn zuhoeren(&self, sprache: Sprache, stichworte: Arc<[Stichwort]>) -> Option<Zuhoeren> {
        (da(&self.ordner) && !self.richtet_ein()).then(|| {
            let _ = self.los.send(Auftrag::Bereit(&FENSTER[..1]));
            Zuhoeren { los: self.los.clone(), arbeit: self.arbeit.clone(), sprache, stichworte, ab: 0, fenster: 0, offen: Vec::new(), texte: RefCell::default(), vorgehoert: None, mitten: None, zuletzt: 0, eigener: String::new(), staende: 0, alles: false }
        })
    }
}

/// Wie lange das genaue Modell zuletzt rechnete, in Werten zu 16 kHz. Musste es dabei erst laden, zählt das nicht mit.
fn dauer() -> usize {
    (GENAU.lage().ms.unwrap_or(0.0).min(400.0) * 16.0) as usize
}

/// Wofür macOS die Fenster eingerichtet hat: Es fängt bei einem neuen Programm und einem neuen System von vorn an.
fn umgebung() -> Option<String> {
    let programm = std::fs::metadata(std::env::current_exe().ok()?).and_then(|m| m.modified()).ok()?;
    let system = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").ok()?;
    Some(format!("{programm:?}\n{system}"))
}

fn eingerichtet(ordner: &Path) -> bool {
    // Räumt jemand die Caches auf, ist auch das Eingerichtete weg.
    let cache = std::env::var_os("HOME").is_some_and(|h| Path::new(&h).join("Library/Caches/de.pjlabs.vellum2/com.apple.e5rt.e5bundlecache").exists());
    cache && umgebung().is_some_and(|u| std::fs::read_to_string(ordner.join("eingerichtet")).is_ok_and(|e| e == u))
}

/// Ein laufendes Diktat aus Sicht des genauen Modells.
pub struct Zuhoeren {
    los: Sender<Auftrag>,
    arbeit: Arbeit,
    sprache: Sprache,
    /// Wörter, die vorkommen könnten.
    pub stichworte: Arc<[Stichwort]>,
    ab: usize,
    /// Welches aus `FENSTER` zuletzt bestellt wurde.
    fenster: usize,
    offen: Vec<Offen>,
    texte: RefCell<Vec<String>>,
    vorgehoert: Option<Vorgehoert>,
    mitten: Option<Mitten>,
    /// Bis wohin das genaue Modell zuletzt gehört hat.
    zuletzt: usize,
    /// Der letzte Stand dieses Stücks, Entwurf für den nächsten.
    eigener: String,
    /// So viele Stände mitten im Satz gab es schon.
    staende: usize,
    /// Der Rest nach dem Ende ist schon bestellt.
    alles: bool,
}

/// Der offene Rest, in einer Sprechpause schon einmal gehört.
struct Vorgehoert {
    bis: usize,
    pegel: f32,
    offen: Offen,
    text: Option<Antwort>,
    /// Der Text ist als der einer Pause weitergegeben.
    gemeldet: bool,
}

/// Ein Stand mitten im Satz.
struct Mitten {
    bis: usize,
    offen: Offen,
}

impl Vorgehoert {
    /// Holt die Antwort ab. Ist sie eben erst gekommen?
    fn abholen(&mut self) -> bool {
        self.text.is_none() && {
            self.text = self.offen.antwort.try_recv().ok();
            self.text.is_some()
        }
    }

    fn gilt(&self, samples: &[f32]) -> bool {
        stille::weiter_still(&samples[self.bis..], self.pegel)
    }
}

impl Zuhoeren {
    /// Hört, was schon feststeht: volle Stücke und in einer Sprechpause alles bis dahin. `samples` ist immer die ganze
    /// Aufnahme bis jetzt, `entwurf` der schnelle Text dazu.
    pub fn vorab(&mut self, samples: &[f32], entwurf: &str) {
        self.volle(samples, entwurf);
        let offen = (samples.len() - self.ab) as f64;
        let passt = FENSTER.iter().position(|&f| offen < f as f64 * VOLL).unwrap_or(FENSTER.len() - 1);
        if passt != self.fenster {
            self.fenster = passt;
            let _ = self.los.send(Auftrag::Bereit(&FENSTER[passt..=passt]));
        }
        if self.vorgehoert.as_ref().is_some_and(|v| !v.gilt(samples)) {
            self.vorgehoert = None;
        }
        // Bei schnellem Reden mit vielen kleinen Pausen genügt jede zweite oder dritte, sonst hörte es ständig alles von vorn.
        let pause = if samples.len() >= self.zuletzt + dauer() * ATEMPAUSE { stille::VERDACHT } else { STEHT };
        if self.vorgehoert.is_none() && let Some(pegel) = stille::pause(&samples[self.ab..], pause) {
            self.mitten = None;
            self.zuletzt = samples.len();
            self.vorgehoert = Some(Vorgehoert { bis: samples.len(), pegel, offen: self.schicken(&stille::verlaengert(&samples[self.ab..]), entwurf), text: None, gemeldet: false });
        }
    }

    /// Hört mitten im Satz mit, sobald genug dazukam und nichts Wichtigeres ansteht.
    /// `eilig`: Der schnelle Text passt nicht mehr an den genauen, bis zum nächsten Stand steht die Anzeige still.
    pub fn mitten(&mut self, samples: &[f32], entwurf: &str, eilig: bool) {
        let ton = &samples[self.ab..];
        let frei = self.vorgehoert.is_none() && self.mitten.is_none() && samples.len() >= self.zuletzt + self.abstand(eilig);
        // Beginnt gerade eine Pause, hört `vorab` gleich alles bis dahin.
        if frei && stille::gesprochen(ton) && stille::pause(ton, stille::VERDACHT).is_none() {
            let entwurf = if self.eigener.is_empty() { entwurf } else { &self.eigener };
            self.mitten = Some(Mitten { bis: samples.len(), offen: self.schicken(ton, entwurf) });
        }
    }

    /// Der Stand mitten im Satz, wenn er da ist: wie weit er reicht und der ganze Text bis dahin. Eine Pause auf Verdacht zählt vorerst dazu.
    pub fn mitgehoert(&mut self) -> Option<(usize, String)> {
        if let Some(v) = self.vorgehoert.as_mut().filter(|v| !v.gemeldet) {
            let (neu, bis, text) = (v.abholen(), v.bis, v.text.clone());
            return self.samt_davor(&text.filter(|_| neu)?.ok()?).map(|t| (bis, t));
        }
        let m = self.mitten.as_ref()?;
        let antwort = match m.offen.antwort.try_recv() {
            Err(TryRecvError::Empty) => return None,
            a => a.ok().and_then(Result::ok),
        };
        let bis = m.bis;
        self.zuletzt = bis;
        self.mitten = None;
        self.staende += 1;
        self.eigener = antwort?;
        Some((bis, self.samt_davor(&self.eigener)?))
    }

    /// Wie weit der nächste Stand mitten im Satz vom vorigen entfernt ist.
    fn abstand(&self, eilig: bool) -> usize {
        // Zwei Stände braucht `Stabil::genau`, bis die ersten Wörter dastehen.
        if self.staende < 2 || self.eigener.is_empty() {
            ANFANG.max(dauer() * LUFT)
        } else if eilig {
            EILIG.max(dauer() * LUFT)
        } else {
            MITTEN.max(dauer() * MUSSE)
        }
    }

    /// Steht ein Stand mitten im Satz noch aus?
    pub fn hoert_mit(&self) -> bool {
        self.mitten.is_some() || self.wartet()
    }

    /// In einer Pause: Ist die Antwort für alles bis dahin da? Dann wie weit sie reicht und der ganze Text, je Pause einmal. Auf bloßen
    /// Verdacht hin kommt noch nichts, sonst stünde mitten im Satz kurz ein Punkt.
    pub fn in_der_pause(&mut self, laenge: usize) -> Option<(usize, String)> {
        let v = self.vorgehoert.as_mut().filter(|v| !v.gemeldet && laenge >= v.bis + stille::PAUSE - stille::VERDACHT)?;
        v.abholen();
        let (bis, neu) = (v.bis, v.text.clone()?);
        v.gemeldet = true;
        Some((bis, self.samt_davor(&neu.ok()?)?))
    }

    /// `neu` hinter allen vollen Stücken davor; `None`, solange davon eines fehlt.
    fn samt_davor(&self, neu: &str) -> Option<String> {
        let davor = self.fertig(Duration::ZERO)?.ok()?;
        Some(format!("{davor} {}", neu.trim()).trim().to_string())
    }

    /// Wird gerade eine Pause gehört, deren Antwort noch aussteht?
    pub fn wartet(&self) -> bool {
        self.vorgehoert.as_ref().is_some_and(|v| v.text.is_none())
    }

    /// Kommt in absehbarer Zeit keine Antwort?
    pub fn steckt(&self) -> bool {
        self.arbeit.steckt()
    }

    /// Nach dem Ende der Aufnahme: der Rest, wenn er nicht schon vorgehört ist.
    pub fn rest(&mut self, samples: &[f32], entwurf: &str) {
        if std::mem::replace(&mut self.alles, true) {
            return;
        }
        self.volle(samples, entwurf);
        self.mitten = None;
        let entwurf = if self.eigener.is_empty() { entwurf } else { &self.eigener };
        let offen = match self.vorgehoert.take().filter(|v| v.gilt(samples)) {
            Some(Vorgehoert { text: Some(t), .. }) => {
                let (an, antwort) = channel();
                let _ = an.send(t);
                Offen { antwort, hinfaellig: Arc::default() }
            }
            Some(v) => v.offen,
            None => self.schicken(&samples[self.ab..], entwurf),
        };
        self.offen.push(offen);
    }

    fn volle(&mut self, samples: &[f32], entwurf: &str) {
        let ab = self.ab;
        let teile = teilen(&samples[ab..], STUECK);
        for t in &teile[..teile.len() - 1] {
            (self.vorgehoert, self.mitten, self.eigener) = (None, None, String::new());
            let offen = self.schicken(&samples[ab + t.start..ab + t.end], entwurf);
            self.offen.push(offen);
            self.ab = ab + t.end;
        }
    }

    fn schicken(&self, ton: &[f32], entwurf: &str) -> Offen {
        let (an, antwort) = channel();
        let hinfaellig = Arc::<AtomicBool>::default();
        let _ = self.los.send(Auftrag::Hoeren(Stueck { ton: ton.to_vec(), entwurf: entwurf.into(), sprache: self.sprache, stichworte: self.stichworte.clone(), an, hinfaellig: hinfaellig.clone() }));
        Offen { antwort, hinfaellig }
    }

    /// Der ganze Text, sobald alle Stücke da sind; `None`, wenn es länger dauert als `warten`.
    pub fn fertig(&self, warten: Duration) -> Option<Antwort> {
        let mut texte = self.texte.borrow_mut();
        while let Some(r) = self.offen.get(texte.len()) {
            match r.antwort.recv_timeout(warten) {
                Ok(Ok(t)) => texte.push(t),
                Ok(Err(e)) => return Some(Err(e)),
                Err(RecvTimeoutError::Timeout) => return None,
                Err(RecvTimeoutError::Disconnected) => return Some(Err("Das genaue Modell antwortet nicht.".into())),
            }
        }
        let texte: Vec<&str> = texte.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
        Some(Ok(texte.join(" ")))
    }
}

fn laufen(kommt: &Receiver<Auftrag>, ordner: &Path, richtet_ein: &AtomicBool, arbeit: &Arbeit) {
    crate::vorrang::nehmen();
    let mut modell: Option<CohereGross> = None;
    loop {
        arbeit.setzen(None);
        let r = if modell.is_some() { kommt.recv_timeout(BEHALTEN) } else { kommt.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        let a = match r {
            Ok(Auftrag::Hoeren(s)) if s.hinfaellig.load(Ordering::Relaxed) => continue,
            Ok(a) => a,
            Err(RecvTimeoutError::Timeout) => {
                modell = None;
                GENAU.geladen(None);
                crate::speicher::zurueckgeben();
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        arbeit.setzen(Some(Instant::now()));
        if modell.is_none() || matches!(a, Auftrag::Bereit(_)) {
            GENAU.laedt();
        }
        let uhr = Instant::now();
        let geladen = match modell.as_mut() {
            Some(m) => Ok(m),
            None => CohereGross::laden(ordner, match &a { Auftrag::Bereit(laengen) => laengen[0], Auftrag::Hoeren(s) => s.ton.len() }).map(|m| {
                // Beim Auspacken der Gewichte fällt viel an, das niemand mehr braucht.
                crate::speicher::zurueckgeben();
                modell.insert(m)
            }),
        };
        let laden = uhr.elapsed();
        match a {
            // Ein Fehler zeigt sich beim Hören noch einmal, dort hat er einen Empfänger.
            Auftrag::Bereit(laengen) => {
                let uhr = Instant::now();
                // Nach dem Einrichten kommt das kleinste noch einmal, sonst lädt es erst im nächsten Diktat und hält dessen Ende auf.
                let zuletzt = (laengen.len() == FENSTER.len()).then_some(FENSTER[0]);
                let r = geladen.and_then(|m| laengen.iter().copied().chain(zuletzt).try_for_each(|l| m.bereithalten(l)));
                if r.is_ok() && laengen.len() == FENSTER.len() && let Some(u) = umgebung() {
                    let _ = std::fs::write(ordner.join("eingerichtet"), u);
                }
                if laengen.len() == FENSTER.len() {
                    richtet_ein.store(false, Ordering::Relaxed);
                }
                if std::env::var_os("VELLUM_ZEITEN").is_some() {
                    eprintln!("Fenster für {:.0} s nach {:.0} ms bereit", laengen[0] as f64 / 16_000.0, (uhr.elapsed() + laden).as_secs_f64() * 1000.0);
                }
            }
            Auftrag::Hoeren(s) => {
                // Wartet niemand mehr, weil schon das nächste Diktat läuft, ist die Antwort ohne Belang.
                let _ = s.an.send(geladen.and_then(|m| {
                    m.hinfaellig = Some(s.hinfaellig.clone());
                    let uhr = Instant::now();
                    m.erkennen(&s.ton, &s.entwurf, s.sprache, &s.stichworte).inspect(|_| GENAU.gehoert(uhr))
                }));
            }
        }
        GENAU.geladen(modell.as_ref().and_then(CohereGross::geladen));
    }
}
