//! Cobertura de acciones de la vista de Ajustes: una clase por variante de
//! [`SettingsAction`] para comprobar que no se pierde ninguna opción.
//!
//! Movido desde `settings_view.rs` sin cambios de lógica.

use crate::settings::SettingsAction;

// ---------------------------------------------------------------------------
// Cobertura de acciones (prueba «no se pierde ninguna opción»)
// ---------------------------------------------------------------------------

/// Una clase por variante de [`SettingsAction`], sin sus datos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionClass {
    /// Tema.
    SetTheme,
    /// Idioma.
    SetLanguage,
    /// Entrada de inicio de Windows.
    SetStartup,
    /// Ocultar el panel.
    SetAutoHidePanel,
    /// Sonido al capturar.
    SetCaptureSound,
    /// Guardar el original HDR.
    SetKeepHdrOriginal,
    /// Atajo.
    SetHotkey,
    /// Restablecer valores.
    ResetDefaults,
    /// Actualizar el historial.
    RefreshHistory,
    OpenHistoryFolder,
    /// Retención.
    SetHistoryRetention,
    /// Vista previa de borrado.
    PreviewHistoryDelete,
    /// Confirmar limpieza.
    ConfirmHistoryCleanup,
    /// Usar Capturador con Impr Pant.
    UseCapturadorForPrintScreen,
    /// Revertir el ajuste de Impr Pant.
    RevertPrintScreen,
    /// Atajo alternativo.
    UseAlternateCaptureShortcut,
    /// Comprobar la entrega de Impr Pant.
    CheckPrintScreenDelivery,
    /// Reintentar la lectura o la entrega de Impr Pant.
    RetryPrintScreen,
    /// Volver a tomar Impr Pant actualizando el previo.
    RetakePrintScreen,
    /// Descartar el respaldo de Impr Pant.
    DiscardPrintScreenBackup,
    /// Cerrar.
    Close,
}

impl ActionClass {
    /// Todas las clases, una por variante existente de [`SettingsAction`].
    pub const ALL: [Self; 21] = [
        Self::SetTheme,
        Self::SetLanguage,
        Self::SetStartup,
        Self::SetAutoHidePanel,
        Self::SetCaptureSound,
        Self::SetKeepHdrOriginal,
        Self::SetHotkey,
        Self::ResetDefaults,
        Self::RefreshHistory,
        Self::OpenHistoryFolder,
        Self::SetHistoryRetention,
        Self::PreviewHistoryDelete,
        Self::ConfirmHistoryCleanup,
        Self::UseCapturadorForPrintScreen,
        Self::RevertPrintScreen,
        Self::UseAlternateCaptureShortcut,
        Self::CheckPrintScreenDelivery,
        Self::RetryPrintScreen,
        Self::RetakePrintScreen,
        Self::DiscardPrintScreenBackup,
        Self::Close,
    ];

    /// Nombre de la variante (mensajes de prueba y diagnóstico).
    pub fn id(self) -> &'static str {
        match self {
            Self::SetTheme => "SetTheme",
            Self::SetLanguage => "SetLanguage",
            Self::SetStartup => "SetStartup",
            Self::SetAutoHidePanel => "SetAutoHidePanel",
            Self::SetCaptureSound => "SetCaptureSound",
            Self::SetKeepHdrOriginal => "SetKeepHdrOriginal",
            Self::SetHotkey => "SetHotkey",
            Self::ResetDefaults => "ResetDefaults",
            Self::RefreshHistory => "RefreshHistory",
            Self::OpenHistoryFolder => "OpenHistoryFolder",
            Self::SetHistoryRetention => "SetHistoryRetention",
            Self::PreviewHistoryDelete => "PreviewHistoryDelete",
            Self::ConfirmHistoryCleanup => "ConfirmHistoryCleanup",
            Self::UseCapturadorForPrintScreen => "UseCapturadorForPrintScreen",
            Self::RevertPrintScreen => "RevertPrintScreen",
            Self::UseAlternateCaptureShortcut => "UseAlternateCaptureShortcut",
            Self::CheckPrintScreenDelivery => "CheckPrintScreenDelivery",
            Self::RetryPrintScreen => "RetryPrintScreen",
            Self::RetakePrintScreen => "RetakePrintScreen",
            Self::DiscardPrintScreenBackup => "DiscardPrintScreenBackup",
            Self::Close => "Close",
        }
    }
}

/// Clase de una acción, sin sus datos.
pub fn action_class(action: &SettingsAction) -> ActionClass {
    match action {
        SettingsAction::SetTheme(_) => ActionClass::SetTheme,
        SettingsAction::SetLanguage(_) => ActionClass::SetLanguage,
        SettingsAction::SetStartup(_) => ActionClass::SetStartup,
        SettingsAction::SetAutoHidePanel(_) => ActionClass::SetAutoHidePanel,
        SettingsAction::SetCaptureSound(_) => ActionClass::SetCaptureSound,
        SettingsAction::SetKeepHdrOriginal(_) => ActionClass::SetKeepHdrOriginal,
        SettingsAction::SetHotkey { .. } => ActionClass::SetHotkey,
        SettingsAction::ResetDefaults => ActionClass::ResetDefaults,
        SettingsAction::RefreshHistory => ActionClass::RefreshHistory,
        SettingsAction::OpenHistoryFolder => ActionClass::OpenHistoryFolder,
        SettingsAction::SetHistoryRetention(_) => ActionClass::SetHistoryRetention,
        SettingsAction::PreviewHistoryDelete(_) => ActionClass::PreviewHistoryDelete,
        SettingsAction::ConfirmHistoryCleanup => ActionClass::ConfirmHistoryCleanup,
        SettingsAction::UseCapturadorForPrintScreen => ActionClass::UseCapturadorForPrintScreen,
        SettingsAction::RevertPrintScreen => ActionClass::RevertPrintScreen,
        SettingsAction::UseAlternateCaptureShortcut => ActionClass::UseAlternateCaptureShortcut,
        SettingsAction::CheckPrintScreenDelivery => ActionClass::CheckPrintScreenDelivery,
        SettingsAction::RetryPrintScreen => ActionClass::RetryPrintScreen,
        SettingsAction::RetakePrintScreen => ActionClass::RetakePrintScreen,
        SettingsAction::DiscardPrintScreenBackup => ActionClass::DiscardPrintScreenBackup,
        SettingsAction::Close => ActionClass::Close,
    }
}
