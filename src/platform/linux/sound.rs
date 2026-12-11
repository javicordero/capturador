//! Sonido del sistema en Linux.
//!
//! Se escribe el WAV por la entrada estándar del primer reproductor disponible
//! (`paplay`, `pw-play` o `aplay -q`), en un hilo corto y sin esperar a que
//! suene. Si no hay ninguno (o todos fallan) queda en silencio: el sonido solo
//! confirma una captura ya completada y nunca cambia su resultado.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

use std::{
    io::Write,
    process::{Command, Stdio},
};

/// Reproductor de WAV por subproceso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Player {
    /// PulseAudio.
    Paplay,
    /// PipeWire.
    PwPlay,
    /// ALSA.
    Aplay,
}

impl Player {
    /// Orden de preferencia: el primero que exista gana.
    const ALL: [Self; 3] = [Self::Paplay, Self::PwPlay, Self::Aplay];

    fn program(self) -> &'static str {
        match self {
            Self::Paplay => "paplay",
            Self::PwPlay => "pw-play",
            Self::Aplay => "aplay",
        }
    }

    /// `-` significa leer el WAV de la entrada estándar; aplay además calla
    /// sus estadísticas con `-q`.
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Aplay => &["-q", "-"],
            _ => &["-"],
        }
    }
}

/// Primer reproductor disponible según una tabla inyectada (para pruebas).
fn choose_player(available: [bool; 3]) -> Option<Player> {
    Player::ALL
        .into_iter()
        .zip(available)
        .find_map(|(player, available)| available.then_some(player))
}

/// Escribe `wav` al reproductor y espera a que termine.
///
/// Devuelve si el reproductor existió y terminó con éxito; un fallo (sin
/// servidor de audio, WAV corrupto) permite probar el siguiente.
fn play(player: Player, wav: &[u8]) -> bool {
    let mut command = Command::new(player.program());
    command
        .args(player.args())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        // stdin se cierra al salir del bloque: el reproductor sabe que el WAV
        // terminó.
        let _ = stdin.write_all(wav);
    }
    child.wait().map(|status| status.success()).unwrap_or(false)
}

/// Reproduce `wav` sin bloquear: el hilo corto prueba los reproductores en
/// orden y se queda con el primero que funcione.
pub fn play_sound(wav: &'static [u8]) {
    // Quedarse sin sonido (o sin hilo) nunca puede romper una captura.
    let _ = std::thread::Builder::new()
        .name("capturador-sound".into())
        .spawn(move || {
            for player in Player::ALL {
                if play(player, wav) {
                    return;
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_are_tried_in_preference_order() {
        assert_eq!(choose_player([true, true, true]), Some(Player::Paplay));
        assert_eq!(choose_player([false, true, true]), Some(Player::PwPlay));
        assert_eq!(choose_player([false, false, true]), Some(Player::Aplay));
        assert_eq!(choose_player([false, true, false]), Some(Player::PwPlay));
        assert_eq!(choose_player([false, false, false]), None);
    }

    #[test]
    fn aplay_reads_stdin_quietly() {
        assert_eq!(Player::Aplay.args(), &["-q", "-"]);
        assert_eq!(Player::Paplay.args(), &["-"]);
        assert_eq!(Player::PwPlay.args(), &["-"]);
    }

    #[test]
    fn a_missing_player_is_not_an_error() {
        // Sin reproductor instalado solo queda silencio, nunca pánico.
        assert!(!play(Player::Paplay, &[]));
    }
}
