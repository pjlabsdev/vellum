//! Zufallstests: tausende unsinnige Abläufe, dazu Bedingungen, die immer gelten müssen. Die Saat steht in jeder Fehlermeldung.
//! `VELLUM_ZUFALL=100000 cargo test --release --test zufall` prüft gründlicher.
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use vellum::anhang::Anhang;
use vellum::einstellungen::{Einstellungen, Kombination, Modus, WAHL};
use vellum::korrektur::{self, Korrektur};
use vellum::kuerzel::{Druck, Kuerzel, Signal};
use vellum::live::{Sitzung, Stand, Zielfeld};
use vellum::verlauf::Verlauf;

struct Zufall(u64);

impl Zufall {
    fn zahl(&mut self, bis: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % bis
    }

    fn aus<T: Copy>(&mut self, liste: &[T]) -> T {
        liste[self.zahl(liste.len())]
    }

    fn text(&mut self, hoechstens: usize) -> String {
        const STUECKE: [&str; 38] = [
            "Hallo", "Welt", "ähm", "äh,", "neue", "Zeile", "Zeile.", "neuer", "Absatz.", "lösch", "Lösch", "das", "das.", "es.", "eine", "Million", "zweihunderttausend", "null", "Komma", "neun",
            "dritten", "März", "14.30", "Uhr.", "zweihundert.000", "👋🏽", "e\u{301}", "👨‍👩‍👧", "ß", "İ", ",", "...", "?!", "\n", "\u{200D}", "wenn", "Ja,", "9999999999999999999999",
        ];
        (0..self.zahl(hoechstens + 1)).map(|_| self.aus(&STUECKE)).collect::<Vec<_>>().join(self.aus(&[" ", " ", " ", "", "  "]))
    }
}

/// Führt `lauf` mit vielen Saaten aus. Eine fehlgeschlagene Bedingung nennt ihre Saat.
fn viele(lauf: impl Fn(&mut Zufall) + std::panic::RefUnwindSafe) {
    let n = std::env::var("VELLUM_ZUFALL").ok().and_then(|n| n.parse().ok()).unwrap_or(3000u64);
    for saat in 1..=n {
        let gut = std::panic::catch_unwind(|| lauf(&mut Zufall(saat.wrapping_mul(0x9E37_79B9_7F4A_7C15))));
        assert!(gut.is_ok(), "Saat {saat}");
    }
}

/// Ein Textfeld, das wie eine App reagiert.
#[derive(Clone)]
struct Feld(Rc<RefCell<Stand>>);

impl Zielfeld for Feld {
    fn lesen(&mut self) -> Option<Stand> {
        Some(self.0.borrow().clone())
    }
    fn waehlen(&mut self, ab: usize, laenge: usize) -> bool {
        let mut s = self.0.borrow_mut();
        assert!(ab + laenge <= s.text.len(), "Auswahl hinter dem Ende");
        (s.ab, s.laenge) = (ab, laenge);
        true
    }
    fn mitten(&self) -> bool {
        true
    }
    fn schreiben(&mut self, text: &str, _: &Stand) -> Result<(), String> {
        let mut s = self.0.borrow_mut();
        let (ab, l) = (s.ab, s.laenge);
        s.text.splice(ab..ab + l, text.encode_utf16());
        (s.ab, s.laenge) = (ab + text.encode_utf16().count(), 0);
        Ok(())
    }
}

/// Ein Feld mit etwas Text davor, etwas Markiertem und etwas dahinter.
fn feld(z: &mut Zufall) -> (Feld, [String; 3]) {
    let t = [z.text(4), z.text(2), z.text(4)];
    let n = |t: &str| t.encode_utf16().count();
    (Feld(Rc::new(RefCell::new(Stand { ab: n(&t[0]), laenge: n(&t[1]), text: t.concat().encode_utf16().collect() }))), t)
}

fn inhalt(f: &Feld) -> String {
    String::from_utf16(&f.0.borrow().text).expect("halbes Zeichen im Feld")
}

#[test]
fn live_text_laesst_alles_andere_in_ruhe() {
    viele(|z| {
        let (f, [vor, markiert, nach]) = feld(z);
        let mut s = Sitzung::beginnen(f.clone()).unwrap();
        let mut geschrieben = false;
        for _ in 0..z.zahl(12) {
            let t = z.text(6);
            s.setzen(&t).unwrap();
            geschrieben |= !t.is_empty();
            if !geschrieben {
                continue;
            }
            let ist = inhalt(&f);
            let mitte = ist.strip_prefix(vor.as_str()).and_then(|r| r.strip_suffix(nach.as_str())).unwrap_or_else(|| panic!("Fremdes verändert: {ist:?}"));
            assert!(mitte == t || mitte.strip_prefix(' ') == Some(t.as_str()), "{mitte:?} statt {t:?}");
        }
        if z.zahl(3) == 0 {
            // Tippt jemand dazwischen, fasst Vellum das Feld nicht mehr an.
            let mut fremd = f.0.borrow_mut();
            fremd.text.push(u16::from(b'x'));
            (fremd.ab, fremd.laenge) = (fremd.text.len(), 0);
            drop(fremd);
            let vorher = inhalt(&f);
            assert!(s.setzen("ganz etwas anderes").is_err());
            let _ = s.zuruecknehmen();
            assert_eq!(inhalt(&f), vorher);
        } else {
            s.zuruecknehmen().unwrap();
            assert_eq!(inhalt(&f), [vor, markiert, nach].concat());
        }
    });
}

