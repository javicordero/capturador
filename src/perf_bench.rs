//! Benchmarks headless de rendimiento (ignorados por defecto).
//!
//! Este módulo solo existe en compilaciones de prueba: `src/main.rs` lo declara
//! con `#[cfg(all(test, any(windows, target_os = "linux")))]`, así que no entra
//! en el binario.
//!
//! Cada benchmark es un `#[test] #[ignore]` que imprime sus tiempos por stdout;
//! hay que ejecutarlo con `--nocapture`. No hay aserciones de rendimiento: los
//! números se registran en `docs/swarm/reports/BASELINE-perf.md` a partir de
//! tres ejecuciones completas.
//!
//! Comando (PowerShell, release, una ejecución):
//! ```text
//! $env:LOCALAPPDATA = Join-Path $env:TEMP 'capturador-perf-profile'
//! cargo test --release --locked perf_bench -- --ignored --nocapture --test-threads=1
//! ```
//!
//! `LOCALAPPDATA` solo hace falta para la fase `import_png` del benchmark de
//! combinación: `batch::Store::new` escribe bajo el perfil del usuario y el
//! benchmark se niega a tocar el perfil real (sin esa variable, omite la fase).
//! El perfil temporal es desechable y se puede borrar al terminar.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::batch::Store;
use crate::combine::{CombineLayout, MemoryLimits, combine_from_paths};
use crate::history::History;
use crate::platform::capture::encode_capture_png;
use image::{Rgba, RgbaImage};

/// Tamaño de las capturas sintéticas: el lógico de un monitor 1080p.
const WIDTH: u32 = 1920;
const HEIGHT: u32 = 1080;

/// Imagen RGBA sintética y determinista. No es una foto: mezcla un gradiente
/// con la semilla para que el PNG no sea un color plano y el decodificador
/// haga trabajo real. Alfa 255 en todos los píxeles, como las capturas reales.
fn synthetic_rgba(width: u32, height: u32, seed: u32) -> RgbaImage {
    let mut image = RgbaImage::new(width, height);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let r = ((x * 7 + y * 3 + seed * 41) % 251) as u8;
        let g = ((x * 3 + y * 11 + seed * 17) % 241) as u8;
        let b = ((x * 13 + y * 5 + seed * 29) % 239) as u8;
        *pixel = Rgba([r, g, b, 255]);
    }
    image
}

/// Codifica con el codificador real de capturas (`Level(3)` + `Adaptive`,
/// RGB8 si la imagen es opaca).
fn encode_png(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    encode_capture_png(&mut bytes, rgba, width, height).expect("codificar PNG sintético");
    bytes
}

fn report_ms(label: &str, elapsed: Duration) -> f64 {
    let ms = elapsed.as_secs_f64() * 1000.0;
    println!("[perf_bench] {label}: {ms:.1} ms");
    ms
}

