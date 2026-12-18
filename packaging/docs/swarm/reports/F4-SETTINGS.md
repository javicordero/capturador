# F4-SETTINGS · Tarjetas «Atajo de captura» e «Impr Pant en Windows»

**Proyecto:** Capturador (Windows 11, Rust + GUI Rune) · **Fecha:** 2026-12-11
**Estado:** F4 implementada en el working tree, **sin commit** (prohibido por el encargo).
**Diseño de referencia:** `docs/swarm/reports/impr-pant-design.md` §3 completo.
**Dependencias:** F1 (`preferences`), F2 (registro canónico) y F3 (tomar/liberar y arranque conciliador), ya en el árbol.

## Resumen

Ajustes vuelve a mostrar la tarjeta de Impr Pant, ahora con el alcance nuevo:
elegir el atajo de captura (Impr Pant o alternativa), ver el estado real de
Windows, la entrega de la tecla y el respaldo, y ejecutar solo las acciones que
el estado permite. La toma y la restauración siguen siendo explícitas y
condicionadas; el arranque no toma nada por su cuenta (F3 se conserva).

## Archivos tocados

| Archivo | Cambio |
|---|---|
| `src/settings.rs` | `HotkeyField::CaptureFallback`; acciones nuevas; campos de estado en `RuntimeStatus`; `PrintScreenDelivery`; validación del grabador (reserva, AltGr con sonda inyectable, confirmación de Impr Pant); `all_hotkey_conflicts`; `printscreen_policy_blocked()`; confirmación de descarte. |
| `src/settings_view.rs` | Tarjetas «Atajo de captura» → «Combinaciones» → «Impr Pant en Windows»; interruptor derivado; lista corta de alternativas; filas de estado y acciones por estado; 4 clases nuevas en `ActionClass` (15 → 19). |
| `src/settings_texts.rs` | 42 claves nuevas ES/EN (`settings.capture.*` y `settings.printscreen.*`); catálogo 47 → 89. |
| `src/ui.rs` | Campos de estado del panel: registro canónico leído, desajuste, valor actual, entrega y generación de la comprobación. Conserva el refactor previo de `ui.rs` sin tocarlo. |
| `src/ui/settings_bridge.rs` | Publica los campos nuevos en `RuntimeStatus`; sonda de registro antes de aceptar un atajo; acciones nuevas al anfitrión; al cambiar la alternativa re-sincroniza su registro. |
| `src/ui/shortcuts.rs` | `hotkey_field_index` devuelve `Option` (la alternativa no tiene ranura); `probe_hotkey`; `capture_registration_failed`; `registration_error` compartido. |
| `src/ui/printscreen_setting.rs` | `refresh_printscreen` lee el registro y calcula el desajuste; estado de entrega con generación; acciones `check`, `retry`, `retake` y `discard`; reseteos al cambiar de atajo. |
| `src/ui/tests.rs` | Índices `Option`; prueba de la sonda con doble inyectado. |

No se tocó `src/i18n.rs`: todos los textos nuevos pasan por `settings_texts`,
que es el catálogo de la ventana de Ajustes. No se editó
`docs/swarm-status.md`.

## Filas y estructura (§3.1/§3.2)

En **Atajos de teclado** (`Section::Capturas`), en este orden:

1. **Atajo de captura**
   - `capture` · fila «Capturar» (grabador existente, `Row::hotkey`).
   - `capture-printscreen` · interruptor «Usar Impr Pant» **derivado** de
     `hotkeys.capture`: ON = `Impr Pant`; OFF = `capture_fallback`. No hay
     booleano nuevo. Grabar otra combinación en «Capturar» lo apaga.
   - `capture-fallback` · elección corta: `Ctrl+Alt+C` (recomendado),
     `Ctrl+Alt+X` (seguro), `Ctrl+Mayús+C`, `Ctrl+Alt+F9`, más el valor actual si
     no está en la lista. Se evitan `Ctrl+Alt+A` y `Ctrl+Mayús+X`.
   - `capture-fallback-custom` · grabador para cualquier otra combinación.
   - Nota: con Impr Pant, Recortes deja de abrirse con esa tecla mientras
     Capturador esté abierto; Win+Mayús+S sigue funcionando; Windows puede pedir
     cerrar sesión.
