# FULL-16 · Atajos y host por hilo

Fecha 2026-12-09. Revisión de **SOLO LECTURA**: no se modificó código, configuración
ni documentación; el único archivo escrito es este informe. **No se ejecutó cargo,
build ni tests, y no se lanzó la app**: todo es lectura estática. No se tocó el
registro real de Windows ni las preferencias reales.

Alcance revisado:

- `src/hotkeys.rs` completo (atajo de guardado, parseo/validación, plan de
  re-registro, estados de entrega y pruebas).
- `src/hotkey_host.rs` completo (host de hilo, `Chord`, identificación de
  `WM_HOTKEY`, parada y pruebas).
- Registro en `src/ui.rs`: `hotkey_route`, `install_hotkey`, `LiveHotkeys`,
  `register_missing`/`retry_shortcuts`, `sync_alternate_capture`,
  `reregister_hotkeys`, `settings_callback`, `quit`, diagnóstico y pruebas.
- Contraste con `src/preferences.rs` (`find_conflicts`), `src/settings.rs`
  (grabación y aplicación), `src/view.rs` («Salir»), `docs/ajustes.md` y
  `docs/swarm/reports/PS-DISPATCH-01.md` como contexto.
- Fuente de la dependencia Rune (solo lectura) para la semántica de
  `Shortcut`/`Chord`/`AppHandle::update` cuando hacía falta contrastarla.

## Resumen

- **Sin defecto bloqueante ni fallo de registro comprobado.**
- El núcleo está bien separado: parseo y canonicalización puros, `Ctrl+S`
  reservado en todas las puertas de registro, host de hilo dedicado solo para
  Impr Pant desnudo, identificación de `WM_HOTKEY` por id dentro de su propia
  cola y plan atómico con liberación previa y reversión probada.
- Hallazgos: **4 medios** (la verificación de entrega se puede satisfacer con el
  atajo equivocado; los estados de entrega no reflejan observación real;
  `Ctrl+Alt+X` no se sincroniza desde Ajustes; detección de conflictos más débil
  que el registro) y **5 menores** (contrato muerto, «Salir» del panel,
  `stop` sin límite, teclas grabables-no-registrables y errores de desregistro
  descartados).
- Nada de esto se validó físicamente: la entrega de teclas sigue siendo manual.

## Verificado correcto

- **Parseo y canonicalización** (`src/hotkeys.rs:346-399`): una sola tecla
  final, al menos `Ctrl` o `Alt`, sin modificadores repetidos tras traducir
  sinónimos ES/EN, sin partes vacías; el orden de modificadores se normaliza
  (`ctrl+alt+shift+super`). Cubierto por las pruebas 3-11
  (`src/hotkeys.rs:1418-1519`).
- **`Ctrl+S` reservado**: `validate_global` lo rechaza en cualquier campo
  (`src/hotkeys.rs:423-429`) y se aplica en `hotkey_route`
  (`src/ui.rs:255-267`), `retry_shortcuts` (`src/ui.rs:1230`),
  `reregister_hotkeys` (`src/ui.rs:3086-3090`) y el plan
  (`src/hotkeys.rs:846-848`). Las pruebas lo comprueban campo a campo
  (`src/hotkeys.rs:1712-1728`, `src/ui.rs:4901-4910`).
- **Host de hilo para Impr Pant**: `needs_thread_hotkey` decide solo con
  modificadores y tecla (`src/hotkey_host.rs:154-156`), `host_kind` lo hace
  explícito (`:160-166`), el hilo registra con `hwnd = NULL`
  (`:284-333`), `spawn` bloquea hasta el resultado real (`:225-248`) y `stop`
  es idempotente con `Drop` (`:256-277`).
- **Identificación de `WM_HOTKEY`**: id fijo `0x484B` dentro del rango que exige
  `hWnd = NULL` (`src/hotkey_host.rs:67-71`), una cola y un registro por hilo,
  `classify_message` compara `wParam` (`:88-95`) y las pruebas cubren id ajeno
  y otro mensaje (`:520-560`).
- **Plan y reversión**: se libera toda ranura que cambia antes del primer
  `Register` (`src/hotkeys.rs:865-891`), se rechazan índices repetidos/fuera de
  rango, destinos duplicados y `Ctrl+S` (`:829-863`), y ante fallo se suelta lo
  nuevo, se restaura lo anterior y se informa `restored`
  (`:923-957`). Pruebas de permutación, fallo y restauración fallida
  (`:1786-1954`).
- **Ninguna prueba registra teclas reales**: los hosts de prueba no llaman a
  `RegisterHotKey` (`src/hotkey_host.rs:563-656`) y las pruebas de `ui.rs` usan
  cierres inyectados (`src/ui.rs:4786-4838`).

