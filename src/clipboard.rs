//! Publicación al portapapeles **solo eager**.
//!
//! Cada formato se materializa en su propio `HGLOBAL` y se entrega a `SetClipboardData` una
//! única vez, con los bytes ya escritos. Este módulo **nunca** llama a
//! `SetClipboardData(formato, NULL)` ni usa renderizado diferido (`WM_RENDERFORMAT`): el
//! propietario del portapapeles (la ventana que pasa el hub) se crea y se destruye sin bomba de
//! mensajes, así que una petición diferida jamás llegaría a atenderse y el portapapeles quedaría
//! con formatos que no resuelven a nada. Si un formato no se puede materializar (memoria, DIB con
//! píxeles incompletos…) se devuelve `Err` antes de abrir el portapapeles; y si Windows rechaza
//! algún `Set` ya dentro de la transacción, el error nombra los formatos rechazados. En ningún
//! caso hay un respaldo diferido.
//!
//! La propiedad del `HGLOBAL` pasa a Windows solo tras un `Set` correcto; si el `Set` falla, el
//! bloque se libera en `Memory::drop`. El orden de los formatos y esa semántica no cambian.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "serialización del portapapeles ejercitada por las pruebas; el binario usa un subconjunto"
    )
)]
use std::{
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr, thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{HGLOBAL, HWND},
    System::{
        DataExchange::*,
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT},
    },
};

struct Memory(HGLOBAL);
impl Memory {
    fn new(bytes: &[u8]) -> Result<Self, String> {
        Self::with_len(bytes.len(), |dest| {
            dest.copy_from_slice(bytes);
            Ok(())
        })
    }

    /// Allocates one movable `HGLOBAL` and fills it in place, so callers that
    /// can write their bytes directly avoid an intermediate `Vec` plus a full
    /// `memcpy` (the DIB and PNG paths below).
    fn with_len(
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
            let buffer = std::slice::from_raw_parts_mut(dest, len);
            // GlobalAlloc memory is not zeroed; DIB headers/padding and any
            // future format with gaps rely on zero bytes.
            buffer.fill(0);
            let filled = fill(buffer);
            GlobalUnlock(h);
            filled?;
            Ok(block)
        }
    }

    /// Reads `path` straight into a movable `HGLOBAL`, without a `Vec` copy.
    fn from_file(path: &Path) -> Result<Self, String> {
        let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
        let len = file
            .metadata()
            .map_err(|e| e.to_string())?
            .len()
            .try_into()
            .map_err(|_| "El PNG es demasiado grande para el portapapeles".to_string())?;
        Self::with_len(len, |dest| {
            use std::io::Read;
            file.read_exact(dest).map_err(|e| e.to_string())
        })
    }

    /// Builds a `CF_DIB`/`CF_DIBV5` directly in the clipboard block.
    fn from_dib(width: u32, height: u32, rgba: &[u8], v5: bool) -> Result<Self, String> {
        let len = dib_len(width, height, v5)?;
        Self::with_len(len, |dest| dib_into(dest, width, height, rgba, v5))
    }

    #[cfg(test)]
    fn copy_bytes(&self) -> Vec<u8> {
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
impl Drop for Memory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a non-null block here has not been transferred to Win32.
            unsafe {
                windows_sys::Win32::Foundation::GlobalFree(self.0);
            }
        }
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

pub(crate) fn dropfiles(paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    // DROPFILES on both architectures: DWORD offset, POINT, BOOL fNC, BOOL fWide.
    let mut bytes = vec![0; 20];
    bytes[0] = 20;
    bytes[16] = 1;
    for path in paths {
        if !path.is_absolute() {
            return Err("CF_HDROP requiere rutas absolutas".into());
        }
        for unit in path.as_os_str().encode_wide() {
            if unit == 0 {
                return Err("Ruta con NUL".into());
            }
            bytes.extend(unit.to_le_bytes());
        }
        bytes.extend([0, 0]);
    }
    bytes.extend([0, 0]);
    Ok(bytes)
}

