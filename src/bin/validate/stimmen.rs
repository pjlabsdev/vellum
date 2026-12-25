//! Sätze mit den Stimmen des Mac sprechen, von beiden Modellen hören lassen und durch dieselbe Aufbereitung schicken wie ein Diktat.
//! Gezeigt wird jede Zeile, die nicht genau so dasteht wie erwartet. Eine Stimme aus dem Rechner ersetzt keinen Menschen, aber sie sagt jedes Mal dasselbe.
use std::path::Path;
use std::process::Command;
use vellum::cohere_gross::CohereGross;
use vellum::coreml::Einheit;
use vellum::einstellungen::Einstellungen;
use vellum::parakeet::Parakeet;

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

pub fn pruefen(parakeet: &str, cohere: &str, ordner: &Path) -> Result<(), String> {
    std::fs::create_dir_all(ordner).map_err(|e| e.to_string())?;
    let mut proben = Vec::new();
    for stimme in STIMMEN {
        for &(name, gesprochen, soll) in SAETZE {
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
    let mut genau = CohereGross::laden(Path::new(cohere))?;
    let mut reihe: Vec<usize> = (0..proben.len()).collect();
    reihe.sort_by_key(|&i| proben[i].1.len());
    let mut texte = vec![String::new(); proben.len()];
    for i in reihe {
        let s = &proben[i].1;
        genau.bereithalten(s.len())?;
        texte[i] = genau.erkennen(s, &entwuerfe[i], e.sprache)?;
    }
    let (mut a, mut b) = (0, 0);
    for (i, (name, _, soll)) in proben.iter().enumerate() {
        for (wer, roh, zahl) in [("schnell", &entwuerfe[i], &mut a), ("genau", &texte[i], &mut b)] {
            // Am Ende eines Diktats zählt der genaue Text nur, wenn er zum schnellen passt.
            let roh = if vellum::abschluss::waehlen(&entwuerfe[i], roh) { roh } else { &entwuerfe[i] };
            let ist = vellum::mac::diktat::fertig(&e, roh);
            if ist != *soll {
                *zahl += 1;
                println!("{name}, {wer}:\n  soll {soll:?}\n  ist  {ist:?}\n  roh  {roh:?}");
            }
        }
    }
    println!("{} Proben. Anders als erwartet: schnell {a}, genau {b}", proben.len());
    Ok(())
}
