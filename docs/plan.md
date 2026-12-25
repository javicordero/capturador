# Plan de implementación y aceptación

El usuario autorizó avanzar de Fase 2 a Fase 5 sin pedir confirmación entre fases. Una fase se marca integrada cuando existe un binario reproducible y pasan sus pruebas automatizables; «integrada» no equivale a «validada físicamente». Registrar fallos no bloqueantes y continuar el trabajo independiente. La aplicación es local, sin telemetría ni privilegios de administrador para su uso normal; Rune es la interfaz principal y Win32 se limita a integración con el escritorio.

## Criterios de lanzamiento en Linux

Linux es la plataforma de desarrollo activo. Windows queda aplazado.
Antes de una estable, completa la [matriz de la candidata](linux-validacion.md#validación-de-la-candidata)
en los dos equipos físicos. Bloquean la estable los flujos esenciales sin
validar o fallidos y las regresiones graves de funciones con soporte anunciado.
Registra aparte las mejoras de otros escritorios y los defectos menores.

## Port multiplataforma (2026-12-11)

Port a Linux sin cambiar el comportamiento en Windows. La fachada
`platform` tiene backend real en Windows y Linux, y `mock` en el resto:
`src/main.rs` arranca el shell de Rune en Linux.
En esa fecha se verificaron en WSL2 la compilación, la suite, el `.deb` y el arranque X11.

| Fase | Estado | Detalle |
|---|---|---|
| F0 · Fachada `platform` | **Completada** | `src/platform.rs` pasó a `src/platform/` (`mod.rs`, `api.rs`, `geometry.rs`, `mock.rs`, `windows/*`, `capture/`). Grep verificado: **ningún uso de `windows_sys` fuera de `src/platform/`**. |
| F1 · Toolchain y CI | **Completada; workflow ejecutado y en verde** | `rust-toolchain.toml` con el canal `stable` documentado y `.github/workflows/ci.yml`: job Windows (suite + checks) y cross-check Ubuntu con `cargo check`. **Ejecutado en GitHub y en verde para 0831bfa.** |
| F2 · Backend Linux | **En curso (Linux integrado)** | Diseño en `docs/swarm/reports/XPLAT-03-linux-macos-design.md` y plan de captura en `XPLAT-02-capture-plan.md`, tras el reconocimiento `XPLAT-00`. Integrado en `main`: contrato completo del backend `mock` y prueba de paridad `platform_contract_parity`; `PlatformCapabilities` + `capabilities()` por backend; `HotkeyError` unificado en `api.rs`; `CaptureVisibility` portable sobre el trait `CaptureHost` (Windows real + host falso en pruebas); pruebas puras de geometría en cualquier host; `Chord::needs_thread_hotkey()` es `false` fuera de Windows. Backend Linux (L0–L6) integrado desde `xplat/linux-paths`, `xplat/linux-services` y `xplat/capture-x11`: fachada `src/platform/linux/*` (ciclo de vida, ventana, DPI, marco, panel, tema, sonido, shell, locale, hora local, unidades, input, registro XDG/Unsupported, atajos Rune, portapapeles arboard, diagnóstico), rutas XDG en preferencias/lote/historial/selector, autostart XDG, captura X11 completa (región con overlay propio, ventana EWMH, monitor RandR, principal, escritorio) y Wayland por el portal Screenshot; `main.rs` compila y arranca el shell en Linux. Type-check Linux OK (`cargo check` y `--tests`, 0 avisos). La suite y el `.deb` ya se verificaron en WSL2 real (Arch, WSLg), incluido el arranque X11; la validación en el escritorio del usuario sigue pendiente. |
| Empaquetado Linux | **Integrado; `.deb` verificado en WSL2** | `packaging/linux/`: `.deb` (`build-deb.sh`; `build-deb.ps1` prueba la estructura en Windows), AppImage (`build-appimage.sh`), tarball (`build-tarball.sh`), metadata `.desktop`/AppStream e iconos con id `com.capturador.Capturador`. Flatpak no es razonable aún, Snap está descartado. RPM (`build-rpm.sh`) desde la 1.0.5. Job `linux-package` en CI. El `.deb` real sí se generó, instaló y desinstaló en WSL2 (Arch), y el binario arrancó en X11 bajo WSLg; el job `linux-package` de CI existe y se ejecuta en GitHub. El AppImage se validó en escritorio real (Arch Linux/KDE Wayland, 2026-12-18: build, arranque FUSE y sin FUSE, `--desktop-capabilities` y panel; captura interactiva, bandeja y atajos vía AppImage sin probar) y se habilitó en CI/release; primer run en GitHub pendiente del push. |

**Cifra vigente de la suite** (sustituye a las históricas de este documento):
`cargo test --locked` en Windows → **1140 passed, 0 failed, 18 ignored** (1158
ejecutadas; 18 ignoradas = 3 sondas opt-in + 15 benchmarks de rendimiento;
medido el 2026-12-12). En
Linux real (WSL2, Arch), la última medición sigue siendo **907 passed, 0 failed,
0 ignored** (2026-12-11; no repetida en esta ronda).
`cargo check --locked` y `cargo check --locked --tests` → 0 errores, **0 avisos**.
La suite respalda que el comportamiento en Windows no cambió. La ronda de
rendimiento 3c1/3c2 (2026-12-12) está medida en
[`PERF-AFTER-2.md`](swarm/reports/PERF-AFTER-2.md) (arnés) y
[`PERF-AFTER-3.md`](swarm/reports/PERF-AFTER-3.md) (headless, arranque, idle y
memoria), e integrada en [`PERF-I1.md`](swarm/reports/PERF-I1.md) y
[`PERF-I2.md`](swarm/reports/PERF-I2.md). Cifras A/B medidas (mediana old → new):
combinar 8×1080p total **341,7 → 260,2 ms** (−23,9 %), importación del almacén
**225,1 → 169,2 ms** (−24,8 %), importación al historial 4K **48,8 → 17,6 ms**
(−63,9 %), frame de galería con 5000 ítems y todo seleccionado **7,18 → 0,681
ms/frame** (−90,5 %), recorte del overlay 4K **9,8 → 6,8 ms** (−30,6 %) y
`ventana` del arranque **17 → 8 ms** (`on_ready` 27 → 18 ms). Sin cambio
atribuible: decode de preview del pin (60,8 → 61,8 ms), escaneo del historial en
frío (141 → 142,9 ms), decode del portapapeles 4K (42,3 → 41,6 ms), idle y
headless. **Histórico:** la ronda del 2026-12-11
([`AFTER-perf.md`](swarm/reports/AFTER-perf.md)) midió combinar 320,2 ms frente
a 326,7 del baseline, escaneo del historial 7,1 ms frente a 500,9, importación
223,9 → 165,1 ms y ~47 ms de suma de fases en el arranque; sus cifras de escaneo
no son comparables con las de esta ronda (distinto estado del arnés).

**Avances de F2 ya integrados en `main` (verificados por la suite):**
- Contrato completo del backend `mock` y prueba de paridad
  `platform_contract_parity`.
- `PlatformCapabilities` + `capabilities()` por backend.
- `HotkeyError` unificado en `api.rs`.
- `platform` compila en todos los SO: backend real en Windows y Linux, `mock`
  para pruebas y sistemas sin backend.
- `CaptureVisibility` portable sobre el trait `CaptureHost` (Windows real +
  host falso en pruebas).
- Pruebas puras de geometría que corren en cualquier host.
- `Chord::needs_thread_hotkey()` es `false` fuera de Windows.
- Backend Linux real: fachada `src/platform/linux/*`, rutas XDG y autostart
  XDG, portapapeles arboard y servicios de escritorio.
- Captura X11 completa (región, ventana EWMH, monitor RandR, principal y
  escritorio); en Wayland se usa el portal Screenshot (validación manual pendiente).
- Empaquetado Linux: scripts de `.deb`, AppImage y tarball, metadata e iconos
  con id `com.capturador.Capturador`, y job `linux-package` en CI.

**Pendiente (no marcar como hecho):** validación en el escritorio Linux del
usuario (captura X11 interactiva, atajos, bandeja, portapapeles, DPI mixto y
hardware), aunque compilar, `cargo test`, el `.deb` y el arranque X11 ya se
verificaron en WSL2; retirada del gate maestro (etapas 1–2);
y validación manual de la captura en Windows (overlay, picker y GDI) fuera de
la suite.
- Validación en escritorio real de la captura en Wayland por portal y del
  scroll en Linux. El diagnóstico previo del portal (2026-12-12) se conserva en
  [`swarm/reports/WAYLAND-01-portal-handoff.md`](swarm/reports/WAYLAND-01-portal-handoff.md)
  y la investigación previa del scroll (2026-12-14) en
  [`captura-scroll-linux.md`](captura-scroll-linux.md).

## Estado de la última ejecución (2026-12-11, ronda Impr Pant F1–F5 y cierre documental)

Regla de lectura de esta sección: **verificado** significa suite o medición
registrada; **pendiente manual** significa que solo lo puede confirmar el
usuario en su escritorio. Nada de lo pendiente se marca como hecho y el
producto **no se considera terminado**: el release y el instalador ya se
compilaron y la instalación silenciosa se verificó, pero la matriz M-06, la
validación física de Impr Pant y la firma siguen pendientes.

> **Actualización de iconos (2026-12-12):** el icono oficial publicado ya está
> integrado en el ejecutable de Windows, el instalador, los accesos, la
> bandeja, las ventanas y el empaquetado Linux. Se genera de forma reproducible
> desde `packaging/icons/capturador-36x32.png` con
> `packaging/icons/build-icons.py` (procedencia y SHA-256 en
> `packaging/icons/README.md`). La cabecera del panel usa ese mismo glifo
> **sin placa** desde `src/assets/tray-32.png` (embebido, decodificado una vez
> por hilo de UI). Queda pendiente comprobarlo en un escritorio Linux real y en
> la instalación interactiva.

| Comprobación | Resultado | Origen |
|---|---|---|
| `cargo test --locked` | **971 passed, 0 failed, 3 ignored** (histórico) | suite |
| `cargo check --locked --tests` y `cargo check --locked` | OK (0 errores; **0 avisos**) | compilación |
| Linux real (WSL2, Arch, WSLg) | `cargo test --locked`: **907 passed, 0 failed, 0 ignored**; `.deb` 0.1.0-1 amd64 instalado/desinstalado y arranque X11 comprobado | WSL2 real (2026-12-11) |
| `cargo build --release` e instalador | **release e instalador compilados** (2026-12-11); instalación/desinstalación silenciosas verificadas sin la tarea de Impr Pant; la matriz M-06 no se ejecutó | F5, DOC-M01 |

Impr Pant F1–F5 está implementado en el working tree (sin commit): preferencias
con alternativa persistida y espejo del respaldo, registro canónico
`HKCU\Software\Capturador\PrintScreen`, arranque conciliador **sin toma
silenciosa**, tarjetas de Ajustes con toma explícita y restauración
condicionada, e instalador/desinstalador con la misma regla de propiedad. La
verificación final independiente sigue pendiente. Las 3 ignoradas son sondas
opt-in (`reg01_t7_real_virtual_rect...`, `memory_probe_4k_dib`,
`manual_registry_roundtrip`).

Pendiente manual de Impr Pant (no marcar como hecho): matriz **M-06** del
instalador, entrega física de la tecla, AltGr real, política bloqueante en una
VM y capturas visuales de las tarjetas.

### Ajustes (Fase 5)

- `settings::spec()` monta la vista declarativa nueva (`settings_view::view`)
  y los textos ES/EN vienen de `settings_texts`; el estado sigue siendo
  `settings::Settings` y el callback `OnAction` no cambió, así que la
  integración no altera el contrato existente.
- Los textos que decían que el panel «no consulta / no lee» el registro ya son
  ciertos (COPY-01/COPY-02): lectura solo para informar y escritura solo con
  confirmación del usuario. Paridad ES/EN y longitudes intactas; las claves no
  cambiaron.
- Las aserciones frágiles que comparaban punteros a función se sustituyeron por
  comportamiento: se llama a `init`, se monta la vista con el idioma EN y se
  ejecutan las escenas (informe `SET-03`).
- El valor estático dispone de 340 pt de presupuesto frente a los 240 pt de los
  controles y el tooltip muestra el texto íntegro: el truncado «3/3 at…» ya no
  ocurre a 800 px (informe `SET-04`). Queda pendiente la validación visual del
  usuario, no la medición.
- **Atajos (2026-12-10, SESSION-FINISH-KEY-01):** cuatro ranuras con el orden
  `Replace, Session, Finish, Save`. `Ctrl+Impr Pant` inicia la sesión si no la
  hay (con su primera captura) y, con sesión activa, captura y añade al lote:
  **ya no la finaliza**. La decisión del usuario es que `Ctrl+Mayús+Impr Pant`
  vuelva como atajo separado para **finalizar** (en vez de `Ctrl+Enter`, que
  como atajo global robaría la combinación a otras apps): es
  `hotkeys.session_finish`, con su propia ranura y fila en Ajustes → Atajos.
  Finalizar sin sesión no hace nada y no avisa. La bandeja y el botón del panel
  siguen alternando iniciar/finalizar; el atajo global no. La acción «Capturar y
  añadir» sigue retirada junto con `hotkeys.capture_append` (se tolera al
  cargar y se borra al guardar). El antiguo valor de sesión se migra y, si
  choca con otro atajo, pasa a `Ctrl+Alt+Impr Pant` conservando el del usuario.
  Capturar durante una sesión sigue añadiendo al lote automáticamente.
- **Cambios del 2026-12-09**: el interruptor pinta el knob a la derecha cuando
  está activo (TGL-01); la fila «Empezar en sesión» (`start_on_login`) se
  retiró con migración tolerante (REMOVE-01) —«Iniciar con Windows»
  (`HKCU\...\Run`) es **otro** ajuste y sigue vigente—; los desplegables
  (`Control::Choice`) ya no ciclan valores: abren un popup con scrim,
  `anchored_fit`, Escape con precedencia y teclado (DROP-01). Todo ello está
  verificado en suite y en captura en reposo (`CAP-03`); la interacción real
  sigue pendiente del usuario.

### Panel

- La cabecera empieza con la **marca oficial sin placa** (`panel-brand`, clave
  `panel-brand`): `src/assets/tray-32.png` embebido con `include_bytes!`,
  decodificado una sola vez por hilo de UI y pintado a 16×16 pt con
  `El::pixels_fit`/`SurfaceFit::Fit`. Sustituye al cuadrado de acento con el
  glifo genérico `icons::CAMERA`.
- `PANEL_SIZE` es **572×176** y `PANEL_SIZE_EXPANDED` **572×208**; con la banda de
  Impr Pant la altura es **213** (**245** expandido), es decir +37 pt.
- El aire muerto bajo la línea de estado era el sobrante de una base inflada
  (31 pt). Hoy la ventana deja 1 pt de holgura; las pruebas de `panel_view` y
  `panel_click_diag` están alineadas y una prueba demuestra que sin
  `panel_height` la banda recortaría 12 pt (informes `PNL-02` a `PNL-04`).

### SIZE-01 — tamaño de cliente en ventanas sin marco

- **Causa:** Rune sumaba el marco teórico de un estilo con `WS_CAPTION` a
  ventanas borderless (upstream `anomalyco/rune`: `placement.rs` / `frame.rs`).
- **Arreglo propio:** `platform::fit_client_size` mide el delta real
  exterior−cliente de cada ventana, es idempotente, no-op cuando el marco es
  real y se convierte en no-op si Rune se corrige por su cuenta.
- **Medición antigua (histórica):** la pasada a 175 % se hizo con el panel de
  660×273 y dio **1155×478 px = 660×273,14 pt** (cliente exacto, 15,1 pt de
  vacío tras el estado). Con los tamaños actuales (572×176; 213 con banda) no se
  ha repetido la medición en vivo: **sin medir**.
- Ajustes con marco sigue en 800×640 exacto (medido).
- HUD (**334×68**) y pin (**440×310**, `pin_runtime::PIN_SIZE`) usan el mismo
  helper pero **no se han verificado en vivo** (HUD oculto; el pin exige acción
  del usuario).
- El arreglo de raíz sigue **pendiente de subir a Rune**.

### Capturas

- Set vigente en [`docs/capturas/actual/`](capturas/README.md): dos renders
  deterministas del panel en modo demo, tema oscuro y 2×: `lote` (572×176 pt)
  y `modos` (572×208 pt). Regenerables con `--snap` y la feature
  `rune/tooling`; el README de capturas documenta el comando exacto.
- El set histórico (5 carpetas, 79 PNG de ventanas nativas y headless, con
  tamaños y estilos anteriores) se retiró el 2026-12-12. Los informes de
  `docs/swarm/reports/` que las citan son históricos.
- HUD (334×68), galería, aviso y pin no tienen captura en el set vigente.

### Pendiente de validación manual (no marcar como hecho)

1. Impr Pant frente a Recortes de extremo a extremo: detección, toma con
   confirmación, entrega física, restauración condicionada, re-registro sin
   reiniciar y alternativa Ctrl+Alt+C con reserva Ctrl+Alt+X (más la matriz
   M-06 del instalador).
2. X del panel: oculta y sigue oculta, proceso y atajos vivos; «Salir» real.
3. `Ctrl+S` local frente a `Ctrl+Mayús+S` global: 1 captura frente a lote,
   cancelación y colisiones.
4. Recuadro → PNG → portapapeles y DPI mixto (R-01b).
5. Bandeja, incluida la supervivencia tras reiniciar Explorer.
6. Instalador: compilado (2026-12-11) y probado en silencio (instalar/desinstalar
   sin la tarea de Impr Pant); siguen pendientes la instalación interactiva, la
   matriz M-06 y la firma.
7. Desplegable de Ajustes: abrir/cerrar con ratón y teclado, que el clic fuera
   cierre sin cambiar el valor, que Escape cierre solo el popup y la apertura
   hacia arriba en ventana pequeña (solo verificado headless y en reposo).
8. Auto-ocultado: si el panel nunca recibió foco (`WS_EX_NOACTIVATE`), ¿llega
    la pérdida de foco? Hipótesis sin verificar.
9. Repetir en vivo las mediciones de tamaño (175 %, DPI mixto, multi-monitor):
    panel 572×176 (213 con banda) y 572×208 (245 con banda), HUD 334×68,
    galería 560×266 y aviso 364 de ancho. Hoy son constantes de
    código y pruebas headless, no medidas de pantalla.
10. **Pendiente futuro, sin código: botón «Buscar actualización».**
    Cuando el usuario publique el instalador en su portfolio y en GitHub:
    consulta **bajo demanda** de la última release pública de GitHub (nunca
    al arrancar; sin telemetría ni identificadores), URL del repositorio
    configurable y versión actual visible; si hay versión nueva, abre la
    página de descarga en el navegador.

**R-01b sigue abierto**: hay pruebas puras, pero ninguna validación visual.
**F1-01 (parpadeo) queda validado manualmente por el usuario (2026-12-08)**:
no hay matriz visual automatizada ni medición reproducible en CI; el
diagnóstico opt-in y las pruebas puras se conservan como herramientas.

## Ronda de correcciones REV (2026-12-09)

Los 14 informes REV revisaron el árbol completo. Los arreglos viven en
`docs/swarm/reports/`; aquí solo el estado consolidado. «Cerrado en código»
significa con pruebas de suite o render headless, **no** validación manual en
pantalla.

| Área | Arreglo | Informe | Estado |
|---|---|---|---|
| Captura | Ajustes se excluye de las capturas (`WDA_EXCLUDEFROMCAPTURE`) | `UI-FIX-01` | cerrado en código + prueba |
| Captura | `capturing` no queda atascado si la captura no llega al worker | `UI-FIX-01` | cerrado + pruebas |
| Ventanas | panel dentro del área de trabajo al crecer (fila/banda) | `UI-FIX-01` (REV-09 H2) | cerrado + prueba a 175 % |
| Ventanas | galería derivada del contenido: 560×266, sin recorte del pie | `GAL-FIT-01` | cerrado + prueba a 100/150/175 % |
| Ventanas | aviso de 364 pt de ancho (`TOAST_WIDTH_PT`) | REV-09 | constante de código |
| Guardado | retención aplicada al previsualizar el historial, con guarda conservadora si hay fijadas o lote | `HIST-RETENTION-01` + `UI-FIX-01` | cerrado en código + pruebas; leases completos pendientes |
| Guardado | sufijo de colisión unificado en producción: `batch::collision_name` (` (1)`, ` (2)`…); `save_flow` delega | `SAVE-SUFFIX-01` | cerrado; el helper muerto de `hotkeys` conserva `(2)` |
| Guardado | codificador PNG de captura: Level(3) + Adaptive, RGB8 si es opaco | `CAP-PNG-01` (medición `REV-14`) | integrado en `batch.rs`; PNG idéntico píxel a píxel; −71-74 % texto, −32-44 % UI real, −12-24 % foto |
| Atajos | `Ctrl+S` reservado en cualquier campo y re-registro atómico con reversión | `HK-ATOMIC-01` | cerrado + pruebas |
| Atajos | Impr Pant en host de hilo (`RegisterHotKey(NULL)`), ranuras sin duplicados | `HK-02` | verificado por REV-10 + pruebas |
| Panel | textos ES/EN de banda Impr Pant y miniaturas | `PANEL-I18N-01` | cerrado + pruebas |
| Panel | contraste WCAG corregido; los pares que no pueden llegar a 4.5 se resuelven por contrato | `THEME-CONTRAST-01` | cerrado; medición en pantalla pendiente |
| Ajustes | interruptores con estado accesible (`checked`) y botones deshabilitados con rol/etiqueta | `SET-TEMPLATE-01` | cerrado + pruebas |

Tamaños vigentes (constantes del árbol): panel **572×176**, expandido
**572×208**, banda Impr Pant +37 → **213/245**; HUD **334×68**; galería
**560×266**; aviso **364** de ancho.

## Estado de ejecución (2026-12-08, tras el enjambre W2; cifras históricas)

Esta sección conserva el diagnóstico del enjambre W2. **Sus recuentos de
pruebas son historia** (648/685 en su momento); la cifra vigente está en
«Estado verificado» arriba. Las capturas de interfaz
están en [`docs/capturas/`](capturas/README.md) con la distinción entre
ventanas nativas reales y render headless.

| Área | Hecho y comprobado | Sigue pendiente (manual) |
|---|---|---|
| F1-01 parpadeo | Diagnóstico opt-in `CAPTURADOR_DIAG=1`/`CAPTURADOR_DIAG_FILE` con marcas QPC (`t_hide`, `t_flush`, `t_snapshot`, `t_dim`, `t_create`, `t_show`, `t_activate`, primer `WM_PAINT`), marcas externas, contador de mensajes y repintados por `WM_MOUSEMOVE`; corregido un repintado redundante demostrado con prueba. | Matriz visual (grabación 120/240 fps, DPI/refresco/huecos, `dev`/`release`, modo Ventana). Validado manualmente por el usuario (2026-12-08); sin matriz visual automatizada. |
| R-01b recuadro | Prueba de flujo completo DIB sintético → selección (origen negativo, arrastre inverso, huecos, clamp) → recorte → RGBA → PNG, píxel a píxel; el recorte de producción es la única ruta. | Validación manual con ratón y DPI mixto. **No resuelto.** |
| Fase 2 | Auto-ocultado opt-in del panel al perder foco (nunca con captura/diálogo en curso), ocultar con `Esc`/botón sin limpiar lote ni cerrar sesión, cierre de ventana = ocultar (la app sigue en bandeja), «Salir» explícito; `Esc` conserva lote y portapapeles; arrastre real de miniaturas con `El::drag_out`/OLE ya existente y probado. | Prueba manual de arrastre a Explorer, bandeja y foco real. |
| Fase 3 | Fijar con opacidad 100/75/50/25 %, zoom Ajustar/100/200 %, flechas para mover y exclusión de captura; combinar vertical/horizontal/cuadrícula. | Transparencia y DPI del pin. |
| Fase 4 | Historial con búsqueda (nombre/id/dimensiones), filtros 24 h y ≥1000 px, selección por id, vista previa y borrado conservador con leases; recuperación al lote con copia verificada `Store::import_png` + `Batch::adopt`; retención por días/entradas/tamaño conservando las N más recientes. | Persistencia entre reinicios reales, corrupción parcial y limpieza sobre historial real de prueba. |
| Fase 5 | Ajustes por secciones (General/Apariencia/Atajos/Capturas/Archivos/Historial/Privacidad) con tema del sistema por defecto, retención editable, auto-ocultado y detección de conflictos internos de atajos; inicio con Windows real y reversible (`HKCU\...\Run\Capturador`, sin admin, verificado tras escribir); bandeja completa (panel, sesión, capturar región, ajustes, historial, salir); panel/HUD/controles principales en ES/EN con fallback y catálogo ampliable. | Registro físico de atajos, conflicto con otra app, bandeja tras reiniciar Explorer y ES/EN completo de las descripciones de Ajustes. |
| Distribución | `packaging/capturador.iss` (Inno Setup, `PrivilegesRequired=lowest`), casilla «Usar Capturador para Impr Pant» marcada por defecto solo en el instalador, guía y reversión; `--setup-printscreen` implementado (abre la página documentada, explica, pide verificación física y no cambia ningún ajuste); icono oficial integrado en ejecutable, instalador, accesos, bandeja, ventanas y paquetes Linux. | Compilar el instalador con ISCC, instalar/desinstalar, firma Authenticode. |

> **Actualización de Fase 5 (2026-12-09):** Ajustes usa la vista declarativa
> (`settings_view`) con textos de `settings_texts`, sin truncado en el valor de
> estado y desplegable real; el panel mide 628×198/248 con
> la banda de Impr Pant a +43 pt (241/291). Varias afirmaciones de la fila Fase 5
> estaban adelantadas (textos ES/EN completos, retención aplicada): REV-04 y
> REV-12 las revisaron y los arreglos de arriba las
> corrigen; los pendientes manuales de la fila siguen abiertos (ver «Estado
> verificado»).

## Rediseño visual del panel (2026-12-08)

El panel anterior (filas de botones de texto) se sustituyó por una tarjeta
flotante compacta al estilo CleanShot X, con evidencia en
[`docs/capturas/`](capturas/README.md).

- **Ventana**: sin marco (`borderless`), translúcida, esquinas redondeadas,
  sombra, tamaño 628×198 lógicos (628×248 con fila secundaria; 241/291 con la
  banda de Impr Pant), colocada abajo a la derecha del **área de trabajo** del
  monitor y creciendo hacia arriba dentro de ella. `WS_EX_NOACTIVATE` (no roba foco), fuera de
  Alt+Tab/taskbar, exclusión de captura en uso normal y redondeo DWM best-effort
  (`DWMWA_WINDOW_CORNER_PREFERENCE`).
- **Contenido**: cabecera con marca, contador y acciones de ventana; tira de
  miniaturas reales (máx. 5 + resto) con selección, check y hover; botón
  primario «Capturar»; acciones por icono con tooltip (recopiar, guardar,
  fijar, historial, sesión, limpiar); línea de estado con estados
  vacío/ocupado/error.
- **Jerarquía**: los modos Ventana/Monitor/Principal/Escritorio y las variantes
  de combinación viven en filas secundarias plegables, no en la fila principal.
- **Temas**: paletas oscura y clara propias (`src/panel_theme.rs`) con contraste
  WCAG comprobado; HUD rediseñado con la misma paleta; `set_color_scheme`
  propaga el tema a la galería. Ajustes ya era oscuro/claro.
- **Módulos nuevos**: `panel_view.rs`, `panel_theme.rs`, `panel_thumbs.rs`,
  `icons.rs` (28 SVG), `panel_frame.rs`.
- **Reparto de `ui.rs` (UIREF-01, Fase B)**: `ui.rs` queda como raíz
  (`State`, `PanelSecondary`, declaraciones y re-exports) y el resto vive en
  `src/ui/*.rs`: `window`, `shortcuts`, `capture_flow`, `panel`, `session`,
  `notices`, `gallery_actions`, `history_panel`, `settings_bridge`,
  `printscreen_setting`, `clipboard_output`, `save`, `batch_actions`, `demo`,
  `run` y `tests`. Se retiraron las vistas legacy: `src/view.rs` (su HUD pasó a
  `src/ui/session.rs`) y la vista de respaldo de Ajustes en `settings.rs`.
- **Pruebas**: render headless del panel vacío/poblado/selección en ambos temas,
  iconos rasterizados con tinta, paletas con contraste, caché de miniaturas,
  marco DWM por versión. Total: 399/399 (1 ignorada).
- **Límites**: la translucidez depende del compositor; el
  redondeo DWM solo se probó en Windows 11; las capturas reales usan
  `PrintWindow` y muestran un pequeño aspa de artefacto en la esquina.

## Auditoría de rendimiento (2026-12-08)

Informe completo con método, cifras medidas y tabla priorizada:
[`docs/swarm/reports/W4-auditoria-rendimiento.md`](swarm/reports/W4-auditoria-rendimiento.md).

- **Reposo medido** (release, ventana oculta 95 s): **0.031 s de CPU** (≈0.03 %
  de un núcleo), **102 MB WS**, 105 MB privados, 16 hilos, 511 handles, sin
  crecimiento. No hay timers ni sondeos propios en reposo.
- **Arranque medido**: ventana nativa en **107 ms**, WS estabilizado en
  **102 MB** a los ~410 ms, CPU acumulada 0.219 s.
- **Corregido** (bajo riesgo, con pruebas): combinar ya no codifica/decodifica
  PNG de más; caché de
  miniaturas del panel limitada a 8; `gallery::poll` no reconstruye mapas si
  nada cambió.
- **Aplicado tras la decisión del usuario**: portapapeles sin copias
  intermedias (DIB/PNG directos al `HGLOBAL`; pico medido 104.3→72.9 MB en una
  sonda 4K) y galería con caché LRU de 48 miniaturas y recarga al hacer scroll
  (200 ítems: 105.2 MB frente a 102.5 MB con 4). El punto de ventanas/GPU
  perezosas se **revirtió**: el intento bajaba el arranque solo ~3 MB y al
  reabrir el panel subía el WS a 128.5 MB; ver el informe.
- **Pendiente de decisión**: pico del overlay (~5·w·h·4, descartado por el
  usuario), portapapeles lazy (no implementado).
- F1-01 se validó manualmente por el usuario el 2026-12-08 (sin matriz visual
automatizada); R-01b sigue abierto.




## Fase 1 — Base

Ver [especificación](fase-1.md), [investigación](investigacion.md) y [checklist](pruebas.md). No se consideran aprobados por la nueva autorización los casos manuales que sigan pendientes.

### Defecto F1-01 — Parpadeo al mostrar el selector

- **Observado:** el usuario vio parpadeo al aparecer el selector en una prueba real. No consta frecuencia, monitor, DPI, GPU/controlador, perfil debug/release ni qué superficie parpadea (fondo/overlay/panel/indicador). Sin medición no se podía cerrar; se dio por resuelto por observación del usuario el 2026-12-08.
- **Estado: validado manualmente por el usuario (2026-12-08).** No existe matriz visual automatizada ni medición reproducible en CI: la evidencia es la observación del usuario en su equipo, no la suite. La causa atribuida es el repintado por `WM_MOUSEMOVE`; las hipótesis siguientes se conservan como registro histórico: La revisión de código ordena hipótesis por probabilidad (todas por medir, ninguna resuelta):
  1. **Frame vacío antes del primer pintado**: la ventana overlay se crea sin `WS_VISIBLE`, se muestra (`ShowWindow`) y activa **antes** de invalidar/pintar; la clase no tiene `hbrBackground` y `WM_ERASEBKGND` devuelve 1 sin borrar → DWM compone ≥1 frame de superficie vacía (negro/indefinido) antes del primer `WM_PAINT`. Precedente directo: Rune usa `DWMWA_CLOAK` para no mostrar hasta que el frame esté listo.
  2. **«Dead air»**: entre ocultar el panel y el primer frame atenuado hay `DwmFlush` + BitBlt + oscurecido de frame completo + (si hay huecos) `mask_monitor_holes` + creación de ventana; el escritorio queda desnudo decenas/cientos de ms (peor en `dev`).
  3. **BitBlt de frame completo no atómico** en el primer `WM_PAINT` (mitad atenuada/mitad vacía en monitores grandes/HFR).
  4. **`DwmFlush` no garantiza** que la ocultación de Rune esté compuesta antes del `BitBlt` (snapshot puede contener UI propia rezagada).
  5. **Activación denegada** → el overlay se muestra y se destruye en el mismo instante (destello + error).
  6. Transición z-order/topmost/animación DWM (menor).
  7. Restauración con `SW_SHOWNA` dejando frame viejo del panel (más al cerrar que al abrir).
- **Plan de medición (se conserva como herramienta; la matriz no se ejecutó):** build de medición con `QueryPerformanceCounter` en `t_hide → t_flush → t_snapshot → t_dim → t_create → t_show → t_activate → primer WM_PAINT`; contador de mensajes en los primeros 500 ms (para detectar cancelación espuria); motivo de teardown; y grabación externa 120/240 fps con escritorio de prueba (sin contenido sensible). Discriminadores baratos: panel minimizado vs visible; modo Ventana vs Región; `--release` vs `dev`; monitores con hueco/negativo/DPI mixto/refresh distinto; animaciones on/off.
- **Corrección candidata (pequeña, alineada con Rune, solo si la medición confirma H1/H3):** crear con `DWMWA_CLOAK=TRUE`, mostrar/activar, completar el primer `WM_PAINT` y `DwmFlush`, y descloakar al final. No aplicarla sin evidencia; no es una solución probada. No usar `Sleep`, no sustituir ocultación por `WDA_EXCLUDEFROMCAPTURE`, no marcar resuelto sin 0 frames no pintados en la matriz.
- **Repro concreta del usuario (2026-12-08):** el parpadeo aparece **solo al mover el ratón** sobre el overlay; con el ratón quieto desaparece. A veces se perciben varias superficies superpuestas («coge como 2 ventanas diferentes»). Esto apunta a repintado/re-presentación completo por `WM_MOUSEMOVE` y a frames intermedios compuestos por DWM.
- **Cambios aplicados (código; observados por el usuario el 2026-12-08):**
  1. Primer frame del selector de región compuesto y pintado **antes** de `ShowWindow` (`GetDC` + una pasada + `ReleaseDC`); fallo = `Err` duro con teardown seguro (`abort_overlay`). Elimina la contribución de H1 (frame vacío antes del primer pintado).
  2. Pintado de región con doble buffer reutilizable: se compone la región sucia y se copia al DC de ventana con **un solo** `BitBlt`, sin exponer pasos intermedios de GDI.
  3. Selector de ventana (`platform/capture/windows/picker.rs`): `set_frame` devuelve solo la unión del marco anterior y el nuevo, y se presenta con `UpdateLayeredWindowIndirect` + `prcDirty` en lugar de re-subir toda la superficie virtual en cada cambio de hover.
- **Pendiente:** nada bloqueante. Se conservan el diagnóstico opt-in
  (`CAPTURADOR_DIAG`/`CAPTURADOR_DIAG_FILE`), el contador de mensajes y las
  pruebas puras como herramientas por si reaparece. La matriz de monitores/DPI y
  la instrumentación de tiempos **no** se ejecutaron: F1-01 está validado
  manualmente por el usuario (2026-12-08), no por suite.

### Defecto R-01b — captura por recuadro no coincide con lo seleccionado

- **Observado:** tras los últimos cambios, la selección libre (Impr Pant + arrastrar) «no captura lo del recuadro seleccionado».
- **Investigado:** geometría y origen virtual negativo, `selection_rect_client`, recorte DIB→RGBA real, canales/alfa, máscara de huecos, orden snapshot/overlay, idempotencia de cancelación/teardown y guard de secuencia del portapapeles. **No se confirmó un defecto de contenido reproducible**; no se aplicó un parche especulativo.
- **Candidatos no confirmados (requieren prueba manual/diagnóstico):** cancelación espuria por `WM_ACTIVATE(WA_INACTIVE)` o `WM_DPICHANGED` al abrir en DPI mixto; `SetCapture` no comprobado; desfase entre el último frame dibujado y el rectángulo del release.
- **Mejora de cobertura:** el recorte de producción delega ahora en una única función pura probada byte a byte; +6 pruebas puras (origen negativo, arrastre inverso, huecos, clamp, decisión de release, frame dibujado vs. rect capturado).
- **Estado:** abierto; validación final manual. Informe: `docs/swarm/reports/F1-01-region-fix.md`.

### Modos de captura del panel (aclaración)

- **Impr Pant** invoca `CaptureMode::Region`: **selección libre de recuadro** sobre el escritorio congelado. Es el flujo principal por defecto. **Ctrl+Impr Pant** inicia la sesión si no la hay (con su primera captura) y, con sesión activa, captura y añade al lote; **Ctrl+Mayús+Impr Pant** finaliza la sesión.
- Los botones **Ventana / Monitor / Principal / Escritorio** lanzan modos adicionales **opcionales** de forma explícita; no cambian el flujo principal ni el significado de Impr Pant. `Monitor` captura el monitor bajo el puntero, `Principal` el monitor primario y `Escritorio` el escritorio virtual completo.

## Fase 2 — Galería flotante y modos de captura

- Galería Rune discreta y agrupada, con miniaturas PNG acotadas calculadas fuera de la vista, conteo, orden y selección múltiple por ID estable. Abrir/cerrar o interactuar en la galería no debe destruir el lote ni cambiar automáticamente el portapapeles. La galería se excluye de las capturas propias igual que panel e indicador.
- Reordenar sin duplicar PNG ni borrar entradas. El orden visible determina la lista de archivos y rutas; la representación de imagen al pegar sigue siendo la **captura de adquisición más reciente**, aunque se reordene. Copiar rutas es explícito y coloca texto Unicode con una ruta por línea. Arrastrar uno o varios seleccionados entrega archivos locales reales con efecto copiar si el destino acepta formatos del sistema. No simular pegados ni automatizar aplicaciones.
- Meter los modos adicionales en los mismos flujos de lote y sesión, con resolución física: región, ventana visible elegida, monitor, pantalla principal y escritorio virtual completo. Aclarar límites de ventanas ocluidas, memoria, HDR y monitores activos. Escape preserva lote y portapapeles en modos interactivos.
- **Validación:** selección múltiple no contigua, navegación, orden, nombres Unicode, `Ctrl+V` antes/después, drop en Explorer sin reemplazo silencioso, exclusión de galería, modos con monitores negativos y fallback de último PNG. No enviar imágenes a servicios.
- **Avance comprobado:** se añadió la acción «Copiar rutas del lote» al panel, se comprobaron la codificación Unicode, el reordenamiento puro y la elección de fallback más reciente. Galería, arrastre y modos aún requieren integración y pruebas manuales propias.

## Fase 3 — Fijar y combinar

- Fijar imagen elegida en ventana Rune y control evidente para cerrar; excluirla del motor de captura propio. Combinar capturas seleccionadas en su orden sin alterar el lote/originales, con tope de resolución/memoria y salida PNG explícita.
- **Validación:** combinación con huecos/tamaños distintos, fijación y exclusión.

## Fase 4 — Historial, almacenamiento y limpieza

- Historial local independiente del portapapeles: identificadores persistentes, metadatos y archivos en directorio de datos de la cuenta. El arranque revisa entradas faltantes/corruptas sin perder todo el historial. No borrar archivos de usuario/importados ni escribir fuera de destinos consentidos.
- Limpieza conservadora, por defecto no borra automáticamente. Vista previa y acción explícita sobre copias de historial gestionadas por Capturador; nunca purgar activos ni temporales arrastrados/publicados, ni seguir enlaces/junctions fuera del almacén. Retención de datos y recuperación explicadas en el panel o docs.
- **Validación:** persistencia entre reinicios, corrupción parcial, colisiones y Unicode, nuevo destino, fallo de escritura, limpieza que ignore archivos ajenos/activos y cambios de rutas inesperados.

## Fase 5 — Configuración, ES/EN, temas, atajos, bandeja y distribución

- Ajustes versionados locales, con valores predeterminados documentados. **Tema: `sistema` por defecto** (sigue a Windows), con `claro` y `oscuro` disponibles. Idioma ES/EN preparado para más idiomas. Atajos configurables con conflicto reportado y reversión del cambio si no se puede registrar. Distinguir ajustes de Capturador de preferencias de Windows. La bandeja debe permitir abrir panel y salir inequívocamente; decidir cómo se mantiene residente y no activar inicio en sesión sin elección explícita.
- **Estilo del panel de configuración:** referencia visual «Hex» (imagen `C:\Users\Usuario\AppData\Local\Temp\opencode\uploads\dcc10dd8-d067-475f-b58b-69597d4ac333\image.png`). Compacto, jerarquía clara, secciones separadas (general, apariencia, atajos, capturas, archivos, historial, privacidad), navegación por teclado, soporte DPI, transiciones discretas y consistente con el resto de la app. El valor por defecto del tema en `preferences.rs` ya se cambia a `system`.
- Distribución por usuario sin administrador para uso normal. El **instalador** incorpora la casilla acordada **«Usar Capturador como aplicación predeterminada para Impr Pant»** marcada por defecto, con consentimiento visible, guía soportada, verificación y reversión durante la instalación. No se toca el registro no documentado ni se hace en primer arranque. Debe funcionar offline con los componentes incluidos; documentar licencias, herramienta de build, versión/arquitectura y firma si corresponde.
- Pulido incluye la investigación del defecto F1-01 con evidencia, latencia, foco y compatibilidad real (validado manualmente por el usuario el 2026-12-08; sin matriz visual automatizada). Probar sin cambiar el Windows real desde pruebas automatizadas y nunca sobreescribir un ejecutable que esté en uso.
