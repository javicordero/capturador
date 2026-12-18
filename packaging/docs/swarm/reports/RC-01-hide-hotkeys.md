# RC-01 — ¿Ocultar el panel con la X desregistra los atajos globales?

Investigación. Solo se creó este fichero: no se editó código, ni el registro de Windows,
ni preferencias; no se mató ni reinició la instancia del usuario.

## Veredicto

- **Hipótesis (b) «ocultar desregistra»: REFUTADA** por medición — con el panel oculto,
  3 de los 4 atajos seguían reclamados por la instancia (HELD).
- **Hipótesis (a) «registrado pero la acción se descarta»: no explica Impr Pant** — el
  atajo de captura no lo tenía nadie (FREE); Windows entrega la tecla a Recortes con
  independencia de que el panel esté visible.
- **La X no es la causa**: ninguna ruta de ocultar libera el motor de atajos.
- Salvedad decisiva: la instancia medida era un **binario viejo** (§Instancia), así que la
  medición describe ese build, no necesariamente el código de hoy.

## MEDIDO (en vivo, panel oculto)

PID 3448, arranque 2026-12-09 01:30:12; ventana `Capturador` `IsWindowVisible=False`;
vivas `RuneSession`, `RuneTray` y la message-only `RuneGlobalShortcuts` (hwnd 0x70F06).
Sonda `RegisterHotKey(hwnd=NULL, id=4242, MOD_NOREPEAT|mods, vk)`; 1409 = ya registrado:

| Atajo | Preferencia | Estado OS |
|---|---|---|
| `Ctrl+Shift+S` | save_batch | **HELD** (1409) |
| `Ctrl+Impr Pant` | capture_append | **HELD** (1409) |
| `Ctrl+Shift+Impr Pant` | session_toggle | **HELD** (1409) |
| `Impr Pant` (sin mods) | capture | **FREE** |

`HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled`: **ausente** (efectivo por
defecto Win11 = Recortes). `MakePrintScreenKeyYieldable` (HKLM Explorer): **ausente**.
No se escribió nada. Al terminar, el proceso ya no existía y los **4 FREE** (incluida
`RuneGlobalShortcuts` = 0x0): los 3 HELD eran de esa instancia y la sonda no dejó teclas
secuestradas.

## Instancia viva vs. código actual

- Ejecutable: `target\debug\capturador.exe` (81.136.640 B, mtime 2026-12-09 01:29:20),
  arrancado 01:30:12 ⇒ corrió ese build. `target\release\capturador.exe`: 2026-12-08 22:14:24.
- Fuentes **más nuevas** que el exe: `ui.rs` 01:43:01, `settings_view.rs` 01:42:00,
  `view.rs` 01:40:37, `settings.rs` 01:39:56, `main.rs` 01:38:06, `Cargo.toml` 01:35:57.
- Conclusión: **el binario vivo NO corresponde a la compilación actual** (13 min anterior a
  la última edición de `ui.rs`); el alcance del delta en atajos/ocultar no se puede afirmar.

## Diagnóstico de clic

No existe `%TEMP%\capturador-click-diag-3448.log` ni ningún `capturador-click-diag-*` (solo
`capturador-capturas`, `capturador-combine-*`, `capturador-pin-runtime-tests`) ⇒
`CAPTURADOR_CLICK_DIAG` no estaba definido: **cero entradas** `effect:hide` / `still visible
after hide` que extraer. Ruta que habría usado: `%TEMP%\capturador-click-diag-<pid>.log`
(`panel_click_diag.rs:143-146`). Marcas si se activa: `ui.rs:1306` `log_visibility(true,
"effect:show")`, `ui.rs:1321` `note("still visible after hide")`, `ui.rs:1324`
`log_visibility(false, "effect:hide")`, más `WINDOWPOS` con `show_flag`/`hide_flag`
(`panel_click_diag.rs:790-795`).

## LEÍDO EN CÓDIGO

