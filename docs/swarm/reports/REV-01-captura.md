# REV-01 (captura) — revisión a fondo

Fecha: 2026-12-09. Alcance: `capture.rs`, `capture_modes.rs`,
`screenshots.rs`, `panel_click_diag.rs` (lectura), más `ui.rs`/`platform.rs`
donde se orquesta la captura. Revisión solo de lectura: sin cambios de código,
configuración ni documentación (este informe es el único archivo escrito).

## Verificado

- `cargo test --locked capture::`: **101 passed, 0 failed, 1 ignored**
  (632 filtered). Cubre geometría (origen negativo, arrastre inverso, huecos
  entre monitores, clamp de bordes), recorte DIB→RGBA píxel a píxel, máscara
  de huecos, PNG roundtrip y los vectores T-1…T-12.
- `cargo test --locked panel_click_diag::`: **5 passed, 0 failed**.
- Las pruebas RG-02 son puras y deterministas (DIB sintética; sin pantalla,
  ratón ni hardware). T-4 es estructural (escanea el texto fuente), no ejecuta
  el chequeo DPI real; el propio comentario lo admite.
- BitBlt con teardown seguro: el snapshot y la copia dimificada devuelven
  `Err` y liberan por RAII; los fallos de pintado cancelan de forma
  idempotente y el bucle termina sin dejar la ventana viva.
- Recorte: `crop_bgra_to_rgba` es la única ruta de producción; fuerza alfa
  255, ordena BGRX→RGBA correctamente y deja los huecos en negro opaco.
- No hay truncamiento i16: coordenadas i32/i64 con saturación en toda la
  geometría.

## Fallos comprobados

1. **Importante — Ajustes no se excluye de la captura.**
   - Evidencia: `src/ui.rs:3468-3479` crea la ventana `settings` con
     `WindowsWindowOptions::default().no_activate(demo.open_settings)` y sin
     `exclude_from_capture`. El panel (`src/ui.rs:77`), el HUD
     (`src/ui.rs:100`), galería, toast, pin y editor (`src/ui.rs:3489`) sí
     se excluyen.
   - Rune: `WindowsWindowOptions::default()` deja
     `exclude_from_capture: None` (`window/spec/options.rs:640-646` y
     `effective_exclude_from_capture`, línea 763): afinidad por defecto de
     Windows, sin `WDA_EXCLUDEFROMCAPTURE`.
   - Impacto: con Ajustes abierto, una captura de región/monitor/principal/
     escritorio lo incluye (Impr Pant es global y dispara igual).
   - Arreglo propuesto: en `src/ui.rs:3478`, mismo patrón que el panel:
     `WindowsWindowOptions::default()`
     `.no_activate(demo.open_settings)`
     `.exclude_from_capture(std::env::var_os("CAPTURADOR_DEMO").is_none())`.
   - Pendiente: verificación en vivo con `GetWindowDisplayAffinity` sobre las
     ventanas del proceso y perfil aislado (aquí solo evidencia de código).
2. **Menor — Estado del panel atascado en `capturing`.**
   - Evidencia: `start_capture` aplica `CaptureStarted` en
     `src/ui.rs:2212` y retorna sin `CaptureFinished` si faltan
     `handle`/`panel` (`src/ui.rs:2213-2214`), si falla `hide_windows`
     (`src/ui.rs:2225-2228`) o si falla el spawn del hilo
     (`src/ui.rs:2335-2339`). `src/panel_state.rs:309-311` deja
     `capturing = true` hasta un `CaptureFinished` que nunca llega.
   - Impacto: se ignoran Toggled/TrayClicked y el auto-ocultado queda inactivo
     hasta reintentar otra captura.
   - Arreglo propuesto: aplicar `CaptureFinished` en esas tres salidas.

## Sospechas (no confirmadas)

3. **Menor — Activación aceptada con solo foco.**
   `src/capture.rs:2727` acepta `GetForegroundWindow()==hwnd ||
   GetFocus()==hwnd`. `SetFocus` puede tener éxito aunque
   `SetForegroundWindow` sea denegado; entonces el teclado seguiría en la
   app anterior y Escape no llegaría al overlay. Reproducible solo con
   denegación de primer plano real.
4. **Menor — `mask_monitor_holes` es O(ancho×alto×monitores).**
   `src/capture.rs`, bucle por píxel: recorre todo el DIB cuando hay
   cualquier hueco. En escritorios grandes multi-monitor (debug) puede añadir
   cientos de ms antes de mostrar el overlay. Arreglo: calcular por fila los
   tramos cubiertos (como `virtual_screen_has_holes`) y rellenar solo los
   tramos descubiertos.
5. **Menor — Un panic fuera del wndproc puede dejar el overlay vivo.**
   El `catch_unwind` de `run_overlay`/picker cubre solo el procedimiento de
   ventana; entre `CreateWindowExW` y el teardown no hay guard RAII del HWND
   ni del contexto. El `catch_unwind` del hilo de `ui.rs` recupera el panel
   pero no destruye el overlay.
6. **Menor (documentación) — Contrato ambiguo ante fallo de BitBlt.**
   `src/capture.rs:12-15` dice `Ok(None)` ante «BitBlt failure», pero el
   snapshot (`src/capture.rs:1647`) y la copia dimificada
   (`src/capture.rs:2579`) devuelven `Err`; solo los BitBlt de pintado
   cancelan.

## Límites declarados

- R-01b visual (arrastre real con ratón, DPI mixto, entrega física de la
  tecla) **no** está verificado por la suite: es manual y sigue abierto,
  como registra `docs/plan.md`.
- No se ejecutó la suite completa ni pruebas en vivo: solo las pruebas
  focalizadas citadas. No se tocaron preferencias ni el registro reales.
- No se revisó la matriz visual de F1-01 (validada manualmente por el usuario)
  ni la interacción real del desplegable.
