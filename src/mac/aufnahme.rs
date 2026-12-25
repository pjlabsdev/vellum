//! Mikrofon über AVAudioEngine, sofort auf 16 kHz gebracht. Der Ton kommt direkt vom Faden der Tonausgabe in Stücken von rund
//! 10 ms; ein Abgriff (`installTap`) liefert laut Apple erst ab 100 ms am Stück, und so lange fehlte dem Live-Text das letzte Wort.
use super::vorspiel;
use crate::umtasten::Umtaster;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_avf_audio::{AVAudioApplication, AVAudioApplicationRecordPermission, AVAudioEngine, AVAudioSinkNode};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioTimeStamp};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Freigabe {
    Erteilt,
    Offen,
    Verweigert,
}

pub fn freigabe() -> Freigabe {
    if vorspiel::ton().is_some() {
        return Freigabe::Erteilt;
    }
    // SAFETY: Abfrage ohne Vorbedingung.
    match unsafe { AVAudioApplication::sharedInstance().recordPermission() } {
        AVAudioApplicationRecordPermission::Granted => Freigabe::Erteilt,
        AVAudioApplicationRecordPermission::Denied => Freigabe::Verweigert,
        _ => Freigabe::Offen,
    }
}

/// Fragt nach dem Mikrofon. `fertig` läuft auf einem beliebigen Faden.
pub fn erbitten(fertig: impl Fn(bool) + Send + 'static) {
    let block = RcBlock::new(move |ja: objc2::runtime::Bool| fertig(ja.as_bool()));
    // SAFETY: Der Block ist `Send` und wird vom System gehalten.
    unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&block) };
}

struct Innen {
    umtaster: Umtaster,
    ton: Vec<f32>,
}

fn sperren(m: &Mutex<Innen>) -> MutexGuard<'_, Innen> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Bisher Gesprochenes. Lässt sich weitergeben, während die Aufnahme läuft.
#[derive(Clone)]
pub struct Ton(Arc<Mutex<Innen>>);

impl Ton {
    /// Ton ohne Mikrofon, für die Bilder der Oberfläche.
    pub fn muster(ton: Vec<f32>) -> Self {
        Ton(Arc::new(Mutex::new(Innen { umtaster: Umtaster::neu(16_000), ton })))
    }

    pub fn laenge(&self) -> usize {
        sperren(&self.0).ton.len()
    }

    /// Hängt an `da`, was seit dem letzten Mal dazukam. Eine lange Aufnahme bei jedem Zwischenstand ganz zu kopieren, wären Megabytes.
    pub fn nachholen(&self, da: &mut Vec<f32>) {
        let i = sperren(&self.0);
        da.extend_from_slice(i.ton.get(da.len()..).unwrap_or_default());
    }

    /// Die letzten höchstens `n` Werte, für den Pegel.
    pub fn ende(&self, n: usize) -> Vec<f32> {
        let i = sperren(&self.0);
        i.ton[i.ton.len().saturating_sub(n)..].to_vec()
    }
}

/// Hängt alle Kanäle, zu einem gemischt, an `mono`.
///
/// # Safety
/// `liste` muss eine gültige Liste mit `n` Werten vom Typ `f32` je Kanal sein.
unsafe fn mischen(liste: NonNull<AudioBufferList>, n: usize, mono: &mut Vec<f32>) {
    let ab = mono.len();
    mono.resize(ab + n, 0.0);
    // SAFETY: Hinter dem ersten Puffer liegen so viele weitere, wie die Liste angibt.
    let puffer = unsafe { std::slice::from_raw_parts((&raw const (*liste.as_ptr()).mBuffers).cast::<AudioBuffer>(), (*liste.as_ptr()).mNumberBuffers as usize) };
    let kanaele: usize = puffer.iter().map(|p| p.mNumberChannels as usize).sum();
    for p in puffer.iter().filter(|p| !p.mData.is_null()) {
        let je = p.mNumberChannels as usize;
        let werte = n.min(p.mDataByteSize as usize / 4 / je.max(1)) * je;
        // SAFETY: Länge aus der Angabe des Puffers.
        let daten = unsafe { std::slice::from_raw_parts(p.mData.cast::<f32>(), werte) };
        for (m, d) in mono[ab..].iter_mut().zip(daten.chunks_exact(je.max(1))) {
            *m += d.iter().sum::<f32>() / kanaele as f32;
        }
    }
}

pub struct Aufnahme {
    /// Fehlt nur, wenn Ton vorgespielt wird.
    maschine: Option<Retained<AVAudioEngine>>,
    ton: Ton,
    /// Was noch nicht in `ton` steht, in der Rate des Mikrofons.
    nachzuegler: Arc<Mutex<Vec<f32>>>,
}

