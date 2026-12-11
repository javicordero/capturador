# FULL-17 · Impr Pant

- **Proyecto:** Capturador (Rust 2024, Windows, GUI Rune).
- **Alcance:** `src/printscreen.rs`, `src/printscreen_setup.rs`, los handlers de
  `src/ui.rs`, `packaging/capturador.iss` y `docs/ajustes.md`. Como apoyo se han
  leído `src/preferences.rs`, `src/settings.rs`, `src/settings_view.rs`,
  `src/panel_view.rs`, `src/hotkeys.rs`, `src/i18n.rs`, `src/main.rs`,
  `src/platform.rs`, `packaging/impr-pant-guia.txt`, `packaging/README.md`,
  `docs/instalador.md`, `docs/pruebas.md` y `docs/fase-1.md`.
- **Método:** revisión de solo lectura. No se ejecutó `cargo`, ni pruebas, ni la
  app; no se accedió al registro. Las pruebas citadas se han leído, no
  ejecutado. Ningún archivo fuera de este informe se modificó.
- **Foco:** lectura/escritura, `Previous` exacto, `StartupGate`, verificación,
  auto-ajuste al arrancar, respaldo que puede sobreescribirse, reversión (ya no
  en la app), política de equipo y aislamiento de las pruebas.

## Resumen

| ID | Severidad | Tipo | Tema |
|---|---|---|---|
| PS17-01 | Alta | Comprobado | Cualquier guardado de Ajustes pisa el respaldo de Impr Pant en disco y en memoria |
| PS17-02 | Alta | Comprobado | El instalador escribe el ajuste de Windows aunque se desmarque la casilla |
| PS17-03 | Alta | Comprobado | Con política bloqueante, el auto-arreglo deja sin registrar el reemplazo Ctrl+Alt+X y sin consejo útil |
| PS17-04 | Media | Comprobado | El auto-arreglo escribe aunque Impr Pant no sea el atajo de captura; la comprobación de entrega entonces falla siempre |
| PS17-05 | Media | Comprobado | La comprobación de entrega puede darse por buena con Ctrl+Alt+X y un temporizador viejo consume el plazo nuevo |
| PS17-06 | Media | Comprobado | El respaldo existente se sobrescribe al aplicar y se borra si la escritura falla; la reversión no comprueba a quién pertenece el valor actual |
| PS17-07 | Media | Comprobado | El aviso de «no se guardó el valor previo» se pierde al sobrescribirse con el aviso de cambio |
| PS17-08 | Media | Comprobado | `uninsdeletevalue` borra el valor previo al desinstalar (no lo restaura) y el respaldo de la app nunca cubre lo que escribió el instalador |
| PS17-09 | Media | Comprobado | La documentación y la guía de instalación afirman que ni el instalador ni la app leen/escriben el ajuste; ambos lo hacen |
| PS17-10 | Media | Comprobado | El aviso de arranque remite a «Ajustes → Revertir ajuste de Impr Pant», que ya no existe; la reversión queda cableada pero inalcanzable |
| PS17-11 | Baja | Comprobado | Las pruebas de `printscreen.rs` escriben en HKCU real (clave temporal propia) y leen el ajuste real, pese a «todos los tests son puros» |
| PS17-12 | Baja | Sospecha | La política ausente (o con valor distinto de 0/1) se asume reasignable sin medición; el estado de entrega no la tiene en cuenta |
| PS17-13 | Baja | Comprobado | Código y campos muertos tras retirar la tarjeta de Impr Pant de Ajustes |

## Hallazgos

### PS17-01 · Alta · Comprobado · Un guardado de Ajustes pisa el respaldo de Impr Pant

- **Ubicación:** `src/ui.rs:1931-1941` (`save_preferences`),
  `src/ui.rs:3809-3817` (creación de la copia compartida),
  `src/ui.rs:3202-3226` (guardado desde Ajustes),
  `src/ui.rs:3257-3259` (el panel adopta la copia de Ajustes),
  `src/preferences.rs:780-805` y `:1024-1045` (se reescriben todas las claves
  conocidas, incluidas las de Impr Pant).
