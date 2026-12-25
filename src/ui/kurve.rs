//! Werte der letzten Zeit als farbige Fläche, wie die kleinen Verläufe im Studio Monitor: der Pegel in Violett, die Leistung in ihrer Farbe.
use super::flaeche::Farbe;
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect};

const PUNKTE: usize = 60;

/// Ein Wert von 0 bis 1 je Zehntelsekunde, geglättet; fehlt vorn etwas, ist es dort still.
fn hoehen(ton: &[f32]) -> Vec<f64> {
    let je = 16_000 * 6 / PUNKTE;
    let mut roh: Vec<f64> = ton.rchunks(je).map(|b| (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt() as f64).collect();
    roh.resize(PUNKTE, 0.0);
    roh.reverse();
    let hoch = roh.iter().fold(0.02, |a: f64, b| a.max(*b));
    (0..PUNKTE).map(|i| {
        let n = &roh[i.saturating_sub(1)..(i + 2).min(PUNKTE)];
        n.iter().sum::<f64>() / n.len() as f64 / hoch
    }).collect()
}

define_class!(
    // SAFETY: Überschrieben wird nur das Zeichnen.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = (Vec<f64>, Farbe)]
    #[name = "VellumKurve"]
    pub struct Kurve;

    impl Kurve {
        #[unsafe(method(drawRect:))]
        fn zeichnen(&self, _: NSRect) {
            let (r, (h, farbe)) = (self.bounds().size, self.ivars());
            if h.len() < 2 {
                return;
            }
            let ort = |i: usize| NSPoint::new(r.width * i as f64 / (h.len() - 1) as f64, 1.0 + h[i] * (r.height - 3.0));
            let linie = NSBezierPath::bezierPath();
            linie.moveToPoint(ort(0));
            for i in 1..h.len() {
                let (a, b) = (ort(i - 1), ort(i));
                let m = (a.x + b.x) / 2.0;
                linie.curveToPoint_controlPoint1_controlPoint2(b, NSPoint::new(m, a.y), NSPoint::new(m, b.y));
            }
            let farbe = farbe.ns();
            let voll = NSBezierPath::bezierPath();
            voll.appendBezierPath(&linie);
            voll.lineToPoint(NSPoint::new(r.width, 0.0));
            voll.lineToPoint(NSPoint::new(0.0, 0.0));
            voll.closePath();
            if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &farbe.colorWithAlphaComponent(0.03), &farbe.colorWithAlphaComponent(0.4)) {
                g.drawInBezierPath_angle(&voll, 90.0);
            }
            farbe.setStroke();
            linie.setLineWidth(1.5);
            linie.stroke();
        }
    }

    unsafe impl NSObjectProtocol for Kurve {}
);

impl Kurve {
    pub fn neu(mtm: MainThreadMarker, ton: &[f32]) -> Retained<Self> {
        Self::aus(mtm, hoehen(ton), Farbe::Violett)
    }

    /// Aus fertigen Höhen von 0 bis 1.
    pub fn aus(mtm: MainThreadMarker, hoehen: Vec<f64>, farbe: Farbe) -> Retained<Self> {
        let v = Self::alloc(mtm).set_ivars((hoehen, farbe));
        // SAFETY: vorgesehener Initialisierer von NSView.
        let v: Retained<Self> = unsafe { msg_send![super(v), initWithFrame: NSRect::ZERO] };
        v.setTranslatesAutoresizingMaskIntoConstraints(false);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neueste_stelle_steht_rechts() {
        let mut ton = vec![0.0f32; 16_000];
        ton.extend(vec![0.5; 1600]);
        let h = hoehen(&ton);
        assert_eq!(h.len(), PUNKTE);
        assert!(h[PUNKTE - 1] > 0.4 && h[PUNKTE - 6] == 0.0 && h[0] == 0.0);
    }
}
