//! Rune sirve una oferta MIME atómica desde su worker de portapapeles.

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

/// Una sola selección: cada destino pide su formato. Rune posee y sirve los datos.
fn offer(
    formats: &mut [(ClipboardFormat, ClipboardBlock)],
) -> Result<rune::ClipboardOffer, String> {
    let mut offer = rune::ClipboardOffer::new();
    for (format, block) in formats {
        let mime = match format {
            ClipboardFormat::FileList => "text/uri-list",
            ClipboardFormat::Png => "image/png",
            ClipboardFormat::UnicodeText => "text/plain;charset=utf-8",
            _ => continue,
        };
        // Rune descarta silenciosamente ofertas superiores al límite por MIME.
        // Conservamos los archivos incluso cuando la imagen larga no cabe.
        if block.0.len() > rune::clipboard::MAX_FORMAT_BYTES {
            if mime == "image/png" && offer.has_mime("text/uri-list") {
                continue;
            }
            return Err(format!("Portapapeles: {mime} supera el límite de Rune"));
        }
        offer = offer.mime(mime, std::mem::take(&mut block.0));
    }
    if offer.is_empty() {
        return Err("Sin formatos compatibles".into());
    }
    Ok(offer)
}

impl ClipboardOwner {
    pub fn publish(
        &self,
        _expected_sequence: u32,
        formats: &mut [(ClipboardFormat, ClipboardBlock)],
    ) -> Result<(), String> {
        rune::clipboard::clipboard_write_formats(offer(formats)?).map_err(|e| e.to_string())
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_selection_serves_files_png_and_text() {
        let mut formats = [
            (
                ClipboardFormat::FileList,
                ClipboardBlock(b"file:///a".to_vec()),
            ),
            (ClipboardFormat::Png, ClipboardBlock(vec![137, 80, 78, 71])),
            (ClipboardFormat::UnicodeText, ClipboardBlock(b"/a".to_vec())),
        ];
        let o = offer(&mut formats).unwrap();
        assert_eq!(o.resolve("image/png").unwrap(), [137, 80, 78, 71]);
        assert_eq!(o.resolve("text/uri-list").unwrap(), b"file:///a");
        assert_eq!(o.resolve("text/plain;charset=utf-8").unwrap(), b"/a");
    }
    /// Solo en un compositor desechable: un proceso ajeno solicita cada MIME.
    #[test]
    #[ignore = "requires an isolated Wayland compositor and wl-paste"]
    fn wayland_multi_format_roundtrip() {
        assert_eq!(
            std::env::var("WAYLAND_DISPLAY").as_deref(),
            Ok("capturador-test")
        );
        let mut png = Vec::new();
        use image::ImageEncoder;
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&[3, 4, 5, 255], 1, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        let uri = b"file:///tmp/one%20two.png";
        let text = b"/tmp/one two.png";
        let mut formats = [
            (ClipboardFormat::FileList, ClipboardBlock(uri.to_vec())),
            (ClipboardFormat::Png, ClipboardBlock(png.clone())),
            (ClipboardFormat::UnicodeText, ClipboardBlock(text.to_vec())),
        ];
        ClipboardOwner.publish(0, &mut formats).unwrap();
        for (mime, bytes) in [
            ("text/uri-list", uri.as_slice()),
            ("image/png", png.as_slice()),
            ("text/plain;charset=utf-8", text.as_slice()),
        ] {
            let r = std::process::Command::new("wl-paste")
                .args(["--no-newline", "--type", mime])
                .output()
                .unwrap();
            assert!(
                r.status.success(),
                "{mime}: {}",
                String::from_utf8_lossy(&r.stderr)
            );
            assert_eq!(r.stdout, bytes);
        }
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
