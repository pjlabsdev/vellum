fn main() {
    #[cfg(target_os = "macos")]
    {
        let a: Vec<String> = std::env::args().skip(1).collect();
        if let [probe, kennung, datei] = a.as_slice() && probe == "--schreibprobe" {
            return vellum::mac::schreibprobe::laufen(kennung, datei);
        }
        if let [probe, kennung, datei] = a.as_slice() && probe == "--platzprobe" {
            return vellum::ui::platzprobe::laufen(kennung, datei);
        }
        vellum::ui::app::starten();
    }
    #[cfg(not(target_os = "macos"))]
    eprintln!("Vellum läuft nur auf dem Mac.");
}
