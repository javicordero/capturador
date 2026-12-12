//! Modelo de entradas, sidecar `metadata/<id>.meta`, índice `index.txt` y
//! lectura verificada de una entrada.

use std::{collections::BTreeMap, fs, io, path::Path};

use super::error::HistoryError;
use super::layout::{atomic_replace, check_not_reparse_point, read_regular_file};
use super::png::{PngFileFailure, PngHeader, PngInfo, inspect_png, verify_png_file};
use super::scan::{EntryFailure, ScanIssueKind};
use super::{
    CHECKSUM_ALGORITHM, CREATED_BY, ENTRY_MAGIC, FORMAT_VERSION, History, INDEX_MAGIC, validate_id,
};

/// Simple persisted and returned metadata for one verified history PNG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: u64,
    /// Milliseconds since Unix epoch. Recovery uses an existing value, source
    /// file modification time, or zero when no timestamp can be recovered.
    pub created_unix_ms: u64,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    /// Lowercase hexadecimal CRC-32 of the PNG bytes.
    pub checksum: String,
    /// Original file *name*, if known; never required for recovery.
    pub origin_name: String,
}

#[derive(Debug)]
pub(super) enum LoadError {
    Missing,
    Corrupt(String),
    Unsupported(String),
    Unsafe(String),
    Io(String),
}

fn checked_png_path(history: &History, id: u64) -> Result<std::path::PathBuf, EntryFailure> {
    let path = history.images_dir.join(format!("{id}.png"));
    check_not_reparse_point(&path).map_err(|error| EntryFailure {
        kind: ScanIssueKind::UnsafeLink,
        detail: error.to_string(),
    })?;
    Ok(path)
}

/// Verifica por bloques cuando el consumidor no necesita conservar el PNG.
pub(super) fn verified_metadata(history: &History, id: u64) -> Result<HistoryEntry, EntryFailure> {
    let path = checked_png_path(history, id)?;
    let info = verify_png_file(&path).map_err(|error| {
        let (kind, detail) = match error {
            PngFileFailure::Missing(detail) => (ScanIssueKind::MissingPng, detail),
            PngFileFailure::Read(detail) => (ScanIssueKind::ReadFailed, detail),
            PngFileFailure::Corrupt(detail) => (ScanIssueKind::CorruptPng, detail),
        };
        EntryFailure { kind, detail }
    })?;
    match_sidecar(history, id, &path, info)
}

fn read_verified(history: &History, id: u64) -> Result<(HistoryEntry, Vec<u8>), EntryFailure> {
    let png_path = checked_png_path(history, id)?;
    let raw = read_regular_file(&png_path).map_err(|error| match error {
        HistoryError::Io { source, .. } if source.kind() == io::ErrorKind::NotFound => {
            EntryFailure {
                kind: ScanIssueKind::MissingPng,
                detail: source.to_string(),
            }
        }
        other => EntryFailure {
            kind: ScanIssueKind::ReadFailed,
            detail: other.to_string(),
        },
    })?;
    let info = inspect_png(&raw, &png_path).map_err(|detail| EntryFailure {
        kind: ScanIssueKind::CorruptPng,
        detail,
    })?;
    Ok((match_sidecar(history, id, &png_path, info)?, raw))
}

fn match_sidecar(
    history: &History,
    id: u64,
    png_path: &Path,
    info: PngInfo,
) -> Result<HistoryEntry, EntryFailure> {
    let meta_path = history.metadata_dir.join(format!("{id}.meta"));
    let meta = read_meta(&meta_path, id).map_err(|error| match error {
        LoadError::Missing => EntryFailure {
            kind: ScanIssueKind::MissingMetadata,
            detail: "metadata is missing".into(),
        },
        LoadError::Corrupt(detail) => EntryFailure {
            kind: ScanIssueKind::CorruptMetadata,
            detail,
        },
        LoadError::Unsupported(detail) => EntryFailure {
            kind: ScanIssueKind::UnsupportedVersion,
            detail,
        },
        LoadError::Unsafe(detail) => EntryFailure {
            kind: ScanIssueKind::UnsafeLink,
            detail,
        },
        LoadError::Io(detail) => EntryFailure {
            kind: ScanIssueKind::ReadFailed,
            detail,
        },
    })?;

    if meta.checksum != info.checksum {
        return Err(EntryFailure {
            kind: ScanIssueKind::ChecksumMismatch,
            detail: "whole-file CRC-32 differs from sidecar".into(),
        });
    }
    if meta.bytes != info.bytes || meta.width != info.width || meta.height != info.height {
        return Err(EntryFailure {
            kind: ScanIssueKind::MetadataMismatch,
            detail: "byte length or dimensions differ from sidecar".into(),
        });
    }

    let header = PngHeader {
        width: info.width,
        height: info.height,
    };
    history.record_verified(id, png_path, header, info.checksum);
    Ok(meta)
}

