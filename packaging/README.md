# Instalador de Capturador (Inno Setup 6)

Artefacto elegido: **Inno Setup 6 por usuario**, con script
[`capturador.iss`](capturador.iss). Instala en
`%LOCALAPPDATA%\Programs\Capturador` sin administrador, funciona sin red una
vez descargadas las dependencias de compilación y genera una entrada de
desinstalación estándar.

## Estado de esta entrega

- Script revisado a mano y con un parser de secciones propio (INS-02); la tarea
  de Impr Pant ejecuta el flag `--setup-printscreen`, ya implementado en
  `src/main.rs` y `src/printscreen_setup.rs`.
- **El binario release está recompilado**: `target\release\capturador.exe`
  (0.1.0, x64). Su tamaño y SHA-256 cambian en cada compilación; se miden con
  `Get-Item`/`Get-FileHash` (ver «Verificación del artefacto»). No se fijan
  cifras aquí.
- **Inno Setup 6.7.3 está instalado** en este entorno (por usuario, vía
  `winget install --id JRSoftware.InnoSetup`, sin UAC). `ISCC.exe` está en
  `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`.
- **El instalador está compilado** (2026-12-11; recompilado el 2026-12-12 con
  el icono de marca; Inno Setup 6.7.3, «Successful compile», sin avisos):
  `packaging\out\Capturador-0.1.0-x64-setup.exe`. `out\` no se versiona y
  cada compilación produce un artefacto distinto: tamaño y SHA-256 se miden en
  cada build. Las cifras publicadas y verificadas de la pre-release `v0.1.0-rc1`
  están en
  [`../docs/release-notes-0.1.0-rc1.md`](../docs/release-notes-0.1.0-rc1.md).
- **Selector de idioma**: English preseleccionado y Spanish disponible;
  `LanguageDetectionMethod=none` fuerza English aunque Windows esté en
  español.
- **Instalación y desinstalación silenciosas verificadas en este equipo**
  (2026-12-11, tarea de Impr Pant desmarcada, `/LANG=english` y
  `/LANG=spanish`): ExitCode 0 en todas, con la carpeta, los accesos y la
  entrada ARP creados y eliminados correctamente.
  `PrintScreenKeyForSnippingEnabled` siguió en 0x0, no se creó
  `HKCU\Software\Capturador\PrintScreen`, `HKCU\...\Run\Capturador` quedó
  intacto y los datos de `%LOCALAPPDATA%\Capturador` no se modificaron.
- **El resto del flujo interactivo no está probado**: el selector de idioma
  sí se inspeccionó (primera ventana, English preseleccionado), pero la
  comprobación física de Impr Pant, la matriz M-06, la firma Authenticode y
  Windows 10/ARM64 siguen pendientes y no se marcan como probados.
- **El icono de marca está integrado** (2026-12-12): el ejecutable lleva el
  `.ico` oficial como recurso, el instalador y el desinstalador usan
  `SetupIconFile` y los accesos toman el icono del ejecutable. El artefacto se
  recompiló con ISCC sin errores; el icono se verificó extrayéndolo del
  ejecutable y del instalador.
- No se ha modificado `Cargo.toml`. El único cambio de código es el uso del
  icono de marca en la bandeja y las ventanas (`src\tray_runtime.rs`,
  `src\ui\run.rs`), además de `build.rs`, `packaging\` y la documentación.

## Opciones evaluadas

| Opción | Ventajas | Problemas para este caso | Decisión |
|---|---|---|---|
| **Inno Setup 6 con `PrivilegesRequired=lowest`** | Un solo `.exe`; instalación por usuario en `%LOCALAPPDATA%\Programs`; sin UAC; tareas y páginas propias; desinstalador estándar; compila offline; no exige MSI ni servicios | Requiere Inno Setup en la máquina de build; el instalador no está firmado todavía | **Elegida** |
| WiX / MSI por usuario | Entrada estándar en Aplicaciones; despliegue empresarial | MSI per-user sigue dependiendo de Windows Installer y de validaciones ICE; acciones personalizadas para la guía son frágiles; reparación/auto-reparación y elevación accidental son riesgos; toolchain .NET adicional | Descartada |
| Instalador propio | Control total | Habría que implementar desinstalación, registro ARP, rollback, reemplazo atómico, detección de instancia en uso, accesos directos y firma; mayor superficie de error | Descartada |
| MSIX | Empaquetado moderno | Requiere firma y confianza de certificado, identidad de paquete y política de sideloading; no encaja con un binario sin firmar ni con la instalación offline simple | Descartada para esta fase |

Inno Setup es la opción con menos piezas móviles y la que mejor respeta la
decisión de Fase 1: consentimiento visible en el instalador, que escribe el
interruptor de Windows solo con la tarea marcada (y si la directiva lo
permite) y restaura el valor previo al desinstalar solo si el actual sigue
siendo el escrito por Capturador, sin privilegios de administrador.

## Requisitos

- Windows x64 (el binario es `x86_64-pc-windows-msvc`; en ARM64 se ejecuta con
  emulación x64).
- Rust y Visual Studio Build Tools para producir el ejecutable.
- **Inno Setup 6.3 o superior**, por
  `ArchitecturesAllowed=x64compatible`. En esta máquina hay **6.7.3**,
  instalado por usuario (winget, sin UAC), así que `ISCC.exe` está en
  `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`. En otras máquinas puede
  estar en `C:\Program Files (x86)\Inno Setup 6\ISCC.exe` o
  `C:\Program Files\Inno Setup 6\ISCC.exe`; no se asume que esté en `PATH`.
- Los idiomas `Default.isl` (English) y `Languages\Spanish.isl` que Inno Setup
  incluye. El instalador muestra English por defecto y permite elegir Spanish.
- Para compilar el instalador no hace falta red. Para compilar Rust, las
  dependencias deben estar ya en la caché de Cargo.

## Compilación

Vía reproducible desde la raíz del repositorio:

```powershell
.\packaging\build-installer.ps1
```

El script compila el release (`cargo build --release --locked`), localiza
`ISCC.exe` (parámetro `-Iscc`, instalación por usuario, instalaciones
compartidas o `PATH`), ejecuta el `.iss` y muestra ruta, tamaño y SHA-256 del
artefacto más reciente. `-SkipBuild` reutiliza el release ya compilado.

Alternativa manual, paso a paso:

```powershell
# 1. Binario optimizado.
cargo build --release --locked

