//! El worker pide la imagen al portal de la sesión, sin bloquear la UI.
use std::{
    collections::HashMap, ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf, time::Duration,
};

use futures_lite::{StreamExt, future};
use image::{DynamicImage, ImageDecoder, codecs::png::PngDecoder};
use zbus::{
    Connection, Proxy,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

use super::{CaptureMode, Region};
use crate::platform::capture::check_snapshot_size;

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const ROOT: &str = "/org/freedesktop/portal/desktop";
const SCREENSHOT: &str = "org.freedesktop.portal.Screenshot";
type Results = HashMap<String, OwnedValue>;

pub fn capture(mode: CaptureMode) -> Result<Option<Region>, String> {
    let interactive = match mode {
        // El portal no permite elegir una salida por su identificador.
        CaptureMode::Region | CaptureMode::Monitor | CaptureMode::Primary => true,
        CaptureMode::Desktop => false,
        CaptureMode::Window => return Err("La captura directa de ventana no está disponible en Wayland. Usa Región para abrir el selector del escritorio.".into()),
        CaptureMode::Scroll => return super::live_capture(),
    };
    let path = future::block_on(future::or(screenshot(interactive), async {
        async_io::Timer::after(Duration::from_secs(180)).await;
        Err("El portal no respondió en tres minutos.".into())
    }))
    .map_err(|e| format!("Error del portal {SCREENSHOT} de Wayland: {e}"))?;
    path.map(read_png).transpose()
}

/// Decodifica `%XX` a bytes; None si hay un porcentaje incompleto.
fn percent_decode(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len());
    let mut index = 0;
    while index < input.len() {
        if input[index] == b'%' {
            let high = hex(*input.get(index + 1)?)?;
            let low = hex(*input.get(index + 2)?)?;
            out.push(high << 4 | low);
            index += 3;
        } else {
            out.push(input[index]);
            index += 1;
        }
    }
    Some(out)
}

/// Valor de un dígito hexadecimal.
fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn request_path(sender: &str, token: &str) -> String {
    let id = sender.trim_start_matches(':').replace('.', "_");
    format!("{ROOT}/request/{id}/{token}")
}

async fn screenshot(interactive: bool) -> Result<Option<PathBuf>, Box<dyn std::error::Error>> {
    // Conexión exclusiva: el nombre único distingue incluso peticiones simultáneas.
    let bus = Connection::session().await?;
    let sender = bus
        .unique_name()
        .ok_or("D-Bus no asignó un nombre de sesión")?;
    let token = "capturador";
    let path = request_path(sender.as_str(), token);
    let request = Proxy::new(
        &bus,
        SERVICE,
        path.as_str(),
        "org.freedesktop.portal.Request",
    )
    .await?;
    // El portal puede emitir Response antes de devolver el handle.
    let mut responses = request.receive_signal("Response").await?;
    let portal = Proxy::new(&bus, SERVICE, ROOT, SCREENSHOT).await?;
    let options = HashMap::from([
        ("handle_token", Value::from(token)),
        ("interactive", Value::from(interactive)),
    ]);
    let handle: OwnedObjectPath = portal.call("Screenshot", &("", options)).await?;
    if handle.as_str() != path {
        return Err("El portal devolvió un identificador de solicitud inesperado.".into());
    }
    let signal = responses
        .next()
        .await
        .ok_or("Se cerró la conexión con el portal.")?;
    let (code, results) = signal.body().deserialize::<(u32, Results)>()?;
    Ok(response(code, results)?)
}

fn response(code: u32, mut results: Results) -> Result<Option<PathBuf>, String> {
    match code {
        0 => {
            let uri = results
                .remove("uri")
                .and_then(|v| String::try_from(v).ok())
                .ok_or("Falta la URI de la captura.")?;
            let path = uri
                .strip_prefix("file://")
                .map(|p| p.strip_prefix("localhost").unwrap_or(p))
                .filter(|p| p.starts_with('/') && !p.contains(['?', '#', '\r', '\n']))
                .and_then(|p| percent_decode(p.as_bytes()))
                .filter(|p| !p.contains(&0))
                .ok_or("La URI de la captura no es un archivo local válido.")?;
            Ok(Some(OsString::from_vec(path).into()))
        }
        1 => Ok(None),
        _ => Err(results
            .remove("message")
            .and_then(|v| String::try_from(v).ok())
            .unwrap_or_else(|| {
                format!("El escritorio rechazó la captura o no pudo realizarla (código {code}).")
            })),
    }
}

// La URI puede apuntar a la carpeta Imágenes del usuario: no somos dueños del archivo.
fn read_png(path: PathBuf) -> Result<Region, String> {
    let error = |e: image::ImageError| format!("No se pudo leer el PNG del portal: {e}");
    let file = std::fs::File::open(path)
        .map_err(|e| format!("No se pudo abrir la captura del portal: {e}"))?;
    let decoder = PngDecoder::new(std::io::BufReader::new(file)).map_err(error)?;
    let (width, height) = decoder.dimensions();
    check_snapshot_size(width, height)?;
    let rgba = DynamicImage::from_decoder(decoder)
        .map_err(error)?
        .into_rgba8()
        .into_raw();
    Ok(Region {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uri(value: &str) -> Results {
        HashMap::from([(
            "uri".into(),
            OwnedValue::from(zbus::zvariant::Str::from(value.to_owned())),
        )])
    }

    #[test]
    fn response_path_uses_bus_name_and_token() {
        assert_eq!(
            request_path(":1.42", "abc"),
            "/org/freedesktop/portal/desktop/request/1_42/abc"
        );
    }

    #[test]
    fn accepts_local_files_and_decodes_escaped_bytes_once() {
        assert_eq!(
            response(0, uri("file:///tmp/caf%C3%A9%20%2520.png")).unwrap(),
            Some("/tmp/café %20.png".into())
        );
        for invalid in [
            "file://other/tmp/a",
            "https://example.org/a",
            "file:///tmp/%XY",
            "file:///tmp/%00",
        ] {
            assert!(response(0, uri(invalid)).is_err());
        }
    }

    #[test]
    fn only_user_cancellation_is_empty() {
        assert_eq!(response(1, Results::new()), Ok(None));
        assert!(response(0, Results::new()).is_err());
        assert!(response(2, Results::new()).is_err());
        assert!(capture(CaptureMode::Window).is_err());
    }

    #[test]
    #[ignore = "Requiere un portal Screenshot y autorización del usuario"]
    fn portal_region() {
        let region = capture(CaptureMode::Region)
            .unwrap()
            .expect("seleccionar una región");
        assert!(region.width > 0 && region.height > 0);
        assert_eq!(
            region.rgba.len(),
            (region.width * region.height * 4) as usize
        );
    }
}
