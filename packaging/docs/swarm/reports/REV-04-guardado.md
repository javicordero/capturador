# REV-04 — Guardado, nombres y autoguardado

Revisión a fondo (read-only) de guardado, nombres y autoguardado en `C:\Users\Usuario\Desktop\capturador`, 2026-12-09.
Método: lectura de código y pruebas focalizadas; no se ejecutó la suite completa.
Línea base declarada por el coordinador: `cargo test --locked` 731/0/3 y `--features ocr` 768/0/4; no se repitió aquí.
No se editó código, configuración ni documentación. No se tocó el registro real, preferencias reales ni carpetas reales del usuario: las pruebas usan directorios temporales.

## Resumen por severidad

- **Importante:** 3 fallos comprobados (retención inerte, plantilla no editable, `save_flow` sin integrar) + 1 sospecha (copias divergentes de preferencias).
- **Menor:** 2 fallos comprobados (`{nombre}` rechazada en Ajustes; límite 255 sin reserva de sufijo) + 2 sospechas (ruta no Unicode persistida, bloqueo de UI por `sync_all`).

## Hallazgos

### 1. La retención configurada nunca se aplica
- **Severidad:** importante. **Fallo comprobado** (por ausencia de consumidores).
- **Evidencia:** `src/preferences.rs:446` guarda `history_retention` y `src/ui.rs:2617` solo la copia a `Preferences`; `src/history_runtime.rs:408` define `preview_cleanup(policy)` y `src/history.rs:640` `plan_cleanup`, pero ningún código de producción los llama (`rg 'preview_cleanup|RetentionPolicy' src` solo devuelve `history_runtime.rs` y pruebas). El botón de vista previa borra ids seleccionados: `src/ui.rs:1041-1073` → `preview_delete(&ids)`. `src/settings_texts.rs:471-472` afirma que la vista previa usa «la retención actual» y `docs/plan.md:153` la da por hecha.
- **Arreglo propuesto:** construir `RetentionPolicy` desde `HistoryRetention` (días→ms, entradas, MiB→bytes, `keep_latest`) en `preview_history_delete` cuando no haya selección, o una acción explícita «Previsualizar retención»; corregir el texto y `docs/plan.md`.

### 2. La plantilla de nombre no se puede editar en la UI real
- **Severidad:** importante. **Fallo comprobado.**
- **Evidencia:** la ventana monta `settings_view::view` (`src/settings.rs:2155`); allí la plantilla es una fila estática (`src/settings_view.rs:1814-1819`) y «Aplicar» reenvía el borrador sin cambios (`:1822-1829`). El campo editable `text_input(&s.template_edit)` solo existe en la vista de respaldo (`src/settings.rs:2070,2635`), que `spec()` no monta. El test lo admite en `src/settings.rs:4343`: «HUECO: sin Control::Text en settings_view no hay campo editable».
- **Arreglo propuesto:** añadir `Control::Text` a `settings_view` enlazado a `template_edit`, con `on_submit`/blur a `commit_template_edit`, y retirar la fila estática.

### 3. `save_flow` no está integrado; el guardado real usa otra ruta y otro sufijo
- **Severidad:** importante. **Fallo comprobado.**
- **Evidencia:** `src/main.rs:78` solo declara `mod save_flow`; el panel guarda con `batch::save_one`/`batch::save_many` (`src/ui.rs:2496-2500`). Los sufijos discrepan: `src/save_flow.rs:440-448` empieza en ` (2)` y `src/batch.rs:338-345` en ` (1)`. `hotkeys::plan_batch` (`src/hotkeys.rs:791`) tampoco tiene consumidor. Las 23 pruebas de `save_flow` verifican un motor que la app no usa.
- **Arreglo propuesto:** integrar `save_flow::run` en `ui.rs` (o consolidar en `batch`) y unificar la convención de sufijos; borrar el módulo muerto o documentar por qué se conserva.

### 4. Copias divergentes de preferencias
- **Severidad:** importante si se confirma. **Sospecha** (no reproducida).
- **Evidencia:** el panel escribe `self.preferences` (`src/ui.rs:1916-1926`), pero solo sincroniza `autosave_folder` con la copia compartida (`src/ui.rs:586-590`). Tras cambiar Impr Pant u otro campo desde el panel, un guardado desde Ajustes parte de la copia compartida antigua (`src/ui.rs:2790`) y puede revertir esos campos en `preferences.json`.
- **Arreglo propuesto:** una sola fuente de verdad (panel y Ajustes leyendo y guardando bajo el mismo mutex), o sincronizar la copia compartida antes de cualquier guardado del panel; prueba de ida y vuelta con dos escritores.

