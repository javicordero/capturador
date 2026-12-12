# Tablero del enjambre (hub de coordinación)

Estado a **2026-12-11 (ronda Impr Pant F1–F5, guías DOC-M01/DOC-AJUSTES,
cierre documental DOC-FINAL, port multiplataforma XPLAT-00…06, backend Linux
L0–L6 y empaquetado Linux integrados, verificación en WSL2 real, F2 en
curso)**. Este archivo
es el estado compartido: los subagentes no tienen canal peer-to-peer, así que el
hub asigna, consolida y reenvía *handoffs* aquí. Cada worker lee este tablero
antes de trabajar y escribe su informe en `docs/swarm/reports/<task-id>.md`
(archivo propio, sin contención). Ningún worker edita este tablero ni archivos
de otro worker.

## Delegación obligatoria (leer antes de trabajar)

- **Todo lo separable se delega.** El hub no edita: asigna cada archivo
  (incluidos `ui.rs`, `view.rs`, `main.rs`) a un único worker, compila,
  verifica y consolida. No hace módulos, ventanas, documentación ni pruebas
  delegables.
- **Un solo escritor por archivo.** Se paraleliza solo por archivos disjuntos;
  si hay solape, se serializa o un worker entrega contrato y otro integra.
- **Cada informe de hito incluye:** workers activos (sessionID + tarea), qué
  hace el hub y por qué no es delegable, y qué queda pendiente.
- **Si el hub se descubre haciendo trabajo delegable, para y lo delega.**
- **Aislamiento:** cada worker escribe solo su informe y no toca el registro de
  Windows, los datos reales del usuario ni sus preferencias durante las pruebas.

## Modelos

- Main: modelo y variante elegidos en la interfaz. Orchestrator los hereda.
  Workers (`general`, nativo): `opencode-go/subq-savant-1.4-free#max`, fijado
  en `orchestrator.md` (único lugar donde se cambia). El orquestador no elige
  modelo ni variante; si el usuario pide otro, Main lo transmite y se usa ese.
- Configuración multiagente: solo `main` y `orchestrator` personalizados;
  `general` es el worker nativo, sin instrucciones, permisos ni límites propios.

## Decisiones registradas

1. **Tema del sistema por defecto** (Fase 5): `system` por defecto (sigue a
   Windows), `light` y `dark` disponibles. Referencia visual de estilo: configuración «Hex» en
   `C:\Users\Usuario\AppData\Local\Temp\opencode\uploads\dcc10dd8-d067-475f-b58b-69597d4ac333\image.png`
   (imagen que el orquestador no puede leer: se respeta como referencia).
2. **Impr Pant → Capturador**: casilla «Usar Capturador como aplicación
   predeterminada para Impr Pant» marcada por defecto **solo en el instalador**
   (consentimiento visible + `ms-settings:easeofaccess-keyboard` + verificación
   física + reversión). Nunca en primer arranque. El respaldo canónico vive en
   `HKCU\Software\Capturador\PrintScreen` con espejo en `preferences.json`; el
   arranque no toma la tecla por su cuenta y la toma explícita (instalador o
   Ajustes → Atajos de teclado, con confirmación) solo se restaura si el valor
   actual sigue siendo el escrito por Capturador.
3. **F1-01 (parpadeo del selector)**: validado manualmente por el usuario el
   2026-12-08; sin matriz visual automatizada ni medición reproducible en CI. No
   equipararlo a verificación por suite ni a cierre por evidencia de código.
4. **Distribución**: local/offline, sin telemetría, sin administrador para uso
   normal, Rune como GUI, sin modificar Windows en pruebas. Release e instalador
   **bloqueados por el usuario** hasta que todo funcione.
5. **SIZE-01**: el defecto de tamaño de cliente se corrige en nuestro código
   (`platform::fit_client_size`) y **no** se parchea `rune`; el arreglo de raíz
   queda pendiente de subir a upstream.
6. **`start_on_login` retirado a propósito**: el campo «Empezar en sesión» ya no
   existe (REMOVE-01). El literal sobrevive **solo** como clave tolerada en
   `KNOWN_ROOT_KEYS` (en `preferences.rs`) para que un `preferences.json`
   antiguo cargue sin error (sin `deny_unknown_fields`) y para que
   `has_unknown_fields` no la trate como ajena al recuperar un archivo corrupto.
   Al guardar, `RETIRED_START_ON_LOGIN` + `root.retain` la eliminan. No es un
   campo ni un ajuste, y `CURRENT_VERSION` no cambia.
7. **`Control::Choice` abre un desplegable real** (DROP-01): activar la fila ya
   no cicla valores; abre un popup con scrim que cierra al pulsar fuera,
   `anchored_fit` (abajo/derecha; el caso «hacia arriba en ventana pequeña» no
   está verificado en vivo), Escape con precedencia sobre la pantalla y teclado
   (↑/↓ con vuelta, Enter, Esc). Verificado headless y en captura en reposo.
8. **`Ctrl+S` es local y queda reservado**: no se registra como atajo global ni
   se puede asignar a otro campo (HK-ATOMIC-01). El guardado del lote sigue en
   `Ctrl+Mayús+S`.
9. **PNG de captura**: `Level(3)` + `Adaptive` y `RGB8` cuando todos los
   píxeles son opacos (CAP-PNG-01). Medido en arnés release: −71-74 % texto,
   −32-44 % UI real, −12-24 % foto; el PNG decodifica idéntico píxel a píxel.
   El coste de tiempo en debug no se midió dentro de la app.
10. **Retención con guarda**: la previsualización aplica la retención
    configurada, pero no borra si hay ventanas fijadas abiertas o capturas en
    el lote (UI-FIX-01). Falta la API de leases por id para levantar la guarda
    con seguridad.
11. **Tamaños derivados del contenido**: galería 560×266; panel 572×176/208
    (+37 con banda Impr Pant → 213/245), HUD 334×68 y aviso 364 de ancho. El
    panel se coloca dentro del **área de trabajo**, no del rectángulo completo
    del monitor.

