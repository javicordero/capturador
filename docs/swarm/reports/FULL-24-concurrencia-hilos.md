# FULL-24 · Concurrencia e hilos

- **Tarea:** FULL-24, subagente read-only de revisión de concurrencia.
- **Alcance:** hilos y locks en `src/ui.rs`, `src/capture.rs`,
  `src/hotkey_host.rs`, `src/history_runtime.rs` y `src/toast.rs`; estados
  compartidos `busy`, `show_wanted`, puerta de arranque de Impr Pant y
  `Send`/`Sync`.
- **Reglas cumplidas:** solo lectura de `src/`, `docs/` y `packaging/`; no se
  ejecutó `cargo`, ni la app, ni pruebas; no se tocó registro ni preferencias
  reales. Este informe es el único archivo escrito.
- **Aviso:** todos los hallazgos son por lectura de código. Ninguno se reprodujo
  en vivo (ver Límites). Para el contrato de `AppHandle::update` se consultó,
  solo lectura, el fuente público de la revisión de Rune fijada en
  `Cargo.toml` (`a32440d3`), sin compilarlo.

## Resumen

No se encontró ningún interbloqueo reproducible con el código actual. El patrón
peligroso que pedía el encargo («el padre hace `join` mientras el hijo espera un
`update` del padre») **existe estructuralmente** en `ThreadHotkey::stop`
(`hotkey_host.rs`), pero hoy no se cierra porque `AppHandle::update` en Rune
encola y no espera al hilo de UI (V1). Sí hay carreras de estado y datos
compartidos sin sincronizar que pueden perder cambios del usuario.

