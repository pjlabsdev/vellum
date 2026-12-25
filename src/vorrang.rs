//! Vorrang für die Fäden, auf deren Ergebnis jemand wartet. Ohne ihn teilt sich ein Diktat die schnellen Kerne mit allem, was nebenher rechnet.

/// Der laufende Faden zählt ab jetzt wie die Antwort auf eine Eingabe. `VELLUM_VORRANG=0` lässt ihn, wie er ist.
pub fn nehmen() {
    #[cfg(target_os = "macos")]
    if std::env::var_os("VELLUM_VORRANG").is_none_or(|v| v != "0") {
        unsafe extern "C" {
            fn pthread_set_qos_class_self_np(klasse: std::ffi::c_uint, abstand: std::ffi::c_int) -> std::ffi::c_int;
        }
        /// `QOS_CLASS_USER_INTERACTIVE` aus `sys/qos.h`.
        const EINGABE: std::ffi::c_uint = 0x21;
        // SAFETY: Betrifft nur den laufenden Faden; schlägt es fehl, bleibt alles beim Alten.
        unsafe { pthread_set_qos_class_self_np(EINGABE, 0) };
    }
}
