//! Der Ablauf eines Diktats auf einem eigenen Faden: aufnehmen, laufend erkennen, einfügen, merken.
mod ende;
use super::aufnahme::{self, Aufnahme, Freigabe, Ton};
use super::einfuegen::{self, KeinFeld};
use super::tasten::Tasten;
use super::vorspiel;
use super::genau::{Genau, Zuhoeren};
use crate::anhang::{Anhang, VORLAEUFIG, VORLAEUFIG_GENAU};
use crate::{abschluss, befehle};
use crate::einstellungen::Einstellungen;
use crate::korrektur;
use crate::leistung::{self, Bilanz, SCHNELL, Verbrauch};
use crate::mitschrift::Mitschrift;
use crate::live::{Ende, Sitzung, Zielfeld};
use crate::parakeet::{FENSTER, Parakeet};
use crate::schnell::{Gehoert, Schnell, Schnellmodell};
use crate::sprache::Sprache;
use crate::stabil::frisch;
use crate::stichworte::Stichwort;
use crate::frische::{self, Frische, Umfang};
use crate::stille;
use crate::takt::STAND;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Abstand der Zwischenstände. Einer kostet rund 18 ms, nach langem Reden ohne Pause 35; dauert es länger, bleibt mindestens `ATEM` Pause.
/// Ein Wort steht so im Mittel 26 ms nach dem Aussprechen da. Mit 40 ms wären es 23, bei etwas mehr Flackern und doppelter Rechenzeit.
const TAKT: Duration = Duration::from_millis(80);
/// So oft wird nach einem Diktat nachgesehen, ob ein Modell lange genug geruht hat.
const RUHE_PRUEFEN: Duration = Duration::from_secs(10);
/// Nach so langer Ruhe geht auch das schnelle Modell ganz aus dem Speicher. Beim nächsten Diktat ist es nach rund 0,1 s wieder da, lange
/// bevor das erste Wort zu Ende gesprochen ist.
const BEHALTEN: Duration = Duration::from_secs(120);
/// So oft wird in der Ruhe nachgesehen, ob macOS inzwischen Platz geschaffen und dabei wohl die Modelle gelöscht hat.
const NACHSEHEN: Duration = Duration::from_secs(60);
const ATEM: Duration = Duration::from_millis(8);
/// So viele Stände in einer Pause genügen: drei Bestätigungen für `stabil` und einer Reserve.
const GENUG: usize = 4;
/// Kommt so lange kein Ton, wird das Mikrofon neu gestartet. Kopfhörer mit Bluetooth brauchen am Anfang bis zu zwei Sekunden.
const VERSTUMMT: Duration = Duration::from_secs(3);
/// Hat macOS die Aufnahme angehalten, etwa weil ein Mikrofon an- oder abgesteckt wurde, geht es schon nach dieser Zeit weiter.
const ANGEHALTEN: Duration = Duration::from_millis(300);
/// So viele Wörter mehr als das Doppelte des schnellen Textes darf das genaue Modell mitten im Satz schreiben. Das schnelle hinkt etwas nach.
const UEBERSCHUSS: usize = 6;
/// Ab dieser Gewissheit steht ein Wort sofort da, auch wenn es eben erst zu Ende ist.
const GEWISS: f32 = 0.9;
const MIKROFON_WEG: &str = "Das Mikrofon ist weg, was du jetzt sagst, fehlt.";
/// Kürzere Aufnahmen sind ein versehentlicher Druck, kein Diktat.
const MINDESTENS: usize = 16_000 * 3 / 10;
/// Webeditoren nehmen Korrekturen nur Taste für Taste an. Mehr Zeichen zurückzugehen, stört mehr, als es hilft.
const ZURUECK_IM_WEB: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zustand {
    Laedt,
    OhneModell,
    Bereit,
    Aufnahme,
    Erkennt,
}

/// Was die Oberfläche zeigt.
#[derive(Clone)]
pub struct Lage {
    pub zustand: Zustand,
    pub text: String,
    pub ziel: Option<String>,
    pub hinweis: Option<String>,
    /// Das letzte Diktat steht nicht im Zielfeld, sondern wartet hier darauf, kopiert zu werden.
    pub nicht_eingefuegt: bool,
    /// Der Text ist sicher im Zielfeld. Merkt Vellum keine Diktate, wird er dann nirgends mehr gebraucht.
    pub erledigt: bool,
    pub erkennung_ms: Option<f64>,
    /// Was das letzte Diktat gekostet hat.
    pub bilanz: Option<Bilanz>,
    pub ton: Option<Ton>,
    pub seit: Option<Instant>,
    /// Wie viele Versuche zu diktieren schon zu Ende sind. Einen, der gleich scheitert, sähe die Oberfläche am Zustand allein nicht.
    pub versuche: u64,
}

