//! Utilidades compartidas por las pruebas del historial.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use image::{ExtendedColorType, ImageEncoder};

use super::History;
use super::png::{PNG_SIGNATURE, crc32};
use super::scan::{ScanIssueKind, ScanReport};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) struct TestTemp {
    pub(crate) path: PathBuf,
}

impl TestTemp {
    pub(crate) fn new(test_name: &str) -> Self {
        let unique = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let base = std::env::temp_dir().join("opencode");
        fs::create_dir_all(&base).unwrap();
        let path = base.join(format!(
            "capturador-history-{test_name}-{}-{nanos}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        Self { path }
    }

    pub(crate) fn root(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TestTemp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path); // unique test-owned tree
    }
}

pub(crate) fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let file = fs::File::create(path).unwrap();
    let mut writer = io::BufWriter::new(file);
    image::codecs::png::PngEncoder::new(&mut writer)
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)
        .unwrap();
    writer.flush().unwrap();
}

pub(crate) fn source_png(temp: &TestTemp, name: &str) -> PathBuf {
    let source = temp.root(name);
    write_png(&source, 2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]);
    source
}

pub(crate) fn history(temp: &TestTemp) -> History {
    History::open(temp.root("history")).unwrap()
}

pub(crate) fn issue_kind(scan: &ScanReport, kind: ScanIssueKind) -> bool {
    scan.issues.iter().any(|issue| issue.kind == kind)
}

pub(crate) fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    out
}

pub(crate) fn fake_png_with_invalid_idat(width: u32, height: u32) -> Vec<u8> {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // RGBA8, sin entrelazar
    let mut raw = PNG_SIGNATURE.to_vec();
    raw.extend_from_slice(&png_chunk(b"IHDR", &ihdr));
    raw.extend_from_slice(&png_chunk(b"IDAT", b"not a zlib stream"));
    raw.extend_from_slice(&png_chunk(b"IEND", &[]));
    raw
}

pub(crate) fn try_symlink_file(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    let result = std::os::windows::fs::symlink_file(target, link);
    #[cfg(unix)]
    let result = std::os::unix::fs::symlink(target, link);
    #[cfg(not(any(windows, unix)))]
    let result: io::Result<()> = Err(io::Error::other("unsupported"));
    match result {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => false,
        Err(error) if error.raw_os_error() == Some(1314) => false, // Windows privilege not held
        Err(error) => panic!("could not create test symlink: {error}"),
    }
}

pub(crate) fn try_symlink_dir(target: &Path, link: &Path) -> bool {
    #[cfg(windows)]
    let result = std::os::windows::fs::symlink_dir(target, link);
    #[cfg(unix)]
    let result = std::os::unix::fs::symlink(target, link);
    #[cfg(not(any(windows, unix)))]
    let result: io::Result<()> = Err(io::Error::other("unsupported"));
    match result {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => false,
        Err(error) if error.raw_os_error() == Some(1314) => false, // test skipped, no privilege requested
        Err(error) => panic!("could not create test directory symlink: {error}"),
    }
}

#[test]
fn unique_temporary_test_directories_and_no_network_or_privilege_requirements() {
    let a = TestTemp::new("unique");
    let b = TestTemp::new("unique");
    assert_ne!(a.path, b.path);
    assert!(a.path.is_dir());
    assert!(b.path.is_dir());
    assert!(!a.path.to_string_lossy().contains("Clipboard"));
}
