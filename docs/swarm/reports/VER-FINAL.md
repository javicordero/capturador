# VER-FINAL · Verificación independiente de la ronda Impr Pant

**Proyecto:** Capturador (Windows, Rust + Inno Setup 6) · **Fecha:** 2026-12-11
**Repo:** `C:\Users\Usuario\Desktop\capturador`
**Tipo:** verificación independiente. No se arreglaron hallazgos nuevos: solo los
dos restos documentales conocidos. No se compiló ni ejecutó el instalador, no se
simuló entrada, no se tocó el registro real del usuario, no se hizo commit ni
push.

## Veredicto

**APTO CON PENDIENTES MANUALES.** La suite, `cargo check`, `cargo check --tests`
y `cargo fmt` están en verde; el esquema del registro y la regla de propiedad
coinciden en código, `.iss` y documentación principal. Quedan pendientes
manuales (compilar el instalador, matriz M-06, entrega física, AltGr, política en
VM) y varios textos menores desactualizados, listados en Hallazgos.

## 1. Comandos y resultados exactos

| Comando | Resultado |
|---|---|
| `cargo test --locked` | **885 pruebas: 882 passed, 0 failed, 3 ignored** (`test result: ok. 882 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 2.02s`; `$LASTEXITCODE` = 0). |
| `cargo check --locked` | Exit 0, **0 errores y 0 avisos** (`Finished dev profile [unoptimized + debuginfo] target(s) in 1.50s`). |
| `cargo check --locked --tests` | Exit 0, **0 errores y 0 avisos** (`Finished ... in 0.39s`). |
| `cargo fmt --all -- --check` | Exit 0 (sin diferencias). |

Nota: la primera invocación de `cargo test` con `2>&1` en PowerShell mostró
código de salida 1 por cómo Windows PowerShell convierte en error el stderr de
cargo (`NativeCommandError`); la salida contenía `test result: ok` y la
repetición con `--quiet; "LASTEXIT:$LASTEXITCODE"` devolvió `LASTEXIT:0`. No es
un fallo de la suite.

## 2. Git

`git log --oneline -3`:

```
e949794 Create Rune app scaffold
```

Sin commits nuevos: solo el commit inicial del scaffold.

`git status --short`:

```
 M Cargo.lock
 M Cargo.toml
 M README.md
 M src/main.rs
 D src/view.rs
?? --scene
?? .opencode/
?? AGENTS.md
?? docs/
?? packaging/
?? src/batch.rs
?? src/capture.rs
?? src/capture_modes.rs
?? src/clipboard.rs
?? src/combine.rs
?? src/folder_picker.rs
?? src/gallery.rs
?? src/history.rs
?? src/history_runtime.rs
?? src/hotkey_host.rs
?? src/hotkeys.rs
?? src/i18n.rs
?? src/icons.rs
?? src/naming.rs
?? src/panel_activation.rs
?? src/panel_click_diag.rs
?? src/panel_frame.rs
?? src/panel_state.rs
?? src/panel_theme.rs
?? src/panel_thumbs.rs
?? src/panel_view.rs
?? src/pin.rs
?? src/pin_runtime.rs
?? src/platform.rs
?? src/preferences.rs
?? src/printscreen.rs
?? src/printscreen_setup.rs
?? src/save_flow.rs
?? src/screenshots.rs
?? src/settings.rs
?? src/settings_texts.rs
?? src/settings_view.rs
?? src/sound.rs
?? src/startup.rs
?? src/toast.rs
?? src/tray_runtime.rs
?? src/ui.rs
?? src/ui/
```

El working tree previo se conserva: no se ejecutó
`git checkout/restore/reset/stash/clean`. Las únicas escrituras de esta
verificación son las dos correcciones del apartado 7 (dentro de `docs/` y
`packaging/`, ambos sin seguimiento).

## 3. Barrido de referencias viejas

