//! Benchmarks headless de rendimiento (ignorados por defecto).
//!
//! Este módulo solo existe en compilaciones de prueba: `src/main.rs` lo declara
//! con `#[cfg(all(test, any(windows, target_os = "linux")))]`, así que no entra
//! en el binario.
//!
//! Cada benchmark es un `#[test] #[ignore]` que imprime sus tiempos por stdout;
//! hay que ejecutarlo con `--nocapture`. No hay aserciones de rendimiento: los
//! números de Linux se registran en `docs/rendimiento-linux.md` a partir de
//! cinco pasadas tras una de calentamiento; las referencias históricas de
//! Windows están en `docs/swarm/reports/BASELINE-perf.md`.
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
//!
//! La ampliación cubre rutas de PERF-A2/A3/A5 sin banco: frame lógico y
//! reconciliación de la galería con 100/1000/5000 ítems, decode/preview del pin
//! a 1080p y 4K, decode del portapapeles y `dropfiles` (sin publicar), fases
//! puras del overlay sobre un DIB sintético, `DwmFlush` y la importación de un
//! PNG 4K al historial. Ningún benchmark escribe en el portapapeles real, en el
//! registro ni en las preferencias: todo usa datos sintéticos y directorios
//! temporales.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::batch::{Store, save_many};
use crate::combine::{CombineLayout, MemoryLimits, combine_from_paths};
use crate::gallery::{Gallery, Item, MAX_CACHED_THUMBS};
use crate::history::History;
use crate::history_runtime::{HistoryFilter, HistoryService};
use crate::pin::{MAX_DECODED_PREVIEWS, PinContent, PreviewCache};
use crate::platform::capture::{RectI, crop_bgra_to_rgba, darken_pixels, encode_capture_png};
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
///    estructural con CRC, escritura y `sync_all`).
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
            report_ms("combine/import_png (CRC + escribe + fsync)", import);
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

// ---------------------------------------------------------------------------
// Ampliación: galería, pin, portapapeles, overlay, compositor e historial
// ---------------------------------------------------------------------------

/// Imprime milisegundos y el tamaño del búfer resultante de una fase.
fn report_ms_bytes(label: &str, elapsed: Duration, bytes: u64) {
    let ms = elapsed.as_secs_f64() * 1000.0;
    println!("[perf_bench] {label}: {ms:.1} ms, {bytes} bytes");
}

/// Ítems sintéticos de galería: id estable, ruta bajo `dir` y metadatos.
fn gallery_items(count: usize, dir: &TempDir) -> Vec<Item> {
    (0..count)
        .map(|index| {
            Item::with_metadata(
                index as u64 + 1,
                dir.join(&format!("captura-{index:05}.png")),
                UNIX_EPOCH + Duration::from_secs(index as u64),
                (WIDTH, HEIGHT),
            )
        })
        .collect()
}

/// Mismo cálculo que la vista, sin layout ni pintado de Rune.
fn gallery_frame_work(gallery: &Gallery) {
    std::hint::black_box(std::hint::black_box(gallery).selection_summary());
}

/// Selección de la galería a 100/1000/5000 ítems, sin E/S ni pintado.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn gallery_frame_items() {
    let dir = TempDir::new("gallery-frame");
    for count in [100usize, 1000, 5000] {
        let items = gallery_items(count, &dir);
        for mode in ["sin selección", "1 seleccionado", "todos"] {
            let mut gallery = Gallery::with_items(|_, _| {}, items.clone());
            match mode {
                "1 seleccionado" => gallery.toggle_item(1),
                "todos" => gallery.select_all(),
                _ => {}
            }
            let frames = 500;
            let started = Instant::now();
            for _ in 0..frames {
                gallery_frame_work(&gallery);
            }
            let elapsed = started.elapsed();
            let ms = elapsed.as_secs_f64() * 1000.0;
            println!(
                "[perf_bench] gallery/frame {count} ítems, {mode}, {frames} frames: {ms:.1} ms total, {:.6} ms/frame",
                ms / frames as f64
            );
        }
    }
}

