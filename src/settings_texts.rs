//! Textos de la ventana de Ajustes en español e inglés, con su detalle técnico aparte.
//!
//! El panel de configuración (`crate::settings`) enseña etiquetas cortas
//! ([`SettingText::label`], ≤ 28 caracteres) y, cuando aporta, una pista de una
//! sola línea (≤ 64 caracteres, en gris). Todo lo técnico —rutas de registro,
//! nombres del archivo de preferencias, formatos internos— vive en
//! [`SettingText::detail_es`]/[`SettingText::detail_en`], pensado para un
//! tooltip o para la guía [`docs/ajustes.md`](../../docs/ajustes.md). Así la UI
//! deja de hablar de `HKCU`, `preferences.json` o valores `DWORD`.
//!
//! # Catálogo constante, sin estado
//!
//! [`TEXTS`] es un arreglo constante ordenado por clave. No hay estado global
//! mutable: no se lee disco, registro, entorno ni preferencias, no se abre UI y
//! no se asigna memoria. Las funciones son puras y seguras entre hilos, igual
//! que [`crate::i18n`], del que **no** depende: el idioma se elige con el enum
//! local [`Lang`], que el anfitrión mapea desde
//! `crate::preferences::Language`.
//!
//! # Claves, fallback y convención
//!
//! Las claves son literales con forma `settings.familia.nombre`
//! (`settings.general.startup`, `settings.section.history`,
//! `settings.notice.key_unusable`, …). Si una clave no existe, [`label`]
//! devuelve **la propia clave** en lugar de entrar en pánico o inventar texto.
//! Por eso el parámetro es `&'static str` (las claves de UI son literales) y
//! existe [`label_or_key`] para claves de cualquier vida.
//!
//! # Contrato con `settings.rs` y la vista
//!
//! Cada fila del panel tiene un `id` estable (`idioma`, `inicio-sesion`,
//! `capture`, …). La clave es `settings.<apartado>.<id con guiones
//! cambiados por guiones bajos>`: `settings.general.startup`,
//! `settings.hotkeys.capture`, `settings.history.max_age`. Las
//! etiquetas de opción y los estados usan `settings.retention.*` y
//! `settings.status.*`. [`tests::INVENTORY`] fija la lista completa para que
//! ninguna clave desaparezca sin que falle una prueba.
//!
//! # Límites
//!
//! Esto es solo texto. No normaliza atajos, no traduce mensajes de Windows y no
//! cambia el registro. Las pistas vacías (`""`) significan «sin pista» y deben
//! estar vacías en ambos idiomas: lo comprueba una prueba. Los marcadores
//! `{nombre}` los sustituye la vista; este módulo no formatea.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "catálogo completo de textos de Ajustes; no todas las claves se usan"
    )
)]
/// Idioma del catálogo local. Evita depender de `crate::i18n` o de
/// `crate::preferences`; el anfitrión convierte su `Language` a este enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    /// Español (predeterminado de la app).
    #[default]
    Es,
    /// Inglés.
    En,
}

impl Lang {
    /// Ambos idiomas, en el orden del selector.
    pub const ALL: [Self; 2] = [Self::Es, Self::En];
}

/// Textos de un ajuste: etiqueta corta, pista opcional y detalle técnico.
///
/// `label_*` y `detail_*` nunca están vacíos; `hint_*` puede ser `""`
/// (sin pista), pero entonces lo es en ambos idiomas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SettingText {
    /// Clave estable `settings.familia.nombre`.
    pub key: &'static str,
    /// Etiqueta visible en español (≤ 28 caracteres).
    pub label_es: &'static str,
    /// Etiqueta visible en inglés (≤ 28 caracteres).
    pub label_en: &'static str,
    /// Pista de una línea en español (≤ 64) o `""`.
    pub hint_es: &'static str,
    /// Pista de una línea en inglés (≤ 64) o `""`.
    pub hint_en: &'static str,
    /// Detalle técnico/tooltip en español; puede ser largo.
    pub detail_es: &'static str,
    /// Detalle técnico/tooltip en inglés; puede ser largo.
    pub detail_en: &'static str,
}

impl SettingText {
    /// Etiqueta del idioma pedido.
    pub fn label(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Es => self.label_es,
            Lang::En => self.label_en,
        }
    }

    /// Pista del idioma pedido, o `None` si esa entrada no tiene.
    pub fn hint(&self, lang: Lang) -> Option<&'static str> {
        let hint = match lang {
            Lang::Es => self.hint_es,
            Lang::En => self.hint_en,
        };
        (!hint.is_empty()).then_some(hint)
    }

    /// Detalle técnico del idioma pedido.
    pub fn detail(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Es => self.detail_es,
            Lang::En => self.detail_en,
        }
    }
}

// El inicio automático usa un mecanismo distinto en cada plataforma: en
// Windows es la clave Run y en Linux el autostart XDG de la sesión. La
// etiqueta y la pista visibles cambian con ella.
#[cfg(target_os = "linux")]
const STARTUP_LABEL_ES: &str = "Abrir al iniciar sesión";
#[cfg(not(target_os = "linux"))]
const STARTUP_LABEL_ES: &str = "Iniciar con Windows";

#[cfg(target_os = "linux")]
const STARTUP_LABEL_EN: &str = "Launch at login";
#[cfg(not(target_os = "linux"))]
const STARTUP_LABEL_EN: &str = "Start with Windows";

#[cfg(target_os = "linux")]
const STARTUP_HINT_ES: &str = "Abre Capturador en segundo plano al iniciar sesión.";
#[cfg(not(target_os = "linux"))]
const STARTUP_HINT_ES: &str = "Abre Capturador en segundo plano al entrar en Windows.";

const STARTUP_HINT_EN: &str = "Opens Capturador in the background when you sign in.";

#[cfg(target_os = "linux")]
const STARTUP_DETAIL_ES: &str = "Escribe solo la entrada de inicio de tu cuenta ($XDG_CONFIG_HOME/autostart/capturador.desktop, ~/.config/autostart por defecto) con --background para quedar en la bandeja sin mostrar el panel, sin administrador, y comprueba que quedó legible. Se desactiva aquí mismo y nunca se activa sola al arrancar; una entrada anterior del mismo ejecutable se actualiza sin cambiar si está activa.";
#[cfg(not(target_os = "linux"))]
const STARTUP_DETAIL_ES: &str = "Escribe solo la entrada de inicio de tu cuenta (HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\Capturador) con --background para quedar en la bandeja sin mostrar el panel, sin administrador, y comprueba que quedó legible. Se desactiva aquí mismo y nunca se activa sola al arrancar; una entrada anterior del mismo ejecutable se actualiza sin cambiar si está activa.";

#[cfg(target_os = "linux")]
const STARTUP_DETAIL_EN: &str = "Writes only your account's startup entry ($XDG_CONFIG_HOME/autostart/capturador.desktop, ~/.config/autostart by default) with --background so it stays in the tray without showing the panel, with no administrator rights, and verifies it is readable. It is disabled here and never enabled by itself at launch; a previous entry for the same executable is updated without changing whether it is enabled.";
#[cfg(not(target_os = "linux"))]
const STARTUP_DETAIL_EN: &str = "Writes only your account's startup entry (HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run\\Capturador) with --background so it stays in the tray without showing the panel, with no administrator rights, and verifies it is readable. It is disabled here and never enabled by itself at launch; a previous entry for the same executable is updated without changing whether it is enabled.";

