//! Guided, opt-in setup for using Print Screen with Capturador.
//!
//! Invoked only by `capturador.exe --setup-printscreen` (the installer's
//! post-install step when the user leaves the checkbox checked). It never flips
//! a Windows setting: it explains what to change, opens the documented
//! Accessibility → Keyboard page only after the user presses the button, and
//! asks the user to physically verify that Print Screen reaches Capturador.
//!
//! There is deliberately **no persistent "configured" flag**: the result is the
//! user's own Windows setting and Capturador cannot read or verify it. Nothing
//! is written to the registry, `preferences.json` or the file system here.
//!
//! Reversal is documented in the dialogs and in the installed guide: re-enable
//! the Windows switch that sends Print Screen to Snipping Tool.

use rune::{MessageButton, MessageDialog};

const TITLE: &str = "Capturador · Impr Pant";

/// Shows the setup dialogs. Safe to call before any Rune window exists.
pub fn run() {
    let open = MessageDialog::info("¿Quieres usar Impr Pant para capturar con Capturador?")
        .title(TITLE)
        .detail(
            "Capturador no puede cambiar esta preferencia por ti ni comprobarla. \
         El siguiente paso abre Configuración → Accesibilidad → Teclado, donde \
         puedes desactivar «Usar Impr Pant para abrir la captura de pantalla». \
         Ese interruptor afecta a Recortes; Capturador no lo lee ni lo escribe. \
         Win+Mayús+S no cambia. Para revertirlo, vuelve a activarlo.",
        )
        .button(MessageButton::default_action("Abrir Accesibilidad"))
        .button(MessageButton::cancel("Cerrar"))
        .show();

    if open != Some(0) {
        return;
    }

    if let Err(error) = crate::platform::open_keyboard_settings_without_window() {
        MessageDialog::warning("No se pudo abrir Configuración.")
            .title(TITLE)
            .detail(format!(
                "{error}. Abre manualmente Configuración → Accesibilidad → Teclado."
            ))
            .button(MessageButton::default_action("Cerrar"))
            .show();
        return;
    }

    let checked = MessageDialog::info("Comprueba Impr Pant antes de continuar.")
        .title(TITLE)
        .detail(
            "Con Capturador abierto y otra aplicación en primer plano, pulsa Impr Pant. \
             Debe aparecer el selector de Capturador. Si no aparece, revisa el \
             interruptor de Windows, cierra otras utilidades de captura y vuelve a \
             intentarlo. No se anunciará éxito sin tu comprobación.",
        )
        .button(MessageButton::default_action(
            "Sí, Impr Pant abre Capturador",
        ))
        .button(MessageButton::new("Todavía no funciona"))
        .button(MessageButton::cancel("Cómo revertir"))
        .show();
    if let Some(choice) = checked {
        handle_verification(choice);
    }
}

fn handle_verification(choice: usize) {
    match choice {
        0 => {
            MessageDialog::info("Listo.")
                .title(TITLE)
                .detail(
                    "Gracias por comprobarlo. Capturador no ha cambiado ningún ajuste: \
                     la configuración de Windows sigue siendo tuya. El atajo solo \
                     funciona mientras Capturador está abierto en esta sesión.",
                )
                .button(MessageButton::default_action("Cerrar"))
                .show();
        }
        1 => {
            MessageDialog::warning("Sin verificación no se anuncia éxito.")
                .title(TITLE)
                .detail(
                    "Repite la prueba desde otra aplicación. Si sigue sin funcionar: \
                     comprueba que Capturador sigue abierto, revisa que el interruptor \
                     de Windows esté desactivado para Recortes, y cierra otras \
                     utilidades que capturen Impr Pant. Puedes volver a ejecutar esta \
                     guía desde el menú Inicio.",
                )
                .button(MessageButton::default_action("Cerrar"))
                .show();
        }
        _ => {
            MessageDialog::info("Cómo revertir")
                .title(TITLE)
                .detail(
                    "Abre Configuración → Accesibilidad → Teclado y vuelve a activar \
                     «Usar Impr Pant para abrir la captura de pantalla». Capturador no \
                     desinstala Recortes ni cambia Win+Mayús+S, y no reescribe esta \
                     preferencia al actualizar, arrancar o desinstalar.",
                )
                .button(MessageButton::default_action("Cerrar"))
                .show();
        }
    }
}
