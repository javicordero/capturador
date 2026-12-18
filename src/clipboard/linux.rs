//! Serialización del portapapeles para Linux: MIME en vez de `CF_*`.
//!
//! Oferta atómica de Rune:
//! - `FileList` → `text/uri-list` (RFC 8089).
//! - `Png` → los bytes PNG de la captura.
//! - `UnicodeText` → `text/plain;charset=utf-8` con una ruta por línea.
//!
//! Copiar la imagen publica la oferta completa; «copiar ruta» publica solo
//! `UnicodeText`, sin lista de archivos ni PNG, para que al pegar en otra
//! aplicación llegue el texto de la ruta y no la captura como archivo o imagen.
//!
//! `Dib`/`DibV5` y los marcadores de Windows no se preparan: en Linux no
//! tienen equivalente (el backend los omite) y un lote con imagen sigue
//! llevando su PNG.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

use std::{
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use crate::platform::{ClipboardBlock, ClipboardFormat, ClipboardOwner};

/// Copia `bytes` a un bloque del portapapeles.
fn block(bytes: &[u8]) -> Result<ClipboardBlock, String> {
    ClipboardBlock::with_len(bytes.len(), |dest| {
        dest.copy_from_slice(bytes);
        Ok(())
    })
}

/// Secuencia actual del portapapeles del escritorio.
pub fn sequence() -> u32 {
    crate::platform::clipboard_sequence()
}

/// Publica las rutas del lote y la última captura como imagen PNG.
pub fn publish(
    owner: &ClipboardOwner,
    paths: &[PathBuf],
    last: &Path,
    expected_sequence: u32,
) -> Result<(), String> {
    if paths.is_empty() {
        return Err("No hay capturas para copiar".to_string());
    }
    let png =
        std::fs::read(last).map_err(|error| format!("No se pudo leer la captura: {error}"))?;
    let files = uri_list(paths)?;
    let text = path_lines(paths)?;
    let mut formats = [
        (ClipboardFormat::FileList, block(files.as_bytes())?),
        (ClipboardFormat::Png, block(&png)?),
        (ClipboardFormat::UnicodeText, block(text.as_bytes())?),
    ];
    owner.publish(expected_sequence, &mut formats)
}

/// Formato de «copiar ruta»: solo texto Unicode, una ruta por línea.
fn path_formats(paths: &[PathBuf]) -> Result<[(ClipboardFormat, ClipboardBlock); 1], String> {
    let text = path_lines(paths)?;
    Ok([(ClipboardFormat::UnicodeText, block(text.as_bytes())?)])
}

/// Publica solo las rutas como texto plano.
pub fn publish_paths(
    owner: &ClipboardOwner,
    paths: &[PathBuf],
    expected_sequence: u32,
) -> Result<(), String> {
    let mut formats = path_formats(paths)?;
    owner.publish(expected_sequence, &mut formats)
}

/// `text/uri-list` con una URI `file://` por ruta, separadas por CRLF.
fn uri_list(paths: &[PathBuf]) -> Result<String, String> {
    if paths.is_empty() {
        return Err("No hay capturas para copiar".to_string());
    }
    let mut lines = Vec::with_capacity(paths.len());
    for path in paths {
        lines.push(file_uri(path)?);
    }
    Ok(lines.join("\r\n"))
}

/// URI `file://` de una ruta absoluta, con los bytes no reservados escapados.
fn file_uri(path: &Path) -> Result<String, String> {
    if !path.is_absolute() {
        return Err("La ruta no es absoluta".to_string());
    }
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(char::from(*byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    Ok(uri)
}

/// Una ruta por línea en UTF-8, sin NUL ni saltos dentro de cada ruta.
fn path_lines(paths: &[PathBuf]) -> Result<String, String> {
    let mut lines = Vec::with_capacity(paths.len());
    for path in paths {
        if !path.is_absolute() {
            return Err("La ruta no es absoluta".to_string());
        }
        let text = path
            .to_str()
            .ok_or_else(|| "La ruta no es UTF-8 válido".to_string())?;
        if text
            .chars()
            .any(|character| matches!(character, '\0' | '\n' | '\r'))
        {
            return Err("Ruta con caracteres no válidos".to_string());
        }
        lines.push(text);
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_escape_spaces_and_unicode_bytes() {
        assert_eq!(
            file_uri(Path::new("/home/ana/una foto.png")).unwrap(),
            "file:///home/ana/una%20foto.png"
        );
        assert_eq!(
            file_uri(Path::new("/tmp/café.png")).unwrap(),
            "file:///tmp/caf%C3%A9.png"
        );
        assert_eq!(file_uri(Path::new("/")).unwrap(), "file:///");
        // El % literal se escapa para que no se confunda con un escape.
        assert_eq!(
            file_uri(Path::new("/tmp/100%.png")).unwrap(),
            "file:///tmp/100%25.png"
        );
    }

    #[test]
    fn relative_paths_are_rejected() {
        assert!(file_uri(Path::new("foto.png")).is_err());
        assert!(uri_list(&[PathBuf::from("foto.png")]).is_err());
        assert!(path_lines(&[PathBuf::from("foto.png")]).is_err());
        assert!(uri_list(&[]).is_err());
    }

    #[test]
    fn copy_path_publishes_only_plain_text() {
        let formats =
            path_formats(&[PathBuf::from("/a/b.png"), PathBuf::from("/c d/e.png")]).unwrap();
        assert_eq!(formats.len(), 1);
        assert_eq!(formats[0].0, ClipboardFormat::UnicodeText);
        assert_eq!(formats[0].1.bytes(), b"/a/b.png\n/c d/e.png");
    }

    #[test]
    fn uri_list_is_crlf_separated_and_text_is_lf_separated() {
        let paths = [PathBuf::from("/a/b.png"), PathBuf::from("/c d/e.png")];
        assert_eq!(
            uri_list(&paths).unwrap(),
            "file:///a/b.png\r\nfile:///c%20d/e.png"
        );
        assert_eq!(path_lines(&paths).unwrap(), "/a/b.png\n/c d/e.png");
    }
}
