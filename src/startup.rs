//! Inicio de Capturador con la sesión (opt-in, por usuario).
//!
//! - **Windows:** escribe **solo**
//!   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, bajo el nombre
//!   estable [`VALUE_NAME`]. No usa `HKLM`, no pide elevación y no toca ninguna
//!   otra clave ni valor.
//! - **Linux:** escribe o borra `$XDG_CONFIG_HOME/autostart/capturador.desktop`
//!   (`~/.config/autostart/...` por defecto), el mecanismo XDG de inicio de
//!   sesión. El archivo declara `Exec=<ruta absoluta> --background` y
//!   `X-GNOME-Autostart-enabled=true`. Desactivarlo borra solo ese archivo y es
//!   idempotente; un escritorio que ignore XDG puede no arrancarlo.
//! - La entrada añade siempre [`BACKGROUND_FLAG`] (`--background`): al iniciar
//!   sesión Capturador queda residente en la bandeja con el panel oculto, sin
//!   robar el foco. Abrirlo a mano (sin el argumento) sigue mostrando el panel.
//! - [`set_enabled`] crea la entrada con la ruta del ejecutable actual;
//!   desactivarlo borra únicamente esa entrada. Es idempotente en ambos
//!   sentidos y verifica la escritura antes de declararla buena.
//! - [`is_enabled`] compara el valor guardado con el comando esperado sin
//!   escribir nada. [`status`] añade la clasificación que muestra Ajustes
//!   (`Disabled`/`Enabled`/`Legacy`/`Stale`/`Unavailable`).
//! - Una entrada del formato anterior (misma ruta sin `--background`) se
//!   clasifica como [`StartupStatus::Legacy`]; [`migrate_legacy`] le añade el
//!   argumento sin activar ni desactivar el inicio y es la única escritura que
//!   la app hace al arrancar sin una acción explícita del usuario. El resto no
//!   se llama automáticamente: la app solo escribe cuando el usuario activa la
//!   opción en Ajustes (o el instalador, con su propio consentimiento).
//! - El hilo de la bandeja nunca escribe el registro: Ajustes es el único punto
//!   que llama a [`set_enabled`].
//! - El acceso Win32 vive en la fachada `crate::platform`; este módulo solo
//!   compone claves y mensajes y mantiene `#![deny(unsafe_code)]` sin
//!   excepciones.
//!
//! ## Alcance y límites
//!
//! - Solo se admite `REG_SZ`. Un valor de otro tipo (por ejemplo un DWORD) se
//!   trata como texto decodificado y, por tanto, como `Stale`; nunca se
//!   convierte ni se reescribe un valor ajeno a Capturador salvo que el usuario
//!   active/desactive el inicio con [`set_enabled`] (que toca exactamente
//!   [`VALUE_NAME`]).
//! - En Windows las rutas se entrecomillan siempre, se añade solo
//!   `--background` como argumento del inicio de sesión y no se expanden
//!   variables de entorno. Un valor escrito por otra herramienta con
//!   `REG_EXPAND_SZ`, rutas sin comillas u otros argumentos aparecerá como
//!   `Stale` aunque lance esta aplicación: es el comportamiento conservador
//!   deliberado.
//! - En Linux `Exec` sigue el formato de campo de escritorio: la ruta va sin
//!   comillas si no tiene espacios ni caracteres reservados y entrecomillada
//!   con escapes si los tiene; después se añade ` --background`.
//! - Un cambio externo (política de grupo, otro programa, un `.desktop` ajeno)
//!   se refleja al volver a consultar; este módulo no observa nada en segundo
//!   plano.
//!
//! ## Pruebas
//!
//! Las pruebas automáticas cubren solo funciones puras ([`command_line`],
//! [`classify`], el contenido del `.desktop` y su ciclo escribir/leer/borrar
//! sobre un directorio temporal inyectado: nunca tocan el registro ni el HOME
//! reales). La escritura real del registro está en una prueba `#[ignore]` de
//! Windows que exige `CAPTURADOR_ALLOW_REGISTRY_TEST=1`: sin la variable
//! **falla** con instrucciones (no «pasa» sin ejercitar nada) y, con ella, una
//! guarda RAII captura el valor previo y lo restaura también si una aserción
//! entra en pánico. No se ejecuta en `cargo test` normal y no debe lanzarse en
//! una sesión de uso.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de inicio con Windows ejercitada por las pruebas; el binario usa un subconjunto"
    )
)]
use std::path::{Path, PathBuf};