## Propiedad de archivos (un solo escritor a la vez)

| Archivo | Último propietario | Estado |
|---|---|---|
| `src/ui.rs` + `src/ui/*.rs` | F4-SETTINGS (tras F3-TAKE/UIREF-01) | `ui.rs` es la raíz: `State`, `PanelSecondary`, declaraciones y re-exports; 16 módulos de producción más `tests.rs`. F3/F4 añadieron la reconciliación de arranque, la toma/liberación en `printscreen_setting.rs`, la alternativa persistida y su reserva en `shortcuts.rs` y las acciones nuevas en `settings_bridge.rs` |
| `src/combine.rs` | ED-01 | layouts vertical/horizontal/cuadrícula, límites y errores propios; módulo autónomo |
| `src/main.rs` | UIREF-01 | sin `mod view`; el HUD se movió a `src/ui/session.rs` y `src/view.rs` se retiró (vista legacy de panel eliminada) |
| `src/settings_view.rs` | F4-SETTINGS (tras THEME-SYS-01) | vista de 4 apartados; tarjetas «Atajo de captura» e «Impr Pant en Windows» con filas de estado estáticas admitidas y 4 clases nuevas en `ActionClass` (15 → 19) |
| `src/settings.rs` | F4-SETTINGS (tras THEME-SYS-01) | `ThemeDecision`/`resolve_theme`; acciones de Impr Pant (`CheckPrintScreenDelivery`, `RetryPrintScreen`, `RetakePrintScreen`, `DiscardPrintScreenBackup`), `HotkeyField::CaptureFallback`, validación de reserva/AltGr y confirmación de Impr Pant |
| `src/toast.rs` | TEST-FIX-01 | prueba de tarjetas corregida (la pila expulsa la más antigua); producción sin cambios |
| `src/settings_texts.rs` | F4-SETTINGS (tras SETTINGS-SLIM-01) | catálogo 47 → 89: 42 claves nuevas ES/EN (`settings.capture.*`, `settings.printscreen.*`) con paridad, orden y longitudes probados |
| `src/i18n.rs` | SETTINGS-SLIM-01 | claves de apartados retiradas y texto de Archivos actualizado |
| `src/preferences.rs` | F1-PREF (tras REMOVE-01) | modelo de Impr Pant (`printscreen_written_value`/`origin`, alternativa `capture_fallback`) y `ResetDefaults` que conserva el respaldo; sigue la migración tolerante de `start_on_login` |
| `src/printscreen.rs` | F3-TAKE (tras F2-RECORD/PS-05) | registro canónico `HKCU\Software\Capturador\PrintScreen`, `plan`, migración, `take`/`release`/`reconcile`; el arranque ya no toma Impr Pant (sin `StartupGate`) |
| `src/panel_view.rs` | TRAY-CLEAN-01 (tras PANEL-I18N-01) | `ScrollSpec` sin usar retirado; los chips siguen llamando a `combine_batch` |
| `src/panel_click_diag.rs`, `src/panel_state.rs` | X-01, X-02 | entregados y en uso |
| `src/tray_runtime.rs` | TRAY-CLEAN-01 | entrada de bandeja «Abrir última captura» retirada por completo |
| `src/platform/` | XPLAT (tras THEME-SYS-01) | fachada dividida en `mod.rs`, `api.rs`, `geometry.rs`, `mock.rs`, `windows/*` y `capture/`; ningún `windows_sys` fuera de aquí (XPLAT-00…02) |
| `src/panel_theme.rs` | THEME-SYS-01 | revisado: las paletas ya eran correctas, sin cambios |
| `src/capture_modes.rs`, `src/capture.rs` | RG-02 | pruebas deterministas añadidas |
| `packaging/capturador.iss` | F5-INSTALLER (tras INS-01/02) | registro unificado, toma condicionada y restauración verificada; **compilado el 2026-12-11** con Inno 6.7.3 |
| `packaging/build-installer.ps1` | INSTALLER-VERIFY (Fase 2/3) | script reproducible: build release opcional (`-SkipBuild`), localiza `ISCC.exe`, ejecuta el `.iss` y muestra ruta, tamaño y SHA-256 del artefacto |
| `docs/capturas/**` | CAP-03 (tras CAP-01/01b/02) | reales + headless + toggles y desplegable |
| `docs/plan.md`, `docs/pruebas.md`, `docs/swarm-status.md` | DOC-FINAL + XPLAT + PERF-D1 (tras UIREF-01/DOC-M01) | cifras y estado sincronizados (1098/0/13 en Windows y 907/0/0 en Linux WSL2; 0 avisos; instalador compilado y verificado en silencio; port multiplataforma F0/F1 completadas, backend Linux L0–L6 y empaquetado Linux integrados y verificados en WSL2, F2 en curso; ronda de rendimiento 3c1/3c2 medida en `PERF-AFTER-2.md`/`PERF-AFTER-3.md` e integrada en `PERF-I1.md`/`PERF-I2.md`/`PERF-I3.md`) |
| `README.md` | DOC-FINAL | guía corregida (tarjetas de Impr Pant, alternativa y respaldo, instalador) |

La ronda REV también tocó `panel_theme.rs`, `hotkeys.rs`, `hotkey_host.rs`,
`gallery.rs`, `capture.rs`, `batch.rs`, `save_flow.rs`, `history.rs`
y `history_runtime.rs`; sus informes están en el registro de tareas.

## Registro de tareas

