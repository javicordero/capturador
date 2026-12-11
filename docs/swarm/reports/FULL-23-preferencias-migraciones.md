# FULL-23 · Preferencias y migraciones

- **Fecha:** 2026-12-09
- **Alcance:** `src/preferences.rs` completo (3.624 líneas), integración de preferencias en `src/ui.rs`, textos en `src/i18n.rs` y documentación de `docs/ajustes.md`.
- **Método:** lectura estática completa y búsquedas `grep`/`glob` sobre `src/` y `docs/`. **No** se ejecutó `cargo`, compilación, pruebas ni la app; no se tocó el registro de Windows ni `preferences.json` real.
- **Escritura:** solo este informe.

## Resumen

| # | Tipo | Severidad | Ubicación | Hallazgo |
|---|---|---|---|---|
| H-01 | Comprobado | Alta | `src/ui.rs:153`, `3883-3894`, `1931-1935` | `State.prefs_path` nunca se inicializa: los guardados de preferencias originados en el panel fallan siempre. |
| H-02 | Comprobado | Media | `src/ui.rs:3801-3805` | El arranque descarta `LoadStatus`: no avisa de un archivo dañado o de versión futura y no ofrece recuperación, aunque existe la API y los textos. |
| H-03 | Comprobado | Baja | `src/preferences.rs:481-490` | `printscreen_backup()` puede responder `Absent` (revertir = borrar) cuando hay un valor previo conocido, si el trío no viene saneado. |
| H-04 | Comprobado | Baja | `docs/ajustes.md:160-183` | La documentación describe autoguardado y las claves `autosave_folder`/`autosave_template` como vigentes; el código las retiró y ya no existe el módulo. |
| H-05 | Comprobado | Baja | `docs/ajustes.md:20`, `27-28` | La documentación promete «aviso» y «copia» del archivo dañado; el código conserva el original pero no avisa ni crea copia salvo recuperación explícita, que no se llama. |
| H-06 | Comprobado | Baja | `src/preferences.rs:1959-1962`, `3617-3623` | Una prueba de preferencias depende de `crate::naming`, rompiendo el modo standalone documentado; otra prueba «documental» no comprueba nada. |

No hubo hallazgos de pérdida de datos en el motor `preferences.rs`: versionado, claves desconocidas/retiradas, guardado atómico, recuperación explícita, merge/extract y validación de valores son coherentes con lo documentado. Los problemas reales están en el cableado de `ui.rs` y en la documentación.

---

## Hallazgos

### H-01 · `prefs_path` nunca se inicializa: los guardados del panel fallan

- **Tipo:** Comprobado
- **Severidad:** Alta
- **Archivo:línea:** `src/ui.rs:153`, `src/ui.rs:3883-3894`, `src/ui.rs:1931-1935`

**Evidencia**

- `State` deriva `Default` (`src/ui.rs:119-120`) y el campo es `prefs_path: Option<PathBuf>` (`src/ui.rs:153`), así que el valor derivado es `None`.
- La única construcción de `State` en producción es:
  `State { ..., ..Default::default() }` (`src/ui.rs:3883-3895`, el `..Default::default()` en `3894`).
- Un `grep` de `prefs_path` en todo `src/` devuelve solo la declaración (`153`), dos lecturas (`1932`, `1935`) y nada más: **no existe ninguna asignación**.
- La ruta real se calcula una vez en `preferences::default_path()` (`src/ui.rs:3801`) y se entrega solo a `settings_callback` (`src/ui.rs:3818`).
- `save_preferences()` devuelve error si el campo es `None`:
  `let Some(path) = self.prefs_path.as_ref() else { return Err("No se pudo determinar la ruta de preferencias.".into()); };` (`src/ui.rs:1932-1934`).
- Se llama desde acciones del panel: `2106`, `2191`, `2216`, `2261`, `2303`.

**Impacto**

El respaldo del DWORD previo de Impr Pant y el atajo alternativo cambiados desde el panel nunca se persisten. Los avisos llegan a decir «No se guardó el valor anterior en preferencias» (`src/ui.rs:2134-2138`), pero tras reiniciar ya no hay respaldo para revertir lo aplicado. Además, como el `?` de `1935` sale antes de `1936-1939`, la copia compartida con Ajustes tampoco se sincroniza.

