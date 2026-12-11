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

//!
//! # Estructura
//!
//! El panel se divide por responsabilidad en submódulos privados; la API
//! pública se re-exporta aquí para que `crate::settings::X` siga resolviendo:
//!
//! - `state`: tipos de estado, [`Settings`] y consultas puras.
//! - `actions`: [`SettingsAction`] y los comandos que mutan el estado.
//! - `navigation`: apartados, selección y popup de elección.
//! - `bridge`: callbacks y estado inyectado por el anfitrión.
//! - `model`: atajos (conflictos y captura de combinaciones).
//! - `view`: escenas, ventana y decisión de tema.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de Ajustes ejercitada por las pruebas; la ventana usa un subconjunto"
    )
)]

mod actions;
mod bridge;
mod model;
mod navigation;
mod state;
mod view;

#[cfg(test)]
mod test_support;

// La API de Ajustes la ejercitan las pruebas; la ventana usa un subconjunto
// (mismo criterio que el `expect(dead_code)` de arriba).
#[allow(unused_imports)]
pub use self::{
    actions::SettingsAction,
    bridge::{LayoutProbe, OnAction},
    model::{all_hotkey_conflicts, chord_spec_from_event},
    state::{
        HotkeyField, Notice, NoticeKind, OpenChoice, PrintScreenConfirm, PrintScreenDelivery,
        PrintScreenPhase, RuntimeStatus, Section, Settings,
    },
    view::{
        ThemeDecision, alternate_shortcut_advice, resolve_theme, resolve_theme_for, spec,
        theme_is_dark, theme_scheme,
    },
};
