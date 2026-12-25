//! Der Teil, der Core ML braucht.
use super::*;
use std::io::Write;
use std::time::Instant;
use vellum::cohere::Cohere;
use vellum::cohere_gross::CohereGross;
use vellum::coreml::{Einheit, Feld, Modell, Typ};
use vellum::echtzeit::{Bilanz, Stand};
use vellum::stabil::{Stabil, frisch};
use vellum::mel::{BAENDER, Mel, rahmen};
use vellum::parakeet::{Gehoert, Parakeet};
use vellum::sprache::Sprache;
use vellum::stille;
use vellum::tdt::{LEER, Tdt};

/// Aus `VELLUM_SPRACHE`, sonst Deutsch wie in der App. „automatisch“ misst ohne Festlegung.
fn sprache() -> Sprache {
    let n = std::env::var("VELLUM_SPRACHE").unwrap_or_default().to_lowercase();
    Sprache::ALLE.into_iter().find(|s| s.name().to_lowercase() == n).unwrap_or_default()
}

type Erkenner = Box<dyn FnMut(&[f32]) -> Result<String, String>>;

fn erkenner(name: &str, daten: &Path) -> Result<Erkenner, String> {
    let ane = Einheit::CpuUndNeuralEngine;
    Ok(match name {
        "parakeet" => {
            let mut p = Parakeet::laden(&daten.join("parakeet-ultra"), ane)?;
            p.sprache_setzen(sprache());
            Box::new(move |s| p.erkennen(s))
        }
        "parakeet-eigenmel" => {
            let mut p = Parakeet::laden(&daten.join("parakeet-ultra"), ane)?;
            p.sprache_setzen(sprache());
            let mut mel = Mel::default();
            Box::new(move |s| p.erkennen_mit(s, |p, x| p.hoeren_eigen(&mut mel, x)))
        }
        "cohere" | "cohere-cpu" | "cohere-gpu" => {
            let wort = match name {
                "cohere-cpu" => Einheit::Cpu,
                "cohere-gpu" => Einheit::CpuUndGrafik,
                _ => ane,
            };
            let mut c = Cohere::laden(&daten.join("cohere-nano"), ane, wort)?;
            Box::new(move |s| c.erkennen(s))
        }
        "cohere-gross" | "cohere-gross-ane" => {
            let wo = if name == "cohere-gross" { Einheit::CpuUndGrafik } else { ane };
            let mut c = Cohere::laden(&daten.join("cohere-2"), wo, wo)?;
            Box::new(move |s| c.erkennen(s))
        }
        "cohere-15" | "cohere-5" => {
            let sekunden = if name == "cohere-5" { 5 } else { 15 };
            let mut c = Cohere::laden(&vellum::zuschneiden::zuschneiden(&daten.join("cohere-2"), sekunden)?, ane, ane)?;
            Box::new(move |s| c.erkennen(s))
        }
        _ => return Err(format!("unbekanntes Modell {name}")),
    })
}

/// Als wäre in der ersten Pause nach dem letzten Wort vorgehört worden: Die Stille danach fehlt dem Modell.
fn bis_pause(s: &[f32]) -> Option<Vec<f32>> {
    let bis = (1..=s.len() / 1600).map(|n| n * 1600).find(|&n| stille::pause(&s[..n], stille::VERDACHT).is_some_and(|p| stille::weiter_still(&s[n..], p)));
    bis.map(|n| stille::verlaengert(&s[..n]))
}

/// Median aus fünf Läufen je Aufnahme, aufgeteilt nach Stufen.
pub fn stufen(ordner: &str, klang: &str, wort: &str, wavs: &[String]) -> Result<(), String> {
    let wo = |n: &str| match n {
        "ane" => Ok(Einheit::CpuUndNeuralEngine),
        "gpu" => Ok(Einheit::CpuUndGrafik),
        "cpu" => Ok(Einheit::Cpu),
        _ => Err(format!("unbekannte Einheit {n}")),
    };
    let mut c = Cohere::laden(Path::new(ordner), wo(klang)?, wo(wort)?)?;
    for wav in wavs {
        let samples = vellum::wav::lesen(Path::new(wav))?;
        c.erkennen(&samples)?;
        let laeufe = (0..5).map(|_| c.erkennen(&samples).map(|_| c.dauer)).collect::<Result<Vec<_>, _>>()?;
        let mitte = |f: fn(&vellum::cohere::Dauer) -> f64| {
            let mut v: Vec<f64> = laeufe.iter().map(f).collect();
            v.sort_by(f64::total_cmp);
            v[2]
        };
        println!(
            "{klang}/{wort} {:5.1} s: Mel {:.0}, Klang {:.0}, Quer {:.0}, Wort {:.0} ms in {} Schritten, {:.1} ms je Schritt",
            samples.len() as f64 / 16_000.0,
            mitte(|d| d.mel),
            mitte(|d| d.klang),
            mitte(|d| d.quer),
            mitte(|d| d.wort),
            laeufe[0].schritte,
            mitte(|d| d.wort / d.schritte as f64)
        );
    }
    Ok(())
}

