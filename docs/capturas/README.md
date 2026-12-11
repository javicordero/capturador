# Capturas de la interfaz

Fecha: 2026-12-08. Build: `cargo build --locked` (debug) sobre Windows 11,
commit `e949794`. Pasada final **CAP-02** a las 23:28–23:29 (hora local) con el
exe de las 23:23:49, que ya tiene `PANEL_SIZE` 660×230 y
`PANEL_SIZE_EXPANDED` 660×280 corregidos con `platform::fit_client_size`, más
el arreglo del truncado de Ajustes (22:56). Pasadas anteriores: headless a las
22:47–22:59 y reales a las 22:53–22:58. Pasada **CAP-03** el 2026-12-09 a las
01:12 con el exe de la 01:10:55 (toggles y desplegable de Ajustes; ver más abajo).
Pasada **CAP-04** el 2026-12-09 a las 05:08–05:30 con el exe de las 05:08:28
(`cargo build --locked`): capturas reales **del después** (`-despues-`) del
panel, Ajustes y galería; ver «Pasada real CAP-04». Pasada **CAP-05** el
2026-12-09 a las 13:35–13:42 con el exe de las 13:34:48 (`cargo build
--locked`): regeneradas las mismas 8 capturas `-despues-` a la escala actual
de 175 %; ver «Pasada real CAP-05».

Contexto de píxeles: la escala de Windows cambia entre pasadas y cada una
documenta la medida, sin tocarla. En **CAP-05** (2026-12-09 13:35) es
**175 % (DPI 168)**: panel **1099×422 px** = 628×241 pt con la banda de
Recortes, Ajustes 1424×1184 px y galería 1004×764 px. En **CAP-04** fue
**200 % (DPI 192)** (panel 1256×482, Ajustes 1626×1351, galería 1146×871) y las
`panel-*`/`ajustes*`/`-antes-` de CAP-02/03 también se tomaron a 175 % con el
panel de 660 pt, así que las de otra escala o tamaño son **históricas** y no
representan el tamaño actual. Las headless usan `--scale` explícito y **no son
ventanas reales**. Tema oscuro por defecto.

Galería y pin se renderizaron con el build de las 22:46 y se **volvieron
a renderizar byte a byte idénticas** con los builds de las 22:49, 22:50 y 23:23,
así que siguen vigentes. Las `panel-*` sí cambiaron con el build de las 23:23
(tamaño nuevo) y el HUD no.

El panel principal se rediseñó después de la primera entrega (ver
`real/panel-antes.png`) y Ajustes pasó a la vista declarativa nueva
(`crate::settings_view::view`). Hay dos categorías y **no son equivalentes**.

## `real/` — ventanas nativas reales

Capturadas con `PrintWindow` (`PW_RENDERFULLCONTENT`) desde un proceso PMv2,
sin inyectar clics ni teclas y sin cambiar ningún ajuste de Windows. Para poder
capturarlas, el modo de demostración (`CAPTURADOR_DEMO`) desactiva temporalmente
la exclusión de captura; en uso normal el panel sí está excluido. Los datos son
sintéticos y sus copias caen en el `LOCALAPPDATA` redirigido. El pequeño aspa de
la esquina superior derecha es un artefacto de `PrintWindow` con la sombra
nativa, no forma parte del panel.

### Pasada real CAP-04 (después) — 2026-12-09 05:08

Con el exe debug de las 05:08:28. Escala del sistema **200 % (DPI 192)**; no se
tocó. `LOCALAPPDATA` redirigido a `%TEMP%\opencode\cap-04\LocalAppData` (perfil
temporal, sin `preferences.json`: hash «ABSENT» antes y después), hwnd
localizado por **PID + título** (`EnumWindows` + `GetWindowThreadProcessId`) y
cierre solo del PID lanzado. Cero inyección de entrada. La huella SHA-256 de
`%LOCALAPPDATA%\Capturador\preferences.json` real fue idéntica antes y después
(`7EE648B2…`). Captura: `docs\capturas\capture-by-pid.ps1` (`PrintWindow`
`PW_RENDERFULLCONTENT`).

