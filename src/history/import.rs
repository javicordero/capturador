//! Importación de un PNG explícito al historial.

use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use super::{History, HistoryEntry, unix_ms_now};
use super::entry::render_meta;
use super::error::HistoryError;
use super::layout::{check_not_reparse_point, has_reparse_point, write_new_file};
use super::png::{PngHeader, inspect_png};

impl History {
    /// Copy an explicitly selected PNG into history.
    ///
    /// No extension allow-list replaces content verification: PNG signature,
    /// structure, dimensions, checksums and trailing PNG integrity must all
    /// verify. Source symlinks/junctions and non-regular files are rejected.
    /// The source may be a batch Clipboard PNG or any other explicitly chosen
    /// PNG, but is never modified. Source bytes are copied verbatim. On any
    /// history-side partial-write error created by this call, only this call's
    /// history-owned partial copy is removed; external files are never removed.
    pub fn import_png(&mut self, source: impl AsRef<Path>) -> Result<HistoryEntry, HistoryError> {
        let source = source.as_ref();
        check_not_reparse_point(source)?;
        let source_metadata =
            fs::symlink_metadata(source).map_err(|e| HistoryError::io(source, e))?;
        if !source_metadata.is_file() {
            return Err(HistoryError::UnsafePath {
                path: source.to_owned(),
                reason: "source is not a regular PNG file".into(),
            });
        }

        let raw = fs::read(source).map_err(|e| HistoryError::io(source, e))?;
        let info = inspect_png(&raw, source).map_err(|reason| HistoryError::InvalidPng {
            path: source.to_owned(),
            reason,
        })?;
        let created_unix_ms = unix_ms_now();
        let origin_name = source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "PNG".into());

        self.check_layout()?;
        let id = self.create_history_png(&raw)?;
        let png_path = self.images_dir.join(format!("{id}.png"));
        let meta_path = self.metadata_dir.join(format!("{id}.meta"));
        let entry = HistoryEntry {
            id,
            created_unix_ms,
            width: info.width,
            height: info.height,
            bytes: info.bytes,
            checksum: info.checksum,
            origin_name,
        };

        match write_new_file(&meta_path, render_meta(&entry).as_bytes()) {
            Ok(()) => {}
            Err(error) => {
                // Remove only a partial history-owned copy, never `source`.
                // `write_new_file` removes partial metadata only if it created it.
                let _ = fs::remove_file(&png_path); // created by `create_history_png`
                return Err(error);
            }
        }

