//! Verificación estructural de PNG: firma, IHDR, chunks, IEND y CRC-32.

use std::{
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

use super::layout::{check_not_reparse_point, has_reparse_point};

pub(super) const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PngInfo {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) bytes: u64,
    // `image` verifies compressed chunks; this is separately CRC-32 of every
    // PNG byte, matching the sidecar checksum.
    pub(super) checksum: String,
}

/// Dimensiones leídas de la cabecera IHDR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PngHeader {
    pub(super) width: u32,
    pub(super) height: u32,
}

pub(super) fn actual_checksum(raw: &[u8]) -> String {
    format!("{:08x}", crc32(raw))
}

/// Longitud de firma + chunk IHDR completo (longitud, tipo, 13 datos, CRC).
const PNG_HEADER_LEN: usize = 8 + 8 + 13 + 4;

/// Dimensiones y validez básica desde los primeros bytes de un PNG.
pub(super) fn parse_png_header(raw: &[u8]) -> Result<PngHeader, String> {
    if raw.len() < PNG_HEADER_LEN {
        return Err("truncated PNG header".into());
    }
    if !raw.starts_with(PNG_SIGNATURE) {
        return Err("PNG signature is missing".into());
    }
    let length = u32::from_be_bytes(
        raw[8..12]
            .try_into()
            .map_err(|_| "truncated IHDR length".to_string())?,
    );
    if length != 13 || &raw[12..16] != b"IHDR" {
        return Err("first PNG chunk is not a valid IHDR".into());
    }
    let width = u32::from_be_bytes(
        raw[16..20]
            .try_into()
            .map_err(|_| "truncated IHDR width".to_string())?,
    );
    let height = u32::from_be_bytes(
        raw[20..24]
            .try_into()
            .map_err(|_| "truncated IHDR height".to_string())?,
    );
    if width == 0 || height == 0 {
        return Err("PNG has zero dimensions".into());
    }
    let expected_crc = u32::from_be_bytes(
        raw[29..33]
            .try_into()
            .map_err(|_| "truncated IHDR CRC".to_string())?,
    );
    if crc32(&raw[12..29]) != expected_crc {
        return Err("PNG IHDR chunk has invalid CRC".into());
    }
    Ok(PngHeader { width, height })
}

/// Lee solo la cabecera y recorre las cabeceras de chunk con seek: nunca lee
/// los datos de la imagen. Comprueba firma, IHDR, longitudes coherentes, IEND
/// final sin datos sobrantes. No valida los CRC de los datos (requiere leerlos).
pub(super) fn inspect_png_header(path: &Path) -> Result<PngHeader, String> {
    let mut file = fs::File::open(path).map_err(|error| error.to_string())?;
    let len = file.metadata().map_err(|error| error.to_string())?.len();
    let mut raw = [0u8; PNG_HEADER_LEN];
    file.read_exact(&mut raw)
        .map_err(|error| format!("truncated PNG header: {error}"))?;
    let header = parse_png_header(&raw)?;
    verify_png_structure_streaming(&mut file, len)?;
    Ok(header)
}

/// Recorre los chunks leyendo solo su cabecera de 8 bytes y saltando los datos.
fn verify_png_structure_streaming(file: &mut fs::File, len: u64) -> Result<(), String> {
    let mut position = PNG_SIGNATURE.len() as u64;
    loop {
        if position.saturating_add(12) > len {
            return Err("truncated PNG chunk header/footer".into());
        }
        file.seek(SeekFrom::Start(position))
            .map_err(|error| error.to_string())?;
        let mut chunk = [0u8; 8];
        file.read_exact(&mut chunk)
            .map_err(|error| error.to_string())?;
        let data_len = u64::from(u32::from_be_bytes(
            chunk[..4]
                .try_into()
                .map_err(|_| "truncated PNG chunk length".to_string())?,
        ));
        let chunk_end = position
            .checked_add(12)
            .and_then(|value| value.checked_add(data_len))
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        if chunk_end > len {
            return Err("truncated PNG chunk data".into());
        }
        if &chunk[4..8] == b"IEND" {
            if data_len != 0 {
                return Err("IEND chunk has data".into());
            }
            if chunk_end != len {
                return Err("data after PNG IEND chunk".into());
            }
            return Ok(());
        }
        position = chunk_end;
    }
}

/// Fallo al verificar un PNG completo, clasificado para la reparación.
#[derive(Debug)]
pub(super) enum PngFileFailure {
    Missing(String),
    Read(String),
    Corrupt(String),
}

