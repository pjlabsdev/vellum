//! Das Hauptfenster: Seitenleiste, Werkzeugleiste mit Suche und rechts die gewählte Seite. Es entsteht erst beim ersten Öffnen.
use super::bausteine::*;
use super::leiste::{Besucht, Leiste};
use super::seiten::{self, Felder, SPALTE};
use super::{Aktion, Seite, Stand, Tun};
use crate::einstellungen::Einstellungen;
use crate::mac::diktat::Zustand;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSNotification, NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};

const LEISTE: f64 = 220.0;
/// Platz links und rechts neben der Spalte.
const RAND: f64 = 20.0;
/// Wie die Systemeinstellungen lässt sich das Fenster nur in der Höhe ziehen, auch mit dem grünen Knopf.
const GROESSE: NSSize = NSSize::new(LEISTE + SPALTE + 2.0 * RAND, 680.0);
/// So niedrig werden auch die Systemeinstellungen.
const NIEDRIGSTENS: f64 = 470.0;

define_class!(
    // SAFETY: Es wird nur die Zeichenrichtung geändert.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "VellumBlatt"]
    struct Blatt;

    impl Blatt {
        /// Von oben nach unten, damit langer Inhalt oben beginnt.
        #[unsafe(method(isFlipped))]
        fn von_oben(&self) -> bool {
            true
        }
    }

    unsafe impl NSObjectProtocol for Blatt {}
);