pub fn gross(a: &[String]) -> Result<(), String> {
    let [ordner, tsv, wavs, entwuerfe, aus, rest @ ..] = a else { return Err("Angaben fehlen".into()) };
    let mut entwurf = BTreeMap::new();
    if entwuerfe != "-" {
        for z in std::fs::read_to_string(entwuerfe).map_err(|e| format!("{entwuerfe}: {e}"))?.lines() {
            let z: Zeile = serde_json::from_str(z).map_err(|e| e.to_string())?;
            entwurf.insert(z.datei, z.text);
        }
    }
    let uhr = Instant::now();
    vellum::vorrang::nehmen();
    let mut c = CohereGross::laden(Path::new(ordner))?;
    eprintln!("Wortteil geladen in {:.2} s", uhr.elapsed().as_secs_f64());
    for s in [10, 20, 35] {
        let uhr = Instant::now();
        c.bereithalten(16_000 * s)?;
        eprintln!("Fenster für {s} s bereit in {:.2} s", uhr.elapsed().as_secs_f64());
    }
    let mut dateien: Vec<String> = satz(Path::new(tsv))?.into_keys().collect();
    dateien.truncate(rest.first().and_then(|n| n.parse().ok()).unwrap_or(usize::MAX));
    let (mut dauer, mut text, mut gekuerzt) = (Vec::new(), String::new(), 0);
    // Nach Länge, damit das passende Fenster nur selten wechselt. In der App lädt es, während noch gesprochen wird, deshalb zählt das nicht mit.
    let mut aufnahmen = dateien.into_iter().map(|d| vellum::wav::lesen(&Path::new(wavs).join(&d)).map(|s| (d, s))).collect::<Result<Vec<_>, _>>()?;
    aufnahmen.sort_by_key(|a| a.1.len());
    // Mit „teil=10“ in Stücken von höchstens 10 s, geteilt an der leisesten Stelle. Es zählt dann nur das letzte, die anderen hört die App schon vorher.
    let teil = rest.iter().find_map(|r| r.strip_prefix("teil=")?.parse::<f64>().ok()).map_or(usize::MAX, |t| (t * 16_000.0) as usize);
    for (datei, samples) in aufnahmen {
        c.bereithalten(samples.len().min(teil))?;
        let pause = rest.iter().any(|r| r == "pause").then(|| bis_pause(&samples)).flatten();
        gekuerzt += usize::from(pause.is_some());
        let hoeren = pause.as_deref().unwrap_or(&samples);
        let (mut texte, mut ms) = (Vec::new(), 0.0);
        for stueck in vellum::schnitt::teilen(hoeren, teil) {
            let uhr = Instant::now();
            texte.push(c.erkennen(&hoeren[stueck], entwurf.get(&datei).map_or("", String::as_str), sprache())?);
            ms = uhr.elapsed().as_secs_f64() * 1000.0;
        }
        let t = texte.join(" ");
        dauer.push(c.dauer);
        text += &serde_json::to_string(&Zeile { datei, sekunden: samples.len() as f64 / 16_000.0, ms, text: t }).unwrap();
        text.push('\n');
    }
    eprintln!("{gekuerzt} von {} Aufnahmen in einer Pause beendet", dauer.len());
    let sekunden: Vec<f64> = text.lines().filter_map(|z| Some(serde_json::from_str::<Zeile>(z).ok()?.sekunden)).collect();
    for (ab, bis) in [(0.0, 5.0), (5.0, 15.0), (15.0, 1e9)] {
        let hier: Vec<_> = sekunden.iter().zip(&dauer).filter(|(s, _)| **s > ab && **s <= bis).map(|z| z.1).collect();
        let mitte = |f: fn(&vellum::cohere::Dauer) -> f64| {
            let mut v: Vec<f64> = hier.iter().map(|d| f(d)).collect();
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
        };
        let (mel, klang, quer, wort) = (mitte(|d| d.mel), mitte(|d| d.klang), mitte(|d| d.quer), mitte(|d| d.wort));
        let schritte = hier.iter().map(|d| d.schritte).sum::<usize>() as f64 / hier.len() as f64;
        eprintln!("Ab {ab} s ({}): Mel {mel:.1}, Klang {klang:.0}, Quer {quer:.1}, Wort {wort:.0} ms, im Mittel {schritte:.2} Durchgänge", hier.len());
    }
    std::fs::write(aus, text).map_err(|e| e.to_string())
}

