//! `vellum-validate glas ORDNER`: die Diktatanzeige mit ihrem echten Glas, matt und durchsichtig, über Weiß, Dunkel und einem bunten Verlauf.
//! Aufgenommen werden nur die eigenen Fenster, das geht ohne Freigabe.
use super::bausteine::ns;
use super::hud::{Bild, Hud};
use crate::einstellungen::{Glas, Groesse};
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_core_foundation::{CFArray, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGWindowImageOption;
use objc2_foundation::{NSDate, NSDictionary, NSObjectProtocol, NSPoint, NSRect, NSRunLoop, NSSize};
use std::path::Path;

const BREITE: f64 = 760.0;
const REIHE: f64 = 110.0;
const REIHEN: usize = 3;

define_class!(
    // SAFETY: Überschrieben wird nur das Zeichnen.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VellumUntergrund"]
    struct Untergrund;

    impl Untergrund {
        #[unsafe(method(drawRect:))]
        fn zeichnen(&self, _: NSRect) {
            let farbe = |r: f64, g: f64, b: f64| NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0);
            let reihe = |i: usize| NSRect::new(NSPoint::new(0.0, REIHE * i as f64), NSSize::new(BREITE, REIHE));
            NSColor::whiteColor().setFill();
            NSRectFill(reihe(2));
            farbe(0.11, 0.11, 0.12).setFill();
            NSRectFill(reihe(1));
            let bunt = [farbe(0.98, 0.45, 0.20), farbe(0.95, 0.20, 0.50), farbe(0.15, 0.45, 0.95), farbe(0.10, 0.75, 0.50), farbe(1.0, 0.85, 0.20)];
            if let Some(g) = NSGradient::initWithColors(NSGradient::alloc(), &objc2_foundation::NSArray::from_retained_slice(&bunt)) {
                g.drawInRect_angle(reihe(0), 12.0);
            }
            // Text unter jeder Anzeige: Er darf nicht störend durchscheinen.
            for (i, f) in [farbe(1.0, 1.0, 1.0), farbe(0.9, 0.9, 0.9), farbe(0.1, 0.1, 0.1)].iter().enumerate() {
                for s in 0..4 {
                    for z in 0..5 {
                        // SAFETY: Schlüssel und Werte passen zusammen.
                        let wie = unsafe { NSDictionary::from_retained_objects(&[NSForegroundColorAttributeName], &[Retained::into_super(Retained::into_super(f.clone()))]) };
                        let o = NSPoint::new(12.0 + 185.0 * s as f64, REIHE * i as f64 + 6.0 + 20.0 * z as f64);
                        // SAFETY: wie oben.
                        unsafe { ns("Der Text darunter").drawAtPoint_withAttributes(o, Some(&wie)) };
                    }
                }
            }
        }
    }

    unsafe impl NSObjectProtocol for Untergrund {}
);

pub fn aufnehmen(ordner: &Path) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("nur auf dem Hauptfaden")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    std::fs::create_dir_all(ordner).map_err(|e| e.to_string())?;
    let warten = |s: f64| NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(s));
    let schirm = NSScreen::mainScreen(mtm).ok_or("kein Bildschirm")?.visibleFrame();
    let r = NSRect::new(NSPoint::new(schirm.origin.x + 40.0, schirm.origin.y + 40.0), NSSize::new(BREITE, REIHE * REIHEN as f64));
    const ZUSTAENDE: [(Bild, Groesse); 4] = [(Bild::Hoert, Groesse::Mittel), (Bild::Erkennt, Groesse::Mittel), (Bild::Fertig, Groesse::Mittel), (Bild::Hinweis, Groesse::Mittel)];
    const GROESSEN: [(Bild, Groesse); 4] = [(Bild::Hoert, Groesse::Klein), (Bild::Hoert, Groesse::Mittel), (Bild::Hoert, Groesse::Gross), (Bild::Fertig, Groesse::Gross)];
    for (glas, reihe, name) in [(Glas::Milch, ZUSTAENDE, "glas-milch.png"), (Glas::Klar, ZUSTAENDE, "glas-klar.png"), (Glas::Milch, GROESSEN, "groessen-milch.png"), (Glas::Klar, GROESSEN, "groessen-klar.png")] {
        let unten = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(mtm), r, NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel, NSBackingStoreType::Buffered, false);
        // SAFETY: Das Fenster gehört uns; vorgesehener Initialisierer von NSView.
        let v: Retained<Untergrund> = unsafe {
            unten.setReleasedWhenClosed(false);
            msg_send![super(Untergrund::alloc(mtm).set_ivars(())), initWithFrame: NSRect::new(NSPoint::ZERO, r.size)]
        };
        unten.setContentView(Some(&v));
        unten.setIgnoresMouseEvents(true);
        let mut fenster = vec![unten];
        for i in 0..REIHEN {
            for (s, (b, groesse)) in reihe.into_iter().enumerate() {
                fenster.push(Hud::zur_probe(mtm, b, glas, groesse, NSPoint::new(r.origin.x + 120.0 + 180.0 * s as f64, r.origin.y + REIHE * (i as f64 + 0.5))));
            }
        }
        // Hinter allen anderen Fenstern, damit die Probe niemanden bei der Arbeit stört.
        for f in &fenster {
            f.setLevel(NSNormalWindowLevel - 1);
            f.orderFrontRegardless();
        }
        warten(0.8);
        let ids: Vec<*const std::ffi::c_void> = fenster.iter().rev().map(|f| f.windowNumber() as usize as *const _).collect();
        // SAFETY: Fensternummern statt Zeigern, darum ohne Rückrufe; so verlangt es CGWindowListCreateImageFromArray.
        let liste = unsafe { CFArray::new(None, ids.as_ptr().cast_mut(), ids.len() as isize, std::ptr::null()) }.ok_or("keine Liste")?;
        let ganz = CGRect::new(CGPoint::new(f64::INFINITY, f64::INFINITY), CGSize::new(0.0, 0.0));
        // SAFETY: Die Liste enthält nur eigene Fensternummern.
        #[allow(deprecated)]
        let bild = unsafe { objc2_core_graphics::CGWindowListCreateImageFromArray(ganz, &liste, CGWindowImageOption::BestResolution) }.ok_or("kein Bild")?;
        let b = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &bild);
        // SAFETY: leere Eigenschaften sind erlaubt.
        let png = unsafe { b.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }.ok_or("kein PNG")?;
        std::fs::write(ordner.join(name), png.to_vec()).map_err(|e| e.to_string())?;
        for f in &fenster {
            f.orderOut(None);
        }
    }
    Ok(())
}
