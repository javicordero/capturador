# RT-region-14 - Auditoria de `unsafe` en `capture.rs` y `capture_modes.rs`

- **Tarea:** revision de seguridad de `unsafe` (UB potencial, punteros crudos, `from_raw_parts_mut`, `catch_unwind` en `extern "system"`, FFI, aliasing, casting `HWND`/`isize`).
- **Alcance:** `src/capture.rs` y `src/capture_modes.rs` unicamente. Sin editar codigo de produccion, sin `cargo`, sin Miri.
- **Modo:** solo lectura + escritura de este informe.
- **Fecha:** 2026-12-07.

## Instantanea auditada (importante: los archivos se estaban editando)

Durante la auditoria ambos archivos cambiaron mientras se leian (mtimes en movimiento y numero de lineas variable). Los hallazgos se basan en funciones/identificadores estables, con lineas de la ultima instantanea leida. **Verificar lineas antes de aplicar fixes.**

| Archivo | SHA256 (prefijo) | Bytes | mtime |
|---|---|---|---|
| `src/capture.rs` | `B89BE1000C7466D6` | 93250 | 23:47:12 |
| `src/capture_modes.rs` | `7E350899042B12D5` | cambio varias veces (p.ej. `FEF75287...` a las 23:47:05) | 23:51:10 |

> Bloqueo a comunicar al coordinador: si otro worker esta aplicando fixes a estos dos archivos, las referencias de linea de este informe pueden quedar obsoletas; el contenido de los hallazgos debe re-verificarse contra la version final antes de cerrar R-01.

## Resumen ejecutivo

- **No se encontro UB confirmado** en el manejo de punteros a pixeles (`Dib.bits`), en el `from_raw_parts_mut`, en la conversion/crop ni en el casting `HWND`/`isize` **bajo los invariantes que hoy se cumplen** (DIB 32-bpp `BI_RGB` => stride = `width*4`; `rect` validado antes de la aritmetica de punteros; `GdiFlush` tras `BitBlt`; DIB no compartido entre hilos).
- Los `catch_unwind` en los cuatro `extern "system"` estan bien colocados y evitan desenrollar un panic a traves de la FFI.
- Los riesgos residuales son de **defensa en profundidad / hipoteticos de reentrancia y teardown**: invariantes no codificadas en el tipo, liberacion del `Box` de contexto sin comprobar que `DestroyWindow` tuvo exito, y un `&mut` del cache vivo durante llamadas DWM/USER32.

## Hallazgos

Leyenda de severidad: Critico / Alto / Medio / Bajo / Informativo. Estado: **Confirmado** (verificado en el codigo actual) o **Hipotetico** (depende de una condicion no garantizada).

