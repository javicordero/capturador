//! Publicación al portapapeles **solo eager**.
//!
//! Cada formato se materializa en su propio bloque y el backend lo entrega a
//! `SetClipboardData` una única vez, con los bytes ya escritos. Nunca se llama a
//! `SetClipboardData(formato, NULL)` ni se usa renderizado diferido (`WM_RENDERFORMAT`): el
//! propietario del portapapeles (la ventana que pasa el hub) se crea y se destruye sin bomba de
//! mensajes, así que una petición diferida jamás llegaría a atenderse y el portapapeles quedaría
//! con formatos que no resuelven a nada. Si un formato no se puede materializar (memoria, DIB con
//! píxeles incompletos…) se devuelve `Err` antes de abrir el portapapeles; y si Windows rechaza
//! algún `Set` ya dentro de la transacción, el error nombra los formatos rechazados. En ningún
//! caso hay un respaldo diferido.
//!
//! La propiedad del `HGLOBAL` pasa a Windows solo tras un `Set` correcto; si el `Set` falla, el
//! backend libera el bloque. El orden de los formatos y esa semántica no cambian: el propietario
//! oculto y los bloques viven en `platform` (`ClipboardOwner`, `ClipboardBlock`) y este módulo
//! solo serializa los bytes.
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
};

use crate::platform::{ClipboardBlock, ClipboardFormat, ClipboardOwner};

/// Reserva un bloque móvil y copia `bytes` en él.
fn block(bytes: &[u8]) -> Result<ClipboardBlock, String> {
    ClipboardBlock::with_len(bytes.len(), |dest| {
        dest.copy_from_slice(bytes);
        Ok(())
    })
}

/// Reads `path` straight into a movable clipboard block, without a `Vec` copy.
///
/// Returns the block and the logical length read, so the caller can decode the
/// PNG from the very same bytes instead of opening the file a second time.
fn file_block(path: &Path) -> Result<(ClipboardBlock, usize), String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let len = file
        .metadata()
        .map_err(|e| e.to_string())?
        .len()
        .try_into()
        .map_err(|_| "El PNG es demasiado grande para el portapapeles".to_string())?;
    let block = ClipboardBlock::with_len(len, |dest| {
        use std::io::Read;
        file.read_exact(dest).map_err(|e| e.to_string())
    })?;
    Ok((block, len))
}

/// Builds a `CF_DIB`/`CF_DIBV5` directly in the clipboard block from RGBA.
fn dib_block(width: u32, height: u32, rgba: &[u8], v5: bool) -> Result<ClipboardBlock, String> {
    dib_block_from(width, height, rgba, 4, v5)
}

/// Like [`dib_block`] but accepting RGB (3 bytes per pixel), so an opaque PNG
/// can be serialized without materializing an intermediate RGBA buffer.
fn dib_block_from(
    width: u32,
    height: u32,
    pixels: &[u8],
    pixel_bytes: usize,
    v5: bool,
) -> Result<ClipboardBlock, String> {
    let len = dib_len(width, height, v5)?;
    ClipboardBlock::with_len(len, |dest| {
        dib_into(dest, width, height, pixels, pixel_bytes, v5)
    })
}

/// Derives `CF_DIBV5` from an already materialized 24-bit `CF_DIB`: same
/// bottom-up rows and BGR bytes, with an opaque alpha (captures are opaque and
/// the direct V5 builder forces 255 too). This releases the decoded pixels
/// before the second DIB exists, so RGBA + DIBV5 + DIB never coexist.
fn dib_v5_from_dib(
    width: u32,
    height: u32,
    dib: &ClipboardBlock,
) -> Result<ClipboardBlock, String> {
    let src_len = dib_len(width, height, false)?;
    let dst_len = dib_len(width, height, true)?;
    ClipboardBlock::with_len(dst_len, |dest| {
        dib.with_bytes(src_len, |src| dib_v5_into(dest, width, height, src))?
    })
}

