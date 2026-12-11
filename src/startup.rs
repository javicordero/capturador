//! Inicio de Capturador con la sesión de Windows (opt-in, por usuario).
//!
//! - Escribe **solo** `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, bajo
//!   el nombre estable [`VALUE_NAME`]. No usa `HKLM`, no pide elevación y no toca
//!   ninguna otra clave ni valor.
//! - [`set_enabled`] crea el valor con la ruta entrecomillada del ejecutable
//!   actual; desactivarlo borra únicamente ese valor. Es idempotente en ambos
//!   sentidos y verifica la escritura antes de declararla buena.
//! - [`is_enabled`] compara el valor guardado con el comando esperado sin
//!   escribir nada. [`status`] añade la clasificación que muestra Ajustes
//!   (`Disabled`/`Enabled`/`Stale`/`Unavailable`).
//! - Ninguna función se llama automáticamente al arrancar: la app solo escribe
//!   cuando el usuario activa la opción en Ajustes (o el instalador, con su
//!   propio consentimiento). Importar llamar `set_enabled` es una decisión
//!   explícita del llamante.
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
//! - Las rutas se entrecomillan siempre, no se añaden argumentos y no se
//!   expanden variables de entorno. Un valor escrito por otra herramienta con
//!   `REG_EXPAND_SZ` o rutas sin comillas aparecerá como `Stale` aunque lance
//!   esta aplicación: es el comportamiento conservador deliberado.
//! - Un cambio en el registro (política de grupo, otra herramienta) se refleja
//!   al volver a consultar; este módulo no observa el registro en segundo plano.
//!
//! ## Pruebas
//!
//! Las pruebas automáticas cubren solo funciones puras ([`command_line`],
//! [`classify`]). La escritura real está en una prueba `#[ignore]` que exige
//! `CAPTURADOR_ALLOW_REGISTRY_TEST=1`: sin la variable **falla** con
//! instrucciones (no «pasa» sin ejercitar nada) y, con ella, una guarda RAII
//! captura el valor previo y lo restaura también si una aserción entra en
//! pánico. No se ejecuta en `cargo test` normal y no debe lanzarse en una
//! sesión de uso.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de inicio con Windows ejercitada por las pruebas; el binario usa un subconjunto"
    )
)]
/// Ruta de la clave `Run` del usuario actual, relativa a `HKEY_CURRENT_USER`.
///
/// Es la única clave que este módulo abre. No incluye argumentos ni `HKLM`.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Nombre del valor dentro de `Run`.
pub const VALUE_NAME: &str = "Capturador";

/// Variable de entorno que habilita la prueba manual de escritura real.
const REGISTRY_TEST_ENV: &str = "CAPTURADOR_ALLOW_REGISTRY_TEST";

/// Estado del inicio automático tal como lo ve la app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupStatus {
    /// El valor no existe.
    Disabled,
    /// Existe y apunta al ejecutable actual.
    Enabled,
    /// Existe, pero apunta a otra ruta (instalación movida o entrada ajena).
    /// Contiene el comando guardado tal cual.
    Stale(String),
    /// No se pudo consultar.
    Unavailable(String),
}

impl StartupStatus {
    /// `true` solo cuando Windows arrancaría este mismo ejecutable.
    pub fn is_enabled(&self) -> bool {
        matches!(self, Self::Enabled)
    }

    /// Comando guardado, si existe; disponible también para `Stale`.
    pub fn stored_command(&self) -> Option<&str> {
        match self {
            Self::Stale(command) => Some(command),
            _ => None,
        }
    }
}

/// Comando que se escribiría en `Run` para el ejecutable indicado.
///
/// Las rutas se entrecomillan siempre; no se añaden argumentos. Una ruta vacía,
/// no UTF-8 o con comillas se rechaza con un error explícito para no escribir un
/// comando ambiguo.
pub fn command_line(executable: &std::path::Path) -> Result<String, String> {
    let text = executable
        .to_str()
        .ok_or("La ruta del ejecutable no es UTF-8")?;
    if text.is_empty() {
        return Err("La ruta del ejecutable está vacía".into());
    }
    if text.contains('"') {
        return Err("La ruta del ejecutable contiene comillas".into());
    }
    Ok(format!("\"{text}\""))
}

/// Comando que corresponde al ejecutable en ejecución.
///
/// Falla de forma explícita si `std::env::current_exe` no está disponible: en
/// ese caso no se adivina una ruta ni se escribe nada.
fn expected_command() -> Result<String, String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("No se pudo obtener la ruta del ejecutable actual: {error}"))?;
    command_line(&executable)
}

/// Clasifica el valor leído (o su ausencia) contra el comando esperado.
///
/// Función pura: no toca el registro y es la que cubren las pruebas.
fn classify(stored: Option<String>, expected: &str) -> StartupStatus {
    match stored {
        None => StartupStatus::Disabled,
        Some(command) if command == expected => StartupStatus::Enabled,
        Some(command) => StartupStatus::Stale(command),
    }
}