## Hallazgos

### 1 · media · Comprobado · La verificación de entrega de Impr Pant la satisface cualquier atajo de captura

- **Dónde:** `src/ui.rs:218-221` (`shortcut_handler(Replace)` llama a
  `note_printscreen_delivery`), `src/ui.rs:1985-2008` (arma la espera de 15 s),
  `src/ui.rs:2011-2018` (la marca), `src/ui.rs:1262-1265` (la alternativa
  `Ctrl+Alt+X` usa el mismo handler).
- **Evidencia:** el handler no recibe qué chord disparó. Tras cambiar el ajuste
  de Impr Pant se arma una espera y se anuncia «Pulsa Impr Pant»; pulsar el atajo
  de captura configurado (p. ej. `Ctrl+F9`) o la alternativa `Ctrl+Alt+X` ejecuta
  `Replace` y marca «Entrega de Impr Pant verificada». Al revés, si Impr Pant
  está asignado a otro campo (Añadir/Sesión/Guardar), pulsarlo no verifica nada
  y salta el aviso de timeout. La prueba
  `shortcut_status_separates_registration_from_delivery`
  (`src/ui.rs:5038-5055`) no cubre este cruce.
- **Propuesta:** pasar al handler el chord (o un `CaptureSource::{PrintScreen,
  Alternate, Other}`) y llamar a `note_printscreen_delivery` solo cuando el
  disparo sea Impr Pant; prueba pura con los tres orígenes.

### 2 · media · Comprobado · Los estados de entrega no reflejan la entrega observada

- **Dónde:** `src/ui.rs:649-662` (`shortcut_reports`), `src/hotkeys.rs:563-587`
  (`DeliveryState`), `src/hotkeys.rs:597-605` (`printscreen_delivery`),
  `src/hotkeys.rs:665-668,690-696` (recuento de `Verified`).
- **Evidencia:** `DeliveryState::Verified` no lo produce ningún camino de
  producción; solo aparece en una prueba (`src/hotkeys.rs:1993`).
  `note_printscreen_delivery` escribe `printscreen_notice`, que
  `shortcut_reports` no lee. `Blocked` se deriva de `needs_fix` (valor del
  registro de Windows), no de una entrega observada, e ignora
  `printscreen_policy_blocked()` (`src/ui.rs:1916-1918`, usado solo para texto).
  Además, `shortcut_reports` aplica la entrega de Impr Pant siempre a la ranura
  0 (`src/ui.rs:654`), aunque Impr Pant esté asignado a otro campo.
  PS-DISPATCH-01 (`docs/swarm/reports/PS-DISPATCH-01.md:20-22,31-33`) midió 5
  `WM_HOTKEY` con el host vivo: si `needs_fix` era cierto en esa instancia,
  «Blocked» era falso; el informe no publica ese valor, así que no se puede
  confirmar.
- **Propuesta:** derivar la entrega de la observación (marcar `Verified` al
  disparar Impr Pant y caducarla al re-registrar), indexar por chord y no por
  ranura, y usar `Unverified` en vez de `Blocked` salvo que haya una observación
  o la política impida el registro.

### 3 · media · Comprobado · `Ctrl+Alt+X` no se sincroniza desde la ruta de Ajustes

- **Dónde:** `src/ui.rs:1240-1275` (`sync_alternate_capture`), llamadas en
  `src/ui.rs:1233,1952,1964`; ruta de Ajustes en `src/ui.rs:3220` y
  `src/ui.rs:3253-3264`.
- **Evidencia:** cambiar el atajo de captura desde Ajustes re-registra la ranura
  0 con `reregister_hotkeys`, pero no reevalúa la alternativa. Si `Ctrl+Alt+X`
  estaba registrada (Impr Pant retenido), sigue capturando aunque el atajo de
  captura ya no sea Impr Pant, y ese registro oculto hace fallar la asignación
  de `Ctrl+Alt+X` a cualquier campo. `settings_view` afirma que debe seguir
  asignable (`src/settings_view.rs:2980-2983`) y
  `use_alternate_capture_shortcut` sí la libera porque pasa por
  `reregister_all_shortcuts` (`src/ui.rs:2301`). La misma ruta tampoco
  actualiza el estado publicado en Ajustes: `sync` no toca `status`
  (`src/settings.rs:914-920`) y las filas leen `hotkey_status_value(&self.status)`
  (`src/settings.rs:992-994,1094-1096`).
