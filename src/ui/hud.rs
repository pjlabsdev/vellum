//! Kleine Anzeige am unteren Bildschirmrand: hört zu, erkennt, fertig. Gezeichnet wird, was `bewegung` für den Zeitpunkt ausrechnet.
use super::bausteine::*;
use crate::bewegung::{self, BALKEN, HOCH, Pegel, Szene};
use crate::mac::aufnahme::Ton;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, NSObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::{NSAffineTransform, NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};
use std::time::Instant;

/// Ton je Balken: 40 ms.
const JE_BALKEN: usize = 640;
/// Um so viel älter ist der Ton im nächsten Balken nach außen: 30 ms.
const VERZUG: usize = 480;
/// Abstand zum unteren Bildschirmrand.
const UNTEN: f64 = 28.0;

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
    Korrigiert,
    Verbessert,
    Unveraendert,
    Hinweis,
}

impl Bild {
    fn szene(self) -> Szene {
        match self {
            Bild::Hoert => Szene::Hoeren,
            Bild::Erkennt | Bild::Korrigiert => Szene::Warten,
            _ => Szene::Zeichen,
        }
    }

    fn farbe(self) -> Farbe {
        match self {
            Bild::Hoert | Bild::Erkennt => Farbe::Akzent,
            Bild::Korrigiert => Farbe::Indigo,
            Bild::Fertig | Bild::Verbessert => Farbe::Gruen,
            Bild::Unveraendert => Farbe::Grau,
            Bild::Hinweis => Farbe::Orange,
        }
    }

    fn ansage(self) -> &'static str {
        match self {
            Bild::Hoert => "Aufnahme läuft",
            Bild::Erkennt => "Text wird erkannt",
            Bild::Fertig => "Text eingefügt",
            Bild::Korrigiert => "Text wird korrigiert",
            Bild::Verbessert => "Text korrigiert",
            Bild::Unveraendert => "Keine Änderung nötig",
            Bild::Hinweis => "Hinweis in Vellum",
        }
    }
}

/// Was gerade zu sehen ist und seit wann.
#[derive(Default)]
pub struct Ablauf {
    von: Option<Bild>,
    zu: Option<Bild>,
    seit: f64,
    uhr: f64,
    pegel: Pegel,
    ruhig: bool,
}

impl Ablauf {
    fn wechseln(&mut self, b: Bild) {
        (self.von, self.zu, self.seit) = (self.zu, Some(b), 0.0);
        if b == Bild::Hoert {
            self.pegel = Pegel::default();
        }
    }

    fn weiter(&mut self, dt: f64) {
        self.seit += dt;
        self.uhr += dt;
    }

    fn bild(&self) -> Option<bewegung::Bild> {
        Some(bewegung::bild(self.von.map(Bild::szene), self.zu?.szene(), self.seit, self.uhr, &self.pegel.0, self.ruhig))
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
            let (Some(b), Some(zu)) = (a.bild(), a.zu) else { return };
            // Gerechnet wird in Punkten um die Mitte. Der Film zeichnet dieselbe Ansicht größer.
            let r = self.bounds().size;
            let t = NSAffineTransform::transform();
            t.translateXBy_yBy(r.width / 2.0, r.height / 2.0);
            t.scaleBy(r.height / HOCH);
            t.concat();
            // Laufen die Balken zum Zeichen zusammen, behalten sie die Farbe, mit der sie kamen.
            let farbe = if zu.szene() == Szene::Zeichen { a.von.unwrap_or(zu) } else { zu }.farbe().ns();
            for s in &b.balken {
                farbe.colorWithAlphaComponent(s.deckkraft).setFill();
                let balken = NSRect::new(NSPoint::new(s.x - 1.5, -s.hoehe / 2.0), NSSize::new(3.0, s.hoehe));
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(balken, 1.5, 1.5).fill();
            }
            if b.zeichen > 0.0 {
                marke(zu, b.zeichen, b.strich);
            }
        }
    }

    unsafe impl NSObjectProtocol for Buehne {}
);