#[test]
fn angehaengtes_wird_nie_geloescht() {
    viele(|z| {
        let mut a = Anhang::neu(Sitzung::beginnen(Feld(Rc::new(RefCell::new(Stand { text: Vec::new(), ab: 0, laenge: 0 })))).unwrap());
        let f = Feld(Rc::new(RefCell::new(Stand { text: Vec::new(), ab: 0, laenge: 0 })));
        let mut b = Anhang::neu(Sitzung::beginnen(f.clone()).unwrap());
        let mut vorher = String::new();
        for _ in 0..z.zahl(8) {
            let (t, fest) = (z.text(30), z.zahl(2) == 0);
            b.mitschreiben(&t, if fest { 0 } else { 12 }).unwrap();
            let ist = inhalt(&f);
            assert!(ist.starts_with(&vorher), "{vorher:?} wurde {ist:?}");
            vorher = ist;
        }
        // Ein Diktat ohne Zwischenstände kommt genau so an, wie es ist.
        let t = z.text(30);
        a.fertig(&t).unwrap();
        assert!(a.gleicht(&t));
    });
}

#[test]
fn text_uebersteht_jede_aufbereitung() {
    viele(|z| {
        let t = z.text(20);
        let mut liste = Vec::new();
        for _ in 0..z.zahl(4) {
            let _ = korrektur::anlegen(&mut liste, &z.text(2), &z.text(2));
        }
        let e = |von: &str, nach: &str| Korrektur { id: String::new(), von: von.into(), nach: nach.into() };
        // Auch Einträge, die `anlegen` nie zuließe, etwa aus einer von Hand geänderten Datei.
        liste.extend([e("", "x"), e(&z.text(1), "")]);
        let t = korrektur::anwenden(&liste, &vellum::zahlen::schreiben(&t));
        let offen = vellum::befehle::ausfuehren(&t, true, true, true);
        let fertig = vellum::befehle::ausfuehren(&t, true, true, false);
        assert!(offen.chars().count() <= t.chars().count() + 40 && fertig.chars().count() <= t.chars().count() + 40);
        assert_eq!(vellum::befehle::ausfuehren(&t, false, false, false).split_whitespace().collect::<Vec<_>>(), t.split_whitespace().collect::<Vec<_>>());
    });
}

/// Angesagte Satzzeichen in jeder Reihenfolge, auch mit Umbrüchen und „lösch das“ dazwischen.
#[test]
fn satzzeichen_in_jeder_reihenfolge() {
    const W: &[&str] = &[
        "Punkt", "Punkt.", "Komma", "Komma,", "Milchkomma", "Fragezeichen", "Ausrufezeichen!", "Klammer", "auf", "zu", "zu.", "Anführungszeichen", "unten", "oben,", "Bindestrich", "Gedankenstrich", "neue", "Zeile", "Zeile.", "Lösch", "das.", "Zeichen", "5",
        "10%", "Euro", "Haus", "gut,", "der", "ä", "ẞ", "İklammer", "„Komma“",
    ];
    viele(|z| {
        let t = (0..z.zahl(16)).map(|_| z.aus(W)).collect::<Vec<_>>().join(" ");
        for offen in [true, false] {
            let a = vellum::befehle::ausfuehren(&t, true, true, offen);
            assert!(a.chars().count() <= t.chars().count() + 1, "{t} -> {a}");
        }
    });
}

/// Export und Import heben sich auf, und keine Datei bringt den Import zum Absturz.
#[test]
fn woerterbuch_uebersteht_die_tabelle() {
    viele(|z| {
        let mut liste = Vec::new();
        for _ in 0..z.zahl(6) {
            let mut text = || (0..1 + z.zahl(5)).map(|_| z.aus(&["a", "ß", ";", ",", "\t", "\"", " ", "\n", "İ", "=", "Erkannt", "👋🏽"])).collect::<String>();
            let _ = korrektur::anlegen(&mut liste, &text(), &text());
        }
        let mut neu = Vec::new();
        let r = korrektur::einlesen(&mut neu, korrektur::als_tabelle(&liste).as_bytes());
        assert_eq!(r.map_or(0, |e| e.neu), liste.len());
        assert!(liste.iter().zip(&neu).all(|(a, b)| (&a.von, &a.nach) == (&b.von, &b.nach)));
        // Beliebige Bytes stürzen nicht ab und verändern nichts, was schon da ist.
        let roh: Vec<u8> = (0..z.zahl(40)).map(|_| z.aus(&[b'a', b'b', b';', b',', b'"', b'\n', b'\r', b'\t', 0xFF, 0xFE, 0xEF, 0xBB, 0xBF, 0])).collect();
        let _ = korrektur::einlesen(&mut neu, &roh);
        assert!(neu.len() >= liste.len() && liste.iter().zip(&neu).all(|(a, b)| a.nach == b.nach));
    });
}

