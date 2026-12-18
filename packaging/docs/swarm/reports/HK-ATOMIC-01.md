# HK-ATOMIC-01 — Ctrl+S reservado, re-registro atómico y entrega separada

Único escritor de `src/hotkeys.rs` y `src/hotkey_host.rs`; no se editó ningún
otro archivo de código. Sin registro real de teclas, sin preferencias reales,
sin release/instalador y sin matar procesos.

## Cambios (archivo:línea)

`src/hotkeys.rs`
- `:234` `translate_part`: alias `print` → `printscreen` (`prtsc` y `prt sc` ya estaban).
- `:423` `validate_global(chord)`: `parse` + reserva de `Ctrl+S` para **cualquier**
  campo. `registration_spec_for` ahora la usa (antes solo miraba el campo de guardado).
- `:500` `ShortcutState::Accepted` se muestra como «registrado» (antes «activo»,
  que mezclaba registro con entrega).
- `:564` `DeliveryState::{Unverified, Verified, Blocked{by}}`: entrega separada del registro.
- `:597` `printscreen_delivery(needs_fix)`: `Blocked{by:"Recortes de Windows"}` si
  Ajustes de Windows la intercepta; si no, `Unverified` (registro no es entrega).
- `:609` `ShortcutReport { health, delivery }` con `summary()` por fila.
- `:645` `registration_headline(&[ShortcutReport])`: recuento cualificado; nunca
  emite «4/4 atajos» y nunca presenta un N/N sin decir que la entrega no está
  verificada. Constante `DELIVERY_UNVERIFIED_NOTE`.
- `:707` `ReregistrationStep::{Release, Register}`.
- `:725` `PlanError::{SlotOutOfRange, DuplicateIndex, DuplicateTarget, ReservedChord}`.
- `:777` `ReregistrationPlan`: `steps()`, `rollback_steps()`, `released()`,
  `first_register()`, `is_empty()`.
- `:829` `plan_reregistration(current, desired)`: compara con la misma tabla ES/EN
  (`chord_key`), rechaza `Ctrl+S` y destinos duplicados, y **suelta toda ranura
  que cambia antes del primer registro** (permutaciones incluidas).
- `:923` `apply_reregistration(plan, release, register)`: si un registro falla,
  suelta lo nuevo, restaura lo anterior y devuelve
  `ReregistrationFailure { message, restored }`.

`src/hotkey_host.rs`
- `:60` `HostKind::{Window, Thread}`.
- `:139` `Chord::host_kind()`: la decisión hilo vs ventana como valor explícito;
  `Thread` solo para Impr Pant sin modificadores (ya con alias `print`/`prtsc`).

## Contrato para ui.rs (no editado)

1. Reserva de `Ctrl+S` en **todos** los campos, en `hotkey_route` (`ui.rs:238-247`)
   y en el bucle de validación de `reregister_hotkeys`/`retry_shortcuts`
   (`ui.rs:1330`, `ui.rs:2677-2688`), sustituyendo el chequeo condicionado a
   `ShortcutAction::Save`:
   ```rust
   crate::hotkeys::validate_global(value).map_err(|error| error.to_string())?;
   ```
2. Plan atómico en `reregister_hotkeys` (`ui.rs:2655-2737`) en lugar de ranura a ranura:
   ```rust
   let current: Vec<Option<String>> = (0..ACTION_COUNT)
       .map(|index| slots.is_registered(index).then(|| hotkey_values(before)[index].clone()))
       .collect();
   let desired: Vec<(usize, String)> =
       indices.iter().map(|index| (*index, new_values[*index].clone())).collect();
   let plan = crate::hotkeys::plan_reregistration(&current, &desired)
       .map_err(|error| error.to_string())?;
   crate::hotkeys::apply_reregistration(
       &plan,
       |index| slots.release(Some(handle), index),
       |index, chord| install_hotkey(handle, &mut slots, index, chord),
   )
   .map_err(|failure| failure.to_string())?;
   ```
   `release` debe ser idempotente (lo es `LiveHotkeys::release`) y `register`
   debe dejar la ranura vacía al fallar (lo es `install_hotkey`). `current` puede
   usar los valores confirmados como cota conservadora: soltar de más es inocuo;
   soltar de menos se detecta como fallo y se revierte.
3. Entrega separada: construir `ShortcutHealth` como hoy (la struct no cambió,
   el literal de `ui.rs:449` sigue compilando), envolverla y usar el texto nuevo:
   ```rust
   let reports: Vec<crate::hotkeys::ShortcutReport> = self
       .shortcut_health()
       .into_iter()
       .enumerate()
       .map(|(index, health)| {
           let delivery = if index == 0 {
               crate::hotkeys::printscreen_delivery(self.printscreen_needs_fix())
           } else {
               crate::hotkeys::DeliveryState::Unverified
           };
           crate::hotkeys::ShortcutReport::new(health, delivery)
       })
       .collect();
   // En lugar de «Registro aceptado por Windows: 4/4 atajos.»:
   let status = crate::hotkeys::registration_headline(&reports);
   ```
   UI-01 debe renderizar `ShortcutReport::summary()` por fila y no mostrar
   Impr Pant como activo cuando `printscreen_needs_fix()`.
4. Alias: `hotkey_route` ya prueba `hotkey_host::Chord::parse` primero, así que
   `print`/`prtsc` sin modificadores ahora entran por `HostKind::Thread`.
   `parse_hotkey` de `ui.rs` puede seguir usando su tabla propia para la ruta de
   ventana; se recomienda cambiarla por `crate::hotkeys::translate_chord` para no
   divergir (decisión de quien posea `ui.rs`).

## Pruebas

- `cargo test --locked hotkey` → **49 passed, 0 failed** (728 filtradas).
- `cargo test --locked` → **777 passed, 0 failed, 3 ignored**. Una ejecución
  intermedia falló en tres pruebas de `settings_view.rs` por el trabajo en curso
  de otro worker; la ejecución final, tras esperar, fue verde. Ningún fallo de
  esas ejecuciones tocó `hotkeys.rs` ni `hotkey_host.rs`.
- Pruebas puras nuevas: reserva de `Ctrl+S` campo a campo (23), alias (24),
  liberación antes de registrar (25), permutación que la secuencia por ranuras no
  logra (26), rechazos del plan (27), ranuras equivalentes (28), reversión total
  (29), reversión fallida reportada (30), cabecera sin «4/4» engañoso (31),
  entrega de Impr Pant (32) y selección de host con alias en `hotkey_host`.

## Solo validable físicamente

Pulsación real de Impr Pant y de los alias con Recortes activo/desactivado;
permutación real desde Ajustes («Restablecer valores», cambio de varios campos);
grabador de `Ctrl+S` en «Capturar» y en el resto de campos; conflictos reales de
`RegisterHotKey` con otras aplicaciones; render de la nueva cabecera en Ajustes.

## Resumen

Reserva de Ctrl+S generalizada en `validate_global`; plan atómico puro
(`plan_reregistration`/`apply_reregistration`) con liberación previa y reversión;
estado de entrega separado del registro (`DeliveryState`/`ShortcutReport`/
`registration_headline`) para que UI-01 no muestre «4/4»; alias `print`/`prtsc`
comparten `Chord::host_kind()`. Suite filtrada y completa en verde. Queda la
integración en `ui.rs` (contrato arriba) y la validación física.
