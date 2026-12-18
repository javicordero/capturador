# PERF-A4 · Arranque y primer frame

- **Fecha:** 2026-12-11 · **HEAD:** `7b63569` · trabajo de **solo lectura**:
  no se ejecutó `cargo`, ni pruebas, ni la aplicación; no se commiteó nada.
- **Alcance:** `src/main.rs`, `src/startup.rs`, `src/ui/run.rs`,
  `src/platform/windows/{lifecycle,window,hotkeys,registry}.rs`,
  `src/tray_runtime.rs`, `src/preferences/{store,system}.rs`,
  `src/printscreen/{registry,integration}.rs`, `src/ui/{panel,session,shortcuts,printscreen_setting,settings_bridge}.rs`
  y las marcas `[startup]` existentes. Se contrastó el pipeline con el checkout
  de Rune fijado (`a32440d`) solo para saber **dónde** caen las fases; no se
  propone ningún cambio en Rune.
- **Relación con PERF-INV:** [`PERF-INV`](PERF-INV.md) inventaría las rutas y sus
  huecos. Este informe no repite esa tabla: ordena el arranque paso a paso,
  clasifica qué bloquea el primer frame y qué marcas faltan para atribuirlo.
- **Etiquetas:** **CÓDIGO** = hecho leído en el código; **MEDIDO** = cifra ya
  publicada (no re-medida aquí); **HIPÓTESIS** = magnitud deducida sin medición.

## 0. Qué es «primer frame» y qué mide hoy la marca `primer_frame`

**CÓDIGO (Rune `a32440d`).** `rune::run_windows_with` recibe una *factory* que
devuelve las ventanas; por cada `WindowSpec` el host de Rune ejecuta su `init`,
crea la ventana nativa, prepara la superficie GPU y llama a `on_created`
(`crates/rune/src/window/host/create/mod.rs:352-354` para GPU,
`:540` → `announce_created`, `crates/rune/src/window/geometry.rs:199-207`).
Después se pinta el primer frame y, por último, corre `on_ready`.

- En **Windows**, `on_ready` corre en turnos **posteriores** al primer frame
  (`crates/rune/src/window/host/stepping.rs:174-183`: «on Windows its
  `on_ready` and hooks run in the turns after it»).
- Si la ventana no tiene un frame dibujable (cubierta, oculta, sin frame en
  1 s), `on_ready` corre igualmente al vencer `READY_FALLBACK`
  (`crates/rune/src/window/state/first_frame.rs:5-11,105`;
  `crates/rune/src/window/surface/win.rs:18`: 1 s).
- Por tanto **`[startup] primer_frame` (`src/ui/run.rs:34`) no es el primer
  frame: es la entrada de `on_ready`.** Normalmente llega después del frame
  (cota superior), pero puede llegar antes si el frame tarda más de 1 s. El
  nombre invita a error y conviene renombrarlo (`on_ready`) al instrumentar.

## 1. Relojes y cifras que ya existen

| Marca | Dónde se toma | Reloj | MEDIDO (5 arranques, `VERIFICACION-headless.md`) |
|---|---|---|---|
| `preferences` | `src/ui/run.rs:105` | desde `run.rs:98` | 0 ms (0–7 en frío) |
| `ventana` | `src/ui/run.rs:211` | desde `run.rs:13` | 15 ms (14–26) |
| `on_created` | `src/ui/run.rs:227` (dentro del `update` encolado) | desde `run.rs:210` | 7 ms (6–8) |
| `primer_frame` | `src/ui/run.rs:34` (`on_ready`) | desde `run.rs:13` | 24 ms (23–35) |
| pared externa | arnés hasta que aparece la marca | desde el proceso | 57 ms (51–64) |