enum Befehl {
    Start,
    Stopp,
    Abbruch,
    Neu(Box<Einstellungen>),
    Laden,
}

/// Wo die schnellen Modelle liegen.
#[derive(Clone)]
pub struct Ordner {
    pub parakeet: PathBuf,
    pub tinyasr: PathBuf,
}

impl Ordner {
    pub fn von(&self, art: Schnellmodell) -> &Path {
        match art {
            Schnellmodell::Parakeet => &self.parakeet,
            Schnellmodell::TinyAsr => &self.tinyasr,
        }
    }

    pub fn da(&self, art: Schnellmodell) -> bool {
        match art {
            Schnellmodell::Parakeet => modell_da(&self.parakeet),
            Schnellmodell::TinyAsr => crate::tinyasr::modell_da(&self.tinyasr),
        }
    }
}

#[derive(Clone)]
pub struct Diktat {
    befehle: Sender<Befehl>,
    lage: Arc<Mutex<Lage>>,
}

impl Lage {
    /// Ohne „Diktate merken“ bleibt von einem fertigen Diktat nichts stehen, auch nicht in der Anzeige.
    fn vergessen(&mut self) {
        (self.text, self.nicht_eingefuegt, self.erkennung_ms, self.bilanz) = (String::new(), false, None, None);
    }
}

fn sperren(m: &Mutex<Lage>) -> MutexGuard<'_, Lage> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Diktat {
    /// `geaendert` läuft auf dem Faden des Diktats, sobald sich die Lage ändert.
    pub fn starten(ordner: PathBuf, modelle: Ordner, genau: Genau, e: Einstellungen, geaendert: impl Fn() + Send + 'static) -> Result<Self, String> {
        let (befehle, kommt) = channel();
        let lage = Lage { zustand: Zustand::Laedt, text: String::new(), ziel: None, hinweis: None, nicht_eingefuegt: false, erledigt: false, erkennung_ms: None, bilanz: None, ton: None, seit: None, versuche: 0 };
        let lage = Arc::new(Mutex::new(lage));
        let fuer_faden = lage.clone();
        // Gebaut wird er erst auf seinem Faden: Die Felder fremder Apps dürfen ihn nicht verlassen.
        let frische = Frische::neu(frische::frei(&modelle.parakeet), Instant::now());
        let laufen = move || Arbeiter { frische, kommt, lage: fuer_faden, geaendert: Box::new(geaendert), ordner, modelle, genau, vorgemerkt: None, art: e.schnelles(), e, erkenner: Erkenner::Fehlt, ausgeruht: Instant::now(), ziel_pid: 0, anhang: None, stichworte: Arc::new([]), davor: None }.laufen();
        std::thread::Builder::new().name("diktat".into()).spawn(laufen).map_err(|e| e.to_string())?;
        Ok(Self { befehle, lage })
    }

    pub fn lage(&self) -> Lage {
        sperren(&self.lage).clone()
    }

    /// Der Ton der laufenden Aufnahme, ohne den Rest der Lage zu kopieren.
    pub fn ton(&self) -> Option<Ton> {
        sperren(&self.lage).ton.clone()
    }

    /// Das Modell wird noch geladen, ein Diktat geht erst danach.
    pub fn laedt(&self) -> bool {
        sperren(&self.lage).zustand == Zustand::Laedt
    }

    pub fn ohne_modell(&self) -> bool {
        sperren(&self.lage).zustand == Zustand::OhneModell
    }

    /// Der wartende Text ist kopiert und wird hier nicht mehr gebraucht. Ein laufendes Diktat bleibt unberührt.
    pub fn kopiert(&self, text: &str) {
        let mut l = sperren(&self.lage);
        if l.zustand == Zustand::Bereit && l.text == text {
            l.vergessen();
            l.hinweis = None;
        }
    }

    // Der Arbeiter endet nur mit dem Programm, ein Sendefehler ist dann ohne Belang.
    pub fn start(&self) {
        let _ = self.befehle.send(Befehl::Start);
    }
    pub fn stopp(&self) {
        let _ = self.befehle.send(Befehl::Stopp);
    }
    pub fn abbruch(&self) {
        let _ = self.befehle.send(Befehl::Abbruch);
    }
    pub fn einstellen(&self, e: Einstellungen) {
        let _ = self.befehle.send(Befehl::Neu(Box::new(e)));
    }
    /// Das Modell ist neu da, etwa nach dem Herunterladen.
    pub fn laden(&self) {
        let _ = self.befehle.send(Befehl::Laden);
    }
}