# 2. Instalador. Ruta real de ISCC en esta máquina (Inno 6.7.3 por usuario):
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" packaging\capturador.iss
```

Comando exacto, copiable tal cual:

```powershell
cd C:\Users\Usuario\Desktop\capturador
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" packaging\capturador.iss
```

El script usa `SourceDir` = carpeta del `.iss`; por eso `[Files]` referencia
`..\target\release\capturador.exe` y la salida va a `packaging\out\`.

- **Salida esperada:**
  `packaging\out\Capturador-0.1.0-x64-setup.exe`. Exit code 0 con
  compilación correcta; ≠ 0 y sin artefacto si hay error. El tamaño y el hash
  se miden con los comandos de «Verificación del artefacto»; no se repiten
  cifras fijas.
- **Otras rutas posibles** si Inno se instaló para todos los usuarios:
  `"$env:ProgramFiles(x86)\Inno Setup 6\ISCC.exe"` o
  `"$env:ProgramFiles\Inno Setup 6\ISCC.exe"` (ninguna existe aquí).

Verificación del artefacto:

```powershell
Get-Item packaging\out\Capturador-0.1.0-x64-setup.exe |
  Select-Object FullName, Length, LastWriteTime
Get-FileHash packaging\out\Capturador-0.1.0-x64-setup.exe -Algorithm SHA256
```

El hash debe calcularse en la misma máquina de build y guardarse junto al
instalador si se publica. El pipeline de release
([`docs/github-actions-release.draft.yml`](../docs/github-actions-release.draft.yml))
genera el `.sha256`; no se copian hashes a mano en la documentación porque
quedan obsoletos en la siguiente compilación.

## Idiomas del instalador

- El **selector de idioma es la primera página**. **English está
  preseleccionado**; Spanish se elige ahí o con `/LANG=spanish`.
- Instalación silenciosa forzando idioma:
  `setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LANG=english` (o
  `/LANG=spanish`).
- El idioma elegido fija el idioma inicial de la app: se escribe
  `HKCU\Software\Capturador\Language\Installer` (`en`/`es`) y Capturador
  lo usa solo si `preferences.json` no guarda un `language` explícito. Un
  cambio en Ajustes prevalece, Windows es el fallback y el desinstalador borra
  el marcador.
- La preselección no depende del idioma de Windows: `LanguageDetectionMethod=none`
  hace que Inno use el primer idioma de `[Languages]` (English). Con
  `uilanguage` (valor por defecto), un Windows en español preseleccionaría
  Spanish. `UsePreviousLanguage=no` evita que una ejecución anterior cambie la
  preselección.
- Todo el texto propio (tareas, página de consentimiento de Impr Pant, avisos,
  accesos y guía final) está traducido en `[CustomMessages]` para ambos
  idiomas. `impr-pant-guia.txt` es la guía en español e
  `impr-pant-guia-en.txt` la inglesa; se instala la del idioma elegido.

## Estructura de `packaging\` y `out\`

Entradas versionadas:

```text
packaging\
  capturador.iss          Script del instalador
  README.md               Este documento
  icons\                  PNG oficial, build-icons.py y README de procedencia
  windows\                capturador.ico + capturador.rc (recurso del ejecutable)
  impr-pant-guia.txt      Guía mostrada al final y copiada como Guia-ImprPant.txt
  TERCEROS.txt            Avisos de terceros, instalado en la carpeta de la app
  licenses\               Textos de licencias de dependencias principales
  .gitignore              Ignora out/