| Archivo | Superficie | Tarjetas | Tema | PNG |
|---|---|---|---|---|
| `real/panel-despues-una-oscuro.png` | panel (`CAPTURADOR_DEMO=uno`) | 1 | oscuro | 1256×482 |
| `real/panel-despues-una-claro.png` | panel (`uno`) | 1 | claro | 1256×482 |
| `real/panel-despues-lote-oscuro.png` | panel (`lote`) | 3 | oscuro | 1256×482 |
| `real/panel-despues-lote-claro.png` | panel (`lote`) | 3 | claro | 1256×482 |
| `real/ajustes-despues-oscuro.png` | Ajustes (General) | — | oscuro | 1626×1351 |
| `real/ajustes-despues-claro.png` | Ajustes (General) | — | claro | 1626×1351 |
| `real/galeria-despues-una-oscuro.png` | galería (`CAPTURADOR_SHOT=gallery`, `CAPTURADOR_GALLERY_DEMO=1`) | 1 | oscuro | 1146×871 |
| `real/galeria-despues-lote-oscuro.png` | galería (`CAPTURADOR_GALLERY_DEMO=3`) | 3 | oscuro | 1146×871 |

Validación por dimensiones y muestreo de píxeles (no solo «a ojo»):

- Panel: fondo `(17,19,26)` en oscuro y `(252,251,248)` en claro; luminancia
  media muestreada 56,6 frente a 232,8. Las escenas `uno` y `lote` dan hashes
  distintos, y oscuro/claro también.
- Ajustes: cromo `(32,32,32)` en oscuro y `(243,243,243)` en claro; media 41,8
  frente a 235,7.
- Galería: 1 y 3 tarjetas dan hashes distintos (contenido oscuro por defecto).

Límites de esta pasada:

- **Aviso flotante no capturable**: `CAPTURADOR_DEMO_TOAST` siembra las tarjetas,
  pero la ventana del aviso pertenece a una app `windowless` y el demo nunca
  llama a `AppHandle::open`, así que no llega a existir hwnd; además
  `toast::windows_options()` la excluye de captura siempre
  (`WDA_EXCLUDEFROMCAPTURE`). Falta ese hook; no se editó código.
- **Galería en claro no capturable**: la ruta `CAPTURADOR_SHOT=gallery` crea
  `Gallery` con `Theme::Dark` por defecto y `--theme` no cambia el tema del
  estado (solo el cromo); `CAPTURADOR_DEMO_THEME` vive en `ui::run`, que no
  abre la galería. No se inventó la captura clara.
- La galería por `CAPTURADOR_SHOT=gallery` mide 1146×871 px (cliente 560×400 pt)
  y no 560×266: esa ruta no fija `min_size` y Rune aplica su mínimo por defecto
  (420×400). La galería real de `ui::run` sí usa 560×266.
- **100/150/175 % no simulables** en ventanas reales sin cambiar el DPI del
  sistema (prohibido; en CAP-04 era 200 %). El modo headless con `--scale` no
  son ventanas reales.

### Pasada real CAP-05 (después) — 2026-12-09 13:35

Regeneradas las **ocho** capturas `-despues-` de CAP-04 con el exe debug de las
**13:34:48** (`cargo build --locked`; **81.314.304 B**, distinto del de
CAP-04). Escala del sistema en esta pasada: **175 % (DPI 168)**, verificada con
`GetDpiForSystem` desde un proceso PMv2 y con la pantalla física 3840×2160; no
se tocó. `LOCALAPPDATA` redirigido a `%TEMP%\opencode\cap-05\LocalAppData`
(perfil temporal, terminó **sin** `preferences.json`), hwnd localizado por
**PID + título** (`EnumWindows` + `GetWindowThreadProcessId`) y cierre solo
del PID lanzado con `Stop-Process -Id $p.Id`. Cero inyección de entrada, sin
`--setup-printscreen` y sin tocar Impr Pant, registro ni DPI. La huella
SHA-256 de `%LOCALAPPDATA%\Capturador\preferences.json` real fue idéntica
antes y después (`125DDB65…`). Captura: `docs\capturas\capture-by-pid.ps1`
(`PrintWindow` `PW_RENDERFULLCONTENT`).

