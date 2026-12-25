//! Wählt, wohin und auf welchem Weg ein Diktat schreibt: in ein lesbares Feld, über Words eigene Schnittstelle, mit Tasten oder nur anhängend mit Tasten.
use super::super::tasten::{Tasten, auch_live, geheime_eingabe};
use super::super::word::{WORD, Word};
use super::*;
use crate::dokument::Abschnitt;

/// Wohin ein Diktat schreibt.
pub struct Ziel {
    pub feld: Box<dyn Zielfeld>,
    pub app: String,
    pub pid: i32,
    /// Änderungen weiter vorn kosten hier viele Tastendrücke.
    pub nur_hinten: bool,
    /// Nichts lässt sich zurücknehmen oder nachbessern, siehe `anhang`.
    pub nur_anhaengen: bool,
}

/// Hat etwas davon den Fokus, landen Tasten nicht in einem Text, sondern wählen, blättern oder lösen etwas aus.
const KEIN_TEXT: [&str; 18] = [
    "AXTable", "AXOutline", "AXList", "AXBrowser", "AXRow", "AXCell", "AXButton", "AXCheckBox", "AXRadioButton", "AXPopUpButton",
    "AXMenuButton", "AXMenu", "AXMenuItem", "AXMenuBar", "AXSlider", "AXLink", "AXImage", "AXWebArea",
];

fn rolle_im_fokus(pid: i32) -> String {
    // SAFETY: wie in `suchen`.
    let a = unsafe { AXUIElement::new_application(pid) };
    unsafe { a.set_messaging_timeout(1.0) };
    als::<AXUIElement>(&a, "AXFocusedUIElement").and_then(|f| text(&f, "AXRole")).unwrap_or_default()
}

/// In Word liegt der Fokus auch einmal im Suchfeld, in einem Dialog oder in der Leiste oben statt im Dokument.
fn im_eingabefeld(pid: i32) -> bool {
    let rolle = rolle_im_fokus(pid);
    matches!(rolle.as_str(), "AXTextField" | "AXTextArea" | "AXComboBox") || KEIN_TEXT.contains(&rolle.as_str())
}

pub fn ziel() -> Result<Ziel, KeinFeld> {
    let v = vorn().ok_or(KeinFeld::KeinTextfeld)?;
    if !freigegeben(false) {
        return Err(KeinFeld::OhneFreigabe);
    }
    let live = auch_live(&v.kennung);
    if v.kennung == WORD && !im_eingabefeld(v.pid)
        && let Some(a) = Word::neu(v.pid).and_then(Abschnitt::neu)
    {
        return Ok(Ziel { feld: Box::new(a), app: v.name, pid: v.pid, nur_hinten: false, nur_anhaengen: false });
    }
    if !live {
        match FremdesFeld::im_fokus() {
            Ok(f) => return Ok(Ziel { app: v.name, pid: v.pid, nur_hinten: f.web, nur_anhaengen: false, feld: Box::new(f) }),
            Err(KeinFeld::KeinTextfeld) => {}
            Err(e) => return Err(e),
        }
        if KEIN_TEXT.contains(&rolle_im_fokus(v.pid).as_str()) {
            return Err(KeinFeld::KeinTextfeld);
        }
    }
    if geheime_eingabe() {
        return Err(KeinFeld::Kennwort);
    }
    Ok(Ziel { feld: Box::new(Tasten::neu(v.pid, live, "").in_app(&v.kennung)), app: v.name, pid: v.pid, nur_hinten: true, nur_anhaengen: !live })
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
