# W2 — Plantillas de nombres y autoguardado sin sobrescritura

Alcance: solo `src/naming.rs` y `src/autosave.rs`. No se tocó `main.rs`, `Cargo.toml`,
`ui.rs`, `view.rs`, `preferences.rs` ni ningún otro módulo. Sin dependencias nuevas,
sin red y sin GUI.

## 1. Resumen

- `naming` amplía las variables de plantilla manteniendo el significado exacto de
  `{id}`, `{fecha}`, `{ancho}` y `{alto}`. Añade `{hora}`, `{fecha_hora}`,
  `{fecha_corta}` y `{nombre}` (opcional, aportado por el llamador).
- La hora local se obtiene de `unix_seconds` con `SystemTimeToTzSpecificLocalTime`
  (kernel32) usando la zona horaria local actual de Windows. No se lee el reloj
  del proceso: la previsualización y el guardado usan el instante de la captura.
- API nueva de previsualización, validación reutilizable (`naming::Template`) y
  listado de variables con ejemplo determinista para Ajustes.
- `Destination` conserva `new` y añade `with_template` para usar una plantilla ya
  validada. El guardado sigue delegando en `batch::save_one` (`create_new` +
  sufijos ` (n)`), sin sobrescribir.

## 2. Variables y formato exacto

| Variable | Significado | Formato |
| --- | --- | --- |
| `{id}` | ID de la captura | decimal con mínimo 4 dígitos (`{:04}`): `7` → `0007`, `12345` → `12345` |
| `{fecha}` | **Sin cambios**: segundos Unix de la captura | decimal `u64` sin conversión de zona horaria |
| `{ancho}` | Ancho en píxeles | decimal |
| `{alto}` | Alto en píxeles | decimal |
| `{hora}` | Hora local | `HH-MM-SS` (2 dígitos cada campo, 00-23 / 00-59 / 00-59) |
| `{fecha_hora}` | Fecha y hora local | `AAAA-MM-DD_HH-MM-SS` |
| `{fecha_corta}` | Fecha local | `AAAA-MM-DD` |
| `{nombre}` | Nombre base del archivo de origen, sin extensión, aportado por el llamador | literal validado (ver §4). Sin nombre base, la plantilla falla con error claro |

- La plantilla es estricta: cualquier campo que no sea uno de los anteriores
  (`{path}`, `{fecha:YYYY}`, `{hora:HH}`, `{ID}`, llaves sin cerrar, `}` suelto…)
  es **error**, nunca se copia literalmente.
- Ejemplo de la ayuda (`naming::example_preview()`, determinista, no depende de la
  zona ni del reloj): plantilla `Captura-{fecha_corta}_{hora}-{id}` →
  `Captura-2024-12-31_23-59-58-0042.png`.
- Plantilla por defecto sin cambios: `Captura-{fecha}-{id}-{ancho}x{alto}`.

## 3. API pública (dentro del crate)

En `naming`:

```rust
pub const DEFAULT_TEMPLATE: &str;          // sin cambios
pub const MAX_NAME_UTF16: usize = 255;     // sin cambios
pub const VARIABLES: &[VariableHelp];
pub const EXAMPLE_CAPTURE: CaptureName;    // muestra fija: id 42, 1_700_000_000, 1920x1080
pub const EXAMPLE_TEMPLATE: &str;

pub struct CaptureName { pub id: u64, pub unix_seconds: u64, pub width: u32, pub height: u32 }
// campos sin cambios: los literales existentes en ui.rs siguen compilando

pub struct VariableHelp { pub token: &'static str, pub description: &'static str }

pub fn variables_help() -> &'static [VariableHelp];
pub fn example_template() -> &'static str;
pub fn example_preview() -> Result<String, String>;

pub struct Template(String);               // plantilla ya validada
impl Template {
    pub fn parse(template: &str) -> Result<Self, String>;
    pub fn as_str(&self) -> &str;          // también implementa AsRef<str>
}

pub fn filename(template: &str, capture: CaptureName) -> Result<String, String>;
pub fn filename_with_name(template: &str, capture: CaptureName, base_name: Option<&str>)
    -> Result<String, String>;
pub fn preview(template: &str, capture: CaptureName) -> Result<String, String>; // == filename
pub fn preview_with_name(template: &str, capture: CaptureName, base_name: Option<&str>)
    -> Result<String, String>;
```

Firma existente conservada: `filename(template, CaptureName)`. `CaptureName` no
cambió de campos ni de `Copy`.

En `autosave`:

```rust
impl Destination {
    pub fn new(directory: &Path, template: &str) -> Result<Self, String>; // sin cambios
    pub fn with_template(directory: &Path, template: &naming::Template)
        -> Result<Self, String>;                                          // nuevo
    pub fn directory(&self) -> &Path;
    pub fn template(&self) -> &str;
    pub fn save(&self, capture: &Capture) -> Result<PathBuf, String>;
}
```