**Propuesta**

Clonar `preferences_path` antes de moverlo a `settings_callback` y asignar `prefs_path: preferences_path_for_state` en la construcción de `State`. Añadir una prueba interna de `ui.rs` que construya el estado con un `TempDir` y verifique que `save_preferences()` escribe ahí (nunca en la ruta real).

---

### H-02 · El arranque descarta `LoadStatus`: sin aviso ni recuperación

- **Tipo:** Comprobado
- **Severidad:** Media
- **Archivo:línea:** `src/ui.rs:3801-3805`; `src/i18n.rs:229-245`; `src/preferences.rs:815`

**Evidencia**

- El arranque usa solo las preferencias, no el estado:
  ```rust
  let preferences_path = preferences::default_path().ok();
  let loaded = preferences_path
      .as_ref()
      .map(|path| preferences::load(path).preferences)
      .unwrap_or_default();
  ```
  (`src/ui.rs:3801-3805`).
- `load` distingue `Missing`, `Loaded`, `Corrupt`, `UnsupportedVersion` e `IoError` (`src/preferences.rs:665-676`), pero ese estado no se consulta en producción.
- Los textos `error.preferences_corrupt`, `error.preferences_load`, `error.preferences_save` y `error.preferences_version` existen (`src/i18n.rs:229-245`) pero solo se referencian en `i18n.rs` (incluidas sus pruebas, `1196-1209`): ningún consumidor los usa.
- `save_recovering_corrupt` (`src/preferences.rs:815`) solo se llama desde las pruebas de `preferences.rs` (`3198`, `3235`, `3261`, `3306`, `3313`, `3327`, `3336`).
- Mientras tanto, `save` se niega a sobrescribir un original corrupto o de versión superior (`src/preferences.rs:786-796`).

**Impacto**

Con un `preferences.json` dañado o escrito por una versión futura, la app arranca en silencio con valores por defecto. Los cambios posteriores no se pueden guardar y el usuario no tiene una acción de recuperación en la interfaz. El original sí se conserva, que es lo correcto.

**Propuesta**

Tratar el `LoadStatus` en el arranque: si no es `Missing`/`Loaded`, mostrar un aviso usando los textos ya existentes; para `Corrupt`, ofrecer recuperación explícita con `save_recovering_corrupt` (mostrando la ruta del `.bak`); para `UnsupportedVersion`, no ofrecer recuperación ni rebaja, solo informar. Cubrirlo con una prueba de UI usando una ruta temporal.

---

### H-03 · `printscreen_backup()` puede indicar `Absent` con un valor previo conocido

- **Tipo:** Comprobado (lógica); impacto potencial
- **Severidad:** Baja
- **Archivo:línea:** `src/preferences.rs:481-490`, regla de saneo en `535-551`

**Evidencia**

```rust
match (self.printscreen_was_present, self.printscreen_previous) {
    (true, Some(value)) => PrintScreenBackupState::Present(value),
    (false, _) => PrintScreenBackupState::Absent,
    (true, None) => PrintScreenBackupState::Inactive,
}
```

Con `printscreen_backup_active = true`, `printscreen_was_present = false` y `printscreen_previous = Some(7)`, el resultado es `Absent`, que significa «revertir = borrar el valor». Sin embargo, el propio módulo establece que «un DWORD concreto demuestra que el valor existía» y por eso `sanitize()` lo corrige a `was_present = true` (`535-539`). `printscreen_backup()` es público y no sanea, así que un llamador que construya `Preferences` a mano (o lea el trío antes de sanear) puede borrar un ajuste de Windows que existía.

`set_printscreen_backup(Absent)` no genera ese trío (deja `previous = None`, `505-509`), y lo cargado del disco siempre llega saneado; por eso la probabilidad es baja, pero la API permite el estado.

**Propuesta**

Dar prioridad al valor previo cuando el respaldo esté activo:

```rust
if !self.printscreen_backup_active { return Inactive; }
match self.printscreen_previous {
    Some(value) => Present(value),
    None if self.printscreen_was_present => Inactive,
    None => Absent,
}
```

Añadir una prueba unitaria del caso `(activo=true, presente=false, previous=Some(7))`.

---

### H-04 · Documentación de autoguardado obsoleta

- **Tipo:** Comprobado
- **Severidad:** Baja
- **Archivo:línea:** `docs/ajustes.md:160-183`; `src/preferences.rs:82-89`, `229`

**Evidencia**

`docs/ajustes.md` sigue describiendo «Autoguardado», «Carpeta de autoguardado» y «Plantilla de nombre» como opciones actuales, y afirma que el destino se guarda en `preferences.json` con la clave `autosave_folder` (`docs/ajustes.md:169`). En el código:

- `autosave_template` y `autosave_folder` están declaradas **retiradas** y se eliminan al guardar (`src/preferences.rs:82-89`, `227-229`).
- No existe `src/autosave.rs` (`glob` sin resultados) ni un `mod autosave` en `src/main.rs:5-90`.

**Propuesta**

Eliminar esas secciones de la guía o marcarlas como históricas. Si alguna parte del editor de nombres sigue vigente, documentarla sin atribuirla al autoguardado.

---

### H-05 · La documentación promete aviso y copia del archivo dañado que el código no hace

- **Tipo:** Comprobado (documentación frente a código)
- **Severidad:** Baja
- **Archivo:línea:** `docs/ajustes.md:20`, `27-28`; `src/ui.rs:3801-3805`; `src/preferences.rs:41-51`, `815`

**Evidencia**

- `docs/ajustes.md:20`: «Un archivo ilegible o de una versión más nueva **no se sobrescribe**: la app avisa y conserva el original».
- `docs/ajustes.md:27-28`: «Si un archivo de preferencias está dañado, la app no lo reescribe a ciegas: conserva una copia y avisa».
- El motor **conserva** el original (no lo pisa) y `save` se niega a sobrescribirlo (`src/preferences.rs:41-51`, `786-796`). Pero:
  - no hay aviso en el arranque (`src/ui.rs:3801-3805` descarta el estado; H-02);
  - no hay copia automática: la crea `save_recovering_corrupt` (`src/preferences.rs:843`, `1821-1857`) y no tiene llamadores de producción.

**Propuesta**

O implementar H-02 (aviso + recuperación explícita), o corregir el texto para decir que el original no se sobrescribe y que la recuperación es una acción explícita que crea una copia `.bak`.

---

### H-06 · Pruebas de preferencias: acoplamiento a `crate::naming` y prueba vacía

- **Tipo:** Comprobado
- **Severidad:** Baja
- **Archivo:línea:** `src/preferences.rs:1959-1962`, `3617-3623`, cabecera de pruebas en `1859-1861`

**Evidencia**

- La cabecera dice «Pruebas (standalone y bajo `cargo test` si el llamador incluye `mod`)». Sin embargo, `defaults_are_documented_es_dark_impr_pant_and_login_off` usa `crate::naming::DEFAULT_TEMPLATE` (`1959-1962`), que no existe si el archivo se compila aislado. Es la única referencia `crate::` del archivo (comprobado con `grep`).
- `no_windows_global_settings_registry_or_os_apis_are_used` (`3617-3623`) solo afirma `!preferences.auto_hide_panel`: no comprueba que no se usen registro ni APIs del sistema. Su valor es documental, pero no verifica nada.

**Propuesta**

Mover la aserción de `naming` a las pruebas de `naming.rs` (o eliminar la pretensión de standalone en la cabecera). Eliminar la prueba vacía o sustituirla por una comprobación estática útil (por ejemplo, que no se importen módulos de registro/`windows-sys` en `preferences.rs`, si se quiere mantener como contrato).

---

## Verificaciones que pasan

