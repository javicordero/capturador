# FULL-25 · Privacidad (red, disco, registro, permisos y documentación)

- **Tarea:** FULL-25, subagente de revisión de solo lectura.
- **Alcance revisado:** `src/` (39 archivos), `docs/`, `packaging/`, más
  `Cargo.toml`, `Cargo.lock` y `README.md` como contratos de dependencias y
  afirmaciones de privacidad.
- **Reglas cumplidas:** no se editó código, documentación ni configuración; no
  se ejecutó `cargo`, ni la app, ni pruebas; no se lanzó el instalador; no se
  escribió ni se leyó el registro real ni preferencias reales. Este informe es
  el único archivo escrito.
- **Método:** lectura de código y documentos y búsquedas literales/regex sobre
  el árbol (`http(s)://`, APIs de socket/WinINet/WinHTTP/urlmon, `Reg*W`,
  `SetWindowsHookEx`, `SendInput`, `fs::*`, `LOCALAPPDATA`, `TEMP`,
  `StartMenuInternet`). Los números de línea corresponden a esta revisión
  (2026-12-09).
- **Tipo de cada hallazgo:** «Comprobado» = verificado por lectura de archivos;
  «Sospecha» = no verificable sin compilar/ejecutar. Ningún hallazgo se probó en
  vivo (ver Límites).

## Resumen ejecutivo

1. **Red/telemetría:** el código de la aplicación no contiene ninguna URL
   `http(s)`, ninguna API de red (Winsock, WinINet, WinHTTP, urlmon) ni envío de
   datos. No hay telemetría propia. `Cargo.lock` sí resuelve un stack
   HTTP/websocket (`http`, `httparse`, `tungstenite`, `tokio`) como dependencias
   transitivas de `dioxus-devtools`, que a su vez es dependencia de `rune`; solo
   sería relevante si se compila con la feature opcional `hot`.
2. **Disco:** la app escribe en `%LOCALAPPDATA%\Capturador`
   (`preferences.json`, `Clipboard\*.png`, `History\...`) y en el destino que el
   usuario elija al guardar. Los PNG de captura del portapapeles **no se borran
   nunca automáticamente** y persisten tras salir. `%TEMP%` solo se usa en modos
   headless/diagnóstico opt-in. El instalador escribe en
   `%LOCALAPPDATA%\Programs\Capturador` y accesos directos.
3. **Registro:** la app solo escribe en `HKCU` (valor de `Control Panel\Keyboard`
   y `Run\Capturador`), y solo lee tres valores de usuario/equipo. **No toca**
   `StartMenuInternetIA` ni asociaciones/URL handlers. Sin embargo, hay dos
   escrituras de `PrintScreenKeyForSnippingEnabled=0` que no siguen el modelo de
   consentimiento declarado: una **automática en cada arranque** y otra
   **incondicional en el instalador** (aunque se desmarque la casilla).
4. **Permisos:** sin administrador, sin manifiesto de elevación, instalación por
   usuario (`PrivilegesRequired=lowest`), sin hooks de teclado/ratón, sin
   servicios, tareas programadas, drivers ni inyección de procesos. Usa atajos
   globales (`RegisterHotKey`), bandeja, captura de pantalla GDI y portapapeles.
5. **Documentación:** los documentos principales se contradicen entre sí sobre
   Impr Pant. `README.md`, `docs/fase-1.md`, `docs/plan.md`,
   `docs/instalador.md`, `packaging/README.md` y
   `packaging/impr-pant-guia.txt` afirman que no se escribe el ajuste (o que solo
   se hace con confirmación), mientras `docs/ajustes.md` y `docs/pruebas.md`
   documentan la escritura automática, y `packaging/capturador.iss` la ejecuta.

---

## 1. Red y telemetría

### 1.1 Código propio de la aplicación

