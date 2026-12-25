//! Wählt, wohin und auf welchem Weg ein Diktat schreibt: in ein lesbares Feld, laufend mit Tasten oder erst am Ende mit Tasten.
use super::super::tasten::{Tasten, auch_live, geheime_eingabe};
use super::*;

/// Wohin ein Diktat schreibt.
pub struct Ziel {
    pub feld: Box<dyn Zielfeld>,
    pub app: String,
    pub pid: i32,
    /// Änderungen weiter vorn kosten hier viele Tastendrücke.
    pub nur_hinten: bool,
    /// Erst der fertige Text wird geschrieben, in einem Stück.
    pub am_ende: bool,
}

/// Hat etwas davon den Fokus, landen Tasten nicht in einem Text, sondern wählen, blättern oder lösen etwas aus.
const KEIN_TEXT: [&str; 18] = [
    "AXTable", "AXOutline", "AXList", "AXBrowser", "AXRow", "AXCell", "AXButton", "AXCheckBox", "AXRadioButton", "AXPopUpButton",
    "AXMenuButton", "AXMenu", "AXMenuItem", "AXMenuBar", "AXSlider", "AXLink", "AXImage", "AXWebArea",
];

pub fn ziel() -> Result<Ziel, KeinFeld> {
    let v = vorn().ok_or(KeinFeld::KeinTextfeld)?;
    if !freigegeben(false) {
        return Err(KeinFeld::OhneFreigabe);
    }
    let live = auch_live(&v.kennung);
    if !live {
        match FremdesFeld::im_fokus() {
            Ok(f) => return Ok(Ziel { app: v.name, pid: v.pid, nur_hinten: f.web, am_ende: false, feld: Box::new(f) }),
            Err(KeinFeld::KeinTextfeld) => {}
            Err(e) => return Err(e),
        }
        // SAFETY: wie in `suchen`.
        let a = unsafe { AXUIElement::new_application(v.pid) };
        let rolle = als::<AXUIElement>(&a, "AXFocusedUIElement").and_then(|f| text(&f, "AXRole")).unwrap_or_default();
        if KEIN_TEXT.contains(&rolle.as_str()) {
            return Err(KeinFeld::KeinTextfeld);
        }
    }
    if geheime_eingabe() {
        return Err(KeinFeld::Kennwort);
    }
    Ok(Ziel { feld: Box::new(Tasten::neu(v.pid, live, "").in_app(&v.kennung)), app: v.name, pid: v.pid, nur_hinten: true, am_ende: !live })
}

/// Was die App vorn über ihr Feld verrät, ohne dessen Inhalt. Für die Schreibprobe.
pub(in crate::mac) fn befund() -> String {
    let Some(v) = vorn() else { return "nichts vorn".into() };
    // SAFETY: wie in `suchen`.
    let a = unsafe { AXUIElement::new_application(v.pid) };
    let an = |n: &str| als::<CFBoolean>(&a, n).map(|b| b.as_bool());
    let schalter = format!("{} manuell {:?} erweitert {:?}", v.kennung, an("AXManualAccessibility"), an(ERWEITERT));
    let Some(f) = als::<AXUIElement>(&a, "AXFocusedUIElement") else { return format!("{schalter}, kein Fokus") };
    format!(
        "{schalter}, {:?}/{:?} web {} setzbar {} Auswahl {:?} Länge {:?}",
        text(&f, "AXRole"), text(&f, "AXSubrole"), im_web(&f), setzbar(&f, "AXSelectedText"), auswahl(&f), inhalt(&f).map(|t| t.len()),
    )
}
