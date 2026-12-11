<div align="center">

<h1>Capturador</h1>

<p><strong>Capture more. Save when you're ready.</strong></p>

<p>A screenshot tool designed for cross-platform desktop use, built with Rust and <a href="https://github.com/anomalyco/rune">Rune</a>.</p>

<p>
  <a href="https://www.rust-lang.org/"><img alt="Rust: Edition 2024" src="https://img.shields.io/badge/rust-edition%202024-242424?style=flat-square&labelColor=161616"></a>
  <a href="https://github.com/anomalyco/rune"><img alt="UI: Rune" src="https://img.shields.io/badge/ui-Rune-242424?style=flat-square&labelColor=161616"></a>
  <a href="Cargo.toml"><img alt="Version 0.1.0" src="https://img.shields.io/badge/version-0.1.0-242424?style=flat-square&labelColor=161616"></a>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/X-@javicordero__dev-000000?style=flat-square&logo=x&logoColor=white"></a>
</p>

<p><a href="README.md">English</a> · <a href="README.es.md">Español</a></p>

</div>

Taking screenshots is easy. Working with several of them at once should be just as easy.

Capturador is built around a simple idea: take as many screenshots as you need, organize them in a single batch, and copy, combine or save them whenever you're ready.

No accounts. No telemetry. No cloud. Everything stays on your computer.

<p align="center"><img src="docs/capturas/real/panel-despues-lote-oscuro.png" alt="Capturador panel with a batch of screenshots" width="720"></p>

## Features

- Five capture modes: region, window, monitor under cursor, primary monitor, entire desktop.
- Capture sessions.
- Batch management: select, reorder, combine and save several screenshots at once.
- Multi-image clipboard: copy a whole batch or drag screenshots into compatible apps.
- Gallery & history.
- Pin screenshots.
- Customizable shortcuts.
- Light and dark themes (light, dark, system).
- System tray.
- Available in English and Spanish.

## Capture sessions

Take a screenshot, keep working, take another, and save everything when you're done. A floating indicator shows how many captures the session holds. Afterwards you can reorder, combine, copy or save them individually or as a group.

<p align="center"><img src="docs/capturas/headless/hud-sesion.png" alt="Capture session indicator" width="420"></p>

## Screenshots

### Light and dark themes

<p align="center">
  <img src="docs/capturas/real/panel-despues-una-oscuro.png" alt="Capturador panel in dark theme" width="49%">
  <img src="docs/capturas/real/panel-despues-una-claro.png" alt="Capturador panel in light theme" width="49%">
</p>

### Gallery & Settings

<p align="center">
  <img src="docs/capturas/real/galeria-despues-lote-oscuro.png" alt="Gallery with a batch of screenshots" width="49%">
  <img src="docs/capturas/real/ajustes-despues-oscuro.png" alt="Capturador settings" width="49%">
</p>

## Installation

Capturador is in active development. There are no published releases or installers yet; build it from source.

### Requirements

- Windows 10 or 11, 64-bit. Windows 11 desktop is the validated target; Windows 10 is not validated yet.
- [Rust](https://rustup.rs/) with Edition 2024 support, for the `x86_64-pc-windows-msvc` target.
- Visual Studio Build Tools with the C++ workload and the Windows SDK.
- Git (Rune is consumed as a Git dependency).

### Build from source

```powershell
git clone https://github.com/javicordero/capturador.git
cd capturador
cargo run --locked
```

For an optimized binary:

```powershell
cargo build --release --locked
.\target\release\capturador.exe
```

Once built, Capturador runs fully offline.

## Platform support

The interface is built with Rune. Capture and desktop integration are implemented per platform, and Windows is the only platform implemented today; on macOS and Linux the binary does not open an interface.

| Platform | Status | Notes |
| --- | --- | --- |
| Windows 10/11 (x64) | Implemented; partially validated | Built and tested on Windows 11 (882 automated tests). Manual checks and Windows 10 remain pending. |
| macOS | Pending | No capture, clipboard, tray or shortcut integration. The binary only reports that Windows is required; it opens no interface. |
| Linux | Pending | No capture, clipboard, tray or shortcut integration. The binary only reports that Windows is required; it opens no interface. |

## Shortcuts

Defaults on Windows:

| Action | Default shortcut |
| --- | --- |
| Capture a region (replace the batch) | `Print Screen` |
| Start a session or capture and add | `Ctrl+Print Screen` |
| End a capture session | `Ctrl+Shift+Print Screen` |
| Save screenshots globally | `Ctrl+Shift+S` |
| Save from the panel | `Ctrl+S` |
| Cancel the selector | `Esc` |
| Alternative capture shortcut | `Ctrl+Alt+C` (second fallback `Ctrl+Alt+X`) |

Shortcuts can be customized in **Settings → Keyboard shortcuts**. `Ctrl+S` is reserved for the panel and cannot be assigned as a global shortcut.

If Windows keeps `Print Screen` for Snipping Tool, Capturador can take the key over with explicit confirmation. It saves a backup of the previous value and restores it only if the setting is still the one it wrote; the change is reversible. If the key is unavailable, use `Ctrl+Alt+C` (or `Ctrl+Alt+X` if that combination is taken too). Windows may require signing out and back in for the change to apply.

## Built with Rune

Capturador pairs Rust with [Rune](https://github.com/anomalyco/rune), Anomaly's UI toolkit. The interface is written with Rune, while platform-specific code handles capture and desktop integration; Windows is the platform implemented today.

## Privacy

No accounts, no telemetry, no cloud. Capturador works offline and does not send screenshots or text anywhere. Screenshots, history and preferences stay on your computer; settings live in `%LOCALAPPDATA%\Capturador\preferences.json`. Temporary clipboard PNGs are kept in `%LOCALAPPDATA%\Capturador\Clipboard` and are not deleted automatically.

## Documentation

- [Architecture](docs/fase-1.md)
- [Settings](docs/ajustes.md)
- [Testing and compatibility](docs/pruebas.md)
- [Roadmap and status](docs/plan.md)
- [Installer](docs/instalador.md)
- [Research and decisions](docs/investigacion.md)
- [Interface screenshots](docs/capturas/README.md)

## Author

Built and maintained by **Javier Cordero**.

Follow me for new projects, software development and AI experiments.

[GitHub](https://github.com/javicordero) · [X / Twitter](https://x.com/javicordero_dev) · [LinkedIn](https://www.linkedin.com/in/javier-cordero-toscano/)

## License

No license has been declared for this project yet. Third-party licenses are documented in [packaging/TERCEROS.txt](packaging/TERCEROS.txt) and [packaging/licenses/](packaging/licenses/).