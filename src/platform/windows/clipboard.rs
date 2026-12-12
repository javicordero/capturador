//! Portapapeles Win32: ventana propietaria oculta, bloques `HGLOBAL` y
//! transferencia de formatos.
//!
//! Los tipos nativos (`HWND`, `HGLOBAL`) no salen de este módulo: el llamador
//! ve [`ClipboardOwner`] y [`ClipboardBlock`] opacos y solo aporta los bytes de
//! cada formato a través de [`ClipboardBlock::with_len`].

use std::{ptr, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HGLOBAL, HWND},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
            RegisterClipboardFormatW, SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT},
    },
    UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
};

use crate::platform::ClipboardFormat;

/// Propietario del portapapeles: la ventana oculta que Windows asocia a la
/// publicación. Es opaco fuera de la fachada y solo vive mientras dura
/// [`with_clipboard_owner`].
pub struct ClipboardOwner(HWND);

/// Crea la ventana oculta propietaria y ejecuta `write` con ella.
///
/// La ventana se destruye siempre al terminar, haya éxito o error.
pub fn with_clipboard_owner<R>(
    write: impl FnOnce(&ClipboardOwner) -> Result<R, String>,
) -> Result<R, String> {
    // SAFETY: use an existing system class without callbacks or pointers; this hidden
    // HWND is exclusively owned by this worker and needed only for eager publication.
    unsafe {
        let owner = CreateWindowExW(
            0,
            windows_sys::w!("STATIC"),
            windows_sys::w!(""),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            ptr::null_mut(),
            ptr::null_mut(),
            std::ptr::null(),
        );
        if owner.is_null() {
            return Err("No se pudo crear el propietario del portapapeles".into());
        }
        let result = write(&ClipboardOwner(owner));
        DestroyWindow(owner);
        result
    }
}

/// Secuencia actual del portapapeles del escritorio.
pub fn clipboard_sequence() -> u32 {
    // SAFETY: this reads the current desktop's clipboard sequence without touching its content.
    unsafe { GetClipboardSequenceNumber() }
}

/// Bloque de memoria global con los bytes ya serializados de un formato.
///
/// La propiedad pasa a Windows solo tras un `SetClipboardData` correcto; si el
/// bloque no se transfiere, `Drop` lo libera.
pub struct ClipboardBlock(HGLOBAL);

/// Desbloquea la memoria global al salir del ámbito, también por pánico.
struct GlobalLockGuard(HGLOBAL);

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        // SAFETY: el guard solo existe tras un `GlobalLock` correcto del mismo
        // bloque, que sigue vivo mientras dure el préstamo.
        unsafe {
            GlobalUnlock(self.0);
        }
    }
}