**Corrección metodológica (CÓDIGO):** `preferences` arranca su reloj en
`run.rs:98`, después del trabajo de `run.rs:13-97`; `ventana` y `primer_frame`
arrancan en `run.rs:13`; `on_created` en `run.rs:210`. Por eso **la «suma de
fases» no es un total** (cuenta dos veces tramos solapados). Solo
`primer_frame` es acumulativo desde `t0` de la factory.

**Diferencia pared vs. marca (HIPÓTESIS derivada de lo MEDIDO):** pared
(57 ms mediana) − `primer_frame` (24 ms) ≈ **30 ms** que ocurren antes de
`startup_started` o en el sondeo del arnés: carga del ejecutable, `main`,
creación del event loop de Rune y arranque del prewarm de GPU. No está
atribuido y el arnés no descuenta su latencia de polling.

**La cifra headless no se traslada:** `gpu init 193,4 ms` es de `rune::run`
sin ventanas (`crates/rune/src/tooling/headless/capture.rs:254`), otro camino
y sin `CpuFirst`. PERF-INV §0 ya lo advierte; no se re-mide aquí.

## 2. Secuencia completa antes del primer frame

### 2.1 Proceso → `main` (sin instrumentar)

1. **Carga del ejecutable y DLLs** (loader de Windows). Coste desconocido;
   en frío puede ser decenas de ms. **Bloquea:** sí. **No diferible** desde la
   app; solo mitigable con arranque en caliente o menos dependencias.
2. **`main()`** (`src/main.rs:112`): escaneo de argumentos
   (`:113`), `CAPTURADOR_SHOT` (`:117-131`), segundo escaneo de
   `--snap`/`--tree` (`:132-135`). Microsegundos. **Bloquea:** sí (trivial).
3. **`platform::initialize()`** (`src/main.rs:136`;
   `src/platform/windows/lifecycle.rs:23-39`): `SetProcessDpiAwarenessContext(PMv2)`
   (`:25`), `CreateMutexW` de instancia única (`:26-29`) y comprobación de
   `ERROR_ALREADY_EXISTS`. Si ya hay una instancia, `MessageBoxW`
   (`lifecycle.rs:41-58`) y salida. Coste µs. **Bloquea:** sí; **no diferible**
   (el DPI debe fijarse antes de cualquier ventana y el mutex es la regla de
   instancia única).

### 2.2 Rune: event loop → factory

4. **`ui::run()`** (`src/main.rs:143` → `src/ui/run.rs:7`): comprueba
   `CAPTURADOR_DIAG_HOTKEY` (`run.rs:8-11`).
5. **`rune::run_windows_with`** (`run.rs:12` → `crates/rune/src/window/event_loop.rs:60-67`).
   Antes de la factory: reinicio de prewarm, espera de relanzamiento, reset de
   displays y marcas (`event_loop.rs:210-218`); **`prewarm_gpu()` en un hilo
   propio** (`event_loop.rs:236-240`, no bloquea); construcción del
   `EventLoop` (`:278`); hilo de warm del teclado en Windows (`:285-291`);
   `run_app` y primer turno que invoca la factory.
6. **El prewarm de GPU compite con la factory.** Si termina antes de crear la
   primera ventana, la ventana puede adoptar esa GPU; si no, puede abrir en
   CPU-first. Es una carrera real (ver §4 y §5).

### 2.3 Factory de Capturador (t0 = `run.rs:13`)

7. **Lecturas de entorno de la demo** (`run.rs:15-22`): 4 variables. µs.
8. **Panel `App::new(spec())` + opciones + callbacks** (`run.rs:23-27`).
   Coste desconocido; **bloquea**.
9. **Registro de `on_ready`** (`run.rs:32-44`): sin coste ahora.
10. **HUD `App::new` + opciones** (`run.rs:46-53`). Sin ventana propia todavía.
11. **Galería `App::new` + opciones + hook de geometría** (`run.rs:60-72`) y
    **`gallery.init`** (`run.rs:73-79`, construye `Gallery`).