- **Evidencia:** el panel guarda `self.preferences` (`ui.rs:1935`) y solo empuja
  el resultado a la ventana de Ajustes (`s.sync(prefs)`, `ui.rs:1936-1939`); no
  actualiza `shared_preferences`, que se creó al arrancar como
  `loaded.clone()` (`ui.rs:3809`). El callback de Ajustes bloquea esa copia
  compartida, aplica la acción y guarda `updated` (`ui.rs:3202-3225`). Como
  `preferences::save` funde todas las claves conocidas, un guardado posterior
  escribe el trío de Impr Pant que tenga la copia vieja (normalmente inactivo) y
  borra de disco el respaldo que el arranque acababa de guardar. Después el
  panel recibe esa misma copia (`ui.rs:3258-3259`), así que el respaldo también
  desaparece de memoria. Basta con que el arranque aplique el ajuste y el
  usuario cambie cualquier opción en Ajustes.
- **Propuesta:** una única fuente de verdad para `Preferences` (o sincronizar
  `shared_preferences` tras cada escritura del panel, como se hizo con la
  carpeta de autoguardado en REV-04). Añadir una prueba de regresión: arranque
  con respaldo → acción de Ajustes → el respaldo sigue en el JSON y en memoria.

### PS17-02 · Alta · Comprobado · El instalador escribe el ajuste aunque se desmarque la casilla

- **Ubicación:** `packaging/capturador.iss:98` (tarea `printscreen`, marcada por
  defecto), `:125-131` (`[Registry]` sin `Tasks:`), `:120` (la guía sí está
  condicionada a la tarea), `:155` (la propia página dice que desmarcar evita
  tocar Windows), `:167-172` (`ShouldSkipPage`).
- **Evidencia:** en Inno Setup una entrada de `[Registry]` sin parámetro `Tasks`
  se procesa siempre. La entrada escribe
  `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0` con
  `uninsdeletevalue`, también si el usuario desmarca la casilla en la página de
  tareas o instala con `/SILENT` (donde no se muestra nada). La página de
  explicación, en cambio, solo se salta con `ShouldSkipPage` y la guía solo se
  lanza con `Tasks: printscreen`: el desmarque no evita la escritura, que es lo
  que la página promete («si no quieres tocar la configuración de Windows,
  vuelve atrás y desmarca la casilla»).
- **Propuesta:** añadir `Tasks: printscreen` a la entrada de `[Registry]` (y
  decidir explícitamente qué debe pasar en `/SILENT`), o quitar la entrada y
  dejar el cambio en la guía/app. Si se mantiene, que la página y la guía digan
  exactamente qué se escribe y cuándo.

### PS17-03 · Alta · Comprobado · Con política bloqueante, el auto-arreglo quita el reemplazo Ctrl+Alt+X

- **Ubicación:** `src/ui.rs:2027-2067` (`enqueue_printscreen_startup`),
  `src/printscreen.rs:550-573` (`apply_startup` no consulta la política),
  `src/ui.rs:2077-2108` (tras escribir se refresca y se reregistra),
  `src/ui.rs:272-274` (`alternate_capture_wanted` solo mira `needs_fix`),
  `src/ui.rs:1240-1275` (`sync_alternate_capture`),
  `src/panel_view.rs:294-302` y `:333-356` (banda solo si `needs_fix`; fix
  deshabilitado si hay política), `src/panel_view.rs:411-426` («Por qué» abre
  Ajustes), `docs/ajustes.md:146-152` (promete Ctrl+Alt+X).
- **Evidencia:** al arrancar se escribe `0` aunque
  `MakePrintScreenKeyYieldable = 0`. Tras la escritura, `needs_fix` pasa a
  `false`; `sync_alternate_capture` (llamado por `reregister_all_shortcuts`,
  `ui.rs:1952,1964`) desregistra Ctrl+Alt+X si estaba registrado y no lo vuelve
  a registrar nunca, porque la condición no incluye la política. En un equipo
  bloqueado, además, la banda desaparece (solo se pinta con `needs_fix`), y
  «Por qué» lleva a Ajustes, donde la tarjeta de Impr Pant ya no existe
  (`settings_view.rs:2956-2965`). El usuario queda con Impr Pant retenida por
  Windows y sin el reemplazo que la documentación promete.
- **Propuesta:** no escribir el ajuste de usuario cuando la política bloquea
  (no sirve de nada y crea respaldo); mantener registrado Ctrl+Alt+X mientras
  la tecla no sea entregable (`needs_fix || policy_blocked`) y mostrar el
  consejo de la alternativa en la banda o en un texto de i18n accesible.

