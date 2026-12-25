//! Kleine Anzeige am Rand des Textfelds: hört zu, erkennt, fertig. Gezeichnet wird, was `bewegung` für den Zeitpunkt ausrechnet.
use super::bausteine::*;
use crate::bewegung::{self, BREIT, HOCH, Linie, Pegel, Szene};
use crate::einstellungen::{Glas, Groesse};
use crate::mac::aufnahme::Ton;
use crate::mac::ort::{Beobachter, Fund};
use crate::platz::{self, Kasten, Platz, Umgebung};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, NSObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::*;
use objc2_core_graphics::{CGContext, CGLineCap, CGLineJoin};
use objc2_foundation::{NSAffineTransform, NSArray, NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// So viel Ton zählt für die Lautstärke: 60 ms.
const FENSTER: usize = 960;
/// So lange wartet das Erscheinen auf die Lage des Textfelds. Die meisten Apps antworten in wenigen Millisekunden.
const GEDULD: Duration = Duration::from_millis(150);
/// So träge gleitet die Anzeige an einen neuen Platz.
const TRAEGE: f64 = 0.07;

/// Lautstärke auf 0 bis 1: von −55 dB (Raumruhe) bis −15 dB (nahe, laute Stimme).
fn laut(stueck: &[f32]) -> f64 {
    if stueck.is_empty() {
        return 0.0;
    }
    let q = stueck.iter().map(|x| (x * x) as f64).sum::<f64>() / stueck.len() as f64;
    ((10.0 * (q + 1e-12).log10() + 55.0) / 40.0).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bild {
    Hoert,
    Erkennt,
    Fertig,
    Hinweis,
}

impl Bild {
    fn szene(self) -> Szene {
        match self {
            Bild::Hoert => Szene::Hoeren,
            Bild::Erkennt => Szene::Warten,
            Bild::Hinweis => Szene::Ausruf,
            Bild::Fertig => Szene::Haken,
        }
    }

    /// Farbe des Zeichens. Es ist nur ein dünner Strich, darum dunkler als die Systemfarben.
    fn farbe(self) -> Retained<NSColor> {
        rgb(if self == Bild::Hinweis { 0xd9770a } else { 0x1fa84a })
    }

    fn ansage(self) -> &'static str {
        match self {
            Bild::Hoert => "Aufnahme läuft",
            Bild::Erkennt => "Text wird erkannt",
            Bild::Fertig => "Text eingefügt",
            Bild::Hinweis => "Hinweis in Vellum",
        }
    }
}

fn rgb(w: u32) -> Retained<NSColor> {
    let k = |s: u32| f64::from(w >> s & 255) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(k(16), k(8), k(0), 1.0)
}

/// Was gerade zu sehen ist und seit wann.
#[derive(Default)]
pub struct Ablauf {
    /// Das Bild im Augenblick des letzten Wechsels.
    von: Option<bewegung::Bild>,
    zu: Option<Bild>,
    /// Zuletzt gezeigtes Zeichen; beim Übergang zur Linie ist es noch zu sehen.
    zeichen: Option<Bild>,
    seit: f64,
    uhr: f64,
    pegel: Pegel,
    ruhig: bool,
    glas: Glas,
}

impl Ablauf {
    fn wechseln(&mut self, b: Bild) {
        self.von = self.bild();
        (self.zu, self.seit) = (Some(b), 0.0);
        if b.szene().zeichen() {
            self.zeichen = Some(b);
        }
        if b == Bild::Hoert {
            self.pegel = Pegel::default();
        }
    }

    fn weiter(&mut self, dt: f64) {
        self.seit += dt;
        self.uhr += dt;
    }

    fn bild(&self) -> Option<bewegung::Bild> {
        Some(bewegung::bild(self.von.as_ref(), self.zu?.szene(), self.seit, self.uhr, self.pegel.0, self.ruhig))
    }
}

define_class!(
    // SAFETY: Überschrieben wird nur das Zeichnen.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Ablauf>]
    #[name = "VellumBuehne"]
    pub struct Buehne;

    impl Buehne {
        #[unsafe(method(drawRect:))]
        fn zeichnen(&self, _: NSRect) {
            let a = self.ivars().borrow();
            let Some(b) = a.bild() else { return };
            let Some(c) = NSGraphicsContext::currentContext().map(|c| c.CGContext()) else { return };
            // Gerechnet wird in Punkten um die Mitte. Der Film zeichnet dieselbe Ansicht größer.
            let r = self.bounds().size;
            let t = NSAffineTransform::transform();
            t.translateXBy_yBy(r.width / 2.0, r.height / 2.0);
            t.scaleBy(r.height / HOCH);
            t.concat();
            // Mitte und Seiten der Linie: das Violett der App.
            let [mitte, seite] = [0x9a6bea, 0x6a3bb4].map(rgb);
            let farbe = a.zeichen.unwrap_or(Bild::Fertig).farbe();
            if a.glas == Glas::Klar {
                hof(&c, &b);
            }
            for l in b.linien.iter().rev().filter(|l| l.deckkraft > 0.01) {
                faden(&c, l, [&mitte, &seite, &farbe], b.zeichen);
            }
            if b.licht.1 > 0.01 {
                licht(b.licht, &mitte, &seite);
            }
            if b.tupfer > 0.01 {
                farbe.setFill();
                kreis((0.0, -6.6), 1.7 * b.tupfer).fill();
            }
        }
    }

    unsafe impl NSObjectProtocol for Buehne {}
);

/// Legt die Linie als Pfad an.
fn zug(c: &CGContext, l: &Linie) {
    let c = Some(c);
    CGContext::begin_path(c);
    for (i, p) in l.punkte.iter().enumerate() {
        if i == 0 { CGContext::move_to_point(c, p.0, p.1) } else { CGContext::add_line_to_point(c, p.0, p.1) }
    }
    CGContext::set_line_width(c, l.dicke);
    CGContext::set_line_cap(c, CGLineCap::Round);
    CGContext::set_line_join(c, CGLineJoin::Round);
}

/// Linie im Verlauf von der Mitte zu den Seiten; die Enden verlieren sich. Je mehr sie Zeichen ist, desto weiter ist dessen
/// Farbe von links her durchgelaufen, und desto fester sind die Enden.
fn faden(c: &CGContext, l: &Linie, [mitte, seite, farbe]: [&NSColor; 3], zeichen: f64) {
    const ORTE: [f64; 13] = [0.0, 0.1, 0.2, 0.275, 0.35, 0.425, 0.5, 0.575, 0.65, 0.725, 0.8, 0.9, 1.0];
    let mischen = |a: &NSColor, b: &NSColor, k: f64| a.blendedColorWithFraction_ofColor(k, b).unwrap_or_else(|| b.retain());
    let farben = ORTE.map(|v| {
        let rand = 1.0 - (2.0 * v - 1.0).abs();
        let f = mischen(&mischen(seite, mitte, ((rand - 0.4) / 0.6).max(0.0)), farbe, bewegung::faerbung(v, zeichen));
        let sichtbar = (rand / 0.4).min(1.0);
        f.colorWithAlphaComponent(f.alphaComponent() * l.deckkraft * (sichtbar + (1.0 - sichtbar) * zeichen))
    });
    // SAFETY: Zu jeder Farbe gibt es einen Ort.
    let g = unsafe { NSGradient::initWithColors_atLocations_colorSpace(NSGradient::alloc(), &NSArray::from_retained_slice(&farben), ORTE.as_ptr(), &NSColorSpace::sRGBColorSpace()) };
    let (Some(g), Some(von), Some(bis)) = (g, l.punkte.first(), l.punkte.last()) else { return };
    CGContext::save_g_state(Some(c));
    zug(c, l);
    CGContext::replace_path_with_stroked_path(Some(c));
    CGContext::clip(Some(c));
    // Die runden Enden ragen über den ersten und letzten Punkt hinaus.
    let weiter = NSGradientDrawingOptions::DrawsBeforeStartingLocation | NSGradientDrawingOptions::DrawsAfterEndingLocation;
    g.drawFromPoint_toPoint_options(NSPoint::new(von.0, von.1), NSPoint::new(bis.0, bis.1), weiter);
    CGContext::restore_g_state(Some(c));
}

/// Weißer Hof unter Linie und Zeichen. Auf klarem Glas trennt er sie von jedem Untergrund: Auf Hell trägt die Farbe, auf Dunkel der Hof.
fn hof(c: &CGContext, b: &bewegung::Bild) {
    let weiss = NSColor::whiteColor();
    for (breiter, deckt) in [(7.0, 0.16), (4.5, 0.28), (2.2, 0.75)] {
        for l in b.linien.iter().filter(|l| l.deckkraft > 0.01) {
            faden(c, &Linie { dicke: l.dicke + breiter, deckkraft: l.deckkraft * deckt, ..l.clone() }, [&weiss; 3], b.zeichen);
        }
        if b.tupfer > 0.01 {
            weiss.colorWithAlphaComponent(deckt).setFill();
            kreis((0.0, -6.6), 1.7 * b.tupfer + breiter / 2.0).fill();
        }
    }
}

/// Heller Punkt mit weichem Schein.
fn licht((ort, deckkraft): ((f64, f64), f64), schein: &NSColor, kern: &NSColor) {
    let p = NSPoint::new(ort.0, ort.1);
    if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &schein.colorWithAlphaComponent(0.65 * deckkraft), &schein.colorWithAlphaComponent(0.0)) {
        g.drawFromCenter_radius_toCenter_radius_options(p, 0.0, p, 13.0, NSGradientDrawingOptions::empty());
    }
    kern.colorWithAlphaComponent(deckkraft).setFill();
    kreis(ort, 2.3).fill();
}