impl ClipboardBlock {
    /// Reserva un bloque móvil de `len` bytes y lo rellena en sitio, para que
    /// los llamadores que pueden escribir sus bytes directamente (DIB y PNG)
    /// eviten un `Vec` intermedio y un `memcpy` completo.
    pub fn with_len(
        len: usize,
        fill: impl FnOnce(&mut [u8]) -> Result<(), String>,
    ) -> Result<Self, String> {
        if len == 0 {
            return Err("Bloque de portapapeles vacío".into());
        }
        // SAFETY: movable memory is locked for the bounded fill, and released by Drop on failure.
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, len);
            if h.is_null() {
                return Err("Sin memoria para el portapapeles".into());
            }
            let block = Self(h);
            let dest = GlobalLock(h).cast::<u8>();
            if dest.is_null() {
                return Err("No se pudo bloquear la memoria global".into());
            }
            // El guard desbloquea también si `fill` entra en pánico.
            let _lock = GlobalLockGuard(h);
            let buffer = std::slice::from_raw_parts_mut(dest, len);
            // GlobalAlloc memory is not zeroed; DIB headers/padding and any
            // future format with gaps rely on zero bytes.
            buffer.fill(0);
            fill(buffer)?;
            Ok(block)
        }
    }

    /// Ejecuta `read` con el bloque bloqueado en solo lectura durante la
    /// llamada. Permite derivar un formato del portapapeles de otro ya
    /// materializado (por ejemplo `CF_DIBV5` desde `CF_DIB`) sin conservar a
    /// la vez el búfer fuente original.
    ///
    /// `len` es la longitud lógica escrita por [`Self::with_len`]: el bloque
    /// puede ser mayor por el redondeo del asignador.
    pub fn with_bytes<R>(&self, len: usize, read: impl FnOnce(&[u8]) -> R) -> Result<R, String> {
        // SAFETY: the handle is owned by this block and stays alive during the
        // read; the first `len` bytes were initialized by with_len and the lock
        // covers exactly them. The guard releases the lock even on panic.
        unsafe {
            let ptr = GlobalLock(self.0).cast::<u8>();
            if ptr.is_null() {
                return Err("No se pudo bloquear la memoria global".into());
            }
            let _lock = GlobalLockGuard(self.0);
            let bytes = std::slice::from_raw_parts(ptr, len);
            Ok(read(bytes))
        }
    }

    /// Copia los bytes del bloque para las pruebas de serialización.
    #[cfg(test)]
    pub fn bytes(&self) -> Vec<u8> {
        // SAFETY: test-only read of our own block; the lock covers the copy.
        unsafe {
            let ptr = GlobalLock(self.0).cast::<u8>();
            let size = windows_sys::Win32::System::Memory::GlobalSize(self.0);
            let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
            GlobalUnlock(self.0);
            bytes
        }
    }
}

impl Drop for ClipboardBlock {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a non-null block here has not been transferred to Win32.
            unsafe {
                GlobalFree(self.0);
            }
        }
    }
}

impl ClipboardOwner {
    /// Publica los formatos en el orden recibido dentro de un único
    /// `EmptyClipboard` + `SetClipboardData`. Solo eager: cada bloque llega con
    /// sus bytes ya escritos, nunca vacío (eso pediría renderizado diferido,
    /// imposible sin bomba de mensajes).
    ///
    /// `expected_sequence` es la secuencia leída antes de preparar los datos;
    /// tras abrir el portapapeles debe seguir siendo la misma.
    pub fn publish(
        &self,
        expected_sequence: u32,
        formats: &mut [(ClipboardFormat, ClipboardBlock)],
    ) -> Result<(), String> {
        // Resolve every native id before touching the clipboard: a registration
        // failure must not leave it empty or half written.
        let native = formats
            .iter()
            .map(|(format, _)| format.native())
            .collect::<Result<Vec<_>, _>>()?;
        let mut opened = None;
        for attempt in 0..10 {
            // SAFETY: self.0 is a live HWND controlled by this worker during the operation.
            if unsafe { OpenClipboard(self.0) } != 0 {
                opened = Some(Open);
                break;
            }
            if attempt != 9 {
                thread::sleep(Duration::from_millis(15));
            }
        }
        let _open = opened.ok_or("Portapapeles ocupado; vuelve a pulsar la acción de copia")?;
        sequence_unchanged(expected_sequence, clipboard_sequence())?;
        // SAFETY: clipboard is exclusively open on this thread. Transfer each valid HGLOBAL once.
        unsafe {
            if EmptyClipboard() == 0 {
                return Err("No se pudo vaciar el portapapeles".into());
            }
            let mut failed: Vec<&'static str> = Vec::new();
            for ((_, block), (format, name)) in formats.iter_mut().zip(native) {
                debug_assert!(
                    !block.0.is_null(),
                    "{name} llegó sin datos: la publicación es solo eager (nada de SetClipboardData(fmt, NULL))"
                );
                if SetClipboardData(format, block.0).is_null() {
                    failed.push(name);
                } else {
                    block.0 = ptr::null_mut();
                }
            }
            if !failed.is_empty() {
                return Err(format!(
                    "Portapapeles parcial (formatos rechazados: {}); vuelve a pulsar la acción de copia",
                    failed.join(", ")
                ));
            }
        }
        Ok(())
    }
}

