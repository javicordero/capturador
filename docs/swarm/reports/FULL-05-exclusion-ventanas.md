# FULL-05 · Exclusión de ventanas propias (`WDA_EXCLUDEFROMCAPTURE`)

- **Tarea:** FULL-05, subagente read-only de revisión.
- **Alcance:** `src/ui.rs`, `src/platform.rs`, `src/panel_frame.rs`, `src/gallery.rs`,
  `src/toast.rs`, `src/pin_runtime.rs`, `src/main.rs` y las pruebas/documentación que
  afirman la exclusión.
- **Reglas cumplidas:** solo lectura de `src/`, `docs/` y `packaging/`; no se
  ejecutó `cargo`, ni la app, ni pruebas; no se tocó registro ni preferencias
  reales. Este informe es el único archivo escrito.
- **Aviso:** los hallazgos «Comprobado» lo son por lectura de código; ninguno se
  ejecutó en vivo (ver Límites).

## Resumen

La exclusión real se reparte en dos mecanismos:

1. `WDA_EXCLUDEFROMCAPTURE` vía `exclude_from_capture` en las opciones Win32 de
   cada ventana.
2. Ocultación antes del `BitBlt` (`platform::CaptureVisibility::hide_windows`) para
   panel, HUD y galería (`src/ui.rs:2571-2573`).

La mayoría de superficies son coherentes con lo declarado. Las incoherencias
detectadas son: **Ajustes** (el comentario de `ui.rs` y tres documentos dicen que
se excluye, pero el código la deja capturable a propósito), la prueba de `ui.rs`
que se rompe con `CAPTURADOR_DEMO` por el aviso, la documentación de capturas
desactualizada sobre el aviso, y la cobertura débil de la rama demo. Además, el
aviso y el pin dependen solo de `WDA` sin comprobación en tiempo de ejecución ni
fallback.

## Matriz de superficies (código actual)

| Superficie | Opciones Win32 | `WDA` normal | `WDA` con `CAPTURADOR_DEMO` | ¿Se oculta al capturar? |
|---|---|---|---|---|
| Panel | `src/ui.rs:77-83` | Sí | **No** (a propósito) | Sí (`ui.rs:2571-2573`) |
| HUD / indicador | `src/ui.rs:101-106` | Sí | Sí | Sí, en sesión |
| Galería | `src/gallery.rs:673-679` | Sí | Sí | Sí |
| Aviso / toast | `src/toast.rs:1161-1167` | Sí | **No** (a propósito) | No |
| Pin | `src/pin_runtime.rs:202-206` | Sí | Sí | No |
| Ajustes | `src/ui.rs:115-117` | **No** (a propósito) | **No** | No |

No hay otras ventanas propias: las creaciones son panel, sesión, galería, aviso,
Ajustes (`src/ui.rs:3907-4002`) y los pins (`pin_runtime.rs:239-241`).
`src/panel_frame.rs` es un no-op documentado desde WIN-01 y no toca la afinidad de
captura ni DWM (`panel_frame.rs:1-54`): sin hallazgos.

## Hallazgos

### H1 · Media · Comprobado · Ajustes: comentario y documentos dicen «excluida», el código la deja capturable

- **Declarado como excluida:**
  - `src/ui.rs:3990-3992` (comentario en la creación de la ventana):
    «REV-01: excluded from our own captures like the panel, so
    `WDA_EXCLUDEFROMCAPTURE` is really applied; the screenshot demo is the only
    exception.»
  - `docs/plan.md:123`: «Ajustes se excluye de las capturas
    (`WDA_EXCLUDEFROMCAPTURE`) | `UI-FIX-01` | cerrado en código + prueba».
  - `docs/swarm-status.md:144`: «Ajustes excluido de capturas…».
  - `docs/pruebas.md:179`: «Ajustes no sale en las capturas (UI-FIX-01)».
- **Aplicado de verdad:** `settings_windows_options` solo aplica
  `no_activate(demo_open_settings)` (`src/ui.rs:115-117`); nunca llama a
  `exclude_from_capture`. La llamada a `hide_windows` solo encadena panel, HUD y
  galería (`src/ui.rs:2571-2573`). La prueba
  `settings_is_capturable_while_the_other_own_windows_stay_excluded`
  (`src/ui.rs:4298-4339`) afirma exactamente lo contrario de los documentos:
  Ajustes **no** puede volver a quedar excluida y **no** debe aparecer en
  `hide_windows`.