12. **Aviso `App::new` + opciones** (`run.rs:86-89`) e **init del
    `ToastStack`** (`run.rs:90-96`).
13. **`preferences::default_path()`** (`run.rs:97`): entorno + ruta
    (`src/preferences/system.rs:85-87`).
14. **Carga de preferencias** (`run.rs:98-105` →
    `src/preferences/store.rs:65-76`): `fs::read` (`store.rs:299-306`),
    UTF-8 + JSON (`store.rs:107`), idioma del sistema
    (`system.rs:58-63`) e idioma del instalador
    (`system.rs:71-74` → `src/platform/windows/registry.rs:361-392`,
    `RegGetValueW` sobre `HKCU\Software\Capturador\Language`). **MEDIDO:**
    0 ms mediana (0–7 en frío). **Bloquea:** sí. El barrido de temporales ya
    está diferido (`store.rs:61-76`).
15. **Clones de preferencias, `Arc<Mutex<Preferences>>` y `LiveHotkeys`**
    (`run.rs:108-111`). HIPÓTESIS: pocos µs.
16. **Ajustes: `App::new` (`run.rs:112-113`), callback (`:114-120`) e
    `init` con `Settings::with_preferences` (`:121-124`).** Coste
    desconocido. La ventana de Ajustes no se muestra al arrancar
    (`run.rs:295`).
17. **Bandeja: `TrayHost::start_full`** (`run.rs:137-166` →
    `src/tray_runtime.rs:454-466,469-523`): genera el icono (32/24/16 px con
    16 muestras por píxel: `tray_runtime.rs:401-409,579-605`), crea
    `TraySpec` y llama a `Tray::new` (`:511`), que arranca el hilo de la
    bandeja y registra `Shell_NotifyIcon`; después `set_accessibility_label`
    (`:513`). HIPÓTESIS: 1–5 ms. **Bloquea:** sí.
18. **`PinHost::new`** (`run.rs:168-180`). HIPÓTESIS: barato.
19. **`panel.init`** (`run.rs:182-202`): construye `State` (incluye mover
    `Preferences`, `TrayHost`, handles), `apply_demo` (`:197`) y siembra del
    aviso (`:198-200`). Se ejecuta en el `init` del host del panel, antes de
    crear la ventana. **Bloquea:** sí.
20. **`indicator.init`** (`run.rs:203-206`) y **construcción del `vec` de 5
    `WindowSpec`** (`run.rs:207-333`). Barato.
21. **Retorno de la factory** (`run.rs:333`). A partir de aquí manda Rune.

### 2.4 Alta de las cinco ventanas y `on_created`

Rune consume la factory y arranca los hosts en el mismo turno, en el orden
del `vec`: panel, sesión (HUD), galería, aviso y ajustes
(`crates/rune/src/window/handler.rs:66-92`: `factory(&displays)` →
`start_all(...)` → `host.resumed(event_loop)` por host). En Windows el primer
frame no se pinta dentro de `resumed` (el bloque síncrono de
`first_frame_after_create` es de macOS), así que las cinco altas ocurren
antes de que el bucle pinte: las cuatro ventanas ocultas también están en la
ruta crítica del primer frame del panel, aunque no haya marca que lo desglose.
Las cuatro secundarias nacen ocultas (`src/ui/window.rs:80`;
`src/gallery/window.rs:44`; `src/toast/window.rs:259`; `src/ui/run.rs:295`);
solo el panel nace visible.