/// `set_items` con la galería oculta y visible a 100/1000/5000 ítems.
///
/// Oculta mide el trabajo que PERF-A3 P1 marca como pagado aunque la ventana
/// nunca se abra (BTreeSet de ids, clon de selección y `retain`). Visible mide
/// la reconciliación de PERF-A3 P2: puntuar y ordenar todos los ítems para
/// retener como mucho `MAX_CACHED_THUMBS`. Los 48 primeros ítems apuntan a un
/// PNG real de 16x16 para que la caché de Rune tenga archivos válidos; el resto
/// no se decodifica.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn gallery_set_items_hidden_visible() {
    let dir = TempDir::new("gallery-sync");
    let tiny = encode_png(synthetic_rgba(16, 16, 1).as_raw(), 16, 16);
    for index in 0..MAX_CACHED_THUMBS {
        fs::write(dir.join(&format!("captura-{index:05}.png")), &tiny)
            .expect("escribir miniatura sintética");
    }
    for count in [100usize, 1000, 5000] {
        let mut hidden = Gallery::with_items(|_, _| {}, gallery_items(count, &dir));
        hidden.set_window_visible(false);
        let started = Instant::now();
        hidden.set_items(gallery_items(count, &dir));
        let elapsed = started.elapsed();
        println!(
            "[perf_bench] gallery/set_items oculta {count} ítems: {:.1} ms, miniaturas retenidas {}",
            elapsed.as_secs_f64() * 1000.0,
            hidden.thumbnail_count()
        );

        let mut visible = Gallery::with_items(|_, _| {}, gallery_items(count, &dir));
        let started = Instant::now();
        visible.set_items(gallery_items(count, &dir));
        let elapsed = started.elapsed();
        println!(
            "[perf_bench] gallery/set_items visible {count} ítems: {:.1} ms, miniaturas encoladas {}",
            elapsed.as_secs_f64() * 1000.0,
            visible.thumbnail_count()
        );
        // Suelta los handles antes del siguiente tamaño; las decodificaciones
        // ya encoladas en Rune no se pueden cancelar y no se esperan aquí.
        visible.set_window_visible(false);
    }
}

/// Decode/preview del pin con un PNG sintético de 1080p y de 4K.
///
/// `PinContent::from_png` es la ruta real del worker: decodifica el PNG a
/// resolución completa y solo después reduce a 1080 (`decode_preview`). Por
/// eso el pico teórico es el RGBA original más la preview, no la preview sola
/// (PERF-A2 A2-15). Se usan cachés nuevas por pasada para forzar el decode.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn pin_preview_decode_1080p_4k() {
    let dir = TempDir::new("pin-preview");
    for (label, width, height) in [("1080p", WIDTH, HEIGHT), ("4K", 3840, 2160)] {
        let image = synthetic_rgba(width, height, 7);
        let png = encode_png(image.as_raw(), width, height);
        let path = dir.join(&format!("pin-{label}.png"));
        fs::write(&path, &png).expect("escribir PNG del pin");
        for pass in 1..=3 {
            let cache = PreviewCache::shared(MAX_DECODED_PREVIEWS);
            let started = Instant::now();
            let content = PinContent::from_png(&path, &cache).expect("decodificar preview del pin");
            let elapsed = started.elapsed();
            let (original_w, original_h) = content.original_size();
            let preview = content.image().expect("preview retenida");
            let (preview_w, preview_h) = preview.size();
            let preview_bytes = u64::from(preview_w) * u64::from(preview_h) * 4;
            let peak_bytes = u64::from(original_w) * u64::from(original_h) * 4 + preview_bytes;
            println!(
                "[perf_bench] pin/decode_preview {label} pasada {pass}: {:.1} ms, PNG {} B, preview {}x{} = {} B, pico teórico (RGBA original + preview) {} B",
                elapsed.as_secs_f64() * 1000.0,
                png.len(),
                preview_w,
                preview_h,
                preview_bytes,
                peak_bytes
            );
            drop(content);
        }
    }
}

