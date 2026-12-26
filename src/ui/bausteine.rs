//! Wiederkehrende Teile nach dem Studio Monitor: Kachel, Symbolkreis, Seitenkopf, große Zahl, Menüzeile, Hinweis.
pub use super::flaeche::{Farbe, Flaeche, Fuellung};
pub use super::kurve::Kurve;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSEdgeInsets, NSObjectProtocol, NSSize, NSString, NSTimer};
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
    /// Große Zahl einer Kachel, gerundet.
    Zahl,
    Einheit,
    /// Überschrift einer leeren Seite.
    Leer,
    Titel,
    Koerper,
    Betont,
    Zeile,
    ZeileMittel,
    Unterzeile,
    UnterzeileMittel,
    Klein,
    Winzig,
}

impl Schrift {
    pub fn ns(self) -> Retained<NSFont> {
        // SAFETY: Die Gewichte sind Konstanten von AppKit.
        let (g, w) = unsafe {
            match self {
                Schrift::Zahl => (22.0, NSFontWeightSemibold),
                Schrift::Einheit => (12.0, NSFontWeightMedium),
                Schrift::Leer => (17.0, NSFontWeightBold),
                Schrift::Titel => (15.0, NSFontWeightSemibold),
                Schrift::Koerper => (13.0, NSFontWeightRegular),
                Schrift::Betont => (13.0, NSFontWeightSemibold),
                Schrift::Zeile => (12.0, NSFontWeightRegular),
                Schrift::ZeileMittel => (12.0, NSFontWeightMedium),
                Schrift::Unterzeile => (11.0, NSFontWeightRegular),
                Schrift::UnterzeileMittel => (11.0, NSFontWeightMedium),
                Schrift::Klein => (10.0, NSFontWeightRegular),
                Schrift::Winzig => (9.0, NSFontWeightRegular),
            }
        };
        let f = NSFont::monospacedDigitSystemFontOfSize_weight(g, w);
        if !matches!(self, Schrift::Zahl | Schrift::Einheit) {
            return f;
        }
        // SAFETY: Konstante von AppKit.
        let rund = f.fontDescriptor().fontDescriptorWithDesign(unsafe { NSFontDescriptorSystemDesignRounded });
        rund.and_then(|d| NSFont::fontWithDescriptor_size(&d, g)).unwrap_or(f)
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

define_class!(
    // SAFETY: Überschrieben wird nur die Größe, der Aufruf geht an die Oberklasse weiter.
    #[unsafe(super(NSTextField, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VellumAbsatz"]
    struct Absatz;

    impl Absatz {
        /// Der Umbruch folgt der Breite, die das Fenster gerade lässt.
        #[unsafe(method(setFrameSize:))]
        fn neue_groesse(&self, g: NSSize) {
            // SAFETY: Aufruf der Oberklasse.
            let _: () = unsafe { msg_send![super(self), setFrameSize: g] };
            if g.width > 0.0 && (self.preferredMaxLayoutWidth() - g.width).abs() > 0.5 {
                self.setPreferredMaxLayoutWidth(g.width);
            }
        }
    }

    unsafe impl NSObjectProtocol for Absatz {}
);

/// Text, der umbricht. `breit` gilt, bis die Anordnung die wirkliche Breite kennt.
pub fn absatz(mtm: MainThreadMarker, t: &str, s: Schrift, leise: bool, breit: f64) -> Retained<NSTextField> {
    let _ = mtm;
    // SAFETY: Die Klassenmethode erzeugt ein Objekt der Klasse, an der sie gerufen wird.
    let f: Retained<Absatz> = unsafe { msg_send![Absatz::class(), wrappingLabelWithString: &*ns(t)] };
    let f: Retained<NSTextField> = Retained::into_super(f);
    f.setFont(Some(&s.ns()));
    f.setTextColor(Some(&farbig(leise)));
    f.setPreferredMaxLayoutWidth(breit);
    f.setSelectable(false);
    f.setContentCompressionResistancePriority_forOrientation(250.0, NSLayoutConstraintOrientation::Horizontal);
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

/// Zeile, in der `worte` den Platz bekommt, den die anderen Teile lassen.
pub fn fuellzeile(mtm: MainThreadMarker, links: &NSView, worte: &NSStackView, rechts: Option<&NSView>, abstand: f64) -> Retained<NSStackView> {
    let mut teile: Vec<&NSView> = vec![links, worte];
    if let Some(r) = rechts {
        r.setContentCompressionResistancePriority_forOrientation(1000.0, NSLayoutConstraintOrientation::Horizontal);
        r.setContentHuggingPriority_forOrientation(999.0, NSLayoutConstraintOrientation::Horizontal);
        teile.push(r);
    }
    worte.setHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    let z = reihe(mtm, &teile, abstand);
    z.setDistribution(NSStackViewDistribution::Fill);
    z
}

pub fn luft(mtm: MainThreadMarker) -> Retained<NSView> {
    let v = NSView::new(mtm);
    v.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    v
}

pub fn rand(s: &NSStackView, oben: f64, seite: f64, unten: f64) {
    s.setEdgeInsets(NSEdgeInsets { top: oben, left: seite, bottom: unten, right: seite });
}

// ---------------------------------------------------------------- Teile nach dem Studio Monitor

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

/// Knopf mit Symbol über der Beschriftung, das Gewählte in Farbe mit Rahmen.
pub fn wahlkachel(mtm: MainThreadMarker, titel: &str, sym: &str, farbe: Farbe, gewaehlt: bool, hoch: f64, tat: impl Fn() + 'static) -> Retained<Flaeche> {
    let tinte = if gewaehlt { farbe.ns() } else { NSColor::labelColor() };
    let zeichen = symbol(mtm, sym, 15.0, &tinte);
    // Symbole sind verschieden hoch, die Beschriftungen stehen trotzdem auf einer Linie.
    hoehe(&zeichen, 18.0);
    let s = spalte(mtm, &[&zeichen, &text(mtm, titel, Schrift::Klein, false)], 4.0);
    s.setAlignment(NSLayoutAttribute::CenterX);
    let f = Flaeche::neu(mtm, Fuellung::Kachel, 14.0);
    f.addSubview(&s);
    an(&s.centerXAnchor().constraintEqualToAnchor(&f.centerXAnchor()));
    an(&s.centerYAnchor().constraintEqualToAnchor(&f.centerYAnchor()));
    hoehe(&f, hoch);
    if gewaehlt {
        f.rahmen(farbe);
    }
    f.knopf(titel, Some(gewaehlt), tat);
    f
}

/// Große Zahl mit kleiner Einheit, zum Beispiel „48 ms“.
pub fn grosswert(mtm: MainThreadMarker, zahl: &str, einheit: &str) -> Retained<NSStackView> {
    let r = reihe(mtm, &[&text(mtm, zahl, Schrift::Zahl, false), &text(mtm, einheit, Schrift::Einheit, true)], 3.0);
    r.setAlignment(NSLayoutAttribute::FirstBaseline);
    r
}

/// Symbolkreis mit kleiner Überschrift und Wert, der Anfang jeder größeren Kachel.
pub fn kachelkopf(mtm: MainThreadMarker, bild: (&str, Farbe), titel: &str, wert: &str) -> Retained<NSStackView> {
    reihe(mtm, &[&kreis(mtm, bild.0, Some(bild.1), 28.0, 13.0), &spalte(mtm, &[&text(mtm, titel, Schrift::Klein, true), &text(mtm, wert, Schrift::ZeileMittel, false)], 0.0)], 10.0)
}

/// Kopf einer Seite: großes Symbol, der Zustand in Worten und rechts, was man damit tun kann.
pub fn seitenkopf(mtm: MainThreadMarker, bild: &NSView, titel: &str, satz: &str, rechts: Option<&NSView>, breit: f64) -> Retained<NSView> {
    let breit = breit - 20.0 - 14.0 - bild.fittingSize().width - rechts.map_or(0.0, |r| r.fittingSize().width + 14.0);
    let worte = volle_spalte(mtm, &[&text(mtm, titel, Schrift::Titel, false), &absatz(mtm, satz, Schrift::Zeile, true, breit)], 2.0);
    Retained::into_super(Flaeche::neu(mtm, Fuellung::Kachel, 12.0).mit(&fuellzeile(mtm, bild, &worte, rechts, 14.0), 12.0, 10.0, 12.0))
}

/// Hinweis auf orangem Grund, bei Bedarf mit Erklärung und dem Knopf, der hilft.
pub fn hinweis(mtm: MainThreadMarker, titel: &str, satz: Option<&str>, knopf: Option<&NSView>, breit: f64) -> Retained<Flaeche> {
    let s = symbol(mtm, "exclamationmark.triangle.fill", 11.0, &NSColor::systemOrangeColor());
    breite(&s, 15.0);
    let innen = breit - 24.0 - 23.0;
    let (t, satz) = (absatz(mtm, titel, Schrift::ZeileMittel, false, innen), satz.map(|t| absatz(mtm, t, Schrift::Unterzeile, true, innen)));
    let mut teile: Vec<&NSView> = vec![&t];
    if let Some(t) = &satz {
        teile.push(t);
    }
    teile.extend(knopf);
    let worte = spalte(mtm, &teile, 3.0);
    for v in std::iter::once(&t).chain(&satz) {
        an(&v.widthAnchor().constraintEqualToAnchor(&worte.widthAnchor()));
    }
    if knopf.is_some() && let Some(t) = &satz {
        worte.setCustomSpacing_afterView(7.0, t);
    }
    let r = fuellzeile(mtm, &s, &worte, None, 8.0);
    r.setAlignment(NSLayoutAttribute::Top);
    Flaeche::neu(mtm, Fuellung::Hauch(Farbe::Orange), 12.0).mit(&r, 12.0, 12.0, 12.0)
}

/// Etwas lädt: was, wie weit in Worten und als Balken.
pub fn fortschritt(mtm: MainThreadMarker, titel: &str, satz: &str, anteil: f64) -> Retained<Flaeche> {
    let s = symbol(mtm, "arrow.down.circle.fill", 13.0, &NSColor::systemBlueColor());
    breite(&s, 15.0);
    let satz = text(mtm, satz, Schrift::Unterzeile, true);
    satz.setContentCompressionResistancePriority_forOrientation(999.0, NSLayoutConstraintOrientation::Horizontal);
    let oben = reihe(mtm, &[&text(mtm, titel, Schrift::ZeileMittel, false), &luft(mtm), &satz], 8.0);
    let worte = volle_spalte(mtm, &[&oben, &balken(mtm, titel, anteil)], 5.0);
    Flaeche::neu(mtm, Fuellung::Hauch(Farbe::Blau), 12.0).mit(&fuellzeile(mtm, &s, &worte, None, 8.0), 10.0, 12.0, 10.0)
}

/// Wenn es nichts zu zeigen gibt: großes Symbol, was fehlt und ein Satz dazu, in der Mitte.
pub fn leere(mtm: MainThreadMarker, sym: &str, titel: &str, satz: &str, breit: f64) -> Retained<NSView> {
    let satz = absatz(mtm, satz, Schrift::Koerper, true, breit - 40.0);
    let s = spalte(mtm, &[&symbol(mtm, sym, 36.0, &NSColor::secondaryLabelColor()), &text(mtm, titel, Schrift::Leer, false), &satz], 6.0);
    s.setAlignment(NSLayoutAttribute::CenterX);
    satz.setAlignment(NSTextAlignment::Center);
    s.setCustomSpacing_afterView(12.0, &s.arrangedSubviews().objectAtIndex(0));
    Retained::into_super(Flaeche::neu(mtm, Fuellung::Leer, 0.0).mit(&s, 48.0, 20.0, 24.0))
}

/// Symbol als Knopf am Ende einer Zeile; `name` steht beim Zeigen da und wird vorgelesen.
pub fn symbolknopf(mtm: MainThreadMarker, h: &Halter, sym: &str, name: &str, tat: impl Fn() + 'static) -> Retained<NSButton> {
    let k = knopf(mtm, h, "", tat);
    k.setImage(Some(&bild(sym, 12.0)));
    k.setImagePosition(NSCellImagePosition::ImageOnly);
    k.setBordered(false);
    k.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    k.setToolTip(Some(&ns(name)));
    k.setAccessibilityLabel(Some(&ns(name)));
    breite(&k, 20.0);
    hoehe(&k, 20.0);
    k
}

pub fn knopf(mtm: MainThreadMarker, h: &Halter, titel: &str, tat: impl Fn() + 'static) -> Retained<NSButton> {
    // SAFETY: Ziel und Auslöser setzt `verbinden`.
    let k = unsafe { NSButton::buttonWithTitle_target_action(&ns(titel), None, None, mtm) };
    h.verbinden(&k, move |_| tat());
    k
}

/// Zeigt am Knopf selbst für einen Moment, dass es geklappt hat: ein Haken oder ein anderes Wort.
pub fn bestaetigen(k: &Retained<NSButton>, wort: &str) {
    let (da, titel, bild_, farbe) = (k.clone(), k.title(), k.image(), k.contentTintColor());
    // Ein zweiter Klick, solange der Haken steht: Er würde sonst als das Bild von vorher gemerkt.
    if k.tag() == 1 {
        return;
    }
    k.setTag(1);
    if bild_.is_some() {
        k.setImage(Some(&bild("checkmark", 12.0)));
        k.setContentTintColor(Some(&NSColor::systemGreenColor()));
    } else {
        k.setTitle(&ns(wort));
    }
    let block = block2::RcBlock::new(move |_: std::ptr::NonNull<NSTimer>| {
        da.setTitle(&titel);
        da.setImage(bild_.as_deref());
        da.setContentTintColor(farbe.as_deref());
        da.setTag(0);
    });
    // SAFETY: Der Zeitgeber läuft auf dem Hauptfaden, von dem aus er gestellt wird.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(1.5, false, &block) };
}

/// Balken für etwas, dessen Ende bekannt ist, von 0 bis 1.
pub fn balken(mtm: MainThreadMarker, name: &str, anteil: f64) -> Retained<NSProgressIndicator> {
    let b = NSProgressIndicator::new(mtm);
    b.setStyle(NSProgressIndicatorStyle::Bar);
    b.setControlSize(NSControlSize::Small);
    b.setIndeterminate(false);
    b.setMinValue(0.0);
    b.setMaxValue(1.0);
    b.setDoubleValue(anteil.clamp(0.0, 1.0));
    b.setAccessibilityLabel(Some(&ns(name)));
    b
}

/// Dreht sich, solange etwas läuft, dessen Ende niemand kennt.
pub fn kreisel(mtm: MainThreadMarker, name: &str) -> Retained<NSProgressIndicator> {
    let k = NSProgressIndicator::new(mtm);
    k.setStyle(NSProgressIndicatorStyle::Spinning);
    k.setControlSize(NSControlSize::Small);
    k.setIndeterminate(true);
    k.setAccessibilityLabel(Some(&ns(name)));
    breite(&k, 16.0);
    hoehe(&k, 16.0);
    // SAFETY: Der Absender ist frei.
    unsafe { k.startAnimation(None) };
    k
}

pub fn schalter(mtm: MainThreadMarker, h: &Halter, name: &str, an: bool, tat: impl Fn(bool) + 'static) -> Retained<NSSwitch> {
    let s = NSSwitch::new(mtm);
    s.setControlSize(NSControlSize::Mini);
    s.setState(if an { NSControlStateValueOn } else { NSControlStateValueOff });
    s.setAccessibilityLabel(Some(&ns(name)));
    let da = s.clone();
    h.verbinden(&s, move |_| tat(da.state() == NSControlStateValueOn));
    s
}

/// So weit rückt der Regler je Pfeiltaste.
const RUCK: f64 = 5.0;

define_class!(
    // SAFETY: Überschrieben wird nur die Taste, alle anderen gehen an die Oberklasse weiter.
    #[unsafe(super(NSSlider, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VellumSchieber"]
    struct Schieber;

    impl Schieber {
        /// Der Regler von macOS 27 lässt die Pfeiltasten fallen, deshalb rückt er hier selbst.
        #[unsafe(method(keyDown:))]
        fn taste(&self, e: &NSEvent) {
            let ruck = match e.keyCode() {
                // Links und unten, rechts und oben.
                123 | 125 => -RUCK,
                124 | 126 => RUCK,
                // SAFETY: Aufruf der Oberklasse.
                _ => return unsafe { msg_send![super(self), keyDown: e] },
            };
            let neu = (self.doubleValue() + ruck).clamp(self.minValue(), self.maxValue());
            if neu != self.doubleValue() {
                self.setDoubleValue(neu);
                // SAFETY: Ziel und Auslöser hat `Halter::verbinden` gesetzt.
                unsafe { self.sendAction_to(self.action(), self.target().as_deref()) };
            }
        }
    }

    unsafe impl NSObjectProtocol for Schieber {}
);

/// Schieberegler von 0 bis 100. `tat` bekommt schon beim Schieben jeden Wert, und ob losgelassen wurde.
pub fn regler(mtm: MainThreadMarker, h: &Halter, name: &str, wert: u8, tat: impl Fn(u8, bool) + 'static) -> Retained<NSSlider> {
    let leer = Schieber::alloc(mtm).set_ivars(());
    // SAFETY: `init` der Oberklasse.
    let s: Retained<Schieber> = unsafe { msg_send![super(leer), init] };
    let s: Retained<NSSlider> = Retained::into_super(s);
    s.setMinValue(0.0);
    s.setMaxValue(100.0);
    s.setDoubleValue(f64::from(wert));
    s.setContinuous(true);
    s.setAccessibilityLabel(Some(&ns(name)));
    let da = s.clone();
    h.verbinden(&s, move |_| {
        // Alles außer dem Ziehen gilt sofort: Loslassen, Pfeiltasten, VoiceOver.
        let zieht = NSApplication::sharedApplication(da.mtm()).currentEvent().is_some_and(|e| matches!(e.r#type(), NSEventType::LeftMouseDown | NSEventType::LeftMouseDragged));
        tat(da.doubleValue().round() as u8, !zieht);
    });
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
