//! Seitenleiste des Hauptfensters, Aufbau und Verhalten wie im Studio Monitor und in den Systemeinstellungen: oben die Suche über Seiten und
//! Einstellungen, darunter der Zustand, was fehlt und die Seiten. Als Liste von macOS bringt sie Pfeiltasten und Auswahlfarbe von selbst mit.
use super::bausteine::*;
use super::{Aktion, Seite, Stand, Tun, popover, seiten};
use crate::mac::aufnahme::Freigabe;
use crate::mac::diktat::Zustand;
use crate::update::Update;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSIndexSet, NSNotification, NSObjectProtocol, NSSize};
use std::cell::{Cell, RefCell};

// ---------------------------------------------------------------- Suche

/// Was die Suche findet: wie es heißt, wo es steht und zu welchem Abschnitt gesprungen wird.
#[derive(Debug, PartialEq)]
pub struct Fund {
    titel: &'static str,
    seite: Seite,
    abschnitt: Option<&'static str>,
    worte: &'static str,
}

const fn fund(titel: &'static str, seite: Seite, abschnitt: Option<&'static str>, worte: &'static str) -> Fund {
    Fund { titel, seite, abschnitt, worte }
}

static FUNDE: [Fund; 42] = [
    fund("Übersicht", Seite::Uebersicht, None, ""),
    fund("Diktat", Seite::Diktat, None, "diktieren sprechen aufnahme"),
    fund("Anzeige", Seite::Pille, None, "pille vorschau"),
    fund("Verlauf", Seite::Verlauf, None, ""),
    fund("Wörterbuch", Seite::Woerterbuch, None, "ersetzen korrektur namen fachwörter eigennamen"),
    fund("Modelle", Seite::Modelle, None, "sprachmodell"),
    fund("Allgemein", Seite::Allgemein, None, "einstellungen"),
    fund("Leistung", Seite::Leistung, None, "verbrauch entwickler"),
    fund("Tempo", Seite::Uebersicht, None, "geschwindigkeit millisekunden dauer"),
    fund("Letztes Diktat", Seite::Uebersicht, None, "text kopieren"),
    fund("Tastenkombination", Seite::Diktat, Some("Tasten"), "kürzel shortcut hotkey tastatur"),
    fund("Auslösen", Seite::Diktat, Some("Tasten"), "halten umschalten drücken modus"),
    fund("Vellum ausschalten", Seite::Diktat, None, "aus an einschalten pause"),
    fund("Sprache", Seite::Diktat, Some("Text"), "deutsch englisch automatisch"),
    fund("Beim Sprechen mitschreiben", Seite::Diktat, Some("Text"), "live echtzeit sofort"),
    fund("Genau hören", Seite::Diktat, Some("Text"), "genauigkeit cohere"),
    fund("Sprachbefehle", Seite::Diktat, Some("Text"), "neue zeile absatz lösch das"),
    fund("Füllwörter weglassen", Seite::Diktat, Some("Text"), "äh ähm"),
    fund("Anzeige ausblenden", Seite::Pille, None, "pille aus an zeigen aufnahme"),
    fund("Animation der Anzeige", Seite::Pille, Some("Animation"), "linie balken mikrofon kreis welle pille"),
    fund("Glas der Anzeige", Seite::Pille, Some("Aussehen"), "milchglas frost durchsichtig klar pille"),
    fund("Größe der Anzeige", Seite::Pille, Some("Aussehen"), "klein mittel groß pille"),
    fund("Diktate merken", Seite::Verlauf, None, "speichern verschlüsselt datenschutz"),
    fund("Diktate aufbewahren", Seite::Verlauf, None, "tage dauer"),
    fund("Alle Diktate löschen", Seite::Verlauf, None, "leeren entfernen"),
    fund("Eigennamen", Seite::Woerterbuch, None, "wörter namen schreibweise hinzufügen"),
    fund("Wörterbuch importieren", Seite::Woerterbuch, None, "csv tabelle einlesen datei"),
    fund("Wörterbuch exportieren", Seite::Woerterbuch, None, "csv tabelle sichern datei"),
    fund("Schnelles Modell", Seite::Modelle, None, "parakeet tinyasr telegram klein sparsam wählen laden löschen speicherplatz"),
    fund("Genaues Modell", Seite::Modelle, None, "cohere transcribe laden löschen speicherplatz"),
    fund("Beim Anmelden starten", Seite::Allgemein, Some("Start"), "autostart login"),
    fund("Immer im Dock zeigen", Seite::Allgemein, Some("Start"), "symbol icon"),
    fund("Täglich nach Updates suchen", Seite::Allgemein, Some("Updates"), "automatisch aktualisieren update erneuern github neue version"),
    fund("Nach Updates suchen", Seite::Allgemein, Some("Updates"), "aktualisieren github neue version release"),
    fund("Mikrofon freigeben", Seite::Allgemein, Some("Freigaben"), "berechtigung datenschutz zugriff"),
    fund("Schreiben in Apps freigeben", Seite::Allgemein, Some("Freigaben"), "berechtigung bedienungshilfen einfügen zugriff"),
    fund("Ordner von Vellum", Seite::Allgemein, Some("Daten"), "finder dateien"),
    fund("Entwicklermodus", Seite::Allgemein, Some("Entwicklung"), "leistung messen debug"),
    fund("Arbeitsspeicher", Seite::Leistung, None, "ram speicher neural engine"),
    fund("Prozessor und Strom", Seite::Leistung, None, "cpu watt energie akku"),
    fund("Aufwand des letzten Diktats", Seite::Leistung, Some("Letztes Diktat"), "rechenzeit joule tempo"),
    fund("Version", Seite::Allgemein, None, "fassung baunummer update"),
];

