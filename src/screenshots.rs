//! Fixtures used only by headless screenshot scenes (`CAPTURADOR_SHOT=...`).
//!
//! They generate synthetic, recognizable images in the system temporary
//! directory so the real renderer can show populated windows. Nothing here is
//! part of normal app startup and nothing touches user files or settings.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "capturas sintéticas de demo y pruebas; el binario usa un subconjunto"
    )
)]
use crate::batch::Capture;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A deterministic, recognizable RGBA image: a light checkerboard with a
/// colored header band and a large index digit made of blocks.
pub fn sample_rgba(width: u32, height: u32, index: u32) -> Vec<u8> {
    let mut pixels = vec![0_u8; (width as usize) * (height as usize) * 4];
    let accents = [
        (59_u8, 130_u8, 246_u8),
        (16_u8, 185_u8, 129_u8),
        (245_u8, 158_u8, 11_u8),
        (239_u8, 68_u8, 68_u8),
        (139_u8, 92_u8, 246_u8),
    ];
    let accent = accents[(index as usize) % accents.len()];
    let header = (height / 6).max(12);
    for y in 0..height {
        for x in 0..width {
            let cell = ((x / 32) + (y / 32)) % 2 == 0;
            let base = if cell { 236_u8 } else { 220_u8 };
            let (r, g, b) = if y < header {
                accent
            } else {
                (base, base, base)
            };
            let offset = ((y as usize) * (width as usize) + x as usize) * 4;
            pixels[offset] = r;
            pixels[offset + 1] = g;
            pixels[offset + 2] = b;
            pixels[offset + 3] = 255;
        }
    }
    // Big block digit (0..=9) in the middle: enough to tell screenshots apart.
    let scale = (width.min(height) / 18).max(2);
    let digit = index % 10;
    let patterns: [[u8; 15]; 10] = [
        [1, 1, 1, 1, 0, 1, 1, 0, 1, 1, 0, 1, 1, 1, 1],
        [0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0],
        [1, 1, 1, 0, 0, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1],
        [1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1],
        [1, 0, 1, 1, 0, 1, 1, 1, 1, 0, 0, 1, 0, 0, 1],
        [1, 1, 1, 1, 0, 0, 1, 1, 1, 0, 0, 1, 1, 1, 1],
        [1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 1, 1, 1, 1],
        [1, 1, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1],
        [1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1],
        [1, 1, 1, 1, 0, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1],
    ];
    let pattern = &patterns[digit as usize];
    let origin_x = width.saturating_sub(5 * scale) / 2;
    let origin_y = header + (height - header).saturating_sub(3 * scale) / 2;
    for row in 0..3_u32 {
        for col in 0..5_u32 {
            if pattern[(row * 5 + col) as usize] == 0 {
                continue;
            }
            for dy in 0..scale {
                for dx in 0..scale {
                    let x = origin_x + col * scale + dx;
                    let y = origin_y + row * scale + dy;
                    if x >= width || y >= height {
                        continue;
                    }
                    let offset = ((y as usize) * (width as usize) + x as usize) * 4;
                    pixels[offset] = 24;
                    pixels[offset + 1] = 28;
                    pixels[offset + 2] = 38;
                    pixels[offset + 3] = 255;
                }
            }
        }
    }
    pixels
}

/// Próximo id de captura sintética: único en todo el proceso para que dos
/// llamadas de la misma prueba no colisionen.
fn next_capture_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Directorio único de esta llamada bajo `%TEMP%\opencode`.
///
/// Es el equivalente de prueba del almacén del lote: nunca resuelve el
/// almacén del perfil (`%LOCALAPPDATA%\Capturador`) ni escribe en él.
fn fresh_capture_directory() -> Result<PathBuf, String> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir()
        .join("opencode")
        .join("capturador-screenshots");
    std::fs::create_dir_all(&root)
        .map_err(|error| format!("No se pudo crear {}: {error}", root.display()))?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let directory = root.join(format!("{nanos}-{}-{serial}", std::process::id()));
    std::fs::create_dir(&directory)
        .map_err(|error| format!("No se pudo crear {}: {error}", directory.display()))?;
    Ok(directory)
}