22. **Panel → `on_created`** (`run.rs:209-229`):
    - marca `ventana` (`:211`): **MEDIDO 15 ms** desde `t0`. Incluye todo
      §2.3 y la creación nativa del panel + su superficie GPU (o su apertura
      CPU-first, si gana la carrera del punto 6).
    - `set_panel_no_activate` (`:213`) y `panel_click_diag::start` (`:215`;
      con `CAPTURADOR_CLICK_DIAG` ausente es solo una comprobación de entorno,
      `src/panel_click_diag.rs:310-317`).
    - `update` encolado (`:216-228`):
      - `place_panel` (`:219` → `src/ui/panel.rs:192-214`): `handle.place(...)`
        y un `update` anidado con `sync_panel_height` + `anchor_panel`;
      - `sync_panel_height` (`:222` → `panel.rs:136-148`): `fit_client_size`
        + `round_window` (se repite dentro del update de `place_panel`);
      - `sync_hud` (`:226` → `src/ui/session.rs:56-110`): `set_color_scheme`
        por ventana ya creada (`:62-73`), updates de galería/aviso/HUD
        (`:74-110`) y estado de bandeja (`:86-91`);
      - marca `on_created` (`:227`): **MEDIDO 7 ms** desde `:210`; incluye la
        espera en cola y todo lo anterior.
23. **HUD → `on_created`** (`run.rs:232-250`): `fit_client_size` +
    `round_window` + update que guarda `hud_native` y fija el esquema.
24. **Galería → `on_created`** (`run.rs:251-272`): `fit_client_size` +
    `round_window` + update.
25. **Aviso → `on_created`** (`run.rs:273-291`): update con
    `ToastStack::set_window` + esquema.
26. **Ajustes → `on_created`** (`run.rs:292-319`): `request_rounded_corners` +
    update.
27. **Primer frame del panel** (Rune): marcas `frame.first.build`,
    `frame.first.cpu`/`frame.first.presented`, etc.
    (`crates/rune-core/src/marks.rs` docs). No hay marca de Capturador aquí.

### 2.5 `on_ready` (después del primer frame)

28. **Marca `primer_frame`** (`run.rs:34`) y `update` encolado
    (`run.rs:35-43`):
    - **`refresh_printscreen`** (`:36` → `src/ui/printscreen_setting.rs:116-152`):
      lanza un worker que hace tres consultas al registro
      (`printscreen_setting.rs:97-108`: valor de usuario, política HKLM y
      registro canónico).
    - **`reconcile_printscreen_startup`** (`:37` → `printscreen_setting.rs:422-460`):
      lanza un worker que puede migrar la clave antigua del instalador y
      leer/escribir el registro (`src/printscreen/integration.rs:373-...`).
    - **`retry_shortcuts`** (`:38` → `src/ui/shortcuts.rs:449-464`): registra
      hasta 4 atajos de forma síncrona; Impr Pant desnudo crea un hilo y
      **espera** la confirmación de `RegisterHotKey`
      (`src/platform/windows/hotkeys.rs:89-130`). Después
      `sync_alternate_capture` (`shortcuts.rs:463,469+`) puede registrar la
      alternativa.
    - **`sync_settings_status`** (`:39` → `src/ui/settings_bridge.rs:58-68`):
      construye `runtime_status()`, que llama a `crate::startup::status()`
      (`settings_bridge.rs:23-25`); eso abre y lee `HKCU\...\Run\Capturador`
      de forma **síncrona** en el hilo de UI
      (`src/startup.rs:251-265,295`; `src/platform/windows/registry.rs:361-392`).
      Después encola una actualización a la app de Ajustes. Es el único uso de
      `src/startup.rs` en el arranque: el resto de su API la usa Ajustes al
      activar/desactivar el inicio en sesión.
    - **`spawn_orphan_cleanup`** (`:40-42` → `src/preferences/store.rs:82-90`):
      hilo de barrido.
29. **Aterrizajes de workers**: `finish_printscreen_reconcile`
    (`printscreen_setting.rs:466-498`) hace una lectura **síncrona** del
    registro en el hilo de UI (`:473`), puede re-registrar atajos (`:476`) y
    guardar preferencias (`:487`). La lectura de Impr Pant aterriza en
    `apply_printscreen_snapshot` (`:168-...`) y puede re-ajustar el panel
    (`sync_panel_height` + `anchor_panel`).