/// Verifica un PNG completo sin decodificar píxeles, en bloques acotados:
/// firma, IHDR, CRC de cada chunk, IEND final y CRC-32 global. La memoria usada
/// no depende del tamaño del PNG.
pub(super) fn verify_png_file(path: &Path) -> Result<PngInfo, PngFileFailure> {
    check_not_reparse_point(path).map_err(|error| PngFileFailure::Read(error.to_string()))?;
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(PngFileFailure::Missing(error.to_string()));
        }
        Err(error) => return Err(PngFileFailure::Read(error.to_string())),
    };
    if !metadata.is_file() || has_reparse_point(&metadata) {
        return Err(PngFileFailure::Read("not a real regular file".into()));
    }
    let len = metadata.len();
    if len < PNG_HEADER_LEN as u64 {
        return Err(PngFileFailure::Corrupt("truncated PNG header".into()));
    }
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(PngFileFailure::Missing(error.to_string()));
        }
        Err(error) => return Err(PngFileFailure::Read(error.to_string())),
    };
    let mut file_crc = Crc32::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut raw_header = [0u8; PNG_HEADER_LEN];
    file.read_exact(&mut raw_header)
        .map_err(|error| PngFileFailure::Corrupt(format!("truncated PNG header: {error}")))?;
    file_crc.update(&raw_header);
    let header = parse_png_header(&raw_header).map_err(PngFileFailure::Corrupt)?;
    let mut position = PNG_HEADER_LEN as u64;
    loop {
        if position.saturating_add(12) > len {
            return Err(PngFileFailure::Corrupt(
                "truncated PNG chunk header/footer".into(),
            ));
        }
        let mut chunk = [0u8; 8];
        file.read_exact(&mut chunk)
            .map_err(|error| PngFileFailure::Read(error.to_string()))?;
        file_crc.update(&chunk);
        let data_len =
            u64::from(u32::from_be_bytes(chunk[..4].try_into().map_err(|_| {
                PngFileFailure::Corrupt("truncated chunk length".into())
            })?));
        let chunk_end = position
            .checked_add(12)
            .and_then(|value| value.checked_add(data_len))
            .ok_or_else(|| PngFileFailure::Corrupt("PNG chunk length overflow".into()))?;
        if chunk_end > len {
            return Err(PngFileFailure::Corrupt("truncated PNG chunk data".into()));
        }
        let mut chunk_crc = Crc32::new();
        chunk_crc.update(&chunk[4..8]);
        let mut remaining = data_len;
        while remaining > 0 {
            let take = remaining.min(buffer.len() as u64) as usize;
            file.read_exact(&mut buffer[..take])
                .map_err(|error| PngFileFailure::Read(error.to_string()))?;
            chunk_crc.update(&buffer[..take]);
            file_crc.update(&buffer[..take]);
            remaining -= take as u64;
        }
        let mut crc_bytes = [0u8; 4];
        file.read_exact(&mut crc_bytes)
            .map_err(|error| PngFileFailure::Read(error.to_string()))?;
        file_crc.update(&crc_bytes);
        if chunk_crc.finish() != u32::from_be_bytes(crc_bytes) {
            let kind = String::from_utf8_lossy(&chunk[4..8]).into_owned();
            return Err(PngFileFailure::Corrupt(format!(
                "PNG chunk {kind:?} has invalid CRC"
            )));
        }
        position = chunk_end;
        if &chunk[4..8] == b"IEND" {
            if data_len != 0 {
                return Err(PngFileFailure::Corrupt("IEND chunk has data".into()));
            }
            if chunk_end != len {
                return Err(PngFileFailure::Corrupt("data after PNG IEND chunk".into()));
            }
            break;
        }
    }
    Ok(PngInfo {
        width: header.width,
        height: header.height,
        bytes: len,
        checksum: format!("{:08x}", file_crc.finish()),
    })
}