/// Ruta de la clave `Run` del usuario actual, relativa a `HKEY_CURRENT_USER`.
///
/// Es la única clave que este módulo abre. No incluye argumentos ni `HKLM`.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Nombre del valor dentro de `Run`.
pub const VALUE_NAME: &str = "Capturador";

/// Nombre del `.desktop` de autostart XDG que usa Linux.
pub const AUTOSTART_FILE_NAME: &str = "capturador.desktop";

/// Nombre visible de la entrada de autostart.
const AUTOSTART_APP_NAME: &str = "Capturador";

/// Argumento con el que el inicio de sesión abre Capturador en la bandeja, sin
/// mostrar el panel. Abrirlo a mano no lo lleva: el panel se muestra normal.
pub const BACKGROUND_FLAG: &str = "--background";

/// Variable de entorno que habilita la prueba manual de escritura real.
#[cfg(windows)]
const REGISTRY_TEST_ENV: &str = "CAPTURADOR_ALLOW_REGISTRY_TEST";

/// Estado del inicio automático tal como lo ve la app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupStatus {
    /// El valor no existe.
    Disabled,
    /// Existe y apunta al ejecutable actual con `--background`.
    Enabled,
    /// Existe y apunta al ejecutable actual con el formato anterior, sin
    /// `--background` (se actualizará para arrancar en segundo plano).
    Legacy,
    /// Existe, pero apunta a otra ruta (instalación movida o entrada ajena).
    /// Contiene el comando guardado tal cual.
    Stale(String),
    /// No se pudo consultar.
    Unavailable(String),
}

impl StartupStatus {
    /// `true` cuando el sistema arrancaría este mismo ejecutable, aunque la
    /// entrada conserve el formato anterior sin `--background`.
    pub fn is_enabled(&self) -> bool {
        matches!(self, Self::Enabled | Self::Legacy)
    }

    /// Comando guardado, si existe; disponible también para `Stale`.
    pub fn stored_command(&self) -> Option<&str> {
        match self {
            Self::Stale(command) => Some(command),
            _ => None,
        }
    }
}

/// `true` si entre los argumentos está [`BACKGROUND_FLAG`].
pub fn background_requested<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let flag = std::ffi::OsStr::new(BACKGROUND_FLAG);
    args.into_iter().any(|arg| arg.as_ref() == flag)
}

/// `true` si este proceso se lanzó con [`BACKGROUND_FLAG`].
pub fn launched_in_background() -> bool {
    background_requested(std::env::args_os())
}

/// Comando que se escribiría en `Run` para el ejecutable indicado.
///
/// Las rutas se entrecomillan siempre y se añade [`BACKGROUND_FLAG`] como único
/// argumento. Una ruta vacía, no UTF-8 o con comillas se rechaza con un error
/// explícito para no escribir un comando ambiguo.
pub fn command_line(executable: &std::path::Path) -> Result<String, String> {
    command_line_with(executable, true)
}

/// Comando del formato anterior, sin `--background`: solo para reconocer y
/// migrar entradas ya existentes.
fn legacy_command_line(executable: &std::path::Path) -> Result<String, String> {
    command_line_with(executable, false)
}

fn command_line_with(executable: &std::path::Path, background: bool) -> Result<String, String> {
    let text = executable
        .to_str()
        .ok_or("La ruta del ejecutable no es UTF-8")?;
    if text.is_empty() {
        return Err("La ruta del ejecutable está vacía".into());
    }
    if text.contains('"') {
        return Err("La ruta del ejecutable contiene comillas".into());
    }
    if background {
        Ok(format!("\"{text}\" {BACKGROUND_FLAG}"))
    } else {
        Ok(format!("\"{text}\""))
    }
}

