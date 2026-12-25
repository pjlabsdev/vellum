//! Die Seite „Pille“ führt vor, wie die Diktatanzeige aussieht: groß mit ihrem echten Glas über hellem und dunklem Grund, darunter
//! jede Animation in einer Kachel. Alles überdauert den Neuaufbau der Seite und bewegt sich nur, solange es zu sehen ist.
use super::bausteine::*;
use super::hud::{Bild, Pille, stimme};
use crate::einstellungen::{Einstellungen, Form, Groesse};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::{NSDictionary, NSObjectProtocol, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSTimer};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Instant;

/// Ein gedachtes Diktat: die Bilder mit ihrer Dauer in Sekunden. Danach beginnt es von vorn.
const FOLGE: [(Bild, f64); 3] = [(Bild::Hoert, 3.4), (Bild::Erkennt, 0.9), (Bild::Fertig, 1.5)];
const HOCH_GROSS: f64 = 150.0;
const HOCH_KACHEL: f64 = 64.0;

define_class!(
    // SAFETY: Überschrieben wird nur das Zeichnen.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VellumPapier"]
    struct Papier;

    impl Papier {
        #[unsafe(method(drawRect:))]
        fn zeichnen(&self, _: NSRect) {
            papier(self.bounds());
        }
    }

    unsafe impl NSObjectProtocol for Papier {}
);

/// Links eine helle, rechts eine dunkle Seite mit Text: Erst darüber sieht man, wie klar das Glas ist.
fn papier(r: NSRect) {
    let grau = |w: f64| NSColor::colorWithSRGBRed_green_blue_alpha(w, w, w, 1.0);
    NSGraphicsContext::saveGraphicsState_class();
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, 14.0, 14.0).addClip();
    let halb = r.size.width / 2.0;
    for (x, grund, schrift) in [(0.0, grau(1.0), grau(0.25)), (halb, grau(0.12), grau(0.8))] {
        let seite = NSRect::new(NSPoint::new(x, 0.0), NSSize::new(halb, r.size.height));
        grund.setFill();
        NSBezierPath::fillRect(seite);
        let art = Schrift::Koerper.ns();
        // SAFETY: Schlüssel und Werte passen zusammen.
        let wie = unsafe { NSDictionary::from_slices(&[NSForegroundColorAttributeName, NSFontAttributeName], &[schrift.as_ref(), art.as_ref()]) };
        // Ganze Zeilen, sonst ragt unten der Rest einer angeschnittenen heraus.
        let zeile = art.ascender() - art.descender() + art.leading();
        let hoch = ((r.size.height - 24.0) / zeile.ceil()).floor() * zeile.ceil();
        let innen = NSRect::new(NSPoint::new(x + 16.0, (r.size.height - hoch) / 2.0), NSSize::new(halb - 32.0, hoch));
        // SAFETY: wie oben.
        unsafe { ns(&"So liegt die Pille über deinem Text. Je weiter der Regler rechts steht, desto weniger scheint davon durch. ".repeat(3)).drawInRect_withAttributes(innen, Some(&wie)) };
    }
    NSGraphicsContext::restoreGraphicsState_class();
}

/// Eine Pille mit ihrem Platz auf der Seite und ihrer Stelle in der Folge.
struct Lauf {
    platz: Retained<NSView>,
    pille: Pille,
    bild: usize,
    seit: f64,
}

impl Lauf {
    fn neu(platz: Retained<NSView>, pille: Pille) -> Self {
        platz.addSubview(pille.ansicht());
        let mut l = Self { platz, pille, bild: 0, seit: 0.0 };
        l.pille.wechseln(FOLGE[0].0);
        // Mitten im Satz beginnen, damit vom ersten Augenblick an etwas zu sehen ist.
        (0..60).for_each(|_| l.weiter(1.0 / 60.0));
        l
    }

    fn weiter(&mut self, dt: f64) {
        self.seit += dt;
        if self.seit >= FOLGE[self.bild].1 {
            (self.bild, self.seit) = ((self.bild + 1) % FOLGE.len(), 0.0);
            self.pille.wechseln(FOLGE[self.bild].0);
        }
        let laut = if self.bild == 0 { stimme(self.seit) } else { 0.0 };
        let r = self.platz.bounds().size;
        self.pille.weiter(dt, laut, NSPoint::new(r.width / 2.0, r.height / 2.0));
    }
}

struct Daten {
    gross: RefCell<Lauf>,
    klein: RefCell<Vec<Lauf>>,
    /// Sind die kleinen im nächsten Bild an der Reihe, und wie lange stehen sie schon.
    klein_dran: Cell<bool>,
    klein_seit: Cell<f64>,
    /// Form, Mattheit und Größe der großen Pille.
    wie: Cell<(Form, u8, Groesse)>,
    zuletzt: Cell<Instant>,
    takt: Cell<bool>,
}

