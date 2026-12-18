# FIX-U1 · Estado de `ui.rs`: ruta de preferencias, copia compartida, alternativa de captura y escala de miniaturas

## Resumen

Los cuatro hallazgos confirmados (FULL-24 H1, FULL-17 PS17-01/PS17-03, FULL-14
PNL14-01/FULL-04 F04-01) ya están corregidos en el árbol de trabajo entregado,
cada uno con su prueba. Esta pasada los verificó contra el código y ejecutó la
suite dirigida: **no fue necesario modificar `src/ui.rs` ni
`src/hotkey_host.rs`**. El único archivo creado es este informe.

| # | Hallazgo | Arreglo en el árbol | Prueba | Resultado |
|---|---|---|---|---|
| 1 | `prefs_path` nunca inicializado; `save_preferences` siempre fallaba | `src/ui.rs:153`, `:3851`, `:3942`, `:1947-1961` | `ui::tests::a_panel_save_uses_the_configured_path_and_never_the_real_one`, `ui::tests::the_panel_state_is_built_with_the_preferences_path` | ok |
| 2 | Panel y Ajustes con dos copias de `Preferences` que se pisaban | `src/ui.rs:156`, `:1952-1955`, `:1963-1970`, `:3291-3300` | `ui::tests::a_settings_save_keeps_the_printscreen_backup_saved_by_the_panel` | ok |
| 3 | Política bloqueante: el arranque escribía 0 y soltaba Ctrl+Alt+X | `src/ui.rs:277-279`, `:287-289`, `:2069-2075`, `:1255-1291` | `ui::tests::a_blocking_policy_keeps_the_alternate_and_skips_the_startup_write`, `ui::tests::the_alternate_capture_is_only_offered_when_printscreen_is_blocked` | ok |
| 4 | `thumb_scale` nunca asignado; miniaturas a 112 px dibujadas a 104 pt | `src/ui.rs:164`, `:3596-3613`, `:3797`, `:2507-2522` | `ui::tests::panel_scale_feeds_the_thumbnail_requests` | ok |

## 1 · `prefs_path` sin inicializar

**Antes:** el campo `prefs_path` (`src/ui.rs:153`) se quedaba en `None` al
construir `State` en `run()`, así que `save_preferences` devolvía siempre
«No se pudo determinar la ruta de preferencias.» y no se persistían el respaldo
de Impr Pant ni el atajo alternativo.

**Después:** `run()` calcula la ruta una sola vez (`preferences_path`,
`src/ui.rs:3851`), la usa para cargar y para el callback de Ajustes, y la
entrega al `State` en `src/ui.rs:3942` (`prefs_path: preferences_path`).
`save_preferences` (`:1947-1961`) solo escribe si la ruta existe y propaga el
error en caso contrario.

**Prueba:** `a_panel_save_uses_the_configured_path_and_never_the_real_one`
(`src/ui.rs:4262`) comprueba que sin ruta no se inventa una, que con una ruta
temporal el guardado escribe y se relee el respaldo (`printscreen_backup_active`,
`was_present`, `previous == Some(1)`), y que la ruta usada no es ni cuelga del
perfil real del usuario. `the_panel_state_is_built_with_the_preferences_path`
(`:4294`) vigila el cableado de `run()` para que no vuelva a perderse.

## 2 · Dos copias de `Preferences`

**Antes:** el panel y Ajustes mantenían una copia cada uno; al guardar una, la
otra escribía su copia vieja y borraba cambios de la primera (p. ej. el respaldo
de Impr Pant que dejó el arranque).

**Después:** el documento compartido es `shared_preferences`
(`src/ui.rs:156`). `save_preferences` publica en él lo recién guardado
(`:1952-1955` → `publish_shared_preferences`, `:1963-1970`). En la dirección
inversa, el callback de Ajustes aplica la acción sobre la copia compartida,
guarda esa copia y, al terminar, actualiza la copia del panel y la vuelve a
publicar (`:3291-3300`); si algo falla, revierte ambas (`:3276-3280`).

