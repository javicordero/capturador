# Rendimiento en Linux: historial y combinación

Catálogo común: [capturador-linux](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-linux.json). Muestras en ms en orden de ejecución,
sin la pasada de calentamiento:

| Operación | 1 | 2 | 3 | 4 | 5 |
|---|---:|---:|---:|---:|---:|
| Historial · importar un PNG 4K | 4,1 | 4,1 | 4,4 | 5,3 | 4,5 |
| Historial · revisar 50 capturas 1080p con caché | 1,6 | 0,8 | 1,4 | 1,0 | 0,7 |
| Combinar ocho capturas 1080p y codificar el PNG | 268,2 | 261,6 | 261,2 | 265,5 | 267,0 |

Pruebas de `src/perf_bench.rs` en `a9e9206` (2026-12-13). Arch Linux,
kernel 7.3.8-arch1-1, Intel Core i7-1255U, almacenamiento NVMe ext4,
Rust 1.100.1, perfil release. Sesión Wayland; las pruebas no abren ventanas
ni invocan el portal de capturas. No se fijó afinidad de CPU ni se vació
la caché del sistema. Los tiempos se imprimen con resolución de 0,1 ms.

## Reproducción

Desde la raíz, en Bash, con `target` en disco (no en tmpfs):

```bash
(
  set -e
  mkdir -p target
  export TMPDIR="$(mktemp -d "$PWD/target/capturador-perf.XXXXXXXX")"
  trap 'rmdir "$TMPDIR"' EXIT
  findmnt -T "$TMPDIR" -no FSTYPE
  unset LOCALAPPDATA
  cargo test --release --locked --no-run
  for i in 0 1 2 3 4 5; do
    echo "Pasada $i"
    cargo test --release --locked -- --ignored --nocapture --test-threads=1 \
      perf_bench::history_import_4k perf_bench::history_scan_50x1080p \
      perf_bench::combine_pipeline_8x1080p
  done
)
```

Descarta la pasada 0 completa y toma la mediana de las otras cinco por
operación. Cada proceso crea sus propios archivos sintéticos. Las muestras
para la web se registran en el catálogo compartido, serie `capturador-linux`
del proyecto `capturador`.

| Salida del banco | Mediana | Mínimo–máximo |
|---|---:|---:|
| `history/import 4K` | 4,4 ms | 4,1–5,3 ms |
| `history/scan warm` | 1,0 ms | 0,7–1,6 ms |
| `combine/total` | 265,5 ms | 261,2–268,2 ms |

- Importación: un PNG sintético 3840 × 2160 de 756 595 bytes ya preparado;
  incluye validación, copia, sincronización, metadatos e índice.
- Escaneo: 50 entradas del mismo PNG 1080p con identificadores distintos.
  La caché del historial está poblada por las importaciones previas.
- Combinación: lectura y decodificación de ocho PNG 1920 × 1080 distintos,
  cuadrícula de dos columnas y codificación del PNG 3840 × 4320 en memoria.
  Con `LOCALAPPDATA` ausente se omite la importación al lote. Usa el total
  de cada pasada, no la suma de las medianas de sus fases.