| ID | Sev. | Estado | Ubicacion | Hallazgo |
|---|---|---|---|---|
| H-01 | Bajo | Hipotetico | `capture.rs:1838` + `:1858`; `capture.rs:1756` + `:1769`; `capture_modes.rs:1146` + `:1164` | Se reclama el `Box` del contexto con `Box::from_raw(ctx_ptr)` **sin comprobar el retorno de `DestroyWindow`**. Si `DestroyWindow` fallara (ventana ya destruida, hilo distinto, etc.), la ventana sobreviviria con `GWLP_USERDATA` apuntando a memoria liberada => use-after-free en un mensaje/paint posterior. En el hilo propietario con `hwnd` valido casi siempre tiene exito, de ahi hipotetico. |
| H-02 | Bajo | Hipotetico | `capture_modes.rs:536-552` (`facts_for_with`), invocado desde `:580` (`(*facts_ptr).facts_for(...)`) | `facts_for_with` mantiene `&mut self` sobre `WindowFactsCache` a traves de `query(hwnd, now)` -> `query_window_facts` -> `DwmGetWindowAttribute`/`IsWindowVisible`. Si DWM/USER32 reentrara en `window_pick_wndproc` (bomba de mensajes), se crearia un segundo `&mut` al mismo `HashMap` => aliasing UB. El comentario de `window_is_eligible` (no reference is retained across the Win32 calls) **no se cumple literalmente**. DWM de consulta normalmente no reentra => hipotetico/bajo. |
| H-03 | Bajo/Medio | Confirmado | `capture.rs:499-551` (bloque `unsafe` ~`:533-549`) y `capture.rs:564-591` (`darken_dib_bits`) | La soundness de `crop_dib_bgra_to_rgba` y `darken_dib_bits` depende de un invariante **no expresado en el tipo**: `Dib.bits` tiene exactamente `width*height*4` bytes y `dib.width/height` coinciden con la asignacion real. Hoy se cumple (`CreateDIBSection` con `biBitCount=32`, `biCompression=BI_RGB` => stride = `width*4`, sin padding; se llama con las mismas dimensiones). Un cambio futuro en `Dib` (reutilizar bits, cambiar width, clonar) puede causar acceso fuera de limites sin error de compilacion. |
| H-04 | Informativo | Confirmado | `capture.rs:965` (`from_raw_parts_mut`), `capture.rs:564` (`unsafe fn darken_dib_bits`), `capture.rs:2137-2138` (tests con `1 as *mut c_void`) | `darken_dib_bits` es `unsafe fn` con precondicion de longitud no verificable; los tests pasan punteros colgantes confiando en que el chequeo de tamano falla *antes* del deref (correcto hoy: `u32::MAX^2*4` desborda `usize`). El `from_raw_parts_mut` es sound porque `needed == w*h*4` de la misma DIB creada unas lineas antes y `bits` no es nulo (comprobado). Recomendacion: encapsular como metodo de `Dib` que derive la longitud de `self.width/self.height`. |
| H-05 | Informativo | Confirmado | `capture.rs:871-890` (`collect_monitor`), `:1323-1341` (`overlay_wndproc`); `capture_modes.rs:443-446` (`enum_window_find`), `:955-973` (`window_pick_wndproc`) | `catch_unwind(AssertUnwindSafe(...))` en todos los `extern "system"`: correcto, evita que un panic cruce la FFI. Su eficacia depende de `panic = "unwind"`. `Cargo.toml` no fija `panic = "abort"` en los perfiles usados (solo define `rune-hot`), asi que hoy se cumple; con `panic = "abort"` no habria UB pero se perderia la cancelacion/teardown de respaldo. |
| H-06 | Informativo | Confirmado | `capture.rs:1357` / `:1347` / `:1330`; `capture_modes.rs:990` / `:968` / `:999` | Round-trip puntero -> `isize` (`params as isize` / `as *mut ...`) via `GWLP_USERDATA`. Es el patron Win32 estandar y funciona (punteros de usuario con bit alto 0 en Win64; 32 bits encajan en isize). Queda como exposed provenance (no demostrable bajo strict-provenance/Miri sin `with_exposed_provenance`), pero no es UB en la practica en MSVC. No requiere accion. |
| H-07 | Informativo | Correcto | `capture.rs:1175` (`paint`), `capture_modes.rs:911-918` (`paint_picker`) | Se crean referencias compartidas temporales (`&*ctx_ptr`) para leer escalares/copiar `Option<RECT>`; **no** se mantienen a traves de llamadas GDI/Win32. El comentario de disciplina de reentrancia se cumple en los handlers principales (`WM_LBUTTONUP`, `WM_PAINT`, `WM_CAPTURECHANGED`, `WM_CANCELMODE`). Sound. |

### Detalle de los hallazgos que requieren accion

**H-01 - liberar contexto sin confirmar `DestroyWindow`**

```rust
// capture.rs (teardown)
unsafe { DestroyWindow(hwnd_teardown) }; // retorno ignorado
...
let ctx_final: Box<OverlayState> = unsafe { Box::from_raw(ctx_ptr) };
```

Mismo patron en `run_overlay` (fallo de activacion), `shutdown_window_pick` y `pick_window` (fallo de `CreateWindowExW`, ese caso si es seguro porque no hay ventana). Impacto: si la destruccion no ocurre, `GWLP_USERDATA` queda como puntero colgante y cualquier `WM_*` posterior (paint, destroy diferido) produce UAF. Recomendacion: comprobar el `BOOL` de `DestroyWindow`; si es 0, limpiar `GWLP_USERDATA` y no liberar hasta confirmar, o devolver `Err` de teardown para que el llamador decida.

**H-02 - `&mut` del cache vivo durante DWM**

```rust
// capture_modes.rs
fn facts_for_with(&mut self, ...) -> WindowFacts {
    ...
    let facts = query(hwnd, now);   // <-- &mut self vivo aqui
    ...
}
```

`query_window_facts` llama `DwmGetWindowAttribute`. Si DWM reentrara (no es lo habitual), habria dos `&mut WindowFactsCache`. Recomendacion: separar la consulta del acceso al mapa (calcular `facts` antes de tomar `&mut`, o usar acceso por raw documentado), o dejar explicita la asuncion de no-reentrancia de DWM en el comentario de seguridad.

**H-03/H-04 - invariante de longitud de `Dib.bits` no encapsulada**

Hoy correcto, pero fragil. Recomendacion: convertir `crop_dib_bgra_to_rgba` y `darken_dib_bits` en metodos de `Dib` (`impl Dib { fn darken(&mut self) ...; fn crop_bgra_to_rgba(&self, rect) ... }`) que calculen la longitud desde `self.width/self.height`, y guardar `len` junto a `bits` si se quiere defensa extra. Elimina la posibilidad de desajuste de dimensiones/puntero.

## Patrones verificados como correctos (cobertura de la auditoria)