/// Klein geschrieben und ohne die Punkte der Umlaute, damit auch „grosse“ oder „ubersicht“ etwas findet.
fn schlicht(t: &str) -> String {
    t.to_lowercase().chars().filter(|z| !('\u{300}'..='\u{36f}').contains(z)).map(|z| match z { 'ä' => 'a', 'ö' => 'o', 'ü' => 'u', z => z }).collect::<String>().replace('ß', "ss")
}

/// Treffer am Anfang eines Wortes im Namen zuerst, dann mitten darin, danach über Stichworte. Mehrere Wörter müssen alle vorkommen.
fn finden(suche: &str, entwickler: bool) -> Vec<&'static Fund> {
    let suche = schlicht(suche);
    let teile: Vec<&str> = suche.split_whitespace().collect();
    let Some(erstes) = teile.first() else { return Vec::new() };
    let mut da: Vec<&Fund> = FUNDE.iter().filter(|f| {
        let alles = schlicht(&format!("{} {}", f.titel, f.worte));
        (entwickler || f.seite != Seite::Leistung) && teile.iter().all(|t| alles.contains(t))
    }).collect();
    // Sonst stünde bei „glas“ das „weglassen“ vor dem Glas.
    da.sort_by_key(|f| {
        let titel = schlicht(f.titel);
        if titel.split(' ').any(|w| w.starts_with(erstes)) { 0 } else { 2 - titel.contains(erstes) as usize }
    });
    da
}

// ---------------------------------------------------------------- Zeilen