pub(super) fn verify_png_container(raw: &[u8]) -> Result<(), String> {
    let mut position = PNG_SIGNATURE.len();
    let mut saw_iend = false;
    while position < raw.len() {
        let remaining = raw.len() - position;
        if remaining < 12 {
            return Err("truncated PNG chunk header/footer".into());
        }
        let data_len = u32::from_be_bytes(
            raw[position..position + 4]
                .try_into()
                .map_err(|_| "truncated PNG chunk length".to_string())?,
        ) as usize;
        let data_start = position + 8;
        let crc_offset = data_start
            .checked_add(data_len)
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        let chunk_end = crc_offset
            .checked_add(4)
            .ok_or_else(|| "PNG chunk length overflow".to_string())?;
        if chunk_end > raw.len() {
            return Err("truncated PNG chunk data".into());
        }
        let expected_crc = u32::from_be_bytes(
            raw[crc_offset..chunk_end]
                .try_into()
                .map_err(|_| "truncated PNG chunk CRC".to_string())?,
        );
        let actual_crc = crc32(&raw[position + 4..crc_offset]);
        if expected_crc != actual_crc {
            let kind = String::from_utf8_lossy(&raw[position + 4..position + 8]).into_owned();
            return Err(format!("PNG chunk {kind:?} has invalid CRC"));
        }
        let is_iend = &raw[position + 4..position + 8] == b"IEND";
        position = chunk_end;
        if is_iend {
            saw_iend = true;
            if data_len != 0 {
                return Err("IEND chunk has data".into());
            }
            if position != raw.len() {
                return Err("data after PNG IEND chunk".into());
            }
            break;
        }
    }
    if !saw_iend {
        return Err("PNG IEND chunk is missing".into());
    }
    Ok(())
}

pub(super) fn inspect_png(raw: &[u8], path: &Path) -> Result<PngInfo, String> {
    if raw.is_empty() {
        return Err("empty file".into());
    }
    if !raw.starts_with(PNG_SIGNATURE) {
        return Err("PNG signature is missing".into());
    }
    verify_png_container(raw)?;
    let decoded = image::load_from_memory_with_format(raw, image::ImageFormat::Png)
        .map_err(|error| format!("PNG verification failed: {error}"))?;
    let width = decoded.width();
    let height = decoded.height();
    if width == 0 || height == 0 {
        return Err("PNG has zero dimensions".into());
    }
    let bytes = u64::try_from(raw.len()).map_err(|_| "PNG is too large".to_string())?;
    let _ = path;
    Ok(PngInfo {
        width,
        height,
        bytes,
        checksum: actual_checksum(raw),
    })
}

/// Tabla CRC-32 (IEEE 802.3, reflected, polynomial `0xEDB88320`).
const CRC32_TABLE: [u32; 256] = {
    let mut table = [0_u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
};

/// CRC-32 incremental para verificar archivos en bloques sin cargarlos enteros.
struct Crc32(u32);

impl Crc32 {
    fn new() -> Self {
        Self(u32::MAX)
    }

    fn update(&mut self, bytes: &[u8]) {
        let mut crc = self.0;
        for byte in bytes {
            let index = ((crc ^ u32::from(*byte)) & 0xff) as usize;
            crc = CRC32_TABLE[index] ^ (crc >> 8);
        }
        self.0 = crc;
    }

    fn finish(&self) -> u32 {
        !self.0
    }
}

/// CRC-32 (IEEE 802.3, reflected, polynomial `0xEDB88320`).
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc32::new();
    crc.update(bytes);
    crc.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::test_support::*;

    #[test]
    fn png_header_parser_accepts_valid_and_rejects_truncated_or_corrupt_headers() {
        let temp = TestTemp::new("png-header");
        let valid = source_png(&temp, "valid.png");
        let bytes = fs::read(&valid).unwrap();
        let expected = PngHeader {
            width: 2,
            height: 1,
        };
        assert_eq!(parse_png_header(&bytes).unwrap(), expected);
        assert_eq!(inspect_png_header(&valid).unwrap(), expected);

        assert!(parse_png_header(&bytes[..20]).is_err(), "cabecera truncada");
        let mut bad_signature = bytes.clone();
        bad_signature[0] = 0;
        assert!(parse_png_header(&bad_signature).is_err());
        let mut bad_ihdr_crc = bytes.clone();
        bad_ihdr_crc[29] ^= 0xff;
        assert!(parse_png_header(&bad_ihdr_crc).is_err());
        let mut zero_width = bytes.clone();
        zero_width[16..20].copy_from_slice(&0_u32.to_be_bytes());
        assert!(parse_png_header(&zero_width).is_err());

        // Estructura de chunks: truncada o con datos después de IEND.
        let truncated = temp.root("truncated.png");
        fs::write(&truncated, &bytes[..bytes.len() - 5]).unwrap();
        assert!(inspect_png_header(&truncated).is_err());
        let trailing = temp.root("trailing.png");
        let mut with_trailing = bytes.clone();
        with_trailing.extend_from_slice(b"x");
        fs::write(&trailing, &with_trailing).unwrap();
        assert!(inspect_png_header(&trailing).is_err());
    }

}