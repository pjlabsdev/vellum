//! Was Vellum gerade an Speicher, Rechenzeit und Strom verbraucht, für die Seite „Leistung“ im Entwicklermodus. Alles kommt vom Kern von
//! macOS und gilt nur für Vellum selbst. Den Strom der Neural Engine gibt er ohne Verwalterrechte nicht heraus, deshalb steht er nirgends.
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

/// So viele Werte behält der Verlauf, einen je Sekunde.
pub const PROBEN: usize = 120;

/// Belegter Speicher in Bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speicher {
    /// Dieselbe Zahl wie in der Aktivitätsanzeige.
    pub belegt: u64,
    /// Der höchste Stand von `belegt` seit dem Start.
    pub spitze: u64,
    /// Der Teil von `belegt`, den die Modelle auf der Neural Engine brauchen.
    pub neural: u64,
}

/// Verbrauch seit dem Start von Vellum.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Verbrauch {
    /// Rechenzeit aller Kerne in Sekunden.
    pub rechenzeit: f64,
    /// Strom des Prozessors in Joule; fehlt, wo macOS ihn nicht zählt.
    pub joule: Option<f64>,
}

impl Verbrauch {
    pub fn seit(self, vorher: Self) -> Self {
        let joule = self.joule.zip(vorher.joule).map(|(a, b)| (a - b).max(0.0));
        Self { rechenzeit: (self.rechenzeit - vorher.rechenzeit).max(0.0), joule }
    }
}

/// Der Stand zu einem Zeitpunkt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub speicher: Speicher,
    /// Auslastung in Prozent, 100 ist ein ganzer Kern. Fehlt beim ersten Wert, denn sie gilt für die Zeit seit dem vorigen.
    pub prozessor: Option<f64>,
    pub watt: Option<f64>,
}

/// Sammelt die Proben der letzten Zeit.
#[derive(Default)]
pub struct Messer {
    vorher: Option<(Instant, Verbrauch)>,
    pub proben: Vec<Probe>,
}

impl Messer {
    pub fn messen(&mut self) {
        if let (Some(s), Some(v)) = (speicher(), verbrauch()) {
            self.dazu(Instant::now(), s, v);
        }
    }

    fn dazu(&mut self, jetzt: Instant, speicher: Speicher, v: Verbrauch) {
        let seit = self.vorher.replace((jetzt, v)).map(|(wann, alt)| (jetzt.duration_since(wann).as_secs_f64(), v.seit(alt))).filter(|s| s.0 > 0.0);
        if self.proben.len() == PROBEN {
            self.proben.remove(0);
        }
        self.proben.push(Probe { speicher, prozessor: seit.map(|(s, v)| 100.0 * v.rechenzeit / s), watt: seit.and_then(|(s, v)| Some(v.joule? / s)) });
    }
}

/// Was ein Diktat gekostet hat, vom Druck auf die Tasten bis zum fertigen Text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bilanz {
    /// Länge der Aufnahme in Sekunden.
    pub ton: f64,
    /// Millisekunden vom Ende der Aufnahme, bis alles fertig war.
    pub fertig_ms: f64,
    pub verbrauch: Option<Verbrauch>,
}

/// Lage eines Sprachmodells, geschrieben von dem Faden, der es benutzt.
pub struct Modellstand {
    fenster: AtomicUsize,
    laedt: AtomicBool,
    /// Bits einer Kommazahl, 0 heißt noch nie gehört.
    ms: AtomicU64,
    /// Alle Durchgänge seit dem Start und ihre Dauer in Mikrosekunden, zum Vergleichen im Prüfprogramm.
    alle: AtomicU64,
    us: AtomicU64,
}

/// Dasselbe zum Anzeigen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Modelllage {
    /// Länge des geladenen Fensters in Sekunden.
    pub fenster: Option<usize>,
    pub laedt: bool,
    /// Dauer des letzten Durchgangs.
    pub ms: Option<f64>,
}

pub static SCHNELL: Modellstand = Modellstand::neu();
pub static GENAU: Modellstand = Modellstand::neu();

impl Modellstand {
    const fn neu() -> Self {
        Self { fenster: AtomicUsize::new(0), laedt: AtomicBool::new(false), ms: AtomicU64::new(0), alle: AtomicU64::new(0), us: AtomicU64::new(0) }
    }