- Rune `crates/rune/src/shortcuts/windows.rs:194-196`: `PrintScreen` → `VK_SNAPSHOT` sin
  exigir modificador; `:230-236` `RegisterHotKey(self.window, local, mods, key)` con
  `mods = MOD_NOREPEAT | bits`. Ventana message-only (`:163-165`, padre `HWND_MESSAGE`),
  ajena al hwnd del panel; `:266-272` solo `Drop for Native` hace `UnregisterHotKey` +
  `DestroyWindow`; el `WM_HOTKEY` no consulta visibilidad ni foco.
- `shortcuts/service.rs`: `Guard` es campo del Host; `README.md:75` «Dropping the host
  unregisters everything». `window/host/init.rs:262`: un `Guard::attach` por Host.
- `window/host/lifecycle/close.rs` (`hide`→`hide_window`→`stop_showing`→`wind_down`) no
  toca `self.shortcuts`; `platform/win32/hide_now.rs` solo `ShowWindow(SW_HIDE)`+`DwmFlush`.
- App `ui.rs:2965`: `s.retry_shortcuts()` **solo** en `.on_created`; `register_missing`
  (`ui.rs:1047-1069`) salta `Accepted` y guarda `Refused(error)`; `reregister_hotkeys`
  (`ui.rs:2143+`) es el único `unregister_shortcut` y solo lo disparan cambios de preferencias.
- `src/printscreen.rs:3-8`: «`RegisterHotKey(VK_SNAPSHOT)` puede devolver éxito y aun así la
  tecla no llegar»; `RESTART_NOTE` (`:49`): «solo registra Impr Pant al abrir su ventana».

## INFERIDO (no medido)

1. `Impr Pant` quedó en `Registration::Refused` en `on_created` y no se reintenta nunca (`retry_shortcuts` no vuelve a correr).
2. Aun aceptado, con el ajuste ausente Recortes interceptaría la tecla: el síntoma persistiría.
3. La X no interviene: no hay ruta que libere el `Guard` al ocultar.

## Herramientas