/// Das schnelle Modell. Zwischen den Diktaten liegt es nur auf der Platte.
enum Erkenner {
    Fehlt,
    Ruht,
    Laedt(JoinHandle<Result<Schnell, String>>),
    Da(Box<Schnell>),
}

impl Erkenner {
    /// Ein Diktat beginnt: Lädt im Hintergrund, während schon aufgenommen wird.
    fn wecken(&mut self, art: Schnellmodell, modell: &Path) {
        if matches!(self, Self::Ruht) {
            let ordner = modell.to_path_buf();
            *self = Self::Laedt(std::thread::spawn(move || {
                crate::vorrang::nehmen();
                Schnell::laden(art, &ordner)
            }));
        }
    }

    fn da(&mut self) -> Result<&mut Schnell, String> {
        if let Self::Laedt(_) = self
            && let Self::Laedt(l) = std::mem::replace(self, Self::Ruht)
        {
            *self = Self::Da(Box::new(l.join().map_err(|_| "Das Modell wurde nicht geladen")??));
        }
        match self {
            Self::Da(p) => Ok(p),
            _ => Err("Kein Sprachmodell".into()),
        }
    }

    /// Richtet macOS gerade ein anderes Modell ein, hält das Entladen bis dahin auf. Auf dem Faden des Diktats hinge so das nächste fest.
    fn ruhen(&mut self) {
        let alt = std::mem::replace(self, Self::Ruht);
        std::thread::spawn(move || {
            drop(alt);
            crate::speicher::zurueckgeben();
        });
    }
}

struct Arbeiter {
    kommt: Receiver<Befehl>,
    lage: Arc<Mutex<Lage>>,
    geaendert: Box<dyn Fn() + Send>,
    ordner: PathBuf,
    modelle: Ordner,
    genau: Genau,
    /// Ein neues Diktat, das begann, während das vorige noch genauer gehört wurde.
    vorgemerkt: Option<Befehl>,
    e: Einstellungen,
    /// Welches Modell `erkenner` ist.
    art: Schnellmodell,
    erkenner: Erkenner,
    /// Vorher soll das schnelle Modell mitten im Diktat nicht wieder hören.
    ausgeruht: Instant,
    frische: Frische,
    /// Die App, in die das laufende Diktat schreibt.
    ziel_pid: i32,
    /// Statt einer Sitzung, wo sich nichts zurücknehmen lässt.
    anhang: Option<Anhang<Box<dyn Zielfeld>>>,
    /// Wörter, die im laufenden Diktat vorkommen könnten.
    stichworte: Arc<[Stichwort]>,
    /// Verbrauch, als das laufende Diktat begann.
    davor: Option<Verbrauch>,
}

/// Das Wörterbuch und, was im Feld schon steht. Es bleibt im Speicher und nur für dieses Diktat.
fn stichworte(e: &Einstellungen, sitzung: Option<&Sitzung<Box<dyn Zielfeld>>>) -> Arc<[Stichwort]> {
    let (davor, danach) = sitzung.map(Sitzung::umfeld).unwrap_or_default();
    crate::stichworte::sammeln(e.korrekturen.iter().map(|k| k.nach.as_str()), &davor, &danach).into()
}

/// Was das Modell hört, so wie es im Text stehen soll. Das eigene Wörterbuch hat das letzte Wort. Die Zahlwörter sind deutsche, „elf“ hieße
/// auf Englisch etwas anderes.
fn aufbereiten(e: &Einstellungen, text: &str) -> String {
    let mit_ziffern = if e.sprache == Sprache::Deutsch { &crate::zahlen::schreiben(text) } else { text };
    korrektur::anwenden(&e.korrekturen, mit_ziffern).trim().to_string()
}