- **Contexto:** la decisión es del usuario y está registrada en
  `docs/swarm/reports/UI-FIX-01.md:231-248` («Ajustes vuelve a salir en la
  captura… revierte el punto 1»). `docs/swarm/reports/REV-09-ventanas.md:75-78`
  ya describía el estado capturable. Los tres documentos del plan y el comentario
  no se actualizaron tras la reversión.
- **Riesgo:** un lector (o un agente futuro) creerá que Ajustes está protegida y
  podría «arreglar» el código para excluirla, rompiendo la decisión explícita del
  usuario. La prueba lo impediría, pero solo después de intentarlo.
- **Propuesta (sin tocar código de producción):** mantener el comportamiento;
  corregir el comentario `ui.rs:3990-3992` y las filas de `plan.md`,
  `swarm-status.md` y `pruebas.md` para decir «Ajustes es capturable a
  propósito; no se oculta ni se excluye (decisión del usuario, UI-FIX-01 cuarta
  ronda)». Si se quiere trazabilidad, enlazar `UI-FIX-01.md:231-248`.

### H2 · Baja · Comprobado por lectura (no ejecutado) · La prueba de `ui.rs` falla si se ejecuta con `CAPTURADOR_DEMO`

- **Evidencia:** el aviso desactiva la exclusión con `CAPTURADOR_DEMO`
  (`src/toast.rs:1166`) y su propia prueba lo contempla
  (`toast.rs:2098-2114`, `exclude_from_capture(!demo)`). Sin embargo, la prueba de
  `ui.rs` solo exime al panel cuando hay demo:
  `if name != "panel" || !demo` (`src/ui.rs:4317-4324`), y en la lista incluye
  `("aviso", …)` (`ui.rs:4314`). Con `CAPTURADOR_DEMO` definido, el aviso produce
  `exclude_from_capture: Some(false)` y la aserción exige `Some(true)`.
- **Reproducción propuesta (NO ejecutada):**

  ```powershell
  $env:LOCALAPPDATA = "$env:TEMP\opencode\full-05\LocalAppData"
  $env:CAPTURADOR_DEMO = "uno"
  cargo test --locked ui::tests::settings_is_capturable_while_the_other_own_windows_stay_excluded
  ```

  Esperado por lectura: fallo en «aviso debe seguir excluida». Sin la variable, la
  prueba pasa.
- **Propuesta:** tratar «aviso» como el panel en la prueba (o, mejor, una tabla
  superficie → exclusión esperada que contemple la rama demo). Alternativa más
  robusta: extraer funciones puras `panel_windows_options_for(demo: bool)` y
  `toast_windows_options_for(demo: bool)` y probar ambas ramas sin depender del
  entorno del proceso.

### H3 · Baja · Comprobado · `docs/capturas/README.md` describe el aviso como no capturable «siempre», ya no es cierto

- **Evidencia:**
  - `docs/capturas/README.md:79-83`: «la ventana del aviso… no llega a existir
    hwnd; además `toast::windows_options()` la excluye de captura siempre
    (`WDA_EXCLUDEFROMCAPTURE`)». Tras `TOAST-FIX-01`, la exclusión es
    demo-condicional (`toast.rs:1166`) y la ventana se crea de forma diferida al
    mostrarse (`docs/swarm/reports/TOAST-FIX-01.md:30-53`).
  - `docs/capturas/README.md:133-134` repite «aviso flotante no capturable».
  - `docs/capturas/README.md:40-41` afirma en general que `CAPTURADOR_DEMO`
    desactiva la exclusión, pero hoy solo aplica a panel y aviso; HUD, galería y
    pin siguen excluidos.
  - `docs/ajustes.md:111-114` enumera panel, indicador, galería y fijadas, y omite
    el aviso, que en uso normal también está excluido.
- **Propuesta:** actualizar el README de capturas: el aviso es capturable solo
  en demo y solo cuando se abre su ventana; HUD y pin siguen no capturables. La
  captura real del aviso sigue sin verificarse (TOAST-FIX-01 no la ejecutó), así
  que no afirmar que se puede fotografiar: «pendiente de verificar». Añadir el
  aviso a la lista de `docs/ajustes.md`.

### H4 · Baja · Comprobado · La rama demo de la exclusión no se afirma de forma positiva (panel) y solo se prueba según el entorno

- **Evidencia:** en la prueba de `ui.rs`, con demo el panel se **omite**
  (`ui.rs:4318-4319`); en una ejecución normal solo se comprueba que está
  excluido. No existe ninguna aserción «en demo el panel NO está excluido», que
  es justo la condición necesaria para capturarlo. El aviso solo se prueba en la
  rama que toque al entorno (`toast.rs:2098-2114`), y la H2 demuestra que la otra
  rama falla.
