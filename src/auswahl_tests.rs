use super::*;
use std::cell::RefCell;

struct Feld {
    s: Stand,
    /// Das Feld nimmt nichts an, meldet aber keinen Fehler.
    taub: bool,
    einzeilig: bool,
    geschrieben: Vec<String>,
}

fn feld(davor: &str, auswahl: &str, danach: &str) -> Feld {
    let l = |t: &str| t.encode_utf16().count();
    let text = format!("{davor}{auswahl}{danach}").encode_utf16().collect();
    Feld { s: Stand { text, ab: l(davor), laenge: l(auswahl) }, taub: false, einzeilig: false, geschrieben: Vec::new() }
}

impl Zielfeld for Feld {
    fn lesen(&mut self) -> Option<Stand> {
        Some(self.s.clone())
    }
    fn waehlen(&mut self, _: usize, _: usize) -> bool {
        unreachable!("die Auswahl gehört dem Menschen")
    }
    fn mehrzeilig(&self) -> bool {
        !self.einzeilig
    }
    fn schreiben(&mut self, text: &str, soll: &Stand) -> Result<(), String> {
        self.geschrieben.push(text.into());
        if !self.taub {
            self.s = soll.clone();
        }
        Ok(())
    }
}

/// Zählt Wörter statt Stücke und antwortet mit einer festen Regel.
struct Modell<F: Fn(&str) -> Option<String>>(F, RefCell<Vec<String>>);

impl<F: Fn(&str) -> Option<String>> Verbesserer for Modell<F> {
    fn stuecke(&self, t: &str) -> usize {
        t.split_whitespace().count()
    }
    fn verbessern(&self, t: &str) -> Result<Option<String>, String> {
        self.1.borrow_mut().push(t.into());
        Ok((self.0)(t))
    }
}

fn mit<F: Fn(&str) -> Option<String>>(f: F) -> Modell<F> {
    Modell(f, RefCell::default())
}

fn lauf(f: &mut Feld, m: &dyn Verbesserer) -> (Ausgang, String) {
    let a = ausfuehren(f, m, || false);
    (a, String::from_utf16(&f.s.text).unwrap())
}

#[test]
fn ersetzt_genau_die_auswahl_samt_rand() {
    let m = mit(|t| Some(t.replace("ein brief", "einen Brief")));
    let mut f = feld("Vorher. ", " \n ich habe ein brief geschrieben \t", "\nDanach.");
    assert_eq!(lauf(&mut f, &m), (Ausgang::Ersetzt, "Vorher.  \n Ich habe einen Brief geschrieben. \t\nDanach.".into()));
    assert_eq!(m.1.take(), ["ich habe ein brief geschrieben"]);
}

#[test]
fn mitten_im_satz_kommt_kein_punkt_dazu() {
    let m = mit(|t| Some(t.replace("grosse", "große") + "."));
    let mut f = feld("Das ist eine ", "grosse aufgabe", " für alle.");
    assert_eq!(lauf(&mut f, &m).1, "Das ist eine große aufgabe für alle.");
}

#[test]
fn zeilen_und_zerlegte_umlaute_bleiben() {
    let m = mit(|t| Some(t.into()));
    let mut f = feld("", "scho\u{308}nes wetter\n\nheute. morgen auch", "");
    assert_eq!(lauf(&mut f, &m), (Ausgang::Ersetzt, "Schönes wetter\n\nheute. Morgen auch.".into()));
    assert_eq!(m.1.take(), ["schönes wetter", "heute. morgen auch"]);
}

#[test]
fn nichts_wird_geschrieben_wenn_etwas_nicht_stimmt() {
    let gleich = mit(|t| Some(t.into()));
    let erfunden = mit(|t| Some(format!("{t} Hurry Harry.")));
    let lang = "wort ".repeat(401);
    for (mut f, m, soll) in [
        (feld("a", "", "b"), &gleich as &dyn Verbesserer, Ausgang::NichtsMarkiert),
        (feld("a", " \n", "b"), &gleich, Ausgang::NichtsMarkiert),
        (feld("", &lang, ""), &gleich, Ausgang::ZuLang),
        (feld("", "Das ist gut.", ""), &gleich, Ausgang::Unveraendert),
        (feld("", "Das ist gut.", ""), &erfunden, Ausgang::Verworfen),
        (feld("", "das ist gut", ""), &mit(|_| None), Ausgang::Verworfen),
    ] {
        assert_eq!(ausfuehren(&mut f, m, || false), soll);
        assert!(f.geschrieben.is_empty());
    }
    let mut f = feld("", "das ist gut", "");
    assert_eq!(ausfuehren(&mut f, &gleich, || true), Ausgang::Ueberholt);
    assert!(f.geschrieben.is_empty());
}