#[derive(Clone, Debug, PartialEq)]
enum Zeile {
    /// Vellum selbst mit seinem Zustand, wie der Account in den Systemeinstellungen.
    Kopf(String, Option<Farbe>, &'static str),
    /// Was fehlt oder gerade geschieht, und die Seite dazu.
    Hinweis(String, Farbe, Seite),
    Luecke,
    Seite(usize),
    Fund(&'static Fund),
    Nichts(String),
}

impl Zeile {
    fn hoch(&self) -> f64 {
        match self {
            Zeile::Kopf(..) => 54.0,
            Zeile::Luecke => 13.0,
            Zeile::Fund(_) => 37.0,
            Zeile::Nichts(_) => 48.0,
            Zeile::Hinweis(..) | Zeile::Seite(_) => 32.0,
        }
    }

    /// Wohin ein Klick führt.
    fn ziel(&self) -> Option<Seite> {
        match self {
            Zeile::Kopf(..) => Some(Seite::Uebersicht),
            Zeile::Hinweis(_, _, s) => Some(*s),
            Zeile::Seite(i) => Some(seiten::ALLE[*i].0),
            Zeile::Fund(f) => Some(f.seite),
            Zeile::Luecke | Zeile::Nichts(_) => None,
        }
    }
}

/// Was der Nutzer wissen sollte, bevor er eine Seite öffnet.
fn hinweise(s: &Stand) -> Vec<Zeile> {
    let mut alle = Vec::new();
    match (s.mikrofon != Freigabe::Erteilt) as usize + !s.bedienungshilfen as usize {
        0 => {}
        1 => alle.push(Zeile::Hinweis("Freigabe fehlt".into(), Farbe::Orange, Seite::Allgemein)),
        n => alle.push(Zeile::Hinweis(format!("{n} Freigaben fehlen"), Farbe::Orange, Seite::Allgemein)),
    }
    if let Some(a) = s.downloads().next().map(|d| d.2) {
        alle.push(Zeile::Hinweis(format!("Modell lädt, {:.0} %", a * 100.0), Farbe::Blau, Seite::Modelle));
    } else if s.lage.zustand == Zustand::OhneModell {
        alle.push(Zeile::Hinweis("Sprachmodell fehlt".into(), Farbe::Orange, Seite::Modelle));
    }
    let update = match &s.update {
        Update::Neu(v, _) | Update::Bereit(v) => Some((format!("Update {v} ist da"), Farbe::Orange)),
        Update::Laedt(_, a) if *a < 1.0 => Some((format!("Update lädt, {:.0} %", a * 100.0), Farbe::Blau)),
        Update::Laedt(..) => Some(("Update wird geprüft".into(), Farbe::Blau)),
        Update::Fehler(_) => Some(("Update gescheitert".into(), Farbe::Rot)),
        _ => None,
    };
    alle.extend(update.map(|(t, farbe)| Zeile::Hinweis(t, farbe, Seite::Allgemein)));
    alle
}

fn zeilen(s: &Stand, suche: &str) -> Vec<Zeile> {
    let suche = suche.trim();
    if !suche.is_empty() {
        let da = finden(suche, s.e.entwickler);
        return if da.is_empty() { vec![Zeile::Nichts(format!("Keine Ergebnisse für „{suche}“"))] } else { da.into_iter().map(Zeile::Fund).collect() };
    }
    let (farbe, sym) = popover::zustandsbild(s);
    let mut alle = vec![Zeile::Kopf(popover::kurz(s), farbe, sym)];
    let fehlt = hinweise(s);
    if !fehlt.is_empty() {
        alle.push(Zeile::Luecke);
        alle.extend(fehlt);
    }
    let mut ab = 0;
    for n in seiten::GRUPPEN {
        if ab + n > seiten::sichtbar(s.e.entwickler).len() {
            break;
        }
        alle.push(Zeile::Luecke);
        alle.extend((ab..ab + n).map(Zeile::Seite));
        ab += n;
    }
    alle
}

struct Daten {
    zeilen: RefCell<Vec<Zeile>>,
    tun: Tun,
    /// Die Auswahl kommt gerade vom Programm, nicht von Hand.
    selbst: Cell<bool>,
    /// Ein Fund ist geöffnet, das Fenster rollt noch zu ihm.
    sprung: Cell<Option<&'static Fund>>,
}

define_class!(
    // SAFETY: NSObject stellt keine Bedingungen an Unterklassen.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Daten]
    #[name = "VellumLeiste"]
    struct Quelle;

    impl Quelle {
        /// Noch ein Klick auf denselben Fund rollt wieder zu ihm; die Auswahl ändert sich dabei nicht.
        #[unsafe(method(geklickt:))]
        fn geklickt(&self, t: &NSTableView) {
            let z = self.zeile(t.clickedRow());
            if matches!(z, Some(Zeile::Fund(_))) {
                self.oeffnen(z);
            }
        }
    }

    unsafe impl NSObjectProtocol for Quelle {}

    unsafe impl NSControlTextEditingDelegate for Quelle {
        /// Die Eingabetaste in der Suche öffnet den ersten Treffer.
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn befehl(&self, _: &NSControl, _: &NSTextView, was: Sel) -> bool {
            let erster = self.zeile(0).filter(|z| was == sel!(insertNewline:) && matches!(z, Zeile::Fund(_)));
            let da = erster.is_some();
            self.oeffnen(erster);
            da
        }
    }

    unsafe impl NSTextFieldDelegate for Quelle {}
    unsafe impl NSSearchFieldDelegate for Quelle {}

    unsafe impl NSTableViewDataSource for Quelle {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn anzahl(&self, _: &NSTableView) -> isize {
            self.ivars().zeilen.borrow().len() as isize
        }
    }

    unsafe impl NSTableViewDelegate for Quelle {
        #[unsafe(method(tableView:heightOfRow:))]
        fn hoch(&self, _: &NSTableView, i: isize) -> f64 {
            self.zeile(i).map_or(1.0, |z| z.hoch())
        }

        #[unsafe(method(tableView:shouldSelectRow:))]
        fn waehlbar(&self, _: &NSTableView, i: isize) -> bool {
            matches!(self.zeile(i), Some(Zeile::Seite(_) | Zeile::Fund(_)))
        }

        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn ansicht(&self, _: &NSTableView, _: Option<&NSTableColumn>, i: isize) -> Option<Retained<NSView>> {
            self.zeile(i).map(|z| self.zelle(&z))
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn gewaehlt(&self, n: &NSNotification) {
            if self.ivars().selbst.get() {
                return;
            }
            let t = n.object().and_then(|o: Retained<AnyObject>| o.downcast::<NSTableView>().ok());
            self.oeffnen(t.and_then(|t| self.zeile(t.selectedRow())));
        }
    }
);

impl Quelle {
    fn zeile(&self, i: isize) -> Option<Zeile> {
        usize::try_from(i).ok().and_then(|i| self.ivars().zeilen.borrow().get(i).cloned())
    }

    fn oeffnen(&self, z: Option<Zeile>) {
        let d = self.ivars();
        if let Some(seite) = z.as_ref().and_then(Zeile::ziel) {
            d.sprung.set(if let Some(Zeile::Fund(f)) = z { Some(f) } else { None });
            (d.tun)(Aktion::Seite(seite));
        }
    }

    fn zelle(&self, z: &Zeile) -> Retained<NSView> {
        let mtm = self.mtm();
        let c = NSTableCellView::new(mtm);
        let fuellen = |v: &NSView, links: f64| {
            v.setTranslatesAutoresizingMaskIntoConstraints(false);
            c.addSubview(v);
            an(&v.leadingAnchor().constraintEqualToAnchor_constant(&c.leadingAnchor(), links));
            an(&v.trailingAnchor().constraintEqualToAnchor_constant(&c.trailingAnchor(), -links));
            an(&v.centerYAnchor().constraintEqualToAnchor(&c.centerYAnchor()));
        };
        let schrift = |t: &str, leise: bool| {
            let t = text(mtm, t, Schrift::Koerper, leise);
            // SAFETY: Der Text liegt gleich in der Zelle und lebt so lange wie sie. So wird er in der Auswahl von selbst weiß.
            unsafe { c.setTextField(Some(&t)) };
            t
        };
        let kachel = |seite: Seite| {
            let sym = seiten::ALLE.iter().find(|a| a.0 == seite).map_or("", |a| a.2);
            zeichen(mtm, sym, seiten::farbe(seite), 20.0, 5.4, 10.0)
        };
        let knopf = |name: &str, v: &NSView| {
            let f = Flaeche::neu(mtm, Fuellung::Keine, 8.0).mit(v, 6.0, 0.0, 6.0);
            let (tun, ziel) = (self.ivars().tun.clone(), z.ziel().unwrap_or_default());
            f.knopf(name, None, move || tun(Aktion::Seite(ziel)));
            f
        };
        match z {
            Zeile::Luecke => {}
            Zeile::Kopf(lage, farbe, sym) => {
                let titel = text(mtm, "Vellum", Schrift::Betont, false);
                let worte = spalte(mtm, &[&titel, &text(mtm, lage, Schrift::Klein, true)], 1.0);
                fuellen(&knopf(&format!("Vellum, {lage}"), &reihe(mtm, &[&kreis(mtm, sym, *farbe, 38.0, 17.0), &worte, &luft(mtm)], 10.0)), RAND_KOPF);
            }
            Zeile::Hinweis(t, farbe, _) => {
                let punkt = Flaeche::neu(mtm, Fuellung::Farbe(*farbe), 3.5);
                breite(&punkt, 7.0);
                hoehe(&punkt, 7.0);
                fuellen(&knopf(t, &reihe(mtm, &[&text(mtm, t, Schrift::Koerper, true), &luft(mtm), &punkt], 8.0)), RAND_KOPF);
            }
            Zeile::Seite(i) => {
                let (seite, name, _) = seiten::ALLE[*i];
                fuellen(&reihe(mtm, &[&kachel(seite), &schrift(name, false), &luft(mtm)], 7.0), RAND_ZEILE);
            }
            Zeile::Fund(f) => {
                let mut worte = vec![schrift(f.titel, false)];
                if f.titel != seiten::name(f.seite) {
                    worte.push(text(mtm, seiten::name(f.seite), Schrift::Klein, true));
                }
                let worte: Vec<&NSView> = worte.iter().map(|w| &***w as &NSView).collect();
                fuellen(&reihe(mtm, &[&kachel(f.seite), &spalte(mtm, &worte, 0.0), &luft(mtm)], 8.0), RAND_ZEILE);
            }
            Zeile::Nichts(t) => fuellen(&absatz(mtm, t, Schrift::Koerper, true, 180.0), RAND_KOPF),
        }
        Retained::into_super(c)
    }
}

/// Einzug von Kopf und Hinweisen, und der von Seiten und Funden, um die sich die Auswahl legt.
const RAND_KOPF: f64 = 0.0;
const RAND_ZEILE: f64 = 2.5;

pub struct Leiste {
    pub ansicht: Retained<NSView>,
    tabelle: Retained<NSTableView>,
    feld: Retained<NSSearchField>,
    quelle: Retained<Quelle>,
    _halter: Halter,
}

impl Leiste {
    pub fn neu(mtm: MainThreadMarker, tun: &Tun) -> Self {
        let q = Quelle::alloc(mtm).set_ivars(Daten { zeilen: RefCell::default(), tun: tun.clone(), selbst: Cell::new(false), sprung: Cell::new(None) });
        // SAFETY: gewöhnliches `init`.
        let quelle: Retained<Quelle> = unsafe { msg_send![super(q), init] };
        let tabelle = NSTableView::new(mtm);
        let spalte = NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), &ns("seite"));
        spalte.setResizingMask(NSTableColumnResizingOptions::AutoresizingMask);
        tabelle.addTableColumn(&spalte);
        tabelle.setHeaderView(None);
        tabelle.setStyle(NSTableViewStyle::SourceList);
        // Kopf und Lücken sind verschieden hoch, die Höhen stehen deshalb in `Zeile::hoch`.
        tabelle.setRowSizeStyle(NSTableViewRowSizeStyle::Custom);
        tabelle.setIntercellSpacing(NSSize::new(tabelle.intercellSpacing().width, 0.0));
        tabelle.setAllowsMultipleSelection(false);
        tabelle.setAccessibilityLabel(Some(&ns("Seiten")));
        // SAFETY: Die Liste hält alle nur schwach, `quelle` lebt mit ihr in `Leiste`; `geklickt:` nimmt die Liste entgegen.
        unsafe {
            tabelle.setDataSource(Some(ProtocolObject::from_ref(&*quelle)));
            tabelle.setDelegate(Some(ProtocolObject::from_ref(&*quelle)));
            tabelle.setTarget(Some(&quelle));
            tabelle.setAction(Some(sel!(geklickt:)));
        }
        let rollen = NSScrollView::new(mtm);
        rollen.setDrawsBackground(false);
        rollen.setHasVerticalScroller(true);
        rollen.setAutohidesScrollers(true);
        rollen.setAutomaticallyAdjustsContentInsets(false);
        rollen.setDocumentView(Some(&tabelle));

        let feld = NSSearchField::new(mtm);
        feld.setPlaceholderString(Some(&ns("Suchen")));
        feld.setControlSize(NSControlSize::Large);
        feld.setMaximumRecents(0);
        feld.setSendsSearchStringImmediately(true);
        // SAFETY: wie oben.
        unsafe { feld.setDelegate(Some(ProtocolObject::from_ref(&*quelle))) };
        // Die Liste ändert sich, die Seite bleibt: Es reicht, sie noch einmal zu zeigen.
        let halter = Halter::default();
        let t = tun.clone();
        halter.verbinden(&feld, move |_| t(Aktion::Gesucht));

        let ansicht = NSView::new(mtm);
        for v in [&**rollen, &***feld] {
            v.setTranslatesAutoresizingMaskIntoConstraints(false);
            ansicht.addSubview(v);
        }
        an(&feld.topAnchor().constraintEqualToAnchor_constant(&ansicht.safeAreaLayoutGuide().topAnchor(), 9.0));
        an(&feld.leadingAnchor().constraintEqualToAnchor_constant(&ansicht.leadingAnchor(), 10.0));
        an(&feld.trailingAnchor().constraintEqualToAnchor_constant(&ansicht.trailingAnchor(), -10.0));
        an(&rollen.topAnchor().constraintEqualToAnchor_constant(&feld.bottomAnchor(), 8.0));
        an(&rollen.leadingAnchor().constraintEqualToAnchor(&ansicht.leadingAnchor()));
        an(&rollen.trailingAnchor().constraintEqualToAnchor(&ansicht.trailingAnchor()));
        an(&rollen.bottomAnchor().constraintEqualToAnchor(&ansicht.bottomAnchor()));
        Self { ansicht, tabelle, feld, quelle, _halter: halter }
    }

    pub fn zeigen(&self, s: &Stand) {
        let d = self.quelle.ivars();
        let neu = zeilen(s, &self.feld.stringValue().to_string());
        d.selbst.set(true);
        let anders = *d.zeilen.borrow() != neu;
        if anders {
            d.zeilen.replace(neu);
            self.tabelle.reloadData();
        }
        let ort = d.zeilen.borrow().iter().position(|z| matches!(z, Zeile::Seite(i) if seiten::ALLE[*i].0 == s.seite));
        match ort {
            Some(i) if self.tabelle.selectedRow() != i as isize => self.tabelle.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(i), false),
            // Andere Treffer: Keiner davon ist schon geöffnet.
            // SAFETY: Der Absender ist frei.
            None if anders => unsafe { self.tabelle.deselectAll(None) },
            _ => {}
        }
        d.selbst.set(false);
    }

