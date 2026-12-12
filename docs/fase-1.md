# Especificación y arquitectura

## Fase 1

1. `Impr Pant` abre un selector rectangular sobre un escritorio congelado. Se oscurece el exterior y se muestra el tamaño en píxeles físicos. Al completar se produce un PNG sin reescalado. Se ocultan las ventanas propias antes de leer el escritorio y el selector se crea después. Escape descarta la selección; el foco anterior se intenta restaurar sin saltarse las políticas de Windows.
2. Fuera de sesión, `Impr Pant` sustituye el lote solo tras generar el PNG. `Ctrl+Impr Pant` añade en orden incluso sin lote anterior, se mantenga o se suelte Ctrl entre pulsaciones. No se usa un gancho global de teclado para este flujo.
3. `Ctrl+Mayús+Impr Pant` cambia la sesión. Al comenzar se crea un lote vacío sin tocar el portapapeles anterior. Al terminar se conserva el lote y la acción de detener no cambia el portapapeles. Durante la sesión cualquier captura solicitada añade al completarse; se puede pegar o guardar sin salir. El indicador Rune **«Sesión de capturas activa»** persiste arriba a la derecha del área útil del monitor de la ventana activa al iniciar (o del cursor si no hay uno), sin activarse ni seguir al cursor. Muestra el conteo, el atajo y el botón **Detener**. Se excluye de las capturas propias. `Ctrl+Impr Pant` en modo normal no abre este indicador.
4. Una publicación contiene la lista `CF_HDROP` Unicode de todos los PNG y, simultáneamente, `PNG`, `CF_DIBV5` y `CF_DIB` de la última captura. El destino decide qué lee. No se intercepta `Ctrl+V`. Una nueva captura completada intenta publicar; si cambió el número de secuencia del portapapeles desde la acción, se preserva el contenido nuevo. Recopiar sirve para reintentar o recuperar el lote después de copiar algo externo. Un fallo de publicación no borra el lote.
5. Guardar usa el diálogo de archivo o carpeta nativo según el número de elementos. Ante un conflicto, no altera el archivo que ya existe: crea un PNG con sufijo. Una escritura parcial de lote conserva los archivos que ya terminó e informa del resultado. Cancelar o guardar no cambia el portapapeles ni el lote.
6. La aplicación no tiene backend de red, cuentas ni telemetría propia. No requiere instalar servicios ni cambiar preferencias. Se mantiene disponible con el panel minimizado; no hay bandeja en Fase 1. Un mutex evita dos instancias por sesión interactiva.
7. El panel incluye el aviso de Impr Pant: cuando Windows retiene la tecla muestra **Arreglar Impr Pant** (pide confirmación, guarda el valor previo y cambia solo tu ajuste) y **Por qué** (abre Ajustes). En **Ajustes → Atajos de teclado**, las tarjetas **Atajo de captura** e **Impr Pant en Windows** muestran el estado, la entrega y el respaldo, y permiten tomar o restaurar con confirmación; el arranque no toma Impr Pant por su cuenta. El estado muestra lo que Windows aceptó registrar y qué registro falló; **Reintentar** repite la lectura fallida o la comprobación de entrega. Confirmar la entrega real requiere pulsar la tecla fuera del panel.

## División del código

| Módulo | Responsabilidad |
|---|---|
| `main` / `ui` / `view` | Inicialización, panel principal, indicador Rune, atajos globales de Rune, despachos de guardado y estado visible. |
| `capture` | Coordenadas físicas de escritorio, snapshot y selección nativa. |
| `platform` | Borde Win32 para mutex, DPI, ocultación temporal y ventana propietaria de una publicación. |
| `batch` | Estado sin depender de Win32/Rune, metadatos de capturas, PNG temporales y guardado sin reemplazo. |
| `clipboard` | Serialización de formatos y transferencia de memoria a Windows. |

No se conserva todo el lote como bitmaps. Durante la selección se usan dos DIB de escritorio (original y atenuado); se convierte a RGBA solo el recorte. Cada DIB tiene un máximo de 128 MiB calculado sobre el rectángulo virtual completo, incluidos sus huecos; las configuraciones que exceden el límite se rechazan antes de capturar. El lote guarda metadatos y rutas a PNG. El ID se ordena dentro de la ejecución y el nombre incluye un identificador de directorio de ejecución para evitar colisiones. Los temporales existen para `CF_HDROP` y no se borran automáticamente al limpiar, reemplazar o salir.

El estado y la UI se actualizan en Rune. La selección Win32 y el trabajo de PNG, portapapeles y disco no se ejecutan en el hilo de Rune. Los atajos durante una operación ocupada no abren una segunda selección. No hay temporizador continuo en espera.

## Cortes de fase

- **1 — Actual**: región → imagen y archivo → lote y múltiple → sesión → publicación múltiple → guardado y panel → aceptación manual.
- **2 — No iniciada**: miniaturas flotantes, selección, arrastrar/reordenar, copiar rutas y modos adicionales de captura.
- **3 — Parcial**: fijar y combinar imágenes (implementados; quedan validaciones manuales de transparencia y DPI).
- **4 — No iniciada**: historial persistente, plantillas y política de limpieza.
- **5 — En curso (parcial)**: configuración, atajos, localización, bandeja completa y distribución ya existen (Ajustes, atajos globales, catálogo ES/EN, bandeja y `packaging/` documentado); el instalador está compilado y la instalación/desinstalación silenciosas verificadas, pero faltan la instalación interactiva, la matriz M-06 de Impr Pant, la firma y el pulido.

### Decisión aprobada para el futuro instalador: Impr Pant

El instalador incluirá la casilla **«Usar Capturador como aplicación predeterminada para Impr Pant»**, marcada por defecto, visible antes de confirmar la instalación y desmarcable. La confirmación del usuario con la casilla visible autoriza el flujo para **su cuenta de Windows**. Si la desmarca, se omite ese paso y se conserva la configuración existente. No se pospone al primer arranque ni se vuelve a aplicar en arranques posteriores sin aprobación explícita del usuario.

La vía soportada es completar la configuración **dentro del flujo de instalación**: explicar el cambio, abrir Accesibilidad → Teclado, dejar que el usuario desactive la asignación a Recortes si está activa y comprobar físicamente `Impr Pant` con Capturador en ejecución y otra app enfocada antes de anunciar que quedó configurado. No anunciar éxito si el usuario omite la comprobación, existe un conflicto o la configuración está administrada. No se desinstala Recortes ni se altera `Win+Mayús+S`. Deshacer consiste en volver a activar el interruptor de Windows si se desea recuperar ese comportamiento. No se reescribirá en silencio: una actualización no sobrescribe el respaldo; el arranque de la app no toma Impr Pant sin aprobación explícita del usuario (si no la da, se usa el atajo alternativo); y al desinstalar se restaura el valor previo solo si el actual sigue siendo el escrito por Capturador, avisando y sin tocar nada si no coincide.

En Windows «predeterminada» describe este resultado práctico, no una asociación de aplicaciones del sistema. El atajo de Capturador solo funciona mientras el proceso está abierto en la sesión; una futura opción de inicio de sesión sería una decisión separada. No hay un instalador en esta fase y esta decisión no implementa ni adelanta Fase 5. Véase [evidencia y alternativas](investigacion.md#impr-pant-al-instalar-en-windows-11).

El usuario autorizó explícitamente Fases 2–5 sin otra confirmación entre fases. Ver [plan y defectos conocidos](plan.md); los puntos manuales anteriores que no se hayan ejecutado siguen pendientes.