### 5. `{nombre}`/`{name}` anunciada pero rechazada en Ajustes
- **Severidad:** menor. **Fallo comprobado** (validación sin nombre base).
- **Evidencia:** `autosave` la acepta (`src/autosave.rs:316-317`), pero `settings::template_preview` valida con `naming::filename` sin nombre base (`src/settings.rs:97-99`), así que la vista previa (`src/settings_view.rs:1795`) la marca «No válida» y no se puede aplicar; el nombre sugerido del diálogo también cae al default (`src/ui.rs:2460-2462`).
- **Arreglo propuesto:** validar con `filename_with_name(..., Some("Capture"))` y usar el stem de la captura en `suggested_name`.

### 6. Límite de 255 sin reserva para el sufijo de colisión
- **Severidad:** menor. **Sospecha** (deducido del código; no ejecutado).
- **Evidencia:** `src/naming.rs:37-42` afirma que el límite cubre también el sufijo, pero `validate_filename` solo cuenta el nombre con `.png` (`src/naming.rs:364`); un nombre justo en 255 con colisión pasa a `nombre (2).png` y falla en `save_flow` (`src/save_flow.rs:448` + `validate_name` del bucle) o en `create_new` (`src/batch.rs:345`).
- **Arreglo propuesto:** reservar espacio para el sufijo máximo o truncar el stem al añadirlo, conservando la extensión.

### 7. `autosave_folder` se persiste con `path.display()`
- **Severidad:** menor. **Sospecha** (ruta no Unicode no reproducida).
- **Evidencia:** `src/preferences.rs:1000-1004` serializa con `path.display().to_string()`; una ruta con UTF-16 inválido se sustituye y al recargar apuntaría a otra ruta o se descartaría.
- **Arreglo propuesto:** exigir `Path::to_str()` y rechazar con error visible, o codificar la ruta de forma reversible.

### 8. Copia de autoguardado con `sync_all` en el hilo de UI
- **Severidad:** menor. **Sospecha de impacto** (no medido).
- **Evidencia:** `src/ui.rs:2284` llama a `destination.save(&item)` dentro de `handle.update`; `batch::save_one` hace `io::copy` + `sync_all` (`src/batch.rs:330-390`). Con PNG grandes o destino lento puede congelar el panel.
- **Arreglo propuesto:** mover la copia a un worker con cola y publicar el aviso de vuelta al panel, sin cambiar la semántica de no sobrescritura.

## Verificado correcto

- **Plantilla y alias:** `Capture-{date}-{id}-{width}x{height}` por defecto; `{date}/{time}/{datetime}/{width}/{height}/{name}` equivalen exactamente a `{fecha_corta}/{hora}/{fecha_hora}/{ancho}/{alto}/{nombre}` y `{fecha}` sigue siendo segundos Unix. Validación estricta de campos desconocidos, rutas, dispositivos, ADS y longitud final (`src/naming.rs`).
- **Sin sobrescritura:** `create_new` en `batch::save_one`, `save_flow::DiskFs` y `autosave`; colisiones con sufijo; archivo previo intacto (pruebas).
- **Rutas >260:** programa `rustc` aislado en Temp: directorio de 309, destino de 347 y nombre de 255 unidades dentro de 565; `create_new`, lectura, `read_dir` y `canonicalize` funcionan sin `\\?\` explícito (Rust std aplica verbatim automáticamente).
- **Preferencias atómicas:** escritura temporal + `rename`, respaldo explícito de corruptos (`src/preferences.rs:157-162,1743-1790`).
- **Destino desaparecido / almacén temporal:** `Destination::save` detecta la carpeta borrada o retargeteada y rechaza `Capturador\Clipboard` y sus subcarpetas (incluida junction) por componentes canónicos.

## Pruebas focalizadas ejecutadas

- `cargo test --locked autosave` → 17 passed, 0 failed.
- `cargo test --locked naming` → 19 passed, 0 failed.
- `cargo test --locked save_flow` → 23 passed, 0 failed.
- `template_preview` 1, `name_variable` 2, `policy_max` 1, `retention` 4, `save_one` 1, `collision` 5 → todas ok.
- No se ejecutó la suite completa (instrucción del encargo).

## Pendiente

- Confirmar con prueba aislada las sospechas 4, 6, 7 y 8.
- `docs/swarm-status.md` sigue publicando 648/685 pruebas frente a la línea base 731/768 del coordinador; actualizar tras consolidar.