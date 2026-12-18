<h1 align="center">Capturador</h1>

<p align="center"><img src="docs/assets/capturador-header-light.png" alt="Capturador" width="88"></p>

<p align="center"><strong>Haz tres capturas. Pégalas de una vez.</strong></p>

<p align="center">Capturas de pantalla por lotes para Windows · Linux en pruebas · Proyecto #001 de <em>My PC, My Software</em></p>

<p align="center">
  <a href="docs/linux-validacion.md"><img alt="Linux · en pruebas" src="https://img.shields.io/badge/Linux-in_testing-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=linux&amp;logoColor=FF6868"></a>
  <a href="https://github.com/javicordero/capturador/releases/tag/v0.1.0-rc1"><img alt="Windows x64 · RC1" src="https://img.shields.io/badge/Windows_x64-RC1-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iI0ZGNjg2OCIgZD0iTTAgMy40NDlMOS43NSAyLjF2OS40NTFIMG0xMC45NDktOS42MDJMMjQgMHYxMS40SDEwLjk0OU0wIDEyLjZoOS43NXY5LjQ1MUwwIDIwLjY5OU0xMC45NDkgMTIuNkgyNFYyNGwtMTIuOS0xLjgwMSIvPjwvc3ZnPg%3D%3D"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=rust&amp;logoColor=FF6868"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=x&amp;logoColor=FF6868"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

<p align="center">
  <a href="#my-pc-my-software">El proyecto</a> · <a href="#instalar-con-ia">Instalar con IA</a> · <a href="#instalación-manual">Instalación manual</a>
  · <a href="#funciones-destacadas">Funciones destacadas</a> · <a href="#rendimiento">Rendimiento</a> · <a href="#atajos">Atajos</a>
</p>

![Panel oscuro con un atardecer, un velero y un cielo nocturno en el mismo lote](docs/capturas/actual/panel-lote-oscuro.png)

**Pruébalo en Windows:** pulsa `Ctrl+Impr Pant` y selecciona una región. Repite con otras dos y termina la sesión con `Ctrl+Mayús+Impr Pant`. Abre una carpeta vacía en el Explorador de archivos y pulsa `Ctrl+V`. Deberías ver tres archivos PNG.

## My PC, My Software

