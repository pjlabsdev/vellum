//! Kleine Anzeige am Rand des Textfelds: hört zu, erkennt, fertig. Gezeichnet wird, was `bewegung` für den Zeitpunkt ausrechnet.
use super::bausteine::*;
use crate::bewegung::{self, HOCH, Kugel, Lage, Linie, Mikrofon, Pegel, Strich, Szene};
use crate::einstellungen::{Form, Groesse};
use crate::mac::aufnahme::Ton;
use crate::mac::ort::{Beobachter, Fund};
use crate::platz::{self, Kasten, Platz, Umgebung};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::*;
use objc2_core_graphics::{CGContext, CGLineCap, CGLineJoin};
use objc2_foundation::{NSAffineTransform, NSArray, NSDictionary, NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// So viel Ton zählt für die Lautstärke: 60 ms.
const FENSTER: usize = 960;
/// So lange wartet das Erscheinen auf die Lage des Textfelds. Die meisten Apps antworten in wenigen Millisekunden.
const GEDULD: Duration = Duration::from_millis(150);
/// Liegt sie nicht im Weg, rückt sie erst nach so langer Zeit nach: Die Mitschrift ändert sich oft und mit ihr kurz auch das Feld.
const RUHE: Duration = Duration::from_millis(600);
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
    form: Form,
    /// Wie klar das Glas ist, von 0 (Milchglas) bis 1.
    klar: f64,
}

impl Ablauf {
    fn wechseln(&mut self, b: Bild) {
        self.von = self.bild();
        if b == Bild::Hoert {
            // Beim Übergang aus einem anderen Bild läuft die alte Tonspur weiter hinaus, statt zu verschwinden.
            if self.von.is_some() {
                self.pegel.zeit = 0.0;
            } else {
                self.pegel = Pegel::default();
            }
        }
        (self.zu, self.seit) = (Some(b), 0.0);
        if b.szene().zeichen() {
            self.zeichen = Some(b);
        }
    }

    fn weiter(&mut self, dt: f64, laut: f64) {
        self.seit += dt;
        self.uhr += dt;
        self.pegel.weiter(dt, laut, self.zu == Some(Bild::Hoert));
    }