    /// Dieses Fenster ist geladen, `None` heißt keines.
    pub fn geladen(&self, sekunden: Option<usize>) {
        self.fenster.store(sekunden.unwrap_or(0), Relaxed);
        self.laedt.store(false, Relaxed);
    }

    pub fn laedt(&self) {
        self.laedt.store(true, Relaxed);
    }

    pub fn gehoert(&self, seit: Instant) {
        self.alle.fetch_add(1, Relaxed);
        self.us.fetch_add(seit.elapsed().as_micros() as u64, Relaxed);
        self.ms.store((seit.elapsed().as_secs_f64() * 1000.0).to_bits(), Relaxed);
    }

    /// Wie oft das Modell seit dem Start gehört hat und wie viele Sekunden das zusammen dauerte.
    pub fn bisher(&self) -> (u64, f64) {
        (self.alle.load(Relaxed), self.us.load(Relaxed) as f64 / 1e6)
    }

    pub fn lage(&self) -> Modelllage {
        let (fenster, ms) = (self.fenster.load(Relaxed), self.ms.load(Relaxed));
        Modelllage { fenster: (fenster > 0).then_some(fenster), laedt: self.laedt.load(Relaxed), ms: (ms > 0).then(|| f64::from_bits(ms)) }
    }
}

/// Bytes, wie die Aktivitätsanzeige sie schreibt.
pub fn groesse(bytes: u64) -> (String, &'static str) {
    let mb = bytes as f64 / f64::from(1 << 20);
    if mb < 1000.0 { (format!("{mb:.0}"), "MB") } else { (komma(mb / 1024.0, 1), "GB") }
}

/// Zahl mit deutschem Komma.
pub fn komma(wert: f64, stellen: usize) -> String {
    format!("{wert:.stellen$}").replace('.', ",")
}

#[cfg(target_os = "macos")]
mod kern {
    use super::{Speicher, Verbrauch};
    use std::sync::OnceLock;

    /// `TASK_VM_INFO` bis zur dritten Erweiterung, in Feldern zu 8 Byte. Neuere Felder hängt macOS nur hinten an.
    const FELDER: usize = 42;
    const TASK_VM_INFO: u32 = 22;
    const BELEGT: usize = 18;
    const SPITZE: usize = 21;
    /// Im Hauptspeicher und zusammengepresst.
    const NEURAL: [usize; 2] = [38, 39];

    /// `rusage_info_v6` hinter der Kennung von 16 Byte, in Feldern zu 8 Byte.
    const RUSAGE_INFO_V6: i32 = 6;
    const ANWENDER: usize = 2;
    const SYSTEM: usize = 3;
    const NANOJOULE: usize = 42;
    const LANG: usize = 58;

    #[repr(C)]
    struct Zeitbasis {
        zaehler: u32,
        nenner: u32,
    }

    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(wer: u32, was: u32, aus: *mut u32, laenge: *mut u32) -> i32;
        fn proc_pid_rusage(wer: i32, art: i32, aus: *mut u64) -> i32;
        fn mach_timebase_info(aus: *mut Zeitbasis) -> i32;
    }

    pub fn speicher() -> Option<Speicher> {
        let (mut f, mut n) = ([0u64; FELDER], 2 * FELDER as u32);
        // SAFETY: `n` nennt den Platz in `f` in Schritten zu 4 Byte, mehr schreibt macOS nicht.
        let r = unsafe { task_info(mach_task_self_, TASK_VM_INFO, f.as_mut_ptr().cast(), &mut n) };
        (r == 0 && n >= 2 * FELDER as u32).then(|| Speicher { belegt: f[BELEGT], spitze: f[SPITZE].max(f[BELEGT]), neural: NEURAL.iter().map(|&i| f[i]).sum() })
    }

    /// Sekunden je Schritt der Uhr, in der macOS Rechenzeit zählt.
    fn schritt() -> f64 {
        static SCHRITT: OnceLock<f64> = OnceLock::new();
        *SCHRITT.get_or_init(|| {
            let mut z = Zeitbasis { zaehler: 1, nenner: 1 };
            // SAFETY: füllt nur die beiden Zahlen.
            unsafe { mach_timebase_info(&mut z) };
            f64::from(z.zaehler) / f64::from(z.nenner.max(1)) / 1e9
        })
    }

    pub fn verbrauch() -> Option<Verbrauch> {
        let mut f = [0u64; LANG];
        // SAFETY: `rusage_info_v6` ist genau 464 Byte lang, so viel wie `f`.
        let r = unsafe { proc_pid_rusage(std::process::id() as i32, RUSAGE_INFO_V6, f.as_mut_ptr()) };
        (r == 0).then(|| Verbrauch { rechenzeit: (f[ANWENDER] + f[SYSTEM]) as f64 * schritt(), joule: (f[NANOJOULE] > 0).then(|| f[NANOJOULE] as f64 / 1e9) })
    }
}

