//! Servicios de shell del sistema en Linux.
//!
//! Abrir archivos usa `xdg-open`; mostrar una captura en su carpeta pide a
//! `org.freedesktop.FileManager1` que la seleccione, con `xdg-open` en la
//! carpeta padre como respaldo. Los ajustes de teclado no tienen una página
//! única y devuelven un error explícito en vez de abrir otra cosa.
//!
//! Este módulo solo se compila en Linux (y sus tests solo corren allí).

use std::{
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};

const FILE_MANAGER_SERVICE: &str = "org.freedesktop.FileManager1";
const FILE_MANAGER_PATH: &str = "/org/freedesktop/FileManager1";
const FILE_MANAGER_INTERFACE: &str = "org.freedesktop.FileManager1";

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

/// Muestra `path` seleccionado en el gestor de archivos del escritorio.
///
/// Pide `ShowItems` a `org.freedesktop.FileManager1`. Si el escritorio no
/// ofrece ese servicio, abre la carpeta padre con `xdg-open` para no dejar la
/// acción sin respuesta.
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    let uri = file_uri(path)?;
    let selected = async_io::block_on(futures_lite::future::or(show_items(&uri), async {
        async_io::Timer::after(Duration::from_secs(2)).await;
        Err("tiempo de espera agotado".to_string())
    }));
    match selected {
        Ok(()) => Ok(()),
        Err(detail) => {
            eprintln!(
                "capturador: mostrar en carpeta sin FileManager1 ({detail}); se abre la carpeta padre"
            );
            let parent = path
                .parent()
                .ok_or_else(|| format!("La ruta no tiene carpeta padre: {detail}"))?;
            launch("xdg-open", parent)
        }
    }
}

async fn show_items(uri: &str) -> Result<(), String> {
    let connection = zbus::Connection::session()
        .await
        .map_err(|error| format!("sin bus de sesión: {error}"))?;
    let proxy = zbus::Proxy::new(
        &connection,
        FILE_MANAGER_SERVICE,
        FILE_MANAGER_PATH,
        FILE_MANAGER_INTERFACE,
    )
    .await
    .map_err(|error| error.to_string())?;
    let uris = vec![uri];
    let response: zbus::Result<()> = proxy.call("ShowItems", &(uris, "")).await;
    response.map_err(|error| error.to_string())
}

/// URI `file://` de una ruta absoluta, con los bytes no reservados escapados.
fn file_uri(path: &Path) -> Result<String, String> {
    if !path.is_absolute() {
        return Err("La ruta no es absoluta".to_string());
    }
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                uri.push(char::from(*byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    Ok(uri)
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
    fn file_uris_escape_spaces_and_non_ascii_bytes() {
        assert_eq!(
            file_uri(Path::new("/home/ana/una foto.png")).unwrap(),
            "file:///home/ana/una%20foto.png"
        );
        assert_eq!(
            file_uri(Path::new("/tmp/café.png")).unwrap(),
            "file:///tmp/caf%C3%A9.png"
        );
        assert!(file_uri(Path::new("relativa.png")).is_err());
    }

    #[test]
    fn keyboard_settings_are_honestly_unsupported() {
        let error = open_keyboard_settings_without_window().unwrap_err();
        assert!(error.contains("Linux"), "{error}");
    }
}
