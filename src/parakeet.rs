//! Parakeet Ultra: Klangteil auf der Neural Engine, Wortteil in Rust. Der Klangteil rechnet immer sein ganzes Fenster, 15 s, auch für
//! zwei. Beim Mitschreiben ist seit der letzten Pause meist viel weniger offen, dafür gibt es eine Fassung mit kürzerem Fenster.
use crate::coreml::{Einheit, Feld, Modell, Typ};
use crate::mel::{BAENDER, Mel, rahmen};
use crate::sprache::Sprache;
use crate::stabil::einig;
use crate::tdt::{KLANG, Spur, Stueck, Tdt};
use crate::wortschatz::Wortschatz;
use crate::zuschneiden;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const FENSTER: usize = 240_000;
const RAHMEN: usize = 1501;
/// Mit so wenigen Wörtern steht die Sprache noch nicht sicher fest. Danach hört das Modell genug, um sie nicht mehr zu verwechseln.
const WENIGE: usize = 5;

/// Das kurze Fenster in Sekunden. 9 s kosten 12 ms je Stand, 5 s sparen davon nur 3, reichen aber viel seltener. Die vollen 15 s kosten 26.
const KURZ: usize = 9;
/// Ab so viel offenem Ton wird das volle Fenster geladen, damit es bereit ist, wenn das kurze nicht mehr reicht. Das dauert rund 50 ms.
const VORLAUF: usize = 16_000 * 7;
/// Geladen belegt ein Fenster 600 MB. Das volle braucht es selten.
const VOLL_BEHALTEN: Duration = Duration::from_secs(30);

/// Dauert das Laden länger, übersetzt macOS das Modell gerade neu für die Neural Engine. Sonst sind es rund 200 ms.
const GEDULD: Duration = Duration::from_millis(400);
/// Bis das fertig ist, rechnet der Prozessor. Er ist nach rund 3 s bereit und braucht dann 80 bis 250 ms je Stand, die Neural Engine war
/// am 27.12.2026 nach 6 bis 12 s so weit. Die Grafik rechnet schneller, braucht zum ersten Mal aber 4 bis 6 s.
const ERSATZ: Einheit = Einheit::Cpu;

type Laden = JoinHandle<Result<Modell, String>>;

/// Ein Klangteil, der bei Bedarf auf einem eigenen Faden lädt.
struct Klangteil {
    ordner: PathBuf,
    einheit: Einheit,
    modell: Option<Modell>,
    laedt: Option<(Instant, Laden)>,
    ersatz: Option<Modell>,
    ersatz_laedt: Option<Laden>,
    /// So viele Rahmen fasst das Fenster.
    rahmen: usize,
    benutzt: Instant,
}

impl Klangteil {
    fn neu(ordner: PathBuf, einheit: Einheit, rahmen: usize) -> Self {
        Self { ordner, einheit, modell: None, laedt: None, ersatz: None, ersatz_laedt: None, rahmen, benutzt: Instant::now() }
    }

    /// Lädt im Hintergrund, falls nötig.
    fn bereitstellen(&mut self) {
        self.benutzt = Instant::now();
        if self.modell.is_none() && self.laedt.is_none() {
            let (ordner, einheit) = (self.ordner.clone(), self.einheit);
            self.laedt = Some((Instant::now(), std::thread::spawn(move || {
                crate::vorrang::nehmen();
                Modell::laden(&ordner, einheit)
            })));
        }
    }

