//! Seitenleiste des Hauptfensters als Liste von macOS: Pfeiltasten, Auswahlfarbe und die Symbolgröße aus den Systemeinstellungen kommen
//! damit von selbst.
use super::bausteine::*;
use super::{Aktion, Seite, Stand, Tun, seiten};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::{NSIndexSet, NSNotification, NSObjectProtocol};
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy)]
enum Zeile {
    Gruppe(&'static str),
    Seite(usize),
}

fn zeilen() -> Vec<Zeile> {
    let mut ab = 0;
    seiten::GRUPPEN.iter().flat_map(|&(name, n)| {
        ab += n;
        std::iter::once(Zeile::Gruppe(name)).chain((ab - n..ab).map(Zeile::Seite))
    }).collect()
}

struct Daten {
    zeilen: Vec<Zeile>,
    offen: Cell<[usize; seiten::ALLE.len()]>,
    tun: RefCell<Option<Tun>>,
    /// Die Auswahl kommt gerade vom Programm, nicht von Hand.
    selbst: Cell<bool>,
}

define_class!(
    // SAFETY: NSObject stellt keine Bedingungen an Unterklassen.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Daten]
    #[name = "VellumLeiste"]
    struct Quelle;

    unsafe impl NSObjectProtocol for Quelle {}
    unsafe impl NSControlTextEditingDelegate for Quelle {}

    unsafe impl NSTableViewDataSource for Quelle {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn anzahl(&self, _: &NSTableView) -> isize {
            self.ivars().zeilen.len() as isize
        }
    }

    unsafe impl NSTableViewDelegate for Quelle {
        #[unsafe(method(tableView:isGroupRow:))]
        fn gruppe(&self, _: &NSTableView, i: isize) -> bool {
            matches!(self.ivars().zeilen[i as usize], Zeile::Gruppe(_))
        }

        #[unsafe(method(tableView:shouldSelectRow:))]
        fn waehlbar(&self, _: &NSTableView, i: isize) -> bool {
            matches!(self.ivars().zeilen[i as usize], Zeile::Seite(_))
        }

        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn ansicht(&self, _: &NSTableView, _: Option<&NSTableColumn>, i: isize) -> Option<Retained<NSView>> {
            Some(self.zelle(self.ivars().zeilen[i as usize]))
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn gewaehlt(&self, n: &NSNotification) {
            let d = self.ivars();
            if d.selbst.get() {
                return;
            }
            let zeile = n.object().and_then(|o: Retained<AnyObject>| o.downcast::<NSTableView>().ok()).map_or(-1, |t| t.selectedRow());
            let tun = d.tun.borrow().clone();
            if let (Some(Zeile::Seite(i)), Some(tun)) = (usize::try_from(zeile).ok().and_then(|z| d.zeilen.get(z)), tun) {
                tun(Aktion::Seite(seiten::ALLE[*i].0));
            }
        }
    }
);

impl Quelle {
    fn zelle(&self, z: Zeile) -> Retained<NSView> {
        let mtm = self.mtm();
        let c = NSTableCellView::new(mtm);
        let (name, bild, offen) = match z {
            Zeile::Gruppe(name) => (name, None, 0),
            Zeile::Seite(i) => (seiten::ALLE[i].1, Some(seiten::ALLE[i].2), self.ivars().offen.get()[i]),
        };
        let t = NSTextField::labelWithString(&ns(name), mtm);
        t.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        t.setTranslatesAutoresizingMaskIntoConstraints(false);
        c.addSubview(&t);
        an(&t.centerYAnchor().constraintEqualToAnchor(&c.centerYAnchor()));
        // SAFETY: Beide Teile liegen in der Zelle und leben so lange wie sie.
        unsafe { c.setTextField(Some(&t)) };
        if let Some(sym) = bild {
            let b = NSImageView::new(mtm);
            b.setImage(NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(sym), None).as_deref());
            b.setTranslatesAutoresizingMaskIntoConstraints(false);
            c.addSubview(&b);
            breite(&b, 20.0);
            an(&b.leadingAnchor().constraintEqualToAnchor_constant(&c.leadingAnchor(), 2.0));
            an(&b.centerYAnchor().constraintEqualToAnchor(&c.centerYAnchor()));
            an(&t.leadingAnchor().constraintEqualToAnchor_constant(&b.trailingAnchor(), 6.0));
            // SAFETY: wie oben.
            unsafe { c.setImageView(Some(&b)) };
        } else {
            an(&t.leadingAnchor().constraintEqualToAnchor_constant(&c.leadingAnchor(), 2.0));
        }
        if offen > 0 {
            let z = text(mtm, &offen.to_string(), Schrift::Unterzeile, true);
            z.setTranslatesAutoresizingMaskIntoConstraints(false);
            z.setAccessibilityLabel(Some(&ns(&format!("{offen} offen"))));
            c.addSubview(&z);
            an(&z.trailingAnchor().constraintEqualToAnchor_constant(&c.trailingAnchor(), -4.0));
            an(&z.centerYAnchor().constraintEqualToAnchor(&c.centerYAnchor()));
        }
        Retained::into_super(c)
    }
}

pub struct Leiste {
    pub ansicht: Retained<NSView>,
    tabelle: Retained<NSTableView>,
    fassung: Retained<NSTextField>,
    quelle: Retained<Quelle>,
}

impl Leiste {
    pub fn neu(mtm: MainThreadMarker) -> Self {
        let q = Quelle::alloc(mtm).set_ivars(Daten { zeilen: zeilen(), offen: Cell::default(), tun: RefCell::default(), selbst: Cell::new(false) });
        // SAFETY: gewöhnliches `init`.
        let quelle: Retained<Quelle> = unsafe { msg_send![super(q), init] };
        let tabelle = NSTableView::new(mtm);
        let spalte = NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), &ns("seite"));
        spalte.setResizingMask(NSTableColumnResizingOptions::AutoresizingMask);
        tabelle.addTableColumn(&spalte);
        tabelle.setHeaderView(None);
        tabelle.setStyle(NSTableViewStyle::SourceList);
        tabelle.setRowSizeStyle(NSTableViewRowSizeStyle::Default);
        tabelle.setFloatsGroupRows(false);
        tabelle.setAllowsEmptySelection(false);
        tabelle.setAllowsMultipleSelection(false);
        tabelle.setAccessibilityLabel(Some(&ns("Seiten")));
        // SAFETY: Die Liste hält beide nur schwach, `quelle` lebt mit ihr in `Leiste`.
        unsafe {
            tabelle.setDataSource(Some(ProtocolObject::from_ref(&*quelle)));
            tabelle.setDelegate(Some(ProtocolObject::from_ref(&*quelle)));
        }
        let rollen = NSScrollView::new(mtm);
        rollen.setDrawsBackground(false);
        rollen.setHasVerticalScroller(true);
        rollen.setAutohidesScrollers(true);
        rollen.setDocumentView(Some(&tabelle));
        let fassung = text(mtm, "", Schrift::Klein, true);
        let ansicht = NSView::new(mtm);
        for v in [&**rollen, &***fassung] {
            v.setTranslatesAutoresizingMaskIntoConstraints(false);
            ansicht.addSubview(v);
        }
        an(&rollen.topAnchor().constraintEqualToAnchor(&ansicht.topAnchor()));
        an(&rollen.leadingAnchor().constraintEqualToAnchor(&ansicht.leadingAnchor()));
        an(&rollen.trailingAnchor().constraintEqualToAnchor(&ansicht.trailingAnchor()));
        an(&rollen.bottomAnchor().constraintEqualToAnchor_constant(&fassung.topAnchor(), -8.0));
        an(&fassung.leadingAnchor().constraintEqualToAnchor_constant(&ansicht.leadingAnchor(), 18.0));
        an(&fassung.trailingAnchor().constraintEqualToAnchor_constant(&ansicht.trailingAnchor(), -10.0));
        an(&fassung.bottomAnchor().constraintEqualToAnchor_constant(&ansicht.bottomAnchor(), -12.0));
        Self { ansicht, tabelle, fassung, quelle }
    }

    pub fn zeigen(&self, s: &Stand, tun: &Tun) {
        let d = self.quelle.ivars();
        d.tun.borrow_mut().get_or_insert_with(|| tun.clone());
        self.fassung.setStringValue(&ns(&format!("Vellum {}", s.fassung)));
        d.selbst.set(true);
        let offen = seiten::ALLE.map(|a| seiten::offen(s, a.0));
        if d.offen.replace(offen) != offen || self.tabelle.numberOfRows() == 0 {
            self.tabelle.reloadData();
        }
        if let Some(i) = d.zeilen.iter().position(|z| matches!(z, Zeile::Seite(i) if seiten::ALLE[*i].0 == s.seite))
            && self.tabelle.selectedRow() != i as isize
        {
            self.tabelle.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(i), false);
        }
        d.selbst.set(false);
    }

    /// Damit die Pfeiltasten gleich gelten, wie in den Systemeinstellungen.
    pub fn liste(&self) -> &NSTableView {
        &self.tabelle
    }
}

