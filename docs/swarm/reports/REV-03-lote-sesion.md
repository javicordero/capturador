# REV-03 · Lote y sesión

- Fecha: 2026-12-09 · Proyecto: C:\Users\Usuario\Desktop\capturador
- Alcance: `src/batch.rs`, `src/panel_state.rs` y su cableado real en `src/ui.rs`, `src/toast.rs`, `src/gallery.rs`, `src/panel_view.rs`, `src/view.rs`.
- Modo: solo lectura; el único archivo escrito es este informe.
- Etiquetas: **fallo comprobado** = comportamiento deducido del código con ruta exacta (sin prueba nueva dedicada por la restricción de solo lectura); **sospecha** = falta decisión de producto o comprobación en vivo.

## Hallazgos

### H1 · Aviso huérfano al reemplazar el lote — importante · fallo comprobado

- Evidencia:
  - `Batch::complete` vacía el lote si `!append && !session`: `src/batch.rs:89-94`.
  - La finalización de captura apila el aviso nuevo sin retirar los viejos: `src/ui.rs:2293-2309` (`s.batch.complete(...)` en 2306; `s.show_toast(...)` en 2309).
  - Con dos tarjetas, `ToastStack::push` cancela todos los plazos: `src/toast.rs:374-382`.
  - `clear_toasts` (`src/ui.rs:1493-1501`) solo se usa al vaciar, terminar o iniciar sesión (`src/ui.rs:1672, 1698, 1714`).
- Pasos reproducibles: dos capturas sueltas seguidas (Impr Pant). La segunda vacía el lote de la primera, pero el aviso de la primera sigue visible; ambos quedan sin autodesvanecido y los botones del aviso huérfano no hacen nada (`capture_path` devuelve `None`, `src/ui.rs:1568-1573`; acciones en `src/ui.rs:1528-1561`). Igual tras quitar una captura desde la galería: `Remove` no limpia avisos (`src/ui.rs:1622-1638`).
- Arreglo propuesto: si el lote se reemplazó (`!append`), `clear_toasts()` justo antes de `show_toast`; o un `ToastStack::prune(ids)` llamado desde `sync_gallery`/`Remove`. La tarjeta nueva debe mostrarse después.
- Hueco de pruebas: ninguna prueba cruza `Batch` con `ToastStack`; `toast::tests` prueba la pila aislada.

### H2 · Sin rearme del temporizador al descartar — menor · fallo comprobado

- Evidencia: `has_auto_timer` exige una única tarjeta (`src/toast.rs:338-340`); `push` con ≥2 cancela plazos (`src/toast.rs:374-382`); `dismiss` retira la tarjeta sin rearmar nada (`src/toast.rs:405-414`).
- Pasos reproducibles: captura suelta + Ctrl+Impr Pant (añadir) → dos tarjetas fijas; descartar una → la restante ya no se desvanece nunca.
- Arreglo propuesto: en `dismiss`, si `!session && cards.len() == 1`, asignar `deadline_ms = now + AUTO_DISMISS_MS` a la restante (salvo que ya esté desvaneciéndose); prueba unitaria en `toast.rs`.
- Hueco de pruebas: no hay prueba de descarte con rearme.

### H3 · Acumulación de PNG en el almacén del lote sin limpieza — importante · sospecha

- Evidencia: cada ejecución crea un directorio único (`Store::new` → `Store::under`, `src/batch.rs:143-170`) y escribe PNG dentro (`record`, `src/batch.rs:172-215`; `import_png`, `src/batch.rs:225-271`). El `Store` es un singleton perezoso (`src/ui.rs:2264-2266`, `991-994`) y no hay `Drop` ni limpieza: `rg -n "remove_dir_all" src` solo encuentra código de pruebas y módulos ajenos al almacén.
- Consecuencia: `%LOCALAPPDATA%\Capturador\Clipboard` crece indefinidamente entre arranques; el historial y el autoguardado lo protegen a propósito, pero nadie lo purga.
- Arreglo propuesto: purga por antigüedad al arrancar (borrar directorios de ejecuciones anteriores, excluyendo el actual) o reutilizar un único directorio con limpieza de archivos no referenciados. No borrar los del proceso actual: el portapapeles puede referenciar rutas con `CF_HDROP`.
- Hueco de pruebas: ninguna prueba afirma la política de limpieza (las de `batch` crean y borran su propio `Store::under`).