```

Salida de compilación (no versionada; `packaging\.gitignore` ignora `out/`):

```text
packaging\out\
  Capturador-0.1.0-x64-setup.exe
```

El pipeline de release genera también el checksum (no versionado):

```text
packaging\out\
  Capturador-0.1.0-x64-setup.exe.sha256
```

## Icono de marca

- **Fuente única:** `packaging\icons\capturador-36x32.png`, copia byte a byte
  del icono oficial publicado por el repositorio compartido de guías. SHA-256
  `6e2b598584fd88ab6fc5dda18b7f1f2807541f7ae73543759fcaf0a8ce87e800`.
  Procedencia y detalle en `packaging\icons\README.md`.
- **Derivados:** `python packaging\icons\build-icons.py` (Python + Pillow)
  comprueba el hash y regenera el `.ico` de Windows, los PNG hicolor de Linux,
  el SVG con la misma cuadrícula, los PNG de bandeja y el icono de ventana.
  Lienzo cuadrado, dibujo centrado, proporción intacta y vecino más próximo.
- **Ejecutable:** `packaging\windows\capturador.rc` declara
  `1 ICON "capturador.ico"`; `build.rs` lo compila con `rc.exe` (variable
  `RC`, `PATH` o Windows SDK) y pasa el `.res` al enlazador MSVC. En otros
  objetivos no hace nada y el build no depende de Windows SDK.
- **Instalador:** `SetupIconFile=windows\capturador.ico` en
  `capturador.iss` (ruta relativa a `SourceDir`). `UninstallDisplayIcon`
  apunta al ejecutable, que ya lleva el icono.
- **Ventana y bandeja:** `src\assets\app-icon-256.png` se pasa a
  `rune::set_app_icon` antes de arrancar Rune, y
  `src\assets\tray-{16,24,32}.png` se decodifican para la bandeja.

## Qué hace el instalador

- Instala `capturador.exe` en `{localappdata}\Programs\Capturador`. La página
  de carpeta está deshabilitada (`DisableDirPage=yes`): la ruta por usuario es
  fija para evitar instalaciones accidentales fuera del perfil.
- Copia `Guia-ImprPant.txt`, `TERCEROS.txt` y `licenses\`.
- Crea accesos en el menú Inicio y, solo si se marca la tarea, en el
  escritorio. Los accesos usan el icono de marca embebido en el ejecutable;
  el instalador y el desinstalador usan `SetupIconFile`.
- Registra la desinstalación en la clave documentada de Inno bajo
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall` (nombre derivado
  del `AppId`, sufijo `_is1`). No crea servicios, tareas programadas, claves de
  asociación de archivos, entradas de `PATH` ni telemetría.
- Comprueba la instancia en ejecución con `AppMutex` y no fuerza el cierre de
  aplicaciones (`CloseApplications=no`).
