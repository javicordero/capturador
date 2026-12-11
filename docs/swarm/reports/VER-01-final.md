# VER-01 — verificación final independiente

Fecha: 2026-12-09. Solo lectura: no se editó código, tests ni capturas.
cargo 1.100.1 (C:\Users\Usuario\.cargo\bin\cargo.exe; `cargo` no está en PATH).
Cada comando en una invocación limpia, salida a log y $LASTEXITCODE capturado.

## Comandos

| # | Comando | Exit | Resultado |
|---|---|---|---|
| 1 | `cargo check --locked` | 0 | 0 errores; 127 warnings (preexistentes) |
| 2 | `cargo check --locked --features ocr` | 0 | 0 errores; 140 warnings |
| 3 | `cargo test --locked` | 0 | 651 ejecutados: **648 passed; 0 failed; 3 ignored** |
| 4 | `cargo test --locked --features ocr` | 0 | 689 ejecutados: **685 passed; 0 failed; 4 ignored** |
| 5 | `cargo build --locked` | 0 | Finished (sin recompilar: artefacto vigente) |

Binario verificado: `target\debug\capturador.exe` 81 132 544 B, mtime 09/12/2026 01:10:55
(el mismo build usado por CAP-03).
`^error` en los tres logs de check/build: 0 líneas.

## Comparación con la base

- Sin features: 648/0/3 = base 646 + las 2 pruebas nuevas del hook demo. Exacto.
- Con ocr: 685/0/4 frente a 648/0/3 → **+37 passed, +1 ignored**, idéntico al delta
  histórico (616/3 → 653/4 = +37/+1). El absoluto difiere solo por el crecimiento de la suite.

## Comprobaciones puntuales

- `start_on_login|SetStartOnLogin` en `src\*.rs`: 21 coincidencias, todas toleradas.
  - `src\preferences.rs`: 83, 206 (comentarios); 214 (`KNOWN_ROOT_KEYS`, ver nota);
    225 (`RETIRED_START_ON_LOGIN`); 940 (retain al guardar); 2240–2275 (prueba de
    migración); 2917 (fixture JSON de prueba de claves desconocidas).
  - `src\settings_view.rs`: 3385 y 3421, ambas después de `#[cfg(test)]` (línea 2985)
    → pruebas que afirman la ausencia de la fila y de la acción.
  - **Ningún campo, acción ni fila.** 0 usos en código no-test fuera de migración.
- Procesos: `Get-Process capturador` vacío (ninguno vivo).
- Capturas CAP-03 (6/6, todas >10 KB, docs/capturas/real):
  toggles-on 117 871; toggles-off 117 831; toggles-on-claro 128 951;
  toggles-off-claro 128 876; desplegable-oscuro 86 310; desplegable-claro 87 888.
  Bytes idénticos a la tabla del informe CAP-03.
- `%LOCALAPPDATA%\Capturador\preferences.json` intacto:
  SHA-256 `70D4A5E9197B4DDB7FE5582138AFDE10A20CB395F0D24020193726EE94C58135`
  = prefijo/sufijo registrados (70D4A5E9…58135); 649 B, mtime 00:40:28.

## Desviaciones / notas para el hub

1. `src\preferences.rs:214`: el literal `"start_on_login"` sigue en `KNOWN_ROOT_KEYS`
   (lista de claves toleradas al cargar, no es campo ni fila; comentario 206 lo explica).
   Encaja en el espíritu de la migración, pero no es la constante `RETIRED_START_ON_LOGIN`.
   Decisión del hub: se puede sustituir por la constante o dejarlo.
2. `docs\capturas\real\ajustes-claro.png` (137 993 B) es una captura previa adicional,
   no forma parte del set de 6 de CAP-03. No es un fallo.
3. Primer lanzamiento de `cargo check` medido a través de `| Select-Object` devolvió
   exit 1 pese a imprimir `Finished`; repetido con `$LASTEXITCODE` da 0. Artefacto de
   medición del pipeline, no del compilador.

## Veredicto

**Suite verde en ambas configuraciones** (648/0/3 y 685/0/4), con las dos únicas
observaciones anteriores, ninguna bloqueante.
