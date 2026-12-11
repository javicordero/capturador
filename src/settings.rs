//! Panel de configuración (Fase 5) — vista Rune y modelo puro, sin efectos.
//!
//! Estilo de referencia: la configuración de «Hex» (barra lateral de apartados,
//! tarjetas agrupadas con filas compactas, valor a la derecha). Aquí: barra
//! lateral con tres apartados (General, Atajos de teclado y Archivos e
//! historial), cabecera de apartado, tarjeta de filas y pie
//! explicativo. **Tema del sistema por defecto**, con `light` y `dark` como
//! alternativas.
//!
//! # Contrato desacoplado (sin efectos ni estado global)
//!
//! Este módulo **no** lee ni escribe `preferences.json`, no abre ventanas, no
//! registra atajos con Windows y no toca el registro ni la bandeja. Solo:
//!
//! 1. Mantiene una copia de trabajo de [`Preferences`] y emite
//!    [`SettingsAction`] a un callback inyectado ([`OnAction`]).
//! 2. Se pinta según esa copia y sus propios estados transitorios (apartado
//!    activo, captura de atajo en curso, aviso).
//!
//! El anfitrión decide qué hacer con cada acción (validar, registrar el atajo,
//! guardar con [`crate::preferences::save`]) y después llama a
//! [`Settings::sync`] para confirmar o a [`Settings::reject`] para revertir. El
//! panel ya aplicó el cambio de forma **optimista** para que la vista responda
//! al instante; `reject` devuelve la copia de trabajo a la última confirmada.
//!
//! El callback corre **en el hilo de la UI**, dentro del manejador que produjo
//! la acción. Debe ser breve y no debe llamar a `AppHandle::update` desde
//! dentro (reentrada): persistir y sincronizar después, p. ej. desde un hilo
//! trabajador o `AppSpec::poll`.
//!
//! # Integración (la hace el hub)
//!
//! ```ignore
//! let on_action: settings::OnAction = Arc::new(move |action| { /* persistir */ });
//! let app = rune::App::new(settings::spec()).init(move || {
//!     settings::Settings::with_preferences(prefs.clone(), on_action.clone())
//! });
//! ```
//!
//! `spec()` existe para `rune --snap`/`--tree` y para el constructor por
//! defecto; para inyectar preferencias y callback, `App::init` sustituye el
//! `init` del `AppSpec` (igual que hace `ui::run`).
//!
//! # Decisiones de presentación
//!
//! - **DPI**: Rune maqueta en puntos y ya aplica la escala del monitor; aquí
//!   `Env::scale` se usa solo para alinear al píxel físico ([`Metrics::hairline`],
//!   [`Metrics::px`]). Multiplicar los tamaños por `scale` los escalaría dos veces.
//! - **Movimiento discreto**: muelle [`tok::motion::SNAP`] (0,25 s sin rebote) en
//!   superficies y un fundido corto al cambiar de apartado; sin rebotes ni
//!   desplazamientos largos.
//! - **Teclado**: cada fila es enfocable; ↑/↓ recorren las filas del apartado,
//!   ←/→ cambian el valor, Enter/Espacio activan, Esc cancela la captura de
//!   atajo o la confirmación de restablecer. La barra lateral usa ↑/↓/Inicio/Fin.
//! - **Idioma del texto**: etiquetas en español; la i18n (`src/i18n.rs`) se
//!   inyectará después sin cambiar este contrato.
//! - **Honestidad**: las preferencias que aún no existen en `preferences.rs`
//!   (captura) se muestran como estado de solo lectura. Archivos e historial ya
//!   son editables, pero la vista solo emite acciones: no escribe archivos, no
//!   borra historial y no registra atajos.
//!
//! # Estado transitorio
//!
//! | Campo | Significado |
//! |---|---|
//! | `section` | Apartado visible. |
//! | `capture` | Atajo esperando la siguiente combinación (Esc cancela). |
//! | `reset_armed` | «Restablecer valores» pedido una vez; la segunda confirma. |
//! | `notice` | Aviso informativo, de conflicto o de error del anfitrión. |
//! | `pending` | Última acción emitida y aún no confirmada por el anfitrión. |
//! | `printscreen_policy_blocked` | Política de equipo bloqueante para Impr Pant, tal como la informa el anfitrión. |

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de Ajustes ejercitada por las pruebas; la ventana usa un subconjunto"
    )
)]
use crate::preferences::{
    HistoryRetention, HotkeyConflict, Hotkeys, Language, Preferences, Theme, find_conflicts,
};
use rune::{AppSpec, Chord, ChordKey, ChordMod, Key, KeyEvent, Tx};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Contrato público
// ---------------------------------------------------------------------------

/// Entrega de acciones al anfitrión. Se invoca en el hilo de la UI.
pub type OnAction = Arc<dyn Fn(SettingsAction) + Send + Sync + 'static>;

/// Sonda de distribución para el aviso de AltGr: dado un código virtual,
/// devuelve el carácter que escribiría con Ctrl+Alt pulsados.
///
/// En producción consulta la distribución activa con `ToUnicodeEx`; las
/// pruebas inyectan una tabla para no depender del teclado ni simular entrada.
pub type LayoutProbe = Arc<dyn Fn(u16) -> Option<char> + Send + Sync + 'static>;

/// Carácter que escribe `vk` con Ctrl+Alt en la distribución activa.
///
/// Es la comprobación de AltGr (= Ctrl+Alt): si devuelve un carácter
/// imprimible, registrar ese atajo impediría escribirlo. Solo lee la
/// distribución; no registra nada ni simula pulsaciones.
#[cfg(windows)]
#[allow(unsafe_code)] // Confinado a la consulta de la distribución; sin punteros retenidos.
fn active_layout_char(vk: u16) -> Option<char> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyboardLayout, GetKeyboardState, ToUnicodeEx, VK_CONTROL, VK_MENU,
    };
    let mut key_state = [0u8; 256];
    // SAFETY: `key_state` es un búfer válido de 256 bytes y `buffer` de 8
    // unidades UTF-16; no se retiene ningún puntero.
    unsafe {
        if GetKeyboardState(key_state.as_mut_ptr()) == 0 {
            return None;
        }
        key_state[VK_CONTROL as usize] = 0x80;
        key_state[VK_MENU as usize] = 0x80;
        let layout = GetKeyboardLayout(0);
        let mut buffer = [0u16; 8];
        let written = ToUnicodeEx(
            u32::from(vk),
            0,
            key_state.as_ptr(),
            buffer.as_mut_ptr(),
            buffer.len() as i32,
            0,
            layout,
        );
        if written <= 0 {
            return None;
        }
        char::from_u32(u32::from(buffer[0])).filter(|character| !character.is_control())
    }
}

#[cfg(not(windows))]
fn active_layout_char(_vk: u16) -> Option<char> {
    None
}

/// Apartados del panel.
///
/// La barra lateral solo muestra los de [`Section::ALL`]: General, Atajos de
/// teclado (la variante interna `Capturas`) y Archivos. Las variantes
/// `Apariencia`, `Atajos`, `Historial` y `Privacidad` se conservan como alias
/// de compatibilidad para el anfitrión (`ui.rs` las consume): [`Section::canonical`]
/// las resuelve a su apartado real y nunca se pintan por separado.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Section {
    /// Idioma, inicio de sesión, panel y valores predeterminados.
    #[default]
    General,
    /// Alias de compatibilidad de [`Section::General`]: el tema vive allí.
    /// No se pinta como sección propia.
    Apariencia,
    /// Alias de compatibilidad de [`Section::Capturas`].
    Atajos,
    /// Atajos de captura; se presenta como «Atajos de teclado».
    Capturas,
    /// Retención, copias e historial.
    Archivos,
    /// Alias de compatibilidad de [`Section::Archivos`].
    Historial,
    /// Alias de compatibilidad de [`Section::General`].
    Privacidad,
}

impl Section {
    /// Apartados visibles en la barra lateral, en orden.
    ///
    /// `Apariencia` ya no es una sección propia: se canoniza a `General`, donde
    /// vive la fila de tema. La variante se conserva porque `ui.rs` la usa.
    pub const ALL: [Self; 3] = [Self::General, Self::Capturas, Self::Archivos];

    /// Apartado real de un alias de compatibilidad.
    pub fn canonical(self) -> Self {
        match self {
            Self::Atajos => Self::Capturas,
            Self::Historial => Self::Archivos,
            Self::Privacidad | Self::Apariencia => Self::General,
            other => other,
        }
    }

    /// Identificador estable (claves de elemento y depuración).
    ///
    /// Los alias devuelven el id de su apartado real para que las claves de
    /// fila y barra lateral coincidan con lo que se pinta.
    pub fn id(self) -> &'static str {
        match self.canonical() {
            Self::General => "general",
            Self::Capturas => "capturas",
            Self::Archivos => "archivos",
            Self::Apariencia | Self::Atajos | Self::Historial | Self::Privacidad => unreachable!(),
        }
    }

    /// Título visible (español; la i18n llega aparte).
    pub fn title(self) -> &'static str {
        match self.canonical() {
            Self::General => "General",
            Self::Capturas => "Atajos de teclado",
            Self::Archivos => "Archivos e historial",
            Self::Apariencia | Self::Atajos | Self::Historial | Self::Privacidad => unreachable!(),
        }
    }

    /// Apartado anterior o siguiente, con vuelta en los extremos.
    ///
    /// Los alias se canonizan antes de desplazarse: `Privacidad` se mueve
    /// desde `General`, no desde una sección que no se pinta.
    pub fn offset(self, delta: isize) -> Self {
        let current = self.canonical();
        let index = Self::ALL
            .iter()
            .position(|section| *section == current)
            .unwrap_or(0) as isize;
        let len = Self::ALL.len() as isize;
        Self::ALL[(index + delta).rem_euclid(len) as usize]
    }
}

/// Atajo configurable de [`Hotkeys`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotkeyField {
    /// Capturar sustituyendo el lote.
    Capture,
    /// Iniciar la sesión o capturar si ya está activa.
    SessionToggle,
    /// Finalizar la sesión si existe.
    SessionFinish,
    /// Guardar la captura o el lote desde cualquier aplicación.
    SaveBatch,
    /// Alternativa que se registra mientras Impr Pant no está disponible.
    /// No es una ranura global fija: vive junto al atajo de captura y solo se
    /// registra cuando hace falta, así que no entra en `Self::ALL`.
    CaptureFallback,
}

impl HotkeyField {
    /// Los cuatro atajos globales, en el orden del panel. La alternativa de
    /// captura (`Self::CaptureFallback`) se edita en la misma tarjeta pero no
    /// ocupa una ranura de registro fija.
    pub const ALL: [Self; 4] = [
        Self::Capture,
        Self::SessionToggle,
        Self::SessionFinish,
        Self::SaveBatch,
    ];