- **Propuesta:** incluir la alternativa en el mismo plan o llamar a
  `sync_alternate_capture` y `sync_settings_status` tras aplicar/revertir en
  `settings_callback`; prueba con el atajo de captura cambiado desde Ajustes.

### 4 · media · Comprobado · La detección interna de conflictos normaliza menos que el registro real

- **Dónde:** `src/preferences.rs:580-610` (`find_conflicts`/`normalize_hotkey`),
  `src/hotkeys.rs:769-771` (`chord_key`), `src/hotkeys.rs:851-863` (duplicados
  del plan), `src/hotkeys.rs:346-399` (canonicalización real),
  `src/settings.rs:1738-1747` (aviso) y `src/ui.rs:2294`.
- **Evidencia:** `normalize_hotkey` solo recorta y pasa a minúsculas: «Impr
  Pant» y «printscreen», o «Ctrl+Mayús+S» y «shift+ctrl+s», no se detectan como
  conflicto. `plan_reregistration` traduce ES/EN (sí ve el primer par) pero no
  ordena modificadores (no ve el segundo; `parse` sí lo haría porque ordena).
  Resultado: Ajustes puede no avisar y el cambio se rechaza después al
  registrar (`DuplicateTarget` o conflicto de Windows), con reversión.
- **Propuesta:** un único `chord_key` compartido que canonicalice con
  `hotkeys::parse` (o al menos traduzca y ordene), usado por `find_conflicts`,
  el plan y el aviso; pruebas de alias y de orden de modificadores.

### 5 · baja · Comprobado · El contrato documentado de `hotkeys.rs` no lo usa producción

- **Dónde:** `src/hotkeys.rs:22-31` (contrato), `src/hotkeys.rs:465-474`
  (`registration_spec_for`), `src/hotkeys.rs:995-998` (`on_trigger`).
- **Evidencia:** ninguno se llama fuera de `src/hotkeys.rs`: solo definiciones y
  pruebas (`src/hotkeys.rs:1396,1528-1544`). `ui.rs` registra con
  `hotkey_route` (`src/ui.rs:255-267`) y el handler de guardado llama a
  `s.save(tx)` (`src/ui.rs:224`); la clasificación por número de capturas vive
  en `State::save` (`src/ui.rs:2785-2790`). REV-10 ya lo anotó y sigue igual.
- **Propuesta:** o se usa `registration_spec_for`/`on_trigger` en la ruta real,
  o se retira el contrato y se documenta la ruta de `hotkey_route`; así las
  pruebas de `hotkeys.rs` dejan de dar cobertura aparente.

### 6 · baja · Comprobado · «Salir» del panel no pasa por `State::quit`

- **Dónde:** `src/view.rs:220-228` (`tx.quit()`), `src/ui.rs:1833-1841`
  (`State::quit` con `release_all`), `src/ui.rs:1756-1765` (`Effect::Exit`),
  `src/ui.rs:3856` (la bandeja sí usa `s.quit()`).
- **Evidencia:** el botón del panel pide el cierre al runtime directamente; las
  ranuras de ventana y los hosts de hilo no se liberan explícitamente. El
  comentario de `State::quit` (`src/ui.rs:1830-1832`) y HK-02
  (`docs/swarm/reports/HK-02-thread-hotkey-wiring.md:43`) dicen que el cierre
  normal debe romper el ciclo `AppHandle`↔host. Al salir el proceso, Windows
  libera los atajos y el `Drop` de `ThreadHotkey` para el hilo, así que el
  impacto visible es una sospecha, no un fallo medido.
- **Propuesta:** `|s: &mut State, _| s.quit()` en el botón del panel (o un
  `on_exit` del runtime que llame a `release_all`).

### 7 · baja · Sospecha · `stop` puede quedarse esperando en `join` sin límite

- **Dónde:** `src/hotkey_host.rs:256-270`.
- **Evidencia:** se reintenta `PostThreadMessageW(WM_QUIT)` 50 veces con 1 ms y
  después `handle.join()` sin timeout. Si el posteo falla de forma persistente
  (cuota, hilo sin cola por un fallo raro) y el hilo sigue vivo en
  `GetMessageW`, el cierre de la app o el re-registro se queda esperando para
  siempre. Los hosts de prueba crean la cola con `PeekMessageW` antes de
  publicar el id (`src/hotkey_host.rs:588-595`); el host real confía en que
  `RegisterHotKey` la haya creado.
- **Propuesta:** crear la cola explícitamente antes de publicar el id y, si el
  posteo falla, no hacer `join` indefinido (marcar error y dejar que el hilo
  termine por desregistro/fin de proceso), o documentar por qué el posteo no
  puede fallar con la cola viva.

