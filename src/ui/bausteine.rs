//! Wiederkehrende Teile nach TorBar: Kachel, Symbolkreis, Modusknopf, Station, Menüzeile, Hinweis.
pub use super::flaeche::{Farbe, Flaeche, Fuellung};
pub use super::kurve::Kurve;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSEdgeInsets, NSObjectProtocol, NSSize, NSString};
use std::cell::RefCell;

pub fn ns(t: &str) -> Retained<NSString> {
    NSString::from_str(t)
}

// ---------------------------------------------------------------- Auslöser

type Tat = Box<dyn Fn(&AnyObject)>;

define_class!(
    // SAFETY: NSObject stellt keine Bedingungen an Unterklassen.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Tat]
    #[name = "VellumAusloeser"]
    pub struct Ausloeser;

    impl Ausloeser {
        #[unsafe(method(los:))]
        fn los(&self, von: &AnyObject) {
            // Die Tat kann den Halter leeren; bis sie fertig ist, muss dieses Ziel leben.
            let _bleibt = self.retain();
            (self.ivars())(von);
        }
    }

    unsafe impl NSObjectProtocol for Ausloeser {}
);

/// Hält die Ziele der Steuerelemente am Leben; diese selbst halten ihr Ziel nur schwach.
#[derive(Default)]
pub struct Halter(RefCell<Vec<Retained<Ausloeser>>>);

impl Halter {
    pub fn ziel(&self, mtm: MainThreadMarker, tat: impl Fn(&AnyObject) + 'static) -> Retained<Ausloeser> {
        let a = Ausloeser::alloc(mtm).set_ivars(Box::new(tat));
        // SAFETY: gewöhnliches `init`.
        let a: Retained<Ausloeser> = unsafe { msg_send![super(a), init] };
        self.0.borrow_mut().push(a.clone());
        a
    }

    pub fn verbinden(&self, c: &NSControl, tat: impl Fn(&AnyObject) + 'static) {
        let z = self.ziel(c.mtm(), tat);
        // SAFETY: `los:` nimmt genau den Absender entgegen.
        unsafe {
            c.setTarget(Some(&z));
            c.setAction(Some(sel!(los:)));
        }
    }
}

pub fn an(c: &NSLayoutConstraint) {
    c.setActive(true);
}

pub fn breite(v: &NSView, b: f64) {
    an(&v.widthAnchor().constraintEqualToConstant(b));
}

pub fn hoehe(v: &NSView, h: f64) {
    an(&v.heightAnchor().constraintEqualToConstant(h));
}

// ---------------------------------------------------------------- Text und Symbole

#[derive(Clone, Copy)]
pub enum Schrift {
    Titel,
    Koerper,
    Betont,
    Zeile,
    ZeileMittel,
    Unterzeile,
    Klein,
    KleinBetont,
    Winzig,
}

impl Schrift {
    pub fn ns(self) -> Retained<NSFont> {
        // SAFETY: Die Gewichte sind Konstanten von AppKit.
        let (g, w) = unsafe {
            match self {
                Schrift::Titel => (15.0, NSFontWeightSemibold),
                Schrift::Koerper => (13.0, NSFontWeightRegular),
                Schrift::Betont => (13.0, NSFontWeightSemibold),
                Schrift::Zeile => (12.0, NSFontWeightRegular),
                Schrift::ZeileMittel => (12.0, NSFontWeightMedium),
                Schrift::Unterzeile => (11.0, NSFontWeightRegular),
                Schrift::Klein => (10.0, NSFontWeightRegular),
                Schrift::KleinBetont => (10.0, NSFontWeightSemibold),
                Schrift::Winzig => (9.0, NSFontWeightRegular),
            }
        };
        NSFont::systemFontOfSize_weight(g, w)
    }
}

fn farbig(leise: bool) -> Retained<NSColor> {
    if leise { NSColor::secondaryLabelColor() } else { NSColor::labelColor() }
}

pub fn text(mtm: MainThreadMarker, t: &str, s: Schrift, leise: bool) -> Retained<NSTextField> {
    let f = NSTextField::labelWithString(&ns(t), mtm);
    f.setFont(Some(&s.ns()));
    f.setTextColor(Some(&farbig(leise)));
    f.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    f.setContentCompressionResistancePriority_forOrientation(250.0, NSLayoutConstraintOrientation::Horizontal);
    f
}