fn kreis(m: (f64, f64), r: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithOvalInRect(NSRect::new(NSPoint::new(m.0 - r, m.1 - r), NSSize::new(2.0 * r, 2.0 * r)))
}

impl Buehne {
    pub fn neu(mtm: MainThreadMarker) -> Retained<Self> {
        let b = Self::alloc(mtm).set_ivars(RefCell::default());
        // SAFETY: vorgesehener Initialisierer von NSView.
        unsafe { msg_send![super(b), initWithFrame: NSRect::ZERO] }
    }

    pub fn wechseln(&self, b: Bild) {
        self.ivars().borrow_mut().wechseln(b);
    }

    /// Rückt um `dt` Sekunden vor und gibt die Breite der Anzeige zurück.
    pub fn weiter(&self, dt: f64, laut: f64) -> f64 {
        let mut a = self.ivars().borrow_mut();
        a.weiter(dt);
        a.pegel.weiter(dt, laut);
        a.bild().map_or(0.0, |b| b.breite)
    }
}

pub struct Hud {
    fenster: Retained<NSPanel>,
    /// Größe gegenüber `BREIT` und `HOCH`.
    mass: Cell<f64>,
    buehne: Retained<Buehne>,
    zeigt: Cell<Option<Bild>>,
    /// Zeitpunkt, zu dem das Fenster erschien oder zu gehen begann.
    auftritt: Cell<Instant>,
    geht: Cell<bool>,
    zuletzt: Cell<Instant>,
    /// Sieht nach dem Textfeld, solange die Anzeige steht.
    beobachter: RefCell<Option<Beobachter>>,
    fund: Cell<Option<Fund>>,
    platz: Cell<Option<Platz>>,
    /// Unten in der Mitte, wo sie gerade steht; beim Umziehen gleitet sie zum neuen Platz.
    ort: Cell<NSPoint>,
}