/// Der gehörte Text, wie er dastehen soll: Sprachbefehle ausgeführt, Füllwörter weg, beides nur auf Deutsch. Mit `offen` wartet ein Befehl ganz am Ende noch ab.
fn ausfuehren(e: &Einstellungen, gehoert: &str, offen: bool) -> String {
    let deutsch = e.sprache == Sprache::Deutsch;
    befehle::ausfuehren(gehoert, deutsch && e.sprachbefehle, deutsch && e.ohne_fuellwoerter, offen)
}

/// Der genaue Text, wenn er zum schnellen passt. `fehlen`: So viele Wörter hat das schnelle Modell vielleicht noch nicht gehört.
pub fn genauer(e: &Einstellungen, schnell: &str, genau: String, fehlen: usize) -> Option<String> {
    let stockt = e.sprache == Sprache::Deutsch && e.ohne_fuellwoerter;
    abschluss::waehlen(schnell, &genau, fehlen).then(|| if stockt { befehle::stocken(schnell, &genau) } else { genau })
}

/// Aus dem, was ein Modell hörte, der Text am Ende des Diktats.
pub fn fertig(e: &Einstellungen, gehoert: &str) -> String {
    ausfuehren(e, &aufbereiten(e, gehoert), false)
}

/// Alle Teile des Modells liegen vor.
pub fn modell_da(ordner: &Path) -> bool {
    crate::dateien::modell_vollstaendig(ordner, &["Preprocessor.mlmodelc", "Encoder.mlmodelc", "Decoder.mlmodelc", "JointDecisionv3.mlmodelc", "parakeet_vocab.json"])
}

impl Arbeiter {
    fn zeigen(&self, aendern: impl FnOnce(&mut Lage)) {
        aendern(&mut sperren(&self.lage));
        (self.geaendert)();
    }

    fn laufen(&mut self) {
        crate::vorrang::nehmen();
        self.laden();
        loop {
            // Eine andere Wahl oder Sprache verlangt vielleicht ein anderes Modell. Während eines Diktats bleibt es dasselbe.
            if self.art != self.e.schnelles() {
                self.laden();
            }
            let Some(b) = self.vorgemerkt.take().or_else(|| self.naechster()) else { return };
            match b {
                Befehl::Start if !matches!(self.erkenner, Erkenner::Fehlt) => {
                    self.diktieren();
                    if let Ok(p) = self.erkenner.da() {
                        p.vergessen();
                    }
                }
                Befehl::Neu(e) => {
                    if e.genau && !self.e.genau {
                        self.genau.vorbereiten();
                    }
                    self.e = *e;
                    if !self.e.verlauf {
                        self.zeigen(|l| if l.erledigt { l.vergessen() });
                    }
                }
                Befehl::Laden => self.laden(),
                // Ohne Modell öffnet die Oberfläche das Hauptfenster, dort steht, was zu tun ist.
                Befehl::Start | Befehl::Stopp | Befehl::Abbruch => {}
            }
        }
    }

    /// Wartet auf den nächsten Befehl und gibt dabei nach und nach Speicher frei.
    fn naechster(&mut self) -> Option<Befehl> {
        let seit = Instant::now();
        while let Erkenner::Da(p) = &mut self.erkenner {
            p.ruhen();
            if seit.elapsed() >= BEHALTEN {
                self.erkenner.ruhen();
                break;
            }
            self.fenster_melden();
            match self.kommt.recv_timeout(RUHE_PRUEFEN) {
                Err(RecvTimeoutError::Timeout) => {}
                r => return r.ok(),
            }
        }
        self.fenster_melden();
        loop {
            match self.kommt.recv_timeout(NACHSEHEN) {
                Err(RecvTimeoutError::Timeout) => self.auffrischen(),
                r => return r.ok(),
            }
        }
    }

    /// Hat macOS die eingerichteten Modelle gelöscht, richtet es sie jetzt wieder ein und nicht erst im nächsten Diktat.
    fn auffrischen(&mut self) {
        let Some(u) = self.frische.pruefen(frische::frei(&self.modelle.parakeet), Instant::now()) else { return };
        if matches!(self.erkenner, Erkenner::Fehlt) {
            return;
        }
        if self.art == Schnellmodell::Parakeet {
            let ordner = self.modelle.parakeet.clone();
            std::thread::spawn(move || {
                let _ = Parakeet::auffrischen(&ordner);
                crate::speicher::zurueckgeben();
            });
        }
        if self.e.genau && u != Umfang::Schnelles {
            self.genau.auffrischen(u == Umfang::Alles);
        }
    }