### PS17-04 · Media · Comprobado · El auto-arreglo escribe aunque Impr Pant no sea el atajo de captura

- **Ubicación:** `src/ui.rs:2027-2067` (no consulta
  `preferences.hotkeys.capture`), `src/printscreen.rs:550-573`,
  `src/ui.rs:1985-2007` (pide pulsar Impr Pant), `src/ui.rs:272-274`.
- **Evidencia:** el justificado documentado («Recortes intercepta Impr Pant
  antes que cualquier aplicación, así que el atajo de captura no recibiría la
  tecla», `docs/ajustes.md:128-135`) solo aplica si el atajo de captura es
  Impr Pant. Si el usuario configuró F9, Ctrl+Alt+X u otra combinación, el
  arranque cambia igualmente un ajuste global de Windows sin necesidad. Peor:
  tras aplicar, se arma la comprobación de entrega pidiendo pulsar Impr Pant;
  con un atajo de captura distinto, ese gesto no dispara el handler y el aviso
  concluye siempre «Impr Pant no llegó en 15 s» (`ui.rs:1999`), sugiriendo
  revertir un cambio que sí se aplicó.
- **Propuesta:** ejecutar el auto-arreglo solo cuando la ruta del atajo de
  captura sea la de Impr Pant sin modificadores (`hotkey_route(capture) ==
  Thread`), o eliminar el auto-arreglo; armar la comprobación de entrega solo
  para la tecla que de verdad se registró.

### PS17-05 · Media · Comprobado · La comprobación de entrega mide de más y de menos

- **Ubicación:** `src/ui.rs:1985-2007` (`await_printscreen_delivery`),
  `src/ui.rs:2010-2018` (`note_printscreen_delivery`),
  `src/ui.rs:217-219` (cualquier `Replace` la marca),
  `src/ui.rs:1262-1265` (Ctrl+Alt+X se registra con el mismo handler).
- **Evidencia:** (a) el plazo es un único `Option<Instant>` (`ui.rs:1990`) y el
  hilo duerme 15 s (`:1993-2004`): si en esos 15 s hay otra escritura (por
  ejemplo, aplicar → revertir → volver a aplicar), el hilo viejo hace `take()`
  del plazo nuevo y anuncia un fallo antes de tiempo (`:1998`). (b) Pulsar
  Ctrl+Alt+X dispara el mismo `ShortcutAction::Replace`, así que se anuncia
  «Entrega de Impr Pant verificada» sin haber medido Impr Pant. (c) Si falla
  `thread::spawn`, el plazo queda armado y el texto «Pulsa Impr Pant ahora…»
  permanece (`:2005-2007`).
- **Propuesta:** asociar el plazo a una generación o al atajo concreto y
  marcarlo solo cuando llegue esa tecla (no el reemplazo); limpiar plazo y
  texto si no se pudo crear el hilo.

### PS17-06 · Media · Comprobado · El respaldo se sobrescribe y la reversión no comprueba el valor actual

- **Ubicación:** `src/ui.rs:1969-1977` (`remember_printscreen_previous`),
  `:2105` (arranque), `:2190` (aplicación manual), `:2212-2219` (borra el
  respaldo si falla la escritura), `:2249` y `src/printscreen.rs:210-212,701-706`
  (`restore` escribe el `Previous` guardado sin mirar el valor actual).
- **Evidencia:** no se comprueba si `printscreen_backup_active` ya era `true`
  antes de sustituir el trío. Escenario que la propia documentación provoca:
  arranque 1 guarda `Previous::Missing` (o `Value(7)`); el usuario vuelve a
  activar Recortes en Windows (`docs/ajustes.md:137-140`); arranque 2 ve `1` y
  sobrescribe el respaldo con `Value(1)`. Una reversión posterior escribiría
  `1` en lugar de borrar o de restaurar `7`. Además, si `disable_keeping_previous`
  falla al escribir, se borra un respaldo anterior válido (`:2213-2215`), y
  `restore` no distingue si el `0` actual lo puso la app o el usuario: puede
  deshacer una elección ajena hecha después.
- **Propuesta:** si hay respaldo activo, conservarlo (o rechazar la nueva
  aplicación) en vez de sobrescribirlo; no borrarlo ante un fallo de escritura;
  antes de restaurar, comprobar que el valor actual sigue siendo el que escribió
  la app (o pedir confirmación explícita).

