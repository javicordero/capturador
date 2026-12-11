# I18N-01 · 12 claves del panel (banda de Impr Pant, OCR, miniaturas y +N)

Fecha: 2026-12-09 · Escritor único de `src/i18n.rs`. No se editó ningún otro archivo de código.

## Resumen (≤10 líneas)

- Las 12 claves de PANEL-I18N-01 se añadieron a `LABELS` en orden de bytes (sin duplicar: ninguna existía en el catálogo; solo se referenciaban como constantes en `panel_view.rs`).
- Cada entrada declara ES/EN con los mismos marcadores `{name}`/`{n}`; la prueba de paridad existente los cubre.
- Nueva prueba `panel_printscreen_ocr_and_thumb_strings_resolve` con los textos exactos y `trf` de `{name}`/`{n}`.
- `cargo test --locked i18n`: 13 passed, 0 failed. `cargo test --locked`: 783 passed, 0 failed, 3 ignored.

## Claves añadidas (ES / EN)

| clave | ES | EN | línea |
|---|---|---|---|
| `action.copy_ocr` | Copiar texto reconocido | Copy recognized text | src/i18n.rs:124 |
| `action.ocr` | Reconocer texto (OCR) | Recognize text (OCR) | src/i18n.rs:154 |
| `action.ocr_busy` | Reconociendo texto… | Recognizing text… | src/i18n.rs:159 |
| `panel.more` | {n} capturas más | {n} more captures | src/i18n.rs:404 |
| `panel.ocr.clear` | Ocultar texto reconocido | Hide recognized text | src/i18n.rs:409 |
| `panel.ocr.title` | Texto reconocido | Recognized text | src/i18n.rs:414 |
| `panel.printscreen.fix` | Arreglar Impr Pant | Fix Print Screen | src/i18n.rs:419 |
| `panel.printscreen.fix_help` | Pide confirmación y cambia solo tu ajuste de Impr Pant; se puede revertir desde Ajustes. | Asks for confirmation and changes only your Print Screen setting; you can revert it from Settings. | src/i18n.rs:424 |
| `panel.printscreen.policy` | Windows lo retiene por una política del equipo. | Windows keeps it because of a machine policy. | src/i18n.rs:429 |
| `panel.printscreen.why` | Por qué | Why | src/i18n.rs:434 |
| `panel.thumb.deselect` | Quitar {name} de la selección | Remove {name} from selection | src/i18n.rs:454 |
| `panel.thumb.select` | Seleccionar {name} | Select {name} | src/i18n.rs:459 |

## Cambios

- `src/i18n.rs:124` `action.copy_ocr` (entre `action.combine_vertical` y `action.copy_paths`).
- `src/i18n.rs:154-164` `action.ocr` y `action.ocr_busy` (antes de `action.ok`).
- `src/i18n.rs:404-439` `panel.more`, `panel.ocr.title/clear` y `panel.printscreen.fix/fix_help/policy/why` (entre `panel.modes` y `panel.selected`).
- `src/i18n.rs:454-464` `panel.thumb.deselect/select` (entre `panel.start_session` y `session.active`).
- `src/i18n.rs:825-910` prueba nueva `panel_printscreen_ocr_and_thumb_strings_resolve`.
- Sin cambios en el formato: `Label` constante, claves `&'static str`, catálogo ordenado para búsqueda binaria, fallback intacto (clave devuelta si falta).

## Pruebas

- `cargo test --locked i18n` → **13 passed, 0 failed** (12 previas + 1 nueva; incluye orden/unicidad, paridad de marcadores y nombres exactos de panel_view).
- `cargo test --locked` → **783 passed, 0 failed, 3 ignored**.

## Pendiente para consumidores

- `panel_view.rs` ya usa las 12 claves; no queda cableado pendiente para ellas.
- El estado y el aviso dinámicos de la banda (`printscreen_status_label`, `printscreen_notice` en `ui.rs`/`printscreen.rs`) siguen en español con idioma EN: no son claves del catálogo y traducirlos exige tocar esos archivos (REV-12 #3).
- El contrato de teclado de `ui.rs` (UI-01) es independiente de este catálogo.

Sin release ni instalador; sin registro ni preferencias reales.