## 3. Tabla: ¿bloquea el primer frame? · alternativa · riesgo

| # | Paso | Archivo:línea | ¿Bloquea? | Alternativa | Riesgo |
|---|---|---|---|---|---|
| 1 | Carga exe/DLLs | loader | Sí | Ninguna desde la app; medir en frío y caliente | — |
| 2 | Args y `CAPTURADOR_SHOT` | `main.rs:112-135` | Sí (µs) | Un `env` perezoso; irrelevante | Bajo |
| 3 | DPI + mutex | `main.rs:136`; `lifecycle.rs:23-39` | Sí (µs) | No diferible | — |
| 4 | Prewarm GPU | Rune `event_loop.rs:236-240` | No (hilo) | Ya en paralelo; medir si la ventana lo adopta | Bajo |
| 5 | Construcción event loop | Rune `event_loop.rs:278` | Sí | No controlable desde Capturador | — |
| 6 | Env de demo | `run.rs:15-22` | Sí (µs) | Una sola comprobación si no hay demo | Bajo |
| 7 | 5 `App::new` + 4 `init` | `run.rs:23-124` | Sí | Diferir `settings.init` a la primera apertura | Medio |
| 8 | `default_path` | `run.rs:97` | Sí (µs) | Ninguna | — |
| 9 | Carga de preferencias | `run.rs:98-105`; `store.rs:65-76` | Sí (0–7 ms) | Diferir solo la lectura del registro del instalador; el resto es necesario para el tema/idioma | Medio-bajo |
| 10 | Bandeja | `run.rs:137-166`; `tray_runtime.rs:454-523` | Sí (1–5 ms H) | Crearla en `on_ready` y poner el estado después; o pre-generar el icono | Bajo-medio |
| 11 | `PinHost::new` | `run.rs:168-180` | Sí (barato) | Ninguna | — |
| 12 | `panel.init` / `State` | `run.rs:182-202` | Sí | Ninguna | — |
| 13 | Alta de 4 ventanas ocultas | `run.rs:232-319` | Sí (mismo turno) | Crearlas al abrirse (Rune permite abrir ventana en caliente, patrón de `pin_runtime`) | Medio-alto |
| 14 | `set_panel_no_activate` + clic diag | `run.rs:213-215` | Sí (µs) | El diag ya está gated por entorno | Bajo |
| 15 | `place_panel` + fit + anchor | `run.rs:219`; `panel.rs:192-241` | Sí (parte de 7 ms) | Una sola pasada de fit + anchor en vez de 3 fit/2 round/2 anchor | Bajo |
| 16 | `sync_panel_height` duplicado | `run.rs:222`; `panel.rs:209-212` | Sí | Eliminar la llamada redundante si SIZE-01 sigue verde | Bajo |
| 17 | `sync_hud` completo | `run.rs:226`; `session.rs:56-110` | Sí (parte de 7 ms) | Primer frame: solo esquema del panel; galería/aviso/HUD/bandeja cuando existan o al abrirse | Medio-bajo |
| 18 | `on_created` de HUD/galería/aviso/ajustes | `run.rs:232-319` | Sí | Desaparece si se difiere su alta (13) | Medio |
| 19 | `refresh_printscreen` | `run.rs:36`; `printscreen_setting.rs:116-152` | No (post-frame; worker) | Ya en worker | Bajo |
| 20 | `reconcile_printscreen_startup` | `run.rs:37`; `printscreen_setting.rs:422-460` | No (worker) | Ya en worker; su aterrizaje hace lectura síncrona (`:473`) | Medio |
| 21 | `retry_shortcuts` | `run.rs:38`; `shortcuts.rs:449-464` | No (post-frame) | Mover el registro a worker con resultado; hoy bloquea el hilo de UI tras el frame | Medio |
| 22 | `sync_settings_status` | `run.rs:39`; `settings_bridge.rs:23-25,58-68` | No (pero lee el registro en UI) | Leer `startup::status()` en worker o cachear hasta abrir Ajustes | Medio-bajo |
| 23 | Limpieza de temporales | `run.rs:40-42`; `store.rs:82-90` | No | Ya en hilo | Bajo |