    /// Der Abschnitt des Fundes, der gerade auf dieser Seite geöffnet wurde; leer für ihren Anfang. Jeder Sprung gilt nur einmal.
    pub fn sprung(&self, seite: Seite) -> Option<&'static str> {
        let d = self.quelle.ivars();
        let f = d.sprung.get().filter(|f| f.seite == seite)?;
        d.sprung.set(None);
        Some(f.abschnitt.unwrap_or(""))
    }

    pub fn suchfeld(&self) -> &NSSearchField {
        &self.feld
    }

    /// Damit die Pfeiltasten gleich gelten, wie in den Systemeinstellungen.
    pub fn liste(&self) -> &NSTableView {
        &self.tabelle
    }

    pub fn leeren(&self) {
        self.feld.setStringValue(&ns(""));
        self.quelle.ivars().sprung.set(None);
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

    /// Diese Seite gibt es nicht mehr. Lag sie zwischen zwei Besuchen derselben Seite, bleibt davon einer.
    pub fn streichen(&mut self, weg: Seite) {
        if !self.seiten.contains(&weg) {
            return;
        }
        let (alt, mut ort) = (std::mem::take(&mut self.seiten), 0);
        for (i, s) in alt.into_iter().enumerate() {
            if s != weg && self.seiten.last() != Some(&s) {
                self.seiten.push(s);
            }
            if i == self.ort {
                ort = self.seiten.len().saturating_sub(1);
            }
        }
        self.ort = ort;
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
        let mut s = super::super::bilder::stand(Zustand::Bereit);
        for entwickler in [true, false] {
            s.e.entwickler = entwickler;
            assert_eq!(zeilen(&s, "").iter().filter(|z| matches!(z, Zeile::Seite(_))).count(), seiten::sichtbar(entwickler).len());
        }
        let alle = zeilen(&s, " ");
        assert!(matches!(alle[0], Zeile::Kopf(..)));
        assert!(!alle.iter().any(|z| matches!(z, Zeile::Hinweis(..))));
    }

    #[test]
    fn gestrichene_seite_haelt_zurueck_nicht_fest() {
        let mut b = Besucht::default();
        for s in [Seite::Uebersicht, Seite::Allgemein, Seite::Leistung, Seite::Allgemein] {
            b.besuchen(s);
        }
        b.streichen(Seite::Leistung);
        b.besuchen(Seite::Allgemein);
        assert_eq!(b.geht(), (true, false));
        assert_eq!((b.blaettern(false), b.blaettern(false)), (Some(Seite::Uebersicht), None));
    }

    #[test]
    fn was_fehlt_steht_oben() {
        let mut s = super::super::bilder::stand(Zustand::OhneModell);
        (s.mikrofon, s.bedienungshilfen) = (Freigabe::Offen, false);
        assert_eq!(hinweise(&s), [Zeile::Hinweis("2 Freigaben fehlen".into(), Farbe::Orange, Seite::Allgemein), Zeile::Hinweis("Sprachmodell fehlt".into(), Farbe::Orange, Seite::Modelle)]);
        (s.mikrofon, s.laedt_schnelle[0]) = (Freigabe::Erteilt, Some(0.42));
        assert_eq!(hinweise(&s), [Zeile::Hinweis("Freigabe fehlt".into(), Farbe::Orange, Seite::Allgemein), Zeile::Hinweis("Modell lädt, 42 %".into(), Farbe::Blau, Seite::Modelle)]);
    }

    #[test]
    fn update_steht_in_der_leiste() {
        let mut s = super::super::bilder::stand(Zustand::Bereit);
        for (u, soll) in [(Update::Neu("3.0.0".into(), String::new()), "Update 3.0.0 ist da"), (Update::Laedt("3.0.0".into(), 0.42), "Update lädt, 42 %"), (Update::Laedt("3.0.0".into(), 1.0), "Update wird geprüft")] {
            s.update = u;
            assert!(matches!(&hinweise(&s)[..], [Zeile::Hinweis(t, _, Seite::Allgemein)] if t == soll), "{soll}");
        }
        for u in [Update::Ruhe, Update::Sucht, Update::Aktuell, Update::Erneuert] {
            s.update = u;
            assert!(hinweise(&s).is_empty());
        }
    }

    #[test]
    fn suche_findet_seiten_und_einstellungen() {
        let titel = |t: &str| finden(t, false).iter().map(|f| f.titel).collect::<Vec<_>>();
        for (seite, name, _) in seiten::ALLE {
            assert_eq!(finden(name, true).first().map(|f| f.seite), Some(seite), "{name}");
        }
        assert_eq!(titel("MILCHGLAS"), ["Glas der Anzeige"]);
        assert_eq!(titel("glas"), ["Glas der Anzeige", "Füllwörter weglassen"]);
        assert_eq!(titel("  lösch  modell "), ["Schnelles Modell", "Genaues Modell"]);
        assert_eq!(titel("grosse")[0], "Größe der Anzeige");
        assert_eq!(titel("u\u{308}bersicht"), ["Übersicht"]);
        assert!(titel("").is_empty() && titel("xyzzy").is_empty());
        let s = super::super::bilder::stand(Zustand::Bereit);
        assert_eq!(zeilen(&s, " xyzzy "), [Zeile::Nichts("Keine Ergebnisse für „xyzzy“".into())]);
    }

    /// Ein Abschnitt, der umbenannt wurde, fiele sonst erst auf, wenn die Suche nicht mehr rollt.
    #[test]
    fn jeder_abschnitt_der_suche_steht_auf_einer_seite() {
        for f in &FUNDE {
            if let Some(a) = f.abschnitt {
                let alle = concat!(include_str!("seiten.rs"), include_str!("leistung.rs"));
                assert!(alle.contains(&format!("abschnitt(mtm, \"{a}\")")), "{a}");
            }
        }
    }
}
