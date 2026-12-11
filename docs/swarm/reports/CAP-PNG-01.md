# CAP-PNG-01 · Codificador PNG de captura: Level(3) + RGB8 cuando es opaco

Worker único de `src/capture.rs`. No se editó ningún otro archivo de código.
Decisión del usuario: aplicar la optimización medida en REV-14.

**Resultado.** El codificador nuevo comprime texto 3,5-3,8×, UI real 1,5-1,8× y
foto 1,14-1,31× menos que hoy, con PNG **idéntico píxel a píxel** en las 8
fuentes de REV-14. El guardado real de capturas (`batch.rs`) aún no lo usa: se
entrega contrato a su worker.

## Cambios

| Archivo:línea | Qué |
|---|---|
| `src/capture.rs:720` | `rgba_is_opaque`: opaco solo si hay píxeles y todos tienen alfa 255; longitud no múltiplo de 4 o vacía ⇒ no. |
| `src/capture.rs:742` | `encode_capture_png`: valida `width*height*4` (rechaza 0×0 y longitudes que no cuadran), usa `PngEncoder::new_with_quality(Level(3), Adaptive)` y escribe **RGB8** si es opaco o **RGBA8** si algún alfa < 255. `#[allow(dead_code)]` hasta que `batch.rs` lo adopte. |
| `src/capture.rs:3911` | El helper de pruebas `encode_rgba_png` delega en el codificador real: la prueba de ida y vuelta del recorte de producción ya no usa un codificador distinto. |
| `src/capture.rs:4105-4180` | Pruebas nuevas: opaco ⇒ IHDR color type 2 y decodifica exacto; un solo píxel a 254 (y 0, 128, todo 0) ⇒ color type 6 y alfa exacto; dimensiones/buffers inválidos rechazados. |

No cambia el portapapeles: copia el PNG del archivo verbatim y decodifica con
`image` a RGBA para CF_DIBV5/CF_DIB (`clipboard.rs:291-311`); un PNG RGB8
decodifica a los **mismos** píxeles con alfa 255, así que los DIB no cambian.

## Antes / después (release, arnés de REV-14 fuera del repo)

Mismas 8 fuentes que REV-14 (PNG de Windows decodificados al RGBA original),
`image 0.25.10`, mediana de 3 (≥2 Mpx) o 7 repeticiones, en memoria y sin
captura ni disco. Antes = `PngEncoder::new` (Fast+Adaptive+RGBA8). Después = la
política nueva exacta.

| Fuente | Píxeles | Antes bytes · ms | Después bytes · ms | Ratio | Ahorro | IHDR |
|---|---:|---:|---:|---:|---:|---|
| texto 800×600 | 480 000 | 152 039 · 1,04 | 43 613 · 3,93 | 3,49× | −71,3 % | 8/2 |
| texto 1080p | 2 073 600 | 354 877 · 3,32 | 99 697 · 13,71 | 3,56× | −71,9 % | 8/2 |
| texto 4K | 8 294 400 | 840 556 · 11,72 | 220 354 · 41,90 | 3,82× | −73,8 % | 8/2 |
| foto 800×600 | 480 000 | 432 458 · 2,72 | 376 106 · 17,14 | 1,15× | −13,0 % | 8/2 |
| foto 1080p | 2 073 600 | 1 995 439 · 11,89 | 1 745 659 · 77,85 | 1,14× | −12,5 % | 8/2 |
| foto 4K | 8 294 400 | 6 303 975 · 42,65 | 4 811 131 · 236,02 | 1,31× | −23,7 % | 8/2 |
| UI real panel (1586×1871) | 2 967 406 | 472 192 · 4,11 | 266 572 · 21,27 | 1,77× | −43,5 % | 8/2 |
| UI real ajustes (1424×1184) | 1 685 416 | 216 380 · 2,12 | 146 330 · 11,54 | 1,48× | −32,4 % | 8/2 |

Las capturas reales son las de REV-14, a su tamaño nativo; no hay fuentes reales
de 1080p/4K distintas de texto y foto. Antes todas salían color type 6; ahora
todas salen 2, profundidad 8.