| Comprobación | Resultado | Evidencia |
|---|---|---|
| URLs `http(s)://` en `src/` | **Ninguna** | grep sobre `src/**/*.rs`: 0 coincidencias |
| APIs de socket / Winsock / WinINet / WinHTTP / urlmon | **Ninguna** | grep `ws2_32|WSAStartup|socket(|TcpStream|UdpSocket|InternetOpen|WinHttp|WinInet|URLDownloadToFile`: 0 coincidencias |
| Telemetría, analítica o cuentas | **Ninguna** | grep `telemetry|analytics|sentry`: sin código; solo textos de UI que afirman su ausencia (`src/settings_texts.rs:512-513`, `src/settings.rs:1301`, `src/history.rs:73-74`) |
| Apertura de enlaces | Solo `ms-settings:easeofaccess-keyboard` | `src/platform.rs:626-646` (`ShellExecuteW`), usado en `src/printscreen_setup.rs:39` y desde el panel |
| Actualizaciones automáticas | **Ninguna** en este repositorio | No hay comprobador ni URLs; `README.md:17` afirma que el ejecutable no necesita Internet |

**Comprobado:** la aplicación no tiene backend de red, telemetría, cuentas ni
comprobación de actualizaciones en su propio código. Coincide con
`docs/fase-1.md:10`, `docs/ajustes.md:209-211` y `docs/instalador.md:382`.

### 1.2 Dependencias

- Dependencias directas (`Cargo.toml:9-21`): `rune` (git, rev fija),
  `image` y `windows-sys`. Ninguna es un cliente HTTP.
- `Cargo.lock` contiene `http` (1399), `httparse` (1409), `tungstenite` (4049)
  y `tokio` (3962). `tungstenite` aparece como dependencia de
  `dioxus-devtools` (`Cargo.lock:841-852`), y `dioxus-devtools` aparece en la
  lista de dependencias de `rune` (`Cargo.lock:2982`). `tokio` aparece en
  `wasm-bindgen-futures` (`Cargo.lock:4223`), que es una dependencia de destino
  wasm.
- `Cargo.toml:7` define `hot = ["rune/hot"]`; no hay `default` que active `hot`.
  Es la feature de recarga en caliente de Rune.

**Sospecha (H7):** si se compila con `--features hot`, el stack de devtools
podría abrir un servidor websocket local (comportamiento habitual de las
devtools de Dioxus). No se puede verificar desde este repositorio si `rune`
activa `hot` por defecto ni si ese servidor se abre en ejecución. No se observó
tráfico saliente en el código propio.

### 1.3 Asociaciones, protocolos y `StartMenuInternetIA`

