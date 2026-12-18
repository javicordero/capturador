# FIX-P1 · Instalador: consentimiento, respaldo y documentación de Impr Pant

- **Fecha:** 2026-12-09
- **Proyecto:** Capturador (Rust 2024, Windows).
- **Alcance:** FULL-26 H-01, FULL-27 H-01, FULL-25 H2 y FULL-17 PS17-02.
- **Archivos a cargo (únicos):** `packaging/capturador.iss`,
  `packaging/impr-pant-guia.txt`, `docs/instalador.md` y `packaging/README.md`.
- **Sin compilar ni ejecutar:** no se ejecutó `ISCC`, no se compiló con `cargo`,
  no se instaló/desinstaló nada y no se leyó ni escribió el registro real.
  Todo es revisión estática por lectura y comprobaciones de texto.

## Punto de partida

Los cuatro archivos ya traían una pasada parcial de arreglo cuando se abrieron en
esta sesión: la entrada `[Registry]` ya llevaba `Tasks: printscreen`, ya no
tenía `uninsdeletevalue` y `[Code]` ya tenía respaldo/restauración y relectura
posterior. Esta sesión **validó** esa implementación y cerró las contradicciones
documentales que quedaban (actualizaciones, reversión y arranque de la app).

## Estado final por punto

### 1. `[Registry]` condicionado a la casilla

- `packaging/capturador.iss:137`:
  `Root: HKCU; Subkey: "Control Panel\Keyboard"; ValueType: dword;
  ValueName: "PrintScreenKeyForSnippingEnabled"; ValueData: "0"; Tasks: printscreen`
- La tarea real en `[Tasks]` es `printscreen` (`capturador.iss:102`), el mismo
  nombre que usa `[Run]`.
- Sin `uninsdeletevalue`. Desmarcar la casilla impide la escritura; en silencio
  se aplican las tareas por defecto (marcada) salvo `/TASKS="!printscreen"`,
  documentado en los cuatro archivos.
- Se decidió **no** añadir `skipifsilent` a `[Registry]`: impediría aplicar la
  tarea incluso cuando un administrador la pide explícitamente con
  `/TASKS="printscreen"`. En silencio el consentimiento es el de las tareas
  (`/TASKS` o el valor por defecto), y así queda escrito.

### 2. Respaldo y restauración del valor previo

- `[Code]` guarda en `HKCU\Software\Capturador\Installer`:
  - `WasPresent` (DWORD 0/1) y `PreviousValue` (DWORD) si el valor existía;
  - `WasPresent = 0` si no existía.
- `BackupPrintScreenValue` corre en `ssInstall`, antes de que Inno procese
  `[Registry]`, y no sobrescribe un respaldo previo en una actualización.
- `RestorePrintScreenValue` corre en `usPostUninstall`: reescribe el DWORD
  previo o borra el valor si no existía, y limpia el respaldo.
- El flujo está documentado en `docs/instalador.md` (tabla de escrituras,
  diseño, revisión estática y checklist I-14/I-23/I-24) y en
  `packaging/README.md`.

### 3. Guía y documentos corregidos

- `packaging/impr-pant-guia.txt:8`: describe la escritura, el respaldo previo y
  la restauración al desinstalar; `:22-23` y `:29` describen la reversión.
- `docs/instalador.md`: la tabla «Qué escribe exactamente y qué no», el diseño,
  la sección de Impr Pant, la revisión estática y la checklist ya describen
  `[Registry]`, el respaldo y la restauración (sin afirmar que el instalador no
  toca la clave).
- `packaging/README.md`: «Qué hace el instalador», «Qué no hace» y el flujo de
  Impr Pant describen el consentimiento, la escritura y la restauración.
- La explicación del propio instalador (`PrintScreenGuide`,
  `capturador.iss:155-175`) también lo describe.

### 4. Comprobación posterior a la escritura

- `CheckPrintScreenAfterInstall` corre en `ssPostInstall`:
  - relee `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` y
    avisa si no quedó en `0`;
  - lee la directiva `HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer\
    MakePrintScreenKeyYieldable` y avisa si vale `0` (Windows retendrá la tecla).
- Los mensajes se omiten en instalación silenciosa (`WizardSilent`); siempre
  quedan en el log.
- Es la misma rama HKLM que consulta la app (`src/printscreen.rs:580`), así que
  no hay discrepancia de ubicación.

