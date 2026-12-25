//! Versuch: spielt gespeicherte Stände beider Modelle mit verschiedenen Takten nach.
use std::path::Path;
use vellum::mitschrift::Mitschrift;
use vellum::stabil::{frisch, kern};

type Genau = (Vec<f64>, Vec<(f64, f64, String)>);
type Schnell = (Vec<f64>, Vec<(f64, f64, String, Vec<f64>, usize)>);

#[derive(Clone, Copy)]
struct Art {
    /// Mindestabstand genau, Höchstabstand ohne neues Wort, Abstand schnell, Veraltet, jeweils ms.
    g: usize,
    max: usize,
    s: usize,
    v: usize,
    /// So viele neue Wörter braucht es.
    neu: usize,
    /// Abstand, bis das erste Wort dasteht, nötige Stände dafür und für eine Änderung weiter vorn.
    start: usize,
    n: usize,
    best: usize,
}

fn worte(t: &str) -> Vec<String> {
    t.split_whitespace().map(kern).filter(|w| !w.is_empty()).collect()
}

pub fn laufen(g: &str, s: &str) -> Result<(), String> {
    let mut daten = Vec::new();
    for d in std::fs::read_dir(g).map_err(|e| e.to_string())? {
        let p = d.map_err(|e| e.to_string())?.path();
        let lesen = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{p:?} {e}"));
        let a: Genau = serde_json::from_str(&lesen(&p)?).map_err(|e| e.to_string())?;
        let b: Schnell = serde_json::from_str(&lesen(&Path::new(s).join(p.file_name().unwrap()))?).map_err(|e| e.to_string())?;
        daten.push((a, b));
    }
    let mut arten = vec![];
    for (g, n, best) in [(80, 3, 2), (160, 3, 2), (160, 2, 2), (240, 2, 2), (240, 2, 1), (320, 2, 1), (400, 2, 1), (400, 1, 1), (480, 2, 1), (640, 2, 1), (800, 2, 1), (800, 1, 1), (1000, 1, 1), (1200, 1, 1)] {
        for start in [80, 160, 240] {
            arten.push(Art { g, max: 0, s: 1000, v: g + 160, neu: 0, start, n, best });
        }
    }
    println!("genau hoechstens schnell veraltet neu | genau/s schnell/s Watt | zuerst 25 50 75 90 | fertig 25 50 75 90 | erstes Wort | geloescht %");
    for a in arten {
        eins(&daten, a);
    }
    Ok(())
}

fn eins(daten: &[(Genau, Schnell)], a: Art) {
    // SAFETY: nur ein Faden.
    unsafe { std::env::set_var("VELLUM_VERALTET", a.v.to_string()) };
    unsafe { std::env::set_var("VELLUM_ANFANG", a.n.to_string()) };
    unsafe { std::env::set_var("VELLUM_BEST", a.best.to_string()) };
    let (mut ng, mut ns, mut sek) = (0, 0, 0.0);
    let (mut zuerst, mut fertig, mut erstes, mut weg, mut alle) = (vec![], vec![], vec![], 0, 0);
    for ((enden, gs), (_, ss)) in daten {
        let mut m = Mitschrift::default();
        let mut letztes = -9.0;
        let (mut naechstes, mut gesendet, mut unterwegs): (f64, usize, Option<usize>) = (0.0, 0, None);
        let (mut gehoert, mut gezeigt): (f64, Vec<(f64, String)>) = (-9.0, vec![]);
        let (ab, bis) = (enden[0] - 0.4, enden[enden.len() - 1] + 0.3);
        sek += bis - ab;
        for i in 0..gs.len().min(ss.len()) {
            let t = gs[i].0;
            if let Some(j) = unterwegs.take() {
                if let Some(x) = m.mitgehoert((gs[j].0 * 16_000.0) as usize, gs[j].2.clone(), true) {
                    gezeigt.push((gs[j].0 + 0.055, x));
                }
            }
            let zaehlt = t >= ab && t <= bis;
            let laenge = (t * 16_000.0) as usize;
            let n = m.text().split_whitespace().count();
            let da = !m.leer();
            let faellig = if a.max == 0 { true } else { t >= naechstes - a.g as f64 / 1000.0 + a.max as f64 / 1000.0 - 1e-6 || (a.neu > 0 && n >= gesendet + a.neu) };
            if t >= ab && ((t >= naechstes - 1e-6 && faellig) || (!da && t >= letztes + a.start as f64 / 1000.0 - 1e-6)) {
                letztes = t;
                (unterwegs, naechstes, gesendet) = (Some(i), t + a.g as f64 / 1000.0, n);
                ng += usize::from(zaehlt);
            }
            if t >= ab && !(m.genau_dabei(laenge) && t < gehoert + a.s as f64 / 1000.0 - 1e-6) && t >= gehoert + a.s.min(160) as f64 / 1000.0 - 1e-6 {
                gehoert = t;
                ns += usize::from(zaehlt);
                let (_, _, text, wann, sicher) = &ss[i];
                let _ = m.hoeren(&vec![0.0; laenge], usize::MAX, |_| Ok(text.clone()), |t| t.into());
                if let Some(x) = m.anzeige(laenge, frisch(wann, t).max(wann.len() - sicher), true) {
                    gezeigt.push((t + 0.025 + if unterwegs == Some(i) { 0.04 } else { 0.0 }, x));
                }
            }
        }
        gezeigt.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ende = &gs[gs.len() - 1];
        gezeigt.push((ende.0 + 0.055, ende.2.clone()));
        let ziel = worte(&ende.2);
        let st: Vec<_> = gezeigt.iter().map(|(t, x)| (*t, worte(x))).collect();
        for k in 0..enden.len().min(ziel.len()) {
            let f = st.iter().find(|s| s.1.get(k) == Some(&ziel[k])).unwrap();
            zuerst.push(f.0 - enden[k]);
            let l = st.iter().rposition(|s| s.1.get(..=k) != Some(&ziel[..=k])).map_or(0, |i| i + 1);
            fertig.push(st[l.min(st.len() - 1)].0 - enden[k]);
        }
        erstes.push(st.iter().find(|s| !s.1.is_empty()).unwrap().0 - enden[0]);
        alle += ende.2.chars().count();
        for w in gezeigt.windows(2) {
            let gl = w[0].1.chars().zip(w[1].1.chars()).take_while(|(a, b)| a == b).count();
            weg += w[0].1.chars().count() - gl;
        }
    }
    let q = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        [0.25, 0.5, 0.75, 0.9].map(|q| format!("{:5.0}", 1000.0 * v[(v.len() as f64 * q) as usize])).join("")
    };
    let (g, s) = (ng as f64 / sek, ns as f64 / sek);
    println!("{:4} {:5} {:4} {:4} {}/{}/{} | {g:5.2} {s:5.2} {:5.2} | {} | {} | {} | {:3.0}", a.g, a.max, a.s, a.v, a.start, a.n, a.best, g * 0.5 + s * 0.18, q(&mut zuerst), q(&mut fertig), q(&mut erstes), 100.0 * weg as f64 / alle as f64);
}