    /// Nombre estable de la clave en `preferences.json`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Capture => "capture",
            Self::SessionToggle => "session_toggle",
            Self::SessionFinish => "session_finish",
            Self::SaveBatch => "save_batch",
            Self::CaptureFallback => "capture_fallback",
        }
    }

    /// Etiqueta visible.
    pub fn label(self) -> &'static str {
        match self {
            Self::Capture => "Capturar",
            Self::SessionToggle => "Iniciar o capturar en sesión",
            Self::SessionFinish => "Finalizar sesión",
            Self::SaveBatch => "Guardar captura o lote",
            Self::CaptureFallback => "Alternativa de captura",
        }
    }

    /// Valor guardado, sin normalizar.
    pub fn get(self, hotkeys: &Hotkeys) -> &str {
        match self {
            Self::Capture => &hotkeys.capture,
            Self::SessionToggle => &hotkeys.session_toggle,
            Self::SessionFinish => &hotkeys.session_finish,
            Self::SaveBatch => &hotkeys.save_batch,
            Self::CaptureFallback => &hotkeys.capture_fallback,
        }
    }

    fn set(self, hotkeys: &mut Hotkeys, value: String) {
        match self {
            Self::Capture => hotkeys.capture = value,
            Self::SessionToggle => hotkeys.session_toggle = value,
            Self::SessionFinish => hotkeys.session_finish = value,
            Self::SaveBatch => hotkeys.save_batch = value,
            Self::CaptureFallback => hotkeys.capture_fallback = value,
        }
    }

    /// Etiqueta del atajo a partir del nombre estable en disco.
    fn label_for(id: &str) -> &'static str {
        if id == Self::CaptureFallback.id() {
            return Self::CaptureFallback.label();
        }
        Self::ALL
            .into_iter()
            .find(|field| field.id() == id)
            .map(Self::label)
            .unwrap_or("otro atajo")
    }
}

/// Cambio pedido desde el panel. El anfitrión decide qué persiste y qué registra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsAction {
    /// Elegir tema (`dark` por defecto, `light`, `system`).
    SetTheme(Theme),
    /// Elegir idioma (`es` / `en`).
    SetLanguage(Language),
    /// Registrar o quitar Capturador del inicio de sesión de Windows para este
    /// usuario. El anfitrión escribe solo `HKCU\...\Run\Capturador`, verifica la
    /// lectura posterior y revierte el estado visible si falla. Nunca se ejecuta
    /// al arrancar.
    SetStartup(bool),
    /// Ocultar el panel automáticamente. Solo se persiste; la app decide cuándo
    /// aplicarlo.
    SetAutoHidePanel(bool),
    /// Sonido al completar una captura. Solo se persiste; `sound.rs` lo
    /// reproduce una vez por captura (con debounce) si está activado.
    SetCaptureSound(bool),
    /// Asignar un atajo. `value` es texto opaco (canónico si lo capturó el panel).
    SetHotkey {
        /// Atajo afectado.
        field: HotkeyField,
        /// Valor nuevo, sin normalizar.
        value: String,
    },
    /// Volver a tema del sistema, español y atajos predeterminados. El panel exige
    /// dos pulsaciones antes de emitirlo.
    ResetDefaults,
    /// Volver a leer la lista del historial local.
    RefreshHistory,
    /// Guardar los límites de retención. No borra nada: solo cambia la política
    /// que una vista previa + confirmación pueden usar.
    SetHistoryRetention(HistoryRetention),
    /// Calcular una vista previa de borrado para `ids` (nunca borra). Una lista
    /// vacía significa «usa la selección actual del anfitrión».
    PreviewHistoryDelete(Vec<u64>),
    /// Ejecutar la vista previa pendiente con confirmación explícita. Sin
    /// vista previa no hace nada.
    ConfirmHistoryCleanup,
    /// Escribir el ajuste de usuario de Impr Pant para que abra Capturador. El
    /// anfitrión escribe solo el ajuste del usuario actual, verifica la lectura
    /// posterior y avisa de que puede requerir cerrar sesión. Este panel no
    /// toca el registro.
    ///
    /// Se conserva como contrato del anfitrión: la tarjeta se reintrodujo en
    /// Ajustes (Atajo de captura / Impr Pant en Windows) y `ui.rs` la consume.
    UseCapturadorForPrintScreen,
    /// Deshacer el cambio de Impr Pant y devolver el valor anterior. El
    /// anfitrión decide si aún es posible y lo verifica.
    RevertPrintScreen,
    /// Usar Ctrl+Alt+X como atajo alternativo de captura cuando Impr Pant no
    /// se puede reasignar. El anfitrión decide cómo aplicarlo.
    UseAlternateCaptureShortcut,
    /// Volver a armar la comprobación de entrega de Impr Pant (15 s). Solo
    /// tiene sentido con el atajo registrado; el anfitrión lo decide.
    CheckPrintScreenDelivery,
    /// Reintentar la lectura del ajuste de Impr Pant o su comprobación de
    /// entrega tras un fallo o un tiempo agotado.
    RetryPrintScreen,
    /// Volver a tomar Impr Pant actualizando el valor previo al actual, tras
    /// detectar que otro cambió el ajuste.
    RetakePrintScreen,
    /// Descartar el respaldo de Impr Pant sin restaurar nada (respaldo
    /// incoherente o cambiado por otro). Es destructivo: pide confirmación.
    DiscardPrintScreenBackup,
    /// El usuario quiere cerrar el panel (Esc o petición del anfitrión).
    Close,
}

impl SettingsAction {
    /// Si la acción la resuelve el anfitrión sin tocar `preferences.json`.
    /// Estas acciones no pasan por [`Settings::sync`] ni [`Settings::reject`]:
    /// su resultado llega como un [`RuntimeStatus`] nuevo.
    pub fn is_runtime(&self) -> bool {
        matches!(
            self,
            Self::SetStartup(_)
                | Self::RefreshHistory
                | Self::PreviewHistoryDelete(_)
                | Self::ConfirmHistoryCleanup
                | Self::UseCapturadorForPrintScreen
                | Self::RevertPrintScreen
                | Self::UseAlternateCaptureShortcut
                | Self::CheckPrintScreenDelivery
                | Self::RetryPrintScreen
                | Self::RetakePrintScreen
                | Self::DiscardPrintScreenBackup
        )
    }
}

/// Estado del anfitrión que la ventana de Ajustes muestra en solo lectura.
///
/// No sustituye a [`Preferences`]: describe lo que ya vive en `ui.rs`
/// (historial y trabajo en curso) para que la vista pueda informar y
/// deshabilitar acciones imposibles. El anfitrión lo envía con
/// [`Settings::set_status`]; la vista nunca lo inventa.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuntimeStatus {
    /// Copias que el anfitrión tiene listadas.
    pub history_entries: usize,
    /// Ids seleccionados para la próxima vista previa.
    pub history_selected_ids: Vec<u64>,
    /// Último aviso del historial.
    pub history_notice: String,
    /// Si hay una vista previa de borrado esperando confirmación.
    pub history_has_preview: bool,
    /// Estado real del registro de atajos que mantiene la app (por ejemplo,
    /// «Registrados» o «Conflicto con otra app»). Vacío = aún no informado.
    /// La vista lo muestra en General y Atajos; nunca lo calcula ni toca el SO.
    pub hotkey_status: String,
    /// Si el anfitrión está ocupado con otra operación.
    pub busy: bool,
    /// `true` si `HKCU\...\Run\Capturador` apunta a este ejecutable.
    pub startup_enabled: bool,
    /// Estado de Impr Pant tal como lo informa la app (por ejemplo, «Impr Pant
    /// abre Recortes»). Vacío = aún no consultado. La vista no lo calcula ni
    /// lee el registro.
    pub printscreen_status: String,
    /// Discriminador explícito del estado (cuatro variantes), calculado por el
    /// anfitrión desde la lectura real. `None` = aún no consultado; la vista
    /// elige el texto corto y el botón con esto, nunca leyendo el texto largo.
    pub printscreen_summary: Option<crate::printscreen::Summary>,
    /// `true` si el ajuste de usuario de Impr Pant no abre Capturador y conviene
    /// ofrecer el cambio. Lo decide el anfitrión.
    pub printscreen_needs_fix: bool,
    /// `true` si hay un cambio previo que se puede deshacer.
    pub printscreen_can_revert: bool,
    /// Último aviso del cambio de Impr Pant (éxito, error o necesidad de cerrar
    /// sesión). Vacío = sin aviso.
    pub printscreen_notice: String,
    /// `true` si el atajo alternativo Ctrl+Alt+X está **realmente registrado**
    /// (solo se registra mientras Windows retiene Impr Pant). La vista solo lo
    /// ofrece con esto en `true`: nunca lo promete por su cuenta.
    pub alternate_capture: bool,
    /// Valor previo guardado en el respaldo, si hay un cambio activo.
    pub printscreen_previous: Option<u32>,
    /// Si el valor previo existía (`false`: no existía y restaurar es borrarlo).
    pub printscreen_was_present: bool,
    /// Valor exacto que escribió Capturador (prueba de propiedad).
    pub printscreen_written: Option<u32>,
    /// Valor actual leído en HKCU, para explicar un desajuste.
    pub printscreen_current: Option<u32>,
    /// Quién creó el respaldo; solo informativo.
    pub printscreen_origin: Option<crate::preferences::PrintScreenOrigin>,
    /// `true` si el valor actual no es ni el escrito por Capturador ni el
    /// previo: no se restaura para no pisar un cambio ajeno.
    pub printscreen_mismatch: bool,
    /// `true` si el respaldo activo no permite restaurar con seguridad
    /// (por ejemplo, `was_present` sin valor previo).
    pub printscreen_backup_incomplete: bool,
    /// Estado de la comprobación de entrega de Impr Pant.
    pub printscreen_delivery: PrintScreenDelivery,
    /// `true` si el registro del atajo de captura fue rechazado (por ejemplo,
    /// ocupado por otra aplicación con error 1409).
    pub printscreen_registration_failed: bool,
}

/// Entrega de la tecla Impr Pant, separada del registro del atajo.
///
/// Que Windows acepte el registro no prueba que la tecla llegue a Capturador
/// (PS-LIVE-01): la entrega solo se da por verificada cuando la tecla dispara
/// el atajo de captura.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrintScreenDelivery {
    /// Sin comprobación armada ni resultado.
    #[default]
    Unknown,
    /// Comprobación de 15 s en curso, a la espera de la pulsación.
    Waiting,
    /// La tecla llegó a Capturador.
    Verified,
    /// Pasaron los 15 s sin que llegara.
    Timeout,
}

/// Fase de la sección «Impr Pant» tal como la ve el panel.
///
/// Se deriva solo del estado que publica el anfitrión: no consulta el registro
/// ni decide si el cambio es posible. La tarjeta de Ajustes que la pintaba se
/// retiró; se conserva como contrato público del anfitrión (`ui.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintScreenPhase {
    /// El anfitrión aún no informó del ajuste.
    Unknown,
    /// Valor 1 o ausente: Impr Pant abre Recortes y el cambio tiene sentido.
    NeedsFix,
    /// Valor 0: Impr Pant ya está disponible para Capturador.
    Configured,
    /// No se pudo leer el ajuste (error del anfitrión).
    Unavailable,
    /// La política de este equipo reserva Impr Pant para Windows: ninguna
    /// aplicación puede interceptarla.
    Blocked,
}

impl PrintScreenPhase {
    /// Texto del botón de cambio de Impr Pant. Nunca promete que va a funcionar:
    /// describe el estado y, cuando aplica, la acción.
    pub fn action_label(self) -> &'static str {
        match self {
            Self::NeedsFix => "Usar Capturador para Impr Pant",
            Self::Configured => "Ya está configurado",
            Self::Blocked => "Bloqueado por política",
            Self::Unavailable => "No disponible",
            Self::Unknown => "Sin consultar",
        }
    }

    /// Si el botón de cambio puede activarse (solo cuando falta el arreglo).
    pub fn can_apply(self) -> bool {
        matches!(self, Self::NeedsFix)
    }
}

