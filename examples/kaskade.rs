use serde_json::Value;
use std::io::BufRead;
use vellum::mitschrift::{anstuecken, Mitschrift};
use vellum::stabil::{frisch, kern, Stabil};

struct S { bis: usize, s: String, enden: Vec<f64>, sicher: usize, gewiss: Vec<f64>, g: String }
struct A { st: Vec<S>, pause: Vec<bool>, soll: String }

fn laden(p: &str) -> Vec<A> {
    std::io::BufReader::new(std::fs::File::open(p).unwrap()).lines().map(|z| {
        let v: Value = serde_json::from_str(&z.unwrap()).unwrap();
        let fl = |v: &Value| v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect::<Vec<_>>();
        A { soll: v["soll"].as_str().unwrap().into(), pause: v["pause"].as_array().unwrap().iter().map(|b| b.as_bool().unwrap()).collect(),
            st: v["staende"].as_array().unwrap().iter().map(|s| S { bis: s["bis"].as_u64().unwrap() as usize, s: s["s"].as_str().unwrap().into(), enden: fl(&s["enden"]), sicher: s["sicher"].as_u64().unwrap() as usize, gewiss: fl(&s["gewiss"]), g: s["g"].as_str().unwrap().trim().into() }).collect() }
    }).collect()
}

/// Zeitpunkte, zu denen sich die Anzeige änderte.
struct Lauf { bild: Vec<(f64, String)>, genau: usize, schnell: usize }

fn neu_wort(s: &S) -> usize { frisch(&s.enden, s.bis as f64 / 16000.0).max(s.enden.len().saturating_sub(s.sicher)) }

fn jetzt(a: &A) -> Lauf {
    let mut m = Mitschrift::default();
    let (mut l, mut offen, mut naechstes, mut erst) = (Lauf { bild: vec![], genau: 0, schnell: 0 }, None::<(usize, f64)>, 0usize, true);
    let mut warp = false;
    for (i, s) in a.st.iter().enumerate() {
        let t = s.bis as f64 / 16000.0;
        if let Some((j, wann)) = offen && wann <= t {
            offen = None;
            erst = a.st[j].g.is_empty();
            if let Some(x) = m.mitgehoert(a.st[j].bis, a.st[j].g.clone(), true) { l.bild.push((wann, x)); }
        }
        let p = a.pause.get(s.bis / 1280).copied().unwrap_or(false);
        if p { if !warp { l.genau += 1; offen = Some((i, t + 0.062)); } }
        else if offen.is_none() && s.bis >= naechstes && !s.s.is_empty() {
            l.genau += 1; offen = Some((i, t + 0.062)); naechstes = s.bis + if erst { 2240 } else { 3520 };
        }
        warp = p;
        if !p && m.schnell_faellig(s.bis) {
            l.schnell += 1;
            m.hoeren(&vec![0.0; s.bis], 1 << 30, |_| Ok(s.s.clone()), |t| t.trim().to_string()).unwrap();
            if let Some(x) = m.anzeige(s.bis, neu_wort(s), true) { l.bild.push((t + 0.022, x)); }
        }
    }
    l
}

#[derive(Clone, Copy)]
struct P { f: usize, tau: f64, gap: f64, max: f64, best: usize, reif: f64, erst: usize, sofort: f64, anf: f64, cs: f64 }

fn kaskade(a: &A, p: P) -> Lauf {
    let mut l = Lauf { bild: vec![], genau: 0, schnell: 0 };
    let mut st = Stabil::mit(2, p.best);
    let (mut offen, mut genau, mut warp, mut letzt, mut gz, mut zeigt) = (None::<(usize, f64)>, None::<(usize, String)>, false, 0usize, 0usize, String::new());
    let mut zuletzt_genau = -9.0;
    let mut spaeter: Option<(String, usize)> = None;
    for (i, s) in a.st.iter().enumerate() {
        let t = s.bis as f64 / 16000.0;
        if let Some((j, wann)) = offen && wann <= t {
            offen = None;
            let g = a.st[j].g.clone();
            if !g.is_empty() {
                genau = Some((a.st[j].bis, g.clone()));
                let x = match &spaeter { Some((f, n)) if gz > a.st[j].bis => anstuecken(&g, f).map(|x| (x, *n)), _ => Some((g, 0)) };
                if let Some((x, n)) = x && let Some(x) = st.neu(&x, n, true) { zeigt = x.clone(); l.bild.push((wann, x)); }
            }
        }
        let pau = a.pause.get(s.bis / 1280).copied().unwrap_or(false);
        if pau { if !warp { l.genau += 1; offen = Some((i, t + 0.062)); zuletzt_genau = t; } warp = true; continue; }
        warp = false;
        if zeigt.is_empty() && p.anf > 0.0 && offen.is_none() && t >= zuletzt_genau + p.anf - 0.01 && !s.s.trim().is_empty() {
            l.genau += 1; offen = Some((i, t + 0.062)); zuletzt_genau = t;
        }
        let takt = if zeigt.is_empty() { p.erst } else { p.f };
        if s.bis < letzt + takt * 1280 { continue; }
        letzt = s.bis; gz = s.bis; l.schnell += 1;
        // Wer sich gewiss ist, darf auch frische Wörter gleich zeigen.
        let gew = s.gewiss.iter().rev().take_while(|g| **g < p.sofort).count();
        let n = s.enden.len().saturating_sub(s.sicher).max(neu_wort(s).min(gew));
        spaeter = Some((s.s.trim().into(), n));
        let x = match &genau { Some((_, g)) => anstuecken(g, s.s.trim()), None => Some(s.s.trim().to_string()) };
        let passt = x.is_some();
        if let Some(x) = x && let Some(x) = st.neu(&x, n, true) { zeigt = x.clone(); l.bild.push((t + 0.016, x)); }
        // Wo braucht es das genaue?
        let bis = genau.as_ref().map_or(0.0, |g| g.0 as f64 / 16000.0);
        let unsicher = s.enden.iter().zip(&s.gewiss).any(|(e, g)| *g < p.tau && *e > bis - 0.1 && *e <= t - p.reif);
        let alt = s.enden.iter().any(|e| *e > bis && *e < t - p.max);
        if offen.is_none() && t >= zuletzt_genau + p.gap && !s.s.trim().is_empty() && (unsicher || alt || !passt) {
            l.genau += 1; offen = Some((i, t + 0.016 + 0.062)); zuletzt_genau = t;
        }
    }
    l
}