/// Text, der umbricht, höchstens `breit` Punkte breit.
pub fn absatz(mtm: MainThreadMarker, t: &str, s: Schrift, leise: bool, breit: f64) -> Retained<NSTextField> {
    let f = NSTextField::wrappingLabelWithString(&ns(t), mtm);
    f.setFont(Some(&s.ns()));
    f.setTextColor(Some(&farbig(leise)));
    f.setPreferredMaxLayoutWidth(breit);
    f.setSelectable(false);
    f
}

pub fn bild(name: &str, groesse: f64) -> Retained<NSImage> {
    // SAFETY: Das Gewicht ist eine Konstante von AppKit.
    let art = NSImageSymbolConfiguration::configurationWithPointSize_weight(groesse, unsafe { NSFontWeightSemibold });
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(name), None).and_then(|b| b.imageWithSymbolConfiguration(&art)).unwrap_or_default()
}

pub fn symbol(mtm: MainThreadMarker, name: &str, groesse: f64, farbe: &NSColor) -> Retained<NSImageView> {
    let v = NSImageView::imageViewWithImage(&bild(name, groesse), mtm);
    v.setContentTintColor(Some(farbe));
    v.setAccessibilityElement(false);
    v
}

/// Weißes Symbol auf farbigem Grund: rund wie im Kontrollzentrum oder als Kachel wie in den Systemeinstellungen.
pub fn zeichen(mtm: MainThreadMarker, name: &str, farbe: Farbe, kante: f64, radius: f64, symbolgroesse: f64) -> Retained<Flaeche> {
    let f = Flaeche::neu(mtm, Fuellung::Verlauf(farbe), radius);
    mitte(&f, &symbol(mtm, name, symbolgroesse, &NSColor::whiteColor()), kante);
    f
}

pub fn mitte(f: &Flaeche, s: &NSView, kante: f64) {
    breite(f, kante);
    hoehe(f, kante);
    f.addSubview(s);
    s.setTranslatesAutoresizingMaskIntoConstraints(false);
    an(&s.centerXAnchor().constraintEqualToAnchor(&f.centerXAnchor()));
    an(&s.centerYAnchor().constraintEqualToAnchor(&f.centerYAnchor()));
}

// ---------------------------------------------------------------- Anordnung

fn stapel(mtm: MainThreadMarker, teile: &[&NSView], abstand: f64, senkrecht: bool) -> Retained<NSStackView> {
    let s = NSStackView::stackViewWithViews(&NSArray::from_slice(teile), mtm);
    s.setTranslatesAutoresizingMaskIntoConstraints(false);
    s.setSpacing(abstand);
    s.setOrientation(if senkrecht { NSUserInterfaceLayoutOrientation::Vertical } else { NSUserInterfaceLayoutOrientation::Horizontal });
    s.setAlignment(if senkrecht { NSLayoutAttribute::Leading } else { NSLayoutAttribute::CenterY });
    s
}

pub fn reihe(mtm: MainThreadMarker, teile: &[&NSView], abstand: f64) -> Retained<NSStackView> {
    stapel(mtm, teile, abstand, false)
}

pub fn spalte(mtm: MainThreadMarker, teile: &[&NSView], abstand: f64) -> Retained<NSStackView> {
    stapel(mtm, teile, abstand, true)
}

/// Spalte, deren Teile alle die volle Breite einnehmen.
pub fn volle_spalte(mtm: MainThreadMarker, teile: &[&NSView], abstand: f64) -> Retained<NSStackView> {
    let s = spalte(mtm, teile, abstand);
    for t in teile {
        an(&t.widthAnchor().constraintEqualToAnchor(&s.widthAnchor()));
    }
    s
}

pub fn gleich_breit(mtm: MainThreadMarker, teile: &[&NSView], abstand: f64) -> Retained<NSStackView> {
    let s = reihe(mtm, teile, abstand);
    s.setDistribution(NSStackViewDistribution::FillEqually);
    s
}

pub fn luft(mtm: MainThreadMarker) -> Retained<NSView> {
    let v = NSView::new(mtm);
    v.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    v
}

pub fn rand(s: &NSStackView, oben: f64, seite: f64, unten: f64) {
    s.setEdgeInsets(NSEdgeInsets { top: oben, left: seite, bottom: unten, right: seite });
}

// ---------------------------------------------------------------- Teile nach TorBar

