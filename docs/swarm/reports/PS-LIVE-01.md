# PS-LIVE-01 — Impr Pant en el binario real: diagnóstico y alternativa

Fecha: 2026-12-09. Escritor único de `src/hotkey_host.rs`, `src/printscreen.rs`,
`src/hotkeys.rs` y `src/ui.rs` en esta tarea. Sin release/instalador; no se
escribió el registro real ni preferencias del usuario.

## Evidencia real (este equipo)

- Lectura **solo de lectura** del ajuste de Windows:
  `Get-ItemProperty -Path 'HKCU:\Control Panel\Keyboard' -Name 'PrintScreenKeyForSnippingEnabled'`
  → **valor ausente** (`<ausente>`). En Windows 11 la ausencia significa el
  valor por defecto: Impr Pant abre **Recortes**. `printscreen::classify(Ok(None))`
  lo clasifica `Missing` y `needs_fix() == true` (la app ya avisa con la banda).
- Procesos `SnippingTool` (2), `ShellExperienceHost` y `TextInputHost` vivos.
- Sonda `RegisterHotKey(NULL, id, MOD_NOREPEAT, VK_SNAPSHOT)` desde PowerShell:
  **True** (éxito) con `GetLastError` residual 203; `UnregisterHotKey` True.
  Es decir: Windows **acepta** el registro aunque la tecla siga yendo a Recortes;
  el éxito de `RegisterHotKey` no es prueba de entrega.
- Ejecución del propio binario con el diagnóstico nuevo (20 s, sin pulsar):
  ```
  PrintScreenKeyForSnippingEnabled (crudo): Ok(None)
  clasificación: Missing · needs_fix: true · política: Yieldable
  entrega esperada: Blocked { by: "Recortes de Windows" }
  hotkey_route = Thread (Chord { modifiers: 0, vk: 44 })
  RegisterHotKey(NULL) = OK (sin código de error útil en éxito)
  VEREDICTO: no llegó ningún WM_HOTKEY...
  ```
- **Límite**: no se pulsó la tecla físicamente ni se inyectó entrada, así que la
  no-entrega de `WM_HOTKEY` la confirma el usuario con el diagnóstico de abajo.
  La combinación de ajuste ausente (= Recortes) + Recortes en marcha + informe
  del usuario es la base de la decisión (a).

## Cambios (archivo:línea)

- `src/ui.rs:3560-3645` (diagnóstico opt-in): si `CAPTURADOR_DIAG_HOTKEY`
  está definida, `run()` (`src/ui.rs:3622-3626`) ejecuta
  `run_hotkey_diagnostic` y sale sin crear ventanas ni leer preferencias. Vuelca el valor crudo del registro (solo lectura), la
  clasificación, `needs_fix`, la política, la entrega esperada, la decisión de
  `hotkey_route` y registra Impr Pant en el host de hilo durante 20 s
  imprimiendo cada `WM_HOTKEY` o el veredicto de que no llegó.
- `src/ui.rs:364-409, 1499-1540, 2197, 2209` (`LiveHotkeys.alternate` +
  `sync_alternate_capture`): mientras
  `needs_fix()` y el atajo de captura sea Impr Pant, se registra **Ctrl+Alt+X**
  como atajo extra de captura (ruta de ventana normal) para que la alternativa
  que la UI ofrece sea real; se suelta al arreglarse el ajuste o al salir, y un
  fallo de registro se informa en `printscreen_notice` en vez de prometerse.
  `alternate_capture()` solo devuelve la alternativa si está registrada.
- Sin cambios en `hotkey_host.rs`, `printscreen.rs` ni `hotkeys.rs`: el
  registro por hilo y la clasificación ya eran correctos; el defecto no está
  en el código sino en el ajuste de Windows y en la entrega.

## Pruebas

- `the_alternate_capture_is_only_offered_when_printscreen_is_blocked`: la
  alternativa solo se quiere con Impr Pant bloqueada y configurada; nada se
  promete sin registro real.
- `the_alternate_capture_is_a_real_window_hotkey`: Ctrl+Alt+X es ruta de
  ventana y se analiza como `ctrl+alt+x`.
- `a_missing_printscreen_value_keeps_the_honest_notice_and_delivery`: valor
  ausente → `Undefined` + aviso + entrega bloqueada; valor 0 → sin aviso.
- Prioridad de hilo ya cubierta por
  `hotkey_route_sends_only_plain_printscreen_to_the_thread_host`.
- `cargo check --locked --tests` 0 errores; `cargo test --locked`
  **793 passed, 0 failed, 3 ignored**; `cargo build --locked` OK (binario en
  `target\debug\capturador.exe`).

## Contrato para Ajustes (no editado; lo posee otro worker)

