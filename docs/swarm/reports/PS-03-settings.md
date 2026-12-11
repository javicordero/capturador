# PS-03 — Sección «Impr Pant» en Ajustes (`src/settings.rs`)

Fecha: 2026-12-08. Worker: PS-03.
Archivo de código editado: **solo `src/settings.rs`** (más este informe).
No se tocaron `ui.rs`, `view.rs`, `main.rs`, `panel_view.rs`,
`printscreen.rs`, `preferences.rs`, `Cargo.toml` ni ningún otro archivo.
Sin dependencias nuevas, sin administrador, sin escrituras al registro y sin
diálogos nuevos (la confirmación ya vive en `ui.rs`).

## 1. Filas de la sección (ids estables, en orden)

Todas dentro de `Section::Capturas`; la clave de elemento sigue siendo
`row_key(Section::Capturas, <id>)`.

| id | Tipo | Texto / valor | enabled | Cuándo aparece |
|---|---|---|---|---|
| `impr-pant` | Info | «Instalador y Ajustes» | — | Siempre. Ahora dice que instalador y Ajustes hacen el mismo cambio, con confirmación. |
| `impr-pant-estado` | Info | `printscreen_status` o «Sin consultar» | — | Siempre (sin cambios). |
| `impr-pant-politica` | Info | «Bloqueado», descripción = `alternate_shortcut_advice()` | — | Solo fase `Blocked`. |
| `impr-pant-usar` | Button → `UseCapturadorForPrintScreen` | chip = `PrintScreenPhase::action_label()` | `can_apply() && !busy` | Siempre. |
| `impr-pant-revertir` | Button (danger) → `RevertPrintScreen` | «Revertir» | `can_revert && !busy` | Siempre. |
| `impr-pant-sesion` | Info | «Cerrar sesión y volver a entrar» | — | `printscreen_requires_signout()`. |
| `impr-pant-atajos` | Info | «Falta registrar algún atajo» + estado del anfitrión en la descripción | — | `hotkey_registration_failed(hotkey_status)`. |
| `impr-pant-alternativa` | Button → `UseAlternateCaptureShortcut` | «Ctrl+Alt+X» | `!busy` | Siempre. |
| `impr-pant-aviso` | Info | `printscreen_notice` | — | Solo si el aviso no está vacío (sin cambios). |

### Texto del botón por fase (`impr-pant-usar`)

| `PrintScreenPhase` | Situación | chip del botón | habilitado |
|---|---|---|---|
| `NeedsFix` | valor 1 o ausente | «Usar Capturador para Impr Pant» | sí |
| `Configured` | valor 0 | «Ya está configurado» | no |
| `Blocked` | política de equipo | «Bloqueado por política» | no |
| `Unavailable` | error de lectura | «No disponible» | no |
| `Unknown` | sin consultar | «Sin consultar» | no |

La etiqueta de la fila acompaña («Usar Capturador para Impr Pant»,
«Impr Pant ya está configurado», «Impr Pant bloqueado por política»,
«Estado de Impr Pant no disponible»), y la descripción explica el cambio exacto:
`HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0` solo para el
usuario, **sin administrador**, solo tras confirmar, guardando el valor anterior
(1, ausente u otro) para poder revertirlo desde la misma sección, con
`Win+Mayús+S` intacto para Recortes, verificación de lectura posterior y posible
cierre de sesión. El pie de `Section::Capturas` dice lo mismo en una línea y
aclara que el panel no escribe el registro.

## 2. Acciones

**No se añadió ninguna acción nueva.** Se reutilizan las tres existentes, ya
marcadas como `is_runtime()` y cableadas en `ui.rs`:

- `SettingsAction::UseCapturadorForPrintScreen` (botón `impr-pant-usar`)
- `SettingsAction::RevertPrintScreen` (botón `impr-pant-revertir`)
- `SettingsAction::UseAlternateCaptureShortcut` (botón `impr-pant-alternativa`)

