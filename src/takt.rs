//! Wie oft die Modelle beim Sprechen mithören, in Werten zu 16 kHz. Ein Durchgang des genauen kostet rund ein halbes Joule, einer des
//! schnellen rund 0,2. Bis 2.7 hörte das genaue alle 80 ms mit, das waren beim Diktieren rund 7 W. Für den fertigen Text ist es gleich,
//! denn in jeder Pause und am Ende hört das genaue Modell ohnehin alles noch einmal.
//!
//! Nachgespielt mit 30 Aufnahmen: Alle 240 ms steht ein Wort im Mittel 80 ms später endgültig da als alle 80 ms, für ein Drittel des Stroms.
//! Einmal je Sekunde sind es 480 ms, für ein Achtel. Das schnelle dazwischen öfter zu fragen, kostet mehr, als es bringt.

/// Etwas weniger als ein Vielfaches des Takts im Diktat, sonst fiele ein Stand aus, sobald der Ton ein paar Millisekunden später eintrifft.
const SPIEL: usize = 320;
/// Mindestabstand der Stände mitten im Satz.
pub const MITTEN: usize = 16_000 * 24 / 100 - SPIEL;
/// Bis die ersten Wörter dastehen, folgen die Stände dichter: Zwei nacheinander müssen sie hören.
pub const ANFANG: usize = 16_000 * 16 / 100 - SPIEL;
/// Im größeren Fenster dauert ein Stand zwei- bis viermal so lang. Der nächste folgt frühestens nach diesem Vielfachen davon, so
/// verbraucht ein langes Diktat kaum mehr als ein kurzes.
pub const LUFT: f64 = 3.0;
/// Ist der letzte genaue Stand so alt, geht es solange mit dem schnellen Text weiter.
pub const VERALTET: usize = 16_000 * 46 / 100;
/// So oft hört dann das schnelle.
pub const UEBERBRUECKEN: usize = 16_000 * 32 / 100 - SPIEL;
/// Schreibt das genaue Modell selbst mit, hört das schnelle nur noch so oft, für den Vergleich am Ende.
pub const NEBENBEI: usize = 16_000 - SPIEL;