    fn da(&mut self) -> Result<&Modell, String> {
        self.bereitstellen();
        // Wer zuerst fertig ist, rechnet.
        while self.ersatz.is_none() && let Some((seit, l)) = &self.laedt && !l.is_finished() {
            match &self.ersatz_laedt {
                None if seit.elapsed() >= GEDULD => self.ersatz_laedt = Some(ersatz_laden(self.ordner.clone(), self.rahmen)),
                Some(e) if e.is_finished() => {
                    // Taugt der Ersatz nichts, bleibt nur das Warten.
                    match self.ersatz_laedt.take().map(JoinHandle::join) {
                        Some(Ok(Ok(m))) => self.ersatz = Some(m),
                        _ => break,
                    }
                }
                _ => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        if let Some((_, l)) = self.laedt.take_if(|(_, l)| l.is_finished() || self.ersatz.is_none()) {
            self.modell = Some(l.join().map_err(|_| "Das Modell wurde nicht geladen")??);
            (self.ersatz, self.ersatz_laedt) = (None, None);
        }
        self.modell.as_ref().or(self.ersatz.as_ref()).ok_or_else(|| "Kein Modell".into())
    }

    /// Gibt den Speicher frei, wenn es so lange niemand gebraucht hat.
    fn ruhen(&mut self, nach: Duration) {
        if self.benutzt.elapsed() < nach {
            return;
        }
        (self.laedt, self.ersatz, self.ersatz_laedt) = (None, None, None);
        if let Some(m) = self.modell.take() {
            // Richtet macOS gerade ein anderes Modell ein, hält das Entladen bis dahin auf. Auf dem Faden des Diktats hinge so das nächste fest.
            std::thread::spawn(move || {
                drop(m);
                crate::speicher::zurueckgeben();
            });
        }
    }
}

/// Lädt den Ersatz und rechnet einmal Stille, denn das erste Mal dauert Sekunden.
fn ersatz_laden(ordner: PathBuf, rahmen: usize) -> Laden {
    std::thread::spawn(move || {
        crate::vorrang::nehmen();
        let m = Modell::laden(&ordner, ERSATZ)?;
        let mut laenge = Feld::neu(&[1], Typ::I32)?;
        laenge.i32_mut()[0] = rahmen as i32;
        m.rechnen(&[("mel", &Feld::neu(&[1, BAENDER, rahmen], Typ::F32)?), ("mel_length", &laenge)], KLANGBILD)?;
        Ok(m)
    })
}

/// Die Ausgaben des Klangteils.
const KLANGBILD: [&str; 2] = ["encoder", "encoder_length"];

pub struct Parakeet {
    vor: Modell,
    ton: Feld,
    ton_laenge: Feld,
    voll: Klangteil,
    /// Mit seinem Eingang. Fehlt nur, wenn sich das Modell nicht zuschneiden ließ, etwa weil die Platte voll ist.
    kurz: Option<(Klangteil, Feld)>,
    tdt: Tdt,
    worte: Wortschatz,
    sprache: Sprache,
    /// Millisekunden im letzten `mit_zeiten` für Spektrum, Klangteil und Wortteil.
    pub dauer: [f64; 3],
    /// Zum Mitschreiben: das Gelesene, einmal ohne und einmal mit einem Satz in der gewählten Sprache davor.
    spur: Option<Spur>,
    eingestimmt: Option<Spur>,
}

/// Was in einem Stück Aufnahme zu hören war.
pub struct Gehoert {
    pub text: String,
    /// Das Ende jedes Worts in Sekunden, auf einen Rahmen (80 ms) genau.
    pub enden: Vec<f64>,
    /// So viele Wörter vorn stehen fest genug, um sie schon beim Sprechen zu zeigen.
    pub sicher: usize,
    /// Wie gewiss sich das Modell bei jedem Wort war, 0 bis 1.
    pub gewiss: Vec<f32>,
}

impl Parakeet {
    pub fn laden(ordner: &Path, einheit: Einheit) -> Result<Self, String> {
        // Alles zugleich, damit nach dem Start der App nur der langsamste Teil zählt.
        let (vor, klang, tdt, worte) = std::thread::scope(|s| {
            let vor = s.spawn(|| Modell::laden(&ordner.join("Preprocessor.mlmodelc"), Einheit::Cpu));
            let tdt = s.spawn(|| Tdt::laden(ordner));
            let worte = s.spawn(|| Wortschatz::parakeet(&ordner.join("parakeet_vocab.json")));
            let klang = Self::klang_laden(ordner, einheit);
            (vor.join(), klang, tdt.join(), worte.join())
        });
        let kaputt = |_| "Das Modell wurde nicht geladen".to_string();
        let (voll, kurz) = klang?;
        Ok(Self {
            vor: vor.map_err(kaputt)??,
            ton: Feld::neu(&[1, FENSTER], Typ::F32)?,
            ton_laenge: Feld::neu(&[1], Typ::I32)?,
            voll,
            kurz,
            tdt: tdt.map_err(kaputt)??,
            worte: worte.map_err(kaputt)??,
            sprache: Sprache::Automatisch,
            dauer: [0.0; 3],
            spur: None,
            eingestimmt: None,
        })
    }

    fn klang_laden(ordner: &Path, einheit: Einheit) -> Result<(Klangteil, Option<(Klangteil, Feld)>), String> {
        let mut voll = Klangteil::neu(ordner.join("Encoder.mlmodelc"), einheit, RAHMEN);
        let kurz = zuschneiden::parakeet::zuschneiden(ordner, KURZ).and_then(|p| {
            let mut k = Klangteil::neu(p, einheit, KURZ * 100 + 1);
            k.da()?;
            Ok((k, Feld::neu(&[1, BAENDER, KURZ * 100 + 1], Typ::F32)?))
        });
        if kurz.is_err() {
            voll.da()?;
        }
        Ok((voll, kurz.ok()))
    }

    /// Nach einem Update richtet macOS jedes Fenster einmal ein, das dauert Sekunden. Besser gleich nach dem Start als mitten im Diktat.
    pub fn einrichten(&mut self) {
        self.voll.bereitstellen();
        // Auch der Ersatz will einmal eingerichtet sein, sonst hülfe er beim ersten Mal nicht. Danach lädt er schnell.
        if let Some((k, _)) = &self.kurz {
            let ordner = k.ordner.clone();
            std::thread::spawn(move || {
                let _ = Modell::laden(&ordner, ERSATZ);
                crate::speicher::zurueckgeben();
            });
        }
    }

    /// Lädt beide Fenster einmal und gibt sie wieder frei. Hat macOS die übersetzten Modelle gelöscht, entstehen sie dabei neu.
    pub fn auffrischen(ordner: &Path) -> Result<(), String> {
        let kurz = zuschneiden::parakeet::zuschneiden(ordner, KURZ);
        for o in kurz.into_iter().chain([ordner.join("Encoder.mlmodelc")]) {
            Modell::laden(&o, Einheit::CpuUndNeuralEngine)?;
        }
        Ok(())
    }

    /// Nach einem Diktat bleibt weder Ton noch Gelesenes im Speicher, auch nicht bis zum nächsten.
    pub fn vergessen(&mut self) {
        self.ton.leeren();
        if let Some(k) = &mut self.kurz {
            k.1.leeren();
        }
        self.spur.iter_mut().chain(&mut self.eingestimmt).for_each(Spur::vergessen);
    }

    /// Gibt das volle Fenster frei, wenn es eine Weile niemand gebraucht hat. Ohne das kurze bleibt es.
    pub fn ruhen(&mut self) {
        if self.kurz.is_some() {
            self.voll.ruhen(VOLL_BEHALTEN);
        }
    }

    /// Länge des größten geladenen Fensters in Sekunden.
    pub fn fenster(&self) -> Option<usize> {
        let kurz = self.kurz.as_ref().filter(|k| k.0.modell.is_some()).map(|_| KURZ);
        self.voll.modell.as_ref().map(|_| FENSTER / 16_000).or(kurz)
    }

    /// Legt fest, was gesprochen wird. Kostet nur beim Wechsel etwas.
    pub fn sprache_setzen(&mut self, sprache: Sprache) {
        if sprache == self.sprache {
            return;
        }
        self.sprache = sprache;
        self.tdt.einschraenken(|i| sprache.erlaubt(self.worte.stueck(i)));
        self.eingestimmt = sprache.vorsatz().map(|v| {
            let mut z = self.tdt.anfang();
            self.worte.grob_zerlegen(v).iter().for_each(|&id| self.tdt.merken(&mut z, id as usize));
            Spur::neu(z)
        });
    }

    /// Mel-Spektrum aus dem Vorprogramm, das dem Modell beiliegt. Es rechnet mit auf 8 Bit gerundeten Tabellen, und der
    /// Klangteil passt genau dazu: 4,61 statt 4,77 % Wortfehler auf FLEURS dev (363 Aufnahmen), 4,86 statt 4,94 % auf dem Prüfsatz (434).
    fn spektrum(&mut self, samples: &[f32]) -> Result<[Feld; 2], String> {
        self.ton.leeren();
        self.ton.f32_mut()[..samples.len()].copy_from_slice(samples);
        self.ton_laenge.i32_mut()[0] = samples.len() as i32;
        self.vor.rechnen(&[("audio_signal", &self.ton), ("audio_length", &self.ton_laenge)], ["mel", "mel_length"])
    }

    /// Klangbild eines Stücks von höchstens 15 s, Rahmen für Rahmen.
    pub fn hoeren(&mut self, samples: &[f32]) -> Result<Vec<f32>, String> {
        let [mel, n] = self.spektrum(samples)?;
        self.klangbild(&mel, &n)
    }

    /// Dasselbe mit dem eigenen, genauer gerechneten Spektrum. Nur für den Vergleich in `vellum-validate`.
    pub fn hoeren_eigen(&mut self, mel: &mut Mel, samples: &[f32]) -> Result<Vec<f32>, String> {
        let n = rahmen(samples.len()).min(RAHMEN);
        let werte = mel.rechnen(samples, n);
        let (mut feld, mut laenge) = (Feld::neu(&[1, BAENDER, RAHMEN], Typ::F32)?, Feld::neu(&[1], Typ::I32)?);
        feld.leeren();
        let schritt = feld.schritte()[1];
        for (b, zeile) in feld.f32_mut().chunks_mut(schritt).enumerate() {
            for (z, r) in zeile.iter_mut().zip(werte.chunks_exact(BAENDER)) {
                *z = r[b];
            }
        }
        laenge.i32_mut()[0] = n as i32;
        self.klangbild(&feld, &laenge)
    }

    fn klangbild(&mut self, mel: &Feld, laenge: &Feld) -> Result<Vec<f32>, String> {
        let noetig = laenge.i32()[0].max(0) as usize;
        let [klang, laenge] = match self.kurz.as_mut().filter(|k| noetig <= k.1.form()[2]) {
            Some((teil, feld)) => {
                let (n, von, nach) = (feld.form()[2], mel.schritte()[1], feld.schritte()[1]);
                for (z, q) in feld.f32_mut().chunks_mut(nach).zip(mel.f32().chunks(von)) {
                    z[..n].copy_from_slice(&q[..n]);
                }
                teil.da()?.rechnen(&[("mel", feld), ("mel_length", laenge)], KLANGBILD)?
            }
            None => self.voll.da()?.rechnen(&[("mel", mel), ("mel_length", laenge)], KLANGBILD)?,
        };
        let gueltig = (laenge.i32()[0].max(0) as usize).min(klang.form()[2]);
        let schritte = klang.schritte().to_vec();
        let quelle = klang.f32();
        let mut dicht = vec![0.0; gueltig * KLANG];
        for (t, zeile) in dicht.chunks_exact_mut(KLANG).enumerate() {
            for (k, z) in zeile.iter_mut().enumerate() {
                *z = quelle[k * schritte[1] + t * schritte[2]];
            }
        }
        Ok(dicht)
    }

    pub fn erkennen(&mut self, samples: &[f32]) -> Result<String, String> {
        self.erkennen_mit(samples, Self::hoeren)
    }

    pub fn erkennen_mit(&mut self, samples: &[f32], mut hoeren: impl FnMut(&mut Self, &[f32]) -> Result<Vec<f32>, String>) -> Result<String, String> {
        let mut texte = Vec::new();
        for teil in crate::schnitt::teilen(samples, FENSTER) {
            let klang = hoeren(self, &samples[teil])?;
            let stuecke = self.tdt.lesen(&klang, &mut self.tdt.anfang());
            texte.push(self.worte.text(stuecke.iter().map(|s| s.id)));
        }
        texte.retain(|t| !t.is_empty());
        Ok(texte.join(" "))
    }

    /// Hört ein Stück von höchstens 15 s.
    ///
    /// Solange es nur wenige Wörter sind, liest das Modell das Gehörte ein zweites Mal, eingestimmt auf die gewählte Sprache. Sicher ist, was
    /// beide Male gleich lautet: Uneingestimmt rät es fremde Wörter, eingestimmt lässt es gern das erste weg. Das kostet kaum Zeit, denn der
    /// Klangteil rechnet nur einmal.
    pub fn mit_zeiten(&mut self, samples: &[f32]) -> Result<Gehoert, String> {
        let uhr = Instant::now();
        if samples.len() > VORLAUF {
            self.voll.bereitstellen();
        }
        let [mel, n] = self.spektrum(samples)?;
        let bis_mel = uhr.elapsed().as_secs_f64();
        let klang = self.klangbild(&mel, &n)?;
        let bis_klang = uhr.elapsed().as_secs_f64();
        let stuecke = self.tdt.nachlesen(&klang, self.spur.get_or_insert_with(|| Spur::neu(self.tdt.anfang())));
        let worte = self.zu_worten(&stuecke);
        let sicher = match self.eingestimmt.as_mut().filter(|_| (1..=WENIGE).contains(&worte.len())) {
            Some(s) => {
                let zweite = self.tdt.nachlesen(&klang, s);
                einig(&worte, &self.zu_worten(&zweite))
            }
            None => worte.len(),
        };
        let bis_wort = uhr.elapsed().as_secs_f64();
        self.dauer = [bis_mel, bis_klang - bis_mel, bis_wort - bis_klang].map(|s| s * 1000.0);
        let (mut enden, mut gewiss) = (Vec::new(), Vec::<f32>::new());
        for s in &stuecke {
            let bis = (s.rahmen + 1) as f64 * 0.08;
            let t = self.worte.text([s.id]);
            // Satzzeichen erscheinen oft erst in der Pause danach und gehören nicht zur Dauer des Worts.
            if enden.is_empty() || self.worte.beginnt_wort(s.id) {
                enden.push(bis);
                gewiss.push(s.gewiss);
            } else if t.chars().any(char::is_alphanumeric) {
                *enden.last_mut().unwrap() = bis;
                let g = gewiss.last_mut().unwrap();
                *g = g.min(s.gewiss);
            }
        }
        Ok(Gehoert { text: self.worte.text(stuecke.iter().map(|s| s.id)), enden, sicher, gewiss })
    }

    fn zu_worten(&self, stuecke: &[Stueck]) -> Vec<String> {
        self.worte.text(stuecke.iter().map(|s| s.id)).split_whitespace().map(String::from).collect()
    }

    pub fn wortteil(&self) -> &Tdt {
        &self.tdt
    }
}