| task-id | Tarea | Resultado | Informe |
|---|---|---|---|
| SET-01 | Vista declarativa de Ajustes (estilo Hex) | entregado e integrado | `reports/SET-01-settings-view.md` |
| SET-02 | Textos ES/EN de Ajustes; detalle técnico aparte | entregado | `reports/SET-02-settings-texts.md` |
| SET-03 | Pruebas de `settings.rs` sin punteros a función | cerrado | `reports/SET-03-settings-tests.md` |
| SET-04 | Ancho del valor/estado (340 pt, tooltip íntegro) | cerrado | `reports/SET-04-settings-value-width.md` |
| PS-03 | Sección «Impr Pant» en Ajustes | cerrado | `reports/PS-03-settings.md` |
| PS-04 | Aviso accionable de Impr Pant en el panel | cerrado | `reports/PS-04-panel-notice.md` |
| ACT-01 | Acceso de teclado al panel (`WS_EX_NOACTIVATE`) | integrado; prueba real pendiente | `reports/ACT-01-panel-activation.md` |
| RG-02 | Pruebas deterministas del recuadro (T-1…T-8) | cerrado | `reports/RG-02-region-tests.md` |
| PNL-02 | Sobrante vertical de 31 pt bajo el estado | confirmado y corregido | `reports/PNL-02-gap.md` |
| PNL-03 | Altura base 260/310 → 230/280 | cerrado | `reports/PNL-03-height.md` |
| PNL-04 | Pruebas del panel a 230/273/280 | cerrado | `reports/PNL-04-tests-230.md` |
| SIZE-01 | Tamaño de cliente exacto en ventanas sin marco | cerrado en código; upstream pendiente | `reports/SIZE-01-client-size.md` |
| CAP-01 | Capturas headless regeneradas | cerrado | `reports/CAP-01-snapshots.md` |
| CAP-01b | Capturas reales (demo, `PrintWindow`) | cerrado | `reports/CAP-01b-real.md` |
| CAP-02 | Pasada final de capturas tras el cambio de tamaño | cerrado | `reports/CAP-02-final.md` |
| COPY-01 | Texto de «Estado de Impr Pant» que negaba la lectura | cerrado | `reports/COPY-01-printscreen-copy.md` |
| COPY-02 | Tres textos que negaban lecturas reales | cerrado | `reports/COPY-02-state-copy.md` |
| DOCS-02 | Estado honesto y al día (documentación) | cerrado | `reports/DOCS-02-status.md` |
| DOCS-03 | Ajustes de estado tras COPY-01 y COPY-02 | cerrado | `reports/DOCS-03-final.md` |
| PS-05 | `Missing` honesto y separación de errores de lectura en `printscreen.rs` | cerrado | `reports/PS-05-state-honesty.md` |
| TXT-01 | Textos de auto-ocultar («Oculta», no «Cierra») | cerrado | `reports/TXT-01-autohide.md` |
| REMOVE-01 | Retirada de «Empezar en sesión» (`start_on_login`) con migración tolerante | cerrado | `reports/REMOVE-01-start-on-login.md` |
| TGL-01 | Knob invertido en Ajustes (activo a la derecha) y su copia legacy | cerrado | `reports/TGL-01-toggle-knob.md` |
| PS-06 | Verificación tras escribir Impr Pant (relectura en crudo) | cerrado | `reports/PS-06-write-verification.md` |
| PS-07 | Verificación de la reversión de Impr Pant | cerrado | `reports/PS-07-revert-verification.md` |
| DROP-01 | Desplegable real en `Control::Choice` (scrim + `anchored_fit`, Escape con precedencia, teclado) | cerrado | `reports/DROP-01-choice-popup.md` |
| CAP-03 | Capturas demo de toggles y desplegable | cerrado | `reports/CAP-03-toggles-popup.md` |
| VER-01 | Verificación independiente (suite, build y restos de `start_on_login`) | cerrado | `reports/VER-01-final.md` |
| REV-01…REV-14 | Revisión a fondo por áreas (captura, portapapeles, lote, guardado, galería, Ajustes, ventanas, atajos, rendimiento, a11y/textos, embalaje/docs, tamaño) | 14 informes | `reports/REV-*.md` |
| UI-FIX-01 | Ajustes excluido de capturas, panel en el área de trabajo, `capturing` sin atascarse y retención con guarda | cerrado en código | `reports/UI-FIX-01.md` |
| SET-TEMPLATE-01 | a11y de interruptores/botones y textos honestos | cerrado | `reports/SET-TEMPLATE-01.md` |
| HIST-RETENTION-01 | Retención real del historial (plan y previsualización) | cerrado en código | `reports/HIST-RETENTION-01.md` |
| SAVE-SUFFIX-01 | Sufijo de colisión unificado en producción | cerrado | `reports/SAVE-SUFFIX-01.md` |
| CAP-PNG-01 | Codificador PNG de captura optimizado (Level(3) + RGB8 si opaco) | cerrado; integrado en `batch.rs` | `reports/CAP-PNG-01.md` |
| HK-ATOMIC-01 | `Ctrl+S` reservado y re-registro atómico con reversión | cerrado | `reports/HK-ATOMIC-01.md` |
| HK-02 | Host de atajo por hilo para Impr Pant | entregado; entrega física manual | `reports/HK-02-thread-hotkey-wiring.md` |
| GAL-FIT-01 | Galería derivada del contenido (560×266, sin recorte) | cerrado | `reports/GAL-FIT-01.md` |
| PANEL-I18N-01 | Textos ES/EN del panel, a11y y teclado | cerrado | `reports/PANEL-I18N-01.md` |
| THEME-CONTRAST-01 | Contraste WCAG de la paleta del panel | cerrado; medición en pantalla pendiente | `reports/THEME-CONTRAST-01.md` |
| DOCS-FINAL-01 | Documentación honesta y al día con las cifras reales | este informe | `reports/DOCS-FINAL-01.md` |
| COMBINE-UI-01 | `combine_batch` restaurado sin editor (combina selección o lote, PNG en memoria, importa y adopta; claves `message.combined`/`message.combine_failed`) | cerrado; `ui::tests` 57/57 | `reports/COMBINE-UI-01.md` |
| TRAY-CLEAN-01 | Restos de la retirada del editor: `ScrollSpec` sin usar y entrada de bandeja «Abrir última captura» | cerrado; suite completa en verde tras TEST-FIX-01 | `reports/TRAY-CLEAN-01.md` |
| ED-01 | Limpieza de módulos retirados y restos documentales; `combine` con límites y errores propios | cerrado en código; suite **819 passed, 0 failed, 3 ignored** en su pasada | `reports/ED-01-analysis.md` |
| TEST-FIX-01 | 4 pruebas desfasadas corregidas sin tocar producción (Impr Pant, idioma, a11y, toasts) | cerrado; suite **754 passed, 0 failed, 3 ignored** en su pasada | `reports/TEST-FIX-01.md` |
| PS-AUTO-01 | Auto-desactivar Recortes al arrancar (una vez por ejecución, reversible) | histórico: sustituido por F1–F5 (el arranque ya no toma Impr Pant) | `reports/PS-AUTO-01.md` |
| SETTINGS-SLIM-01 | Ajustes unificado a 4 apartados (solo filas con control interactivo) | cerrado; suite 762 en su pasada | `reports/SETTINGS-SLIM-01.md` |
| THEME-SYS-01 | Tema Sistema: una sola decisión para contenido y marco | cerrado; +9 pruebas (762 → 771) | `reports/THEME-SYS-01.md` |
| F1-PREF | Modelo de preferencias de Impr Pant y alternativa de captura | entregado; +9 pruebas (suite 828 en su pasada) | `reports/F1-PREF.md` |
| F2-RECORD | Registro canónico de propiedad de Impr Pant y `plan` | entregado; +22 pruebas (suite 850 en su pasada) | `reports/F2-RECORD.md` |
| F3-TAKE | Tomar/liberar Impr Pant y arranque conciliador | entregado; suite 874 | `reports/F3-TAKE.md` |
| F4-SETTINGS | Tarjetas «Atajo de captura» e «Impr Pant en Windows» | entregado; suite 882 | `reports/F4-SETTINGS.md` |
| F5-INSTALLER | Instalador/desinstalador con el registro canónico | entregado; **sin compilar** | `reports/F5-INSTALLER.md` |
| DOC-M01 | Guía M-01/M-06 alineada con el contrato | entregado; nada ejecutado | `reports/DOC-M01.md` |
| DOC-AJUSTES | Guía de Ajustes alineada con el contrato | entregado | `reports/DOC-AJUSTES.md` |
| DOC-FINAL | Cierre documental y corrección de restos | entregado | `reports/DOC-FINAL.md` |
| XPLAT-00 | Reconocimiento multiplataforma: línea base, inventario de Win32 y qué ofrece Rune en Linux/macOS | entregado; línea base **887 passed, 0 failed, 3 ignored** en su pasada | `reports/XPLAT-00-baseline.md`, `reports/XPLAT-00-inventory.md`, `reports/XPLAT-00-rune.md` |
| XPLAT-01 | Toolchain fijada (`rust-toolchain.toml`) y CI de GitHub Actions (Windows + cross-check Ubuntu/macOS) | entregado; workflow ejecutado y en verde | `reports/XPLAT-01-ci.md` |
| XPLAT-02 | Captura dentro de `platform::capture` (fachada portable, backend Win32 y mock) y fusión de `xplat/diagnostics` | entregado en código; overlay/picker reales pendientes de validación manual; suite **896 passed, 0 failed, 3 ignored** | `reports/XPLAT-02-capture-plan.md` |
| XPLAT-03 | Diseño de backends Linux (X11 primero, Wayland después) y macOS | entregado (diseño); sin implementación | `reports/XPLAT-03-linux-macos-design.md` |
| XPLAT-F2 | Continuación de F2: contrato `mock` completo y paridad, `PlatformCapabilities`, `HotkeyError` unificado, fachada en todos los SO con `mock`, visibilidad portable, geometría pura y atajo de hilo solo Windows | integrado en `main`; suite **912 passed, 0 failed, 3 ignored** en su pasada; pendiente backend macOS, retirada del gate maestro (etapas 1–2) y validación manual por SO (el workflow de CI ya se ejecuta en GitHub) | commits de F2 en `main` (sin informe propio) |
| XPLAT-L0…L6 | Backend Linux completo en tres ramas: rutas XDG (preferencias, lote, historial, selector de carpeta, arranque), servicios de escritorio y portapapeles por SO, y captura X11 con límites de Wayland declarados | integrado en `main` con merge commits; type-check Linux OK (`cargo check` y `--tests`, 0 avisos); suite Windows **970 passed, 0 failed, 3 ignored** en su pasada; **validado en WSL2 real (2026-12-11)** | ramas `xplat/linux-paths`, `xplat/linux-services` y `xplat/capture-x11` (sin informe propio) |
| XPLAT-06 | Investigación del empaquetado Linux: formatos (`.deb`, AppImage, tarball), metadata `.desktop`/AppStream/iconos, id de aplicación y bloqueos (licencia, icono, CI) | entregado (investigación); **sin paquete real** | `reports/XPLAT-06-linux-packaging-research.md` |
| PKG | Empaquetado Linux: `build-deb.sh`/`build-deb.ps1`, `build-appimage.sh`, `build-tarball.sh`, metadata e iconos, `packaging/linux/README.md` | integrado en `main`; validación estructural en Windows; **build real en Linux verificado en WSL2** | commits `1fa829f`, `70de6cc`, `d905646`; `packaging/linux/README.md` |
| PKG-ID | Unificación del id de aplicación a `com.capturador.Capturador` (desktop, metainfo, `common.sh`, lifecycle y estructura del `.deb`) | integrado en `main` | commit `8c66571` |
| WSL-LINUX-01 | Verificación en WSL2 real (Arch, WSLg): merge de `wsl/linux-fixes` (6 correcciones), suite Linux, `.deb` y arranque X11 | fusionado en `main`; Windows **971 passed, 0 failed, 3 ignored**; Linux **907 passed, 0 failed, 0 ignored**; `.deb` instalado/desinstalado y arranque X11 comprobado | rama `wsl/linux-fixes` (base 3054cad, HEAD 9402416); `docs/linux-validacion.md` |

