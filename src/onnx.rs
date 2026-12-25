//! Liest Gewichte aus einer ONNX-Datei. Gebraucht werden nur die Zahlen und zu welchem Rechenschritt sie gehören; das
//! Rechnen selbst steht in `t5.rs`. Die großen Zahlenblöcke werden übersprungen und erst bei Bedarf gelesen.
use half::{f16, slice::HalfFloatSliceExt};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Kein Name und keine Liste von Verweisen ist auch nur annähernd so lang; mehr heißt: Datei beschädigt.
const GRENZE: u64 = 1 << 20;

struct Ort {
    form: Vec<usize>,
    f32: bool,
    ab: u64,
    laenge: u64,
}

pub struct Onnx {
    datei: BufReader<File>,
    gewichte: HashMap<String, Ort>,
    /// Name des Rechenschritts und seine Eingänge.
    schritte: HashMap<String, Vec<String>>,
}

enum Feld {
    Zahl(u64),
    /// Beginn und Länge eines eingebetteten Blocks.
    Block(u64, u64),
}

fn zahl(d: &mut impl Read) -> Result<u64, String> {
    let mut wert = 0u64;
    for i in 0..10 {
        let mut b = [0u8];
        d.read_exact(&mut b).map_err(|e| format!("ONNX: {e}"))?;
        wert |= u64::from(b[0] & 0x7f) << (7 * i);
        if b[0] & 0x80 == 0 {
            return Ok(wert);
        }
    }
    Err("ONNX: Zahl zu lang".into())
}

/// Geht die Felder von `ab` bis `bis` durch.
fn felder(d: &mut BufReader<File>, ab: u64, bis: u64, mut je: impl FnMut(&mut BufReader<File>, u64, Feld) -> Result<(), String>) -> Result<(), String> {
    let springen = |d: &mut BufReader<File>, ziel: u64| -> Result<(), String> {
        let da = d.stream_position().map_err(|e| e.to_string())?;
        // `seek_relative` behält den Puffer, solange das Ziel darin liegt.
        d.seek_relative(ziel as i64 - da as i64).map_err(|e| e.to_string())
    };
    springen(d, ab)?;
    let mut da = ab;
    while da < bis {
        let marke = zahl(d)?;
        let feld = match marke & 7 {
            0 => Feld::Zahl(zahl(d)?),
            2 => {
                let laenge = zahl(d)?;
                Feld::Block(d.stream_position().map_err(|e| e.to_string())?, laenge)
            }
            1 => Feld::Block(d.stream_position().map_err(|e| e.to_string())?, 8),
            5 => Feld::Block(d.stream_position().map_err(|e| e.to_string())?, 4),
            _ => return Err("ONNX: unbekannte Feldart".into()),
        };
        da = match feld {
            Feld::Block(a, l) => a.checked_add(l).filter(|e| *e <= bis).ok_or("ONNX: Block ragt über das Ende")?,
            Feld::Zahl(_) => d.stream_position().map_err(|e| e.to_string())?,
        };
        je(d, marke >> 3, feld)?;
        springen(d, da)?;
    }
    Ok(())
}

fn text(d: &mut BufReader<File>, laenge: u64) -> Result<String, String> {
    if laenge > GRENZE {
        return Err("ONNX: Name zu lang".into());
    }
    let mut b = vec![0; laenge as usize];
    d.read_exact(&mut b).map_err(|e| e.to_string())?;
    String::from_utf8(b).map_err(|_| "ONNX: Name unlesbar".into())
}