- Si la tarea `printscreen` sigue marcada, escribe
  `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0` y, antes,
  guarda el valor previo en `HKCU\Software\Capturador\PrintScreen`
  (migrando la clave antigua `...\Installer` si existía). No escribe si la
  directiva `MakePrintScreenKeyYieldable` bloquea, si el valor ya era 0 o si
  hay un cambio activo previo. Si la tarea se desmarca no escribe nada ni crea
  respaldo (en silencio se aplican las tareas por defecto, salvo
  `/TASKS="!printscreen"`). Tras escribir, `[Code]` relee el valor y la
  directiva, y avisa si Windows retendrá la tecla.
- Si la tarea sigue marcada, tras instalar ofrece ejecutar
  `capturador.exe --setup-printscreen` (guía de Impr Pant). El flag no escribe
  el ajuste de Windows.
- Al desinstalar, `[Code]` restaura el valor previo del interruptor (o lo
  elimina si no existía) **solo si el actual sigue siendo el escrito por
  Capturador**, y solo entonces limpia el respaldo; si no coincide o no se
  puede leer, no toca el valor y avisa (en silencio lo deja en el log).
  También consulta
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Capturador` y borra ese
  valor **solo si coincide exactamente** con `"<carpeta de instalación>\capturador.exe"`
  o con esa misma ruta seguida de ` --background`, es decir, si lo creó esta
  instalación. Un valor con el mismo nombre que apunte a otro ejecutable no se
  toca.

### Qué no hace

- No pide administrador ni permite cambiar a una instalación para todos los
  usuarios (`PrivilegesRequired=lowest`, sin overrides).
- No modifica el interruptor de Windows de Impr Pant si la tarea se desmarca,
  no toca Recortes y no altera `Win+Mayús+S`.
- No instala servicios, controladores, tareas programadas ni extensiones de
  shell.
- No escribe otras preferencias de Windows ni claves propias aparte del
  interruptor de Impr Pant, su respaldo y la entrada de desinstalación que crea
  Inno.
- No borra datos de usuario al desinstalar.

## Flujo de Impr Pant

La tarea `printscreen` se muestra en la página de tareas, **marcada por
defecto** y desmarcable. Inno solo marca por defecto las tareas que no llevan
`unchecked`. Si el usuario la deja marcada:

1. Aparece una página de explicación (creada con `CreateOutputMsgPage`)
   después de la página de tareas y antes de instalar. Explica qué hace, cómo
   comprobarlo físicamente y cómo revertirlo. Si se desmarca, la página se
   omite (`ShouldSkipPage`).
2. Al terminar, la página final muestra la guía (`InfoAfterFile`) y, marcada
   por defecto, una casilla que ejecuta `capturador.exe --setup-printscreen`.
   El flag no lee ni escribe el interruptor (lo escribió `[Code]` con la
   tarea marcada): abre Configuración solo cuando el usuario pulsa «Abrir
   Accesibilidad», pide una prueba física y no anuncia éxito.
3. También se ofrece, desmarcado, abrir Capturador para hacer la prueba física
   (la app solo intercepta Impr Pant mientras está abierta).

La guía no anuncia éxito: indica que el instalador no puede confirmar que la
tecla llegue a Capturador y que hay que probarla con otra aplicación enfocada.
Revertir consiste en cerrar Capturador y volver a activar el interruptor de
Windows, o desinstalar (que restaura el valor previo o lo elimina solo si el
actual sigue siendo el escrito por Capturador). También se puede revertir
desde Ajustes de Capturador → Atajos de teclado → Impr Pant en Windows
(«Restaurar ajuste»), con la misma regla condicionada; en una actualización se
conserva el respaldo original.

### Flag `--setup-printscreen`

El flag está implementado desde la integración del hub:

- `src/main.rs` lo atiende antes de crear ninguna ventana y llama a
  `printscreen_setup::run()`;
- `src/printscreen_setup.rs` explica qué ajusta Windows, abre
  `ms-settings:easeofaccess-keyboard` solo al pulsar el botón, pide comprobar
  físicamente la tecla y no escribe registro, preferencias ni archivos.

El instalador lo lanza con `Parameters: "--setup-printscreen"` sobre
`{app}\capturador.exe` únicamente si la tarea `printscreen` sigue marcada.
`skipifsilent` evita que se ejecute en una instalación silenciosa.

Límite conocido: el proceso que muestra la guía termina al cerrar los
diálogos y no mantiene el registro de Impr Pant; para la prueba física hay que
abrir Capturador y dejarlo abierto (el instalador ofrece esa entrada,
desmarcada). Si se desmarca la tarea, no se abre Configuración, no se lanza el
flag y la configuración existente del usuario queda intacta.

## Instancia en ejecución y actualizaciones

`src\platform.rs` crea el mutex `Local\Capturador.Phase1.9d018c`. El script lo
declara como:

```iss
AppMutex=Local\Capturador.Phase1.9d018c
```

Inno comprueba ese mutex al instalar y al desinstalar. Si Capturador está
abierto, se avisa y no se reemplaza el ejecutable en uso. **Si el nombre del
mutex cambia en el código, hay que cambiarlo también aquí**; de lo contrario la
comprobación deja de funcionar en silencio.

Limitaciones conocidas:

- El mutex es `Local\`: es por sesión interactiva. Otra sesión del mismo equipo
  (otro usuario) no se detecta; tampoco comparte archivos porque la instalación
  es por perfil.
- La comprobación ocurre al arrancar el instalador. Si la app se abre después,
  la copia del `.exe` falla en vez de sobrescribir un archivo en uso; no se
  cierra la app a la fuerza.
- Actualizar es instalar encima con la app cerrada. Si la tarea `printscreen`
  sigue marcada (lo está por defecto) y ya hay un respaldo activo, la
  actualización **no** reescribe el interruptor ni sobrescribe el respaldo; si
  no hay respaldo activo, lo crea antes de escribir. No se borran los datos de
  `%LOCALAPPDATA%\Capturador`.
- El instalador es offline. Las compilaciones con [canal firmado](../docs/actualizaciones.md) pueden actualizar el ejecutable.

## Firma Authenticode (pendiente, opcional)

El artefacto no está firmado. Consecuencias: SmartScreen puede mostrar
«Windows protegió su PC» y algunos antivirus pueden marcar el ejecutable o el
desinstalador. No se debe desactivar SmartScreen ni el antivirus para instalar.
El plan para firmarlo está en la
[política de firma](../docs/code-signing-policy.md).

Pasos cuando exista un certificado y una máquina con acceso al timestamp:

1. Firmar `target\release\capturador.exe` con SHA-256 y timestamp.
2. Configurar en Inno un `SignTool` llamado `signtool` y activar las líneas
   comentadas del script (`SignTool=signtool`, `SignedUninstaller=yes`).
3. Compilar y firmar también el instalador generado.
4. Verificar:

```powershell
Get-AuthenticodeSignature packaging\out\Capturador-0.1.0-x64-setup.exe
```

No se incluye ningún certificado ni contraseña en el repositorio. El timestamp
requiere red en el momento de firmar; no afecta a la instalación offline.

## Licencias de terceros

Las licencias de las dependencias principales (directas y de la cadena PNG)
están en `licenses\` y se instalan con la app. `TERCEROS.txt` resume:

- Rune 0.0.1 (revisión `a32440d…`): MIT, Copyright (c) 2026 Anomaly.
- image 0.25.10, png 0.18.1, fdeflate 0.3.7, miniz_oxide 0.8.9/0.9.1:
  MIT/Apache-2.0 (miniz_oxide también Zlib).
- windows-sys 0.61.2 y windows 0.62.2 (mismos textos): MIT/Apache-2.0.
- Inno Setup 6 es la herramienta de build, no una dependencia de ejecución.

Pendiente antes de una distribución pública:

- Auditoría de todo el árbol transitivo con `cargo-about`/`cargo-deny`; la
  lista está en `Cargo.lock`, pero no se han resuelto todas las licencias.
- La licencia propia ya está incluida: MIT (`LICENSE` en la raíz y
  `license = "MIT"` en `Cargo.toml`).
- Sustituir los avisos por los textos completos que falten si la auditoría
  detecta obligaciones adicionales.

## Limitaciones del artefacto

- **SmartScreen/antivirus**: sin firma ni reputación, el aviso es esperable.
- **Instalación compartida**: `%LOCALAPPDATA%\Programs` es por usuario. Otro
  usuario del equipo no ve esta instalación ni sus accesos; cada uno debe
  instalar por separado. No hay instalación para todos los usuarios ni
  despliegue MSI/GPO.
- **Windows 10**: el proyecto declara Windows 11 como objetivo validado;
  Windows 10 no está validado. `MinVersion=10.0` no bloquea Windows 10.
- **ARM64**: no hay binario nativo; se usa emulación x64.
- **Icono:** el ejecutable, el instalador y el desinstalador usan el icono
  oficial. Si `rc.exe` (Windows SDK) no está disponible en la máquina de
  build, `build.rs` avisa y el ejecutable queda sin recurso de icono; el
  instalador seguiría usando `SetupIconFile`. La ventana lo recibe de Rune
  (`rune::set_app_icon`) con el PNG embebido, no del recurso del ejecutable.
- **Impr Pant**: depende del consentimiento en el instalador, del interruptor
  de Windows y de que no haya otra app o directiva que retenga la tecla. El
  instalador no puede verificarlo.
- **Directivas de equipo**: si `MakePrintScreenKeyYieldable` está deshabilitada
  por administración, Capturador no recibe la tecla. No se cambia esa
  directiva.
- El instalador no consulta versiones en red.

## Verificación manual y aceptación

La checklist completa está en [`../docs/instalador.md`](../docs/instalador.md).
Como mínimo, antes de dar el instalador por válido:

1. Compilar con `ISCC` sin errores y comprobar que el `.exe` de salida existe.
   **Hecho (2026-12-11).**
2. Instalar en una cuenta estándar sin UAC y verificar la ruta por usuario.
   **La ruta por usuario está verificada con la instalación silenciosa; falta
   la instalación interactiva.**
3. Comprobar que la casilla aparece marcada, que la explicación aparece solo
   al dejarla marcada y que se puede desmarcar.
4. Instalar con Capturador abierto: debe bloquearse sin sobrescribir el `.exe`.
5. Probar Impr Pant físicamente con el interruptor de Windows activado y
   desactivado; no se considera probado por el texto de la guía.
6. Desinstalar, comprobar la limpieza de archivos/accesos y que los datos de
   `%LOCALAPPDATA%\Capturador` siguen ahí. **Hecho en silencio (2026-12-11).**
7. Repetir la instalación sin red.

Instalación/desinstalación silenciosa ya verificadas:

```powershell
Start-Process packaging\out\Capturador-0.1.0-x64-setup.exe -Wait -PassThru `
  -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/LANG=english', '/TASKS="!printscreen"'
Start-Process "$env:LOCALAPPDATA\Programs\Capturador\unins000.exe" -Wait -PassThru `
  -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
