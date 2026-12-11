<div align="center">

<h1>Capturador</h1>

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

<p align="center"><img src="docs/capturas/real/panel-despues-lote-oscuro.png" alt="Panel de Capturador con un lote de capturas" width="720"></p>

## Características

- Cinco modos de captura: región, ventana, monitor bajo el cursor, monitor principal y escritorio completo.
- Sesiones de captura.
- Gestión por lotes: seleccionar, reordenar, combinar y guardar varias capturas a la vez.
- Portapapeles multiimagen: copiar un lote completo o arrastrar capturas a aplicaciones compatibles.
- Galería e historial.
- Fijar capturas.
- Atajos configurables.
- Temas claro y oscuro (claro, oscuro, sistema).
- Bandeja del sistema.
- Disponible en inglés y español.

## Sesiones de captura

Haz una captura, sigue trabajando, haz otra y guárdalo todo al terminar. Un indicador flotante muestra cuántas capturas tiene la sesión. Después puedes reordenarlas, combinarlas, copiarlas o guardarlas por separado o en grupo.

<p align="center"><img src="docs/capturas/headless/hud-sesion.png" alt="Indicador de sesión de captura" width="420"></p>

## Capturas

### Temas claro y oscuro

<p align="center">
  <img src="docs/capturas/real/panel-despues-una-oscuro.png" alt="Panel de Capturador en tema oscuro" width="49%">
  <img src="docs/capturas/real/panel-despues-una-claro.png" alt="Panel de Capturador en tema claro" width="49%">
</p>

### Galería y ajustes

<p align="center">
  <img src="docs/capturas/real/galeria-despues-lote-oscuro.png" alt="Galería con un lote de capturas" width="49%">
  <img src="docs/capturas/real/ajustes-despues-oscuro.png" alt="Ajustes de Capturador" width="49%">
</p>

## Instalación

Capturador está en desarrollo activo. Todavía no hay releases ni instaladores publicados; compílalo desde el código.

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

## Compatibilidad de plataformas

La interfaz está hecha con Rune. La captura y la integración con el escritorio se implementan por plataforma, y hoy Windows es la única implementada; en macOS y Linux el binario no abre interfaz.

| Plataforma | Estado | Notas |
| --- | --- | --- |
| Windows 10/11 (x64) | Implementado; validado parcialmente | Compilado y probado en Windows 11 (882 pruebas automatizadas). Quedan pendientes las comprobaciones manuales y Windows 10. |
| macOS | Pendiente | Sin integración de captura, portapapeles, bandeja ni atajos. El binario solo avisa de que se requiere Windows; no abre interfaz. |
| Linux | Pendiente | Sin integración de captura, portapapeles, bandeja ni atajos. El binario solo avisa de que se requiere Windows; no abre interfaz. |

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

Capturador combina Rust con [Rune](https://github.com/anomalyco/rune), el kit de interfaz de Anomaly. La interfaz está escrita con Rune, mientras que el código específico de cada plataforma se encarga de la captura y la integración con el escritorio; hoy la plataforma implementada es Windows.

## Privacidad

Sin cuentas, sin telemetría, sin nube. Capturador funciona sin conexión y no envía capturas ni texto a ningún sitio. Las capturas, el historial y las preferencias se quedan en tu ordenador; los ajustes viven en `%LOCALAPPDATA%\Capturador\preferences.json`. Los PNG temporales del portapapeles se guardan en `%LOCALAPPDATA%\Capturador\Clipboard` y no se borran automáticamente.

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

El proyecto todavía no declara una licencia propia. Las licencias de terceros están documentadas en [packaging/TERCEROS.txt](packaging/TERCEROS.txt) y [packaging/licenses/](packaging/licenses/).