- **No existe ninguna aparición de `StartMenuInternet`** (ni
  `StartMenuInternetIA`, `RegisteredApplications`, `Capabilities`,
  `SOFTWARE\Clients` o `Classes\`) en `src/`, `docs/` ni `packaging/`:
  búsqueda literal en todo el repositorio = 0 coincidencias.
- `packaging/capturador.iss:66` fija `ChangesAssociations=no` y
  `ChangesEnvironment=no`; la única entrada de `[Registry]` es la de Impr Pant
  (`capturador.iss:125-131`).
- No hay registro de handler de URL ni de cliente de correo/navegador.

**Comprobado:** `StartMenuInternetIA` no se lee ni se escribe en el código y
documentación revisados. No se puede afirmar lo mismo de dependencias de terceros
(Rune/winit), pero no hay rastro en este repositorio.

---

## 2. Qué escribe la app en disco y dónde

| Ruta | Quién la crea | Contenido | Cuándo | Limpieza |
|---|---|---|---|---|
| `%LOCALAPPDATA%\Capturador\preferences.json` | App | JSON versionado: idioma, tema, atajos, retención de historial, auto-ocultado, respaldo de Impr Pant (`printscreen_previous`, `printscreen_was_present`, `printscreen_backup_active`, `printscreen_changed_at`, `printscreen_last_change`) | Al cambiar ajustes y **automáticamente** tras el cambio de Impr Pant del arranque (`src/ui.rs:2105-2107`, `1931-1941`) | Nunca automática; un archivo corrupto no se sobrescribe |
| `%LOCALAPPDATA%\Capturador\preferences.json.bak` | App | Copia de un original corrupto | Solo con recuperación explícita (`src/preferences.rs:41-51`, `690-694`) | Manual |
| `%LOCALAPPDATA%\Capturador\.capturador-preferences-<pid>-<nanos>-<serial>.tmp` | App | Temporal de escritura atómica | Mientras dura un guardado; se renombra al destino | Se borra al fallar; huérfanos >1 h se limpian en el siguiente `load` (`src/preferences.rs:154-167, 236-242`) |
| `%LOCALAPPDATA%\Capturador\Clipboard\<nanos>-<pid>-<n>\Captura-<grupo>-<id>.png` | App | PNG de cada captura del lote | En cada captura (`src/batch.rs:144-166, 168-209`) | **Nunca automática**; persiste tras salir (`README.md:39`, `docs/fase-1.md:23`) |
| `%LOCALAPPDATA%\Capturador\History\` (`images\<id>.png`, `metadata\<id>.meta`, `.tmp\`, `index.txt`, `.capturador-history`) | App | Copias gestionadas del historial con CRC-32 y metadatos (incluye `origin_name`, el nombre del archivo de origen) | Solo al guardar/importar al historial de forma explícita (`src/ui.rs:2981-2984`, `src/history.rs:1-74, 140-162`) | Solo con vista previa + confirmación explícita (`src/history.rs:38-63`) |
| Carpeta/archivo elegido por el usuario al guardar | App | PNG exportado | Acción explícita de guardado (`Ctrl+S` local o `Ctrl+Mayús+S` global) | Manual |
| `%TEMP%\capturador-capturas\` | App | Fixtures sintéticos para escenas headless `CAPTURADOR_SHOT` (`src/screenshots.rs:1-5, 98-111`) | Solo en modo captura/demo headless | No gestionada por la app |
| `%TEMP%\capturador-click-diag-<pid>.log` | App | Log de diagnóstico de clics | Solo si `CAPTURADOR_CLICK_DIAG` está definido (`src/panel_click_diag.rs:18-32, 146-151`) | Manual |
| Ruta de `CAPTURADOR_DIAG_FILE` | App | Informe de tiempos de captura | Solo si `CAPTURADOR_DIAG` está activo (`src/capture.rs:1062-1090`) | Manual |
| Ruta pasada a `--snap` | App | Imagen de vista previa headless | Solo en invocación explícita (`README.md:29-33`) | Manual |
| `%LOCALAPPDATA%\Programs\Capturador\` (instalador) | Inno Setup | `capturador.exe`, `Guia-ImprPant.txt`, `TERCEROS.txt`, `licenses\`, `unins000.exe`, `unins000.dat` | Instalación | Al desinstalar los archivos instalados; no borra datos de usuario (`docs/instalador.md:144-147, 156`) |
| Menú Inicio / escritorio (instalador) | Inno Setup | Accesos directos | Instalación; el de escritorio solo si se marca la tarea | Al desinstalar |

Notas verificadas:

- La escritura de preferencias es atómica (temporal en el mismo directorio,
  `flush`, `sync_all` y renombrado), y un fallo deja el original intacto
  (`src/preferences.rs:130-142, 775-799`).
- El guardado de capturas usa `create_new`, comprueba existencia antes y añade
  sufijos ante colisión: **nunca sobrescribe** un archivo existente; solo borra
  su propia escritura parcial (`src/save_flow.rs:391-439, 520-555`).
- El historial rechaza raíces peligrosas (incluida `Capturador\Clipboard`),
  no sigue enlaces/junctions y conserva archivos desconocidos o dañados
  (`src/history.rs:17-24, 121-162`).
- Los PNG de `Clipboard` y las copias de `History` están en claro bajo el perfil
  del usuario; cualquier proceso de la misma cuenta puede leerlos. No hay
  cifrado ni retención automática por defecto.

---

## 3. Qué valores de registro toca o lee

### 3.1 Inventario

| Clave / valor | Acceso | Cuándo | Código |
|---|---|---|---|
| `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` (DWORD) | **Lee** y **escribe** | Lee al arrancar, al mostrar panel/Ajustes y tras acciones. Escribe `0`: (a) **automáticamente al arrancar** si no vale 0 o no existe; (b) acción manual confirmada «Usar»; (c) instalador, sin condición; borra o restaura al revertir/desinstalar | `src/printscreen.rs:35-38, 180-224, 515-523, 556-573, 575-581, 624-716`; `src/ui.rs:1896-1899, 2027-2068, 2105-2107, 2188-2199, 2230-2261, 3923`; `packaging/capturador.iss:125-131` |
| `HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer\MakePrintScreenKeyYieldable` (DWORD) | **Solo lee** | Al consultar el estado de Impr Pant | `src/printscreen.rs:37-38, 186-188, 579-581` |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Capturador` (REG_SZ) | **Lee** al arrancar; **escribe/borra** solo por acción del usuario; el desinstalador lo borra condicionalmente | Estado mostrado en Ajustes; «Iniciar con Windows» es opt-in | `src/startup.rs:49-52, 127-173, 175-191`; `src/ui.rs:732, 3160`; `packaging/capturador.iss:174-189` |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme` (DWORD) | **Solo lee** | Al resolver el tema «sistema» | `src/platform.rs:700-742` |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{011FDBB7-79A0-400B-926D-066F11E14811}_is1` | **Escribe** el instalador (Inno) | Instalación/desinstalación | `packaging/capturador.iss:33-36`; `docs/instalador.md:134-136, 159` |
| `HKCU\Software\Clients\StartMenuInternet...` / `StartMenuInternetIA` | **Ninguno** | — | Sin apariciones en el repositorio |

No hay ninguna escritura en `HKLM`: la política de equipo solo se lee. Tampoco
hay escrituras en `HKCU\Software\Classes`, `PATH`, servicios ni tareas.

### 3.2 Matriz lectura vs escritura por valor

- **Solo lectura:** `MakePrintScreenKeyYieldable` (HKLM),
  `AppsUseLightTheme`, y `Run\Capturador` al arrancar para mostrar estado.
- **Lectura y escritura:** `PrintScreenKeyForSnippingEnabled` (la app y el
  instalador) y `Run\Capturador` (solo tras pulsar el usuario).
- **Solo escritura:** entrada ARP de desinstalación de Inno.

---

## 4. Permisos y capacidades que pide

- **Sin elevación:** no hay manifiesto con `requestedExecutionLevel` en el
  repositorio; el `.iss` usa `PrivilegesRequired=lowest` y vacía
  `PrivilegesRequiredOverridesAllowed` (`packaging/capturador.iss:46-49`). No se
  pide `requireAdministrator` en ningún sitio.
- **Escritura de registro limitada a HKCU** (más la clave ARP de Inno). La
  lectura de HKLM no requiere administrador.
- **Captura de pantalla:** `BitBlt`/GDI bajo demanda del usuario
  (`src/capture.rs:1696-1713`, `1987-2071`); en modo ventana se enumeran ventanas
  y se leen títulos/clase (`src/capture_modes.rs:301` y alrededores), sin leer
  memoria de otros procesos.
- **Atajos globales:** `RegisterHotKey` en un hilo propio
  (`src/hotkey_host.rs:40, 220-240, 296`). **No** usa `SetWindowsHookEx`,
  `keybd_event` ni `SendInput`: no hay gancho de teclado/ratón ni inyección de
  entrada.
- **Portapapeles:** abre y publica formatos (`CF_HDROP`, PNG, `CF_DIBV5`,
  `CF_DIB`, texto) con `EmptyClipboard` + `SetClipboardData`; **no lee** el
  contenido del portapapeles (solo `GetClipboardSequenceNumber` para detectar
  cambios: `src/clipboard.rs:268-286, 428-470`).
- **Bandeja:** icono y menú propios (`src/tray_runtime.rs`).
- **Instancia única:** mutex `Local\Capturador.Phase1.9d018c`
  (`src/platform.rs:33-52`).
- **Configuración de Windows:** `ShellExecuteW` solo con
  `ms-settings:easeofaccess-keyboard` cuando el usuario pulsa el botón
  (`src/platform.rs:605-646`).
- **No pide:** red, cámara, micrófono, ubicación, contactos, servicios,
  drivers, tareas programadas, firewall ni asociaciones de archivos.

---

## 5. Hallazgos

### H1 · Alta · Comprobado · El arranque escribe `PrintScreenKeyForSnippingEnabled=0` sin consentimiento y lo repite en cada ejecución, contra la especificación aprobada

- **Evidencia de código:**
  - `src/ui.rs:3923` llama a `enqueue_printscreen_startup()` al crearse el panel;
    `src/ui.rs:2027-2068` lanza un hilo que ejecuta
    `printscreen::apply_startup`.
  - `src/printscreen.rs:556-573` decide con `StartupGate::decision`
    (`src/printscreen.rs:515-523`): si el valor es distinto de `0` **o no
    existe**, escribe `0`; solo se salta si ya es `0` o la lectura falla.
  - Tras escribir, `src/ui.rs:2105-2107` guarda el valor previo en
    `preferences.json` y re-registra atajos. La reversión desde Ajustes cierra
    la puerta **solo para esa ejecución** (`src/ui.rs:2230-2232`); el siguiente
    arranque vuelve a escribir si el valor no es `0`.
  - La política de equipo no se consulta antes de escribir: `StartupGate`
    solo recibe el valor de usuario.
- **Especificación que lo contradice:**
  - `docs/fase-1.md:37`: la casilla del instalador es «desmarcable. Si la
    desmarca, se omite ese paso y se conserva la configuración existente. **No
    se pospone al primer arranque ni se vuelve a aplicar en arranques
    posteriores.**»
  - `docs/fase-1.md:39`: «no se reescribirá en silencio al actualizar,
    arrancar o desinstalar.»
  - `docs/plan.md:291`: «No se toca el registro no documentado ni se hace en
    primer arranque.»
  - `README.md:37`: «El panel **consulta** el interruptor para informar y
    **solo lo escribe si lo confirmas**.»
- **Documentación que sí lo describe como intencionado:**
  `docs/ajustes.md:11-13, 24, 122-140` y `docs/pruebas.md:65, 98, 240-243`
  (tarea `PS-AUTO-01`, `docs/swarm-status.md:95, 158`).
- **Riesgo:** modifica un ajuste de Windows del usuario en cada arranque sin
  ventana de consentimiento; el usuario solo puede evitarlo manteniendo la app
  cerrada. Las políticas de equipo pueden impedir el efecto y aun así se
  escribe. Deja rastro persistente en `preferences.json`.
- **Propuesta:** decidir explícitamente la política. Opciones:
  1. Quitar la escritura automática y dejar solo la acción manual confirmada
     (lo que dice `fase-1.md`).
  2. Mantenerla solo tras un opt-in persistido y visible («Arreglar Impr Pant
     al arrancar»), con opción de no volver a aplicarlo.
  3. Si se conserva tal cual, actualizar `fase-1.md`, `plan.md`, `README.md` y
     los criterios de `pruebas.md`, y comprobar la política antes de escribir.

### H2 · Alta · Comprobado · El instalador escribe el mismo valor de forma incondicional (aunque se desmarque la tarea) y el desinstalador lo borra; la guía instalada afirma lo contrario

- **Evidencia:**
  - `packaging/capturador.iss:131`:
    `Root: HKCU; Subkey: "Control Panel\Keyboard"; ValueType: dword;
    ValueName: "PrintScreenKeyForSnippingEnabled"; ValueData: "0";
    Flags: uninsdeletevalue`
  - Esa entrada **no** lleva `Tasks: printscreen`, así que Inno la procesa
    siempre. La tarea (`capturador.iss:93-99`) solo controla la página de guía
    y la ejecución de `--setup-printscreen` (`[Run]`, líneas 115-123).
  - El propio informe de diseño lo confirma: `docs/swarm/reports/ISS-PS-01.md:5-7,
    12-19, 63-71` («el ajuste se escribe igual (es incondicional)»).
  - `packaging/capturador.iss:155` promete al usuario: «Si no quieres tocar la
    configuración de Windows, vuelve a la página anterior y **desmarca la
    casilla**». Al desmarcarla, el valor se escribe igualmente.
  - El desinstalador borra el valor (`uninsdeletevalue`), no lo restaura.
- **Documentación que lo contradice:**
  - `docs/instalador.md:139-140` («Sin sección `[Registry]`»),
    `:162-169` («No toca `HKCU\Control Panel\Keyboard\...` (tampoco las lee)»),
    `:210-216` («No se escribe ...»), `:307-315` («`[Registry]`: ausente»),
    `:443-446` (I-14).
  - `packaging/README.md:37-39` («sin tocar el interruptor de Windows»),
    `:146` («No hay sección `[Registry]`»), `:157` («No modifica el interruptor
    ... no lo lee»).
  - `packaging/impr-pant-guia.txt:8` («El instalador no cambia preferencias de
    Windows») y `:28` («Desinstalar no cambia el interruptor de Impr Pant»).
  - `docs/pruebas.md:585-588` marca como **fallo** que «la casilla marcada
    escriba el ajuste de Windows» y que «la desinstalación borre o reescriba el
    ajuste de Impr Pant».
  - `docs/investigacion.md:41` recomienda **no** escribirlo desde el
    instalador.
- **Riesgo:** cambio silencioso de una preferencia del sistema en la cuenta
  (aunque sea HKCU y reversible), con texto de consentimiento falso y sin
  respaldo del valor previo. El desinstalador puede cambiar un `0` previo del
  usuario al valor por defecto.
- **Propuesta:** quitar la entrada `[Registry]` o, si se mantiene:
  a) añadir `Tasks: printscreen`; b) guardar y restaurar el valor previo en
  `[Code]`; c) corregir `impr-pant-guia.txt`, `instalador.md`,
  `packaging/README.md` y los criterios de `pruebas.md`. Como mínimo, corregir
  ya el texto de la guía para no afirmar lo contrario de lo que hace.

