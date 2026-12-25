//! Das Wörterbuch als Tabelle sichern und wieder einlesen.
use super::*;

impl Haupt {
    pub(super) fn woerterbuch_ausgeben(&'static self) {
        let p = NSSavePanel::savePanel(self.mtm);
        p.setNameFieldStringValue(&ns("Vellum Wörterbuch.csv"));
        p.setExtensionHidden(false);
        p.setMessage(Some(&ns("Die Tabelle lässt sich in Numbers und Excel bearbeiten und hier wieder importieren.")));
        p.setPrompt(Some(&ns("Exportieren")));
        if p.runModal() != NSModalResponseOK {
            return;
        }
        let Some(wo) = p.URL().and_then(|u| u.path()) else { return };
        // Direkt an den gewählten Ort: Nur für ihn gilt die Erlaubnis, nicht für eine vorläufige Datei daneben.
        let r = std::fs::write(wo.to_string(), korrektur::als_tabelle(&self.e.borrow().korrekturen));
        self.meldung.replace(r.err().map(|f| format!("Das Wörterbuch ließ sich nicht exportieren: {f}")));
        self.neu_zeichnen();
    }

    pub(super) fn woerterbuch_einlesen(&'static self) {
        /// Ein volles Wörterbuch hat höchstens rund 160 KB.
        const HOECHSTENS: u64 = 1 << 20;
        let p = NSOpenPanel::openPanel(self.mtm);
        p.setMessage(Some(&ns("CSV-Datei mit zwei Spalten: was Vellum versteht und wie es geschrieben sein soll. Vorhandene Einträge bleiben.")));
        p.setPrompt(Some(&ns("Importieren")));
        if p.runModal() != NSModalResponseOK {
            return;
        }
        let Some(wo) = p.URL().and_then(|u| u.path()) else { return };
        let wo = wo.to_string();
        let roh = match std::fs::metadata(&wo) {
            Ok(m) if !m.is_file() || m.len() > HOECHSTENS => Err("Das ist keine CSV-Datei mit einem Wörterbuch.".into()),
            _ => std::fs::read(&wo).map_err(|f| f.to_string()),
        };
        let mut r = Err(String::new());
        match roh {
            Ok(roh) => self.aendern(|e| r = korrektur::einlesen(&mut e.korrekturen, &roh).map_err(String::from)),
            Err(f) => r = Err(f),
        }
        let (titel, satz) = r.map_or_else(|f| ("Import nicht möglich".into(), f), |e| e.worte());
        let f = NSAlert::new(self.mtm);
        f.setMessageText(&ns(&titel));
        f.setInformativeText(&ns(&satz));
        f.runModal();
    }
}