pub fn trennlinie(mtm: MainThreadMarker) -> Retained<Flaeche> {
    let l = NSBox::new(mtm);
    l.setBoxType(NSBoxType::Separator);
    Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&l, 0.0, 14.0, 0.0)
}

pub fn menuezeile(mtm: MainThreadMarker, titel: &str, sym: &str, tat: impl Fn() + 'static) -> Retained<Flaeche> {
    let s = symbol(mtm, sym, 13.0, &NSColor::secondaryLabelColor());
    breite(&s, 18.0);
    let r = reihe(mtm, &[&s, &text(mtm, titel, Schrift::Koerper, false), &luft(mtm)], 8.0);
    let f = Flaeche::neu(mtm, Fuellung::Leer, 8.0).mit(&r, 5.0, 9.0, 5.0);
    f.knopf(titel, None, tat);
    f
}

/// Runder Grund mit Symbol; ohne Farbe grau.
pub fn kreis(mtm: MainThreadMarker, sym: &str, farbe: Option<Farbe>, kante: f64, groesse: f64) -> Retained<Flaeche> {
    let f = Flaeche::neu(mtm, farbe.map_or(Fuellung::Zeigen, Fuellung::Verlauf), kante / 2.0);
    let tinte = if farbe.is_some() { NSColor::whiteColor() } else { NSColor::secondaryLabelColor() };
    mitte(&f, &symbol(mtm, sym, groesse, &tinte), kante);
    f
}

/// Kachel im Stil des Kontrollzentrums: Symbolkreis, kleine Überschrift, Wert. Ausgeschaltet ist der Kreis grau.
#[allow(clippy::too_many_arguments)]
pub fn kachel(mtm: MainThreadMarker, sym: &str, farbe: Farbe, titel: &str, wert: &str, an: bool, tat: impl Fn() + 'static) -> Retained<Flaeche> {
    let z = kreis(mtm, sym, an.then_some(farbe), 28.0, 13.0);
    let r = reihe(mtm, &[&z, &spalte(mtm, &[&text(mtm, titel, Schrift::Klein, true), &text(mtm, wert, Schrift::ZeileMittel, false)], 0.0), &luft(mtm)], 10.0);
    let f = Flaeche::neu(mtm, Fuellung::Kachel, 14.0).mit(&r, 10.0, 10.0, 10.0);
    hoehe(&f, 48.0);
    f.knopf(&format!("{titel}: {wert}"), None, tat);
    f
}

pub fn modusknopf(mtm: MainThreadMarker, titel: &str, sym: &str, farbe: Farbe, gewaehlt: bool, tat: impl Fn() + 'static) -> Retained<Flaeche> {
    let kreis = Flaeche::neu(mtm, if gewaehlt { Fuellung::Verlauf(farbe) } else { Fuellung::Zeigen }, 20.0);
    mitte(&kreis, &symbol(mtm, sym, 16.0, &*if gewaehlt { NSColor::whiteColor() } else { NSColor::labelColor() }), 40.0);
    let s = spalte(mtm, &[&kreis, &text(mtm, titel, if gewaehlt { Schrift::KleinBetont } else { Schrift::Klein }, !gewaehlt)], 5.0);
    s.setAlignment(NSLayoutAttribute::CenterX);
    let f = Flaeche::neu(mtm, Fuellung::Leer, 10.0).mit(&s, 4.0, 4.0, 4.0);
    f.knopf(titel, Some(gewaehlt), tat);
    f
}

/// Eine Station auf dem Weg des Textes: Kreis mit Symbol, darunter Rolle und Name.
pub fn station(mtm: MainThreadMarker, sym: &str, rolle: &str, name: &str, hell: bool) -> Retained<NSStackView> {
    let f = Flaeche::neu(mtm, if hell { Fuellung::Verlauf(Farbe::Akzent) } else { Fuellung::Station }, 17.0);
    mitte(&f, &symbol(mtm, sym, 13.0, &*if hell { NSColor::whiteColor() } else { NSColor::labelColor() }), 34.0);
    let s = spalte(mtm, &[&f, &text(mtm, rolle, Schrift::KleinBetont, false), &text(mtm, name, Schrift::Winzig, true)], 2.0);
    s.setCustomSpacing_afterView(4.0, &f);
    s.setAlignment(NSLayoutAttribute::CenterX);
    s
}