### PS17-07 · Media · Comprobado · Se pierde el aviso de fallo al guardar el respaldo

- **Ubicación:** `src/ui.rs:2190-2206`.
- **Evidencia:** si `save_preferences` falla tras escribir `0`, se asigna el
  aviso «El ajuste se escribió, pero no se guardó el valor previo… La reversión
  sigue disponible en esta sesión» (`:2191-2195`), pero justo después
  `self.printscreen_notice = printscreen_change_notice(...)` (`:2202`) lo
  sobrescribe. El usuario nunca llega a verlo y el respaldo solo existe en
  memoria. En el camino de arranque, en cambio, el error sí se concatena
  (`:2134-2138`).
- **Propuesta:** componer los mensajes como en `finish_printscreen_startup` en
  lugar de reasignar, y probar el caso de guardado fallido.

### PS17-08 · Media · Comprobado · Desinstalar borra el valor previo y el respaldo de la app no lo cubre

- **Ubicación:** `packaging/capturador.iss:125-131` (`uninsdeletevalue`, y el
  comentario `:130` «la reversión exacta vive en la app»),
  `src/printscreen.rs:515-524` (`StartupGate` no escribe si ya vale `0`),
  `packaging/impr-pant-guia.txt:28` («Desinstalar no cambia el interruptor»).
- **Evidencia:** `uninsdeletevalue` elimina el valor al desinstalar, exista
  antes o no; Inno no guarda ni restaura su contenido anterior. Si el usuario
  tenía `0` antes de instalar (Impr Pant para las apps), tras desinstalar queda
  el valor por defecto y Recortes vuelve a quedarse la tecla. Además, como el
  instalador escribe `0` antes del primer arranque, el arranque ve `0` y no
  captura respaldo: la afirmación de que «la reversión exacta vive en la app»
  no se cumple para el cambio del instalador, y la reversión de la app ya no
  está expuesta (PS17-10).
- **Propuesta:** no usar `uninsdeletevalue`; si el instalador escribe el
  valor, que guarde el anterior en una clave propia y lo restaure al
  desinstalar (o que no lo escriba y lo haga la guía/app). Corregir el
  comentario y la guía.

### PS17-09 · Media · Comprobado · La documentación dice que nadie lee ni escribe el ajuste; ambos lo hacen

- **Ubicación:** `src/printscreen_setup.rs:5-6,11,25-29` (la app «no puede
  cambiarla ni comprobarla», «no lo lee ni lo escribe»),
  `src/printscreen.rs:181-224` (lee y escribe HKCU), `src/ui.rs:2027-2067`
  (lo aplica al arrancar), `packaging/impr-pant-guia.txt:8` («El instalador no
  cambia preferencias de Windows») frente a `packaging/capturador.iss:131`,
  `packaging/README.md:143-146,157-158,183-186,205-206`,
  `docs/instalador.md:162-165,210-216,307-315` (dice que no hay `[Registry]` y
  que no se escribe ni al instalar ni al desinstalar),
  `docs/fase-1.md:37,39` (no se aplica en el primer arranque ni en posteriores).
- **Evidencia:** el `.iss` actual tiene `[Registry]` y escribe el valor; la app
  lo lee al abrir el panel y lo reescribe al arrancar si no es `0`. Solo la guía
  `--setup-printscreen` es inocua, pero su texto afirma algo falso del
  producto. La contradicción es textual y comprobable archivo a archivo.
- **Propuesta:** decidir el comportamiento definitivo y alinear todos los
  textos: si se mantiene la escritura automática, `impr-pant-guia.txt`,
  `packaging/README.md`, `docs/instalador.md`, `docs/fase-1.md` y los diálogos
  de `printscreen_setup` deben explicarlo y decir cómo revertirlo; si se
  quiere el consentimiento del instalador, quitar la escritura automática.

### PS17-10 · Media · Comprobado · La reversión sigue cableada pero ya no existe en la interfaz

- **Ubicación:** `src/ui.rs:2119-2128` (aviso «Deshacer: Ajustes → “Revertir
  ajuste de Impr Pant”»), `src/settings_view.rs:2956-2965` (tarjeta retirada;
  acciones declaradas `HOST_ONLY`), `src/settings.rs:829-838` y
  `src/ui.rs:3175-3177` (handlers vivos), `src/ui.rs:748`
  (`printscreen_can_revert`), `docs/ajustes.md:137-140` («El control manual ya
  no está en Ajustes»), `packaging/capturador.iss:153` (la guía aún remite a
  Ajustes), `docs/pruebas.md:287,297-303,339-358,359-363` (pasos que pulsan
  controles retirados).