pub(super) fn render_meta(entry: &HistoryEntry) -> String {
    let mut out = String::new();
    out.push_str(ENTRY_MAGIC);
    out.push(' ');
    out.push_str(&FORMAT_VERSION.to_string());
    out.push('\n');
    push_meta(&mut out, "id", &entry.id.to_string());
    push_meta(
        &mut out,
        "created_unix_ms",
        &entry.created_unix_ms.to_string(),
    );
    push_meta(&mut out, "width", &entry.width.to_string());
    push_meta(&mut out, "height", &entry.height.to_string());
    push_meta(&mut out, "bytes", &entry.bytes.to_string());
    push_meta(&mut out, "checksum", &entry.checksum);
    push_meta(&mut out, "checksum_algorithm", CHECKSUM_ALGORITHM);
    push_meta(&mut out, "origin_name", &percent_encode(&entry.origin_name));
    push_meta(&mut out, "created_by", CREATED_BY);
    out
}

fn push_meta(out: &mut String, key: &str, value: &str) {
    out.push_str(key);
    out.push('=');
    out.push_str(value);
    out.push('\n');
}

pub(super) fn read_meta(path: &Path, id: u64) -> Result<HistoryEntry, LoadError> {
    check_not_reparse_point(path).map_err(|e| LoadError::Unsafe(e.to_string()))?;
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
        Err(error) => return Err(LoadError::Io(error.to_string())),
    };
    parse_meta(&contents, id, path)
}

fn parse_meta(contents: &str, id: u64, path: &Path) -> Result<HistoryEntry, LoadError> {
    let _ = path;
    let mut lines = contents.lines();
    let header = lines
        .next()
        .ok_or_else(|| LoadError::Corrupt("empty sidecar".into()))?;
    check_header(header, ENTRY_MAGIC)?;
    let mut fields = BTreeMap::new();
    for line in lines {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(LoadError::Corrupt(format!("malformed line {line:?}")));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(LoadError::Corrupt("empty key".into()));
        }
        if fields.insert(key.to_owned(), value.to_owned()).is_some() {
            return Err(LoadError::Corrupt(format!("duplicate key {key}")));
        }
    }

    let required = |key: &str| -> Result<String, LoadError> {
        fields
            .get(key)
            .cloned()
            .ok_or_else(|| LoadError::Corrupt(format!("missing key {key}")))
    };
    let number = |key: &str| -> Result<u64, LoadError> {
        required(key)?
            .parse::<u64>()
            .map_err(|_| LoadError::Corrupt(format!("invalid integer key {key}")))
    };

    let meta_id = number("id")?;
    if meta_id != id || meta_id == 0 {
        return Err(LoadError::Corrupt(format!(
            "id mismatch: filename {id}, metadata {meta_id}"
        )));
    }
    let width_u64 = number("width")?;
    let height_u64 = number("height")?;
    let width =
        u32::try_from(width_u64).map_err(|_| LoadError::Corrupt("width overflow".into()))?;
    let height =
        u32::try_from(height_u64).map_err(|_| LoadError::Corrupt("height overflow".into()))?;
    if width == 0 || height == 0 {
        return Err(LoadError::Corrupt("zero dimensions".into()));
    }
    let checksum = required("checksum")?;
    if checksum.len() != 8
        || !checksum
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(LoadError::Corrupt(
            "checksum must be lowercase hex CRC-32".into(),
        ));
    }
    if required("checksum_algorithm")? != CHECKSUM_ALGORITHM {
        return Err(LoadError::Unsupported(format!(
            "checksum algorithm {:?}; expected {CHECKSUM_ALGORITHM}",
            required("checksum_algorithm")?
        )));
    }
    if required("created_by")? != CREATED_BY {
        return Err(LoadError::Corrupt(
            "created_by does not identify history".into(),
        ));
    }
    let origin_encoded = required("origin_name")?;
    let origin_name = percent_decode(&origin_encoded)
        .map_err(|detail| LoadError::Corrupt(format!("origin_name: {detail}")))?;

    Ok(HistoryEntry {
        id,
        created_unix_ms: number("created_unix_ms")?,
        width,
        height,
        bytes: number("bytes")?,
        checksum,
        origin_name,
    })
}