#[test]
fn vorab_faellt_auf_was_nicht_geht() {
    let mut f = feld("", "eins\nzwei", "");
    assert_eq!(vorab(&mut f), None);
    f.einzeilig = true;
    assert_eq!(vorab(&mut f), Some(Ausgang::MehrereZeilen));
    assert_eq!(vorab(&mut feld("eins", "", "")), Some(Ausgang::NichtsMarkiert));
}

#[test]
fn unbestaetigtes_wird_nur_einmal_gesendet() {
    let mut f = feld("", "das ist gut", "");
    f.taub = true;
    assert_eq!(ausfuehren(&mut f, &mit(|t| Some(t.into())), || false), Ausgang::Unbestaetigt);
    assert_eq!(f.geschrieben.len(), 1);
}

#[test]
fn anfragen_verlieren_nichts() {
    let zaehlen = |t: &str| t.split_whitespace().count();
    let satz = "eins zwei drei vier fünf sechs sieben acht neun zehn elf zwölf dreizehn vierzehn fünfzehn sechzehn. ";
    let text = format!("Kurz. {satz}{}ende\r\nneu  und", "lang ".repeat(200));
    let t = anfragen(&text, &zaehlen).unwrap();
    assert_eq!(t.iter().map(|(a, b)| format!("{a}{b}")).collect::<String>(), text);
    assert!(t.iter().all(|(a, _)| zaehlen(a) <= JE_ANFRAGE && !a.contains('\n')));
    assert!(t[0].0.starts_with("Kurz. eins") && t[0].0.ends_with("sechzehn."));
    assert_eq!(anfragen("zu lang", &|_| 999), None);
}

/// Die Fälle aus den Tests von Vellum 1.
#[test]
fn plausibel_wie_vellum_1() {
    let brief = "ich habe gestern ein brief geschrieben und das war sehr gut gelaufen .";
    let bericht = "Wir müssen morgen den vollständigen Bericht an die Forschungsgruppe senden.";
    let dosis = "Nehmen Sie 50 mg BPC157 am Abend.";
    for (neu, alt) in [
        ("Ich habe gestern einen Brief geschrieben und das war sehr gut gelaufen.", brief),
        ("Hallo, wie geht es dir.", "hallo wie geht es dir"),
        ("Den Brief habe ich heute geschrieben.", "Heute habe ich den Brief geschrieben."),
        ("Gasproduktion", "Grassproduktion"),
        ("Nehmen Sie 50 mg BPC157 am Abend!", dosis),
        ("Ich habe keine Schmerzen!", "ich habe keine schmerzen."),
        ("Nehmen Sie 50 mg und trinken Sie 100 ml!", "Nehmen Sie 50 mg und trinken Sie 100 ml."),
    ] {
        assert!(plausibel(neu, alt), "{neu}");
    }
    let lang = brief.to_string() + &" und mehr".repeat(12);
    for (neu, alt) in [
        ("Ich habe gestern ein Brief geschrieben und das war sehr gut gelaufen .Hurry Harry.", brief),
        (&lang, brief),
        ("", brief),
        ("Wir müssen senden.", bericht),
        ("Morgen bleiben sie im Büro.", "Heute gehen wir nach Hause."),
        ("Nehmen Sie 500 mg BPC157 am Abend.", dosis),
        ("Nehmen Sie 50 mg BPC156 am Abend.", dosis),
        ("Nehmen Sie 50 kg BPC157 am Abend.", dosis),
        ("Nehmen Sie 100 mg und 50 mg.", "Nehmen Sie 50 mg und 100 mg."),
        ("Wir treffen uns um 8.", "Wir treffen uns morgen."),
        ("Ich habe heute Schmerzen.", "Ich habe heute keine Schmerzen."),
        ("Ja, ich nehme es.", "Nein, ich nehme es."),
        ("Der Anteil beträgt 50‰.", "Der Anteil beträgt 50%."),
        ("Das Ägemälde hängt dort.", "Das Ölgemälde hängt dort."),
    ] {
        assert!(!plausibel(neu, alt), "{neu}");
    }
}
