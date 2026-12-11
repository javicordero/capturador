//! Sonido breve de obturador al completarse una captura con éxito.
//!
//! Es un detalle de confirmación, no un canal de estado: la captura ya se
//! completó cuando suena, y un fallo al reproducirlo jamás la afecta.
//!
//! # Cuándo
//!
//! Solo desde la rama `Ok(Some(item))` del worker de `start_capture` en
//! `ui.rs`, y solo si `Preferences::capture_sound` está activo. Cancelar
//! (`Ok(None)`), fallar (`Err`) o recuperar un pánico no pasan por la costura
//! `request_capture_sound`, así que no suenan.
//!
//! # Cómo
//!
//! - El WAV (PCM 16 bits, mono, 44,1 kHz, ~30 ms) se sintetiza una vez y vive en
//!   un `OnceLock` todo el proceso: `PlaySoundW` con `SND_MEMORY | SND_ASYNC`
//!   sigue leyendo esa memoria después de volver.
//! - `PlaySoundW` no bloquea (`SND_ASYNC`), pero además se invoca desde un
//!   hilo corto propio: el despacho de la captura y la UI nunca tocan Win32.
//! - Sin dependencias nuevas ni assets: no hay archivo de sonido que empaquetar
//!   ni que buscar en disco, y el timbre se ajusta en el código.
//! - `SND_NODEFAULT`: sin WAV no suena el `ding` del sistema.
//!
//! # Ráfagas y sesión
//!
//! La compuerta [`Gate`] exige [`DEBOUNCE`] (400 ms) entre reproducciones.
//! Dos capturas en menos de 400 ms producen un solo sonido: evita solaparlos
//! (`PlaySound` corta el anterior al empezar otro) y el efecto repetitivo al
//! capturar en ráfaga o en sesión. Un ajuste apagado no consume el debounce:
//! al volver a encenderlo, la siguiente captura suena.

use std::{
    cell::RefCell,
    sync::OnceLock,
    time::{Duration, Instant},
};

/// Separación mínima entre dos reproducciones del obturador.
pub const DEBOUNCE: Duration = Duration::from_millis(400);
/// Frecuencia del WAV sintetizado.
pub const SAMPLE_RATE: u32 = 44_100;
/// Duración del WAV sintetizado, en milisegundos (un clic corto con caída).
pub const WAV_DURATION_MS: u32 = 30;

/// Compuerta de reproducción con debounce, inyectable en las pruebas.
#[derive(Debug)]
pub struct Gate {
    window: Duration,
    last: Option<Instant>,
}

impl Gate {
    /// Compuerta que deja pasar como mucho una reproducción cada `window`.
    pub fn new(window: Duration) -> Self {
        Self { window, last: None }
    }

    /// Pide una reproducción: si `enabled` y ya pasó el debounce, llama a
    /// `play` una vez y devuelve `true`. Apagado no toca el debounce.
    pub fn request(&mut self, enabled: bool, now: Instant, play: &mut dyn FnMut()) -> bool {
        if !enabled {
            return false;
        }
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < self.window)
        {
            return false;
        }
        self.last = Some(now);
        play();
        true
    }
}

thread_local! {
    /// Compuerta del hilo de UI: las capturas terminan en `handle.update`, que
    /// corre ahí, igual que las acciones del aviso. Por hilo, las pruebas
    /// paralelas no comparten el debounce.
    static GATE: RefCell<Gate> = RefCell::new(Gate::new(DEBOUNCE));
}

/// Costura inyectable del sonido: respeta el ajuste y el debounce, y solo
/// llama a `play` cuando toca. Devuelve si reprodujo.
pub fn request_capture(enabled: bool, play: &mut dyn FnMut()) -> bool {
    GATE.with_borrow_mut(|gate| gate.request(enabled, Instant::now(), play))
}

/// Reproduce el obturador sin bloquear. El WAV se sintetiza la primera vez y
/// queda estático; el hilo solo hace la llamada Win32 y muere.
#[cfg(windows)]
pub fn play_capture() {
    let wav = capture_wav();
    // Quedarse sin sonido (o sin hilo) nunca puede romper una captura.
    let _ = std::thread::Builder::new()
        .name("capturador-sound".into())
        .spawn(move || {
            // SAFETY: `wav` es PCM válido y vive en un `OnceLock` estático todo
            // el proceso, como exige SND_MEMORY con SND_ASYNC; con SND_MEMORY,
            // `hmod` debe ser NULL.
            unsafe {
                windows_sys::Win32::Media::Audio::PlaySoundW(
                    wav.as_ptr().cast(),
                    std::ptr::null_mut(),
                    windows_sys::Win32::Media::Audio::SND_MEMORY
                        | windows_sys::Win32::Media::Audio::SND_ASYNC
                        | windows_sys::Win32::Media::Audio::SND_NODEFAULT,
                );
            }
        });
}

/// WAV del obturador, sintetizado una sola vez para todo el proceso.
fn capture_wav() -> &'static [u8] {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    WAV.get_or_init(|| wav_bytes(&shutter_samples()))
}

