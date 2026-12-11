# INS-02 — Inno Setup instalado, script revisado (SIN compilar el instalador)

- **Worker:** INS-02 · **Fecha:** 2026-12-08
- **Alcance escrito:** este informe. No se modificó `src/`, `Cargo.toml`, `docs/plan.md`,
  `packaging/` ni ningún archivo de configuración del sistema fuera de lo que hizo el
  instalador de Inno Setup al instalarse.
- **Restricción vigente:** el usuario pidió, durante la tarea, **no generar el .exe del
  instalador**. **No se ejecutó ISCC. No existe `packaging\out\`.**

## 1. Inno Setup: instalado

Autorizado expresamente por el usuario. Comando ejecutado, literal:

```powershell
winget install --id JRSoftware.InnoSetup -e --accept-source-agreements --accept-package-agreements
```

Salida real (exit code 0):

```text
Encontrado Inno Setup 6 [JRSoftware.InnoSetup] Versión 6.7.3
Descargando https://github.com/jrsoftware/issrc/releases/download/is-6_7_3/innosetup-6.7.3.exe
El hash del instalador se verificó correctamente
Iniciando instalación de paquete...
Instalado correctamente
```

- **Sin UAC y sin elevación:** winget eligió el paquete por usuario y lo instaló en el perfil.
- **Ruta de ISCC:** `C:\Users\Usuario\AppData\Local\Programs\Inno Setup 6\ISCC.exe`
  (1 456 272 bytes).
- **Versión:** **6.7.3** (entrada de desinstalación HKCU:
  `Inno Setup versión 6.7.3`, `InstallLocation = C:\Users\Usuario\AppData\Local\Programs\Inno Setup 6\`).
  El banner sin argumentos imprime «Inno Setup 6 Command-Line Compiler». Nota: los
  recursos de versión del propio `ISCC.exe` están a `0.0.0.0` (los pone el paquete), por eso
  la versión fiable es la de la entrada de desinstalación y el instalador.
- **No está en `Program Files`** ni en `PATH`. Los comandos de
  `docs/instalador.md` y `packaging/README.md` que usan `$env:ProgramFiles\Inno Setup 6`
  **fallarán en esta máquina**; hay que usar la ruta de `%LOCALAPPDATA%`.
- `Languages\Spanish.isl` presente (24 329 bytes) → `MessagesFile: "compiler:Languages\Spanish.isl"` resuelve.
- Requisito del proyecto `Inno Setup >= 6.3` (por `x64compatible`): **cumplido** (6.7.3).
- No se ejecutó `ISCC.exe` con ningún `.iss`. La única invocación fue `ISCC.exe` sin
  argumentos para leer el banner (exit 1, imprime uso); no escribe archivos.
  Verificado: `Get-Process ISCC,Compil32` vacío en todo momento.

## 2. Comando exacto para compilar (cuando el usuario lo autorice)

Desde la raíz del repositorio, con el binario release ya construido:

```powershell
cd C:\Users\Usuario\Desktop\capturador
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" packaging\capturador.iss
```

- **Salida esperada:** `C:\Users\Usuario\Desktop\capturador\packaging\out\Capturador-0.1.0-x64-setup.exe`
  (`OutputDir=out` relativo a `SourceDir` = carpeta del `.iss`; `OutputBaseFilename=Capturador-{#AppVersion}-x64-setup`).
- **Código de salida esperado:** 0 («Successful compile»). Con errores, ISCC devuelve ≠ 0 y
  no genera artefacto.
- **No requiere red.** No requiere admin.
- Alternativa equivalente: `& "…\Inno Setup 6\Compil32.exe" /cc packaging\capturador.iss`.

### Estado del binario release (dato, no acción nueva)

- Antes de la corrección del usuario se lanzó `cargo build --release --locked`, porque
  `target\release\capturador.exe` (13:35) era anterior a 15 archivos de `src/*.rs`
  (hasta 22:13). Terminó con **exit 0** en 18,30 s (solo warnings del crate).
- `target\release\capturador.exe`: **35 876 352 bytes (34,2 MB)**, 2026-12-08 22:14:24,
  SHA-256 `CABF642B18EDF4742438C3D0AB36F032553283860ECC1EDAE4751C973558F779`.
- **No se lanzó ninguna compilación adicional** después de la corrección.

## 3. Revisión del script `packaging\capturador.iss` (estática, sin compilar)

Fichero: 8 987 bytes, UTF-8 **con BOM**, 178 líneas, **fin de línea LF** (ver riesgo R1).

### Estructura

Secciones en orden: `[Setup] → [Languages] → [Tasks] → [Files] → [Icons] → [Run] → [Code]`.
Sin secciones desconocidas, sin secciones duplicadas, sin claves duplicadas dentro de
`[Setup]`. Las repeticiones de `Name`/`Source`/`Filename` en `[Tasks]`/`[Files]`/`[Icons]`/`[Run]`
son entradas distintas (sintaxis posicional de Inno), no errores.
Comillas dobles balanceadas en todas las líneas no comentadas; comillas simples
balanceadas en `[Code]`; `begin`/`end` de `[Code]` cuadran (6/6). Sin rutas absolutas.

### Comprobaciones del encargo

| Comprobación | Resultado |
|---|---|
| `PrivilegesRequired=lowest` | OK |
| `PrivilegesRequiredOverridesAllowed=` (vacío, sin cambio a todos los usuarios) | OK |
| `DefaultDirName={localappdata}\Programs\Capturador` + `DisableDirPage=yes` | OK |
| Instancia en ejecución: `AppMutex=Local\Capturador.Phase1.9d018c` | OK — coincide con `src/platform.rs` |
| `CloseApplications=no` / `RestartApplications=no` | OK |
| `ArchitecturesAllowed=x64compatible` + `ArchitecturesInstallIn64BitMode=x64compatible` + `MinVersion=10.0` | OK (exige ISCC ≥ 6.3; hay 6.7.3) |
| `OutputDir=out` / `OutputBaseFilename=Capturador-{#AppVersion}-x64-setup` | OK |
| `AppVersion` = 0.1.0 = `Cargo.toml` | OK, coincide |
| `VersionInfoVersion={#AppVersion}.0` = 0.1.0.0 | OK |
| `AppId={{011FDBB7-79A0-400B-926D-066F11E14811}` (llave escapada) | OK, estable |
| `SignTool`/`SignedUninstaller` ausentes o comentados | OK (sin firma) |
| `[Languages]`: solo `Spanish.isl` | OK, existe en la instalación de Inno |

### `[Tasks]` — Impr Pant marcada solo en el instalador

```text
printscreen   → MARCADA por defecto  "Usar Capturador como aplicación predeterminada para Impr Pant (Capturador debe estar abierto)"
desktopicon   → DESMARCADA           "{cm:CreateDesktopIcon}"
```

Sin `unchecked` en `printscreen`, que es exactamente lo que la marca por defecto en Inno
6. `UsePreviousTasks=no` impide que una instalación anterior recuerde la casilla desmarcada,
así que cada instalación vuelve a mostrarla marcada. `src/` no lee ni escribe esta tarea,
y el flag tampoco persiste estado: el ajuste de Windows solo cambia si el usuario lo toca.

### `[Files]` — orígenes verificados (existen todos)

```text
..\target\release\{#AppExeName}  → EXISTE (35 876 352 bytes)  DestDir {app}  ignoreversion
TERCEROS.txt                    → EXISTE  DestDir {app}
licenses\*                      → EXISTE (14 archivos)  DestDir {app}\licenses  recursesubdirs createallsubdirs
impr-pant-guia.txt              → EXISTE  DestDir {app}  DestName Guia-ImprPant.txt
```

`SourceDir` no está declarado negativamente, así que Inno usa la carpeta del `.iss`:
`..\target\release\...` resuelve a `C:\Users\Usuario\Desktop\capturador\target\release\capturador.exe`.
Sin rutas absolutas, sin `flags: overwritereadonly` innecesarios.

### `[Icons]` — accesos

```text
{group}\Capturador                                  → {app}\capturador.exe
{group}\Guía de Impr Pant                            → {app}\Guia-ImprPant.txt  IconFilename {app}\capturador.exe
{group}\{cm:UninstallProgram,Capturador}            → {uninstallexe}
{autodesktop}\Capturador  (Tasks: desktopicon)      → {app}\capturador.exe
```

La guía fija `IconFilename` al ejecutable (sin eso, Inno pondría el icono del editor de
	exto). No hay `.ico` de marca, así que no se declara `SetupIconFile`: instalador,
accesos y desinstalador usan el icono genérico del `.exe`. `UninstallDisplayIcon={app}\capturador.exe`.

### `[Run]` — cableado de Impr Pant

```text
1) Filename {app}\{#AppExeName}  Parameters "--setup-printscreen"  Tasks: printscreen
   Flags: postinstall nowait skipifsilent
2) Filename {app}\{#AppExeName}  (sin parámetros)  Flags: postinstall nowait skipifsilent unchecked
```

- La entrada 1 solo se ofrece si la tarea `printscreen` sigue marcada; `skipifsilent` evita
  cualquier ejecución en instalación silenciosa. `postinstall nowait` no bloquea el cierre.
- Coincide con el código: `src/main.rs` compara el argumento exacto `"--setup-printscreen"`
  y llama a `printscreen_setup::run()` (ambos verificados por grep).
- La entrada 2 («Abrir Capturador para comprobar Impr Pant») aparece siempre pero
  **desmarcada** (`unchecked`): no automatiza nada. Es la vía para la prueba física, porque
  el proceso de la guía termina al cerrar sus diálogos.
- `[Run]` no contiene `ms-settings:`: Configuración se abre desde la propia guía al pulsar
  el botón. Ninguna entrada escribe el ajuste de Impr Pant.

### Desinstalación — no toca ajustes ajenos

- **Sin `[Registry]`**, **sin `[UninstallDelete]`**, sin `[InstallDelete]`, sin `[UninstallRun]`.
- `[Code]` contiene **una sola** escritura de registro, y es un borrado condicionado:
  ```pascal
  Expected := '"' + ExpandConstant('{app}\capturador.exe') + '"';
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Capturador', RunValue) then
    if CompareText(RunValue, Expected) = 0 then
      RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Capturador');
  ```
  Solo borra `Run\Capturador` si su valor es **exactamente** este ejecutable; un valor
  homónimo de otra ruta no se toca.
- No hay ningún `RegWrite*`. La cadena `PrintScreenKeyForSnippingEnabled` **no aparece** en el
  script (ni se lee ni se escribe), y no se menciona Recortes ni `Win+Mayús+S` como acción.
- No se borra `%LOCALAPPDATA%\Capturador` (datos de usuario).
- Un Inno crea únicamente su entrada ARP documentada en
  `HKCU\...\Uninstall\{011FDBB7-…}_is1` y los `unins000.*`.

### `[Code]` — páginas

`InitializeWizard` crea `CreateOutputMsgPage(wpSelectTasks, …)` (explicación tras la página de
tareas). `ShouldSkipPage` la oculta si la tarea `printscreen` no está marcada. Texto de la
página: qué hace, que el instalador no cambia nada, cómo comprobarlo, cómo revertirlo y que
si no se quiere tocar Windows se desmarque la casilla. No anuncia éxito.

## 4. Riesgos y observaciones (sin bloqueo identificado)

- **R1 — fin de línea LF en el `.iss`.** Inno 6 acepta LF; no se pudo confirmar en esta
  máquina porque no se compiló (restricción del usuario). Si ISCC se queja de líneas, la
  corrección mínima permitida es convertir el `.iss` a CRLF (mismo contenido).
- **R2 — rutas de la documentación.** `docs/instalador.md` y `packaging/README.md` dan
  `$env:ProgramFiles\Inno Setup 6\ISCC.exe`; en esta máquina ISCC está en
  `%LOCALAPPDATA%\Programs\Inno Setup 6`. Conviene actualizar ambos documentos (fuera de
  este encargo) y desbloquear I-02 en `docs/instalador.md` cuando se compile.
- **R3 — versión de Inno nueva (6.7.3 vs «6.4.x recomendado»).** `x64compatible`,
  `PrivilegesRequiredOverridesAllowed`, `UsePreviousTasks`, `WizardStyle=modern`,
  `Compression=lzma2/max` siguen siendo válidos en 6.7; no se detectó directiva retirada.
  Aun así, la comprobación definitiva es compilar.
- **R4 — sin firma:** SmartScreen puede avisar; documentado, no es un defecto.
- **R5 — límite funcional ya documentado:** `--setup-printscreen` muestra la guía y termina;
  no mantiene el registro de Impr Pant. Para la prueba física hay que abrir Capturador.

## 5. Confirmación explícita

- **No se compiló el instalador.** Cero invocaciones de `ISCC.exe` con un `.iss`.
- **No se generó ningún artefacto.** `packaging\out\` **no existe** (se comprobó antes y
  después; no había nada que borrar).
- **Ningún proceso ISCC/Compil32 quedó en ejecución.**
- No se ejecutó ningún instalador generado (no hay), no se instaló el producto.
- No se cambió ningún ajuste de Windows ni se escribió `PrintScreenKeyForSnippingEnabled`;
  el único cambio en el sistema es la instalación de Inno Setup 6.7.3 hecha por winget,
  autorizada por el usuario.
- No se modificaron `src/`, `Cargo.toml`, `docs/plan.md` ni archivos de `packaging/`.

## 6. Pendiente

1. Usuario: autorizar la compilación y ejecutar el comando de §2 (o pedirlo al hub).
2. Tras compilar: `Get-Item`/`Get-FileHash` del artefacto y actualizar
   `docs/instalador.md` (I-02) y `packaging/README.md` con la ruta real de ISCC.
3. Sigue sin probarse la instalación, la desinstalación, el flujo físico de Impr Pant
   ni la ausencia de UAC en cuenta estándar (I-03 a I-22).

## 7. Estado tras corrección

Corrección del usuario recibida al terminar la compilación de Inno Setup: **no
generar el `.exe` del instalador**. Estado resultante, verificado:

- **Inno Setup instalado:** 6.7.3, por usuario, vía
  `winget install --id JRSoftware.InnoSetup -e --accept-source-agreements --accept-package-agreements`
  (exit 0, sin UAC).
- **ISCC:** `C:\Users\Usuario\AppData\Local\Programs\Inno Setup 6\ISCC.exe`
  (`%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`), 1 456 272 bytes;
  `Languages\Spanish.isl` presente. No está en `Program Files` ni en `PATH`.
- **Script validado** sin compilar: secciones bien formadas, sin secciones
  desconocidas ni claves duplicadas en `[Setup]`, comillas y `begin/end`
  balanceados, sin rutas absolutas, los 4 orígenes de `[Files]` existen,
  `AppMutex` coincide con `src/platform.rs`, `AppVersion` coincide con
  `Cargo.toml`, `printscreen` marcada por defecto solo en el instalador,
  `[Run]` con `--setup-printscreen` + `skipifsilent`, y desinstalación sin
  `[Registry]`/`[UninstallDelete]` que solo borra `Run\Capturador` si apunta a
  esta instalación.
- **Cero artefactos generados:** `packaging\out\` **no existe**; ninguna
  invocación de `ISCC.exe` con un `.iss`; ningún proceso ISCC/Compil32 vivo;
  no se compiló release nueva después de la corrección y no se tocó `src/`.
- **Docs actualizados (fuera de `src/`):** `docs/instalador.md` y
  `packaging/README.md` recogen la ruta real de ISCC, el comando exacto, la
  salida esperada y que la compilación está pendiente de autorización.

### Release desfasada

`target\release\capturador.exe` es del **2026-12-08 22:14:24** (35 876 352
bytes). Después de esa hora se modificaron, al menos:

```text
src\platform.rs         22:16:47
src\settings_view.rs    22:15:59
src\ocr.rs              22:15:55
src\capture_modes.rs    22:15:49
src\panel_activation.rs 22:15:41
src\panel_click_diag.rs 22:14:54
```

Por tanto **el binario release quedó desfasado** respecto a `src/`: cuando el
usuario autorice el empaquetado hay que ejecutar primero
`cargo build --release --locked` y solo después `ISCC.exe`, para no publicar un
instalador con código anterior a estos cambios.
