//! Horcht systemweit auf die Tastenkombination. Der Abgriff läuft auf einem eigenen Faden, damit eine beschäftigte
//! Oberfläche weder das Tippen bremst noch einen Druck verpasst.
use crate::kuerzel::{Druck, Kuerzel, Signal};
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{CGEvent, CGEventField, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, mpsc};

struct Lage {
    kuerzel: Arc<Mutex<Kuerzel>>,
    melden: Box<dyn Fn(Signal) + Send>,
    abgriff: Option<CFRetained<CFMachPort>>,
}

unsafe extern "C-unwind" fn ereignis(_: CGEventTapProxy, art: CGEventType, e: NonNull<CGEvent>, lage: *mut c_void) -> *mut CGEvent {
    // SAFETY: `lage` lebt so lange wie der Faden, und nur dieser Faden ruft hierher.
    let lage = unsafe { &*lage.cast::<Lage>() };
    let ereignis = unsafe { e.as_ref() };
    let mut kuerzel = lage.kuerzel.lock().unwrap_or_else(|e| e.into_inner());
    if art == CGEventType::TapDisabledByTimeout || art == CGEventType::TapDisabledByUserInput {
        if let Some(a) = &lage.abgriff {
            CGEvent::tap_enable(a, true);
        }
        let signal = kuerzel.aussetzer();
        drop(kuerzel);
        if let Some(s) = signal {
            (lage.melden)(s);
        }
        return e.as_ptr();
    }
    let zahl = |f| CGEvent::integer_value_field(Some(ereignis), f);
    let druck = match art {
        CGEventType::KeyDown => Druck::Ab { wiederholt: zahl(CGEventField::KeyboardEventAutorepeat) != 0 },
        CGEventType::KeyUp => Druck::Auf,
        _ => return e.as_ptr(),
    };
    let zusatz = CGEvent::flags(Some(ereignis)).0;
    let (signal, verschlucken) = kuerzel.druck(druck, zahl(CGEventField::KeyboardEventKeycode) as u16, zusatz);
    drop(kuerzel);
    if let Some(s) = signal {
        (lage.melden)(s);
    }
    if !verschlucken && matches!(druck, Druck::Ab { .. }) {
        super::einfuegen::fremde_taste();
    }
    if verschlucken { std::ptr::null_mut() } else { e.as_ptr() }
}

/// Startet den Abgriff. Scheitert, solange die Bedienungshilfen nicht freigegeben sind.
pub fn horchen(kuerzel: Arc<Mutex<Kuerzel>>, melden: impl Fn(Signal) + Send + 'static) -> Result<(), String> {
    let (fertig, warten) = mpsc::channel();
    std::thread::Builder::new()
        .name("tasten".into())
        .spawn(move || {
            let lage = Box::into_raw(Box::new(Lage { kuerzel, melden: Box::new(melden), abgriff: None }));
            let maske = 1u64 << CGEventType::KeyDown.0 | 1u64 << CGEventType::KeyUp.0;
            // SAFETY: `lage` wird erst freigegeben, wenn kein Abgriff mehr besteht.
            unsafe {
                let abgriff = CGEvent::tap_create(
                    CGEventTapLocation::SessionEventTap,
                    CGEventTapPlacement::HeadInsertEventTap,
                    CGEventTapOptions::Default,
                    maske,
                    Some(ereignis),
                    lage.cast(),
                );
                let quelle = abgriff.as_deref().and_then(|a| CFMachPort::new_run_loop_source(None, Some(a), 0));
                let (Some(abgriff), Some(quelle), Some(schleife)) = (abgriff, quelle, CFRunLoop::current()) else {
                    drop(Box::from_raw(lage));
                    let _ = fertig.send(false);
                    return;
                };
                (*lage).abgriff = Some(abgriff.clone());
                schleife.add_source(Some(&quelle), kCFRunLoopCommonModes);
                CGEvent::tap_enable(&abgriff, true);
                let _ = fertig.send(true);
                CFRunLoop::run();
            }
        })
        .map_err(|e| e.to_string())?;
    if warten.recv().unwrap_or(false) { Ok(()) } else { Err("Für die Tastenkombination fehlt die Freigabe. Klick im Vellum-Menü auf „Schreiben in Apps“.".into()) }
}