/// Confirmación pendiente de una acción sobre el ajuste de Impr Pant.
///
/// La primera pulsación solo arma; la segunda emite la acción al anfitrión.
/// Cancelar lo desarma sin escribir nada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintScreenConfirm {
    /// Desactivar Impr Pant en Recortes para que Capturador reciba la tecla.
    Disable,
    /// Restaurar el valor previo guardado por el anfitrión.
    Restore,
    /// Descartar el respaldo sin restaurar (es destructivo).
    Discard,
}

/// Gravedad de un [`Notice`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    /// Información o confirmación.
    Info,
    /// Algo a revisar (por ejemplo, dos atajos iguales).
    Warning,
    /// El anfitrión rechazó el último cambio; se revirtió.
    Error,
}

impl NoticeKind {}

/// Aviso mostrado sobre la tarjeta del apartado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// Gravedad; decide el color.
    pub kind: NoticeKind,
    /// Texto visible, en español por ahora.
    pub text: String,
}

impl Notice {
    fn info(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Info,
            text: text.into(),
        }
    }

    fn warning(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Warning,
            text: text.into(),
        }
    }

    fn error(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Error,
            text: text.into(),
        }
    }
}

/// Elección desplegable abierta (el popup de un `Control::Choice`).
///
/// Vive en [`Settings`] y no en la vista: la vista se reconstruye en cada
/// fotograma, así que el estado de apertura tiene que sobrevivir al repintado.
/// Solo hay un popup a la vez: abrir otro sustituye a este.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OpenChoice {
    /// Apartado de la fila (invalida el popup al cambiar de apartado).
    pub section: Section,
    /// Identificador estable de la fila dentro del apartado.
    pub row: &'static str,
    /// Opción resaltada por el teclado; el ratón no la usa.
    pub highlight: usize,
}

/// Estado del panel. Contiene la copia de trabajo de las preferencias, el
/// callback y los estados transitorios de la vista.
pub struct Settings {
    prefs: Preferences,
    confirmed: Preferences,
    on_action: OnAction,
    section: Section,
    pending: Option<SettingsAction>,
    notice: Option<Notice>,
    reset_armed: bool,
    capture: Option<HotkeyField>,
    /// Elección desplegable abierta, si la hay (sobrevive al repintado).
    open_choice: Option<OpenChoice>,
    status: RuntimeStatus,
    /// Política de equipo que impide interceptar Impr Pant. Llega aparte de
    /// RuntimeStatus porque ese struct no puede crecer sin romper los
    /// literales que construye el anfitrión; ver
    /// Settings::set_printscreen_policy_blocked.
    printscreen_policy_blocked: bool,
    /// Diálogo de confirmación de Impr Pant armado, si lo hay.
    printscreen_confirm: Option<PrintScreenConfirm>,
    /// Sonda de distribución para el aviso de AltGr (Ctrl+Alt). En producción
    /// usa `ToUnicodeEx`; las pruebas inyectan una tabla de caracteres.
    layout_probe: LayoutProbe,
    /// Atajo Ctrl+Alt pendiente de confirmación porque escribe un carácter en
    /// la distribución activa (AltGr = Ctrl+Alt).
    altgr_armed: Option<(HotkeyField, String)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self::new_shared(Arc::new(|_: SettingsAction| {}))
    }
}

impl Settings {
    /// Panel con preferencias por defecto (tema del sistema, español) y el callback
    /// dado. Es el constructor que usa el anfitrión desde `App::init`.
    pub fn new_shared(on_action: OnAction) -> Self {
        Self::with_preferences(Preferences::default(), on_action)
    }

    /// Panel con preferencias ya cargadas por el anfitrión. `prefs` queda como
    /// la copia confirmada: [`Settings::reject`] vuelve a ella.
    pub fn with_preferences(prefs: Preferences, on_action: OnAction) -> Self {
        let notice = conflict_notice(&prefs);
        Self {
            prefs: prefs.clone(),
            confirmed: prefs,
            on_action,
            section: Section::default(),
            pending: None,
            notice,
            reset_armed: false,
            capture: None,
            open_choice: None,
            status: RuntimeStatus::default(),
            printscreen_policy_blocked: false,
            printscreen_confirm: None,
            layout_probe: Arc::new(active_layout_char),
            altgr_armed: None,
        }
    }

    /// Sustituye la sonda de distribución (solo pruebas): permite comprobar el
    /// aviso de AltGr con una tabla de caracteres inyectada, sin teclado real.
    pub fn set_layout_probe(&mut self, probe: LayoutProbe) {
        self.layout_probe = probe;
    }

    /// Copia de trabajo, con los cambios optimistas aún sin confirmar.
    pub fn preferences(&self) -> &Preferences {
        &self.prefs
    }

    /// Última copia confirmada por el anfitrión.
    pub fn confirmed(&self) -> &Preferences {
        &self.confirmed
    }

    /// Apartado visible.
    pub fn section(&self) -> Section {
        self.section
    }

    /// Changes the visible section without emitting an action. The host uses it
    /// when the tray asks for a specific page (for example History).
    pub fn show_section(&mut self, section: Section) {
        let section = section.canonical();
        if self.section != section {
            self.section = section;
            self.notice = None;
            self.capture = None;
            self.open_choice = None;
            self.printscreen_confirm = None;
        }
    }

    /// Aviso actual, si lo hay.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// Última acción emitida y aún no confirmada.
    pub fn pending(&self) -> Option<&SettingsAction> {
        self.pending.as_ref()
    }

    /// Estado del anfitrión que pinta la vista (historial y trabajo en curso).
    pub fn status(&self) -> &RuntimeStatus {
        &self.status
    }

    /// Sustituye el estado del anfitrión. No toca preferencias ni la copia
    /// confirmada: es información de solo lectura para la vista.
    pub fn set_status(&mut self, status: RuntimeStatus) {
        self.status = status;
    }

    /// Informa de la política de equipo que reserva Impr Pant para Windows
    /// (HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer,
    /// MakePrintScreenKeyYieldable = 0).
    ///
    /// Vive fuera de RuntimeStatus para no romper los literales que ya
    /// construye el anfitrión: ui.rs debe llamarla junto a
    /// Settings::set_status con su propio printscreen_policy_blocked().
    /// La vista nunca consulta la política por su cuenta.
    pub fn set_printscreen_policy_blocked(&mut self, blocked: bool) {
        self.printscreen_policy_blocked = blocked;
    }

    /// `true` si la política de equipo impide interceptar Impr Pant.
    pub fn printscreen_policy_blocked(&self) -> bool {
        self.printscreen_policy_blocked
    }

    /// Fase de Impr Pant que muestran las filas. Deriva del estado publicado por
    /// el anfitrión y de la política informada; no lee el registro.
    ///
    /// Contrato del anfitrión: la tarjeta de Ajustes que la usaba se retiró.
    pub fn printscreen_phase(&self) -> PrintScreenPhase {
        if self.printscreen_policy_blocked {
            return PrintScreenPhase::Blocked;
        }
        let reported = self.status.printscreen_status.trim();
        if reported.is_empty() || reported == "Sin consultar" {
            return PrintScreenPhase::Unknown;
        }
        if reported.starts_with("No se pudo leer el ajuste de Impr Pant") {
            return PrintScreenPhase::Unavailable;
        }
        // El anfitrión puede informar del bloqueo solo con esta etiqueta mientras
        // no llame a set_printscreen_policy_blocked.
        if reported.contains("bloquea Impr Pant") || reported.contains("no es interceptable") {
            return PrintScreenPhase::Blocked;
        }
        if self.status.printscreen_needs_fix {
            PrintScreenPhase::NeedsFix
        } else {
            PrintScreenPhase::Configured
        }
    }

    /// Si el cambio de Impr Pant ya se escribió y Windows puede exigir cerrar
    /// sesión para aplicarlo.
    pub fn printscreen_requires_signout(&self) -> bool {
        let applied = self.status.printscreen_can_revert
            && self.printscreen_phase() == PrintScreenPhase::Configured;
        let notice = self.status.printscreen_notice.to_lowercase();
        applied
            || notice.contains("cierra sesión")
            || notice.contains("cerrar sesión")
            || notice.contains("cierra sesion")
    }

    /// Atajo que espera la siguiente combinación.
    pub fn capturing(&self) -> Option<HotkeyField> {
        self.capture
    }

    /// Duplicados internos entre los atajos actuales (sin hablar con el SO).
    pub fn conflicts(&self) -> Vec<HotkeyConflict> {
        find_conflicts(&self.prefs.hotkeys)
    }

    /// Si el panel debe pintarse oscuro con el tema guardado y el del sistema.
    /// `dark` es el valor por defecto; `system` solo consulta `system_dark`.
    /// Delega en la decisión única de [`resolve_theme_for`].
    pub fn is_dark(&self, system_dark: bool) -> bool {
        resolve_theme_for(self.prefs.theme, system_dark).dark()
    }

    /// Cambia de apartado y limpia estados transitorios.
    pub fn select(&mut self, section: Section) {
        if self.section == section {
            return;
        }
        self.section = section;
        self.capture = None;
        self.reset_armed = false;
        self.open_choice = None;
        self.printscreen_confirm = None;
        self.altgr_armed = None;
        self.notice = conflict_notice(&self.prefs);
    }

    /// Empieza a esperar una combinación para `field`.
    pub fn begin_capture(&mut self, field: HotkeyField) {
        self.capture = Some(field);
        self.reset_armed = false;
        self.altgr_armed = None;
        self.notice = Some(Notice::info(format!(
            "Pulsa la combinación para «{}». Esc cancela.",
            field.label()
        )));
    }

    /// Deja de esperar la combinación.
    pub fn cancel_capture(&mut self) {
        self.altgr_armed = None;
        if self.capture.take().is_some() {
            self.notice = Some(Notice::info("Cambio de atajo cancelado."));
        }
    }

    /// Elección desplegable abierta, si la hay.
    pub fn open_choice(&self) -> Option<OpenChoice> {
        self.open_choice
    }

    /// Abre la elección de la fila `row` con `selected` resaltada o, si esa
    /// misma fila ya está abierta, la cierra (toggle). Solo hay un popup a la
    /// vez: abrir otro cierra el anterior.
    pub fn toggle_choice(&mut self, section: Section, row: &'static str, selected: usize) {
        let section = section.canonical();
        self.open_choice = match self.open_choice {
            Some(open) if open.section == section && open.row == row => None,
            _ => Some(OpenChoice {
                section,
                row,
                highlight: selected,
            }),
        };
    }

    /// Abre (o recoloca el resaltado de) la elección indicada.
    ///
    /// El apartado se canoniza igual que en [`Settings::toggle_choice`]: un
    /// alias (por ejemplo `Apariencia`) abre la fila de su apartado real.
    pub fn open_choice_at(&mut self, section: Section, row: &'static str, selected: usize) {
        self.open_choice = Some(OpenChoice {
            section: section.canonical(),
            row,
            highlight: selected,
        });
    }

    /// Cierra el popup sin emitir ninguna acción.
    pub fn close_choice(&mut self) {
        self.open_choice = None;
    }