| # | Tipo | Severidad | Hallazgo |
|---|---|---|---|
| H1 | Comprobado | Media | `State.shared_preferences` nunca se usa: panel y Ajustes escriben dos copias divergentes de preferencias y se pisan |
| H2 | Comprobado | Baja | Un hilo por acción de Ajustes puede entregar `panel.update` en orden inverso y regresar `preferences`/`shortcuts` en memoria |
| H3 | Sospecha | Media | `busy` no tiene recuperación para operaciones sin `CaptureRun`; un pánico en un worker dejaría la UI bloqueada y el `Mutex` envenenado |
| H4 | Comprobado | Baja | El comprobador de entrega de Impr Pant no tiene generación: un hilo viejo consume el plazo nuevo |
| H5 | Comprobado | Baja | La puerta de arranque se mantiene durante E/S de registro en el worker; el hilo de UI puede bloquearse esperándola |
| H6 | Comprobado | Baja | Política de envenenamiento desigual: varios locks se rinden en silencio y `ended_at` convertiría el veneno en `busy` eterno |
| H7 | Sospecha | Baja | `ThreadHotkey::stop` puede postear `WM_QUIT` a un id de hilo reciclado y duerme hasta 50 ms en el hilo llamante |
| H8 | Sospecha | Baja | Anidamiento `history → store` en el worker de restauración; hoy no hay ruta inversa, pero el orden no está documentado ni impuesto |
| H9 | Comprobado | Baja | `Event::SettingsClosed` nunca se emite: `dialog_open` queda latcheado y desactiva el auto-ocultado para siempre |
| H10 | Comprobado | Baja | `quit` no espera a `busy`: workers (`capturador-save`, captura…) quedan detached al salir (ya informado en FULL-09 #6) |

## Mapa de hilos y locks

### `src/ui.rs` (hub)

- **Hilo de UI (Rune):** dueño de `State` completo (no es `Sync`:
  `thumbs: RefCell<_>`, `ui.rs:163`). Aquí viven `busy`, `capture_run`,
  `capture_generation`, `panel_visibility`, `printscreen_delivery_deadline` y
  toda la UI.
- **Workers propios** (todos `std::thread`, detached, sin join):
  `capturador-history` (`ui.rs:812-838`), `capturador-history-list`
  (`859-894`), `capturador-history-restore` (`962-1020`),
  `capturador-history-preview` (`1045-1088`), `capturador-history-cleanup`
  (`1148-1192`), `capturador-delivery-check` (`1993-2004`),
  `capturador-printscreen-startup` (`2044-2062`), `capturador-capture`
  (`2600-2689`), `capturador-paths` (`2714-2727`),
  `capturador-clipboard` (`2757-2773`), `capturador-save` (`2844-2862`) y
  `capturador-preferences` (`3251-3281`).
- **Hilos de atajos:** uno por `ThreadHotkey` vivo (`hotkey_host.rs`), creados
  desde `install_hotkey` (`ui.rs:329-341`).
- **Datos compartidos con worker:** `live_hotkeys: Arc<Mutex<LiveHotkeys>>`
  (`ui.rs:136`), `history: Arc<Mutex<Option<HistoryService>>>` (`180`),
  `store: Arc<Mutex<Option<Store>>>` (`181`), `printscreen_startup:
  Arc<Mutex<StartupGate>>` (`152`), `shared_preferences:
  Arc<Mutex<Preferences>>` (`156`, **sin lectores en el panel**, H1),
  `capture_run.liveness: Arc<CaptureLiveness>` (`446-450`) y
  `shared_preferences`/`live_hotkeys` en el callback de Ajustes (`3192`).
- **Cruces de estado:** los workers nunca tocan `State`; envían cierres con
  `AppHandle::update`, que Rune ejecuta en el hilo de UI.

### `src/hotkey_host.rs`

- Un hilo por `ThreadHotkey` (`hotkey-host`, `hotkey_host.rs:227-229`), con su
  propia cola Win32 y `RegisterHotKey(NULL, …)` (`295-302`).
- `mpsc` de arranque (`ready_tx/ready_rx`, `226`, `232-247`): `spawn` bloquea al
  llamante hasta saber si el registro funcionó.
- `JoinHandle` guardado en `ThreadHotkey.handle` (`216`) y `join` en `stop`
  (`269`) y en los errores de `spawn` (`238`, `244`).
- Sin `Mutex` propio: la exclusión la da la cola de mensajes del hilo.

### `src/capture.rs`

- **No crea hilos:** `select_region` corre entero en el hilo worker que lo llama
  (documentado, `capture.rs:33`), con bucle modal y `OverlayState` crudo en
  `GWLP_USERDATA` (`1770-1790`, `2197-2260`).
- **Estáticos de proceso:** `diag::ENABLED`/`CLOCK`/`EXT_EPOCH` (`OnceLock`,
  `919`, `927`, `953`), `diag::EXTERNAL` (`Mutex<Vec<_>>`, `946`) y
  `CLASS_COUNTER` (`AtomicU32`, `1837`).
- El puntero `*mut OverlayState` solo lo usa el hilo del overlay; los `update`
  hacia UI se hacen desde `ui.rs`, no desde el wndproc.

### `src/history_runtime.rs`

- **No crea hilos.** `HistoryService` es `Send` y lo mueve el worker a través
  de `Mutex<Option<_>>` (`history_runtime.rs:10-19`, `110-120`).
- `OPEN_ROOTS: LazyLock<Mutex<BTreeSet<PathBuf>>>` (`107-108`) reserva una raíz
  por proceso.
- `LeaseRegistry.slots: Mutex<BTreeMap<u64, LeaseSlot>>` (`1157-1162`)
  protege leases RAII; `RootClaim` viaja en `Arc` para que la raíz siga
  reservada mientras viva un lease (`1081-1106`).

### `src/toast.rs`

- **Sin hilos ni locks en producción.** El único `Mutex` está en pruebas
  (`toast.rs:1548-1555`). `OnToastAction` es
  `Arc<dyn Fn + Send + Sync>` (`172-174`), pero se invoca en el hilo de UI
  (`653`) y en `ui.rs` solo encola `main.update` (`ui.rs:3797-3799`).
- `show_wanted`, `window_visible`, `now_ms` y `last_poll_ms` son estado de UI
  accedido desde un solo hilo; se verifican en V2.

## Hallazgos

### H1 · Media · Comprobado · Dos copias de `Preferences` sin sincronizar: se pierden cambios entre panel y Ajustes

- **Dónde:** `src/ui.rs:154-156` (campo `shared_preferences`),
  `src/ui.rs:1931-1941` (`save_preferences`), `src/ui.rs:3192` (parámetro del
  callback), `src/ui.rs:3202-3209` (bloqueo y clonado), `src/ui.rs:3224-3226`
  (guardado), `src/ui.rs:3251-3264` (worker que reemplaza la copia del panel),
  `src/ui.rs:3809-3810` y `3893` (cableado).
- **Evidencia:**
  - El campo existe y se inicializa, pero **ninguna** ruta lo lee:
    `grep shared_preferences src/` solo devuelve la declaración, el cableado y
    una prueba del callback (`ui.rs:4183`).
  - El panel guarda siempre desde su propia copia (`ui.rs:1935`), también en los
    flujos de Impr Pant (`2106`, `2191`, `2216`, `2261`, `2303`), y solo
    actualiza la *vista* de Ajustes (`1936-1939`), nunca el `Mutex` compartido
    que usa el callback.
  - El callback de Ajustes clona la copia compartida (`3202-3209`), aplica la
    acción, guarda el archivo (`3224-3226`) y manda al panel la versión derivada
    de esa copia (`3253-3264`).
  - Ejemplo determinista: el arreglo automático de arranque (o «Usar
    Capturador» desde el panel) escribe 0 en el registro y guarda el valor
    previo en la copia del panel (`2106`, `2191`). Un minuto después el usuario
    cambia el tema en Ajustes: el callback parte de la copia compartida, que
    nunca recibió ese respaldo, guarda el archivo sin él y el update del worker
    lo borra también del panel. La app ya no puede revertir el ajuste de
    registro que ella misma cambió. En sentido inverso, si la copia compartida
    conservaba un respaldo viejo (cargado al arrancar), una acción de Ajustes
    puede resucitarlo sobre una reversión hecha en el panel.
  - La propia documentación de preferencias ya avisa: `save` es atómico, pero
    no lo es leer → fundir → escribir; «la integración debe serializar los
    guardados» (`docs/swarm/reports/F-01.md:55`).
- **Riesgo:** pérdida silenciosa de preferencias y, lo más serio, del valor
  previo de Impr Pant, impidiendo o deshaciendo la reversión de un ajuste de
  registro del usuario.
- **Propuesta:** una sola fuente de verdad. Mínimo: en `save_preferences`,
  además de escribir, actualizar la copia compartida (`*shared.lock()? =
  self.preferences.clone()`), y hacer que el panel lea también de ella. Mejor:
  que solo el panel posea la copia y Ajustes envíe acciones (sin su propio
  `Mutex`), o que cada guardado haga read-modify-write bajo el mismo lock.

### H2 · Baja · Comprobado · Un hilo por acción de Ajustes puede entregar los `update` en orden inverso

- **Dónde:** `src/ui.rs:3248-3284` (spawn de `capturador-preferences` por acción),
  `3253-3264` (updates que asignan `s.preferences`, `s.shortcuts[index] =
  Registration::Accepted`) y `3272-3276` (reversión).
- **Evidencia:** cada acción que llega al callback lanza **su propio** hilo para
  entregar el resultado. `AppHandle::update` encola en un `Mutex` y el orden de
  ejecución es el orden de adquisición de ese lock, no el orden de las
  acciones: con dos cambios rápidos (A y B), el hilo de A puede encolar
  después que el de B y el panel termina con el estado de A (más viejo) aunque
  el archivo tenga B. Lo mismo para `s.shortcuts[index]`: una fila puede volver
  a «aceptado» después de que la acción posterior la marcara rechazada.
- **Riesgo:** panel y ventana de Ajustes muestran/usan preferencias viejas
  hasta la siguiente acción o el reinicio. El archivo en disco refleja la
  última acción de Ajustes (el callback compone bajo el lock de `shared`),
  aunque no lo que el panel cambió por su cuenta (H1).
- **Propuesta:** no crear hilo: `settings_handle.update(...)` y
  `panel_handle.update(...)` ya son asíncronos y encolan; llamarlos directamente
  en el callback conserva el orden. Si se quiere mantener el hilo, añadir una
  generación por acción y descartar entregas viejas.

### H3 · Media · Sospecha · `busy` sin recuperación fuera de captura; un pánico deja la UI bloqueada y locks envenenados

- **Dónde:** asignaciones `busy = true` y sus únicos `busy = false` en updates:
  `ui.rs:810/832`, `856/877`, `959/989`, `1042/1067`, `1145/1181`,
  `2588/2644,2682`, `2713/2721`, `2755/2764`, `2828/2857,2864,2869,2873`.
  Recuperación de capturas: `ui.rs:2512-2536`. Único `catch_unwind`:
  `ui.rs:2604`.
- **Evidencia:**
  - `stale_capture` solo puede liberar `busy` cuando `capture_run` existe
    (`2513-2515`): una operación de historial, guardado, portapapeles o
    preferencias colgada no tiene watchdog. Si su cierre no llega (pánico en el
    worker antes de `panel.update`, o update perdido), `busy` queda en `true`
    y casi todas las acciones se rechazan hasta reiniciar.
  - Los workers que toman `history`/`store` hacen trabajo de biblioteca dentro
    del lock (`ui.rs:815-829`, `862-874`, `965-986`, `1048-1064`, `1151-1178`,
    `2625-2633`). Un pánico ahí envenena el `Mutex`; después cada operación
    falla con mensajes como «El historial está bloqueado.» (`818-819`, `866`,
    `968-969`) o el error de veneno del almacén (`975`, `2432`).
  - No se pudo demostrar un pánico concreto en `History`/`Store` (su código de
    producción es mayormente `Result`); por eso es Sospecha, no Comprobado.
  - Tampoco hay watchdog para un worker **vivo pero colgado**: `is_running`
    seguiría `true` y la captura modal nunca se liberaría (`2516-2520`).
- **Riesgo:** app inutilizable (salvo salir) tras un fallo poco probable.
- **Propuesta:** un `BusyGuard` RAII que limpie `busy` en `Drop` vía
  `handle.update`; `catch_unwind` en los workers (como ya hace captura); y
  recuperar el veneno con `PoisonError::into_inner` allí donde el estado sigue
  siendo válido (historial/almacén), en vez de rendirse.

### H4 · Baja · Comprobado · El comprobador de entrega de Impr Pant no distingue generaciones

- **Dónde:** `src/ui.rs:148` (`printscreen_delivery_deadline`),
  `1985-2008` (`await_printscreen_delivery`), `2011-2018`
  (`note_printscreen_delivery`).
- **Evidencia:** cada llamada reemplaza el plazo y lanza un hilo que duerme
  15 s y luego hace `if s.printscreen_delivery_deadline.take().is_some()`.
  Con dos comprobaciones solapadas (cambiar, revertir y volver a cambiar en
  menos de 15 s), el hilo **viejo** despierta primero y consume el plazo de la
  comprobación **nueva**, anunciando «no llegó en 15 s» antes de tiempo; el
  hilo nuevo encuentra `None` y calla. Además, si falla el `spawn`
  (`2005-2007`), el plazo queda armado sin ningún hilo que lo vigile.
- **Riesgo:** aviso falso de que Impr Pant no llega, justo tras un cambio
  legítimo.
- **Propuesta:** una generación `u64` (o el `Instant` del plazo) capturada por
  el hilo; solo consumir/anunciar si coincide. Limpiar el plazo si falla el
  spawn.

### H5 · Baja · Comprobado · La puerta de arranque se mantiene durante E/S de registro en el worker

- **Dónde:** `src/ui.rs:2036-2067` (worker `capturador-printscreen-startup`),
  `2230-2232` (bloqueo desde `revert_printscreen_setting`), `2086-2090`
  (bloqueo breve desde `finish_printscreen_startup`).
- **Evidencia:** el worker hace `gate.lock()` y mantiene el guard mientras corre
  `printscreen::apply_startup(&mut gate)` (`2049-2056`), que lee/escribe
  `HKCU`. El hilo de UI toma el mismo `Mutex` si el usuario revierte mientras el
  worker está en esa sección (`2230-2232`): la UI se bloquea hasta que termine
  la E/S de registro (normalmente µs, pero puede ser más con antivirus o
  perfiles lentos). `finish_printscreen_startup` solo puede correr después de
  que el worker soltara la puerta (el update se encola al final), así que ahí el
  lock es breve. No hay ciclo de locks: el worker no espera a la UI mientras
  tiene la puerta.
- **Propuesta:** sacar la E/S del lock: leer el estado de la puerta, soltarla,
  hacer el registro y volver a comprobar la generación (o `reverted`) antes de
  publicar el resultado.

### H6 · Baja · Comprobado · Envenenamiento de `Mutex` con criterios desiguales; uno puede dejar `busy` eterno

- **Dónde:** `src/ui.rs:466-468` (`ended_ago` → `.ok()?`), `1205-1207`,
  `1250-1252`, `1287-1289`, `1836-1838`, `2037-2039`, `2230`, `3243-3247`;
  `src/history_runtime.rs:1090-1092`, `1100-1106`, `1187-1192`.
- **Evidencia:**
  - Varios locks se rinden en silencio ante el veneno (el `if let Ok` / `else
    return`): el atajo deja de registrarse, `quit` no suelta los hosts,
    `alternate_capture` devuelve `None`, la acción de Ajustes no hace nada.
  - `CaptureLiveness::ended_ago` devuelve `None` si `ended_at` está envenenado;
    `stale_capture` nunca sería `true` y `busy` quedaría bloqueado para siempre
    (`ui.rs:466-468`, `2512-2521`). Hoy es casi imposible envenenarlo (la
    sección crítica solo asigna un `Instant`), pero el patrón no lo distingue.
  - `RootClaim::drop` ignora el veneno (`history_runtime.rs:1100-1106`): si
    `OPEN_ROOTS` se envenena, la raíz queda reservada para siempre y
    `acquire` devuelve `LockPoisoned` para todas las raíces (`1090-1092`).
  - `LeaseRegistry::release` documenta que conserva la protección si el
    registro está envenenado (`1187-1192`): es la política más segura de las
    vistas.
- **Propuesta:** fijar una política por lock y documentarla: recuperar con
  `into_inner` cuando el estado sigue siendo válido (puerta, atajos,
  preferencias), fallar con aviso visible cuando no, y para `ended_at` tratar
  el veneno como «terminó» (o usar un `AtomicBool` para la terminación) antes
  que perder la recuperación de `busy`.

### H7 · Baja · Sospecha · `ThreadHotkey::stop` sobre un id de hilo potencialmente reciclado; retardo en el hilo llamante

- **Dónde:** `src/hotkey_host.rs:212-217` (campos), `256-270` (`stop`),
  `284-333` (`run_host`).
- **Evidencia:** `thread_id` se guarda al arrancar (`233-236`, `291`) y `stop`
  hace `PostThreadMessageW(thread_id, WM_QUIT, …)` antes del `join`. Si el
  hilo terminó por su cuenta (p. ej. `GetMessageW` devolvió -1;
  `hotkey_host.rs:322-325`), el `JoinHandle` sigue guardado y Windows puede
  haber reutilizado el id para otro hilo del proceso o del sistema: el
  `WM_QUIT` iría a un hilo ajeno. La ventana es pequeña y hoy casi siempre se
  cierra el hilo con `stop`, pero no está impedido por el tipo.
  Comprobado además que el bucle de reintentos duerme 1 ms × 50 en el hilo
  llamante (`263-268`), que puede ser el de UI (se llama bajo `live_hotkeys`
  desde `ui.rs:1836-1838`, `3114-3116` y `420-422`).
- **Propuesta:** una bandera `finished: Arc<AtomicBool>` puesta por `run_host`
  antes de retornar; `stop` la consulta y se salta el `post` si ya terminó
  (si no terminó, el id sigue vivo). Mantener un tope de espera y no dormir en
  el hilo de UI: si el post falla, hacer `join` con diagnóstico en vez de 50
  reintentos.

### H8 · Baja · Sospecha · Anidamiento `history → store` en el worker de restauración

- **Dónde:** `src/ui.rs:967-985`: se bloquea `history` (`967-969`) y, dentro del
  mismo ámbito, `store` (`975`). El lado inverso no existe hoy: `combine_batch`
  (`2428-2440`) y el worker de captura (`2625-2633`) toman solo `store`.
- **Evidencia:** el guard de `history` sigue vivo mientras se espera el lock de
  `store` y mientras se importan los PNG (`981-985`). Hoy `busy` serializa las
  operaciones y ninguna ruta toma `store` y luego `history`, así que no hay
  interbloqueo; pero el orden no está documentado ni impuesto por el tipo, y
  cualquier futura ruta «almacén → historial» (p. ej. importar al historial
  desde un worker con el almacén tomado) lo crearía.
- **Propuesta:** no anidar: recolectar los bytes restaurados con el guard de
  historial, soltarlo, y después bloquear `store` para importarlos. Documentar
  el orden si se mantiene.

### H9 · Baja · Comprobado · `SettingsClosed` nunca se emite: `dialog_open` latchea y desactiva el auto-ocultado

- **Dónde:** `src/ui.rs:720-727` (`open_settings` emite `SettingsOpened`),
  `src/panel_state.rs:329-343` y `157-169` (`dialog_open`).
- **Evidencia:** `grep SettingsClosed src/` solo lo encuentra en
  `panel_state.rs` (definición y pruebas, `615-618`); ninguna ruta de
  producción emite el evento al cerrar Ajustes. Una vez abierta la ventana,
  `Event::FocusLost` devuelve `Effect::None` (`panel_state.rs:329-334`) para el
  resto de la ejecución, así que el auto-ocultado del panel queda desactivado
  aunque el usuario cierre Ajustes.
- **Propuesta:** emitir `SettingsClosed` cuando la ventana de Ajustes se cierre
  (o consultar su visibilidad real en `should_auto_hide`/`apply_panel` en vez
  de un booleano latcheado).

### H10 · Baja · Comprobado · `quit` no espera a `busy`; workers detached al salir

- **Dónde:** `src/ui.rs:1828-1841` (`quit`), `1833-1839` (solo suelta atajos),
  `2844-2862` (worker de guardado).
- **Evidencia:** `quit` no mira `busy` ni espera a ningún worker; los
  `std::thread` no se unen nunca. Al salir por bandeja con un guardado o una
  captura en curso, el proceso puede terminar a mitad de escritura. Ya está
  informado (FULL-09 #6, `docs/swarm/reports/FULL-09-guardado-colisiones.md:133-148`)
  y sigue vigente; lo incluyo porque es el mismo tipo de riesgo de concurrencia.
- **Propuesta:** (la de FULL-09) escribir a temporal + `sync_all` + rename, o
  esperar/rechazar el cierre mientras `busy` esté activo.

## Verificaciones (sin hallazgo)

### V1 · No hay interbloqueo `join`/`update` con el contrato actual de Rune

El patrón que pedía el encargo existe: `ThreadHotkey::stop` hace `join`
(`hotkey_host.rs:269`) y se llama desde el hilo de UI con `live_hotkeys`
tomado (`ui.rs:420-422`, `1836-1838`, `3114-3116`); el hilo hijo puede estar
ejecutando `on_trigger` → `AppHandle::update` (`ui.rs:333-338`). Se comprobó en
el fuente de la revisión fijada de Rune (`a32440d3`, solo lectura) que
`AppHandle::update` → `Shared::push_update` bloquea el `Mutex` de la cola solo
para empujar el cierre y lo suelta antes de despertar el bucle; el hilo de UI
hace `take()` del `Vec` y ejecuta los cierres **fuera** del lock. Por tanto el
hijo nunca espera al padre y el `join` termina. Lo mismo vale para
`spawn`/`ready_rx.recv` (`hotkey_host.rs:232`): el hijo envía `ready` antes de
bombear. **Invariante a vigilar:** si Rune hiciera `update` síncrono desde el
hilo de UI (o el waker bloqueara), `stop` bajo `live_hotkeys` sería un
interbloqueo; conviene un comentario que lo diga y no llamar `stop` desde dentro
de un callback del propio host.

### V2 · `show_wanted` del aviso no pierde la intención

`show()` sin ventana guarda `show_wanted = !cards.is_empty()` (`toast.rs:870-875`);
`set_window` la consume con `wants_reveal` (`811-831`) y `hide_window`/`poll`
la limpian (`891-897`, `1196-1199`). Las dos operaciones viven en el mismo hilo
de UI y los updates de Rune son FIFO, así que los dos órdenes posibles
(update antes o después de crear la ventana) acaban mostrando la pila. La
prueba `show_intent_survives_n_fast_pushes_and_a_close` (`toast.rs:2048`) cubre
el caso sin ventana.

### V3 · `toast.rs` no tiene estado compartido entre hilos

No crea hilos ni usa locks en producción; el callback de acciones se invoca en
el hilo de UI (`toast.rs:649-654`) y en `ui.rs` solo encola (`3797-3799`). El
`Send + Sync` del tipo (`172-174`) es un contrato de almacenamiento, no una
invocación concurrente.

### V4 · `capture.rs`: estado del overlay confinado a un hilo y estáticos protegidos

`OverlayState` solo se accede desde el hilo que crea la ventana y bombea sus
mensajes; el puntero crudo se maneja sin referencias vivas a través de llamadas
reentrantes (`capture.rs:2023-2026`, `2259`, `2577-2912`). Los únicos estáticos
mutables son `diag::EXTERNAL` (`Mutex`, `946`) y `CLASS_COUNTER` (`AtomicU32`,
`1837`); los `OnceLock` (`919`, `927`, `953`) son de inicialización única. El
veneno de `EXTERNAL` solo perdería diagnósticos (`968-982`). La premisa «una
captura de región a la vez» que documenta el buffer (`capture.rs:125-126`) la
mantiene `busy` en `ui.rs`; la recuperación de captura colgada solo actúa cuando
el worker anterior ya terminó (`ui.rs:2512-2521`).

### V5 · `history_runtime`: reserva de raíz y orden de locks de leases

`RootClaim` se libera con el último `Arc` (servicio **o** lease), que es lo
documentado (`history_runtime.rs:16-22`, `1081-1106`). `LeaseRegistry` toma
siempre `slots` antes del lock interno de `History` (`acquire` en `1165-1185`,
`release` en `1187-1202`) y el comentario `1174-1176` lo deja escrito; `History`
no conoce el registro, así que hoy no puede existir la ruta inversa. Sin
inversión actual (ver H8 para el anidamiento análogo en `ui.rs`).

### V6 · `Send`/`Sync`

No hay `unsafe impl Send/Sync`, `static mut` ni `PhantomData` de auto-traits en
`src/` (grep sin resultados). `State` es `!Sync` por el `RefCell` de miniaturas
(`ui.rs:163`) y se queda en el hilo de UI; lo que cruza hilos son
`AppHandle<State>` (solo encola cierres `Send`), `Arc<Mutex<…>>`,
`Arc<CaptureLiveness>` (atómico + mutex) y datos planos copiados. Los callbacks
que Rune exige `Send + Sync` (`OnToastAction`, `settings::OnAction`,
`shortcut_handler`, callback de bandeja) capturan únicamente handles
`Send + Sync` y valores `Copy`/clonados, no `&mut State`. No se detecta
violación de auto-traits.

### V7 · Recuperación de captura colgada

La generación (`ui.rs:131-133`, `2581-2587`, `2610-2612`, `2639-2642`,
`2669-2672`) impide que la actualización final de una captura vieja limpie el
`busy` de una nueva; `CaptureLiveness` usa `AtomicBool` con
`Acquire/Release` y un `Mutex<Option<Instant>>` (`446-478`), y el guard marca el
fin también en unwind (`481-488`). El diseño es correcto para «worker
terminado sin entregar su update»; su límite (worker vivo pero colgado) está en
H3.

## Límites

- Sin ejecución: no se compiló, no se corrieron pruebas y no se abrió la app; no
  hay evidencia en vivo de ninguna carrera. H1, H2, H4, H5, H6, H9 y H10 salen
  de leer el código; H3, H7 y H8 son sospechas.
- El comportamiento de `AppHandle::update` se verificó en el fuente público de
  la revisión fijada, pero no se compiló contra ella; V1 depende de esa
  revisión.
- No se revisó la implementación de Rune más allá de lo necesario para V1
  (hilos de `ImageCache`, waker de winit, `WindowHandle`).
- No se tocaron registro, preferencias reales ni `LOCALAPPDATA` real; no hizo
  falta proponer comandos con perfil aislado porque no hay reproducción
  ejecutable dentro de las reglas (test/build prohibidos).
