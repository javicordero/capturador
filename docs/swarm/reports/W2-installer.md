# W2 — Instalador por usuario y flujo de Impr Pant

## Alcance y archivos

Escrito únicamente:

- `packaging/capturador.iss` — instalador Inno Setup 6 por usuario.
- `packaging/README.md` — build, estructura, decisiones, firma, licencias y
  limitaciones.
- `packaging/impr-pant-guia.txt` — guía de instalación, verificación y
  reversión (página final e instalada como `Guia-ImprPant.txt`).
- `packaging/TERCEROS.txt` — avisos de terceros.
- `packaging/licenses/` — textos de licencias de dependencias principales,
  copiados de la caché local de Cargo (sin red).
- `packaging/.gitignore` — ignora `dist/`.
- `docs/instalador.md` — documento de distribución y checklist de aceptación.
- Este informe.

No se editaron `src`, `main.rs`, `Cargo.toml`, `ui.rs`, `docs/fase-1.md`,
`docs/plan.md`, `docs/investigacion.md`, `docs/pruebas.md` ni el tablero.
No se compiló Rust y no se cambió ningún ajuste de Windows.

## Decisión

Se elige **Inno Setup 6 con `PrivilegesRequired=lowest`**:

- instalación por usuario en `%LOCALAPPDATA%\Programs\Capturador`;
- sin UAC, sin servicios, sin tareas programadas, sin telemetría;
- un `.exe` offline con tareas visibles, páginas propias y desinstalador;
- no necesita MSI ni acciones personalizadas para abrir Configuración.

Descartadas: WiX/MSI per-user (Windows Installer, reparación, ICE, acciones
personalizadas frágiles), instalador propio (rollback/ARP/reemplazo/firma a
mano) y MSIX (firma/identidad de paquete, no encaja con un binario sin firmar).
La comparación está en `packaging/README.md#opciones-evaluadas`.

## Implementación

- **Tarea `printscreen`** en `[Tasks]`, sin `unchecked`: Inno la marca por
  defecto. Texto: «Usar Capturador como aplicación predeterminada para Impr
  Pant (Capturador debe estar abierto)».
- **Página de explicación** creada con `CreateOutputMsgPage` después de
  `wpSelectTasks`; `ShouldSkipPage` la oculta si se desmarca la tarea. Explica
  qué hace, verificación física y reversión; no anuncia éxito.
- **Página final**: `InfoAfterFile` muestra la guía; entrada `postinstall`
  marcada que abre `ms-settings:easeofaccess-keyboard` solo si la tarea sigue
  marcada. Entrada adicional desmarcada para abrir Capturador y probar.
- **Modo alternativo** con la línea `;#define UseSetupPrintScreenFlag`
  comentada: al descomentarla lanzaría `capturador.exe --setup-printscreen`.
  El flag **no existe** todavía; lo integrará el hub. No se activó.
- **Nunca** se lee ni se escribe la preferencia de Windows; no se toca
  Recortes ni `Win+Mayús+S`.
- **Instancia en ejecución**: `AppMutex=Local\Capturador.Phase1.9d018c`
  (contrato de `src/platform.rs`) y `CloseApplications=no` para no forzar el
  cierre ni sobrescribir el `.exe` en uso.
- **Registro**: el script no escribe claves propias; Inno crea su entrada ARP
  documentada. Sin sección `[Registry]`. Al desinstalar,
  `CurUninstallStepChanged` consulta `HKCU\...\Run\Capturador` y
  borra ese valor solo si coincide con `"<app>\capturador.exe"`; no toca un
  valor homónimo de otra ruta. Entrada ARP de Inno bajo
  `HKCU\...\Uninstall` (documentada, sufijo `_is1`).
- **Datos de usuario** en `%LOCALAPPDATA%\Capturador` no se borran al
  desinstalar; se documenta la limpieza manual.
- **x64**: `ArchitecturesAllowed=x64compatible` e
  `ArchitecturesInstallIn64BitMode=x64compatible` (requiere Inno 6.3+).
  Versión `0.1.0`, fijada en `#define AppVersion`.
- **Accesos**: menú Inicio (app, guía, desinstalar) y escritorio opcional. No
  hay `.ico` de marca en el repositorio; se usa el icono del ejecutable.

## Verificación realizada

Hecho y comprobado:

- Lectura de `docs/fase-1.md`, `docs/investigacion.md` (sección Impr Pant) y
  `docs/plan.md` (Fase 5).
- Lectura de `Cargo.toml`/`Cargo.lock`: versión `0.1.0`; target MSVC x64;
  Rune `0.0.1` rev. `a32440d…`; image `0.25.10`; png `0.18.1`; fdeflate
  `0.3.7`; miniz_oxide `0.8.9`/`0.9.1`; windows-sys `0.61.2`; windows
  `0.62.2` opcional.
- Lectura de `src/platform.rs`: mutex `Local\Capturador.Phase1.9d018c`.
- Lectura de `src/startup.rs`: valor `Run\Capturador` (contrato pendiente de
  implementación).
- Licencias verificadas en la caché local: Rune MIT (Anomaly); image, png,
  fdeflate, windows-sys y windows dual MIT/Apache-2.0; miniz_oxide
  MIT/Zlib/Apache-2.0.
- Revisión manual del `.iss`: tareas, página condicional, `AppMutex`,
  condición `#ifdef`, ausencia de `[Registry]` y comprobación exacta del valor
  `Run\Capturador` al desinstalar, rutas de `[Files]`.

No realizado (no hay evidencia que lo respalde):

- **No se compiló el instalador**: `ISCC.exe` no está instalado
  (`C:\Program Files\Inno Setup 6\ISCC.exe` y variantes no existen).
- **No se compiló Rust**: no existe `target\release\capturador.exe`; solo hay
  un directorio `target\debug` vacío de ejecutable.
- **No se instaló, desinstaló ni probó en Windows real**.
- **El flujo de Impr Pant no está probado**. No se abrió Configuración, no se
  cambió el interruptor y no se pulsó Impr Pant.
- No se validó el script con otra versión de Inno ni en ARM64.

## Pendientes y handoffs

1. **Hub**: implementar y probar `capturador.exe --setup-printscreen`; después
   evaluar descomentar `#define UseSetupPrintScreenFlag`. Mantenerla comentada
   hasta entonces.
2. **Build**: compilar `cargo build --release --locked` en una máquina con
   toolchain MSVC y ejecutar:
   `ISCC.exe packaging\capturador.iss`.
3. **Pruebas manuales**: ejecutar la checklist I-01…I-22 de
   `docs/instalador.md` en Windows 11 con cuenta estándar, sin red, con
   Capturador abierto/cerrado y con el interruptor de Windows en ambos
   estados.
4. **Icono**: aportar un `.ico` de marca y declarar `SetupIconFile`; hoy los
   accesos usan el icono genérico del `.exe`.
5. **Firma Authenticode**: certificado, `SignTool`, `SignedUninstaller` y
   timestamp; verificar SmartScreen. No hay certificado en el repo.
6. **Licencias**: auditoría del árbol transitivo (`cargo-about`/`cargo-deny`)
   y decisión de licencia propia antes de distribución pública.
7. **Sincronización**: si cambia el mutex en `src/platform.rs`, actualizar
   `AppMutex`; si cambia la versión, actualizar `Cargo.toml` y
   `#define AppVersion`.

## Bloqueos

- **No hay bloqueo de permisos en el diseño**: la instalación por usuario en
  `%LOCALAPPDATA%` y las escrituras en `HKCU` no requieren administrador; no
  se implementan servicios, tareas programadas ni cambios de preferencias.
- Bloqueos externos posibles, documentados como entorno y no como fallo del
  instalador: directiva `MakePrintScreenKeyYieldable` deshabilitada, política
  que impide escribir en `%LOCALAPPDATA%\Programs`, antivirus o SmartScreen.
- No se detectó ninguna operación que exija elevación. Si una prueba real la
  exige, debe registrarse como bloqueo y no resolverse pidiendo admin.

## Comandos previstos

```powershell
cargo build --release --locked
& "$env:ProgramFiles\Inno Setup 6\ISCC.exe" packaging\capturador.iss
Get-FileHash packaging\dist\Capturador-0.1.0-x64-setup.exe -Algorithm SHA256
```

## Conclusión

El artefacto y la documentación están listos para revisión y compilación, pero
**no están validados**: faltan ISCC, el binario release y las pruebas físicas.
El flujo de Impr Pant queda explícitamente sin probar y sin anuncio de éxito.