impl ClipboardFormat {
    /// Identificador Win32 y nombre para los mensajes de error.
    fn native(self) -> Result<(u32, &'static str), String> {
        Ok(match self {
            Self::FileList => (u32::from(CF_HDROP), "CF_HDROP"),
            Self::Png => (registered("PNG")?, "PNG"),
            Self::DibV5 => (u32::from(CF_DIBV5), "CF_DIBV5"),
            Self::Dib => (u32::from(CF_DIB), "CF_DIB"),
            Self::UnicodeText => (u32::from(CF_UNICODETEXT), "CF_UNICODETEXT"),
            Self::PreferredDropEffect => {
                (registered("Preferred DropEffect")?, "Preferred DropEffect")
            }
            Self::CanUploadToCloudClipboard => (
                registered("CanUploadToCloudClipboard")?,
                "CanUploadToCloudClipboard",
            ),
            Self::CanIncludeInClipboardHistory => (
                registered("CanIncludeInClipboardHistory")?,
                "CanIncludeInClipboardHistory",
            ),
        })
    }
}

fn registered(name: &str) -> Result<u32, String> {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: wide is NUL terminated and lives through the call.
    let id = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
    if id == 0 {
        Err(format!("No se pudo registrar {name}"))
    } else {
        Ok(id)
    }
}

struct Open;
impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: Open is constructed only on the owning thread after a successful open.
        unsafe {
            CloseClipboard();
        }
    }
}

/// Decide si la publicación puede continuar: la secuencia leída tras abrir el
/// portapapeles debe coincidir con la que el llamador leyó antes de preparar los
/// datos.
///
/// La igualdad protege la carrera en todos los casos, incluido `0`: si otro
/// programa escribió, el contador se incrementó y los valores difieren. Un cero
/// actual solo se acepta si la lectura previa también fue cero (nada ha cambiado
/// aún); y como `OpenClipboard` ya exige `WINSTA_ACCESSCLIPBOARD`, un cero leído
/// después de abrirlo no puede ser el fallo documentado de acceso, sino el valor
/// inicial de la estación.
fn sequence_unchanged(expected: u32, current: u32) -> Result<(), String> {
    if current == expected {
        Ok(())
    } else {
        Err("Otro programa cambió el portapapeles; vuelve a pulsar la acción de copia".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_zero_allows_the_first_publish_of_a_fresh_session() {
        // El contador por estación arranca en cero: la primera copia de una
        // sesión recién iniciada ve 0 en ambos lados y debe permitirse.
        assert!(sequence_unchanged(0, 0).is_ok());
        // Sin cambios, cualquier valor coincide y se permite.
        assert!(sequence_unchanged(7, 7).is_ok());
    }

    /// Un pánico dentro de `read` no deja el bloque global bloqueado: el guard
    /// RAII lo desbloquea al desenrollar.
    #[test]
    fn with_bytes_unlocks_after_a_panic_in_read() {
        let block = ClipboardBlock::with_len(4, |bytes| {
            bytes.copy_from_slice(&[1, 2, 3, 4]);
            Ok(())
        })
        .expect("bloque reservado");
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = block.with_bytes(4, |_| panic!("fallo simulado"));
        }));
        assert!(outcome.is_err(), "el pánico se propaga");
        // Si el guard no hubiera desbloqueado, este desbloqueo acertaría.
        let still_locked = unsafe { GlobalUnlock(block.0) } != 0;
        assert!(!still_locked, "el guard desbloqueó durante el pánico");
    }

    #[test]
    fn sequence_change_after_another_writer_is_rejected() {
        // Otro escritor tocó el portapapeles entre la lectura y la transferencia.
        assert!(sequence_unchanged(7, 8).is_err());
        assert!(sequence_unchanged(0, 1).is_err());
        // Un cero actual con lectura previa distinta de cero es una lectura
        // fallida (o un contador reiniciado): se rechaza, no se publica a ciegas.
        assert!(sequence_unchanged(7, 0).is_err());
    }
}