    /// Mueve el resaltado del popup `delta` posiciones con vuelta (envolvente).
    ///
    /// No emite nada: el valor solo cambia al confirmar. `len` es el número de
    /// opciones de la fila abierta.
    pub fn move_choice(&mut self, delta: isize, len: usize) {
        let Some(mut open) = self.open_choice else {
            return;
        };
        if len == 0 {
            return;
        }
        let len = len as isize;
        open.highlight = (open.highlight as isize + delta).rem_euclid(len) as usize;
        self.open_choice = Some(open);
    }

    /// Confirmación de Impr Pant armada, si la hay.
    ///
    /// Ajustes la pide antes de tomar, restaurar o descartar el respaldo.
    pub fn printscreen_confirm(&self) -> Option<PrintScreenConfirm> {
        self.printscreen_confirm
    }

    /// Cierra el diálogo de confirmación sin emitir ninguna acción.
    pub fn cancel_printscreen_confirm(&mut self) {
        self.printscreen_confirm = None;
    }

    /// Fija un aviso arbitrario (p. ej. desde el anfitrión).
    pub fn set_notice(&mut self, kind: NoticeKind, text: impl Into<String>) {
        self.notice = Some(Notice {
            kind,
            text: text.into(),
        });
    }

    /// Aplica una acción de forma optimista y la entrega al anfitrión.
    ///
    /// Reglas puras de la UI:
    /// - `ResetDefaults` exige una segunda llamada (o `reset_armed`) para
    ///   emitirse; la primera solo arma la confirmación.
    /// - `SetHotkey` con valor vacío o solo espacios se rechaza sin emitir.
    /// - Duplicados internos no bloquean el cambio: se avisan, porque quien
    ///   puede registrar y revertir es la app.
    pub fn dispatch(&mut self, action: SettingsAction) {
        // Cambiar el ajuste de Impr Pant exige una segunda pulsación: la
        // primera solo arma el diálogo de confirmación y no escribe nada.
        if let Some(which) = match &action {
            SettingsAction::UseCapturadorForPrintScreen => Some(PrintScreenConfirm::Disable),
            SettingsAction::RevertPrintScreen => Some(PrintScreenConfirm::Restore),
            SettingsAction::DiscardPrintScreenBackup => Some(PrintScreenConfirm::Discard),
            _ => None,
        } {
            if self.printscreen_confirm != Some(which) {
                self.printscreen_confirm = Some(which);
                self.pending = None;
                self.notice = Some(Notice::info(match which {
                    PrintScreenConfirm::Disable => {
                        "Pulsa otra vez para confirmar que Capturador use Impr Pant."
                    }
                    PrintScreenConfirm::Restore => {
                        "Pulsa otra vez para confirmar la restauración de Impr Pant."
                    }
                    PrintScreenConfirm::Discard => {
                        "Pulsa otra vez para descartar el respaldo de Impr Pant."
                    }
                }));
                return;
            }
            self.printscreen_confirm = None;
        }
        if let SettingsAction::SetHotkey { field, value } = &action {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                self.notice = Some(Notice::warning(
                    "El atajo no puede quedar vacío; se conserva el anterior.",
                ));
                return;
            }
            if let Err(error) = validate_recorded_hotkey(trimmed) {
                self.notice = Some(Notice::warning(error));
                return;
            }
            // La alternativa solo choca con la captura si de verdad se
            // registrará junto a ella (captura = Impr Pant).
            if *field == HotkeyField::CaptureFallback
                && self.prefs.hotkeys.capture_uses_printscreen()
                && same_chord(trimmed, &self.prefs.hotkeys.capture)
            {
                self.notice = Some(Notice::warning(
                    "La alternativa no puede ser el mismo atajo que «Capturar».",
                ));
                return;
            }
            // AltGr es Ctrl+Alt: si la combinación escribe un carácter en la
            // distribución activa, no se acepta sin una segunda pulsación.
            let altgr = crate::hotkey_host::Chord::parse(trimmed)
                .ok()
                .filter(|chord| {
                    chord.modifiers
                        & (crate::hotkey_host::MOD_CONTROL | crate::hotkey_host::MOD_ALT)
                        == (crate::hotkey_host::MOD_CONTROL | crate::hotkey_host::MOD_ALT)
                })
                .and_then(|chord| {
                    (self.layout_probe)(chord.vk).map(|character| (chord, character))
                });
            if let Some((_, character)) = altgr {
                if self.altgr_armed.as_ref() != Some(&(*field, trimmed.to_string())) {
                    self.altgr_armed = Some((*field, trimmed.to_string()));
                    let lang = match self.prefs.language {
                        Language::Es => crate::settings_texts::Lang::Es,
                        Language::En => crate::settings_texts::Lang::En,
                    };
                    let warning = crate::settings_texts::detail("settings.printscreen.altgr", lang)
                        .unwrap_or(
                            "«{chord}» escribe «{char}» (AltGr = Ctrl+Alt); confirma otra vez.",
                        )
                        .replace("{chord}", trimmed)
                        .replace("{char}", &character.to_string());
                    self.notice = Some(Notice::warning(format!(
                        "{warning} Pulsa otra vez para usarla igualmente."
                    )));
                    return;
                }
            }
            self.altgr_armed = None;
            // Elegir Impr Pant como atajo de captura también toma el ajuste de
            // Windows: se confirma antes, igual que el botón de la tarjeta.
            if *field == HotkeyField::Capture && chord_is_printscreen(trimmed) {
                if self.printscreen_confirm != Some(PrintScreenConfirm::Disable) {
                    self.printscreen_confirm = Some(PrintScreenConfirm::Disable);
                    self.pending = None;
                    self.notice = Some(Notice::info(
                        "Pulsa otra vez para confirmar que Capturador use Impr Pant.",
                    ));
                    return;
                }
                self.printscreen_confirm = None;
            } else {
                // Otro atajo deja sin sentido una confirmación de Impr Pant.
                self.printscreen_confirm = None;
            }
        }

        if let SettingsAction::SetHistoryRetention(retention) = &action
            && *retention == self.prefs.history_retention
        {
            return;
        }

        if action.is_runtime() {
            // El anfitrión resuelve estas acciones fuera de `preferences.json`;
            // su resultado llega con `set_status`, no con `sync`/`reject`.
            if self.reset_armed {
                self.notice = None;
            }
            self.reset_armed = false;
            self.capture = None;
            self.pending = None;
            (self.on_action)(action);
            return;
        }

        if matches!(&action, SettingsAction::ResetDefaults) && !self.reset_armed {
            self.reset_armed = true;
            self.notice = Some(Notice::info(
                "Restablecer valores: confirma con otra pulsación o Enter.",
            ));
            return;
        }

        self.reset_armed = false;
        self.capture = None;

        match &action {
            SettingsAction::SetTheme(theme) => self.prefs.theme = *theme,
            SettingsAction::SetLanguage(language) => self.prefs.language = *language,
            SettingsAction::SetAutoHidePanel(on) => self.prefs.auto_hide_panel = *on,
            SettingsAction::SetCaptureSound(on) => self.prefs.capture_sound = *on,
            SettingsAction::SetHotkey { field, value } => {
                field.set(&mut self.prefs.hotkeys, value.clone());
            }
            SettingsAction::SetHistoryRetention(retention) => {
                self.prefs.history_retention = *retention;
            }
            SettingsAction::ResetDefaults => {
                self.prefs = self.prefs.reset_user_defaults_preserving_printscreen();
            }
            SettingsAction::SetStartup(_)
            | SettingsAction::RefreshHistory
            | SettingsAction::PreviewHistoryDelete(_)
            | SettingsAction::ConfirmHistoryCleanup
            | SettingsAction::UseCapturadorForPrintScreen
            | SettingsAction::RevertPrintScreen
            | SettingsAction::UseAlternateCaptureShortcut
            | SettingsAction::CheckPrintScreenDelivery
            | SettingsAction::RetryPrintScreen
            | SettingsAction::RetakePrintScreen
            | SettingsAction::DiscardPrintScreenBackup => {}
            SettingsAction::Close => {}
        }

        self.notice = match &action {
            SettingsAction::ResetDefaults => Some(Notice::info(
                "Valores predeterminados restablecidos: tema del sistema, español y atajos originales.",
            )),
            SettingsAction::Close => self.notice.take(),
            _ => conflict_notice(&self.prefs),
        };

        self.pending = Some(action.clone());
        (self.on_action)(action);
    }

    /// El anfitrión confirma: `prefs` pasa a ser la copia confirmada y se
    /// limpian el pendiente y la captura en curso.
    pub fn sync(&mut self, prefs: Preferences) {
        self.confirmed = prefs.clone();
        self.prefs = prefs;
        self.pending = None;
        self.capture = None;
        self.reset_armed = false;
        self.altgr_armed = None;
        self.notice = conflict_notice(&self.prefs);
    }

    /// El anfitrión rechaza el último cambio: se vuelve a la copia confirmada
    /// (por ejemplo, porque Windows no pudo registrar el atajo).
    pub fn reject(&mut self, message: impl Into<String>) {
        self.prefs = self.confirmed.clone();
        self.pending = None;
        self.capture = None;
        self.reset_armed = false;
        self.altgr_armed = None;
        self.notice = Some(Notice::error(message));
    }

    // -- modelo de filas (puro, sin Rune) -----------------------------------
}

/// Texto de salida cuando la política de equipo retiene Impr Pant.
///
/// Delega en crate::printscreen::fallback_advice(): texto puro, sin registro ni
/// efectos, que no promete que el atajo alternativo funcione. Este panel solo
/// lo mostraba en la tarjeta de Impr Pant, retirada de Ajustes: se conserva
/// como contrato público (la banda del panel sigue explicando el bloqueo).
pub fn alternate_shortcut_advice() -> &'static str {
    crate::printscreen::fallback_advice()
}

/// `dark` del tema pedido, con `system` resolviéndose contra el sistema.
pub fn theme_is_dark(theme: Theme, system_dark: bool) -> bool {
    match theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => system_dark,
    }
}

/// Una única decisión de tema, compartida por el contenido dibujado y el
/// marco nativo (barra de título y bordes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeDecision {
    dark: bool,
    scheme: rune::ColorScheme,
}

impl ThemeDecision {
    /// `true` si el contenido se pinta con la paleta oscura.
    pub fn dark(self) -> bool {
        self.dark
    }

    /// Esquema que se pide al marco nativo.
    pub fn scheme(self) -> rune::ColorScheme {
        self.scheme
    }
}

/// Esquema nativo del tema pedido.
///
/// `System` se deja en `System` a propósito: Windows sigue entonces sus
/// propios cambios en vivo. Claro/Oscuro fuerzan el marco para que no se
/// quede con el del sistema.
pub fn theme_scheme(theme: Theme) -> rune::ColorScheme {
    match theme {
        Theme::Dark => rune::ColorScheme::Dark,
        Theme::Light => rune::ColorScheme::Light,
        Theme::System => rune::ColorScheme::System,
    }
}

/// Resuelve tema y sistema en una sola decisión inyectable.
///
/// `system_dark` solo se consulta para `Theme::System`; el esquema nativo
/// depende únicamente del tema pedido (ver [`theme_scheme`]).
pub fn resolve_theme(theme: Theme, system_dark: bool) -> ThemeDecision {
    ThemeDecision {
        dark: theme_is_dark(theme, system_dark),
        scheme: theme_scheme(theme),
    }
}