### H3 · Media · Comprobado · Tras instalar, la «reversión exacta» prometida no existe

- **Evidencia:** el instalador escribe `0` sin guardar el valor previo
  (`capturador.iss:125-131`; `ISS-PS-01.md:16-18`). Al abrir la app, el valor ya
  es `0`, así que `StartupGate::decision` devuelve `Skip`
  (`src/printscreen.rs:520-523`) y no se crea respaldo en preferencias
  (`printscreen_backup_active` queda `false`). Por tanto
  `printscreen_can_revert()` es `false` (`src/ui.rs:1912-1914`) y el botón
  «Revertir» no está disponible. El comentario del `.iss:130` afirma que «la
  reversión exacta vive en la app», pero en el flujo normal de instalación no
  puede funcionar porque la app nunca vio el valor original.
- **Riesgo:** el usuario no puede deshacer desde la app el cambio hecho por el
  instalador; solo desde Configuración de Windows o desinstalando (que borra el
  valor, no lo restaura).
- **Propuesta:** no escribir desde el instalador; o registrar el valor previo en
  un lugar que la app pueda leer y usarlo como respaldo; o documentar
  claramente que la reversión tras instalar es manual.

### H4 · Media · Comprobado · Los PNG de captura quedan indefinidamente en claro en el perfil del usuario

