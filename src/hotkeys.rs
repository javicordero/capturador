//! Atajo global configurable de guardado («Guardar como» / «Guardar todas»).
//!
//! Este módulo es **puro**: define la especificación canónica del atajo, su
//! validación, la traducción de tokens ES/EN, la acción que corresponde según
//! el número de capturas y el cálculo de nombres libres sin sobrescribir.
//!
//! Qué **no** hace:
//!
//! - No registra el atajo con Windows. Eso lo hace `ui.rs` con
//!   `rune::Shortcut` / `AppHandle::register_shortcut`.
//! - No escribe preferencias. `registration_spec_for` solo toma el valor
//!   guardado en `preferences::hotkeys.save_batch` y devuelve la cadena
//!   canónica que `ui.rs` debe registrar.
//! - No abre diálogos de archivo/carpeta ni toca el disco. Las funciones de
//!   nombres reciben un `Fn(&Path) -> bool` de existencia inyectable, de modo
//!   que las pruebas no necesitan IO.
//! - No intercepta `Ctrl+S`: ese atajo es local de la ventana y sigue viviendo
//!   en `ui.rs`. [`LOCAL_SAVE_SHORTCUT`] documenta la exclusión y
//!   [`validate_global`] la aplica a **cualquier** campo antes de registrarlo,
//!   con [`ShortcutSpecError::ReservedForLocalEditing`].
//!
//! Contrato con `ui.rs`:
//!
//! 1. `let spec = hotkeys::registration_spec_for(&prefs.hotkeys.save_batch)?;`
//! 2. `let shortcut: rune::Shortcut = spec.chord.parse()?;`
//! 3. `handle.register_shortcut(shortcut, handler)` donde `handler` llama a
//!    [`on_trigger`] con el número de capturas del lote.
//! 4. `SaveAsSingle` → diálogo «Guardar como»; cancelar produce
//!    [`SaveOutcome::cancelled`]. `SaveAllToFolder` → diálogo de carpeta y
//!    [`plan_batch`] antes de copiar. `Nothing` → mostrar
//!    [`NO_CAPTURES_NOTICE`].

//!
//! ## Estructura
//!
//! La implementación vive en submódulos privados por responsabilidad; este
//! archivo solo documenta y re-exporta la API pública:
//!
//! - `model`: [`Modifier`], [`ParsedShortcut`], [`ShortcutSpecError`] y las
//!   constantes base del atajo por defecto.
//! - `parse`: traducción ES/EN, análisis y validación ([`parse`],
//!   [`validate_global`], [`translate_part`]...).
//! - `registration`: especificación de registro, estado y entrega de los
//!   atajos, además de los titulares del panel.
//! - `plan`: plan atómico de re-registro ([`plan_reregistration`],
//!   [`apply_reregistration`]) con rollback.
//! - `action`: acción según el número de capturas ([`on_trigger`]).
//! - `saving`: nombres válidos de Windows, destinos libres y resultado del
//!   guardado ([`plan_batch`], [`SaveOutcome`]...).
//!
//! Cada submódulo lleva sus pruebas inline (`#[cfg(test)] mod tests`).

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API de atajos y planificación de guardado ejercitada por las pruebas; el panel usa un subconjunto"
    )
)]

mod action;
mod model;
mod parse;
mod plan;
mod registration;
mod saving;

#[allow(unused_imports)]
pub use action::{NO_CAPTURES_NOTICE, SaveShortcutAction, on_trigger};
#[allow(unused_imports)]
pub use model::{
    DEFAULT_DISPLAY, DEFAULT_SHORTCUT, DEFAULT_STORED_SHORTCUT, LOCAL_SAVE_SHORTCUT, Modifier,
    ParsedShortcut, ShortcutSpecError,
};
#[allow(unused_imports)]
pub use parse::{
    canonical_chord, is_local_save, is_valid, parse, translate_chord, translate_part,
    validate_global,
};
#[allow(unused_imports)]
pub use plan::{
    PlanError, ReregistrationFailure, ReregistrationPlan, ReregistrationStep, apply_reregistration,
    plan_reregistration,
};
#[allow(unused_imports)]
pub use registration::{
    DELIVERY_UNVERIFIED_NOTE, DeliveryState, REGISTRATION_LABEL, RegistrationSpec,
    SAVE_HOTKEY_FIELD, ShortcutHealth, ShortcutReport, ShortcutState, printscreen_delivery,
    registration_actor, registration_headline, registration_spec, registration_spec_for,
};
#[allow(unused_imports)]
pub use saving::{
    FileFailure, MAX_NAME_ATTEMPTS, PlannedSave, SaveError, SaveOutcome, SavePlan, SavedFile,
    expected_png_name, is_renamed, plan_batch, unique_png_path, validate_file_name,
};