### 5. Sin promesa de reversión desde Ajustes

- `docs/instalador.md:299-300` dice explícitamente que no hay reversión desde
  Ajustes de Capturador (la tarjeta se retiró) y remite a Configuración de
  Windows o a desinstalar.
- `packaging/README.md:194-197` y `packaging/impr-pant-guia.txt:22-23` dicen lo
  mismo. La guía aclara ahora que la reversión se hace en Configuración de
  Windows y que Capturador no tiene ese botón en sus Ajustes.

## Cambios hechos en esta sesión

- `packaging/capturador.iss:3-8`: ruta de `ISCC.exe` corregida a
  `%LOCALAPPDATA%\Programs\Inno Setup 6\` (con alternativa para instalación de
  máquina); retirada la recomendación de 6.4.x.
- `packaging/capturador.iss:172-173`: la guía del instalador avisa de que volver
  a abrir Capturador puede reaplicar el ajuste al arrancar.
- `packaging/impr-pant-guia.txt:22`: reversión explícita por Configuración de
  Windows, sin botón en Ajustes de Capturador y con el aviso de reaplicación al
  arrancar.
- `docs/instalador.md:232-236`: corregida la afirmación falsa «la app no
  reaplica la decisión en arranques posteriores»; ahora describe el flujo de
  arranque de la app como independiente del instalador.
- `docs/instalador.md:293-296`: la reversión por Configuración de Windows ya no
  promete que baste con no desinstalar; se indica que el arranque de Capturador
  puede reaplicar el ajuste.
- `packaging/README.md:241-244`: corregida la afirmación «actualizar no reaplica
  la configuración de Impr Pant»; si la tarea sigue marcada, la actualización
  vuelve a escribir `0` y conserva el respaldo original.

## Verificación estática (propia)

| Comprobación | Resultado |
|---|---|
| Entrada `[Registry]` con `Tasks: printscreen` y sin `uninsdeletevalue` | OK (lectura + filtro de texto) |
| `BackupPrintScreenValue`, `RestorePrintScreenValue`, `CheckPrintScreenAfterInstall` presentes | OK |
| Directiva leída por el instalador | `MakePrintScreenKeyYieldable` en HKLM, igual que `src/printscreen.rs:580` |
| Secciones del `.iss` | `[Setup] → [Languages] → [Tasks] → [Files] → [Icons] → [Run] → [Registry] → [Code]`; sin secciones desconocidas |
| `begin`/`end` en `[Code]` | 15/15 |
| Comillas simples en `[Code]` | 90 (par) |
| Claves duplicadas en `[Setup]` | Ninguna |
| Fin de línea del `.iss` | LF (0 CRLF), como documenta `docs/instalador.md` |
| BOM de la guía | UTF-8 (EF BB BF) |

`git diff` no devuelve cambios porque `packaging/` y `docs/` están sin
versionar (`?? packaging/`, `?? docs/`): no hay una versión base en el índice
contra la que diferenciar. La validación es, por tanto, de lectura completa de
los cuatro archivos y de las comprobaciones anteriores, no un diff de git.

## Pendiente / riesgos residuales

- **Sin compilar:** `ISCC` no se ejecutó (no disponible por regla de esta
  tarea). La sintaxis de `Tasks:` en `[Registry]`, las funciones de registro y
  los mensajes no está confirmada por el compilador.
- **Sin prueba real:** no se instaló ni desinstaló; la restauración del valor
  previo no está verificada en una máquina Windows real.
- **Valor previo no DWORD:** `RegQueryDWordValue` distingue «ausente» de «existe
  como DWORD», pero no de «existe con otro tipo». Un valor de otro tipo se
  trataría como ausente y el desinstalador lo borraría. Es un caso anómalo; no
  se añadió código de tipos múltiples para no ampliar el riesgo sin compilador.
- **Fallos de escritura del respaldo:** el código no comprueba el retorno de
  `RegWriteDWordValue` del respaldo. Si HKCU denegara esa escritura, el
  instalador seguiría y el desinstalador no podría restaurar. No se añadió
  manejo de error para no introducir código no compilable sin `ISCC`.
- **Fuera de mis archivos:** `docs/pruebas.md:549` sigue diciendo que el
  instalador no escribe el ajuste, y `docs/plan.md:291` mantiene la formulación
  antigua. No los edité por la restricción de alcance; conviene que otro
  responsable los sincronice.