/// Catálogo completo, **ordenado por clave** (orden de bytes). La búsqueda es
/// binaria: no desordenar al añadir entradas (una prueba lo comprueba).
pub const TEXTS: &[SettingText] = &[
    SettingText {
        key: "settings.a11y.disabled",
        label_es: "desactivado",
        label_en: "off",
        hint_es: "",
        hint_en: "",
        detail_es: "Estado anunciado al lector de pantalla cuando una opción está inactiva.",
        detail_en: "Announced to screen readers when an option is off.",
    },
    SettingText {
        key: "settings.a11y.enabled",
        label_es: "activado",
        label_en: "on",
        hint_es: "",
        hint_en: "",
        detail_es: "Estado anunciado al lector de pantalla cuando una opción está activa.",
        detail_en: "Announced to screen readers when an option is on.",
    },
    SettingText {
        key: "settings.a11y.section",
        label_es: "Apartado {name}",
        label_en: "Section {name}",
        hint_es: "",
        hint_en: "",
        detail_es: "Etiqueta de la barra lateral; se anuncia con el nombre del apartado.",
        detail_en: "Sidebar label; announced with the section name.",
    },
    SettingText {
        key: "settings.a11y.section_active",
        label_es: "Apartado {name}, activo",
        label_en: "Section {name}, active",
        hint_es: "",
        hint_en: "",
        detail_es: "Etiqueta de la barra lateral cuando el apartado es el visible.",
        detail_en: "Sidebar label when the section is the visible one.",
    },
    SettingText {
        key: "settings.a11y.unavailable",
        label_es: "no disponible",
        label_en: "unavailable",
        hint_es: "",
        hint_en: "",
        detail_es: "Estado anunciado cuando una acción no se puede usar todavía (por ejemplo, borrar sin vista previa).",
        detail_en: "Announced when an action cannot be used yet (for example, deleting without a preview).",
    },
    SettingText {
        key: "settings.appearance.theme",
        label_es: "Tema",
        label_en: "Theme",
        hint_es: "Sistema, claro u oscuro.",
        hint_en: "System, light or dark.",
        detail_es: "Sistema por defecto: sigue el tema de Windows. Se guarda el código estable (system, light o dark) y se resuelve al aplicar; un valor guardado no se migra.",
        detail_en: "System by default: follows the Windows theme. The stable code is stored (system, light or dark) and resolved when applied; a saved value is not migrated.",
    },
    SettingText {
        key: "settings.capture.fallback_custom",
        label_es: "Atajo alternativo",
        label_en: "Fallback shortcut",
        hint_es: "Se usa si Impr Pant no está disponible.",
        hint_en: "Used when Print Screen is unavailable.",
        detail_es: "Grabador de la alternativa. Se validan sintaxis, reservas y AltGr; si la combinación contiene Ctrl+Alt y escribe un carácter, se avisa antes de aceptarla.",
        detail_en: "Fallback recorder. Syntax, reserved chords and AltGr are validated; if the combination contains Ctrl+Alt and types a character, it warns before accepting it.",
    },
    SettingText {
        key: "settings.capture.shortcut",
        label_es: "Capturar",
        label_en: "Capture",
        hint_es: "Atajo principal de captura.",
        hint_en: "Main capture shortcut.",
        detail_es: "Atajo que dispara una captura de región. En Windows, Impr Pant usa un hilo propio; en Linux se registra con Rune (grab X11 o portal Wayland/KGlobalAccel en KDE). El resto de combinaciones usa el atajo global de la ventana.",
        detail_en: "Shortcut that starts a region capture. On Windows, Print Screen uses its own thread; on Linux it is registered through Rune (X11 grab, or the Wayland portal/KGlobalAccel on KDE). Other combinations use the window's global shortcut.",
    },
    SettingText {
        key: "settings.capture.warning",
        label_es: "Impr Pant sustituye Recortes",
        label_en: "Replaces Snipping Tool",
        hint_es: "Win+Mayús+S seguirá funcionando.",
        hint_en: "Win+Shift+S keeps working.",
        detail_es: "Con Impr Pant asignado a Capturador, Recortes de Windows deja de abrirse con esa tecla mientras Capturador esté abierto. Win+Mayús+S sigue funcionando. Windows puede pedir cerrar sesión y volver a entrar para aplicar el cambio.",
        detail_en: "With Print Screen assigned to Capturador, the Windows Snipping Tool stops opening with that key while Capturador is open. Win+Shift+S keeps working. Windows may ask you to sign out and back in for the change to apply.",
    },
    SettingText {
        key: "settings.general.autohide",
        label_es: "Ocultar al cambiar de app",
        label_en: "Hide when unfocused",
        hint_es: "Oculta el panel al cambiar de ventana.",
        hint_en: "Hides the panel when you switch windows.",
        detail_es: "Oculta el panel al perder el foco, nunca durante una captura o con los ajustes abiertos. No cierra la sesión ni el lote: la app sigue en la bandeja y se reabre desde allí.",
        detail_en: "Hides the panel on focus loss, never during a capture or while the settings are open. It does not end the session or the batch: the app keeps running in the tray and reopens from there.",
    },
    SettingText {
        key: "settings.general.capture_sound",
        label_es: "Sonido al capturar",
        label_en: "Sound on capture",
        hint_es: "Suena una vez por captura correcta.",
        hint_en: "Plays once per successful capture.",
        detail_es: "Reproduce un aviso sonoro breve al completar una captura; nunca si falla o se cancela. Una ráfaga suena una vez por captura (debounce de 400 ms), también en sesión. Activado por defecto; se puede apagar aquí.",
        detail_en: "Plays a short sound when a capture completes; never if it fails or is cancelled. A burst plays once per capture (400 ms debounce), also during a session. On by default; turn it off here.",
    },
    SettingText {
        key: "settings.general.hotkeys_state",
        label_es: "Estado de los atajos",
        label_en: "Shortcut status",
        hint_es: "Lo informa la app, no este panel.",
        hint_en: "Reported by the app, not this panel.",
        detail_es: "Resume qué atajos aceptó el escritorio (Windows o el portal de Wayland) y cuáles no quedaron activos o chocan con otra aplicación. El panel solo muestra ese estado; registrar y revertir es de la app.",
        detail_en: "Summarises which shortcuts the desktop accepted (Windows or the Wayland portal) and which did not become active or clash with another app. The panel only shows that state; registering and reverting is the app's job.",
    },
    SettingText {
        key: "settings.general.keep_hdr_original",
        label_es: "Guardar original HDR",
        label_en: "Keep HDR original",
        hint_es: "Añade un .jxr al PNG si la captura tiene brillo HDR.",
        hint_en: "Adds a .jxr to the PNG if the capture has HDR light.",
        detail_es: "El PNG se guarda, copia y pega siempre en SDR, con los colores de la pantalla. Con esta opción, una captura de un monitor HDR que tenga brillos o colores que no caben en SDR añade además un JPEG XR sin pérdida con el mismo nombre. Al guardar la captura se copian los dos. Usa más memoria y disco. La captura con scroll y las imágenes combinadas solo existen en SDR. Apagado por defecto.",
        detail_en: "The PNG is always saved, copied and pasted in SDR, with the colors on screen. With this option, a capture of an HDR monitor with light or color that does not fit in SDR also adds a lossless JPEG XR with the same name. Saving the capture copies both. It uses more memory and disk. Scrolling captures and combined images are SDR only. Off by default.",
    },
    SettingText {
        key: "settings.general.language",
        label_es: "Idioma",
        label_en: "Language",
        hint_es: "Cambia el idioma del panel.",
        hint_en: "Changes the panel language.",
        detail_es: "Español o inglés. Sin idioma guardado se usa el de la interfaz de Windows (español para es-*, inglés para el resto); un valor guardado se respeta. El cambio se aplica al instante y se guarda; las secciones aún sin traducir conservan el texto en español hasta completarse.",
        detail_en: "Spanish or English. With no saved language the Windows UI language is used (Spanish for es-*, English otherwise); a saved value is kept. The change applies instantly and is saved; sections not yet translated stay in Spanish until they are completed.",
    },
    SettingText {
        key: "settings.general.reset",
        label_es: "Restablecer valores",
        label_en: "Reset settings",
        hint_es: "Vuelve a los valores originales.",
        hint_en: "Restores the original defaults.",
        detail_es: "Devuelve tema del sistema, español, atajos de fábrica y el sonido al capturar activado. No borra capturas, archivos, historial ni preferencias de Windows. Pide una segunda pulsación para confirmar.",
        detail_en: "Returns the system theme, Spanish, factory shortcuts and capture sound on. It does not delete captures, files, history or Windows preferences. It asks for a second press to confirm.",
    },
    SettingText {
        key: "settings.general.reset_confirm",
        label_es: "Confirmar restablecer",
        label_en: "Confirm reset",
        hint_es: "Otra pulsación aplica el cambio.",
        hint_en: "One more press applies it.",
        detail_es: "Segunda pulsación: aplica el restablecimiento. Esc o cambiar de apartado lo cancela sin tocar nada.",
        detail_en: "Second press: applies the reset. Esc or switching sections cancels it without changing anything.",
    },
    SettingText {
        key: "settings.general.startup",
        label_es: STARTUP_LABEL_ES,
        label_en: STARTUP_LABEL_EN,
        hint_es: STARTUP_HINT_ES,
        hint_en: STARTUP_HINT_EN,
        detail_es: STARTUP_DETAIL_ES,
        detail_en: STARTUP_DETAIL_EN,
    },
    SettingText {
        key: "settings.history.confirm",
        label_es: "Confirmar borrado",
        label_en: "Confirm deletion",
        hint_es: "Borra solo lo previsualizado.",
        hint_en: "Deletes only the preview.",
        detail_es: "Borra únicamente las candidatas de la vista previa pendiente, con creación exclusiva y sin seguir enlaces. Sin vista previa no hace nada.",
        detail_en: "Deletes only the candidates from the pending preview, with exclusive creation and without following links. With no preview it does nothing.",
    },
    SettingText {
        key: "settings.history.keep_latest",
        label_es: "Proteger las más recientes",
        label_en: "Protect newest captures",
        hint_es: "Las N más nuevas no se borran.",
        hint_en: "The newest N are never deleted.",
        detail_es: "Se conservan las N copias más recientes aunque superen los demás límites. «Ninguna» desactiva esta protección.",
        detail_en: "The newest N copies are kept even if they exceed the other limits. “None” turns this protection off.",
    },
    SettingText {
        key: "settings.history.max_age",
        label_es: "Conservar durante",
        label_en: "Keep for",
        hint_es: "Solo afecta a futuras limpiezas.",
        hint_en: "Only affects future cleanups.",
        detail_es: "Límite en días para la retención. Guardar la retención no borra nada: solo la vista previa y su confirmación actúan.",
        detail_en: "Retention limit in days. Saving the retention deletes nothing: only the preview and its confirmation act.",
    },
    SettingText {
        key: "settings.history.max_entries",
        label_es: "Máximo de capturas",
        label_en: "Maximum captures",
        hint_es: "Cuenta solo copias gestionadas.",
        hint_en: "Counts managed copies only.",
        detail_es: "Tope de copias del historial. Nunca cuenta archivos ajenos, importados ni activos.",
        detail_en: "Cap on history copies. Foreign, imported and active files are never counted.",
    },
    SettingText {
        key: "settings.history.max_size",
        label_es: "Espacio máximo",
        label_en: "Space limit",
        hint_es: "Se comprueba al limpiar, no siempre.",
        hint_en: "Checked at cleanup, not always.",
        detail_es: "Límite de tamaño total en MB. Se evalúa en la vista previa de limpieza, no en segundo plano.",
        detail_en: "Total size limit in MB. It is evaluated in the cleanup preview, not in the background.",
    },
    SettingText {
        key: "settings.history.open_folder",
        label_es: "Carpeta del historial",
        label_en: "History folder",
        hint_es: "Ver las copias guardadas.",
        hint_en: "View saved copies.",
        detail_es: "Abre la carpeta del historial local en el gestor de archivos.",
        detail_en: "Open the local history folder in your file manager.",
    },
    SettingText {
        key: "settings.history.preview",
        label_es: "Revisar limpieza",
        label_en: "Review cleanup",
        hint_es: "No borra: calcula qué saldría.",
        hint_en: "No deletion: shows what would go.",
        detail_es: "Calcula qué copias seleccionadas se liberarían con la retención actual. No borra nada hasta que confirmes.",
        detail_en: "Computes which selected copies the current retention would release. Nothing is deleted until you confirm.",
    },
    SettingText {
        key: "settings.history.refresh",
        label_es: "Actualizar historial",
        label_en: "Refresh history",
        hint_es: "Vuelve a leer las copias.",
        hint_en: "Reads the copies again.",
        detail_es: "Relee la lista de copias gestionadas y su estado. No borra ni modifica nada.",
        detail_en: "Re-reads the list of managed copies and their state. It deletes and modifies nothing.",
    },
    SettingText {
        key: "settings.hotkeys.capture",
        label_es: "Capturar",
        label_en: "Capture",
        hint_es: "Sustituye el lote por la captura nueva.",
        hint_en: "Replaces the batch with the new capture.",
        detail_es: "Atajo principal; por defecto Impr Pant. Abre la selección de recuadro sobre el escritorio congelado.",
        detail_en: "Main shortcut; Print Screen by default. It opens region selection over the frozen desktop.",
    },
    SettingText {
        key: "settings.hotkeys.capturing",
        label_es: "Pulsa una combinación",
        label_en: "Press the shortcut keys",
        hint_es: "Esc cancela el cambio.",
        hint_en: "Esc cancels the change.",
        detail_es: "Modificadores y una tecla; valen letras, F1-F24 e Impr Pant. Los modificadores solos y las teclas multimedia no sirven.",
        detail_en: "Modifiers plus one key; letters, F1-F24 and Print Screen work. Lone modifiers and media keys do not.",
    },
    SettingText {
        key: "settings.hotkeys.save_batch",
        label_es: "Guardar captura o lote",
        label_en: "Save capture or batch",
        hint_es: "Guarda desde cualquier aplicación.",
        hint_en: "Saves from any application.",
        detail_es: "Abre el diálogo de guardado del lote actual sin salir de la aplicación en la que estés.",
        detail_en: "Opens the save dialog for the current batch without leaving the app you are in.",
    },
    SettingText {
        key: "settings.hotkeys.session_finish",
        label_es: "Finalizar sesión",
        label_en: "End session",
        hint_es: "Cierra la sesión si está activa.",
        hint_en: "Closes the session if it is active.",
        detail_es: "Termina la sesión de capturas sin borrar el lote ni el portapapeles. Sin sesión activa no hace nada.",
        detail_en: "Ends the capture session without clearing the batch or the clipboard. With no session it does nothing.",
    },
    SettingText {
        key: "settings.hotkeys.session_toggle",
        label_es: "Iniciar o capturar en sesión",
        label_en: "Start or capture in session",
        hint_es: "Inicia la sesión o captura si ya está activa.",
        hint_en: "Starts the session or captures if it is active.",
        detail_es: "Sin sesión la inicia y hace la primera captura; con sesión activa captura y añade al lote. No la finaliza: para eso está «Finalizar sesión».",
        detail_en: "With no session it starts one and takes the first capture; with an active session it captures and adds to the batch. It does not end it: use «End session».",
    },
    SettingText {
        key: "settings.notice.app_rejected",
        label_es: "Cambio revertido por la app",
        label_en: "The app reverted the change",
        hint_es: "Se conserva el valor anterior.",
        hint_en: "The previous value is kept.",
        detail_es: "El anfitrión no pudo aplicar o guardar el cambio (por ejemplo, Windows rechazó el atajo). El panel vuelve al último valor confirmado.",
        detail_en: "The host could not apply or save the change (for example, Windows rejected the shortcut). The panel returns to the last confirmed value.",
    },
    SettingText {
        key: "settings.notice.capture_cancelled",
        label_es: "Cambio de atajo cancelado.",
        label_en: "Shortcut change cancelled.",
        hint_es: "Se conserva el atajo anterior.",
        hint_en: "The previous shortcut is kept.",
        detail_es: "Esc o perder el foco cancela la espera de combinación sin modificar el atajo.",
        detail_en: "Esc or losing focus cancels waiting for a combination without changing the shortcut.",
    },
    SettingText {
        key: "settings.notice.capture_prompt",
        label_es: "Pulsa la combinación",
        label_en: "Press the keys",
        hint_es: "Esc cancela el cambio.",
        hint_en: "Esc cancels the change.",
        detail_es: "Se está esperando la nueva combinación para el atajo elegido; al pulsarla se envía a la app para registrarla.",
        detail_en: "Waiting for the new combination for the chosen shortcut; when pressed it is sent to the app for registration.",
    },
    SettingText {
        key: "settings.notice.hotkey_empty",
        label_es: "Atajo vacío no válido",
        label_en: "Shortcut cannot be empty",
        hint_es: "Se conserva el atajo anterior.",
        hint_en: "The previous shortcut is kept.",
        detail_es: "Un atajo no puede quedar en blanco; el panel rechaza el cambio sin emitir nada.",
        detail_en: "A shortcut cannot be blank; the panel rejects the change without emitting anything.",
    },
    SettingText {
        key: "settings.notice.key_unusable",
        label_es: "Tecla no válida como atajo",
        label_en: "That key is not a shortcut",
        hint_es: "Prueba una letra, F1-F24 o Impr Pant.",
        hint_en: "Try a letter, F1-F24 or Print Screen.",
        detail_es: "Modificadores solos y teclas multimedia no se pueden registrar como atajo. Se conserva la combinación anterior.",
        detail_en: "Lone modifiers and media keys cannot be registered as a shortcut. The previous combination is kept.",
    },
    SettingText {
        key: "settings.notice.reset_armed",
        label_es: "Pulsa otra vez para aplicar",
        label_en: "Press again to apply",
        hint_es: "Esc cancela el restablecimiento.",
        hint_en: "Esc cancels the reset.",
        detail_es: "Restablece tema del sistema, español y atajos de fábrica. La primera pulsación solo arma la confirmación.",
        detail_en: "Resets the system theme, Spanish and factory shortcuts. The first press only arms the confirmation.",
    },
    SettingText {
        key: "settings.notice.reset_cancelled",
        label_es: "Restablecimiento cancelado.",
        label_en: "Reset cancelled.",
        hint_es: "No se ha cambiado nada.",
        hint_en: "Nothing was changed.",
        detail_es: "Esc o cambiar de apartado desarma la confirmación sin tocar preferencias.",
        detail_en: "Esc or switching sections disarms the confirmation without touching preferences.",
    },
    SettingText {
        key: "settings.notice.reset_done",
        label_es: "Valores restablecidos",
        label_en: "Defaults restored",
        hint_es: "Tema del sistema, español y atajos originales.",
        hint_en: "System theme, Spanish and original shortcuts.",
        detail_es: "Se aplicaron los valores de fábrica. Capturas, archivos e historial no se han tocado.",
        detail_en: "Factory values were applied. Captures, files and history were not touched.",
    },
    SettingText {
        key: "settings.printscreen.action.cancel",
        label_es: "Cancelar",
        label_en: "Cancel",
        hint_es: "Cierra la confirmación.",
        hint_en: "Closes the confirmation.",
        detail_es: "Desarma la confirmación pendiente sin cambiar ningún ajuste de Windows ni de preferencias.",
        detail_en: "Disarms the pending confirmation without changing any Windows setting or preference.",
    },
    SettingText {
        key: "settings.printscreen.action.check",
        label_es: "Comprobar entrega",
        label_en: "Check delivery",
        hint_es: "Espera la tecla 15 s.",
        hint_en: "Waits 15 s for the key.",
        detail_es: "Arma la comprobación de entrega: pide pulsar Impr Pant y espera 15 s. Que Windows acepte el registro no significa que la tecla llegue a Capturador.",
        detail_en: "Arms the delivery check: asks you to press Print Screen and waits 15 s. Windows accepting the registration does not mean the key reaches Capturador.",
    },
    SettingText {
        key: "settings.printscreen.action.choose_other",
        label_es: "Elegir otro atajo",
        label_en: "Choose another shortcut",
        hint_es: "Usa la alternativa de captura.",
        hint_en: "Uses the capture fallback.",
        detail_es: "Cambia el atajo de captura a la alternativa y libera Impr Pant si Capturador la había tomado. Se usa cuando la política del equipo bloquea la tecla o el registro está ocupado.",
        detail_en: "Changes the capture shortcut to the fallback and releases Print Screen if Capturador had taken it. Used when the machine policy blocks the key or its registration is taken.",
    },
    SettingText {
        key: "settings.printscreen.action.confirm",
        label_es: "Confirmar",
        label_en: "Confirm",
        hint_es: "Segunda pulsación.",
        hint_en: "Second press.",
        detail_es: "La primera pulsación solo arma; la segunda aplica el cambio. Esc o Cancelar lo desarman.",
        detail_en: "The first press only arms; the second applies the change. Esc or Cancel disarms it.",
    },
    SettingText {
        key: "settings.printscreen.action.discard",
        label_es: "Descartar respaldo",
        label_en: "Discard backup",
        hint_es: "No restaura nada.",
        hint_en: "Restores nothing.",
        detail_es: "Borra el respaldo sin devolver el valor anterior. Es destructivo: úsalo solo si el respaldo está incompleto o si otro cambió el ajuste y no quieres restaurarlo. Pide confirmación.",
        detail_en: "Deletes the backup without returning the previous value. It is destructive: use it only if the backup is incomplete or someone else changed the setting and you do not want to restore it. It asks for confirmation.",
    },
    SettingText {
        key: "settings.printscreen.action.restore",
        label_es: "Restaurar ajuste",
        label_en: "Restore setting",
        hint_es: "Solo si el valor sigue siendo el escrito.",
        hint_en: "Only if the value is still the written one.",
        detail_es: "Devuelve el valor anterior solo si el actual sigue siendo exactamente el que escribió Capturador. Si cambió, no se toca: se avisa y se ofrece volver a tomar o descartar. Pide confirmación.",
        detail_en: "Returns the previous value only if the current one is still exactly what Capturador wrote. If it changed, nothing is touched: it warns and offers to take it again or discard. It asks for confirmation.",
    },
    SettingText {
        key: "settings.printscreen.action.retake",
        label_es: "Volver a tomar",
        label_en: "Take again",
        hint_es: "Actualiza el valor previo al actual.",
        hint_en: "Updates the previous value to the current one.",
        detail_es: "Descarta el respaldo viejo y vuelve a tomar Impr Pant: el valor actual pasa a ser el nuevo previo. Úsalo si tú cambiaste el ajuste en Windows y quieres que Capturador lo gestione.",
        detail_en: "Discards the old backup and takes Print Screen again: the current value becomes the new previous one. Use it if you changed the setting in Windows and want Capturador to manage it.",
    },
    SettingText {
        key: "settings.printscreen.action.retry",
        label_es: "Reintentar",
        label_en: "Retry",
        hint_es: "Vuelve a leer o a esperar la tecla.",
        hint_en: "Reads again or waits for the key.",
        detail_es: "Repite la lectura del ajuste si falló, o rearma la comprobación de entrega si se agotaron los 15 s. No escribe nada por sí solo.",
        detail_en: "Repeats the setting read if it failed, or re-arms the delivery check if the 15 s ran out. It writes nothing by itself.",
    },
    SettingText {
        key: "settings.printscreen.action.take",
        label_es: "Usar Capturador",
        label_en: "Use Capturador",
        hint_es: "Pide confirmación y guarda el previo.",
        hint_en: "Asks for confirmation and saves the previous value.",
        detail_es: "Toma Impr Pant para Capturador: guarda el valor actual en un respaldo, escribe 0 y relee para verificarlo. Solo se escribe el ajuste de tu cuenta. Windows puede pedir cerrar sesión.",
        detail_en: "Takes Print Screen for Capturador: saves the current value in a backup, writes 0 and reads it back to verify. Only your account setting is written. Windows may ask you to sign out.",
    },
    SettingText {
        key: "settings.printscreen.altgr",
        label_es: "AltGr: escribe {char}",
        label_en: "AltGr types {char}",
        hint_es: "Ctrl+Alt equivale a AltGr.",
        hint_en: "Ctrl+Alt equals AltGr.",
        detail_es: "«{chord}» escribe «{char}» en tu distribución (AltGr = Ctrl+Alt); mientras esté registrado no podrás escribir ese carácter. Elige otra combinación o confirma si de verdad la quieres.",
        detail_en: "«{chord}» types «{char}» in your layout (AltGr = Ctrl+Alt); while it is registered you will not be able to type that character. Choose another combination or confirm if you really want it.",
    },
    SettingText {
        key: "settings.printscreen.backup",
        label_es: "Respaldo",
        label_en: "Backup",
        hint_es: "Valor previo guardado.",
        hint_en: "Saved previous value.",
        detail_es: "Valor que tenía el ajuste antes de que Capturador lo cambiara y quién creó el respaldo. El respaldo canónico vive fuera de la carpeta de datos para sobrevivir a su borrado.",
        detail_en: "Value the setting had before Capturador changed it and who created the backup. The canonical backup lives outside the data folder so it survives its deletion.",
    },
    SettingText {
        key: "settings.printscreen.backup.absent",
        label_es: "No existía antes",
        label_en: "Did not exist",
        hint_es: "Restaurar borrará el valor.",
        hint_en: "Restoring deletes the value.",
        detail_es: "El ajuste no existía antes del cambio: restaurar consiste en borrar el valor, no en escribir un número inventado.",
        detail_en: "The setting did not exist before the change: restoring means deleting the value, not writing an invented number.",
    },
    SettingText {
        key: "settings.printscreen.backup.incomplete",
        label_es: "Respaldo incompleto",
        label_en: "Incomplete backup",
        hint_es: "No se revierte a ciegas.",
        hint_en: "Nothing is reverted blindly.",
        detail_es: "El respaldo dice que había un valor previo pero no lo guarda. No se adivina: se puede descartar el respaldo o volver a tomar con el valor actual.",
        detail_en: "The backup says there was a previous value but does not store it. Nothing is guessed: you can discard the backup or take it again with the current value.",
    },
    SettingText {
        key: "settings.printscreen.backup.none",
        label_es: "Sin respaldo",
        label_en: "No backup",
        hint_es: "No hay cambio que restaurar.",
        hint_en: "There is no change to restore.",
        detail_es: "Capturador no tiene un cambio pendiente de Impr Pant. Un valor 0 sin respaldo no se reclama: pudo ponerlo el usuario u otra aplicación.",
        detail_en: "Capturador has no pending Print Screen change. A 0 value with no backup is not claimed: the user or another app may have set it.",
    },
    SettingText {
        key: "settings.printscreen.backup.present",
        label_es: "Valor anterior: {value}",
        label_en: "Previous value: {value}",
        hint_es: "",
        hint_en: "",
        detail_es: "Valor exacto que tenía el ajuste antes del cambio. Restaurar lo devuelve tal cual (nunca inventa un 1 ni un 0).",
        detail_en: "Exact value the setting had before the change. Restoring returns it as is (it never invents a 1 or a 0).",
    },
    SettingText {
        key: "settings.printscreen.delivery",
        label_es: "Entrega",
        label_en: "Delivery",
        hint_es: "La tecla no se da por hecha.",
        hint_en: "The key is not taken for granted.",
        detail_es: "Que Windows acepte el registro del atajo no prueba que la tecla llegue a Capturador. La entrega solo se verifica cuando Impr Pant dispara de verdad el atajo de captura.",
        detail_en: "Windows accepting the shortcut registration does not prove the key reaches Capturador. Delivery is only verified when Print Screen actually triggers the capture shortcut.",
    },
    SettingText {
        key: "settings.printscreen.delivery.not_applicable",
        label_es: "El atajo no es Impr Pant",
        label_en: "Shortcut is not Print Screen",
        hint_es: "",
        hint_en: "",
        detail_es: "La entrega de Impr Pant no aplica mientras el atajo de captura sea otra combinación.",
        detail_en: "Print Screen delivery does not apply while the capture shortcut is another combination.",
    },
    SettingText {
        key: "settings.printscreen.delivery.press",
        label_es: "Esperando la tecla 15 s",
        label_en: "Waiting for the key 15 s",
        hint_es: "",
        hint_en: "",
        detail_es: "Comprobación armada: pulsa Impr Pant ahora. Si la tecla no llega en 15 s se dirá que la entrega no está verificada, no que funcione.",
        detail_en: "Check armed: press Print Screen now. If the key does not arrive in 15 s it will say delivery is not verified, not that it works.",
    },
    SettingText {
        key: "settings.printscreen.delivery.timeout",
        label_es: "No verificada en 15 s",
        label_en: "Not verified in 15 s",
        hint_es: "Prueba otra combinación.",
        hint_en: "Try another combination.",
        detail_es: "El registro puede ser correcto pero la tecla no llegó. Si Impr Pant sigue abriendo Recortes, restaura el ajuste o elige otro atajo; también puede hacer falta cerrar sesión.",
        detail_en: "Registration may be correct but the key did not arrive. If Print Screen still opens Snipping Tool, restore the setting or choose another shortcut; signing out may also be needed.",
    },
    SettingText {
        key: "settings.printscreen.delivery.unregistered",
        label_es: "Atajo no registrado",
        label_en: "Shortcut not registered",
        hint_es: "Elige otro atajo.",
        hint_en: "Choose another shortcut.",
        detail_es: "Windows rechazó el registro (por ejemplo, porque otra aplicación ya usa la combinación). Elige otra combinación; la alternativa de captura sigue disponible.",
        detail_en: "Windows refused the registration (for example, because another app already uses the combination). Choose another one; the capture fallback stays available.",
    },
    SettingText {
        key: "settings.printscreen.delivery.unverified",
        label_es: "Aceptado; sin verificar",
        label_en: "Accepted; unverified",
        hint_es: "",
        hint_en: "",
        detail_es: "El atajo está registrado pero aún no se ha comprobado que la tecla llegue. Usa «Comprobar entrega» y pulsa Impr Pant.",
        detail_en: "The shortcut is registered but the key has not been checked yet. Use «Check delivery» and press Print Screen.",
    },
    SettingText {
        key: "settings.printscreen.delivery.verified",
        label_es: "Entrega verificada",
        label_en: "Delivery verified",
        hint_es: "",
        hint_en: "",
        detail_es: "La tecla llegó a Capturador: el atajo de captura se disparó durante la comprobación.",
        detail_en: "The key reached Capturador: the capture shortcut fired during the check.",
    },
    SettingText {
        key: "settings.printscreen.mismatch",
        label_es: "Cambiado por otro",
        label_en: "Changed by another",
        hint_es: "No se restaura para no pisar.",
        hint_en: "Not restored so as not to overwrite.",
        detail_es: "El ajuste actual ({current}) no es el que escribió Capturador ({written}). No se restaurará automáticamente para no pisar un cambio tuyo. Puedes cambiarlo en Configuración de Windows, volver a tomar o descartar el respaldo.",
        detail_en: "The current setting ({current}) is not what Capturador wrote ({written}). It will not be restored automatically, so as not to overwrite your change. You can change it in Windows Settings, take it again or discard the backup.",
    },
    SettingText {
        key: "settings.printscreen.note",
        label_es: "Cierre de sesión pendiente",
        label_en: "Sign-out pending",
        hint_es: "Windows puede pedirlo.",
        hint_en: "Windows may ask for it.",
        detail_es: "La escritura y la relectura son inmediatas, pero Windows puede seguir usando la tecla hasta que cierres sesión y vuelvas a entrar (o reinicies).",
        detail_en: "The write and read-back are immediate, but Windows may keep using the key until you sign out and back in (or restart).",
    },
    SettingText {
        key: "settings.printscreen.origin.app",
        label_es: "de Capturador",
        label_en: "from Capturador",
        hint_es: "",
        hint_en: "",
        detail_es: "El respaldo lo creó la propia app al tomar Impr Pant desde Ajustes o al reconciliar al arrancar.",
        detail_en: "The backup was created by the app itself when taking Print Screen from Settings or while reconciling at startup.",
    },
    SettingText {
        key: "settings.printscreen.origin.installer",
        label_es: "del instalador",
        label_en: "from the installer",
        hint_es: "",
        hint_en: "",
        detail_es: "El respaldo lo creó el instalador cuando elegiste la tarea de Impr Pant.",
        detail_en: "The backup was created by the installer when you chose the Print Screen task.",
    },
    SettingText {
        key: "settings.printscreen.origin.legacy_installer",
        label_es: "del instalador antiguo",
        label_en: "from the old installer",
        hint_es: "",
        hint_en: "",
        detail_es: "El respaldo se migró desde la clave antigua del instalador; se conserva el valor previo original.",
        detail_en: "The backup was migrated from the installer's old key; the original previous value is kept.",
    },
    SettingText {
        key: "settings.printscreen.origin.legacy_preferences",
        label_es: "de preferencias antiguas",
        label_en: "from an old mirror",
        hint_es: "",
        hint_en: "",
        detail_es: "El respaldo se migró desde los campos antiguos del espejo de preferencias al registro canónico.",
        detail_en: "The backup was migrated from the old preference mirror fields to the canonical record.",
    },
    SettingText {
        key: "settings.printscreen.origin.unknown",
        label_es: "origen desconocido",
        label_en: "unknown origin",
        hint_es: "",
        hint_en: "",
        detail_es: "No consta quién creó el respaldo. El origen es informativo y nunca decide si se restaura: eso depende solo de que el valor actual siga siendo el escrito.",
        detail_en: "It is not known who created the backup. The origin is informative and never decides whether to restore: that depends only on the current value still being the written one.",
    },
    SettingText {
        key: "settings.printscreen.state",
        label_es: "Estado",
        label_en: "Status",
        hint_es: "Quién abre Impr Pant.",
        hint_en: "Who opens Print Screen.",
        detail_es: "Valor actual del ajuste de tu cuenta: si Impr Pant abre Recortes, si está disponible para Capturador o si no existe. La política de equipo se informa aparte.",
        detail_en: "Current value of your account setting: whether Print Screen opens Snipping Tool, is available to Capturador or does not exist. The machine policy is reported separately.",
    },
    SettingText {
        key: "settings.printscreen.status.blocked",
        label_es: "Bloqueado por política",
        label_en: "Blocked by policy",
        hint_es: "Usa otro atajo.",
        hint_en: "Use another shortcut.",
        detail_es: "La política de equipo MakePrintScreenKeyYieldable = 0 hace que Windows retenga Impr Pant: ninguna aplicación puede interceptarla. Capturador no cambia políticas de equipo; la alternativa de captura sigue disponible.",
        detail_en: "The MakePrintScreenKeyYieldable = 0 machine policy makes Windows retain Print Screen: no application can intercept it. Capturador does not change machine policies; the capture fallback stays available.",
    },
    SettingText {
        key: "settings.printscreen.status.capturador",
        label_es: "Impr Pant es de Capturador",
        label_en: "Print Screen: Capturador",
        hint_es: "",
        hint_en: "",
        detail_es: "El valor leído es 0: Windows deja Impr Pant a las aplicaciones. Si no hay respaldo, Capturador no lo cambió y no lo reclama.",
        detail_en: "The read value is 0: Windows leaves Print Screen to applications. With no backup, Capturador did not change it and does not claim it.",
    },
    SettingText {
        key: "settings.printscreen.status.occupied",
        label_es: "Atajo ocupado",
        label_en: "Shortcut taken",
        hint_es: "Otra aplicación lo usa.",
        hint_en: "Another app uses it.",
        detail_es: "Windows rechazó el registro con error 1409: otra aplicación ya usa esa combinación. Elige otra; la anterior sigue activa.",
        detail_en: "Windows refused the registration with error 1409: another app already uses that combination. Choose another one; the previous one stays active.",
    },
    SettingText {
        key: "settings.printscreen.status.snipping",
        label_es: "Impr Pant abre Recortes",
        label_en: "Print Screen: Snipping",
        hint_es: "",
        hint_en: "",
        detail_es: "El valor leído es distinto de 0: Windows entrega Impr Pant a Recortes. Se puede tomar para Capturador con confirmación.",
        detail_en: "The read value is not 0: Windows gives Print Screen to Snipping Tool. It can be taken for Capturador with confirmation.",
    },
    SettingText {
        key: "settings.printscreen.status.undefined",
        label_es: "Sin definir: usa Recortes",
        label_en: "Undefined: uses Snipping",
        hint_es: "",
        hint_en: "",
        detail_es: "El valor no existe: regirá el valor por defecto de Windows, que en Windows 11 abre Recortes. Fijarlo en 0 con «Usar Capturador» es una recomendación, no la corrección de un valor medido.",
        detail_en: "The value does not exist: the Windows default applies, which on Windows 11 opens Snipping Tool. Setting it to 0 with «Use Capturador» is a recommendation, not the correction of a measured value.",
    },
    SettingText {
        key: "settings.printscreen.status.unknown",
        label_es: "Sin consultar",
        label_en: "Not checked",
        hint_es: "",
        hint_en: "",
        detail_es: "El anfitrión aún no informó del ajuste de Impr Pant. La vista no lo calcula ni lee el registro por su cuenta.",
        detail_en: "The host has not reported the Print Screen setting yet. The view does not compute it or read the registry on its own.",
    },
    SettingText {
        key: "settings.printscreen.status.unreadable",
        label_es: "No se pudo leer",
        label_en: "Could not be read",
        hint_es: "Reintenta la lectura.",
        hint_en: "Retry the read.",
        detail_es: "La consulta del ajuste falló (acceso denegado, clave bloqueada, tipo inesperado). No se escribe nada: se puede reintentar.",
        detail_en: "Reading the setting failed (access denied, locked key, unexpected type). Nothing is written: you can retry.",
    },
    SettingText {
        key: "settings.retention.never",
        label_es: "Sin límite",
        label_en: "No limit",
        hint_es: "",
        hint_en: "",
        detail_es: "Sin límite de edad: no se libera ninguna copia por antigüedad.",
        detail_en: "No age limit: no copy is released for being old.",
    },
    SettingText {
        key: "settings.retention.no_limit",
        label_es: "Sin límite",
        label_en: "No limit",
        hint_es: "",
        hint_en: "",
        detail_es: "Ese límite no se aplica; los demás siguen vigentes.",
        detail_en: "That limit does not apply; the others still do.",
    },
    SettingText {
        key: "settings.retention.not_forced",
        label_es: "Ninguna",
        label_en: "None",
        hint_es: "",
        hint_en: "",
        detail_es: "No se reserva un mínimo de copias recientes; los límites pueden liberarlas todas.",
        detail_en: "No minimum of recent copies is reserved; the limits may release all of them.",
    },
    SettingText {
        key: "settings.section.captures",
        label_es: "Atajos de teclado",
        label_en: "Keyboard shortcuts",
        hint_es: "Atajos de captura.",
        hint_en: "Capture shortcuts.",
        detail_es: "Aquí se asignan los atajos de teclado de captura. La captura se lanza desde el panel o con un atajo; el arranque no toma Impr Pant: la toma se pide desde Ajustes con confirmación y, si no se aprueba, se usa el atajo alternativo. El cambio se puede restaurar desde Ajustes o desde Configuración de Windows.",
        detail_en: "Here you assign the capture keyboard shortcuts. Captures are started from the panel or a shortcut; startup does not take Print Screen: taking it is requested from Settings with confirmation and, if not approved, the alternate shortcut is used. The change can be restored from Settings or from Windows Settings.",
    },
    SettingText {
        key: "settings.section.files",
        label_es: "Archivos e historial",
        label_en: "Files and history",
        hint_es: "Retención, copias e historial.",
        hint_en: "Retention, copies and history.",
        detail_es: "Ajustes, historial y copias gestionadas viven en tu carpeta local; nada sale del equipo.",
        detail_en: "Settings, history and managed copies live in your local folder; nothing leaves the machine.",
    },
    SettingText {
        key: "settings.section.general",
        label_es: "General",
        label_en: "General",
        hint_es: "Idioma, inicio y valores predeterminados.",
        hint_en: "Language, startup and defaults.",
        detail_es: "Reúne idioma, inicio automático, ocultado automático, estado de los atajos y el restablecimiento. El panel no escribe nada: emite acciones a la app, que confirma o revierte.",
        detail_en: "Groups language, startup, auto-hide, shortcut status and reset. The panel writes nothing: it emits actions to the app, which confirms or reverts.",
    },
    SettingText {
        key: "settings.status.hotkey_conflict",
        label_es: "Atajo en uso",
        label_en: "Shortcut in use",
        hint_es: "Cambia uno de los atajos repetidos.",
        hint_en: "Change one of the repeated shortcuts.",
        detail_es: "Dos acciones usan la misma combinación: Windows solo puede registrar una. El panel avisa y la app conserva el atajo anterior.",
        detail_en: "Two actions use the same combination: Windows can register only one. The panel warns and the app keeps the previous shortcut.",
    },
    SettingText {
        key: "settings.status.hotkey_pending",
        label_es: "Pendiente de la app",
        label_en: "Waiting for the app",
        hint_es: "",
        hint_en: "",
        detail_es: "La app aún no ha informado del estado del atajo. El panel no lo calcula por su cuenta.",
        detail_en: "The app has not reported the shortcut state yet. The panel does not compute it on its own.",
    },
    SettingText {
        key: "settings.status.hotkey_rejected",
        label_es: "Atajo no aplicado",
        label_en: "Shortcut not applied",
        hint_es: "Se conserva el anterior.",
        hint_en: "The previous one is kept.",
        detail_es: "Windows rechazó la combinación, normalmente porque otra aplicación la usa. El panel vuelve al último valor confirmado.",
        detail_en: "Windows rejected the combination, usually because another app uses it. The panel returns to the last confirmed value.",
    },
    SettingText {
        key: "settings.status.hotkey_unassigned",
        label_es: "Sin asignar",
        label_en: "Unassigned",
        hint_es: "",
        hint_en: "",
        detail_es: "El atajo está vacío. Asigna una combinación para poder usarlo.",
        detail_en: "The shortcut is empty. Assign a combination to use it.",
    },
    SettingText {
        key: "settings.status.off",
        label_es: "Desactivado",
        label_en: "Off",
        hint_es: "",
        hint_en: "",
        detail_es: "La función está apagada y no se ejecuta.",
        detail_en: "The feature is off and does not run.",
    },
    SettingText {
        key: "settings.window.local",
        label_es: "Local · sin telemetría",
        label_en: "Local · no telemetry",
        hint_es: "",
        hint_en: "",
        detail_es: "Indicador del pie lateral: la app no envía datos a ningún servicio.",
        detail_en: "Sidebar footer note: the app sends no data to any service.",
    },
    SettingText {
        key: "settings.window.title",
        label_es: "Ajustes",
        label_en: "Settings",
        hint_es: "",
        hint_en: "",
        detail_es: "Título de la ventana de configuración.",
        detail_en: "Title of the settings window.",
    },
    SettingText {
        key: "settings.window.version",
        label_es: "Versión",
        label_en: "Version",
        hint_es: "",
        hint_en: "",
        detail_es: "Etiqueta de la versión instalada; el número lo añade la vista.",
        detail_en: "Installed version label; the view appends the number.",
    },
];

