# Scroll manual y portapapeles en Linux

El panel abre una ventana Rune compartida; la CLI `--scroll-capture` usa la misma vista con el panel oculto. El portal autoriza una fuente sin persistencia. El primer fotograma, anterior al selector, sirve de referencia. El selector conserva los píxeles exactos, incluso dimensiones impares. Al soltar una selección válida queda activa sin elegir un modo ni pulsar Empezar. Si falta el soporte antes de solicitar la fuente, se intenta la captura fija. Cancelar no abre otro selector. GStreamer entrega la muestra más reciente; el acumulador descarta duplicados y desplazamientos no verificables. El programa no inyecta eventos.

## Procesamiento de la región

El selector y el trabajador comparten el primer fotograma mediante `Pixels::from_rgba` y `with_rgba` (Rune a32440d). El trabajador reutiliza el recorte y los hashes. Si la región opaca no cambia, conserva también el aviso previo sin buscar otro solape. El periodo objetivo incluye el procesamiento: 30 Hz al avanzar, 60 Hz al añadir al menos 1/8 de la altura seleccionada y 50 ms entre consultas tras 300 ms sin avance. La frecuencia entregada depende de la fuente y del coste de cada fotograma.

Si falla el solape exacto, se buscan filas únicas en la última pantalla. Debe haber un desplazamiento dominante con al menos dos filas verificadas por tercio, un solape de al menos 24 filas y un tercio del contenido, y como máximo un 10 % de filas distintas. En el solape se conservan los píxeles anteriores. Los repintados grandes o ambiguos pueden requerir retroceder.

## Reproducción

- Arch: GStreamer, `gst-plugins-base`, `gst-plugin-pipewire`, `pipewire`, el portal y un backend ScreenCast. Comprobar `pkg-config --modversion gstreamer-1.0`, `gst-inspect-1.0 pipewiresrc` y `gst-inspect-1.0 videoconvert`.
- Debian/Ubuntu: añadir `libgstreamer1.0-dev` para compilar; `gstreamer1.0-plugins-base` y `gstreamer1.0-pipewire` para scroll. El portal GTK por sí solo no proporciona ScreenCast.
- `cargo test --locked ui::scroll` ejercita la vista y el recorte con solape conocido. `bash packaging/linux/test-clipboard.sh` usa KWin virtual y `wl-paste` en una sesión desechable.
- Sonda sintética: `cargo test --release --locked linux_scroll_probe -- --ignored --nocapture --test-threads=1`. Cuatro recortes de 1800 × 1000 sobre 1920 × 1080 tras preparar la primera imagen, en reposo y con avance de 120 filas por muestra. Descartar la primera pasada de cada caso. No mide el portal, la interfaz ni el PNG.
- En **Capturar** o con el atajo de región, cancelar el portal: la interfaz debe volver y conservarse el lote. Repetir, compartir una ventana de texto con líneas numeradas, seleccionar solo el texto y terminar sin desplazar. Comprobar el recorte original. Repetir y, al soltar, bajar despacio en la ventana original y terminar. Comprobar continuidad, altura y PNG. En monitor completo mover el control fuera del recorte. Con foco en el control, `Esc` cancela.
- Repetir con escala fraccionaria, desplazamiento rápido, una página con elementos animados y cambio de tamaño de la fuente. Confirmar que al perder solape se avisa y al cambiar dimensiones se interrumpe. Verificar que se cierra el indicador de compartir. En CLI, éxito imprime una ruta y no copia.
- Probar el mismo lote con Dolphin y un editor de imágenes; un PNG de más de 32 MiB supera el límite por formato de Rune, por lo que se conservan archivos y rutas. Comprobar por separado el comportamiento tras cerrar la aplicación.

## Límites

El avance es vertical hacia abajo y con coincidencia de filas. Si no hay solape, retrocede hasta recuperarlo; terminar guarda solo lo verificado. El límite de imagen acumulada es de 256 MiB. El selector expira a los tres minutos; la captura sin progreso, a los cinco. Un error aborta la captura. La sesión de escritorio puede restringir las fuentes o rechazar el cursor oculto. No se presupone que todo X11 disponga de portal.

Referencias de diseño: [WayScrollShot](https://github.com/jswysnemc/wayscrollshot/blob/ab15b8a44326b1c20252447ab6b656333d116649/src/capture.rs) separa región y proveedor; [Shotori](https://github.com/shotori-screenshot/shotori/blob/aa1fc73a547570cfe7404d2aff9172d70b9a6d60/src/platform/scroll_capture/session.rs) distingue inactividad y adquisición. Aquí se reutilizan el portal y el selector de Grabador, además del acumulador de Capturador.

Diagnóstico: `capturador --desktop-capabilities` consulta las fuentes y cursores que anuncia ScreenCast y verifica los complementos básicos de GStreamer. No abre la selección ni concede permisos. [desktop-platform](https://github.com/javicordero/desktop-platform) proporciona el selector y la detección.