Tareas anteriores (revisiones R-*, enjambre W2, auditoría W4, X-01/X-02,
PS-01/02, HK-01, INS-01/02) y las revisiones REV-01…REV-14 conservan sus
informes en `reports/`.

## Verificación vigente (suite, no validación manual)

- `cargo test --locked` en Windows: **1098 passed, 0 failed, 13 ignored**
  (1111 ejecutadas; 2026-12-12, ronda de rendimiento 3c1/3c2). Las 13
  ignoradas son las 3 sondas opt-in (`reg01_t7_real_virtual_rect...`,
  `memory_probe_4k_dib`, `manual_registry_roundtrip`) y los 10 benchmarks de
  rendimiento (`perf_bench::combine_pipeline_8x1080p`,
  `perf_bench::history_scan_50x1080p`,
  `batch::tests::perf_bench_import_paths_3840x4320` y los 7 nuevos de
  PERF-W-M1: `gallery_frame_items`, `gallery_set_items_hidden_visible`,
  `pin_preview_decode_1080p_4k`, `clipboard_publish_decode_4k`,
  `overlay_pixels_1080p_4k`, `compositor_flush` e `history_import_4k`).
- `cargo test --locked` en Linux real (WSL2, Arch): **907 passed, 0 failed, 0
  ignored**. La diferencia con Windows viene de los módulos Windows-only.
