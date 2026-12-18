# PS-02 — Persistencia robusta y reversible del cambio de Impr Pant

## Alcance y archivos

- Escrito: `src/preferences.rs` (único archivo de código) y este informe.
- **No** se tocaron `ui.rs`, `view.rs`, `main.rs`, `settings.rs`,
  `printscreen.rs`, `Cargo.toml` ni ningún otro módulo.
- Sin dependencias nuevas, sin admin, sin registro real, sin red ni GUI. Las
  pruebas siguen usando temporales bajo `%TEMP%/opencode`; no se leyeron ni
  escribieron preferencias del perfil real.

## Campos finales de Impr Pant

| Campo (`Preferences`) | Clave JSON | Tipo | Defecto | Significado (sin cambios) |
|---|---|---|---|---|
| `printscreen_previous` | `printscreen_previous` | `Option<u32>` | `None` | DWORD previo de `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled`. Solo se persiste. |
| `printscreen_was_present` | `printscreen_was_present` | `bool` | `false` | `true` = el valor existía antes; `false` = no existía (revertir = borrar). |
| `printscreen_backup_active` | `printscreen_backup_active` | `bool` | `false` | `true` = cambio pendiente de revertir. |
| `printscreen_changed_at` **(nuevo)** | `printscreen_changed_at` | `Option<u64>` | `None` | Segundos UNIX UTC del último cambio aplicado/revertido. Informativo; sin rutas ni secretos. |
| `printscreen_last_change` **(nuevo)** | `printscreen_last_change` | `Option<PrintScreenChange>` | `None` | Última acción: `"applied"` / `"reverted"` / `null`. |

Tipos públicos nuevos (en `preferences`):

- `enum PrintScreenBackupState { Inactive, Present(u32), Absent }` — lectura
  total del trío para el consumidor.
- `enum PrintScreenChange { Applied, Reverted }` con `ALL`, `as_str()` y
  `from_code()` estrictos (sin alias ni mayúsculas).
- `fn now_unix_seconds() -> Option<u64>` — reloj con `SystemTime`/`UNIX_EPOCH`
  (std, sin dependencias). Devuelve `None` si el reloj es anterior a 1970; no
  inventa fecha ni lee zona horaria.

Ayudantes en `impl Preferences`:

- `printscreen_backup() -> PrintScreenBackupState`: `!active => Inactive`;
  `active && was_present && Some(v) => Present(v)`; `active && !was_present =>
  Absent`; `active && was_present && None => Inactive` (no revertible).
- `set_printscreen_backup(state)`: escribe el trío en una sola llamada.
- `record_printscreen_change(change, changed_at: Option<u64>)`: actualiza el
  par informativo; no toca el respaldo ni el registro.
- `sanitized() -> Self`: copia saneada (idempotente).

Ejemplo de bloque en disco:

```json
"printscreen_previous": 1,
"printscreen_was_present": true,
"printscreen_backup_active": true,
"printscreen_changed_at": 1765000000,
"printscreen_last_change": "applied"
```

## Compatibilidad

- `CURRENT_VERSION` sigue en **1**: evolución compatible, no cambio de esquema.
- Los cinco campos son opcionales al leer: ausencia (o `null` donde aplica) toma
  el defecto. Un archivo antiguo **nunca** se considera corrupto por omitirlos.
- Un archivo antiguo con `printscreen_previous`/`printscreen_was_present` pero
  sin `printscreen_backup_active` **no** activa una reversión: `active` queda
  `false` (probado). No hay migración implícita que reactive nada.
- Claves desconocidas (raíz, `hotkeys`, `history_retention`) se siguen
  conservando al guardar. Los campos ajenos no se tocan (probado).

## Coherencia y saneado (al cargar **y** al guardar)

Reglas en `Preferences::sanitize`, documentadas en la cabecera del módulo:

1. `printscreen_previous: Some(v)` + `was_present: false` → `was_present := true`.
   Un DWORD concreto demuestra que el valor existía. (Se corrige en lugar de
   rechazar para no perder la reversibilidad.)