#[cfg(target_os = "macos")]
pub use kern::{speicher, verbrauch};

#[cfg(not(target_os = "macos"))]
pub fn speicher() -> Option<Speicher> {
    None
}

#[cfg(not(target_os = "macos"))]
pub fn verbrauch() -> Option<Verbrauch> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn auslastung_gilt_fuer_die_zeit_dazwischen() {
        let (mut m, los) = (Messer::default(), Instant::now());
        let v = |rechenzeit, joule| Verbrauch { rechenzeit, joule };
        m.dazu(los, Speicher::default(), v(10.0, Some(5.0)));
        assert_eq!((m.proben[0].prozessor, m.proben[0].watt), (None, None));
        m.dazu(los + Duration::from_secs(2), Speicher::default(), v(13.0, Some(9.0)));
        assert_eq!((m.proben[1].prozessor, m.proben[1].watt), (Some(150.0), Some(2.0)));
        m.dazu(los + Duration::from_secs(3), Speicher::default(), v(13.0, None));
        assert_eq!((m.proben[2].prozessor, m.proben[2].watt), (Some(0.0), None));
        for i in 4..400 {
            m.dazu(los + Duration::from_secs(i), Speicher { belegt: i, ..Default::default() }, v(13.0, None));
        }
        assert_eq!((m.proben.len(), m.proben[PROBEN - 1].speicher.belegt), (PROBEN, 399));
    }

    #[test]
    fn groessen_wie_in_der_aktivitaetsanzeige() {
        let g = |mb: u64| { let (z, e) = groesse(mb << 20); format!("{z} {e}") };
        assert_eq!([g(0), g(545), g(1000), g(2553)], ["0 MB", "545 MB", "1,0 GB", "2,5 GB"]);
    }

    #[test]
    fn modell_kommt_und_geht() {
        let m = Modellstand::neu();
        assert_eq!(m.lage(), Modelllage::default());
        m.laedt();
        assert!(m.lage().laedt);
        m.geladen(Some(9));
        // Nicht genau jetzt: Zwei Blicke auf die Uhr können gleich ausfallen, und 0 heißt noch nie gehört.
        m.gehoert(Instant::now() - Duration::from_millis(5));
        assert!(!m.lage().laedt && m.lage().fenster == Some(9) && m.lage().ms.is_some());
        m.geladen(None);
        assert_eq!(m.lage().fenster, None);
    }

    /// Stimmen die Stellen in den Feldern von macOS, wächst jeder Wert mit dem, was dieser Test verbraucht.
    #[cfg(target_os = "macos")]
    #[test]
    fn misst_sich_selbst() {
        let (s, v) = (speicher().unwrap(), verbrauch().unwrap());
        let voll = std::hint::black_box(vec![1u8; 300 << 20]);
        let uhr = Instant::now();
        let mut x = 1u64;
        while uhr.elapsed() < Duration::from_millis(300) {
            x = std::hint::black_box(x.wrapping_mul(3));
        }
        let (s2, v2) = (speicher().unwrap(), verbrauch().unwrap().seit(v));
        assert!(s2.belegt > s.belegt + (250 << 20) && s2.spitze >= s2.belegt, "{s:?} {s2:?}");
        // Andere Tests laufen zugleich, mehr darf es also sein.
        assert!(v2.rechenzeit > 0.2 && v2.rechenzeit < 30.0, "{v2:?}");
        drop(voll);
    }
}