    fn bild(&self) -> Option<bewegung::Bild> {
        Some(bewegung::bild(self.von.as_ref(), self.zu?.szene(), self.seit, Lage { form: self.form, uhr: self.uhr, pegel: &self.pegel, ruhig: self.ruhig }))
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
            if a.klar > 0.0 {
                hof(&c, &b, a.klar);
            }
            if let Some(k) = &b.kugel {
                kugel(&c, k, [&mitte, &seite]);
            }
            if let Some(m) = &b.mikrofon {
                mikrofon(&c, m, [&mitte, &seite], a.klar);
            }
            for l in b.linien.iter().rev().filter(|l| l.deckkraft > 0.01) {
                faden(&c, l, [&mitte, &seite, &farbe], b.zeichen);
            }
            for l in &b.striche {
                let grund = gemischt(&seite, &mitte, 1.0 - (2.0 * l.stelle - 1.0).abs());
                strich(l, 0.0, &gemischt(&grund, &farbe, bewegung::faerbung(l.stelle, b.zeichen)), l.deckkraft);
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

fn gemischt(a: &NSColor, b: &NSColor, k: f64) -> Retained<NSColor> {
    a.blendedColorWithFraction_ofColor(k, b).unwrap_or_else(|| b.retain())
}

/// Linie im Verlauf von der Mitte zu den Seiten; die Enden verlieren sich, solange sie nicht fest sind. Je mehr sie Zeichen ist,
/// desto weiter ist dessen Farbe von links her durchgelaufen.
fn faden(c: &CGContext, l: &Linie, [mitte, seite, farbe]: [&NSColor; 3], zeichen: f64) {
    const ORTE: [f64; 13] = [0.0, 0.1, 0.2, 0.275, 0.35, 0.425, 0.5, 0.575, 0.65, 0.725, 0.8, 0.9, 1.0];
    let farben = ORTE.map(|v| {
        let rand = 1.0 - (2.0 * v - 1.0).abs();
        let f = gemischt(&gemischt(seite, mitte, ((rand - 0.4) / 0.6).max(0.0)), farbe, bewegung::faerbung(v, zeichen));
        let sichtbar = (rand / 0.4).min(1.0);
        f.colorWithAlphaComponent(f.alphaComponent() * l.deckkraft * (sichtbar + (1.0 - sichtbar) * l.enden))
    });
    // SAFETY: Zu jeder Farbe gibt es einen Ort.
    let g = unsafe { NSGradient::initWithColors_atLocations_colorSpace(NSGradient::alloc(), &NSArray::from_retained_slice(&farben), ORTE.as_ptr(), &NSColorSpace::sRGBColorSpace()) };
    let (Some(g), (von, bis)) = (g, l.achse) else { return };
    CGContext::save_g_state(Some(c));
    zug(c, l);
    CGContext::replace_path_with_stroked_path(Some(c));
    CGContext::clip(Some(c));
    // Die runden Enden ragen über den ersten und letzten Punkt hinaus.
    let weiter = NSGradientDrawingOptions::DrawsBeforeStartingLocation | NSGradientDrawingOptions::DrawsAfterEndingLocation;
    g.drawFromPoint_toPoint_options(NSPoint::new(von.0, von.1), NSPoint::new(bis.0, bis.1), weiter);
    CGContext::restore_g_state(Some(c));
}

fn strich(l: &Strich, breiter: f64, farbe: &NSColor, deckkraft: f64) {
    let p = NSBezierPath::bezierPath();
    p.moveToPoint(NSPoint::new(l.von.0, l.von.1));
    p.lineToPoint(NSPoint::new(l.bis.0, l.bis.1));
    p.setLineWidth(l.dicke + breiter);
    p.setLineCapStyle(NSLineCapStyle::Round);
    farbe.colorWithAlphaComponent(deckkraft).setStroke();
    p.stroke();
}

/// Weißer Hof unter allem, was gezeichnet wird. Auf klarem Glas trennt er es von jedem Untergrund: Auf Hell trägt die Farbe, auf
/// Dunkel der Hof. Je matter das Glas, desto schwächer ist er.
fn hof(c: &CGContext, b: &bewegung::Bild, klar: f64) {
    let weiss = NSColor::whiteColor();
    for (breiter, deckt) in [(7.0, 0.16), (4.5, 0.28), (2.2, 0.75)] {
        let deckt = deckt * klar;
        for l in b.linien.iter().filter(|l| l.deckkraft > 0.01) {
            faden(c, &Linie { dicke: l.dicke + breiter, deckkraft: l.deckkraft * deckt, ..l.clone() }, [&weiss; 3], b.zeichen);
        }
        for l in &b.striche {
            strich(l, breiter, &weiss, l.deckkraft * deckt);
        }
        weiss.colorWithAlphaComponent(deckt).setFill();
        if b.tupfer > 0.01 {
            kreis((0.0, -6.6), 1.7 * b.tupfer + breiter / 2.0).fill();
        }
        if let Some(k) = &b.kugel {
            kreis((0.0, 0.0), k.radius + breiter / 2.0).fill();
        }
        if let Some(m) = &b.mikrofon {
            kreis(m.mitte, m.radius + breiter / 2.0).fill();
        }
    }
}

/// Der leuchtende Kreis: ein Schein, darin das Violett der App und drei wandernde Lichter.
fn kugel(c: &CGContext, k: &Kugel, [mitte, seite]: [&NSColor; 2]) {
    seite.colorWithAlphaComponent(0.22 * k.deckkraft).setFill();
    kreis((0.0, 0.0), k.schein).fill();
    CGContext::save_g_state(Some(c));
    let rund = kreis((0.0, 0.0), k.radius);
    rund.addClip();
    if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), seite, mitte) {
        g.drawInBezierPath_angle(&rund, 90.0);
    }
    for ((ort, weit), (farbe, deckt)) in k.lichter.iter().zip([(0xffffff, 0.6), (0xff78cd, 0.6), (0x6e82ff, 0.75)]) {
        let p = NSPoint::new(ort.0, ort.1);
        let farbe = rgb(farbe);
        if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &farbe.colorWithAlphaComponent(deckt), &farbe.colorWithAlphaComponent(0.0)) {
            g.drawFromCenter_radius_toCenter_radius_options(p, 0.0, p, *weit, NSGradientDrawingOptions::empty());
        }
    }
    CGContext::restore_g_state(Some(c));
}