## 4. Huecos para medir el arranque REAL con ventana

1. **No hay t0 del proceso.** `startup_started` nace en `run.rs:13`, dentro de
   la factory: la carga del exe, `main` y la creación del event loop quedan
   fuera. La brecha ≈30 ms de §1 no está atribuida. El arnés además mide
   «cuando aparece la marca», con latencia de sondeo desconocida.
2. **`primer_frame` no es el primer frame** (§0): es `on_ready`, posterior al
   frame en Windows y con fallback de 1 s. No sirve como cota fiable.
3. **No se leen las marcas internas de Rune.** Existen y son públicas:
   `rune::marks` (`crates/rune/src/lib.rs:516`) registra `loop.*`,
   `window.*`, `gpu.begin/instance/adapter/device`, `frame.first.*`, etc.
   (`crates/rune-core/src/marks.rs:134-167` y docs del módulo). Volcarlas daría
   la atribución exacta sin tocar Rune: la GPU ya está marcada por Rune.
4. **No se conoce si la GPU está en la ruta crítica del primer frame.** El
   prewarm arranca en paralelo y el panel es opaco (`ui/window.rs:53`):
   con `CpuFirst::Auto` la ventana abre en CPU-first **solo si no hay ya una
   GPU viva en el pool** (`crates/rune/src/window/cpu_first.rs:135-160,291-300`).
   Es una carrera no medida.
5. **No hay desglose por ventana.** Solo el panel tiene marcas; el alta de
   HUD/galería/aviso/ajustes no se separa.
6. **No hay sub-marcas dentro de `on_created`**: `place`, `fit`, `round`,
   `anchor` y `sync_hud` van juntos en 7 ms.
7. **Las marcas se perturban a sí mismas:** `startup_diag_mark` abre y cierra el
   archivo de diagnóstico en cada marca (`run.rs:350-367`). Con
   `CAPTURADOR_DIAG=1` se añade E/S al camino medido.
8. **Falta separar frío/caliente:** la primera pasada en frío tuvo 7 ms de
   preferencias y 35 ms de `primer_frame`; después 0 y 23-25. No se registra
   si la caché de shaders de GPU o la del sistema estaban calientes.
9. **No se captura stderr de Rune en release.** La app GUI no tiene consola y
   la línea `rune: first frame took …` de `perf_warn` es **solo de debug**
   (y solo avisa si la parte de la app supera 100 ms)
   (`crates/rune/src/tooling/perf_warn/launch.rs:1-20,72-90`).
10. **No se mide memoria ni handles al primer frame** (fuera del alcance de
    arranque, pero W4 ya vio 16 hilos y ~511 handles en idle).

## 5. Marcas propuestas y atribución GPU / Rune / Capturador

### 5.1 Unificar el reloj (sin tocar Rune)

Usar la API pública de marcas del Rune fijado, que ya existe:

- `rune::marks::mark("capturador.…")`: añade nuestras fases al **mismo libro**
  que las de Rune (`rune-core/src/marks.rs:134-146`). Solo registra el primer
  uso de cada nombre, así que los nombres deben ser estáticos y únicos.
- `rune::process_age()` (`lib.rs:681`) al entrar en `main`: da la edad del
  proceso desde su creación real. Guardarla y escribirla en el diag permite
  expresar todas las marcas como ms desde el inicio del proceso.
- Volcar `rune::marks::marks()` en `on_ready` (y de nuevo tras aterrizar los
  workers) al `CAPTURADOR_DIAG_FILE`: nombre + ms relativos. Eso incluye
  `frame.first.*` (primer frame real) y `gpu.*` (init de GPU).