- La suite cubre ya el contrato del backend `mock` con la paridad
  `platform_contract_parity`, `PlatformCapabilities`, `HotkeyError`
  unificado, `CaptureVisibility` sobre `CaptureHost`, geometría pura en
  cualquier host y `Chord::needs_thread_hotkey()` fuera de Windows.
- `cargo check --locked --tests` y `cargo check --locked`: OK (0 errores;
  **0 avisos**).
- Linux real (WSL2, Arch, WSLg): compila, pasa la suite y el binario arranca
  en X11. El type-check cruzado desde Windows con shims de `cc`/`ar`
  (`cargo check --locked --target x86_64-unknown-linux-gnu`) sigue siendo una
  comprobación rápida, pero ya no es la única evidencia.
- Empaquetado Linux: el `.deb` real se construyó en WSL2
  (`capturador_0.1.0-1_amd64.deb`, SHA-256
  `639eaf78c1928a3f3ecd0e6e321c53c46dd04dfec65a939e1c377b8c7a02c4ae`), se
  instaló con `dpkg -i --force-depends`, arrancó en X11 bajo WSLg y se
  desinstaló. Los scripts siguen validados estructuralmente en Windows
  (`build-deb.ps1`, dry runs, `sh -n`, YAML de CI). La licencia ya está
  declarada (MIT) y el icono oficial ya está integrado; queda comprobarlo en
  un escritorio Linux real.
- **Release e instalador compilados el 2026-12-11**: el instalador
  publicado de la rc1 (`Capturador-0.1.0-x64-setup.exe`) está verificado en
  GitHub; sus cifras viven solo en `docs/release-notes-0.1.0-rc1.md`. El
  ejecutable y el instalador locales no fijan cifra: cambian en cada
  compilación y se remiden con `Get-Item`/`Get-FileHash`.
  Instalación y desinstalación silenciosas verificadas sin la tarea de Impr
  Pant (ExitCode 0; sin cambios en el ajuste de Windows). La matriz M-06 no se
  ejecutó y tampoco hay validación física de Impr Pant (entrega de la tecla,
  AltGr, política en VM) ni capturas visuales de las tarjetas de Ajustes.
- **Verificación final independiente: pendiente.**
- Cifras anteriores (1032 de la ronda de rendimiento del 2026-12-11, 971 de WSL-LINUX-01, 912 de XPLAT-F2, 896 de XPLAT-02, 819 de UIREF-01, 835 de ED-01, 813 de FINAL-VERIFY-03,
  776 de FINAL-VERIFY-02, 771 de THEME-SYS-01, 762 de SETTINGS-SLIM-01, 754 de
  DOCS-SYNC-01, 789 de DOCS-FINAL-01, 648/685 de DOCS-02/03 y 731/768 de REV)
  quedan como historia.
- Medición de SIZE-01: la pasada a 175 % con el panel de 660×273 dio 1155×478
  px (cliente exacto, 15,1 pt de vacío). Con los tamaños actuales
  572×176/213 no se ha repetido: **sin medir**. Ajustes 800×640 exacto.

## Workers activos al cerrar este tablero

- **Ninguno** al escribir este tablero: F1–F5 y las guías DOC-M01/DOC-AJUSTES
  están entregadas; la verificación final independiente sigue pendiente. El hub
  no edita código; los encargos se abren desde este tablero y cada worker escribe
  en `docs/swarm/reports/<task-id>.md`.

## Pendiente (solo validable por el usuario)

1. Impr Pant vs Recortes de extremo a extremo (validación en vivo): toma
   explícita con confirmación desde Ajustes → Atajos de teclado (o la tarea del
   instalador), entrega física de la tecla, restauración condicionada a
   `actual == WrittenValue`, alternativa `Ctrl+Alt+C` con reserva
   `Ctrl+Alt+X`, AltGr real, política bloqueante en VM y la matriz M-06 del
   instalador. La instalación/desinstalación silenciosa sin la tarea ya está
   verificada; faltan la instalación interactiva, la matriz con la tarea
   marcada y la prueba física.
2. X del panel: ocultar sin salir, proceso y atajos vivos; «Salir» real; que el
   panel no reaparezca solo.
