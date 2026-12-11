# OCR-02 — STATUS_ACCESS_VIOLATION en las pruebas OCR

## Causa raíz (medida, no supuesta)

El crash (`0xc0000005`) en `ocr::tests::temp_two_english_recognizes` ocurre en la
**primera** llamada WinRT de ese hilo, dentro de
`OcrEngine::MaxImageDimension()` (`src/ocr.rs:1440`, inicio de
`recognize_in_apartment`). Antes de esa línea no se imprime nada con
`--nocapture`.

Reproducción mínima (test temporal, ya retirado): hilo A hace **una** operación
WinRT y termina; hilo B (nuevo) hace su primera operación → AV. Matriz con dos
hilos secuenciales `join`eados:

| hilo A hace | hilo B reconoce |
|---|---|
| nada | OK |
| solo `RoInitialize(MTA)` | OK |
| `RoInitialize` + `RoUninitialize` | OK |
| `availability()` (enumera idiomas) | **AV** |
| `recognize_rgba_bytes(en-US)` (aunque devuelva `LanguagePackMissing`) | **AV** |
| `availability()` y **sigue vivo** mientras B reconoce | OK |
| añadir `RoUninitialize` al salir el hilo (Drop en thread_local) | **AV** (no arregla) |

Mecanismo: `windows-rs` cachea la **fábrica de activación** de cada clase en un
`FactoryCache` estático de proceso (windows-core). La fábrica vive en el
apartamento MTA del proceso; el MTA se destruye cuando sale el último hilo que
lo inicializó (con o sin `RoUninitialize`: el cierre implícito al salir el hilo
lo desmonta igual). La fábrica cacheada no se invalida ni se recrea, así que la
siguiente activación desde otro hilo llama a un objeto liberado → AV.

No es un desbalance de refcount de COM ni un puntero del módulo: es vida del
apartamento frente a la caché de windows-rs. Por eso "no liberar el apartamento"
(el arreglo anterior) no bastaba.

## Arreglo (producción, solo `src/ocr.rs`)

- `keep_process_mta_alive()` (`src/ocr.rs:947`) + static `MTA_KEEPER` (`:932`),
  invocado como primera línea de `ComApartment::acquire` (`:1023`).
- La primera vez que se usa WinRT crea **un** hilo de guardia
  `capturador-ocr-mta` que hace `RoInitialize(MTA)`, avisa por canal y queda en
  `park()` hasta el fin del proceso. Así el MTA (y su fábrica cacheada) siguen
  válidos para cualquier hilo, entren o salgan.
- Se conserva el "MTA una vez por hilo, sin `RoUninitialize`" (el cierre
  implícito al salir el hilo queda detrás del guardián).
- Regresión añadida: `winrt_survives_a_second_thread_after_the_first_one_exits`
  (`src/ocr.rs:1691`). Con el guardián desactivado falla con AV; con el guardián
  pasa (evidencia abajo).
- Documentación corregida: contrato del módulo (ya no afirma "no crea hilos";
  documenta el hilo de guardia y la causa), coste de `availability()` y
  docstring de `ComApartment`.
- Sin dependencias nuevas, sin tocar `Cargo.toml`, sin cambios de API pública ni
  de gating de la feature.

Alternativa descartada: `CoIncrementMTAUsage` (mantiene el MTA sin hilo) no es
usable aquí: `combase.lib` no está en el SDK de este equipo (LNK1181) y la
función exige la feature `windows/Win32_System_Com`, que se edita en
`Cargo.toml` (no es mío). Queda anotado para el hub.

## Uso real en hilos

Hoy producción solo llama `ocr_worker::run_ocr` (`ui.rs:916`), que ejecuta en un
único hilo persistente `capturador-ocr` vivo todo el proceso: por eso la app no
abortaba. Pero `availability()` es pública y cualquier hilo efímero que la
llamara envenenaba el proceso para la siguiente activación: el defecto era real,
no solo del arnés. Ahora cualquier secuencia de hilos es segura. Coste: un hilo
parado (sin CPU) la primera vez que se usa WinRT.

## Evidencia ejecutada

- `cargo test --locked --features ocr ocr:: -- --test-threads=1` ×3 → exit 0
  (28 ok + 1 ignorada).
- `cargo test --locked --features ocr -- --test-threads=1` → **634 passed, 4
  ignored, exit 0** (el comando que abortaba).
- `cargo test --locked --features ocr` (paralelo) → 634 passed, 4 ignored, exit 0.
- `cargo test --locked` → 597 passed, 3 ignored, exit 0.
- `cargo check --locked` y `cargo check --locked --features ocr` → OK, sin avisos
  nuevos de `ocr.rs` (los que quedan son dead-code previo de API pública no usada).
- Regresión: sin guardián → `exit code 0xc0000005` en el test nuevo; con guardián
  → ok.
- Matriz de escenarios obtenida con `eprintln` y test temporal, ambos retirados
  (`grep [ocr-dbg]` vacío).

## Riesgos / no demostrado

- No medido el coste real del hilo de guardia (pila reservada ≈1 MB, sin CPU);
  no se compiló release (prohibido).
- El guardián nunca se desparka ni se une: lo recoge la salida del proceso
  (verificado exit 0 en todas las corridas).
- Verificado solo en este equipo (es-ES presente, en-US ausente). No se prueba
  que no existan otros estados de caché WinRT en otras builds/idiomas.
- Si `thread::Builder::spawn` fallara, `MTA_KEEPER` cachea el fallo para todo el
  proceso y el OCR devuelve `OcrError::Engine { operation: "MTA keeper" }`
  (defensivo; ruta no ejercitada).
- `temp_two_english_recognizes` (sonda previa del hub) queda como estaba.