/// Fase de decode de `clipboard::publish` con un PNG 4K, sin tocar el
/// portapapeles del usuario.
///
/// `publish` decodifica el PNG completo a RGBA8 antes de construir los DIB
/// (PERF-A2 A2-01) y `dropfiles` serializa la lista de archivos. La
/// serialización DIB y la transferencia no se ejercitan: `dib_block` es
/// privada y publicar abriría el portapapeles real. El tamaño de los DIB se
/// imprime calculado con la misma fórmula de cabecera + filas.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn clipboard_publish_decode_4k() {
    let dir = TempDir::new("clipboard");
    let image = synthetic_rgba(3840, 2160, 11);
    let png = encode_png(image.as_raw(), 3840, 2160);
    let path = dir.join("captura-4k.png");
    fs::write(&path, &png).expect("escribir PNG 4K");

    // Mismo decode que clipboard::publish: PNG -> RgbaImage -> RGBA8.
    let started = Instant::now();
    let rgba = image::ImageReader::open(&path)
        .expect("abrir PNG 4K")
        .decode()
        .expect("decodificar PNG 4K")
        .into_rgba8();
    report_ms_bytes(
        "clipboard/publish decode 4K (PNG -> RGBA8)",
        started.elapsed(),
        rgba.as_raw().len() as u64,
    );

    #[cfg(windows)]
    {
        let paths = (0..1000)
            .map(|index| dir.join(&format!("captura-{index:04}.png")))
            .collect::<Vec<_>>();
        let started = Instant::now();
        let bytes = crate::clipboard::dropfiles(&paths).expect("serializar CF_HDROP");
        report_ms_bytes(
            "clipboard/dropfiles 1000 rutas (sin publicar)",
            started.elapsed(),
            bytes.len() as u64,
        );
    }

    let (width, height) = (rgba.width(), rgba.height());
    let pitch24 = (width as usize * 3 + 3) & !3;
    let dib = 40 + pitch24 * height as usize;
    let dib_v5 = 124 + width as usize * 4 * height as usize;
    println!(
        "[perf_bench] clipboard/DIBs 4K calculados: CF_DIB {dib} B + CF_DIBV5 {dib_v5} B = {} B (no medidos: serialización privada)",
        dib + dib_v5
    );
}

/// Marco BGRX sintético (mismo orden de bytes que un DIB de GDI).
fn synthetic_bgra(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let b = ((x * 7 + y * 3 + seed * 41) % 251) as u8;
            let g = ((x * 3 + y * 11 + seed * 17) % 241) as u8;
            let r = ((x * 13 + y * 5 + seed * 29) % 239) as u8;
            pixels.extend_from_slice(&[b, g, r, 255]);
        }
    }
    pixels
}

/// Fases puras del overlay de región sobre un DIB sintético 1080p y 4K.
///
/// Mide el oscurecido in place y el recorte BGRX→RGBA (completo y de una
/// región 1920x1080), que son el trabajo por píxel real de la captura de
/// región (PERF-INV #4). No se abre el overlay ni se captura el escritorio:
/// eso exige interacción del usuario. Los bytes del pipeline (2 DIBs,
/// PaintBuffer) son teóricos. La sonda GDI aislada mide el proceso sin DWM.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn overlay_pixels_1080p_4k() {
    for (label, width, height) in [("1080p", WIDTH, HEIGHT), ("4K", 3840, 2160)] {
        let mut frame = synthetic_bgra(width, height, 3);
        let frame_bytes = frame.len() as u64;
        let started = Instant::now();
        darken_pixels(&mut frame);
        report_ms_bytes(
            &format!("overlay/dim {label} BGRX in place"),
            started.elapsed(),
            frame_bytes,
        );

        let full = RectI::new(0, 0, width as i32, height as i32);
        let started = Instant::now();
        let rgba = crop_bgra_to_rgba(&frame, width, height, full).expect("recorte completo");
        report_ms_bytes(
            &format!("overlay/crop {label} completo -> RGBA"),
            started.elapsed(),
            rgba.len() as u64,
        );

        let region_w = 1920.min(width as i32);
        let region_h = 1080.min(height as i32);
        let left = 97.min(width as i32 - region_w);
        let top = 53.min(height as i32 - region_h);
        let region = RectI::new(left, top, left + region_w, top + region_h);
        let started = Instant::now();
        let cropped = crop_bgra_to_rgba(&frame, width, height, region).expect("recorte de región");
        report_ms_bytes(
            &format!("overlay/crop {label} región 1920x1080 -> RGBA"),
            started.elapsed(),
            cropped.len() as u64,
        );

        println!(
            "[perf_bench] overlay/{label} buffers teóricos: original {} B + atenuado {} B + PaintBuffer hasta {} B; recorte {} B (DWM excluido)",
            frame_bytes,
            frame_bytes,
            frame_bytes,
            cropped.len() as u64
        );
    }
}

