# W3 — Caché de miniaturas del panel (`panel_thumbs`)

Fecha: 2026-12-08
Alcance: archivo **nuevo** `src/panel_thumbs.rs` y este informe.
No se editaron `main.rs`, `Cargo.toml`, `ui.rs`, `view.rs`, `gallery.rs` ni ningún
otro archivo. Sin dependencias nuevas, sin red y sin GUI.

## Estado

Implementado y verificado en aislamiento: **7/7 tests pasan** y `rustfmt --check`
limpio. El árbol del repo está verde (`cargo check --locked` → exit 0). El módulo
todavía **no está declarado** en `main.rs` (fuera de mi alcance): hasta que el hub
añada `mod panel_thumbs;`, `cargo test --locked panel_thumbs::` en el repo compila
pero no ejecuta estas pruebas (ver Verificación).

## API

```rust
pub const THUMB_EDGE_PT: f32 = 112.0;

pub struct Thumbs { /* ImageCache, HashMap<u64, Thumbnail>, escala efectiva */ }

impl Thumbs {
    pub fn new() -> Self;                          // ImageCache con waker nulo
    pub fn connect(&mut self, waker: Waker);       // nueva ImageCache + re-solicita retenidas
    pub fn sync(&mut self, items: impl IntoIterator<Item = (u64, PathBuf)>, scale: f32) -> bool;
    pub fn get(&self, id: u64) -> Option<&Image>;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn scale(&self) -> f32;                    // añadido: escala efectiva ya saneada
}
```

`Thumbs` implementa `Default` (`new()` sin argumentos no debe disparar
`clippy::new_without_default`).

### `sync`

- Indexa por `id` estable del lote, **no** por posición: reordenar la tira no
  recrea ningún `Image` ni devuelve `true`.
- Reutiliza la entrada si `id`, ruta y escala efectiva (comparada por bits) no
  cambian; descarta ids ausentes; pide
  `cache.file_scaled(&path, THUMB_EDGE_PT, scale)` solo para nuevas/cambiadas.
- Escala saneada: `NaN`/infinitos → `1.0`; el resto se acota a `1.0..=3.0`.
  El raster máximo pedido es `112 * 3 = 336 px` de lado.
- Devuelve `true` si cambió el contenido de la caché (entrada nueva, ruta,
  escala o eliminación); un `sync` idempotente devuelve `false`.
- `id` repetido en la entrada: se colapsa, gana la última ruta (documentado);
  no se duplica trabajo ni se cuenta como cambio si el par final es el mismo.
- No abre archivos ni decodifica: solo compara claves y encola en Rune. Rune
  lee y reduce en sus workers (`file_scaled` reduce antes de mipmaps).

### `connect`

Igual que `Gallery::connect_waker`: crea una `ImageCache` nueva con el `Waker`
de la app y vuelve a solicitar las entradas retenidas con su ruta y escala
guardadas. Los handles de la caché anterior que conserve la vista siguen siendo
válidos (clones baratos de `Image`) pero dejan de estar rastreados; el siguiente
frame usa los nuevos. No toca archivos ni el lote.

### Fallos de decodificación

Un PNG ausente/corrupto no rompe el lote: `sync` devuelve un handle igualmente,
`Image::error()`/`Image::wait()` exponen el error y la vista debe pintar
**“No disponible”** en esa tarjeta. Un `sync` posterior con las mismas claves no
reintenta (hay que cambiar la ruta, quitar el id o llamar a `connect`).

### Uso desde la vista (documentado en el módulo)

- El panel clona el `Image` de `get(id)` para `El::pixels_fit`: clonar es barato
  (handle compartido), no decodifica ni lee disco.
- `get` devuelve el handle aunque el fallo ya se conozca (`Some` con error).
  `None` solo significa “id no está en la última reconciliación”.
- Recomendado: `connect` en el `setup` de Rune y `sync` cuando cambien las
  rutas/orden o `window.scale_factor()`.

## Verificación

Entorno: `$env:PATH="$env:USERPROFILE\.cargo\bin;$env:PATH"`.