/// `true` si Windows arrancaría Capturador con esta sesión apuntando a este
/// ejecutable. Nunca escribe.
pub fn is_enabled() -> Result<bool, String> {
    let expected = expected_command()?;
    Ok(classify(read_run_value()?, &expected).is_enabled())
}

/// Activa o desactiva el valor de `Run` para este usuario. Devuelve el estado
/// resultante (`true` activo, `false` inactivo).
///
/// - Activar escribe el comando del ejecutable en curso con `REG_SZ` y lo
///   vuelve a leer para confirmarlo; si no coincide, devuelve error (el valor
///   puede haber quedado escrito: el mensaje lo dice).
/// - Desactivar borra **solo** [`VALUE_NAME`]; si ya no existía, termina bien
///   (idempotente).
/// - En cualquier fallo devuelve un `String` en español que Ajustes puede
///   mostrar tal cual. No hay pánico ni escritura parcial fuera del valor.
pub fn set_enabled(enabled: bool) -> Result<bool, String> {
    if enabled {
        let command = expected_command()?;
        write_run_value(&command)?;
        match read_run_value()? {
            Some(stored) if stored == command => Ok(true),
            Some(stored) => Err(format!(
                "Se intentó activar el inicio en sesión, pero el valor de HKCU\\{RUN_KEY} \
                 no coincide con el esperado (guardado: {stored:?}). Revisa el registro a mano."
            )),
            None => Err(format!(
                "Se intentó activar el inicio en sesión, pero el valor desapareció de \
                 HKCU\\{RUN_KEY}. Ninguna otra clave fue modificada."
            )),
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
    match read_run_value() {
        Ok(stored) => classify(stored, &expected),
        Err(error) => StartupStatus::Unavailable(error),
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

#[cfg(not(windows))]
const NOT_WINDOWS: &str = "el inicio en sesión solo está disponible en Windows";

/// Fuera de Windows no hay registro Win32: se informa sin intentar nada.
#[cfg(not(windows))]
fn read_run_value() -> Result<Option<String>, String> {
    Err(NOT_WINDOWS.into())
}

/// Fuera de Windows no hay registro Win32: se informa sin intentar nada.
#[cfg(not(windows))]
fn write_run_value(_command: &str) -> Result<(), String> {
    Err(NOT_WINDOWS.into())
}

/// Fuera de Windows no hay registro Win32: se informa sin intentar nada.
#[cfg(not(windows))]
fn delete_run_value() -> Result<(), String> {
    Err(NOT_WINDOWS.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn quotes_paths_with_spaces_and_rejects_quotes() {
        assert_eq!(
            command_line(Path::new(r"C:\Program Files\Capturador\capturador.exe")).unwrap(),
            r#""C:\Program Files\Capturador\capturador.exe""#
        );
        assert!(command_line(Path::new("C:\\a\"b.exe")).is_err());
        assert!(command_line(Path::new("")).is_err());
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
    fn classify_reports_disabled_enabled_and_stale() {
        let expected = r#""C:\Apps\capturador.exe""#;
        assert_eq!(classify(None, expected), StartupStatus::Disabled);
        assert_eq!(
            classify(Some(expected.to_owned()), expected),
            StartupStatus::Enabled
        );
        assert_eq!(
            classify(Some(r#""D:\Otro\capturador.exe""#.to_owned()), expected),
            StartupStatus::Stale(r#""D:\Otro\capturador.exe""#.to_owned())
        );
        // Diferencias mínimas también son un valor ajeno: no se «corrige» solo.
        assert_eq!(
            classify(Some(expected.trim_matches('"').to_owned()), expected),
            StartupStatus::Stale(expected.trim_matches('"').to_owned())
        );
        assert_eq!(
            classify(Some(String::new()), expected),
            StartupStatus::Stale(String::new())
        );
    }

    #[test]
    fn status_helpers_describe_the_classification() {
        let stale = StartupStatus::Stale(r#""D:\Otro\capturador.exe""#.to_owned());
        assert!(!stale.is_enabled());
        assert_eq!(stale.stored_command(), Some(r#""D:\Otro\capturador.exe""#));
        assert!(StartupStatus::Enabled.is_enabled());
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
            "\"C:\\Users\\Peña\\Capturador\\capturador.exe\""
        );
        // Un ejecutable sin espacios también se entrecomilla: el comando es
        // uno solo y no admite argumentos añadidos por accidente.
        assert_eq!(
            command_line(Path::new(r"C:\capturador.exe")).unwrap(),
            r#""C:\capturador.exe""#
        );
    }

    /// Guarda el valor previo de `HKCU\...\Run\Capturador` y lo restaura en
    /// `Drop`.
    ///
    /// La restauración ocurre también si una aserción del ciclo entra en
    /// pánico o si `set_enabled` devuelve error; solo una terminación abrupta
    /// del proceso (`kill`) puede dejarlo sin restaurar. `restore` se puede
    /// llamar explícitamente para verificar el resultado antes del `Drop`.
    struct RunValueGuard {
        previous: Option<String>,
        restored: bool,
    }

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