impl Hud {
    pub fn neu(mtm: MainThreadMarker) -> Self {
        let r = NSRect::new(NSPoint::ZERO, NSSize::new(BREIT, HOCH));
        let stil = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let f = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(mtm), r, stil, NSBackingStoreType::Buffered, true);
        f.setLevel(NSFloatingWindowLevel);
        f.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary);
        f.setOpaque(false);
        f.setBackgroundColor(Some(&NSColor::clearColor()));
        f.setHasShadow(true);
        // Milchglas ist hell, auch wenn der Mac dunkel eingestellt ist: So hebt es sich überall gleich ab.
        // SAFETY: Der Name ist eine Konstante von AppKit.
        f.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }).as_deref());
        // Die Anzeige liegt nur darüber und nimmt nie Klicks oder den Fokus an sich.
        f.setIgnoresMouseEvents(true);
        // SAFETY: Das Fenster gehört uns bis zum Programmende.
        unsafe { f.setReleasedWhenClosed(false) };
        let buehne = Buehne::neu(mtm);
        buehne.setFrame(r);
        buehne.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        f.setContentView(Some(&grund(mtm, &buehne, r, Glas::Milch)));
        let jetzt = Instant::now();
        Self { fenster: f, mass: Cell::new(1.0), buehne, zeigt: Cell::new(None), auftritt: Cell::new(jetzt), geht: Cell::new(false), zuletzt: Cell::new(jetzt), beobachter: RefCell::default(), fund: Cell::new(None), platz: Cell::new(None), ort: Cell::new(NSPoint::ZERO) }
    }

    /// Glas und Größe nach den Einstellungen. Was gerade zu sehen ist, bleibt, wie es ist.
    pub fn einrichten(&self, g: Glas, groesse: Groesse) {
        if self.fenster.isVisible() {
            return;
        }
        let m = groesse.mass();
        let anders = self.mass.replace(m) != m;
        if std::mem::replace(&mut self.buehne.ivars().borrow_mut().glas, g) != g || anders {
            let r = NSRect::new(NSPoint::ZERO, NSSize::new(BREIT * m, HOCH * m));
            self.fenster.setContentSize(r.size);
            self.buehne.setFrame(r);
            self.fenster.setContentView(Some(&grund(self.fenster.mtm(), &self.buehne, r, g)));
        }
    }

    pub fn zeigen(&self, b: Bild) {
        if self.zeigt.replace(Some(b)) == Some(b) {
            return;
        }
        let sichtbar = self.fenster.isVisible() && !self.geht.get();
        {
            let mut a = self.buehne.ivars().borrow_mut();
            a.ruhig = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
            if !sichtbar {
                a.zu = None;
            }
            a.wechseln(b);
        }
        self.buehne.setAccessibilityLabel(Some(&ns(b.ansage())));
        if !sichtbar {
            let b = Beobachter::starten();
            let fund = b.fund(GEDULD);
            self.beobachter.replace(Some(b));
            self.fund.set(fund);
            self.platz.set(platz_fuer(fund, self.mass.get()));
            if let Some(p) = self.platz.get() {
                self.ort.set(unten(&p.kasten));
            }
            self.geht.set(false);
            self.auftritt.set(Instant::now());
            self.zuletzt.set(Instant::now());
            self.setzen();
            self.fenster.orderFrontRegardless();
        }
    }

    /// Wechselt das Bild und zeichnet ein paar Schritte, ohne das Fenster zu zeigen.
    pub fn zum_testen(&self, b: Bild) {
        self.buehne.wechseln(b);
        for dt in [0.0, 0.016, 0.1, 1.0] {
            self.buehne.weiter(dt, 0.5);
        }
        self.buehne.display();
    }

    /// Blendet aus; ganz weg ist die Anzeige, sobald `takt` das meldet.
    pub fn verbergen(&self) {
        self.zeigt.set(None);
        self.geht.set(true);
        self.auftritt.set(Instant::now());
    }

    /// Ein Bild weiter. `false`, wenn nichts mehr zu sehen ist.
    pub fn takt(&self, ton: Option<&Ton>) -> bool {
        let dt = self.zuletzt.replace(Instant::now()).elapsed().as_secs_f64().min(0.1);
        let laut = ton.map_or(0.0, |t| laut(&t.ende(FENSTER)));
        self.buehne.weiter(dt, laut);
        if self.geht.get() && self.auftritt.get().elapsed().as_secs_f64() > 0.2 {
            self.geht.set(false);
            self.fenster.orderOut(None);
            self.beobachter.take();
            return false;
        }
        self.umziehen(dt);
        self.setzen();
        self.buehne.setNeedsDisplay(true);
        true
    }

    /// Die Anzeige bleibt stehen, auch wenn die Maus wandert. Sie weicht nur, wenn das Feld in sie hineinwächst, das Fenster umzieht
    /// oder die App ihr Feld erst jetzt verrät.
    fn umziehen(&self, dt: f64) {
        let fund = self.beobachter.borrow().as_ref().and_then(|b| b.fund(Duration::ZERO));
        if fund != self.fund.get() && !self.geht.get() {
            let neu_entdeckt = self.fund.replace(fund).is_none_or(|f| f.feld.is_none()) && fund.is_some_and(|f| f.feld.is_some());
            let u = umgebung(fund, self.fenster.mtm());
            if neu_entdeckt || self.platz.get().is_none_or(|p| platz::stoert(&p, &u)) {
                self.platz.set(platz_fuer(fund, self.mass.get()));
            }
        }
        let Some(p) = self.platz.get() else { return };
        let (o, ziel) = (self.ort.get(), unten(&p.kasten));
        let ruhig = self.buehne.ivars().borrow().ruhig;
        let k = if ruhig || (o.x - ziel.x).hypot(o.y - ziel.y) < 0.3 { 1.0 } else { 1.0 - (-dt / TRAEGE).exp() };
        self.ort.set(NSPoint::new(o.x + (ziel.x - o.x) * k, o.y + (ziel.y - o.y) * k));
    }

    fn setzen(&self) {
        let a = self.buehne.ivars().borrow();
        let m = self.mass.get();
        let breite = a.bild().map_or(BREIT, |b| b.breite) * m;
        let (deckkraft, y) = bewegung::auftritt(self.auftritt.get().elapsed().as_secs_f64(), self.geht.get(), a.ruhig);
        drop(a);
        // Steht sie über dem Feld, kommt und geht sie nach oben, sonst liefe sie über den Text.
        let y = if self.platz.get().is_some_and(|p| p.oben) { -y } else { y };
        let o = self.ort.get();
        let soll = NSRect::new(NSPoint::new(o.x - breite / 2.0, o.y + y), NSSize::new(breite, HOCH * m));
        // Das Fenster nur anfassen, wenn sich etwas bewegt: Das ist der teure Teil.
        if self.fenster.frame() != soll {
            self.fenster.setFrame_display(soll, false);
        }
        if self.fenster.alphaValue() != deckkraft {
            self.fenster.setAlphaValue(deckkraft);
        }
    }

    /// Fund und Platz in Worten, für die Platzprobe.
    pub fn befund(&self) -> String {
        let f = self.fenster.frame();
        format!("{:?}\n{:?}\nsteht bei {:.0} {:.0}, {:.0} breit", self.fund.get(), self.platz.get(), f.origin.x, f.origin.y, f.size.width)
    }

    /// Die echte Anzeige mit Glas an einer festen Stelle, für die Glasprobe.
    pub fn zur_probe(mtm: MainThreadMarker, b: Bild, glas: Glas, groesse: Groesse, mitte: NSPoint) -> Retained<NSPanel> {
        let h = Self::neu(mtm);
        h.einrichten(glas, groesse);
        h.buehne.wechseln(b);
        let mut breite = 0.0;
        for _ in 0..90 {
            breite = h.buehne.weiter(1.0 / 60.0, 0.7);
        }
        let (breite, hoch) = (breite * groesse.mass(), HOCH * groesse.mass());
        h.fenster.setFrame_display(NSRect::new(NSPoint::new(mitte.x - breite / 2.0, mitte.y - hoch / 2.0), NSSize::new(breite, hoch)), true);
        h.fenster
    }

    /// Inhalt der Anzeige für die Prüfbilder, ohne sie auf den Bildschirm zu holen. Das Glas dahinter malt nur das System
    /// auf dem Bildschirm, deshalb steht hier eine schlichte Fläche.
    pub fn zum_pruefen(mtm: MainThreadMarker, b: Bild) -> Retained<NSView> {
        let buehne = Buehne::neu(mtm);
        buehne.wechseln(b);
        let mut breite = 0.0;
        for _ in 0..90 {
            breite = buehne.weiter(1.0 / 60.0, 0.7);
        }
        let g = NSBox::new(mtm);
        g.setBoxType(NSBoxType::Custom);
        g.setBorderWidth(1.0);
        g.setBorderColor(&NSColor::separatorColor());
        g.setCornerRadius(HOCH / 2.0);
        g.setFillColor(&NSColor::underPageBackgroundColor());
        let aussen = NSView::new(mtm);
        // SAFETY: Der Name ist eine Konstante von AppKit.
        aussen.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }).as_deref());
        an(&aussen.widthAnchor().constraintEqualToConstant(BREIT + 48.0));
        an(&aussen.heightAnchor().constraintEqualToConstant(HOCH + 48.0));
        for v in [&**g, &**buehne] {
            v.setTranslatesAutoresizingMaskIntoConstraints(false);
            aussen.addSubview(v);
            an(&v.widthAnchor().constraintEqualToConstant(breite));
            an(&v.heightAnchor().constraintEqualToConstant(HOCH));
            an(&v.centerXAnchor().constraintEqualToAnchor(&aussen.centerXAnchor()));
            an(&v.centerYAnchor().constraintEqualToAnchor(&aussen.centerYAnchor()));
        }
        aussen
    }
}