`with_template` aplica exactamente las mismas reglas de carpeta que `new`
(absoluta, existente, canónica, fuera de `Capturador\Clipboard`) y conserva la
plantilla validada. `new` ahora delega en `naming::Template::parse` + `with_template`;
su firma y comportamiento externo no cambian, salvo que `{nombre}` ya se acepta al
construir (se resuelve con cada captura al guardar).

## 4. `{nombre}` y validaciones

- En `Destination::save`, `{nombre}` se resuelve con el *stem* del archivo de
  origen (`capture.path.file_stem()`), validado otra vez. Es la única forma en que
  el autoguardado lo aporta; `filename`/`preview` sin nombre base dan error.
- El nombre base debe ser un único componente seguro: no vacío, sin caracteres
  `< > : " / \ | ? *` ni de control, sin empezar/terminar con espacio o punto y
  máx. 255 unidades UTF-16. Si no cumple:
  `El nombre base de la captura no es un único componente de archivo válido`.
- El resultado completo se valida siempre:
  - Una sola componente: `/`, `\`, `:` (ruta/ADS) y caracteres prohibidos →
    `El nombre contiene el carácter no permitido ...`.
  - No puede empezar/terminar con espacio o punto.
  - Nombres reservados (`CON`, `PRN`, `AUX`, `NUL`, `CLOCK$`, `CONIN$`,
    `CONOUT$`, `COM1`-`COM9`, `LPT1`-`LPT9` y variantes `¹²³`) →
    `El resultado utiliza un nombre reservado por Windows`.
  - Longitud: se cuenta el nombre **completo con `.png`**; > 255 unidades UTF-16 →
    `El nombre resultante supera el límite de 255 unidades UTF-16 (extensión incluida)`.
    Los caracteres no BMP cuentan 2 unidades (probado con emoji).
  - `.png` solo se **añade** si falta (comparación sin distinguir mayúsculas);
    `Captura.PNG` se conserva tal cual.
- Errores de plantilla: `Plantilla demasiado larga` (> 1024 bytes),
  `Campo sin llave de cierre`, `Llave de cierre sin un campo abierto`,
  `Campo de plantilla desconocido: {…}`,
  `La variable {nombre} requiere un nombre base de archivo`,
  `La plantilla debe producir un nombre de archivo`.
- Sin sobrescritura: `save` sigue llamando a `batch::save_one`, que abre con
  `create_new` y, si el nombre está ocupado (fichero, carpeta, dispositivo o
  entrada bloqueada), escribe `nombre (1).png`, `nombre (2).png`…

## 5. Hora local: implementación y límites

- `utc_time(unix_seconds)` convierte segundos Unix a fecha civil UTC con el
  algoritmo de Howard Hinnant (sin crates, probado con instantes conocidos,
  incluido el 29-02-2000).
- En Windows, esa fecha UTC se pasa como `SYSTEMTIME` a
  `SystemTimeToTzSpecificLocalTime(NULL, …)`, que aplica la zona local **actual**
  y sus reglas de horario de verano para la fecha pedida. Nota: fechas históricas
  usan las reglas de la zona configurada hoy, no las que regían en esa fecha.
- Solo se convierte si la plantilla usa `{hora}`, `{fecha_hora}` o
  `{fecha_corta}`; una plantilla con `{fecha}` no depende de la zona ni del reloj.
- Años fuera de 1601..=9999 → error explícito (Windows no puede convertir).
- `unsafe` confinado a una única llamada y documentado con `// SAFETY:`. El crate
  tiene `#![deny(unsafe_code)]`; el módulo lo reabre con
  `#![allow(unsafe_code)]` en la cabecera de `naming.rs`, únicamente para esta
  llamada. No se pudo usar el binding de `windows-sys` porque
  `Win32_System_Time` no está habilitado en `Cargo.toml` (y no se puede editar);
  la declaración `#[link(name = "kernel32")]` evita depender de features
  habilitadas transitivamente por otra crate. Enlaza y ejecuta correctamente
  (probado).
- En hosts no Windows (nunca distribuidos) la conversión cae a UTC para que el
  parser siga siendo comprobable.

## 6. Autoguardado

- Destino: se sigue validando absoluto, existente, canónico y fuera del almacén
  temporal `Capturador\Clipboard`; se revalida en cada `save`. Si la carpeta
  desaparece o cambia: `La carpeta de guardado automático cambió o ya no existe`.
- `save` calcula `CaptureName` desde `capture.id`, `capture.created` (segundos
  desde `UNIX_EPOCH`, `unwrap_or_default`), dimensiones y el stem del origen, y
  delega la escritura en `batch::save_one`.
- Colisión: sufijo ` (n)` antes de `.png`, sin sobrescribir; el archivo previo
  conserva sus bytes (probado, también con Unicode).

