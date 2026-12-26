// Spielt aufgezeichnete Ereignisse durch die Mitschrift und zählt gelöschte Zeichen.
use vellum::mitschrift::Mitschrift;
fn main() {
    let laut = std::env::var_os("LAUT").is_some();
    for datei in std::env::args().skip(1) {
        let (mut m, mut da, mut weg, mut aend, mut summe, mut laenge, mut alles) = (Mitschrift::default(), String::new(), 0usize, 0, 0usize, 0usize, Vec::new());
        let mut n = 0usize;
        for z in std::fs::read_to_string(&datei).unwrap().lines() {
            let t: Vec<&str> = z.split('\t').collect();
            let s = |i: usize| -> String { text(t[i]) };
            let neu = match t[0] {
                "@H" => { n = t[1].parse().unwrap(); let r = s(2); m.spielen(n, r); None }
                "@A" => m.anzeige(t[1].parse().unwrap(), t[2] == "true"),
                "@M" => m.mitgehoert(t[1].parse().unwrap(), s(2), true),
                "@F" => { let x = s(2); Some(m.festlegen(t[1].parse().unwrap(), x)) }
                _ => {
                    if z.contains(".wav:") { summe += weg; laenge += da.chars().count(); alles.push(weg); (m, da, weg) = (Mitschrift::default(), String::new(), 0); }
                    None
                }
            };
            if let Some(x) = neu {
                let g = da.chars().zip(x.chars()).take_while(|(a, b)| a == b).count();
                let w = da.chars().count() - g;
                if laut && w > 60 { let k = |t: &str| t.chars().skip(g.saturating_sub(12)).take(60).collect::<String>(); println!("  {w} {} {:.2} | {} => {}", t[0], n as f64 / 16000.0, k(&da), k(&x)); }
                weg += w; if w > 0 { aend += 1; } da = x;
            }
        }
        println!("{datei}: {summe} von {laenge} = {} %, {aend} Änderungen {alles:?}", 100 * summe / laenge.max(1));
    }
}
fn text(t: &str) -> String {
    let t = &t[1..t.len() - 1]; let mut o = String::new(); let mut c = t.chars().peekable();
    while let Some(x) = c.next() { if x == '\\' { match c.next() { Some('n') => o.push('\n'), Some('u') => { c.next(); let h: String = c.by_ref().take_while(|c| *c != '}').collect(); o.push(char::from_u32(u32::from_str_radix(&h, 16).unwrap()).unwrap()); } Some(y) => o.push(y), None => {} } } else { o.push(x) } }
    o
}