3. `Ctrl+S` local frente a `Ctrl+Mayús+S` global: 1 captura frente a lote,
   cancelación y colisiones. Requiere clic previo en el panel para armar teclado
   (ACT-01).
4. Recuadro → PNG → portapapeles y DPI mixto (R-01b), incluida la entrega física
   de la tecla.
5. Bandeja, también tras reiniciar Explorer.
6. Instalador: faltan la instalación interactiva, la matriz M-06 con la
   tarea marcada, la prueba física de Impr Pant y la firma Authenticode.
7. HUD y pin reales sin captura posible con el gancho actual (solo headless);
   su tamaño con `fit_client_size` no se ha verificado en vivo (HUD 334×68,
   pin 440×310).
8. **Desplegable de `Control::Choice`**: solo está verificado headless y en
    captura en reposo (CAP-03). Falta la interacción real: abrir/cerrar con
    ratón y teclado, que el clic fuera cierre sin cambiar el valor, que Escape
    cierre solo el popup y no la pantalla, y la **apertura hacia arriba** cuando
    la ventana es pequeña (`anchored_fit` no se ha ejercitado en ese caso).
9. **Auto-ocultado**: podría no dispararse si el panel nunca recibió foco,
    porque nace con `WS_EX_NOACTIVATE` y quizá no llega el evento de pérdida de
    foco. Es una **hipótesis sin verificar**, no un hecho ni un defecto
    confirmado.
10. **Impr Pant**: que la relectura confirme el DWORD `0` (PS-06/PS-07) demuestra
    la escritura, **no** que la tecla abra Capturador. Hasta cerrar sesión y
    volver a entrar, Windows puede seguir consumiéndola; ningún aviso del panel
    debe leerse como «ya funciona la tecla».
11. **Mediciones en vivo**: repetir a 175 %, DPI mixto y multi-monitor los
    tamaños del panel (572×176 con 213 de banda; 572×208 con 245), HUD
    (334×68), galería (560×266) y aviso (364 de ancho). Hoy son constantes de
    código y pruebas headless, no medidas de pantalla.
12. **Linux real**: en WSL2 ya está verificado compilar, `cargo test`, el
    arranque X11, y construir/instalar/desinstalar el `.deb`. Sigue siendo del
    usuario probar en su escritorio: captura X11 interactiva, atajos, bandeja,
    portapapeles, DPI y hardware. Guía: `docs/linux-validacion.md`.

## Cómo comunicarse

1. Lee este tablero, `docs/plan.md`, `docs/fase-1.md`, `docs/investigacion.md`
   y `docs/pruebas.md`.
2. Trabaja solo sobre tus archivos; puedes leer los demás.
3. Escribe el resultado en `docs/swarm/reports/<task-id>.md`: API pública,
   dependencias, cómo integrarla, pruebas y bloqueos. Sin logs largos.
4. No edites `main.rs`, `ui.rs` ni `view.rs` salvo que el encargo te los asigne
   como propietario único.

## Ronda de rendimiento, correcciones y divisiones (2026-12-11)

**Objetivo:** cerrar la deuda de rendimiento señalada por REV-11 y FULL-22
(combinar en serie, escaneo del historial que decodificaba cada PNG, cachés sin
tope) y reducir el tamaño de los módulos grandes, sin cambiar el comportamiento
observado por la suite.

**Olas**
1. **Funcional/rendimiento:** arnés `perf_bench` con benchmarks ignorados
   (`605dfc8`) y las optimizaciones de historial, galería, captura, `busy`,
   preferencias, combinación, arranque y cachés (`43a2622`, `c29eee0`,
   `23830f5`, `7edebb9`, `9516484`, `0074449`, `d87e1b6`, `72b627a`).
2. **Divisiones B y C:** nueve módulos partidos en fachada/raíz y submódulos
   (`b174a09`, `1acdaa3`, `adaa82f`, `cfbe6e3`, `950776f`, `cfc0d08`, `f917c06`,
   `0c7608f`, `fd276b0`).
3. **Correcciones y cierre:** restauración de ventanas tras cambiar la
   generación de captura (`c825ec1`), descarte del PNG huérfano de un combine
   obsoleto (`a9941f3`) y previews del pin en asíncrono (`e47efd3`).
4. **Verificación:** medición final en `AFTER-perf.md` y verificación headless
   en `VERIFICACION-headless.md`, ambas sobre `e47efd3`, con la suite final.

La ronda son **22 commits** desde el baseline `71e1e4c` hasta `e47efd3`
(incluye `8da52d6`, documental).

**Mejoras implementadas**
- Combinar en worker con comprobación de generación y sin doble codificación
  (`0074449`); el PNG huérfano de un combine obsoleto se descarta (`a9941f3`).
- Un solo flush de captura y restauración de ventanas unificada (`23830f5`);
  restauración garantizada tras un cambio de generación (`c825ec1`).
- Escaneo incremental del historial sin decodificar y restauración en
  streaming (`43a2622`).
- Tope real de la caché de miniaturas de la galería (`c29eee0`); recorte de
  cachés al ocultar y presupuesto de previews decodificadas del pin
  (`72b627a`).
- Preferencias coalescidas y escritas fuera del hilo de UI (`9516484`).
- `busy` derivado de guards RAII (`7edebb9`).
- Arranque diferido: barrido de temporales en `on_ready` y lecturas de
  registro fuera del camino de arranque (`d87e1b6`).
- Previews del pin decodificadas en asíncrono (`e47efd3`).

**Divisiones estructurales:** `settings_view` (`b174a09`), `preferences`
(`1acdaa3`), `settings` (`adaa82f`), `panel_view` (`cfbe6e3`), `hotkeys`
(`950776f`), `printscreen` (`cfc0d08`), `toast` (`f917c06`), `history`
(`0c7608f`) y `gallery` (`fd276b0`).