/// Valor `Exec` del `.desktop` para una ruta.
///
/// Sigue el formato de campo de escritorio: se entrecomilla si hay espacios o
/// caracteres reservados y se escapan `\\`, `"`, `\`` y `$`. Una ruta vacía,
/// no UTF-8 o con salto de línea se rechaza: no se escribe una entrada ambigua.
pub fn desktop_exec(executable: &Path) -> Result<String, String> {
    desktop_exec_with(executable, true)
}

/// `Exec` del formato anterior, sin `--background`: solo para reconocer y
/// migrar entradas ya existentes.
fn legacy_desktop_exec(executable: &Path) -> Result<String, String> {
    desktop_exec_with(executable, false)
}

fn desktop_exec_with(executable: &Path, background: bool) -> Result<String, String> {
    let text = executable
        .to_str()
        .ok_or("La ruta del ejecutable no es UTF-8")?;
    if text.is_empty() {
        return Err("La ruta del ejecutable está vacía".into());
    }
    if text.contains('\n') || text.contains('\r') {
        return Err("La ruta del ejecutable contiene un salto de línea".into());
    }
    let needs_quotes = text
        .chars()
        .any(|character| character.is_whitespace() || "\"'\\><~|&;$*?#()`".contains(character));
    let mut rendered = text.to_owned();
    if needs_quotes {
        rendered.clear();
        rendered.push('"');
        for character in text.chars() {
            match character {
                '\\' => rendered.push_str("\\\\"),
                '"' => rendered.push_str("\\\""),
                '`' => rendered.push_str("\\`"),
                '$' => rendered.push_str("\\$"),
                other => rendered.push(other),
            }
        }
        rendered.push('"');
    }
    if background {
        rendered.push(' ');
        rendered.push_str(BACKGROUND_FLAG);
    }
    Ok(rendered)
}

/// Ejecutable en curso, o error explícito si no se puede obtener.
fn current_executable() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|error| format!("No se pudo obtener la ruta del ejecutable actual: {error}"))
}

/// Entrada que corresponde al ejecutable en ejecución.
///
/// Falla de forma explícita si `std::env::current_exe` no está disponible: en
/// ese caso no se adivina una ruta ni se escribe nada.
#[cfg(windows)]
fn expected_command() -> Result<String, String> {
    command_line(&current_executable()?)
}

/// En Linux la entrada es el campo `Exec` del `.desktop`.
#[cfg(target_os = "linux")]
fn expected_command() -> Result<String, String> {
    desktop_exec(&current_executable()?)
}

/// Sin backend de inicio no se promete nada.
#[cfg(not(any(windows, target_os = "linux")))]
fn expected_command() -> Result<String, String> {
    Err(NOT_SUPPORTED.into())
}

/// Entrada del formato anterior (misma ruta, sin `--background`).
#[cfg(windows)]
fn legacy_expected_command() -> Result<String, String> {
    legacy_command_line(&current_executable()?)
}

/// Entrada del formato anterior en Linux (misma ruta, sin `--background`).
#[cfg(target_os = "linux")]
fn legacy_expected_command() -> Result<String, String> {
    legacy_desktop_exec(&current_executable()?)
}

/// Sin backend de inicio no hay formato anterior que reconocer.
#[cfg(not(any(windows, target_os = "linux")))]
fn legacy_expected_command() -> Result<String, String> {
    Err(NOT_SUPPORTED.into())
}

/// Clasifica el valor leído (o su ausencia) contra el comando actual y el
/// formato anterior.
///
/// Función pura: no toca el registro y es la que cubren las pruebas.
fn classify(stored: Option<String>, expected: &str, legacy: &str) -> StartupStatus {
    match stored {
        None => StartupStatus::Disabled,
        Some(command) if command == expected => StartupStatus::Enabled,
        Some(command) if command == legacy => StartupStatus::Legacy,
        Some(command) => StartupStatus::Stale(command),
    }
}

/// `true` si el sistema arrancaría Capturador con esta sesión apuntando a
/// este ejecutable. Nunca escribe.
// La UI consulta `status()`; esta variante booleana solo la ejercita la
// prueba manual del registro en Windows.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_enabled() -> Result<bool, String> {
    let expected = expected_command()?;
    let legacy = legacy_expected_command()?;
    Ok(classify(read_run_value()?, &expected, &legacy).is_enabled())
}