El panel no duplica la confirmación: solo sugiere «solo después de confirmar»
porque el diálogo es de `ui.rs` (`MessageDialog::warning` en
`use_capturador_for_printscreen`), cuyo texto ya cita la misma clave, el valor
anterior, la reversión, `Win+Mayús+S` y el cierre de sesión.

## 3. Campos/estado nuevos en `settings.rs`

```rust
// Nuevo campo privado de Settings (no rompe RuntimeStatus ni los literales de ui.rs)
printscreen_policy_blocked: bool,          // Default: false

impl Settings {
    pub fn set_printscreen_policy_blocked(&mut self, blocked: bool);
    pub fn printscreen_phase(&self) -> PrintScreenPhase;
    pub fn printscreen_requires_signout(&self) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintScreenPhase { Unknown, NeedsFix, Configured, Unavailable, Blocked }
impl PrintScreenPhase {
    pub fn action_label(self) -> &'static str;
    pub fn can_apply(self) -> bool;
}

pub fn alternate_shortcut_advice() -> &'static str; // = crate::printscreen::fallback_advice()
```

`RuntimeStatus` **no cambió**: sigue con `printscreen_status`,
`printscreen_needs_fix`, `printscreen_can_revert` y `printscreen_notice`.

### Derivación de la fase (pura, sin registro)

1. `printscreen_policy_blocked` → `Blocked`.
2. status vacío o «Sin consultar» → `Unknown`.
3. status empieza por «No se pudo leer el ajuste de Impr Pant» → `Unavailable`.
4. status contiene «bloquea Impr Pant» o «no es interceptable» → `Blocked`
   (red de seguridad si el anfitrión solo rellena `printscreen_status`).
5. `printscreen_needs_fix` → `NeedsFix`; si no → `Configured`.

## 4. Contrato para el hub (`ui.rs`)

El único cableado pendiente, para que la política de equipo se vea siempre (paso
1 de la derivación), en `State::sync_settings_status`:

```rust
let status = self.runtime_status();
let policy_blocked = self.printscreen_policy_blocked();
settings.update(move |s, _| {
    s.set_status(status);
    s.set_printscreen_policy_blocked(policy_blocked);
});
```

`printscreen_policy_blocked()` ya existe en `ui.rs` (línea ~1178). Si el hub no
lo cablea, la sección sigue funcionando: se apoya en la etiqueta del paso 4 y en
`printscreen_status`. `#[allow(dead_code)]` sobre el setter puede retirarse en
cuanto se llame. No hay más contrato: no hay acciones nuevas ni campos nuevos en
`RuntimeStatus`.

Recomendación (opcional, no bloqueante): cuando `ui.rs` adopte
`printscreen::Detection`, basta pasar `detection.blocked` al setter y
`detection.label()` a `printscreen_status`; el panel ya entiende ambos.

## 5. Pruebas

Sin escritorio real, sin registro y sin archivos: `Runtime::new(..., Env::new(true, escala))`
más lectura de `runtime.elements()` para comprobar los textos dibujados.

Nuevas (5):

- `printscreen_section_explains_the_exact_change_without_writing`: la
  descripción contiene la clave, `HKCU`, «sin administrador», «valor anterior»,
  «revertirlo», `Win+Mayús+S`, «confirmar» y «cerrar sesión»; la reversión dice
  que borra si no existía y que no pide administrador; explicar no emite acciones
  ni cambia preferencias.
- `printscreen_phase_needs_the_host_report_and_the_policy`: las cinco fases por
  status, el bloqueo por setter, el bloqueo por etiqueta y las etiquetas/chip.
- `printscreen_rows_render_headless_in_every_state`: matriz Unknown / Missing /
  Enabled(1) / Configured(0) / Unavailable / Blocked; comprueba `enabled`,
  chip y render headless (textos bajo `ajustes-capturas-impr-pant-usar`), y que
  la fila de política usa el texto de `fallback_advice()` sin prometer éxito.
- `printscreen_signout_and_hotkey_rows_follow_the_host_status`: fila de cierre de
  sesión por cambio aplicado o por aviso, y fila de atajos por «3/4 atajos.
  Capturar: atajo ocupado»; no aparece con «4/4», vacío ni «sin comprobar».