fn check_header(header: &str, magic: &str) -> Result<(), LoadError> {
    let mut parts = header.split_whitespace();
    let actual_magic = parts.next().unwrap_or_default();
    let version_text = parts.next().unwrap_or_default();
    if actual_magic != magic {
        return Err(LoadError::Corrupt(format!(
            "wrong magic in header {header:?}"
        )));
    }
    let version = version_text
        .parse::<u32>()
        .map_err(|_| LoadError::Corrupt(format!("invalid version in header {header:?}")))?;
    if version != FORMAT_VERSION {
        return Err(LoadError::Unsupported(format!(
            "format version {version}; supported version {FORMAT_VERSION}"
        )));
    }
    if parts.next().is_some() {
        return Err(LoadError::Corrupt(format!(
            "extra header data in {header:?}"
        )));
    }
    Ok(())
}

fn render_index(ids: &[u64]) -> String {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut out = format!("{INDEX_MAGIC} {FORMAT_VERSION}\n");
    for id in ids {
        out.push_str(&format!("entry={id}\n"));
    }
    out
}

pub(super) fn load_index(path: &Path) -> Result<Vec<u64>, LoadError> {
    check_not_reparse_point(path).map_err(|e| LoadError::Unsafe(e.to_string()))?;
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(LoadError::Missing),
        Err(error) => return Err(LoadError::Io(error.to_string())),
    };
    let mut lines = contents.lines();
    let header = lines
        .next()
        .ok_or_else(|| LoadError::Corrupt("empty index".into()))?;
    check_header(header, INDEX_MAGIC)?;
    let mut ids = Vec::new();
    for line in lines {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(LoadError::Corrupt(format!("malformed index line {line:?}")));
        };
        if key != "entry" {
            return Err(LoadError::Corrupt(format!("unknown index key {key:?}")));
        }
        let id = value
            .parse::<u64>()
            .map_err(|_| LoadError::Corrupt(format!("invalid id in {line:?}")))?;
        if id == 0 {
            return Err(LoadError::Corrupt("id zero is invalid".into()));
        }
        ids.push(id);
    }
    Ok(ids)
}

fn entry_failure_to_history(history: &History, id: u64, failure: EntryFailure) -> HistoryError {
    match failure.kind {
        ScanIssueKind::MissingPng | ScanIssueKind::MissingMetadata => HistoryError::NotFound { id },
        ScanIssueKind::UnsafeLink => HistoryError::UnsafePath {
            path: history.images_dir.join(format!("{id}.png")),
            reason: failure.detail,
        },
        ScanIssueKind::UnsupportedVersion => HistoryError::UnsupportedVersion {
            path: history.metadata_dir.join(format!("{id}.meta")),
            version: failure.detail,
        },
        ScanIssueKind::ReadFailed => HistoryError::ReadFailed {
            path: history.images_dir.join(format!("{id}.png")),
            reason: failure.detail,
        },
        _ => HistoryError::Corrupt {
            id,
            reason: failure.detail,
        },
    }
}

fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(*byte));
        } else {
            out.push('%');
            out.push(char::from(b"0123456789ABCDEF"[usize::from(byte >> 4)]));
            out.push(char::from(b"0123456789ABCDEF"[usize::from(byte & 0x0f)]));
        }
    }
    out
}

fn percent_decode(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            decoded.push(bytes[index]);
            index += 1;
            continue;
        }
        if index + 2 >= bytes.len() {
            return Err("truncated percent escape".into());
        }
        let high =
            hex_value(bytes[index + 1]).ok_or_else(|| "invalid percent escape".to_string())?;
        let low =
            hex_value(bytes[index + 2]).ok_or_else(|| "invalid percent escape".to_string())?;
        decoded.push((high << 4) | low);
        index += 3;
    }
    String::from_utf8(decoded).map_err(|_| "decoded value is not UTF-8".into())
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

impl History {
    /// Read one verified PNG copy. Nothing is silently repaired or deleted;
    /// call `recover()` explicitly for damaged derived metadata.
    pub fn read_png(&self, id: u64) -> Result<Vec<u8>, HistoryError> {
        self.read_entry_with_png(id).map(|(_, bytes)| bytes)
    }