- **Versionado:** `CURRENT_VERSION = 1` (`src/preferences.rs:190`); `version` es obligatorio en archivos existentes (`1066-1071`); se exige entero JSON sin signo, fracción ni exponente (`1073-1104`); mayor → `UnsupportedVersion`, menor/inválido → `Corrupt`; `save` no sobrescribe ninguno de los dos (`786-796`) y la recuperación tampoco rebaja una versión futura (`836-838`). Cubierto por `3174-3218`.
- **Claves desconocidas:** se conservan en raíz, dentro de `hotkeys` y de `history_retention`, con su valor JSON, orden y nombres Unicode (`merge_known`, `927-1050`). Cubierto en `2843-3003`.
- **Claves retiradas:** `start_on_login`, `autosave_template` y `autosave_folder` se toleran con cualquier tipo (`extract_known` no las lee) y se eliminan al guardar (`229`, `934`). Cubierto en `1965-2009` y `2254-2291`. `CURRENT_VERSION` no cambia, como está documentado.
- **BOM UTF-8:** se consume un único BOM inicial en `load`, `save` y `deserialize` (`1593-1606`); UTF-16/32 y BOM duplicado siguen siendo corruptos. Cubierto en `3409-3464`.
- **Guardado atómico:** temporal en el mismo directorio con `create_new`, `write_all` + `flush` + `sync_all`, `rename` sobre el destino y limpieza del temporal si algo falla (`1703-1739`). No promete sincronización de directorio en Windows ni locking, y está documentado (`130-152`).
- **Recuperación de corruptos:** `save_recovering_corrupt` respalda los bytes originales con nombre exclusivo antes de sustituir, preserva claves desconocidas si el JSON se puede analizar y no recupera versiones futuras (`815-856`, `1821-1857`). Cubierto en `3220-3341`.
- **Merge/extract:** los campos de `Preferences` se escriben y leen de forma simétrica; los ausentes toman el defecto y los conocidos con tipo/valor inválido son `Corrupt` (`927-1050`, `1185-1325`).
- **Valores inválidos:** idioma y tema estrictos; booleanos estrictos; enteros positivos con rango u32/u64; `null` solo donde es opcional (`1112-1183`, `1189-1296`). Cubierto por `3007-3113`, `2463-2500` y `2872-2883`.
- **Saneo de Impr Pant:** idempotente y aplicado al cargar, deserializar, serializar y guardar (`524-551`, `930`, `1310-1312`). Cubierto en `2605-2705`.

## Pruebas y ruta real

**Comprobado: ninguna prueba escribe en la ruta real de preferencias.**

- `TempDir` crea directorios únicos bajo `std::env::temp_dir()/opencode` (`src/preferences.rs:1867-1899`), no bajo `%LOCALAPPDATA%\Capturador`.
- La prueba de `default_path` solo calcula y compara la ruta; no crea ni escribe nada (`3600-3615`).
- No hay ninguna llamada `save(&default_path()...)` ni `save` sobre `%LOCALAPPDATA%\Capturador\preferences.json` en el código (grep de `preferences::save`/`default_path`).
- Las pruebas de `ui.rs` construyen `State::default()`; el único uso de `default_path()` está en `run()` (`src/ui.rs:3801`), fuera de pruebas.

**Riesgo aceptado/documentado, no defecto:** no hay locking entre procesos, por lo que dos guardados concurrentes pueden perder actualizaciones (`130-152`); en Windows no se sincroniza el directorio; la limpieza de temporales es best-effort y solo borra el patrón exacto con más de una hora (`154-167`, `1781-1810`).

## Verificación propuesta (no ejecutada)

Para una futura verificación manual de H-01/H-02, con perfil aislado y sin tocar preferencias reales:

```powershell
$root = Join-Path $env:TEMP 'opencode\full23'
$env:LOCALAPPDATA = Join-Path $root 'LocalAppData'
New-Item -ItemType Directory -Force (Join-Path $env:LOCALAPPDATA 'Capturador') | Out-Null
Set-Content -Path (Join-Path $env:LOCALAPPDATA 'Capturador\preferences.json') -Value '{ roto' -Encoding utf8
# Abrir la app solo en una verificación autorizada y comprobar aviso/recuperación.
```

No se ejecutó: la revisión es de solo lectura y no se lanzó la app.
