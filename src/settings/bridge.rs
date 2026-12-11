//! Puente con el anfitrión del panel de Ajustes.
//!
//! Callback de acciones ([`OnAction`]), sonda de distribución
//! ([`LayoutProbe`]) y estado que la ventana recibe del anfitrión
//! ([`RuntimeStatus`]).

use super::actions::SettingsAction;
use super::state::{RuntimeStatus, Settings};
use std::sync::Arc;

/// Entrega de acciones al anfitrión. Se invoca en el hilo de la UI.
pub type OnAction = Arc<dyn Fn(SettingsAction) + Send + Sync + 'static>;

/// Sonda de distribución para el aviso de AltGr: dado un código virtual,
/// devuelve el carácter que escribiría con Ctrl+Alt pulsados.
///
/// En producción consulta la distribución activa con `ToUnicodeEx`; las
/// pruebas inyectan una tabla para no depender del teclado ni simular entrada.
pub type LayoutProbe = Arc<dyn Fn(u16) -> Option<char> + Send + Sync + 'static>;

impl Settings {
    /// Sustituye la sonda de distribución (solo pruebas): permite comprobar el
    /// aviso de AltGr con una tabla de caracteres inyectada, sin teclado real.
    pub fn set_layout_probe(&mut self, probe: LayoutProbe) {
        self.layout_probe = probe;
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
}
