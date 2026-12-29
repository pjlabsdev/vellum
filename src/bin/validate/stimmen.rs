//! Sätze mit den Stimmen des Mac sprechen, von beiden Modellen hören lassen und durch dieselbe Aufbereitung schicken wie ein Diktat.
//! Gezeigt wird jede Zeile, die nicht genau so dasteht wie erwartet. Eine Stimme aus dem Rechner ersetzt keinen Menschen, aber sie sagt jedes Mal dasselbe.
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use vellum::cohere_gross::CohereGross;
use vellum::coreml::Einheit;
use vellum::einstellungen::Einstellungen;
use vellum::mac::diktat::{Diktat, Ordner, Zustand};
use vellum::mac::genau::Genau;
use vellum::mac::vorspiel::{Probefeld, vorspielen};
use vellum::parakeet::Parakeet;
use vellum::schnell::Schnellmodell;
use vellum::wer::{abstand, normal};

const STIMMEN: [&str; 3] = ["Anna", "Flo (Deutsch (Deutschland))", "Reed (Deutsch (Deutschland))"];

/// Name, gesprochen und geschrieben; `|` steht für eine kurze Pause.
const SAETZE: &[(&str, &str, &str)] = &[
    ("zahl-1", "Die Rechnung beträgt eintausendzweihundertfünfzig Euro.", "Die Rechnung beträgt 1250 Euro."),
    ("zahl-2", "Der Wert liegt bei null Komma eins neun null.", "Der Wert liegt bei 0,190."),
    ("zahl-3", "Wir treffen uns am dritten März um vierzehn Uhr dreißig.", "Wir treffen uns am 3. März um 14:30 Uhr."),
    ("zahl-4", "Das kostet neunzehn Euro neunundneunzig.", "Das kostet 19,99 Euro."),
    (
        "zahl-5",
        "Der Umsatz stieg um zwölf Komma fünf Prozent auf eine Million zweihunderttausend Euro.",
        "Der Umsatz stieg um 12,5 Prozent auf 1.200.000 Euro.",
    ),
    ("zahl-6", "Im Jahr neunzehnhundertneunundachtzig fiel die Mauer.", "Im Jahr 1989 fiel die Mauer."),
    ("zahl-7", "Ich habe zwei Hunde und eine Katze.", "Ich habe zwei Hunde und eine Katze."),
    ("zahl-8", "In der Nacht hatte es minus fünf Grad.", "In der Nacht hatte es minus 5 Grad."),
    ("zahl-9", "Das Zimmer ist zwei Komma vier Meter hoch.", "Das Zimmer ist 2,4 Meter hoch."),
    ("befehl-1", "Das ist der erste Satz.|Neue Zeile.|Das ist der zweite Satz.", "Das ist der erste Satz.\nDas ist der zweite Satz."),
    (
        "befehl-2",
        "Sehr geehrte Damen und Herren,|neuer Absatz,|vielen Dank für Ihre Nachricht.",
        "Sehr geehrte Damen und Herren,\n\nvielen Dank für Ihre Nachricht.",
    ),
    (
        "befehl-3",
        "Der Termin ist am Montag.|Der Termin ist am Freitag.|Lösch das.|Der Termin ist am Dienstag.",
        "Der Termin ist am Montag. Der Termin ist am Dienstag.",
    ),
    ("befehl-4", "Bitte lösch das nicht, ich brauche es noch.", "Bitte lösch das nicht, ich brauche es noch."),
    ("befehl-5", "Ich habe eine neue Zeile in die Tabelle eingefügt.", "Ich habe eine neue Zeile in die Tabelle eingefügt."),
    ("befehl-6", "Milch.|Neue Zeile.|Eier.|Neue Zeile.|Butter.", "Milch.\nEier.\nButter."),
    ("füllwort-1", "Ich wollte, ähm, noch fragen, ob du morgen Zeit hast.", "Ich wollte noch fragen, ob du morgen Zeit hast."),
    ("füllwort-2", "Äh, das weiß ich leider nicht.", "Das weiß ich leider nicht."),
    ("füllwort-3", "Wir brauchen, äh, drei Stühle und einen Tisch.", "Wir brauchen drei Stühle und einen Tisch."),
    ("füllwort-4", "Das ist, ähm, eigentlich ganz gut geworden.", "Das ist eigentlich ganz gut geworden."),
    ("füllwort-5", "Er sagte, ähm, dass er später kommt.", "Er sagte, dass er später kommt."),
    ("befehl-7", "Das ist der erste Punkt.|Neue Zeile neue Zeile.|Das ist der zweite Punkt.", "Das ist der erste Punkt.\n\nDas ist der zweite Punkt."),
    ("befehl-8", "Das ist der erste Punkt.|Neue Zeile, neue Zeile,|das ist der zweite Punkt.", "Das ist der erste Punkt.\n\nDas ist der zweite Punkt."),
    ("satz-1", "Können wir das Meeting auf nächste Woche verschieben?", "Können wir das Meeting auf nächste Woche verschieben?"),
    (
        "satz-2",
        "Das Straßenfest in Graz war großartig, obwohl es ständig regnete.",
        "Das Straßenfest in Graz war großartig, obwohl es ständig regnete.",
    ),
    ("satz-3", "Bitte schick mir die Datei per E-Mail an die Buchhaltung.", "Bitte schick mir die Datei per E-Mail an die Buchhaltung."),
    ("satz-4", "Ich nutze Word und Excel auf meinem MacBook.", "Ich nutze Word und Excel auf meinem MacBook."),
    (
        "satz-5",
        "Die Ärztin verschrieb ihm ein Antibiotikum gegen die Lungenentzündung.",
        "Die Ärztin verschrieb ihm ein Antibiotikum gegen die Lungenentzündung.",
    ),
    ("kurz-1", "Ja.", "Ja."),
    ("kurz-2", "Nein, danke.", "Nein, danke."),
    ("kurz-3", "Hallo.", "Hallo."),
    ("pause-1", "Ich gehe heute||||||ins Kino||||||mit meiner Schwester.", "Ich gehe heute ins Kino mit meiner Schwester."),
    ("pause-2", "||||||||||Jetzt fange ich erst an zu sprechen.", "Jetzt fange ich erst an zu sprechen."),
    ("pause-3", "Danach sage ich nichts mehr.||||||||||||||||||||", "Danach sage ich nichts mehr."),
    ("lang", LANG, LANG),
];
/// Länger als das größte Fenster des genauen Modells.
const LANG: &str = "Heute möchte ich über die Planung für das kommende Jahr sprechen. Wir haben im letzten Quartal viele neue Kunden gewonnen. Trotzdem müssen wir sparsam bleiben, weil die Kosten gestiegen sind. Außerdem ziehen wir in ein größeres Büro am Stadtrand um. Dort gibt es genügend Parkplätze und eine Kantine. Die Verträge sind bereits unterschrieben. Bitte packt eure persönlichen Sachen rechtzeitig ein. Wer Fragen hat, meldet sich bei der Verwaltung. Der Umzug beginnt im Februar und dauert ungefähr zwei Wochen. In dieser Zeit arbeiten wir alle von zu Hause. Am Ende möchte ich mich bei allen für die gute Arbeit bedanken.";

