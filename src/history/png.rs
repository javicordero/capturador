//! Verificación estructural de PNG: firma, IHDR, chunks, IEND y CRC-32.

use std::{
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

use super::layout::{check_not_reparse_point, has_reparse_point};
use crate::png::PNG_HEADER_LEN;
use crc32fast::Hasher as Crc32;

pub(super) use crate::png::{
    PNG_SIGNATURE, PngHeader, crc32, parse_png_header, verify_png_container,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PngInfo {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) bytes: u64,
    // `image` verifies compressed chunks; this is separately CRC-32 of every
    // PNG byte, matching the sidecar checksum.
    pub(super) checksum: String,
}

pub(super) fn actual_checksum(raw: &[u8]) -> String {
    format!("{:08x}", crc32(raw))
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
    let mut buffer = vec![0u8; len.min(64 * 1024) as usize];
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
        if chunk_crc.finalize() != u32::from_be_bytes(crc_bytes) {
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
    // El archivo puede haber crecido después de consultar sus metadatos.
    if file
        .read(&mut buffer[..1])
        .map_err(|e| PngFileFailure::Read(e.to_string()))?
        != 0
    {
        return Err(PngFileFailure::Corrupt("data after PNG IEND chunk".into()));
    }
    Ok(PngInfo {
        width: header.width,
        height: header.height,
        bytes: len,
        checksum: format!("{:08x}", file_crc.finalize()),
    })
}

/// Valida un PNG completo sin decodificar píxeles: firma, IHDR, CRC de cada
/// chunk, IEND final y CRC-32 global. Las dimensiones salen del IHDR.
///
/// No infla el flujo comprimido: un archivo con CRC de chunks válidos pero
/// zlib dañado pasa esta comprobación estructural. Las copias del historial
/// nunca se recodifican y se verifican igual al releerlas, así que el contrato
/// es el mismo en importación y en lectura.
pub(super) fn inspect_png(raw: &[u8], path: &Path) -> Result<PngInfo, String> {
    let header = parse_png_header(raw)?;
    verify_png_container(raw)?;
    let bytes = u64::try_from(raw.len()).map_err(|_| "PNG is too large".to_string())?;
    let _ = path;
    Ok(PngInfo {
        width: header.width,
        height: header.height,
        bytes,
        checksum: actual_checksum(raw),
    })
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

    #[test]
    fn inspect_png_validates_structure_without_decoding_pixels() {
        let temp = TestTemp::new("inspect-png");
        let valid = source_png(&temp, "valid.png");
        let bytes = fs::read(&valid).unwrap();
        let info = inspect_png(&bytes, &valid).unwrap();
        assert_eq!((info.width, info.height), (2, 1));
        assert_eq!(info.bytes, bytes.len() as u64);
        assert_eq!(info.checksum, actual_checksum(&bytes));

        // Contenedor válido con IDAT que no es zlib: la inspección estructural
        // no decodifica píxeles, así que lo acepta.
        let fake = fake_png_with_invalid_idat(2, 1);
        assert!(inspect_png(&fake, Path::new("fake.png")).is_ok());

        // Un CRC de chunk roto sí se rechaza.
        let mut corrupt = bytes.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0xff;
        assert!(inspect_png(&corrupt, &valid).is_err());
    }
}