/// Directorio temporal eliminado al soltar.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default();
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "capturador-perf-{label}-{}-{stamp}-{serial}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("directorio temporal");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Pipeline de combinar del panel (`State::combine_batch`) sin estado de UI:
/// 8 PNG de 1920x1080 → `combine_from_paths` (decodifica los 8 y combina en
/// cuadrícula de 2 columnas) → `encode_capture_png` → `Store::import_png`.
///
/// Qué mide, en fases separadas:
/// 1. `decode+combine`: `combine_from_paths` completo, con
///    `MemoryLimits::default()` (incluye leer dimensiones, decodificar los 8
///    PNG con límites y construir la salida 3840x4320).
/// 2. `encode`: `encode_capture_png` sobre la salida combinada (RGB8 opaco).
/// 3. `import_png`: `Store::import_png` del PNG codificado (validación
///    decodificando el PNG, escritura y `sync_all`).
///
/// Qué NO mide: `busy`, mensajes, `Batch::adopt`, `sync_hud`/`sync_gallery` ni
/// el bloqueo del hilo de UI; esos pasos no tocan píxeles o dependen de Rune.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn combine_pipeline_8x1080p() {
    let dir = TempDir::new("combine");
    let mut paths = Vec::with_capacity(8);
    for index in 0..8u32 {
        let image = synthetic_rgba(WIDTH, HEIGHT, index);
        let bytes = encode_png(image.as_raw(), WIDTH, HEIGHT);
        let path = dir.join(&format!("captura-{index}.png"));
        fs::write(&path, &bytes).expect("escribir PNG sintético");
        paths.push(path);
    }

    let started = Instant::now();
    let combined = combine_from_paths(
        &paths,
        CombineLayout::Grid { columns: 2 },
        &MemoryLimits::default(),
    )
    .expect("combinar 8 capturas");
    let decode_combine = started.elapsed();
    report_ms(
        "combine/decode+combine (8x1920x1080 -> 3840x4320)",
        decode_combine,
    );
    assert_eq!(combined.dimensions(), (WIDTH * 2, HEIGHT * 4));

    let started = Instant::now();
    let png = encode_png(combined.as_raw(), combined.width(), combined.height());
    let encode = started.elapsed();
    report_ms("combine/encode PNG (RGB8 Level(3) Adaptive)", encode);

    let mut total = decode_combine + encode;
    match std::env::var_os("LOCALAPPDATA") {
        Some(value) if value.to_string_lossy().contains("capturador-perf") => {
            let mut store = Store::new().expect("abrir almacén del lote");
            let started = Instant::now();
            let capture = store.import_png(&png).expect("importar PNG combinado");
            let import = started.elapsed();
            report_ms("combine/import_png (decodifica + escribe + fsync)", import);
            total += import;
            assert_eq!(capture.dimensions, (WIDTH * 2, HEIGHT * 4));
        }
        _ => println!(
            "[perf_bench] combine/import_png: OMITIDO (LOCALAPPDATA no apunta a un perfil que contenga 'capturador-perf')"
        ),
    }
    report_ms("combine/total (sin abrir el almacén)", total);
}

/// Una pasada completa de `History::scan()` sobre 50 entradas.
///
/// `scan` ya no decodifica píxeles (FULL-22 H-02): lee mtime/tamaño, la
/// cabecera IHDR y la estructura de chunks, contrasta con el sidecar y
/// reutiliza la caché por (ruta, mtime, tamaño). Se miden dos pasadas:
/// `warm` (caché poblada por las importaciones, el caso real de la app) y
/// `cold` (caché vacía, comparable con el baseline anterior).
///
/// Datos sintéticos: un PNG de 1920x1080 generado con `encode_capture_png` e
/// importado 50 veces con `History::import_png` (la API real, con fsync). El
/// layout en disco es el que produce el historial bajo un directorio temporal:
/// `.capturador-history`, `index.txt`, `images/<id>.png`, `metadata/<id>.meta`
/// y `.tmp`. Las 50 entradas comparten los mismos bytes PNG de origen; solo
/// cambian id y sidecar.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn history_scan_50x1080p() {
    const ENTRIES: usize = 50;
    let dir = TempDir::new("history");
    let root = dir.join("history");
    let source = dir.join("origen.png");
    let image = synthetic_rgba(WIDTH, HEIGHT, 99);
    fs::write(&source, encode_png(image.as_raw(), WIDTH, HEIGHT)).expect("escribir fuente");

    let mut history = History::open(&root).expect("abrir historial");
    for _ in 0..ENTRIES {
        history.import_png(&source).expect("importar al historial");
    }

    // Con caché: el caso real de la app tras importar/listar.
    let started = Instant::now();
    let report = history.scan().expect("escanear historial");
    let warm = started.elapsed();
    report_ms(
        &format!("history/scan warm ({ENTRIES} entradas 1920x1080)"),
        warm,
    );
    assert_eq!(report.entries.len(), ENTRIES);
    assert!(report.issues.is_empty(), "issues: {}", report.issues.len());

    // En frío: comparable con el baseline, que no tenía caché.
    history.clear_scan_cache();
    let started = Instant::now();
    let report = history.scan().expect("escanear historial en frío");
    let cold = started.elapsed();
    report_ms(
        &format!("history/scan cold ({ENTRIES} entradas 1920x1080)"),
        cold,
    );
    assert_eq!(report.entries.len(), ENTRIES);
    assert!(report.issues.is_empty(), "issues: {}", report.issues.len());
}