/// Rundes Mikrofonsymbol, beim Rechnen mit laufendem Bogen, und rechts die Zeit.
fn mikrofon(c: &CGContext, m: &Mikrofon, [mitte, seite]: [&NSColor; 2], klar: f64) {
    CGContext::save_g_state(Some(c));
    let t = NSAffineTransform::transform();
    t.translateXBy_yBy(m.mitte.0, m.mitte.1);
    t.concat();
    mitte.colorWithAlphaComponent(0.3 * m.deckkraft).setFill();
    kreis((0.0, 0.0), m.schein).fill();
    if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), seite, mitte) {
        g.drawInBezierPath_angle(&kreis((0.0, 0.0), m.radius), 90.0);
    }
    t.invert();
    t.concat();
    let t = NSAffineTransform::transform();
    t.translateXBy_yBy(m.mitte.0, m.mitte.1);
    t.scaleBy(m.radius / 14.0);
    t.concat();
    let bogen = |r: f64, y: f64, von: f64, bis: f64, dick: f64| {
        let p = NSBezierPath::bezierPath();
        p.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(NSPoint::new(0.0, y), r, von, bis);
        p.setLineWidth(dick);
        p.setLineCapStyle(NSLineCapStyle::Round);
        p
    };
    let weiss = |a: f64| NSColor::colorWithWhite_alpha(1.0, a);
    let (dreht, winkel) = m.bogen;
    if dreht < 1.0 {
        let farbe = weiss(1.0 - dreht);
        farbe.setFill();
        farbe.setStroke();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(NSRect::new(NSPoint::new(-2.4, -1.6), NSSize::new(4.8, 8.6)), 2.4, 2.4).fill();
        let fuss = bogen(4.7, 0.8, 201.6, 338.4, 1.4);
        fuss.moveToPoint(NSPoint::new(0.0, -4.0));
        fuss.lineToPoint(NSPoint::new(0.0, -6.6));
        fuss.stroke();
    }
    if dreht > 0.0 {
        weiss(0.3 * dreht).setStroke();
        bogen(6.6, 0.0, 0.0, 360.0, 2.0).stroke();
        weiss(dreht).setStroke();
        let von = -winkel.to_degrees();
        bogen(6.6, 0.0, von, von + 110.0, 2.0).stroke();
    }
    CGContext::restore_g_state(Some(c));
    if m.zeit.1 > 0.01 {
        let text = ns(&format!("{}:{:02}", m.sekunden / 60, m.sekunden % 60));
        let schrift = NSFont::monospacedDigitSystemFontOfSize_weight(12.0, 0.23);
        let malen = |farbe: &NSColor, dx: f64, dy: f64| {
            let (farbe, schrift): (&AnyObject, &AnyObject) = (farbe, &schrift);
            // SAFETY: Schlüssel und Werte passen zusammen.
            unsafe {
                let wie = NSDictionary::from_slices(&[NSForegroundColorAttributeName, NSFontAttributeName], &[farbe, schrift]);
                let g = text.sizeWithAttributes(Some(&wie));
                text.drawAtPoint_withAttributes(NSPoint::new(m.zeit.0 - g.width + dx, -g.height / 2.0 + dy), Some(&wie));
            }
        };
        if klar > 0.0 {
            let hell = weiss(0.7 * klar * m.zeit.1);
            for i in 0..8 {
                let w = f64::from(i) * std::f64::consts::FRAC_PI_4;
                malen(&hell, 1.1 * w.cos(), 1.1 * w.sin());
            }
        }
        malen(&rgb(0x4d4560).colorWithAlphaComponent(m.zeit.1), 0.0, 0.0);
    }
}