**Prueba:** `a_settings_save_keeps_the_printscreen_backup_saved_by_the_panel`
(`src/ui.rs:4307`): el panel guarda el respaldo, se comprueba que la copia
compartida lo tiene, Ajustes aplica un cambio de tema sobre esa copia y guarda;
al releer el archivo siguen el tema nuevo **y** el respaldo
(`printscreen_backup_active`, `was_present`, `previous == Some(1)`). Usa un
directorio temporal, nunca la ruta real.

## 3 · Política de equipo bloqueante

**Antes:** con `MakePrintScreenKeyYieldable=0` el arreglo automático escribía 0
igualmente (sin efecto real) y, al apagarse `needs_fix`, `sync_alternate_capture`
desregistraba Ctrl+Alt+X, dejando al usuario sin atajo de captura.

**Después:**
- `startup_fix_should_run(pending, policy_blocked)` (`src/ui.rs:287-289`) solo
  deja escribir si hay algo pendiente **y** la política no bloquea; la puerta se
  consulta antes de lanzar el worker (`:2069-2075`) y queda intacta si se salta.
- `alternate_capture_wanted(needs_fix, policy_blocked, capture)`
  (`:277-279`) mantiene la alternativa mientras haga falta **o** la política
  siga bloqueando, y solo si el atajo configurado es Impr Pant desnudo (el caso
  que necesita el registro por hilo). `sync_alternate_capture` (`:1255-1291`)
  registra o suelta según ese resultado.

**Prueba:** `a_blocking_policy_keeps_the_alternate_and_skips_the_startup_write`
(`src/ui.rs:5070`) es pura: con política bloqueante la alternativa se quiere
aunque `needs_fix` sea falso, y `startup_fix_should_run(true, true)` es falso;
con política libre se quiere si hay algo pendiente y el arranque sí corre.
`the_alternate_capture_is_only_offered_when_printscreen_is_blocked` (`:5053`)
cubre que no se duplique si el atajo ya es la alternativa y que no se ofrezca
con otro atajo.

## 4 · Escala real en las miniaturas

**Antes:** `panel_geometry` ignoraba `geometry.scale_factor` y `thumb_scale`
(`src/ui.rs:164`) nunca se asignaba; las miniaturas se pedían a 112 px y se
dibujaban a 104 pt, borrosas a 175/200 %.

**Después:** `panel_geometry` (`src/ui.rs:3596-3600`, registrado en `:3797`)
llama a `apply_panel_scale(s, geometry.scale_factor)`; esa función
(`:3608-3613`) sanea la escala (ignora `NaN`/≤0 sin borrar la última válida),
la guarda en `thumb_scale` y re-sincroniza. `sync_thumbs` (`:2507-2522`) pide
`112 * escala` px y es idempotente mientras la escala efectiva no cambie.

**Prueba:** `panel_scale_feeds_the_thumbnail_requests` (`src/ui.rs:5693`):
sin evento se usa 1.0; con 1.75 la caché pide 112 × 1.75; con 2.0 pasa a 2.0;
con `NaN` conserva 2.0.

## Checks ejecutados

| Comando | Resultado |
|---|---|
| `cargo check --locked --tests` | EXIT=0, 37 warnings preexistentes, `Finished dev profile` |
| `cargo test --locked ui::tests` | EXIT=0, **75 passed; 0 failed; 0 ignored; 735 filtered out** (0.20 s) |

Las seis pruebas citadas aparecen como `ok` en la salida del segundo comando.
No se ejecutó la suite completa: la pasada final corresponde al hub.

## Notas

- Sin cambios en `src/ui.rs` ni `src/hotkey_host.rs`: los arreglos ya estaban
  aplicados y verificados; tocarlos de nuevo solo añadiría riesgo.
- No se usó registro real ni preferencias reales del usuario: las pruebas usan
  funciones puras o directorios temporales bajo el `temp_dir` del sistema.
- Sin release ni instalador.