- **Evidencia:**
  - `src/batch.rs:144-166`: raíz `%LOCALAPPDATA%\Capturador\Clipboard`; cada
    captura se escribe como PNG en `src/batch.rs:168-209`.
  - `Batch::clear`/`remove_ids` solo tocan la lista en memoria
    (`src/batch.rs:76-78, 127-135`); no borran archivos. `README.md:39` y
    `docs/fase-1.md:23` confirman que persisten tras salir.
  - El historial (`src/ui.rs:2981-2984`) guarda copias PNG y metadatos hasta una
    limpieza explícita con vista previa y confirmación (`src/history.rs:38-63`).
  - No hay retención automática ni cifrado. Cualquier proceso de la misma cuenta
    puede leerlos.
- **Riesgo:** capturas de pantalla (potencialmente con datos sensibles) se
  acumulan sin límite y sobreviven a la app. Es el dato más sensible que la app
  escribe.
- **Propuesta:** ofrecer retención/limpieza del almacén `Clipboard` (por edad o
  al arrancar, opt-in) y añadir la ruta `Clipboard` a la tabla de
  `docs/ajustes.md:16-24` (hoy no aparece). Valorar cifrado con DPAPI para
  historial/portapapeles si se quiere protección en reposo.

### H5 · Media · Comprobado · La documentación principal se contradice sobre privacidad e Impr Pant