/// Spielt Aufnahmen bis 15 s nach: Die Uhr läuft mit dem Ton, jeder Zwischenstand kostet die Zeit, die er wirklich braucht.
/// Nicht enthalten sind das Mikrofon davor und das Zeichnen danach.
pub fn echtzeit(modell: &str, wavs: &str, zahlen: &[String]) -> Result<(), String> {
    let z = zahlen.iter().take(3).map(|z| z.parse::<f64>().map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
    let (takt, atem) = (z[0] / 1000.0, z[1] / 1000.0);
    let mut p = Parakeet::laden(Path::new(modell), Einheit::CpuUndNeuralEngine)?;
    p.sprache_setzen(sprache());
    p.erkennen(&[0.0; 16_000])?;
    let mut dateien: Vec<_> = std::fs::read_dir(wavs).map_err(|e| e.to_string())?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    dateien.sort();
    let (mut b, mut rechnen, mut stufen, mut n) = (Bilanz::default(), Vec::new(), [0.0; 3], 0);
    for datei in dateien {
        let samples = vellum::wav::lesen(&datei)?;
        if samples.len() > vellum::parakeet::FENSTER || n == z[2] as usize {
            continue;
        }
        n += 1;
        let (mut stabil, mut staende, mut roh) = (Stabil::default(), Vec::new(), Vec::new());
        let Gehoert { enden, .. } = p.mit_zeiten(&samples)?;
        let ende = samples.len() as f64 / 16_000.0;
        let mut t = takt;
        loop {
            let schluss = t >= ende;
            t = t.min(ende);
            let uhr = Instant::now();
            let Gehoert { text, enden: wann, sicher, .. } = p.mit_zeiten(&samples[..(t * 16_000.0) as usize])?;
            let s = uhr.elapsed().as_secs_f64();
            rechnen.push(s);
            stufen.iter_mut().zip(p.dauer).for_each(|(a, b)| *a += b);
            roh.push((t, s, text.clone(), wann.clone(), sicher));
            if let Some(text) = stabil.neu(&text, if schluss { 0 } else { frisch(&wann, t).max(wann.len() - sicher) }, true) {
                staende.push(Stand { zeit: t + s, text });
            }
            if schluss {
                break;
            }
            t = (t + takt).max(t + s + atem);
        }
        b.dazu(&staende, &enden);
        if let Some(ordner) = zahlen.get(3) {
            let ziel = Path::new(ordner).join(datei.file_stem().unwrap()).with_extension("json");
            std::fs::write(ziel, serde_json::to_string(&(&enden, &roh)).unwrap()).map_err(|e| e.to_string())?;
        }
    }
    let teil = |v: &mut Vec<f64>, q: f64| {
        v.sort_by(f64::total_cmp);
        1000.0 * v.get((v.len() as f64 * q) as usize).copied().unwrap_or(f64::NAN)
    };
    println!(
        "Takt {:.0} ms: {n} Diktate, {} ohne Zuordnung, {} Wörter. Zum ersten Mal da nach {:.0} ms (90 %: {:.0}), endgültig nach {:.0} ms (90 %: {:.0}). Wieder gelöscht {:.0} % der Zeichen. Rechnen {:.1} ms, je Stufe im Mittel {:.1?}",
        takt * 1000.0,
        b.ohne,
        b.fest.len(),
        teil(&mut b.erstes_mal, 0.5),
        teil(&mut b.erstes_mal, 0.9),
        teil(&mut b.fest, 0.5),
        teil(&mut b.fest, 0.9),
        100.0 * b.geloescht as f64 / b.zeichen.max(1) as f64,
        teil(&mut rechnen, 0.5),
        stufen.map(|s| s / rechnen.len().max(1) as f64)
    );
    Ok(())
}

/// Was hört das genaue Modell, wenn es mitten im Satz schon mithört? Je Aufnahme alle `takt` ms ein Stand mit Rechenzeit, für die Auswertung.
pub fn mithoeren(cohere: &str, parakeet: &str, wavs: &str, zahlen: &[String]) -> Result<(), String> {
    let z = zahlen.iter().take(3).map(|z| z.parse::<usize>().map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
    let ziel = Path::new(zahlen.get(3).ok_or("Ordner fehlt")?);
    let (mut c, mut p) = (CohereGross::laden(Path::new(cohere))?, Parakeet::laden(Path::new(parakeet), Einheit::CpuUndNeuralEngine)?);
    p.sprache_setzen(sprache());
    vellum::vorrang::nehmen();
    let mut dateien: Vec<_> = std::fs::read_dir(wavs).map_err(|e| e.to_string())?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    dateien.sort();
    let mut n = 0;
    for datei in dateien {
        let samples = vellum::wav::lesen(&datei)?;
        if samples.len() > 160_000 || n == z[2] {
            continue;
        }
        n += 1;
        c.bereithalten(160_000)?;
        let Gehoert { enden, .. } = p.mit_zeiten(&samples)?;
        let (mut staende, mut vorher) = (Vec::new(), String::new());
        let mut bis = z[0] * 16;
        while bis < samples.len() + z[0] * 16 {
            let ende = bis.min(samples.len());
            let mut ton = samples[..ende].to_vec();
            ton.resize((ende + z[1] * 16).min(160_000).max(ende), 0.0);
            let uhr = Instant::now();
            let text = c.erkennen(&ton, &vorher, sprache())?;
            staende.push((ende as f64 / 16_000.0, uhr.elapsed().as_secs_f64(), text.clone()));
            vorher = text;
            bis += z[0] * 16;
        }
        let datei = ziel.join(datei.file_stem().unwrap()).with_extension("json");
        std::fs::write(datei, serde_json::to_string(&(&enden, &staende)).unwrap()).map_err(|e| e.to_string())?;
    }
    println!("{n} Aufnahmen, zuletzt Mel {:.1}, Klang {:.1}, Quer {:.1}, Wort {:.1} ms", c.dauer.mel, c.dauer.klang, c.dauer.quer, c.dauer.wort);
    Ok(())
}

/// Wie lange die Klangteile mit so kurzen Fenstern rechnen.
pub fn fensterzeit(cohere: &str, parakeet: &str, sekunden: &[String]) -> Result<(), String> {
    use vellum::coreml::{Feld, Modell, Typ};
    use vellum::zuschneiden::{rahmen, zuschneiden};
    vellum::vorrang::nehmen();
    let messen = |mut f: Box<dyn FnMut() -> Result<(), String>>| -> Result<String, String> {
        let mut ms = Vec::new();
        for _ in 0..60 {
            let uhr = Instant::now();
            f()?;
            ms.push(uhr.elapsed().as_secs_f64() * 1000.0);
            // Wie beim Diktieren: dazwischen ruht die Neural Engine.
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        ms.sort_by(f64::total_cmp);
        Ok(format!("{:.1} ms (10 %: {:.1}, 90 %: {:.1})", ms[30], ms[6], ms[54]))
    };
    for s in sekunden {
        let (art, s) = s.split_at(1);
        let s: usize = s.parse().map_err(|_| "Sekunden")?;
        let uhr = Instant::now();
        let r = rahmen(s);
        let zeit = if art == "c" {
            let o = zuschneiden(Path::new(cohere), s)?;
            let (klang, quer) = (Modell::laden(&o.join("CohereEncoder.mlmodelc"), Einheit::CpuUndNeuralEngine)?, Modell::laden(&o.join("CohereCrossKV.mlmodelc"), Einheit::CpuUndNeuralEngine)?);
            let (ein, maske, _) = vellum::cohere::eingabe(&mut Default::default(), &vec![0.01; s * 16_000 - 1600], r[0], r[3])?;
            println!("c{s} bereit nach {:.0} s", uhr.elapsed().as_secs_f64());
            messen(Box::new(move || {
                let [h] = klang.rechnen(&[("features", &ein), ("feature_mask", &maske)], ["encoder_hidden"])?;
                quer.rechnen(&[("encoder_hidden", &h)], ["cross_keys", "cross_values"]).map(|_| ())
            }))?
        } else {
            let o = vellum::zuschneiden::parakeet::zuschneiden(Path::new(parakeet), s)?;
            let klang = Modell::laden(&o, Einheit::CpuUndNeuralEngine)?;
            let (mel, mut n) = (Feld::neu(&[1, vellum::mel::BAENDER, r[0]], Typ::F32)?, Feld::neu(&[1], Typ::I32)?);
            n.i32_mut()[0] = r[0] as i32 - 10;
            println!("p{s} bereit nach {:.0} s", uhr.elapsed().as_secs_f64());
            messen(Box::new(move || klang.rechnen(&[("mel", &mel), ("mel_length", &n)], ["encoder", "encoder_length"]).map(|_| ())))?
        };
        println!("{art}{s}: {zeit}");
    }
    Ok(())
}

/// Wortfehler des genauen Modells auf Aufnahmen über `ab` Sekunden: am Stück und in gleitenden Fenstern.
pub fn gleitend(cohere: &str, tsv: &str, stoss: usize, masse: &[String]) -> Result<(), String> {
    use vellum::gleiten::{Gleiten, Masse};
    use vellum::wer::{abstand, normal};
    let mut c = CohereGross::laden(Path::new(cohere))?;
    vellum::vorrang::nehmen();
    // Mit `stoss` über 1 mehrere Aufnahmen hintereinander, wie bei einem langen Diktat.
    let alle: Vec<(String, String)> = super::satz(Path::new(tsv))?.into_iter().collect();
    let mut proben = Vec::new();
    for g in alle.chunks(stoss) {
        let (mut ton, mut soll) = (Vec::new(), String::new());
        for (d, s) in g {
            ton.extend(vellum::wav::lesen(&Path::new(tsv).with_extension("").join(d))?);
            if stoss > 1 {
                ton.extend(vec![0.0; 6400]);
            }
            soll += &format!(" {s}");
        }
        if ton.len() > 160_000 {
            proben.push((g[0].0.clone(), ton, soll));
        }
    }
    proben.sort_by_key(|p| p.1.len());
    let sek: f64 = proben.iter().map(|p| p.1.len() as f64 / 16_000.0).sum();
    println!("{} Aufnahmen, {sek:.0} s", proben.len());
    let mut ergebnisse: Vec<(String, Vec<String>, f64)> = Vec::new();
    c.bereithalten(160_000)?;
    for z in masse {
        let (f, u) = z.split_once('/').ok_or("FENSTER/ÜBERLAPPT in Zehntelsekunden")?;
        let m = Masse { fenster: f.parse::<usize>().map_err(|_| "Zahl")? * 1600, ueberlappt: u.parse::<usize>().map_err(|_| "Zahl")? * 1600 };
        let (mut texte, uhr) = (Vec::new(), Instant::now());
        for (_, ton, _) in &proben {
            let mut g = Gleiten::default();
            let mut still: Option<(usize, f32)> = None;
            let mut bis = 6400;
            loop {
                let ende = bis.min(ton.len());
                if still.is_some_and(|(ab, p)| !vellum::stille::weiter_still(&ton[ab..ende], p)) {
                    still = None;
                }
                // Ohne passende Pause an der leisesten Stelle teilen.
                while !g.ruecken(ende, m) {
                    let ab = g.ab();
                    let t = vellum::schnitt::teilen(&ton[ab..ende], m.fenster).remove(0);
                    let text = c.erkennen(&ton[ab..ab + t.end], g.fenstertext(), sprache())?;
                    g.gehoert(&text);
                    g.pause(ab + t.end);
                }
                let pause = vellum::stille::pause(&ton[g.ab()..ende], vellum::stille::VERDACHT);
                if (still.is_none() && pause.is_some()) || (ende == ton.len() && still.is_none()) {
                    let stueck = &ton[g.ab()..ende];
                    let text = c.erkennen(&if pause.is_some() { vellum::stille::verlaengert(stueck) } else { stueck.to_vec() }, g.fenstertext(), sprache())?;
                    g.gehoert(&text);
                    if let Some(p) = pause {
                        still = Some((ende, p));
                        g.pause(ende);
                    }
                }
                if ende == ton.len() {
                    break;
                }
                bis += 1280;
            }
            texte.push(g.alles());
        }
        ergebnisse.push((z.clone(), texte, uhr.elapsed().as_secs_f64()));
    }
    let (mut texte, uhr) = (Vec::new(), Instant::now());
    for (_, ton, _) in &proben {
        c.bereithalten(ton.len())?;
        texte.push(c.erkennen(ton, "", sprache())?);
    }
    ergebnisse.push(("am Stück".into(), texte, uhr.elapsed().as_secs_f64()));
    let ganz = ergebnisse.last().unwrap().1.clone();
    for (name, texte, s) in &ergebnisse {
        let (mut f, mut n, mut anders) = (0, 0, 0);
        for ((d, _, soll), (t, g)) in proben.iter().zip(texte.iter().zip(&ganz)) {
            let so = normal(soll);
            f += abstand(&so, &normal(t));
            n += so.len();
            anders += abstand(&normal(g), &normal(t));
            if std::env::var_os("ZEIGEN").is_some() && normal(g) != normal(t) {
                println!("{d}\n  ganz {g}\n  glei {t}");
            }
        }
        println!("{name:10} {f} von {n} Wörtern falsch ({:.2} %), {anders} anders als am Stück, {s:.0} s", 100.0 * f as f64 / n as f64);
    }
    Ok(())
}

/// Schreibt für jede Aufnahme bis 10 s alle 80 ms, was beide Modelle bis dahin hören, wie gewiss sich das schnelle ist und was es kostet.
pub fn staende(cohere: &str, parakeet: &str, tsv: &str, wie_viele: usize, ziel: &Path) -> Result<(), String> {
    let (mut c, mut p) = (CohereGross::laden(Path::new(cohere))?, Parakeet::laden(Path::new(parakeet), Einheit::CpuUndNeuralEngine)?);
    p.sprache_setzen(sprache());
    vellum::vorrang::nehmen();
    c.bereithalten(160_000)?;
    let mut n = 0;
    for (datei, soll) in super::satz(Path::new(tsv))? {
        let samples = vellum::wav::lesen(&Path::new(tsv).with_extension("").join(&datei))?;
        if samples.len() > 160_000 || n == wie_viele {
            continue;
        }
        n += 1;
        p.vergessen();
        let (mut staende, mut vorher) = (Vec::new(), String::new());
        let mut bis = 6400;
        loop {
            let ende = bis.min(samples.len());
            let ton = &samples[..ende];
            let g = p.mit_zeiten(ton)?;
            let text = c.erkennen(ton, &vorher, sprache())?;
            let d = c.dauer;
            staende.push(serde_json::json!({"bis": ende, "s": g.text, "enden": g.enden, "sicher": g.sicher, "gewiss": g.gewiss, "ps": p.dauer, "g": text, "pg": [d.mel, d.klang, d.quer, d.wort]}));
            vorher = text;
            if ende == samples.len() {
                break;
            }
            bis += 1280;
        }
        let pause: Vec<bool> = (0..=samples.len() / 1280).map(|i| vellum::stille::pause(&samples[..i * 1280], vellum::stille::VERDACHT).is_some()).collect();
        let aus = serde_json::json!({"datei": datei, "soll": soll, "laenge": samples.len(), "pause": pause, "staende": staende});
        std::fs::write(ziel.join(&datei).with_extension("json"), aus.to_string()).map_err(|e| e.to_string())?;
    }
    println!("{n} Aufnahmen");
    Ok(())
}

pub fn messen(a: &[String]) -> Result<(), String> {
    let [modell, tsv, wavs, aus, rest @ ..] = a else { return Err("Angaben fehlen".into()) };
    let daten = Path::new(tsv).parent().and_then(Path::parent).ok_or("Ordner unklar")?;
    let start = Instant::now();
    let mut erkennen = erkenner(modell, daten)?;
    eprintln!("geladen in {:.2} s", start.elapsed().as_secs_f64());
    // Warmlaufen je Fenstergröße, damit der erste Satz nicht das Einrichten mitbezahlt.
    for s in [3, 10, 20] {
        erkennen(&vec![0.001; 16_000 * s])?;
    }
    let mut dateien: Vec<String> = satz(Path::new(tsv))?.into_keys().collect();
    if let Some(n) = rest.first().and_then(|n| n.parse().ok()) {
        dateien.truncate(n);
    }
    let vorlaeufig = format!("{aus}.teil");
    let mut ziel = std::io::BufWriter::new(std::fs::File::create(&vorlaeufig).map_err(|e| e.to_string())?);
    for datei in dateien {
        let samples = vellum::wav::lesen(&Path::new(wavs).join(&datei))?;
        let uhr = Instant::now();
        let text = erkennen(&samples)?;
        let ms = uhr.elapsed().as_secs_f64() * 1000.0;
        let z = Zeile { datei, sekunden: samples.len() as f64 / 16_000.0, ms, text };
        writeln!(ziel, "{}", serde_json::to_string(&z).unwrap()).map_err(|e| e.to_string())?;
    }
    ziel.flush().map_err(|e| e.to_string())?;
    std::fs::rename(&vorlaeufig, aus).map_err(|e| e.to_string())
}

fn abweichung(a: &[f32], b: &[f32]) -> (f32, f32) {
    let groesste = a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max);
    let mittel = a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / a.len().max(1) as f32;
    (mittel, groesste)
}

/// Mel-Spektrum aus dem mitgelieferten Core-ML-Vorprogramm, Rahmen für Rahmen, und die gemeldete Länge.
fn paketmel(vor: &Modell, samples: &[f32], anzahl: usize) -> Result<(Vec<f32>, i32), String> {
    let mut ton = Feld::neu(&[1, 240_000], Typ::F32)?;
    ton.leeren();
    ton.f32_mut()[..samples.len()].copy_from_slice(samples);
    let mut laenge = Feld::neu(&[1], Typ::I32)?;
    laenge.i32_mut()[0] = samples.len() as i32;
    let [mel, n] = vor.rechnen(&[("audio_signal", &ton), ("audio_length", &laenge)], ["mel", "mel_length"])?;
    let s = mel.schritte()[1];
    Ok(((0..anzahl * BAENDER).map(|i| mel.f32()[(i % BAENDER) * s + i / BAENDER]).collect(), n.i32()[0]))
}

pub fn abgleich(daten: &Path, wav: Option<&Path>) -> Result<(), String> {
    let mut mel = Mel::default();
    let datei = std::fs::read(daten.join("cohere-nano/mel_filters.bin")).map_err(|e| e.to_string())?;
    let soll: Vec<f32> = datei[datei.len() - BAENDER * 257 * 4..].chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    println!("Mel-Filter gegen Datei (Mittel, größte Abweichung): {:?}", abweichung(&mel.matrix(), &soll));

    let ordner = daten.join("parakeet-ultra");
    let vor = Modell::laden(&ordner.join("Preprocessor.mlmodelc"), Einheit::Cpu)?;
    let samples: Vec<f32> = (0..100_000).map(|i| ((i as f32 * 0.05).sin() + (i as f32 * 0.31).sin() * (i as f32 * 0.0003).sin()) * 0.2).collect();
    let mut proben = vec![("Töne".to_string(), samples)];
    if let Some(w) = wav {
        let mut x = vellum::wav::lesen(w)?;
        x.truncate(240_000);
        proben.push((w.display().to_string(), x));
    }
    for (name, samples) in proben {
        let anzahl = rahmen(samples.len());
        let (ihres, n) = paketmel(&vor, &samples, anzahl)?;
        let unseres = mel.rechnen(&samples, anzahl);
        println!("{name}: Rahmen {anzahl}, Paket {n}, Mel gegen Paket (f16, Filter auf 8 Bit): {:?}", abweichung(&unseres, &ihres));
    }

    let wort = Modell::laden(&ordner.join("Decoder.mlmodelc"), Einheit::Cpu)?;
    let tdt = Tdt::laden(&ordner)?;
    let mut z = tdt.anfang();
    let (mut h, mut c) = (Feld::neu(&[2, 1, 640], Typ::F32)?, Feld::neu(&[2, 1, 640], Typ::F32)?);
    let mut eins = Feld::neu(&[1], Typ::I32)?;
    eins.i32_mut()[0] = 1;
    for (schritt, id) in [LEER, 1234, 77, 5000, 8, 3000].into_iter().enumerate() {
        let mut ziel = Feld::neu(&[1, 1], Typ::I32)?;
        ziel.i32_mut()[0] = id as i32;
        let [aus, h2, c2] = wort.rechnen(&[("targets", &ziel), ("target_length", &eins), ("h_in", &h), ("c_in", &c)], ["decoder", "h_out", "c_out"])?;
        if schritt > 0 {
            tdt.merken(&mut z, id);
        }
        let s = aus.schritte()[1];
        let ihres: Vec<f32> = (0..640).map(|k| aus.f32()[k * s]).collect();
        println!("Gedächtnis nach {} Stücken: {:?}", schritt + 1, abweichung(Tdt::letzte_schicht(&z), &ihres));
        (h, c) = (h2, c2);
    }
    Ok(())
}

/// Wie viel Speicher Vellum in jeder Lage belegt, und wie lange das schnelle Modell braucht, wenn es erst wieder geladen werden muss.
pub fn ruhe(parakeet: &str, cohere: &str, wavs: &[String]) -> Result<(), String> {
    let zeigen = |lage: &str| {
        let aus = std::process::Command::new("footprint").args(["-p", &std::process::id().to_string()]).output().map_err(|e| e.to_string())?;
        let aus = String::from_utf8_lossy(&aus.stdout).into_owned();
        let zeile = |n: &str| aus.lines().find(|z| z.contains(n)).map(|z| z.trim().to_string()).unwrap_or_default();
        println!("{lage:<44}{} | {} | {} | {}", zeile("phys_footprint:"), zeile("Malloc Large"), zeile("Malloc Small"), zeile("(neural)"));
        // Dieselben Werte, wie die Seite „Leistung“ sie zeigt.
        println!("{:<44}{:.1?}, {:.2?}", "", vellum::leistung::speicher().map(|s| [s.belegt, s.spitze, s.neural].map(|b| b as f64 / 1048576.0)), vellum::leistung::verbrauch());
        Ok::<_, String>(())
    };
    let toene = wavs.iter().map(|w| vellum::wav::lesen(Path::new(w))).collect::<Result<Vec<_>, _>>()?;
    zeigen("leer")?;
    let mut p = Parakeet::laden(Path::new(parakeet), Einheit::CpuUndNeuralEngine)?;
    zeigen("schnell geladen")?;
    let hoeren = |p: &mut Parakeet| toene.iter().map(|t| p.erkennen(t)).collect::<Result<Vec<_>, _>>();
    let texte = hoeren(&mut p)?;
    zeigen("schnell benutzt")?;
    vellum::speicher::zurueckgeben();
    zeigen("  zurückgegeben")?;
    for runde in 1..=2 {
        let mut c = CohereGross::laden(Path::new(cohere))?;
        for (t, e) in toene.iter().zip(&texte) {
            c.erkennen(t, e, sprache())?;
        }
        zeigen(&format!("{runde}: genau benutzt"))?;
        drop(c);
        zeigen(&format!("{runde}: genau entladen"))?;
        vellum::speicher::zurueckgeben();
        zeigen(&format!("{runde}:   zurückgegeben"))?;
    }
    drop(p);
    vellum::speicher::zurueckgeben();
    zeigen("beide entladen, zurückgegeben")?;
    for _ in 0..5 {
        let uhr = Instant::now();
        let mut p = Parakeet::laden(Path::new(parakeet), Einheit::CpuUndNeuralEngine)?;
        let geladen = uhr.elapsed().as_secs_f64() * 1000.0;
        p.erkennen(&toene[0][..toene[0].len().min(16_000)])?;
        println!("schnell neu geladen nach {geladen:.0} ms, erster Text nach {:.0} ms", uhr.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(())
}

/// Lädt alle Modelle wie die App auf einem neuen Mac, nach `ziel/Modelle`, und prüft, dass sie danach als vorhanden gelten.
pub fn holen(ziel: &Path) -> Result<(), String> {
    use vellum::mac::{genau, holen};
    for (name, paket) in [("parakeet-ultra", &holen::SPRACHE), ("cohere-2", &holen::GENAU)] {
        let (uhr, zuletzt) = (Instant::now(), std::cell::Cell::new(0));
        holen::holen(paket, &ziel.join("Modelle").join(name), |a| {
            let zehntel = (a * 10.0) as u32;
            if zuletzt.replace(zehntel) != zehntel {
                println!("{name}: {} %", zehntel * 10);
            }
        })?;
        println!("{name}: fertig nach {:.0} s", uhr.elapsed().as_secs_f64());
    }
    let m = ziel.join("Modelle");
    if !genau::da(&m.join("cohere-2")) {
        return Err("Modell unvollständig".into());
    }
    Ok(())
}
