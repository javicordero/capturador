# Captura con desplazamiento: alcance y mediciones

Catálogo común actual (unión de cinco imágenes):
[capturador-windows-scroll](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-scroll.json);
el valor histórico de 2026-12-12 quedó en Git dentro de `capturador-windows.json`.

Medición actual en Windows (sonda `scroll_4k`, 2026-12-18):
[rendimiento-windows.md](rendimiento-windows.md#compositor-y-scroll-ms) y
[capturador-windows-scroll.json](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-windows-scroll.json).
La tabla local de Windows de más abajo conserva la referencia histórica.

## Linux, medición actual (2026-12-18)

Sonda de unión, sonda de PNG y muestras del catálogo actualizado en
[rendimiento-linux.md](rendimiento-linux.md#captura-con-scroll-ms) y
[capturador-linux-scroll.json](https://github.com/javicordero/rune-desktop-guidelines/blob/main/rendimiento/capturador/capturador-linux-scroll.json).

## Linux, A/B de recorte y unión (2026-12-15)

Serie histórica del A/B (la medición absoluta actual está en la sección anterior). Referencia A: `11cf866`. Variante B: `88db53b`. Referencia A: `11cf866`. Variante B: `88db53b`. Equipo pavilion-15-v1, Arch Linux 7.3.8-arch1-1, KDE Wayland, conectado a la red eléctrica, gobernador powersave. Sin captura de escritorio, interfaz, espera de GStreamer, PNG ni disco.

Medianas de diez muestras por caso, en ms por cuatro fotogramas. Región quieta: 3,39 → 1,57. Desplazamiento: 6,70 → 6,57; la diferencia es pequeña frente a la dispersión (6,27–7,87 y 5,69–7,61). El ensayo no mide FPS reales.

Para probar la aplicación actual, usar la [sonda de Linux](scroll-manual.md#reproducción). Para reproducir la comparación aislada, compilar dos arneses con Rust 1.100.1, `rustc --edition=2024 --test -O`, con `anyhow` de debug y `crc32fast` de release del proyecto. Incluir `stitching.rs` como módulo, la estructura `Crop` de cinco campos y el bloque de `src/ui/scroll.rs` desde `fn fold` (A) o `struct ScrollCapture` (B) hasta antes de `fn session`. Usar en ambos la prueba `linux_scroll_probe` de B; en A crear `FrameStitcher::live()`, llamar a `fold(&mut stitch, crop, ...)` y leer `stitch.height()`. Ejecutar `linux_scroll_probe --ignored --nocapture` en orden A/B/B/A. Cada proceso mide primero reposo y después avance; descartar el primer tiempo de cada grupo de seis. Preparar los fotogramas y procesar el inicial fuera del cronómetro. Muestras originales en orden, sin calentamiento:

```text
A-reposo: 4.022326 3.926288 3.681596 3.224986 3.403882 3.336506 3.45866 3.366356 3.265232 3.213287
A-avance: 6.298127 6.457066 6.305085 6.470049 6.266548 6.929218 7.755743 7.839166 7.8679 7.300113
B-reposo: 1.574969 1.589792 1.518219 1.559606 1.925999 1.601617 1.558041 1.572086 1.516383 1.428128
B-avance: 5.692467 5.709952 5.945142 5.826201 5.879664 7.192244 7.603444 7.611269 7.360864 7.512684
```

## Uso y contrato

En Windows, escoger **Modos → Scroll**. Pulsar el botón izquierdo sobre el
contenido de la ventana objetivo y mantenerlo. Bajar con la rueda o mover el
ratón desde el interior hasta la franja inferior y esperar 350 ms. Salir de la
franja o girar la rueda interrumpe el avance automático. Soltar finaliza.
Esc cancela incluso antes de elegir ventana. El panel usa el flujo habitual
de lote y portapapeles. La opción de diagnóstico `--scroll-capture` solo
escribe un PNG en el directorio temporal e imprime su ruta.

La lectura usa `BitBlt` del área de cliente. Si el frame sale totalmente negro (ventanas aceleradas por GPU, como Chrome), se reintenta con `PrintWindow` de contenido compuesto y se conserva ese lector para el resto de la sesión. El primer avance verificado estima las bandas fijas. Para comparar se excluye
hasta 1/8 del ancho, con máximo de 24 px a la derecha, por la barra de scroll;
el PNG conserva todo el ancho. Se exige solape de al menos cuatro filas con
variación y coincidencia de bytes en el área comparada. Un repintado sin
solape no añade una pantalla entera. Si el contador no avanza, la captura
puede quedar incompleta. La restauración del desplazamiento es aproximada.
El tope de 256 MiB es del raster acumulado; no limita todo el proceso.

## Medición local en Windows, release

| Caso | Referencia | Resultado |
|---|---:|---:|
| Unir cinco frames sintéticos 3840 × 2160 en 3840 × 3600 | 152,17 ms | 16,32 ms |
| Guardar PNG opaco 3840 × 8640: pico de proceso | 248,64 MB | 149,09 MB |
| Misma codificación a sumidero, sin disco | 317,42 ms | 306,41 ms |

Unión: mediana de cinco pasadas por versión, con los frames ya preparados.
Se comparó el algoritmo exacto de 10edbdf con el actual, sin GDI, detección
automática de bandas ni PNG. La sonda se añadió antes de modificarlo.
PNG: tres procesos por variante del mismo binario, alternando el orden,
entrada prestada frente a transferida. Pico residente de proceso en MB
decimales, no suma de asignaciones. Los píxeles decodificados se comprueban
aparte para alfa opaco y translúcido.

### Picos de referencia por consumidor

Una ejecución por caso; no son mejoras A/B ni se pueden sumar. PNG 4K
sintético generado en el padre para que la preparación no contamine el pico.

| Caso | Pico previo | Pico final |
|---|---:|---:|
| Pin, una vista previa | 10,98 MB | 38,05 MB |
| Panel, cinco rutas distintas, escala 2 | 11,01 MB | 17,53 MB |
| Combinar cuatro imágenes 4K en 2 × 2 y codificar | 11,01 MB | 194,07 MB |
| Pintado GDI 4K sintético con destino en memoria | 10,80 MB | 144,67 MB |

Las cinco miniaturas decodificadas sumaron 564 480 bytes en el nivel base.
El ensayo GDI usa dos DIB de origen, un destino de prueba y la ruta real de
pintado con búfer; no captura el escritorio ni mide DWM o GPU.

### Reproducción en PowerShell

Ejecutar cada comando por separado para no heredar máximos de otra prueba.

```powershell
cargo test --release --locked scroll_4k -- --ignored --nocapture --test-threads=1
foreach ($mode in 'borrowed','owned','owned','borrowed','borrowed','owned') {
    $env:CAPTURADOR_PNG_PROBE = $mode
    cargo test --release --locked long_capture_png_peak -- --ignored --nocapture --test-threads=1
}
Remove-Item Env:CAPTURADOR_PNG_PROBE
cargo test --release --locked image_consumers_peak_4k -- --ignored --nocapture --test-threads=1
cargo test --release --locked overlay_paint_peak_4k -- --ignored --nocapture --test-threads=1
```

## Validación pendiente con entrada física

- Probar una web numerada con barra fija y otra con carga diferida. Comprobar
  orden, ausencia de saltos y coincidencia de altura con el indicador.
- Probar rueda, avance automático, liberación y Esc en dos monitores con DPI
  distinto. Verificar que el clic de selección no active enlaces.
- Verificar ventanas aceleradas, protegidas y cambios de tamaño. BitBlt puede
  entregar negro o contenido estático. La integración automatizada usa una
  ventana real de prueba con mensajes de entrada inyectados.
