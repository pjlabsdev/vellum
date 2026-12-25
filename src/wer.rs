//! Wortfehlerrate. Verglichen wird kleingeschrieben und ohne Satzzeichen, wie es bei FLEURS üblich ist.
use unicode_normalization::UnicodeNormalization;

/// Satzzeichen werden zu Lücken, Kleinschreibung, ein Leerzeichen zwischen Wörtern. Zahlwörter bleiben, wie sie sind:
/// „20“ gegen „zwanzig“ zählt für jedes Modell gleich als Fehler.
pub fn normal(text: &str) -> Vec<String> {
    let klein: String = text.nfkc().collect::<String>().to_lowercase();
    let zeichen: Vec<char> = klein.chars().collect();
    let mut aus = String::new();
    for (i, &c) in zeichen.iter().enumerate() {
        let nachbar_ziffer = i > 0 && zeichen[i - 1].is_ascii_digit() && zeichen.get(i + 1).is_some_and(char::is_ascii_digit);
        match c {
            // „1.000“ und „1000“ sind dieselbe Zahl, „3,5“ bleibt eine Zahl.
            '.' if nachbar_ziffer => {}
            ',' if nachbar_ziffer => aus.push(','),
            c if c.is_alphanumeric() => aus.push(c),
            '\'' | '’' => {}
            _ => aus.push(' '),
        }
    }
    aus.split_whitespace().map(String::from).collect()
}

/// Kleinste Zahl an Ersetzungen, Auslassungen und Einfügungen.
pub fn abstand<T: PartialEq>(soll: &[T], ist: &[T]) -> usize {
    let mut zeile: Vec<usize> = (0..=ist.len()).collect();
    for (i, s) in soll.iter().enumerate() {
        let mut schraeg = zeile[0];
        zeile[0] = i + 1;
        for (j, t) in ist.iter().enumerate() {
            let neu = (schraeg + usize::from(s != t)).min(zeile[j] + 1).min(zeile[j + 1] + 1);
            schraeg = zeile[j + 1];
            zeile[j + 1] = neu;
        }
    }
    zeile[ist.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zaehlt_fehler() {
        let w = |s: &str| normal(s);
        assert_eq!(abstand(&w("Das ist, gut!"), &w("das ist gut")), 0);
        assert_eq!(abstand(&w("a b c d"), &w("a x c")), 2);
        assert_eq!(abstand(&w(""), &w("a b")), 2);
        assert_eq!(normal("1.000 Straße, 3,5 E-Mails"), ["1000", "straße", "3,5", "e", "mails"]);
    }
}