2. **Combinaciones** · `session_toggle`, `session_finish`, `save_batch`.
   «Capturar» no se repite aquí (evita etiqueta y clave duplicadas).
3. **Impr Pant en Windows**
   - `printscreen-estado`, `printscreen-entrega`, `printscreen-respaldo`
     (filas de solo lectura con valor).
   - Dinámicas: `printscreen-aviso`, `printscreen-ocupado`,
     `printscreen-tomar`, `printscreen-restaurar`, `printscreen-volver-tomar`,
     `printscreen-descartar`, `printscreen-elegir-otro`,
     `printscreen-reintentar`, `printscreen-comprobar`,
     `printscreen-cancelar`.
   - Nota: cierre de sesión pendiente.

Todas usan `Row::hotkey`, `Row::toggle`, `Row::choice` y `Row::button`; no hay
widget nuevo.

## Matriz de estados (§3.4)

| Estado | Condición | Filas mostradas | Acción |
|---|---|---|---|
| Recortes activo | valor ≠ 0, sin respaldo | Estado «Impr Pant abre Recortes»; Entrega; Respaldo «Sin respaldo» | **Usar Capturador** (2 pulsaciones) y Comprobar entrega |
| Recortes activo con respaldo | valor ≠ 0 y respaldo activo | Estado, Entrega, Respaldo con valor/origen | **Restaurar ajuste** (2 pulsaciones) |
| Desactivado propio | 0 + respaldo | «Impr Pant es de Capturador» | **Restaurar ajuste** |
| Desactivado ajeno | 0 sin respaldo | «Impr Pant es de Capturador» | Ninguna: no se reclama |
| Ausente | sin valor | «Sin definir: usa Recortes» | **Usar Capturador** |
| Política bloqueante | `MakePrintScreenKeyYieldable=0` | Estado «Bloqueado por política» | **Elegir otro atajo**; no se escribe |
| Ocupado (1409) | registro rechazado | «Atajo ocupado» | **Elegir otro atajo** |
| Entrega sin verificar | registro aceptado | «Aceptado; sin verificar» | **Comprobar entrega** (15 s) |
| Entrega en curso | comprobación armada | «Esperando la tecla 15 s» | — |
| Entrega verificada | la tecla llegó | «Entrega verificada» | — |
| Entrega no verificada | 15 s agotados | «No verificada en 15 s» | **Reintentar** y **Elegir otro atajo** |
| Lectura fallida | error de HKCU | Texto del error | **Reintentar** |
| Respaldo incoherente | activo sin previo | «Respaldo incompleto» | **Descartar respaldo** (2 pulsaciones) |
| Cambiado por otro | actual ≠ escrito y ≠ previo | Aviso de desajuste con actual/escrito | **Volver a tomar** o **Descartar respaldo** |
| Confirmación armada | `PrintScreenConfirm` | Botón en «Confirmar» | Segunda pulsación; **Cancelar** desarma |

`Restaurar ajuste` y la toma comparten el patrón de dos pulsaciones
(`PrintScreenConfirm::{Disable, Restore, Discard}`); el descarte también lo pide
por ser destructivo.

## Claves de texto (§3.3)

42 claves nuevas, todas con par ES/EN y detalle técnico en el tooltip:

- `settings.capture.shortcut`, `use_printscreen`, `fallback`,
  `fallback_custom`, `warning`.
- `settings.printscreen.action.{take,restore,check,retry,choose_other,retake,discard,cancel,confirm}`.
- `settings.printscreen.delivery{,.not_applicable,.press,.timeout,.unregistered,.unverified,.verified}`.
- `settings.printscreen.backup{,.present,.absent,.none,.incomplete}`.
- `settings.printscreen.origin.{installer,app,legacy_installer,legacy_preferences,unknown}`.
- `settings.printscreen.status.{snipping,capturador,undefined,unreadable,unknown,blocked,occupied}`.
- `settings.printscreen.{altgr,mismatch,note}`.

Las pruebas del catálogo comprueban orden, unicidad, paridad ES/EN, etiqueta
≤ 28, pista ≤ 64, detalle no vacío y que los tokens técnicos solo viven en el
detalle.

## Acciones y puente

