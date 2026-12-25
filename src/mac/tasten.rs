//! Schreiben wie mit der Tastatur, für alles ohne lesbares Textfeld: Terminals, Excel-Zellen, Fernsteuerungen, eigene Oberflächen.
//! Zurücklesen geht dort nicht. Gemerkt wird nur das selbst Geschriebene; ein Wechsel des Fensters beendet das Schreiben.
use super::einfuegen::{RUECKSCHRITT, als, fremde_tasten, taste, tippen_in_stuecken, vorn};
use crate::live::{Stand, Zielfeld, nur_text};
use objc2_application_services::AXUIElement;
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::CGEventFlags;

/// Hier landet jede Taste sicher im Text, die Rücktaste also auch. Nur dann wird live geschrieben und nachgebessert.
/// Anderswo könnte sie etwas löschen, das nicht Vellum gehört, etwa eine markierte Mail; dort kommt der Text am Ende in einem Stück.
const LIVE: [&str; 11] = [
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "net.kovidgoyal.kitty",
    "org.alacritty",
    "io.alacritty",
    "com.github.wez.wezterm",
    "dev.warp.Warp-Stable",
    "co.zeit.hyper",
    "org.tabby",
    "com.microsoft.Excel",
];

pub fn auch_live(kennung: &str) -> bool {
    LIVE.contains(&kennung)
}

pub struct Tasten {
    pid: i32,
    anwendung: CFRetained<AXUIElement>,
    fenster: Option<CFRetained<AXUIElement>>,
    /// Stand der fremden Tasten beim Beginn. Nach jeder weiteren wäre unklar, was die Rücktaste löscht.
    tasten: Option<u64>,
    stand: Stand,
}

impl Tasten {
    /// `schon` hat Vellum dort bereits getippt.
    pub fn neu(pid: i32, live: bool, schon: &str) -> Self {
        // SAFETY: Eine beendete App führt nur zu Fehlern bei den Abfragen.
        let anwendung = unsafe { AXUIElement::new_application(pid) };
        unsafe { anwendung.set_messaging_timeout(1.0) };
        let fenster = als::<AXUIElement>(&anwendung, "AXFocusedWindow");
        Self { pid, anwendung, fenster, tasten: live.then(fremde_tasten), stand: nur_text(schon) }
    }
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

/// Fragt gerade etwas nach einem Kennwort? Ohne lesbares Feld ist das der einzige Hinweis darauf.
pub fn geheime_eingabe() -> bool {
    // SAFETY: Reine Abfrage ohne Bedingungen.
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// Ein Umbruch würde den Befehl abschicken, andere Steuerzeichen könnten ihn abbrechen.
fn harmlos(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

impl Zielfeld for Tasten {
    fn lesen(&mut self) -> Option<Stand> {
        let da = self.tasten.is_none_or(|t| t == fremde_tasten())
            && vorn().is_some_and(|v| v.pid == self.pid)
            && als::<AXUIElement>(&self.anwendung, "AXFocusedWindow") == self.fenster;
        da.then(|| self.stand.clone())
    }

    /// Nur das Ende lässt sich mit der Rücktaste erreichen.
    fn waehlen(&mut self, ab: usize, laenge: usize) -> bool {
        let geht = ab + laenge == self.stand.text.len() && (laenge == 0 || self.tasten.is_some());
        if geht {
            (self.stand.ab, self.stand.laenge) = (ab, laenge);
        }
        geht
    }

    fn mehrzeilig(&self) -> bool {
        false
    }

    fn schreiben(&mut self, text: &str, soll: &Stand) -> Result<(), String> {
        // Eine Rücktaste löscht in der Shell ein ganzes Zeichen, nicht eine UTF-16-Einheit.
        let weg = String::from_utf16_lossy(&self.stand.text[self.stand.ab..]).chars().count();
        for _ in 0..weg {
            taste(self.pid, RUECKSCHRITT, CGEventFlags(0))?;
        }
        tippen_in_stuecken(self.pid, &harmlos(text), || true)?;
        self.stand = soll.clone();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schickt_nie_einen_befehl_ab() {
        assert_eq!(harmlos("eins\nzwei\u{3}\tä"), "eins zwei  ä");
    }
}
