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

## Features

**Capture**
- Five capture modes: region, window, monitor under the cursor, primary monitor and entire desktop (all monitors).
- Capture sessions: captures accumulate in one batch until you end the session.

**Batch**
- Select and reorder captures, combine them into one image, and save several at once.
- Batch clipboard: copy the whole batch as files (the latest capture as an image), or drag captures into compatible apps.
- Pin captures in always-on-top windows.
- Local history: retention, preview and cleanup in Settings.

**Interface**
- Customizable keyboard shortcuts.
- Light, dark or system theme.
- System tray.
- English and Spanish interface.

## Capture sessions

Take a screenshot, keep working, take another, and save everything when you're done. A floating indicator shows how many captures the session holds. Afterwards you can reorder, combine, copy or save them individually or as a group.

## Installation

Capturador is in active development. A pre-release is available: [v0.1.0-rc1 on GitHub Releases](https://github.com/javicordero/capturador/releases/tag/v0.1.0-rc1). It is a preliminary release candidate for Windows x64, meant for testing the installer and the app, not a stable version. The Windows installer is unsigned, so SmartScreen (and some antivirus tools) may warn; verify the published SHA-256 checksum before running it.

You can also build from source:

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

The interface is built with Rune. Capture and desktop integration are implemented per platform. Windows is the only supported platform today; Linux and macOS support is in progress. On macOS the binary does not open an interface yet. On Linux the interface is wired to start, but screen capture is not available yet and nothing has been validated on real Linux hardware.

| Platform | Status | Notes |
| --- | --- | --- |
| Windows 10/11 (x64) | Implemented; partially validated | Built and tested on Windows 11 (970 automated tests). Manual checks and Windows 10 remain pending. |
| macOS | In progress | Design and early port work only; no capture, clipboard, tray or shortcut integration yet. The binary only reports that Windows is required; it opens no interface. |
| Linux | In progress | Linux backend integrated: XDG paths, desktop services, clipboard and X11 capture type-check for Linux; Wayland capture reports its limits honestly. Not validated on real Linux hardware. |

## Building and running on Linux

Linux support is in progress and has not been validated yet; Windows remains the only supported platform. On Debian/Ubuntu:

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
  libdbus-1-dev libvulkan1 mesa-vulkan-drivers libfontconfig1-dev \
  xdg-desktop-portal xdg-desktop-portal-gtk zenity xvfb dbus-x11
```

Then, preferably in an X11 session:

```bash
cargo build --locked
cargo test --locked
cargo run --locked
```

Linux screen capture is still being ported, and Print Screen is managed by the desktop. The full requirements, test expectations and manual checklist are in [docs/linux-validacion.md](docs/linux-validacion.md) (in Spanish).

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