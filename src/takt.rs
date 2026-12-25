#![allow(non_snake_case)]

/// Etwas weniger als ein Vielfaches des Takts im Diktat, sonst fiele ein Stand aus, sobald der Ton ein paar Millisekunden später eintrifft.
const SPIEL: usize = 320;
/// Mindestabstand der Stände mitten im Satz.
pub fn MITTEN() -> usize { wert("MITTEN", 0).map_or(16_000 * 24 / 100 - SPIEL, |w| w * 16) }
/// Bis die ersten Wörter dastehen, folgen die Stände dichter: Zwei nacheinander müssen sie hören.
pub fn ANFANG() -> usize { wert("ANFANG", 0).map_or(16_000 * 16 / 100 - SPIEL, |w| w * 16) }
/// Im größeren Fenster dauert ein Stand zwei- bis viermal so lang. Der nächste folgt frühestens nach diesem Vielfachen davon, so
/// verbraucht ein langes Diktat kaum mehr als ein kurzes.
pub fn LUFT() -> f64 { wert("LUFT", 0).map_or(3.0, |w| w as f64 / 10.0) }
/// Ist der letzte genaue Stand so alt, geht es solange mit dem schnellen Text weiter.
pub fn VERALTET() -> usize { wert("VERALTET", 0).map_or(16_000 * 46 / 100, |w| w * 16) }
/// So oft hört dann das schnelle.
pub fn UEBERBRUECKEN() -> usize { wert("UEBERBRUECKEN", 0).map_or(16_000 * 32 / 100 - SPIEL, |w| w * 16) }
/// Schreibt das genaue Modell selbst mit, hört das schnelle nur noch so oft, für den Vergleich am Ende.
pub fn NEBENBEI() -> usize { wert("NEBENBEI", 0).map_or(16_000 - SPIEL, |w| w * 16) }

pub fn wert(n: &str, _: usize) -> Option<usize> { std::env::var(format!("V_{n}")).ok()?.parse().ok() }