**Foto 4K y umbral ~300 ms.** Cuatro corridas frescas dan 236-246 ms (mediana
~241) para Level(3); REV-14 midió 328 ms en otra sesión con esta VM cargada.
Level(2) en la misma fuente: 5 214 435 B · ~132 ms; Level(1): 6 090 204 B ·
~85 ms. Se mantiene **Level(3)**: la mediana actual queda bajo el umbral y
Level(1) apenas ahorra frente a Fast. Si se exige un 4K estrictamente < 300 ms,
el sustituto documentado es Level(2) (+8,4 % bytes frente a Level(3)).

## Verificación

- **8/8 fuentes: IDENTICAL** al decodificar y comparar píxel a píxel contra el RGBA
  de origen (incluido alfa).
- `cargo test --locked capture`: **128 passed, 0 failed, 1 ignored** (129 de 742
  filtradas, incluye `capture_modes`).
- `cargo test --locked`: **739 passed, 2 failed, 3 ignored**. Los dos fallos son
  `gallery::tests::derived_window_fits_a_full_card_with_metadata_and_drag_at_every_scale`
  (pie truncado, scale=1) y `ui::tests::own_windows_measure_the_expected_client_at_175_percent`
  (980×466 vs 1068×403): módulos ajenos, dependientes de DPI/métricas de fuente, y
  fallan también aislados. No hay baseline limpio en git (el árbol está a medio
  versionar), pero `capture.rs` no participa en esos dos módulos.
- `cargo test --locked clipboard`: **18 passed, 0 failed, 1 ignored**.
- `rustfmt --check src/capture.rs`: limpio.
- Pruebas sintéticas del suite: opaca ⇒ color type 2, exacta; alfa 254/0/128/
  todo 0 ⇒ color type 6, exacta.
- No ejecutado: captura real 4K de pantalla, pegado manual en Paint/Notepad y
  comprobación del portapapeles real (requieren GUI/entrada); release/instalador
  del proyecto (bloqueado). El arnés de medición sí se compiló en release fuera
  del repo, como hizo REV-14.

## Contrato para el worker de `batch.rs`

`Store::record` (`src/batch.rs:167-212`, codificador en 189-190) es quien escribe
el PNG de cada captura. Para que el guardado use el mismo criterio:

1. Sustituir `PngEncoder::new(&mut writer).write_image(rgba, width, height, ExtendedColorType::Rgba8)`
   por `crate::capture::encode_capture_png(&mut writer, rgba, width, height)?`
   (devuelve `Result<(), String>`, misma cadena de errores).
2. Conservar el `writer.flush()` + `writer.get_ref().sync_all()` y el borrado del
   PNG parcial si falla; el helper no los hace.
3. Quitar los `use image::{ExtendedColorType, ImageEncoder};` locales si dejan
   de usarse. `record` puede mantener su validación de dimensiones: el helper
   vuelve a comprobarla.
4. Efecto esperado: mismas capturas opacas en color type 2 (panel −43,5 %,
   ajustes −32,4 %, texto 1080p −72 %); cualquier imagen con transparencia real
   sigue RGBA8. El PNG del portapapeles cambia de bytes pero no de píxeles.

`batch.rs:468-471` es un helper de pruebas y puede quedarse como está.
`edit_engine.rs:2353`, `panel_thumbs.rs:200` y `history_runtime.rs:1214` también
codifican PNG: fuera de este encargo; el helper solo quitaría alfa si de verdad
es opaca, pero Level(3) cambiaría su tiempo y no se han medido.

## Riesgos

- **Perfil debug** (el único que hoy compila la app): foto 1080p pasa de ~1008 ms
  a ~1359 ms; foto 4K de ~4640 ms a ~5226 ms. Corre en el hilo
  `capturador-capture` tras restaurar la UI, no en el hilo de UI, pero retrasa
  el resultado de la captura frente a Fast.
- **4K foto**: ~241 ms de mediana, con REV-14 en 328 ms; es el borde del umbral.
- Hasta que `batch.rs` integre el helper, las capturas guardadas siguen
  saliendo Fast+RGBA8 (el cambio solo está activo en las pruebas de captura).
- No hay prueba de pegado manual: la equivalencia del portapapeles se apoya en
  que la decodificación a RGBA del PNG RGB8 es exacta (verificada) y en las
  pruebas de `clipboard.rs`.