- **Evidencia:** ninguna fila de la vista emite `RevertPrintScreen`; solo lo
  hacen pruebas. El camino de código de reversión y el respaldo existen para un
  botón que no se pinta. El aviso del arranque (visible si la verificación no
  confirma) manda al usuario a un control inexistente.
- **Propuesta:** o se vuelve a exponer la reversión (con el respaldo ya
  corregido), o se elimina todo el camino muerto y se cambian el aviso, la guía
  del instalador y `docs/pruebas.md` para remitir a Configuración de Windows.

### PS17-11 · Baja · Comprobado · Las pruebas escriben en HKCU real, pese a «todos los tests son puros»

- **Ubicación:** `src/printscreen.rs:16-17` (afirmación), `:1035-1078`
  (`TempKey` crea y borra `HKCU\Software\Capturador-Test\...`), `:1081-1119`
  (`RegCreateKeyExW`/`RegDeleteKeyW`/`RegDeleteTreeW`), `:1206-1220` (lee el
  ajuste real antes y después).
- **Evidencia:** las pruebas de escritura usan una clave temporal propia, no el
  ajuste de Impr Pant: eso es correcto y está documentado. Pero no son «puras»:
  crean y borran claves en HKCU real, y una prueba lee
  `PrintScreenKeyForSnippingEnabled` real (solo lectura). En una cuenta sin
  permiso de escritura en HKCU, o con restos de una ejecución abortada, el
  resultado depende del entorno. Las pruebas de `ui.rs` no escriben registro
  (la de arranque sin ventana sale antes de decidir, `ui.rs:4995-5003`) y las de
  `preferences.rs` usan directorios temporales.
- **Propuesta:** reformular el doc («no tocan el ajuste real; usan una clave
  temporal en HKCU») y, si se quiere aislamiento estricto, marcar las pruebas de
  registro `#[ignore]` u opt-in por variable de entorno, con raíz única por
  proceso y limpieza garantizada; evitar leer el ajuste real.

### PS17-12 · Baja · Sospecha · La ausencia de política se asume reasignable y la entrega la ignora

- **Ubicación:** `src/printscreen.rs:172-178` (`classify_policy`: ausente o
  cualquier valor distinto de 0 → `Yieldable`), `:592-605`
  (`printscreen_delivery` solo recibe `needs_fix`), `src/ui.rs:654-655,1916-1918`.
- **Evidencia:** no se mide el comportamiento efectivo con la política
  ausente; se asume que Windows deja interceptar. Un `2` u otro valor se trata
  como reasignable. Además, con la política en `0` la fila de atajos atribuye la
  falta de entrega a «Recortes de Windows» o la deja «sin verificar», cuando se
  sabe que Windows retiene la tecla por política. El consejo de la banda sí
  muestra el bloqueo, pero el estado de entrega no.
- **Propuesta:** documentar la suposición y pasarla al estado de entrega
  (`printscreen_delivery(needs_fix, policy_blocked)`) para que el texto
  atribuya el bloqueo correctamente.

### PS17-13 · Baja · Comprobado · Código y campos muertos tras retirar la tarjeta de Ajustes

- **Ubicación:** `src/settings.rs:416-455` (`PrintScreenPhase`,
  `PrintScreenConfirm`), `:653-690` (`printscreen_phase`,
  `printscreen_requires_signout`), `src/preferences.rs:515-522`
  (`record_printscreen_change`), `src/ui.rs:3171-3181`.
- **Evidencia:** `PrintScreenPhase` y `printscreen_requires_signout` solo se
  usan en pruebas de `settings.rs`; `record_printscreen_change` no tiene
  llamadores en la app (las fechas y `last_change` nunca se actualizan);
  `UseCapturadorForPrintScreen`/`RevertPrintScreen` se despachan pero ninguna
  fila los emite. La UI ya no muestra esa información, así que el estado se
  mantiene sin consumidor.
- **Propuesta:** eliminar lo retirado o volver a cablearlo; mientras exista,
  que las pruebas no den por vivo un flujo que ningún control alcanza.