Datos disponibles en `State`/`printscreen` (sin tocar la vista):
`printscreen_summary()` (`Summary::{Snipping, Undefined, Unreadable, Capturador}`),
`printscreen_needs_fix()`, `printscreen_policy_blocked()`,
`printscreen_can_revert()`, `alternate_capture() -> Option<&'static str>` y
`hotkeys::printscreen_delivery(needs_fix) -> DeliveryState`.

Textos ES/EN propuestos (claves nuevas, p. ej. `settings.printscreen.*`):

| caso | ES | EN |
|---|---|---|
| Snipping/Undefined (bloqueada) | Impr Pant lo recibe Recortes de Windows. Mientras siga así, Capturador no verá la tecla. | Print Screen goes to Snipping Tool. While that stays on, Capturador will not see the key. |
| detalle | Puedes desactivarlo para Capturador (se guarda el valor anterior para revertir) o usar Ctrl+Alt+X. Windows puede pedir cerrar sesión y volver a entrar. | You can turn it off for Capturador (the previous value is kept so you can revert) or use Ctrl+Alt+X. Windows may ask you to sign out and back in. |
| botón arreglar | Usar Capturador | Use Capturador |
| botón revertir (solo si `can_revert`) | Revertir ajuste de Impr Pant | Revert Print Screen setting |
| alternativa disponible | Usar Ctrl+Alt+X | Use Ctrl+Alt+X |
| alternativa NO registrada | No se pudo registrar Ctrl+Alt+X. | Ctrl+Alt+X could not be registered. |
| Capturador (valor 0) | Impr Pant está disponible para Capturador (la entrega real no se comprueba). | Print Screen is available to Capturador (actual delivery is not checked). |
| Unreadable | No se pudo leer el ajuste de Impr Pant: {error} | Could not read the Print Screen setting: {error} |

Regla: la frase de Ctrl+Alt+X solo se muestra si `alternate_capture()` es
`Some`; con `needs_fix` la fila nunca puede leerse como «ya funciona la tecla».

## Escritura con previo exacto y entrega verificada (PS-REG-01)

- `use_capturador_for_printscreen` usa `printscreen::disable_keeping_previous()`
  (captura y escribe en una llamada): si falla, no se toca el respaldo; si
  funciona, `remember_printscreen_previous` guarda el `Previous` exacto
  (`Value(0|1|7|…)` o `Missing`). Un fallo al persistirlo se informa, pero el
  valor vive en memoria para revertir en la sesión.
- La escritura solo ocurre con la acción por defecto del diálogo
  (`printscreen_write_confirmed(Some(0))`); `None` o `Cancelar` no escriben.
- La reversión reconstruye el valor exacto con `previous_from_backup`
  (`Value(v)` tal cual o `Missing`) y se niega si el respaldo está incompleto;
  `restore(previous)` relee y solo suelta el respaldo si coincide.
- Tras re-registrar con éxito se arma una comprobación **no bloqueante** de la
  entrega: aviso «Pulsa Impr Pant ahora… (15 s)». Si la ruta del atajo dispara
  una captura en ese plazo, `note_printscreen_delivery` la da por verificada;
  si no, un hilo de timeout informa «entrega NO verificada» sin afirmar éxito.
  Es la misma lógica de escucha que `CAPTURADOR_DIAG_HOTKEY`, pero sobre el
  host que ya tiene la tecla (no se registra dos veces).
- Pruebas en `ui.rs`: solo la confirmación escribe; reversión exacta con 0, 1,
  7 y ausente (y respaldo incompleto rechazado); el estado publicado refleja
  la revertibilidad.
- **Duda manual**: no está verificado que el cambio surta efecto sin cerrar
  sesión (`RESTART_NOTE`); solo lo puede confirmar el usuario.

## Qué debe probar el usuario con el binario

1. Diagnóstico (desde PowerShell, en `C:\Users\Usuario\Desktop\capturador`):
   `$env:CAPTURADOR_DIAG_HOTKEY='1'; .\target\debug\capturador.exe`
   y pulsar Impr Pant durante los 20 s que espera. Al terminar:
   `Remove-Item Env:CAPTURADOR_DIAG_HOTKEY`.
   - Si sale «WM_HOTKEY recibido» → la tecla sí llega y el problema estaría en
     la acción cableada (caso c).
   - Si sale «no llegó ningún WM_HOTKEY» → Windows se queda la tecla (caso a):
     desactivar el ajuste (banda de Impr Pant → «Usar Capturador») o usar
     Ctrl+Alt+X, que la app registra mientras la banda está visible.
2. En la app normal: pulsar Impr Pant (¿abre Recortes?) y Ctrl+Alt+X (¿abre
   el selector de Capturador?). Anotar qué pasa en cada una.
