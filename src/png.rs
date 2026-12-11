//! Verificación estructural barata de PNG: firma, IHDR, chunks, IEND y CRC-32.
//!
//! La comparten el lote (`batch`) y el historial (`history`) para que ambos
//! acepten y rechacen el mismo contenedor sin decodificar píxeles. No infla el
//! flujo comprimido: un archivo con CRC de chunks válidos pero zlib dañado pasa
//! esta comprobación; el fallo se detecta al decodificar la imagen.

/// Firma de 8 bytes de todo PNG.
pub(crate) const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Longitud de firma + chunk IHDR completo (longitud, tipo, 13 datos, CRC).
pub(crate) const PNG_HEADER_LEN: usize = 8 + 8 + 13 + 4;

/// Dimensiones leídas de la cabecera IHDR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PngHeader {
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Dimensiones y validez básica desde los primeros bytes de un PNG.
pub(crate) fn parse_png_header(raw: &[u8]) -> Result<PngHeader, String> {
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

/// Recorre los chunks de un PNG en memoria: longitudes coherentes, CRC de cada
/// chunk, IEND final sin datos sobrantes. No interpreta los datos de la imagen.
pub(crate) fn verify_png_container(raw: &[u8]) -> Result<(), String> {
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
pub(crate) struct Crc32(u32);

impl Crc32 {
    pub(crate) fn new() -> Self {
        Self(u32::MAX)
    }

    pub(crate) fn update(&mut self, bytes: &[u8]) {
        let mut crc = self.0;
        for byte in bytes {
            let index = ((crc ^ u32::from(*byte)) & 0xff) as usize;
            crc = CRC32_TABLE[index] ^ (crc >> 8);
        }
        self.0 = crc;
    }

    pub(crate) fn finish(&self) -> u32 {
        !self.0
    }
}

/// CRC-32 (IEEE 802.3, reflected, polynomial `0xEDB88320`).
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc32::new();
    crc.update(bytes);
    crc.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chunk PNG mínimo con su CRC correcto.
    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + data.len());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc_input = Vec::with_capacity(4 + data.len());
        crc_input.extend_from_slice(kind);
        crc_input.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
        out
    }

    fn minimal_png() -> Vec<u8> {
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&2_u32.to_be_bytes());
        ihdr.extend_from_slice(&1_u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut png = PNG_SIGNATURE.to_vec();
        png.extend_from_slice(&chunk(b"IHDR", &ihdr));
        png.extend_from_slice(&chunk(b"IDAT", &[0x78, 0x9c, 0x03, 0x00]));
        png.extend_from_slice(&chunk(b"IEND", &[]));
        png
    }

    #[test]
    fn header_parser_reads_dimensions_and_rejects_broken_headers() {
        let png = minimal_png();
        assert_eq!(
            parse_png_header(&png).unwrap(),
            PngHeader {
                width: 2,
                height: 1
            }
        );
        assert!(parse_png_header(&png[..20]).is_err());
        let mut bad_signature = png.clone();
        bad_signature[0] = 0;
        assert!(parse_png_header(&bad_signature).is_err());
        let mut bad_ihdr_crc = png.clone();
        bad_ihdr_crc[29] ^= 0xff;
        assert!(parse_png_header(&bad_ihdr_crc).is_err());
        let mut zero_width = png;
        zero_width[16..20].copy_from_slice(&0_u32.to_be_bytes());
        assert!(parse_png_header(&zero_width).is_err());
    }

    #[test]
    fn container_verifier_checks_chunk_crc_iend_and_trailing_data() {
        let png = minimal_png();
        verify_png_container(&png).unwrap();

        let mut bad_crc = png.clone();
        let last = bad_crc.len() - 1;
        bad_crc[last] ^= 0xff;
        assert!(verify_png_container(&bad_crc).is_err());

        let mut truncated = png.clone();
        truncated.truncate(truncated.len() - 5);
        assert!(verify_png_container(&truncated).is_err());

        let mut trailing = png;
        trailing.push(b'x');
        assert!(verify_png_container(&trailing).is_err());
    }
}