/// Entrada del catálogo para `key`, si existe.
pub fn get(key: &str) -> Option<&'static SettingText> {
    TEXTS
        .binary_search_by(|text| text.key.cmp(key))
        .ok()
        .map(|index| &TEXTS[index])
}

/// Catálogo completo. Alias de [`TEXTS`] para que el llamador no dependa del
/// nombre de la constante.
pub fn all() -> &'static [SettingText] {
    TEXTS
}

/// Etiqueta del idioma pedido; si la clave no existe, devuelve la clave.
///
/// Nunca entra en pánico ni asigna. Las claves son literales para que el
/// fallback sea `&'static str` sin filtrar memoria.
pub fn label(key: &'static str, lang: Lang) -> &'static str {
    match get(key) {
        Some(text) => text.label(lang),
        None => key,
    }
}

/// Como [`label`], pero acepta una clave de cualquier vida (por ejemplo, una
/// construida en tiempo de ejecución). Si falta, devuelve `key` tal cual.
pub fn label_or_key<'a>(key: &'a str, lang: Lang) -> &'a str {
    match get(key) {
        Some(text) => text.label(lang),
        None => key,
    }
}

/// Pista opcional del idioma pedido. `None` si la clave no existe o la
/// entrada no tiene pista.
pub fn hint(key: &str, lang: Lang) -> Option<&'static str> {
    get(key).and_then(|text| text.hint(lang))
}

