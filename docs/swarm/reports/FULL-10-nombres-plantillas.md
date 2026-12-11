# FULL-10 · Nombres y plantillas: tokens, reglas de Windows, longitud, rutas, colisiones y restos del autoguardado

Fecha 2026-12-09. Revisión de **SOLO LECTURA** sobre `C:\Users\Usuario\Desktop\capturador`.
No se modificó código, configuración ni documentación; el único archivo escrito es este
informe. **No se ejecutó cargo, build ni tests, y no se lanzó la app**: todo es lectura
estática. No se tocó el registro, ni preferencias reales, ni archivos del usuario.

## Alcance revisado

- `src/naming.rs` completo (974 líneas: parser, alias, validación de nombre Windows,
  hora local Win32, longitud UTF-16 y pruebas).
- Usos: `src/ui.rs:2794-2816` (`suggested_name`), `src/save_flow.rs` (56,
  126-131, 361-389, 391-458, 464-513, 740-869), `src/settings.rs:1129-1139`,
  `src/settings_view.rs:123,3276-3287,3416`, `src/preferences.rs:33-35,84-85,
  177-179,207-229,1959-1992`, `src/history.rs:34`, `src/batch.rs:281-338,348-383`,
  `src/hotkeys.rs:1037-1159`.
- Documentación: `docs/ajustes.md:16-24,154-183,213-218`, `docs/fase-1.md:32`,
  `docs/pruebas.md:475-515`.
- `packaging/`: sin referencias a plantillas, `autosave`, `naming` ni `template`
  (búsqueda sin coincidencias).
- Informes históricos de `docs/swarm/reports/` (`W2-naming`, `SAVE-SUFFIX-01`,
  `DOCS-REMOVE-01`, `TEST-FIX-01`…) se usan solo como contexto; no se cuentan como
  estado vigente.

## Resumen

- **No hay defecto bloqueante en `naming`.** El conjunto de tokens, los alias, el
  rechazo de rutas/ADS/dispositivos/caracteres inválidos, el límite de 255 unidades
  UTF-16 sobre el nombre final y la ausencia de sobrescritura están bien cubiertos.
- Los hallazgos son de segundo orden: documentación de usuario que aún describe el
  autoguardado/plantilla retirados y se contradice con `preferences`; comentarios y
  un enlace intra-doc rotos que citan `autosave`; **cuatro** implementaciones
  distintas de las reglas de nombre de Windows que ya divergen; y un desajuste de
  `cfg` que rompería `cargo test` en un host no Windows.
- No hay truncado de nombres: lo que no cabe se rechaza (documentado). La única vía
  donde un sufijo de colisión puede exceder el límite es `batch`, que lo deja al
  error del SO.

## Hallazgos

### 1 · menor · Comprobado · `docs/ajustes.md` documenta el autoguardado y la plantilla retirados, y contradice a `preferences`

- **Dónde:** `docs/ajustes.md:22` y `:160-183` (también `:213-218`, OCR retirado);
  contraste en `src/settings.rs:1129-1139`, `src/preferences.rs:207-229` y
  `src/preferences.rs:1965-1992`.
- **Evidencia:** la guía de usuario sigue con «Capturas guardadas | La carpeta que
  elijas para el autoguardado», «### Autoguardado», «### Carpeta de autoguardado» y
  «### Plantilla de nombre». En el código, `Section::Archivos` solo conserva la fila
  `carpeta`; `autosave_template` y `autosave_folder` están en `RETIRED_ROOT_KEYS` y
  **se eliminan al guardar**; varias pruebas afirman que no reaparecen
  (`settings.rs:3782`, `ui.rs:4224`, `i18n.rs:1222`, `settings_texts.rs:962`,
  `view.rs:582`). Además, `docs/ajustes.md:177-180` afirma que «una plantilla ya
  guardada … se conserva tal cual y no se migra» y `:169` que el destino se guarda
  en `preferences.json`, exactamente lo contrario de lo que hacen
  `preferences.rs:207-229` y su prueba `:1965-1992` (se borran). `DOCS-REMOVE-01`
  no incluyó este archivo.
- **Propuesta:** retirar o reescribir las secciones `160-183` y la fila `:22` como
  «retirado», y lo mismo para OCR en `:213-218`. Si de verdad se quisiera conservar
  la plantilla antigua, habría que cambiar `preferences` (y sus pruebas), no la doc.