/// Nimmt vom gewählten Mikrofon auf und hängt an, was `ton` schon enthält.
fn maschine(ton: &Ton, nachzuegler: &Arc<Mutex<Vec<f32>>>) -> Result<Retained<AVAudioEngine>, String> {
    // SAFETY: Aufrufe in der von Apple vorgesehenen Reihenfolge; der Block hält alles selbst, was er braucht.
    unsafe {
        let maschine = AVAudioEngine::new();
        let eingang = maschine.inputNode();
        let format = eingang.outputFormatForBus(0);
        let (rate, kanaele) = (format.sampleRate(), format.channelCount() as usize);
        if rate < 8000.0 || kanaele == 0 {
            return Err("Kein Mikrofon gefunden".into());
        }
        {
            let mut innen = sperren(&ton.0);
            let Innen { umtaster, ton } = &mut *innen;
            umtaster.weiter(&std::mem::take(&mut *nachzuegler.lock().unwrap_or_else(|e| e.into_inner())), ton);
            umtaster.ende(ton);
            *umtaster = Umtaster::neu(rate as u32);
        }
        let (ziel, wartend) = (ton.clone(), nachzuegler.clone());
        // Der Block läuft auf dem Faden, der den Ton liefert, und darf nie warten. Liest gerade jemand die Aufnahme, bleibt das Stück
        // bis zum nächsten Mal liegen, rund 10 ms.
        let block = RcBlock::new(move |_: NonNull<AudioTimeStamp>, n: u32, liste: NonNull<AudioBufferList>| -> i32 {
            let Ok(mut wartend) = wartend.try_lock() else { return 0 };
            mischen(liste, n as usize, &mut wartend);
            if let Ok(mut innen) = ziel.0.try_lock() {
                let Innen { umtaster, ton } = &mut *innen;
                umtaster.weiter(&wartend, ton);
                wartend.clear();
            }
            0
        });
        let senke = AVAudioSinkNode::initWithReceiverBlock(AVAudioSinkNode::alloc(), RcBlock::as_ptr(&block));
        maschine.attachNode(&senke);
        maschine.connect_to_format(&eingang, &senke, Some(&format));
        maschine.prepare();
        if let Err(e) = maschine.startAndReturnError() {
            return Err(format!("Mikrofon startet nicht: {}", e.localizedDescription()));
        }
        Ok(maschine)
    }
}

/// Liefert `quelle` so schnell, wie sie gesprochen wurde. Endet mit der Aufnahme oder dem letzten Wert.
fn abspielen(quelle: &Arc<Vec<f32>>, ton: &Ton) {
    let (quelle, ziel, beginn) = (quelle.clone(), Arc::downgrade(&ton.0), std::time::Instant::now());
    std::thread::spawn(move || {
        let mut da = 0;
        while da < quelle.len() {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let Some(ziel) = ziel.upgrade() else { return };
            let bis = quelle.len().min((beginn.elapsed().as_secs_f64() * 16_000.0) as usize);
            sperren(&ziel).ton.extend_from_slice(&quelle[da..bis]);
            da = bis;
        }
    });
}

impl Aufnahme {
    pub fn starten() -> Result<Self, String> {
        let ton = Ton(Arc::new(Mutex::new(Innen { umtaster: Umtaster::neu(16_000), ton: Vec::with_capacity(16_000 * 60) })));
        let nachzuegler = Arc::new(Mutex::new(Vec::new()));
        if let Some(quelle) = vorspiel::ton() {
            abspielen(&quelle, &ton);
            return Ok(Self { maschine: None, ton, nachzuegler });
        }
        Ok(Self { maschine: Some(maschine(&ton, &nachzuegler)?), ton, nachzuegler })
    }

    /// Ändert sich das Mikrofon, hält macOS die Maschine von sich aus an.
    pub fn laeuft(&self) -> bool {
        // SAFETY: Reine Abfrage.
        self.maschine.as_ref().is_none_or(|m| unsafe { m.isRunning() })
    }

    /// Nimmt mit dem Mikrofon weiter auf, das jetzt gewählt ist.
    pub fn neu_starten(&mut self) -> Result<(), String> {
        let Some(alt) = &self.maschine else { return Ok(()) };
        // SAFETY: Anhalten ist jederzeit erlaubt. Danach läuft der alte Block nicht mehr.
        unsafe { alt.stop() };
        self.maschine = Some(maschine(&self.ton, &self.nachzuegler)?);
        Ok(())
    }

    pub fn ton(&self) -> Ton {
        self.ton.clone()
    }

    /// Gibt die ganze Aufnahme zurück und hält das Mikrofon an. Das dauert rund 50 ms, darum wartet niemand darauf.
    pub fn stoppen(self) -> Vec<f32> {
        let mut innen = sperren(&self.ton.0);
        let Innen { umtaster, ton } = &mut *innen;
        umtaster.weiter(&std::mem::take(&mut *self.nachzuegler.lock().unwrap_or_else(|e| e.into_inner())), ton);
        umtaster.ende(ton);
        let ganz = std::mem::take(ton);
        drop(innen);
        if let Some(m) = self.maschine.map(Anhalten) {
            std::thread::spawn(move || m.los());
        }
        ganz
    }
}

struct Anhalten(Retained<AVAudioEngine>);

// SAFETY: Nach der Übergabe spricht nur noch dieser eine Faden mit der Maschine.
unsafe impl Send for Anhalten {}

impl Anhalten {
    fn los(self) {
        // SAFETY: Anhalten ist jederzeit erlaubt.
        unsafe { self.0.stop() };
    }
}