/// Mit `nur` allein die Proben, deren Name so beginnt, und immer mit dem Text, wie ihn die Modelle hörten.
pub fn pruefen(parakeet: &str, cohere: &str, ordner: &Path, nur: &[String]) -> Result<(), String> {
    std::fs::create_dir_all(ordner).map_err(|e| e.to_string())?;
    let mut proben = Vec::new();
    for stimme in STIMMEN {
        for &(name, gesprochen, soll) in SAETZE.iter().filter(|s| nur.is_empty() || nur.iter().any(|n| s.0.starts_with(n.as_str()))) {
            let datei = ordner.join(format!("{}-{name}.wav", stimme.split(' ').next().unwrap()));
            if !datei.exists() {
                let text = gesprochen.replace('|', " [[slnc 400]] ");
                let ok =
                    Command::new("say").args(["-v", stimme, "--file-format=WAVE", "--data-format=LEI16@16000", "-o"]).arg(&datei).arg(text).status();
                if !ok.map_err(|e| e.to_string())?.success() {
                    return Err(format!("„{stimme}“ spricht nicht"));
                }
            }
            proben.push((datei.file_stem().unwrap().to_string_lossy().into_owned(), vellum::wav::lesen(&datei)?, soll));
        }
    }
    // Wo nichts gesagt wird, darf auch nichts stehen.
    let mut saat = 1u32;
    let mut rauschen = |staerke: f32| {
        let mut zufall = || {
            saat = saat.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (saat >> 8) as f32 / 8_388_608.0 - 1.0
        };
        (0..80_000).map(|_| zufall() * staerke).collect::<Vec<_>>()
    };
    proben.push(("stille".into(), vec![0.0; 80_000], ""));
    proben.push(("rauschen-leise".into(), rauschen(0.002), ""));
    proben.push(("rauschen-laut".into(), rauschen(0.03), ""));

    let e = Einstellungen::default();
    vellum::vorrang::nehmen();
    let mut schnell = Parakeet::laden(Path::new(parakeet), Einheit::CpuUndNeuralEngine)?;
    let entwuerfe = proben.iter().map(|p| schnell.erkennen(&p.1)).collect::<Result<Vec<_>, _>>()?;
    let mut genau = CohereGross::laden(Path::new(cohere), 160_000)?;
    let mut reihe: Vec<usize> = (0..proben.len()).collect();
    reihe.sort_by_key(|&i| proben[i].1.len());
    let mut texte = vec![String::new(); proben.len()];
    for i in reihe {
        let s = &proben[i].1;
        genau.bereithalten(s.len())?;
        texte[i] = genau.erkennen(s, &entwuerfe[i], e.sprache, &[])?;
    }
    let (mut a, mut b) = (0, 0);
    for (i, (name, _, soll)) in proben.iter().enumerate() {
        for (wer, roh, zahl) in [("schnell", &entwuerfe[i], &mut a), ("genau", &texte[i], &mut b)] {
            // Am Ende eines Diktats zählt der genaue Text nur, wenn er zum schnellen passt.
            let roh = &vellum::mac::diktat::genauer(&e, &entwuerfe[i], roh.clone(), 0).unwrap_or_else(|| entwuerfe[i].clone());
            let ist = vellum::mac::diktat::fertig(&e, roh);
            if ist != *soll {
                *zahl += 1;
                println!("{name}, {wer}:\n  soll {soll:?}\n  ist  {ist:?}\n  roh  {roh:?}");
            } else if !nur.is_empty() {
                println!("{name}, {wer}: gut\n  roh  {roh:?}");
            }
        }
    }
    println!("{} Proben. Anders als erwartet: schnell {a}, genau {b}", proben.len());
    Ok(())
}

