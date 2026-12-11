//! Servicios de shell del sistema en Linux.
//!
//! Abrir archivos usa `xdg-open`; los ajustes de teclado no tienen una página
//! única y devuelven un error explícito en vez de abrir otra cosa.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

use std::{
    path::Path,
    process::{Command, Stdio},
};

/// No hay una página única de ajustes de teclado en Linux.
///
/// Cada escritorio la esconde en su propio panel; se devuelve un error
/// explícito en vez de abrir otra cosa.
pub fn open_keyboard_settings_without_window() -> Result<(), String> {
    Err("Los ajustes de teclado no tienen una página única en Linux".to_string())
}

/// Abre `path` con la aplicación predeterminada mediante `xdg-open`.
///
/// Solo se comprueba que el lanzador arranca: xdg-open puede seguir vivo
/// mientras el visor está abierto, así que se recoge en un hilo para no
/// bloquear la UI ni dejar un proceso zombi. Un fallo del visor ya no es
/// síncrono y no se puede devolver.
pub fn open_in_default_app(path: &Path) -> Result<(), String> {
    launch("xdg-open", path)
}

/// Lanza `program path` y recoge el hijo en segundo plano.
fn launch(program: &str, path: &Path) -> Result<(), String> {
    let mut child = Command::new(program)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| launch_error(program, &error))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Mensaje de usuario para un fallo de lanzamiento.
fn launch_error(program: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        format!("No se encontró {program}: instala xdg-utils.")
    } else {
        format!("No se pudo ejecutar {program}: {error}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_launcher_is_reported_with_its_name() {
        let error = launch("capturador-no-existe", Path::new("/")).unwrap_err();
        assert!(error.contains("capturador-no-existe"), "{error}");
    }

    #[test]
    fn keyboard_settings_are_honestly_unsupported() {
        let error = open_keyboard_settings_without_window().unwrap_err();
        assert!(error.contains("Linux"), "{error}");
    }
}
