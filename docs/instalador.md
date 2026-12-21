# Instalador de Capturador

Este documento describe el artefacto de distribución de la Fase 5 y el flujo
de **Impr Pant** durante la instalación. El script está en
[`packaging/capturador.iss`](../packaging/capturador.iss) y las instrucciones
de build en [`packaging/README.md`](../packaging/README.md).

> **Estado:** script compilado con Inno Setup 6.7.3 el 2026-12-11
> (`%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`) e **instalación y
> desinstalación silenciosas verificadas** en este equipo con la tarea de Impr
> Pant desmarcada. El flujo de Impr Pant usa el registro unificado
> `HKCU\Software\Capturador\PrintScreen` con restauración condicional. El flujo
> de Impr Pant **no se probó físicamente** y la matriz M-06 **no se ejecutó**:
> requieren consentimiento del usuario y una máquina Windows real. La
> instalación interactiva y la firma Authenticode siguen pendientes.

## Decisión

Se elige **Inno Setup 6 por usuario** (`PrivilegesRequired=lowest`) frente a
WiX/MSI y a un instalador propio:

- instala en `%LOCALAPPDATA%\Programs\Capturador` sin UAC;
- produce un único `.exe` que funciona offline;
- incluye tareas visibles antes de instalar, páginas propias y un
  desinstalador estándar;
- no necesita MSI, servicios ni acciones personalizadas para abrir una página
  de Configuración;
- escribe una sola preferencia de Windows (el interruptor de Impr Pant) solo si
  se deja marcada la tarea correspondiente, guarda antes su valor previo y lo
  restaura al desinstalar **solo si el actual sigue siendo el escrito por

  Capturador**; Inno añade su entrada documentada de desinstalación
  y, al desinstalar, se limpia el valor de inicio automático de la app si
  apunta a esta instalación (con o sin `--background`).