/// Ganze Diktate in Echtzeit, wie in der App: mitschreiben, Pausen, das genaue Modell am Ende, alles in ein eigenes Textfeld.
/// Liegt in `parakeet` TinyASR, schreibt das mit. Mit `ohne-genau` an erster Stelle bleibt das genaue Modell aus, mit `wechsel` geht es
/// zwischen den beiden schnellen hin und her.
/// `was` sind Anfänge von Dateinamen aus `pruefen`, `lang=SEKUNDEN` für alle Aufnahmen hintereinander,
/// `satz=ANZAHL,SATZ.tsv` für echte Aufnahmen aus dem Ordner neben der Liste, `affe=SCHRITTE` für wildes Starten und Abbrechen oder
/// `ruhe=SEKUNDEN` für den Speicher nach einer Weile ohne Diktat.
pub fn diktate(parakeet: &str, cohere: &str, ordner: &Path, was: &[String]) -> Result<(), String> {
    let ablage = std::env::temp_dir().join(format!("vellum-diktate-{}", std::process::id()));
    std::fs::create_dir_all(&ablage).map_err(|e| e.to_string())?;
    let schnell = if vellum::tinyasr::modell_da(Path::new(parakeet)) { Schnellmodell::TinyAsr } else { Schnellmodell::Parakeet };
    let ohne_genau = was.first().is_some_and(|w| w == "ohne-genau");
    let was = &was[usize::from(ohne_genau)..];
    let e = Einstellungen { schnell, genau: !ohne_genau, ..Default::default() };
    let neben = |n: &str| Path::new(parakeet).with_file_name(n);
    let modelle = Ordner { parakeet: if schnell == Schnellmodell::Parakeet { parakeet.into() } else { neben("parakeet-ultra") }, tinyasr: if schnell == Schnellmodell::TinyAsr { parakeet.into() } else { neben("tinyasr") } };
    let d = Diktat::starten(ablage.clone(), modelle, Genau::starten(cohere.into())?, e.clone(), || {})?;
    bis_bereit(&d, 600.0)?;
    let mut dateien: Vec<_> = std::fs::read_dir(ordner).map_err(|e| e.to_string())?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    dateien.sort();
    let name = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let soll = |n: &str| SAETZE.iter().find(|s| n.split_once('-').is_some_and(|n| n.1 == s.0)).map(|s| s.2);
    let mut anders = 0;
    for w in was {
        if let Some(sekunden) = w.strip_prefix("lang=").and_then(|s| s.parse::<usize>().ok()) {
            // Ohne die Proben mit Befehlen, die nähmen Sätze davor zurück.
            let (mut ton, mut erwartet) = (Vec::new(), Vec::new());
            for f in dateien.iter().filter(|f| ["satz", "zahl", "lang"].iter().any(|a| name(f).contains(a))).cycle() {
                if ton.len() > sekunden * 16_000 {
                    break;
                }
                ton.extend(vellum::wav::lesen(f)?);
                ton.extend([0.0; 16_000 * 7 / 10]);
                erwartet.push(soll(&name(f)).unwrap_or(""));
            }
            let g = eines(&d, ton, "Davor.", false)?;
            let (s, i) = (normal(&erwartet.join(" ")), normal(&g.text));
            println!("{w}: {} von {} Wörtern anders, {} | {}", abstand(&s, &i), s.len(), g.zeiten, speicher());
            println!("{}", g.text);
            continue;
        }
        if let Some((n, tsv)) = w.strip_prefix("satz=").and_then(|s| s.split_once(',')) {
            let (mut falsch, mut woerter, mut ms) = (0, 0, Vec::new());
            for (datei, soll) in super::satz(Path::new(tsv))?.iter().take(n.parse().unwrap_or(10)) {
                let g = eines(&d, vellum::wav::lesen(&Path::new(tsv).with_extension("").join(datei))?, "", false)?;
                let (s, i) = (normal(soll), normal(&g.text));
                let f = abstand(&s, &i);
                (falsch, woerter) = (falsch + f, woerter + s.len());
                ms.push(g.ms);
                println!("{datei}: {f} von {}, {}", s.len(), g.zeiten);
                if f > 3 {
                    println!("  soll {soll}\n  ist  {}", g.text);
                }
            }
            ms.sort_by(f64::total_cmp);
            println!("{} Diktate: {falsch} von {woerter} Wörtern anders ({:.2} %), fertig nach {:.0} ms im Mittel, höchstens {:.0}", ms.len(), 100.0 * falsch as f64 / woerter as f64, ms[ms.len() / 2], ms[ms.len() - 1]);
            continue;
        }
        if let Some(sekunden) = w.strip_prefix("ruhe=").and_then(|s| s.parse().ok()) {
            println!("vorher {}", speicher());
            std::thread::sleep(Duration::from_secs(sekunden));
            println!("nach {sekunden} s Ruhe {}", speicher());
            continue;
        }
        if w == "wechsel" {
            for schnell in [Schnellmodell::TinyAsr, Schnellmodell::Parakeet, Schnellmodell::TinyAsr] {
                let uhr = Instant::now();
                d.einstellen(Einstellungen { schnell, ..e.clone() });
                // Bis der Befehl ankommt, steht die Lage noch auf „Bereit“.
                std::thread::sleep(Duration::from_millis(50));
                bis_bereit(&d, 60.0)?;
                println!("{}: bereit nach {:.0} ms, {}", schnell.name(), uhr.elapsed().as_secs_f64() * 1000.0, speicher());
                let g = eines(&d, vellum::wav::lesen(dateien.first().ok_or("keine Aufnahme")?)?, "", false)?;
                println!("  {} {:?}", g.zeiten, g.text);
            }
            d.einstellen(e.clone());
            continue;
        }
        if let Some(schritte) = w.strip_prefix("affe=").and_then(|s| s.parse::<usize>().ok()) {
            affe(&d, &dateien, schritte, &e)?;
            continue;
        }
        for f in dateien.iter().filter(|f| name(f).starts_with(w.as_str())) {
            let n = name(f);
            for nur_anhaengen in [false, true] {
                let g = eines(&d, vellum::wav::lesen(f)?, "Davor.", nur_anhaengen)?;
                let ist = g.text.strip_prefix("Davor.").unwrap_or("VORHERIGER TEXT VERÄNDERT");
                let ist = ist.strip_prefix(' ').unwrap_or(ist);
                let gut = soll(&n).is_none_or(|s| s == ist);
                anders += usize::from(!gut);
                let befund = if gut { "gut".into() } else { format!("ANDERS\n  soll {:?}\n  ist  {ist:?}", soll(&n).unwrap_or("")) };
                println!("{n}{}: {}: {befund}", if nur_anhaengen { ", nur anhängend" } else { "" }, g.zeiten);
            }
        }
    }
    for (name, m) in [("Genau", &vellum::leistung::GENAU), ("Schnell", &vellum::leistung::SCHNELL)] {
        let (n, s) = m.bisher();
        println!("{name}: {n} Durchgänge in {s:.1} s");
    }
    println!("Anders als erwartet: {anders}. {}", speicher());
    std::fs::remove_dir_all(&ablage).map_err(|e| e.to_string())
}