fn unten(k: &Kasten) -> NSPoint {
    NSPoint::new(k.mitte().0, k.y)
}

fn als_kasten(r: NSRect) -> Kasten {
    Kasten::neu(r.origin.x, r.origin.y, r.size.width, r.size.height)
}

/// Rechnet den Fund in die Lage um, in der AppKit misst: vom unteren Rand des Hauptbildschirms nach oben.
fn umgebung(fund: Option<Fund>, mtm: MainThreadMarker) -> Umgebung {
    let hoehe = NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height);
    let drehen = |k: Kasten| Kasten { y: hoehe - k.y - k.h, ..k };
    let f = fund.unwrap_or_default();
    let m = NSEvent::mouseLocation();
    Umgebung { feld: f.feld.map(drehen), marke: f.marke.map(drehen), maus: (m.x, m.y) }
}

/// Wohin die Anzeige gehört. `None` nur ohne Bildschirm.
fn platz_fuer(fund: Option<Fund>, mass: f64) -> Option<Platz> {
    let mtm = MainThreadMarker::new()?;
    let u = umgebung(fund, mtm);
    let schirme: Vec<Kasten> = NSScreen::screens(mtm).iter().map(|s| als_kasten(s.visibleFrame())).collect();
    Some(platz::platz(&u, platz::schirm(&u, &schirme)?, (BREIT * mass, HOCH * mass)))
}