### 8 · baja · Comprobado · El grabador emite teclas que luego se rechazan

- **Dónde:** `src/settings.rs:1760-1813` (`chord_spec_from_event` →
  `chord.to_string()`), `src/hotkeys.rs:225-256` (`translate_part`),
  `src/hotkeys.rs:301-319` (`canonical_key`), `src/ui.rs:3086-3090`
  (validación del re-registro).
- **Evidencia:** la coma y el `+` se serializan como `comma`/`plus` (Rune,
  `crates/rune/src/input/chord_label.rs:40-45`), y `hotkeys::parse` no reconoce
  esos nombres (solo símbolos de un carácter o `NAMED_KEYS`). También
  `modechange`, `groupnext`, `browserback`/`browserforward`
  (`src/settings.rs:1788-1794`) quedan fuera. El usuario los graba, Ajustes los
  aplica optimistamente y el registro los rechaza y revierte. `Ctrl+S` es el
  caso intencional de la misma forma: reservado, pero sin aviso hasta el
  rechazo.
- **Propuesta:** añadir los alias de Rune (`comma`, `plus`, `equal`,
  `semicolon`, …) a `translate_part`/`canonical_key`, o validar con
  `parse_hotkey` antes de emitir el `SetHotkey`.

### 9 · baja · Comprobado · `release` pierde el id si `unregister_shortcut` falla

- **Dónde:** `src/ui.rs:414-423`.
- **Evidencia:** `self.window[index].take()` seguido de
  `let _ = handle.unregister_shortcut(id)`. Ante error, el id ya no se
  conserva: el atajo sigue registrado en Windows sin dueño que lo suelte hasta
  el cierre del proceso; después puede impedir registrar otro chord y
  `sync_registrations_from_live` puede anunciar `Accepted` para el nuevo. No
  hay prueba de este camino porque requiere un fallo real de
  `UnregisterHotKey`.
- **Propuesta:** si el desregistro falla, conservar el id (o reintentar/avisar)
  en lugar de descartarlo; prueba con un `release` inyectado que falle.

## Pruebas

Cobertura existente (leída, no ejecutada):

- `src/hotkey_host.rs:339-561`: parseo de formas guardadas/canónicas, decisión
  de host, parada idempotente y `Drop`, clasificación de mensajes y un
  `WM_HOTKEY` propio dispara exactamente una vez. Los hosts de prueba son
  hilos reales con cola, **sin** `RegisterHotKey`.
- `src/hotkeys.rs:1360-2023`: parseo, reserva de `Ctrl+S`, plan/permutación/
  reversión/restauración fallida, cabecera y entrega de Impr Pant.
- `src/ui.rs:4786-4838,4901-4940,5020-5100`: `register_missing` y estado,
  reserva de `Ctrl+S` en la ruta, alternativa solo cuando hace falta,
  separación registro/entrega, selección de host y parada al soltar la ranura.

Huecos:

- Ninguna prueba cubre que la nota de entrega solo se marque con Impr Pant.
- Ninguna prueba cubre el ciclo de vida de la alternativa al cambiar el atajo
  desde Ajustes (`settings_callback` necesita un `AppHandle` real).
- `find_conflicts` y `plan_reregistration` no se comparan entre sí.
- No hay prueba del fallo de `unregister_shortcut` ni del host que muere solo.
- `Chord::parse` y `hotkeys::parse` no se comprueban contra las salidas reales
  del grabador.

## Límites

Sin ejecución de `cargo`, build ni tests; sin app viva; sin registro real de
Windows ni preferencias reales; sin entrega física de teclas. Los hallazgos son
de lectura estática sobre este checkout y la fuente de Rune fijada en
`Cargo.toml`. Que una tecla llegue o no a Capturador sigue siendo validación
manual.

## Validación manual pendiente

1. Con Recortes activo y desactivado, pulsar Impr Pant y comprobar que el
   diagnóstico y el panel coinciden con el estado de entrega mostrado.
2. Cambiar el atajo de captura en Ajustes y verificar que `Ctrl+Alt+X` deja de
   capturar y que luego se puede asignar a cualquier campo.
3. Tras cambiar el ajuste de Impr Pant, pulsar `Ctrl+F9` (u otro atajo de
   captura) durante la espera de 15 s: no debe marcar «Entrega de Impr Pant
   verificada».
4. Grabar `Ctrl+,`, `Ctrl++`, `Ctrl+Espacio` y una tecla de navegador: ver qué
   acepta el grabador y qué rechaza el registro.
5. «Salir» desde el panel y desde la bandeja: comprobar que el proceso y el hilo
   `hotkey-host` terminan en ambos casos.
