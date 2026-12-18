# Diseño: atajo de captura y gestión de Impr Pant

**Proyecto:** Capturador (Windows 11, Rust + Inno Setup) · **Fecha:** 2026-12-10
**Estado:** diseño, sin implementación · **Único archivo escrito:** este informe.

**Cómo leer este documento**

- **[HECHO]** dato verificado en el repositorio o medido por otro worker; lleva cita `archivo:línea`.
- **[DECISIÓN]** propuesta de diseño de este informe: qué haría falta implementar.
- **[SUPUESTO]** algo no verificado que debe confirmarse al implementar o en una prueba manual.

Las citas de código son del repositorio actual. No se ejecutaron builds ni pruebas.

---

## 0. Resumen ejecutivo

| # | Decisión | Por qué |
|---|---|---|
| 1 | **`hotkeys.capture` sigue siendo la única fuente de verdad** del atajo de captura. «Impr Pant» o «personalizado» se **derivan** del chord con el mismo analizador que decide la ruta de registro. No se guarda un booleano `printscreen_enabled`. | Evita dos estados que se contradicen (el booleano y la cadena). El modo ya está implícito: solo Impr Pant sin modificadores necesita el hilo propio (RC-02). |
| 2 | **Un único registro de propiedad** en `HKCU\Software\Capturador\PrintScreen`, con espejo en `preferences.json`. El registro es la fuente de verdad para el desinstalador. | El respaldo debe sobrevivir al borrado de `%LOCALAPPDATA%\Capturador`; el desinstalador no puede leer JSON de forma fiable. |
| 3 | **Restauración condicional, nunca a ciegas:** solo se restaura si el valor actual sigue siendo el que escribió Capturador (`WrittenValue`, hoy `0`). Si no se puede saber, se avisa y **no se toca**. | Requisito nuevo de main y evita pisar un cambio del usuario. |
| 4 | **El arranque deja de escribir `0` por iniciativa propia** (`src/ui/run.rs:203`). Solo mantiene o libera un registro existente. Tomar Impr Pant pasa a ser una acción del instalador (tarea) o explícita de Ajustes. | Hoy contradice `packaging/capturador.iss:98-101` y `docs/fase-1.md:39`; además puede deshacer un cambio del usuario sin avisar. |
| 5 | **Instalador:** conserva la tarea marcada por defecto, pero escribe `0` solo si la tarea sigue marcada, la política del equipo no bloquea y el registro de respaldo se creó. No sobrescribe el respaldo en una actualización. | Alinea la casilla con el efecto real y elimina escrituras sin respaldo. |
| 6 | **Desinstalador:** restaura si `actual == escrito`; si no, avisa (interactivo) o deja constancia en el log (silencioso). Interactivo ofrece restaurar; silencioso restaura lo propio sin preguntar. | Cumple el requisito nuevo sin sorpresas silenciosas en el caso ambiguo. |
| 7 | **M-06 se reescribe:** la expectativa «desinstalar no cambia Impr Pant» queda sustituida por «desinstalar restaura solo lo que Capturador escribió». | Requisito de main; M-06 ya estaba marcada como desactualizada por `FULL-27-documentacion.md:183`. |
| 8 | **Esfuerzo estimado:** 108 h (~12–17 días) en 7 fases, incluidas pruebas manuales en Windows. | Ver §8. |

---

## 1. Estado actual y hechos verificados

### 1.1 Instalador (`packaging/capturador.iss`, Inno Setup, por usuario)

**[HECHO]** datos ya verificados por otros workers y comprobados en el script:

- Instalación por usuario sin UAC: `PrivilegesRequired=lowest` (`:51-53`), `DefaultDirName={localappdata}\Programs\Capturador` (`:45-46`). No hay modo portátil.
- La tarea `printscreen` está **marcada por defecto** (`[Tasks]` `:102`). `UsePreviousTasks=no` (`:68`) evita recordar una desmarcación anterior.
- `[Registry]` `:137` escribe `DWORD 0` en `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` cuando la tarea está marcada. No tiene `skipifsilent` ni `uninsdeletevalue`: en instalación silenciosa se escribe por defecto. La documentación lo confirma (`docs/instalador.md:167-170`).
- `[Code]`:
  - `BackupPrintScreenValue` en `ssInstall` (`:255-258`; procedimiento `:193-212`) guarda el valor previo en `HKCU\Software\Capturador\Installer` (`WasPresent`/`PreviousValue`, `:143-144`, `:202-211`). Si `WasPresent` ya existe **no lo sobrescribe** (`:200-203`): una actualización conserva el respaldo original.
  - `CheckPrintScreenAfterInstall` en `ssPostInstall` (`:260`) relee el valor y la política y avisa; no anuncia éxito.
  - `RestorePrintScreenValue` en `usPostUninstall` (`:278-281`; procedimiento `:214-231`) restaura si hay respaldo y lo borra después. **No comprueba si el valor actual sigue siendo el escrito por Capturador** y **no distingue instalación silenciosa**.
- No hay `[UninstallDelete]`: `preferences.json` (`%LOCALAPPDATA%\Capturador`) sobrevive a la desinstalación (`docs/instalador.md:148-149`, `:333-334`).
- La guía del asistente está en `InitializeWizard` (`:177-184`); `[Run]` ofrece `--setup-printscreen` (`:124`, `skipifsilent`).

### 1.2 Aplicación

**[HECHO]**

- Ruta de `preferences.json`: `%LOCALAPPDATA%\Capturador\preferences.json` (`src/preferences.rs:8-9`).
- Atajos por defecto: captura `Impr Pant`, sesión `Ctrl+Impr Pant`, fin de sesión `Ctrl+Mayús+Impr Pant`, guardado `Ctrl+Mayús+S` (`src/preferences.rs:224-239`, `:393-404`).
- El atajo de captura sin modificadores se registra en un **hilo propio** (`src/hotkey_host.rs:291-339`) porque sobre una ventana Windows acepta el registro de Impr Pant pero no lo retiene (RC-02, `docs/swarm/reports/RC-02-printscreen-persistence.md:55-57`).
- Registro aceptado **no** implica entrega: `DeliveryState::Unverified` y la comprobación de 15 s (`src/hotkeys.rs:566-612`; `src/ui/printscreen_setting.rs:56-79`; `docs/pruebas.md:93`).
- El camino manual de Ajustes **pide confirmación** antes de escribir `0` (`src/ui/printscreen_setting.rs:246-258`) y guarda el valor previo (`:259-277`).
- El camino de arranque **no pide confirmación**: `src/ui/run.rs:203` llama a `enqueue_printscreen_startup` (`src/ui/printscreen_setting.rs:96-141`), que escribe `0` si el valor no es `0` o no existe (`src/printscreen.rs:497-515`, `:547-563`). No consulta la tarea del instalador.
- Respaldo en preferencias: `printscreen_previous`, `printscreen_was_present`, `printscreen_backup_active`, `printscreen_changed_at`, `printscreen_last_change` (`src/preferences.rs:516-531`), con saneado de combinaciones incoherentes (`:614-626`).
- Ajustes ya **retiró la tarjeta de Impr Pant** de la vista: las acciones siguen existiendo como contrato del anfitrión (`src/settings.rs:290-298`; prueba `src/settings_view.rs:2987-3003`).
- «Restablecer valores» hace `self.prefs = Preferences::default()` (`src/settings.rs:827`; también `src/ui/settings_bridge.rs:97`): **borraría el espejo del respaldo** de Impr Pant.
- `preferences::save` no tiene bloqueo entre procesos; documenta *lost update* (`src/preferences.rs:162-170`).

### 1.3 Documentación contradictoria

| Documento | Dice | Realidad / diseño propuesto |
|---|---|---|
| `docs/fase-1.md:39` | «no se reescribirá en silencio al actualizar, arrancar o desinstalar» | Hoy el arranque sí escribe (`src/ui/run.rs:203`). La desinstalación sí restaura (`packaging/capturador.iss:278-281`). Se propone: no reescribir en silencio, y al desinstalar restaurar solo lo propio. |
| `docs/pruebas.md` M-06 (`:557-558`, `:575-577`, `:595`) | El instalador no escribe el ajuste; desinstalar no lo cambia | El `.iss` actual sí lo escribe (`:137`) y sí lo restaura (`:278-281`). `FULL-27-documentacion.md:183` ya la marca desactualizada. Ver §6. |
| `docs/instalador.md:141-144`, `:163-164` | El instalador guarda el previo y lo restaura al desinstalar | Cierto, pero sin comparar el valor actual. Se propone restaurar condicionado. |
| `packaging/capturador.iss:98-101` | «La app nunca reaplica esta decisión al arrancar ni al actualizar» | Falso hoy: el arranque reescribe `0` (`src/ui/run.rs:203`). Corregir el comentario y el comportamiento. |
| `docs/instalador.md:232-236` | El arranque de la app puede volver a aplicar el ajuste | Describe el comportamiento actual; debe alinearse con la nueva regla (sin toma silenciosa). |

