//! Sonido del sistema en Linux.
//!
//! Stub honesto de L1; L3 elige paplay, pw-play o aplay y escribe el WAV por
//! stdin en un hilo corto. El sonido solo confirma una captura ya completada y
//! nunca cambia su resultado.
//!
//! Pendiente de compilar en un Linux real.

/// No reproduce nada todavía: silencio, no un éxito fingido de audio.
pub fn play_sound(_wav: &'static [u8]) {}
