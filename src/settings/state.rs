//! Estado del panel de Ajustes.
//!
//! Tipos de estado (apartados, atajos, avisos y estado de Impr Pant), el
//! propio [`Settings`] y sus constructores y consultas puras. Las acciones,
//! la navegación, el puente con el anfitrión y la vista viven en submódulos
//! hermanos re-exportados desde el módulo padre.

use super::actions::SettingsAction;
use super::bridge::{LayoutProbe, OnAction};
use super::model::conflict_notice;
use super::view::resolve_theme_for;
use crate::preferences::{HotkeyConflict, Hotkeys, Preferences, find_conflicts};
use std::sync::Arc;

// Carácter que escribe `vk` con Ctrl+Alt en la distribución activa.
//
// Es la comprobación de AltGr (= Ctrl+Alt): si devuelve un carácter
// imprimible, registrar ese atajo impediría escribirlo. Solo lee la
// distribución; no registra nada ni simula pulsaciones.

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

    pub(super) fn set(self, hotkeys: &mut Hotkeys, value: String) {
        match self {
            Self::Capture => hotkeys.capture = value,
            Self::SessionToggle => hotkeys.session_toggle = value,
            Self::SessionFinish => hotkeys.session_finish = value,
            Self::SaveBatch => hotkeys.save_batch = value,
            Self::CaptureFallback => hotkeys.capture_fallback = value,
        }
    }

    /// Etiqueta del atajo a partir del nombre estable en disco.
    pub(super) fn label_for(id: &str) -> &'static str {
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
    pub(super) fn info(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Info,
            text: text.into(),
        }
    }

    pub(super) fn warning(text: impl Into<String>) -> Self {
        Self {
            kind: NoticeKind::Warning,
            text: text.into(),
        }
    }

    pub(super) fn error(text: impl Into<String>) -> Self {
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
    pub(super) prefs: Preferences,
    pub(super) confirmed: Preferences,
    pub(super) on_action: OnAction,
    pub(super) section: Section,
    pub(super) pending: Option<SettingsAction>,
    pub(super) notice: Option<Notice>,
    pub(super) reset_armed: bool,
    pub(super) capture: Option<HotkeyField>,
    /// Elección desplegable abierta, si la hay (sobrevive al repintado).
    pub(super) open_choice: Option<OpenChoice>,
    pub(super) status: RuntimeStatus,
    /// Política de equipo que impide interceptar Impr Pant. Llega aparte de
    /// RuntimeStatus porque ese struct no puede crecer sin romper los
    /// literales que construye el anfitrión; ver
    /// Settings::set_printscreen_policy_blocked.
    pub(super) printscreen_policy_blocked: bool,
    /// Diálogo de confirmación de Impr Pant armado, si lo hay.
    pub(super) printscreen_confirm: Option<PrintScreenConfirm>,
    /// Sonda de distribución para el aviso de AltGr (Ctrl+Alt). En producción
    /// usa `ToUnicodeEx`; las pruebas inyectan una tabla de caracteres.
    pub(super) layout_probe: LayoutProbe,
    /// Atajo Ctrl+Alt pendiente de confirmación porque escribe un carácter en
    /// la distribución activa (AltGr = Ctrl+Alt).
    pub(super) altgr_armed: Option<(HotkeyField, String)>,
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
            layout_probe: Arc::new(crate::platform::active_layout_char),
            altgr_armed: None,
        }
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

    /// Si «Restablecer valores» espera la segunda pulsación que lo ejecuta.
    pub fn reset_armed(&self) -> bool {
        self.reset_armed
    }

    /// Confirmación de Impr Pant armada, si la hay.
    ///
    /// Ajustes la pide antes de tomar, restaurar o descartar el respaldo.
    pub fn printscreen_confirm(&self) -> Option<PrintScreenConfirm> {
        self.printscreen_confirm
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::{Language, Theme};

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
}
