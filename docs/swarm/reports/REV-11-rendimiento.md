# REV-11 · Rendimiento y memoria

Fecha: 2026-12-09. Alcance: revisión de rendimiento/memoria del repo completo
contra la auditoría W4 (`docs/swarm/reports/W4-auditoria-rendimiento.md`).
Línea base de la tarea: `cargo test --locked` 731/0/3 y `--features ocr`
768/0/4; binario debug `target\debug\capturador.exe`.
Método de esta pasada: lectura de código y contraste con W4. No hubo medición
en vivo: cerrar la app de bandeja sin matar el proceso no es posible de forma
no destructiva desde el agente, y no se mata ningún proceso. Las mediciones
pendientes van al final con su método exacto.

## Hallazgos

### 1. IMPORTANTE · La LRU de 48 de la galería no está acotada con select-all
- Etiqueta: **fallo comprobado por código** (no reproducido en vivo).
- Evidencia: `src/gallery.rs:299-300` construye `wanted = visibles ∪
  seleccionados`; `src/gallery.rs:397-405` nunca desaloja visibles ni
  seleccionados y hace `break` si no hay víctima; `src/gallery.rs:437`
  `select_all` selecciona todo. Tras Ctrl+A y un cambio de generación (nueva
  captura, cambio de escala), `sync_thumbnails` pide una miniatura por cada
  seleccionada y `evict_lru` no puede retirar ninguna: el tope de 48 deja de
  cumplirse y crece con el lote.
- Magnitud: no medida aquí. W4 midió ~61 KB por miniatura; con 1000
  seleccionadas son decenas de MB solo de miniaturas (además de las entradas
  vivas en `ImageCache`).
- Arreglo propuesto: acotar `wanted` a `MAX_CACHED_THUMBS` priorizando
  visibles y, dentro de seleccionadas, las últimas tocadas; o retener solo la
  selección visible + ancla. `evict_lru` debe poder superar el tope aunque haya
  seleccionadas (prioridad visible > selección > LRU). Prueba: 100 ítems,
  `select_all`, cambio de generación → `thumbnail_count() <= 48`.

### 2. IMPORTANTE · El primer render del editor ocurre en el hilo de UI
- Etiqueta: **fallo comprobado por código**; magnitud no medida.
- Evidencia: la carga decodifica en worker (`src/ui.rs:718-724`), pero
  `Editor::apply_loaded_document` (`src/editor.rs:150-156`) llama a
  `sync_preview` (`src/editor.rs:426`), que ejecuta
  `EditDocument::render_rgba` (`src/edit_engine.rs:651`): clona el RGBA
  original completo y reaplica las operaciones. Se invoca desde
  `editor.update(...)` en `src/ui.rs:728-731` (y en combinar,
  `src/ui.rs:789-793`).
