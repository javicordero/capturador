# Arquitectura y rendimiento para aplicaciones Rust + Rune

Patrones aplicados en Capturador (Rune `a32440d`). Para llevarlos a otro
proyecto, empieza por una interacción frecuente y sigue sus datos desde el
evento hasta la última ventana que los consume.

## 1. Una fuente de verdad, proyecciones bajo demanda

El dominio conserva el lote. La ventana secundaria recibe los campos que
dibuja, identificados por ID estable. Emite acciones con esos IDs; el dueño
resuelve las rutas y comprueba si la acción aún tiene sentido.

- **Cerrada:** omite la proyección *antes* del `collect` y de clonar rutas.
  Devolver `false` dentro de `update_if` llega demasiado tarde para ahorrar
  las copias del emisor.
- **Al abrir:** envía contenido, tema e idioma actuales. Al vaciar el modelo,
  cierra la ventana y suelta la proyección.
- **Ocultación temporal:** diferencia «el usuario la ha cerrado» de «el
  sistema la está ocultando durante una operación». `Tx::window_visible()`
  sirve para pausar renders y cachés, pero no expresa esa intención.
- **Cambios cosméticos:** `AppHandle::update_if` espera un booleano que
  indique si hay que recomponer la vista. Aplica todos los cambios antes
  de combinar sus banderas. `a() || b()` omite `b` si `a` cambió algo.

Ejemplo: `src/ui/gallery_actions.rs`, `src/gallery/thumbnails.rs`. En un
gestor de archivos el mismo patrón sirve para el inspector lateral; en un
chat, para el buscador y los adjuntos. Prueba abrir, ocultar, modificar el
modelo, volver a mostrar y cerrar mientras un worker termina.

## 2. El frame calcula un resumen; la acción materializa los datos

Si la vista necesita cantidad, elemento activo y botones habilitados,
recórrelos una vez y devuelve un resumen de tamaño fijo. Construye el vector
de IDs o rutas solo al copiar, mover o exportar. No guardes otra copia del
modelo para evitar una pasada sin haber medido su coste de invalidación.

En `src/gallery/selection.rs` el oráculo de prueba mueve una copia y compara
el orden para cada subconjunto pequeño. El camino de producción no clona.
Mide vacío, uno y todos seleccionados: uno solo de esos casos puede ocultar
un algoritmo cuadrático. En 5000 seleccionados el cálculo pasó de 434 a
88 µs por frame lógico, sin medir layout o GPU.

## 3. Separar frecuencia de entrada, adquisición y presentación

Un gesto activo necesita respuesta rápida incluso cuando la imagen no cambia.
Mantén la entrada reactiva, reduce el muestreo costoso en reposo y vuelve a
alta frecuencia tras actividad. Antes de finalizar, consume la última muestra;
al cancelar, evita trabajo pendiente. Usa un reloj inyectado en las políticas.

En Capturador se separan la máquina del gesto, la política temporal
(`platform/capture/windows/live/motion.rs`), la superficie del SO (`platform/capture/windows/live/surface.rs`)
y el algoritmo puro (`platform/capture/stitching.rs`), bajo `src`. En una
vista previa de vídeo, una gráfica o un monitor de procesos cambia el
productor; el contrato sigue siendo muestra, decisión y actualización.

## 4. Diseñar el ciclo de vida de los búferes

Dibuja qué datos coexisten al adquirir, transformar, codificar y publicar.
La suma de cachés en reposo no estima el pico.

| Situación | Elección | Prueba |
|---|---|---|
| El productor sobrescribe el frame siguiente | Préstamo ligado a la superficie; conservar solo datos nuevos | La salida sobrevive al siguiente frame |
| El último consumidor recibe un `Vec` | Moverlo y transformar en el sitio si el destino no pisa datos aún sin leer | Igualdad con la ruta prestada y transparencia real |
| Solo hacen falta metadatos o integridad | Lectura por bloques y checksum incremental | Corromper datos después de varios bloques |
| El resultado puede quedar obsoleto | Ticket de generación y guard de finalización | Entregar en orden inverso; simular error y pánico |

Ejemplos: `src/platform/capture/pixels.rs`, `src/history/entry.rs`,
`src/ui/capture_flow.rs`. Un tope de píxeles no incluye capacidad sobrante
del vector, estructuras auxiliares, GPU ni los búferes del códec.

## 5. Medir sin confundir el arnés con la aplicación