---

## 2. Modelo de datos

### 2.1 Principios

1. **Una sola representación de la elección del atajo:** la cadena `hotkeys.capture`. El «modo Impr Pant» se deriva con el mismo parser que decide la ruta de registro (`src/ui/shortcuts.rs:78-90`): `Chord::parse(capture)?.needs_thread_hotkey()`.
2. **El respaldo es un dato de seguridad, no una preferencia estética.** Debe sobrevivir a «Restablecer valores» y al borrado de la carpeta de datos.
3. **Un solo registro de propiedad** (no un trío en preferencias y otro en el instalador que puedan desincronizarse).
4. **Nunca se restaura sin comparar.** `WrittenValue` es la prueba de propiedad; si no coincide, no se toca.

### 2.2 `preferences.json` (aplicación)

Campos actuales que se reutilizan (`src/preferences.rs:516-531`):

| Campo | Tipo | Uso actual |
|---|---|---|
| `printscreen_previous` | entero o `null` | DWORD previo; `null` = no existía |
| `printscreen_was_present` | bool | Distingue «restaurar» de «borrar» |
| `printscreen_backup_active` | bool | Hay un cambio pendiente de revertir |
| `printscreen_changed_at` | entero o `null` | Segundos UNIX del último cambio |
| `printscreen_last_change` | `"applied"` / `"reverted"` / `null` | Última acción |

Campos nuevos propuestos (raíz de `preferences.json`):

| Campo | Tipo | Defecto | Significado |
|---|---|---|---|
| `printscreen_written_value` | entero o `null` | `null` (activo sin campo ⇒ `0`) | Valor exacto que escribió Capturador. Hoy siempre `0` (`src/printscreen.rs:701`). Es la prueba para decidir si se puede restaurar. |
| `printscreen_origin` | `"installer"` / `"app-startup"` / `"app-settings"` / `"legacy-installer"` / `"legacy-preferences"` / `null` | `null` | Quién creó el respaldo; solo informativo/diagnóstico, nunca decide la restauración. |

Dentro de `hotkeys` (`src/preferences.rs:393-404`):

| Campo | Tipo | Defecto | Significado |
|---|---|---|---|
| `capture_fallback` | string | `"Ctrl+Alt+C"` **[DECISIÓN]** | Atajo extra que se registra **solo** mientras `capture` es Impr Pant y la tecla no está disponible (política o ajuste de Windows). Si no se puede registrar, se intenta `Ctrl+Alt+X` y se informa. |

No se añade un booleano de modo ni un segundo atajo de captura permanente. El modo se deriva:

```rust
impl Hotkeys {
    pub fn capture_uses_printscreen(&self) -> bool {
        crate::hotkey_host::Chord::parse(&self.capture)
            .map(|chord| chord.needs_thread_hotkey())
            .unwrap_or(false)
    }
}
```

**[DECISIÓN]** `capture_fallback` es la ampliación; el mínimo viable puede reutilizar la constante actual `Ctrl+Alt+X` (`src/ui/shortcuts.rs:10`) sin persistir nada. Se incluye en el modelo porque el usuario pidió «atajo alternativo» y porque la lista de alternativas debe recordar la elección.

**Ejemplo de documento**

```json
{
  "version": 1,
  "hotkeys": {
    "capture": "Impr Pant",
    "capture_fallback": "Ctrl+Alt+C",
    "session_toggle": "Ctrl+Impr Pant",
    "session_finish": "Ctrl+Mayús+Impr Pant",
    "save_batch": "Ctrl+Mayús+S"
  },
  "printscreen_previous": 1,
  "printscreen_was_present": true,
  "printscreen_backup_active": true,
  "printscreen_written_value": 0,
  "printscreen_origin": "installer",
  "printscreen_changed_at": 1765324800,
  "printscreen_last_change": "applied"
}
```

**Migración de usuarios existentes** **[DECISIÓN]**:

1. Archivo sin campos nuevos: se cargan con sus defectos porque la evolución es compatible (`src/preferences.rs:23-25`, `:79-84`); `CURRENT_VERSION` sigue en `1`.
2. Si `printscreen_backup_active` es `true` y falta `printscreen_written_value`, se asume `0`: hoy la única escritura es `0` (`src/printscreen.rs:701`). Si falta `printscreen_origin`, se marca `legacy-preferences`.
3. Si hay un respaldo inactivo con `printscreen_previous` (hoy se conserva a propósito, `src/preferences.rs:137-140`), **no** se reactiva ni se migra como activo.
4. `capture_fallback` ausente recibe el defecto. Para no romper a quien ya usaba la alternativa actual, si `Ctrl+Alt+C` no se puede registrar se intenta `Ctrl+Alt+X` (`src/ui/shortcuts.rs:10`) y se muestra cuál quedó.
5. El espejo se **rehidrata** desde el registro al arrancar si el registro tiene un registro activo y el archivo no (ver §2.4).

**Saneado ampliado** (extiende `src/preferences.rs:614-626`):

- `printscreen_written_value` con valor y `printscreen_backup_active: false` → se conserva como dato inactivo (igual que `previous`), no se reactiva.
- `printscreen_was_present: true` sin `printscreen_previous` → se descarta el respaldo (regla actual).
- `printscreen_previous == printscreen_written_value` → el cambio no cambió nada: se normaliza a inactivo (`backup_active: false`) y se conserva el valor solo como histórico. No se crea un registro nuevo en este caso.
- `printscreen_origin` desconocido → se conserva como valor desconocido? No: es un campo conocido con valor inválido → `Corrupt` al cargar, igual que `printscreen_last_change` (`src/preferences.rs:1480-1490`). Alternativa más tolerante: tratarlo como `null`. **[DECISIÓN]** tratarlo como corrupto es coherente con el resto del motor; pero para no romper archivos escritos por versiones futuras, `null` es más seguro. Se propone: valor desconocido → `null` + aviso, no corrupción, porque es informativo. (Los campos que deciden seguridad sí son estrictos.)

**«Restablecer valores»** **[DECISIÓN]**: `ResetDefaults` debe dejar de hacer `Preferences::default()` a secas (`src/settings.rs:827`; `src/ui/settings_bridge.rs:97`). Se sustituye por `Preferences::reset_user_defaults_preserving_printscreen()`:

- restablece idioma, tema, atajos de sesión/guardado, sonido, panel e historial;
- **conserva** `printscreen_previous`, `printscreen_was_present`, `printscreen_backup_active`, `printscreen_written_value`, `printscreen_origin`, `printscreen_changed_at` y `printscreen_last_change`;
- restablece `hotkeys.capture` a `Impr Pant` y `capture_fallback` a su defecto: si eso vuelve a requerir Impr Pant, la reconciliación explícita (§4.6) decide con el registro real, no con una copia.

### 2.3 Registro unificado (almacén duradero)

**Ubicación propuesta:** `HKCU\Software\Capturador\PrintScreen` (por usuario, escribible sin administrador, igual que `HKCU\Control Panel\Keyboard`).

| Valor | Tipo | Contenido |
|---|---|---|
| `Schema` | DWORD | `1` |
| `Active` | DWORD | `1` mientras Capturador posea un cambio pendiente de restaurar |
| `WasPresent` | DWORD | `0/1`; `1` si el valor existía antes |
| `PreviousValue` | DWORD | Solo si `WasPresent=1`; valor exacto anterior |
| `WrittenValue` | DWORD | Valor que escribió Capturador (hoy `0`) |
| `Origin` | SZ | `installer`, `app-startup`, `app-settings`, `legacy-installer`, `legacy-preferences` |
| `ChangedAt` | DWORD | Segundos UNIX (UTC) del último cambio; suficiente hasta 2106 |
| `LastChange` | SZ | `applied` / `reverted` / `mismatch` / `unreadable` |
| `AppVersion` | SZ | Opcional, diagnóstico (versión que escribió el registro) |

Se elimina el uso de `HKCU\Software\Capturador\Installer` (`packaging/capturador.iss:143-144`) y se migra al nuevo registro (§5.6). La clave antigua se borra cuando queda vacía.

**Por qué el registro y no preferencias:** el desinstalador de Inno puede leer valores DWORD y cadenas con `RegQueryDWordValue`/`RegQueryStringValue`; leer y validar `preferences.json` desde Pascal sería frágil. Además el requisito dice que el respaldo debe sobrevivir al borrado de la carpeta de datos.

### 2.4 Relación entre los dos almacenes

| Situación | Quién manda | Comportamiento |
|---|---|---|
| Ambos existen y coinciden | Registro | Normal. La app compara y repara el espejo si difiere. |
| Solo registro | Registro | El desinstalador restaura. La app rehidrata el espejo al arrancar. |
| Solo preferencias | Preferencias (solo cuando la app arranca) | La app migra al registro antes de cualquier cambio. Si se desinstala sin abrir la app, **no se restaura** (limitación aceptada y documentada). |
| Ambos difieren | Registro | La app registra el conflicto y corrige el espejo; nunca revierte con el espejo. |
| Registro inactivo, preferencias activas | Registro | No se restaura; la app avisa y ofrece descartar el espejo. |