/// Bytes totales de un DIB (cabecera + filas con relleno), sin asignarlos.
fn dib_len(width: u32, height: u32, v5: bool) -> Result<usize, String> {
    let w = i32::try_from(width).map_err(|e| e.to_string())?;
    let h = i32::try_from(height).map_err(|e| e.to_string())?;
    if w <= 0 || h <= 0 {
        return Err("Bitmap sin área".into());
    }
    let (wi, hi) = (w as usize, h as usize);
    let pixel = if v5 { 4 } else { 3 };
    let pitch = (wi
        .checked_mul(pixel)
        .and_then(|n| n.checked_add(3))
        .ok_or("Fila demasiado grande")?)
        & !3;
    let size = pitch
        .checked_mul(hi)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or("DIB demasiado grande")?;
    let header = if v5 { 124 } else { 40 };
    (header as usize)
        .checked_add(size as usize)
        .ok_or_else(|| "DIB demasiado grande".to_string())
}

/// Serializa RGBA (arriba→abajo, exactamente `width*height*4` bytes) como
/// `BITMAPINFOHEADER`/`BITMAPV5HEADER` + filas BGR de abajo arriba con relleno a múltiplo de 4.
/// Escribe en `data` ya reservado; un búfer de otra longitud o píxeles incompletos se rechazan.
fn dib_into(data: &mut [u8], width: u32, height: u32, rgba: &[u8], v5: bool) -> Result<(), String> {
    let w = i32::try_from(width).map_err(|e| e.to_string())?;
    let h = i32::try_from(height).map_err(|e| e.to_string())?;
    if w <= 0 || h <= 0 {
        return Err("Bitmap sin área".into());
    }
    let (wi, hi) = (w as usize, h as usize);
    let expected = wi
        .checked_mul(hi)
        .and_then(|n| n.checked_mul(4))
        .ok_or("DIB demasiado grande")?;
    if rgba.len() != expected {
        return Err(format!(
            "Píxeles incompletos: {} bytes para {w}x{h} RGBA (se esperaban {expected})",
            rgba.len()
        ));
    }
    let pixel = if v5 { 4 } else { 3 };
    let pitch = (wi
        .checked_mul(pixel)
        .and_then(|n| n.checked_add(3))
        .ok_or("Fila demasiado grande")?)
        & !3;
    let size = pitch
        .checked_mul(hi)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or("DIB demasiado grande")?;
    let header = if v5 { 124 } else { 40 };
    let total = (header as usize)
        .checked_add(size as usize)
        .ok_or("DIB demasiado grande")?;
    if data.len() != total {
        return Err(format!(
            "Búfer DIB de {} bytes; se esperaban {total}",
            data.len()
        ));
    }
    let mut put = |at: usize, n: u32| data[at..at + 4].copy_from_slice(&n.to_le_bytes());
    put(0, header);
    put(4, width);
    put(8, height);
    put(12, 1 | (pixel as u32 * 8) << 16);
    put(20, size);
    if v5 {
        put(16, 3); // BI_BITFIELDS, BGRA bytes; images are opaque.
        put(40, 0x00ff0000);
        put(44, 0x0000ff00);
        put(48, 0x000000ff);
        put(52, 0xff000000);
        put(56, 0x73524742); // LCS_sRGB
        put(108, 4); // LCS_GM_IMAGES
    }
    for (out, row) in data[header as usize..]
        .chunks_exact_mut(pitch)
        .zip(rgba.chunks_exact(wi * 4).rev())
    {
        for (out_px, in_px) in out
            .chunks_exact_mut(pixel)
            .take(wi)
            .zip(row.as_chunks::<4>().0.iter())
        {
            out_px[..3].copy_from_slice(&[in_px[2], in_px[1], in_px[0]]);
            if v5 {
                out_px[3] = 255;
            }
        }
    }
    Ok(())
}

