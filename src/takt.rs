//! Wie oft die Modelle beim Sprechen mithören, in Werten zu 16 kHz. Ein Durchgang des genauen kostet im kleinsten Fenster 63 ms, im größten
//! über 200, einer des schnellen 22. Für den fertigen Text ist es gleich, denn am Ende hört das genaue ohnehin alles noch einmal.
//!
//! Bis 2.10 schrieb mitten im Satz das genaue Modell mit, vier Mal je Sekunde. Jetzt schreibt das schnelle, und das genaue bessert nach. Lange
//! Diktate kosteten am meisten, weil das genaue in jeder kleinen Pause bis zu 35 s von vorn hörte.

/// Etwas weniger als ein Vielfaches des Takts im Diktat, sonst fiele ein Stand aus, sobald der Ton ein paar Millisekunden später eintrifft.
const SPIEL: usize = 320;
/// So oft hört das schnelle Modell.
pub const STAND: usize = 16_000 * 32 / 100 - SPIEL;
/// So oft, bis die ersten Wörter dastehen.
pub const ANFANG: usize = 16_000 * 16 / 100 - SPIEL;
/// So lange nach dem letzten Mal hört das genaue Modell mitten im Satz noch einmal alles.
pub const MITTEN: usize = 16_000 * 2;
/// So bald, wenn der schnelle Text nicht mehr an den genauen passt und die Anzeige deshalb stillsteht.
pub const EILIG: usize = 16_000 * 48 / 100 - SPIEL;
/// Das genaue Modell hört frühestens nach diesem Vielfachen seiner letzten Dauer wieder zu, in eiligen Fällen nach `LUFT`.
pub const MUSSE: usize = 20;
/// Beginnt eine Pause, darf es früher sein: Vielleicht ist es das Ende, und dann soll der Text beim Loslassen fertig dastehen.
pub const ATEMPAUSE: usize = 8;
pub const LUFT: usize = 3;
/// In einer Pause, die so lange dauert, hört es auf jeden Fall.
pub const STEHT: usize = 16_000 * 3 / 10;
