# Captura con desplazamiento en Linux

El panel y la CLI `--scroll-capture` seleccionan la misma ruta. El ancho lo fija la selección; crece la imagen de salida, no la geometría visible del escritorio. El selector usa las dimensiones exactas al soltar. El primer fotograma se guarda antes de abrirlo.

## Gestos

- **X11 nativo con XTEST**: arrastra hasta las últimas 24 filas de la ventana para bajar automáticamente o gira la rueda hacia abajo durante el arrastre. Al comenzar el desplazamiento desaparece el selector y queda fija la región. Se repone el primer giro que recibió el selector; los siguientes llegan directamente a la aplicación. En el borde se genera un giro cada 320 ms. Al soltar se toma una última muestra y se entrega lo cosido. Sin ninguno de los gestos se entrega la selección original.
- **Wayland con monitor y puntero autorizados**: la sesión conjunta RemoteDesktop + ScreenCast pide solo puntero y una fuente de monitor, sin persistencia. El selector aparece en un **overlay Rune a pantalla completa** sobre el monitor autorizado (capa layer-shell en KDE Plasma), con la imagen congelada del primer fotograma y el recuadro dibujado encima; no es una ventana de vista previa. Gira la rueda durante el arrastre o mantén el puntero en las últimas 24 filas de la imagen de origen. El contador ↓ indica los pasos solicitados (uno cada 320 ms en el borde, hasta 30 en total). La página se desplaza **después de soltar**, sin confirmar de nuevo. Sin pasos se guarda una captura fija. El portal no dirige la rueda a una ventana concreta durante el arrastre, por lo que primero se retira el overlay.
- **Sin control automático**: si no se concede RemoteDesktop, el portal no lo anuncia (p. ej. wlroots) o falla antes de pedir la fuente, se usa el flujo ScreenCast manual: selecciona en la ventana de vista previa (o en el selector del portal si ScreenCast no está disponible) y, tras soltar, desplaza la ventana original; pulsa **Terminar**. Mantén el control fuera del recorte. Una cancelación en el diálogo no abre otro selector.

En Wayland se descarta la muestra anterior y se espera hasta dos segundos a que reaparezca el recorte original (tolerancia del 1 % de los píxeles RGB). Si no reaparece, se interrumpe antes de mover el puntero. El centro del recorte se convierte a coordenadas lógicas relativas al nodo PipeWire autorizado con `NotifyPointerMotionAbsolute`. Cada `NotifyPointerAxisDiscrete` va seguido de muestreo durante 320 ms. Se para si no hay avance o se pierde el solape. No mover el puntero ni cambiar la ventana durante la secuencia.

Rune a32440d entrega la rueda durante el arrastre. El selector reclama la secuencia desde el principio y solo acumula pasos con recorte válido. Un giro físico con `ticks` puede llegar marcado como inercia después de otra secuencia. Se descarta la inercia sin pasos físicos. El borde usa `Tx::drag_repeat_after` sin modificar Rune ni el selector compartido.

## Procesamiento de la región

El selector y el trabajador comparten el primer fotograma mediante `Pixels::from_rgba` y `with_rgba` (Rune a32440d). El trabajador reutiliza el recorte y los hashes. Si la región opaca no cambia, conserva también el aviso previo sin buscar otro solape. El periodo objetivo incluye el procesamiento: 30 Hz al avanzar, 60 Hz al añadir al menos 1/8 de la altura seleccionada y 50 ms entre consultas tras 300 ms sin avance. La frecuencia entregada depende de la fuente y del coste de cada fotograma.

Si falla el solape exacto, se buscan filas únicas en la última pantalla. Debe haber un desplazamiento dominante con al menos dos filas verificadas por tercio, un solape de al menos 24 filas y un tercio del contenido, y como máximo un 10 % de filas distintas. En el solape se conservan los píxeles anteriores. Los repintados grandes o ambiguos pueden requerir retroceder.

## Reproducción