    fn fenster_melden(&self) {
        SCHNELL.geladen(if let Erkenner::Da(p) = &self.erkenner { p.fenster() } else { None });
    }

    fn laden(&mut self) {
        self.art = self.e.schnelles();
        if !self.modelle.da(self.art) {
            // Eben gelöscht: Auch der Speicher wird frei.
            self.erkenner = Erkenner::Fehlt;
            SCHNELL.geladen(None);
            crate::speicher::zurueckgeben();
            self.zeigen(|l| (l.zustand, l.hinweis) = (Zustand::OhneModell, None));
            return;
        }
        self.zeigen(|l| l.zustand = Zustand::Laedt);
        SCHNELL.laedt();
        // Einmal warmlaufen, damit nicht das erste Diktat das Einrichten bezahlt.
        // Das bisherige zuerst weg, sonst lägen beide zugleich im Speicher.
        if matches!(self.erkenner, Erkenner::Da(_)) {
            self.erkenner.ruhen();
        }
        let geladen = Schnell::laden(self.art, self.modelle.von(self.art)).and_then(|mut p| p.erkennen(&[0.0; 16_000]).map(|_| p));
        match geladen {
            Ok(mut p) => {
                p.einrichten();
                self.erkenner = Erkenner::Da(Box::new(p));
                self.versaeumtes_verwerfen();
                if self.e.genau {
                    self.genau.vorbereiten();
                }
                self.zeigen(|l| (l.zustand, l.hinweis) = (Zustand::Bereit, None));
            }
            Err(e) => {
                self.erkenner = Erkenner::Fehlt;
                SCHNELL.geladen(None);
                self.zeigen(|l| (l.zustand, l.hinweis) = (Zustand::OhneModell, Some(format!("Das Sprachmodell lässt sich nicht laden: {e}"))));
            }
        }
    }

    /// Was während des Ladens gedrückt wurde, gilt nicht mehr. Sonst ginge das Mikrofon später von selbst an.
    fn versaeumtes_verwerfen(&mut self) {
        while let Ok(b) = self.kommt.try_recv() {
            if let Befehl::Neu(e) = b {
                self.e = *e;
            }
        }
    }

    /// Dieser Versuch endet, bevor die Aufnahme beginnt.
    fn nichts_geworden(&self, hinweis: Option<String>) {
        self.zeigen(|l| {
            l.hinweis = hinweis;
            l.versuche += 1;
        });
    }

    /// Hört mit dem schnellen Modell weiter. Zurück kommt, wie viele Wörter am Ende noch zu unsicher sind.
    fn erkennen(&mut self, m: &mut Mitschrift, samples: &[f32]) -> Result<usize, String> {
        let p = self.erkenner.da()?;
        p.sprache_setzen(self.e.sprache);
        let (mut neu, uhr) = (0, Instant::now());
        m.hoeren(samples, FENSTER, |s| {
            let Gehoert { text, enden, sicher, gewiss } = p.mit_zeiten(s)?;
            // Frische Wörter sind oft geraten. Ist sich das Modell gewiss, warten sie nicht.
            let geraten = gewiss.iter().rev().take_while(|g| **g < GEWISS).count();
            neu = frisch(&enden, s.len() as f64 / 16_000.0).min(geraten).max(enden.len().saturating_sub(sicher));
            Ok(text)
        }, |t| aufbereiten(&self.e, t))?;
        self.ausgeruht = Instant::now() + uhr.elapsed() * p.musse();
        SCHNELL.gehoert(uhr);
        self.fenster_melden();
        Ok(neu)
    }

    fn zuhoeren(&self) -> Option<Zuhoeren> {
        self.e.genau.then(|| self.genau.zuhoeren(self.e.sprache, self.stichworte.clone())).flatten()
    }