/// Serializa a un `Vec` nuevo. Se conserva para pruebas y para llamadores que
/// necesiten los bytes en memoria; la publicación usa `Memory::from_dib`.
fn dib(width: u32, height: u32, rgba: &[u8], v5: bool) -> Result<Vec<u8>, String> {
    let total = dib_len(width, height, v5)?;
    let mut data = Vec::new();
    data.try_reserve_exact(total).map_err(|e| e.to_string())?;
    data.resize(total, 0);
    dib_into(&mut data, width, height, rgba, v5)?;
    Ok(data)
}

/// Secuencia actual del portapapeles del escritorio.
///
/// `GetClipboardSequenceNumber` devuelve `0` cuando la estación de ventanas no
/// concede `WINSTA_ACCESSCLIPBOARD`, pero el contador, que es por estación,
/// **también arranca en cero**: en una sesión recién iniciada, sin ninguna
/// escritura previa, `0` es un valor legítimo. Por eso `0` no se trata como
/// fallo: el guard compara la lectura previa con la actual y solo rechaza si
/// difieren (ver [`sequence_unchanged`]).
pub fn sequence() -> u32 {
    // SAFETY: this reads the current desktop's clipboard sequence without touching its content.
    unsafe { GetClipboardSequenceNumber() }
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

pub fn publish(
    owner: HWND,
    paths: &[PathBuf],
    last: &Path,
    expected_sequence: u32,
) -> Result<(), String> {
    if paths.is_empty() {
        return Err("No hay capturas para copiar".into());
    }
    let pixels = image::ImageReader::open(last)
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let formats = [
        (
            u32::from(CF_HDROP),
            "CF_HDROP",
            Memory::new(&dropfiles(paths)?)?,
        ),
        (registered("PNG")?, "PNG", Memory::from_file(last)?),
        (
            u32::from(CF_DIBV5),
            "CF_DIBV5",
            Memory::from_dib(pixels.width(), pixels.height(), &pixels, true)?,
        ),
        (
            u32::from(CF_DIB),
            "CF_DIB",
            Memory::from_dib(pixels.width(), pixels.height(), &pixels, false)?,
        ),
        (
            registered("Preferred DropEffect")?,
            "Preferred DropEffect",
            Memory::new(&1u32.to_le_bytes())?,
        ),
        (
            registered("CanUploadToCloudClipboard")?,
            "CanUploadToCloudClipboard",
            Memory::new(&0u32.to_le_bytes())?,
        ),
        (
            registered("CanIncludeInClipboardHistory")?,
            "CanIncludeInClipboardHistory",
            Memory::new(&0u32.to_le_bytes())?,
        ),
    ];
    // The two DIBs are already in their clipboard blocks; release the decoded
    // RGBA before the transfer (and any retry) keeps it alive.
    drop(pixels);
    transfer(owner, expected_sequence, formats)
}

fn path_lines(paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    if paths.is_empty() {
        return Err("Selecciona al menos una captura".into());
    }
    let mut utf16 = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        if !path.is_absolute() {
            return Err("La ruta no es absoluta".into());
        }
        if index != 0 {
            utf16.extend([13, 0, 10, 0]);
        }
        for unit in path.as_os_str().encode_wide() {
            if matches!(unit, 0 | 10 | 13) {
                return Err("Ruta con caracteres no válidos".into());
            }
            utf16.extend(unit.to_le_bytes());
        }
    }
    utf16.extend([0, 0]);
    Ok(utf16)
}

pub fn publish_paths(owner: HWND, paths: &[PathBuf], expected_sequence: u32) -> Result<(), String> {
    let formats = [
        (
            u32::from(CF_UNICODETEXT),
            "CF_UNICODETEXT",
            Memory::new(&path_lines(paths)?)?,
        ),
        (
            registered("CanUploadToCloudClipboard")?,
            "CanUploadToCloudClipboard",
            Memory::new(&0u32.to_le_bytes())?,
        ),
        (
            registered("CanIncludeInClipboardHistory")?,
            "CanIncludeInClipboardHistory",
            Memory::new(&0u32.to_le_bytes())?,
        ),
    ];
    transfer(owner, expected_sequence, formats)
}

