//! Dünne Schicht über Core ML: Modell laden, Felder ohne Kopie übergeben, Ausgaben lesen.
//!
//! Core ML und die Neural Engine gehören zum System. Hier liegt nur der Aufruf, die Modelle selbst sind Daten.
use half::f16;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::AnyThread;
use objc2_core_foundation::{CFDictionary, CFRetained, CFType};
use objc2_core_ml::*;
use objc2_core_video::*;
use objc2_foundation::*;
use std::path::Path;
use std::ptr::NonNull;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Einheit {
    Cpu,
    CpuUndNeuralEngine,
    CpuUndGrafik,
    Alle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Typ {
    F16,
    F32,
    I32,
}

impl Typ {
    fn ml(self) -> MLMultiArrayDataType {
        match self {
            Typ::F16 => MLMultiArrayDataType::Float16,
            Typ::F32 => MLMultiArrayDataType::Float32,
            Typ::I32 => MLMultiArrayDataType::Int32,
        }
    }
}

/// Ein Feld, das Core ML gehört. Wird einmal angelegt und über viele Aufrufe wiederverwendet.
pub struct Feld {
    roh: Retained<MLMultiArray>,
    form: Vec<usize>,
    schritte: Vec<usize>,
    typ: Typ,
    /// Speicher, den sich Prozessor und Neural Engine teilen. Vor jedem Zugriff wird er gesperrt.
    geteilt: Option<CFRetained<CVPixelBuffer>>,
}

// SAFETY: Felder werden nie gleichzeitig benutzt; jedes gehört genau einem Erkenner, der `&mut self` verlangt.
unsafe impl Send for Feld {}

impl Feld {
    pub fn neu(form: &[usize], typ: Typ) -> Result<Self, String> {
        let zahlen: Vec<_> = form.iter().map(|&n| NSNumber::new_isize(n as isize)).collect();
        let ns = NSArray::from_retained_slice(&zahlen);
        // SAFETY: Form und Typ sind gültig, Fehler meldet Core ML zurück.
        let roh = unsafe { MLMultiArray::initWithShape_dataType_error(MLMultiArray::alloc(), &ns, typ.ml()) }
            .map_err(|e| e.localizedDescription().to_string())?;
        let mut feld = Self::aus(roh)?;
        feld.leeren();
        Ok(feld)
    }

    fn aus(roh: Retained<MLMultiArray>) -> Result<Self, String> {
        // SAFETY: nur lesende Eigenschaften.
        let (form, schritte, typ) = unsafe {
            let form = roh.shape().iter().map(|n| n.as_isize() as usize).collect::<Vec<_>>();
            let schritte = roh.strides().iter().map(|n| n.as_isize() as usize).collect::<Vec<_>>();
            let typ = match roh.dataType() {
                MLMultiArrayDataType::Float16 => Typ::F16,
                MLMultiArrayDataType::Float32 => Typ::F32,
                MLMultiArrayDataType::Int32 => Typ::I32,
                andere => return Err(format!("unerwarteter Feldtyp {andere:?}")),
            };
            (form, schritte, typ)
        };
        Ok(Self { roh, form, schritte, typ, geteilt: None })
    }

    /// Leeres f16-Feld in geteiltem Speicher: Die Neural Engine liest es, ohne dass Core ML es bei jedem Aufruf kopiert.
    /// Zugriff nur über `lesen` und `schreiben`.
    pub fn geteilt(form: &[usize]) -> Result<Self, String> {
        let (breit, hoch) = (*form.last().ok_or("Form fehlt")?, form[..form.len() - 1].iter().product::<usize>());
        let zahlen: Vec<_> = form.iter().map(|&n| NSNumber::new_isize(n as isize)).collect();
        // SAFETY: Der Puffer passt nach Breite, Höhe und Format zur Form; bei Erfolg gehört uns der Verweis.
        let (roh, puffer) = unsafe {
            let leer = CFDictionary::<CFType, CFType>::empty();
            let art = CFDictionary::from_slices(&[kCVPixelBufferIOSurfacePropertiesKey], &[&*leer]);
            let mut p = std::ptr::null_mut();
            let r = CVPixelBufferCreate(None, breit, hoch, kCVPixelFormatType_OneComponent16Half, Some(art.as_opaque()), NonNull::from(&mut p));
            let puffer = NonNull::new(p).filter(|_| r == kCVReturnSuccess).map(|p| CFRetained::from_raw(p)).ok_or_else(|| format!("geteilter Speicher: {r}"))?;
            (MLMultiArray::initWithPixelBuffer_shape(MLMultiArray::alloc(), &puffer, &NSArray::from_retained_slice(&zahlen)), puffer)
        };
        let mut feld = Self::aus(roh)?;
        feld.geteilt = Some(puffer);
        feld.schreiben(|w| w.fill(f16::ZERO));
        Ok(feld)
    }

    fn gesperrt<R>(&self, nur_lesen: bool, tat: impl FnOnce(*mut f16) -> R) -> R {
        assert_eq!(self.typ, Typ::F16, "Feldtyp passt nicht");
        let Some(p) = &self.geteilt else { return tat(self.zeiger().cast()) };
        let art = if nur_lesen { CVPixelBufferLockFlags::ReadOnly } else { CVPixelBufferLockFlags(0) };
        // SAFETY: Sperren und Freigeben gehören paarweise zusammen, die Adresse gilt dazwischen.
        unsafe {
            CVPixelBufferLockBaseAddress(p, art);
            let r = tat(CVPixelBufferGetBaseAddress(p).cast());
            CVPixelBufferUnlockBaseAddress(p, art);
            r
        }
    }

    pub fn lesen<R>(&self, tat: impl FnOnce(&[f16]) -> R) -> R {
        // SAFETY: Länge aus Form und Schritten; während der Sperre schreibt niemand.
        self.gesperrt(true, |z| tat(unsafe { std::slice::from_raw_parts(z, self.speicher()) }))
    }

    pub fn schreiben<R>(&mut self, tat: impl FnOnce(&mut [f16]) -> R) -> R {
        // SAFETY: wie oben, `&mut self` schließt andere Sichten aus.
        self.gesperrt(false, |z| tat(unsafe { std::slice::from_raw_parts_mut(z, self.speicher()) }))
    }

    pub fn form(&self) -> &[usize] {
        &self.form
    }

    /// Zahl der Elemente im Speicher, mit Füllung am Zeilenende.
    fn speicher(&self) -> usize {
        if self.form.contains(&0) {
            return 0;
        }
        1 + self.form.iter().zip(&self.schritte).map(|(n, s)| (n - 1) * s).sum::<usize>()
    }

    /// Dicht gepackt heißt: Der Speicher entspricht genau der Form.
    pub fn dicht(&self) -> bool {
        let mut erwartet = 1;
        for (n, s) in self.form.iter().zip(&self.schritte).rev() {
            if *n != 1 && *s != erwartet {
                return false;
            }
            erwartet *= n;
        }
        true
    }

    #[allow(deprecated)]
    fn zeiger(&self) -> *mut u8 {
        // SAFETY: Der Zeiger gilt, solange das Feld lebt.
        unsafe { self.roh.dataPointer().as_ptr().cast() }
    }

    pub fn leeren(&mut self) {
        if self.typ == Typ::F16 {
            return self.schreiben(|w| w.fill(f16::ZERO));
        }
        let groesse = 4;
        // SAFETY: `speicher` ist die Zahl der belegten Elemente.
        unsafe { std::ptr::write_bytes(self.zeiger(), 0, self.speicher() * groesse) }
    }

    fn sicht<T>(&self, typ: Typ) -> &[T] {
        assert_eq!(self.typ, typ, "Feldtyp passt nicht");
        // SAFETY: Typ geprüft, Länge aus Form und Schritten.
        unsafe { std::slice::from_raw_parts(self.zeiger().cast(), self.speicher()) }
    }

    fn sicht_mut<T>(&mut self, typ: Typ) -> &mut [T] {
        assert_eq!(self.typ, typ, "Feldtyp passt nicht");
        // SAFETY: wie oben, `&mut self` schließt andere Sichten aus.
        unsafe { std::slice::from_raw_parts_mut(self.zeiger().cast(), self.speicher()) }
    }

    pub fn f32(&self) -> &[f32] {
        self.sicht(Typ::F32)
    }
    pub fn f32_mut(&mut self) -> &mut [f32] {
        self.sicht_mut(Typ::F32)
    }
    pub fn i32(&self) -> &[i32] {
        self.sicht(Typ::I32)
    }
    pub fn i32_mut(&mut self) -> &mut [i32] {
        self.sicht_mut(Typ::I32)
    }
    pub fn schritte(&self) -> &[usize] {
        &self.schritte
    }
}

pub struct Modell {
    roh: Retained<MLModel>,
}

// SAFETY: MLModel darf laut Apple von mehreren Threads benutzt werden, solange Vorhersagen nicht gleichzeitig laufen.
unsafe impl Send for Modell {}

impl Modell {
    pub fn laden(pfad: &Path, einheit: Einheit) -> Result<Self, String> {
        autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&pfad.to_string_lossy()));
            // SAFETY: gewöhnliche Konfiguration, Fehler kommen als NSError zurück.
            unsafe {
                let k = MLModelConfiguration::new();
                k.setComputeUnits(match einheit {
                    Einheit::Cpu => MLComputeUnits::CPUOnly,
                    Einheit::CpuUndNeuralEngine => MLComputeUnits::CPUAndNeuralEngine,
                    Einheit::CpuUndGrafik => MLComputeUnits::CPUAndGPU,
                    Einheit::Alle => MLComputeUnits::All,
                });
                let roh = MLModel::modelWithContentsOfURL_configuration_error(&url, &k)
                    .map_err(|e| format!("{}: {}", pfad.display(), e.localizedDescription()))?;
                Ok(Self { roh })
            }
        })
    }

    /// Rechnet einmal. Die Ausgaben kommen in der Reihenfolge von `aus` zurück.
    pub fn rechnen<const N: usize>(&self, ein: &[(&str, &Feld)], aus: [&str; N]) -> Result<[Feld; N], String> {
        autoreleasepool(|_| {
            // SAFETY: Namen und Formen prüft Core ML selbst und meldet Abweichungen als Fehler.
            unsafe {
                let namen: Vec<_> = ein.iter().map(|(n, _)| NSString::from_str(n)).collect();
                let werte: Vec<Retained<AnyObject>> = ein
                    .iter()
                    .map(|(_, f)| Retained::cast_unchecked(MLFeatureValue::featureValueWithMultiArray(&f.roh)))
                    .collect();
                let verweise: Vec<&NSString> = namen.iter().map(|n| &**n).collect();
                let tabelle = NSDictionary::from_retained_objects(&verweise, &werte);
                let anbieter = MLDictionaryFeatureProvider::initWithDictionary_error(
                    MLDictionaryFeatureProvider::alloc(),
                    &tabelle,
                )
                .map_err(|e| e.localizedDescription().to_string())?;
                let ergebnis = self
                    .roh
                    .predictionFromFeatures_error(ProtocolObject::from_ref(&*anbieter))
                    .map_err(|e| e.localizedDescription().to_string())?;
                let mut felder = Vec::with_capacity(N);
                for name in aus {
                    let wert = ergebnis
                        .featureValueForName(&NSString::from_str(name))
                        .and_then(|w| w.multiArrayValue())
                        .ok_or_else(|| format!("Ausgabe {name} fehlt"))?;
                    felder.push(Feld::aus(wert)?);
                }
                felder.try_into().map_err(|_| "Ausgaben unvollständig".to_string())
            }
        })
    }
}

