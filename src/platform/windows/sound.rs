//! Reproducción del sonido de obturador con Win32 Media Audio.

use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

/// Reproduce `wav` sin bloquear.
///
/// `wav` debe ser PCM válido y vivir todo el proceso: con `SND_MEMORY` y
/// `SND_ASYNC`, el sistema sigue leyendo la memoria después de volver. El
/// hilo es corto y propio para que el despacho de la captura y la UI nunca
/// toquen Win32.
pub fn play_sound(wav: &'static [u8]) {
    // Quedarse sin sonido (o sin hilo) nunca puede romper una captura.
    let _ = std::thread::Builder::new()
        .name("capturador-sound".into())
        .spawn(move || {
            // SAFETY: `wav` es PCM válido y vive en un `OnceLock` estático todo
            // el proceso, como exige SND_MEMORY con SND_ASYNC; con SND_MEMORY,
            // `hmod` debe ser NULL.
            unsafe {
                PlaySoundW(
                    wav.as_ptr().cast(),
                    std::ptr::null_mut(),
                    SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                );
            }
        });
}