/// Zeile in der Seitenleiste des Hauptfensters.
pub fn leistenzeile(mtm: MainThreadMarker, titel: &str, bild: (&str, Farbe), gewaehlt: bool, tat: impl Fn() + 'static) -> Retained<Flaeche> {
    let t = text(mtm, titel, Schrift::Koerper, false);
    if gewaehlt {
        t.setTextColor(Some(&NSColor::whiteColor()));
    }
    let r = reihe(mtm, &[&zeichen(mtm, bild.0, bild.1, 20.0, 5.5, 10.0), &t, &luft(mtm)], 8.0);
    let f = Flaeche::neu(mtm, if gewaehlt { Fuellung::Farbe(Farbe::Akzent) } else { Fuellung::Leer }, 8.0).mit(&r, 5.0, 7.0, 5.0);
    f.knopf(titel, Some(gewaehlt), tat);
    f
}

pub fn mittig(t: Retained<NSTextField>) -> Retained<NSTextField> {
    t.setAlignment(NSTextAlignment::Center);
    t
}

/// Hinweis auf orangem Grund, bei Bedarf mit Erklärung und dem Knopf, der hilft.
pub fn hinweis(mtm: MainThreadMarker, titel: &str, satz: Option<&str>, knopf: Option<&NSView>, breit: f64) -> Retained<Flaeche> {
    let s = symbol(mtm, "exclamationmark.triangle.fill", 11.0, &NSColor::systemOrangeColor());
    breite(&s, 15.0);
    let innen = breit - 24.0 - 23.0;
    let (t, satz) = (absatz(mtm, titel, Schrift::ZeileMittel, false, innen), satz.map(|t| absatz(mtm, t, Schrift::Klein, true, innen)));
    let mut teile: Vec<&NSView> = vec![&t];
    if let Some(t) = &satz {
        teile.push(t);
    }
    teile.extend(knopf);
    let worte = spalte(mtm, &teile, 3.0);
    if knopf.is_some() && let Some(t) = &satz {
        worte.setCustomSpacing_afterView(7.0, t);
    }
    let r = reihe(mtm, &[&s, &worte], 8.0);
    r.setAlignment(NSLayoutAttribute::Top);
    Flaeche::neu(mtm, Fuellung::Hauch(Farbe::Orange), 12.0).mit(&r, 10.0, 12.0, 10.0)
}

/// Kleiner violetter Knopf für das, was als Nächstes zu tun ist.
pub fn betont(k: Retained<NSButton>) -> Retained<NSButton> {
    k.setControlSize(NSControlSize::Small);
    k.setBezelColor(Some(&Farbe::Akzent.ns()));
    k
}

pub fn knopf(mtm: MainThreadMarker, h: &Halter, titel: &str, tat: impl Fn() + 'static) -> Retained<NSButton> {
    // SAFETY: Ziel und Auslöser setzt `verbinden`.
    let k = unsafe { NSButton::buttonWithTitle_target_action(&ns(titel), None, None, mtm) };
    h.verbinden(&k, move |_| tat());
    k
}

pub fn schalter(mtm: MainThreadMarker, h: &Halter, name: &str, an: bool, tat: impl Fn(bool) + 'static) -> Retained<NSSwitch> {
    let s = NSSwitch::new(mtm);
    s.setState(if an { NSControlStateValueOn } else { NSControlStateValueOff });
    s.setAccessibilityLabel(Some(&ns(name)));
    let da = s.clone();
    h.verbinden(&s, move |_| tat(da.state() == NSControlStateValueOn));
    s
}

/// Zeichnet eine Ansicht in eine PNG-Datei, für die Sichtprüfung ohne Bildschirmaufnahme.
pub fn als_png(v: &NSView, dunkel: bool, groesse: NSSize, datei: &std::path::Path) -> Result<(), String> {
    // SAFETY: Name ist eine Konstante von AppKit.
    let name = unsafe { if dunkel { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    v.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    v.setFrameSize(groesse);
    v.layoutSubtreeIfNeeded();
    let b = v.bitmapImageRepForCachingDisplayInRect(v.bounds()).ok_or("kein Bildspeicher")?;
    v.cacheDisplayInRect_toBitmapImageRep(v.bounds(), &b);
    // SAFETY: leere Eigenschaften sind erlaubt.
    let png = unsafe { b.representationUsingType_properties(NSBitmapImageFileType::PNG, &objc2_foundation::NSDictionary::new()) }.ok_or("kein PNG")?;
    std::fs::write(datei, png.to_vec()).map_err(|e| e.to_string())
}