| Archivo | Superficie | Tarjetas | Tema | PNG | Bytes |
|---|---|---|---|---|---|
| `real/panel-despues-una-oscuro.png` | panel (`CAPTURADOR_DEMO=uno`) | 1 | oscuro | 1099×422 | 41048 |
| `real/panel-despues-una-claro.png` | panel (`uno`) | 1 | claro | 1099×422 | 40888 |
| `real/panel-despues-lote-oscuro.png` | panel (`lote`) | 3 | oscuro | 1099×422 | 47332 |
| `real/panel-despues-lote-claro.png` | panel (`lote`) | 3 | claro | 1099×422 | 47234 |
| `real/ajustes-despues-oscuro.png` | Ajustes (General) | — | oscuro | 1424×1184 | 80931 |
| `real/ajustes-despues-claro.png` | Ajustes (General) | — | claro | 1424×1184 | 81492 |
| `real/galeria-despues-una-oscuro.png` | galería (`CAPTURADOR_SHOT=gallery`, `CAPTURADOR_GALLERY_DEMO=1`) | 1 | oscuro | 1004×764 | 39218 |
| `real/galeria-despues-lote-oscuro.png` | galería (`CAPTURADOR_GALLERY_DEMO=3`) | 3 | oscuro | 1004×764 | 49651 |

Validación por dimensiones y muestreo de píxeles cada 16 px (no solo «a ojo»):

- Panel: fondo modal `(17,19,26)` en oscuro y `(252,251,248)` en claro;
  luminancia media 38,5/56,1 en oscuro (una/lote) y 239,3/235,1 en claro. Las
  escenas `uno` y `lote` dan hashes distintos, y oscuro/claro también.
- Ajustes: modal `(30,34,44)` en oscuro y `(247,246,242)` en claro; media
  42,2 frente a 241,2.
- Galería: modal `(17,19,26)`; media 50,6 con 1 tarjeta y 74,4 con 3, hashes
  distintos.
- 8 de 8 hashes SHA-256 únicos, 49–96 colores distintos por imagen y ningún PNG
  en negro ni blanco plano.

Límites de esta pasada: los mismos que CAP-04 (aviso flotante no capturable,
galería en claro no capturable, HUD/pin reales no capturables, escalas
100/150/200 % no simulables) y uno transitorio ya resuelto: la primera captura
de `panel-despues-una-claro` dio `NO_WINDOW` porque el proceso anterior aún
estaba saliendo; el reintento único, esperando a que no quede ningún proceso
antes de arrancar y a que el PID desaparezca tras cerrarlo, salió OK (cierre en
0,27 s).

| Archivo | Estado |
|---|---|
| `real/panel-vacio.png` | Panel nuevo, sin capturas, tema oscuro — 23:28, 1155×478 |
| `real/panel-una.png` | 1 captura — 23:29, 1155×478 |
| `real/panel-lote.png` | 3 capturas — 23:29, 1155×478 |
| `real/panel-seleccion.png` | 2 de 3 seleccionadas (borde + check) — 23:29, 1155×478 |
| `real/panel-modos.png` | Modos de captura desplegados — 23:29, **1155×565** |
| `real/panel-claro.png` | Tema claro con 3 capturas — 23:29, 1155×478 |
| `real/panel-antes.png` | Panel anterior, conservado como referencia del cambio |
| `real/ajustes.png` | Ajustes nativo **nuevo** (barra lateral con iconos + filas de una línea), oscuro, General |
| `real/ajustes-claro.png` | Ajustes nativo **nuevo**, tema claro, General |
| `real/ajustes-toggles-on.png` | Ajustes, General, oscuro, «Ocultar al perder foco» **activado** (CAP-03) |
| `real/ajustes-toggles-off.png` | Ajustes, General, oscuro, «Ocultar al perder foco» **desactivado** (CAP-03) |
| `real/ajustes-toggles-on-claro.png` | Igual que la anterior en tema claro, activado (CAP-03) |
| `real/ajustes-toggles-off-claro.png` | Igual en tema claro, desactivado (CAP-03) |
| `real/ajustes-desplegable-oscuro.png` | Apariencia, desplegable de **Tema** abierto, oscuro, «Oscuro» marcado (CAP-03) |
| `real/ajustes-desplegable-claro.png` | Apariencia, desplegable de **Tema** abierto, claro, «Claro» marcado (CAP-03) |

