<div align="center">

<!-- El glifo oficial no se recolorea: la cabecera usa el mismo PNG sin placa en ambos temas. -->
<h1><img src="docs/assets/capturador-header-light.png" alt="Icono de Capturador" width="64" align="middle"> Capturador</h1>

<p><strong>Captura más. Guarda cuando quieras.</strong></p>

<p>Una aplicación de capturas de pantalla diseñada para ser multiplataforma, desarrollada con Rust y <a href="https://github.com/anomalyco/rune">Rune</a>.</p>

<p>
  <a href="https://www.rust-lang.org/"><img alt="Rust: edición 2024" src="https://img.shields.io/badge/rust-edition%202024-242424?style=flat-square&labelColor=161616"></a>
  <a href="https://github.com/anomalyco/rune"><img alt="UI: Rune" src="https://img.shields.io/badge/ui-Rune-242424?style=flat-square&labelColor=161616"></a>
  <a href="Cargo.toml"><img alt="Versión 0.1.0" src="https://img.shields.io/badge/version-0.1.0-242424?style=flat-square&labelColor=161616"></a>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/X-@javicordero__dev-000000?style=flat-square&logo=x&logoColor=white"></a>
</p>

<p><a href="README.md">English</a> · <a href="README.es.md">Español</a></p>

</div>

Hacer una captura de pantalla es fácil. Trabajar con varias a la vez debería ser igual de sencillo.

Capturador nace de una idea sencilla: hacer todas las capturas que necesites, organizarlas en un mismo lote y copiarlas, combinarlas o guardarlas cuando quieras.

Sin cuentas. Sin telemetría. Sin nube. Todo se queda en tu ordenador.

## Capturas

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/capturas/actual/panel-lote-oscuro.png">
    <img src="docs/capturas/actual/panel-lote-claro.png" alt="Panel de Capturador con un lote de tres capturas" width="572">
  </picture><br>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/capturas/actual/panel-modos-oscuro.png">
    <img src="docs/capturas/actual/panel-modos-claro.png" alt="Panel de Capturador con la fila de modos de captura desplegada" width="572">
  </picture>
</p>

Renders deterministas del panel actual en modo demo (temas claro y oscuro, datos sintéticos) a 2x; [docs/capturas/README.md](docs/capturas/README.md) explica cómo regenerarlas.

## Paleta

El panel trae sus propias paletas clara y oscura (`src/panel_theme.rs`); la oscura no es una inversión de la clara. Los colores con alfa usan `#RRGGBBAA`:

| Token | Oscuro | Claro |
| --- | --- | --- |
| Fondo de ventana | `#11131A` | `#FCFBF8` |
| Superficie | `#1E222C` | `#F7F6F2` |
| Tarjeta | `#242832` | `#FAF9F5` |
| Superficie (hover) | `#272C38` | `#EFEEEA` |
| Superficie (activa) | `#323847` | `#E5E4E0` |
| Borde | `#4E566896` | `#CDCBC5AA` |
| Borde (énfasis) | `#687288D2` | `#B0ADA6` |
| Texto | `#ECEEF4` | `#1A1B20` |
| Texto (secundario) | `#AAB2C0` | `#545863` |
| Texto (terciario) | `#939BAC` | `#686C76` |
| Acento | `#FF6868` | `#BE2035` |
| Acento (hover) | `#FF8480` | `#A41429` |
| Texto sobre acento | `#240C10` | `#FFFFFF` |
| Peligro | `#FFB152` | `#934500` |
| Éxito | `#56CA7E` | `#157A3E` |
| Anillo de foco | `#FF8480D2` | `#BE2035EB` |
| Foco / selección | `#73353B` | `#EFE4E1` |
| Velo modal | `#06080C96` | `#14161C78` |

El tema sigue al sistema por defecto y puede forzarse a claro u oscuro en Ajustes. El conjunto completo de tokens (incluido el tinte translúcido de la ventana) está en `src/panel_theme.rs`.

## Características