**Orden de escritura [DECISIÓN]** (para que un cierre inesperado no pierda la propiedad):

- **Tomar:** (1) escribir el registro con `Active=1` y el previo; (2) escribir `WrittenValue` en HKCU; (3) releer; (4) guardar el espejo en preferencias. Si (1) falla, no se escribe HKCU. Si (2) falla, se borra el registro. Si (3) no confirma, se conserva el registro y se avisa. Si (4) falla, el registro sigue siendo canónico.
- **Restaurar:** (1) leer registro y actual; (2) comparar; (3) escribir el previo; (4) releer; (5) borrar el registro; (6) limpiar el espejo. Si (3) falla, no se borra el registro. Si (5) falla, queda un registro con `actual == previous` que la siguiente pasada limpia sin reescribir.

### 2.5 Contratos de código propuestos

```rust
// src/printscreen.rs (ampliación)
pub const RECORD_SUBKEY: &str = "Software\\Capturador\\PrintScreen";
pub const LEGACY_INSTALLER_SUBKEY: &str = "Software\\Capturador\\Installer";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin { Installer, AppStartup, AppSettings, LegacyInstaller, LegacyPreferences }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub active: bool,
    pub previous: Previous,          // Value(u32) | Missing
    pub written: u32,
    pub origin: Origin,
    pub changed_at: Option<u64>,
    pub last_change: Option<PrintScreenChange>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ownership {
    None,
    Owned(Record),
    Mismatch { record: Record, current: Option<u32> },
    Unreadable(String),
}

pub fn read_record() -> Result<Option<Record>, String>;
pub fn write_record(record: &Record) -> Result<(), String>;
pub fn clear_record() -> Result<(), String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reconcile {
    Nothing,
    AlreadyOwned,
    Take { previous: Previous },
    Release { previous: Previous },
    ClearRecord,
    WarnMismatch { current: Option<u32>, written: u32 },
    Blocked,
    Unreadable(String),
}

pub fn plan(
    capture_uses_printscreen: bool,
    policy: &Policy,
    current: Result<Option<u32>, String>,
    record: Option<&Record>,
    allow_take: bool,
) -> Reconcile;
```

`plan` es puro y se prueba con tablas; `read_record`/`write_record` usan una clave temporal en pruebas, como ya hace `src/printscreen.rs` (`:719+`).

### 2.6 Matriz de decisión de `plan`

| # | Atajo | Valor actual | Registro | Política | Resultado |
|---|---|---|---|---|---|
| 1 | Impr Pant | `1` | ninguno | permite | `Take` si es explícito (Ajustes/instalador); `Nothing` + aviso en arranque |
| 2 | Impr Pant | ausente | ninguno | permite | `Take { previous: Missing }` si es explícito |
| 3 | Impr Pant | `0` | ninguno | permite | `Nothing` (no reclamar lo que no cambiamos) |
| 4 | Impr Pant | `0` | activo, escrito `0` | permite | `AlreadyOwned` |
| 5 | Impr Pant | `1` | activo, escrito `0` | permite | `WarnMismatch` (no pisar) |
| 6 | Impr Pant | cualquiera | activo | bloquea | `Blocked` para tomar; si el usuario cambia de atajo, `Release` solo con coincidencia |
| 7 | Otro | `0` | activo, escrito `0` | cualquiera | `Release` |
| 8 | Otro | `1` | activo, escrito `0` | cualquiera | `WarnMismatch` |
| 9 | Otro | igual a `previous` | activo | cualquiera | `ClearRecord` (ya restaurado) |
| 10 | cualquiera | error de lectura | cualquiera | cualquiera | `Unreadable`; no se escribe |
| 11 | Impr Pant | `0` | activo, escrito distinto | permite | `WarnMismatch` (registro incoherente) |

---

## 3. UX en Ajustes

### 3.1 Ubicación

**[DECISIÓN]** En el apartado **«Atajos de teclado»** (`Section::Capturas`), una tarjeta nueva **«Atajo de captura»** antes de «Combinaciones», y una tarjeta **«Impr Pant en Windows»** después. Hoy la tarjeta de Impr Pant está retirada (`src/settings_view.rs:2987-3003`): esto la reintroduce con un alcance distinto (elegir atajo + estado + respaldo).

### 3.2 Boceto

```text
Atajos de teclado
┌ Atajo de captura ──────────────────────────────────────────────────┐
│ Capturar                                      [ Impr Pant ]  ›    │
│ Usar Impr Pant                                      [ ON  ]        │
│ Alternativa si Impr Pant no está disponible   [ Ctrl+Alt+C ]  ›    │
│ ⚠ Con Impr Pant, Recortes dejará de abrirse con esa tecla mientras  │
│   Capturador esté abierto. Win+Mayús+S seguirá funcionando.         │
└────────────────────────────────────────────────────────────────────┘
┌ Impr Pant en Windows ──────────────────────────────────────────────┐
│ Estado              Impr Pant abre Recortes.                       │
│                                      [ Usar Capturador ]          │
│ Entrega             Registro aceptado; entrega sin verificar.      │
│                                      [ Comprobar entrega ]        │
│ Respaldo            Valor anterior: 1 (desde el instalador).       │
│                                      [ Restaurar ajuste ]         │
│ Nota: Windows puede pedir cerrar sesión para aplicar el cambio.    │
└────────────────────────────────────────────────────────────────────┘
┌ Combinaciones ─────────────────────────────────────────────────────┐
│ Iniciar o capturar en sesión            [ Ctrl+Impr Pant ]  ›      │
│ Finalizar sesión                  [ Ctrl+Mayús+Impr Pant ]  ›      │
│ Guardar captura o lote                 [ Ctrl+Mayús+S ]  ›         │
└────────────────────────────────────────────────────────────────────┘
```

Los controles ya existen en el modelo de la vista: `Row::hotkey`, `Row::toggle`, `Row::choice`, `Row::button` (`src/settings_view.rs:308-351`). No hace falta un widget nuevo.

**[DECISIÓN]** El interruptor «Usar Impr Pant» es una **vista derivada** de `hotkeys.capture`, no un campo aparte:
- ON → `capture = "Impr Pant"` (se conserva el valor canónico que ya hubiera).
- OFF → `capture = capture_fallback`.
- Grabar una combinación distinta en «Capturar» pone el interruptor en OFF automáticamente.

### 3.3 Textos en español (borrador)

| Clave | Texto |
|---|---|
| `settings.capture.title` | Atajo de captura |
| `settings.capture.use_printscreen` | Usar Impr Pant |
| `settings.capture.fallback` | Alternativa si Impr Pant no está disponible |
| `settings.capture.warning` | Con Impr Pant, Recortes de Windows dejará de abrirse con esa tecla mientras Capturador esté abierto. Win+Mayús+S seguirá funcionando. Windows puede pedir cerrar sesión para aplicar el cambio. |
| `settings.printscreen.state` | Estado de Impr Pant en Windows |
| `settings.printscreen.delivery` | Entrega |
| `settings.printscreen.backup` | Respaldo |
| `settings.printscreen.status.snipping` | Impr Pant abre Recortes. |
| `settings.printscreen.status.capturador` | Impr Pant ya está disponible para Capturador. |
| `settings.printscreen.status.undefined` | El ajuste de Impr Pant no está definido: Windows usará su valor por defecto (Recortes). |
| `settings.printscreen.status.unreadable` | No se pudo leer el ajuste de Impr Pant: {error}. |
| `settings.printscreen.status.blocked` | La política de este equipo impide que otras aplicaciones usen Impr Pant. |
| `settings.printscreen.status.occupied` | «{chord}» ya está en uso por otra aplicación. |
| `settings.printscreen.backup.present` | Valor anterior guardado: {value} ({origen}). |
| `settings.printscreen.backup.absent` | Valor anterior: no existía ({origen}). |
| `settings.printscreen.backup.origin.installer` | desde el instalador |
| `settings.printscreen.backup.origin.app` | desde Capturador |
| `settings.printscreen.action.take` | Usar Capturador |
| `settings.printscreen.action.restore` | Restaurar ajuste |
| `settings.printscreen.action.check` | Comprobar entrega |
| `settings.printscreen.action.retry` | Reintentar |
| `settings.printscreen.action.choose_other` | Elegir otro atajo |
| `settings.printscreen.delivery.unverified` | Registro aceptado; entrega sin verificar. |
| `settings.printscreen.delivery.verified` | Entrega verificada: la tecla llegó a Capturador. |
| `settings.printscreen.delivery.timeout` | No se pudo verificar en 15 s: el registro no basta. Si la tecla abre Recortes, prueba otra combinación. |
| `settings.printscreen.delivery.press` | Pulsa Impr Pant ahora para comprobar la entrega (15 s)… |
| `settings.printscreen.mismatch` | El ajuste actual ({current}) no es el que escribió Capturador ({written}). No se restaurará automáticamente para no pisar un cambio tuyo. Puedes cambiarlo en Configuración → Accesibilidad → Teclado. |
| `settings.printscreen.altgr` | «{chord}» escribe «{char}» en tu distribución (AltGr = Ctrl+Alt); mientras esté registrado no podrás escribir ese carácter. Elige otra combinación. |
| `settings.printscreen.confirm.take.title` | ¿Usar Impr Pant con Capturador? |
| `settings.printscreen.confirm.take.detail` | Se escribirá `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0`. Se guardará el valor actual para poder restaurarlo si cambias de atajo o desinstalas. Recortes seguirá disponible con Win+Mayús+S. |
| `settings.printscreen.confirm.restore.title` | ¿Restaurar el ajuste anterior de Impr Pant? |
| `settings.printscreen.confirm.restore.detail` | Se devolverá {previous} (o se eliminará el valor si no existía). Recortes volverá a abrirse con Impr Pant. |

