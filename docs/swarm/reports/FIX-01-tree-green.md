# FIX-01 · Dejar el árbol verde

## Cambio exacto

- `src/toast.rs:544` — `ToastStack::set_scale(&mut self, scale: f32) -> bool`.
  Devuelve `true` cuando la escala saneada difiere de la actual (se re-sincronizan
  las miniaturas) y `false` cuando no cambia nada. Doc actualizada.
- `src/toast.rs:1483` — prueba nueva `set_scale_reports_whether_the_scale_changed`:
  cubre cambio real, mismo valor, saneado por exceso/defecto y `NaN`.
- `src/ui.rs` no necesitó cambios: el cierre de `ui.rs:3103`
  (`.on_window_geometry(|s, geometry, _| s.set_scale(...))`) ya devuelve `bool`
  al devolverlo `set_scale`.

## Contrato elegido y justificación

Se hizo que `set_scale` devuelva `bool` (no se envolvió el cierre en `ui.rs`).
La doc de Rune para `on_window_geometry` pide «Return whether state the view
reads changed»; la escala afecta a las miniaturas que dibuja la vista, así que
el valor correcto es exactamente «la escala cambió». Envolver el cierre
(`|s, g, _| { s.set_scale(...); false }`) habría descartado esa información y
dejado `ToastStack::set_scale` incoherente con `Gallery::set_thumbnail_scale`
(`src/gallery.rs:638`), que ya devuelve `bool` con la misma semántica.

## Checks ejecutados

| Comando | Resultado |
|---|---|
| `cargo check --locked --tests` | EXIT=0, 38 warnings (dead_code preexistentes) |
| `cargo check --locked --tests --features ocr` | EXIT=0, 39 warnings (preexistentes) |

Nota: PowerShell marca el pipeline como error cuando cargo escribe warnings por
stderr; se comprobó `$LASTEXITCODE` explícitamente (=0) en ambos casos.

## Pendiente / ajeno

- La prueba nueva queda compilada por `--tests` pero **no ejecutada** aquí:
  la tarea pedía solo checks y la suite la corre el hub.
- No aparecieron errores en otros archivos.