/// Haken im gefüllten Kreis, der sich selbst zieht, oder das Warndreieck.
fn marke(b: Bild, groesse: f64, strich: f64) {
    if b == Bild::Hinweis {
        let art = NSImageSymbolConfiguration::configurationWithHierarchicalColor(&b.farbe().ns());
        if let Some(i) = bild("exclamationmark.triangle.fill", 18.0).imageWithSymbolConfiguration(&art) {
            let g = i.size();
            let (w, h) = (g.width * groesse, g.height * groesse);
            i.drawInRect(NSRect::new(NSPoint::new(-w / 2.0, -h / 2.0 + 0.5), NSSize::new(w, h)));
        }
        return;
    }
    let r = 10.5 * groesse;
    b.farbe().ns().setFill();
    NSBezierPath::bezierPathWithOvalInRect(NSRect::new(NSPoint::new(-r, -r), NSSize::new(2.0 * r, 2.0 * r))).fill();
    // Zwei Striche mit bekannter Länge; gezogen wird, soweit `strich` reicht.
    let ecken = [(-4.6, -0.2), (-1.4, -3.5), (4.8, 3.7)];
    let mut rest = strich * ecken.windows(2).map(|e| laenge(e[0], e[1])).sum::<f64>();
    if rest <= 0.0 {
        return;
    }
    let p = NSBezierPath::bezierPath();
    p.moveToPoint(NSPoint::new(ecken[0].0, ecken[0].1));
    for e in ecken.windows(2) {
        let l = laenge(e[0], e[1]);
        let k = (rest / l).clamp(0.0, 1.0);
        p.lineToPoint(NSPoint::new(e[0].0 + (e[1].0 - e[0].0) * k, e[0].1 + (e[1].1 - e[0].1) * k));
        rest -= l;
        if rest <= 0.0 {
            break;
        }
    }
    p.setLineWidth(2.2);
    p.setLineCapStyle(NSLineCapStyle::Round);
    p.setLineJoinStyle(NSLineJoinStyle::Round);
    NSColor::whiteColor().setStroke();
    p.stroke();
}

fn laenge(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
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
    pub fn weiter(&self, dt: f64, laut: impl Fn(usize) -> f64) -> f64 {
        let mut a = self.ivars().borrow_mut();
        a.weiter(dt);
        a.pegel.weiter(dt, laut);
        a.bild().map_or(0.0, |b| b.breite)
    }
}

pub struct Hud {
    fenster: Retained<NSPanel>,
    buehne: Retained<Buehne>,
    zeigt: Cell<Option<Bild>>,
    /// Zeitpunkt, zu dem das Fenster erschien oder zu gehen begann.
    auftritt: Cell<Instant>,
    geht: Cell<bool>,
    zuletzt: Cell<Instant>,
    /// Mitte unten auf dem Bildschirm.
    ort: Cell<NSPoint>,
}