Instalé Arch Linux y KDE Plasma en un viejo HP Pavilion y paré justo antes de descargar los programas de siempre. ¿Y si me hacía mis propias herramientas con Rust y [Rune](https://github.com/anomalyco/rune)?

Ya había empezado Capturador. Se convirtió en el proyecto **#001** porque hasta para enseñarte el escritorio vacío necesitaba una captura.

![My PC, My Software: el portátil y las fichas de los siete proyectos, con el #001 Capturador destacado en rojo](docs/assets/desktop-es.png)

### ¿Cómo contaría en el diario por qué tarda tanto una compilación?

| Proyecto | Una entrada del diario, paso a paso |
| :--- | :--- |
| `#002` Cacharrito | Lanzo la compilación en la terminal. |
| `#004` Chivato | Miro qué procesos consumen CPU. |
| `#001` **[Capturador](#funciones-destacadas)** | **Capturo las dos ventanas y las combino en una imagen.** |
| `#003` Cajonera | Muevo el PNG a la carpeta del diario. |
| `#005` Papelillo | Escribo la explicación en Markdown. |
| `#000` My PC, My Software | Publico la entrada en español e inglés. |

## Instalar con IA

**Windows:** [descarga el instalador x64](https://github.com/javicordero/capturador/releases/tag/v0.1.0-rc1). **Linux:** copia este bloque en un agente con acceso a la terminal. La instalación por usuario se ha probado en Arch Linux.

```text
Instala Capturador para mi usuario de Linux desde el repositorio público
https://github.com/javicordero/capturador (main).
Comprueba los requisitos de docs/linux-validacion.md, incluido el
portal Screenshot en Wayland y las cabeceras de GStreamer 1.0 (docs/scroll-manual.md). Usa una copia limpia y no uses sudo.
Desde la raíz, detente si falla algún paso:
bash packaging/linux/build-tarball.sh
tar -xzf packaging/linux/out/Capturador-*.tar.gz
PREFIX="$HOME/.local" bash Capturador-*/install.sh
Comprueba el ejecutable y el lanzador:
test -x ~/.local/bin/capturador
test -f ~/.local/share/applications/com.capturador.Capturador.desktop
Dime cómo abrirlo o qué falta.
```

## Instalación manual

### Windows x64

[Descarga v0.1.0-rc1](https://github.com/javicordero/capturador/releases/tag/v0.1.0-rc1) y verifica la [suma SHA-256](docs/release-notes-0.1.0-rc1.md) antes de ejecutar el instalador sin firmar. Se instala para tu usuario sin permisos de administrador. Abre Capturador desde Inicio. Se prueba en Windows 11; Windows 10 sigue sin validar. Las imágenes y funciones de esta página corresponden a `main`, posterior a la RC1.

<details>
<summary>Compilar la última versión para Windows</summary>

Instala Git, [Rust](https://rustup.rs/) para `x86_64-pc-windows-msvc`, Visual Studio Build Tools con C++ y el SDK de Windows.

```powershell
git clone https://github.com/javicordero/capturador.git
cd capturador
cargo build --release --locked
.\target\release\capturador.exe
```

</details>

### Linux

Linux está en pruebas. Necesitas Git, Bash, [rustup](https://rustup.rs/), herramientas de compilación de C/C++, controladores Vulkan, [cabeceras de GStreamer](docs/scroll-manual.md) y las [dependencias del escritorio](docs/linux-validacion.md). Desde una copia nueva:

```bash
git clone https://github.com/javicordero/capturador.git
cd capturador
bash packaging/linux/build-tarball.sh
tar -xzf packaging/linux/out/Capturador-*.tar.gz
PREFIX="$HOME/.local" bash Capturador-*/install.sh
~/.local/bin/capturador
```

**X11** permite capturar directamente una región, ventana, monitor o escritorio. **Wayland** usa el portal Screenshot del escritorio. Elige Región para abrir su selector. Las opciones dependen del escritorio, que puede pedir permiso o conservar una copia. No hay selección directa de ventana. El escritorio gestiona `Impr Pant`.

## Funciones destacadas

![Panel claro con la fila de modos de captura desplegada](docs/capturas/actual/panel-modos-claro.png)

- **Captura un menú paso a paso.** Inicia una sesión y avanza sin parar a guardar. Un contador flotante te dice cuántas capturas llevas.
- **Pega el lote.** En Windows, pega todos los archivos en una carpeta o la última imagen en un editor. En Linux, Rune ofrece los archivos, las rutas y el último PNG (hasta 32 MiB) en una misma operación. Depende del backend y del destino.
- **Crea una sola ilustración.** Abre la galería desde el contador, ordena los pasos y combínalos en un PNG.
- **Ten una referencia a la vista.** Fija una captura sobre las demás ventanas mientras trabajas.
- **Recupera capturas.** Consulta el historial local, elige cuánto tiempo conservarlo o límpialo desde Ajustes.
- **Capturar (Linux).** En X11 nativo con XTEST, arrastra al borde inferior de la ventana o gira la rueda hacia abajo sin soltar el botón. Suelta para terminar. En Wayland, deja activa la página, comparte el monitor y permite controlar el teclado. Mantén el botón izquierdo pulsado en el borde inferior de la pantalla o gira la rueda hacia abajo durante el arrastre. El recuadro de selección sigue visible mientras la página se desplaza en directo: la aplicación envía pulsaciones de flecha abajo a la ventana activa hasta que sueltes. Mantén el foco en la página, fuera de campos de texto. `Esc` cancela durante la selección y clic derecho cancela. Si compartes una ventana o no hay control automático, desplaza manualmente tras soltar y pulsa **Terminar**. [Requisitos y límites](docs/scroll-manual.md).
- **Captura una página larga (Windows).** Elige **Modos → Scroll**, mantén pulsado el botón izquierdo sobre la ventana y baja despacio para que las vistas se solapen. Deja el puntero en el borde inferior para avanzar automáticamente. Suelta para terminar o pulsa `Esc` para cancelar. Los saltos grandes y la carga diferida pueden dejar huecos.

## Rendimiento

**Arch Linux · HP Pavilion 15 · Intel Core i7-1255U · 16 GB · NVMe**

| Operación | Mediana |
| :--- | ---: |
| Revisar 50 capturas 1080p con el historial en caché | **1,0 ms** |
| Importar un PNG 4K al historial, incluida la sincronización a disco | **4,4 ms** |
| Combinar ocho imágenes 1080p y codificar un PNG de 3840 × 4320 en memoria | **265,5 ms** |

[Cinco pasadas en release tras una de calentamiento](docs/rendimiento-linux.md) con imágenes sintéticas. Se excluyen la captura de pantalla y la interfaz. El PNG combinado no se escribió en disco.

**Windows 11 Pro · Ryzen 7 7800X3D · 32 GB**

| Operación | Mediana |
| :--- | ---: |
| Desde el inicio del proceso hasta el primer fotograma de Rune (5 arranques) | **27 ms** |
| Memoria residente tras 90 segundos en reposo (3 pasadas) | **102,5 MiB** |

[Compilación release de Windows con las herramientas de Rune](docs/swarm/reports/PERF-AFTER-3.md). El diagnóstico solo se activó para el arranque. Otras pruebas de Windows miden la [unión con desplazamiento](docs/rendimiento-scroll.md) y la [selección en la galería](docs/rendimiento-historial-galeria.md).

## Atajos

Valores por defecto en Windows:

| Acción | Atajo por defecto |
| --- | --- |
| Capturar una región (sustituir el lote) | `Impr Pant` |
| Iniciar una sesión o capturar y añadir | `Ctrl+Impr Pant` |
| Finalizar una sesión de captura | `Ctrl+Mayús+Impr Pant` |
| Guardar capturas globalmente | `Ctrl+Mayús+S` |
| Guardar desde el panel | `Ctrl+S` |
| Cancelar el selector | `Esc` |
| Atajo alternativo de captura | `Ctrl+Alt+C` (segunda reserva `Ctrl+Alt+X`) |

Los atajos se personalizan en **Ajustes → Atajos de teclado**. `Ctrl+S` está reservado para el panel y no puede asignarse como atajo global.

En Linux se registran automáticamente al arrancar: en X11 con grabs de Rune y en Wayland mediante el portal `GlobalShortcuts` del escritorio (puede pedir permiso). En KDE Plasma 6, Capturador refuerza por D-Bus en KGlobalAccel las entradas que el portal deje sin tecla activa (por ejemplo Impr Pant o Ctrl+Impr Pant), sin sobrescribir atajos personalizados; si el portal no puede garantizar Impr Pant, se registra además la alternativa `Ctrl+Alt+C` (`Ctrl+Alt+X` como reserva).

Si Windows retiene `Impr Pant` para Recortes, Capturador puede tomar la tecla con confirmación explícita. Guarda un respaldo del valor anterior y solo lo restaura si el ajuste sigue siendo el que escribió; el cambio es reversible. Si la tecla no está disponible, usa `Ctrl+Alt+C` (o `Ctrl+Alt+X` si esa combinación también está ocupada). Puede que Windows pida cerrar sesión y volver a entrar para aplicar el cambio.

## Privacidad y documentación

Las compilaciones con canal firmado pueden consultar GitHub y descargar versiones en segundo plano. En **Ajustes → General** puedes desactivar las comprobaciones o instalar al salir. La RC1 publicada y las compilaciones locales normales no buscan actualizaciones.

Capturador funciona sin conexión, sin cuentas ni telemetría. El historial y las preferencias se guardan en tu equipo. Los PNG temporales del portapapeles no se eliminan automáticamente.

[Ajustes](docs/ajustes.md) · [Capturas de demostración](docs/capturas/README.md) · [Pruebas](docs/pruebas.md) · [Instalador de Windows](docs/instalador.md) · [Paquetes Linux](packaging/linux/README.md) · [Arquitectura](docs/fase-1.md) · [Licencia MIT](LICENSE) · [Licencias de terceros](packaging/TERCEROS.txt)

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/">LinkedIn</a></p>