### Pasada real final CAP-02 (23:28–23:29)

Regeneradas **las seis** capturas de panel, un proceso por escena, con el exe de
las 23:23:49. Ajustes (`ajustes.png` / `ajustes-claro.png`, 22:58) se conservan:
su render no cambió en esta pasada.

| Archivo | Escena | PNG | Bytes |
|---|---|---|---|
| `real/panel-vacio.png` | sin escena (`vacio`) | 1155×478 | 47189 |
| `real/panel-una.png` | `uno` | 1155×478 | 43191 |
| `real/panel-lote.png` | `lote` | 1155×478 | 49546 |
| `real/panel-seleccion.png` | `seleccion` | 1155×478 | 50124 |
| `real/panel-modos.png` | `modos` | **1155×565** | 58569 |
| `real/panel-claro.png` | `lote` + `CAPTURADOR_DEMO_THEME=claro` | 1155×478 | 51261 |

Dimensiones esperadas y obtenidas: 660×273 pt (230 + 43 de banda) → 1155×478 px
a 175 %; en `modos` 660×323 pt (280 + 43) → 1155×565 px. En el proceso,
`GetWindowRect`/`GetClientRect` dieron 660×273 y 660×322 **pt** (el host de
PowerShell no es DPI-aware, así que devuelve unidades lógicas); el PNG es lo que
importa y coincide con lo esperado.

Condiciones respetadas: solo `CAPTURADOR_DEMO` (valor de la escena) y
`CAPTURADOR_DEMO_THEME=claro`; **cero** inyección de entrada (nada de
SendKeys/SetForegroundWindow/SendInput), solo `Start-Sleep` + `PrintWindow`
(`docs\capturas\capture-panel.ps1`); **Impr Pant y el registro no se tocaron**;
nada de `--setup-printscreen`; `LOCALAPPDATA` redirigido a
`%TEMP%\opencode\cap-02\LocalAppData`, ventana identificada por `EnumWindows`
+ `GetWindowThreadProcessId` como del PID lanzado (`Start-Process -PassThru`) y
cierre con `Stop-Process -Id $p.Id`. `%LOCALAPPDATA%\Capturador\preferences.json`
no existe en esta máquina (hash «ABSENT» antes y después de cada escena).

Reproducir (no inyecta entrada; un proceso por captura, cerrado por PID):

```powershell
$env:CAPTURADOR_DEMO="lote"            # vacio | uno | lote | seleccion | sesion | modos | combinar
Remove-Item Env:CAPTURADOR_DEMO_THEME  # o "claro"
$env:LOCALAPPDATA = "$env:TEMP\opencode\cap-02\LocalAppData"   # no tocar preferencias reales
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\Capturador" | Out-Null
$p = Start-Process .\target\debug\capturador.exe -PassThru
Start-Sleep -Seconds 5
powershell -NoProfile -File docs\capturas\capture-panel.ps1 -Title "Capturador" -Out docs\capturas\real\panel-lote.png
Stop-Process -Id $p.Id                 # nunca Get-Process capturador | Stop-Process
```

Notas:

- La banda **«Impr Pant está asignado a Recortes»** es el estado **real** de este
  equipo (Windows tiene Impr Pant asignado a Recortes, «valor sin definir»), no un
  mock ni una simulación: por eso aparece en las seis capturas y suma 43 pt de
  alto.
- Márgenes: en las seis, la tarjeta termina a y=449 px (478−28) y a y=536 en
  `modos`, es decir **16 pt de margen inferior exacto**; el aire muerto de ~92 pt
  que se midió con el alto inflado anterior ya no existe.
- El truncado de la columna de estado («…3/3 at…») está corregido desde las 22:56
  (`headless/ajustes-atajos.png` muestra «…3/3 atajos.»); con datos reales el
  estado es corto («Registro de atajos: sin comprobar.»).

### Pasada real CAP-03 (toggles y desplegable)

Seis capturas nuevas del Ajustes nativo, un proceso por escena y cerrado por PID.
El gancho de demo gana dos variables que **solo** actúan con `CAPTURADOR_DEMO`:

- `CAPTURADOR_DEMO_TOGGLES=on|off` siembra `auto_hide_panel` en la copia de
  preferencias del demo. Sin la variable, las filas muestran lo cargado.
- `CAPTURADOR_DEMO_CHOICE=tema|idioma|retencion-dias` abre ese desplegable
  después de sincronizar la vista, con el valor actual resaltado. Sin la
  variable (o con un nombre desconocido) no se abre ninguno.

Ninguna de las dos escribe preferencias ni despacha acciones: el demo no emite
`SetStartup`, así que la fila «Iniciar con Windows» refleja el estado **real**
de Windows (en este equipo hay entrada en HKCU\...\Run, por eso sale activada)
y el registro no se modifica. Las dos capturas de toggles varían solo la fila
«Ocultar al perder foco»; las del desplegable muestran la sección Apariencia.

| Archivo | Escena / env | PNG | Bytes |
|---|---|---|---|
| `real/ajustes-toggles-on.png` | `CAPTURADOR_DEMO_TOGGLES=on`, oscuro | 1424×1184 | 117871 |
| `real/ajustes-toggles-off.png` | `CAPTURADOR_DEMO_TOGGLES=off`, oscuro | 1424×1184 | 117831 |
| `real/ajustes-toggles-on-claro.png` | `on` + `CAPTURADOR_DEMO_THEME=claro` | 1424×1184 | 128951 |
| `real/ajustes-toggles-off-claro.png` | `off` + `CAPTURADOR_DEMO_THEME=claro` | 1424×1184 | 128876 |
| `real/ajustes-desplegable-oscuro.png` | `CAPTURADOR_DEMO_CHOICE=tema`, oscuro | 1424×1184 | 86310 |
| `real/ajustes-desplegable-claro.png` | `tema` + `CAPTURADOR_DEMO_THEME=claro` | 1424×1184 | 87888 |

Verificado mirando los PNG: con `on` el knob queda a la **derecha** sobre un
track azul de acento; con `off` queda a la **izquierda** sobre un track gris
neutro, en oscuro y en claro. El desplegable de Tema muestra sus tres opciones
(Oscuro, Claro, Sistema) con una marca de verificación en la actual: «Oscuro» en
la captura oscura y «Claro» en la clara.

Reproducir (sin inyectar entrada; un proceso por captura, cerrado por PID):

