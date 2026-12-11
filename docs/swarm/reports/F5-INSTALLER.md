# F5-INSTALLER · Instalador y desinstalador de Impr Pant

**Proyecto:** Capturador (Windows, Rust + Inno Setup 6) · **Fecha:** 2026-12-11
**Alcance:** `packaging/capturador.iss`, guía del instalador y documentación.
No se editó `src/`, no se compiló el instalador y no se ejecutó ninguna
instalación.

## Archivos tocados

- `packaging/capturador.iss`: registro unificado, migración, toma condicional
  y restauración verificada.
- `packaging/impr-pant-guia.txt`: respaldo duradero, restauración condicional
  y arranque sin toma silenciosa.
- `docs/instalador.md`: tabla de «Qué escribe exactamente y qué no», flujo de
  Impr Pant, reversión, verificación estática y checklist (I-09, I-14, I-17,
  I-23, I-24, I-25).
- `packaging/README.md`: menciones al respaldo antiguo, a la actualización y
  a la restauración condicional.
- `docs/swarm/reports/F5-INSTALLER.md`: este informe.

No se tocó `docs/swarm-status.md`.

## Estructura del registro

Respaldo canónico en `HKCU\Software\Capturador\PrintScreen` (por usuario,
escribible sin UAC; sobrevive al borrado de `%LOCALAPPDATA%\Capturador`):

| Valor | Tipo | Contenido |
|---|---|---|
| `Schema` | DWORD | 1 |
| `Active` | DWORD | 1 mientras Capturador posea un cambio pendiente de restaurar |
| `WasPresent` | DWORD | 0/1; 1 si el valor existía antes |
| `PreviousValue` | DWORD | Solo si `WasPresent`=1; valor exacto anterior |
| `WrittenValue` | DWORD | 0 (lo único que escribe Capturador) |
| `ChangedAt` | DWORD | Segundos desde 1970 calculados con el reloj local (diagnóstico) |
| `Origin` | SZ | `installer` o `legacy-installer` |
| `LastChange` | SZ | `applied`, `reverted`, `mismatch` o `unreadable` |

`HKCU\Software\Capturador\Installer` queda solo como origen de migración y
como compatibilidad del desinstalador; se borra cuando queda vacía.

## Flujo implementado

- **Instalar/actualizar (`ssInstall`, `TakePrintScreen`):**
  1. Tarea desmarcada (`/TASKS="!printscreen"` incluido): no se escribe nada ni
     se crea registro.
  2. Migración de la clave antigua si existe `WasPresent` y no hay registro
     nuevo (`Origin=legacy-installer`, `WrittenValue`=0, `Active`=1); después
     se limpia la clave antigua.
  3. Directiva `MakePrintScreenKeyYieldable`=0: no se escribe el valor de
     usuario y se avisa.
  4. `Active`=1: no se sobrescribe el respaldo ni se reescribe el valor.
  5. Valor actual ya 0: no se reclama ni se crea respaldo.
  6. Se escribe el respaldo **antes** del valor; si el respaldo falla, no se
     escribe el valor. Si el valor ya existía se guarda `PreviousValue`; si no,
     `WasPresent`=0 (la restauración será borrar el valor).
  7. Se escribe `PrintScreenKeyForSnippingEnabled`=0 y se relee. Si la
     relectura falla, el respaldo se conserva; si devuelve otro valor, se marca
     `Active`=0 y `LastChange=mismatch`.
- **Post-instalación (`ssPostInstall`):** avisa según el resultado (aplicado,
  ya era 0, bloqueado, cambio activo, no verificado o desajuste), salvo en
  silencio.
- **Desinstalar (`usPostUninstall`, `RestorePrintScreenValue`):** lee el
  registro nuevo (o el antiguo como compatibilidad); si no hay o `Active`=0,
  no hace nada. Compara el valor actual con `WrittenValue`:
  - `actual == written`: restaura el previo (o borra el valor si no existía)
    **sin preguntar**, relee para verificar y solo entonces limpia el registro.
  - `actual == previous`: ya restaurado; limpia sin escribir.
  - difieren o lectura fallida: no toca el valor; en interactivo avisa con
    `MsgBox`, en silencio deja `LastChange` y `Active`=0 en el log.
  - respaldo incoherente (`WasPresent`=1 sin `PreviousValue`): no toca, avisa
    o registra.
  - No existe ninguna opción de «restaurar de todos modos».

## Decisiones del .iss

- **Se eliminó `[Registry]`.** Toda la escritura vive en `[Code]` tras el
  respaldo. Motivo: las condiciones (tarea, directiva, respaldo creado, cambio
  activo y relectura) se evalúan en un único sitio, sin depender del orden entre
  `ssInstall` y la sección `[Registry]` ni de un `Check` con estado global.
  Contrapartida: se pierde el rollback automático de `[Registry]` si la
  instalación falla a medias; el registro de propiedad permite recuperar el
  valor con el desinstalador.
- **No se reescribe en actualizaciones:** con `Active=1` no se toca ni el
  respaldo ni el valor, aunque el valor actual siga siendo 0.
- **Sin tarea, sin registro:** la migración solo corre con la tarea marcada para
  respetar «no crear registro» cuando se desmarca.
- **`WizardIsTaskSelected('printscreen')`** es la única fuente de la decisión de
  tarea, igual que en el código anterior.

## Revisión estática realizada

- Secciones en orden `[Setup] → [Languages] → [Tasks] → [Files] → [Icons] →
  [Run] → [Code]`; sin `[Registry]` ni secciones desconocidas.
- `begin`/`end` y `case`/`end` equilibrados por procedimiento; paréntesis y
  comillas balanceados línea a línea.
- Funciones y procedimientos declarados antes de usarse; sin nombres
  duplicados; sin restos de `BackupPrintScreenValue` ni
  `PrintScreenBackupSubKey`.
- Los cuatro orígenes de `[Files]` existen (ejecutable release, `TERCEROS.txt`,
  `licenses\` y la guía).
- `.iss` y `impr-pant-guia.txt` conservan UTF-8 con BOM y fin de línea LF.

## Pendientes de validación

- **Compilación con `ISCC.exe`**: no ejecutada; sigue pendiente de autorización
  del usuario según `docs/instalador.md` y `docs/plan.md`. La revisión estática
  no sustituye al compilador.
- **Matriz M-06 (a–j)** en una máquina Windows real: restauración, cambio del
  usuario, preferencias borradas, silencioso con y sin cambio, actualización,
  tarea desmarcada, directiva bloqueante y otro usuario.
- Supuestos que solo confirma el compilador o la prueba manual: `Int64` y el
  cast a `Cardinal` en `UnixNow`; `RegGetValueNames`/`RegGetSubkeyNames`;
  `WizardSilent` dentro del desinstalador; `RegWriteDWordValue` devolviendo
  Boolean; y que `WizardIsTaskSelected` refleje `/TASKS` en instalación
  silenciosa. Al no haber `[Registry]`, un falso negativo en silencio ya no
  puede escribir el valor sin respaldo: simplemente no aplicaría Impr Pant y
  habría que leer `/TASKS` explícitamente para aplicarlo.
- No se ejecutó el instalador ni se modificó ningún ajuste de Windows.