/// Besuchte Seiten für „Zurück“ und „Vorwärts“.
#[derive(Default)]
pub struct Besucht {
    seiten: Vec<Seite>,
    ort: usize,
}

impl Besucht {
    /// Eine neue Seite verwirft, was „vorwärts“ lag.
    pub fn besuchen(&mut self, seite: Seite) {
        if self.seiten.get(self.ort) != Some(&seite) {
            self.seiten.truncate(self.ort + 1);
            self.seiten.push(seite);
            self.ort = self.seiten.len() - 1;
        }
    }

    /// Ob es zurück und ob es vorwärts geht.
    pub fn geht(&self) -> (bool, bool) {
        (self.ort > 0, self.ort + 1 < self.seiten.len())
    }

    pub fn blaettern(&mut self, vor: bool) -> Option<Seite> {
        let (zurueck, weiter) = self.geht();
        if !(if vor { weiter } else { zurueck }) {
            return None;
        }
        self.ort = if vor { self.ort + 1 } else { self.ort - 1 };
        self.seiten.get(self.ort).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zurueck_und_vor_wie_im_browser() {
        let mut b = Besucht::default();
        assert_eq!(b.blaettern(false), None);
        for s in [Seite::Uebersicht, Seite::Diktat, Seite::Diktat, Seite::Modelle] {
            b.besuchen(s);
        }
        assert_eq!(b.geht(), (true, false));
        assert_eq!(b.blaettern(false), Some(Seite::Diktat));
        b.besuchen(Seite::Diktat);
        assert_eq!(b.geht(), (true, true));
        assert_eq!(b.blaettern(true), Some(Seite::Modelle));
        b.blaettern(false);
        b.besuchen(Seite::Verlauf);
        assert_eq!(b.geht(), (true, false));
        assert_eq!((b.blaettern(false), b.blaettern(false), b.blaettern(false)), (Some(Seite::Diktat), Some(Seite::Uebersicht), None));
    }

    #[test]
    fn jede_seite_steht_genau_einmal_in_der_leiste() {
        assert_eq!(zeilen().iter().filter(|z| matches!(z, Zeile::Seite(_))).count(), seiten::ALLE.len());
    }
}
