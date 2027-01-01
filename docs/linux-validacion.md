# Validación de Capturador en Linux

Linux es una plataforma soportada de Capturador 1.0.0. La [instalación por usuario](../README.es.md)
se probó en Arch Linux. Las [mediciones en el Pavilion](rendimiento-linux.md)
y las pruebas históricas de WSLg tienen un alcance distinto de la validación
interactiva de una versión.

Confirmado el 18 de diciembre de 2026: Capturador 1.0.0 se probó en Linux y
Windows. Las secciones de evidencia histórica y las plantillas de validación
se conservan para futuras versiones.

## Validación de la candidata

Antes de una estable, usa la misma revisión en los dos equipos físicos.
Registra la fecha, el commit o SHA-256, la distribución, el escritorio y la
sesión real en cada fila. Sustituye «pendiente» por «pasa» o «falla» con
evidencia de cada flujo. Conserva los resultados por versión.

| Equipo | Fecha y candidata | Entorno | Instalación y arranque | Captura y cancelación | Lote y guardado | Pegado externo | Evidencia |
|---|---|---|---|---|---|---|---|
| HP Pavilion 15 | Pendiente | Pendiente | Pendiente | Pendiente | Pendiente | Pendiente | — |
| Segundo equipo físico | Pendiente | Pendiente | Pendiente | Pendiente | Pendiente | Pendiente | — |

### Candidata 1.1.3 · 1 de enero de 2027

En GNOME sin bandeja el panel vuelve tras capturar, y volver a abrir la app
muestra el panel. En GNOME Wayland, Región usa la ventana guiada y conserva
el scroll manual.

| Equipo y sesión | Resultado |
|---|---|
| Windows 11 Pro, compilación 26300 | Pendiente. El cambio de panel solo aplica cuando no hay icono de bandeja visible. |
| Linux, equipos físicos | Pendiente. Solo la suite de CI. GNOME real sin validar. |

Publicación autorizada por el autor con esta evidencia.

### Candidata 1.1.2 · 31 de diciembre de 2026

La captura con scroll de ventanas HDR en Windows conserva los colores. En Linux
la unión de tramos no cambia de comportamiento.

| Equipo y sesión | Resultado |
|---|---|
| Windows 11 Pro, compilación 26300, monitor 4K con HDR a 240 nits | Pasa: suite completa, cuatro pruebas en el monitor real y seis capturas de un navegador con ratón simulado (en vivo y estirando una región; foto HDR arriba, abajo y lienzo HDR animado), con todas las filas en orden. Pendiente: instalador, vídeo HDR de plataformas y monitores mezclados. |
| Linux, equipos físicos | Pendiente. Solo la suite de CI. |

Publicación autorizada por el autor con esta evidencia.

### Candidata 1.1.1 · 31 de diciembre de 2026

Cambia el aspecto y el orden de los botones de Ajustes, del aviso de Impr Pant
y del control de captura con scroll. No toca la captura ni el guardado.

| Equipo y sesión | Resultado |
|---|---|
| Windows 11 Pro, compilación 26300 | Pasa: suite completa; Ajustes en ambos temas, confirmación de «Restablecer» y panel con aviso revisados en render headless. Pendiente: instalador y uso interactivo. |
| Linux, equipos físicos | Pendiente. Solo la suite de CI. |

Publicación autorizada por el autor con esta evidencia.

### Candidata 1.1.0 · 31 de diciembre de 2026

Cambia la captura de monitores HDR en Windows y añade el original HDR opcional.
En Linux solo cambia el tipo compartido `Region`, que allí nunca lleva HDR.

| Equipo y sesión | Resultado |
|---|---|
| Windows 11 Pro, compilación 26300, monitor 4K con HDR a 240 nits | Pasa: los 256 grises con error 0 en una ventana HDR y en otra GDI; región con arrastre real; PNG y `.jxr` escritos y guardados en pareja. Pendiente: instalador, vídeo o juego HDR reales y monitor girado. |
| Linux, equipos físicos | Pendiente. Solo la suite de CI. |

Publicación autorizada por el autor con esta evidencia.

### Candidata 1.0.7 · 27 de diciembre de 2026