/// [`resolve_theme`] con la lectura real del SO en Windows.
///
/// `rune_system_dark` es `Cx::system_dark()` y queda como respaldo: en
/// pruebas no se lee el registro y `platform::system_theme_dark` devuelve ese
/// mismo valor, así que las pruebas siguen siendo inyectables.
pub fn resolve_theme_for(theme: Theme, rune_system_dark: bool) -> ThemeDecision {
    resolve_theme(theme, crate::platform::system_theme_dark(rune_system_dark))
}

// ---------------------------------------------------------------------------
// Modelo de filas (sin Rune)
// ---------------------------------------------------------------------------

fn conflict_notice(prefs: &Preferences) -> Option<Notice> {
    let conflict = all_hotkey_conflicts(&prefs.hotkeys).into_iter().next()?;
    Some(Notice::warning(format!(
        "Atajo repetido: «{}» está en «{}» y en «{}». La app no podrá registrar los dos; \
         cambia uno para evitarlo.",
        conflict.normalized,
        HotkeyField::label_for(conflict.first),
        HotkeyField::label_for(conflict.second)
    )))
}

/// Duplicados internos entre los atajos, incluida la alternativa **solo si
/// estará activa** (la captura es Impr Pant): si no se registra, no choca.
pub fn all_hotkey_conflicts(hotkeys: &Hotkeys) -> Vec<HotkeyConflict> {
    let mut conflicts = find_conflicts(hotkeys);
    if !hotkeys.capture_uses_printscreen() {
        return conflicts;
    }
    let fallback = hotkeys.capture_fallback.trim();
    if fallback.is_empty() {
        return conflicts;
    }
    let fields = [
        ("capture", hotkeys.capture.as_str()),
        ("session_toggle", hotkeys.session_toggle.as_str()),
        ("session_finish", hotkeys.session_finish.as_str()),
        ("save_batch", hotkeys.save_batch.as_str()),
    ];
    for (first, value) in fields {
        if same_chord(value, fallback) {
            conflicts.push(HotkeyConflict {
                first,
                second: "capture_fallback",
                normalized: fallback.to_string(),
            });
        }
    }
    conflicts
}

/// `true` si dos textos son el mismo atajo ya normalizado.
fn same_chord(first: &str, second: &str) -> bool {
    match (
        crate::hotkey_host::Chord::parse(first),
        crate::hotkey_host::Chord::parse(second),
    ) {
        (Ok(first), Ok(second)) => first == second,
        _ => first.trim().eq_ignore_ascii_case(second.trim()),
    }
}

/// `true` si el atajo es Impr Pant sin modificadores (la ruta del hilo).
fn chord_is_printscreen(value: &str) -> bool {
    crate::hotkey_host::Chord::parse(value).is_ok_and(|chord| chord.needs_thread_hotkey())
}