struct Ergebnis {
    text: String,
    zeiten: String,
    /// Vom Ende der Aufnahme bis zum fertigen Text.
    ms: f64,
}

fn speicher() -> String {
    let aus = Command::new("footprint").args(["-p", &std::process::id().to_string()]).output();
    let aus = aus.map(|a| String::from_utf8_lossy(&a.stdout).into_owned()).unwrap_or_default();
    aus.lines().find(|z| z.contains("phys_footprint:")).unwrap_or("Speicher unbekannt").trim().into()
}

fn bis_bereit(d: &Diktat, sekunden: f64) -> Result<(), String> {
    let uhr = Instant::now();
    while d.lage().zustand != Zustand::Bereit {
        if uhr.elapsed().as_secs_f64() > sekunden || d.ohne_modell() {
            return Err(format!("wird nicht bereit, steht auf {:?}", d.lage().zustand));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

fn eines(d: &Diktat, ton: Vec<f32>, vorher: &str, nur_anhaengen: bool) -> Result<Ergebnis, String> {
    let (dauer, feld, versuche) = (ton.len() as f64 / 16_000.0, Probefeld::neu(vorher), d.lage().versuche);
    vorspielen(ton, feld.clone(), nur_anhaengen);
    d.start();
    let (uhr, mut erstes, mut stand) = (Instant::now(), None, vorher.to_string());
    let spur = std::env::var_os("VELLUM_SPUR").is_some();
    while uhr.elapsed().as_secs_f64() < dauer + 0.05 {
        let jetzt = feld.text();
        if jetzt != stand {
            erstes.get_or_insert(uhr.elapsed().as_secs_f64());
            if spur {
                println!("    {:5.2} {jetzt:?}", uhr.elapsed().as_secs_f64());
            }
            stand = jetzt;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let (vor_ende, geloescht) = (feld.text(), feld.geloescht());
    let uhr = Instant::now();
    d.stopp();
    while d.lage().versuche == versuche {
        if uhr.elapsed().as_secs_f64() > 20.0 {
            return Err(format!("Diktat endet nicht, steht auf {:?}", d.lage().zustand));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let (text, ms) = (feld.text(), uhr.elapsed().as_secs_f64() * 1000.0);
    let zeiten = format!(
        "{dauer:.1} s, erster Text nach {:.1} s, fertig {:.0} ms nach dem Ende, live gelöscht {geloescht} Zeichen, am Ende {}{}",
        erstes.unwrap_or(f64::NAN),
        ms,
        if vor_ende == text { "gleich" } else { "nachgebessert" },
        d.lage().hinweis.map_or(String::new(), |h| format!(", Hinweis: {h}"))
    );
    Ok(Ergebnis { text, zeiten, ms })
}

/// Startet, beendet und bricht ab, wann es gerade passt. Danach muss ein gewöhnliches Diktat gelingen.
fn affe(d: &Diktat, dateien: &[std::path::PathBuf], schritte: usize, vorgabe: &Einstellungen) -> Result<(), String> {
    let mut z = 88_172_645_463_325_252u64;
    let mut zufall = |bis: u64| {
        z ^= z << 13;
        z ^= z >> 7;
        z ^= z << 17;
        z % bis
    };
    for schritt in 0..schritte {
        let ton = vellum::wav::lesen(&dateien[zufall(dateien.len() as u64) as usize])?;
        let feld = Probefeld::neu("Davor.");
        vorspielen(ton, feld.clone(), zufall(4) == 0);
        for _ in 0..1 + zufall(5) {
            match zufall(7) {
                0..3 => d.start(),
                3 | 4 => d.stopp(),
                5 => d.abbruch(),
                _ => {
                    let e = Einstellungen { live: zufall(4) != 0, genau: zufall(4) != 0, verlauf: zufall(2) == 0, ..vorgabe.clone() };
                    d.einstellen(e);
                }
            }
            std::thread::sleep(Duration::from_millis([0, 5, 60, 400, 1500][zufall(5) as usize]));
        }
        d.stopp();
        let uhr = Instant::now();
        // Erst wenn es eine Weile ruhig ist, kam auch kein vorgemerktes Diktat mehr nach.
        let mut ruhig = Instant::now();
        while ruhig.elapsed() < Duration::from_millis(150) {
            if d.lage().zustand != Zustand::Bereit {
                ruhig = Instant::now();
            }
            // Ein Druck auf die Taste beendet auch ein Diktat, das erst nach dem vorigen begann.
            if d.lage().zustand == Zustand::Aufnahme && uhr.elapsed() > Duration::from_secs(3) {
                d.stopp();
            }
            if uhr.elapsed() > Duration::from_secs(20) {
                return Err(format!("Schritt {schritt}: hängt in {:?}", d.lage().zustand));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if !feld.text().starts_with("Davor.") {
            return Err(format!("Schritt {schritt}: fremder Text verändert, {:?}", feld.text()));
        }
    }
    d.einstellen(vorgabe.clone());
    println!("Affe: {schritte} Schritte ohne Hänger, {} Diktate, {}", d.lage().versuche, speicher());
    Ok(())
}