fn worte(t: &str) -> Vec<String> { t.split_whitespace().map(kern).filter(|w| !w.is_empty()).collect() }

fn main() {
    let alle = laden(&std::env::args().nth(1).unwrap());
    let sek: f64 = alle.iter().map(|a| a.st.last().unwrap().bis as f64 / 16000.0).sum();
    let bericht = |name: String, lauf: &dyn Fn(&A) -> Lauf, cs: f64| {
        let (mut lat, mut zuerst, mut weg, mut lang, mut ng, mut ns) = (vec![], vec![], 0, 0, 0, 0);
        for a in &alle {
            let _ = &a.soll;
            let l = lauf(a);
            ng += l.genau + 1; ns += l.schnell;
            let e = a.st.last().unwrap();
            let ende = e.bis as f64 / 16000.0;
            let soll = worte(&e.g);
            let sw: Vec<String> = e.s.split_whitespace().map(kern).collect();
            let mut bild = l.bild.clone();
            bild.push((ende + 0.08, e.g.clone()));
            let mut vor = String::new();
            for (_, b) in &bild {
                let g = vor.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
                weg += vor.chars().count() - g; vor = b.clone();
            }
            lang += e.g.chars().count();
            let w: Vec<(f64, Vec<String>)> = bild.iter().map(|b| (b.0, worte(&b.1))).collect();
            if let Some(b) = l.bild.first() { zuerst.push(b.0 - e.enden.first().copied().unwrap_or(0.0)); }
            for (k, x) in soll.iter().enumerate() {
                // Ende dieses Worts nach dem schnellen Modell
                let Some(j) = (0..3).flat_map(|d| [k + d, k.wrapping_sub(d)]).find(|j| sw.get(*j) == Some(x)) else { continue };
                let Some(&en) = e.enden.get(j) else { continue };
                let da = w.iter().rposition(|b| b.1.get(k) != Some(x)).map_or(w[0].0, |i| w[i + 1].0);
                lat.push((da - en).max(-0.2));
            }
        }
        lat.sort_by(f64::total_cmp); zuerst.sort_by(f64::total_cmp);
        let q = |f: f64| lat[(lat.len() as f64 * f) as usize] * 1000.0;
        let k = (ng as f64 * 63.0 + ns as f64 * cs) / sek;
        println!("{name:44} Wort {:4.0} {:5.0} {:5.0} Mittel {:4.0} | erstes {:4.0} | weg {:3.0} % | genau {:.2}/s schnell {:.2}/s | {k:4.0} ms/s", q(0.5), q(0.75), q(0.9), lat.iter().sum::<f64>() / lat.len() as f64 * 1000.0, zuerst[zuerst.len() / 2] * 1000.0, 100.0 * weg as f64 / lang as f64, ng as f64 / sek, ns as f64 / sek);
    };
    bericht("2.10.0".into(), &jetzt, 22.0);
    let mut p = P { f: 3, tau: 0.5, gap: 0.48, max: 9.0, best: 2, reif: 0.16, erst: 2, sofort: 2.0, anf: 0.0, cs: 22.0 };
    let mut n = 0;
    for z in std::env::args().skip(2) {
        n += 1;
        for kv in z.split(',') {
            let (k, v) = kv.split_once('=').unwrap();
            let v: f64 = v.parse().unwrap();
            match k { "f" => p.f = v as usize, "tau" => p.tau = v, "gap" => p.gap = v, "max" => p.max = v, "best" => p.best = v as usize, "reif" => p.reif = v, "erst" => p.erst = v as usize, "sofort" => p.sofort = v, "anf" => p.anf = v, "cs" => p.cs = v, _ => panic!("{k}") }
        }
        bericht(format!("{n} {z}"), &|a| kaskade(a, p), p.cs);
    }
}
