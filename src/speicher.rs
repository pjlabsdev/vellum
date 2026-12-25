//! Speicher, der nach dem Entladen eines Modells wirklich wieder frei ist. `malloc` von macOS behält Freigegebenes für später und nimmt für
//! das nächste Laden trotzdem neuen: 110 MB nach dem Start wurden so 405 MB nach dem ersten und 674 MB nach dem zweiten Laden des genauen
//! Modells. Große Stücke, vor allem die Gewichte, kommen deshalb direkt vom System und gehen beim Freigeben sofort dorthin zurück.
use std::alloc::{GlobalAlloc, Layout, System};

/// Ab hier lohnt der Weg über das System. Was beim Erkennen laufend entsteht, ist kleiner.
#[cfg(unix)]
const GROSS: usize = 2 << 20;

pub struct Speicher;

#[cfg(unix)]
unsafe extern "C" {
    fn mmap(ort: *mut u8, laenge: usize, schutz: i32, art: i32, datei: i32, ab: i64) -> *mut u8;
    fn munmap(ort: *mut u8, laenge: usize) -> i32;
}

/// Seiten sind mindestens 4096 Bytes groß, mehr Ausrichtung verlangt hier niemand.
#[cfg(unix)]
fn gross(l: &Layout) -> bool {
    l.size() >= GROSS && l.align() <= 4096
}

// SAFETY: Welcher der beiden Wege gilt, hängt nur von der Größe ab, und die ist beim Freigeben dieselbe wie beim Belegen.
unsafe impl GlobalAlloc for Speicher {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        #[cfg(unix)]
        if gross(&l) {
            const PRIVAT_OHNE_DATEI: i32 = if cfg!(target_os = "macos") { 0x1002 } else { 0x22 };
            // SAFETY: Eine neue Abbildung ohne Vorgaben, lesbar und schreibbar.
            let p = unsafe { mmap(std::ptr::null_mut(), l.size(), 3, PRIVAT_OHNE_DATEI, -1, 0) };
            return if p.addr() == usize::MAX { std::ptr::null_mut() } else { p };
        }
        unsafe { System.alloc(l) }
    }

    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        #[cfg(unix)]
        if gross(&l) {
            // Neue Seiten sind schon leer.
            return unsafe { self.alloc(l) };
        }
        unsafe { System.alloc_zeroed(l) }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        #[cfg(unix)]
        if gross(&l) {
            unsafe { munmap(p, l.size()) };
            return;
        }
        unsafe { System.dealloc(p, l) }
    }
}

/// Bittet `malloc`, auch von den kleinen Stücken zurückzugeben, was frei ist.
pub fn zurueckgeben() {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, ziel: usize) -> usize;
        }
        // SAFETY: Null steht für alle Bereiche, 0 für so viel wie möglich. Belegtes bleibt unberührt.
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn waechst_ueber_die_grenze_und_zurueck() {
        let mut v: Vec<u32> = (0..100_000).collect();
        v.extend(100_000..3_000_000);
        assert!(v.iter().enumerate().all(|(i, x)| i as u32 == *x));
        v.truncate(10);
        v.shrink_to_fit();
        assert_eq!(v, (0..10).collect::<Vec<_>>());
        assert!(vec![0u8; 5 << 20].iter().all(|x| *x == 0));
    }
}