2. `was_present: true` + `printscreen_previous: null` → respaldo **descartado**
   (valores por defecto: `active=false`, `was_present=false`,
   `previous=null`). Revertir sin valor conocido podría borrar el ajuste de
   Windows; no se inventa un valor.
3. `printscreen_changed_at` con fecha y `printscreen_last_change: null` → se
   descarta la fecha (sin acción no informa).
4. Un trío **inactivo** con `printscreen_previous` se deja tal cual: no se borra
   ni se reactiva. Activar una reversión con datos remanentes sería una
   escritura automática que este motor no hace.
5. `active && !was_present && previous: null` es **coherente**: revertir = borrar.

Las reglas son idempotentes y lo escrito por `save` vuelve a cargar sin cambios.

**Ningún arranque aplica ni revierte:** `load`, `load_strict`, `deserialize`,
`save` y `serialize` solo leen/validan/escriben el documento. Cargar
`printscreen_backup_active: true` no escribe en `HKCU`, no restaura el valor y
no lo desactiva en silencio (probado comparando bytes del archivo tras `load`).
La reversión real sigue siendo una acción explícita de la integración.

## Pruebas añadidas / ajustadas (`src/preferences.rs`)

Añadidas:

- `printscreen_changed_at_and_last_change_roundtrip_and_are_optional` — códigos
  estrictos, `null`/`0`/`u64::MAX`, roundtrip JSON.
- `old_file_with_previous_value_is_not_activated_or_reverted_on_load` — archivo
  previo a `backup_active`; `Inactive`, sin escritura (bytes idénticos).
- `incoherent_printscreen_backup_is_sanitized_on_load_and_save` — reglas 1–3,
  idempotencia, saneado también si el llamador guarda un trío incoherente.
- `saving_unrelated_preference_preserves_printscreen_record_and_unknown_fields` —
  cambiar solo `theme` no altera trío, fecha, acción ni claves desconocidas.
- `printscreen_helpers_set_backup_states_and_record_changes` — `set_*`,
  `record_*`, caso construido a mano no revertible, reloj.
- Ampliado `corrupt_documents()` con tipos/valores inválidos de
  `printscreen_backup_active`, `printscreen_changed_at` y
  `printscreen_last_change` (tipo, negativo, float, exponente, valor de acción
  desconocido). `save` sigue negándose a pisar esos originales.

Ajustadas (el árbol **no compilaba** sus pruebas antes de esta tarea):

- Dos literales `Preferences { .. }` de los tests no incluían
  `printscreen_backup_active` (E0063). Completados con los campos nuevos.
- `find_conflicts_reports_internal_duplicates_without_rejecting_save` esperaba
  conflicto entre `"Ctrl+Mayús+Impr Pant"` y `"ctrl+shift+impr pant"`, pero
  `normalize_hotkey` no traduce nombres de teclas (solo espacios y mayúsculas).
  Se corrigió el caso a `" ctrl + mayús + impr pant "` y se añadió la
  comprobación de que `shift`/`Mayús` **no** es conflicto interno. El motor no
  cambió.

## Resultados de verificación

| Comando | Resultado |
|---|---|
| `cargo check --locked` | **OK** (exit 0) |
| `cargo test --locked preferences` | **OK**: 52 pasan, 0 fallan |
| `cargo test --locked` (suite completa) | 489 pasan, **1 falla ajena** (`editor::tests::editor_look_meets_wcag_and_differs_between_themes`), 2 ignoradas |
| `cargo test --locked --features ocr` | **Falla fuera de mi alcance**: `src/ocr.rs:1581` E0618 (`availability` sombreada por un binding local en una prueba). No lo toqué (archivo de otro worker). |

Notas de fidelidad sobre la verificación pedida:

- `cargo test --locked preferences --lib` **no aplica**: el paquete no tiene
  target `lib` (`error: no library targets found`); usé
  `cargo test --locked preferences` con el mismo filtro de módulo.
- El árbol está cambiando mientras trabajo (el hub y otros workers escriben
  `main.rs`, `editor.rs`, `panel_view.rs`, etc.). Mis cifras son una foto:
  `preferences` 52/52 a las 22:06 y suite completa 489/490 a las 22:06. La
  única falla de la suite completa está en `editor::tests`, no en este módulo.