/// `DwmFlush` sola, sin ventanas propias que ocultar.
///
/// Ocultar N ventanas no es alcanzable desde este arnés: hace falta un
/// `WindowHandle` vivo de Rune por ventana. Esta pasada mide el coste mínimo
/// del compositor (el que PERF-INV #3 marca como no medido) para tener una
/// referencia de la espera cuando no hay nada pendiente.
#[cfg(windows)]
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn compositor_flush() {
    const PASSES: u32 = 10;
    let started = Instant::now();
    for _ in 0..PASSES {
        crate::platform::sync_compositor().expect("DwmFlush");
    }
    let elapsed = started.elapsed();
    let ms = elapsed.as_secs_f64() * 1000.0;
    println!(
        "[perf_bench] compositor/DwmFlush x{PASSES} sin ventanas ocultas: {ms:.1} ms total, {:.3} ms/pasada",
        ms / f64::from(PASSES)
    );
}

/// Importación de un PNG 4K al historial.
///
/// `History::import_png` verifica el contenedor y los CRC, además
/// de copiarlo, hacer fsync y reescribir el índice (PERF-A2 A2-17/A2-18). Se
/// usa un historial y un PNG sintéticos bajo un directorio temporal.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn history_import_4k() {
    let dir = TempDir::new("history-import");
    let root = dir.join("history");
    let source = dir.join("origen-4k.png");
    let image = synthetic_rgba(3840, 2160, 5);
    let png = encode_png(image.as_raw(), 3840, 2160);
    fs::write(&source, &png).expect("escribir PNG 4K de origen");

    let mut history = History::open(&root).expect("abrir historial temporal");
    let started = Instant::now();
    history.import_png(&source).expect("importar PNG 4K");
    report_ms_bytes(
        "history/import 4K (validación CRC + copia + fsync + índice)",
        started.elapsed(),
        png.len() as u64,
    );
}

/// Guardado de un lote de ocho PNG 1080p con la ruta real `save_many`:
/// copia sin sobrescribir, `flush` y `sync_all` por archivo. Los PNG de
/// origen se preparan fuera del cronómetro y cada pasada usa un directorio
/// de destino nuevo.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn save_batch_8x1080p() {
    let dir = TempDir::new("save-batch");
    let mut paths = Vec::with_capacity(8);
    let mut total_bytes = 0u64;
    for index in 0..8u32 {
        let image = synthetic_rgba(WIDTH, HEIGHT, 200 + index);
        let bytes = encode_png(image.as_raw(), WIDTH, HEIGHT);
        total_bytes += bytes.len() as u64;
        let path = dir.join(&format!("captura-{index}.png"));
        fs::write(&path, &bytes).expect("escribir PNG de origen");
        paths.push(path);
    }
    let destination = dir.join("destino");
    fs::create_dir_all(&destination).expect("crear destino");
    let started = Instant::now();
    let saved = save_many(&paths, &destination).expect("guardar los ocho PNG");
    let elapsed = started.elapsed();
    assert_eq!(saved.len(), paths.len());
    report_ms_bytes(
        "save/batch 8x1080p (copia + flush + fsync)",
        elapsed,
        total_bytes,
    );
}

/// Vista, búsqueda y restauración con el servicio real del worker de
/// historial sobre 50 entradas 1080p. La vista previa inicial pobla la caché
/// del escaneo; las tres operaciones cronometradas se ejecutan después con
/// la caché caliente, como en la UI tras importar. Restaurar lee y verifica
/// los PNG de las ocho entradas más recientes.
#[test]
#[ignore = "benchmark de rendimiento; ejecutar con --ignored --nocapture"]
fn history_service_50x1080p() {
    const ENTRIES: usize = 50;
    let dir = TempDir::new("history-service");
    let root = dir.join("history");
    let source = dir.join("origen.png");
    let image = synthetic_rgba(WIDTH, HEIGHT, 99);
    let png = encode_png(image.as_raw(), WIDTH, HEIGHT);
    fs::write(&source, &png).expect("escribir fuente");

    let mut service = HistoryService::open(&root).expect("abrir servicio de historial");
    for _ in 0..ENTRIES {
        service.import_png(&source).expect("importar al historial");
    }
    // Pobla la caché de escaneo; no se cronometra.
    let warm = service.view().expect("vista inicial");
    assert_eq!(warm.items.len(), ENTRIES);
    let ids: Vec<u64> = warm.items.iter().take(8).map(|item| item.id()).collect();

    let started = Instant::now();
    let view = service.view().expect("vista en caliente");
    report_ms(
        &format!("history/service view warm ({ENTRIES} entradas 1920x1080)"),
        started.elapsed(),
    );
    assert_eq!(view.items.len(), ENTRIES);

    let started = Instant::now();
    let found = service
        .search("origen", &HistoryFilter::default().with_min_width(1920))
        .expect("buscar en el historial");
    report_ms(
        &format!("history/service search warm ({ENTRIES} entradas, consulta origen + filtro 1920)"),
        started.elapsed(),
    );
    assert_eq!(found.len(), ENTRIES);

    let started = Instant::now();
    let restored = service
        .restore_bytes(&ids)
        .expect("restaurar ocho capturas");
    let elapsed = started.elapsed();
    let bytes: u64 = restored
        .iter()
        .map(|capture| capture.bytes.len() as u64)
        .sum();
    assert_eq!(restored.len(), 8);
    report_ms_bytes(
        "history/service restore 8x1080p (lectura + verificación CRC)",
        elapsed,
        bytes,
    );
}