- **`from_raw_parts_mut` sobre la DIB** (`capture.rs:965`): `needed` es `w*h*4` con `checked_mul`, `bits` no nulo comprobado, DIB 32-bpp top-down (`biHeight` negativo) => stride exacto `w*4`. Se llama `GdiFlush` antes de tocar los bits (visibilidad de escrituras de `BitBlt`). No hay alias (`&mut [u8]` exclusivo) ni acceso concurrente (un solo hilo). **Sound.**
- **Aritmetica de punteros en el crop** (`capture.rs:533-549`): `rect` se valida contra `[0,src_w]x[0,src_h]` *antes* de `add`; el ultimo byte leido es `(src_h-1)*src_w*4 + (src_w-1)*4 + 3 = src_h*src_w*4 - 1`. **Dentro de limites.**
- **`darken_dib_bits`**: `byte_len` multiplo de 4 y bucle `off < byte_len` con accesos `off..off+3` => nunca excede. **Sound con la precondicion del llamador.**
- **Casting `HWND`/`isize`**: `HWND`/`HDC`/`HGDIOBJ` son `*mut c_void`; los round-trips por `isize`/`LPARAM` son exactos en Win32/Win64. Las comparaciones de handles (`GetCapture() == hwnd`, etc.) son de igualdad de puntero. **Sound.**
- **`wparam as i32`** para codigo de salida de `WM_QUIT`: truncacion intencional para recuperar el `int` de `PostQuitMessage`. Conversion definida; correcto.
- **`Send`/`Sync`**: `Dib`, `OverlayState`, `WindowPickState`, `WindowScan` contienen punteros crudos (`*mut c_void`, `HWND`) => auto-traits `!Send`/`!Sync`; no pueden moverse a otro hilo por error. Correcto para una API de hilo Win32 dedicado.
- **RAII / orden de `Drop`**: `ScreenDC` -> `Dib` -> `GdiObject`; `original_dib` se declara antes que `dimmed_dib` (que usa su DC) y ambos antes de `ScreenDC`; el `Box` del contexto se libera explicitamente antes del `Drop` de los locales de GDI, y `crop` corre mientras `original_dib` sigue vivo. Sin uso tras liberacion en el camino feliz.
- **Out-params y lifetimes de cadenas**: `wide()` produce `Vec<u16>` NUL-terminado vivo durante la llamada; `CreateDCW`, `RegisterClassExW`, `CreateWindowExW`, `GetTextExtentPoint32W`, `DrawTextW` reciben punteros validos. `class.name` se mantiene en `ClassRegistration`. **Sound.**
- **Guardas de desbordamiento**: `checked_mul` en tamanos, `i32::try_from` para dimensiones GDI, `clamp`/`saturating_*` en geometria, crop valida longitud de salida. Sin `mem::zeroed`, sin `transmute`, sin `from_raw_parts` sobre longitudes no verificadas.
- **`catch_unwind`**: los cuatro callbacks `extern "system"` convierten panic en cancelacion/continuacion (nunca `unwind` a traves de la FFI). Ver H-05.

## Fuera del angulo `unsafe` (para el coordinador, no es UB)

- `capture_modes.rs:144,152,156,160`: `super::ensure_per_monitor_v2();` **descarta el `Result`** (en `capture.rs` si se usa `ensure_per_monitor_v2()?`). Contradice el contrato documentado (deberia devolver `Err` si el proceso no es PMv2) y genera `unused_must_use`. Es un bug de correccion, no de memoria.
- Nota de higiene positiva: `main.rs` tiene `#![deny(unsafe_code)]` con `#[allow(unsafe_code)]` acotado a los modulos FFI (`capture`, `clipboard`, `platform`); `capture_modes` hereda el permiso al ser hijo de `capture`.

## Limites del analisis

- Revision **estatica**. No se ejecuto `cargo check`, `cargo clippy`, Miri ni pruebas (la FFI Win32 no corre bajo Miri). Los invariantes GDI (stride de `CreateDIBSection`) se razonaron por documentacion, no por ejecucion.
- No se pudo congelar una version estable de los archivos: se estaban reescribiendo durante la lectura. Las lineas citadas son de la instantanea indicada; usar los nombres de funcion como anclaje.
- No se evaluo la concurrencia real con la GUI/Rune (hilos de ventana, bomba de mensajes del llamador); el modulo asume un hilo Win32 dedicado y un unico `select_region`/`capture` a la vez.

## Recomendaciones priorizadas

1. (H-01) Comprobar el retorno de `DestroyWindow` antes de `Box::from_raw` en los cuatro teardowns. Es el unico con potencial UAF real, aunque requiere un fallo de Win32 poco probable.
2. (H-02) No mantener `&mut self` del cache a traves de `query`/DWM; reestructurar `facts_for_with`.
3. (H-03/H-04) Encapsular el acceso a `Dib.bits` en metodos que deriven la longitud de `Dib`, eliminando punteros crudos y el riesgo de desajuste de dimensiones.
4. (fuera de unsafe) Propagar `ensure_per_monitor_v2()?` en `capture_modes::capture`.

