# INS-01 — Instalador Inno Setup compilable y verificado (estático)

- **Worker:** INS-01 · **Sesión:** `ses_da88d1e99ffe3ep0O72FRXRUC8`
- **Fecha:** 2026-12-08
- **Alcance escrito:** `packaging/` y `docs/instalador.md`. No se tocó `src/`,
  `Cargo.toml`, `docs/plan.md` ni `docs/pruebas.md`.
- **Resultado:** script actualizado y revisado; **instalador NO compilado**
  porque `ISCC.exe` no está instalado. No se descargó ni instaló nada, no se
  ejecutó el instalador y no se modificó el registro ni ajustes de Windows.

## 1. Hallazgos

1. **El flag ya existe** (el comentario del `.iss` estaba obsoleto). `src/main.rs:77`
   compara el argumento exacto `--setup-printscreen` antes de crear ventanas y
   llama a `printscreen_setup::run()`. El binario release contiene la cadena
   (offset 26 318 071), así que la release actual sí lo soporta.
2. **ISCC no está instalado.** Comprobado: `C:\Program Files (x86)\Inno Setup 6\ISCC.exe`,
   `C:\Program Files\Inno Setup 6\ISCC.exe`,
   `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`, `PATH`, entradas de
   desinstalación HKLM/HKCU y búsqueda acotada en `C:\` (profundidad 3) y
   `Downloads`. Sin resultados.
3. **La release existe pero es anterior a los últimos cambios de otros workers.**
   `target\release\capturador.exe`: 35 748 864 bytes, 2026-12-08 13:35,
   SHA-256 `8EA716F5E5520E29C203E0CDF15E9060CFDF5438CFDD06BAB47F7CD9B1B8F151`.
   `src/*.rs` tiene mtimes de 22:05; antes de publicar hay que recompilar.
4. **Icono:** no hay `.ico` de marca en el repositorio. No se declara
   `SetupIconFile`; los accesos usan el icono del ejecutable y el de la guía se
   fijó explícitamente a `{app}\capturador.exe` para no mostrar el icono del
   editor de texto. Queda como limitación documentada.
5. **Desinstalación segura:** no hay `[Registry]` ni `[UninstallDelete]`. El
   único borrado de registro es `HKCU\...\Run\Capturador` y solo si el valor
   es exactamente `"<app>\capturador.exe"` (comparación sin distinguir
   mayúsculas). No toca `PrintScreenKeyForSnippingEnabled`, Recortes, otras
   entradas de `Run` ni `%LOCALAPPDATA%\Capturador`.
6. **Cableado verificado:** `[Run]` usa `{app}\{#AppExeName}` con
   `Parameters: "--setup-printscreen"`, condicionado a `Tasks: printscreen` y
   `skipifsilent`. `{#AppExeName}` = `capturador.exe`.
7. **Límite del flujo:** `--setup-printscreen` muestra los diálogos y termina;
   no mantiene el proceso de captura ni el registro de Impr Pant. La guía pide
   abrir Capturador y dejarlo abierto para la prueba física; el instalador deja
   una entrada desmarcada «Abrir Capturador para comprobar Impr Pant». Si se
   quiere verificar dentro del mismo flujo, el hub tendría que hacer que
   `--setup-printscreen` siga ejecutándose o lance la app normal (fuera de
   `packaging/`).
8. **Salida movida a `packaging\out\`** según el encargo (antes `dist\`);
   `.gitignore` ignora `out/` y conserva `dist/` como histórico.

## 2. Cambios

### `packaging/capturador.iss`

- Cabecera actualizada: flag implementado, sin secciones `[Registry]` ni
  `[UninstallDelete]`, salida a `out/`.
- Eliminado el `#define UseSetupPrintScreenFlag` comentado y el bloque
  `#ifdef/#else`; `[Run]` ahora ejecuta siempre
  `capturador.exe --setup-printscreen` cuando la tarea `printscreen` sigue
  marcada. Se retiró la entrada directa a `ms-settings:` (la abre la guía al
  pulsar el botón).
- `OutputDir=out`.
- `[Tasks]`: comentario aclara que la casilla está marcada por defecto solo en
  el instalador y que `UsePreviousTasks=no` evita recordar una instalación
  anterior.
- `[Icons]`: la guía usa `IconFilename: "{app}\{#AppExeName}"`.
- `[Code]`: texto de la página de explicación actualizado al flujo guiado y a
  «abre Capturador y déjalo abierto»; reversión aclara que desinstalar no cambia
  el interruptor de Windows.
- Sin cambios en `PrivilegesRequired=lowest`, `AppMutex`, rutas, `AppId` ni
  versión.

### `packaging/impr-pant-guia.txt`

- La guía final menciona el diálogo guiado y que abre Configuración solo al
  pulsar «Abrir Accesibilidad».
- Paso 1: abrir Capturador y dejarlo abierto tras la guía.
- Desinstalación: la entrada de inicio automático solo se borra si apunta
  exactamente al ejecutable; desinstalar no cambia el interruptor de Impr Pant
  ni borra Recortes.

### `packaging/README.md`

- Estado real: release existe; ISCC no; instalador no compilado.
- Salida y verificación en `packaging\out\`.
- Sección del flag reescrita (implementado y cableado; límite de proceso que
  termina).
- Mantenimiento y limitaciones alineados; ninguna referencia a `dist/`.

### `packaging/.gitignore`

- Ignora `out/`; mantiene `dist/` como directorio histórico.

### `docs/instalador.md`

- Nuevos «Requisitos» (Win10/11 x64, cuenta estándar, Inno 6.3+).
- «Resultado en este entorno» con tamaño/hash de la release, rutas de ISCC
  comprobadas y ausencia de artefacto.
- «Qué escribe exactamente y qué no»: tabla de archivos, accesos, ARP, `Run`
  y lista explícita de lo que no se toca.
- Flujo de Impr Pant actualizado al flag; cómo revertir la casilla; nota del
  proceso que termina.
- Nueva «Verificación estática del script» sección por sección.
- Checklist: I-01 marcada con evidencia; I-02 marcada como bloqueada por
  ausencia de ISCC; I-08 adaptada al flag.

## 3. Compilación

**No compilado.** No existe `packaging\out\Capturador-0.1.0-x64-setup.exe`.
Comandos exactos cuando haya Inno Setup 6.3+:

```powershell
cargo build --release --locked
& "$env:ProgramFiles\Inno Setup 6\ISCC.exe" packaging\capturador.iss
# Si Inno se instaló solo para el usuario:
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" packaging\capturador.iss
```

Verificación esperada:

```powershell
Get-Item packaging\out\Capturador-0.1.0-x64-setup.exe |
  Select-Object FullName, Length, LastWriteTime
Get-FileHash packaging\out\Capturador-0.1.0-x64-setup.exe -Algorithm SHA256
```

No se descargó Inno Setup (sin red y por instrucción). No se recompiló Rust
porque `target\release\capturador.exe` existe y el encargo solo lo pedía si
faltaba; además hay otros workers compilando.

## 4. Verificación realizada

Hecho:

- Búsqueda de ISCC en las rutas del encargo, `PATH` y registro; negativa.
- Existencia, tamaño, fecha y SHA-256 del release.
- Búsqueda de la cadena `--setup-printscreen` en el binario (presente).
- Lectura de `src/main.rs:70-80`, `src/printscreen_setup.rs`,
  `src/startup.rs` (comando `Run` entrecomillado y sin argumentos) y
  `src/platform.rs` (mutex `Local\Capturador.Phase1.9d018c`).
- Lint estático propio del `.iss`: secciones reales
  `Setup, Languages, Tasks, Files, Icons, Run, Code`; sin `[Registry]` ni
  `[UninstallDelete]`; comillas Pascal balanceadas en `[Code]`; presencia de
  `PrivilegesRequired=lowest`, `PrivilegesRequiredOverridesAllowed=`,
  `ArchitecturesAllowed=x64compatible`, `AppMutex`, `OutputDir=out`,
  `UsePreviousTasks=no` y del cableado exacto de `--setup-printscreen`.
- Comprobación de BOM UTF-8 en `.iss` y `impr-pant-guia.txt`.

No hecho:

- Compilar con `ISCC` (no instalado) → **no hay validación real de sintaxis**.
- Instalar, desinstalar, abrir Configuración o pulsar Impr Pant.
- Probar en Windows 10, ARM64, cuenta estándar real o sin red.
- Firmar el artefacto (no hay certificado).

## 5. Limitaciones y handoff

1. **Hub:** decidir si el flujo guiado debe mantener Capturador abierto. Hoy
   `--setup-printscreen` termina y la prueba física exige abrir la app aparte.
2. **Build:** instalar Inno Setup 6.3+ en la máquina de build (o usar una que
   lo tenga), **recompilar la release** con los cambios actuales y ejecutar
   `ISCC` para generar `packaging\out\Capturador-0.1.0-x64-setup.exe`.
   **Aviso de integración:** `docs/pruebas.md` (otro propietario) todavía cita
   `packaging\dist` en las líneas 557, 568 y 606; el hub debe actualizarlo a
   `out` o decidir volver a `dist`. No se editó por límite de alcance.
3. **Pruebas manuales:** checklist I-02…I-22 en Windows 11 con cuenta
   estándar, sin red, con Capturador abierto/cerrado y el interruptor de
   Windows en ambos estados.
4. **Icono:** aportar `.ico` de marca y declarar `SetupIconFile`; hoy se usa el
   icono del ejecutable.
5. **Firma/licencias:** siguen pendientes como en W2; no se tocaron.

## Resumen (10 líneas)

1. Leí `AGENTS.md`, `docs/swarm-status.md`, `docs/instalador.md` y `packaging/`.
2. El flag `--setup-printscreen` ya está implementado; el comentario del `.iss` estaba obsoleto.
3. Activé el flag en `[Run]` con `{app}\capturador.exe`, tarea `printscreen` y `skipifsilent`.
4. Dejé la casilla de Impr Pant marcada por defecto solo en el instalador y el escritorio desmarcado.
5. Confirmé que no hay `[Registry]` ni `[UninstallDelete]`; la desinstalación solo borra `Run\Capturador` si apunta exacto a esta instalación.
6. La guía del menú Inicio y la explicación se actualizaron; los datos de usuario no se borran.
7. Moví la salida a `packaging\out\` y actualicé `.gitignore`, README y `docs/instalador.md`.
8. `ISCC.exe` no está instalado en este entorno; **no se compiló el instalador** y no se descargó nada.
9. La release existe (35 748 864 bytes, SHA-256 `8EA716F5…`) y contiene el flag, pero es anterior a los últimos cambios de `src`.
10. Pendiente del hub: recompilar la release, compilar con Inno 6.3+ y ejecutar las pruebas físicas; el flujo guiado no mantiene la app abierta.