- **Evidencia:** las afirmaciones de H1/H2/H3 frente a los documentos que
  describen lo contrario. Además:
  - `docs/ajustes.md:16-24` documenta las ubicaciones de datos pero **omite**
    `Clipboard`, y `:137-140` da la instrucción inversa para deshacer: dice
    «desactiva “Usar el botón Impr Pant para abrir Recortes”» cuando para
    recuperar Recortes hay que **activarlo**.
  - `docs/ajustes.md:160-171` describe ajustes de autoguardado y `:213-218` OCR,
    funciones retiradas del código (`src/preferences.rs:82-89, 177-179`;
    `src/ui.rs:4222-4234`; no hay módulo OCR en `src/main.rs:4-90`).
  - `docs/pruebas.md:590-596` ya avisa de textos del instalador desactualizados.
- **Riesgo:** el usuario decide sobre consentimiento y privacidad leyendo
  afirmaciones falsas.
- **Propuesta:** una sola fuente de verdad (por ejemplo `docs/ajustes.md`) y
  actualizar el resto; añadir una prueba documental que impida afirmar «no se
  escribe el registro» mientras el `.iss` o el arranque lo escriban.

### H6 · Baja · Comprobado · `%TEMP%` y logs solo con opt-in, pero las rutas de diagnóstico son arbitrarias