- Arch: GStreamer, `gst-plugins-base`, `gst-plugin-pipewire`, `pipewire`, el portal y un backend ScreenCast. Comprobar `pkg-config --modversion gstreamer-1.0`, `gst-inspect-1.0 pipewiresrc` y `gst-inspect-1.0 videoconvert`.
- Debian/Ubuntu: añadir `libgstreamer1.0-dev` para compilar; `gstreamer1.0-plugins-base` y `gstreamer1.0-pipewire` para scroll. El portal GTK por sí solo no proporciona ScreenCast.
- `cargo test --locked ui::scroll` ejercita la vista y el recorte con solape conocido. `bash packaging/linux/test-clipboard.sh` usa KWin virtual y `wl-paste` en una sesión desechable.
- Sonda sintética: `cargo test --release --locked linux_scroll_probe -- --ignored --nocapture --test-threads=1`. Cuatro recortes de 1800 × 1000 sobre 1920 × 1080 tras preparar la primera imagen, en reposo y con avance de 120 filas por muestra. Descartar la primera pasada de cada caso. No mide el portal, la interfaz ni el PNG.
- X11: en un servidor X desechable, `xvfb-run -a -s "-screen 0 1280x800x24" cargo test --locked scroll_edge_tests -- --ignored --nocapture --test-threads=1`. No usar la sesión personal: las sondas toman el puntero y el teclado. Verificado en Xvfb con filas únicas y 160 px de avance: rueda 150 × 130 → 150 × 290 y borde 200 × 210 → 200 × 370.
- Flujo de vídeo: `cargo test --locked portal_stream_discards -- --ignored --nocapture` requiere GStreamer con fdsrc y rawvideoparse. Comprueba con entrada sintética la salida del selector, posición, contenido exacto y parada al final. No abre un portal real.
- Prueba manual pendiente en KDE/GNOME: compartir un monitor con una página numerada al frente, conceder el puntero y comprobar que el selector es fullscreen sobre el monitor real (no una ventana pequeña). Encuadrar texto, girar dos pasos sin soltar, comprobar ↓ 2, soltar y verificar continuidad del PNG sin overlay. Repetir manteniendo el borde inferior, sin pasos, cancelando con Esc antes de soltar y cancelando el portal. Comprobar que el indicador de compartir se cierra. En X11 repetir ambos gestos con una aplicación real; sin RemoteDesktop comprobar el flujo manual.
- Repetir con escala fraccionaria, desplazamiento rápido, una página con elementos animados y cambio de tamaño de la fuente. Confirmar que al perder solape se avisa y al cambiar dimensiones se interrumpe. Verificar que se cierra el indicador de compartir. En CLI, éxito imprime una ruta y no copia.
- Probar el mismo lote con Dolphin y un editor de imágenes; un PNG de más de 32 MiB supera el límite por formato de Rune, por lo que se conservan archivos y rutas. Comprobar por separado el comportamiento tras cerrar la aplicación.

## Límites

Solo se amplía hacia abajo con solape verificable y un máximo de 256 MiB. El contenido dinámico puede impedir verificar la selección. La rueda actúa bajo el puntero: el centro de la selección en Wayland y la posición del ratón en X11 deben caer sobre contenido desplazable. En X11 también se termina al salir del borde en modo automático, alcanzar 180 s o agotar el límite sin progreso (12 ciclos de borde o 400 de rueda). En la ruta de portal el selector expira a los tres minutos y el modo manual sin progreso a los cinco.

Referencias de diseño: [WayScrollShot](https://github.com/jswysnemc/wayscrollshot/blob/ab15b8a44326b1c20252447ab6b656333d116649/src/capture.rs) separa región y proveedor; [Shotori](https://github.com/shotori-screenshot/shotori/blob/aa1fc73a547570cfe7404d2aff9172d70b9a6d60/src/platform/scroll_capture/session.rs) distingue inactividad y adquisición. Aquí se reutilizan el portal y el selector de Grabador, además del acumulador de Capturador.

Diagnóstico: `capturador --desktop-capabilities` consulta las fuentes y cursores que anuncia ScreenCast y verifica los complementos básicos de GStreamer. No abre la selección ni concede permisos. [desktop-platform](https://github.com/javicordero/desktop-platform) proporciona el selector y la detección.