/// Detalle técnico del idioma pedido. `None` solo si la clave no existe.
pub fn detail(key: &str, lang: Lang) -> Option<&'static str> {
    get(key).map(|text| text.detail(lang))
}

/// `true` si la clave está en el catálogo. No depende del idioma.
pub fn has_key(key: &str) -> bool {
    get(key).is_some()
}

/// Claves del catálogo en orden. Útil para auditorías y pruebas.
pub fn keys() -> impl Iterator<Item = &'static str> {
    TEXTS.iter().map(|text| text.key)
}

// ---------------------------------------------------------------------------
// Pruebas (puras: sin escritorio, sin archivos y sin tocar el registro)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Claves inventariadas de src/settings.rs (filas, apartados, opciones,
    /// estados y avisos). Si una desaparece del catálogo, esta prueba falla.
    const INVENTORY: &[&str] = &[
        "settings.a11y.disabled",
        "settings.a11y.enabled",
        "settings.a11y.section",
        "settings.a11y.section_active",
        "settings.a11y.unavailable",
        "settings.appearance.theme",
        "settings.capture.fallback_custom",
        "settings.capture.shortcut",
        "settings.capture.warning",
        "settings.general.autohide",
        "settings.general.capture_sound",
        "settings.general.hotkeys_state",
        "settings.general.keep_hdr_original",
        "settings.general.language",
        "settings.general.reset",
        "settings.general.reset_confirm",
        "settings.general.startup",
        "settings.history.confirm",
        "settings.history.keep_latest",
        "settings.history.max_age",
        "settings.history.max_entries",
        "settings.history.max_size",
        "settings.history.open_folder",
        "settings.history.preview",
        "settings.history.refresh",
        "settings.hotkeys.capture",
        "settings.hotkeys.capturing",
        "settings.hotkeys.save_batch",
        "settings.hotkeys.session_finish",
        "settings.hotkeys.session_toggle",
        "settings.notice.app_rejected",
        "settings.notice.capture_cancelled",
        "settings.notice.capture_prompt",
        "settings.notice.hotkey_empty",
        "settings.notice.key_unusable",
        "settings.notice.reset_armed",
        "settings.notice.reset_cancelled",
        "settings.notice.reset_done",
        "settings.printscreen.action.cancel",
        "settings.printscreen.action.check",
        "settings.printscreen.action.choose_other",
        "settings.printscreen.action.confirm",
        "settings.printscreen.action.discard",
        "settings.printscreen.action.restore",
        "settings.printscreen.action.retake",
        "settings.printscreen.action.retry",
        "settings.printscreen.action.take",
        "settings.printscreen.altgr",
        "settings.printscreen.backup",
        "settings.printscreen.backup.absent",
        "settings.printscreen.backup.incomplete",
        "settings.printscreen.backup.none",
        "settings.printscreen.backup.present",
        "settings.printscreen.delivery",
        "settings.printscreen.delivery.not_applicable",
        "settings.printscreen.delivery.press",
        "settings.printscreen.delivery.timeout",
        "settings.printscreen.delivery.unregistered",
        "settings.printscreen.delivery.unverified",
        "settings.printscreen.delivery.verified",
        "settings.printscreen.mismatch",
        "settings.printscreen.note",
        "settings.printscreen.origin.app",
        "settings.printscreen.origin.installer",
        "settings.printscreen.origin.legacy_installer",
        "settings.printscreen.origin.legacy_preferences",
        "settings.printscreen.origin.unknown",
        "settings.printscreen.state",
        "settings.printscreen.status.blocked",
        "settings.printscreen.status.capturador",
        "settings.printscreen.status.occupied",
        "settings.printscreen.status.snipping",
        "settings.printscreen.status.undefined",
        "settings.printscreen.status.unknown",
        "settings.printscreen.status.unreadable",
        "settings.retention.never",
        "settings.retention.no_limit",
        "settings.retention.not_forced",
        "settings.section.captures",
        "settings.section.files",
        "settings.section.general",
        "settings.status.hotkey_conflict",
        "settings.status.hotkey_pending",
        "settings.status.hotkey_rejected",
        "settings.status.hotkey_unassigned",
        "settings.status.off",
        "settings.window.local",
        "settings.window.title",
        "settings.window.version",
    ];

    /// Tokens que no pueden aparecer en etiquetas ni pistas: hablan del
    /// almacenamiento interno y no del ajuste.
    const FORBIDDEN: &[&str] = &[
        "HKCU",
        "HKLM",
        ".json",
        "DWORD",
        "registro",
        "serializ",
        "versionad",
        "preferences",
        "%LOCALAPPDATA%",
    ];

    fn violates_forbidden(text: &str) -> Option<&'static str> {
        let lowered = text.to_lowercase();
        FORBIDDEN
            .iter()
            .copied()
            .find(|token| lowered.contains(&token.to_lowercase()))
    }

    #[test]
    fn catalog_is_sorted_unique_and_complete() {
        assert!(TEXTS.len() >= 45, "catálogo incompleto: {}", TEXTS.len());
        let mut previous: Option<&str> = None;
        for text in TEXTS {
            assert!(!text.key.is_empty(), "clave vacía");
            assert!(
                text.key.starts_with("settings."),
                "clave fuera de familia: {:?}",
                text.key
            );
            assert!(
                text.key.bytes().all(|byte| byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'_')),
                "clave fuera de convención: {:?}",
                text.key
            );
            if let Some(previous) = previous {
                assert!(
                    previous < text.key,
                    "orden roto: {previous:?} no es menor que {:?}",
                    text.key
                );
            }
            previous = Some(text.key);
        }
    }

    #[test]
    fn labels_and_hints_fit_the_settings_window() {
        for text in TEXTS {
            for (lang, label) in [(Lang::Es, text.label_es), (Lang::En, text.label_en)] {
                assert!(
                    !label.trim().is_empty(),
                    "etiqueta vacía en {lang:?}: {:?}",
                    text.key
                );
                assert!(
                    label.chars().count() <= 28,
                    "etiqueta de {} tiene {} caracteres en {lang:?}: {label:?}",
                    text.key,
                    label.chars().count()
                );
                assert!(
                    !label.contains('\n'),
                    "etiqueta multilínea en {:?}",
                    text.key
                );
            }
            for (lang, hint) in [(Lang::Es, text.hint_es), (Lang::En, text.hint_en)] {
                assert!(
                    hint.chars().count() <= 64,
                    "pista de {} tiene {} caracteres en {lang:?}",
                    text.key,
                    hint.chars().count()
                );
                assert!(
                    !hint.contains('\n') && !hint.contains('\r'),
                    "pista multilínea en {:?} ({lang:?})",
                    text.key
                );
            }
            for (lang, detail) in [(Lang::Es, text.detail_es), (Lang::En, text.detail_en)] {
                assert!(
                    !detail.trim().is_empty(),
                    "detalle vacío en {lang:?}: {:?}",
                    text.key
                );
            }
        }
    }

    #[test]
    fn technical_tokens_live_only_in_detail() {
        for text in TEXTS {
            for (lang, value) in [
                (Lang::Es, text.label_es),
                (Lang::En, text.label_en),
                (Lang::Es, text.hint_es),
                (Lang::En, text.hint_en),
            ] {
                assert_eq!(
                    violates_forbidden(value),
                    None,
                    "token técnico en visible de {} ({lang:?}): {value:?}",
                    text.key
                );
                assert!(
                    !value.contains('(') && !value.contains(')'),
                    "paréntesis técnico en visible de {:?}: {value:?}",
                    text.key
                );
            }
        }

        // El contenido retirado de la UI sigue disponible en el detalle.
        let startup = get("settings.general.startup").expect("inicio");
        assert!(!startup.hint_es.contains("HKCU"));
        assert!(startup.hint_es.contains("segundo plano"));
        assert!(startup.hint_en.contains("background"));
        assert!(startup.detail_es.contains("--background"));
        assert!(startup.detail_en.contains("--background"));
        #[cfg(target_os = "linux")]
        {
            assert_eq!(startup.label(Lang::Es), "Abrir al iniciar sesión");
            assert_eq!(startup.label(Lang::En), "Launch at login");
            assert!(startup.detail_es.contains("autostart"));
            assert!(startup.detail_en.contains("autostart"));
            assert!(!startup.label(Lang::Es).contains("Windows"));
            assert!(!startup.hint_es.contains("Windows"));
        }
        #[cfg(not(target_os = "linux"))]
        {
            assert_eq!(startup.label(Lang::Es), "Iniciar con Windows");
            assert_eq!(startup.label(Lang::En), "Start with Windows");
            assert!(startup.detail_es.contains("HKCU"));
            assert!(startup.detail_en.contains("HKCU"));
        }

        let language = get("settings.general.language").expect("idioma");
        assert!(!language.hint_es.contains("preferences"));
    }

    #[test]
    fn every_inventoried_key_is_covered() {
        assert_eq!(
            INVENTORY.len(),
            TEXTS.len(),
            "el inventario y el catálogo deben tener el mismo tamaño"
        );
        for key in INVENTORY {
            let text = get(key).unwrap_or_else(|| panic!("falta la clave {key}"));
            assert!(!text.label_es.is_empty() && !text.label_en.is_empty());
        }
        assert_eq!(all().len(), INVENTORY.len());
        assert_eq!(
            all().first().map(|text| text.key),
            INVENTORY.first().copied()
        );
        assert_eq!(keys().count(), INVENTORY.len());
        let mut sorted = INVENTORY.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, INVENTORY, "el inventario debe estar ordenado");
    }

    #[test]
    fn unknown_keys_fall_back_without_panic() {
        assert_eq!(label("no.existe", Lang::Es), "no.existe");
        assert_eq!(label("no.existe", Lang::En), "no.existe");
        assert_eq!(label("", Lang::En), "");
        let built = String::from("otra.clave");
        assert_eq!(label_or_key(&built, Lang::Es), "otra.clave");
        assert!(get("no.existe").is_none());
        assert!(hint("no.existe", Lang::Es).is_none());
        assert!(detail("no.existe", Lang::En).is_none());
        assert!(!has_key("no.existe"));
        assert!(has_key("settings.section.general"));
    }

    #[test]
    fn spanish_and_english_have_parity() {
        for text in TEXTS {
            assert!(
                !text.label_es.trim().is_empty() && !text.label_en.trim().is_empty(),
                "etiqueta sin par en {:?}",
                text.key
            );
            assert!(
                text.hint_es.is_empty() == text.hint_en.is_empty(),
                "pista presente solo en un idioma: {:?}",
                text.key
            );
            assert!(
                !text.detail_es.trim().is_empty() && !text.detail_en.trim().is_empty(),
                "detalle sin par en {:?}",
                text.key
            );
            for lang in Lang::ALL {
                assert_eq!(text.label(lang), label(text.key, lang));
                assert_eq!(text.detail(lang), detail(text.key, lang).unwrap());
                assert_eq!(
                    text.hint(lang).unwrap_or(""),
                    hint(text.key, lang).unwrap_or("")
                );
            }
        }
        assert_eq!(get("settings.a11y.enabled").unwrap().label(Lang::En), "on");
        assert_eq!(
            get("settings.window.version").unwrap().label(Lang::Es),
            "Versión"
        );
    }

    #[test]
    fn state_and_error_texts_are_short_actionable_lines() {
        // Estados y errores visibles: una línea corta y una salida clara.
        for key in [
            "settings.status.hotkey_rejected",
            "settings.status.hotkey_conflict",
            "settings.notice.key_unusable",
            "settings.notice.app_rejected",
        ] {
            let text = get(key).unwrap_or_else(|| panic!("falta {key}"));
            for lang in Lang::ALL {
                assert!(
                    text.label(lang).chars().count() <= 28,
                    "{key} no es una línea corta en {lang:?}"
                );
                assert!(
                    hint(key, lang).is_some(),
                    "{key} debería tener una pista accionable en {lang:?}"
                );
            }
        }
        // Cada estado visible tiene detalle largo para el tooltip.
        for text in TEXTS
            .iter()
            .filter(|text| text.key.starts_with("settings.status."))
        {
            assert!(text.detail_es.len() > 20, "detalle corto en {:?}", text.key);
            assert!(text.detail_en.len() > 20, "detalle corto en {:?}", text.key);
        }
    }

    /// El ajuste oculta el panel; no lo cierra ni termina la sesión o el lote.
    /// La pista ES decía «Cierra el panel al cambiar de ventana.», algo que el
    /// código (`panel_state::Event::FocusLost`) nunca hace: emite `Hide`.
    #[test]
    fn autohide_texts_describe_hiding_the_panel_not_closing_it() {
        let text = get("settings.general.autohide").expect("falta settings.general.autohide");
        let hint_es = text.hint(Lang::Es).expect("pista ES");
        let hint_en = text.hint(Lang::En).expect("pista EN");

        assert!(
            !hint_es.contains("Cierra el panel"),
            "la pista ES no debe decir que cierra: {hint_es:?}"
        );
        assert!(
            hint_es.to_lowercase().contains("oculta"),
            "la pista ES debe decir que oculta: {hint_es:?}"
        );
        assert!(
            !hint_es.to_lowercase().contains("cierra"),
            "la pista ES no debe usar «cerrar»: {hint_es:?}"
        );
        assert!(
            hint_en.to_lowercase().contains("hide"),
            "la pista EN debe decir que oculta: {hint_en:?}"
        );
        assert!(
            !hint_en.to_lowercase().contains("clos"),
            "la pista EN no debe usar «close»: {hint_en:?}"
        );

        // ES y EN describen la misma acción: ocultar el panel al cambiar de ventana.
        for fragment in ["panel", "ventana"] {
            assert!(
                hint_es.to_lowercase().contains(fragment),
                "falta {fragment:?} en la pista ES: {hint_es:?}"
            );
        }
        for fragment in ["panel", "window"] {
            assert!(
                hint_en.to_lowercase().contains(fragment),
                "falta {fragment:?} en la pista EN: {hint_en:?}"
            );
        }

        // El detalle mantiene el matiz en ambos idiomas y no promete cerrar.
        assert!(text.detail_es.to_lowercase().contains("oculta"));
        assert!(text.detail_en.to_lowercase().contains("hides"));
        assert!(!text.detail_es.contains("Cierra el panel"));
        assert!(!text.detail_en.to_lowercase().contains("closes the panel"));
    }

    #[test]
    fn catalog_is_send_sync_and_needs_no_global_state() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<SettingText>();
        assert_send_sync::<Lang>();
        assert_send_sync::<&'static [SettingText]>();

        // Solo lectura del catálogo constante desde varios hilos.
        let handles: Vec<_> = (0..4)
            .map(|index| {
                std::thread::spawn(move || {
                    let lang = if index % 2 == 0 { Lang::Es } else { Lang::En };
                    let mut total = 0usize;
                    for _ in 0..100 {
                        for text in TEXTS {
                            total += text.label(lang).len();
                        }
                    }
                    total
                })
            })
            .collect();
        for handle in handles {
            assert!(handle.join().unwrap() > 0);
        }
    }

    #[test]
    fn retired_autosave_texts_do_not_come_back() {
        const RETIRED: &[&str] = &["autosave", "autoguardado"];
        for text in TEXTS {
            for token in RETIRED {
                assert!(
                    !text.key.to_lowercase().contains(token),
                    "clave retirada {token}: {:?}",
                    text.key
                );
                for value in [
                    text.label_es,
                    text.label_en,
                    text.hint_es,
                    text.hint_en,
                    text.detail_es,
                    text.detail_en,
                ] {
                    assert!(
                        !value.to_lowercase().contains(token),
                        "{} menciona {token}: {value:?}",
                        text.key
                    );
                }
            }
        }
    }
}