**[DECISIÓN]** La confirmación de tomar Impr Pant reutiliza el patrón de dos pulsaciones que ya existe (`PrintScreenConfirm`, `src/settings.rs:411-416`, `src/settings.rs:757-775`) y el diálogo de aviso del camino manual (`src/ui/printscreen_setting.rs:246-253`). Restaurar también pide confirmación (cambia el comportamiento de Windows).

### 3.4 Matriz de estados

| Estado | Condición | Texto | Acción |
|---|---|---|---|
| Recortes activo | valor `1` u otro ≠0, sin registro | «Impr Pant abre Recortes.» | **Usar Capturador** (confirmar) |
| Recortes activo con respaldo | valor ≠0 y registro activo | «Impr Pant abre Recortes. Hay un cambio de Capturador pendiente.» | **Restaurar** o **Volver a tomar** |
| Desactivado propio | valor `0` y registro activo | «Impr Pant disponible para Capturador.» | **Restaurar ajuste** |
| Desactivado ajeno | valor `0` sin registro | «Impr Pant disponible para Capturador.» | Ninguna: no reclamar |
| Ausente | sin valor | «Sin definir; Windows usará Recortes.» | **Usar Capturador** |
| Política bloqueante | `MakePrintScreenKeyYieldable=0` | «Bloqueado por política del equipo.» | **Elegir otro atajo**; no escribir |
| Atajo ocupado | `RegisterHotKey` devuelve 1409 | ««Impr Pant» ya está en uso por otra aplicación.» | **Elegir otro atajo** |
| Entrega sin verificar | registro aceptado | «Registro aceptado; entrega sin verificar.» | **Comprobar entrega** |
| Entrega verificada | se pulsó la tecla | «Entrega verificada.» | — |
| Entrega no verificada | 15 s sin pulsación | «No se pudo verificar en 15 s…» | **Reintentar** o **Elegir otro** |
| Lectura fallida | error HKCU | «No se pudo leer…» | **Reintentar** |
| Respaldo incoherente | registro activo sin previo | «El respaldo está incompleto; no se revierte a ciegas.» | **Descartar respaldo** (con aviso) |
| Cambiado por otro | actual ≠ escrito y ≠ previo | Texto `mismatch` | **Volver a tomar** (actualiza previo) o **Descartar respaldo** |

### 3.5 Qué se muestra sin permisos

- **HKCU es escribible** por el usuario actual sin administrador (`src/printscreen.rs:15-16`). Si aun así la lectura/escritura falla (clave bloqueada, tipo inesperado, acceso denegado), se muestra el error, se **deshabilitan** las acciones de tomar/restaurar y se ofrece reintentar. No se escribe nada.
- **La política es HKLM y es de solo lectura.** Con `MakePrintScreenKeyYieldable=0` se muestra el bloqueo y no se intenta cambiarla; se ofrece el atajo alternativo. Si la política no se puede leer, se avisa «no se pudo comprobar la política» y se permite la acción con advertencia (puede ser inútil, pero no se miente).
- **Ventanas elevadas/UAC:** escribir HKCU no requiere elevación; el escritorio seguro del UAC no recibe atajos. Se documenta, no se pide administrador.

### 3.6 Lista corta de alternativas

**[DECISIÓN]** En la fila de alternativa se ofrece una lista corta (y el grabador para cualquier otra):

| Atajo | Veredicto | Motivo |
|---|---|---|
| `Ctrl+Alt+C` | **Recomendado** | No escribe carácter en es-ES; cómodo con una mano. |
| `Ctrl+Alt+X` | Seguro | Ya probado libre; es la alternativa actual (`src/ui/shortcuts.rs:10`). |
| `Ctrl+Mayús+C` | Cómodo con reserva | Puede robar «copiar» en terminales/DevTools. |
| `Ctrl+Alt+F9` | Seguro pero incómodo | Buen plan B. |
| `Ctrl+Alt+A` | Evitar | Conflicto conocido con QQ/WeChat. |
| `Ctrl+Mayús+X` | Ocupado en el equipo de referencia | Medido con error 1409 (`docs/pruebas.md:89`). |

Nota **[HECHO]**: AltGr equivale a Ctrl+Alt. En teclado español, `Ctrl+Alt+1..6`, `E`, etc. escriben caracteres y quedarían bloqueados; `Ctrl+Alt+C` no escribe carácter en es-ES.

### 3.7 Grabador personalizado

Se reutiliza el grabador existente (`src/settings.rs:973-1025`; fila `Hotkey`, `src/settings_view.rs:346-351`). Cambios **[DECISIÓN]**:

1. Al capturar, validar sintaxis y reservas (`Ctrl+S`) como hoy (`src/ui/shortcuts.rs:78-90`).
2. Si el chord capturado contiene Ctrl+Alt, usar `ToUnicodeEx` con la distribución activa: si produce un carácter imprimible, mostrar el aviso `settings.printscreen.altgr` y **no** aceptarlo sin confirmación explícita.
3. Comprobar duplicados entre los atajos de Capturador (`find_conflicts`, `src/preferences.rs:657`), incluida la alternativa **solo si estará activa** (captura = Impr Pant).
4. Sondear el registro real antes de aceptar (registrar/desregistrar un id temporal en el mismo contexto); cualquier `FALSE` es fallo, `1409` es «ocupado».
5. Vacío o solo espacios se rechaza (`src/settings.rs:777`).

### 3.8 Accesibilidad e idioma

Las etiquetas de accesibilidad ya se construyen por fila (`src/settings_view.rs:353-395`). Las claves nuevas deben añadirse a `settings_texts`/`i18n`; hoy las etiquetas de Ajustes son español y la i18n se inyectará después (`src/settings.rs:55-56`). Se mantiene el foco por fila y ↑/↓/←/→/Enter/Esc descritos en `src/settings.rs:44-56`.

---

## 4. Lógica «tomar / liberar» Impr Pant

### 4.1 Regla de oro

> Antes de restaurar, leer el valor actual. Restaurar **solo** si `actual == WrittenValue`. Si `actual == Previous`, solo hay que limpiar el registro. En cualquier otro caso (incluido error de lectura): **no tocar**, avisar.

Esto vale para Ajustes, el botón de deshacer y el desinstalador. El instalador aplica la misma regla al tomar.

### 4.2 Tomar Impr Pant (explícito: Ajustes o tarea del instalador)

1. Leer `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` y la política.
2. Si la política está bloqueada → rechazar con el texto de bloqueo; no escribir.
3. Si el valor es `0`:
   - Si hay registro activo con `written=0` → nada que hacer (`AlreadyOwned`).
   - Si no hay registro → **no crear registro**: no hemos cambiado nada y no sabemos quién lo puso. La UI dice «ya disponible».
4. Si el valor es `1`, otro número o no existe:
   - Crear registro con `previous = actual`, `was_present`, `written = 0`, `origin`, `changed_at`, `last_change=applied`.
   - Escribir `0`.
   - Releer y verificar. Si la relectura no da `0`: conservar el registro solo si la lectura falló (podría haberse escrito); si devuelve otro valor, marcar `Active=0` y avisar (no somos dueños).
   - Guardar el espejo en preferencias.
5. Re-registrar el atajo y armar la comprobación de entrega de 15 s.

La escritura de `0` y el respaldo deben ser una sola operación lógica: el registro **antes** del valor (§2.4).

### 4.3 Liberar Impr Pant

1. Leer registro (registro → espejo). Si no hay → nada que hacer.
2. Leer el valor actual.
3. Si `actual == written` → restaurar `previous` (escribir el DWORD o borrar el valor) y releer para verificar. Solo si la relectura coincide, borrar el registro y el espejo.
4. Si `actual == previous` → ya está restaurado: borrar el registro y el espejo, sin escribir.
5. Si difieren → **no tocar**. Avisar: «El ajuste actual ({actual}) no es el que escribió Capturador ({written}); no se restaura para no pisar un cambio tuyo.» Ofrecer «Volver a tomar» (actualiza `previous` al actual) o «Descartar respaldo».
6. Si la lectura falla → no tocar, conservar el registro, avisar.