/// Muestras del obturador: dos transitorios de ruido (el clic y el rebote del
/// espejo) sobre un cuerpo grave, con caída exponencial y normalizado a media
/// escala para que sea discreto.
fn shutter_samples() -> Vec<i16> {
    let count = (SAMPLE_RATE as u64 * WAV_DURATION_MS as u64 / 1_000) as usize;
    let mut noise = 0x1234_5678u32;
    let mut raw = Vec::with_capacity(count);
    let mut peak = 0.0f32;
    for index in 0..count {
        let t = index as f32 / SAMPLE_RATE as f32;
        // xorshift32 determinista: el mismo WAV en cada ejecución.
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        let white = (noise as f32 / u32::MAX as f32) * 2.0 - 1.0;
        let click = transient(t, 0.0, 0.006) + 0.55 * transient(t, 0.009, 0.0035);
        let body = (std::f32::consts::TAU * 165.0 * t).sin() * transient(t, 0.0, 0.012) * 0.30;
        let sample = white * click * 0.65 + body;
        peak = peak.max(sample.abs());
        raw.push(sample);
    }
    let gain = if peak > 0.0 { 0.5 / peak } else { 0.0 };
    raw.into_iter()
        .map(|sample| {
            (sample * gain * i16::MAX as f32).clamp(i16::MIN as f32, i16::MAX as f32) as i16
        })
        .collect()
}

/// Envolvente de un transitorio: ataque lineal de 1 ms y caída exponencial
/// `tau`, apagada antes de `start`.
fn transient(t: f32, start: f32, tau: f32) -> f32 {
    if t < start {
        return 0.0;
    }
    let elapsed = t - start;
    (elapsed / 0.001).min(1.0) * (-elapsed / tau).exp()
}

/// Envuelve PCM 16 bits mono en un WAV canónico de 44 bytes de cabecera.
fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // bytes/s
    wav.extend_from_slice(&2u16.to_le_bytes()); // alineación de bloque
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits por muestra
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u16_at(wav: &[u8], at: usize) -> u16 {
        u16::from_le_bytes(wav[at..at + 2].try_into().unwrap())
    }

    fn u32_at(wav: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(wav[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn the_shutter_wav_is_a_short_mono_pcm_clip() {
        let wav = wav_bytes(&shutter_samples());
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u32_at(&wav, 16), 16, "cabecera fmt estándar");
        assert_eq!(u16_at(&wav, 20), 1, "PCM");
        assert_eq!(u16_at(&wav, 22), 1, "mono");
        assert_eq!(u32_at(&wav, 24), SAMPLE_RATE);
        assert_eq!(u32_at(&wav, 28), SAMPLE_RATE * 2, "bytes por segundo");
        assert_eq!(u16_at(&wav, 32), 2, "alineación de bloque");
        assert_eq!(u16_at(&wav, 34), 16, "16 bits por muestra");
        assert_eq!(&wav[36..40], b"data");
        let data = u32_at(&wav, 40) as usize;
        assert_eq!(data, wav.len() - 44, "el tamaño de data cuadra");
        let duration_ms = data as u32 * 1_000 / (SAMPLE_RATE * 2);
        assert_eq!(duration_ms, WAV_DURATION_MS);
        assert!((20..=35).contains(&duration_ms), "{duration_ms} ms");
    }

    #[test]
    fn the_shutter_is_audible_but_discreet_and_fades_out() {
        let samples = shutter_samples();
        let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak > 3_000, "no puede ser silencio: {peak}");
        assert!(peak <= i16::MAX as u16 / 2 + 1, "demasiado fuerte: {peak}");
        let tail = &samples[samples.len() - 64..];
        let tail_peak = tail.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(
            tail_peak < peak / 4,
            "sin caída: cola {tail_peak}, pico {peak}"
        );
    }

    #[test]
    fn the_wav_is_synthesized_once_for_the_whole_process() {
        let first = capture_wav();
        let second = capture_wav();
        assert_eq!(first.as_ptr(), second.as_ptr(), "un solo WAV por proceso");
        assert!(!first.is_empty());
    }

    #[test]
    fn an_enabled_request_plays_exactly_once() {
        let mut plays = 0;
        let mut gate = Gate::new(DEBOUNCE);
        assert!(gate.request(true, Instant::now(), &mut || plays += 1));
        assert_eq!(plays, 1);
    }

    #[test]
    fn a_disabled_request_stays_silent() {
        let mut plays = 0;
        let mut gate = Gate::new(DEBOUNCE);
        assert!(!gate.request(false, Instant::now(), &mut || plays += 1));
        assert_eq!(plays, 0);
    }

    #[test]
    fn two_captures_within_the_debounce_play_once() {
        let now = Instant::now();
        let mut plays = 0;
        let mut gate = Gate::new(DEBOUNCE);
        assert!(gate.request(true, now, &mut || plays += 1));
        assert!(
            !gate.request(true, now + DEBOUNCE - Duration::from_millis(1), &mut || {
                plays += 1
            }),
            "la ráfaga no solapa el sonido"
        );
        assert_eq!(plays, 1);
        assert!(gate.request(true, now + DEBOUNCE, &mut || plays += 1));
        assert_eq!(plays, 2, "pasado el debounce vuelve a sonar");
    }

    #[test]
    fn a_disabled_capture_does_not_consume_the_debounce() {
        let now = Instant::now();
        let mut plays = 0;
        let mut gate = Gate::new(DEBOUNCE);
        assert!(!gate.request(false, now, &mut || plays += 1));
        assert!(
            gate.request(true, now, &mut || plays += 1),
            "el ajuste apagado no bloquea el siguiente"
        );
        assert_eq!(plays, 1);
    }
}
