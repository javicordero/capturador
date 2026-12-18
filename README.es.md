<h1 align="center">Capturador</h1>

<p align="center"><img src="docs/assets/capturador-header-light.png" alt="Capturador" width="88"></p>

<p align="center"><strong>Haz tres capturas. Pégalas de una vez.</strong></p>

<p align="center">Capturas por lotes para Linux y Windows · Proyecto #001 de <em>My PC, My Software</em></p>

<p align="center">
  <a href="https://github.com/javicordero/capturador/releases/tag/v1.0.0"><img alt="Linux · 1.0.0" src="https://img.shields.io/badge/Linux-1.0.0-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=linux&amp;logoColor=FF6868"></a>
  <a href="https://github.com/javicordero/capturador/releases/tag/v1.0.0"><img alt="Windows x64 · 1.0.0" src="https://img.shields.io/badge/Windows_x64-1.0.0-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iI0ZGNjg2OCIgZD0iTTAgMy40NDlMOS43NSAyLjF2OS40NTFIMG0xMC45NDktOS42MDJMMjQgMHYxMS40SDEwLjk0OU0wIDEyLjZoOS43NXY5LjQ1MUwwIDIwLjY5OU0xMC45NDkgMTIuNkgyNFYyNGwtMTIuOS0xLjgwMSIvPjwvc3ZnPg%3D%3D"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=rust&amp;logoColor=FF6868"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=x&amp;logoColor=FF6868"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

<p align="center">
  <a href="#my-pc-my-software">El proyecto</a> · <a href="#instalar-con-ia">Instalar con IA</a> · <a href="#instalación-manual">Instalación manual</a>
  · <a href="#funciones-destacadas">Funciones destacadas</a> · <a href="#rendimiento">Rendimiento</a> · <a href="#atajos">Atajos</a>
</p>

## Descargar Capturador 1.0.0

Probado en Linux y Windows. Linux requiere glibc 2.39 o posterior.