### 4.4 Flujos de Ajustes

- **Elegir Impr Pant** (interruptor ON o grabador con Impr Pant): confirmar aviso → tomar (§4.2) → re-registrar → comprobar entrega. Si el registro del atajo falla (`1409`), revertir `capture` al valor anterior y no escribir el ajuste de Windows.
- **Elegir otro atajo**: validar/sondear el nuevo → re-registrar de forma atómica (`src/hotkeys.rs:836-899`, `:930`) → si el registro nuevo funciona, guardar preferencias → liberar Impr Pant (§4.3). Si la liberación falla o hay desajuste, el atajo nuevo queda igualmente y se avisa; no se bloquea el cambio por no poder tocar el registro ajeno.
- **Botón de deshacer** («Restaurar ajuste»): §4.3 con confirmación previa. `revert_printscreen_setting` (`src/ui/printscreen_setting.rs:296-352`) hoy restaura sin comparar; se añade la comparación antes de `printscreen::restore`.
- **Cambiar la alternativa**: validar/sondear; guardar; si está activa, re-registrar la alternativa de forma atómica y revertir si falla.

### 4.5 ¿En caliente o requiere reinicio?

- **El registro del atajo es en caliente:** se suelta el atajo vivo y se registra el nuevo con plan atómico (`src/hotkeys.rs:836-899`). Impr Pant vive en su hilo (`src/hotkey_host.rs:291-339`), que se para y se vuelve a crear.
- **El ajuste de Windows puede requerir cerrar sesión:** el propio código lo advierte (`RESTART_NOTE`, `src/printscreen.rs:63`; `applied_notice`, `:410-414`). La escritura es inmediata y la relectura confirma el valor, pero la entrega de la tecla puede no cambiar hasta una sesión nueva.
- **La entrega no se presume:** tras registrar, se pide pulsar la tecla (15 s). Si no llega, se dice «no verificada» (`src/ui/printscreen_setting.rs:56-79`; `src/hotkeys.rs:566-612`).
- **Conclusión UX:** aplicar en caliente, avisar del posible cierre de sesión y no prometer éxito hasta la comprobación.

### 4.6 ¿Debe cambiar el arranque actual (`src/ui/run.rs:203`)?

**Sí [DECISIÓN].** Hoy el arranque escribe `0` si el valor no es `0` o no existe, sin consultar la tarea ni pedir consentimiento (`src/printscreen_setting.rs:96-141`; `src/printscreen.rs:497-515`, `:547-563`), y contradice `packaging/capturador.iss:98-101` y `docs/fase-1.md:39`.

Se sustituye `enqueue_printscreen_startup` por `reconcile_printscreen_ownership`:

```text
Al crear el panel:
  capture_ps = hotkey_route(capture) es hilo (Impr Pant sin modificadores)
  policy     = printscreen::policy()
  current    = printscreen::read_user_raw()
  record     = registro unificado (o espejo)

  si record activo y current == written:
      si capture_ps  -> mantener (nada)
      si no          -> liberar (restaurar) y avisar en el panel
  si record activo y current != written:
      -> NO escribir; avisar («el ajuste cambió; no se pisa»)
  si no hay record:
      -> NO tomar aunque capture_ps sea Impr Pant
         (solo se toma desde Ajustes o desde la tarea del instalador)
  si policy bloqueada:
      -> no tomar; liberar solo si el usuario cambió de atajo
```

Racional: el arranque no es un lugar para decidir por el usuario; la toma tiene que ser un acto explícito (instalador o Ajustes). El coste es que un usuario antiguo con `capture=Impr Pant` y valor `1` verá el aviso y deberá pulsar una vez «Usar Capturador»; a cambio nunca se le deshace un cambio propio.

**Alternativas consideradas:**

- **A. Mantener la escritura automática** (actual): simple, pero pisotea la elección del usuario y contradice la documentación.
- **B. Arranque conciliador (recomendada):** no inicia cambios, solo mantiene/libera lo propio.
- **C. Marca de consentimiento** (`Consent=1` escrita por el instalador): permite auto-tomar en la primera ejecución, pero añade otro estado que sincronizar. Se puede añadir después si main quiere conservar el automatismo.

### 4.7 Transacción con el re-registro de atajos

Para no dejar el atajo viejo suelto ni el ajuste de Windows cambiado a medias:

1. Validar y sondear el atajo nuevo (incluida AltGr).
2. Planificar el re-registro (`plan_reregistration`, `src/hotkeys.rs:836-899`).
3. Aplicar (`apply_reregistration`, `:930+`). Si falla, rollback y **no** se toca el registro de Windows.
4. Si el atajo nuevo es Impr Pant: tomar (§4.2). Si el ajuste falla, revertir el atajo al anterior (re-registrar) y avisar.
5. Si el atajo nuevo no es Impr Pant: liberar (§4.3). Un fallo de liberación no revierte el atajo: se avisa y se conserva el registro para reintentar.
6. Guardar preferencias y sincronizar Ajustes/panel (`src/ui/settings_bridge.rs:230-260`).

### 4.8 Concurrencia

- El mutex de instancia (`Local\Capturador.Phase1.9d018c`, `packaging/capturador.iss:64`) impide dos instancias en la misma sesión. Es `Local\`: en dos sesiones del mismo usuario podría haber dos procesos y ambos comparten HKCU. **[DECISIÓN]** antes de escribir, releer el registro; si cambió desde la última lectura, no pisar y avisar.
- `preferences::save` no bloquea entre procesos y puede perder la última escritura (`src/preferences.rs:162-170`). El registro canónico reduce el daño: aunque se pierda el espejo, el desinstalador restaura con el registro.
- La comparación `actual == written` y la escritura no son atómicas (TOCTOU). Se mitiga releyendo después de escribir y avisando si el valor ya no es el esperado; no se puede eliminar del todo sin un servicio o un bloqueo del sistema.

---

## 5. Instalación y desinstalación

### 5.1 Objetivo

Que el respaldo sea **único**, **duradero** (sobreviva al borrado de datos) y **seguro de restaurar** (solo lo que escribió Capturador), coordinando app e instalador.

### 5.2 Qué debe hacer el instalador

**[DECISIÓN]** Mantener la tarea `printscreen` marcada por defecto (`:102`) y la página explicativa (`:177-184`), con estos cambios:

1. **Un solo registro:** escribir en `HKCU\Software\Capturador\PrintScreen` (§2.3), no en `...\Installer`.
2. **No sobrescribir en actualización:** si `Active=1`, conservar el respaldo original y no crear otro.
3. **Escribir `0` solo si:**
   - la tarea `printscreen` está seleccionada,
   - la política no bloquea (`MakePrintScreenKeyYieldable` ≠ 0),
   - el valor actual no contradice un cambio del usuario: si hay registro activo y `actual != written`, **no** escribir,
   - el respaldo se creó correctamente.
4. **Silencioso:** mismas reglas. `[Registry]` se aplica por defecto; `/TASKS="!printscreen"` lo desmarca (`docs/instalador.md:167-170`).
5. **Tarea desmarcada:** no escribir y no crear registro. Si ya había un registro activo de una instalación anterior, **no se restaura en la actualización** (regla: el instalador toma, la app o el desinstalador liberan); la app lo mostrará.
6. **Política bloqueante:** no escribir el valor de usuario (no serviría) y avisar; el alternativo sigue disponible.
7. **Migración:** si existe el antiguo `...\Installer\WasPresent`, copiarlo al registro nuevo como `legacy-installer` antes de borrar el viejo.

**Implementación Inno propuesta:** conservar `[Registry]` pero añadir `Check: PrintScreenWriteAllowed`, o mover la escritura a `[Code]` después del respaldo. La primera opción es un cambio menor:

```iss
[Registry]
Root: HKCU; Subkey: "Control Panel\Keyboard"; ValueType: dword;
  ValueName: "PrintScreenKeyForSnippingEnabled"; ValueData: "0";
  Tasks: printscreen; Check: PrintScreenWriteAllowed
```

**Pseudocódigo Inno (sin compilar):**

```pascal
const
  PrintScreenSubKey  = 'Control Panel\Keyboard';
  PrintScreenName    = 'PrintScreenKeyForSnippingEnabled';
  RecordSubKey       = 'Software\Capturador\PrintScreen';
  LegacySubKey       = 'Software\Capturador\Installer';
  PolicySubKey       = 'SOFTWARE\Policies\Microsoft\Windows\Explorer';
  PolicyName         = 'MakePrintScreenKeyYieldable';

var
  AllowWrite: Boolean;

function PolicyBlocksPrintScreen: Boolean;
var V: Cardinal;
begin
  Result := RegQueryDWordValue(HKEY_LOCAL_MACHINE, PolicySubKey, PolicyName, V) and (V = 0);
end;