**Captura**
- Modos de captura: región, ventana, monitor bajo el puntero, monitor principal y escritorio completo (todos los monitores). [Scroll (Windows)](README.md#scrolling-captures-windows).
- Sesiones de captura: las capturas se acumulan en un mismo lote hasta finalizar la sesión.

**Lote**
- Seleccionar y reordenar capturas, combinarlas en una sola imagen y guardar varias a la vez.
- Portapapeles del lote: copiar todo el lote como archivos (la última captura también como imagen) o arrastrar capturas a aplicaciones compatibles.
- Fijar capturas en ventanas siempre visibles.
- Historial local: retención, vista previa y limpieza en Ajustes.

**Interfaz**
- Atajos de teclado configurables.
- Tema claro, oscuro o del sistema.
- Bandeja del sistema.
- Interfaz en inglés y español.

## Sesiones de captura

Haz una captura, sigue trabajando, haz otra y guárdalo todo al terminar. Un indicador flotante muestra cuántas capturas tiene la sesión. Después puedes reordenarlas, combinarlas, copiarlas o guardarlas por separado o en grupo.

## Instalación

Capturador está en desarrollo activo. Hay una pre-release disponible: [v0.1.0-rc1 en GitHub Releases](https://github.com/javicordero/capturador/releases/tag/v0.1.0-rc1). Es una release candidate preliminar para Windows x64, pensada para probar el instalador y la aplicación, no una versión estable. El instalador de Windows no está firmado, así que SmartScreen (y algunas herramientas antivirus) pueden avisar; verifica el checksum SHA-256 publicado antes de ejecutarlo.

También puedes compilarlo desde el código:

### Requisitos

- Windows 10 u 11, 64 bits. El objetivo validado es Windows 11 de escritorio; Windows 10 aún no se ha validado.
- [Rust](https://rustup.rs/) con soporte para la edición 2024, para el objetivo `x86_64-pc-windows-msvc`.
- Visual Studio Build Tools con la carga de trabajo de C++ y el Windows SDK.
- Git (Rune se consume como dependencia Git).

### Compilar desde el código

```powershell
git clone https://github.com/javicordero/capturador.git
cd capturador
cargo run --locked
```

Para un binario optimizado:

```powershell
cargo build --release --locked
.\target\release\capturador.exe
```

Una vez compilado, Capturador funciona completamente sin conexión.

Los requisitos de compilación en Linux y los scripts de empaquetado (todavía no se publica ningún paquete Linux) están en [Compilar y ejecutar en Linux](#compilar-y-ejecutar-en-linux).

## Compatibilidad de plataformas

La interfaz está hecha con Rune. La captura y la integración con el escritorio se implementan por plataforma. Windows es la única plataforma soportada hoy; Linux está implementado pero aún en validación, y macOS no está soportado. En macOS el binario todavía no abre interfaz. Linux usa captura nativa en X11 o el portal de capturas en Wayland.

| Plataforma | Estado | Notas |
| --- | --- | --- |
| Windows 10/11 (x64) | Implementado; validado parcialmente | Compilado y probado en Windows 11 (la suite completa se ejecuta en CI; ver `docs/pruebas.md`). Quedan pendientes las comprobaciones manuales y Windows 10. |
| Linux | En validación | Backend Linux integrado: rutas XDG, servicios de escritorio, portapapeles y captura X11 (región, ventana, monitor, principal y escritorio); captura Wayland por el portal Screenshot. Hay scripts de empaquetado; no se publica ningún paquete Linux. |
| macOS | No soportado | El backend sigue siendo un stub: el binario solo avisa de que se requiere Windows y no abre interfaz. |

## Compilar y ejecutar en Linux

Linux está implementado pero aún en validación; Windows sigue siendo la única plataforma soportada, y macOS no está soportado. En Debian/Ubuntu:

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
  libdbus-1-dev libvulkan1 mesa-vulkan-drivers libfontconfig1-dev \
  xdg-desktop-portal xdg-desktop-portal-gtk zenity xvfb dbus-x11
```

En Wayland comprueba también el backend de tu escritorio: `xdg-desktop-portal-gnome` (GNOME), `xdg-desktop-portal-kde` (Plasma) o `xdg-desktop-portal-wlr` (Sway). El backend GTK por sí solo no ofrece Screenshot. Comprueba la sesión activa con:

```bash
busctl --user introspect org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Screenshot
```

Después compila y ejecuta:

```bash
cargo build --locked
cargo test --locked
cargo run --locked
```

El backend Linux está integrado: la captura X11 cubre región, ventana, monitor bajo el puntero, monitor principal y escritorio completo. Impr Pant lo gestiona el escritorio.

En Wayland, instala `xdg-desktop-portal` y un backend que ofrezca Screenshot para tu escritorio. Región, Monitor y Principal solicitan el selector interactivo del escritorio; las opciones dependen del compositor. Escritorio solicita una captura completa y puede pedir permiso. No hay selección directa de ventana. El portal puede conservar su propia copia de la imagen.

### Empaquetado (no publicado)

`packaging/linux/` contiene scripts para generar artefactos Linux de validación. Solo se han comprobado estructuralmente en Windows: ningún paquete real se ha generado ni instalado en Linux, y no se publica nada.

Para descargar e instalar un artefacto Linux ya compilado (hoy solo el del CI de GitHub Actions; assets de release cuando existan), consulta «Descargar el paquete Linux» en la [guía de validación en Linux](docs/linux-validacion.md#81-descargar-el-paquete-linux).

- **Paquete Debian:** `bash packaging/linux/build-deb.sh` escribe `packaging/linux/out/capturador_<version>-1_<arch>.deb` (añade `--skip-build` para reutilizar `target/release/capturador`). Se instalaría con `sudo apt install ./packaging/linux/out/capturador_*.deb`, o con `sudo dpkg -i` seguido de `sudo apt -f install` para resolver dependencias; se desinstala con `sudo apt remove capturador`.
- **AppImage:** `bash packaging/linux/build-appimage.sh` necesita `linuxdeploy` y `appimagetool`; ejecuta el resultado tras `chmod +x packaging/linux/out/Capturador-<version>-<arch>.AppImage`.
- **Tarball:** `bash packaging/linux/build-tarball.sh`; extráelo y ejecuta `./install.sh` para una instalación por usuario en `~/.local` (`PREFIX` cambia la ubicación).

Los requisitos completos, lo que se espera de las pruebas y el checklist manual están en [docs/linux-validacion.md](docs/linux-validacion.md); los detalles de empaquetado, en [packaging/linux/README.md](packaging/linux/README.md).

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

Si Windows retiene `Impr Pant` para Recortes, Capturador puede tomar la tecla con confirmación explícita. Guarda un respaldo del valor anterior y solo lo restaura si el ajuste sigue siendo el que escribió; el cambio es reversible. Si la tecla no está disponible, usa `Ctrl+Alt+C` (o `Ctrl+Alt+X` si esa combinación también está ocupada). Puede que Windows pida cerrar sesión y volver a entrar para aplicar el cambio.

## Hecho con Rune

Capturador combina Rust con [Rune](https://github.com/anomalyco/rune), el kit de interfaz de Anomaly. La interfaz está escrita con Rune, mientras que el código específico de cada plataforma se encarga de la captura y la integración con el escritorio; Windows es la única plataforma soportada, y el backend Linux está integrado y en validación.

## Privacidad

Sin cuentas, sin telemetría, sin nube. Capturador funciona sin conexión y no envía capturas ni texto a ningún sitio. Las capturas, el historial y las preferencias se quedan en tu ordenador; en Windows los ajustes viven en `%LOCALAPPDATA%\Capturador\preferences.json`, y en Linux siguen los directorios base XDG. Los PNG temporales del portapapeles se guardan junto a ellos y no se borran automáticamente.

## Documentación

- [Arquitectura](docs/fase-1.md)
- [Ajustes](docs/ajustes.md)
- [Pruebas y compatibilidad](docs/pruebas.md)
- [Plan y estado](docs/plan.md)
- [Instalador](docs/instalador.md)
- [Investigación y decisiones](docs/investigacion.md)
- [Capturas de la interfaz](docs/capturas/README.md)

## Autor

Desarrollado y mantenido por **Javier Cordero**.

Sígueme para conocer nuevos proyectos, desarrollo de software y experimentos con IA.

[GitHub](https://github.com/javicordero) · [X / Twitter](https://x.com/javicordero_dev) · [LinkedIn](https://www.linkedin.com/in/javier-cordero-toscano/)

## Licencia

Capturador se distribuye bajo la [licencia MIT](LICENSE). Las licencias de terceros están documentadas en [packaging/TERCEROS.txt](packaging/TERCEROS.txt) y [packaging/licenses/](packaging/licenses/).