impl Hud {
    pub fn neu(mtm: MainThreadMarker) -> Self {
        let r = NSRect::new(NSPoint::ZERO, NSSize::new(116.0, HOCH));
        let stil = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let f = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(mtm), r, stil, NSBackingStoreType::Buffered, true);
        f.setLevel(NSFloatingWindowLevel);
        f.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary);
        f.setOpaque(false);
        f.setBackgroundColor(Some(&NSColor::clearColor()));
        f.setHasShadow(true);
        // Die Anzeige liegt nur darüber und nimmt nie Klicks oder den Fokus an sich.
        f.setIgnoresMouseEvents(true);
        // SAFETY: Das Fenster gehört uns bis zum Programmende.
        unsafe { f.setReleasedWhenClosed(false) };
        let buehne = Buehne::neu(mtm);
        buehne.setFrame(r);
        buehne.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        f.setContentView(Some(&grund(mtm, &buehne, r)));
        let jetzt = Instant::now();
        Self { fenster: f, buehne, zeigt: Cell::new(None), auftritt: Cell::new(jetzt), geht: Cell::new(false), zuletzt: Cell::new(jetzt), ort: Cell::new(NSPoint::ZERO) }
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
            if let Some(s) = NSScreen::mainScreen(self.fenster.mtm()) {
                let s = s.visibleFrame();
                self.ort.set(NSPoint::new(s.origin.x + s.size.width / 2.0, s.origin.y + UNTEN));
            }
            self.geht.set(false);
            self.auftritt.set(Instant::now());
            self.zuletzt.set(Instant::now());
            self.setzen();
            self.fenster.orderFrontRegardless();
        }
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
        let stueck = ton.map(|t| t.ende(JE_BALKEN + VERZUG * (BALKEN / 2)));
        let laut = |verzug: usize| {
            let s = stueck.as_deref().unwrap_or_default();
            let bis = s.len().saturating_sub(verzug * VERZUG);
            laut(&s[bis.saturating_sub(JE_BALKEN)..bis])
        };
        self.buehne.weiter(dt, laut);
        if self.geht.get() && self.auftritt.get().elapsed().as_secs_f64() > 0.2 {
            self.geht.set(false);
            self.fenster.orderOut(None);
            return false;
        }
        self.setzen();
        self.buehne.setNeedsDisplay(true);
        true
    }

    fn setzen(&self) {
        let a = self.buehne.ivars().borrow();
        let breite = a.bild().map_or(116.0, |b| b.breite);
        let (deckkraft, y) = bewegung::auftritt(self.auftritt.get().elapsed().as_secs_f64(), self.geht.get(), a.ruhig);
        drop(a);
        let o = self.ort.get();
        let soll = NSRect::new(NSPoint::new(o.x - breite / 2.0, o.y + y), NSSize::new(breite, HOCH));
        // Das Fenster nur anfassen, wenn sich etwas bewegt: Das ist der teure Teil.
        if self.fenster.frame() != soll {
            self.fenster.setFrame_display(soll, false);
        }
        if self.fenster.alphaValue() != deckkraft {
            self.fenster.setAlphaValue(deckkraft);
        }
    }

    /// Inhalt der Anzeige für die Prüfbilder, ohne sie auf den Bildschirm zu holen. Das Glas dahinter malt nur das System
    /// auf dem Bildschirm, deshalb steht hier eine schlichte Fläche.
    pub fn zum_pruefen(mtm: MainThreadMarker, b: Bild) -> Retained<NSView> {
        let buehne = Buehne::neu(mtm);
        buehne.wechseln(b);
        let mut breite = 0.0;
        for _ in 0..90 {
            breite = buehne.weiter(1.0 / 60.0, |v| 0.2 + 0.75 * (v as f64 * 1.3).cos().abs());
        }
        let g = NSBox::new(mtm);
        g.setBoxType(NSBoxType::Custom);
        g.setBorderWidth(1.0);
        g.setBorderColor(&NSColor::separatorColor());
        g.setCornerRadius(HOCH / 2.0);
        g.setFillColor(&NSColor::underPageBackgroundColor());
        let aussen = NSView::new(mtm);
        an(&aussen.widthAnchor().constraintEqualToConstant(116.0 + 48.0));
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

/// Glas ab macOS 26, davor das Material der Systemanzeigen.
fn grund(mtm: MainThreadMarker, inhalt: &NSView, r: NSRect) -> Retained<NSView> {
    if AnyClass::get(c"NSGlassEffectView").is_some() {
        let g = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), r);
        g.setCornerRadius(HOCH / 2.0);
        g.setContentView(Some(inhalt));
        return Retained::into_super(g);
    }
    let g = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), r);
    g.setMaterial(NSVisualEffectMaterial::HUDWindow);
    g.setState(NSVisualEffectState::Active);
    g.setWantsLayer(true);
    if let Some(l) = g.layer() {
        l.setCornerRadius(HOCH / 2.0);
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