- **Evidencia:** `src/screenshots.rs:108-111` (fixtures headless),
  `src/panel_click_diag.rs:25-26, 146-151` (log por defecto en `%TEMP%` solo con
  `CAPTURADOR_CLICK_DIAG`), `src/capture.rs:1062-1090` (`CAPTURADOR_DIAG_FILE`),
  `README.md:29-33` (`--snap`). El uso normal no escribe en `%TEMP%`.
- **Riesgo:** bajo; quien controle las variables de entorno puede dirigir un log
  a otra ruta escribible por el usuario. No se ejecuta nada externo.
- **Propuesta:** mantener; documentar las variables de diagnóstico en
  `docs/ajustes.md` o en un anexo de desarrollo.

### H7 · Baja · Sospecha · `Cargo.lock` resuelve un stack HTTP/websocket por las devtools de Rune (`hot`)

- **Evidencia:** `Cargo.lock:2982` (`rune` → `dioxus-devtools`), `:841-852`
  (`dioxus-devtools` → `tungstenite`), `:4056-4057` (`tungstenite` → `http`,
  `httparse`), `:4223` (`wasm-bindgen-futures` → `tokio`), `Cargo.toml:7`
  (`hot = ["rune/hot"]`).
- **Por qué es solo sospecha:** `Cargo.lock` incluye dependencias opcionales
  aunque no se compilen; desde este repositorio no se puede confirmar si `rune`
  activa `hot` por defecto ni si las devtools abren un socket en ejecución. No
  se ejecutó `cargo tree` (prohibido en esta revisión).
- **Riesgo:** si se publicara un build con `hot`, habría una superficie de red
  local no documentada en la app.
- **Propuesta:** verificar con `cargo tree -e features` (cuando se autorice) que
  `hot` no está en el build de release; añadir `cargo-deny`/`cargo-audit`; y una
  comprobación de sockets en VM (ver §7).

### H8 · Baja · Comprobado · El portapapeles publica rutas locales y la imagen a cualquier aplicación

- **Evidencia:** `src/clipboard.rs:428-470` publica formatos eager; `CF_HDROP`
  incluye rutas `%LOCALAPPDATA%\Capturador\Clipboard\...` (que contienen el
  nombre de usuario), además de PNG/DIB y texto. La app no lee el contenido del
  portapapeles (`src/clipboard.rs:268-286`).
- **Riesgo:** inherente a copiar; al pegar en otra app se comparten las rutas y la imagen. Bajo y accionado por el usuario.
- **Propuesta:** documentarlo en la sección de privacidad; opcionalmente, una
  opción «copiar solo imagen».

### H9 · Baja · Comprobado · Deriva documental en `docs/ajustes.md`

- **Evidencia:** `:137-140` (instrucción invertida), `:160-171`
  (autoguardado retirado), `:213-218` (OCR retirado), `:16-24` (falta
  `Clipboard`). Ver H5.
- **Propuesta:** corregir y enlazar al código real.

### H10 · Informativo · Comprobado · `StartMenuInternetIA` no se lee ni se escribe

- **Evidencia:** búsqueda literal en todo el repositorio: 0 coincidencias. No
  hay entradas `[Registry]` más allá de `Control Panel\Keyboard`
  (`capturador.iss:125-131`), `ChangesAssociations=no`
  (`capturador.iss:66`) y no hay handler de URL ni cliente de Internet.
- **Límite:** no demuestra que una dependencia (Rune/winit) no lo consulte; eso
  exigiría Process Monitor en ejecución.
- **Propuesta:** ninguna; si se quiere evidencia en vivo, monitorizar accesos a
  registro en una VM (§7).

---

## 6. Matriz documentación vs realidad (privacidad)