struct WaechterDaten {
    blaettern: Retained<NSToolbarItemGroup>,
    suche: Retained<NSSearchToolbarItem>,
    zu: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSObject stellt keine Bedingungen an Unterklassen.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = WaechterDaten]
    #[name = "VellumFensterwaechter"]
    struct Waechter;

    unsafe impl NSObjectProtocol for Waechter {}

    unsafe impl NSWindowDelegate for Waechter {
        #[unsafe(method(windowWillClose:))]
        fn schliesst(&self, _: &NSNotification) {
            (self.ivars().zu)();
        }
    }

    unsafe impl NSToolbarDelegate for Waechter {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn stueck(&self, _: &NSToolbar, name: &NSToolbarItemIdentifier, _: bool) -> Option<Retained<NSToolbarItem>> {
            let (b, s) = (&self.ivars().blaettern, &self.ivars().suche);
            if *b.itemIdentifier() == *name {
                Some(Retained::into_super(b.clone()))
            } else {
                (*s.itemIdentifier() == *name).then(|| Retained::into_super(s.clone()))
            }
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn vorgabe(&self, _: &NSToolbar) -> Retained<NSArray<NSToolbarItemIdentifier>> {
            self.stuecke()
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn erlaubt(&self, _: &NSToolbar) -> Retained<NSArray<NSToolbarItemIdentifier>> {
            self.stuecke()
        }
    }
);

impl Waechter {
    fn stuecke(&self) -> Retained<NSArray<NSToolbarItemIdentifier>> {
        // SAFETY: Konstanten von AppKit.
        let (trenner, luft) = unsafe { (NSToolbarSidebarTrackingSeparatorItemIdentifier, NSToolbarFlexibleSpaceItemIdentifier) };
        NSArray::from_slice(&[trenner, &self.ivars().blaettern.itemIdentifier(), luft, &self.ivars().suche.itemIdentifier()])
    }
}

pub struct Fenster {
    mtm: MainThreadMarker,
    pub fenster: Retained<NSWindow>,
    pub leiste: Leiste,
    blaettern: Retained<NSToolbarItemGroup>,
    besucht: RefCell<Besucht>,
    blatt: Retained<Blatt>,
    rollen: Retained<NSScrollView>,
    suche: Retained<NSSearchToolbarItem>,
    felder: Felder,
    _waechter: Retained<Waechter>,
    _fest: Halter,
    halter: RefCell<Halter>,
    /// Seite und Prüfwert dessen, was gerade zu sehen ist.
    zeigt: Cell<Option<(Seite, u64)>>,
    /// Ob oben auf der Seite schon eine Meldung steht.
    meldet: Cell<bool>,
}

fn blatt(mtm: MainThreadMarker) -> Retained<Blatt> {
    // SAFETY: gewöhnliches `init`.
    unsafe { msg_send![Blatt::alloc(mtm), init] }
}

/// Ändert sich dieser Wert nicht, bleibt die Seite stehen, wie sie ist: samt Auswahl, Rollstand und offenen Menüs.
/// Es ist nur ein Prüfwert, damit kein diktierter Text liegen bleibt.
///
/// Jedes Feld steht einzeln da: Kommt ein neues dazu, übersetzt das hier nicht mehr, bis entschieden ist, ob es zu sehen ist. Einmal
/// fehlte der Stand des Updates, und die Suche danach lief, ohne dass sich auf der Seite etwas rührte.
fn pruefwert(s: &Stand) -> u64 {
    let Stand { seite, fassung, suche, eintraege, lage: l, e, aktiv, kombination, nimmt_kombination_auf, mikrofon, bedienungshilfen, anmeldung, laedt_modell, genaues_modell, laedt_genaues_modell, proben, modelle, update, nachgesehen, geloescht, meldung } = s;
    let mut h = DefaultHasher::new();
    // Den Glasregler stellt die Hand, und die Pille daneben folgt von selbst. Neu gebaut verlöre er Maus und Tastatur.
    let e = Einstellungen { frost: 0, ..e.clone() };
    format!("{:?}", (fassung, &e, aktiv, kombination, nimmt_kombination_auf, mikrofon, bedienungshilfen, anmeldung)).hash(&mut h);
    format!("{:?}", (laedt_modell, genaues_modell, laedt_genaues_modell, meldung)).hash(&mut h);
    match seite {
        Seite::Uebersicht => format!("{:?}", (l.zustand, &l.text, &l.ziel, &l.hinweis, l.nicht_eingefuegt, l.erkennung_ms, update)).hash(&mut h),
        Seite::Verlauf => format!("{:?}", (suche, eintraege, geloescht)).hash(&mut h),
        Seite::Leistung => format!("{:?}", (proben, modelle, l.bilanz)).hash(&mut h),
        Seite::Modelle => (l.zustand == Zustand::OhneModell).hash(&mut h),
        Seite::Allgemein => format!("{:?}", (update, nachgesehen)).hash(&mut h),
        Seite::Woerterbuch => format!("{geloescht:?}").hash(&mut h),
        Seite::Diktat | Seite::Pille => {}
    }
    h.finish()
}

impl Fenster {
    /// `zu` läuft, wenn das Fenster geschlossen wird.
    pub fn neu(mtm: MainThreadMarker, tun: &Tun, zu: impl Fn() + 'static) -> Self {
        let stil = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable | NSWindowStyleMask::FullSizeContentView;
        // SAFETY: Das Fenster gehört uns und gibt sich beim Schließen nicht selbst frei.
        let fenster = unsafe {
            let f = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), NSRect::new(NSPoint::ZERO, GROESSE), stil, NSBackingStoreType::Buffered, true);
            f.setReleasedWhenClosed(false);
            f
        };

        let suche = NSSearchToolbarItem::initWithItemIdentifier(NSSearchToolbarItem::alloc(mtm), &ns("suche"));
        suche.setPreferredWidthForSearchField(200.0);
        let feld = suche.searchField();
        feld.setPlaceholderString(Some(&ns("Diktate durchsuchen")));
        // Was hier gesucht wird, merkt sich macOS sonst in den Einstellungen des Programms.
        feld.setMaximumRecents(0);
        let fest = Halter::default();
        let (t, da) = (tun.clone(), feld.clone());
        fest.verbinden(&feld, move |_| t(Aktion::Suche(da.stringValue().to_string())));

        // Zwei einzelne Knöpfe in einer Gruppe: So stehen sie auf einem gemeinsamen Glas ohne Strich dazwischen.
        let pfeile = [("chevron.left", "Zurück", Aktion::Zurueck), ("chevron.right", "Vorwärts", Aktion::Vor)].map(|(bild, name, a)| {
            let k = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), &ns(name));
            k.setImage(NSImage::imageWithSystemSymbolName_accessibilityDescription(&ns(bild), Some(&ns(name))).as_deref());
            k.setLabel(&ns(name));
            k.setToolTip(Some(&ns(name)));
            k.setBordered(true);
            k.setAutovalidates(false);
            let t = tun.clone();
            // SAFETY: `los:` nimmt den Absender entgegen, das Ziel hält `fest`.
            unsafe {
                k.setTarget(Some(&fest.ziel(mtm, move |_| t(a.clone()))));
                k.setAction(Some(sel!(los:)));
            }
            k
        });
        let blaettern = NSToolbarItemGroup::initWithItemIdentifier(NSToolbarItemGroup::alloc(mtm), &ns("blaettern"));
        blaettern.setSubitems(&NSArray::from_retained_slice(&pfeile));
        blaettern.setNavigational(true);
        blaettern.setAutovalidates(false);

        let w = Waechter::alloc(mtm).set_ivars(WaechterDaten { blaettern: blaettern.clone(), suche: suche.clone(), zu: Box::new(zu) });
        // SAFETY: gewöhnliches `init`.
        let waechter: Retained<Waechter> = unsafe { msg_send![super(w), init] };
        let werkzeuge = NSToolbar::initWithIdentifier(NSToolbar::alloc(mtm), &ns("haupt"));
        werkzeuge.setDelegate(Some(ProtocolObject::from_ref(&*waechter)));
        werkzeuge.setAllowsUserCustomization(false);
        werkzeuge.setDisplayMode(NSToolbarDisplayMode::IconOnly);

        let leiste = Leiste::neu(mtm, tun);
        let rechts = blatt(mtm);
        rechts.setTranslatesAutoresizingMaskIntoConstraints(false);
        let rollen = NSScrollView::new(mtm);
        rollen.setHasVerticalScroller(true);
        rollen.setDrawsBackground(false);
        rollen.setDocumentView(Some(&rechts));
        let sicht = rollen.contentView();
        an(&rechts.topAnchor().constraintEqualToAnchor(&sicht.topAnchor()));
        an(&rechts.leadingAnchor().constraintEqualToAnchor(&sicht.leadingAnchor()));
        an(&rechts.widthAnchor().constraintEqualToAnchor(&sicht.widthAnchor()));

        let (links_c, rechts_c) = (NSViewController::new(mtm), NSViewController::new(mtm));
        links_c.setView(&leiste.ansicht);
        rechts_c.setView(&rollen);
        let teilung = NSSplitViewController::new(mtm);
        let links = NSSplitViewItem::sidebarWithViewController(&links_c);
        links.setMinimumThickness(LEISTE);
        links.setMaximumThickness(LEISTE);
        links.setCanCollapse(false);
        let inhalt = NSSplitViewItem::splitViewItemWithViewController(&rechts_c);
        inhalt.setMinimumThickness(SPALTE + 2.0 * RAND);
        teilung.addSplitViewItem(&links);
        teilung.addSplitViewItem(&inhalt);

        fenster.setContentViewController(Some(&teilung));
        fenster.setToolbar(Some(&werkzeuge));
        fenster.setToolbarStyle(NSWindowToolbarStyle::Unified);
        fenster.setContentMinSize(NSSize::new(GROESSE.width, NIEDRIGSTENS));
        fenster.setContentMaxSize(NSSize::new(GROESSE.width, f64::from(f32::MAX)));
        fenster.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenNone);
        // Sonst stehen im Menü „Darstellung“ Tabs, die es hier nicht gibt.
        NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);
        fenster.setContentSize(GROESSE);
        fenster.center();
        // Lage und Größe vom letzten Mal, falls es eines gab.
        fenster.setFrameAutosaveName(&ns("haupt"));
        // Frühere Fassungen haben auch andere Breiten gemerkt.
        let hoch = fenster.contentRectForFrameRect(fenster.frame()).size.height;
        fenster.setContentSize(NSSize::new(GROESSE.width, hoch.max(NIEDRIGSTENS)));
        fenster.setInitialFirstResponder(Some(leiste.liste()));
        fenster.setDelegate(Some(ProtocolObject::from_ref(&*waechter)));
        Self { mtm, fenster, leiste, blaettern, besucht: RefCell::default(), blatt: rechts, rollen, suche, felder: Felder::neu(mtm), _waechter: waechter, _fest: fest, halter: RefCell::default(), zeigt: Cell::new(None), meldet: Cell::new(false) }
    }

    /// Bringt das Fenster auf den Stand `s`. Baut nur neu, was sich geändert hat.
    pub fn zeigen(&self, s: &Stand, tun: &Tun) {
        self.leiste.zeigen(s);
        if !s.e.entwickler {
            self.besucht.borrow_mut().streichen(Seite::Leistung);
        }
        self.besucht.borrow_mut().besuchen(s.seite);
        let (zurueck, vor) = self.besucht.borrow().geht();
        for (p, geht) in self.blaettern.subitems().iter().zip([zurueck, vor]) {
            p.setEnabled(geht);
        }
        let neu = (s.seite, pruefwert(s));
        let vorher = self.zeigt.get();
        // Während der Aufnahme bewegt sich in der Übersicht auch die Kurve.
        let lebt = s.seite == Seite::Uebersicht && s.lage.zustand == Zustand::Aufnahme;
        if vorher == Some(neu) && !lebt {
            self.springen(s.seite);
            return;
        }
        self.zeigt.set(Some(neu));
        let gleiche_seite = vorher.is_some_and(|v| v.0 == s.seite);
        let h = Halter::default();
        let ort = self.rollen.contentView().bounds().origin;
        let tippt = [&self.felder.von, &self.felder.nach].into_iter().find(|f| f.currentEditor().is_some());

        let spalte = seiten::bauen(self.mtm, &h, s, tun, &self.felder);
        ersetzen(&self.blatt, &spalte);
        an(&spalte.topAnchor().constraintEqualToAnchor_constant(&self.blatt.topAnchor(), RAND));
        an(&spalte.centerXAnchor().constraintEqualToAnchor(&self.blatt.centerXAnchor()));
        an(&spalte.widthAnchor().constraintEqualToAnchor_constant(&self.blatt.widthAnchor(), -2.0 * RAND));
        an(&spalte.bottomAnchor().constraintEqualToAnchor_constant(&self.blatt.bottomAnchor(), -RAND));
        self.fenster.layoutIfNeeded();
        if !gleiche_seite {
            self.fenster.setTitle(&ns(seiten::name(s.seite)));
            self.suche.setHidden(s.seite != Seite::Verlauf);
            // Unter der durchsichtigen Titelleiste beginnt der Inhalt um deren Höhe versetzt.
            let oben = self.rollen.contentInsets().top;
            self.rollen.contentView().scrollToPoint(NSPoint::new(0.0, -oben));
        } else if s.meldung.is_some() && !self.meldet.get() {
            // Die Meldung steht ganz oben. Wer unten geklickt hat, sähe sie sonst nicht.
            self.nach_oben();
        } else {
            self.rollen.contentView().scrollToPoint(ort);
        }
        self.meldet.set(s.meldung.is_some());
        self.rollen.reflectScrolledClipView(&self.rollen.contentView());
        if let Some(f) = tippt.filter(|_| gleiche_seite) {
            self.fenster.makeFirstResponder(Some(f));
            if let Some(e) = f.currentEditor() {
                e.setSelectedRange(objc2_foundation::NSRange::new(f.stringValue().length(), 0));
            }
        }
        self.halter.replace(h);
        self.springen(s.seite);
    }

    /// Rollt zu dem Abschnitt, den die Suche in der Seitenleiste gefunden hat.
    fn springen(&self, seite: Seite) {
        if let Some(name) = self.leiste.sprung(seite) {
            self.rollen_zu(name, true);
        }
    }

    /// Rollt zu einem Abschnitt, falls er gerade nicht zu sehen ist.
    pub fn aufdecken(&self, abschnitt: &str) {
        self.rollen_zu(abschnitt, false);
    }

    fn rollen_zu(&self, name: &str, immer: bool) {
        let Some(spalte) = self.blatt.subviews().firstObject() else { return };
        let ziel = spalte.subviews().iter().find(|v| v.identifier().is_some_and(|i| *i == *ns(name)));
        let sicht = self.rollen.contentView();
        let oben = self.rollen.contentInsets().top;
        let unten = (self.blatt.frame().size.height - sicht.bounds().size.height).max(-oben);
        let y = ziel.map_or(-oben, |v| (v.convertRect_toView(v.bounds(), Some(&self.blatt)).origin.y - oben).min(unten));
        // Unter der Überschrift soll auch die erste Zeile Platz haben.
        let da = sicht.bounds();
        if !immer && y >= da.origin.y && y + oben + 90.0 <= da.origin.y + da.size.height {
            return;
        }
        sicht.scrollToPoint(NSPoint::new(0.0, y));
        self.rollen.reflectScrolledClipView(&sicht);
    }

    /// Wie weit die Seite gerollt ist, und ob „Zurück“ und „Vorwärts“ gehen; für die Prüfung in `affe.rs`.
    pub fn rollstand(&self) -> f64 {
        self.rollen.contentView().bounds().origin.y + self.rollen.contentInsets().top
    }

    pub fn nach_oben(&self) {
        self.rollen.contentView().scrollToPoint(NSPoint::new(0.0, -self.rollen.contentInsets().top));
    }

    pub fn pfeile(&self) -> (bool, bool) {
        let p = self.blaettern.subitems();
        (p.objectAtIndex(0).isEnabled(), p.objectAtIndex(1).isEnabled())
    }

    /// Seite, zu der „Zurück“ oder „Vorwärts“ führt.
    pub fn blaettern(&self, vor: bool) -> Option<Seite> {
        self.besucht.borrow_mut().blaettern(vor)
    }

    /// Der Glasregler bewegt sich: Nur die Pille auf der Seite folgt.
    pub fn frost(&self, frost: u8) {
        self.felder.schau.frost(frost);
    }

    /// Die Eingabefelder, für die Prüfung in `eigenprobe.rs`.
    pub fn woerterfelder(&self) -> (&NSTextField, &NSTextField) {
        (&self.felder.von, &self.felder.nach)
    }

    pub fn verlaufssuche(&self) -> Retained<NSSearchField> {
        self.suche.searchField()
    }

    /// Setzt die Schreibmarke in die Suche der Seitenleiste.
    pub fn suchen(&self) {
        self.fenster.makeFirstResponder(Some(self.leiste.suchfeld()));
    }

    /// Beim nächsten `zeigen` entsteht die Seite neu, auch wenn sich am Stand nichts geändert hat.
    pub fn neu_bauen(&self) {
        self.zeigt.set(None);
    }

    /// Das Wort ist aufgenommen, die Felder sind wieder frei.
    pub fn felder_leeren(&self) {
        self.felder.von.setStringValue(&ns(""));
        self.felder.nach.setStringValue(&ns(""));
        self.fenster.makeFirstResponder(Some(&self.felder.von));
    }

    /// Nach dem Schließen bleibt nichts von dem übrig, was zu sehen war.
    pub fn leeren(&self) {
        self.blatt.setSubviews(&NSArray::new());
        self.suche.searchField().setStringValue(&ns(""));
        self.leiste.leeren();
        self.halter.take();
        self.felder.schau.leeren();
        self.besucht.take();
        self.zeigt.set(None);
    }
}