/// Expands a 24-bit `CF_DIB` (header + bottom-up BGR rows) into a 32-bit
/// `CF_DIBV5` body. Byte-identical to building V5 straight from the RGBA.
fn dib_v5_into(data: &mut [u8], width: u32, height: u32, dib: &[u8]) -> Result<(), String> {
    let (wi, hi, src_pitch, src_header) = dib_geometry(width, height, false)?;
    let (_, _, dst_pitch, dst_header) = dib_geometry(width, height, true)?;
    let src_len = dib_len(width, height, false)?;
    if dib.len() != src_len {
        return Err(format!(
            "DIB de {} bytes; se esperaban {src_len}",
            dib.len()
        ));
    }
    if data.len() != dib_len(width, height, true)? {
        return Err("Búfer DIBV5 de longitud inesperada".into());
    }
    write_dib_header(data, width, height, true, (dst_pitch * hi) as u32);
    for y in 0..hi {
        let src = &dib[src_header + y * src_pitch..src_header + y * src_pitch + wi * 3];
        let dst = &mut data[dst_header + y * dst_pitch..dst_header + (y + 1) * dst_pitch];
        for (source, target) in src.chunks_exact(3).zip(dst.chunks_exact_mut(4)) {
            target[..3].copy_from_slice(source);
            target[3] = 255;
        }
    }
    Ok(())
}

/// Longitud de `CF_HDROP` para `paths`, validando rutas absolutas y sin NUL.
fn dropfiles_len(paths: &[PathBuf]) -> Result<usize, String> {
    let mut len = 20usize;
    for path in paths {
        if !path.is_absolute() {
            return Err("CF_HDROP requiere rutas absolutas".into());
        }
        let mut units = 0usize;
        for unit in path.as_os_str().encode_wide() {
            if unit == 0 {
                return Err("Ruta con NUL".into());
            }
            units += 1;
        }
        len = len
            .checked_add(units * 2 + 2)
            .ok_or("CF_HDROP demasiado grande")?;
    }
    len.checked_add(2)
        .ok_or_else(|| "CF_HDROP demasiado grande".to_string())
}

/// Escribe `CF_HDROP` en un búfer de exactamente [`dropfiles_len`] bytes.
fn dropfiles_into(dest: &mut [u8], paths: &[PathBuf]) -> Result<(), String> {
    if dest.len() != dropfiles_len(paths)? {
        return Err("Búfer CF_HDROP de longitud inesperada".into());
    }
    // DROPFILES on both architectures: DWORD offset, POINT, BOOL fNC, BOOL fWide.
    dest[0] = 20;
    dest[16] = 1;
    let mut at = 20;
    for path in paths {
        for unit in path.as_os_str().encode_wide() {
            dest[at..at + 2].copy_from_slice(&unit.to_le_bytes());
            at += 2;
        }
        dest[at..at + 2].copy_from_slice(&[0, 0]);
        at += 2;
    }
    dest[at..at + 2].copy_from_slice(&[0, 0]);
    Ok(())
}

pub(crate) fn dropfiles(paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    let len = dropfiles_len(paths)?;
    let mut bytes = vec![0; len];
    dropfiles_into(&mut bytes, paths)?;
    Ok(bytes)
}

/// Ancho, alto, pitch de fila y cabecera de un DIB.
fn dib_geometry(width: u32, height: u32, v5: bool) -> Result<(usize, usize, usize, usize), String> {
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
    let header = if v5 { 124 } else { 40 };
    Ok((wi, hi, pitch, header))
}

/// Bytes totales de un DIB (cabecera + filas con relleno), sin asignarlos.
fn dib_len(width: u32, height: u32, v5: bool) -> Result<usize, String> {
    let (_, hi, pitch, header) = dib_geometry(width, height, v5)?;
    let size = pitch
        .checked_mul(hi)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or("DIB demasiado grande")?;
    header
        .checked_add(size as usize)
        .ok_or_else(|| "DIB demasiado grande".to_string())
}

/// Escribe la cabecera `BITMAPINFOHEADER`/`BITMAPV5HEADER`; los campos que no
/// se escriben quedan a cero porque el bloque llega zeroado.
fn write_dib_header(data: &mut [u8], width: u32, height: u32, v5: bool, size: u32) {
    let header: u32 = if v5 { 124 } else { 40 };
    let bits: u32 = if v5 { 32 } else { 24 };
    let mut put = |at: usize, n: u32| data[at..at + 4].copy_from_slice(&n.to_le_bytes());
    put(0, header);
    put(4, width);
    put(8, height);
    put(12, 1 | bits << 16);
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
}