`cargo`/`rustc`/`rustup` en `C:\Users\Usuario\.cargo\bin\` (proxies rustup; toolchains 1.99.1 y
stable msvc). **Sí** se podría correr `cargo check --locked`; no se ejecutó (fuera de alcance).

## Pendiente de medir

- Estado real `Registration::*` de una instancia viva: UI Automation era la vía, pero la instancia ya estaba cerrada; **no se hizo y no se rodea**.
- `effect:hide` con marca de tiempo (requiere relanzar con `CAPTURADOR_CLICK_DIAG=1`).
- Que la acción de un atajo HELD se ejecute con el panel oculto, para cerrar (a) del todo.

## Qué falta para cerrar la causa raíz

Experimento mínimo: con el `debug` recién compilado, lanzar con `CAPTURADOR_CLICK_DIAG=1`
y `CAPTURADOR_CLICK_DIAG_FILE`, ocultar una vez con la X, sondear `RegisterHotKey` para los
4 atajos antes/después y leer el contador «Registro aceptado por Windows: N/4» del
panel/Ajustes. Distingue «nunca registrado» de «perdido al ocultar».

Por qué toca código: el resultado de cada `register_shortcut` solo vive en
`State.shortcuts` en memoria, sin log ni superficie legible; observarlo sin UI Automation
exige una línea de diagnóstico en `ui.rs`. Alternativa sin código: «reintentar atajos» desde
Ajustes y ver si `Impr Pant` pasa a HELD.

## Medición T1/T2 con el build actual (2026-12-09, instancia de prueba propia)

Sustituye al «pendiente» anterior para esta pregunta concreta.

- Build: `cargo build --locked` con `C:\Users\Usuario\.cargo\bin\cargo.exe` → OK
  (`Finished dev ... in 9.99s`, 127 warnings). Exe: 81.223.168 B, mtime **2026-12-09 01:45:45**.
- «Registro aceptado por Windows: N/4» no se pudo leer: NO existe ese texto en el repo (grep
  sin coincidencias); el estado por atajo solo vive en `State.shortcuts`.
- Preferencias (`%LOCALAPPDATA%\Capturador\preferences.json`, mtime 01:20:58, sin cambios):
  `capture`=«Impr Pant», `capture_append`=«Ctrl+Impr Pant», `session_toggle`=«Ctrl+Mayús+Impr Pant»,
  `save_batch`=«Ctrl+Mayús+S», `printscreen_backup_active`=false, `printscreen_previous`=null.
- Diagnóstico de clic: `CAPTURADOR_CLICK_DIAG` (`1`/`compact`, `2`/`all`) y
  `CAPTURADOR_CLICK_DIAG_FILE`; por defecto `%TEMP%\capturador-click-diag-<pid>.log`
  (`panel_click_diag.rs:88-90,143-146`). `CAPTURADOR_DEMO` sin definir (confirmado).
- Instancia de prueba: PID 41468, panel visible (`client=1155x403` px, dpi 168, escala 1,750).

Sonda `RegisterHotKey(hwnd=NULL, MOD_NOREPEAT|mods, vk)`, liberando en el acto lo obtenido:

| Atajo | T1 arranque (visible) | T2 tras la X (oculto) |
|---|---|---|
| `Impr Pant` (sin mods) | **FREE** | **FREE** |
| `Ctrl+Shift+S` | HELD (1409) | HELD (1409) |
| `Ctrl+Impr Pant` | HELD (1409) | HELD (1409) |
| `Ctrl+Shift+Impr Pant` | HELD (1409) | HELD (1409) |

- **La X se confirmó por log, sin proxy**: `PostMessage` `WM_LBUTTONDOWN/UP` a la ventana del
  panel con `lParam` en puntos (la sonda no es DPI-aware, Windows scalea ×1,75) → cliente
  físico (1076,77). Log: `CLICK(subclass) kind=down phys=(1076,77) ... region=X`,
  `SHOWWINDOW shown=0`, `WINDOWPOS ... hide_flag=1`, `NOTE "still visible after hide"`
  (`visible=0`), `VIS want=hide reason="effect:hide"`, y `IsWindowVisible=False`. El diag
  llama `region=X`; el botón es el `icon_button(CLOSE, s.hide_panel())` de
  `panel_view.rs:637-646` con `press_on_down()`.
- Cierre de mi instancia (`Stop-Process 41468`): `RuneGlobalShortcuts` = 0x0 y los **4 FREE** ⇒
  no se dejó nada reclamado; los HELD de T1/T2 eran de esa instancia.
- `%LOCALAPPDATA%\Capturador`: **ningún fichero nuevo** (solo el `preferences.json` de 01:20:58 y
  capturas `Captura-*.png` de 2026-12-08). Registro intacto: `PrintScreenKeyForSnippingEnabled`
  sigue **ausente** y `MakePrintScreenKeyYieldable` también.
- Control negativo (por qué no es el SO ni Rune): `RegisterHotKey` de `VK_SNAPSHOT` sin
  modificadores funciona tanto con `hwnd=NULL` como en una ventana message-only propia; y
  `shortcuts/mod.rs:398-404` documenta «F1–F24 and Print Screen are always allowed alone».
  Es decir, el sistema acepta la tecla: la app simplemente no la reclama (motivo del
  `ShortcutError` aún sin medir).

**Veredicto de esta medición: `Impr Pant` no se registra al arrancar (y por tanto no se
pierde al ocultar); los otros tres se registran y sobreviven a ocultar con la X.**

## Por qué `printscreen` (sin modificadores) no llega a existir — solo lectura de Rune

1. **Parse: no lo rechaza.** `shortcuts/parse.rs:73-74`: `Ok(Self { mods, key:
   key.ok_or_else(invalid)? })` — una sola parte sin modificador produce `mods = 0` y
   `key = PrintScreen` (`keys.rs:35` mapea `PrintScreen,"printscreen"`). No hay
   `modifiers.is_empty()` ni error en el parser.
2. **Política: exime a Print Screen.** `keys.rs:44-51` (`require_modifier`):
   `let standalone = self.key == PhysicalKeyCode::PrintScreen || ...`; `:52-56`
   `if standalone || self.mods & (CTRL | ALT | SUPER) != 0 { return Ok(()); }` … `Err(
   ShortcutError::InvalidAccelerator(format!("{self} needs {names}")))`. Y `service.rs:399`:
   `if !self.unmodified.load(...) { shortcut.require_modifier()?; }`. `shortcuts/README.md:65-66`:
   «A chord needs ⌘, ⌃ or ⌥ … or an F1–F24 or Print Screen key».
3. **Sin deduplicación por tecla física.** `mod.rs:75-79`: `(Self::Chord(a), Self::Chord(b)) =>
   a == b` (igualdad completa, mods incluidos); `service/machine.rs:112-120` usa ese mismo
   `conflicts_with`. `windows.rs:32` `ids: RefCell<HashMap<i32, ChordEntry>>` indexa por id
   local, no por `vk`: `printscreen` y `ctrl+printscreen` no colisionan.
4. **Antes de `RegisterHotKey` no hay `return Err`.** `windows.rs:203` `return
   Ok(u32::from(VK_SNAPSHOT))`; `:207-236` calcula `local`, `mods = MOD_NOREPEAT | bits` y
   llama `RegisterHotKey`; si devuelve 0 → `let err = last_error(); ... return Err(err)`.
   `windows.rs:141-144` `last_error()` = `native_status(GetLastError(), ERROR_HOTKEY_ALREADY_REGISTERED)`
   y `mod.rs:313-317` `c if c == conflict => Err(ShortcutError::Conflict)`.
5. **Texto de «ocupado»**: `mod.rs:55` `Self::Conflict => f.write_str("shortcut is already
   registered")`; nuestro repo lo traduce en `ui.rs:166-167` `ShortcutError::Conflict =>
   format!("«{value}» ya está en uso; …")` (y `ui.rs:171` `other => format!("«{value}»: {other}")`).
   La cadena «atajo ocupado» no existe en `src/`; sí `hotkeys.rs:164` (`ShortcutError::Conflict`
   documentado) y `hotkeys.rs:195-196` (`MissingModifier`, validador propio que **ui.rs no usa**
   para el atajo de captura).

**Veredicto de una línea: registro rechazado con `ShortcutError::Conflict`** *(refutado más abajo:
«Registro aceptado por Windows: 4/4 atajos.» ⇒ nunca hubo `Err`)* — `RegisterHotKey`
devolvió 0 (`windows.rs:231-235` → `mod.rs:316`), no el parser (`parse.rs:73-74`) ni una
condición que impida el intento; es el caso que `README.md:88-90` documenta: «Print Screen when
Windows' own screen capture tool claims it … may fail registration with `Conflict`». El error
concreto no se observó (no hay log en la app): la prueba directa sigue pendiente.

## Sonda P1-P6: ¿rechaza Windows `MOD_NOREPEAT` con `VK_SNAPSHOT`?

Sondas independientes (sin la app en marcha), cada registro liberado en el acto; ids 9001-9010.

| Sonda | Destino | `fsModifiers` | VK | Resultado |
|---|---|---|---|---|
| P1 | `NULL` | 0x0000 | 0x2C (Impr Pant) | **TRUE** (liberado) |
| P2 | `NULL` | 0x4000 (`MOD_NOREPEAT`) | 0x2C | **TRUE** (liberado) |
| P3 | message-only (`HWND_MESSAGE`) | 0x4000 | 0x2C | **TRUE** (liberado) |
| P4 (control) | `NULL` | 0x4000 | 0x7C (F13) | **TRUE** (liberado) |
| P5 (control) | `NULL` | 0x4006 (`Ctrl+Alt`) | 0x2C | **TRUE** (liberado) |
| P6a/P6b/P6c (repetición) | `NULL`, message-only, sin flags | 0x4000 / 0x4000 / 0x0000 | 0x2C | **TRUE** ×3 |

Ninguna devolvió error; tras liberar todas, una sonda final volvió a dar TRUE (estado limpio).

**Veredicto: no es esa la causa (todas las variantes funcionan)** — Windows acepta
`MOD_NOREPEAT` con `VK_SNAPSHOT`, también sobre una ventana message-only; la hipótesis
`windows.rs:207-236` queda descartada y el fallo de Rune en la app sigue sin explicar.

## Discriminación por orden de registro (instancia aislada, `LOCALAPPDATA` temporal)

Instancia de prueba con `LOCALAPPDATA=C:\Users\Usuario\AppData\Local\Temp\opencode\rc01`
(`src/preferences.rs:728` lo lee del entorno); el `preferences.json` real no se tocó.
Preferencias temporales (solo se intercambiaron capture y capture_append):

```json
"capture": "Ctrl+Impr Pant",
"capture_append": "Impr Pant",
"session_toggle": "Ctrl+Mayús+Impr Pant",
"save_batch": "Ctrl+Mayús+S"
```

| Atajo | Campo | Estado OS |
|---|---|---|
| `Impr Pant` | capture_append (**2.º** registro) | **FREE** |
| `Ctrl+Impr Pant` | capture (**1.er** registro) | **HELD** (1409) |
| `Ctrl+Shift+Impr Pant` | session_toggle | HELD (1409) |
| `Ctrl+Shift+S` | save_batch | HELD (1409) |

- La instancia **sí leyó el `LOCALAPPDATA` temporal**: el registro ganador es
  `Ctrl+Impr Pant` (capture temporal), no `Impr Pant` como en el perfil real, e invertir los
  campos invierte el resultado; `rc01-click.log` (1009 B) confirma el arranque con el entorno de prueba.
- Tras cerrarla, los 4 atajos: **FREE**. `%LOCALAPPDATA%\Capturador\preferences.json` real:
  mtime **2026-12-09 01:20:58** antes y después (intacto).
- Nota: un primer intento copió el JSON con BOM (PowerShell 5.1) y estropeó «Mayús», dejando
  session_toggle y save_batch sin registrar; se repitió con UTF-8 sin BOM (620 B, igual que el
  original) y esta tabla es la medición válida.

**Veredicto: falla específicamente `printscreen` sin modificadores** — el mismo `VK_SNAPSHOT` con
`Ctrl` se registra en 1.ª y en 2.ª posición, mientras el atajo sin modificadores queda FREE en
ambas: no es «el primer registro del proceso».

## Estado que la app publica: «Registro aceptado por Windows: N/4»

Instancia aislada (`LOCALAPPDATA=...\opencode\rc01b`, `preferences.json` real copiado sin cambios),
Ajustes abiertos pulsando la cabecera del panel: `PostMessage` en pt (579,44) → física
(1013,77), log `CLICK(subclass) kind=down phys=(1013,77) … region=client`, ventana
`Ajustes de Capturador` (hwnd 0xAD1102). Leído por UI Automation (`AutomationElement::FromHandle`,
37 descendientes), texto **literal**:

> `Registro aceptado por Windows: 4/4 atajos.`

En el mismo instante, la sonda desde otro proceso da: `Impr Pant` **FREE**,
`Ctrl+Impr Pant` **HELD** (1409), `Ctrl+Shift+Impr Pant` **HELD** (1409), `Ctrl+Shift+S` **HELD** (1409).
Cierre: los cuatro **FREE**; `%LOCALAPPDATA%\Capturador\preferences.json` real intacto
(mtime 2026-12-09 01:20:58, antes y después).

**Implicación:** N=4 ⇒ `register_shortcut` devolvió `Ok` para los cuatro, así que **no hubo
`ShortcutError`** (ni `Conflict` ni `InvalidAccelerator`) y no existe error que mostrar: la app
cree que registró `Impr Pant` y Windows **no lo retiene**. El fallo es silencioso, no un rechazo.

**Veredicto: la app lo da por registrado (4/4) mientras Windows no tiene el atajo** — el
`RegisterHotKey` de `printscreen` sin modificadores devuelve éxito sin dejar la tecla reclamada,
justo el comportamiento que advierte `src/printscreen.rs:3-8`.