/// Publica los formatos en el orden recibido dentro de un único `EmptyClipboard` +
/// `SetClipboardData`. Solo eager: cada entrada llega con su `HGLOBAL` ya relleno, nunca con
/// `NULL` (eso pediría renderizado diferido, imposible sin bomba de mensajes).
///
/// `expected_sequence` es el valor de [`sequence`] leído antes de preparar los datos. `0` es
/// válido (contador inicial de una estación recién arrancada): el guard compara por igualdad
/// con la lectura hecha tras abrir el portapapeles y rechaza cualquier cambio ajeno.
fn transfer<const N: usize>(
    owner: HWND,
    expected_sequence: u32,
    mut formats: [(u32, &'static str, Memory); N],
) -> Result<(), String> {
    if owner.is_null() {
        return Err("Falta la ventana propietaria del portapapeles".into());
    }
    let mut opened = None;
    for attempt in 0..10 {
        // SAFETY: owner is a live HWND controlled by the process during this operation.
        if unsafe { OpenClipboard(owner) } != 0 {
            opened = Some(Open);
            break;
        }
        if attempt != 9 {
            thread::sleep(Duration::from_millis(15));
        }
    }
    let _open = opened.ok_or("Portapapeles ocupado; vuelve a pulsar la acción de copia")?;
    sequence_unchanged(expected_sequence, sequence())?;
    // SAFETY: clipboard is exclusively open on this thread. Transfer each valid HGLOBAL once.
    unsafe {
        if EmptyClipboard() == 0 {
            return Err("No se pudo vaciar el portapapeles".into());
        }
        let mut failed: Vec<&'static str> = Vec::new();
        for (format, name, mem) in &mut formats {
            debug_assert!(
                !mem.0.is_null(),
                "{name} llegó sin datos: la publicación es solo eager (nada de SetClipboardData(fmt, NULL))"
            );
            if SetClipboardData(*format, mem.0).is_null() {
                failed.push(*name);
            } else {
                mem.0 = ptr::null_mut();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn word(data: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
    }

    fn half(data: &[u8], at: usize) -> u16 {
        u16::from_le_bytes(data[at..at + 2].try_into().unwrap())
    }

    /// Ancho de fila en bytes, redondeado a múltiplo de 4 como exige un DIB.
    fn pitch(width: u32, pixel: usize) -> usize {
        (width as usize * pixel + 3) & !3
    }

    /// RGBA arriba→abajo, con un patrón distinto por píxel para detectar filas desordenadas.
    fn rgba_grid(width: u32, height: u32) -> Vec<u8> {
        (0..height)
            .flat_map(|y| {
                (0..width)
                    .flat_map(move |x| [x as u8, y as u8, (x as u8).wrapping_add(y as u8), 200])
            })
            .collect()
    }

    #[test]
    fn direct_dib_memory_matches_the_vec_builder() {
        let rgba = rgba_grid(7, 3);
        for v5 in [false, true] {
            let expected = dib(7, 3, &rgba, v5).unwrap();
            let direct = Memory::from_dib(7, 3, &rgba, v5).unwrap().copy_bytes();
            assert_eq!(direct, expected, "DIB directo != DIB en Vec (v5={v5})");
        }
        assert!(Memory::from_dib(2, 2, &[0; 15], false).is_err());
    }

    #[test]
    fn file_memory_matches_the_file_bytes_without_an_intermediate_vec() {
        let path = std::env::temp_dir().join(format!(
            "capturador-clipboard-direct-{}.bin",
            std::process::id()
        ));
        let bytes = (0..4096u32).map(|i| (i % 251) as u8).collect::<Vec<_>>();
        std::fs::write(&path, &bytes).unwrap();
        let direct = Memory::from_file(&path).unwrap().copy_bytes();
        let _ = std::fs::remove_file(&path);
        assert_eq!(direct, bytes);
    }

    #[test]
    #[ignore = "sonda de memoria manual: CAPTURADOR_MEM_PROBE=old|new"]
    fn memory_probe_4k_dib() {
        let width = 3840;
        let height = 2160;
        let rgba = vec![0_u8; (width * height * 4) as usize];
        let mode = std::env::var("CAPTURADOR_MEM_PROBE").unwrap_or_else(|_| "new".into());
        for _ in 0..40 {
            if mode == "old" {
                let bytes = dib(width, height, &rgba, true).unwrap();
                let block = Memory::new(&bytes).unwrap();
                drop(block);
                drop(bytes);
            } else {
                let block = Memory::from_dib(width, height, &rgba, true).unwrap();
                drop(block);
            }
            std::thread::sleep(std::time::Duration::from_millis(75));
        }
    }

    #[test]
    fn sequence_zero_allows_the_first_publish_of_a_fresh_session() {
        // El contador por estación arranca en cero: la primera copia de una
        // sesión recién iniciada ve 0 en ambos lados y debe permitirse.
        assert!(sequence_unchanged(0, 0).is_ok());
        // Sin cambios, cualquier valor coincide y se permite.
        assert!(sequence_unchanged(7, 7).is_ok());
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

    #[test]
    fn path_text_is_unicode_with_one_path_per_line() {
        let paths = [PathBuf::from(r"C:\fóto.png"), PathBuf::from(r"D:\東京.png")];
        let bytes = path_lines(&paths).unwrap();
        let words = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .collect::<Vec<_>>();
        assert_eq!(
            String::from_utf16(&words).unwrap(),
            "C:\\fóto.png\r\nD:\\東京.png\0"
        );
        assert!(path_lines(&[]).is_err());
        assert!(path_lines(&[PathBuf::from("archivo.png")]).is_err());
    }
    #[test]
    fn file_list_keeps_order_and_utf16() {
        let names = [PathBuf::from(r"C:\fóto.png"), PathBuf::from(r"D:\東京.png")];
        let bytes = dropfiles(&names).unwrap();
        let tail: Vec<u16> = bytes[20..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .collect();
        assert_eq!(
            String::from_utf16(&tail).unwrap(),
            "C:\\fóto.png\0D:\\東京.png\0\0"
        );
        assert_eq!(&bytes[..4], &[20, 0, 0, 0]);
        assert_eq!(bytes[16], 1);
    }
    #[test]
    fn dib_is_bottom_up_bgr_and_has_required_headers() {
        let pixels = [255, 0, 0, 255, 0, 0, 255, 255];
        assert_eq!(
            &dib(1, 2, &pixels, false).unwrap()[40..],
            &[255, 0, 0, 0, 0, 0, 255, 0]
        );
        assert_eq!(
            &dib(1, 2, &pixels, true).unwrap()[124..],
            &[255, 0, 0, 255, 0, 0, 255, 255]
        );
    }

    #[test]
    fn dib_header_is_a_24_bit_bottom_up_bitmap() {
        for (w, h) in [(3u32, 3u32), (5, 3), (5, 4)] {
            let data = dib(w, h, &rgba_grid(w, h), false).unwrap();
            let size = pitch(w, 3) * h as usize;
            assert_eq!(data.len(), 40 + size, "cabecera + píxeles en {w}x{h}");
            assert_eq!(word(&data, 0), 40, "biSize = BITMAPINFOHEADER");
            assert_eq!(word(&data, 4), w, "biWidth");
            assert_eq!(
                word(&data, 8),
                h,
                "biHeight positivo = filas de abajo arriba"
            );
            assert_eq!(half(&data, 12), 1, "biPlanes");
            assert_eq!(half(&data, 14), 24, "biBitCount");
            assert_eq!(word(&data, 16), 0, "biCompression = BI_RGB");
            assert_eq!(word(&data, 20), size as u32, "biSizeImage = fila * alto");
            assert_eq!(word(&data, 24), 0, "biXPelsPerMeter");
            assert_eq!(word(&data, 28), 0, "biYPelsPerMeter");
            assert_eq!(word(&data, 32), 0, "biClrUsed");
            assert_eq!(word(&data, 36), 0, "biClrImportant");
            for y in 0..h as usize {
                let start = 40 + y * pitch(w, 3);
                let top = h as usize - 1 - y;
                for x in 0..w as usize {
                    let at = start + x * 3;
                    assert_eq!(
                        &data[at..at + 3],
                        &[(x + top) as u8, top as u8, x as u8],
                        "fila {y}, píxel {x} debe ser BGR de ({x}, {top})"
                    );
                }
            }
        }
    }

    #[test]
    fn dib_rows_are_padded_to_a_multiple_of_four_bytes() {
        for w in [3u32, 5] {
            let h = 3u32;
            let data = dib(w, h, &rgba_grid(w, h), false).unwrap();
            let row = pitch(w, 3);
            assert_eq!(row % 4, 0, "la fila debe ser múltiplo de 4");
            assert!(row > w as usize * 3, "w={w} obliga a rellenar");
            for y in 0..h as usize {
                let start = 40 + y * row;
                let used = start + w as usize * 3;
                assert!(
                    data[used..start + row].iter().all(|byte| *byte == 0),
                    "el relleno de la fila {y} (w={w}) debe ser cero"
                );
            }
        }
    }

    #[test]
    fn dib_v5_header_has_masks_cstype_and_graphics_intent() {
        for (w, h) in [(1u32, 1u32), (3, 3), (5, 3)] {
            let data = dib(w, h, &rgba_grid(w, h), true).unwrap();
            let size = w as usize * 4 * h as usize;
            assert_eq!(data.len(), 124 + size, "cabecera + píxeles en {w}x{h}");
            assert_eq!(word(&data, 0), 124, "bV5Size = BITMAPV5HEADER");
            assert_eq!(word(&data, 4), w, "bV5Width");
            assert_eq!(word(&data, 8), h, "bV5Height");
            assert_eq!(half(&data, 12), 1, "bV5Planes");
            assert_eq!(half(&data, 14), 32, "bV5BitCount");
            assert_eq!(word(&data, 16), 3, "bV5Compression = BI_BITFIELDS");
            assert_eq!(word(&data, 20), size as u32, "bV5SizeImage");
            assert_eq!(word(&data, 40), 0x00ff_0000, "bV5RedMask");
            assert_eq!(word(&data, 44), 0x0000_ff00, "bV5GreenMask");
            assert_eq!(word(&data, 48), 0x0000_00ff, "bV5BlueMask");
            assert_eq!(word(&data, 52), 0xff00_0000, "bV5AlphaMask");
            assert_eq!(word(&data, 56), 0x7352_4742, "bV5CSType = LCS_sRGB");
            assert_eq!(word(&data, 108), 4, "bV5Intent = LCS_GM_IMAGES");
            assert_eq!(word(&data, 120), 0, "bV5Reserved");
            assert!(
                data[124..].chunks_exact(4).all(|px| px[3] == 255),
                "las capturas son opacas: alfa 255 en {w}x{h}"
            );
        }
    }

    #[test]
    fn dib_rejects_pixel_buffers_that_do_not_fit_width_and_height() {
        for (w, h) in [(1u32, 1u32), (3, 3), (5, 3)] {
            for v5 in [false, true] {
                let mut short = rgba_grid(w, h);
                short.pop();
                let error = dib(w, h, &short, v5).unwrap_err();
                assert!(
                    error.contains("Píxeles incompletos"),
                    "mensaje inesperado: {error}"
                );
                let mut long = rgba_grid(w, h);
                long.extend([0, 0, 0, 0]);
                assert!(dib(w, h, &long, v5).is_err(), "sobran 4 bytes en {w}x{h}");
            }
        }
        assert!(dib(2, 2, &[0; 15], false).is_err(), "faltan 1 byte");
        assert!(dib(2, 2, &[0; 17], true).is_err(), "sobra 1 byte");
        assert!(dib(1, 1, &[], false).is_err(), "sin píxeles");
    }
}