/// Escribe la captura `index` en `directory` y la describe como [`Capture`].
fn record_sample(directory: &Path, index: u32) -> Result<Capture, String> {
    let path = sample_png(directory, index)?;
    Ok(Capture {
        id: next_capture_id(),
        created: SystemTime::now(),
        dimensions: (640, 400),
        path,
    })
}

/// Records a synthetic capture in a fresh temporary directory under `%TEMP%`.
///
/// It never touches the Capturador profile store (`%LOCALAPPDATA%\Capturador`)
/// nor the user's clipboard. (`%TEMP%` itself may live under `%LOCALAPPDATA%`;
/// the assertion is about the app's own profile, not the whole directory.)
pub fn sample_capture(index: u32) -> Result<Capture, String> {
    let directory = fresh_capture_directory()?;
    record_sample(&directory, index)
}

/// Records `count` distinguishable synthetic captures in one temporary
/// directory under `%TEMP%`, so each has its own PNG path and thumbnail.
///
/// Fails loudly (with the underlying error) if the fixtures cannot be
/// written: a silent empty batch would make the tests that use it pass
/// without testing anything.
pub fn sample_batch(count: u32) -> Vec<Capture> {
    try_sample_batch(count).unwrap_or_else(|error| {
        panic!("No se pudo preparar el lote sintético de capturas: {error}")
    })
}

fn try_sample_batch(count: u32) -> Result<Vec<Capture>, String> {
    let directory = fresh_capture_directory()?;
    (1..=count)
        .map(|index| record_sample(&directory, index))
        .collect()
}

/// Writes a synthetic PNG under `directory` and returns its path.
pub fn sample_png(directory: &Path, index: u32) -> Result<PathBuf, String> {
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let path = directory.join(format!("muestra-{index}.png"));
    // Las tres primeras miniaturas ilustran las escenas del README y de la web.
    // Los lotes de prueba más largos conservan los patrones numerados.
    let illustration: Option<&[u8]> = match index {
        1 => Some(include_bytes!("assets/demo/sunset.png")),
        2 => Some(include_bytes!("assets/demo/sail.png")),
        3 => Some(include_bytes!("assets/demo/moon.png")),
        _ => None,
    };
    if let Some(png) = illustration {
        std::fs::write(&path, png).map_err(|error| error.to_string())?;
        return Ok(path);
    }
    let image = image::RgbaImage::from_raw(640, 400, sample_rgba(640, 400, index))
        .ok_or_else(|| "búfer RGBA inválido".to_string())?;
    image.save(&path).map_err(|error| error.to_string())?;
    Ok(path)
}

/// Absolute temporary directory dedicated to screenshot fixtures.
pub fn fixture_directory() -> PathBuf {
    std::env::temp_dir().join("capturador-capturas")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_captures_live_in_temp_and_never_in_the_user_profile() {
        let captures = sample_batch(2);
        assert_eq!(captures.len(), 2, "el lote sintético debe estar completo");
        let temp = std::env::temp_dir();
        let profile_store =
            std::env::var_os("LOCALAPPDATA").map(|root| PathBuf::from(root).join("Capturador"));
        for capture in &captures {
            assert!(
                capture.path.starts_with(&temp),
                "la captura no está bajo %TEMP%: {}",
                capture.path.display()
            );
            if let Some(store) = &profile_store {
                assert!(
                    !capture.path.starts_with(store),
                    "la captura tocó el perfil real: {}",
                    capture.path.display()
                );
            }
            assert!(
                capture.path.is_file(),
                "falta el PNG {}",
                capture.path.display()
            );
        }
        assert_ne!(captures[0].path, captures[1].path);
        assert_ne!(captures[0].id, captures[1].id);
    }

    #[test]
    fn sample_capture_propagates_a_complete_capture() {
        let capture = sample_capture(0).expect("captura sintética");
        assert_eq!(capture.dimensions, (640, 400));
        assert!(capture.path.starts_with(std::env::temp_dir()));
        assert!(capture.path.is_file());
    }
}