- `printscreen_rows_render_headless_with_policy_and_signout`: todas las filas
  nuevas a la vez y con claves estables.

Actualizadas (2, sin cambiar su intención):
`printscreen_rows_track_runtime_status_without_touching_preferences` y
`printscreen_rows_render_headless_with_stable_keys`.

### Resultados (árbol completo, 2026-12-08)

| Comando | Resultado |
|---|---|
| `cargo check --locked` | OK, 0 errores (warnings previos del repo). |
| `cargo test --locked` | **524 passed; 0 failed; 2 ignored** (última pasada; 516 en la anterior, el resto son pruebas de otros workers). |
| `cargo test --locked printscreen` | **32 passed; 0 failed** (incluye las 6 de `settings::tests` sobre Impr Pant). |
| `cargo test --locked settings` | **42 passed; 0 failed** (33 en la pasada anterior). |

Notas de verificación:

- `cargo test --locked settings --lib` **no es aplicable**: `capturador` es un
  binario sin target de librería (`error: no library targets found`). El
  equivalente ejecutado es `cargo test --locked settings` más
  `cargo test --locked printscreen`; el total de la suite también está en verde.
- Durante la sesión, un cambio ajeno en `ui.rs` (`panel_state::Event::CaptureStarted`
  con préstamo inmutable de `self.panel`) tumbó el árbol unos minutos; se
  reintentó y compila. Los resultados de arriba son posteriores a ese arreglo.
- Baseline indicado (404/429) ya no aplica: otros workers añadieron pruebas
  (`printscreen`, `preferences`, `panel_view`, `settings_texts`).

## 6. Bloqueos y decisiones pendientes

- **Ninguno** dentro de `settings.rs`. Pendiente solo el cableado de una línea
  del §4 (setter de política), con degradación automática si no se hace.
- El texto del fallback depende ahora de `printscreen::fallback_advice()`
  (PS-01). Si ese hook desapareciera, basta cambiar el cuerpo de
  `alternate_shortcut_advice()`; nada más lo usa.
- Decisión visible: el chip de `impr-pant-usar` pasa de «Usar» a la frase
  completa («Usar Capturador para Impr Pant» / «Ya está configurado») por
  petición explícita del encargo; si el hub prefiere chips cortos, es un cambio
  de una línea.

## 7. Resumen (10 líneas)

1. Solo se editó `src/settings.rs`; sin acciones nuevas, sin dependencias, sin registro.
2. La sección ahora explica la clave `HKCU\...\PrintScreenKeyForSnippingEnabled`,
   el valor 0, el guardado del valor previo, la reversión, `Win+Mayús+S`, la
   verificación y el posible cierre de sesión, sin duplicar el diálogo de `ui.rs`.
3. Nuevo `PrintScreenPhase` (Unknown/NeedsFix/Configured/Unavailable/Blocked) que
   deriva solo del estado del anfitrión y de la política.
4. El botón se habilita solo con 1/ausente y dice «Usar Capturador para Impr Pant»;
   con 0 se deshabilita y dice «Ya está configurado».
5. Con política bloqueante aparece la fila «Política del equipo» con
   `printscreen::fallback_advice()` y queda el atajo Ctrl+Alt+X.
6. Se añaden «Requiere cerrar sesión» (cambio aplicado/aviso) y «Atajos sin
   registrar» (a partir de `hotkey_status`), ambas condicionales.
7. `RuntimeStatus` no cambia; solo un campo privado +
   `set_printscreen_policy_blocked(bool)` documentado para el hub.
8. 5 pruebas nuevas: explicación, fases, matriz de estados con render headless,
   cierre de sesión/atajos y render con política y avisos.
9. `cargo check --locked` OK; suite completa 524/0/2; `printscreen` 32/0;
   `settings` 42/0 (`--lib` no existe: binario).
10. Pendiente único: cablear el setter de política en `sync_settings_status`
    (una línea, con degradación automática si no se hace).