### 5.2 Marcas concretas

| Marca propuesta | Dónde | Para qué |
|---|---|---|
| `capturador.main` | `src/main.rs:112` | t0 del proceso (junto a `process_age`) |
| `capturador.platform_init` | `src/main.rs:136` | DPI + mutex |
| `capturador.rune_enter` | `src/ui/run.rs:12` | fin de `main`, entrada a Rune |
| `capturador.factory` | `src/ui/run.rs:13` | t0 actual |
| `capturador.prefs_path` | `src/ui/run.rs:97` | separar ruta de carga |
| `capturador.prefs` | `src/ui/run.rs:105` | carga completa |
| `capturador.apps` | `src/ui/run.rs:124` | 5 apps y settings init |
| `capturador.tray` | `src/ui/run.rs:166` | coste real de bandeja |
| `capturador.pins` | `src/ui/run.rs:180` | PinHost |
| `capturador.panel_init` | `src/ui/run.rs:202` | `State` del panel |
| `capturador.factory_return` | `src/ui/run.rs:333` | fin del trabajo propio |
| `capturador.created.panel` / `.session` / `.gallery` / `.toast` / `.settings` | inicio de cada `on_created` (`run.rs:210,233,252,274,307`) | alta por ventana (Rune deduplica `window.created`, no sirve para 5) |
| `capturador.panel.place` / `.fit` / `.round` / `.anchor` / `.hud` | dentro de `panel.rs:192-241` y `run.rs:216-228` | desglose de los 7 ms |
| `capturador.on_ready` | `src/ui/run.rs:34` (renombrar `primer_frame`) | honestidad del nombre |
| `capturador.on_ready.work` | tras `run.rs:43` | coste del trabajo diferido en UI |
| `capturador.printscreen.read.begin/end` | worker `printscreen_setting.rs:136-146` | lectura de registro |
| `capturador.printscreen.reconcile.begin/end` | worker `printscreen_setting.rs:445-454` | reconciliación |
| `capturador.shortcuts.done` | `shortcuts.rs:464` | registro de atajos |
| `capturador.cleanup.spawned` | `store.rs:82-90` | hilo de limpieza |

### 5.3 A/B sin cambiar código

- `RUNE_CPU_FIRST=only` (mantiene el panel opaco en `CpuPainter` sin prewarm de
  GPU), `=off` (abre directo en GPU) y `=auto` (por defecto). La diferencia
  `off − only` acota cuánto de la GPU entra en el primer frame
  (`crates/rune/src/app/options.rs:469-485`;
  `window/cpu_first.rs:127-145`).
- `RUNE_GPU_BACKEND` y `WGPU_POWER_PREF`/`WGPU_ADAPTER_NAME` para fijar backend
  y adaptador; `RUNE_GPU_LOG=1` para los mensajes de superficie
  (`render/surface_setup.rs:679`).
- `RUNE_PERF_WARN` (debug): imprime el desglose setup/init/first view/residual
  de Rune. Ojo: el trabajo de la factory que no es `init` cae en el residual
  «window and GPU», así que no separa Capturador de Rune por sí solo.
- `CAPTURADOR_DIAG=1` + `CAPTURADOR_DIAG_FILE` para las marcas propias.

### 5.4 Protocolo mínimo

10 arranques con ventana (5 en frío tras reiniciar, 5 en caliente), misma GPU y
escala, proceso lanzado directamente (no desde una terminal que retenga), stderr
redirigido a archivo además del diag, cerrando por PID al volcar las marcas.
Reportar mediana/mín/máx de: proceso→`factory`, `factory`→primer `on_created`,
primer `on_created`→`frame.first.presented`, `frame.first.presented`→`on_ready`,
`gpu.*`, y proceso→`on_ready`. Comparar `RUNE_CPU_FIRST=auto|only|off` en la
misma sesión.