MSI per-user añade Windows Installer, reparación/auto-reparación, validaciones
ICE y acciones personalizadas frágiles para la guía. Un instalador propio
obligaría a reimplementar desinstalación, rollback, reemplazo atómico y
detección de instancia en uso. MSIX exige firma/confianza de paquete y no
encaja con un binario sin firmar. Detalle comparativo en
[`packaging/README.md`](../packaging/README.md#opciones-evaluadas).

## Requisitos

- **Sistema:** Windows 10/11 **x64**. El binario es `x86_64-pc-windows-msvc`;
  en ARM64 se ejecuta con emulación x64. `MinVersion=10.0` permite Windows 10,
  aunque la validación real del proyecto es Windows 11.
  `ArchitecturesAllowed=x64compatible` bloquea Windows de 32 bits.
- **Instalación:** cuenta estándar, sin administrador; `%LOCALAPPDATA%\Programs`
  debe ser escribible.
- **Build del instalador:** Inno Setup **6.3 o superior** (en esta máquina,
  **6.7.3**) con `Default.isl` y `Languages\Spanish.isl`. No requiere red si
  el binario ya está compilado.
  - En esta máquina la instalación de Inno es **por usuario** (winget
    `JRSoftware.InnoSetup`, sin UAC), por lo que `ISCC.exe` está en
    `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`.
  - En otras máquinas puede estar en `C:\Program Files (x86)\Inno Setup 6\ISCC.exe`
    o `C:\Program Files\Inno Setup 6\ISCC.exe` según cómo se instaló. No se
    asume que esté en `PATH`.

## Idiomas

- `[Languages]`: English primero (`compiler:Default.isl`) y Spanish después
  (`compiler:Languages\Spanish.isl`). `ShowLanguageDialog=yes` muestra el
  selector antes que cualquier otra página.
- English está preseleccionado: `LanguageDetectionMethod=none` usa el primer
  idioma de `[Languages]` y `UsePreviousLanguage=no` evita que una ejecución
  anterior cambie la preselección. Con el valor por defecto `uilanguage`, un
  Windows en español preseleccionaría Spanish.
- En silencio: `/LANG=english` o `/LANG=spanish`.
- **El idioma del instalador fija el idioma inicial de la app.** Al instalar se
  escribe `HKCU\Software\Capturador\Language\Installer` (`REG_SZ`, `en` o
  `es`; no se escribe nada si el idioma no se reconoce). Al arrancar,
  Capturador resuelve: `language` explícito de `preferences.json` > marcador
  del instalador > idioma de la interfaz de Windows > inglés. Un cambio del
  usuario en Ajustes → Idioma prevalece y se guarda; al desinstalar se borra
  solo ese valor (y la clave si queda vacía), sin tocar el respaldo de Impr
  Pant.
- Todo el texto propio se traduce en `[CustomMessages]`; la guía final se
  elige por idioma con `InfoAfterFile` en `[Languages]` y se instala la guía
  correspondiente (`impr-pant-guia.txt` / `impr-pant-guia-en.txt`).

## Artefacto y compilación

Vía reproducible desde la raíz del repositorio:

```powershell
.\packaging\build-installer.ps1
```

El script compila el release (`cargo build --release --locked`), localiza
`ISCC.exe`, ejecuta el `.iss` y muestra ruta, tamaño y SHA-256 del artefacto.
`-SkipBuild` reutiliza el release ya compilado y `-Iscc <ruta>` fuerza una ruta
concreta de `ISCC.exe`.

Pasos manuales equivalentes:

```powershell
cargo build --release --locked
# Ruta real de ISCC en esta máquina (instalación por usuario de Inno 6.7.3):
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" packaging\capturador.iss
```

Comando exacto para esta máquina, copiable tal cual:

```powershell
cd C:\Users\Usuario\Desktop\capturador
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" packaging\capturador.iss
```

- **Salida esperada:** `C:\Users\Usuario\Desktop\capturador\packaging\out\Capturador-0.1.0-x64-setup.exe`
  (`OutputDir=out` relativo a `SourceDir`, que es la carpeta del `.iss`;
  `OutputBaseFilename=Capturador-{#AppVersion}-x64-setup`). Código de salida 0
  si compila; ≠ 0 y sin artefacto si hay error.
- **Alternativas de ruta de `ISCC.exe`** si la instalación es de máquina:
  `"$env:ProgramFiles(x86)\Inno Setup 6\ISCC.exe"` o
  `"$env:ProgramFiles\Inno Setup 6\ISCC.exe"`. Ninguna de las dos existe en
  este entorno.
- **Script reproducible:** `.\packaging\build-installer.ps1` (ver arriba);
  `-SkipBuild` reutiliza el release ya compilado.

- Versión: **0.1.0** (de `Cargo.toml`; el `.iss` la repite en
  `#define AppVersion`).
- Arquitectura: **x64** (`x86_64-pc-windows-msvc`). En ARM64 se ejecuta con
  emulación x64; no hay binario nativo.
- Salida: `packaging\out\Capturador-0.1.0-x64-setup.exe`.
- Inno Setup **6.3+** por `x64compatible`; el instalador ofrece English
  (preseleccionado) y Spanish. Ese idioma fija el de la app al instalarla; un
  cambio explícito en Ajustes prevalece y Windows queda como fallback.
- El instalador no descarga nada y no comprueba actualizaciones.

### Resultado en este entorno (2026-12-11)

- **Inno Setup: instalado** — 6.7.3, por usuario (instalado con
  `winget install --id JRSoftware.InnoSetup -e --accept-source-agreements --accept-package-agreements`,
  exit 0, **sin UAC**). Entrada de desinstalación en HKCU:
  `Inno Setup versión 6.7.3`.
- `ISCC.exe`: `C:\Users\Usuario\AppData\Local\Programs\Inno Setup 6\ISCC.exe`
  (`%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`);
  `Default.isl` y `Languages\Spanish.isl` presentes. **No** está en
  `Program Files` ni en `PATH`.
- `target\release\capturador.exe` y
  `packaging\out\Capturador-0.1.0-x64-setup.exe`: **generados**; ISCC 6.7.3
  terminó con «Successful compile», sin avisos. No se fijan tamaño ni hash:
  cambian en cada compilación y `out\` no se versiona. Se miden con
  `Get-Item`/`Get-FileHash`. Las cifras publicadas y verificadas de la rc1
  están en [`release-notes-0.1.0-rc1.md`](release-notes-0.1.0-rc1.md).
- Para compilar hubo que corregir dos incompatibilidades del `.iss` con Inno
  6.7.3: `UnixNow` usa `GetDateTimeString` (esta versión no expone
  `Now`/`DecodeDate`/`TDateTime`) y `RegDeleteKey` se sustituyó por
  `RegDeleteKeyIfEmpty` en las 2 ocurrencias (ya protegidas por
  `RegistryKeyIsEmpty`).
- No se modificó ningún ajuste de Windows al compilar.

### Verificación realizada (2026-12-11)

Idiomas: el instalador ofrece English (preseleccionado) y Spanish. Las pruebas
silenciosas usaron `/LANG=english` y `/LANG=spanish`, siempre con
`/TASKS="!printscreen"`.

- **Selector de idioma (interactivo, sin instalar)**: al arrancar el
  instalador sin argumentos, la primera y única ventana visible es «Select
  Setup Language»; el combo tiene 2 elementos, `English` y `Español`, con
  English seleccionado (índice 0) en un Windows en español. Se cerró con
  WM_CLOSE y no se instaló nada.
- **Instalación silenciosa English**: ExitCode 0. Se instaló
  `capturador.exe`, `PrintScreen-Guide.txt` (no `Guia-ImprPant.txt`),
  `TERCEROS.txt`, `licenses\`, `unins000.exe` y `unins000.dat`; se crearon
  los 3 accesos del menú Inicio y la entrada ARP «Capturador 0.1.0 (x64)». El
  log registra «Print Screen: task unchecked; the registry is not touched».
- **Instalación silenciosa Spanish**: ExitCode 0. Se instaló
  `Guia-ImprPant.txt` (no `PrintScreen-Guide.txt`) y el log registra
  «Impr Pant: tarea desmarcada; no se toca el registro».
- `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled`: `0x0` antes
  y después en ambas pruebas. No se creó
  `HKCU\Software\Capturador\PrintScreen` y `HKCU\...\Run\Capturador` quedó
  intacto.
- **Desinstalación silenciosa** (`unins000.exe /VERYSILENT
  /SUPPRESSMSGBOXES /NORESTART`) tras cada idioma: **ExitCode 0**. Se
  eliminaron carpeta, accesos y entrada ARP; los datos de
  `%LOCALAPPDATA%\Capturador` quedaron intactos y no quedaron procesos vivos.
- **Pendiente:** el resto del flujo interactivo (casilla marcada, página de
  explicación y flag `--setup-printscreen`), matriz M-06 de Impr Pant con
  consentimiento y prueba física, firma Authenticode y validación en
  Windows 10/ARM64.

## Diseño de la instalación

La ruta es fija (`DisableDirPage=yes`): no se ofrece un selector de carpeta para
no acabar en una ubicación protegida o compartida.

```text
%LOCALAPPDATA%\Programs\Capturador\
  capturador.exe
  Guia-ImprPant.txt
  TERCEROS.txt
  licenses\
  unins000.exe / unins000.dat
```

- Accesos: menú Inicio (`Capturador`, `Guía de Impr Pant`, desinstalar) y,
  opcional y desmarcado, escritorio.
- Desinstalación: Configuración → Aplicaciones → Capturador, o el acceso del
  menú Inicio. No requiere administrador.
- Entrada ARP: clave documentada de Inno en
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall` (derivada del
  `AppId`, sufijo `_is1`).
- Sin servicios, sin tareas programadas, sin asociaciones de archivos, sin
  cambios de `PATH`, sin telemetría y sin comprobaciones de red.
- Todo el trabajo de registro de Impr Pant está en `[Code]` (no hay
  sección `[Registry]`): respalda primero en
  `HKCU\Software\Capturador\PrintScreen`, escribe después el interruptor de
  Impr Pant condicionado a la tarea `printscreen`, y al desinstalar restaura
  **solo si el valor actual sigue siendo el que escribió Capturador**; si no
  coincide, avisa y no lo toca. Inno crea además su entrada documentada de

  desinstalación. Al desinstalar también borra
  `HKCU\...\Run\Capturador` solo si su valor es exactamente
  `"<carpeta de instalación>\capturador.exe"` o esa misma ruta seguida de
  ` --background`; un valor homónimo de otra ruta no se toca.
- Los datos de usuario (`%LOCALAPPDATA%\Capturador`: `preferences.json`,
  `History`, `Clipboard`) **no se borran** al desinstalar. Es deliberado para
  no destruir capturas o historial sin consentimiento; se documenta cómo
  limpiarlos a mano.

### Qué escribe exactamente y qué no

La sección `[UninstallDelete]` solo limpia archivos del actualizador. Escribe estos valores:

| Ubicación | Contenido | Al desinstalar |
|---|---|---|
| `%LOCALAPPDATA%\Programs\Capturador\` | `capturador.exe`, `Guia-ImprPant.txt`, `TERCEROS.txt`, `licenses\`, `unins000.exe`, `unins000.dat` | Se eliminan los archivos instalados y la carpeta si queda vacía |
| `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Capturador\` | `Capturador.lnk`, `Guía de Impr Pant.lnk`, `Desinstalar Capturador.lnk` | Sí |
| `%USERPROFILE%\Desktop\Capturador.lnk` | Solo si se marca `desktopicon` | Sí |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{011FDBB7-79A0-400B-926D-066F11E14811}_is1` | Entrada ARP creada por Inno (nombre, versión, icono, comando de desinstalación) | Sí |
| `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` (DWORD) | `0`, **solo si la tarea `printscreen` sigue marcada** (marcada por defecto; `/TASKS="!printscreen"` la desmarca también en silencio), la directiva no bloquea, el respaldo se creó y no hay un cambio activo previo | Solo si el actual sigue siendo el escrito por Capturador: se restaura el previo o se elimina si no existía, **sin preguntar**. Si no coincide o no se puede leer, no se toca y se avisa (en silencio queda en el log) |
| `HKCU\Software\Capturador\PrintScreen` | `Schema`=1, `Active`, `WasPresent`, `PreviousValue` (solo si `WasPresent`=1), `WrittenValue`=0, `ChangedAt` (segundos desde 1970, diagnóstico), `Origin` (`installer`/`legacy-installer`) y `LastChange` (`applied`/`reverted`/`mismatch`/`unreadable`): respaldo canónico del valor previo | Se limpia solo tras restaurar y verificar, o si el valor ya estaba restaurado. Si no coincide, se conserva (en silencio se marca `Active`=0 con `LastChange`=`mismatch`/`unreadable`) |
| `HKCU\Software\Capturador\Installer` | Clave antigua del respaldo (`WasPresent`, `PreviousValue`) | Se migra a `...\PrintScreen` como `Origin=legacy-installer` y se borra cuando queda vacía; el desinstalador todavía la lee como compatibilidad |

| `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Capturador` | **No lo escribe el instalador**; lo escribe la app si el usuario activa «Iniciar con Windows» | Solo si el valor es exactamente `"<carpeta de instalación>\capturador.exe"` (con o sin ` --background`) |

Desmarcar la casilla de Impr Pant impide la escritura del interruptor y la
creación del respaldo. En una instalación silenciosa se aplican las tareas por
defecto (la casilla está marcada), salvo que se pase
`/TASKS="!printscreen"`; el código no distingue silencioso de interactivo para
decidir, solo para mostrar avisos. Si la directiva del equipo bloquea Impr
Pant, no se escribe el valor de la cuenta (el respaldo existente se conserva o
se migra) y se avisa.

**No toca**, ni al instalar ni al desinstalar:

- Recortes, `Win+Mayús+S`, asociaciones de archivos, `PATH`, servicios,
  tareas programadas ni otras entradas de `Run`/`Uninstall`.
- Otras claves del interruptor de Impr Pant que no sean el DWORD de usuario
  citado; no cambia la directiva de equipo `MakePrintScreenKeyYieldable`
  (solo la lee para decidir y avisar).
- `%LOCALAPPDATA%\Capturador`: preferencias, historial y PNG temporales del
  portapapeles permanecen tras desinstalar.

### Instancia en ejecución

La app crea el mutex `Local\Capturador.Phase1.9d018c` en `src\platform.rs`. El
instalador lo declara como `AppMutex`, de modo que instalar o desinstalar con
Capturador abierto se detiene con un aviso y no se sobrescribe el `.exe` en
uso. `CloseApplications=no` evita que Inno cierre la app a la fuerza.

Límites: el mutex es por sesión y la comprobación ocurre al iniciar el
instalador; si la app se abre después, la copia falla (no se sobrescribe) en
lugar de cerrarla. Otra cuenta del equipo no se detecta, pero tampoco comparte
la instalación porque es por perfil.

## Flujo de Impr Pant en el instalador

La decisión aprobada está en [`fase-1.md`](fase-1.md#decisión-aprobada-para-el-futuro-instalador-impr-pant)
y la evidencia en
[`investigacion.md`](investigacion.md#impr-pant-al-instalar-en-windows-11).

### Casilla y consentimiento

- Página de tareas: **«Usar Capturador como aplicación predeterminada para
  Impr Pant (Capturador debe estar abierto)»**, marcada por defecto y
  desmarcable.
- Si sigue marcada, tras la página de tareas aparece una página de explicación
  antes de instalar. Si se desmarca, la página se omite.
- Esa página explica:
  - Capturador registra Impr Pant solo mientras el proceso está abierto;
  - si la casilla sigue marcada, el instalador escribe el interruptor de
    Windows que abre Recortes (`PrintScreenKeyForSnippingEnabled=0`) solo si
    la directiva lo permite y guarda antes el valor previo en
    `HKCU\Software\Capturador\PrintScreen`; desmarcarla no escribe nada;
  - que al desinstalar se restaura el valor previo (o se elimina si no
    existía) **sin preguntar** solo si el actual sigue siendo el escrito por
    Capturador; si no coincide, no se toca y se avisa;
  - cómo comprobarlo físicamente con otra aplicación enfocada;
  - cómo revertirlo reactivando el interruptor o desinstalando;
  - que el instalador no puede confirmar el resultado: solo relee el valor y
    la directiva de equipo y avisa.
- Al final se muestra la guía (`InfoAfterFile`, también instalada como
  `Guia-ImprPant.txt`) y, marcada por defecto, una casilla que ejecuta
  `capturador.exe --setup-printscreen` (ver más abajo). El flag no lee ni
  escribe la preferencia: la página de Configuración se abre solo si el
  usuario pulsa el botón de la guía.

### Qué no se hace

- No se escribe `PrintScreenKeyForSnippingEnabled` si la casilla está
  desmarcada; el `[Run]` de la guía tampoco lo toca. La evidencia de esa clave
  es observada, no un contrato soportado, así que la escritura es solo una
  ayuda opcional con consentimiento.
- No se desinstala ni se deshabilita Recortes. `Win+Mayús+S` no se modifica.
- No se usa un gancho global de teclado ni un remapeador.
- El instalador solo escribe durante la instalación si la tarea está marcada,
  la directiva no bloquea y no hay un cambio activo previo; en una
  actualización no sobrescribe el respaldo ni reescribe el valor. El arranque
  de la app no toma Impr Pant sin aprobación explícita del usuario: si no la
  da, usa el atajo alternativo (ver [`ajustes.md`](ajustes.md)).
- No se anuncia éxito: la guía dice explícitamente que hay que probar la tecla
  y revisar el estado del registro en el panel de Capturador.

### Flag `--setup-printscreen`

El flag está implementado:

- `src/main.rs` lo detecta antes de crear ninguna ventana y llama a
  `printscreen_setup::run()`.
- `src/printscreen_setup.rs` explica qué ajusta Windows, abre
  `ms-settings:easeofaccess-keyboard` solo al pulsar «Abrir Accesibilidad»,
  pide una comprobación física y no anuncia éxito.
- No escribe registro, preferencias ni archivos; no hay estado «configurado»
  persistente. Reversión: reactivar el interruptor de Windows.

El instalador lo cablea así (solo si la tarea `printscreen` sigue marcada):

```iss
Filename: "{app}\{#AppExeName}"; Parameters: "--setup-printscreen";
  WorkingDir: "{app}"; Description: "..."; Tasks: printscreen;
  Flags: postinstall nowait skipifsilent
```

- `{#AppExeName}` es `capturador.exe`, el mismo nombre de `[Files]`;
  `src/main.rs` compara el argumento exacto `--setup-printscreen`.
- `skipifsilent` evita que se ejecute en instalaciones silenciosas; no se
  automatiza ninguna entrada.
- Si la casilla se desmarca, no se escribe el interruptor, no se abre
  Configuración, no se lanza el flag y la configuración existente del usuario
  queda intacta.

Límite conocido: `--setup-printscreen` muestra los diálogos y **termina**; no
mantiene el proceso de captura ni el registro de Impr Pant. Por eso la guía
pide abrir Capturador y dejarlo abierto antes de la prueba física, y el
instalador ofrece una entrada desmarcada «Abrir Capturador para comprobar Impr
Pant». Si se quiere que la verificación ocurra en el mismo flujo,
`--setup-printscreen` tendría que seguir ejecutándose o lanzar la app normal;
eso no se implementó aquí (fuera de `packaging/`).

### Verificación física (manual, pendiente)

1. Instalar dejando marcada la casilla de Impr Pant y la entrada de la guía.
2. Comprobar en Configuración → Accesibilidad → Teclado que «Usar Impr Pant
   para abrir la captura de pantalla» aparece desactivado (el instalador ya lo
   escribió si se dejó la casilla marcada, no había un cambio activo previo y
   la directiva no lo impedía). Si sigue activo, desactivarlo a mano desde el
   diálogo de la guía («Abrir Accesibilidad»).
3. Abrir Capturador y dejarlo abierto; comprobar en **Ajustes → Atajos de
   teclado** el estado y la entrega de Impr Pant. Si el registro falló, elegir
   otro atajo o revisar el aviso: la app revierte el atajo y muestra el error.
4. Abrir otra aplicación, minimizar Capturador y pulsar Impr Pant.
5. Debe aparecer el selector de Capturador. Si aparece Recortes, no ocurre
   nada o falla el registro, anotar el caso; no se considera configurado.
6. Repetir con el interruptor de Windows activado y desactivado para confirmar
   la diferencia.

### Reversión

- Cerrar Capturador y volver a activar «Usar Impr Pant para abrir la captura
  de pantalla» en Configuración → Accesibilidad → Teclado. No hace falta
  editar el registro. Si vuelves a abrir Capturador, el arranque no toma
  Impr Pant sin aprobación explícita; si no la das, usa el atajo alternativo.
- O desinstalar Capturador: `[Code]` restaura el valor que tenía
  `PrintScreenKeyForSnippingEnabled` antes de la instalación, o lo elimina si
  no existía, **solo si el valor actual sigue siendo el escrito por
  Capturador**, y lo hace sin preguntar; si no coincide, no lo toca y avisa
  (en silencio lo deja en el log). También puedes restaurar desde **Ajustes →
  Atajos de teclado → Impr Pant en Windows** (**Restaurar ajuste**), con la
  misma regla condicionada, o reactivar el interruptor en Configuración de
  Windows.
- Desmarcar la casilla en una instalación posterior no revierte el ajuste ya
  escrito; hay que usar el interruptor de Configuración o desinstalar.
- Si el equipo está administrado, la directiva
  `MakePrintScreenKeyYieldable` deshabilitada impide que las apps intercepten
  la tecla. Capturador no la cambia; es un bloqueo del entorno.

## Verificación estática del script

Revisión manual y con un parser de secciones propio (validado en INS-02).
El script se compiló con ISCC 6.7.3 el 2026-12-11 («Successful compile», sin
avisos) y se instaló/desinstaló en silencio; esta revisión se conserva como
documentación de las decisiones del script, no como sustituto de la
compilación:

- **`[Setup]`**: `PrivilegesRequired=lowest` y
  `PrivilegesRequiredOverridesAllowed=` vacío → sin UAC ni cambio a
  «todos los usuarios». `ArchitecturesAllowed=x64compatible` y
  `ArchitecturesInstallIn64BitMode=x64compatible` (Inno 6.3+).
  `AppMutex=Local\Capturador.Phase1.9d018c` coincide con
  `src\platform.rs`. `CloseApplications=no` / `RestartApplications=no`
  evitan cerrar la app a la fuerza.
- **`[Files]`**: solo el ejecutable, `TERCEROS.txt`, `licenses\` y la guía.
  No copia ni marca para borrar `%LOCALAPPDATA%\Capturador`.
- **`[Icons]`**: menú Inicio (app, guía, desinstalar) y escritorio opcional
  (`unchecked`). La guía usa el icono del ejecutable, que lleva el icono de
  marca. `SetupIconFile=windows\capturador.ico` (relativo a `SourceDir`) da
  el mismo icono al instalador y al desinstalador; `UninstallDisplayIcon`
  apunta a `{app}\capturador.exe`.
- **`[Run]`**: la única entrada con `printscreen` ejecuta
  `{app}\capturador.exe` con `--setup-printscreen` (nombre y flag exactos de
  `src\main.rs`); `skipifsilent` impide la ejecución silenciosa. La entrada
  para abrir la app está desmarcada. Ya no se abre `ms-settings:` directamente
  desde el instalador.
- **`[Registry]`**: **ausente**. La escritura de
  `PrintScreenKeyForSnippingEnabled=0` y del respaldo está en `[Code]`, para
  que la decisión (tarea, directiva, respaldo y cambio activo) se evalúe en un
  único sitio. Inno crea su entrada ARP documentada.
- **`[UninstallDelete]`**: solo los nombres conocidos de `.capturador-updates` y el directorio si queda vacío. No se borran archivos ajenos ni datos de
  usuario.
- **`[Code]`**: `ShouldSkipPage` oculta la explicación si se desmarca la
  tarea. `TakePrintScreen` (en `ssInstall`) migra la clave antigua
  `HKCU\Software\Capturador\Installer`, respalda en
  `HKCU\Software\Capturador\PrintScreen` y solo después escribe `0`; no
  sobrescribe un respaldo `Active=1` ni reescribe el valor en una
  actualización. `CheckPrintScreenAfterInstall` (en `ssPostInstall`) avisa
  según el resultado (aplicado, ya era 0, bloqueado por directiva, cambio
  activo, no verificado o desajuste), salvo en silencio.
  `RestorePrintScreenValue` (en `usPostUninstall`) compara el valor actual con
  `WrittenValue`: si coincide restaura el previo (o lo elimina), relee para
  verificar y solo entonces limpia el registro; si no coincide o no se puede
  leer, no toca el valor y avisa (en silencio deja `LastChange` y

  `Active=0`). `CurUninstallStepChanged` también borra
  `Run\Capturador` solo si el valor es exactamente
  `"<app>\capturador.exe"` o esa ruta seguida de ` --background`; no toca
  Recortes, otras entradas de `Run` ni otras preferencias.
- **Codificación**: `.iss`, `impr-pant-guia.txt` e `impr-pant-guia-en.txt`
  son UTF-8 con BOM; los textos de ambos idiomas se conservan en la
  compilación.

Comprobado además en esta revisión estática: secciones
`[Setup] → [Languages] → [Tasks] → [Files] → [Icons] → [Run] → [Code]`, sin
secciones desconocidas ni claves duplicadas en `[Setup]`, comillas
balanceadas, `begin`/`end` de `[Code]` cuadrados, funciones (incluidas las
auxiliares de registro) declaradas antes de usarse, y los cuatro orígenes de
`[Files]` existen. El `.iss` usa fin de línea LF y compiló sin avisos.

No verificado: instalación interactiva, ejecución del flag
`--setup-printscreen`, matriz M-06 de Impr Pant y firma Authenticode. La
revisión estática no sustituye a las pruebas manuales.

## Licencias

Se incluyen los textos de las dependencias principales (directas y de la
cadena PNG) en `packaging\licenses\` y un resumen en
`packaging\TERCEROS.txt`:

| Componente | Versión | Licencia |
|---|---|---|
| Rune | 0.0.1, rev. `a32440d…` | MIT (Anomaly) |
| image | 0.25.10 | MIT OR Apache-2.0 |
| png | 0.18.1 | MIT OR Apache-2.0 |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 |
| miniz_oxide | 0.8.9 / 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 |
| Inno Setup | 6.3+ (build) | Licencia de Inno Setup; no es dependencia de ejecución |

Capturador se distribuye bajo la licencia MIT (`LICENSE` en la raíz).

Pendiente antes de publicar:

- auditoría de dependencias transitivas (`cargo-about`/`cargo-deny`) sobre
  `Cargo.lock`;
- completar cualquier texto de licencia que la auditoría requiera.

## Firma Authenticode

Pendiente y opcional. El instalador y el ejecutable no están firmados; esto
provoca avisos de SmartScreen y puede activar antivirus. No se debe pedir al
usuario que desactive protecciones.

Cuando haya certificado:

1. Firmar `capturador.exe` (SHA-256, timestamp).
2. Configurar un `SignTool` de Inno llamado `signtool` y activar
   `SignTool=signtool` + `SignedUninstaller=yes` en el `.iss`.
3. Firmar el instalador generado y verificar con
   `Get-AuthenticodeSignature`.

No se guardan certificados ni contraseñas en el repositorio. El timestamp
necesita red al firmar; la instalación sigue siendo offline.

## Limitaciones

- **SmartScreen/antivirus:** esperable sin firma/reputación; no es un defecto
  del instalador.
- **Instalación compartida:** es por usuario. Otro usuario del equipo no ve la
  app ni los accesos y debe instalar por separado. No hay modo «todos los
  usuarios», MSI ni GPO.
- **Windows 10:** no validado; el objetivo declarado es Windows 11.
- **ARM64:** emulación x64, sin binario nativo.
- **Icono:** integrado en el ejecutable (`build.rs` + `rc.exe`) y en el
  instalador (`SetupIconFile`). Sin Windows SDK, el ejecutable se compila sin
  recurso de icono y solo el instalador conserva el suyo; el icono de ventana
  lo aplica Rune desde el PNG embebido.
- **Impr Pant:** depende del interruptor de Windows, de que no haya otra app
  reteniendo la tecla y de que una directiva de equipo no lo impida. El
  instalador no puede verificarlo ni anunciar éxito.
- El instalador no usa la red. La aplicación distribuida con canal firmado sí puede [buscar y preparar versiones](actualizaciones.md).
- **Inno Setup 6.3+** es necesario para `x64compatible`; con 6.2 el script no
  compila.
- **Policy/AV:** si `%LOCALAPPDATA%\Programs` está bloqueado por política o el
  antivirus impide ejecutar el instalador, es un bloqueo del entorno; no se
  resuelve pidiendo elevación ni desactivando protecciones.

## Bloqueos detectados

No se ha encontrado ninguna operación del instalador que requiera
administrador, servicios ni cambios de Windows en tiempo de instalación:

- `%LOCALAPPDATA%\Programs` y `HKCU` son escribibles por la cuenta;
- la desinstalación es por usuario;
- la preferencia de Impr Pant se escribe solo con la tarea marcada y se
  restaura al desinstalar solo si el valor actual sigue siendo el escrito por
  Capturador;
- no hay tareas programadas ni servicios.

Bloqueos externos posibles (no implementados): directiva de equipo que impide
reasignar Impr Pant, política que bloquea `%LOCALAPPDATA%\Programs`, antivirus
o SmartScreen. Se documentan para que no se confundan con fallos del
instalador.

## Checklist de aceptación

**I-01** e **I-02** tienen evidencia en este equipo; la instalación silenciosa
cubre parte de la ruta por usuario, pero el resto de casos interactivos no se
ha ejecutado. Marcar solo con evidencia de una máquina Windows real.

- [x] **I-01** `cargo build --release --locked` produce
      `target\release\capturador.exe` (verificado 2026-12-11).
- [x] **I-02** `ISCC.exe packaging\capturador.iss` termina sin errores y genera
      `packaging\out\Capturador-0.1.0-x64-setup.exe` (verificado 2026-12-11:
      «Successful compile»).
- [ ] **I-03** En una cuenta estándar, el instalador no muestra UAC.
- [ ] **I-04** La única ruta de instalación es
      `%LOCALAPPDATA%\Programs\Capturador` (sin página de carpeta) y no se
      escribe en `Program Files`.
- [ ] **I-05** La casilla de Impr Pant aparece en la página de tareas,
      marcada por defecto y desmarcable.
- [ ] **I-06** Con la casilla marcada, la página de explicación aparece antes
      de instalar; con la casilla desmarcada, se omite.
- [ ] **I-07** La explicación indica qué hace, cómo verificarlo y cómo
      revertirlo, y no afirma que ya esté configurado.
- [ ] **I-08** Al terminar con la casilla marcada, se ofrece ejecutar
      `--setup-printscreen`, que abre Configuración → Accesibilidad → Teclado
      solo al pulsar el botón; no se cambia el ajuste solo.
- [ ] **I-09** Con la casilla desmarcada, no se escribe el interruptor de Impr
      Pant, no se crea respaldo, no se abre Configuración y no se lanza
      `--setup-printscreen`.
- [ ] **I-10** Instalar con Capturador abierto muestra el aviso de instancia en
      ejecución y no reemplaza el `.exe` en uso.
- [ ] **I-11** Instalar con Capturador cerrado actualiza sin borrar
      `%LOCALAPPDATA%\Capturador`.
- [ ] **I-12** Los accesos del menú Inicio abren la app y la guía; el acceso de
      escritorio solo aparece si se marca su tarea.
- [ ] **I-13** Aplicaciones instaladas muestra «Capturador 0.1.0 (x64)» y el
      desinstalador funciona sin administrador.
- [ ] **I-14** No aparecen servicios, tareas programadas ni claves de
      asociación nuevas; además de la clave de desinstalación de Inno, el
      instalador escribe el interruptor de Impr Pant y su respaldo bajo
      `HKCU\Software\Capturador\PrintScreen` (migrando la clave antigua
      `...\Installer` si existía). Al desinstalar se restaura solo si el valor

      actual sigue siendo el escrito por Capturador, y se borra
      `Run\Capturador` únicamente si apuntaba a esta instalación (con o sin
      `--background`).
- [ ] **I-15** Con el interruptor de Windows desactivado, Impr Pant abre el
      selector de Capturador con la app abierta y otra app enfocada.
- [ ] **I-16** Con el interruptor activado, Impr Pant vuelve a abrir Recortes;
      Capturador no lo impide.
- [ ] **I-17** Reactivar el interruptor de Windows (o desinstalar, que restaura
      el valor previo sin preguntar solo si el actual sigue siendo el escrito
      por Capturador) restaura el comportamiento anterior sin editar el
      registro a mano ni reinstalar. Si el valor fue cambiado por el usuario,
      la desinstalación avisa y no lo toca.
- [ ] **I-18** Recortes sigue instalado y `Win+Mayús+S` no cambió.
- [ ] **I-19** Desinstalar con la app cerrada elimina archivos, accesos y
      entrada ARP; los datos de usuario permanecen.
- [ ] **I-20** Instalar y desinstalar sin red funciona con el artefacto ya
      compilado.
- [ ] **I-21** En un equipo ARM64, el instalador se ejecuta en modo x64
      (emulación) o rechaza con un mensaje claro si la arquitectura no es
      compatible.
- [ ] **I-22** Si se firma, `Get-AuthenticodeSignature` valida el ejecutable y
      el instalador; sin firma, el comportamiento de SmartScreen queda
      documentado.
- [ ] **I-23** Con la casilla marcada, el instalador escribe
      `PrintScreenKeyForSnippingEnabled=0` y guarda el valor previo en
      `HKCU\Software\Capturador\PrintScreen`; desmarcada no escribe nada ni
      crea respaldo. En silencio se aplica la tarea por defecto salvo
      `/TASKS="!printscreen"`. En una actualización con `Active=1` no se
      sobrescribe el respaldo ni se reescribe el valor.
- [ ] **I-24** Desinstalar restaura el valor previo (`0` o `1`) o elimina el
      valor si no existía **solo cuando el actual sigue siendo el escrito por
      Capturador**, sin preguntar; si no coincide o no se puede leer, avisa
      (interactivo) o lo deja en el log con `LastChange` y `Active=0`
      (silencioso) y conserva el valor ajeno. El respaldo queda limpio tras
      una restauración verificada.
- [ ] **I-25** Con `MakePrintScreenKeyYieldable=0`, el instalador no escribe
      el valor de la cuenta, avisa y no cambia la directiva de equipo.

## Referencias

- [Especificación y decisión de Impr Pant](fase-1.md)
- [Investigación de Impr Pant al instalar](investigacion.md#impr-pant-al-instalar-en-windows-11)
- [Plan de Fase 5](plan.md#fase-5--configuración-esen-temas-atajos-bandeja-y-distribución)
- [Instrucciones de build y decisiones del artefacto](../packaging/README.md)
