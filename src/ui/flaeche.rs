//! Gefüllte Fläche mit runden Ecken: Kachel, Symbolkreis, Menüzeile und Modusknopf bauen darauf auf.
use super::bausteine::{an, ns};
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
pub enum Fuellung {
    /// Durchsichtig; ein Knopf leuchtet unter dem Zeiger auf.
    Leer,
    /// Durchsichtig, auch unter dem Zeiger.
    Keine,
    Kachel,
    Zeigen,
    Farbe(Farbe),
    /// Kräftige Farbe mit dem leichten Verlauf der Systemsymbole.
    Verlauf(Farbe),
    /// Farbe mit 12 % Deckkraft, für Hinweise.
    Hauch(Farbe),
    /// Fast deckender Hintergrund des Fensters.
    Grund,
    Linie,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Farbe {
    Akzent,
    Blau,
    Gruen,
    Orange,
    Rot,
    Violett,
    Tuerkis,
    Indigo,
    Grau,
}

impl Farbe {
    pub fn ns(self) -> Retained<NSColor> {
        match self {
            Farbe::Akzent => NSColor::controlAccentColor(),
            Farbe::Blau => NSColor::systemBlueColor(),
            Farbe::Gruen => NSColor::systemGreenColor(),
            Farbe::Orange => NSColor::systemOrangeColor(),
            Farbe::Rot => NSColor::systemRedColor(),
            Farbe::Violett => NSColor::systemPurpleColor(),
            Farbe::Tuerkis => NSColor::systemTealColor(),
            Farbe::Indigo => NSColor::systemIndigoColor(),
            Farbe::Grau => NSColor::systemGrayColor(),
        }
    }
}

pub struct FlaecheDaten {
    fuellung: Cell<Fuellung>,
    radius: Cell<f64>,
    /// Farbiger Rand für das Gewählte.
    rahmen: Cell<Option<Farbe>>,
    ueber: Cell<bool>,
    tat: RefCell<Option<Rc<dyn Fn()>>>,
}

define_class!(
    // SAFETY: Überschrieben werden nur Methoden, die NSView dafür vorsieht.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = FlaecheDaten]
    #[name = "VellumFlaeche"]
    pub struct Flaeche;

    impl Flaeche {
        #[unsafe(method(drawRect:))]
        fn zeichnen(&self, _: NSRect) {
            let d = self.ivars();
            let r = self.bounds();
            let radius = d.radius.get().min(r.size.height / 2.0);
            let pfad = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius);
            if let Some(f) = d.rahmen.get() {
                let innen = NSRect::new(NSPoint::new(0.75, 0.75), NSSize::new(r.size.width - 1.5, r.size.height - 1.5));
                let linie = NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(innen, radius - 0.75, radius - 0.75);
                linie.setLineWidth(1.5);
                f.ns().colorWithAlphaComponent(0.8).setStroke();
                linie.stroke();
            }
            let fuellung = match d.fuellung.get() {
                Fuellung::Leer if d.ueber.get() => Fuellung::Zeigen,
                f => f,
            };
            let farbe = match fuellung {
                Fuellung::Leer | Fuellung::Keine => return,
                Fuellung::Kachel => NSColor::quaternarySystemFillColor(),
                Fuellung::Zeigen => NSColor::secondarySystemFillColor(),
                Fuellung::Farbe(f) => f.ns(),
                Fuellung::Grund => NSColor::windowBackgroundColor().colorWithAlphaComponent(0.9),
                Fuellung::Linie => NSColor::separatorColor(),
                Fuellung::Hauch(f) => f.ns().colorWithAlphaComponent(0.12),
                Fuellung::Verlauf(f) => {
                    let unten = f.ns();
                    let oben = unten.blendedColorWithFraction_ofColor(0.18, &NSColor::whiteColor()).unwrap_or_else(|| unten.clone());
                    if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &unten, &oben) {
                        g.drawInBezierPath_angle(&pfad, 90.0);
                    }
                    return;
                }
            };
            farbe.setFill();
            pfad.fill();
        }