**Mediciones reales** (fuente: `docs/swarm/reports/AFTER-perf.md`, commit
`e47efd3`, perfil release, 3 pasadas; baseline `71e1e4c` en
`docs/swarm/reports/BASELINE-perf.md`)
- Combinar 8×1080p: total **320,2 ms** de mediana frente a **326,7 ms** del
  baseline (−6,5 ms, −2,0 %).
- Escaneo del historial en frío (50 entradas 1080p): **7,1 ms** frente a
  **500,9 ms** (−98,6 %).
- A/B interno de importación del almacén: **223,9 → 165,1 ms** (−58,8 ms,
  −26,3 %).
- Arranque instrumentado (`VERIFICACION-headless.md`): ~**47 ms** de mediana
  sumando fases y ~**57 ms** de pared hasta el primer frame. Ruta headless:
  `gpu init` **193,4 ms** de mediana y primer frame **7,0 ms**; el arranque
  headless está dominado por la inicialización de GPU.

**Suite final:** `cargo test --locked` → **1032 passed, 0 failed, 6 ignored**
(`AFTER-perf.md` §7). Las 6 ignoradas son las 3 sondas opt-in y los 3
benchmarks de rendimiento.

**Pendientes y limitaciones**
- **Arranque con ventana real:** pendiente de repetir. Las marcas `[startup]`
  son internas y no cuentan la carga del ejecutable ni la inicialización previa
  de Rune; la referencia W4 (~107 ms hasta `MainWindowHandle`) usa otro arnés y
  no se equipara.
- **Capturas X11 reales:** pendientes en el escritorio Linux del usuario;
  WSL2 ya cubrió build, suite, `.deb` y arranque X11.
- **macOS:** sigue sin backend real (stub `mock` sobre Rune).
- **Validaciones manuales:** matriz M-01…M-07 de `docs/pruebas.md`, entrega
  física de Impr Pant, interacción real de panel/Ajustes/pin y DPI
  mixto/multi-monitor.
- **Headless ≠ GPU real:** no prueba translucidez, sombra DWM, DPI real,
  foco/NOACTIVATE ni interacción.
- `RUNE_STRICT_KEYS` / `RUNE_VERIFY_MEMO` no existen en la revisión de Rune
  fijada (`a32440d`): no se ejecutó ninguna pasada con ellos.

## Ronda de rendimiento 3c1/3c2 (2026-12-12)

**Objetivo:** atacar el pico de memoria y el trabajo repetido de las rutas
calientes señaladas por PERF-A1…A5 (combinar/lote, historial, galería,
portapapeles, pin, miniaturas, overlay, arranque, aviso/HUD y preferencias) y
demostrarlo con un A/B controlado (worktrees + arnés idéntico), no con humo.
Los informes de los workers están en `docs/swarm/reports/PERF-W-*.md` y la
medición centralizada en `PERF-AFTER-2.md` (arnés) y `PERF-AFTER-3.md`
(headless, arranque, idle y memoria).

**Commits de código** (de `PERF-I1.md` y `PERF-I2.md`; sin push):

| Tanda | Commit | Mensaje |
|---|---|---|
| 3c1 | `b6c2b6e` | perf(gallery): prune selection once per frame and memoize card texts |
| 3c1 | `2802637` | perf(clipboard): build DIB formats from a single PNG read |
| 3c1 | `02c8a3d` | perf(history): verify PNG containers without decoding and read entries once |
| 3c1 | `f0bade5` | perf(combine): stream layout rows and validate batch imports by container |
| 3c1 | `43f25c1` | perf(pin): cap concurrent decodes and lease previews in use |
| 3c1 | `a499644` | test(perf): extend the benchmark harness for the new hot paths |
| 3c2 | `7fe791c` | perf(thumbs): bound panel and toast thumbnail caches by decoded bytes |
| 3c2 | `26a7b08` | perf(startup): honest startup marks and deferred first-frame work |
| 3c2 | `c277e08` | perf(toast): skip redundant polling, sizing and HUD repaints |
| 3c2 | `fcdfe44` | perf(overlay): cap paint buffer memory and speed up pixel passes |
| 3c2 | `cb9695a` | perf(prefs): coalesce save completions and drain the writer at exit |

**Mejoras por área**

- **Combinar/lote:** streaming por filas (una entrada o una fila de celdas
  retenida, no todas), salida escrita una vez sin zeroing ni copia RGB→RGBA,
  presupuesto agregado `max_total_bytes` (384 MB por defecto) e `import_png`
  validando el contenedor sin decodificar el raster.
- **Historial:** restauración con una sola lectura/verificación; importación
  validada por estructura sin materializar píxeles; workers con `busy` RAII y
  tickets «última gana» (lista y vista previa).
- **Galería:** poda de selección una vez por frame, memo de tarjetas por
  revisión, `can_move` O(n·log m) sin clonar el lote, top-k con
  `select_nth_unstable_by` y salida temprana si `set_items` recibe la misma
  lista.
- **Portapapeles:** una sola lectura del PNG (decode y formato PNG comparten
  bloque), DIB directo desde RGB, DIBV5 derivado del DIB y `dropfiles` escrito
  directo en el bloque.
- **Pin:** admisión de decodes concurrentes (2), comprobación de generación
  antes de decodificar, leases que impiden desalojar previews en uso y
  liberación de la imagen completa antes del RGBA de la preview.
- **Miniaturas:** presupuesto en bytes con contabilidad real (`w*h*4`,
  deduplicado por `Image::id`), desalojo que protege las visibles (LRU en el
  panel; en el aviso, por bytes entre las no dibujadas) y mapas encogidos al
  ocultar.
- **Overlay:** back buffer liberado tras los primeros frames, presupuesto
  agregado (384 MiB), `dimmed` liberado antes del recorte y pases de píxeles con
  iteradores seguros.
- **Arranque:** marcas honestas (origen `process_age`, `primer_frame_real`
  desde marcas de Rune, alias legado documentado), volcado de marcas del
  anfitrión, bandeja y `sync_hud` diferidos a `on_ready` y fit duplicado
  eliminado.