- Impacto: a 4K son ~33 MB de clon + operaciones por carga; el motor admite
  hasta 256 MB (`max_rgba_bytes`), así que en 8K puede congelar decenas o
  cientos de ms. Es el mismo riesgo abierto de W4 (#10), pero incluye la carga
  inicial, no solo las herramientas.
- Arreglo propuesto: renderizar la previsualización en el worker de carga y
  aplicarla ya lista (`apply_loaded_document_with_preview(doc, rgba)`), sin
  `sync_preview` en UI. Prueba: cargar un documento grande y comprobar que el
  hilo de UI no ejecuta `render_rgba`.

### 3. IMPORTANTE · El editor retiene el documento al cerrarse
- Etiqueta: **fallo comprobado por código**; la cifra es **estimación**.
- Evidencia: el editor se crea con `keep_running` (`src/ui.rs:3312`), así que
  cerrar oculta; `Editor` guarda `document: Option<EditDocument>` y
  `pixels: Pixels` (`src/editor.rs:38-45`) y no hay `on_window_released` que los
  limpie (solo los pins lo usan, `src/pin_runtime.rs:475-483`).
- Impacto: tras editar un 4K y cerrar, quedan retenidos el RGBA original, el
  PNG original, la previsualización RGBA y su textura (≈100 MB estimados); a 8K,
  varios cientos. Está acotado a un documento (no crece al reabrir), pero se
  mantiene mientras la app viva.
- Arreglo propuesto: al ocultarse/liberarse la ventana, limpiar documento y
  píxeles (o liberar tras un tiempo). Prueba: cargar, cerrar y
  `!editor.has_document()`.

### 4. MENOR · Galería y aviso conservan miniaturas al cerrarse
- Etiqueta: **fallo comprobado por código** (retención acotada, no fuga).
- Evidencia: galería hasta 48 (`src/gallery.rs:41`) y aviso hasta 8
  (`src/toast.rs:72`, `src/toast.rs:596`). No crece con el uso, pero no se
  vacía al ocultar la ventana.
- Arreglo propuesto: limpiar la caché al ocultar si no hay ventana visible.

### 5. MENOR · Documentación de estado desfasada
- Etiqueta: **fallo comprobado**.
- Evidencia: `docs/plan.md:15-16` y `docs/swarm-status.md:124-125` dicen
  648/685 pruebas; la línea base verificada de esta tarea es 731/768.
- Arreglo: actualizar esas cifras al cerrar el bloque (no lo hago: READ-ONLY).

## Lo que sí está correcto (contraste con W4)

- **Panel acotado a 8**: `src/ui.rs:50` y `src/ui.rs:2191`; `Thumbs::sync`
  conserva exactamente lo pedido (`src/panel_thumbs.rs:110`) y la prueba
  `src/ui.rs:4476-4479` lo cubre.
- **Aviso acotado a 8**: `src/toast.rs:72` y `src/toast.rs:596`.
- **LRU de galería en scroll normal**: `src/gallery.rs:397`, con pruebas en
  `src/gallery.rs:1602-1609`; el fallo es solo la selección múltiple (#1).
- **Decodificación fuera del hilo de UI**: `ImageCache::file_scaled` decodifica
  en workers de Rune (documentado en `rune-image/src/cache.rs`), y los caminos
  propios usan worker: editor `src/ui.rs:718-724`, pin
  `src/pin_runtime.rs:367-369`, OCR `src/ui.rs:1207-1213`, portapapeles
  `src/ui.rs:2402-2406`, historial `src/ui.rs:875-884`, combinar
  `src/ui.rs:783-790`.
- **Reposo sin timers propios**: `toast::poll` no programa alarma sin tarjetas
  (`src/toast.rs:787-820`) y `gallery::poll` no programa nada
  (`src/gallery.rs:631-635`). W4 midió 0,031 s de CPU en 95 s (release); no
  re-medido en debug.
- **Arranque de 7 ventanas**: panel, HUD, galería, aviso, Ajustes y editor se
  crean al arrancar (`src/ui.rs:3228`, `src/ui.rs:3312`; pins bajo demanda).
  W4 midió ~102 MB release y el experimento de crearlas bajo demanda se
  revirtió con evidencia (reabrir el panel subía a 128,5 MB): es decisión
  registrada, no defecto nuevo.
- **Pins**: el registro se retira en `on_window_released`
  (`src/pin_runtime.rs:475-483`), sin fuga por pin abierto/cerrado.
- **Hilos de atajos**: `ThreadHotkey::stop` postea `WM_QUIT` y hace `join`
  (`src/hotkey_host.rs:216-233`); `Drop` lo llama.
- **Verificación ejecutada**: `cargo test --locked bounded` y
  `cargo test --locked repeated_sync_with_unchanged_items_is_a_noop` → OK
  (exit 0; 733 filtradas de 734 en el binario de pruebas).

## Mediciones pendientes (método exacto)

1. Aislamiento: `$root = Join-Path $env:TEMP 'rev11-profile';
   New-Item -ItemType Directory -Force $root; $env:LOCALAPPDATA = $root;
   $env:APPDATA = $root` (perfil temporal; no se toca HKCU real).
2. Arranque/reposo debug: `Start-Process .\target\debug\capturador.exe
   -PassThru`; esperar 15 s; cada 5 s durante 60 s:
   `$p.Refresh(); [pscustomobject]@{ CPU=$p.TotalProcessorTime;
   WS=$p.WorkingSet64; Threads=$p.Threads.Count; Handles=$p.HandleCount }`.
   Criterio: delta de CPU ≈ 0 y WS plano. Cierre con `CloseMainWindow()`
   (nunca `Stop-Process`); si no termina, no se ejecuta.
3. Galería 20: `$env:CAPTURADOR_SHOT='gallery';
   $env:CAPTURADOR_GALLERY_DEMO='20'`; lanzar, esperar ~10 s a que decodifique,
   muestrear WS/hilos/handles y comparar 4 vs 20 vs 200 (debe ser plano si la
   LRU funciona en el camino sin selección).
4. RAM con 20 capturas en el panel: no hay hook para sembrar 20 en el lote
   (las escenas del panel usan 3, `src/ui.rs` PANEL_SCENES); no medible sin
   exponer un hook. Cobertura actual: prueba de tope `src/ui.rs:4476-4479`.
5. Abrir/cerrar 20 veces cada ventana (panel, Ajustes, galería, editor, aviso,
   HUD, pin) midiendo WS/handles antes y después: requiere interacción real;
   no hay automatización en el repo. Pendiente de validación manual.

## Conclusión

W4 sigue vigente en lo esencial: cachés del panel/aviso acotadas, decodificación
fuera de UI y reposo sin timers propios. Las desviaciones nuevas son la LRU de
galería con selección múltiple (#1), el render inicial del editor en UI (#2) y
la retención del documento del editor al cerrarse (#3). Ninguna se ha medido en
vivo en esta pasada; las tres tienen arreglo localizado y prueba propuesta.