define_class!(
    // SAFETY: Überschrieben wird nur das Zeichnen.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VellumReif"]
    struct Reif;

    impl Reif {
        #[unsafe(method(drawRect:))]
        fn zeichnen(&self, _: NSRect) {
            reif(self.bounds());
        }
    }

    unsafe impl NSObjectProtocol for Reif {}
);

/// Der Reif auf dem Glas: ein kühler Schleier, der den Untergrund nur noch als Schimmer durchlässt, feines Korn und oben eine
/// Lichtkante. Er ist eine Spur dunkler als Weiß, sonst verschwände die Anzeige auf einer weißen Seite.
fn reif(r: NSRect) {
    let form = |ein: f64| {
        let k = NSRect::new(NSPoint::new(r.origin.x + ein, r.origin.y + ein), NSSize::new(r.size.width - 2.0 * ein, r.size.height - 2.0 * ein));
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(k, k.size.height / 2.0, k.size.height / 2.0)
    };
    let verlauf = |unten: (u32, f64), oben: (u32, f64), f: &NSBezierPath| {
        let farbe = |(w, a): (u32, f64)| rgb(w).colorWithAlphaComponent(a);
        if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &farbe(unten), &farbe(oben)) {
            g.drawInBezierPath_angle(f, 90.0);
        }
    };
    // Die Ecken schneidet das Glas.
    let ganz = NSBezierPath::bezierPathWithRect(r);
    verlauf((0xdde1ee, 0.80), (0xf6f8fd, 0.80), &ganz);
    korn().setFill();
    ganz.fill();
    let ring = form(1.0);
    ring.appendBezierPath(&form(2.0));
    ring.setWindingRule(NSWindingRule::EvenOdd);
    verlauf((0xffffff, 0.15), (0xffffff, 0.95), &ring);
}