### 2 · menor · Comprobado · Comentarios y enlaces que aún citan el autoguardado retirado

- **Dónde y evidencia:**

| Archivo:línea | Texto actual | Veredicto |
|---|---|---|
| `naming.rs:1` | `//! Autosave filename templates.` | actualizar: el módulo ya no es de autoguardado |
| `naming.rs:45-47` | «Example template shown in Ajustes next to the variable list» | no existe esa UI: actualizar |
| `naming.rs:141` | «ready for the Ajustes help list» | no existe esa lista: actualizar |
| `naming.rs:164` | ``[`crate::autosave::Destination`]`` | **enlace intra-doc roto**: `autosave` no existe (`main.rs` no lo declara; no hay `src/autosave*`) |
| `save_flow.rs:43` | «la regla única que también usan el guardado del panel y el autoguardado» | actualizar (autoguardado retirado) |
| `save_flow.rs:44-45` | «`SaveItem` se construye desde `batch::Capture` en `ui.rs`» | falso y contradice `save_flow.rs:49-54` («no hay ninguna llamada de producción») |
| `settings_view.rs:123` | «(estado, aviso, plantilla)» | actualizar el comentario |
| `settings_view.rs:3285-3286` | claves `value:plantilla`, `value:vista-previa-plantilla` en `is_data_value` | no hay filas con esos ids: retirarlas |
| `settings_view.rs:3416` | «tras el autoguardado la sección solo conserva la carpeta de datos» | histórico correcto; opcional reescribir |
| `history.rs:34` | «produced by `batch::save_one`, `batch::save_many`, autosave…» | actualizar la lista de exportadores |
| `preferences.rs:1959-1962` | prueba que afirma `naming::DEFAULT_TEMPLATE` sin ninguna preferencia que lo use | residuo: mover la aserción a `naming` o retirarla |

- **Nota:** las menciones de `preferences.rs:33-35,84-85,177-179,207-229` son
  documentación deliberada de la migración (correctas), y las pruebas
  antirretorno (`ui.rs:4224`, `view.rs:582`, `settings.rs:3782`, `i18n.rs:1222`,
  `settings_texts.rs:962`) son intencionadas y correctas.
- **Propuesta:** corregir los textos de la tabla; en `naming.rs:164`, citar
  `save_flow::SaveOptions`/`Template` o eliminar el enlace. No tocar las pruebas
  antirretorno.

### 3 · menor · Comprobado · Cuatro implementaciones de las reglas de nombre de Windows que ya divergen

- **Dónde:** `naming.rs:306-371`; `save_flow.rs:464-513`; `hotkeys.rs:1037-1088,1116-1159`;
  `batch.rs:285-299,348-383`.
- **Evidencia:**
  - `naming` y `save_flow` coinciden en lo esencial (reservados con `COM¹²³`,
    inicio/fin con espacio o punto, 255 UTF-16), pero son código duplicado.
  - `hotkeys` usa otra regla: `is_reserved_stem` exige `upper.len() == 4`
    (`hotkeys.rs:1037-1049`), así que **«COM¹» no se detecta** (5 bytes UTF-8)
    aunque `naming.rs:349-356` sí lo rechaza; además no rechaza nombres que
    empiezan por espacio o punto.
  - `hotkeys::unique_png_path` empieza los sufijos en `(2)` (`:1146`) y su doc
    (`:1119-1123`) dice «como en `save_flow::with_suffix`», pero `save_flow` usa
    `(1)` desde `SAVE-SUFFIX-01` (`batch.rs:330-338`): si `plan_batch` se
    activara, planificaría nombres distintos de los que escribe `save_one`.
  - `batch::save_one` no valida nada; confía en el SO.
- **Propuesta:** una sola regla compartida (el sitio natural es `naming`, p. ej.
  `validate_filename` y `collision_name` `pub(crate)`) usada por `batch`,
  `save_flow` y `hotkeys`; mantener la numeración `(1)`.

### 4 · menor · Sospecha · La ruta viva de guardado (`batch::save_one`) no valida nombres reservados antes de abrir

- **Dónde:** `batch.rs:285-299,348-383` frente a `naming.rs:326-371` y
  `save_flow.rs:464-513`.