```

Ambas devolvieron ExitCode 0.

**Estado: Inno Setup 6.7.3 está instalado, el instalador está compilado
(2026-12-11) y la instalación/desinstalación silenciosa sin la tarea de Impr
Pant está verificada en este equipo en English y Spanish. El selector de
idioma se inspeccionó interactivamente: es la primera ventana y English está
preseleccionado. Siguen pendientes el resto del flujo interactivo, la matriz
M-06 de Impr Pant (consentimiento y prueba física), la firma Authenticode y
la validación en Windows 10/ARM64.**

## Mantenimiento

- Subir la versión en `Cargo.toml` y en `#define AppVersion` del `.iss` (son
  dos sitios; no se leen automáticamente).
- No cambiar `AppId` entre versiones.
- Mantener sincronizado el nombre del mutex con `src\platform.rs`.
- Actualizar `TERCEROS.txt` y `licenses\` al cambiar dependencias.
- El icono se regenera con `python packaging\icons\build-icons.py` desde
  `packaging\icons\capturador-36x32.png` (PNG oficial, SHA-256 documentado
  en `packaging\icons\README.md`). No editar a mano los derivados.
- La tarea `printscreen` ejecuta `--setup-printscreen`; si el flag cambia de
  nombre o se elimina en `src/main.rs`, actualizar `[Run]`. El proceso de la
  guía no mantiene la app abierta: la prueba física requiere abrir Capturador.
- La escritura del interruptor de Impr Pant y su respaldo están en `[Code]`
  del `.iss`; si cambia la clave o el flujo, actualizar también
  `docs/instalador.md`.
