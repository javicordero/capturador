# TXT-01 — Textos de «Ocultar al perder foco»

Modelo: opencode-go/deepseek-v4.1-flash · Esfuerzo #low · Único archivo tocado: `src/settings_texts.rs`.

## Textos antes → después

| Campo | Antes | Después |
| --- | --- | --- |
| `hint_es` | Cierra el panel al cambiar de ventana. | Oculta el panel al cambiar de ventana. |
| `hint_en` | Hides the panel when you switch apps. | Hides the panel when you switch windows. |
| `detail_es` | Oculta el panel al perder el foco, nunca mientras hay una captura, un guardado o un diálogo en curso. La app sigue en la bandeja y se reabre desde allí. | Oculta el panel al perder el foco, nunca durante una captura o con los ajustes abiertos. No cierra la sesión ni el lote: la app sigue en la bandeja y se reabre desde allí. |
| `detail_en` | Hides the panel on focus loss, never while a capture, save or dialog is in progress. The app keeps running in the tray and reopens from there. | Hides the panel on focus loss, never during a capture or while the settings are open. It does not end the session or the batch: the app keeps running in the tray and reopens from there. |

Etiquetas sin cambios (`Ocultar al perder foco` / `Hide when unfocused`):
`settings_view.rs:1334` repite el literal ES en la fila del panel y no es mi archivo; cambiarlo aquí rompería esa fila hasta que su worker lo actualice. Caben en 28 caracteres y siguen siendo fieles.

## Pruebas

- Añadida `autohide_texts_describe_hiding_the_panel_not_closing_it` (en `mod tests`): la pista ES no contiene «Cierra el panel» ni «cierra» y sí «oculta»; la EN contiene «hide» y no «clos»; ambas mencionan panel/ventana-window (misma acción); el detalle dice «oculta»/«hides» y no promete cerrar.
- No había pruebas que fijaran los literales antiguos; el resto del catálogo se cubre con las pruebas existentes (paridad ES/EN, ≤28/≤64 caracteres, inventario).

## Verificación ejecutada (real)

- `cargo test --locked settings_texts` → `test result: ok. 10 passed; 0 failed; 613 filtered out` (incluye la prueba nueva y `settings_view::tests::every_used_key_exists_in_settings_texts`).
- `cargo check --locked` → `Finished dev profile` (solo warnings preexistentes de `dead_code`; ninguno nuevo de este cambio).
- `rustfmt --check src/settings_texts.rs`: mi bloque formatea limpio; el único diff es preexistente en `technical_tokens_live_only_in_detail` (no lo reformateé para no generar ruido).

## Incoherencias restantes (no arregladas aquí)

1. El detalle decía «un guardado» y el código no lo comprueba: `panel_state.rs:329-335` solo guarda con `capturing`, `dialog_open` y `auto_hide`; `dialog_open` únicamente lo activan `SettingsOpened`/`SettingsClosed` (`ui.rs:386`). Ya corregido en el texto; el caso real —`FocusLost` con el diálogo nativo de guardado abierto ocultaría el panel— es comportamiento de `panel_state`/`ui.rs`, fuera de mi archivo.
2. `settings_view.rs:1334` duplica la etiqueta ES en vez de leerla de `settings.general.autohide`; candidato a unificar por su worker.
3. El `detail_en` anterior usaba «save» con el mismo problema que (1), ya alineado.

Sin ejecutar el binario, sin release ni instalador.