- `SettingsAction` nuevas: `CheckPrintScreenDelivery`, `RetryPrintScreen`,
  `RetakePrintScreen`, `DiscardPrintScreenBackup` (las cuatro son *runtime*:
  no tocan `preferences.json` por sí mismas).
- `HotkeyField::CaptureFallback`: se edita en la tarjeta pero **no** entra en
  `HotkeyField::ALL` (no ocupa ranura fija); `hotkey_field_index` devuelve
  `None` y el puente re-sincroniza la alternativa viva tras guardar.
- `settings_bridge` conecta las acciones con las funciones de F3/`printscreen`:
  tomar, restaurar condicionado, comprobar entrega, reintentar, volver a tomar
  (descarta el respaldo viejo y vuelve a tomar con el valor actual), descartar
  respaldo y cambiar a la alternativa.
- Grabador: sintaxis y reservas (`Ctrl+S`); duplicados internos incluida la
  alternativa **solo si estará activa**; sonda del registro real con id
  temporal (FALSE = fallo, 1409 = ocupado) antes de aceptar; vacío rechazado.
  Impr Pant sin modificadores no se sondea (va a su hilo) y una combinación ya
  viva se salta (la decide el plan atómico).
- AltGr: si el chord contiene Ctrl+Alt se consulta la distribución activa con
  `ToUnicodeEx`; si escribe un carácter se avisa y exige una segunda pulsación.
  Las pruebas inyectan una tabla de caracteres (`set_layout_probe`), sin
  simular entrada.
- Accesibilidad: etiquetas por fila (incluido valor y estado), foco solo en
  filas con control interactivo, ↑/↓ entre filas, ←/→ en interruptores,
  Enter/Espacio activan, Esc cancela la captura o la confirmación.

## Verificación (cifras exactas)

| Comando | Resultado |
|---|---|
| `rustfmt` sobre los archivos tocados + `cargo fmt --all -- --check` | OK (sin diferencias) |
| `cargo test --locked` | **882 passed, 0 failed, 3 ignored** (885 ejecutadas) |
| `cargo check --locked` | OK, **0 errores y 0 avisos** |
| `cargo check --locked --tests` | OK, **0 errores y 0 avisos** |

Las 3 ignoradas son las sondas opt-in preexistentes (`reg01_t7...`,
`memory_probe_4k_dib`, `manual_registry_roundtrip`). La línea base de F3 era
874; F4 deja 882 (+8 netas): 4 pruebas nuevas en `settings`, 3 en
`settings_view` y 1 en `ui` (más dos pruebas de retirada sustituidas).

Pruebas nuevas destacadas: elección de Impr Pant con doble pulsación, AltGr con
tabla inyectada, conflicto de la alternativa solo si está activa, descarte con
confirmación, interruptor derivado ON/OFF, matriz de filas por estado,
cobertura de las acciones nuevas en todos los estados y sonda de registro con
doble inyectado.

## Decisiones

1. Sin booleano de modo: el interruptor y la tarjeta se derivan de
   `hotkeys.capture`.
2. Las únicas filas estáticas admitidas son los estados de la tarjeta de Impr
   Pant (con valor y explicación); el guardián de «solo filas interactivas» se
   ajustó a esa excepción documentada.
3. «Capturar» vive solo en su tarjeta; «Combinaciones» conserva las otras tres.
4. La toma y la restauración nunca se ejecutan a ciegas: la restauración compara
   con `WrittenValue` (F2/F3) y el desajuste se muestra sin pisar.
5. Un fallo de liberación no revierte el atajo nuevo: se avisa y el respaldo
   queda para reintentar.

## Pendientes

- **Validación manual en Windows real:** toma con confirmación, entrega física
  de Impr Pant, cambio de atajo y reversión, alternativa `Ctrl+Alt+C` /
  `Ctrl+Alt+X`, política bloqueante en VM, AltGr real con el carácter escrito,
  desajuste provocado desde Configuración de Windows y cierre de sesión.
- **Capturas visuales:** las dos tarjetas en ES/EN, y los estados bloqueado,
  ocupado, desajuste y respaldo incompleto. En esta tarea no se generaron.
- Instalador/desinstalador (F5) con el registro canónico y la restauración
  condicional; y la prueba M-06 reescrita.