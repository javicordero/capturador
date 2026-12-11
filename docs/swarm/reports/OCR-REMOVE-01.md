# OCR-REMOVE-01 · Retirada completa del OCR

Fecha: 2026-12-09. Decisión del usuario: retirar el OCR entero (no solo el botón del aviso).
En paralelo corre la retirada del editor; sus errores de compilación son ajenos y no se tocaron.

## Resumen
- Borrados `src/ocr.rs` y `src/ocr_worker.rs` con sus pruebas.
- Cargo.toml: fuera la feature `ocr`, `dep:windows`, los features `windows/*` y el crate opcional `windows` 0.62.2; `windows-sys` se queda.
- Cargo.lock actualizado por cargo: ya no contiene el crate `windows`; `cargo metadata --locked` OK.
- Referencias vivas solo en archivos ajenos (ui, view, toast, panel_view, gallery, i18n, settings*); main.rs ya quedó limpio.
- `cargo check --locked --tests`: cero errores por OCR; siguen errores ajenos de las retiradas en curso (editor/autoguardado). Reintentar al terminar.

## Archivos borrados
- `src/ocr.rs` (implementación, tipos, backend WinRT y pruebas incluidas).
- `src/ocr_worker.rs` (puente, hilo guardián, cancelación/timeout y pruebas incluidas).

## Cargo.toml / Cargo.lock
- Feature retirada: `ocr = ["dep:windows", "windows/Foundation", "windows/Globalization", "windows/Graphics_Imaging", "windows/Media_Ocr", "windows/Win32_System_WinRT"]`.
- Dependencia retirada: `windows = { version = "0.62.2", optional = true }`. Solo `src/ocr.rs` usaba el crate `windows::`; los `std::os::windows` de `clipboard.rs`/`history.rs` son de la std y no cuentan.
- `windows-sys` 0.61.2 se mantiene intacto.
- `Cargo.lock` regenerado por `cargo check`: sin el paquete `windows` 0.62.2. `cargo metadata --locked` responde OK.

## Referencias vivas (contrato para los dueños)
- `src/main.rs`: **ya limpio**; el dueño retiró `mod ocr;` y `mod ocr_worker;` durante esta tarea.
- `src/ui.rs`: bloques `#[cfg(feature = "ocr")]`/`cfg(not(...))`, campos `ocr_job`/`ocr_loading`/`ocr_generation`, métodos `ocr_last`, `ocr_capture`, `cancel_ocr`, `run_ocr`, `ocr_selected`, `copy_ocr_text`, mapeo `Language`→`OcrLanguage`, ramas `toast::Action::Ocr` y `gallery::Action::Ocr`, y pruebas. Retirar todo el código OCR (o conservar solo `ocr_text`/`copy_ocr_text` si la UI de texto se queda, decisión del dueño).
- `src/view.rs`: fila OCR que llama a `s.ocr_last()` y bloque de texto reconocido (`ocr-text`).
- `src/toast.rs`: botón `toast-ocr-*` gated y sus pruebas.
- `src/panel_view.rs`: acción `panel-ocr`, copia `panel-copy-ocr`, área `panel-ocr-text/body/scroll/clear` y pruebas de geometría/a11y (~100 líneas).
- `src/gallery.rs`: `Action::Ocr`, `request_ocr`, botón `gallery-ocr` y pruebas.
- `src/i18n.rs`: claves `action.ocr`, `action.ocr_busy`, `action.copy_ocr`, `message.ocr_*`, `panel.ocr.*` y pruebas.
- `src/settings.rs`, `src/settings_view.rs`, `src/settings_texts.rs`: fila/entrada de privacidad «OCR» y textos asociados.
- `src/clipboard.rs`: solo un comentario que menciona OCR; sin código.
- `src/preferences.rs`, `src/hotkeys.rs`: sin referencias.
- `docs/**`, `README.md`: follow-up documental ya abierto; no se editaron aquí.

Mientras los dueños no retiren sus bloques, rustc emite el warning `unexpected cfg condition value: ocr` (no es error).

## Compilación
- `cargo check --locked --tests`: el lock pasa (--locked no se queja), pero el árbol sigue en cirugía ajena. Reintentos a los 40/60/90 s: errores de las retiradas en curso del editor/autoguardado en `ui.rs`, `settings.rs`, `settings_view.rs` (`crate::editor`, `editor_runtime`, `autosave`, `template_*`, `folder_picker`, `SettingsAction::*Autosave*`) y un cruce `gallery::Action::Ocr` que `ui.rs` aún maneja tras retirarlo `gallery.rs`. Ningún error atribuible a `ocr.rs`/`ocr_worker.rs`/Cargo.toml.
- `src/view.rs` quedó un momento inconsistente (`ocr_row` usado sin definir) mientras su dueño editaba; es transitorio del dueño, no se tocó.
- Reintentar cuando terminen las retiradas paralelas; la verificación final la hace el hub.
- Sin release ni instalador; no se tocó el registro de Windows ni preferencias reales.
