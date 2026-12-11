# HIST-RETENTION-01 — Retención real del historial (REV-04)

Fecha: 2026-12-09. Alcance: `src/history.rs` y `src/history_runtime.rs` únicamente
(informe en este archivo). No se tocó `ui.rs` ni ningún otro archivo de código,
registro, preferencias reales ni datos del usuario. Sin release ni instalador.

## Cambios (archivo:línea)

- `src/history.rs:694-698` (`plan_cleanup`): el criterio de tamaño usa
  `selected.entry(id).or_insert(MaxTotalBytes)` en vez de `insert`, para no
  reescribir el motivo que ya seleccionó la entrada (`MaxAge`/`MaxEntries`).
  Los candidatos son los mismos; el motivo informado deja de ser engañoso.
- `src/history_runtime.rs:99-103`: constantes `DAY_MS` y `MIB`.
- `src/history_runtime.rs:837-855`: `RetentionPolicy::from_history_retention`
  convierte `HistoryRetention` (días→ms, entradas, MiB→bytes, `keep_latest`
  elevado a `MIN_KEEP_LATEST`).
- `src/history_runtime.rs:423-438`: `HistoryService::preview_retention`
  (azúcar sobre `preview_cleanup` + la conversión anterior).
- Pruebas nuevas: `src/history.rs:2622`, `src/history.rs:2660`,
  `src/history_runtime.rs:1658`, `src/history_runtime.rs:1680`,
  `src/history_runtime.rs:1743`.

La API pública existente se conserva: `RetentionPolicy`, `preview_cleanup`,
`preview_delete`, `execute_cleanup`, `CleanupPreview`, `UsageKind`, etc. solo
reciben adiciones.

## Contrato para ui.rs (UI-01)

1. **Leases primero.** Mientras una copia esté abierta en una ventana fijada o
   referenciada por el lote activo, la UI debe mantener un lease vivo:
   ```rust
   let pin_leases = service.lease_many(&pinned_ids, UsageKind::Pin)?;
   let batch_leases = service.lease_many(&batch_ids, UsageKind::Batch)?;
   ```
   Los ids son `u64` de historial (`HistoryItem::id` / `HistoryView`); si solo
   hay rutas, se mapean comparando con `service.png_path(id)`. Los leases se
   conservan hasta ejecutar o descartar la vista previa (RAII).
2. **Previsualizar con la configuración** cuando no haya selección explícita
   (o se quiera aplicar la retención):
   ```rust
   let preview = service.preview_retention(prefs.history_retention)?;
   // Equivalente: service.preview_cleanup(RetentionPolicy::from_history_retention(prefs.history_retention))?
   ```
   No borra nada. Mostrar `preview.candidate_ids()`, `preview.bytes_to_free()` y
   `preview.plan().protected` (motivos `CleanupBlock`, p. ej. `Leased`).
3. **Confirmar explícitamente** (solo tras acción del usuario):
   ```rust
   let report = service.execute_cleanup(preview, ConfirmExplicitDeletion::explicit())?;
   ```
   Informar `report.deleted_ids`, `report.bytes_freed` y `report.skipped`
   (un lease adquirido después se salta, no se fuerza).
4. Reglas: la vista previa es de un solo uso y cualquier mutación (importar,
   reparar, otra limpieza) invalida las pendientes; recalcular tras cambiar
   preferencias o leases. `keep_latest` se eleva siempre a ≥ 1 en el servicio.
   Con selección explícita se sigue usando `preview_delete(&ids)`; también
   respeta leases. Corruptos/desconocidos nunca se seleccionan y los topes no
   se persiguen por debajo de los leases vivos (pueden quedar por encima del
   límite).

## Pruebas ejecutadas

- `cargo test --locked history`: **42 passed, 0 failed** (705 filtradas),
  incluidas las 5 nuevas.
- `cargo test --locked --features ocr history`: **42 passed, 0 failed**
  (743 filtradas).
- `cargo test --locked`: dos pasadas completas, **744/1/3** y luego
  **754 passed, 1 failed, 3 ignored** (758 ejecutadas). El único fallo, en ambas,
  es `ui::tests::own_windows_measure_the_expected_client_at_175_percent`
  (`src/ui.rs`, tamaño de cliente de ventanas a 175 %; la línea cambia entre
  pasadas porque otro worker edita `ui.rs`), ajeno a esta tarea y en un archivo
  que no edito. Hubo además un estado intermedio con error de compilación
  concurrente en `src/panel_theme.rs` (E0061) y otro en `ui.rs`
  (`bottom_right_position` aún sin escribir); el árbol se estabilizó después.
  Ningún test de historial falló en ningún momento.

Las pantallas usan almacenes sintéticos bajo `%TEMP%\opencode`; no se tocaron
`LOCALAPPDATA` real, el registro ni preferencias reales.

## Límites y pendiente

- `ui.rs` no está cableado: hasta UI-01, la retención sigue sin llegar al
  botón de la UI. Este worker implementó y probó el servicio.
- Las capturas fijadas y el lote activo se protegen solo si la UI mantiene sus
  leases; el servicio no puede adivinar qué ventanas o lotes están vivos.
- La limpieza sigue siendo explícita (vista previa + confirmación), nunca
  automática ni en segundo plano.
- El fallo externo de `ui.rs` y los cambios concurrentes deben verificarse en la
  consolidación del hub.