[Compilación de `98f19c2`](https://github.com/javicordero/capturador/actions/runs/52085493819).

| Equipo y sesión | Instalación y arranque | Captura y cancelación | Lote y guardado | Pegado externo |
|---|---|---|---|---|
| ASUS · Windows 11 Pro, compilación 26300, sesión de consola | Pasa, instalador x64 | Pasa, Esc conserva el portapapeles | Pasa, dos PNG de 200 × 160 y 220 × 140, reabiertos en orden | Pasa, editor RichTextBox independiente |
| HP Pavilion 15 · Arch Linux, kernel 7.3.8-arch1-1, X11 virtual (Xvfb con Lavapipe) | Pasa, tarball instalado en un perfil temporal y lanzado desde su entrada de escritorio | Pasa, dos regiones y Esc conserva el portapapeles | Pasa, selector GTK, dos PNG de 200 × 160 y 220 × 140 verificados píxel a píxel | Pasa, Ctrl+V en una aplicación GTK independiente y comparación de píxeles |
| HP Pavilion 15 · Arch Linux, sesión física KDE Wayland bloqueada | Instalación del tarball verificada. Arranque del panel pendiente | Pendiente. El diagnóstico detectó ScreenCast y GStreamer. | Pendiente | Pendiente |

Se autorizó publicar con la evidencia de X11 virtual en el equipo Arch. La
validación interactiva en KDE Wayland queda pendiente. La regresión de
métricas en WSL (Python 3.10.22) verificó el SHA-256 de un binario de
2.097.162 bytes.

#### Pasos de validación

1. Instala el paquete en un perfil limpio y abre el panel desde el lanzador.
2. Captura una región reconocible y comprueba sus píxeles. Cancela otra selección y verifica que el lote no cambia.
3. Añade una segunda captura, guarda el lote y vuelve a abrir ambos archivos. Comprueba contenido y orden.
4. Pega la última imagen en otra aplicación y compara el resultado con la captura.

**Bloquean la estable** los pasos anteriores fallidos o pendientes en cualquiera
de los equipos y las regresiones graves en funciones con soporte anunciado.
La pérdida o corrupción de datos y los defectos críticos de seguridad bloquean
cualquier publicación. Una beta o RC puede completar la validación si indica
qué falta. Mantén los controles de publicación del proyecto.

**Cobertura adicional:** usa la sección 5 para ampliar las pruebas según el
entorno. La falta de pruebas en GNOME, Sway u otras sesiones experimentales
no bloquea la estable. Documenta los límites y comunica los fallos con la
plantilla de la sección 6.

### 1.0.0 · 18 de diciembre de 2026

[Compilación de `15d9fa1`](https://github.com/javicordero/capturador/actions/runs/50227817622):
1.113 pruebas Linux y 1.183 Windows superadas, 22 y 21 omitidas respectivamente.
Sin publicación. El `.deb` de esa ejecución incluye dependencias innecesarias.
Usar el reempaquetado con `4200543` o una compilación posterior verificada.

| Candidata | SHA-256 |
|---|---|
| Tarball Linux | `b410e07c6ea5edbf320828435c9ef548436f212d8996e4d4c79b8c91ea54b7e2` |
| Debian amd64 corregido | `b17383bcd15c8d99e39056c6f09a5e9cea0d9b1a3731d10f50a902ee5e23ba66` |
| Instalador Windows x64 | `768dfecb6c8f39bfe09843fdd844f56903c2f870a89f3a70fed0fa1f3695c591` |

Pruebas complementarias en el Pavilion con Arch Linux:

- **Pasa, X11 aislado (Xvfb):** instalación del tarball en HOME vacío,
  lanzamiento mediante `gio launch` del `.desktop`, captura de una región
  de 185 × 130 (`#33cccc`), cancelación con Esc y segunda captura de
  240 × 200 (`#ff8844`). Tras finalizar la sesión, el selector GTK permitió
  guardar el lote. Se decodificaron los dos PNG en orden y se compararon
  todos los píxeles. Un proceso GTK externo y `xclip` recibieron la segunda
  imagen con los mismos píxeles.
- **Pasa, KWin Wayland virtual:** dos arranques con título y búfer de
  ventana verificados por el protocolo. Prueba de portapapeles multiformato
  con `packaging/linux/test-clipboard.sh` superada por separado. En KDE
  Wayland del equipo, `--desktop-capabilities` detectó ventana, monitor y
  GStreamer. Quedan pendientes el permiso y la captura interactiva.
- **Pasa, estructura Debian:** `dpkg-deb -I` y `-x` sobre el paquete
  corregido; contenido de `/usr` idéntico al de CI. Requiere glibc 2.39.
  Instalación con APT en Debian/Ubuntu pendiente.
- **Windows:** SHA-256 idéntico al de Inno Setup en CI. Pendientes
  instalación, captura, scroll, cancelación, guardado, pegado, reinicio,
  actualización con datos previos y desinstalación en Windows 11, incluida
  la matriz M-06 de [Impr Pant](pruebas.md).
- **Actualizador:** prueba aislada de `mypc-platform` en `147a548` con
  clave efímera superada (reinicio, reversión e instalación al salir).
  Pendiente validar el canal real. Instalar la estable manualmente sobre
  esta candidata de igual versión.

Confirmado el 18 de diciembre de 2026: Capturador 1.0.0 se probó en Linux y
Windows, por lo que la validación de la candidata no bloquea el lanzamiento
de la estable. La matriz física es una plantilla para futuras versiones; antes
de etiquetar una revisión nueva, repetir el flujo sin publicación y comprobar
las dependencias del `.deb`.

### AppImage 1.0.0 · escritorio real (18 de diciembre de 2026)

Candidata construida desde `c622bca` con `packaging/linux/build-appimage.sh`
(artefacto local de validación, no el de distribución: ver glibc abajo).

| Campo | Valor |
|---|---|
| Fecha | 18 de diciembre de 2026 |
| Equipo | `arch-javi-cordero` (HP Pavilion 15) |
| Distribución | Arch Linux rolling, kernel `7.3.8-arch1-1`, glibc 2.44 |
| Escritorio y sesión | KDE Plasma, Wayland (KWin); `DISPLAY=:0`, `WAYLAND_DISPLAY=wayland-1` |
| FUSE | 2.9.9 (`/dev/fuse` presente); también probado `--appimage-extract-and-run` |
| Herramientas | `linuxdeploy` `1-alpha-20251107-1` (commit `cc7b864`, SHA-256 `c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d`) extraído; `appimagetool` continuous build 370 (commit `11d54c9`, SHA-256 `e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03`) |
| Artefacto local | `Capturador-1.0.0-x86_64.AppImage`, 28.187.128 bytes, SHA-256 `a2af259d8398b73d94851b5f4c12cc7c39a8b3c87cda8e5b1efddb7824f5cad9` |
| Suite | `cargo test --locked`: 1113 passed, 0 failed, 22 ignored |

**Pasa:**

- Build completo con el script (no solo `--appdir-only`): AppDir curado por
  `linuxdeploy` según `readelf -d`/`ldd` (12 librerías del binario + dependencias
  de plugins GStreamer; excluidas por blacklist `libc`, `libm`, `libgcc_s`,
  `libz`, `libpipewire-0.3`, `libdrm`), `AppRun -> usr/bin/capturador`,
  RUNPATH `$ORIGIN/../lib`.
- Plugins de scroll **empaquetados** en `usr/lib/gstreamer-1.0/`
  (`libgstpipewire.so`, `libgstvideoconvertscale.so` en Arch /
  `libgstvideoconvert.so` en Debian, `libgstcoreelements.so` para `fakesink`,
  `gst-plugin-scanner`): sin esto el AppImage no encontraba los plugins
  (`GStreamer: falta pipewiresrc, videoconvert`) pese a estar instalados.
- Arranque directo con FUSE y con `--appimage-extract-and-run`:
  `--desktop-capabilities` idéntico al binario suelto en ambos modos
  (`ScreenCast window/monitor=true`, cursor oculto/incrustado, `GStreamer: OK`).
- Smoke de panel (`CAPTURADOR_SHOT=panel`) en bus D-Bus aislado: proceso vivo
  al cumplirse el timeout (10–12 s), sin panic, con activación del portal
  `org.freedesktop.portal.Desktop` observada. Simulación exacta del paso de CI
  (script descargado del workflow) en verde.

**No probado vía AppImage (no validado):** captura interactiva (región/ventana/
monitor, portal y guardado), bandeja SNI, atajos globales ni scroll en vivo
(solo se verificó el descubrimiento de plugins vía `--desktop-capabilities`).
El bus aislado no tenía host de bandeja y la sesión real ya tenía una
instancia en curso. La baseline glibc del artefacto local (2.44) no es la de
distribución: la referencia portable es el build de CI en `ubuntu-24.04`
(glibc 2.39).

**Nota de build:** el `strip` empaquetado en `linuxdeploy` (binutils 2.35) no
entiende las secciones `.relr.dyn` de las librerías actuales de Arch y el build
fallaba; el `linuxdeploy` extraído se ejecutó con el `strip` del sistema
(2.47), igual que hace ahora el paso de CI. Primer run en GitHub pendiente del
push (sin push en esta tarea).


### 1.0.1 · 18 de diciembre de 2026 — AppImage en release

Candidata para el próximo tag `v1.0.1`: bump de versión sobre `79ffcda`
(`519300e` y esta documentación). Entre `v1.0.0` (`4b92c1a`) y `79ffcda`
no hay cambios en `src/`, `tests/`, `Cargo.toml` ni `vendor/` (verificado
con `git diff v1.0.0..79ffcda`): el código de la app no cambia; lo nuevo es
la distribución Linux (AppImage y sus arreglos de CI/empaquetado).

- **Suite:** `cargo test --locked` con el bump aplicado: 1113 passed,
  0 failed, 22 ignored en la reejecución completa (un primer fallo aislado
  en `pin::tests::zero_budget_releases_everything_but_the_pin_still_draws`
  pasó al repetir esa prueba sola y la suite completa).
- **AppImage local (Arch):** la validación de «AppImage 1.0.0 · escritorio
  real» cubre arranque FUSE y sin FUSE, `--desktop-capabilities` y smoke
  de panel. El usuario confirmó el 18 de diciembre de 2026 su prueba manual
  del AppImage local como OK: captura interactiva, bandeja y atajos
  funcionan.
- **Asset publicado:** lo genera `release.yml` en `ubuntu-24.04` desde el
  tag `v1.0.1` (no es el build local de Arch). Tras publicar, verificar el
  asset descargado contra `SHA256SUMS` y, como máximo en esta tarea,
  `--desktop-capabilities`. La re-prueba interactiva del AppImage
  publicado (build Ubuntu) queda pendiente para el usuario antes de
  anunciarlo o actualizar la web.
- **Actualización del AppImage:** no participa en el canal firmado
  `.bin`/`.update` de `vendor/rune-updater` (solo rutas gestionadas
  `~/.local/bin/capturador` o `~/.local/lib/capturador/`; desde el montaje
  del AppImage el updater queda inactivo). Se actualiza descargando el
  AppImage nuevo de la release y sustituyendo el archivo; ajustes e
  historial en `~/.local/share/Capturador` no viven en el AppImage y se
  conservan.

### 1.0.2 · 19 de diciembre de 2026 — Corrección del AppImage

Candidata para el próximo tag `v1.0.2`: corrección de empaquetado
(`a121636`) y bump de versión sobre `e41d6d1` (`093bae4` y esta
documentación). Entre `v1.0.1` (`e41d6d1`) y esta candidata no hay
cambios en `src/`, `tests/`, `Cargo.toml` (salvo la versión) ni
`vendor/`: el código de la app no cambia; solo cambia el `AppRun` del
AppImage.

- **Hallazgo en el asset publicado de 1.0.1:** en el host Arch,
  `--desktop-capabilities` del AppImage publicado (build Ubuntu 24.04)
  reporta `GStreamer: falta pipewiresrc, videoconvert`. Los plugins
  empaquetados cargan contra `/usr/lib/libgstbase-1.0.so.0` del sistema
  (`undefined symbol gst_vec_deque_free`) porque el `AppRun` de
  linuxdeploy es un symlink sin wrapper y el RUNPATH del plugin es
  `$ORIGIN` (`usr/lib/gstreamer-1.0`), que no contiene `libgstbase`.
  El AppImage local de Arch daba OK en el mismo host y el publicado
  también forzando `LD_LIBRARY_PATH`/`GST_PLUGIN_PATH` a su `usr/lib`.
- **Corrección (`a121636`):** `build-appimage.sh` sustituye el symlink
  `AppRun` por un wrapper que antepone `$APPDIR/usr/lib` a
  `LD_LIBRARY_PATH`, el directorio de plugins empaquetados a
  `GST_PLUGIN_PATH` y fija `GST_PLUGIN_SCANNER` al scanner empaquetado
  (conservando los valores previos del usuario detrás), y hace `exec` del
  binario real preservando argumentos y código de salida. Se instala tras
  linuxdeploy (que recrea el symlink) y también en `--appdir-only`. La
  lógica de descubrimiento de `gst-plugin-scanner` (layouts Arch y
  Ubuntu, `79ffcda`) no cambia.
- **Suite:** `cargo test --locked`: 1113 passed, 0 failed, 22 ignored,
  tanto antes de la corrección como con el bump a 1.0.2 aplicado.
- **Verificación local (Arch, antes de publicar):** rebuild del AppImage
  con `--skip-build` (linuxdeploy extraído de `79ffcda`-era y
  appimagetool vía `--appimage-extract-and-run`): `--desktop-capabilities`
  dice `GStreamer: OK` sin forzar el entorno, vía FUSE, con
  `--appimage-extract-and-run` y lanzando el `AppRun` del AppDir. Como
  control de la regresión, el contenido extraído del AppImage publicado
  de 1.0.1 (librerías Ubuntu) con el nuevo `AppRun` wrapper da
  `GStreamer: OK` en este host Arch, mientras que el symlink original
  sigue dando `falta pipewiresrc, videoconvert`.
- **Asset publicado:** lo genera `release.yml` en `ubuntu-24.04` desde
  el tag `v1.0.2`. Tras publicar, verificar el asset descargado contra
  `SHA256SUMS` y `--desktop-capabilities` en Arch sin forzar el entorno.
  La re-prueba interactiva del AppImage publicado (scroll incluido)
  queda pendiente para el usuario antes de anunciarlo o actualizar la
  web; no se lanzó ninguna GUI interactiva sobre su sesión.
- **Actualización del AppImage:** igual que en 1.0.1, no participa en el
  canal firmado `.bin`/`.update`: se descarga el AppImage nuevo de la
  release y se sustituye el archivo; ajustes e historial en
  `~/.local/share/Capturador` se conservan.

### 1.0.4 · 25 de diciembre de 2026 — Compatibilidad con Ubuntu 22.04

Publicada desde `main` en `7a0362b`, tag `v1.0.4`. El CI completo del PR
(`51686012096`) y el workflow de release (`51687701350`) quedaron en verde. Los
paquetes Linux se construyen en Ubuntu 22.04. Descargados los 9 assets y
verificado `SHA256SUMS`.

- **Cambio de empaquetado:** glibc mínima 2.35 (antes 2.39), dependencias X11
  declaradas en el `.deb` y `libxkbcommon-x11` de respaldo en el AppImage.
- **Suite en Ubuntu 22.04 (WSL2):** `cargo test --locked`: **1116 passed,
  0 failed, 22 ignored**, antes de los ajustes finales de empaquetado.
- **Compilación local previa, X11 (Xvfb) en Ubuntu 22.04:** el AppImage abre el
  panel con y sin `libxkbcommon-x11` en el sistema. El `.deb` se instala, abre
  el panel y se desinstala en un Ubuntu 22.04 limpio.
- **AppImage publicado, Arch en WSL2 con Xvfb:** abre el panel. Una compilación
  local previa también se mantuvo activa en Wayland (WSLg).
- **PipeWire:** los plugins GStreamer 1.20.3 y PipeWire 0.3.48 de Ubuntu 22.04
  recibieron 20 fotogramas correctos de PipeWire 1.6.12 en Arch, con un
  `gst-launch` equivalente a la canalización de la app.
- **Pendiente:** captura con scroll interactiva, permiso del portal, bandeja y
  atajos en un escritorio Wayland real.

### 1.0.3 · 21 de diciembre de 2026 — Inicio en segundo plano

Publicada desde `main` con los commits `4007a36`, `a5f968c` y
`1300764`, tag `v1.0.3`. El CI de `main` (`50705179582`) quedó en verde y el
workflow de release (`50705660032`) también: construyó en Ubuntu 24.04 y
`windows-latest`, firmó y publicó `v1.0.3` como Latest estable
(`2026-12-21T01:27:33Z`, 9 assets). Descargados los 9 assets de la release y
verificado `SHA256SUMS`; las firmas Ed25519 de ambos `.update` son válidas y
su tamaño/SHA-256 coinciden con los `.bin`. Las cuatro URLs de descarga
del README devuelven 200.

- **Cambio de producto:** el inicio automático (Run en Windows y autostart
  XDG en Linux) añade `--background`; el panel nace oculto y los atajos y la
  bandeja arrancan mediante `finish_startup` sin esperar un primer fotograma.
  Las entradas antiguas sin el argumento se migran sin cambiar su estado.
- **Suite local (Linux, Arch):** `cargo test --locked`: **1116 passed,
  0 failed, 22 ignored**.
- **Arranque en segundo plano en KWin Wayland aislado:** el proceso sigue
  vivo con hilos `rune-tray` y `rune-shortcuts-`, sin marca `ventana` ni
  ventana nativa del panel; el arranque manual sigue mostrando el panel.
- **Migración aislada en KWin Wayland:** con un `.desktop` temporal
  `Exec=<debug>/capturador` sin argumento, el binario nuevo lo reescribió a
  `Exec=<debug>/capturador --background` al arrancar con `--background` y
  siguió vivo.
- **Instalación Linux:** tarball `Capturador-1.0.3-x86_64.tar.gz`
  (SHA-256 `2859fca942cd1b06e90ce39255f18be3aba72842583de9bb29a8a7576b5149f5`)
  descargado de la release y verificado contra `SHA256SUMS`, instalado en
  `~/.local/bin/capturador` con `install.sh`; el binario instalado coincide
  con el `.bin` de la release (`5dbf06360ba6fe580fb605dbce70afb2a430f71476853e59fa46df9e33afd29b`).
  El AppImage 1.0.0 y su `.sha256` se borraron y su proceso se cerró; la
  entrada de menú apunta a `~/.local/bin/capturador`. El autostart se migró
  al arrancar a `Exec=/home/javi/.local/bin/capturador --background`.
  `~/.local/bin/capturador --rune-update check` responde `Current: 1.0.3`.
  En el escritorio real, `--background` deja el proceso vivo con hilos
  `rune-tray` y `rune-shortcuts-` y sin marcas de creación de ventana.
## 0. Validación ya hecha en WSL2 (2026-12-11)

En WSL2 real (Arch Linux, root, WSLg) sobre el `main` fusionado:

| Comprobación | Resultado |
|---|---|
| `cargo test --locked` | **907 passed, 0 failed, 0 ignored** |
| `bash packaging/linux/build-deb.sh` | `.deb` generado: `capturador_0.1.0-1_amd64.deb`, SHA-256 `639eaf78c1928a3f3ecd0e6e321c53c46dd04dfec65a939e1c377b8c7a02c4ae` |
| `dpkg -i --force-depends` + desinstalación | instalado y retirado (Arch no tiene `apt`; los avisos de dependencias son esperables) |
| Arranque X11 de WSLg (`WAYLAND_DISPLAY= capturador`) | el proceso arranca y se mantiene vivo; sin pánico |

Esto demuestra que el código compila, pasa sus pruebas y arranca en Linux real.
**No** demuestra la experiencia completa en un escritorio: bandeja, atajos,
captura interactiva, DPI y hardware siguen pendientes de la validación del
usuario (sección 7).

## 1. Evidencia inicial del port (2026-12-11)

| Área | Estado | Evidencia |
|---|---|---|
| Suite en Windows | Verificada | `cargo test --locked`: **971 passed, 0 failed, 3 ignored** (2026-12-11). |
| Suite en Linux (WSL2) | Verificada | `cargo test --locked` en WSL2 real (Arch): **907 passed, 0 failed, 0 ignored** (2026-12-11). La diferencia con Windows viene de los módulos Windows-only. |
| Arranque en Linux | Verificado en WSLg (X11) | El binario del `.deb` arranca y se mantiene vivo con `WAYLAND_DISPLAY=` en WSLg; la interacción real sigue pendiente. |
| Captura de pantalla en Linux | **X11 y portal Wayland en validación** | Captura X11 completa en `src/platform/capture/linux/x11.rs` (región con overlay propio, ventana EWMH, monitor RandR, principal y escritorio). En Wayland se usa Screenshot (§4.3). |
| Autoarranque XDG | **Implementado; sin validar** | El arranque Linux escribe/borra el `.desktop` en `~/.config/autostart` (XDG) con `Exec=<ruta> --background`: al iniciar sesión la app queda en la bandeja con el panel oculto. Sin probar en una sesión real. |
| Rutas de datos (preferencias, lote, historial) | **Integrado; sin validar** | Preferencias, lote, historial y selector de carpeta usan las rutas XDG (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`) en Linux. Sin probar en Linux real. |
| Panel, Ajustes, bandeja, diálogos, atajos, portapapeles, instancia única | Implementados sobre Rune en el backend Linux | Compilan y el binario arranca en WSLg (X11); la interacción (bandeja, atajos, portapapeles) **sigue sin validar**. |

Leyenda útil para el resto de la guía:

- **Probable hoy:** la UI y los servicios que ya existen por Rune (sección 4.1).
- **Captura X11:** implementada pero nunca probada en Linux real; si falla,
  es información útil, no una sorpresa (sección 4.2).
- **Wayland:** la app solicita la captura mediante el portal Screenshot
  (sección 4.3).

## 2. Requisitos

### 2.1 Toolchain

- **rustup con `stable`** y soporte de edición 2024. El repositorio fija
  `stable` en `rust-toolchain.toml`; el target nativo
  (`x86_64-unknown-linux-gnu` en un PC normal) ya es el de la máquina.
- **Git**: Rune se consume como dependencia Git; la primera compilación lo
  descarga del repositorio.
- Un compilador C (`cc`) y `make`: varias dependencias (por ejemplo `psm` y
  `blake3`) tienen build scripts en C. Sin él, el check cruzado se detiene en
  `psm` antes de llegar al crate.

```bash
rustup toolchain install stable
rustup default stable
rustup target add x86_64-unknown-linux-gnu   # normalmente ya instalado
rustc --version
cargo --version
git --version
```

### 2.2 Paquetes del sistema (Debian/Ubuntu)

```bash
sudo apt update
sudo apt install -y \
  build-essential pkg-config git \
  libxkbcommon-dev libwayland-dev libdbus-1-dev \
  libvulkan1 mesa-vulkan-drivers libfontconfig1-dev \
  xdg-desktop-portal xdg-desktop-portal-gtk zenity \
  xvfb dbus-x11
```

Qué es seguro y qué hay que ajustar:

| Paquete | Para qué | Confianza |
|---|---|---|
| `build-essential` | Compilador C y `make` para `psm`/`blake3`. | **Confirmado**: sin `cc` el check cruzado falla en `psm`. |
| `git` | Dependencia Git de Rune. | **Confirmado** (lo pide el README). |
| `libxkbcommon-dev`, `libwayland-dev` | Cabeceras para compilar; en runtime Rune carga `libxkbcommon.so.0` y `libwayland-client.so.0` con `dlopen`. | **Confirmado por CI de Rune** (los instala para sus pruebas). |
| `libvulkan1`, `mesa-vulkan-drivers` | Vulkan; lavapipe para render software/headless. | **Confirmado por CI de Rune**. |
| `xdg-desktop-portal` + backend | Screenshot (captura), FileChooser (guardado) y GlobalShortcuts (Wayland). | **Confirmado por el informe de Rune**. |
| `zenity` (o `kdialog`) | `MessageDialog` del sistema (avisos, error de instancia única). | **Confirmado por el informe de Rune**. |
| `libdbus-1-dev` | D-Bus de sesión para bandeja SNI, portal, tema. | **Probar y ajustar**: zbus es Rust puro; puede no ser necesaria para compilar, pero esta guía la instala por si un build script la pide. |
| `libfontconfig1-dev` | Fuentes del sistema. | **Probar y ajustar**: instálala si el enlace o un build script la pide. |
| `libxkbcommon-x11-0` | xkbcommon sobre X11 (útil con Xvfb). | **Probar y ajustar** (suele entrar como dependencia). |
| `xvfb` | Servidor X virtual para pruebas de ventana X11. | **Solo pruebas**. |
| `dbus-x11` | `dbus-launch` y utilidades X11 de D-Bus para pruebas aisladas (`dbus-run-session` viene con `dbus`). | **Solo pruebas**. |

En Wayland, GTK por sí solo no implementa Screenshot. Comprueba el backend
que corresponde a la sesión: `xdg-desktop-portal-kde` (Plasma),
`xdg-desktop-portal-gnome` (GNOME) o `xdg-desktop-portal-wlr` (Sway).
Los nombres de paquetes pueden variar. Comprueba la interfaz activa:

```bash
busctl --user introspect org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Screenshot
```

Para la integración completa hacen falta además D-Bus de sesión,
un host de bandeja StatusNotifier (KDE, waybar, XFCE, la mayoría de barras;
GNOME necesita una extensión) y, para overlays Wayland de pleno derecho, un
compositor con `zwlr_layer_shell_v1` (GNOME no lo trae).

### 2.3 Equivalencia Fedora/Arch (orientativa)

Los nombres cambian entre distribuciones y versiones; confírmalos con
`dnf search` / `pacman -Ss` antes de instalarlos. No están verificados en esta
máquina.

```bash
# Fedora (orientativo)
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config git \
  libxkbcommon-devel wayland-devel dbus-devel vulkan-loader mesa-vulkan-drivers \
  fontconfig-devel xdg-desktop-portal xdg-desktop-portal-gtk zenity \
  xorg-x11-server-Xvfb dbus-x11

# Arch (orientativo)
sudo pacman -S --needed base-devel pkgconf git libxkbcommon wayland dbus \
  vulkan-icd-loader mesa fontconfig xdg-desktop-portal xdg-desktop-portal-gtk \
  zenity xorg-server-xvfb
```

Para Vulkan en Arch el driver depende de la GPU (`vulkan-radeon`,
`vulkan-intel`, NVIDIA propietario…); lavapipe suele venir en un paquete
aparte de Mesa. Instala el ICD que corresponda a tu equipo.

### 2.4 Comprobar el entorno

```bash
echo "$XDG_SESSION_TYPE $XDG_CURRENT_DESKTOP $WAYLAND_DISPLAY $DISPLAY"
xrandr --query
xrandr --listmonitors        # si RandR está disponible
```

Si quieres comprobar Vulkan (opcional, paquete `vulkan-tools`):

```bash
vulkaninfo --summary
```

Sin Vulkan, Rune puede caer a su pintor de CPU para ventanas opacas, pero el
render headless de las pruebas puede fallar: instala `mesa-vulkan-drivers`.

## 3. Compilar y probar

### 3.1 Compilar

```bash
git clone https://github.com/javicordero/capturador.git
cd capturador
cargo build --locked
```

`--locked` usa el `Cargo.lock` del repositorio. La primera compilación descarga
Rune y sus dependencias; después funciona sin conexión. Para un binario
optimizado:

```bash
cargo build --release --locked
./target/release/capturador
```

### 3.2 Pruebas

```bash
cargo test --locked
cargo check --locked --tests
```

En una máquina sin pantalla (CI o servidor) o para aislar la sesión D-Bus:

```bash
dbus-run-session -- xvfb-run -a cargo test --locked
```

Qué se espera en Linux:

- **Corren las pruebas puras**: geometría de captura, píxeles, límites de
  memoria, rutas XDG, detección de sesión X11/Wayland, idioma desde el locale,
  nombres con hora local, capacidades declaradas de Linux y geometría de
  ventana redondeada.
- **Corren las pruebas de fachada con `mock`**: paridad del contrato de
  plataforma, backend de captura mock (error explícito, nunca cancelación),
  visibilidad de captura portable.
- **No compilan los módulos Windows-only**: la captura Win32
  (`capture/windows/*`, DIB, overlay, picker), la serialización Win32 del
  portapapeles, `panel_click_diag`, `panel_frame` y `printscreen_setup`.
- **El número de pruebas no será el de Windows** (971 passed, 3 ignored de
  974, Windows 2026-12-11; para el dato vigente ejecuta `cargo test --locked`):
  no compares cifras. En Linux real (WSL2, Arch) la referencia es **907
  passed, 0 failed, 0 ignored** (2026-12-11). Las 3 pruebas `#[ignore]` de
  Windows son sondas opt-in; en Linux la lista puede ser distinta.
- **Si una prueba necesita un servidor X real** y no está marcada
  `#[ignore]`, ejecútala bajo `xvfb-run` antes de darla por fallida.

### 3.3 Cómo interpretar un fallo

| Síntoma | Lectura probable |
|---|---|
| Falla al compilar en `psm`, `blake3` o similar, «failed to find tool cc» | Falta el compilador C (`build-essential`). |
| Falla al enlazar o al cargar `libxkbcommon.so.0` / `libwayland-client.so.0` | Faltan las librerías de runtime (instala los `-dev` correspondientes). |
| Falla una prueba pura (geometría, píxeles, rutas, sesión) | Es un fallo real del port: repórtalo. |
| Falla una prueba que abre una ventana o usa X11 | Prueba primero con `xvfb-run -a` y `dbus-run-session`; si sigue, es un fallo de integración. |
| Error de compilación en un módulo claramente Windows-only | Hueco del port de pruebas: repórtalo con el módulo y el `cfg` que falta. |
| Pánico al arrancar Rune (superficie, GPU, DPI) | Anota el adaptador (X11/Wayland, Vulkan/Mesa) y la salida con `RUST_BACKTRACE=1`. |

Para más detalle:

```bash
RUST_BACKTRACE=1 cargo test --locked <nombre_de_la_prueba> -- --nocapture
```

## 4. Ejecutar

### 4.1 X11: lo que ya se puede probar

```bash
cargo run --locked
```

En una sesión X11 (o XWayland). También puedes abrir una sola ventana para
aislar un problema:

```bash
CAPTURADOR_SHOT=panel cargo run --locked
CAPTURADOR_SHOT=settings cargo run --locked
CAPTURADOR_SHOT=gallery cargo run --locked
CAPTURADOR_SHOT=toast cargo run --locked
```

Qué debe verse (o intentarse), con el backend Linux actual:

- **Panel de Rune**: se abre el panel de Capturador, con sus tarjetas y textos.
- **Bandeja del sistema**: icono SNI si hay host de bandeja; el menú debe abrir
  panel, Ajustes, historial, iniciar/finalizar sesión y salir.
- **Ajustes**: ventana con los 4 apartados; tema claro/oscuro/sistema, idioma,
  atajos, retención e historial.
- **Tema**: sigue el tema del escritorio por Rune (GSettings/portal).
- **Portapapeles**: copiar el lote y pegar el PNG o los archivos en otra app.
- **Atajos**: en X11 se registran con Rune (grabs X11); en Wayland se piden
  automáticamente al portal `GlobalShortcuts` al arrancar. En KDE se refuerzan
  por D-Bus en KGlobalAccel si el portal aceptó el ID pero dejó la tecla
  vacía; el fallback `Ctrl+Alt+C` se registra solo si Impr Pant no queda
  verificado. Detalle en §4.4.
- **Instancia única**: una segunda ejecución debe mostrar «Capturador ya está
  abierto.» (o escribirlo en stderr si no hay `zenity`/`kdialog`).
- **Captura**: en X11 debe abrir el overlay y capturar los cinco modos; nunca
  debe fingir una captura. En Wayland se espera el portal Screenshot (sección 4.3).
- **Autoarranque XDG**: activar debe escribir un `.desktop` en
  `~/.config/autostart` con `Exec=<ruta> --background` y desactivar debe
  borrarlo. Al iniciar sesión debe quedar en segundo plano (bandeja y atajos
  vivos, sin mostrar el panel); abrir a mano sí muestra el panel. Una entrada
  anterior sin `--background` se actualiza al arrancar. Sin probar en una
  sesión real.

Nota sobre rutas: en Linux, preferencias, lote, historial y selector usan
`XDG_CONFIG_HOME`, `XDG_DATA_HOME` y `XDG_CACHE_HOME` (con sus valores por
defecto `~/.config`, `~/.local/share` y `~/.cache`). No hace falta definir
`LOCALAPPDATA`.

### 4.2 Captura X11: qué validar

La captura X11 está implementada pero no se ha probado en Linux real. Esto es
lo que hay que validar; sirve también para saber qué anotar en un informe:

- **Región**: overlay a pantalla completa del monitor bajo el puntero sobre una
  imagen congelada. Arrastra en cualquier dirección (se normaliza), mide
  `WxH px`, cancela con `Esc`, y un clic sin arrastre cancela (no genera una
  imagen 0×0). En X11 el root empieza en (0,0): a diferencia de Windows no hay
  origen negativo; un monitor a la izquierda del primario se compone dentro del
  root. Prueba monitores desplazados, huecos y DPI distintos.
- **Ventana**: selector EWMH con las ventanas visibles (sin las propias,
  ocultas, escritorio/dock/toolbar/menú/splash), nombre y rectángulo con
  `_NET_FRAME_EXTENTS`. Ojo: en X11 se lee el root, así que una ventana tapada
  por otra puede salir ocluida.
- **Monitor bajo el puntero**, **monitor principal** y **escritorio completo**:
  rectángulos de RandR; el escritorio es el root completo.
- **DPI**: el overlay se coloca en puntos lógicos y la captura es en píxeles
  físicos; la conversión usa `scale`. Prueba 100 %, 150 % y 175 %, y escala
  fraccional si tu entorno la permite.
- **Exclusión de ventanas propias**: no existe en Linux. El panel/HUD/aviso se
  ocultan antes de capturar y esperan al compositor; no hay garantía de que el
  overlay no salga. En Wayland no hay forma de filtrar ventanas.
- **Portapapeles tras capturar**: la selección X11 exige un dueño vivo; si
  cierras Capturador y no hay clipboard manager, el contenido se pierde.

### 4.3 Wayland: límites que debes esperar

En una sesión Wayland la app puede arrancar, pero el escritorio manda y varias
cosas están degradadas o no existen:

- **Captura por portal**: comprueba que el backend de tu escritorio ofrece
  `org.freedesktop.portal.Screenshot`. Región pide el selector interactivo;
  las opciones dependen del escritorio. Escritorio pide una captura completa.
  En ambos casos puede haber un diálogo de permisos. Si falta el portal se
  muestra el error. La aplicación conserva el archivo que proporciona el
  portal: puede estar en Imágenes y no ser temporal.
- **Sin lista de ventanas**: no se puede hacer el selector de ventana; el modo
  ventana debe dar un error honesto.
- **Sin exclusión de captura**: ni ventana normal ni overlay.
- **Monitor y Principal**: solicitan el selector interactivo. El portal no
  permite indicar una salida concreta ni garantiza un recorte.
- **Sin posicionamiento de toplevel**: el compositor coloca el panel y el HUD;
  los hints de panel se ignoran. Los overlays solo funcionan de pleno derecho
  con layer-shell (GNOME no lo trae; puede caer a XWayland o a un toplevel
  degradado). En GNOME Wayland, Región no abre el selector a pantalla
  completa (quedaba bajo la barra superior con la imagen congelada
  desplazada, issue #16): pide ScreenCast y abre la ventana guiada, que recorta
  y cose el scroll que hace el usuario a mano. Sin los plugins de PipeWire cae
  al selector interactivo del portal.
- **Atajos globales**: solo por el portal `GlobalShortcuts`, que puede pedir
  permiso y no garantiza tu combinación preferida. `PermissionDenied` no es lo
  mismo que `Conflict`.
- **Bandeja**: solo aparece si hay host SNI. Sin host visible (GNOME sin
  extensión) una captura no oculta el panel, y volver a lanzar la app abre el
  panel de la instancia viva en lugar de avisar de que ya está abierta.

Para probar solo el flujo de región ejecuta
`cargo test --locked portal_region -- --ignored` y acepta una selección.
La prueba comprueba los píxeles recibidos sin añadirlos al historial.

Validación del 2026-12-12: un portal de prueba en D-Bus aislado emitió
`Response` antes de devolver el identificador de solicitud. Se recibió y
decodificó el PNG con espacios en la ruta. Sin bus de sesión se obtuvo un
error explícito. En Plasma se registró la solicitud real, pero venció el
plazo de tres minutos sin confirmación. Falta validar la selección y el
guardado en Plasma, GNOME y Sway.

> **Diagnóstico previo (2026-12-12):** antes de la implementación,
> `src/platform/capture/linux/wayland.rs` devolvía un error fijo sin llamar al portal.
> Evidencia del entorno, plan de implementación, comandos para probar el portal
> y criterios de aceptación en
> [`swarm/reports/WAYLAND-01-portal-handoff.md`](swarm/reports/WAYLAND-01-portal-handoff.md).

### 4.4 Impr Pant y atajos globales en Linux

Impr Pant **no tiene un mecanismo propio de captura de bajo nivel** en Linux:
la tecla la gestiona el escritorio. `--setup-printscreen` en Linux solo imprime
un aviso; no toca ningún registro ni configuración.

Al arrancar, Capturador se identifica como `com.capturador.Capturador`
(`rune::set_app_id` antes de crear ventanas) y registra los cuatro atajos con
IDs estables (`capture`, `session-toggle`, `session-finish`, `save-batch`):

- **X11 nativo:** Rune usa grabs X11; un conflicto se devuelve como error y no
  se activa el fallback si el grab de Impr Pant devuelve `Ok`.
- **Wayland (portal `GlobalShortcuts`):** Rune pide `CreateSession` y
  `BindShortcuts` al portal del escritorio. La primera vez el escritorio puede
  mostrar un diálogo de consentimiento (KDE lo muestra por cada ID nuevo que
  Rune registra en serie); KDE guarda los atajos bajo el grupo del `app_id`
  (`~/.config/kglobalshortcutsrc`, `[com.capturador.Capturador]`) y el nombre
  visible `Capturador`. Para que `Registry.Register` acepte el `app_id`, el
  `.desktop` instalado debe ser localizable por `GDesktopAppInfo`; el tarball
  reescribe `Exec` a la ruta absoluta del prefijo en `install.sh` porque el
  `PATH` del servicio de portal no suele incluir `~/.local/bin` (el `.deb`
  instala en `/usr/bin`).
- **Refuerzo KDE 6.x:** el portal de KDE puede aceptar el ID de un atajo y
  dejar su columna activa en `none` (en este equipo ocurrió con `Print` y
  `Ctrl+Print`). Rune solo comprueba que el ID vuelva en la respuesta e ignora
  `trigger_description`, así que Capturador lee después el estado real en
  KGlobalAccel por D-Bus (`org.kde.kglobalaccel`) y, solo si el componente es
  de Capturador y la acción está vacía, activa la combinación con
  `setShortcut` (flags `SetPresent`). No escribe `kglobalshortcutsrc` a mano,
  no pisa claves activas personalizadas ni atajos de otros componentes, y si
  KGlobalAccel no está disponible o la combinación está ocupada lo registra y
  no rompe el arranque. La operación va en un hilo propio y es idempotente:
  si la acción ya tiene clave activa no se toca.
- **Fallback real:** mientras el atajo de captura sea Impr Pant desnudo y la
  sesión use el portal Wayland (no verificable por Rune), se registra además
  la alternativa persistida, por defecto `Ctrl+Alt+C` (y `Ctrl+Alt+X` si esa
  también falla). En X11 nativo no se añade si el grab devuelve `Ok`.
- **Estado honesto:** si el refuerzo KDE comprueba que una acción sigue sin
  tecla, la fila correspondiente pasa a «no registrado» con el motivo; en
  cualquier caso «registrado» nunca promete entrega física, que sigue sin
  verificarse hasta probar la tecla. Los textos de estado en Linux hablan del
  escritorio, no de Windows.

Límites y trabajo pendiente:

- El portal puede pedir consentimiento; Capturador no puede saltarlo. Si el
  usuario cambia un atajo de Capturador en Ajustes del escritorio, mientras
  tenga una clave activa Capturador no lo pisa; si la deja vacía a propósito,
  la siguiente comprobación puede volver a rellenarla.
- **Rune** no expone todavía el trigger real ni usa `ListShortcuts`; parsear
  `trigger_description` en `BindShortcuts` y exponer un estado de activación
  real queda pendiente en el repositorio de Rune. Capturador no modifica su
  checkout ni `vendor/desktop-*`.
- En GNOME, Sway u otros escritorios sin refuerzo KDE, el fallback
  `Ctrl+Alt+C` cubre la captura si Impr Pant no llega, pero los atajos basados
  en Print pueden quedar sin activar y el estado sigue siendo «entrega sin
  verificar».
- `Ctrl+Impr Pant` sigue siendo el defecto de sesión; en KDE el refuerzo
  KGlobalAccel intenta activarlo igual que Impr Pant.
- Validación manual del refuerzo KDE contra KGlobalAccel real (escribe y
  limpia acciones temporales; exige consentimiento explícito):
  `CAPTURADOR_ALLOW_KDE_KGLOBALACCEL_TEST=1 cargo test --locked manual_kde_reinforcement_roundtrip -- --ignored`.

## 5. Checklist manual (ordenado por riesgo)

Marca cada punto como **pasa**, **falla** o **pendiente**.

### 5.1 Arranque

- [ ] `cargo run --locked` en X11: el proceso arranca y algo se dibuja en
      menos de ~10 s. No debe quedarse colgado sin ventana.
- [ ] stderr limpio salvo avisos explicables (bandeja no disponible, portal
      ausente, etc.). Anota cualquier pánico.

### 5.2 Panel y foco

- [ ] El panel aparece en el área de trabajo del monitor activo.
- [ ] Se puede hacer clic en los botones; el teclado funciona tras el primer
      clic (los hints `WM_HINTS`/`_NET_WM_STATE` varían por WM).
- [ ] El panel no se lleva el foco al mostrarse si el escritorio lo permite.
- [ ] Ocultar con la X no cierra el proceso; «Salir» de la bandeja sí.

### 5.3 Captura de región (overlay)

- [ ] **Multi-monitor**: con 2+ monitores, arrastra en el monitor bajo el
      puntero y comprueba que el overlay cubre el monitor correcto y que la
      imagen devuelta corresponde a lo seleccionado.
- [ ] **Disposición desplazada**: monitor principal a la derecha/abajo y otro a
      la izquierda/arriba. En X11 no hay coordenadas negativas: verifica que la
      selección no se desplaza respecto al cursor.
- [ ] **DPI mixto**: monitores a 100 % y 150/175 %. La etiqueta `WxH px` y el
      recorte deben coincidir con el píxel físico seleccionado.
- [ ] Arrastre invertido (derecha→izquierda, abajo→arriba) y salida del borde:
      se normaliza y se recorta al escritorio.
- [ ] `Esc` cancela; clic sin arrastre cancela; no queda overlay huérfano.
- [ ] En Wayland: comprobar Región, cancelación sin añadir al lote, captura de
      escritorio, guardado y error explícito al pedir Ventana.

### 5.4 Captura de ventana (EWMH)

- [ ] Con terminal, navegador y una ventana maximizada: el selector lista las
      ventanas visibles con nombre y resaltado.
- [ ] No aparecen Capturador, el propio selector, ventanas ocultas,
      escritorio/dock/toolbar/menús.
- [ ] El recorte incluye el marco del WM (usa `_NET_FRAME_EXTENTS`) y no está
      desplazado.
- [ ] Ventana reparentada (marco del WM) y ventana tapada: anota la diferencia
      (en X11 se captura lo compuesto en el root, puede haber oclusión).
- [ ] `Esc` cancela sin capturar.

### 5.5 Portapapeles y pegado

- [ ] Captura una imagen, pégala en un editor (GIMP/Krita/Paint) y compara
      dimensiones y colores.
- [ ] Copia el lote y pégalo en un gestor de archivos: aparecen los PNG como
      archivos.
- [ ] Copia texto de otra app, pégalo en Capturador y viceversa.
- [ ] Cierra Capturador y pega de nuevo: si no hay clipboard manager, es
      esperable perder la selección X11. Anótalo.

### 5.6 Guardado y diálogos

- [ ] Guardar una captura abre el portal FileChooser (o el diálogo del
      escritorio) y escribe el PNG.
- [ ] Guardar el lote en una carpeta: un archivo por captura.
- [ ] Cancelar el diálogo no cambia el lote ni el portapapeles.
- [ ] Colisión de nombre: no se sobrescribe; se genera sufijo.
- [ ] El selector de carpeta lista `/`, `$HOME` y las unidades montadas
      existentes (`/mnt`, `/media`, `/run/media`).
- [ ] No trates `add_to_recent`, `allow_directories` o `filter_label` como
      fallos de Linux: el portal no implementa lo mismo que Windows.

### 5.7 Bandeja

- [ ] El icono aparece con un host SNI (KDE/waybar/XFCE; GNOME con extensión).
- [ ] El menú abre panel, Ajustes, historial, sesión y salir.
- [ ] Clic en el icono hace lo documentado (activar/abrir).
- [ ] Si reinicias la barra del escritorio, el icono vuelve o se informa.
- [ ] GNOME sin extensión de bandeja: tras capturar el panel vuelve, y volver
      a lanzar la app con el panel cerrado lo abre sin diálogo.
- [ ] GNOME Wayland: Región abre la ventana guiada, sin barra superior
      duplicada; recortar, bajar en la ventana original y Terminar cose el
      scroll.

### 5.8 Atajos

- [ ] Ajustes → Atajos: registrar un atajo libre y verlo como aceptado.
- [ ] Probar desde otra app: el atajo abre Capturador.
- [ ] Elegir una combinación ocupada: error `Conflict` claro.
- [ ] Probar `Ctrl+Alt+C` como alternativa; cuidado con AltGr (equivale a
      Ctrl+Alt).
- [ ] En Wayland: el portal puede pedir permiso; anota el diálogo y si el
      atajo elegido no coincide con el pedido.
- [ ] Impr Pant: el escritorio manda. Si no llega, Capturador registra
      `Ctrl+Alt+C`; no es un fallo de Capturador en Linux.
- [ ] En KDE Wayland: tras arrancar, comprobar en solo lectura
      `qdbus6 org.kde.kglobalaccel /component/com_capturador_Capturador ...`
      o `~/.config/kglobalshortcutsrc`: el grupo es
      `[com.capturador.Capturador]`, no aparece un grupo nuevo
      `[opencode-rune]`, y las 4 acciones principales (`capture`,
      `session-toggle`, `session-finish`, `save-batch`) más `capture-alternate`
      cuando corresponda tienen clave activa (no `none`) o el estado en
      Ajustes explica por qué no se activó.
- [ ] En KDE Wayland: personalizar un atajo de Capturador en Ajustes del
      sistema y reiniciar Capturador; el refuerzo KGlobalAccel no debe
      sobrescribir la tecla activa personalizada.
- [ ] En KDE Wayland: si el refuerzo no puede activar una tecla (por ejemplo
      ocupada por otra app), Ajustes → Atajos lo muestra como no registrado
      con motivo y `Ctrl+Alt+C` sigue disponible.

### 5.9 Ajustes

- [ ] Abrir Ajustes desde panel y bandeja.
- [ ] Recorrer los 4 apartados; cambiar tema, idioma, retención y atajos.
- [ ] Los valores se guardan en las rutas XDG y sobreviven a un reinicio de
      la app.
- [ ] El desplegable de opciones abre y cierra con ratón y teclado, y Escape
      cierra solo el popup.

### 5.10 Autoarranque

- [ ] Activar escribe un `.desktop` en `~/.config/autostart` con
      `Exec=<ruta> --background`; desactivar lo borra; un inicio de sesión
      nuevo deja Capturador en la bandeja sin mostrar el panel y un inicio
      manual sí lo muestra.
- [ ] Si el ajuste no está disponible o da error, anótalo: el backend existe
      pero no se ha validado en una sesión real.

### 5.11 Sesión

- [ ] Repetir el arranque en X11 y en Wayland: no debe haber pánico; en
      Wayland deben verse los límites de la sección 4.3, no fallos silenciosos.
- [ ] Segundo lanzamiento en la misma sesión: instancia única.
- [ ] Cambiar de sesión (X11→Wayland) tras cerrar: no quedan sockets ni
      bloqueos en `$XDG_RUNTIME_DIR`.

### 5.12 Cierre limpio

- [ ] «Salir» desde la bandeja termina el proceso (comprueba con `pgrep`).
- [ ] Los atajos globales quedan libres: otra app puede registrarlos después.
- [ ] El icono de bandeja desaparece.
- [ ] Si hay capturas temporales o trabajos en curso, se informa y no se
      corrompe nada.
- [ ] Volver a arrancar tras salir funciona (sin instancia fantasma).

## 6. Cómo reportar fallos

Copia esta plantilla, rellénala y pégala **en una sección nueva de
`docs/swarm/reports/LINUX-USER-VALIDATION.md`** o compártela en la
conversación. No incluyas capturas con datos personales.

```markdown
## [Título corto del fallo]

- Fecha:
- Commit: `git rev-parse --short HEAD`
- SO/distro: (`cat /etc/os-release`)
- Kernel: `uname -r`
- Sesión: X11 | Wayland
- Variables: `XDG_SESSION_TYPE` / `XDG_CURRENT_DESKTOP` / `DISPLAY` / `WAYLAND_DISPLAY`
- Compositor / WM y versión:
- Escala DPI: (por monitor si es mixta)
- `xrandr --query`:
- `rustc --version` / `cargo --version`:

### Qué hice
Comando exacto:

### Qué esperaba


### Qué pasó
(Salida completa. Adjunta el log.)

### Reproducible
Siempre / a veces / una vez.
```

Recoge el entorno y la salida con:

```bash
date
uname -a
cat /etc/os-release
echo "$XDG_SESSION_TYPE $XDG_CURRENT_DESKTOP $DISPLAY $WAYLAND_DISPLAY"
xrandr --query
rustc --version && cargo --version
git rev-parse --short HEAD
RUST_BACKTRACE=1 CAPTURADOR_DIAG=1 CAPTURADOR_DIAG_FILE="$PWD/diag.txt" \
  cargo run --locked 2>&1 | tee capturador.log
```

Sobre `CAPTURADOR_DIAG=1`: hoy la sonda de tiempos de captura es de Windows; en
Linux es un no-op y no molesta. Úsala igualmente: cuando la captura Linux la
implemente, el log ya estará listo. Si el fallo es de una prueba:

```bash
RUST_BACKTRACE=full cargo test --locked <nombre_de_la_prueba> -- --nocapture
```

Si el fallo es de bandeja o de foco, añade también:

```bash
# ¿Hay host StatusNotifier?
busctl --user list | grep -i -E 'StatusNotifier|dbusmenu' || true
# Ventanas visibles y WM
xprop -root _NET_SUPPORTING_WM_CHECK _NET_ACTIVE_WINDOW 2>/dev/null || true
```

## 7. Límites honestos

- **Verificado en Windows:** la suite completa (971 passed, 0 failed, 3
  ignored de 974, 2026-12-11), el build, el instalador y parte de la
  integración Win32. La guía de comprobaciones manuales de Windows se conserva
  para futuras versiones.
- **Verificado en Linux real (WSL2, Arch, WSLg):** compila, la suite pasa
  (**907 passed, 0 failed, 0 ignored**), el `.deb` se genera, se instala y se
  desinstala, y el binario arranca en X11 sin pánico. El type-check cruzado ya
  no es la única evidencia.
- **Pruebas que WSLg no acredita:**
  captura X11 (región, ventana, monitor, escritorio), overlay multi-monitor y
  DPI mixto, selector de ventanas, pegado entre apps, guardado por portal,
  bandeja, atajos globales, autoarranque XDG, tema del escritorio y comportamiento del hardware. WSLg no es un escritorio normal: no hay
  host de bandeja ni sesión de escritorio completa.

Si algo de esto funciona en tu máquina, también es información valiosa:
anota qué versión, qué escritorio y qué pasos seguiste.

## 8. Empaquetado e instalación

Los scripts de `packaging/linux/` generan artefactos para probar en tu máquina.
La release `v1.0.0` publica el `.deb` y el tarball Linux; el `.deb` también
se generó, instaló y desinstaló en WSL2 (Arch), y su binario arrancó en X11 bajo
WSLg. La estructura se valida además en Windows. Detalle de cada formato:
[packaging/linux/README.md](../packaging/linux/README.md).

### 8.1 Descargar el paquete Linux

La release [v1.0.0](https://github.com/javicordero/capturador/releases/tag/v1.0.0)
incluye `capturador_1.0.0-1_amd64.deb`, `Capturador-1.0.0-x86_64.tar.gz` y
`SHA256SUMS`. El artefacto `capturador-linux` del CI sigue disponible como
vía alternativa. Los instaladores no tienen firma Authenticode ni firma de
paquete; verifica siempre los hashes.

#### Vía artefactos de GitHub Actions

1. Abre <https://github.com/javicordero/capturador/actions>.
2. Entra en el run más reciente del workflow **CI** sobre `main` (un push a
   main, no un run de una PR).
3. Baja al final de la página del run, a la sección **Artifacts**.
4. Descarga el artefacto `capturador-linux`, que sube el job `linux-package`
   («Linux packaging (.deb and tarball)»). GitHub lo entrega como ZIP y
   **exige iniciar sesión** para descargar artefactos, incluso en un repo
   público.
5. Descomprime el ZIP. Contiene el `.deb`, el `.tar.gz` y el AppImage con sus
   `.sha256` (AppImage habilitado en CI el 18 de diciembre de 2026; el primer
   run en GitHub se produce con el siguiente push a `main`).
6. Elige el formato según tu distro (abajo) y, si quieres comprobar la
   integridad, verifica el hash junto al archivo:
   `sha256sum -c capturador_<version>-1_<arch>.deb.sha256`.

Los artefactos caducan y cada run sube los suyos: si el enlace ya no está,
prueba con el run más reciente.

#### Vía release

1. Abrir <https://github.com/javicordero/capturador/releases/tag/v1.0.0>.
2. Entrar en la release y bajar a **Assets**.
3. Descargar el archivo del formato elegido (`.deb` o `.tar.gz`) y `SHA256SUMS`.
4. Verificar antes de instalar:
   `sha256sum -c SHA256SUMS --ignore-missing`.
5. Instalar con las instrucciones del formato.

La `v0.1.0-rc1` solo trae el instalador de Windows. No des por hecha una
release futura: comprueba la página antes.

#### Qué formato elegir

| Distro | Formato | Instalación |
|---|---|---|
| Debian, Ubuntu, Mint, Pop!_OS | `.deb` | `sudo apt install ./capturador_<version>-1_<arch>.deb` |
| Cualquier distro | AppImage | `chmod +x Capturador-<version>-<arch>.AppImage` y ejecutarlo; FUSE es opcional |
| Cualquier distro (fallback) | tarball | `tar -xzf Capturador-<version>-<arch>.tar.gz`, `cd` a la carpeta y `./install.sh` |

- **`.deb`** (Debian/Ubuntu/Mint/Pop!_OS): mejor integración (menú, iconos,
  metainfo). `apt install ./archivo.deb` resuelve las dependencias; con
  `dpkg -i` haría falta `sudo apt -f install` después.
- **AppImage** (cualquier distro): un solo archivo, no instala nada. Si no hay
  FUSE (por ejemplo en Ubuntu 24.04 sin `libfuse2t64`), ejecútalo con
  `--appimage-extract-and-run`. El CI y la release lo generan desde el
  18 de diciembre de 2026; también puedes construirlo con
  `packaging/linux/build-appimage.sh`.
- **Tarball** (fallback): `install.sh` instala por usuario en
  `${PREFIX:-$HOME/.local}`, sin root; para desinstalar, borra lo que copió.

Los scripts para generar cada formato tú mismo están en las secciones
siguientes.

#### Advertencias honestas

- Los artefactos del CI se compilan en **Ubuntu 22.04** (glibc 2.35): en
  distros con una glibc más antigua el binario puede no arrancar.
- **No están firmados**: solo hay hashes `.sha256` junto a cada archivo, y un
  hash no prueba autoría.
- **Validación en Linux**: Capturador 1.0.0 se probó en Linux y Windows. La
  instalación por usuario desde el tarball se probó en Arch Linux y el `.deb`
  se instaló y arrancó en WSL2 (WSLg). El AppImage se validó en escritorio
  real Arch Linux/KDE Wayland el 18 de diciembre de 2026 (build, arranque con
  FUSE y sin FUSE, `--desktop-capabilities` y panel); la captura interactiva,
  la bandeja y los atajos vía AppImage quedan sin probar. Si algo falla, usa
  la plantilla de la sección 6.

### 8.2 Paquete Debian (.deb)

Desde la raíz del repositorio, en Linux:

```bash
# Compila target/release/capturador y genera el .deb
bash packaging/linux/build-deb.sh

# Si ya compilaste el binario release
bash packaging/linux/build-deb.sh --skip-build
```

El resultado queda en `packaging/linux/out/capturador_<version>-1_<arch>.deb`
junto a su `.sha256`.

Instalar:

```bash
sudo apt install ./packaging/linux/out/capturador_*.deb
```

Si `apt` no resuelve las dependencias del archivo local:

```bash
sudo dpkg -i packaging/linux/out/capturador_*.deb
sudo apt -f install
```

Desinstalar:

```bash
sudo apt remove capturador
```

### 8.3 AppImage

```bash
bash packaging/linux/build-appimage.sh
chmod +x packaging/linux/out/Capturador-<version>-<arch>.AppImage
./packaging/linux/out/Capturador-<version>-<arch>.AppImage
```

Necesita `linuxdeploy` y `appimagetool` en `PATH` (o `LINUXDEPLOY` /
`APPIMAGETOOL`). En Ubuntu 24.04 hace falta `libfuse2t64` o ejecutar con
`--appimage-extract-and-run`. Desinstalar es borrar el archivo. El script
empaqueta también los plugins GStreamer del pipeline de scroll
(`pipewiresrc`, `videoconvert`, `fakesink`) y su scanner; el `strip`
empaquetado en `linuxdeploy` puede quedarse corto ante secciones
`.relr.dyn` (observado en Arch), en cuyo caso extrae `linuxdeploy` y
sustituye su `strip` por el del sistema, como hace el CI. Detalle y
evidencia en la entrada «AppImage 1.0.0 · escritorio real» de este documento.

### 8.4 Tarball

```bash
bash packaging/linux/build-tarball.sh
tar -xzf packaging/linux/out/Capturador-<version>-<arch>.tar.gz
cd Capturador-<version>-<arch>
./install.sh
```

`install.sh` instala por usuario en `${PREFIX:-$HOME/.local}` (sin root):
copia el binario a `bin/` y el resto de `usr/` al prefijo. Para desinstalar,
borra `~/.local/bin/capturador` y lo que `install.sh` copió bajo el prefijo
(entrada de aplicaciones, iconos, metainfo y documentación).

### 8.5 Qué comprobar tras instalar

- [ ] El menú de aplicaciones muestra «Capturador» (búscalo por ese nombre).
- [ ] El icono aparece en el menú y en la ventana (hoy es provisional).
- [ ] Lanzar desde el menú abre el panel o Ajustes sin error.
- [ ] Una captura X11 funciona; en Wayland se recibe una imagen del portal.
- [ ] Atajos, bandeja y portapapeles responden.
- [ ] Preferencias, lote e historial se guardan en las rutas XDG.
- [ ] Desinstalar elimina la entrada del menú y el binario, sin restos.

### 8.6 Qué reportar si falla

Usa la plantilla de la sección 6 y añade:

- distro y versión (`cat /etc/os-release`), arquitectura y glibc
  (`ldd --version`);
- el comando de instalación y la salida completa de `apt`/`dpkg`;
- `dpkg -l capturador` y `dpkg -L capturador` (qué quedó instalado);
- `desktop-file-validate` sobre el `.desktop` instalado y `appstreamcli
  validate` sobre el metainfo, si están disponibles;
- si el binario no arranca: `ldd "$(command -v capturador)"` y la salida con
  `RUST_BACKTRACE=1`;
- AppImage: versión de FUSE y si funcionó `--appimage-extract-and-run`;
- tarball: el `PREFIX` usado y la salida de `install.sh`.

No subas capturas con datos personales.