## 7. Ejemplos

Con una captura fija `id = 42`, `unix_seconds = 1_700_000_000`, `1920x1080`
(2023-11-14 22:13:20 UTC; la hora local depende de la zona del equipo):

- `Captura-{fecha}-{id}-{ancho}x{alto}` → `Captura-1700000000-0042-1920x1080.png`
- `{fecha_corta}_{hora}` → p. ej. en CET `2023-11-14_23-13-20.png`
- `{fecha_hora}` → p. ej. en CET `2023-11-14_23-13-20.png` → nombre final
  `2023-11-14_23-13-20.png`
- `{nombre}-{id}` con origen `Trabajó captura.png` → `Trabajó captura-0009.png`;
  si ya existe → `Trabajó captura-0009 (1).png`
- Ayuda determinista: `example_preview()` →
  `Captura-2024-12-31_23-59-58-0042.png`

## 8. Notas para Ajustes / ui

Sin editar esos módulos; contrato sugerido:

1. Lista de variables: `naming::variables_help()` (`token` + `description` en
   español) y ejemplo estático `naming::example_template()` +
   `naming::example_preview()`.
2. Vista previa en vivo del texto del usuario:
   `naming::preview(&texto, muestra)` con una `CaptureName` de muestra
   (`naming::EXAMPLE_CAPTURE` o los datos reales de la captura). Si se ofrece
   `{nombre}`, usar `preview_with_name(..., Some(stem))`; en autoguardado el stem
   sale del archivo de origen.
3. Validación previa: `naming::Template::parse(&texto)?`; mostrar el `Err` tal
   cual (ya está en español) y deshabilitar «activar» mientras falle.
4. Activar: `autosave::Destination::with_template(&carpeta, &plantilla)` reutiliza
   la validación y evita duplicarla; `Destination::new(&carpeta, &texto)` sigue
   siendo válido para el flujo actual de `ui.rs` (sin cambios).
5. La previsualización coincide exactamente con el nombre guardado si se usa la
   misma captura y el mismo nombre base (probado).

## 9. Verificación

Comandos exactos pedidos, ejecutados sobre el árbol del proyecto con
`$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"`:

- `cargo check --locked` → **exit 0**. Warnings preexistentes de otros módulos; en
  `naming.rs` aparecen `dead_code` de la API de ayuda/previsualización
  (`VARIABLES`, `VariableHelp`, `variables_help`, `example_*`, `preview*`)
  porque Ajustes aún no la consume, y en `autosave.rs` el ya existente
  `Destination::template` (tampoco usado por `ui.rs`). No hay errores.
- `cargo test --locked naming::` → **14 pasadas, 0 fallos** (336 filtradas).
  Cubre cada variable con muestra fija, conversión civil conocida, cambio de
  día/hora, `{fecha}` intacta, parser estricto, `{nombre}`, Unicode, límite 255,
  previsualización == `filename`, ayuda y `Template::parse`.
- `cargo test --locked autosave::` → **11 pasadas, 0 fallos** (339 filtradas).
  Cubre destino existente, destino desaparecido, colisión con sufijo sin
  sobrescribir, Unicode, `{nombre}` con stem del origen, previsualización ==
  nombre guardado, plantilla validada explícita y que solo se escribe dentro del
  destino.

Además, antes de que el árbol estuviera verde, los mismos archivos se probaron en
un arnés aislado con `#[path]`, `windows-sys 0.61.2` + `image 0.25.10` y
`#![deny(unsafe_code)]`: 25/25 pruebas en verde, incluida la llamada real a
kernel32. El árbol compartido estuvo temporalmente roto por ediciones en curso de
otros agentes (`edit_engine.rs`, `editor.rs`, `ui.rs`, `history_runtime.rs`,
`capture.rs`, `preferences.rs`, `batch.rs`), resuelto antes de esta pasada final.

No se ejecutó la suite completa, ni build, ni GUI (fuera de alcance).

## 10. Limitaciones / notas

- Un sufijo de colisión ` (n)` puede hacer que el nombre final supere 255
  unidades UTF-16 aunque el nombre base las cumpla; `batch::save_one` fallará con
  error de escritura en ese caso extremo. No se reserva espacio para el sufijo
  porque cambiaría el límite aceptado actual (255 con `.png`).
- `{fecha}` sigue siendo segundos Unix crudos por compatibilidad; para nombres
  legibles conviene preferir `{fecha_corta}`/`{fecha_hora}` en el texto de ayuda,
  pero no se cambia la plantilla por defecto.
- El parser no admite llaves escapadas (`{{`), formatos (`{fecha:YYYY}`) ni
  variables en mayúsculas: son errores por diseño.
- La zona horaria aplicada es la del equipo en el momento de previsualizar/guardar;
  dos equipos en zonas distintas generan nombres distintos para el mismo instante.