1. Ejecuta release con el mismo lockfile y datos. Llama a la función de la
   vista en vez de reimplementarla en el benchmark.
2. Genera fixtures en el padre. Lanza un hijo nuevo por caso para medir el
   máximo residente: `PeakWorkingSet64` no vuelve a cero al liberar un vector.
3. Alterna A/B y B/A. Registra tamaño, repeticiones, mediana, alcance y
   exclusiones. Un pico de proceso no es memoria privada ni VRAM.
4. Usa Rune headless para eventos, idiomas, geometría y accesibilidad. Añade
   una integración nativa con entrada inyectada y verifica el resultado
   píxel a píxel. Reserva foco, DPI mixto y dispositivos físicos para pruebas
   manuales.

En Capturador: `src/perf_bench.rs`, `docs/rendimiento-scroll.md` y
`docs/rendimiento-historial-galeria.md`. Repite la medición en cada aplicación:
el tamaño de lote, los plazos y las escalas no son constantes universales.

## 6. Compartir ejecución y decidir la política en cada módulo

En OpenCode Rune, el [cliente](https://github.com/anomalyco/opencode-rune/blob/baa090bc22d89193a3b77a82be671e945b55e133/crates/opencode-kit/src/client/worker.rs)
separa lecturas y escrituras en colas y el [resaltado](https://github.com/anomalyco/opencode-rune/blob/baa090bc22d89193a3b77a82be671e945b55e133/crates/opencode-code-view/src/highlight/worker.rs)
organiza su propio trabajo sobre Rune. Antes de diseñar un gestor universal,
decide qué debe pasar si llega una segunda petición:

- **Cada petición importa:** una cola serie por grupo de recursos conserva
  el orden. En `src/pin.rs` dos colas de Rune distribuyen las rutas por hash.
  La misma ruta siempre va a la misma cola. Las colisiones pueden serializar
  rutas distintas. El límite es de trabajos simultáneos, no de mensajes.
  Aísla los pánicos por trabajo: en esta versión de Rune, un pánico que
  escapa del manejador desconecta la cola. Nunca adquieras el bloqueo de la
  caché desde la vista para encolar si el worker lo necesita para publicar.
- **Solo interesa el estado actual:** guarda un indicador pendiente en el
  dueño del modelo, no una copia de la consulta por evento ni un global por
  hilo. Al liberar la operación, atiende primero su continuación (por ejemplo,
  copiar la captura); al quedar libre consulta los filtros actuales. Comprueba
  la vigencia del resultado antes de publicarlo. Ver `src/ui/history_panel.rs`.

### Sonda de hilos en Windows

`cargo test --release --locked pin_burst_threads -- --ignored --nocapture --test-threads=1`

En un proceso nuevo por versión, la prueba solicita 32 previsualizaciones
distintas de 640 × 400 con la publicación bloqueada. Cuenta los hilos del
proceso antes y durante la ráfaga, libera el bloqueo y comprueba los 32
resultados. Una ejecución local: 5 → 37 con el código de 9f5c23b y la misma
sonda añadida, 5 → 7 con 616fc5d. Es una prueba de concurrencia forzada:
no mide latencia, CPU en reposo ni el número habitual de ventanas abiertas.

## Botones de texto

Los colores salen de `Palette::look()` y los tonos de `vendor/rune-settings`
(`Look::toned`, `small` y `button`). Quien ya gestiona el foco y la pulsación,
como las filas de Ajustes, pinta con `Look::tone`.

| Tono | Uso en Capturador |
|---|---|
| `Primary` | La acción de la superficie: Capturar, Terminar, Cerrar en Ajustes |
| `Soft` | Cualquier otra acción, o la salida cuando es el único botón |
| `Quiet` | Cancelar y «Por qué», delante de la acción |
| `Destroy` | La pulsación que confirma algo irreversible |

- Un `Primary` como mucho por superficie, al final de su fila.
- `Destroy` responde a una pregunta, nunca la abre: «Restablecer» y «Descartar
  respaldo» son `Soft` hasta que piden confirmar.
- El relleno de `Destroy` es ámbar (`Palette::danger_solid`) porque el acento
  ya es rojo.
- Lo que está activado o no es un interruptor.
- Los botones de icono del panel, la galería, los avisos y las capturas fijadas
  no usan tonos.

`every_button_tone_keeps_its_label_legible` (`src/panel_theme.rs`) comprueba
4,5:1 en reposo, bajo el puntero y pulsado, en ambos temas.