/// Activa o desactiva el inicio en sesión para este usuario. Devuelve el
/// estado resultante (`true` activo, `false` inactivo).
///
/// - Activar escribe la entrada del ejecutable en curso (valor `REG_SZ` en
///   Windows, archivo `.desktop` en Linux) y la vuelve a leer para
///   confirmarlo; si no coincide, devuelve error (la entrada puede haber
///   quedado escrita: el mensaje lo dice).
/// - Desactivar borra **solo** esa entrada ([`VALUE_NAME`] o
///   [`AUTOSTART_FILE_NAME`]); si ya no existía, termina bien (idempotente).
/// - En cualquier fallo devuelve un `String` en español que Ajustes puede
///   mostrar tal cual. No hay pánico ni escritura parcial fuera del valor.
pub fn set_enabled(enabled: bool) -> Result<bool, String> {
    if enabled {
        let command = expected_command()?;
        write_run_value(&command)?;
        match read_run_value()? {
            Some(stored) if stored == command => Ok(true),
            Some(stored) => Err(format!(
                "Se intentó activar el inicio en sesión, pero lo guardado no coincide con lo \
                 esperado (guardado: {stored:?}). Revísalo a mano."
            )),
            None => Err(
                "Se intentó activar el inicio en sesión, pero la entrada desapareció. \
                 Ninguna otra configuración fue modificada."
                    .into(),
            ),
        }
    } else {
        delete_run_value()?;
        Ok(false)
    }
}

/// Estado legible para Ajustes; no falla y no escribe.
pub fn status() -> StartupStatus {
    let expected = match expected_command() {
        Ok(command) => command,
        Err(error) => return StartupStatus::Unavailable(error),
    };
    let legacy = match legacy_expected_command() {
        Ok(command) => command,
        Err(error) => return StartupStatus::Unavailable(error),
    };
    match read_run_value() {
        Ok(stored) => classify(stored, &expected, &legacy),
        Err(error) => StartupStatus::Unavailable(error),
    }
}

/// Añade `--background` a la entrada de inicio existente del formato anterior.
///
/// Solo escribe cuando la entrada ya apunta exactamente al ejecutable actual
/// sin el argumento (`Legacy`); no activa el inicio si estaba desactivado, no
/// toca una ruta ajena ni una entrada con otros argumentos y conserva el estado
/// activo. Devuelve `true` solo si actualizó la entrada. Se llama una vez
/// desde `on_ready` para que una instalación existente empiece a arrancar en
/// segundo plano en el siguiente inicio de sesión.
pub fn migrate_legacy() -> Result<bool, String> {
    if !matches!(status(), StartupStatus::Legacy) {
        return Ok(false);
    }
    let command = expected_command()?;
    write_run_value(&command)?;
    match read_run_value()? {
        Some(stored) if stored == command => Ok(true),
        Some(stored) => Err(format!(
            "Se intentó actualizar el inicio en sesión a segundo plano, pero lo guardado no \
             coincide con lo esperado (guardado: {stored:?}). Revísalo a mano."
        )),
        None => Err(
            "Se intentó actualizar el inicio en sesión a segundo plano, pero la entrada \
             desapareció. Ninguna otra configuración fue modificada."
                .into(),
        ),
    }
}

/// Describe un fallo de registro para los mensajes de este módulo.
#[cfg(windows)]
fn describe(error: crate::platform::RegistryError) -> String {
    use crate::platform::RegistryError;

    match error {
        RegistryError::NotFound => "el valor no existe".into(),
        RegistryError::PathNotFound => "código Win32 3".into(),
        RegistryError::AccessDenied => "acceso denegado para el usuario actual".into(),
        RegistryError::WrongType => "el tipo del valor no es el esperado".into(),
        RegistryError::Changed => "el valor cambió mientras se leía".into(),
        RegistryError::TooLong => "el valor es demasiado largo".into(),
        RegistryError::Unsupported => "el registro solo está disponible en Windows".into(),
        RegistryError::Code(code) => format!("código Win32 {code}"),
    }
}