#[cfg(windows)]
#[test]
#[ignore = "sonda aislada: CAPTURADOR_PNG_PROBE=borrowed|owned"]
fn long_capture_png_peak() {
    let (w, h) = (3840, 8640);
    let pixels = synthetic_rgba(w, h, 5).into_raw();
    let mode = std::env::var("CAPTURADOR_PNG_PROBE").unwrap_or_else(|_| "owned".into());
    let started = Instant::now();
    match mode.as_str() {
        "owned" => crate::platform::capture::encode_pixels(std::io::sink(), pixels.into(), w, h),
        "borrowed" => crate::platform::capture::encode_capture_png(std::io::sink(), &pixels, w, h),
        _ => panic!("CAPTURADOR_PNG_PROBE=borrowed|owned"),
    }
    .unwrap();
    let elapsed = started.elapsed();
    println!("[png-probe] {mode} {elapsed:?} peak={}", peak_working_set());
}

#[cfg(windows)]
pub(crate) fn peak_working_set() -> u64 {
    let peak = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Command",
            &format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id()),
        ])
        .output()
        .unwrap();
    assert!(peak.status.success());
    String::from_utf8(peak.stdout)
        .unwrap()
        .trim()
        .parse::<u64>()
        .unwrap()
}

/// Generar el PNG en el padre evita cargar el pico de preparación a cada
/// consumidor. Un proceso nuevo por caso: PeakWorkingSet64 nunca se reinicia.
#[cfg(windows)]
#[test]
#[ignore = "sonda aislada de memoria de consumidores de imágenes 4K"]
fn image_consumers_peak_4k() {
    const CASE: &str = "CAPTURADOR_PERF_IMAGE_CASE";
    if let Ok(case) = std::env::var(CASE) {
        let paths: Vec<_> = (0..5)
            .map(|id| PathBuf::from(format!("frame-{id}.png")))
            .collect();
        let before = peak_working_set();
        match case.as_str() {
            "pin" => {
                let cache = PreviewCache::shared(MAX_DECODED_PREVIEWS);
                let pin = PinContent::from_png(&paths[0], &cache).unwrap();
                assert_eq!(pin.original_size(), (3840, 2160));
                std::hint::black_box(pin.image().unwrap());
            }
            "thumbs" => {
                let mut thumbs = crate::panel_thumbs::Thumbs::new();
                thumbs.sync(
                    paths
                        .into_iter()
                        .enumerate()
                        .map(|(i, p)| (i as u64 + 1, p)),
                    2.0,
                );
                for id in 1..=5 {
                    thumbs.get(id).unwrap().wait().unwrap();
                }
                println!("[memory] thumbs decoded={}", thumbs.bytes());
            }
            "combine" => {
                let combined = combine_from_paths(
                    &paths[..4],
                    CombineLayout::Grid { columns: 2 },
                    &MemoryLimits::default(),
                )
                .unwrap();
                assert_eq!(combined.dimensions(), (7680, 4320));
                crate::platform::capture::encode_pixels(
                    std::io::sink(),
                    combined.into_raw().into(),
                    7680,
                    4320,
                )
                .unwrap();
            }
            _ => panic!("caso de memoria desconocido"),
        }
        println!(
            "[memory] {case} before={before} peak={}",
            peak_working_set()
        );
        return;
    }
    let dir = TempDir::new("memory");
    let image = synthetic_rgba(3840, 2160, 7);
    let png = encode_png(image.as_raw(), 3840, 2160);
    for id in 0..5 {
        fs::write(dir.join(&format!("frame-{id}.png")), &png).unwrap();
    }
    for case in ["pin", "thumbs", "combine"] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "perf_bench::image_consumers_peak_4k",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CASE, case)
            .current_dir(&dir.path)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("peak="),
            "{stdout} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        print!("{stdout}");
    }
}