| Plataforma | Descarga directa |
| --- | --- |
| Windows x64 | [Instalador (.exe)](https://github.com/javicordero/capturador/releases/download/v1.0.0/Capturador-1.0.0-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Paquete (.deb)](https://github.com/javicordero/capturador/releases/download/v1.0.0/capturador_1.0.0-1_amd64.deb) |
| Linux x86_64 | [Instalación por usuario (.tar.gz)](https://github.com/javicordero/capturador/releases/download/v1.0.0/Capturador-1.0.0-x86_64.tar.gz) |

[SHA256SUMS](https://github.com/javicordero/capturador/releases/download/v1.0.0/SHA256SUMS) · [Notas de la versión](https://github.com/javicordero/capturador/releases/tag/v1.0.0)

[![Capturador en acción: sesiones, scroll, combinación e historial local](https://raw.githubusercontent.com/javicordero/capturador/main/Capturador-001-es.webp)](https://raw.githubusercontent.com/javicordero/capturador/main/Capturador-001-es.mp4)

[Descargar el vídeo con sonido](https://raw.githubusercontent.com/javicordero/capturador/main/Capturador-001-es.mp4) · 1:50 · MP4 · 1080p60 · 28 MB

**Sesiones de captura**
Inicia una sesión de captura. Encadena capturas y trabaja con ellas como un lote. En Windows, pulsa `Ctrl+Impr Pant` por cada región y termina con `Ctrl+Mayús+Impr Pant`; en Linux, los atajos globales del escritorio pueden activar las mismas acciones. El contador flotante mantiene el lote a mano para revisar, seleccionar, reordenar, copiar o guardar todas las capturas juntas.

**Captura con desplazamiento**
Desplázate por una página larga y guárdala como una sola imagen. En **Región**, arrastra para seleccionar un área, sin soltar el botón izquierdo, gira la rueda en cualquier sentido o mantén el puntero en el borde superior o inferior. Ajusta el tamaño, cambia de dirección y suelta cuando tengas toda la página. En Wayland, mantén la página activa y comparte el monitor para el desplazamiento automático.

**Pega el lote entero**
Abre una carpeta vacía y pulsa `Ctrl+V` para pegar todas las capturas de la sesión como archivos PNG separados. En un editor de imágenes, el mismo atajo pega la última captura. También puedes arrastrar una captura o una selección directamente a una carpeta o aplicación.

**Fija referencias**
Mantén capturas sobre otras ventanas mientras trabajas. Muévelas con el ratón o las flechas y pulsa `Esc` para desfijarlas.

**Combina capturas**
Ordena las imágenes en la galería y expórtalas como una fila, una columna o una cuadrícula de dos columnas en un solo PNG. Los archivos originales quedan intactos.

**Captura cualquier superficie**
Elige una región, una ventana, el monitor bajo el puntero, el monitor principal o todo el escritorio. En Wayland, el portal del escritorio decide qué modos están disponibles.

**Guarda y comparte**
Guarda un PNG o envía todo el lote a una carpeta sin sobrescribir los archivos existentes. Copia una imagen o su ruta, ábrela en la aplicación predeterminada o muéstrala en el gestor de archivos.

**Historial local, privado por defecto**
Consulta capturas anteriores y limita el historial por antigüedad, cantidad o tamaño; revisa qué se eliminará antes de limpiarlo. Capturador funciona sin conexión, sin cuentas ni telemetría, y guarda el historial y las preferencias en tu equipo. Las compilaciones por usuario predeterminadas pueden buscar actualizaciones estables firmadas en GitHub; puedes gestionarlas o desactivarlas en **Ajustes → General**.

## My PC, My Software

Llevaba un tiempo con ganas de desarrollar algo, pero no se me ocurría nada… Entonces se me ocurrió: ¿por qué no todo?

Instalé un Arch Linux vacío y empecé a desarrollar cada aplicación que necesitaba. Capturador se convirtió en el proyecto **#001** porque hasta para enseñar un escritorio vacío necesitaba una captura.

[Descubre My PC, My Software →](https://mypcmysoftware.com/)

## Instalar con IA

Para compilar desde el código fuente en Linux, copia este bloque en un agente con acceso a la terminal. La instalación por usuario se ha probado en Arch Linux.

```text
Instala Capturador para mi usuario de Linux desde el repositorio público
https://github.com/javicordero/capturador (v1.0.0).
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

[Descarga v1.0.0 (.exe)](https://github.com/javicordero/capturador/releases/download/v1.0.0/Capturador-1.0.0-x64-setup.exe) y verifica la [suma SHA-256 y las notas de instalación](https://github.com/javicordero/capturador/releases/tag/v1.0.0) antes de ejecutar el instalador sin firmar. Se instala para tu usuario sin permisos de administrador. Abre Capturador desde Inicio. Se prueba en Windows 11; Windows 10 sigue sin validar.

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

Las compilaciones Linux apuntan a Ubuntu 24.04 o sistemas compatibles. Consulta [validación y requisitos de Linux](docs/linux-validacion.md).

Descarga los [artefactos Linux de v1.0.0](https://github.com/javicordero/capturador/releases/tag/v1.0.0) (compilados en Ubuntu 24.04, glibc 2.39 o posterior):

```bash
# Tarball por usuario, sin root:
tar -xzf Capturador-1.0.0-x86_64.tar.gz
PREFIX="$HOME/.local" bash Capturador-1.0.0-x86_64/install.sh
~/.local/bin/capturador

# O paquete Debian/Ubuntu:
sudo apt install ./capturador_1.0.0-1_amd64.deb
capturador
```

Para compilar desde el código necesitas Git, Bash, [rustup](https://rustup.rs/), herramientas de compilación de C/C++, controladores Vulkan, [cabeceras de GStreamer](docs/scroll-manual.md) y las [dependencias del escritorio](docs/linux-validacion.md). Desde una copia nueva:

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

- **Captura una sesión.** Haz varias capturas seguidas. Pulsa el contador flotante para revisar el lote y seleccionar las que quieras.
- **Captura una página larga.** En **Región**, arrastra para seleccionar un área. En Windows, sin soltar el botón izquierdo, gira la rueda en cualquier sentido o mantén el puntero en el borde superior o inferior. Arrastra para ajustar el tamaño y suelta para terminar. En Wayland, mantén la página activa y comparte el monitor para el desplazamiento automático. [Permisos y desplazamiento manual en Linux](docs/scroll-manual.md).
- **Arrastra o pega.** Arrastra un PNG o una selección a una carpeta o a un editor. Con `Ctrl+V` puedes pegar el lote en una carpeta o la última imagen en un editor. En Linux depende del escritorio y de la aplicación de destino.
- **Fija referencias.** Mantén capturas sobre otras ventanas, muévelas con el ratón o las flechas y pulsa `Esc` para desfijarlas.
- **Guarda y comparte.** Guarda un PNG o elige una carpeta para el lote. Se conservan los archivos existentes. Copia imágenes o rutas, abre una captura o muéstrala en el gestor de archivos.
- **Reordena y combina.** Ordena las capturas en la galería y exporta una fila, una columna o una cuadrícula de dos columnas en un solo PNG. Los originales quedan intactos.
- **Elige qué capturar.** Selecciona una región, una ventana, el monitor bajo el puntero, el principal o todo el escritorio. En Wayland, el portal determina los modos disponibles.
- **Recupera capturas anteriores.** Abre el historial local y fija límites por antigüedad, cantidad o espacio. Protege las copias recientes y revisa qué se eliminará antes de confirmar la limpieza.

## Rendimiento

Pruebas headless sintéticas en release: cinco pasadas tras una de calentamiento, sin captura de pantalla ni interfaz; el PNG combinado no se escribe en disco. Cada máquina usa hardware distinto; conviene comparar resultados dentro de cada plataforma, no entre ellas.

**Arch Linux · HP Pavilion 15 · Intel Core i7-1255U · 16 GB · NVMe**

| Operación | Mediana |
| :--- | ---: |
| Revisar 50 capturas 1080p con el historial en caché | **1,0 ms** |
| Importar un PNG 4K al historial, incluida la sincronización a disco | **5,8 ms** |
| Combinar ocho imágenes 1080p y codificar un PNG de 3840 × 4320 en memoria | **261,2 ms** |
| Vista previa de una captura 4K (pin) | **68,8 ms** |

[Tabla completa y método](docs/rendimiento-linux.md).

**Windows 11 Pro · sobremesa · Ryzen 7 7800X3D · 32 GB · NVMe**

| Operación | Mediana |
| :--- | ---: |
| Revisar 50 capturas 1080p con el historial en caché | **7,2 ms** |
| Importar un PNG 4K al historial, incluida la sincronización a disco | **12,7 ms** |
| Combinar ocho imágenes 1080p y codificar un PNG de 3840 × 4320 en memoria | **239,6 ms** |
| Vista previa de una captura 4K (pin) | **60,9 ms** |

[Tabla completa y método](docs/rendimiento-windows.md).

Mediciones históricas de la app en Windows: **27 ms** desde el inicio del proceso hasta el primer fotograma de Rune (5 arranques) y **102,5 MiB** residentes tras 90 segundos en reposo (3 pasadas); consulta [PERF-AFTER-3](docs/swarm/reports/PERF-AFTER-3.md). Otras pruebas cubren la [unión con desplazamiento](docs/rendimiento-scroll.md) y la [selección en la galería](docs/rendimiento-historial-galeria.md).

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

Las compilaciones con canal firmado pueden consultar GitHub y descargar versiones en segundo plano. En **Ajustes → General** puedes desactivar las comprobaciones o instalar al salir. Instala [v1.0.0](https://github.com/javicordero/capturador/releases/tag/v1.0.0) manualmente. Las compilaciones locales normales no buscan actualizaciones.

Capturador funciona sin conexión, sin cuentas ni telemetría. El historial y las preferencias se guardan en tu equipo. Los PNG temporales del portapapeles no se eliminan automáticamente.

[Ajustes](docs/ajustes.md) · [Capturas de demostración](docs/capturas/README.md) · [Pruebas](docs/pruebas.md) · [Instalador de Windows](docs/instalador.md) · [Paquetes Linux](packaging/linux/README.md) · [Arquitectura](docs/fase-1.md) · [Licencia MIT](LICENSE) · [Licencias de terceros](packaging/TERCEROS.txt)

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/">LinkedIn</a></p>