fn ersetzen(in_: &NSView, v: &NSView) {
    in_.setSubviews(&NSArray::new());
    v.setTranslatesAutoresizingMaskIntoConstraints(false);
    in_.addSubview(v);
}

#[cfg(test)]
mod tests {
    use super::super::{Geloescht, bilder};
    use super::*;
    use crate::update::Update;

    /// Jeder Schritt eines Updates muss die Seite neu zeichnen, auf der er steht.
    #[test]
    fn jeder_schritt_des_updates_ist_zu_sehen() {
        let v = || String::from("3.0.0");
        let schritte = [Update::Ruhe, Update::Sucht, Update::Aktuell, Update::OhneAntwort(v()), Update::Kommt(v()), Update::Neu(v(), v()), Update::Laedt(v(), 0.1), Update::Laedt(v(), 0.2), Update::Laedt(v(), 1.0), Update::Bereit(v()), Update::Erneuert, Update::Fehler(v())];
        for seite in [Seite::Allgemein, Seite::Uebersicht] {
            let mut s = bilder::stand(Zustand::Bereit);
            s.seite = seite;
            let werte: std::collections::HashSet<u64> = schritte.iter().map(|u| {
                s.update = u.clone();
                pruefwert(&s)
            }).collect();
            assert_eq!(werte.len(), schritte.len(), "{seite:?}");
        }
    }

    #[test]
    fn rueckgaengig_ist_zu_sehen() {
        let mut s = bilder::stand(Zustand::Bereit);
        s.seite = Seite::Verlauf;
        let vorher = pruefwert(&s);
        s.geloescht = Some(Geloescht::Diktat(crate::verlauf::Eintrag { id: "1".into(), text: "a".into(), zeit: 0.0 }));
        assert_ne!(pruefwert(&s), vorher);
    }
}