- **Evidencia:** `ui.rs:2849,2852` guarda con `batch::save_one`/`save_many`. Si el
  usuario escribe `NUL` o `CON` en el diálogo, `is_occupied` depende de qué
  devuelva `symlink_metadata`/`exists` para nombres de dispositivo. Si metadata
  falla (comportamiento conocido en algunas APIs de Win32 para `NUL`),
  `create_new` podría abrir el dispositivo: `NUL` descartaría los bytes y se
  informaría «Guardada» sin archivo, o `CON` escribiría el PNG al dispositivo.
  No se ejecutó: no se afirma que ocurra; el diálogo del sistema puede rechazar
  el nombre antes. `save_flow`, que sí lo rechaza, no tiene consumidor.
- **Propuesta:** validar el nombre elegido con la regla compartida antes de abrir
  (prueba pura con nombres reservados, sin abrir dispositivos reales).

### 5 · menor · Comprobado · `naming` solo se compila en Windows, pero `save_flow` (compilado también en `test` en cualquier host) lo importa

- **Dónde:** `main.rs:34-35` (`#[cfg(windows)] mod naming;`), `main.rs:66-68`
  (`#[cfg(any(windows, test))] mod save_flow;`), `save_flow.rs:56`
  (`use crate::naming::{…}`), `naming.rs:509-514`.
- **Evidencia:** en un host no Windows, `cargo test` compila `save_flow` pero no
  `naming`, así que `crate::naming` no existe y la compilación falla. La función
  `#[cfg(not(windows))] fn local_time` de `naming.rs` nunca se compila, pese a su
  comentario «so pure unit tests can still exercise the parser».
- **Propuesta:** `#[cfg(any(windows, test))] mod naming;` (o condicionar el
  import de `save_flow`). Así el fallback UTC recupera sentido.

### 6 · menor · Comprobado · `filename_with_name` valida el nombre base aunque la plantilla no use `{nombre}`/`{name}`

- **Dónde:** `naming.rs:264-267` y `:306-322`; llamada en `save_flow.rs:365-375`.
- **Evidencia:** `render_with_parts` valida `Some(base_name)` siempre. Una plantilla
  como `{id}` falla si el stem del origen no es un componente seguro (p. ej. un
  archivo oculto `.oculta.png`, cuyo stem empieza por punto). Hoy no ocurre porque
  el almacén del lote genera `Captura-…`, pero el contrato no lo dice.
- **Propuesta:** validar el base solo al expandir esas variables, o documentar que
  el llamador no debe pasar base si la plantilla no lo usa.

### 7 · menor · Comprobado · La hora local se resuelve antes de analizar la plantilla y puede ocultar el error real

- **Dónde:** `naming.rs:207-215` frente a `:270-298` y `:465-472`.
- **Evidencia:** para una captura fuera de `1601..=9999` (o si falla Win32), una
  plantilla sintácticamente inválida como `{date:YYYY}` o `{hora` devuelve el error
  de conversión de hora (`LOCAL_TIME_UNAVAILABLE` o el de rango) en lugar del error
  de plantilla («Campo…»). El orden es: resolver hora → analizar.
- **Propuesta:** validar la sintaxis primero con una hora ficticia y convertir la
  local después, o resolverla solo al encontrar un campo local válido.

### 8 · menor · Comprobado · `collision_name`: el ejemplo del doc es falso y la función siempre fuerza `.png`

- **Dónde:** `batch.rs:323-338`.
- **Evidencia:** `Path::new("foto.jpg").file_stem()` es `foto`, así que
  `collision_name("foto.jpg", 1)` devuelve `foto (1).png`, no `foto.jpg (1).png`
  como dice el comentario. El ejemplo solo se cumple si el llamador ya añadió
  `.png` (lo que hace `save_one`). La función descarta cualquier extensión
  distinta de `.png` al sufijar; hoy todos los llamadores garantizan `.png`
  (`batch.rs:349`, `save_flow.rs:403,443-449`), pero es una trampa latente.
- **Propuesta:** corregir el ejemplo y/o conservar la extensión original; añadir
  una prueba directa de `collision_name` con `foto.jpg`.

### 9 · menor · Sospecha · El límite de 255 se aplica al componente, no a la ruta completa

- **Dónde:** `naming.rs:26-31,324-370`; `save_flow.rs:418-432`.
- **Evidencia:** un nombre válido de 255 unidades UTF-16 dentro de una carpeta
  larga supera `MAX_PATH` (260) en Windows sin long paths habilitado; la escritura
  fallaría con error del SO (se reporta, no se sobrescribe). No se midió en esta
  revisión.