function ReadPrintScreenValue(var Value: Cardinal; var Exists: Boolean): Boolean;
begin
  Exists := RegValueExists(HKCU, PrintScreenSubKey, PrintScreenName);
  if Exists then
    Result := RegQueryDWordValue(HKCU, PrintScreenSubKey, PrintScreenName, Value)
  else
    Result := True;
end;

function RecordIsActive: Boolean;
var V: Cardinal;
begin
  Result := RegQueryDWordValue(HKCU, RecordSubKey, 'Active', V) and (V <> 0);
end;

function PrintScreenWriteAllowed: Boolean;
begin
  Result := AllowWrite;
end;

procedure BackupPrintScreenValue;
var Value: Cardinal; Exists: Boolean;
begin
  AllowWrite := False;
  if not PrintScreenTaskSelected then Exit;
  if PolicyBlocksPrintScreen then begin
    Log('Impr Pant: política de equipo bloqueante; no se escribe HKCU.');
    Exit;
  end;
  if RecordIsActive then begin
    // Actualización: no se sobrescribe el respaldo ni se reescribe el valor.
    Log('Impr Pant: ya hay un respaldo activo; no se sobrescribe.');
    Exit;
  end;
  if not ReadPrintScreenValue(Value, Exists) then Exit; // no se puede saber
  // §7: si el valor previo ya era 0, no hay nada que restaurar ni registrar.
  if Exists and (Value = 0) then begin
    Log('Impr Pant: el valor ya era 0; no se crea respaldo.');
    Exit;
  end;
  RegWriteDWordValue(HKCU, RecordSubKey, 'Schema', 1);
  RegWriteDWordValue(HKCU, RecordSubKey, 'Active', 1);
  RegWriteDWordValue(HKCU, RecordSubKey, 'WasPresent', Ord(Exists));
  if Exists then
    RegWriteDWordValue(HKCU, RecordSubKey, 'PreviousValue', Value)
  else
    RegDeleteValue(HKCU, RecordSubKey, 'PreviousValue');
  RegWriteDWordValue(HKCU, RecordSubKey, 'WrittenValue', 0);
  RegWriteStringValue(HKCU, RecordSubKey, 'Origin', 'installer');
  AllowWrite := True;
end;
```

**Riesgo [SUPUESTO]:** `WizardIsTaskSelected('printscreen')` debe reflejar `/TASKS` en instalación silenciosa. El código actual ya depende de ello (`:198`, `:237`). Si en silencio devolviera `false`, el respaldo no se crearía y `[Registry]` sí escribiría `0`: exactamente lo que queremos impedir. Mitigación: prueba manual silenciosa con y sin `/TASKS="!printscreen"`; si falla, mover la decisión de tarea a un único sitio en `[Code]` leyendo los parámetros.

### 5.3 Qué debe hacer el desinstalador

`RestorePrintScreenValue` en `usPostUninstall` (`:278-281`):

1. Leer el registro nuevo; si no existe, leer el antiguo `...\Installer` (compatibilidad).
2. Si no hay registro o `Active=0` → no hacer nada.
3. Leer `WasPresent`, `PreviousValue`, `WrittenValue` y el valor actual.
   - `RegValueExists` + `RegQueryDWordValue` distingue ausente de error de lectura (Inno no da código de error en estas funciones).
4. Decidir:
   - **actual == written** → restaurar el previo (escribir o borrar), releer y verificar; luego limpiar el registro.
   - **actual == previous** → ya restaurado; limpiar.
   - **difieren** → no tocar. Interactivo: `MsgBox` avisando. Silencioso: `Log` y dejar constancia (`LastChange='mismatch'`, `Active=0`).
   - **error de lectura** → no tocar. Interactivo: avisar. Silencioso: `Log` + `LastChange='unreadable'`, `Active=0`.
   - **respaldo incoherente** (`WasPresent=1` sin `PreviousValue`) → no tocar; avisar/log.
5. **Interactivo:** si `actual == written`, preguntar «¿Restaurar el valor anterior {X}? Sí/No» (defecto Sí). Si dice No, no restaurar y marcar `Active=0`/log.
6. **Silencioso:** restaurar automáticamente solo en el caso `actual == written`; en el resto, conservador y log.

**Pseudocódigo Inno (sin compilar):**

```pascal
procedure RestorePrintScreenValue;
var
  Active, WasPresent, Previous, Written, Current: Cardinal;
  Exists, CanRestore, AlreadyRestored, Restored: Boolean;
begin
  if not RegQueryDWordValue(HKCU, RecordSubKey, 'Active', Active) or (Active = 0) then Exit;
  RegQueryDWordValue(HKCU, RecordSubKey, 'WasPresent', WasPresent);
  Previous := 0; // solo válido cuando WasPresent <> 0
  if WasPresent <> 0 then
    if not RegQueryDWordValue(HKCU, RecordSubKey, 'PreviousValue', Previous) then begin
      Log('Impr Pant: respaldo incoherente; no se restaura.');
      Exit;
    end;
  RegQueryDWordValue(HKCU, RecordSubKey, 'WrittenValue', Written);

  if not ReadPrintScreenValue(Current, Exists) then begin
    Log('Impr Pant: no se pudo leer el valor actual; no se restaura.');
    if not UninstallSilent then
      MsgBox('No se pudo leer el ajuste actual de Impr Pant; no se ha cambiado nada.', mbInformation, MB_OK);
    Exit;
  end;

  // actual == previous: ya está restaurado; limpiar sin aviso.
  if WasPresent = 0 then
    AlreadyRestored := not Exists
  else
    AlreadyRestored := Exists and (Current = Previous);
  if AlreadyRestored then begin
    RegDeleteValue(HKCU, RecordSubKey, 'Active');
    Log('Impr Pant: el valor ya estaba restaurado; se limpia el respaldo.');
    Exit;
  end;

  if WasPresent = 0 then
    CanRestore := Exists and (Current = Written)
  else
    CanRestore := Exists and (Current = Written) and (Written <> Previous);
  if CanRestore then begin
    if (not UninstallSilent) and
       (MsgBox('Capturador cambió el ajuste de Impr Pant. ¿Restaurar el estado anterior?',
               mbConfirmation, MB_YESNO) = IDNO) then begin
      RegWriteDWordValue(HKCU, RecordSubKey, 'Active', 0);
      Log('Impr Pant: el usuario decidió no restaurar.');
      Exit;
    end;
    if WasPresent <> 0 then
      Restored := RegWriteDWordValue(HKCU, PrintScreenSubKey, PrintScreenName, Previous)
    else
      Restored := RegDeleteValue(HKCU, PrintScreenSubKey, PrintScreenName);
    if Restored then begin
      RegDeleteValue(HKCU, RecordSubKey, 'Active');
      RegDeleteValue(HKCU, RecordSubKey, 'PreviousValue');
      RegDeleteValue(HKCU, RecordSubKey, 'WasPresent');
      RegDeleteValue(HKCU, RecordSubKey, 'WrittenValue');
      Log('Impr Pant: restaurado el valor previo.');
    end else
      Log('Impr Pant: falló la restauración; se conserva el respaldo.');
  end else begin
    RegWriteDWordValue(HKCU, RecordSubKey, 'Active', 0);
    RegWriteStringValue(HKCU, RecordSubKey, 'LastChange', 'mismatch');
    Log('Impr Pant: el valor actual no es el escrito por Capturador; no se toca.');
    if not UninstallSilent then
      MsgBox('El ajuste actual de Impr Pant no es el que escribió Capturador, así que no se ha restaurado. Puedes cambiarlo en Configuración → Accesibilidad → Teclado.', mbInformation, MB_OK);
  end;