/// Abre la única clave `Run` con lectura y escritura, como antes.
#[cfg(windows)]
fn open_run_key() -> Result<crate::platform::RegistryKey, String> {
    use crate::platform::{RegistryHive, RegistryKey};

    RegistryKey::open_read_write(RegistryHive::CurrentUser, RUN_KEY).map_err(|error| {
        let reason = match error {
            crate::platform::RegistryError::NotFound => "la clave no existe".to_owned(),
            other => describe(other),
        };
        format!("No se pudo abrir HKCU\\{RUN_KEY} con permiso de lectura y escritura: {reason}")
    })
}

/// Lee `HKCU\...\Run\Capturador` (`REG_SZ`). `Ok(None)` si el valor no existe.
#[cfg(windows)]
fn read_run_value() -> Result<Option<String>, String> {
    let key = open_run_key()?;
    key.read_text(VALUE_NAME).map_err(|error| {
        format!(
            "No se pudo leer {VALUE_NAME} en HKCU\\{RUN_KEY}: {}",
            describe(error)
        )
    })
}

/// Escribe `HKCU\...\Run\Capturador` como `REG_SZ`.
#[cfg(windows)]
fn write_run_value(command: &str) -> Result<(), String> {
    let length = (command.encode_utf16().count() + 1) * 2;
    if u32::try_from(length).is_err() {
        return Err("El comando para el inicio en sesión es demasiado largo".into());
    }
    let key = open_run_key()?;
    key.write_string(VALUE_NAME, command)
        .map_err(|error| match error {
            crate::platform::RegistryError::TooLong => {
                "El comando para el inicio en sesión es demasiado largo".into()
            }
            other => format!(
                "No se pudo escribir {VALUE_NAME} en HKCU\\{RUN_KEY}: {}",
                describe(other)
            ),
        })
}

/// Borra `HKCU\...\Run\Capturador`; ausencia previa no es error.
#[cfg(windows)]
fn delete_run_value() -> Result<(), String> {
    let key = open_run_key()?;
    key.delete_value(VALUE_NAME).map_err(|error| {
        format!(
            "No se pudo borrar {VALUE_NAME} en HKCU\\{RUN_KEY}: {}",
            describe(error)
        )
    })
}

// ---------------------------------------------------------------------------
// Autostart XDG de Linux
// ---------------------------------------------------------------------------

/// Ruta del `.desktop` dentro del directorio de configuración del usuario.
fn autostart_path(config_dir: &Path) -> PathBuf {
    config_dir.join("autostart").join(AUTOSTART_FILE_NAME)
}

/// Contenido exacto del `.desktop` de inicio.
fn desktop_entry(exec: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={AUTOSTART_APP_NAME}\nExec={exec}\nX-GNOME-Autostart-enabled=true\n"
    )
}

/// Valor de `Exec` en el contenido de un `.desktop`, si existe.
fn desktop_exec_value(contents: &str) -> Option<String> {
    contents.lines().find_map(|line| {
        line.trim()
            .strip_prefix("Exec=")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    })
}

/// Lee el `Exec` guardado; ausencia del archivo no es error.
fn read_autostart(config_dir: &Path) -> Result<Option<String>, String> {
    let path = autostart_path(config_dir);
    match std::fs::read_to_string(&path) {
        Ok(contents) => Ok(desktop_exec_value(&contents)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("No se pudo leer {}: {error}", path.display())),
    }
}

/// Escribe el `.desktop` de inicio (crea la carpeta si falta).
fn write_autostart(config_dir: &Path, exec: &str) -> Result<(), String> {
    let path = autostart_path(config_dir);
    let parent = path.parent().expect("autostart siempre tiene padre");
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("No se pudo crear {}: {error}", parent.display()))?;
    std::fs::write(&path, desktop_entry(exec))
        .map_err(|error| format!("No se pudo escribir {}: {error}", path.display()))
}

/// Borra el `.desktop` de inicio; que no exista no es error.
fn delete_autostart(config_dir: &Path) -> Result<(), String> {
    let path = autostart_path(config_dir);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("No se pudo borrar {}: {error}", path.display())),
    }
}