- **Propuesta:** documentar el límite de ruta o comprobar `dir.join(name)` antes
  de escribir.

### 10 · menor · Comprobado · API de plantillas sin consumidor de producción y huecos de prueba

- **Dónde:** `naming.rs:142-185,220-232`; `save_flow.rs:126-128`; `main.rs:66-68`.
- **Evidencia:** `variables_help`, `example_template`, `example_preview`,
  `preview`, `preview_with_name` y `Template` solo se usan en pruebas y en
  `save_flow` (módulo sin llamada de producción). En producción solo quedan
  `filename` + `DEFAULT_TEMPLATE` + `CaptureName` (`ui.rs:2805-2815`). No hay
  prueba de `MAX_TEMPLATE_BYTES` (`naming.rs:207-209,261-263`), de la longitud del
  nombre base (`:318-320`), del límite de `save_flow` (`:506-510`) ni de
  `suggested_name` (`ui.rs:2804-2816`). `LOCAL_TIME_UNAVAILABLE`
  (`naming.rs:303,284-286`) es inalcanzable por la API pública porque
  `uses_local_time` cubre los seis tokens locales.
- **Propuesta:** decidir si la API se conserva (anotarla con `allow(dead_code)` y
  documentar «reservada para `save_flow`») o se retira; si se conserva, añadir las
  pruebas de borde.

## Verificado correcto (sin hallazgo)

- **Tokens:** el parser acepta exactamente los 14 de `VARIABLES` (`naming.rs:278-291`
  frente a `:82-139`): `{id}`, `{fecha}`, `{ancho}`, `{alto}`, `{hora}`, `{fecha_hora}`,
  `{fecha_corta}`, `{nombre}` y sus alias `{date}`, `{time}`, `{datetime}`,
  `{width}`, `{height}`, `{name}`. Mayúsculas, sufijos y formatos (`{ID}`,
  `{fecha:YYYY}`) son error, nunca literales.
- **`{fecha}` no se reinterpreta:** sigue siendo segundos Unix crudos y no es alias
  de `{date}` (`naming.rs:280-286`; prueba `:620-632,702-709`).
- **Un solo componente:** nunca se devuelve una ruta. Separadores `/` y `\`, `:`
  (unidad/ADS), caracteres `< > " | ? *`, controles, inicio/fin con espacio o punto,
  nombres reservados (`CON`, `PRN`, `AUX`, `NUL`, `CLOCK$`, `CONIN$`, `CONOUT$`,
  `COM/LPT` 0-9 y `¹²³`) se rechazan (`naming.rs:326-371`).
- **Longitud:** se cuenta el nombre completo con `.png` en unidades UTF-16; los no
  BMP cuentan 2. **No hay truncado**: lo que excede se rechaza (`:363-369`), y el
  límite se probó en el borde (`:889-922`).
- **Colisiones:** `save_flow` reserva nombres dentro del lote y usa `create_new`;
  `batch` usa `create_new` + sufijo `(1)`, `(2)`… Nunca se sobrescribe.
- **Hora local:** `SystemTimeToTzSpecificLocalTime` con zona nula (zona actual,
  DST incluido), rango comprobado, `unsafe` confinado y con `// SAFETY:`
  (`naming.rs:430-507`).
- **`{nombre}`:** el nombre base se revalida y se rechaza si no es un componente
  seguro (`:306-322`); en `save_flow` se toma del stem del origen (`:365`).
- **`DEFAULT_TEMPLATE`** (`Capture-{date}-{id}-{width}x{height}`) es corto y solo usa
  tokens válidos; es lo único que llega al diálogo de guardado real.
- `packaging/` no menciona estas piezas: no hay nada que revisar allí.

## Comandos propuestos (no ejecutados)

Con `LOCALAPPDATA` aislado, sin tocar preferencias reales:

```powershell
$env:LOCALAPPDATA = "$env:TEMP\opencode\full10-localappdata"
cargo test --locked naming
cargo test --locked save_flow
cargo test --locked hotkeys
cargo doc --no-deps --document-private-items   # para ver el enlace roto de naming.rs:164
```

No se ejecutaron: esta revisión es de solo lectura y las reglas prohíben cargo/build/tests.