- El "baseline 404/429" no se reproduce en este árbol: el target de pruebas no
  compilaba por los dos literales incompletos de arriba y por el test de
  `find_conflicts` (ambos en mi archivo, ya corregidos). Conviene que el hub
  actualice el tablero con las cifras vigentes.
- Cargo no está en el `PATH` de este shell; invoqué
  `%USERPROFILE%\.cargo\bin\cargo.exe`.
- Última repetición (22:07, con el árbol ya modificado por el hub):
  `cargo check --locked` OK y el filtro `preferences` en verde. Durante la
  integración vi fallos transitorios de compilación mientras otros escribían:
  hay que repetir la verificación al cerrar el hito.

## Qué debe consumir el hub

1. `ui.rs` **sigue funcionando sin cambios**: los tres campos viejos mantienen
   nombre y significado. Migración recomendada (opcional) en
   `use_capturador_for_printscreen` / `revert_printscreen_setting`:
   - sustituir las asignaciones sueltas por
     `prefs.set_printscreen_backup(PrintScreenBackupState::Present(v)|Absent|Inactive)`;
   - tras aplicar/revertir con éxito, `prefs.record_printscreen_change(
     PrintScreenChange::Applied|Reverted, now_unix_seconds())`;
   - leer `prefs.printscreen_backup()` para decidir si ofrecer «Revertir»
     (`!= Inactive`), en lugar de repetir la regla sobre los tres campos.
2. `settings.rs` puede mostrar «qué se cambió» con
   `printscreen_last_change` + `printscreen_changed_at` (p. ej. «Impr Pant
   asignado a Capturador el <fecha>»), sin leer el registro. Hoy esos datos no
   se muestran porque no están cableados; es trabajo de integración.
3. **No** llamar a `printscreen::restore`/`disable` desde `load` ni en el
   arranque: el motor solo persiste. Si el hub quiere limpiar un respaldo
   incoherente, ya viene saneado al cargar (regla 2) sin escribir el registro.
4. `save` normaliza el trío en disco; si alguien guarda un `Preferences`
   incoherente en memoria, el archivo queda coherente y la siguiente carga
   devuelve el valor saneado (no el de memoria). No afecta a los flujos actuales,
   que ya escriben tríos coherentes.

## Pendientes / decisiones para el hub

- Decidir si `ui.rs` registra `Applied`/`Reverted` y si Ajustes muestra la
  fecha (campos ya persistidos y probados).
- `docs/fase-1.md` / `docs/pruebas.md` listan campos de preferencias: si quieren
  reflejar los tres nuevos, es escritura del hub (no la toqué).
- Sigue abierto el fallo de compilación con `--features ocr` (`src/ocr.rs:1581`),
  ajeno a este encargo.

## Resumen (10 líneas)

1. Solo edité `src/preferences.rs`; sin dependencias, registro ni admin.
2. Añadí `printscreen_changed_at` (segundos UNIX, `Option<u64>`) y
   `printscreen_last_change` (`applied`/`reverted`).
3. Añadí `PrintScreenBackupState`, `PrintScreenChange` y ayudantes
   `printscreen_backup`/`set_printscreen_backup`/`record_printscreen_change`.
4. Saneado en carga y guardado: `Some(v)+false -> true`; `true+None` descarta el
   respaldo; fecha sin acción se descarta; respaldo inactivo no se reactiva.
5. Compatibilidad: campos ausentes toman defaults; versión sigue en 1; archivos
   antiguos no se marcan corruptos.
6. Cargar/guardar no aplica ni revierte: probado que `load` deja el archivo
   byte a byte igual.
7. Añadí 5 pruebas y amplié los documentos corruptos; corregí dos literales
   incompletos y un test de `find_conflicts` que ya fallaba.
8. Verificación (22:06): `cargo check --locked` OK; `preferences` 52/52;
   suite completa 489 pasan y 1 falla en `editor` (ajena).
9. `--features ocr` falla por `src/ocr.rs:1581` (E0618), ajeno a este archivo.
10. El hub debe cablear en `ui.rs` el registro de acción/fecha y usar
    `printscreen_backup()` para decidir «Revertir»; sin cambios obligatorios.