    fn diktieren(&mut self) {
        match aufnahme::freigabe() {
            Freigabe::Erteilt => {}
            Freigabe::Offen => {
                aufnahme::erbitten(|_| {});
                return self.nichts_geworden(None);
            }
            Freigabe::Verweigert => {
                return self.nichts_geworden(Some("Vellum darf das Mikrofon nicht benutzen. Freigeben kannst du es in den Systemeinstellungen unter Datenschutz.".into()));
            }
        }
        self.davor = leistung::verbrauch();
        // Zuerst das Mikrofon, dann das Zielfeld suchen, damit die erste Silbe nicht fehlt.
        let mut aufnahme = match Aufnahme::starten() {
            Ok(a) => a,
            Err(e) => return self.nichts_geworden(Some(e)),
        };
        let ton = aufnahme.ton();
        self.erkenner.wecken(self.art, self.modelle.von(self.art));
        self.zeigen(|l| {
            *l = Lage { zustand: Zustand::Aufnahme, text: String::new(), ziel: None, hinweis: None, nicht_eingefuegt: false, erledigt: false, erkennung_ms: None, bilanz: None, ton: Some(ton.clone()), seit: Some(Instant::now()), versuche: l.versuche };
        });
        self.stichworte = stichworte(&self.e, None);
        let mut zuhoeren = self.zuhoeren();
        let (mut sitzung, mut web) = (None, false);
        self.anhang = None;
        match vorspiel::ziel().map_or_else(einfuegen::ziel, Ok) {
            Ok(z) => {
                (web, self.ziel_pid) = (z.nur_hinten, z.pid);
                sitzung = Sitzung::beginnen(z.feld).ok();
                self.stichworte = stichworte(&self.e, sitzung.as_ref());
                if z.nur_anhaengen {
                    self.anhang = sitzung.take().map(Anhang::neu);
                }
                self.zeigen(|l| l.ziel = Some(z.app));
            }
            Err(KeinFeld::Kennwort) => {
                aufnahme.stoppen();
                return self.fertig(|l| l.hinweis = Some("In Kennwortfelder diktiert Vellum nicht.".into()));
            }
            Err(KeinFeld::KeinTextfeld) => self.zeigen(|l| l.hinweis = Some("Kein Textfeld ausgewählt. Der Text bleibt hier und lässt sich kopieren.".into())),
            Err(KeinFeld::OhneFreigabe) => self.zeigen(|l| l.hinweis = Some("Zum Einfügen fehlt die Freigabe. Klick im Vellum-Menü auf „Schreiben in Apps“. Der Text bleibt hier.".into())),
        }
        if let Some(z) = zuhoeren.as_mut() {
            z.stichworte = self.stichworte.clone();
        }
        let mut mitschrift = Mitschrift::default();
        if self.mitschreiben(&mut aufnahme, &mut mitschrift, &mut sitzung, web, &mut zuhoeren) {
            self.abschliessen(aufnahme.stoppen(), mitschrift, sitzung, web, zuhoeren);
        } else {
            aufnahme.stoppen();
            let steht = self.anhang.take().is_some_and(|a| a.hat_text()) || sitzung.is_some_and(|mut s| s.zuruecknehmen().is_err());
            self.fertig(|l| {
                l.text.clear();
                l.hinweis = steht.then(|| "Abgebrochen. Der bisherige Text steht noch im Zielfeld.".into());
            });
        }
        // Was im Feld stand, bleibt nicht länger im Speicher als nötig.
        self.stichworte = Arc::new([]);
    }