| Término | Resultado |
|---|---|
| «se aplica al arrancar» | **Hallazgo**: `src/settings_texts.rs:829` («el ajuste de Impr Pant se aplica solo al arrancar...»). En documentos no aparece. |
| «al arrancar se pone en 0» | Sin coincidencias. |
| «cambio automático» | Sin coincidencias. |
| `StartupGate` | Histórico/migración legítima: `docs/swarm-status.md:98` dice «el arranque ya no toma Impr Pant (sin StartupGate)». |
| «Ajustes → General» | Legítimo en `docs/pruebas.md:463,466`: «Ocultar al perder foco» y la cabecera de registro viven en la sección General (`docs/ajustes.md`; `settings.section.general` en `src/settings_texts.rs`). |
| «Arreglar Impr Pant» | Vigente: `src/panel_view.rs:340`, `src/i18n.rs:787`; README y `docs/fase-1.md` lo describen correctamente. |
| `HKCU\...\Installer` como respaldo vigente | No: `docs/instalador.md:171` y `docs/pruebas.md:576-579` lo tratan como clave antigua de migración/compatibilidad; el `.iss` migra y la borra (`packaging/capturador.iss:246-310`). |
| `Ctrl+Alt+X` como única alternativa | En documentos ya no: se describe `Ctrl+Alt+C` por defecto y X de reserva (`docs/ajustes.md:149,160,178`; `docs/pruebas.md:119,142,352`; `docs/plan.md:117`). **Hallazgo** en `src/printscreen.rs:219-224` (`fallback_advice`). |
| «tarjeta se retiró» | **Hallazgo**: `src/settings.rs:353-354` («la tarjeta que lo emitía se retiró de Ajustes»); la tarjeta se reintrodujo (`src/settings_view.rs:1869-1897`, prueba `the_printscreen_card_returns_with_its_new_scope`). |
| «no hay reversión desde Ajustes» | **Corregido** en `packaging/README.md` (resto conocido). Ya no aparece. |
| «Reintentar registro» | **Corregido** en `docs/investigacion.md` (resto conocido). Siguen: `src/i18n.rs:177,1149` (clave sin uso), `packaging/impr-pant-guia.txt:17` y `packaging/capturador.iss:335` (hallazgos). |

## 4. Coherencia docs ↔ código ↔ instalador

### 4.1 Esquema del registro

Idéntico en `src/printscreen.rs` (`RECORD_SUBKEY`, `read_record_at`,
`write_record_at`) y `packaging/capturador.iss` (`WritePrintScreenRecord`,
`ClearPrintScreenRecord`, `RestorePrintScreenValue`):

| Valor | Código Rust | `.iss` | Tipo |
|---|---|---|---|
| `Schema` | `RECORD_SCHEMA = 1` (`src/printscreen.rs:674,1549`) | `1` (`packaging/capturador.iss:259`) | DWORD |
| `Active` | `src/printscreen.rs:1550` | `:260` | DWORD |
| `WasPresent` | `:1553/1557` | `:261-267` | DWORD |
| `PreviousValue` | `:1554` | `:264` | DWORD |
| `WrittenValue` | `:1561` | `:268` | DWORD |
| `Origin` | `:1563` | `:270` | SZ |
| `ChangedAt` | `:1567` | `:269` | DWORD |
| `LastChange` | `:1571` | `:271` | SZ |

### 4.2 Regla de propiedad (`actual == written`)

- Código: `src/printscreen.rs:904-906` (`plan`), `:1377-1383` (`release`),
  `:1452-1457` (`reconcile`), `:780` (`ownership`).
- `.iss`: `packaging/capturador.iss:548-581`: solo restaura con
  `CurrentExists and (Current = WrittenValue)`, relee y verifica antes de
  limpiar el respaldo.
- Documentos: `docs/instalador.md:169,363-366,537`; `docs/ajustes.md:162-165`;
  `docs/pruebas.md:221,229-240,591-601`; `README.md:35`; `docs/fase-1.md:41`.

### 4.3 `docs/instalador.md` frente al `.iss` actual

Coincide en lo esencial: tabla de escrituras (`:154-172`), ausencia de
`[Registry]` (`:348`) y de `[UninstallDelete]`, migración de `...\Installer`
(`:171`), restauración sin preguntar solo si coincide (`:169,363-366`),
aviso interactivo y constancia en silencio, y checklist I-01..I-25
(`:498-540`). Dos matices en Hallazgos (`ChangedAt` local y `LastChange` en
rutas no legibles).

### 4.4 `docs/pruebas.md` M-01/M-06 y `docs/ajustes.md`

Las etiquetas y acciones citadas existen:

- `Usar Capturador`, `Restaurar ajuste`, `Comprobar entrega`, `Reintentar`,
  `Volver a tomar`, `Descartar respaldo`: `src/settings_texts.rs:464-541` y
  `src/settings_view.rs:1869-2015`.
- `Atajo de captura`, `Usar Impr Pant`, `Impr Pant en Windows`:
  `src/settings_texts.rs:176-217,725-730`.
- `capture_fallback` con defecto `Ctrl+Alt+C`: `src/preferences.rs:245,437`.
- Confirmación de toma con el DWORD, respaldo, `Win+Mayús+S` y cierre de sesión:
  `src/ui/printscreen_setting.rs:348`.
- `Origin=app-settings`: `src/ui/printscreen_setting.rs:189`.

### 4.5 Revisión estática del `.iss`

- Secciones: `[Setup] → [Languages] → [Tasks] → [Files] → [Icons] → [Run] →
  [Code]`; sin `[Registry]` ni `[UninstallDelete]`.
- `begin`/`end`: 69 `begin` y 70 `end`, contando el `end` del `case Month of`
  (bloques equilibrados).