- **Propuesta:** funciones puras por parámetro `demo: bool` (panel, aviso) y
  pruebas que afirmen ambas ramas en la misma ejecución; los envoltorios actuales
  se limitan a leer `CAPTURADOR_DEMO`.

### H5 · Baja · Sospecha · Aviso y pin dependen solo de `WDA`, sin verificación ni fallback

- **Evidencia:** el aviso (`toast.rs:1161-1167`) y el pin
  (`pin_runtime.rs:202-206`) son las dos superficies excluidas que **no** se
  encadenan a `hide_windows` (`ui.rs:2571-2573`). `docs/pruebas.md:27` reconoce que
  en Windows anterior a 10 2004 la afinidad «puede ocultar con negro y no equivale
  a exclusión». No hay ninguna comprobación de `GetWindowDisplayAffinity` en el
  árbol ni fallback si `SetWindowDisplayAffinity` no surte efecto. Además, ambas
  son ventanas `transparent: true`
  (`pin_runtime.rs:184-193`; `toast.rs` en `window_options`), y el comportamiento
  de `WDA` sobre ventanas por capas/transparentes no se ha verificado en este
  árbol: es precisamente el caso donde más se depende de `WDA`.
- **Estado:** no comprobado en vivo; no se declara un fallo. Si `WDA` no se aplica,
  el aviso o un pin visible podrían salir en una captura propia.
- **Propuesta:** al crear cada ventana, consultar `GetWindowDisplayAffinity` y,
  si no devuelve `WDA_EXCLUDEFROMCAPTURE (0x11)`, incluir esa ventana en
  `CaptureVisibility::hide_windows` como respaldo (o registrar el diagnóstico y
  documentar explícitamente que la exclusión es best-effort). Verificación
  propuesta sin tocar datos reales:

  ```powershell
  $env:LOCALAPPDATA = "$env:TEMP\opencode\full-05\LocalAppData"
  # Abrir la app con ese perfil aislado y, sobre el HWND del aviso/pin:
  # GetWindowDisplayAffinity(hwnd, [ref]$affinity)  -> esperado 0x11
  ```

  No ejecutado: las reglas de esta tarea prohíben lanzar la app.

## Coherencias confirmadas (sin acción)

- Panel: `exclude_from_capture` demo-condicional (`ui.rs:77-83`) y además oculto
  antes del `BitBlt` (`ui.rs:2571-2573`); coherente con `docs/ajustes.md:111-114`
  y con `docs/capturas/README.md:40-41`.
- HUD: exclusión incondicional (`ui.rs:101-106`) y oculto durante la sesión de
  captura; coherente con que no sea capturable en demo
  (`docs/capturas/README.md:133-134`).
- Galería: exclusión incondicional (`gallery.rs:673-679`) y oculta antes de
  capturar. La captura de galería del README usa otra ruta
  (`CAPTURADOR_SHOT=gallery` → `gallery::spec()`, `main.rs:103`), que no aplica
  `gallery::windows_options`; no hay contradicción.
- Pin: exclusión incondicional (`pin_runtime.rs:202-206`) y documentada como no
  capturable en demo; coherente, con la salvedad de H5.
- Ajustes: no excluida y no oculta, coherente con la decisión del usuario
  (`UI-FIX-01.md:231-248`) y con la prueba; solo la documentación y el comentario
  están desfasados (H1).
- `platform.rs`: `CaptureVisibility` solo oculta/muestra; no toca afinidad, y el
  comentario de `set_panel_no_activate` aclara que la exclusión es un
  `SetWindowDisplayAffinity` aparte (`platform.rs:233-234`).

## Límites

- Sin ejecución: no se compiló, no se corrieron pruebas y no se abrió la app, así
  que no hay evidencia en vivo de `GetWindowDisplayAffinity` para ninguna
  superficie. H2 y H4 se deducen del código; H5 es una sospecha.
- No se revisó la implementación de Rune (dependencia git remota): no se puede
  confirmar en este árbol cuándo aplica `exclude_from_capture` (creación,
  recreación de la ventana nativa) ni su interacción con ventanas
  transparentes/por capas.
- No se tocaron registro, preferencias reales ni `LOCALAPPDATA` real; los
  comandos propuestos usan un perfil aislado bajo `%TEMP%\opencode`.