    /// Zeigt Zwischenstände, bis die Aufnahme endet. `false` heißt abgebrochen.
    fn mitschreiben(&mut self, aufnahme: &mut Aufnahme, m: &mut Mitschrift, sitzung: &mut Option<Sitzung<Box<dyn Zielfeld>>>, web: bool, zuhoeren: &mut Option<Zuhoeren>) -> bool {
        let ton = aufnahme.ton();
        // Wie viel Ton zuletzt da war und seit wann.
        let mut zuletzt = (0, Instant::now());
        let (mut naechster, mut gehoert, mut fehler) = (Instant::now() + TAKT, 0, 0);
        // Beginn und Pegel der laufenden Sprechpause und wie oft sie schon gehört wurde.
        let mut pause: Option<(usize, f32, usize)> = None;
        // Der zuletzt gehörte Text und ob ein Befehl an seinem Ende noch wartet.
        let (mut gezeigt, mut wartet) = (String::new(), false);
        let mut takt_bis = naechster;
        // Bis das erste Wort fällt, genügt auch dem schnellen Modell der große Abstand.
        let (mut alles, mut spricht) = (Vec::new(), false);
        // Wird macOS mit dem Einrichten fertig, während ein langes Diktat läuft, hört das genaue Modell es von vorn nach.
        let mut kommt_noch = zuhoeren.is_none() && self.genau.richtet_ein();
        loop {
            match self.kommt.recv_timeout(naechster.saturating_duration_since(Instant::now())) {
                // Ein zweiter Start heißt, dass die Tasten die laufende Aufnahme schon für beendet hielten. Gemeint ist das Ende.
                Ok(Befehl::Stopp | Befehl::Start) => return true,
                Ok(Befehl::Abbruch) | Err(RecvTimeoutError::Disconnected) => return false,
                Ok(Befehl::Neu(e)) => {
                    self.e = *e;
                    continue;
                }
                Ok(Befehl::Laden) => {
                    self.vorgemerkt = Some(Befehl::Laden);
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            let (beginn, laenge) = (Instant::now(), ton.laenge());
            if let Some((bis, genau)) = zuhoeren.as_mut().and_then(Zuhoeren::mitgehoert) {
                let genau = aufbereiten(&self.e, &genau);
                // Verrennt sich das genaue Modell, schreibt es viel mehr, als zu hören war.
                let n = |t: &str| t.split_whitespace().count();
                if self.e.live && n(&genau) <= 2 * n(&m.text()) + UEBERSCHUSS + m.ungehoert(laenge)
                    && let Some(t) = m.mitgehoert(bis, genau, !web)
                {
                    wartet = pause.is_none();
                    self.mitschrift_setzen(sitzung, web, &ausfuehren(&self.e, &t, wartet), VORLAEUFIG_GENAU);
                    gezeigt = t;
                }
            }
            if beginn < takt_bis {
                naechster = if zuhoeren.as_ref().is_some_and(Zuhoeren::hoert_mit) { (Instant::now() + ATEM).min(takt_bis) } else { takt_bis };
                continue;
            }
            if kommt_noch && !self.genau.richtet_ein() {
                kommt_noch = false;
                *zuhoeren = self.zuhoeren();
            }
            if laenge != zuletzt.0 {
                zuletzt = (laenge, beginn);
            } else if zuletzt.1.elapsed() > if aufnahme.laeuft() { VERSTUMMT } else { ANGEHALTEN } {
                zuletzt.1 = beginn;
                match aufnahme.neu_starten() {
                    Err(e) => self.zeigen(|l| l.hinweis = Some(format!("{MIKROFON_WEG} {e}"))),
                    Ok(()) => self.zeigen(|l| l.hinweis = l.hinweis.take().filter(|h| !h.starts_with(MIKROFON_WEG))),
                }
            }
            let samples: &[f32] = if laenge >= MINDESTENS && laenge > gehoert {
                ton.nachholen(&mut alles);
                &alles
            } else {
                &[]
            };
            pause = match pause {
                Some((ab, pegel, n)) if samples.is_empty() || stille::weiter_still(&samples[ab..], pegel) => Some((ab, pegel, n + 1)),
                _ => stille::pause(samples, stille::PAUSE).map(|pegel| (samples.len(), pegel, 0)),
            };
            spricht = spricht || stille::gesprochen(samples);
            // In einer Pause ändert sich nach ein paar Ständen nichts mehr; dann ruht das Modell.
            let ruht = pause.is_some_and(|p| p.2 > GENUG || m.bis() >= p.0);
            // Das genaue Modell zuerst, denn beide teilen sich die Neural Engine.
            if self.e.live && !samples.is_empty() && pause.is_none() && let Some(z) = zuhoeren.as_mut() {
                z.mitten(samples, &m.text(), m.haengt());
            }
            if self.e.live && fehler < 3 && !samples.is_empty() && !ruht && (pause.is_some() || beginn >= self.ausgeruht) && m.schnell_faellig(laenge) && (spricht || laenge >= gehoert + STAND) {
                match self.erkennen(m, samples) {
                    Ok(frisch) => {
                        (gehoert, fehler) = (laenge, 0);
                        // Webeditoren und Terminals müssen für eine Änderung weiter vorn Zeichen für Zeichen zurück; das geht nur in einer Pause unbemerkt.
                        if let Some(t) = m.anzeige(frisch, !web || pause.is_some()) {
                            wartet = pause.is_none();
                            self.mitschrift_setzen(sitzung, web, &ausfuehren(&self.e, &t, wartet), if pause.is_some() && zuhoeren.is_none() { 0 } else { VORLAEUFIG });
                            gezeigt = t;
                        }
                    }
                    Err(_) => fehler += 1,
                }
            }
            // In der Pause ist klar, dass hinter dem Befehl nichts mehr kommt.
            if wartet && pause.is_some() {
                wartet = false;
                self.mitschrift_setzen(sitzung, web, &ausfuehren(&self.e, &gezeigt, false), if zuhoeren.is_none() { 0 } else { VORLAEUFIG });
            }
            // Kommt vom genauen Modell nichts, etwa weil es noch lädt, gilt nach einer Weile auch so, was dasteht.
            if pause.is_some_and(|p| p.2 == GENUG + 1 && m.bis() < p.0) && !gezeigt.is_empty() && let Some(s) = sitzung.as_mut() {
                let t = ausfuehren(&self.e, &gezeigt, false);
                if t.ends_with('\n') && !(web && s.aufwand(&t) > ZURUECK_IM_WEB) {
                    let _ = s.setzen(&t);
                }
            }
            // Nach dem Zwischenstand, damit der nicht auf das genaue Modell wartet.
            if let Some(z) = zuhoeren.as_mut().filter(|_| !samples.is_empty()) {
                let schnell = m.text();
                z.vorab(samples, &schnell);
                if let Some((bis, genau)) = z.in_der_pause(samples.len())
                    && let Some(genau) = genauer(&self.e, &schnell, aufbereiten(&self.e, &genau), m.ungehoert(laenge))
                {
                    wartet = false;
                    self.mitschrift_setzen(sitzung, web, &ausfuehren(&self.e, &genau, false), 0);
                    gezeigt.clone_from(&genau);
                    m.festlegen(bis, genau);
                }
            }
            let takt = if ruht && zuhoeren.as_ref().is_some_and(Zuhoeren::wartet) { ATEM } else { TAKT };
            takt_bis = (beginn + takt).max(Instant::now() + ATEM);
            naechster = if zuhoeren.as_ref().is_some_and(Zuhoeren::hoert_mit) { Instant::now() + ATEM } else { takt_bis };
        }
    }

    /// `offen`: So viele Wörter am Ende können sich noch ändern. Bei 0 hat eine Pause alles bestätigt.
    fn mitschrift_setzen(&mut self, sitzung: &mut Option<Sitzung<Box<dyn Zielfeld>>>, web: bool, t: &str, offen: usize) {
        self.zeigen(|l| l.text = t.into());
        if let Some(a) = self.anhang.as_mut() {
            // Scheitert es, bleibt der Text in der Vorschau, und am Ende steht dort, dass er nicht ganz eingefügt ist.
            let _ = a.mitschreiben(t, offen);
            return;
        }
        // Im Web nie so weit zurück, dass es auffällt; der Rest kommt am Ende.
        let Some(s) = sitzung.as_mut().filter(|s| !(web && s.aufwand(t) > ZURUECK_IM_WEB)) else { return };
        if let Err(e) = (if offen == 0 { s.setzen(t) } else { s.vorlaeufig(t) }) && e != Ende::Beendet && !self.weitertippen(sitzung, web, t) && sitzung.as_ref().is_none_or(Sitzung::beendet) {
            self.zeigen(|l| l.hinweis = Some("Live-Eingabe angehalten. Der Text bleibt in der Vorschau.".into()));
        }
    }

    /// Ein Webfeld, das Getipptes nur weiterreicht (etwa ein Terminal im Browser), bleibt leer. Dann geht es blind mit Tasten weiter.
    fn weitertippen(&self, sitzung: &mut Option<Sitzung<Box<dyn Zielfeld>>>, web: bool, t: &str) -> bool {
        let Some(schon) = sitzung.as_mut().filter(|_| web).and_then(Sitzung::verschluckt) else { return false };
        let feld: Box<dyn Zielfeld> = Box::new(Tasten::neu(self.ziel_pid, true, &schon));
        *sitzung = Sitzung::fortsetzen(feld, &schon);
        // Kam erst die erste Zeile an, folgt hier der Rest.
        sitzung.as_mut().is_some_and(|s| s.setzen(t).is_ok())
    }

    fn fertig(&self, aendern: impl FnOnce(&mut Lage)) {
        // Folgt schon das nächste Diktat, bleibt „Bereit“ aus: Die Oberfläche hielte die neue Aufnahme sonst für beendet.
        let zustand = if matches!(self.vorgemerkt, Some(Befehl::Start)) { Zustand::Erkennt } else { Zustand::Bereit };
        self.zeigen(|l| {
            (l.zustand, l.ton, l.seit) = (zustand, None, None);
            l.versuche += 1;
            aendern(l);
        });
        super::word::nachfragen();
    }
}