    /// Read one verified history entry's simple persisted metadata.
    pub fn read_metadata(&self, id: u64) -> Result<HistoryEntry, HistoryError> {
        validate_id(id)?;
        self.check_layout()?;
        verified_metadata(self, id).map_err(|failure| entry_failure_to_history(self, id, failure))
    }

    /// Read one verified history entry together with its verified PNG bytes
    /// in a single read and verification pass of the file.
    ///
    /// Restoring an entry needs both the metadata and the bytes; reading them
    /// separately would read the PNG, verify every chunk CRC and compute the
    /// whole-file CRC-32 twice. Nothing is silently repaired or deleted.
    pub fn read_entry_with_png(&self, id: u64) -> Result<(HistoryEntry, Vec<u8>), HistoryError> {
        validate_id(id)?;
        self.check_layout()?;
        read_verified(self, id).map_err(|failure| entry_failure_to_history(self, id, failure))
    }

    /// Verify PNG structure and checksum without changing anything.
    pub fn verify(&self, id: u64) -> Result<(), HistoryError> {
        self.read_metadata(id).map(|_| ())
    }

    pub(super) fn rewrite_index(&self) -> Result<(), HistoryError> {
        let scan = self.scan()?;
        let ids: Vec<_> = scan.entries.iter().map(|entry| entry.id).collect();
        atomic_replace(
            &self.tmp_dir,
            &self.index_path,
            render_index(&ids).as_bytes(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::crc32;
    use crate::history::test_support::*;

    #[test]
    fn unicode_origin_file_name_roundtrips_through_the_sidecar() {
        let temp = TestTemp::new("unicode-origin");
        let source = temp.root("ñandú 100% = raro.png");
        write_png(&source, 1, 1, &[1, 2, 3, 255]);
        let mut history = history(&temp);
        let entry = history.import_png(&source).unwrap();
        assert_eq!(entry.origin_name, "ñandú 100% = raro.png");
        let reopened = History::open(history.root()).unwrap();
        let listed = reopened.list().unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].origin_name, "ñandú 100% = raro.png");
        assert_eq!(listed[0].id, entry.id);
    }

    #[test]
    fn read_entry_with_png_returns_the_same_verified_metadata_and_bytes_in_one_pass() {
        let temp = TestTemp::new("read-entry-with-png");
        let source = source_png(&temp, "source.png");
        let mut history = history(&temp);
        let imported = history.import_png(&source).unwrap();

        let (entry, bytes) = history.read_entry_with_png(imported.id).unwrap();
        assert_eq!(entry, imported);
        assert_eq!(entry, history.read_metadata(imported.id).unwrap());
        assert_eq!(bytes, history.read_png(imported.id).unwrap());

        // Un id inexistente se comporta igual que en las lecturas separadas.
        assert!(matches!(
            history.read_entry_with_png(imported.id + 1),
            Err(HistoryError::NotFound { .. })
        ));
    }

    #[test]
    fn streamed_verification_checks_chunks_beyond_the_first_block_even_after_cache_hits() {
        let temp = TestTemp::new("streamed-verification");
        let source = source_png(&temp, "large.png");
        let mut bytes = fs::read(&source).unwrap();
        let data = vec![42; 150_000];
        bytes.splice(33..33, png_chunk(b"ruSt", &data));
        fs::write(&source, &bytes).unwrap();
        let mut history = history(&temp);
        let entry = history.import_png(&source).unwrap();
        assert_eq!(history.read_metadata(entry.id).unwrap(), entry);
        bytes[140_000] ^= 1;
        fs::write(history.images_dir.join(format!("{}.png", entry.id)), bytes).unwrap();
        assert!(matches!(
            history.verify(entry.id),
            Err(HistoryError::Corrupt { .. })
        ));
        assert!(matches!(
            history.read_png(entry.id),
            Err(HistoryError::Corrupt { .. })
        ));
    }

    #[test]
    fn percent_escaping_roundtrip_and_crc32_known_vector() {
        let original = "español 100% & name=\\n\t?.png";
        let encoded = percent_encode(original);
        assert!(!encoded.contains('\n'));
        assert!(!encoded.contains('='));
        assert_eq!(percent_decode(&encoded).unwrap(), original);
        assert!(percent_decode("%").is_err());
        assert!(percent_decode("%ZZ").is_err());
        assert_eq!(format!("{:08x}", crc32(b"123456789")), "cbf43926");
    }
}