### Detalles menores

- `src/ui.rs:2178`: el texto del diálogo lleva largas secuencias de espacios
  dentro de la ruta (`Keyboard\                 PrintScreen...`); en un
  cuadro nativo se ven como huecos. Es cosmético.
- `src/printscreen.rs:515-524`: una lectura fallida cierra `StartupGate` para
  toda la ejecución; es lo documentado, pero un fallo transitorio no se
  reintenta. Decisión consciente, no defecto.
- `src/printscreen.rs:566-568`: hay doble lectura (decisión y captura del
  previo) sin transacción; si el valor cambia entre ambas, el respaldo puede no
  corresponder a la decisión. Ventana pequeña, inherente al registro.
- `src/printscreen.rs:204`: `disable()` no tiene llamadores; la ruta real usa
  `disable_keeping_previous`.

## Cobertura de los puntos pedidos

- **Auto-ajuste al arrancar:** correcto en lo esencial (una vez por ejecución,
  solo si no vale `0`, guarda el previo, relee y no anuncia éxito sin
  verificar). Problemas: PS17-03, PS17-04, PS17-06, PS17-07.
- **Respaldo que puede sobreescribirse:** confirmado en PS17-01 (guardado de
  Ajustes) y PS17-06 (nueva aplicación/error), con PS17-08 para el instalador.
- **Reversión (ya no en la app):** la tarjeta ya no está, pero quedan el camino
  de código, el aviso que la menciona y documentación que la usa: PS17-10.
- **Política de equipo:** nunca se escribe (bien); se lee en HKLM y bloquea el
  botón, pero el arranque la ignora y el reemplazo se pierde: PS17-03 y
  PS17-12.
- **Previous exacto:** el motor distingue ausente/0/1/otro y lo prueba en clave
  temporal (bien); se rompe por sobrescritura (PS17-06) y por el instalador
  (PS17-08).
- **Nada escribe en claves reales durante pruebas:** `ui.rs` no escribe;
  `printscreen.rs` escribe solo en `HKCU\Software\Capturador-Test` (no en el
  ajuste real) y lo limpia; lee el ajuste real. Matiz en PS17-11.

## Lo que está bien

- `read_outcome` (`printscreen.rs:610-622`) no confunde «acceso denegado» con
  «valor ausente»; `Missing` solo se afirma con `ERROR_FILE_NOT_FOUND`/
  `ERROR_PATH_NOT_FOUND`.
- La escritura se verifica con relectura antes de anunciar nada
  (`printscreen.rs:456-480`, `ui.rs:2196-2206`) y la reversión se verifica
  contra el valor exacto esperado (`ui.rs:2942-2955`).
- `StartupGate` es puro, de una sola decisión y respeta una reversión explícita
  (`printscreen.rs:492-537`), con pruebas de las variantes.
- La política de equipo solo se lee; nunca hay una escritura en HKLM.
- El diálogo de escritura manual exige la acción por defecto y el cierre no
  escribe (`ui.rs:2957-2961`).
- El instalador es por usuario, sin UAC, y el `AppMutex` coincide con
  `platform.rs:40`.

## Comandos propuestos (no ejecutados)

- Pruebas del módulo: `cargo test printscreen -- --nocapture`. Aviso: las
  pruebas de `printscreen.rs` crean y borran una clave en HKCU real
  (`Software\Capturador-Test`); no tocan el ajuste de Impr Pant.
- Para lanzar la app sin tocar preferencias reales sí sirve aislar datos, pero
  **no** el registro (el arranque escribe el ajuste real por diseño):

```powershell
$env:LOCALAPPDATA = "$env:TEMP\capturador-17-datos"
# El registro HKCU sigue siendo el real: úsalo solo en una VM o cuenta
# desechable, o no lances la app.
```

- Para revisar el valor sin modificarlo:
  `reg query "HKCU\Control Panel\Keyboard" /v PrintScreenKeyForSnippingEnabled`
  y
  `reg query "HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer" /v MakePrintScreenKeyYieldable`.

## Límites

No se compiló ni se ejecutó nada: los hallazgos de comportamiento se deducen
del código y de la semántica documentada de Inno Setup. Las afirmaciones sobre
el valor efectivo de la política con la clave ausente son sospechas, no
mediciones. Los números de línea corresponden al árbol leído; el repositorio
cambia en caliente.