        #[unsafe(method(updateTrackingAreas))]
        fn bereiche(&self) {
            // SAFETY: Aufruf der Oberklasse wie vorgeschrieben; `self` ist Besitzer des Bereichs.
            unsafe {
                let _: () = msg_send![super(self), updateTrackingAreas];
                if self.ivars().tat.borrow().is_none() {
                    return;
                }
                for a in self.trackingAreas().iter() {
                    self.removeTrackingArea(&a);
                }
                let art = NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
                let a = NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), self.bounds(), art, Some(self), None);
                self.addTrackingArea(&a);
            }
        }

        #[unsafe(method(mouseEntered:))]
        fn hinein(&self, _: &NSEvent) {
            self.ivars().ueber.set(true);
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(mouseExited:))]
        fn hinaus(&self, _: &NSEvent) {
            self.ivars().ueber.set(false);
            self.setNeedsDisplay(true);
        }

        #[unsafe(method(mouseDown:))]
        fn gedrueckt(&self, e: &NSEvent) {
            if self.ivars().tat.borrow().is_none() {
                // SAFETY: Weitergabe an die Oberklasse.
                let _: () = unsafe { msg_send![super(self), mouseDown: e] };
            }
        }

        #[unsafe(method(mouseUp:))]
        fn losgelassen(&self, e: &NSEvent) {
            let ort = self.convertPoint_fromView(e.locationInWindow(), None);
            if self.mouse_inRect(ort, self.bounds()) {
                self.druecken();
            }
        }

        /// Klicks auf Beschriftung und Symbol gehören der ganzen Fläche.
        #[unsafe(method(hitTest:))]
        fn treffer(&self, ort: NSPoint) -> *mut NSView {
            // SAFETY: Aufruf der Oberklasse.
            let t: *mut NSView = unsafe { msg_send![super(self), hitTest: ort] };
            if !t.is_null() && self.ivars().tat.borrow().is_some() { (self as *const Self).cast_mut().cast() } else { t }
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn ansagen_druecken(&self) -> bool {
            self.druecken()
        }

        /// Wie bei Knöpfen von macOS nur, wenn die Tastatursteuerung an ist. Sonst trüge der erste Knopf gleich beim Öffnen einen Rahmen.
        #[unsafe(method(acceptsFirstResponder))]
        fn tastatur(&self) -> bool {
            self.ivars().tat.borrow().is_some() && NSApplication::sharedApplication(self.mtm()).isFullKeyboardAccessEnabled()
        }

        #[unsafe(method(keyDown:))]
        fn taste(&self, e: &NSEvent) {
            // Leertaste löst aus wie bei jedem Knopf.
            if e.keyCode() != 49 || !self.druecken() {
                // SAFETY: Weitergabe an die Oberklasse.
                let _: () = unsafe { msg_send![super(self), keyDown: e] };
            }
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn fokus_rahmen(&self) -> NSRect {
            self.bounds()
        }

        #[unsafe(method(drawFocusRingMask))]
        fn fokus_zeichnen(&self) {
            let r = self.ivars().radius.get();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(self.bounds(), r, r).fill();
        }
    }

    unsafe impl NSObjectProtocol for Flaeche {}
);

impl Flaeche {
    pub fn neu(mtm: MainThreadMarker, fuellung: Fuellung, radius: f64) -> Retained<Self> {
        let d = FlaecheDaten { fuellung: Cell::new(fuellung), radius: Cell::new(radius), rahmen: Cell::new(None), ueber: Cell::new(false), tat: RefCell::new(None) };
        let v = Self::alloc(mtm).set_ivars(d);
        // SAFETY: vorgesehener Initialisierer von NSView.
        let v: Retained<Self> = unsafe { msg_send![super(v), initWithFrame: NSRect::ZERO] };
        v.setTranslatesAutoresizingMaskIntoConstraints(false);
        v
    }

    fn druecken(&self) -> bool {
        // Die Tat baut die Oberfläche oft neu auf; Fläche und Tat müssen bis zu ihrem Ende leben.
        let _bleibt = self.retain();
        let tat = self.ivars().tat.borrow().clone();
        if let Some(t) = &tat {
            t();
        }
        tat.is_some()
    }

    /// Macht die Fläche zum Knopf, auch für VoiceOver.
    pub fn knopf(&self, name: &str, gewaehlt: Option<bool>, tat: impl Fn() + 'static) {
        *self.ivars().tat.borrow_mut() = Some(Rc::new(tat));
        self.setAccessibilityElement(true);
        // SAFETY: Die Rollennamen sind Konstanten von AppKit.
        self.setAccessibilityRole(Some(unsafe { if gewaehlt.is_some() { NSAccessibilityRadioButtonRole } else { NSAccessibilityButtonRole } }));
        self.setAccessibilityLabel(Some(&ns(name)));
        if let Some(g) = gewaehlt {
            self.setAccessibilitySelected(g);
        }
    }

    pub fn fuellen(&self, f: Fuellung) {
        if self.ivars().fuellung.replace(f) != f {
            self.setNeedsDisplay(true);
        }
    }

    pub fn rahmen(&self, f: Farbe) {
        self.ivars().rahmen.set(Some(f));
    }

    /// Setzt `inhalt` mit Rand hinein.
    pub fn mit(&self, inhalt: &NSView, oben: f64, seite: f64, unten: f64) -> Retained<Self> {
        self.addSubview(inhalt);
        inhalt.setTranslatesAutoresizingMaskIntoConstraints(false);
        an(&inhalt.topAnchor().constraintEqualToAnchor_constant(&self.topAnchor(), oben));
        an(&inhalt.leadingAnchor().constraintEqualToAnchor_constant(&self.leadingAnchor(), seite));
        an(&inhalt.trailingAnchor().constraintEqualToAnchor_constant(&self.trailingAnchor(), -seite));
        an(&inhalt.bottomAnchor().constraintEqualToAnchor_constant(&self.bottomAnchor(), -unten));
        self.retain()
    }
}