### H4 · Nombre sugerido con `Batch::last` frente al último visible — menor · sospecha latente

- Evidencia: `last()` es la captura de id mayor (`src/batch.rs:31-33`), no la última visible; `move_selection` (`src/batch.rs:51-73`) y `adopt` (`src/batch.rs:109-121`) pueden desalinearlas. `save` deriva el nombre de `last` (`src/ui.rs:2430-2444`; `suggested_name` en `2449-2461`).
- Impacto observable hoy: nulo o casi nulo, porque el nombre solo se usa en el diálogo de archivo cuando hay una única captura; con varias se abre carpeta y `file_name` es `None` (`src/ui.rs:2483`). Queda como inconsistencia latente si se reutiliza `suggested_name` con lotes.
- Arreglo propuesto: derivar el nombre de la captura asociada a la ruta que se guarda (o de `panel_target()`), no de `last`; prueba con lote reordenado.
- Hueco de pruebas: no hay prueba de nombre sugerido tras reordenar o adoptar.

### H5 · Errores de copia al lote descartados al recuperar del historial — menor · fallo comprobado

- Evidencia: `if let Ok(capture) = store.import_png(...)` ignora el error (`src/ui.rs:998-1001`); el aviso solo cuenta adoptadas y fallos de lectura del historial (`src/ui.rs:1007-1021`). Si todas fallan: «0 copias recuperadas al lote.» sin causa.
- Arreglo propuesto: contar esos errores y añadirlos al aviso (o devolverlos como `failed`).
- Hueco de pruebas: no hay prueba de recuperación con selección (solo el aviso sin selección, `src/ui.rs:4104-4109`).

## Verificado que está bien (pruebas focalizadas ejecutadas)

- `cargo test --locked batch::tests` → 14 passed, 0 failed (720 filtradas).
- `cargo test --locked panel_state::tests` → 26 passed, 0 failed (708 filtradas).
- `cargo test --locked toast::tests` → 26 passed, 0 failed (708 filtradas).
- `cargo test --locked ui::tests` → 40 passed, 0 failed (694 filtradas).
- `Batch`: iniciar sesión vacía y activa; finalizar conserva; `complete(append)` acumula o reemplaza; `adopt` conserva metadatos y no duplica ids; `remove_ids` conserva orden/sesión; `move_selection` mantiene el orden relativo (`src/batch.rs:22-133`).
- `PanelState`: un ocultado del usuario sobrevive a revelaciones espurias; salir es terminal; captura bloquea revelaciones y autodesvanecido; ajustes abiertos bloquean auto-ocultado (`src/panel_state.rs:340-470`).
- Selecciones huérfanas: `panel_selected` se poda en `sync_gallery` (`src/ui.rs:1419`) y la selección/ancla de la galería en `set_items`/`sync_thumbnails` (`src/gallery.rs:261-296`).
- Cancelar captura deja lote y portapapeles intactos (`src/ui.rs:2313-2317`).
- «Guardar todo» continúa tras un fallo y reporta parciales con conteo exacto (`save_many_report`/`save_many`, `src/batch.rs:403-461`; pruebas en `575-605` y `657-690`).
- Sin índices fuera de rango encontrados: `ToastStack::card_rect` valida `MAX_VISIBLE` (`src/toast.rs:256-267`) y la vista recorre todas las tarjetas con scroll (`src/toast.rs:1053-1076`).

## No realizado

- Sin prueba en vivo de GUI, portapapeles ni bandeja (no requerida para esta revisión).
- No se añadieron pruebas automatizadas nuevas para H1/H2/H5: el encargo es de solo lectura y el único archivo permitido es este informe.
- No se ejecutó la suite completa; la línea base indicada por el hub no se repitió.