end;
```

**[SUPUESTO]** `UninstallSilent` existe en Inno 6 (o, si no, se detecta el parámetro `/SILENT`). Hay que confirmarlo al implementar. `Log` en el desinstalador escribe en su log.

### 5.4 Dónde vive el respaldo y qué pasa si solo queda uno

- **Canónico:** `HKCU\Software\Capturador\PrintScreen` (sobrevive al borrado de `%LOCALAPPDATA%\Capturador`).
- **Espejo:** campos `printscreen_*` de `preferences.json` (para UI y migración).
- Si solo queda el registro → el desinstalador restaura; la app rehidrata el espejo.
- Si solo quedan las preferencias → la app migra al arrancar; si se desinstala sin abrir la app, **no hay restauración** (el desinstalador no lee JSON). Se documenta como límite aceptado; alternativa futura: un pequeño parser JSON en Inno (desaconsejado).
- Si ambos difieren → manda el registro; se avisa y se corrige el espejo.
- Si el registro está corrupto/incompleto → no se restaura; avisar.

### 5.5 Coordinación app ↔ instalador

Reglas para no duplicar ni desincronizar:

1. **Un único registro** y un único escritor a la vez: el instalador/desinstalador corre con la app cerrada (`AppMutex`, `:64`; `docs/instalador.md:182-192`).
2. **El instalador solo toma** (nunca libera) y **no sobrescribe** un registro activo.
3. **El desinstalador solo libera** si `actual == written`; nunca toma.
4. **La app** mantiene/libera al arrancar y toma/libera desde Ajustes; nunca pisa un desajuste.
5. **El espejo de preferencias nunca es la base de una restauración del desinstalador**; solo se usa en la migración al arrancar.
6. **Idempotencia:** restaurar dos veces es seguro (`actual == previous` → limpiar); tomar dos veces es seguro (`current == 0` + registro → nada).

### 5.6 Migración desde la instalación actual

Al arrancar la app o al instalar la versión nueva:

1. Si existe `HKCU\Software\Capturador\Installer\WasPresent` y no hay registro nuevo → crear registro con `origin=legacy-installer`, `previous` = `PreviousValue` (si `WasPresent=1`), `written=0`, `active=1`. Después borrar la clave antigua.
2. Si existe el trío de preferencias con `backup_active=true` y no hay registro → crear con `origin=legacy-preferences`, `written=0`.
3. Si existen ambos → gana el del instalador solo si el de preferencias no está activo; si ambos activos y difieren, se conserva el del instalador (fue el primero) y se registra el conflicto. **[DECISIÓN]** En caso de duda, conservar el previo más antiguo evita perder el valor original.
4. Si `preferences.json` se borró antes de la migración → no hay nada que migrar desde la app; queda el registro del instalador si existe.

### 5.7 Actualización encima

- `BackupPrintScreenValue` ve `Active=1` y no sobrescribe (`:200-203`).
- `[Registry]` puede reescribir `0`; con `Check` no lo hace si `actual != written`.
- El desinstalador final restaura el previo original (o el último previo si la app volvió a tomar tras un cambio del usuario).
- Si la actualización se hace con la tarea desmarcada, no se escribe ni se restaura; el registro se conserva y la app lo muestra.

### 5.8 Desinstalación por otro usuario

`HKCU` es del usuario que ejecuta el desinstalador. Si otra cuenta desinstala (por ejemplo, un administrador), verá **su** HKCU, no el del usuario original: no restaurará el ajuste de aquel. El instalador es por usuario y la entrada ARP también (`docs/instalador.md:136-138`), así que lo normal es desinstalar con la misma cuenta. Se documenta como límite; cargar el hive ajeno requeriría administración y no se contempla.

---

## 6. Conflicto M-06 y nueva decisión

### 6.1 El conflicto

- `docs/pruebas.md` M-06 (:527) espera que el instalador **no** escriba el ajuste (`:557-558`) y que desinstalar **no** lo cambie (`:575-577`), y considera fallo que la desinstalación lo reescriba (`:595`).
- `docs/fase-1.md:39` dice que no se reescribirá «al actualizar, arrancar o desinstalar».
- `docs/instalador.md:141-144` y `:163-164` documentan lo contrario: el instalador guarda el previo y lo restaura al desinstalar.
- El `.iss` actual escribe (`:137`) y restaura (`:278-281`).
- `docs/swarm/reports/FULL-27-documentacion.md:183` ya marca M-06 como desactualizada.
- Main pide ahora una **tercera** conducta: restaurar al desinstalar, pero **solo si el valor actual sigue siendo el escrito por Capturador**.

### 6.2 Nueva decisión propuesta

> **Desinstalar restaura el ajuste de Impr Pant solo si el valor actual es exactamente el que escribió Capturador. Si no coincide, o no se puede leer, no se toca: se avisa al usuario (interactivo) o se deja constancia en el log (silencioso). La app nunca cambia el ajuste al arrancar sin un registro propio o una acción explícita; el instalador solo lo cambia si la tarea está marcada, la política lo permite y hay respaldo.**

### 6.3 Cambios documentales

| Archivo | Línea | Cambio |
|---|---|---|
| `docs/fase-1.md` | `:39` | Sustituir «no se reescribirá en silencio al actualizar, arrancar o desinstalar» por: «No se reescribirá en silencio: el arranque no toma Impr Pant por su cuenta y el desinstalador restaura el valor previo solo si el actual sigue siendo el escrito por Capturador; si no, avisa y no lo toca.» |
| `docs/pruebas.md` | M-06 `:527-604` | Reescribir pasos y expectativas (§6.4). |
| `docs/instalador.md` | `:141-144`, `:163-164` | Decir que la restauración es condicional y que el respaldo vive en `HKCU\Software\Capturador\PrintScreen`; actualizar la tabla. |
| `docs/instalador.md` | `:232-236` | Alinear con «el arranque no toma por su cuenta». |
| `packaging/capturador.iss` | `:98-101` | Corregir: la app reconcilia al arrancar sin tomar por su cuenta; el instalador decide la toma con la tarea. |
| `packaging/capturador.iss` | `:155-175` | Actualizar la guía: restauración condicional y opción en Ajustes. |
| `docs/instalador.md` | `:194-238` | Actualizar el flujo de Impr Pant. |

### 6.4 Nueva prueba M-06

**M-06 · Instalación, actualización y desinstalación con Impr Pant**

Preparación: guardar valor actual de `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` (o «ausente»), el contenido de `HKCU\Software\Capturador\PrintScreen` (o «no existe») y `HKCU\...\Run\Capturador`.

Casos:

| Caso | Pasos | Esperado |
|---|---|---|
| M-06a Restauración | Instalar con la tarea marcada; no tocar Windows; desinstalar | Se restaura el valor previo exacto (o se borra si no existía). El registro de propiedad se limpia. |
| M-06b Cambio del usuario | Instalar; poner el valor a `1` en Configuración de Windows; desinstalar interactivo | No se toca (`1` sigue). Se muestra aviso. |
| M-06c Preferencias borradas | Instalar; borrar `%LOCALAPPDATA%\Capturador\preferences.json`; desinstalar | Se restaura igualmente (registro). |
| M-06d Silencioso | `setup /SILENT` y `unins000 /SILENT` sin tocar el valor | Se restaura; sin diálogos. |
| M-06e Silencioso con cambio | Instalar; cambiar a `1`; desinstalar silencioso | No se toca; el log lo indica. |
| M-06f Actualización | Instalar; ejecutar `0`; instalar encima; desinstalar | El respaldo original no se pierde; se restaura el valor previo original. |
| M-06g Sin la app | Instalar y desinstalar sin abrir Capturador | Se restaura (lo hizo el instalador). |
| M-06h Tarea desmarcada | Instalar con `/TASKS="!printscreen"` | No se escribe `0` ni se crea registro; desinstalar no cambia nada. |
| M-06i Política bloqueante | Con `MakePrintScreenKeyYieldable=0` (VM) instalar | Aviso; no se escribe el valor de usuario; la guía ofrece alternativa. |
| M-06j Otro usuario | Instalar como A; desinstalar como B | B no toca el HKCU de A (documentado). |

**Criterio de fallo:** restaurar un valor que no escribió Capturador; no restaurar el suyo; escribir en HKLM; pedir UAC; sobrescribir el respaldo en una actualización; dejar el registro de propiedad tras una restauración verificada.

---

## 7. Casos límite

| Caso | Detección | Comportamiento propuesto | Riesgo residual |
|---|---|---|---|
| **Otra app con Impr Pant (hook invisible)** | `RegisterHotKey` puede devolver éxito; no hay API para ver el hook | Entrega sin verificar; a los 15 s se dice que no se pudo verificar. Se sugiere el alternativo. No se desinstala ni se ataca a la otra app. | No se puede garantizar detección; el usuario decide. Coincide con `src/hotkeys.rs:566-612`. |
| **Otra app con el alternativo (1409)** | Sonda `RegisterHotKey` con id temporal en el mismo contexto; cualquier `FALSE` es fallo | «Ocupado»; se prueban los de la lista; no se promete. | Los hooks de otras apps no se detectan; éxito de sonda ≠ entrega. |
| **AltGr en otras distribuciones** | `ToUnicodeEx` con la distribución activa al capturar | Aviso y confirmación si produce carácter; recomendación de chords sin Ctrl+Alt. | Cambiar de distribución después no se detecta hasta recapturar. |
| **Política de equipo** | Lectura HKLM `MakePrintScreenKeyYieldable=0` | No tomar; no pedir admin; ofrecer alternativo. Liberar lo propio sí. | La política puede cambiar en caliente; se relee al abrir Ajustes. |
| **Ventanas elevadas / UAC** | No hay señal fiable | Se documenta: HKCU no necesita elevación; el escritorio seguro del UAC no recibe atajos; una app elevada puede tener la tecla. | No mitigable desde la app. |
| **Múltiples instancias** | Mutex `Local\...` por sesión | Una por sesión; en dos sesiones del mismo usuario, releer antes de escribir y avisar si cambió. | Carrera entre sesiones; sin bloqueo entre procesos. |
| **El usuario cambia Recortes mientras Capturador corre** | Sondeo de `printscreen::Cache` (5 s, `src/printscreen.rs:51-59`) y relectura al abrir Ajustes (`src/ui/settings_bridge.rs:12`) | Se muestra `mismatch`; **no** se reescribe. Ofrece «Volver a tomar» (previo = actual) o «Dejar como está». | Si el usuario cambia a `0`, la igualdad con `written` no distingue quién lo puso. |
| **Valor cambiado entre escritura y desinstalador** | Comparación en el desinstalador | No restaurar si no coincide; avisar/log. | TOCTOU entre comparar y escribir: se relee después y se avisa. |
| **`preferences.json` borrado o «Restablecer valores»** | Registro canónico; `ResetDefaults` preserva los campos | Rehidratar; nunca borrar el respaldo. | Si se borran ambos almacenes, no hay restauración. |
| **App que nunca arrancó tras instalar** | Registro creado por el instalador | Desinstalar restaura. | Ninguno si el instalador creó el registro. |
| **Instalación silenciosa** | `WizardSilent`/equivalente | Mismas reglas que interactivo. | `WizardIsTaskSelected` en silencio (verificar). |
| **Actualización** | Registro activo | No sobrescribir; no restaurar durante la instalación. | Si el usuario desmarcó la tarea en la actualización, no se libera hasta Ajustes/desinstalación. |
| **Valor ausente** | `RegValueExists=false` | `previous=Missing`; restaurar = borrar. | Ninguno. |
| **Valor previo era `0`** | `previous == written` | No se crea registro (no hay cambio que restaurar). | Si el usuario luego pone `1`, no se restaura `0`; se respeta su `1`. |
| **Error de lectura** | `Unavailable` | No escribir/no restaurar; avisar. | El usuario puede reintentar. |
| **Registro incoherente** | `WasPresent=1` sin `PreviousValue` | No adivinar; avisar; ofrecer descartar. | Se pierde la restauración automática. |
| **Dos almacenes en desacuerdo** | Comparación al arrancar | Gana el registro; se corrige el espejo y se avisa. | Si el registro está corrupto, se puede perder el previo del espejo. |
| **Cierre inesperado entre escritura y respaldo** | Orden registro → HKCU → espejo | Si murió tras el registro y antes de `0`, el desinstalador ve `actual != written` y no toca. Si murió tras `0`, el registro permite restaurar. | Nunca se pierde un valor que se hubiera cambiado. |
| **Desinstalador silencioso con valor ajeno** | `actual != written` | No tocar; `Log` y `LastChange=mismatch`; `Active=0`. | El valor del usuario queda tal cual (correcto). |
| **Usuario sin permiso sobre HKCU** | Error de `RegOpenKeyExW` | Estado «no disponible»; sin acciones; reintentar. | No se puede arreglar desde la app. |

---

## 8. Fases, esfuerzo y pruebas

### 8.1 Fases ordenadas

| Fase | Contenido | Esfuerzo | Salida / criterio |
|---|---|---|---|
| **F0** | Cerrar decisión y documentación: este informe, §6, comentario `.iss:98-101`. | **S · 4 h** | Docs coherentes; main aprueba. |
| **F1** | Modelo `preferences`: `printscreen_written_value`, `printscreen_origin`, `capture_fallback`; migración, saneado, `ResetDefaults` preservando el respaldo; pruebas unitarias. | **M · 12 h** | `cargo test` de preferencias verde; archivos antiguos cargan. |
| **F2** | Registro unificado `HKCU\Software\Capturador\PrintScreen`: lectura/escritura/limpieza, migración desde `Installer` y el espejo, función pura `plan`, pruebas con clave temporal. | **M · 16 h** | Tabla §2.6 cubierta por pruebas; no toca el HKCU real en tests. |
| **F3** | Lógica tomar/liberar en la app: sustituir el arranque (`run.rs:203`), botón deshacer, transacción con re-registro, alternativa persistida; avisos. | **L · 24 h** | Flujos de §4 probados con dobles; sin escrituras sorpresa. |
| **F4** | UX de Ajustes: filas, estados, textos, confirmaciones, a11y; puente de acciones nuevas; pruebas de modelo/cobertura. | **L · 24 h** | Se ve y se opera todo lo de §3; pruebas de vista. |
| **F5** | Instalador/desinstalador Inno: registro unificado, `Check`, restauración condicional, silencioso, migración, guía; compilar y probar la matriz M-06 en Windows. | **M · 16 h** | Matriz §6.4 ejecutada; sin UAC; sin HKLM. |
| **F6** | Pruebas manuales finales (entrega real, AltGr, política en VM, otra app, actualización) + documentación + cierre. | **M · 12 h** | Evidencia adjunta; docs sincronizadas. |
| | **Total** | **≈108 h (12–17 días)** | |

Dependencias: F0 → F1 → F2 → F3 → F4 (F3 y F4 pueden solaparse) → F5 → F6.

### 8.2 Pruebas automatizables

- **Preferencias:** defectos, roundtrip de los campos nuevos, archivo antiguo sin campos, saneado, claves desconocidas preservadas, `ResetDefaults` conserva el respaldo, tipos inválidos son `Corrupt` (donde corresponda).
- **Registro (clave temporal):** leer/escribir/limpiar; `WasPresent=1` sin previo se rechaza; `WrittenValue` ausente se interpreta; migración desde `Installer`; migración desde el espejo.
- **`plan` (puro):** toda la tabla §2.6, incluidos error de lectura, política bloqueante, `actual == previous`, `actual` distinto.
- **Ajustes:** filas y textos por estado; cobertura de `ActionClass::ALL` con las acciones nuevas; conflicto de atajos; AltGr con una tabla de caracteres inyectada.
- **Atajos:** plan de re-registro con y sin alternativa; rollback; `Ctrl+S` reservado.

### 8.3 Pruebas manuales

- M-06a…j (§6.4).
- Pulsación física de Impr Pant con Capturador abierto, otra app enfocada y Recortes activo/desactivado.
- Entrega con otra app que tenga un hook (si se dispone de una).
- `Ctrl+Alt+C` y `Ctrl+Alt+X` libres/ocupados en el equipo de referencia.
- AltGr: escribir `Ctrl+Alt+E` en un editor con el atajo registrado (debe quedar bloqueado el carácter) y comprobar el aviso.
- Política `MakePrintScreenKeyYieldable=0` en una VM de pruebas.
- UAC/ventana elevada.
- Instalación y desinstalación silenciosas, con y sin `/TASKS`.
- Dos sesiones del mismo usuario (si se puede).

---

## 9. Supuestos y preguntas abiertas para main

**Supuestos a confirmar al implementar**

1. `UninstallSilent` (o equivalente) existe en Inno 6 para distinguir la desinstalación silenciosa. Si no, se comprueba el parámetro `/SILENT`.
2. `WizardIsTaskSelected('printscreen')` refleja `/TASKS` en instalación silenciosa. Si no, se reescribe la decisión de tarea en `[Code]`.
3. `Log` funciona en el desinstalador (para dejar constancia en silencioso).
4. `[Registry]` con `Check:` se evalúa después de `ssInstall`, donde se crea el respaldo. (Es el orden que ya asume el código actual.)
5. La escritura del ajuste de Impr Pant puede requerir cerrar sesión para que la tecla cambie de dueño; la relectura del DWORD sí es inmediata.

**Preguntas**

1. ¿Se acepta que el arranque deje de escribir Impr Pant sin una acción del usuario? Es la opción recomendada, pero cambia el comportamiento actual.
2. ¿La alternativa por defecto debe ser `Ctrl+Alt+C` (recomendada) o mantenerse `Ctrl+Alt+X` (ya probada libre)?
3. ¿La desinstalación interactiva debe restaurar sin preguntar cuando el valor coincide, o confirmar con el usuario? (Propuesta: confirmar; silenciosa: restaurar.)
4. Si el valor no coincide, ¿basta avisar o se ofrece un «restaurar de todos modos» con doble confirmación? (Propuesta: no ofrecerlo en la primera versión.)
5. ¿Se persiste el resultado «entrega verificada» o solo se muestra en la sesión? (Propuesta: solo sesión; un estado verificado de ayer no prueba nada hoy.)
6. ¿La tarea del instalador debe seguir marcada por defecto? (Propuesta: sí, con el aviso y la restauración condicional.)

---

## Decisiones confirmadas por el usuario

1. **Instalador:** la tarea de Impr Pant sigue **marcada por defecto**; se toma Impr Pant al instalar.
2. **Arranque de la app:** no toma Impr Pant en silencio; requiere **aprobación explícita** del usuario. Por defecto se quiere Impr Pant, pero solo con esa aprobación; si no la da, se usa el atajo alternativo (propuesto `Ctrl+Alt+C`; `Ctrl+Alt+X` ya está implementado como reserva).
3. **Desinstalación:** si el valor actual coincide con el que puso Capturador, se restaura **sin preguntar**; si no coincide, no se pisa y se avisa.
4. **Propiedad:** restaurar solo si `actual == valor escrito por Capturador`.

---

*Fin del diseño. No se ha modificado código, instalador, configuración ni git; este informe es el único archivo escrito.*