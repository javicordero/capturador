//! Portapapeles del worker en Linux.
//!
//! Se publica con arboard, que en X11 crea un dueño de selección servido por
//! un hilo propio. Ese dueño se guarda en un `Mutex` estático del proceso: si
//! se soltara al terminar el worker, el contenido desaparecería, porque X11 no
//! guarda los datos: los sirve el dueño mientras viva.
//!
//! Wayland se degrada de forma documentada: arboard usa data-control si la
//! feature `wayland-data-control` está activa en el grafo de dependencias
//! (Rune la activa) o XWayland si no. En ambos casos se publica **un solo
//! formato por operación** (cada `set` reemplaza al anterior) y la
//! persistencia depende del compositor o de un gestor de portapapeles. Sin
//! XWayland ni data-control, la creación falla con un error explícito.
//!
//! Prioridad documentada cuando el lote trae varios formatos:
//! `FileList` → `Png` → `UnicodeText`. Los marcadores de Windows
//! (`PreferredDropEffect`, `CanUploadToCloudClipboard`,
//! `CanIncludeInClipboardHistory`) son no-ops y los formatos `Dib`/`DibV5`
//! no se publican: en Linux el portapapeles de imágenes es `image/png`.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

use std::{ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf, sync::Mutex};

use crate::platform::ClipboardFormat;

/// Propietario del portapapeles en Linux.
///
/// Sin ventana oculta: en X11 el dueño de la selección es el proceso (y debe
/// seguir vivo para servirla); en Wayland lo gestiona el compositor. El tipo
/// conserva la superficie del backend Win32 para que el llamador compile igual.
pub struct ClipboardOwner;

/// Bloque de portapapeles en memoria, ya serializado.
pub struct ClipboardBlock(Vec<u8>);

impl ClipboardBlock {
    /// Reserva `len` bytes y los rellena en sitio, igual que el backend Win32.
    pub fn with_len(
        len: usize,
        fill: impl FnOnce(&mut [u8]) -> Result<(), String>,
    ) -> Result<Self, String> {
        if len == 0 {
            return Err("Bloque de portapapeles vacío".to_string());
        }
        let mut data = vec![0; len];
        fill(&mut data)?;
        Ok(Self(data))
    }

    /// Bytes del bloque, solo para las pruebas de serialización.
    #[cfg(test)]
    pub fn bytes(&self) -> Vec<u8> {
        self.0.clone()
    }
}

/// Dueño estático de la selección.
///
/// arboard mantiene un hilo que sirve las peticiones del portapapeles mientras
/// haya una instancia viva; esta nunca se suelta para que la selección
/// sobreviva al worker que publicó.
static OWNER: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);