- Comillas simples balanceadas línea a línea (0 líneas con número impar).
- 21 funciones/procedimientos declarados; todos los usos internos aparecen
  después de su definición. Los únicos nombres llamados no declarados en el
  script son primitivas de Inno/Pascal Script (`Reg*`, `Log`,
  `WizardIsTaskSelected`, `CreateOutputMsgPage`, `ExpandConstant`,
  `DecodeDate`, `DecodeTime`, `CompareText`).
- Sin nombres duplicados.

## 5. Hermetismo de las pruebas (no escriben en el HKCU real)

- `src/printscreen.rs:2003-2047`: `TempKey` crea
  `HKCU\Software\Capturador-Test\<pid>-<nanos>-<contador>` bajo un mutex que
  serializa el uso; `Drop` borra el subárbol y la clave padre. Nunca apunta a
  `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled`.
- `src/printscreen.rs:2172-2187`: la única lectura del ajuste real es
  `read_user_value()` antes/después, con `KEY_QUERY_VALUE`
  (`src/printscreen.rs:541-547`), y se afirma que el valor no cambia; no hay
  escritura.
- `src/printscreen.rs:2189-2315`: `FakeBackend` es un doble en memoria
  (política, valor actual, registro, legacy y log); no toca el registro.
- `src/ui/tests.rs` y `src/ui/printscreen_setting.rs`: ninguna llamada a
  `HKEY*`, `Reg*`, `reg add`/`reg query`; las pruebas usan estado en memoria,
  funciones puras y aserciones sobre el texto del código
  (`rg -n "HKEY|RegOpen|RegSet|RegQuery|reg add|reg query"` → sin
  coincidencias).

## 6. Hallazgos

| Sev. | Archivo:línea | Evidencia | Qué falta |
|---|---|---|---|
| Media | `src/settings_texts.rs:829` | `detail_es`: «...el ajuste de Impr Pant se aplica solo al arrancar y se deshace desde Configuración de Windows». Contradice el arranque conciliador y la acción «Restaurar ajuste». | Reescribir `detail_es`/`detail_en` con el contrato actual. |
| Baja | `packaging/impr-pant-guia.txt:17`; `packaging/capturador.iss:335` | Mandan pulsar «Reintentar registro»; la clave `action.retry_registration` (`src/i18n.rs:177,1149`) no la emite ningún componente. En Ajustes la acción es «Reintentar» (`src/settings_view.rs:2001-2011`). | Cambiar el texto a «Reintentar» en Ajustes → Atajos de teclado. |
| Baja | `src/printscreen.rs:219-224` | `fallback_advice()` ofrece `Ctrl+Alt+X` como alternativa; el defecto es `Ctrl+Alt+C` con X de reserva (`src/preferences.rs:245`; `docs/ajustes.md:178`). | Alinear el texto. |
| Baja | `packaging/capturador.iss:170-190` | `UnixNow` usa `Now` (reloj local); el diseño pide segundos UNIX UTC. Solo diagnóstico (`ChangedAt`); ninguna decisión lo usa. | Usar UTC o documentar que es local. |
| Baja | `packaging/capturador.iss:485,503` | En silencio, «Active ilegible» y «WasPresent=1 sin PreviousValue» pasan `NewRecord=False`, así que no dejan `LastChange` ni `Active=0`; `docs/instalador.md:365` dice que en silencio se deja constancia. | Decidir si se marca el registro o se ajusta el documento. |
| Baja | `src/settings.rs:353-354` | Comentario «la tarjeta que lo emitía se retiró de Ajustes»; la tarjeta está de vuelta (`src/settings_view.rs:1869-1897`). | Actualizar el comentario. |
| Baja | `src/i18n.rs:177,1149` | Texto «Reintentar registro» sin uso. | Eliminar o reutilizar. |
| Baja (general) | `docs/fase-1.md:33` | «5 — No iniciada» pese a que existen la Fase 5, `packaging/` y la documentación de distribución. | Revisar los cortes de fase. |

Ningún hallazgo bloquea la funcionalidad verificable en este árbol.

## 7. Correcciones mínimas aplicadas (solo los dos restos conocidos)

1. `packaging/README.md:202-205`: «No hay reversión desde Ajustes de
   Capturador» → «También se puede revertir desde Ajustes de Capturador →
   Atajos de teclado → Impr Pant en Windows («Restaurar ajuste»), con la misma
   regla condicionada».
2. `docs/investigacion.md:43`: «usar **Reintentar registro**» → «usar
   **Reintentar** en Ajustes → Atajos de teclado (repite la lectura o la
   comprobación de entrega)».

No se editó ningún otro archivo. `docs/swarm-status.md` no se tocó.

## 8. Pendientes manuales (no ejecutados)

- Compilar el instalador con ISCC (pendiente de autorización del usuario).
- Matriz M-06 completa y entrega física de Impr Pant (15 s), AltGr real y
  política bloqueante en VM.
- Release recompilada antes de empaquetar: el binario de `target\release` está
  desfasado (`docs/instalador.md:108-113`).
- Capturas visuales de las tarjetas de Ajustes.