```powershell
$env:CAPTURADOR_DEMO="lote"                  # escena del panel; abre Ajustes
$env:LOCALAPPDATA = "$env:TEMP\opencode\cap-03\LocalAppData"   # perfil aislado
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\Capturador" | Out-Null

# 1 y 3: toggles activados (oscuro y claro)
$env:CAPTURADOR_DEMO_TOGGLES="on"; Remove-Item Env:CAPTURADOR_DEMO_THEME -ErrorAction SilentlyContinue
$p = Start-Process .\target\debug\capturador.exe -PassThru
Start-Sleep -Seconds 5
powershell -NoProfile -File docs\capturas\capture-panel.ps1 -Title "Ajustes de Capturador" -Out docs\capturas\real\ajustes-toggles-on.png
Stop-Process -Id $p.Id

$env:CAPTURADOR_DEMO_THEME="claro"           # repite captura con el mismo env de toggles
# 2 y 4: cambia a CAPTURADOR_DEMO_TOGGLES="off" y repite.
# 5: Remove-Item Env:CAPTURADOR_DEMO_TOGGLES; $env:CAPTURADOR_DEMO_CHOICE="tema"
# 6: añade $env:CAPTURADOR_DEMO_THEME="claro" junto a CHOICE="tema".
```

Condiciones: `LOCALAPPDATA` redirigido a `%TEMP%\opencode\cap-03\LocalAppData`
(perfil borrado al terminar), ventana localizada por PID y título con
`EnumWindows`+`GetWindowThreadProcessId`, captura con
`docs\capturas\capture-panel.ps1` (`PrintWindow` `PW_RENDERFULLCONTENT`),
**cero** inyección de entrada y sin `--setup-printscreen`. La huella SHA-256 de
`%LOCALAPPDATA%\Capturador\preferences.json` fue idéntica antes y después, y la
entrada `HKCU\...\Run\Capturador` no cambió.

## `headless/` — render determinista del mismo código Rune

Generadas con `--snap --scene ...` (sin ventana nativa): mismo árbol de UI,
paletas, iconos, fuentes y layouts. Los datos son sintéticos y viven solo en
`%TEMP%\capturador-capturas`. **No son ventanas reales.**

Las `panel-*` y el HUD se regeneraron en la pasada CAP-02 (23:28) con el
build de las 23:23: el HUD salió byte a byte idéntico y las `panel-*` cambiaron
por el tamaño nuevo. Las cuatro de Ajustes que cambió el arreglo del truncado
(`general`, `atajos`, `archivos`, `claro`) se renderizaron a las 22:59.
Galería y pin siguen de las 22:47 (idénticas al re-render de las 23:23).
En la tabla, «tamaño» es píxeles del PNG (`--size` lógico × `--scale`).

| Archivo | Escena / comando | PNG |
|---|---|---|
| `panel-vacio.png` | `--scene vacio --size 660x230` | 1320×460 |
| `panel-uno.png` | `--scene uno --size 660x230` | 1320×460 |
| `panel-lote.png` | `--scene lote --size 660x230` | 1320×460 |
| `panel-seleccion.png` | `--scene seleccion --size 660x230` | 1320×460 |
| `panel-sesion.png` | `--scene sesion --size 660x230` | 1320×460 |
| `panel-claro.png` | `--scene claro --size 660x230` | 1320×460 |
| `panel-modos.png` | `--scene modos --size 660x280` | 1320×560 |
| `panel-combinar.png` | `--scene combinar --size 660x280` | 1320×560 |
| `hud-sesion.png` / `hud-claro.png` | `--scene sesion\|claro --size 350x84 --scale 3` | 1050×252 |
| `ajustes-general.png` … `ajustes-privacidad.png` | `--scene general … privacidad` | 1600×1280 |
| `ajustes-claro.png` | `--scene claro` | 1600×1280 |
| `galeria-lote.png` / `galeria-claro.png` | `--scene lote --size 900x420` (claro: `--theme light`) | 1800×840 |
| `pin-fijada.png` / `pin-claro.png` | `--scene fijada --size 520x380` (claro: `--theme light`) | 1040×760 |

Todas usan también `--scale 2 --settle` (salvo el HUD, `--scale 3`). Los altos
del panel son los constantes actuales: `PANEL_SIZE` 660×230 y
`PANEL_SIZE_EXPANDED` 660×280 (con banda de Recortes: +43 pt → 273/323). Ajustes
se captura al tamaño declarado por su `AppSpec` (800×640), no a un tamaño
ampliado.

Reproducir (una orden por archivo; `CAPTURADOR_SHOT` elige la ventana):

