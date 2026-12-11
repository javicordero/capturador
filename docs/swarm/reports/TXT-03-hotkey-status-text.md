# TXT-03 — Traducción del estado de atajos al formato nuevo

## Mapeo aplicado (`settings_view::hotkey_status_text`)

Formato actual de `ui.rs` (`No se pudo registrar M de N atajos. … Prueba otra combinación…`):

| Español (anfitrión) | Inglés (vista) |
| --- | --- |
| `No se pudo registrar {M} de {N} atajos.` | `Could not register {M} of {N} shortcuts.` |
| `{campo} ({combinación}): no registrado; {motivo}` | `{field_en} ({combinación}): not registered; {motivo}` |
| `; Windows no lo aceptó.` | `; Windows did not accept it.` |
| `Prueba otra combinación en Ajustes → Atajos o cierra la aplicación que use ese atajo.` | `Try another combination in Settings → Shortcuts or close the app using that shortcut.` |

- Se conservan tal cual: recuentos, combinaciones y motivo (texto del anfitrión o de Windows).
- Etiquetas de campo vía `settings_texts` (mismo `hotkey_rejections`, orden de la más larga a la más corta).
- En español se devuelve el texto del anfitrión sin tocar.
- Compatibilidad: se mantienen las ramas antiguas («Registro de atajos: sin comprobar.» y «Registro aceptado por Windows: …»); si falta el cierre fijo no se inventa y un texto desconocido pasa intacto.

## Pruebas

- Nueva `failed_registration_status_is_translated_and_keeps_its_data`: cadena real con 2 de 4 fallos (uno con motivo y otro con el relleno de Windows), comprueba ES idéntico y EN traducido conservando datos.
- `cargo test --locked settings_view`: **51 passed, 0 failed**.
- `cargo test --locked`: **724 passed, 0 failed, 3 ignored**.