Repo (árbol verde, sin tocar):

```text
cargo check --locked                                  -> exit 0 (106 warnings ajenos preexistentes)
cargo test --locked panel_thumbs::                    -> exit 0; 0 ejecutados, 369 filtrados
                                                          (el módulo aún no está registrado en main.rs)
rustfmt --edition 2024 --check src/panel_thumbs.rs    -> limpio
```

Aislamiento (módulo real por `#[path]`, mismo rev de Rune `a32440d…`, mismas
features y `[patch.crates-io]`, `image 0.25.10` png, `--offline --locked`,
`CARGO_TARGET_DIR` fuera del repo reutilizando `gallery-check\target`):

```text
%LOCALAPPDATA%\Temp\opencode\panel-thumbs-check
cargo test --offline --locked panel_thumbs::          -> 7 passed; 0 failed
```

Tests (nombres reales):

1. `empty_cache_reports_nothing_and_sync_without_items_is_a_noop` — `new()`,
   `len`/`is_empty`/`get`, `sync` vacío no cambia nada.
2. `order_only_changes_reuse_image_identity_and_report_no_change` — dos PNGs
   sintéticos, `sync`, reordenar devuelve `false` y conserva `Image::id()` por id.
3. `changed_path_recreates_handle_and_missing_ids_are_dropped` — mismo id con
   otra ruta recrea el handle (id de contenido distinto); quitar el id limpia y
   `get` pasa a `None`.
4. `scale_is_sanitized_bounded_and_only_rebuilds_when_effective_value_changes` —
   `THUMB_EDGE_PT` en 96–112; `NaN`/±∞/0/negativos/0.5 → 1.0; 99 → 3.0; 512×256
   se decodifica a 112×56 (1×) y 336×168 (3×); `NaN` y `1.0` no recrean.
5. `large_png_is_decoded_downscaled_not_full_size` — 1024×512 a escala 2 pide
   224×112, no tamaño completo; repetir `sync` no crea trabajo.
6. `decode_failure_is_reported_per_id_and_does_not_break_the_batch` — PNG
   ausente: el id sigue presente, `wait()` da error no vacío, el PNG bueno
   decodifica, y un `sync` idéntico no reintenta.
7. `connect_rebuilds_the_cache_and_requeues_retained_entries` — se reemplaza el
   PNG por otro de distintas dimensiones con la misma ruta y tamaño pedido;
   tras `connect` el mismo id decodifica las dimensiones nuevas (prueba real de
   reconstrucción) y el `sync` siguiente vuelve a ser idempotente.

Los tests escriben PNGs RGBA planos en `%TEMP%\opencode` con `image::codecs::png`
(ya presente) y los borran al final. Usan `Image::wait()` solo como sincronización
de test (API documentada por Rune para fixtures headless); la app no espera.

## Notas / decisiones para el hub

- **Registro pendiente**: `main.rs` debe declarar `mod panel_thumbs;` (y, si
  aplica, incluirlo en la lista de hot-patch). No lo hice por restricción de
  alcance.
- Añadí `scale()` como accesor de solo lectura para que el panel/tests puedan
  consultar la escala efectiva; el resto de la API es exactamente la pedida.
- Prueba no realizada: medición de tiempo de `sync` en la UI. Por diseño solo
  recorre mapas y encola; no hay E/S ni decodificación en el hilo llamante, pero
  no se instrumentó con `strobe` u otro perfilador.
- `Image::id()` es la **clave de contenido** de Rune (hash de ruta + tamaño
  pedido), no la identidad del handle; los tests la usan como hace `gallery.rs`.
  La reutilización real se garantiza en `sync` conservando la entrada del mapa
  (y se observa en `false` + handle ya decodificado); `connect` se valida
  releyendo un archivo reemplazado, que es observable.
- Riesgos: ninguno sobre archivos del lote (el módulo no crea, mueve ni borra
  nada). Cambiar de escala global recrea todas las entradas una vez, como
  `gallery.rs`; conviene pasar `scale_factor()` estable y no oscilante.