- **Aviso/HUD:** poll barato con la pila vacía, refresco de tamaño solo al
  cambiar tarjetas, `update_if` para tema/idioma/HUD y coalescing del aviso de
  sesión en un solo update.
- **Preferencias:** finalizaciones coalescidas en un update por turno y
  drenaje de la última escritura al salir vía `rune::fast_exit` (plazo 2 s).

**Mediciones A/B** (medianas old → new; Δ = new − old; fuente
`PERF-AFTER-2.md` §3 y `PERF-AFTER-3.md` §0/§4.1/§5.1). Montaje: worktrees
`old` = `3a83fb5` (`7b63569` + cherry-pick del arnés `a499644`) y `new` =
`47af9e8` (`main`), mismo `perf_bench.rs` en ambos lados (verificado con
`git diff`), builds con target propio, 5 pares válidos por benchmark
alternando old/new y descartando el par si aparece `cargo`/`rustc` ajeno antes
o después.

| Camino (unidad) | n | old | new | Δ | Δ % |
|---|---:|---:|---:|---:|---:|
| combinar 8×1080p, total (ms) | 5 | 341,7 | 260,2 | −81,5 | −23,9 % |
| combinar `import_png` (ms) | 5 | 65,3 | 4,6 | −60,7 | −93,0 % |
| importación al almacén, «antes» (ms) | 5 | 225,1 | 169,2 | −55,9 | −24,8 % |
| importación al historial 4K (ms) | 5 | 48,8 | 17,6 | −31,2 | −63,9 % |
| galería frame 5000 ítems, todos (ms/frame) | 5 | 7,18 | 0,681 | −6,499 | −90,5 % |
| overlay crop 4K completo (ms) | 5 | 9,8 | 6,8 | −3,0 | −30,6 % |
| arranque `ventana` (ms) | 5 | 17 | 8 | −9 | −52,9 % |
| arranque `on_ready` (ms; old `primer_frame`) | 5 | 27 | 18 | −9 | −33,3 % |

Todas son mediciones A/B de esta ronda. `combine/import_png` tiene la mediana
new marcada como ruido (máx 7,7 > 1,5 × 4,6), pero la caída es mucho mayor que
la dispersión. `history/import 4K` incluye decode de validación + copia +
fsync + índice.

**Sin cambio atribuible** (misma campaña; no se leen como mejoras):

| Camino (unidad) | n | old | new | Δ | Lectura |
|---|---:|---:|---:|---:|---|
| pin decode preview 4K (ms) | 15 | 60,8 | 61,8 | +1,0 (+1,6 %) | sin cambio |
| historial scan cold (ms) | 5 | 141 | 142,9 | +1,9 (+1,3 %) | sin cambio |
| portapapeles decode 4K (ms) | 5 | 42,3 | 41,6 | −0,7 (−1,7 %) | ruido |
| combinar encode PNG (ms) | 5 | 160,4 | 160,3 | −0,1 (−0,1 %) | sin cambio |
| importación al almacén, «después» (ms) | 5 | 163,3 | 163,9 | +0,6 (+0,4 %) | sin cambio |
| `DwmFlush` (ms/pasada) | 5 | 6,665 | 6,461 | −0,204 (−3,1 %) | ruido |
| idle, CPU acumulada 90 s (s) | 3 | 0,297 | 0,25 | −0,047 | rangos solapados |
| headless, pared panel/hud/settings (ms) | 5 | 237,6 / 237,9 / 250,1 | 236,2 / 234,0 / 252,4 | −1,4 / −3,9 / +2,3 | ≤ 1,6 %, ruido |

- **Pin, escaneo en frío y decode del portapapeles:** sin cambio atribuible.
- **Escaneo en frío no comparable con PERF-BASE-1:** sus 7,2 ms son otro estado
  del arnés; no se usa esa comparación.
- **`memory_probe_4k_dib` (104,5 → 72,8 MB): NO es una mejora de la ronda.**
  Compara dos implementaciones dentro del mismo binario
  (`CAPTURADOR_MEM_PROBE=old|new`): el modo `old` da 104,5 MB también en el
  binario new, y el modo `new` da 72,8 MB allí. No compara old vs new de la
  ronda.

**Pendientes y limitaciones**

- Los picos de memoria de overlay, pin, miniaturas y combinar siguen siendo
  **teóricos** (cálculo de búferes): no hay sonda de working set para ellos.
- Pin: con más de 6 pins abiertos el presupuesto se supera a propósito (no se
  desaloja lo que está en uso); no se midió el efecto de la admisión.
- Miniaturas: se cuenta `w*h*4` (mip 0); Rune retiene además ~1/3 de mips. Las
  decodificaciones pendientes/fallidas cuentan 0 y panel y aviso tienen cachés
  separadas.
- Arranque: `process_age()` se toma al entrar en `run()` (no al inicio de
  `main`); la bandeja nace en `on_ready` y el alias `primer_frame` es la
  entrada de `on_ready`, no el frame real (`primer_frame_real`).
- Preferencias: lo pendiente se pierde si el proceso no pasa por el fast exit de
  Rune; el gancho es único y la salida puede esperar hasta 2 s al disco.
- Validación PNG estructural: un IDAT con CRC correcto y zlib dañado se acepta
  al importar (lote e historial); `import_png` no pone tope a dimensiones de
  cabecera.
- A/B: datos sintéticos, solo Windows, carga ajena no controlada; una carga que
  empiece y termine dentro de una ejecución no sería detectable. Headless no
  prueba GPU real, DPI, foco ni interacción.
- `rustfmt --check` global sigue fallando por archivos ajenos a la ronda; los
  16 archivos tocados pasan (con `skip_children`).

**Suite final:** `cargo test --locked` → **1098 passed, 0 failed, 13 ignored**
(verificado en `PERF-I3.md`); `cargo check --locked --all-targets` → exit 0
sin avisos.