/// Lautstärke eines gedachten Satzes für Proben: Silben, Wortgrenzen und eine Pause.
pub(super) fn stimme(t: f64) -> f64 {
    if !(0.35..3.1).contains(&t) || (1.7..2.0).contains(&t) {
        return 0.0;
    }
    let silbe = (t * 4.3 * std::f64::consts::PI).sin().abs().powf(0.7);
    silbe * (0.8 + 0.2 * (t * 5.1).sin()) * (0.85 + 0.15 * (t * 23.0).sin())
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

    pub fn formen(&self, form: Form) {
        self.ivars().borrow_mut().form = form;
    }

    pub fn wechseln(&self, b: Bild) {
        self.ivars().borrow_mut().wechseln(b);
    }

    /// Rückt um `dt` Sekunden vor und gibt die Breite der Anzeige zurück.
    pub fn weiter(&self, dt: f64, laut: f64) -> f64 {
        let mut a = self.ivars().borrow_mut();
        a.weiter(dt, laut);
        a.bild().map_or(0.0, |b| b.breite)
    }
}

pub struct Hud {
    fenster: Retained<NSPanel>,
    /// Größe gegenüber `HOCH`.
    mass: Cell<f64>,
    buehne: Retained<Buehne>,
    reif: Retained<Reif>,
    zeigt: Cell<Option<Bild>>,
    /// Zeitpunkt, zu dem das Fenster erschien oder zu gehen begann.
    auftritt: Cell<Instant>,
    geht: Cell<bool>,
    zuletzt: Cell<Instant>,
    /// Sieht nach dem Textfeld, solange die Anzeige steht.
    beobachter: RefCell<Option<Beobachter>>,
    fund: Cell<Option<Fund>>,
    /// Ihr Platz und die Umgebung, für die er gesucht wurde.
    platz: Cell<Option<(Platz, Umgebung)>>,
    /// Seit wann sie anderswo besser stünde.
    besser: Cell<Option<Instant>>,
    /// Unten in der Mitte, wo sie gerade steht; beim Umziehen gleitet sie zum neuen Platz.
    ort: Cell<NSPoint>,
}

impl Hud {
    pub fn neu(mtm: MainThreadMarker) -> Self {
        let r = NSRect::new(NSPoint::ZERO, NSSize::new(Form::default().breit(), HOCH));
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
        let reif = Reif::neu(mtm, r, &buehne);
        f.setContentView(Some(&grund(mtm, &reif, r)));
        let jetzt = Instant::now();
        Self { fenster: f, mass: Cell::new(1.0), buehne, reif, zeigt: Cell::new(None), auftritt: Cell::new(jetzt), geht: Cell::new(false), zuletzt: Cell::new(jetzt), beobachter: RefCell::default(), fund: Cell::new(None), platz: Cell::new(None), besser: Cell::new(None), ort: Cell::new(NSPoint::ZERO) }
    }

