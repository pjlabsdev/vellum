//! Lässt etwas auf einem anderen Faden laufen und wartet auf das Ergebnis, aber nicht länger als erlaubt.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// Der Auftrag und der Platz für sein Ergebnis liegen beim Wartenden; hier steht nur, wo, und wie er auszuführen ist.
struct Dort(*mut (), unsafe fn(*mut ()));

// SAFETY: Der Wartende rührt beides nicht an, solange der andere Faden damit arbeitet, siehe `ausfuehren`.
unsafe impl Send for Dort {}

/// # Safety
/// `platz` muss auf ein gültiges Paar dieses Typs zeigen, das gerade niemand sonst benutzt.
unsafe fn tun<F: FnOnce() -> R, R>(platz: *mut ()) {
    // SAFETY: zugesichert.
    let (tat, r) = unsafe { &mut *platz.cast::<(Option<F>, Option<R>)>() };
    *r = tat.take().map(|t| t());
}

/// `senden` gibt den Auftrag an den anderen Faden. Kommt er dort in `geduld` nicht an die Reihe, ist er zurückgezogen und läuft auch später
/// nicht mehr: Text, der verspätet noch in ein Feld fiele, wäre schlimmer als keiner. Hat er begonnen, wird sein Ende abgewartet.
///
/// # Safety
/// Was `tat` benutzt und zurückgibt, muss der andere Faden benutzen dürfen, solange dieser hier wartet.
pub unsafe fn ausfuehren<R, F: FnOnce() -> R>(geduld: Duration, senden: impl FnOnce(Box<dyn Fn() + Send>), tat: F) -> Option<R> {
    let mut platz: (Option<F>, Option<R>) = (Some(tat), None);
    let ort = &raw mut platz;
    let dort = Dort(ort.cast(), tun::<F, R>);
    let vergeben = Arc::new(AtomicBool::new(false));
    let (fertig, warten) = mpsc::channel();
    let dabei = vergeben.clone();
    senden(Box::new(move || {
        let dort = &dort;
        if !dabei.swap(true, Ordering::AcqRel) {
            // SAFETY: Nur wer zuerst kommt, darf an `platz`. Der Wartende geht erst nach der Meldung weiter.
            unsafe { (dort.1)(dort.0) };
            let _ = fertig.send(());
        }
    }));
    if warten.recv_timeout(geduld).is_err() && vergeben.swap(true, Ordering::AcqRel) {
        let _ = warten.recv();
    }
    // SAFETY: Der andere Faden ist fertig oder kommt nicht mehr daran.
    unsafe { (*ort).1.take() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::{sleep, spawn};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn laeuft_dort_und_bringt_das_ergebnis() {
        let (hier, wort) = (std::thread::current().id(), String::from("Hallo"));
        // SAFETY: Alles darin ist `Send`.
        let r = unsafe { ausfuehren(MS(5000), |a| drop(spawn(a)), || (std::thread::current().id(), wort.len())) };
        let (dort, n) = r.unwrap();
        assert!(dort != hier && n == 5);
    }

    #[test]
    fn zu_spaet_laeuft_nicht_mehr() {
        let (mut lief, mut faden) = (false, None);
        // SAFETY: wie oben.
        let r = unsafe { ausfuehren(MS(10), |a| faden = Some(spawn(move || { sleep(MS(100)); a() })), || lief = true) };
        faden.unwrap().join().unwrap();
        assert!(r.is_none() && !lief);
    }

    #[test]
    fn begonnen_wird_zu_ende_gewartet() {
        // SAFETY: wie oben.
        let r = unsafe { ausfuehren(MS(30), |a| drop(spawn(a)), || { sleep(MS(150)); 7 }) };
        assert_eq!(r, Some(7));
    }

    #[test]
    fn verworfener_auftrag_haengt_nicht() {
        // SAFETY: wie oben.
        assert_eq!(unsafe { ausfuehren(MS(5000), drop, || 1) }, None);
    }
}