```powershell
$env:CAPTURADOR_SHOT="panel"
.\target\debug\capturador.exe --snap docs\capturas\headless\panel-lote.png --scene lote --size 660x230 --scale 2 --settle
.\target\debug\capturador.exe --snap docs\capturas\headless\panel-modos.png --scene modos --size 660x280 --scale 2 --settle

$env:CAPTURADOR_SHOT="settings"
.\target\debug\capturador.exe --snap docs\capturas\headless\ajustes-general.png --scene general --scale 2 --settle
.\target\debug\capturador.exe --snap docs\capturas\headless\ajustes-claro.png --scene claro --scale 2 --settle

$env:CAPTURADOR_SHOT="hud"
.\target\debug\capturador.exe --snap docs\capturas\headless\hud-sesion.png --scene sesion --size 350x84 --scale 3 --settle
```

`CAPTURADOR_SHOT` acepta `panel`, `settings`, `hud`, `gallery`, `pin`, `toast`
y `printscreen`. Sin `--snap` abre la ventana nativa correspondiente; no
registra atajos ni arranca la bandeja.

### Qué muestra la pasada actual

- **Ajustes (nuevo)**: barra lateral con icono + etiqueta por sección y tarjetas
  de filas de una línea (título, subtítulo, control a la derecha). Verificado a
  ojo y con muestreo de píxeles: el fondo de la barra lateral
  (`rgb 55,57,64` en oscuro, `244,243,239` en claro) difiere del contenido
  (`rgb 30,34,44` / `247,246,242`), es decir, el panel partido en dos columnas
  de `settings_view`, no la parrilla anterior.
- **Panel**: cabecera con marca y contador, botón primario «Capturar», nueve
  acciones por icono, cierre en «×» y estados
  de selección, sesión (insignia «Sesión» + botón Detener) y modos/combinación.
- **HUD, galería y pin**: galería y pin salieron byte a byte iguales.

### Pendiente / no verificable desde aquí

- Las capturas no prueban translucidez, sombra DWM, redondeo nativo, escalado
  DPI real ni el comportamiento de foco: eso depende del compositor y de la
  ventana nativa.
- El cierre en `pointer down` y el hover solo están en el código; las capturas
  son un único fotograma en reposo y no documentan la interacción.
- **HUD y pin reales no son capturables** con el gancho actual de demo (solo
  abre panel y Ajustes, con tema, toggles y desplegable opcionales); sus únicas
  imágenes son las headless. El **aviso flotante** tampoco: `CAPTURADOR_DEMO_TOAST`
  siembra tarjetas pero no abre su ventana (`windowless` sin `open`) y la ventana
  está excluida de captura. La **galería** solo se captura en oscuro por
  `CAPTURADOR_SHOT=gallery`.
- El desplegable solo está capturado en reposo: no documenta la navegación con
  teclado, el hover ni el cierre, y el tema claro del popup se ve porque el demo
  fija `CAPTURADOR_DEMO_THEME`, no porque la preferencia esté guardada.
- `real/panel-antes.png` se conserva como referencia histórica del rediseño; no
  se regenera.

## Dirección visual

- Panel flotante compacto (628×198 lógicos; 628×248 con fila secundaria) sin
  barra de título clásica, esquinas redondeadas, sombra y fondo translúcido.
- Miniaturas reales en fila con selección/hover; contador en la cabecera.
- Acciones por icono con tooltip; «Capturar» es la acción primaria.
- Modos y combinación viven en filas secundarias plegables.
- Paletas oscura y clara propias (`src/panel_theme.rs`), no invertidas.
- Ventana sin activación (`WS_EX_NOACTIVATE`), fuera de Alt+Tab/taskbar, con
  exclusión de captura en uso normal y colocación abajo a la derecha del
  monitor activo.

Límites conocidos: la translucidez real depende del compositor; la sombra
nativa y el redondeo DWM solo están verificados en este Windows 11.