/// Directorio de configuración del usuario en Linux.
#[cfg(target_os = "linux")]
fn config_root() -> Result<PathBuf, String> {
    crate::preferences::user_config_dir()
        .ok_or_else(|| "No se encontró XDG_CONFIG_HOME ni HOME para el inicio en sesión".to_owned())
}

/// En Linux el inicio de sesión es un `.desktop` XDG.
#[cfg(target_os = "linux")]
fn read_run_value() -> Result<Option<String>, String> {
    read_autostart(&config_root()?)
}

/// En Linux el inicio de sesión es un `.desktop` XDG.
#[cfg(target_os = "linux")]
fn write_run_value(command: &str) -> Result<(), String> {
    write_autostart(&config_root()?, command)
}

/// En Linux el inicio de sesión es un `.desktop` XDG.
#[cfg(target_os = "linux")]
fn delete_run_value() -> Result<(), String> {
    delete_autostart(&config_root()?)
}

#[cfg(not(any(windows, target_os = "linux")))]
const NOT_SUPPORTED: &str = "el inicio en sesión no está disponible en esta plataforma";

/// Sin backend de inicio: se informa sin intentar nada.
#[cfg(not(any(windows, target_os = "linux")))]
fn read_run_value() -> Result<Option<String>, String> {
    Err(NOT_SUPPORTED.into())
}

/// Sin backend de inicio: se informa sin intentar nada.
#[cfg(not(any(windows, target_os = "linux")))]
fn write_run_value(_command: &str) -> Result<(), String> {
    Err(NOT_SUPPORTED.into())
}