/// Serializa píxeles (arriba→abajo, `width*height*pixel_bytes` bytes, RGB o
/// RGBA) como `BITMAPINFOHEADER`/`BITMAPV5HEADER` + filas BGR de abajo arriba
/// con relleno a múltiplo de 4. Escribe en `data` ya reservado; un búfer de
/// otra longitud o píxeles incompletos se rechazan.
fn dib_into(
    data: &mut [u8],
    width: u32,
    height: u32,
    pixels: &[u8],
    pixel_bytes: usize,
    v5: bool,
) -> Result<(), String> {
    if !matches!(pixel_bytes, 3 | 4) {
        return Err("Formato de píxel no soportado".into());
    }
    let (wi, hi, pitch, header) = dib_geometry(width, height, v5)?;
    let expected = wi
        .checked_mul(hi)
        .and_then(|n| n.checked_mul(pixel_bytes))
        .ok_or("DIB demasiado grande")?;
    if pixels.len() != expected {
        return Err(format!(
            "Píxeles incompletos: {} bytes para {width}x{height} ({pixel_bytes} B/px, se esperaban {expected})",
            pixels.len()
        ));
    }
    let total = dib_len(width, height, v5)?;
    if data.len() != total {
        return Err(format!(
            "Búfer DIB de {} bytes; se esperaban {total}",
            data.len()
        ));
    }
    let size = u32::try_from(total - header).map_err(|e| e.to_string())?;
    write_dib_header(data, width, height, v5, size);
    let dst_pixel = if v5 { 4 } else { 3 };
    for (out, row) in data[header..]
        .chunks_exact_mut(pitch)
        .zip(pixels.chunks_exact(wi * pixel_bytes).rev())
    {
        for (out_px, in_px) in out
            .chunks_exact_mut(dst_pixel)
            .take(wi)
            .zip(row.chunks_exact(pixel_bytes))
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
/// necesiten los bytes en memoria; la publicación usa `dib_block`.
fn dib(width: u32, height: u32, rgba: &[u8], v5: bool) -> Result<Vec<u8>, String> {
    let total = dib_len(width, height, v5)?;
    let mut data = Vec::new();
    data.try_reserve_exact(total).map_err(|e| e.to_string())?;
    data.resize(total, 0);
    dib_into(&mut data, width, height, rgba, 4, v5)?;
    Ok(data)
}

/// Secuencia actual del portapapeles del escritorio.
///
/// `GetClipboardSequenceNumber` devuelve `0` cuando la estación de ventanas no
/// concede `WINSTA_ACCESSCLIPBOARD`, pero el contador, que es por estación,
/// **también arranca en cero**: en una sesión recién iniciada, sin ninguna
/// escritura previa, `0` es un valor legítimo. Por eso `0` no se trata como
/// fallo: el guard del backend compara la lectura previa con la actual y solo
/// rechaza si difieren.
pub fn sequence() -> u32 {
    crate::platform::clipboard_sequence()
}

pub fn publish(
    owner: &ClipboardOwner,
    paths: &[PathBuf],
    last: &Path,
    expected_sequence: u32,
) -> Result<(), String> {
    if paths.is_empty() {
        return Err("No hay capturas para copiar".into());
    }
    // Una sola lectura del PNG: los mismos bytes alimentan la decodificación y
    // el bloque `PNG` (antes el archivo se abría dos veces, una por formato).
    let (png, png_len) = file_block(last)?;
    let decoded = match png.with_bytes(png_len, image::load_from_memory) {
        Ok(Ok(decoded)) => decoded,
        Ok(Err(e)) => return Err(e.to_string()),
        Err(e) => return Err(e),
    };
    let (width, height) = (decoded.width(), decoded.height());
    // El PNG de captura suele ser RGB8 opaco: se serializa el DIB directo desde
    // RGB y se evita materializar un RGBA intermedio (33 MB a 4K).
    let dib = match decoded {
        image::DynamicImage::ImageRgb8(rgb) => {
            dib_block_from(width, height, rgb.as_raw(), 3, false)?
        }
        other => {
            let rgba = other.into_rgba8();
            dib_block(width, height, &rgba, false)?
        }
    };
    // `CF_DIBV5` se deriva del `CF_DIB` ya materializado: los píxeles decodificados
    // se han soltado y los tres búferes no coinciden en memoria.
    let dib_v5 = dib_v5_from_dib(width, height, &dib)?;
    let mut formats = [
        (
            ClipboardFormat::FileList,
            ClipboardBlock::with_len(dropfiles_len(paths)?, |dest| dropfiles_into(dest, paths))?,
        ),
        (ClipboardFormat::Png, png),
        (ClipboardFormat::DibV5, dib_v5),
        (ClipboardFormat::Dib, dib),
        (
            ClipboardFormat::PreferredDropEffect,
            block(&1u32.to_le_bytes())?,
        ),
        (
            ClipboardFormat::CanUploadToCloudClipboard,
            block(&0u32.to_le_bytes())?,
        ),
        (
            ClipboardFormat::CanIncludeInClipboardHistory,
            block(&0u32.to_le_bytes())?,
        ),
    ];
    owner.publish(expected_sequence, &mut formats)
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

pub fn publish_paths(
    owner: &ClipboardOwner,
    paths: &[PathBuf],
    expected_sequence: u32,
) -> Result<(), String> {
    let mut formats = [
        (ClipboardFormat::UnicodeText, block(&path_lines(paths)?)?),
        (
            ClipboardFormat::CanUploadToCloudClipboard,
            block(&0u32.to_le_bytes())?,
        ),
        (
            ClipboardFormat::CanIncludeInClipboardHistory,
            block(&0u32.to_le_bytes())?,
        ),
    ];
    owner.publish(expected_sequence, &mut formats)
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
            let direct = dib_block(7, 3, &rgba, v5).unwrap().bytes();
            assert_eq!(direct, expected, "DIB directo != DIB en Vec (v5={v5})");
        }
        assert!(dib_block(2, 2, &[0; 15], false).is_err());
    }

    #[test]
    fn file_memory_matches_the_file_bytes_without_an_intermediate_vec() {
        let path = std::env::temp_dir().join(format!(
            "capturador-clipboard-direct-{}.bin",
            std::process::id()
        ));
        let bytes = (0..4096u32).map(|i| (i % 251) as u8).collect::<Vec<_>>();
        std::fs::write(&path, &bytes).unwrap();
        let (block, len) = file_block(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(len, bytes.len(), "longitud lógica del bloque");
        assert_eq!(block.bytes(), bytes);
    }

    #[test]
    fn derived_v5_matches_the_direct_builder() {
        for (w, h) in [(1u32, 1u32), (3, 3), (5, 3), (7, 3), (8, 2), (9, 4)] {
            let rgba = rgba_grid(w, h);
            let direct = dib(w, h, &rgba, true).unwrap();
            let dib24 = dib_block(w, h, &rgba, false).unwrap();
            let derived = dib_v5_from_dib(w, h, &dib24).unwrap().bytes();
            assert_eq!(derived, direct, "DIBV5 derivado != directo en {w}x{h}");
        }
    }

    #[test]
    fn rgb_source_builds_the_same_dib_as_rgba() {
        let rgba = rgba_grid(5, 3);
        let rgb: Vec<u8> = rgba
            .chunks_exact(4)
            .flat_map(|px| [px[0], px[1], px[2]])
            .collect();
        for v5 in [false, true] {
            assert_eq!(
                dib_block_from(5, 3, &rgb, 3, v5).unwrap().bytes(),
                dib_block(5, 3, &rgba, v5).unwrap().bytes(),
                "DIB desde RGB != DIB desde RGBA (v5={v5})"
            );
        }
        assert!(dib_block_from(5, 3, &rgb, 2, false).is_err());
    }

    #[test]
    fn file_list_block_is_written_directly_with_the_same_bytes() {
        let names = [PathBuf::from(r"C:\fóto.png"), PathBuf::from(r"D:\東京.png")];
        let expected = dropfiles(&names).unwrap();
        let direct =
            crate::platform::ClipboardBlock::with_len(dropfiles_len(&names).unwrap(), |dest| {
                dropfiles_into(dest, &names)
            })
            .unwrap()
            .bytes();
        assert_eq!(direct, expected);
        assert!(dropfiles_len(&[PathBuf::from("relativo.png")]).is_err());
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
                let block = block(&bytes).unwrap();
                drop(block);
                drop(bytes);
            } else {
                let block = dib_block(width, height, &rgba, true).unwrap();
                drop(block);
            }
            std::thread::sleep(std::time::Duration::from_millis(75));
        }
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