    /// Nach den Einstellungen; `frost` geht von 0 (klar) bis 100. Er gilt sofort, Form und Größe erst, wenn nichts zu sehen ist.
    pub fn einrichten(&self, form: Form, frost: u8, groesse: Groesse) {
        matt(&self.reif, &self.buehne, frost);
        if self.fenster.isVisible() {
            return;
        }
        self.buehne.ivars().borrow_mut().form = form;
        let m = groesse.mass();
        if self.mass.replace(m) != m {
            let r = NSRect::new(NSPoint::ZERO, NSSize::new(form.breit() * m, HOCH * m));
            self.fenster.setContentSize(r.size);
            self.reif.setFrame(r);
            self.buehne.setFrame(r);
            self.fenster.setContentView(Some(&grund(self.fenster.mtm(), &self.reif, r)));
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
            self.platz.set(platz_fuer(fund, self.groesse()));
            self.besser.set(None);
            if let Some((p, _)) = self.platz.get() {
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

    /// Die Anzeige bleibt stehen, auch wenn die Maus wandert. Sie geht mit, wenn das Feld wächst oder das Fenster umzieht, und nimmt am
    /// Feld Platz, sobald die App es verrät.
    fn umziehen(&self, dt: f64) {
        let fund = self.beobachter.borrow().as_ref().and_then(|b| b.fund(Duration::ZERO));
        let wartet = self.besser.get().is_some_and(|b| b.elapsed() >= RUHE);
        if (fund != self.fund.get() || wartet) && !self.geht.get() {
            let wach = fund.is_some_and(|f| f.fenster.is_none());
            let vorher = self.fund.replace(fund);
            let neu_entdeckt = wach && vorher.is_none_or(|f| f.fenster.is_some() || f.feld.is_none() && fund.is_some_and(|f| f.feld.is_some()));
            let mtm = self.fenster.mtm();
            let u = umgebung(fund, mtm);
            let ziel = match self.platz.get().filter(|_| wach && !neu_entdeckt) {
                Some((p, alt)) => schirm_fuer(&u, mtm).map(|s| (platz::folgen(&p, &alt, &u, s), u)),
                None => platz_fuer(fund, self.groesse()),
            };
            let gleich = |a: &Kasten, b: &Kasten| (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0;
            match (self.platz.get(), ziel) {
                (Some((p, _)), Some((q, _))) if gleich(&p.kasten, &q.kasten) => self.besser.set(None),
                (Some((p, _)), Some(_)) if !neu_entdeckt && !wartet && !platz::verdeckt(&p, &u) => self.besser.set(self.besser.get().or(Some(Instant::now()))),
                (_, Some(q)) => {
                    self.platz.set(Some(q));
                    self.besser.set(None);
                }
                _ => {}
            }
        }
        let Some((p, _)) = self.platz.get() else { return };
        let (o, ziel) = (self.ort.get(), unten(&p.kasten));
        let ruhig = self.buehne.ivars().borrow().ruhig;
        let k = if ruhig || (o.x - ziel.x).hypot(o.y - ziel.y) < 0.3 { 1.0 } else { 1.0 - (-dt / TRAEGE).exp() };
        self.ort.set(NSPoint::new(o.x + (ziel.x - o.x) * k, o.y + (ziel.y - o.y) * k));
    }

    /// Breite und Höhe in voller Länge.
    fn groesse(&self) -> (f64, f64) {
        let m = self.mass.get();
        (self.buehne.ivars().borrow().form.breit() * m, HOCH * m)
    }

    fn setzen(&self) {
        let a = self.buehne.ivars().borrow();
        let m = self.mass.get();
        let breite = a.bild().map_or(a.form.breit(), |b| b.breite) * m;
        let (deckkraft, y) = bewegung::auftritt(self.auftritt.get().elapsed().as_secs_f64(), self.geht.get(), a.ruhig);
        drop(a);
        // Steht sie über dem Feld, kommt und geht sie nach oben, sonst liefe sie über den Text.
        let y = if self.platz.get().is_some_and(|(p, _)| p.oben) { -y } else { y };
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

    /// Nennt die App ihr Feld oder die Schreibmarke schon? Für die Platzprobe.
    pub fn feld_bekannt(&self) -> bool {
        self.fund.get().is_some_and(|f| f.fenster.is_none())
    }

    /// Fund und Platz in Worten, für die Platzprobe.
    pub fn befund(&self) -> String {
        let f = self.fenster.frame();
        format!("{:?}\n{:?}\nsteht bei {:.0} {:.0}, {:.0} breit", self.fund.get(), self.platz.get().map(|p| p.0), f.origin.x, f.origin.y, f.size.width)
    }

    /// Die echte Anzeige mit Glas an einer festen Stelle, für die Glasprobe.
    pub fn zur_probe(mtm: MainThreadMarker, b: Bild, (form, frost, groesse): (Form, u8, Groesse), mitte: NSPoint) -> Retained<NSPanel> {
        let h = Self::neu(mtm);
        h.einrichten(form, frost, groesse);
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
        an(&aussen.widthAnchor().constraintEqualToConstant(Form::default().breit() + 48.0));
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

/// Die Anzeige als Teil einer Seite statt als eigenes Fenster.
pub struct Pille {
    ansicht: Retained<NSView>,
    reif: Option<Retained<Reif>>,
    buehne: Retained<Buehne>,
    mass: f64,
}

impl Pille {
    pub fn neu(mtm: MainThreadMarker, form: Form, frost: u8, mass: f64) -> Self {
        let r = NSRect::new(NSPoint::ZERO, NSSize::new(form.breit() * mass, HOCH * mass));
        let buehne = Buehne::neu(mtm);
        buehne.formen(form);
        let reif = Reif::neu(mtm, r, &buehne);
        let ansicht = grund(mtm, &reif, r);
        if let Some(g) = ansicht.downcast_ref::<NSVisualEffectView>() {
            g.setBlendingMode(NSVisualEffectBlendingMode::WithinWindow);
        }
        let p = Self { ansicht, reif: Some(reif), buehne, mass };
        p.fertig();
        p.frost(frost);
        p
    }

    /// Nur die Bewegung auf hellem Grund, für kleine Muster.
    pub fn ohne_glas(mtm: MainThreadMarker, form: Form, mass: f64) -> Self {
        let r = NSRect::new(NSPoint::ZERO, NSSize::new(form.breit() * mass, HOCH * mass));
        let (ansicht, buehne) = (NSView::initWithFrame(NSView::alloc(mtm), r), Buehne::neu(mtm));
        buehne.formen(form);
        buehne.setFrame(r);
        buehne.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        ansicht.setWantsLayer(true);
        if let Some(l) = ansicht.layer() {
            l.setCornerRadius(r.size.height / 2.0);
            l.setBackgroundColor(Some(&rgb(0xeef1f8).CGColor()));
        }
        ansicht.addSubview(&buehne);
        let p = Self { ansicht, reif: None, buehne, mass };
        p.fertig();
        p
    }

    fn fertig(&self) {
        // Hell wie das eigene Fenster der Anzeige, auch wenn der Mac dunkel eingestellt ist.
        // SAFETY: Der Name ist eine Konstante von AppKit.
        self.ansicht.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }).as_deref());
        // Sie bleibt in der Mitte, wenn ihr Platz sich ändert.
        self.ansicht.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMaxXMargin | NSAutoresizingMaskOptions::ViewMinYMargin | NSAutoresizingMaskOptions::ViewMaxYMargin);
        self.buehne.ivars().borrow_mut().ruhig = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
    }

    pub fn ansicht(&self) -> &NSView {
        &self.ansicht
    }

    pub fn frost(&self, frost: u8) {
        if let Some(r) = &self.reif {
            matt(r, &self.buehne, frost);
        }
    }

    pub fn wechseln(&self, b: Bild) {
        self.buehne.wechseln(b);
    }

    /// Ein Bild weiter, um `mitte` herum.
    pub fn weiter(&self, dt: f64, laut: f64, mitte: NSPoint) {
        let (breite, hoch) = (self.buehne.weiter(dt, laut) * self.mass, HOCH * self.mass);
        let soll = NSRect::new(NSPoint::new(mitte.x - breite / 2.0, mitte.y - hoch / 2.0), NSSize::new(breite, hoch));
        if self.ansicht.frame() != soll {
            self.ansicht.setFrame(soll);
        }
        self.buehne.setNeedsDisplay(true);
    }
}

/// Stellt das Glas ein, von 0 (klar) bis 100 (Milchglas).
fn matt(reif: &Reif, buehne: &Buehne, frost: u8) {
    let matt = f64::from(frost.min(100)) / 100.0;
    buehne.ivars().borrow_mut().klar = 1.0 - matt;
    if reif.ivars().replace(matt) != matt {
        reif.setNeedsDisplay(true);
        buehne.setNeedsDisplay(true);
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
    let f = fund.unwrap_or_default();
    let m = NSEvent::mouseLocation();
    Umgebung { feld: f.feld.map(|k| umdrehen(k, mtm)), marke: f.marke.map(|k| umdrehen(k, mtm)), maus: (m.x, m.y) }
}

/// Aus der Zählung von oben in die von unten.
fn umdrehen(k: Kasten, mtm: MainThreadMarker) -> Kasten {
    let hoehe = NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height);
    Kasten { y: hoehe - k.y - k.h, ..k }
}

fn schirm_fuer(u: &Umgebung, mtm: MainThreadMarker) -> Option<Kasten> {
    let schirme: Vec<Kasten> = NSScreen::screens(mtm).iter().map(|s| als_kasten(s.visibleFrame())).collect();
    platz::schirm(u, &schirme)
}

/// Wohin die Anzeige gehört. `None` nur ohne Bildschirm.
fn platz_fuer(fund: Option<Fund>, groesse: (f64, f64)) -> Option<(Platz, Umgebung)> {
    let mtm = MainThreadMarker::new()?;
    let u = umgebung(fund, mtm);
    let schirm = schirm_fuer(&u, mtm)?;
    let p = match fund.and_then(|f| f.fenster) {
        Some(f) => platz::vorlaeufig(&umdrehen(f, mtm), u.maus, schirm, groesse),
        None => platz::platz(&u, schirm, groesse),
    };
    Some((p, u))
}

define_class!(
    // SAFETY: Überschrieben wird nur das Zeichnen.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VellumReif"]
    #[ivars = Cell<f64>]
    struct Reif;

    impl Reif {
        #[unsafe(method(drawRect:))]
        fn zeichnen(&self, _: NSRect) {
            reif(self.bounds(), self.ivars().get());
        }
    }

    unsafe impl NSObjectProtocol for Reif {}
);

impl Reif {
    /// Voller Reif mit der Bühne darauf; beide wachsen mit.
    fn neu(mtm: MainThreadMarker, r: NSRect, buehne: &Buehne) -> Retained<Self> {
        // SAFETY: vorgesehener Initialisierer von NSView.
        let reif: Retained<Self> = unsafe { msg_send![super(Self::alloc(mtm).set_ivars(Cell::new(1.0))), initWithFrame: r] };
        buehne.setFrame(r);
        for v in [&**reif, &**buehne] {
            v.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        }
        reif.addSubview(buehne);
        reif
    }
}

/// Der Reif auf dem Glas: ein kühler Schleier, der den Untergrund nur noch als Schimmer durchlässt, feines Korn und oben eine
/// Lichtkante. Er ist eine Spur dunkler als Weiß, sonst verschwände die Anzeige auf einer weißen Seite.
/// `matt` geht von 0 (gar kein Reif) bis 1.
fn reif(r: NSRect, matt: f64) {
    if matt <= 0.0 {
        return;
    }
    let form = |ein: f64| {
        let k = NSRect::new(NSPoint::new(r.origin.x + ein, r.origin.y + ein), NSSize::new(r.size.width - 2.0 * ein, r.size.height - 2.0 * ein));
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(k, k.size.height / 2.0, k.size.height / 2.0)
    };
    let verlauf = |unten: (u32, f64), oben: (u32, f64), f: &NSBezierPath| {
        let farbe = |(w, a): (u32, f64)| rgb(w).colorWithAlphaComponent(a * matt);
        if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &farbe(unten), &farbe(oben)) {
            g.drawInBezierPath_angle(f, 90.0);
        }
    };
    // Die Ecken schneidet das Glas.
    let ganz = NSBezierPath::bezierPathWithRect(r);
    verlauf((0xdde1ee, 0.86), (0xf6f8fd, 0.86), &ganz);
    if let Some(c) = NSGraphicsContext::currentContext().map(|c| c.CGContext()) {
        CGContext::save_g_state(Some(&c));
        CGContext::set_alpha(Some(&c), matt);
        korn().setFill();
        ganz.fill();
        CGContext::restore_g_state(Some(&c));
    }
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

/// Das Glas unter allem: das klare Glas von macOS 26, davor das Material der Systemanzeigen. Matt macht es erst der Reif in `inhalt`,
/// so geht es stufenlos.
fn grund(mtm: MainThreadMarker, inhalt: &NSView, r: NSRect) -> Retained<NSView> {
    if AnyClass::get(c"NSGlassEffectView").is_some() {
        let g = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), r);
        g.setCornerRadius(r.size.height / 2.0);
        g.setStyle(NSGlassEffectViewStyle::Clear);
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
