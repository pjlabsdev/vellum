pub mod abschluss;
pub mod algebra;
pub mod anhang;
pub mod befehle;
pub mod bewegung;
#[cfg(target_os = "macos")]
pub mod cohere;
#[cfg(target_os = "macos")]
pub mod cohere_gross;
#[cfg(target_os = "macos")]
pub mod coreml;
pub mod dateien;
pub mod dokument;
pub mod echtzeit;
pub mod einstellungen;
pub mod fortlaufend;
pub mod gewichte;
pub mod korrektur;
pub mod kuerzel;
pub mod live;
#[cfg(target_os = "macos")]
pub mod mac;
pub mod mel;
pub mod mitschrift;
pub mod packen;
#[cfg(target_os = "macos")]
pub mod parakeet;
pub mod platz;
pub mod schnitt;
pub mod schreiber;
pub mod speicher;
pub mod sprache;
pub mod stabil;
pub mod stille;
pub mod tafel;
pub mod tdt;
#[cfg(target_os = "macos")]
pub mod ui;
pub mod umtasten;
pub mod verlauf;
pub mod vorgriff;
pub mod vorrang;
pub mod wav;
pub mod wer;
pub mod wortschatz;
pub mod zahlen;
pub mod zuschneiden;

#[global_allocator]
static SPEICHER: speicher::Speicher = speicher::Speicher;
pub fn versuch(name: &str, sonst: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(sonst)
}