/// Spielt Tasten, Menü und Diktat gegeneinander aus wie ein Affe an der Tastatur.
#[test]
fn tasten_lassen_das_mikrofon_nie_an() {
    viele(|z| {
        let k = Kombination { taste: 6, zusatz: WAHL };
        let modus = z.aus(&[Modus::Halten, Modus::Umschalten]);
        let mut tasten = Kuerzel::neu(k, modus);
        let (mut an, mut unten) = (false, false);
        let folgt = |s: Option<Signal>, an: &mut bool| match s {
            // Ein Start während der Aufnahme beendet sie, genau wie in `mitschreiben`.
            Some(Signal::Start) => *an = !*an,
            Some(Signal::Stopp | Signal::Abbruch) => *an = false,
            None => {}
        };
        for _ in 0..z.zahl(60) {
            match z.zahl(8) {
                0 | 1 => {
                    let s = tasten.druck(Druck::Ab { wiederholt: unten }, 6, WAHL).0;
                    unten = true;
                    folgt(s, &mut an);
                }
                2 | 3 if unten => {
                    let s = tasten.druck(Druck::Auf, 6, z.aus(&[WAHL, 0])).0;
                    unten = false;
                    folgt(s, &mut an);
                    assert!(modus != Modus::Halten || !an, "Taste oben, Mikrofon noch an");
                }
                4 => {
                    folgt(tasten.druck(Druck::Ab { wiederholt: false }, 53, 0).0, &mut an);
                    tasten.druck(Druck::Auf, 53, 0);
                }
                5 => {
                    let s = tasten.aussetzer();
                    folgt(s, &mut an);
                }
                // Andere Tasten gehen immer durch.
                6 => assert_eq!(tasten.druck(Druck::Ab { wiederholt: false }, 7, WAHL), (None, false)),
                // Das Diktat meldet, wie es steht.
                _ => tasten.laeuft(an),
            }
        }
    });
}

fn ordner(name: &str) -> PathBuf {
    let o = std::env::temp_dir().join(format!("vellum-zufall-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&o);
    std::fs::create_dir_all(&o).unwrap();
    o
}

/// Kaputte Dateien dürfen stören, aber nie zum Absturz führen und nie überschrieben werden.
#[test]
fn beschaedigte_dateien_bleiben_liegen() {
    let o = ordner("dateien");
    let v = Verlauf::neu(&o, 30);
    v.anfuegen("Mein Text", 0.0).unwrap();
    Einstellungen::default().sichern(&o).unwrap();
    let gut = ["verlauf.bin", "verlauf.key", "einstellungen.json"].map(|n| (n, std::fs::read(o.join(n)).unwrap()));
    let mut z = Zufall(7);
    for _ in 0..400 {
        let (name, inhalt) = &gut[z.zahl(3)];
        let mut b = inhalt.clone();
        match z.zahl(3) {
            0 => b.truncate(z.zahl(b.len())),
            1 => {
                let i = z.zahl(b.len());
                b[i] ^= 1 << z.zahl(8);
            }
            _ => b = (0..z.zahl(200)).map(|_| z.zahl(256) as u8).collect(),
        }
        std::fs::write(o.join(name), &b).unwrap();
        let _ = Einstellungen::laden(&o);
        if v.laden(1.0).is_err() {
            assert!(v.anfuegen("Neu", 1.0).is_err());
            if *name != "einstellungen.json" {
                assert_eq!(std::fs::read(o.join(name)).unwrap(), b, "{name} überschrieben");
            }
        }
        for (n, inhalt) in &gut {
            std::fs::write(o.join(n), inhalt).unwrap();
        }
    }
    assert_eq!(v.laden(1.0).unwrap()[0].text, "Mein Text");
    std::fs::remove_dir_all(&o).unwrap();
}

/// Wie die Aufnahme einer kaputten oder fremden Datei.
#[test]
fn unsinnige_tondateien_stuerzen_nicht_ab() {
    let gut = vellum::wav::schreiben(&[0.1; 500]);
    viele(|z| {
        let mut b = gut.clone();
        for _ in 0..1 + z.zahl(6) {
            let i = z.zahl(b.len().min(60));
            b[i] = z.zahl(256) as u8;
        }
        b.truncate(z.zahl(b.len() + 1));
        let _ = vellum::wav::aus_bytes(&b);
    });
}