/// Korn wie auf geätztem Glas: eine Kachel aus hellen und dunklen Punkten, jeder ein halber Punkt groß.
fn korn() -> Retained<NSColor> {
    thread_local!(static KORN: Retained<NSColor> = {
        const SEITE: u32 = 96;
        let malen = RcBlock::new(|_: NSRect| {
            // Xorshift: immer dasselbe Muster.
            let mut z = 0x9e37_79b9_u32;
            for i in 0..SEITE * SEITE {
                z ^= z << 13;
                z ^= z >> 17;
                z ^= z << 5;
                NSColor::colorWithWhite_alpha(f64::from(z & 1), 0.055 * f64::from(z >> 24) / 255.0).setFill();
                NSBezierPath::fillRect(NSRect::new(NSPoint::new(f64::from(i % SEITE) / 2.0, f64::from(i / SEITE) / 2.0), NSSize::new(0.5, 0.5)));
            }
            true.into()
        });
        let seite = f64::from(SEITE) / 2.0;
        NSColor::colorWithPatternImage(&NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(seite, seite), false, &malen))
    });
    KORN.with(Clone::clone)
}

/// Das Glas unter der Linie. Milchglas ist das Glas von macOS 26, davor das Material der Systemanzeigen, mit Reif darauf. Ohne ihn ist das Glas zu klar und nimmt
/// die Farbe des Untergrunds an, auf Weiß wird es ein trübes Grau.
fn grund(mtm: MainThreadMarker, inhalt: &NSView, r: NSRect, glas: Glas) -> Retained<NSView> {
    // SAFETY: vorgesehener Initialisierer von NSView.
    let reif: Retained<Reif> = unsafe { msg_send![super(Reif::alloc(mtm).set_ivars(())), initWithFrame: r] };
    reif.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
    let inhalt = if glas == Glas::Milch {
        reif.addSubview(inhalt);
        &**reif
    } else {
        inhalt
    };
    if AnyClass::get(c"NSGlassEffectView").is_some() {
        let g = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), r);
        g.setCornerRadius(r.size.height / 2.0);
        if glas == Glas::Klar {
            g.setStyle(NSGlassEffectViewStyle::Clear);
        }
        g.setContentView(Some(inhalt));
        return Retained::into_super(g);
    }
    let g = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), r);
    g.setMaterial(NSVisualEffectMaterial::HUDWindow);
    g.setState(NSVisualEffectState::Active);
    g.setWantsLayer(true);
    if let Some(l) = g.layer() {
        l.setCornerRadius(r.size.height / 2.0);
        l.setMasksToBounds(true);
    }
    g.addSubview(inhalt);
    Retained::into_super(g)
}

#[cfg(test)]
mod tests {
    use super::laut;

    #[test]
    fn pegel_zwischen_null_und_eins() {
        assert_eq!(laut(&[]), 0.0);
        assert_eq!(laut(&[0.0; 640]), 0.0);
        assert_eq!(laut(&[0.9; 640]), 1.0);
        assert!((laut(&[0.01; 640]) - 0.375).abs() < 1e-3);
    }
}