/// Sin backend de inicio: se informa sin intentar nada.
#[cfg(not(any(windows, target_os = "linux")))]
fn delete_run_value() -> Result<(), String> {
    Err(NOT_SUPPORTED.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn quotes_paths_with_spaces_and_rejects_quotes() {
        assert_eq!(
            command_line(Path::new(r"C:\Program Files\Capturador\capturador.exe")).unwrap(),
            r#""C:\Program Files\Capturador\capturador.exe" --background"#
        );
        assert_eq!(
            legacy_command_line(Path::new(r"C:\Program Files\Capturador\capturador.exe")).unwrap(),
            r#""C:\Program Files\Capturador\capturador.exe""#
        );
        assert!(command_line(Path::new("C:\\a\"b.exe")).is_err());
        assert!(command_line(Path::new("")).is_err());
    }

    #[test]
    fn background_flag_is_detected_only_when_present() {
        assert!(background_requested(["capturador", "--background"]));
        assert!(background_requested(["--background"]));
        assert!(!background_requested(["capturador"]));
        assert!(!background_requested(["capturador", "--background-extra"]));
        assert!(!background_requested(Vec::<&str>::new()));
    }

    #[test]
    fn value_name_and_key_are_stable() {
        assert_eq!(VALUE_NAME, "Capturador");
        assert_eq!(RUN_KEY, r"Software\Microsoft\Windows\CurrentVersion\Run");
        // La clave es relativa a HKCU: nunca puede nombrar HKLM u otra raíz.
        assert!(!RUN_KEY.contains("HKEY_"));
        assert!(!RUN_KEY.starts_with('\\'));
    }

    #[test]
    fn classify_reports_disabled_enabled_legacy_and_stale() {
        let expected = r#""C:\Apps\capturador.exe" --background"#;
        let legacy = r#""C:\Apps\capturador.exe""#;
        assert_eq!(classify(None, expected, legacy), StartupStatus::Disabled);
        assert_eq!(
            classify(Some(expected.to_owned()), expected, legacy),
            StartupStatus::Enabled
        );
        assert_eq!(
            classify(Some(legacy.to_owned()), expected, legacy),
            StartupStatus::Legacy
        );
        assert_eq!(
            classify(
                Some(r#""D:\Otro\capturador.exe""#.to_owned()),
                expected,
                legacy
            ),
            StartupStatus::Stale(r#""D:\Otro\capturador.exe""#.to_owned())
        );
        // Diferencias mínimas también son un valor ajeno: no se «corrige» solo.
        assert_eq!(
            classify(
                Some(expected.trim_matches('"').to_owned()),
                expected,
                legacy
            ),
            StartupStatus::Stale(expected.trim_matches('"').to_owned())
        );
        assert_eq!(
            classify(Some(String::new()), expected, legacy),
            StartupStatus::Stale(String::new())
        );
    }

    #[test]
    fn status_helpers_describe_the_classification() {
        let stale = StartupStatus::Stale(r#""D:\Otro\capturador.exe""#.to_owned());
        assert!(!stale.is_enabled());
        assert_eq!(stale.stored_command(), Some(r#""D:\Otro\capturador.exe""#));
        assert!(StartupStatus::Enabled.is_enabled());
        assert!(StartupStatus::Legacy.is_enabled());
        assert_eq!(StartupStatus::Legacy.stored_command(), None);
        assert!(!StartupStatus::Disabled.is_enabled());
        assert_eq!(StartupStatus::Disabled.stored_command(), None);
        let unavailable = StartupStatus::Unavailable("sin registro".into());
        assert!(!unavailable.is_enabled());
        assert_eq!(unavailable.stored_command(), None);
    }

    #[test]
    fn command_line_always_quotes_and_keeps_unicode() {
        assert_eq!(
            command_line(Path::new(r"C:\Users\Peña\Capturador\capturador.exe")).unwrap(),
            "\"C:\\Users\\Peña\\Capturador\\capturador.exe\" --background"
        );
        // Un ejecutable sin espacios también se entrecomilla y solo lleva el
        // argumento de segundo plano: no admite otros añadidos por accidente.
        assert_eq!(
            command_line(Path::new(r"C:\capturador.exe")).unwrap(),
            r#""C:\capturador.exe" --background"#
        );
    }

    fn scratch(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join("opencode");
        std::fs::create_dir_all(&root).unwrap();
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = root.join(format!("startup-{tag}-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn desktop_entry_is_exact_and_enables_gnome_autostart() {
        let exec = desktop_exec(Path::new("/usr/bin/capturador")).unwrap();
        assert_eq!(
            desktop_entry(&exec),
            "[Desktop Entry]\nType=Application\nName=Capturador\nExec=/usr/bin/capturador --background\nX-GNOME-Autostart-enabled=true\n"
        );
        assert_eq!(AUTOSTART_FILE_NAME, "capturador.desktop");
    }

    #[test]
    fn desktop_exec_is_plain_or_quoted_with_escapes() {
        assert_eq!(
            desktop_exec(Path::new("/usr/bin/capturador")).unwrap(),
            "/usr/bin/capturador --background"
        );
        assert_eq!(
            desktop_exec(Path::new("/opt/My App/capturador")).unwrap(),
            "\"/opt/My App/capturador\" --background"
        );
        assert_eq!(
            desktop_exec(Path::new("/opt/a\"b/capturador")).unwrap(),
            "\"/opt/a\\\"b/capturador\" --background"
        );
        assert_eq!(
            desktop_exec(Path::new("/opt/$HOME/capturador")).unwrap(),
            "\"/opt/\\$HOME/capturador\" --background"
        );
        assert!(desktop_exec(Path::new("")).is_err());
        assert_eq!(
            legacy_desktop_exec(Path::new("/opt/My App/capturador")).unwrap(),
            "\"/opt/My App/capturador\""
        );
        assert_eq!(
            legacy_desktop_exec(Path::new("/usr/bin/capturador")).unwrap(),
            "/usr/bin/capturador"
        );
    }

    #[test]
    fn desktop_exec_value_reads_only_exec() {
        let contents = "[Desktop Entry]\nName=Otro\n# Exec=/comentado\nExec=/usr/bin/capturador --flag\nHidden=true\n";
        assert_eq!(
            desktop_exec_value(contents),
            Some("/usr/bin/capturador --flag".to_owned())
        );
        assert_eq!(desktop_exec_value("[Desktop Entry]\nHidden=true\n"), None);
        assert_eq!(desktop_exec_value("Exec=\n"), None);
    }

    #[test]
    fn autostart_write_read_delete_is_reversible_in_an_injected_dir() {
        let dir = scratch("autostart");
        // Nunca se usa el HOME real: todo cuelga del directorio inyectado.
        let path = autostart_path(&dir);
        assert_eq!(path, dir.join("autostart").join(AUTOSTART_FILE_NAME));

        assert_eq!(read_autostart(&dir).unwrap(), None);
        let command = desktop_exec(Path::new("/usr/bin/capturador")).unwrap();
        write_autostart(&dir, &command).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            desktop_entry(&command)
        );
        assert_eq!(read_autostart(&dir).unwrap(), Some(command.clone()));

        // Idempotente al reescribir y al borrar.
        write_autostart(&dir, &command).unwrap();
        delete_autostart(&dir).unwrap();
        assert_eq!(read_autostart(&dir).unwrap(), None);
        assert!(!path.exists());
        delete_autostart(&dir).unwrap();

        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Guarda el valor previo de `HKCU\...\Run\Capturador` y lo restaura en
    /// `Drop`.
    ///
    /// La restauración ocurre también si una aserción del ciclo entra en
    /// pánico o si `set_enabled` devuelve error; solo una terminación abrupta
    /// del proceso (`kill`) puede dejarlo sin restaurar. `restore` se puede
    /// llamar explícitamente para verificar el resultado antes del `Drop`.
    #[cfg(windows)]
    struct RunValueGuard {
        previous: Option<String>,
        restored: bool,
    }

    #[cfg(windows)]
    impl RunValueGuard {
        fn capture() -> Result<Self, String> {
            Ok(Self {
                previous: read_run_value()?,
                restored: false,
            })
        }

        fn restore(&mut self) -> Result<(), String> {
            if self.restored {
                return Ok(());
            }
            match &self.previous {
                Some(command) => write_run_value(command)?,
                None => delete_run_value()?,
            }
            self.restored = true;
            Ok(())
        }
    }

    #[cfg(windows)]
    impl Drop for RunValueGuard {
        fn drop(&mut self) {
            if let Err(error) = self.restore() {
                eprintln!(
                    "no se pudo restaurar HKCU\\{RUN_KEY}\\{VALUE_NAME}: {error}; revísalo a mano"
                );
            }
        }
    }

    /// Prueba manual y destructiva del registro. No se ejecuta por defecto.
    ///
    /// Uso, solo en una sesión de prueba desechable:
    ///
    /// ```text
    /// $env:CAPUTURADOR_ALLOW_REGISTRY_TEST = "1"
    /// cargo test --locked startup::manual_registry_roundtrip -- --ignored --exact
    /// ```
    ///
    /// Sin la variable la prueba **falla** con instrucciones: no puede quedar
    /// en verde sin haber ejercitado el registro. Se decide mantener la prueba
    /// contra la clave real (no una temporal propia) porque el acceso Win32 de
    /// producción está fijado a `RUN_KEY`/`VALUE_NAME`; crear una clave de
    /// prueba exigiría parametrizar el registro de producción, fuera del
    /// alcance de este arreglo. La guarda RAII restaura el valor previo (o su
    /// ausencia) incluso si el ciclo falla, pero si el proceso se mata a mitad
    /// puede dejar el ejecutable de pruebas en `Run`; revisa y borra
    /// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Capturador`
    /// a mano si eso ocurre.
    #[cfg(windows)]
    #[test]
    #[ignore = "manual: escribe HKCU\\...\\Run; exige CAPUTURADOR_ALLOW_REGISTRY_TEST=1"]
    fn manual_registry_roundtrip() {
        assert!(
            std::env::var_os(REGISTRY_TEST_ENV).is_some(),
            "prueba manual: define {REGISTRY_TEST_ENV}=1 para permitir la escritura del registro"
        );

        let mut guard = RunValueGuard::capture().expect("leer valor previo");
        let previous = guard.previous.clone();

        let activated = set_enabled(true).expect("activar");
        assert!(activated);
        assert!(is_enabled().expect("consultar activo"));
        assert_eq!(status(), StartupStatus::Enabled);

        let deactivated = set_enabled(false).expect("desactivar");
        assert!(!deactivated);
        assert!(!is_enabled().expect("consultar inactivo"));
        assert_eq!(status(), StartupStatus::Disabled);

        guard.restore().expect("restaurar valor previo");
        assert_eq!(
            read_run_value().expect("leer restaurado"),
            previous,
            "el valor previo de Run no quedó restaurado"
        );
    }
}