        // La entrada recién escrita ya está verificada: el próximo scan no
        // necesita releerla.
        self.record_verified(
            id,
            &png_path,
            PngHeader {
                width: entry.width,
                height: entry.height,
            },
            entry.checksum.clone(),
        );
        self.rewrite_index()?;
        Ok(entry)
    }

    fn create_history_png(&self, raw: &[u8]) -> Result<u64, HistoryError> {
        let mut id = self.next_id()?;
        loop {
            let path = self.images_dir.join(format!("{id}.png"));
            check_not_reparse_point(&path)?;
            let opened = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path);
            match opened {
                Ok(mut file) => {
                    let result = (|| -> io::Result<()> {
                        file.write_all(raw)?;
                        file.sync_all()?;
                        Ok(())
                    })();
                    if let Err(error) = result {
                        let _ = fs::remove_file(&path); // created by this call
                        return Err(HistoryError::io(&path, error));
                    }
                    return Ok(id);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    id = id.checked_add(1).ok_or(HistoryError::InvalidId(u64::MAX))?;
                }
                Err(error) => return Err(HistoryError::io(&path, error)),
            }
        }
    }

    fn next_id(&self) -> Result<u64, HistoryError> {
        let mut highest = 0_u64;
        for (dir, extension) in [(&self.images_dir, "png"), (&self.metadata_dir, "meta")] {
            let entries = fs::read_dir(dir).map_err(|e| HistoryError::io(dir, e))?;
            for entry in entries {
                let entry = entry.map_err(|e| HistoryError::io(dir, e))?;
                let path = entry.path();
                if has_reparse_point(
                    &fs::symlink_metadata(&path).map_err(|e| HistoryError::io(&path, e))?,
                ) {
                    continue;
                }
                if path.extension().and_then(|e| e.to_str()) != Some(extension) {
                    continue;
                }
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                    && let Ok(id) = stem.parse::<u64>()
                {
                    highest = highest.max(id);
                }
            }
        }
        highest
            .checked_add(1)
            .ok_or(HistoryError::InvalidId(u64::MAX))
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::test_support::*;
    use crate::history::INDEX_FILE;
    use crate::history::png::actual_checksum;

    #[test]
    fn explicit_png_import_copies_verified_bytes_and_simple_metadata() {
        let temp = TestTemp::new("import");
        let source = source_png(&temp, "external original.PNG");
        // Verify the source extension is irrelevant; content is authoritative.
        let actual_source = temp.root("original.png");
        fs::rename(&source, &actual_source).unwrap();
        let original_bytes = fs::read(&actual_source).unwrap();
        let mut history = history(&temp);

        let entry = history.import_png(&actual_source).unwrap();
        assert_eq!(entry.id, 1);
        assert_eq!(entry.width, 2);
        assert_eq!(entry.height, 1);
        assert_eq!(entry.bytes, original_bytes.len() as u64);
        assert_eq!(entry.origin_name, "original.png");
        assert_eq!(entry.checksum, actual_checksum(&original_bytes));
        assert_eq!(fs::read(&actual_source).unwrap(), original_bytes);
        let history_path = history.png_path(entry.id).unwrap();
        assert_eq!(fs::read(&history_path).unwrap(), original_bytes);
        assert_eq!(history.read_png(entry.id).unwrap(), original_bytes);
        assert_eq!(history.read_metadata(entry.id).unwrap(), entry);
        assert_eq!(history.list().unwrap(), vec![entry.clone()]);

        let meta_path = history.metadata_path(entry.id).unwrap();
        let rendered = fs::read_to_string(meta_path).unwrap();
        assert!(rendered.starts_with("capturador-history-entry 1\n"));
        assert!(rendered.contains("checksum_algorithm=crc32\n"));
        assert!(rendered.contains("created_by=capturador-history\n"));
        assert!(rendered.contains("origin_name=original.png\n"));
        assert!(!rendered.contains(actual_source.to_string_lossy().as_ref()));

        let reopened = History::open(history.root()).unwrap();
        assert_eq!(reopened.list().unwrap(), vec![entry]);
        assert!(
            fs::read_to_string(history.root().join(INDEX_FILE))
                .unwrap()
                .starts_with("capturador-history-index 1\nentry=1\n")
        );
    }

    #[test]
    fn import_rejects_missing_non_png_and_corrupt_png_without_touching_source() {
        let temp = TestTemp::new("invalid-png");
        let mut history = history(&temp);
        let missing = temp.root("missing.png");
        assert!(history.import_png(&missing).is_err());

        let text = temp.root("text.png");
        fs::write(&text, b"not a png at all").unwrap();
        let original = fs::read(&text).unwrap();
        assert!(matches!(
            history.import_png(&text),
            Err(HistoryError::InvalidPng { .. })
        ));
        assert_eq!(fs::read(&text).unwrap(), original);

        let trailing = temp.root("trailing.png");
        let valid_for_trailing = source_png(&temp, "valid-for-trailing.png");
        let mut trailing_bytes = fs::read(valid_for_trailing).unwrap();
        trailing_bytes.extend_from_slice(b"trailing garbage");
        fs::write(&trailing, &trailing_bytes).unwrap();
        assert!(history.import_png(&trailing).is_err());
        assert_eq!(fs::read(&trailing).unwrap(), trailing_bytes);

        let truncated = temp.root("truncated.png");
        let valid = source_png(&temp, "valid.png");
        let mut bytes = fs::read(valid).unwrap();
        bytes.truncate(bytes.len() / 2);
        fs::write(&truncated, &bytes).unwrap();
        assert!(history.import_png(&truncated).is_err());
        assert_eq!(fs::read(&truncated).unwrap(), bytes);
        assert!(history.list().unwrap().is_empty());
    }

    #[test]
    fn explicit_import_accepts_clipboard_or_external_png_but_never_modifies_original() {
        let temp = TestTemp::new("clipboard-source");
        let clipboard = temp.root("Capturador/Clipboard/session-1");
        let source = clipboard.join("Captura-1.png");
        write_png(&source, 1, 1, &[9, 8, 7, 255]);
        let original = fs::read(&source).unwrap();
        let mut history = history(&temp);
        let entry = history.import_png(&source).unwrap();
        assert_eq!(fs::read(&source).unwrap(), original);
        assert!(source.exists());
        assert_eq!(history.read_png(entry.id).unwrap(), original);
    }

}