/// Valida sintaxis y reservas de un atajo antes de aceptarlo en Ajustes.
///
/// Impr Pant sin modificadores es válido (va al hilo propio); el resto pasa por
/// `hotkeys::validate_global`, que reserva `Ctrl+S` para la ventana.
fn validate_recorded_hotkey(value: &str) -> Result<(), String> {
    // Impr Pant sin modificadores es válido aunque `hotkeys::parse` exija
    // Ctrl o Alt: va al hilo propio. El resto se valida con el analizador de
    // Rune, que acepta más teclas que el registro de hilo.
    if crate::hotkey_host::Chord::parse(value).is_ok_and(|chord| chord.needs_thread_hotkey()) {
        return Ok(());
    }
    crate::hotkeys::validate_global(value).map_err(|error| error.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Captura de combinaciones (tecla -> especificación canónica)
// ---------------------------------------------------------------------------

/// Especificación canónica (`"ctrl+printscreen"`, `"f12"`, `"shift+enter"`) de
/// una pulsación, o `None` si la tecla no sirve como atajo (modificadores
/// solos, teclas multimedia, botones de navegador).
///
/// Los códigos que produce `Chord` son los que entiende el registro de atajos
/// (`Shortcut`/`Chord::parse`), no las etiquetas en español guardadas por
/// defecto. La app puede validar y revertir; aquí no se registra nada.
pub fn chord_spec_from_event(event: &KeyEvent) -> Option<String> {
    let key = match &event.key {
        Key::Text(content) => {
            let mut chars = content.chars();
            match (chars.next(), chars.next()) {
                (Some(character), None) => ChordKey::Char(character),
                _ => return None,
            }
        }
        Key::Command(character) => ChordKey::Char(*character),
        Key::Enter => ChordKey::Enter,
        Key::Tab => ChordKey::Tab,
        Key::Escape => ChordKey::Escape,
        Key::Backspace => ChordKey::Backspace,
        Key::Delete => ChordKey::Delete,
        Key::Insert => ChordKey::Insert,
        Key::Home => ChordKey::Home,
        Key::End => ChordKey::End,
        Key::PageUp => ChordKey::PageUp,
        Key::PageDown => ChordKey::PageDown,
        Key::Left => ChordKey::Left,
        Key::Right => ChordKey::Right,
        Key::Up => ChordKey::Up,
        Key::Down => ChordKey::Down,
        Key::PrintScreen => ChordKey::PrintScreen,
        Key::CapsLock => ChordKey::CapsLock,
        Key::NumLock => ChordKey::NumLock,
        Key::ScrollLock => ChordKey::ScrollLock,
        Key::ModeChange => ChordKey::ModeChange,
        Key::GroupNext => ChordKey::GroupNext,
        Key::Pause => ChordKey::Pause,
        Key::Function(number) => ChordKey::Function(*number),
        Key::ContextMenu => ChordKey::ContextMenu,
        Key::BrowserBack => ChordKey::BrowserBack,
        Key::BrowserForward => ChordKey::BrowserForward,
        // Modificadores solos, teclas multimedia y variantes futuras.
        _ => return None,
    };

    let mut chord = Chord::new(key);
    if event.mods.ctrl || event.mods.cmd {
        chord = chord.with(ChordMod::Ctrl);
    }
    if event.mods.alt {
        chord = chord.with(ChordMod::Alt);
    }
    if event.mods.shift {
        chord = chord.with(ChordMod::Shift);
    }
    if event.mods.logo {
        chord = chord.with(ChordMod::Super);
    }
    Some(chord.to_string())
}

// ---------------------------------------------------------------------------
// Claves de elementos (estables, para foco y pruebas sin escritorio)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Vista
// ---------------------------------------------------------------------------

/// Especificación de ventana. `init` usa [`Settings::default`] (callback
/// vacío) para vistas sin escritorio; el anfitrión inyecta preferencias y
/// callback sustituyéndolo con `App::init`.
fn scene_general(s: &mut Settings) {
    s.section = Section::General;
    s.status.hotkey_status = "Registro aceptado por Windows: 4/4 atajos.".into();
    s.status.startup_enabled = false;
}
fn scene_shortcuts(s: &mut Settings) {
    s.section = Section::Atajos;
    s.status.hotkey_status = "Registro aceptado por Windows: 4/4 atajos.".into();
}
fn scene_captures(s: &mut Settings) {
    s.section = Section::Capturas;
}
fn scene_files(s: &mut Settings) {
    s.section = Section::Archivos;
}
fn scene_history(s: &mut Settings) {
    s.section = Section::Historial;
    s.status.history_entries = 4;
    s.status.history_selected_ids = vec![2];
    s.status.history_notice = "4 copias verificadas; ninguna dañada.".into();
}
fn scene_privacy(s: &mut Settings) {
    s.section = Section::Privacidad;
}
fn scene_light(s: &mut Settings) {
    s.section = Section::General;
    s.prefs.theme = Theme::Light;
    s.confirmed.theme = Theme::Light;
    s.status.hotkey_status = "Registro aceptado por Windows: 4/4 atajos.".into();
}

/// Especificación de la ventana de Ajustes.
///
/// La vista es la declarativa de crate::settings_view (SET-01); el estado sigue
/// siendo Settings, y las escenas headless y on_key no cambian. La vista de este
/// módulo (view) se conserva como respaldo y para las pruebas sin escritorio.
pub fn spec() -> AppSpec<Settings> {
    AppSpec {
        min_size: Some((640.0, 480.0)),
        scenes: &[
            ("general", scene_general),
            ("atajos", scene_shortcuts),
            ("capturas", scene_captures),
            ("archivos", scene_files),
            ("historial", scene_history),
            ("privacidad", scene_privacy),
            ("claro", scene_light),
        ],
        on_key: Some(window_key),
        ..AppSpec::new(
            "Ajustes de Capturador",
            (800.0, 640.0),
            Settings::default,
            crate::settings_view::view,
        )
    }
}

fn window_key(s: &mut Settings, event: &KeyEvent, _tx: &mut Tx) -> bool {
    if !matches!(&event.key, Key::Escape) {
        return false;
    }
    // Esc resuelve estados transitorios antes de cerrar; la fila enfocada ya
    // consume su propio caso, esto cubre el resto.
    //
    // Un popup de elección abierto se lleva el primer Escape: el popup ya lo
    // intercepta con `El::on_escape` (que corre antes que este `on_key`), y esta
    // guarda cubre el fotograma en que todavía no está montado.
    if s.open_choice.is_some() {
        s.close_choice();
        return true;
    }
    if s.capture.is_some() {
        s.cancel_capture();
        return true;
    }
    if s.reset_armed {
        s.reset_armed = false;
        s.set_notice(NoticeKind::Info, "Restablecimiento cancelado.");
        return true;
    }
    s.dispatch(SettingsAction::Close);
    true
}

// ---------------------------------------------------------------------------
// Pruebas (sin escritorio ni archivos; el hub puede ejecutarlas con cargo test)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Mods, Runtime};
    use std::sync::Mutex;

    fn recorder() -> (OnAction, Arc<Mutex<Vec<SettingsAction>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink = log.clone();
        let on_action: OnAction = Arc::new(move |action| {
            sink.lock().unwrap().push(action);
        });
        (on_action, log)
    }

    fn event(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[test]
    fn defaults_are_system_spanish_and_stable() {
        let settings = Settings::default();
        assert_eq!(settings.preferences().theme, Theme::System);
        assert_eq!(settings.preferences().language, Language::Es);
        assert_eq!(settings.preferences().hotkeys.capture, "Impr Pant");
        assert_eq!(settings.section(), Section::General);
        assert!(settings.notice().is_none());
        assert!(settings.pending().is_none());
        assert!(settings.capturing().is_none());
        assert!(settings.conflicts().is_empty());
        assert!(
            !settings.is_dark(false) && settings.is_dark(true),
            "system sigue al sistema inyectado"
        );
        assert!(settings.preferences().history_retention.is_disabled());
        assert!(!settings.preferences().auto_hide_panel);
        assert!(settings.preferences().capture_sound);
    }

    #[test]
    fn theme_resolution_honours_preference_then_system() {
        assert!(theme_is_dark(Theme::Dark, false));
        assert!(theme_is_dark(Theme::Dark, true));
        assert!(!theme_is_dark(Theme::Light, true));
        assert!(!theme_is_dark(Theme::Light, false));
        assert!(theme_is_dark(Theme::System, true));
        assert!(!theme_is_dark(Theme::System, false));
    }

    #[test]
    fn system_theme_resolves_only_from_the_injected_value() {
        for system_dark in [false, true] {
            let decision = resolve_theme(Theme::System, system_dark);
            assert_eq!(decision.dark(), system_dark);
            assert_eq!(
                decision.scheme(),
                rune::ColorScheme::System,
                "Sistema deja el marco al SO para que siga sus cambios"
            );
        }
    }

    #[test]
    fn explicit_themes_ignore_the_system_value_and_pin_the_frame() {
        for system_dark in [false, true] {
            for (theme, scheme) in [
                (Theme::Dark, rune::ColorScheme::Dark),
                (Theme::Light, rune::ColorScheme::Light),
            ] {
                let decision = resolve_theme(theme, system_dark);
                assert_eq!(
                    decision.dark(),
                    theme == Theme::Dark,
                    "{theme:?} no debe mirar el sistema ({system_dark})"
                );
                assert_eq!(
                    decision.scheme(),
                    scheme,
                    "el marco se fuerza con {theme:?}"
                );
            }
        }
    }

    /// Falla si contenido y marco vuelven a resolver el mismo tema de forma
    /// distinta: la paleta (is_dark) y el esquema nativo salen de la misma
    /// decisión para los tres temas y ambos valores del sistema.
    #[test]
    fn content_and_chrome_cannot_resolve_the_same_theme_differently() {
        for theme in Theme::ALL {
            for system_dark in [false, true] {
                let decision = resolve_theme(theme, system_dark);
                let chrome_dark = match decision.scheme() {
                    rune::ColorScheme::Dark => true,
                    rune::ColorScheme::Light => false,
                    rune::ColorScheme::System => system_dark,
                };
                assert_eq!(
                    decision.dark(),
                    chrome_dark,
                    "contenido y marco discrepan: {theme:?}, sistema oscuro={system_dark}"
                );
                let mut settings = Settings::default();
                settings.dispatch(SettingsAction::SetTheme(theme));
                assert_eq!(
                    settings.is_dark(system_dark),
                    decision.dark(),
                    "Ajustes no comparte la decisión: {theme:?}, sistema oscuro={system_dark}"
                );
                assert_eq!(theme_scheme(theme), decision.scheme());
            }
        }
    }

    /// En pruebas el valor del SO es el inyectado: `system_theme_dark` no
    /// consulta el registro real.
    #[test]
    fn resolve_theme_for_stays_injectable_in_tests() {
        for system_dark in [false, true] {
            for theme in Theme::ALL {
                assert_eq!(
                    resolve_theme_for(theme, system_dark),
                    resolve_theme(theme, system_dark)
                );
            }
        }
    }

    #[test]
    fn actions_apply_optimistically_and_notify_the_host() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        settings.dispatch(SettingsAction::SetTheme(Theme::Light));
        assert_eq!(settings.preferences().theme, Theme::Light);
        assert_eq!(
            settings.pending(),
            Some(&SettingsAction::SetTheme(Theme::Light))
        );
        assert!(!settings.is_dark(true), "claro gana al sistema oscuro");
        settings.dispatch(SettingsAction::SetLanguage(Language::En));
        settings.dispatch(SettingsAction::SetAutoHidePanel(true));
        assert_eq!(settings.preferences().language, Language::En);
        assert!(settings.preferences().auto_hide_panel);

        assert_eq!(log.lock().unwrap().len(), 3);
    }

    /// Los cuatro campos de retención se aplican de forma optimista y emiten
    /// UNA acción por cambio; la vista declarativa es la que pinta las filas.
    #[test]
    fn retention_actions_dispatch_one_action_per_change() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        let mut retention = settings.preferences().history_retention;
        retention.max_age_days = Some(90);
        settings.dispatch(SettingsAction::SetHistoryRetention(retention));
        assert_eq!(
            settings.preferences().history_retention.max_age_days,
            Some(90)
        );
        assert!(matches!(
            settings.pending(),
            Some(SettingsAction::SetHistoryRetention(value)) if value.max_age_days == Some(90)
        ));
        assert_eq!(log.lock().unwrap().len(), 1);

        retention.max_entries = Some(500);
        settings.dispatch(SettingsAction::SetHistoryRetention(retention));
        assert_eq!(
            settings.preferences().history_retention.max_entries,
            Some(500)
        );
        assert_eq!(log.lock().unwrap().len(), 2);

        let current = settings.preferences().clone();
        settings.sync(current);
        retention.max_total_mb = Some(2048);
        settings.dispatch(SettingsAction::SetHistoryRetention(retention));
        assert_eq!(
            settings.preferences().history_retention.max_total_mb,
            Some(2048)
        );
        assert_eq!(log.lock().unwrap().len(), 3);
    }

    #[test]
    fn empty_hotkey_is_rejected_without_emitting() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        let before = settings.preferences().hotkeys.clone();

        settings.dispatch(SettingsAction::SetHotkey {
            field: HotkeyField::Capture,
            value: "   ".into(),
        });

        assert_eq!(settings.preferences().hotkeys, before);
        assert!(log.lock().unwrap().is_empty());
        assert_eq!(
            settings.notice().map(|notice| notice.kind),
            Some(NoticeKind::Warning)
        );
    }

    #[test]
    fn duplicate_hotkeys_are_reported_but_applied() {
        let (on_action, _log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        settings.dispatch(SettingsAction::SetHotkey {
            field: HotkeyField::Capture,
            value: "ctrl+impr pant".into(),
        });

        assert_eq!(
            settings.preferences().hotkeys.capture,
            "ctrl+impr pant",
            "el panel no bloquea: quien registra y revierte es la app"
        );
        let conflicts = settings.conflicts();
        assert_eq!(conflicts.len(), 1);
        let notice = settings.notice().expect("aviso de conflicto");
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(notice.text.contains("Capturar"));
        assert!(notice.text.contains("Iniciar o capturar en sesión"));
    }

    #[test]
    fn reset_defaults_needs_two_presses_and_disarms_on_navigation() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(
            Preferences {
                theme: Theme::Light,
                language: Language::En,
                ..Preferences::default()
            },
            on_action,
        );

        settings.dispatch(SettingsAction::ResetDefaults);
        assert_eq!(settings.preferences().theme, Theme::Light);
        assert!(log.lock().unwrap().is_empty());
        assert_eq!(
            settings.notice().map(|notice| notice.kind),
            Some(NoticeKind::Info)
        );

        settings.select(Section::Apariencia);
        assert_eq!(
            settings.preferences().theme,
            Theme::Light,
            "cambiar de apartado desarma la confirmación"
        );
        assert!(log.lock().unwrap().is_empty());

        settings.dispatch(SettingsAction::ResetDefaults);
        settings.dispatch(SettingsAction::ResetDefaults);
        assert_eq!(settings.preferences().theme, Theme::System);
        assert_eq!(settings.preferences().language, Language::Es);
        assert_eq!(
            log.lock().unwrap().last(),
            Some(&SettingsAction::ResetDefaults)
        );
    }

    #[test]
    fn reset_defaults_preserves_printscreen_backup_and_restores_capture_and_fallback() {
        use crate::preferences::{PrintScreenChange, PrintScreenOrigin};

        let (on_action, _log) = recorder();
        let preferences = Preferences {
            language: Language::En,
            theme: Theme::Dark,
            hotkeys: Hotkeys {
                capture: "Ctrl+Alt+C".into(),
                capture_fallback: "Ctrl+Alt+X".into(),
                session_toggle: "Ctrl+F9".into(),
                session_finish: "Ctrl+F10".into(),
                save_batch: "Ctrl+F11".into(),
            },
            printscreen_previous: Some(1),
            printscreen_was_present: true,
            printscreen_backup_active: true,
            printscreen_written_value: Some(0),
            printscreen_origin: Some(PrintScreenOrigin::Installer),
            printscreen_changed_at: Some(1_700_000_000),
            printscreen_last_change: Some(PrintScreenChange::Applied),
            ..Preferences::default()
        };
        let mut settings = Settings::with_preferences(preferences, on_action);

        settings.dispatch(SettingsAction::ResetDefaults);
        settings.dispatch(SettingsAction::ResetDefaults);

        let reset = settings.preferences();
        assert_eq!(reset.language, Language::Es);
        assert_eq!(reset.theme, Theme::System);
        assert_eq!(reset.hotkeys, Hotkeys::default());
        assert_eq!(reset.hotkeys.capture, "Impr Pant");
        assert_eq!(reset.hotkeys.capture_fallback, "Ctrl+Alt+C");
        assert_eq!(reset.printscreen_previous, Some(1));
        assert!(reset.printscreen_was_present);
        assert!(reset.printscreen_backup_active);
        assert_eq!(reset.printscreen_written_value, Some(0));
        assert_eq!(reset.printscreen_origin, Some(PrintScreenOrigin::Installer));
        assert_eq!(reset.printscreen_changed_at, Some(1_700_000_000));
        assert_eq!(
            reset.printscreen_last_change,
            Some(PrintScreenChange::Applied)
        );
    }
    #[test]
    fn sync_confirms_and_reject_reverts() {
        let (on_action, _log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        let confirmed = Preferences {
            theme: Theme::System,
            ..Preferences::default()
        };
        settings.dispatch(SettingsAction::SetTheme(Theme::Light));
        settings.sync(confirmed.clone());
        assert_eq!(settings.confirmed(), &confirmed);
        assert_eq!(settings.preferences(), &confirmed);
        assert!(settings.pending().is_none());

        settings.dispatch(SettingsAction::SetTheme(Theme::Dark));
        settings.reject("Windows no pudo registrar el atajo");
        assert_eq!(settings.preferences(), &confirmed);
        assert_eq!(
            settings.notice().map(|notice| notice.kind),
            Some(NoticeKind::Error)
        );
        assert_eq!(
            settings.notice().map(|notice| notice.text.as_str()),
            Some("Windows no pudo registrar el atajo")
        );
    }

    #[test]

    fn sections_wrap_around() {
        assert_eq!(Section::General.offset(-1), Section::Archivos);
        assert_eq!(Section::Archivos.offset(1), Section::General);
        assert_eq!(Section::Apariencia.offset(2), Section::Archivos);
        // Los alias se resuelven antes de desplazarse.
        assert_eq!(Section::Privacidad.offset(1), Section::Capturas);
    }

    #[test]
    fn chord_specs_are_canonical_and_reject_useless_keys() {
        assert_eq!(
            chord_spec_from_event(&event(Key::PrintScreen, Mods::default())).as_deref(),
            Some("printscreen")
        );
        assert_eq!(
            chord_spec_from_event(&event(
                Key::PrintScreen,
                Mods {
                    ctrl: true,
                    cmd: true,
                    ..Mods::default()
                }
            ))
            .as_deref(),
            Some("ctrl+printscreen")
        );
        assert_eq!(
            chord_spec_from_event(&event(
                Key::Function(12),
                Mods {
                    shift: true,
                    ..Mods::default()
                }
            ))
            .as_deref(),
            Some("shift+f12")
        );
        assert_eq!(
            chord_spec_from_event(&event(Key::Text("s".into()), Mods::default())).as_deref(),
            Some("s")
        );
        assert_eq!(
            chord_spec_from_event(&event(Key::Text(" ".into()), Mods::default())).as_deref(),
            Some("space")
        );
        assert!(chord_spec_from_event(&event(Key::Text("ab".into()), Mods::default())).is_none());
        assert!(
            chord_spec_from_event(&event(
                Key::Media(rune::MediaKey::PlayPause),
                Mods::default()
            ))
            .is_none()
        );
    }

    #[test]
    fn runtime_actions_are_forwarded_without_touching_preferences() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        let before = settings.preferences().clone();

        for action in [
            SettingsAction::RefreshHistory,
            SettingsAction::PreviewHistoryDelete(vec![3, 5]),
            SettingsAction::ConfirmHistoryCleanup,
        ] {
            assert!(action.is_runtime());
            settings.dispatch(action);
        }

        assert_eq!(settings.preferences(), &before);
        assert!(settings.pending().is_none());
        assert_eq!(log.lock().unwrap().len(), 3);
    }

    #[test]
    fn status_is_informational_and_does_not_touch_preferences() {
        let mut settings = Settings::default();
        let before = settings.preferences().clone();
        settings.set_status(RuntimeStatus {
            busy: true,
            history_entries: 2,
            ..RuntimeStatus::default()
        });
        assert_eq!(settings.preferences(), &before);
        assert!(settings.status().busy);
        assert_eq!(settings.status().history_entries, 2);
    }

    /// El interruptor de este panel legacy tenía el orden de hijos invertido
    /// (knob primero con on=true, a la izquierda). La prueba fija el orden
    /// correcto: knob al final cuando está activo, primero cuando no, sin
    /// tocar colores ni lógica.

    #[test]
    fn printscreen_change_needs_confirmation_before_emitting() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);

        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert!(log.lock().unwrap().is_empty(), "armar no emite");
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Disable)
        );
        assert!(settings.pending().is_none(), "armar no deja pendiente");

        settings.cancel_printscreen_confirm();
        assert_eq!(settings.printscreen_confirm(), None);

        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert_eq!(
            log.lock().unwrap().as_slice(),
            &[SettingsAction::UseCapturadorForPrintScreen],
            "la segunda pulsación emite una sola acción"
        );
        assert_eq!(settings.printscreen_confirm(), None);
    }

    #[test]
    fn printscreen_actions_stay_runtime_and_do_not_touch_preferences() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.select(Section::Capturas);

        // Las acciones siguen siendo de runtime y no tocan preferencias.
        let before = settings.preferences().clone();
        for action in [
            SettingsAction::UseCapturadorForPrintScreen,
            SettingsAction::RevertPrintScreen,
            SettingsAction::UseAlternateCaptureShortcut,
        ] {
            assert!(action.is_runtime());
        }

        // Cambiar Impr Pant exige confirmación: armar no emite, cancelar no
        // emite y la segunda pulsación emite exactamente una vez.
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Disable),
            "la primera pulsación arma el diálogo"
        );
        assert!(log.lock().unwrap().is_empty(), "armar no emite");
        settings.cancel_printscreen_confirm();
        assert_eq!(settings.printscreen_confirm(), None);
        assert!(log.lock().unwrap().is_empty(), "cancelar no emite");
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        settings.dispatch(SettingsAction::UseCapturadorForPrintScreen);
        assert_eq!(settings.printscreen_confirm(), None);

        // Revertir sigue el mismo flujo de doble pulsación.
        settings.dispatch(SettingsAction::RevertPrintScreen);
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Restore)
        );
        assert_eq!(log.lock().unwrap().len(), 1, "armar la reversión no emite");
        settings.dispatch(SettingsAction::RevertPrintScreen);

        // La alternativa no pide confirmación.
        settings.dispatch(SettingsAction::UseAlternateCaptureShortcut);

        assert_eq!(settings.preferences(), &before);
        assert!(settings.pending().is_none());
        assert_eq!(
            log.lock().unwrap().as_slice(),
            &[
                SettingsAction::UseCapturadorForPrintScreen,
                SettingsAction::RevertPrintScreen,
                SettingsAction::UseAlternateCaptureShortcut,
            ]
        );
    }

    /// Textos dibujados dentro del elemento con clave `key` (incluidos sus
    /// descendientes), leídos del último fotograma headless.
    fn texts_under(runtime: &Runtime<Settings>, key: &str) -> Vec<String> {
        let elements = runtime.elements();
        let Some(root) = elements
            .iter()
            .position(|element| element.key.as_deref() == Some(key))
        else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (index, element) in elements.iter().enumerate() {
            let mut cursor = Some(index);
            while let Some(current) = cursor {
                if current == root {
                    if let Some(drawn) = &element.text {
                        found.push(drawn.clone());
                    }
                    break;
                }
                cursor = elements[current].parent;
            }
        }
        found
    }

    #[test]
    fn printscreen_phase_needs_the_host_report_and_the_policy() {
        assert_eq!(
            Settings::default().printscreen_phase(),
            PrintScreenPhase::Unknown
        );

        let mut settings = Settings::default();
        settings.set_status(RuntimeStatus {
            printscreen_status: "Impr Pant está asignado a Recortes.".into(),
            printscreen_needs_fix: true,
            ..RuntimeStatus::default()
        });
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::NeedsFix);
        assert!(PrintScreenPhase::NeedsFix.can_apply());
        assert_eq!(
            PrintScreenPhase::NeedsFix.action_label(),
            "Usar Capturador para Impr Pant"
        );

        settings.set_status(RuntimeStatus {
            printscreen_status: "Impr Pant está disponible para Capturador.".into(),
            ..RuntimeStatus::default()
        });
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::Configured);
        assert!(!PrintScreenPhase::Configured.can_apply());
        assert_eq!(
            PrintScreenPhase::Configured.action_label(),
            "Ya está configurado"
        );

        settings.set_status(RuntimeStatus {
            printscreen_status: "No se pudo leer el ajuste de Impr Pant: código 5".into(),
            ..RuntimeStatus::default()
        });
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::Unavailable);
        assert!(!PrintScreenPhase::Unavailable.can_apply());

        // La política manda aunque el ajuste se pueda leer y necesite arreglo.
        settings.set_status(RuntimeStatus {
            printscreen_status: "Impr Pant está asignado a Recortes.".into(),
            printscreen_needs_fix: true,
            ..RuntimeStatus::default()
        });
        settings.set_printscreen_policy_blocked(true);
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::Blocked);
        assert!(!PrintScreenPhase::Blocked.can_apply());
        assert_eq!(
            PrintScreenPhase::Blocked.action_label(),
            "Bloqueado por política"
        );
        settings.set_printscreen_policy_blocked(false);
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::NeedsFix);

        // También se reconoce el bloqueo por la etiqueta del anfitrión, sin que
        // haya llamado al setter.
        settings.set_status(RuntimeStatus {
            printscreen_status: "La directiva de equipo bloquea Impr Pant: no es interceptable."
                .into(),
            printscreen_needs_fix: true,
            ..RuntimeStatus::default()
        });
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::Blocked);

        // «Sin consultar» del anfitrión también es Unknown.
        settings.set_status(RuntimeStatus {
            printscreen_status: "Sin consultar".into(),
            ..RuntimeStatus::default()
        });
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::Unknown);
    }

    #[test]
    fn alternate_shortcut_advice_stays_honest() {
        // Texto público que antes usaba la tarjeta de Impr Pant: se conserva
        // como contrato y sigue sin prometer éxito ni pedir elevación.
        let advice = alternate_shortcut_advice();
        assert!(advice.contains("Ctrl+Alt+X"), "{advice}");
        assert!(advice.contains("ninguna aplicación"), "{advice}");
        assert!(advice.contains("puede seguir sin funcionar"), "{advice}");
        assert!(!advice.contains("garantizado"));
        assert!(!advice.contains("administrador"));
    }

    #[test]
    fn printscreen_signout_follows_the_host() {
        let mut settings = Settings::default();
        settings.select(Section::Capturas);

        // Aplicado y reversible con el valor ya en 0: pide cerrar sesión.
        settings.set_status(RuntimeStatus {
            printscreen_status: "Impr Pant está disponible para Capturador.".into(),
            printscreen_can_revert: true,
            printscreen_notice: "Impr Pant asignado a Capturador.".into(),
            ..RuntimeStatus::default()
        });
        assert!(settings.printscreen_requires_signout());

        // El aviso del anfitrión también lo pide aunque aún falte el arreglo.
        settings.set_status(RuntimeStatus {
            printscreen_status: "Impr Pant está asignado a Recortes.".into(),
            printscreen_needs_fix: true,
            printscreen_notice: "Cambio escrito; cierra sesión y vuelve a entrar.".into(),
            ..RuntimeStatus::default()
        });
        assert!(settings.printscreen_requires_signout());

        // Sin cambio aplicado ni aviso no se pide cerrar sesión.
        settings.set_status(RuntimeStatus {
            printscreen_status: "Impr Pant está asignado a Recortes.".into(),
            printscreen_needs_fix: true,
            ..RuntimeStatus::default()
        });
        assert!(!settings.printscreen_requires_signout());
    }

    // -- desplegables de elección (DROP-01) --------------------------------

    #[test]
    fn open_choice_survives_sync_and_reject_but_not_a_section_change() {
        let (on_action, _log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.open_choice_at(Section::General, "idioma", 1);
        assert_eq!(
            settings.open_choice(),
            Some(OpenChoice {
                section: Section::General,
                row: "idioma",
                highlight: 1,
            })
        );

        // Confirmar o rechazar no cierra el popup: no es un estado del control.
        settings.sync(Preferences::default());
        assert_eq!(settings.open_choice().map(|open| open.row), Some("idioma"));
        settings.reject("No se pudo guardar");
        assert_eq!(settings.open_choice().map(|open| open.row), Some("idioma"));

        // Cambiar de apartado invalida la fila y cierra el popup.
        settings.select(Section::Apariencia);
        assert_eq!(settings.open_choice(), None);
        settings.open_choice_at(Section::Apariencia, "tema", 0);
        settings.show_section(Section::General);
        assert_eq!(settings.open_choice(), None);
    }

    #[test]
    fn toggle_choice_opens_closes_and_keeps_a_single_popup() {
        let mut settings = Settings::default();
        settings.toggle_choice(Section::General, "idioma", 0);
        assert_eq!(
            settings.open_choice(),
            Some(OpenChoice {
                section: Section::General,
                row: "idioma",
                highlight: 0,
            })
        );

        // Abrir otra fila cierra la anterior: solo hay un popup.
        settings.toggle_choice(Section::Apariencia, "tema", 2);
        assert_eq!(
            settings
                .open_choice()
                .map(|open| (open.row, open.highlight)),
            Some(("tema", 2))
        );

        // La misma fila otra vez lo cierra (toggle).
        settings.toggle_choice(Section::Apariencia, "tema", 2);
        assert_eq!(settings.open_choice(), None);

        settings.close_choice();
        assert_eq!(settings.open_choice(), None, "cerrar es idempotente");
    }

    #[test]
    fn move_choice_wraps_and_never_emits_an_action() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.open_choice_at(Section::Apariencia, "tema", 0);
        settings.move_choice(-1, 3);
        assert_eq!(settings.open_choice().map(|open| open.highlight), Some(2));
        settings.move_choice(1, 3);
        assert_eq!(settings.open_choice().map(|open| open.highlight), Some(0));
        settings.move_choice(5, 3);
        assert_eq!(settings.open_choice().map(|open| open.highlight), Some(2));
        settings.move_choice(0, 0);
        assert_eq!(
            settings.open_choice().map(|open| open.highlight),
            Some(2),
            "sin opciones el resaltado no se mueve"
        );
        assert_eq!(settings.preferences().theme, Theme::System);
        assert!(
            log.lock().unwrap().is_empty(),
            "mover el resaltado no emite"
        );
    }

    #[test]
    fn escape_closes_the_popup_before_closing_the_window() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.open_choice_at(Section::Apariencia, "tema", 1);
        let mut tx = Tx::default();

        assert!(window_key(
            &mut settings,
            &event(Key::Escape, Mods::default()),
            &mut tx
        ));
        assert_eq!(settings.open_choice(), None, "Esc cierra el popup");
        assert!(
            log.lock().unwrap().is_empty(),
            "con el popup abierto, Esc no cierra la ventana"
        );

        // Sin popup, Esc vuelve a cerrar la ventana.
        assert!(window_key(
            &mut settings,
            &event(Key::Escape, Mods::default()),
            &mut tx
        ));
        assert_eq!(log.lock().unwrap().as_slice(), [SettingsAction::Close]);
    }

    // -- integración con la vista declarativa (settings_view, SET-01) --------

    fn declarative_model(s: &Settings, section: Section) -> crate::settings_view::Model {
        let state = crate::settings_view::SettingsViewState::new(section);
        crate::settings_view::SettingsView::model(s, &state)
    }

    #[test]
    fn spec_mounts_the_declarative_view_with_the_same_state_and_scenes() {
        let spec = spec();
        assert_eq!(spec.title, "Ajustes de Capturador");
        assert_eq!(spec.size, (800.0, 640.0));
        assert_eq!(spec.min_size, Some((640.0, 480.0)));
        assert!(
            spec.on_key.is_some(),
            "Esc sigue resolviéndose en settings.rs"
        );

        // La dirección de una función no identifica la vista (dos unidades de
        // codegen pueden dar direcciones distintas o repetidas), así que la spec
        // se verifica por comportamiento: estado inicial real y árbol pintado
        // con el view de la propia spec.
        let mut initialized = (spec.init)();
        assert_eq!(initialized.preferences().theme, Theme::System);
        assert_eq!(initialized.preferences().language, Language::Es);
        assert_eq!(initialized.section(), Section::General);
        assert!(initialized.notice().is_none(), "abre sin avisos");
        assert!(
            initialized.pending().is_none(),
            "abre sin cambios pendientes"
        );

        // view: la ventana monta la vista declarativa. Se comprueba con lo que
        // esa vista pinta y la de respaldo no: la fila de pie «Cerrar» (solo
        // existe en settings_view) y la etiqueta del catálogo en inglés (la de
        // respaldo está escrita en español).
        initialized.dispatch(SettingsAction::SetLanguage(Language::En));
        initialized.select(Section::Archivos);
        let model = declarative_model(&initialized, Section::Archivos);
        assert!(!model.is_empty(), "el apartado Archivos no tiene filas");

        let mut runtime = Runtime::new(initialized, spec.view, spec.size, Env::new(true, 1.0));
        runtime.frame(0.0);

        let nav = crate::settings_view::nav_key(Section::Archivos);
        assert!(runtime.find(&nav).is_some(), "falta la barra lateral");
        let nav_texts = texts_under(&runtime, &nav);
        assert!(
            nav_texts.iter().any(|text| text == "Files and history"),
            "la ventana no habla el catálogo EN: {nav_texts:?}"
        );
        assert!(
            !nav_texts.iter().any(|text| text == "Archivos"),
            "la ventana pinta la etiqueta de la vista de respaldo: {nav_texts:?}"
        );

        let pane = crate::settings_view::pane_key(Section::Archivos);
        assert!(runtime.find(&pane).is_some(), "falta el panel de contenido");
        for row in model.rows() {
            let key = crate::settings_view::row_key(Section::Archivos, row.id);
            assert!(runtime.find(&key).is_some(), "falta la fila {key}");
        }
        let close = crate::settings_view::row_key(Section::Archivos, "cerrar");
        assert!(
            runtime.find(&close).is_none(),
            "la vista declarativa ya no pinta la fila Cerrar"
        );

        // Escenas: nombres declarados y efecto real de cada función, pintado
        // por el view de la spec en su apartado.
        let declared = spec
            .scenes
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<_>>();
        assert_eq!(
            declared,
            [
                "general",
                "atajos",
                "capturas",
                "archivos",
                "historial",
                "privacidad",
                "claro",
            ]
        );
        for &(name, scene) in spec.scenes {
            let mut settings = Settings::default();
            scene(&mut settings);
            let section = settings.section();
            let model = declarative_model(&settings, section);
            assert!(
                !model.is_empty(),
                "la escena {name} deja el apartado {} sin filas",
                section.id()
            );
            let first = crate::settings_view::row_key(section, model.rows().next().unwrap().id);
            let mut runtime = Runtime::new(settings, spec.view, spec.size, Env::new(true, 1.0));
            runtime.frame(0.0);
            assert!(
                runtime
                    .find(&crate::settings_view::nav_key(section))
                    .is_some(),
                "la escena {name} no pinta la barra lateral del apartado {}",
                section.id()
            );
            assert!(
                runtime.find(&first).is_some(),
                "la escena {name} no pinta la fila {first}"
            );
        }

        // Las claves de elemento siguen siendo las mismas en ambos módulos.
        for section in Section::ALL {
            assert_eq!(
                crate::settings_view::row_key(section, "capture"),
                crate::settings_view::row_key(section, "capture")
            );
            assert_eq!(
                crate::settings_view::pane_key(section),
                crate::settings_view::pane_key(section)
            );
            assert_eq!(
                crate::settings_view::nav_key(section),
                crate::settings_view::nav_key(section)
            );
        }
    }

    #[test]
    fn the_printscreen_card_returns_with_its_new_scope() {
        let mut settings = Settings::default();
        settings.select(Section::Capturas);
        settings.set_status(RuntimeStatus {
            printscreen_status: "Impr Pant está asignado a Recortes.".into(),
            printscreen_summary: Some(crate::printscreen::Summary::Snipping),
            printscreen_needs_fix: true,
            printscreen_can_revert: true,
            printscreen_previous: Some(1),
            printscreen_was_present: true,
            printscreen_written: Some(0),
            printscreen_notice: "Aplicado; cierra sesión y vuelve a entrar.".into(),
            hotkey_status: "Registro aceptado por Windows: 4/4 atajos.".into(),
            ..RuntimeStatus::default()
        });

        // La tarjeta vuelve con estado, entrega y respaldo; las filas del
        // diálogo antiguo no.
        let model = declarative_model(&settings, Section::Capturas);
        assert!(model.cards.iter().any(|card| card.id == "printscreen"));
        for id in [
            "printscreen-estado",
            "printscreen-entrega",
            "printscreen-respaldo",
            "printscreen-restaurar",
        ] {
            assert!(model.find(id).is_some(), "falta la fila {id}");
        }
        for id in ["impr-pant", "impr-pant-si", "impr-pant-cancelar"] {
            assert!(model.find(id).is_none(), "reaparece la fila vieja {id}");
        }

        // Render real de la ventana (vista declarativa) en modo headless.
        let mut runtime = Runtime::new(
            settings,
            crate::settings_view::view,
            (800.0, 1200.0),
            Env::new(true, 1.0),
        );
        runtime.frame(0.0);
        assert!(
            runtime
                .find(&crate::settings_view::nav_key(Section::Capturas))
                .is_some(),
            "falta la barra lateral"
        );
        let key = crate::settings_view::row_key(Section::Capturas, "printscreen-estado");
        assert!(runtime.find(&key).is_some(), "no se pinta {key}");
        assert!(
            runtime.find("printscreen-nota").is_some(),
            "falta la nota de cierre de sesión de la tarjeta"
        );
    }

    #[test]
    fn team_policy_still_wins_over_the_host_report() {
        let mut settings = Settings::default();
        settings.set_status(RuntimeStatus {
            printscreen_status: "Impr Pant está asignado a Recortes.".into(),
            printscreen_needs_fix: true,
            ..RuntimeStatus::default()
        });
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::NeedsFix);
        settings.set_printscreen_policy_blocked(true);
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::Blocked);
        assert!(!PrintScreenPhase::Blocked.can_apply());
        settings.set_printscreen_policy_blocked(false);
        assert_eq!(settings.printscreen_phase(), PrintScreenPhase::NeedsFix);
    }

    #[test]
    fn choosing_print_screen_as_capture_needs_a_second_press() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(
            Preferences {
                hotkeys: Hotkeys {
                    capture: "Ctrl+Alt+C".into(),
                    ..Hotkeys::default()
                },
                ..Preferences::default()
            },
            on_action,
        );
        settings.set_layout_probe(Arc::new(|_| None));
        let action = SettingsAction::SetHotkey {
            field: HotkeyField::Capture,
            value: "Impr Pant".into(),
        };
        settings.dispatch(action.clone());
        assert_eq!(settings.preferences().hotkeys.capture, "Ctrl+Alt+C");
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Disable)
        );
        assert!(log.lock().unwrap().is_empty(), "la primera solo arma");
        settings.dispatch(action);
        assert_eq!(settings.preferences().hotkeys.capture, "Impr Pant");
        assert_eq!(settings.printscreen_confirm(), None);
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn altgr_character_needs_an_explicit_second_press() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        // Tabla inyectada: no se simula entrada ni se depende del teclado real.
        settings.set_layout_probe(Arc::new(|vk| (vk == u16::from(b'E')).then_some('€')));
        let action = SettingsAction::SetHotkey {
            field: HotkeyField::CaptureFallback,
            value: "Ctrl+Alt+E".into(),
        };
        settings.dispatch(action.clone());
        assert_eq!(
            settings.preferences().hotkeys.capture_fallback,
            "Ctrl+Alt+C",
            "Ctrl+Alt+E escribe € y no se acepta a la primera"
        );
        let notice = settings.notice().expect("aviso de AltGr");
        assert_eq!(notice.kind, NoticeKind::Warning);
        assert!(notice.text.contains('€'));
        assert!(log.lock().unwrap().is_empty());
        settings.dispatch(action);
        assert_eq!(
            settings.preferences().hotkeys.capture_fallback,
            "Ctrl+Alt+E"
        );
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_fallback_counts_as_a_conflict_only_while_it_is_active() {
        let mut hotkeys = Hotkeys {
            capture: "Impr Pant".into(),
            capture_fallback: "Ctrl+Alt+C".into(),
            session_toggle: "Ctrl+Alt+C".into(),
            ..Hotkeys::default()
        };
        assert!(
            all_hotkey_conflicts(&hotkeys)
                .iter()
                .any(|conflict| conflict.second == "capture_fallback")
        );
        hotkeys.capture = "Ctrl+Alt+X".into();
        assert!(
            !all_hotkey_conflicts(&hotkeys)
                .iter()
                .any(|conflict| conflict.second == "capture_fallback"),
            "si la alternativa no se registra no puede chocar"
        );
    }

    #[test]
    fn discarding_the_backup_needs_a_second_press() {
        let (on_action, log) = recorder();
        let mut settings = Settings::with_preferences(Preferences::default(), on_action);
        settings.dispatch(SettingsAction::DiscardPrintScreenBackup);
        assert_eq!(
            settings.printscreen_confirm(),
            Some(PrintScreenConfirm::Discard)
        );
        assert!(log.lock().unwrap().is_empty());
        settings.dispatch(SettingsAction::DiscardPrintScreenBackup);
        assert_eq!(settings.printscreen_confirm(), None);
        assert_eq!(
            log.lock().unwrap().as_slice(),
            &[SettingsAction::DiscardPrintScreenBackup]
        );
    }
}