| Afirmación documentada | Realidad comprobada |
|---|---|
| `README.md:37`: solo escribe Impr Pant si el usuario confirma | El arranque escribe automáticamente (`ui.rs:2027-2068, 3923`) |
| `docs/fase-1.md:37`: no se pospone al primer arranque ni se repite | Se aplica en cada arranque si el valor no es 0 (`printscreen.rs:515-523`) |
| `docs/fase-1.md:39`: no se reescribe en silencio al arrancar | Se reescribe (`printscreen.rs:556-573`) |
| `docs/instalador.md:139, 164, 210, 307`: el instalador no escribe ni lee la clave de Impr Pant | El `.iss:131` la escribe sin condición |
| `packaging/impr-pant-guia.txt:8, 28`: el instalador/desinstalador no cambian el interruptor | Los cambia (`[Registry]` + `uninsdeletevalue`) |
| `docs/ajustes.md:210-211`: sin telemetría, cuentas ni envío | Correcto en el código de la app |
| `README.md:17` / `docs/instalador.md:382`: el ejecutable funciona sin Internet, sin autoactualización | Correcto: no hay red en el código propio |
| `docs/ajustes.md:20-23`: datos en `%LOCALAPPDATA%\Capturador` | Correcto, pero falta `Clipboard` y la retención indefinida |

---

## 7. Verificación manual propuesta (no ejecutada)

**Advertencia:** lanzar la app toca el `HKCU` real de la cuenta (H1), y el
instalador también (H2). Por eso estas pruebas deben hacerse en una **VM o
cuenta desechable**, nunca en la cuenta real. Aislar `LOCALAPPDATA` y `TEMP` solo
protege preferencias, historial y portapapeles; **no** aísla el registro.

```powershell
# 0) Solo en VM/cuenta desechable. Antes de lanzar:
reg query "HKCU\Control Panel\Keyboard" /v PrintScreenKeyForSnippingEnabled
reg query "HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer" /v MakePrintScreenKeyYieldable
reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Capturador

# 1) Entorno aislado para los datos de usuario:
$root = "$env:TEMP\opencode\full-25"
$env:LOCALAPPDATA = "$root\LocalAppData"
$env:TEMP = "$root\Temp"
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA","$env:TEMP" | Out-Null

# 2) Lanzar la build autorizada:
& .\target\release\capturador.exe
# (interactuar: capturar una región, abrir Ajustes, cambiar un atajo, salir)

# 3) Después de salir, comprobar disco:
Get-ChildItem -Recurse "$env:LOCALAPPDATA\Capturador" | Select-Object FullName,Length
Get-ChildItem -Recurse "$env:TEMP" | Select-Object FullName,Length

# 4) Comprobar red del proceso mientras está abierto (read-only):
$pidCap = (Get-Process capturador).Id
Get-NetTCPConnection -OwningProcess $pidCap -ErrorAction SilentlyContinue
Get-NetUDPEndpoint -OwningProcess $pidCap -ErrorAction SilentlyContinue

# 5) Comprobar el registro después de abrir la app:
reg query "HKCU\Control Panel\Keyboard" /v PrintScreenKeyForSnippingEnabled
reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Capturador
# Esperado por lectura: Keyboard = 0 (H1); Run solo si se activó el inicio.

# 6) Instalador (cuando se autorice compilar): ejecutar en la VM con la
#    casilla de Impr Pant DESMARCADA y repetir el reg query.
#    Esperado por lectura: Keyboard = 0 igualmente (H2).
```

Para `StartMenuInternetIA` o cualquier acceso de dependencias, en la VM:
Process Monitor filtrando `Operation: RegQueryValue/RegSetValue` y
`Process Name: capturador.exe`.

---

## 8. Límites de este informe

- Revisión **estática**: no se compiló ni se ejecutó nada; ningún hallazgo tiene
  evidencia en vivo.
- «Comprobado» significa verificado por lectura de archivos, no por prueba.
- La ausencia de red se afirma sobre el **código de este repositorio**; no se
  auditaron internamente todas las dependencias de Rune/Winit/WGPU.
- Los números de línea pueden cambiar con ediciones posteriores.
- No se tocó el registro ni las preferencias reales; las propuestas de §7 son
  para una VM/cuenta desechable.