impl Onnx {
    pub fn oeffnen(datei: &Path) -> Result<Self, String> {
        let f = File::open(datei).map_err(|e| format!("{}: {e}", datei.display()))?;
        let ende = f.metadata().map_err(|e| e.to_string())?.len();
        let (mut gewichte, mut schritte) = (HashMap::new(), HashMap::new());
        let mut d = BufReader::new(f);
        felder(&mut d, 0, ende, |d, nr, f| {
            // 7 = graph
            let (7, Feld::Block(ab, laenge)) = (nr, f) else { return Ok(()) };
            felder(d, ab, ab + laenge, |d, nr, f| {
                match (nr, f) {
                    // 1 = node: 1 = input, 3 = name
                    (1, Feld::Block(ab, laenge)) => {
                        let (mut name, mut ein) = (String::new(), Vec::new());
                        felder(d, ab, ab + laenge, |d, nr, f| {
                            match (nr, f) {
                                (1, Feld::Block(_, l)) => ein.push(text(d, l)?),
                                (3, Feld::Block(_, l)) => name = text(d, l)?,
                                _ => {}
                            }
                            Ok(())
                        })?;
                        schritte.insert(name, ein);
                    }
                    // 5 = initializer: 1 = dims, 2 = data_type, 8 = name, 9 = raw_data
                    (5, Feld::Block(ab, laenge)) => {
                        let mut name = String::new();
                        let mut o = Ort { form: Vec::new(), f32: false, ab: 0, laenge: 0 };
                        felder(d, ab, ab + laenge, |d, nr, f| {
                            match (nr, f) {
                                (1, Feld::Zahl(z)) => o.form.push(z as usize),
                                (1, Feld::Block(ab, l)) => {
                                    while d.stream_position().map_err(|e| e.to_string())? < ab + l {
                                        o.form.push(zahl(d)? as usize);
                                    }
                                }
                                (2, Feld::Zahl(z)) => o.f32 = z == 1,
                                (8, Feld::Block(_, l)) => name = text(d, l)?,
                                (9, Feld::Block(ab, l)) => (o.ab, o.laenge) = (ab, l),
                                _ => {}
                            }
                            Ok(())
                        })?;
                        gewichte.insert(name, o);
                    }
                    _ => {}
                }
                Ok(())
            })
        })?;
        Ok(Self { datei: d, gewichte, schritte })
    }

    /// Gewicht mit diesem Namen, genau in dieser Form.
    pub fn gewicht(&mut self, name: &str, form: &[usize]) -> Result<Vec<f32>, String> {
        let mut werte = Vec::with_capacity(form.iter().product());
        self.stueckweise(name, form, |s| werte.extend_from_slice(s))?;
        Ok(werte)
    }

    /// Wie `gewicht`, halb so breit abgelegt.
    pub fn halb(&mut self, name: &str, form: &[usize]) -> Result<Vec<f16>, String> {
        let mut werte = vec![f16::ZERO; form.iter().product()];
        let mut da = 0;
        self.stueckweise(name, form, |s| {
            werte[da..da + s.len()].convert_from_f32_slice(s);
            da += s.len();
        })?;
        Ok(werte)
    }

    fn stueckweise(&mut self, name: &str, form: &[usize], mut je: impl FnMut(&[f32])) -> Result<(), String> {
        const STUECK: usize = 1 << 18;
        let o = self.gewichte.get(name).ok_or_else(|| format!("Gewicht {name} fehlt"))?;
        let n: usize = form.iter().product();
        if o.form != form || !o.f32 || o.laenge != 4 * n as u64 {
            return Err(format!("Gewicht {name}: Form {:?} statt {form:?} oder andere Zahlenart", o.form));
        }
        self.datei.seek(SeekFrom::Start(o.ab)).map_err(|e| e.to_string())?;
        let (mut roh, mut werte) = (vec![0u8; 4 * n.min(STUECK)], vec![0.0; n.min(STUECK)]);
        for ab in (0..n).step_by(STUECK) {
            let hier = STUECK.min(n - ab);
            self.datei.read_exact(&mut roh[..4 * hier]).map_err(|e| format!("Gewicht {name}: {e}"))?;
            werte.iter_mut().zip(roh.as_chunks::<4>().0).for_each(|(w, b)| *w = f32::from_le_bytes(*b));
            je(&werte[..hier]);
        }
        Ok(())
    }

    /// Das Gewicht, mit dem ein Rechenschritt arbeitet. Beim Umwandeln verlieren gedrehte Matrizen ihren Namen, der Name
    /// des Schritts bleibt.
    pub fn von_schritt(&mut self, schritt: &str, form: &[usize]) -> Result<Vec<f16>, String> {
        let ein = self.schritte.get(schritt).ok_or_else(|| format!("Schritt {schritt} fehlt"))?;
        let name = ein.iter().find(|e| self.gewichte.contains_key(*e)).ok_or_else(|| format!("Schritt {schritt} hat kein Gewicht"))?.clone();
        self.halb(&name, form)
    }
}