/// Contenido que se publicará, elegido por la prioridad documentada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Content<'a> {
    /// `text/uri-list` en bytes UTF-8.
    Files(&'a [u8]),
    /// PNG en bytes.
    Png(&'a [u8]),
    /// Texto UTF-8.
    Text(&'a [u8]),
}

/// Elige el primer formato publicable del lote.
fn choose(formats: &[(ClipboardFormat, ClipboardBlock)]) -> Option<Content<'_>> {
    let bytes = |wanted: ClipboardFormat| {
        formats
            .iter()
            .find(|(format, _)| *format == wanted)
            .map(|(_, block)| block.0.as_slice())
    };
    bytes(ClipboardFormat::FileList)
        .map(Content::Files)
        .or_else(|| bytes(ClipboardFormat::Png).map(Content::Png))
        .or_else(|| bytes(ClipboardFormat::UnicodeText).map(Content::Text))
}

/// Publica un contenido en el dueño vivo.
fn publish_content(clipboard: &mut arboard::Clipboard, content: Content<'_>) -> Result<(), String> {
    match content {
        Content::Files(bytes) => {
            let paths = paths_from_uri_list(bytes);
            if paths.is_empty() {
                return Err(
                    "La lista de archivos del portapapeles no tiene rutas válidas".to_string(),
                );
            }
            clipboard
                .set()
                .file_list(&paths)
                .map_err(|error| format!("No se pudo publicar la lista de archivos: {error}"))
        }
        Content::Png(bytes) => {
            let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                .map_err(|error| format!("El PNG del portapapeles no es válido: {error}"))?
                .into_rgba8();
            let (width, height) = image.dimensions();
            clipboard
                .set_image(arboard::ImageData {
                    width: width as usize,
                    height: height as usize,
                    bytes: image.into_raw().into(),
                })
                .map_err(|error| format!("No se pudo publicar la imagen: {error}"))
        }
        Content::Text(bytes) => {
            let text = String::from_utf8(bytes.to_vec())
                .map_err(|_| "El texto del portapapeles no es UTF-8 válido".to_string())?;
            clipboard
                .set()
                .text(text)
                .map_err(|error| format!("No se pudo publicar el texto: {error}"))
        }
    }
}

impl ClipboardOwner {
    /// Publica el primer formato soportado del lote.
    ///
    /// `expected_sequence` se ignora: Linux no tiene contador de secuencia
    /// fiable (X11 no lo expone y Wayland tampoco de forma portable), así que
    /// la guarda de carrera es best effort y se documenta en vez de fingirla.
    pub fn publish(
        &self,
        _expected_sequence: u32,
        formats: &mut [(ClipboardFormat, ClipboardBlock)],
    ) -> Result<(), String> {
        let Some(content) = choose(formats) else {
            return Err(
                "Ningún formato del lote tiene equivalente en el portapapeles de Linux."
                    .to_string(),
            );
        };
        let mut slot = OWNER
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.is_none() {
            *slot = Some(
                arboard::Clipboard::new()
                    .map_err(|error| format!("No se pudo abrir el portapapeles: {error}"))?,
            );
        }
        let clipboard = slot.as_mut().expect("el dueño se acaba de abrir");
        publish_content(clipboard, content)
    }
}

/// Secuencia del portapapeles: X11 no tiene contador y Wayland tampoco lo
/// expone de forma portable. 0 = desconocida; la guarda de carrera es best
/// effort.
pub fn clipboard_sequence() -> u32 {
    0
}

/// Ejecuta la escritura con el dueño opaco.
///
/// No hay ventana propietaria que crear en Unix: el dueño estático de la
/// selección sigue vivo después del callback.
pub fn with_clipboard_owner<R>(
    write: impl FnOnce(&ClipboardOwner) -> Result<R, String>,
) -> Result<R, String> {
    write(&ClipboardOwner)
}

/// Decodifica un `text/uri-list` a rutas.
///
/// Cada línea distinta de `file://...` se ignora (comentarios `#` y líneas
/// vacías incluidas); un porcentaje mal formado descarta esa línea.
fn paths_from_uri_list(bytes: &[u8]) -> Vec<PathBuf> {
    bytes
        .split(|byte| *byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .filter(|line| !line.is_empty() && !line.starts_with(b"#"))
        .filter_map(|line| line.strip_prefix(b"file://"))
        .filter_map(percent_decode)
        .map(|path| PathBuf::from(OsString::from_vec(path)))
        .collect()
}

/// Decodifica `%XX` a bytes; None si hay un porcentaje incompleto.
pub(crate) fn percent_decode(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        if input[index] == b'%' {
            let high = hex(*input.get(index + 1)?)?;
            let low = hex(*input.get(index + 2)?)?;
            out.push(high << 4 | low);
            index += 3;
        } else {
            out.push(input[index]);
            index += 1;
        }
    }
    Some(out)
}

/// Valor de un dígito hexadecimal.
fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_list_decodes_percent_escapes_and_crlf() {
        let list =
            b"file:///home/ana/una%20foto.png\r\n# comentario\r\nfile:///tmp/caf%C3%A9.png\r\n";
        assert_eq!(
            paths_from_uri_list(list),
            vec![
                PathBuf::from("/home/ana/una foto.png"),
                PathBuf::from("/tmp/café.png"),
            ]
        );
    }

    #[test]
    fn malformed_or_foreign_lines_are_skipped() {
        assert_eq!(
            paths_from_uri_list(b"file:///ok.png\nfile:///mal%2.png\nhttps://ejemplo/x\n"),
            vec![PathBuf::from("/ok.png")]
        );
        assert!(paths_from_uri_list(b"").is_empty());
    }

    #[test]
    fn priority_is_files_then_png_then_text() {
        let formats = [
            (
                ClipboardFormat::UnicodeText,
                ClipboardBlock(b"hola".to_vec()),
            ),
            (ClipboardFormat::Png, ClipboardBlock(vec![0x89, b'P'])),
            (
                ClipboardFormat::FileList,
                ClipboardBlock(b"file:///a".to_vec()),
            ),
        ];
        assert_eq!(choose(&formats), Some(Content::Files(b"file:///a")));
        assert_eq!(choose(&formats[..2]), Some(Content::Png(&[0x89, b'P'])));
        assert_eq!(choose(&formats[..1]), Some(Content::Text(b"hola")));
        // Los marcadores de Windows no cuentan como contenido.
        let markers = [(
            ClipboardFormat::PreferredDropEffect,
            ClipboardBlock(vec![1, 0, 0, 0]),
        )];
        assert_eq!(choose(&markers), None);
    }

    #[test]
    fn empty_blocks_are_rejected_and_filled_in_place() {
        assert!(ClipboardBlock::with_len(0, |_| Ok(())).is_err());
        let block = ClipboardBlock::with_len(4, |dest| {
            dest.copy_from_slice(&[1, 2, 3, 4]);
            Ok(())
        })
        .unwrap();
        assert_eq!(block.bytes(), vec![1, 2, 3, 4]);
    }

    #[test]
    fn owner_callback_runs_without_a_native_window() {
        // No hay ventana que crear: el callback se ejecuta y su resultado vuelve.
        assert_eq!(with_clipboard_owner(|_| Ok(7)), Ok(7));
        assert_eq!(clipboard_sequence(), 0);
    }
}