impl Daten {
    /// Ein Bild weiter. `false`, wenn die Seite nicht mehr da ist.
    fn takt(&self) -> bool {
        let dt = self.zuletzt.replace(Instant::now()).elapsed().as_secs_f64().min(0.1);
        let Some(f) = self.gross.borrow().platz.window() else { return false };
        // Verdeckt oder im Dock kostet sie nichts.
        if f.occlusionState().contains(NSWindowOcclusionState::Visible) {
            self.gross.borrow_mut().weiter(dt);
            // Den kleinen genügt jedes zweite Bild, das spart fast die halbe Arbeit.
            let seit = self.klein_seit.get() + dt;
            let dran = self.klein_dran.replace(!self.klein_dran.get());
            self.klein_seit.set(if dran { 0.0 } else { seit });
            if dran {
                self.klein.borrow_mut().iter_mut().for_each(|l| l.weiter(seit));
            }
        }
        true
    }
}

pub struct Schau {
    mtm: MainThreadMarker,
    daten: RefCell<Option<Rc<Daten>>>,
}

impl Schau {
    pub fn neu(mtm: MainThreadMarker) -> Self {
        Self { mtm, daten: RefCell::default() }
    }

    fn daten(&self, e: &Einstellungen) -> Rc<Daten> {
        self.daten.borrow_mut().get_or_insert_with(|| Rc::new(Daten::neu(self.mtm, (e.form, e.frost, e.groesse)))).clone()
    }

    /// Die große Pille und je Animation eine kleine, in der Reihenfolge von `Form::ALLE`. Von jetzt an bewegen sie sich.
    pub fn zeigen(&self, e: &Einstellungen) -> (Retained<NSView>, Vec<Retained<NSView>>) {
        let d = self.daten(e);
        self.einrichten(e.form, e.frost, e.groesse);
        if !d.takt.replace(true) {
            d.zuletzt.set(Instant::now());
            let da = Rc::downgrade(&d);
            let block = RcBlock::new(move |t: NonNull<NSTimer>| {
                let d = da.upgrade();
                if d.as_ref().is_none_or(|d| !d.takt()) {
                    d.inspect(|d| d.takt.set(false));
                    // SAFETY: AppKit übergibt den laufenden Zeitgeber.
                    unsafe { t.as_ref() }.invalidate();
                }
            });
            // SAFETY: Zeitgeber und Block laufen auf dem Hauptfaden; die Betriebsart ist eine Konstante von Foundation. Sie gilt auch,
            // während der Regler gezogen wird.
            unsafe {
                let t = NSTimer::timerWithTimeInterval_repeats_block(1.0 / 60.0, true, &block);
                NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes);
            }
        }
        (d.gross.borrow().platz.clone(), d.klein.borrow().iter().map(|l| l.platz.clone()).collect())
    }

    /// Mattheit der großen Pille, sofort und ohne die Seite neu zu bauen.
    pub fn frost(&self, frost: u8) {
        if let Some(d) = &*self.daten.borrow() {
            let (form, _, groesse) = d.wie.get();
            d.wie.set((form, frost, groesse));
            d.gross.borrow().pille.frost(frost);
        }
    }

    fn einrichten(&self, form: Form, frost: u8, groesse: Groesse) {
        let Some(d) = self.daten.borrow().clone() else { return };
        let (alt, _, gross) = d.wie.get();
        if (alt, gross) == (form, groesse) {
            return self.frost(frost);
        }
        d.wie.set((form, frost, groesse));
        let platz = d.gross.borrow().platz.clone();
        d.gross.borrow().pille.ansicht().removeFromSuperview();
        d.gross.replace(Lauf::neu(platz, Pille::neu(self.mtm, form, frost, groesse.mass())));
    }

    /// Nach dem Schließen des Fensters bleibt nichts übrig.
    pub fn leeren(&self) {
        self.daten.take();
    }
}

impl Daten {
    fn neu(mtm: MainThreadMarker, wie: (Form, u8, Groesse)) -> Self {
        // SAFETY: gewöhnliches `init`.
        let papier: Retained<Papier> = unsafe { msg_send![Papier::alloc(mtm), init] };
        let platz = |v: Retained<NSView>, hoch: f64, breit: f64| {
            v.setTranslatesAutoresizingMaskIntoConstraints(false);
            v.setFrameSize(NSSize::new(breit, hoch));
            hoehe(&v, hoch);
            // Vorgelesen werden die Knöpfe, nicht die Bewegung.
            v.setAccessibilityElement(false);
            v
        };
        let gross = Lauf::neu(platz(Retained::into_super(papier), HOCH_GROSS, super::seiten::SPALTE), Pille::neu(mtm, wie.0, wie.1, wie.2.mass()));
        let klein = Form::ALLE.map(|f| {
            let mass = 0.75;
            Lauf::neu(platz(NSView::new(mtm), HOCH_KACHEL, f.breit() * mass), Pille::ohne_glas(mtm, f, mass))
        });
        Self { gross: RefCell::new(gross), klein: RefCell::new(klein.into()), klein_dran: Cell::new(true), klein_seit: Cell::new(0.0), wie: Cell::new(wie), zuletzt: Cell::new(Instant::now()), takt: Cell::new(false) }
    }
}
