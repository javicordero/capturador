<div align="center">

<!-- The official glyph is never recolored: the header uses the same plate-less PNG in both themes. -->
<h1><img src="docs/assets/capturador-header-light.png" alt="Capturador icon" width="64" align="middle"> Capturador</h1>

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

## Screenshots

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/capturas/actual/panel-lote-oscuro.png">
    <img src="docs/capturas/actual/panel-lote-claro.png" alt="Capturador panel with a batch of three captures" width="572">
  </picture><br>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/capturas/actual/panel-modos-oscuro.png">
    <img src="docs/capturas/actual/panel-modos-claro.png" alt="Capturador panel with the capture modes row expanded" width="572">
  </picture>
</p>

Deterministic demo-mode renders of the current panel (light and dark themes, synthetic data) at 2x; [docs/capturas/README.md](docs/capturas/README.md) explains how to regenerate them.

## Palette

The panel ships its own light and dark palettes (`src/panel_theme.rs`); the dark one is not an inversion of the light one. Colors with alpha use `#RRGGBBAA`:

| Token | Dark | Light |
| --- | --- | --- |
| Window background | `#11131A` | `#FCFBF8` |
| Surface | `#1E222C` | `#F7F6F2` |
| Card | `#242832` | `#FAF9F5` |
| Surface (hover) | `#272C38` | `#EFEEEA` |
| Surface (active) | `#323847` | `#E5E4E0` |
| Border | `#4E566896` | `#CDCBC5AA` |
| Border (strong) | `#687288D2` | `#B0ADA6` |
| Text | `#ECEEF4` | `#1A1B20` |
| Text (secondary) | `#AAB2C0` | `#545863` |
| Text (tertiary) | `#939BAC` | `#686C76` |
| Accent | `#FF6868` | `#BE2035` |
| Accent (hover) | `#FF8480` | `#A41429` |
| On accent | `#240C10` | `#FFFFFF` |
| Danger | `#FFB152` | `#934500` |
| Success | `#56CA7E` | `#157A3E` |
| Focus ring | `#FF8480D2` | `#BE2035EB` |
| Focus / selection fill | `#73353B` | `#EFE4E1` |
| Modal scrim | `#06080C96` | `#14161C78` |

The theme follows the system by default and can be forced to light or dark in Settings. The full token set (including the translucent window tint) lives in `src/panel_theme.rs`.

## Features

**Capture**
- Capture a region, window, monitor under the cursor, primary monitor or entire desktop. Windows also supports [scrolling captures](#scrolling-captures-windows).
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

## Scrolling captures (Windows)

Choose **Modes → Scroll**. Hold the left mouse button over the window and scroll down with the wheel, or move the pointer to the bottom edge and hold it there to advance automatically. Release the button to finish. Press **Esc** to cancel.

Watch the height indicator. Scroll slowly enough for consecutive views to overlap. Animations, lazy loading, protected windows and large jumps can leave the result incomplete.

## Capture sessions

Take a screenshot, keep working, take another, and save everything when you're done. A floating indicator shows how many captures the session holds. Select the capture count or **+N** in the panel to open the batch gallery. Afterwards you can reorder, combine, copy or save them individually or as a group.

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

Linux build requirements and the packaging scripts (no Linux packages are published yet) are covered under [Building and running on Linux](#building-and-running-on-linux).

## Platform support

The interface is built with Rune. Capture and desktop integration are implemented per platform. Windows is the only supported platform today; Linux is implemented but still being validated, and macOS is not supported. On macOS the binary does not open an interface yet. Linux uses native X11 capture or the Wayland screenshot portal.

| Platform | Status | Notes |
| --- | --- | --- |
| Windows 10/11 (x64) | Implemented; partially validated | Built and tested on Windows 11 (the full suite runs in CI; see `docs/pruebas.md`). Manual checks and Windows 10 remain pending. |
| Linux | In validation | Linux backend integrated: XDG paths, desktop services, clipboard and X11 capture (region, window, monitor, primary, desktop); Wayland capture through the Screenshot portal. Package scripts exist; no Linux packages are published. |
| macOS | Not supported | The backend is still a stub: the binary only reports that Windows is required and opens no interface. |

## Building and running on Linux

Linux is implemented but still in validation; Windows remains the only supported platform, and macOS is not supported. On Debian/Ubuntu:

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
  libdbus-1-dev libvulkan1 mesa-vulkan-drivers libfontconfig1-dev \
  xdg-desktop-portal xdg-desktop-portal-gtk zenity xvfb dbus-x11
```

On Wayland, also check the backend for your desktop: `xdg-desktop-portal-gnome` (GNOME), `xdg-desktop-portal-kde` (Plasma) or `xdg-desktop-portal-wlr` (Sway). The GTK backend alone does not provide Screenshot. Check the active session with:

```bash
busctl --user introspect org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.Screenshot
```

Then build and run:

```bash
cargo build --locked
cargo test --locked
cargo run --locked
```

The Linux backend is integrated: X11 capture covers region, window, monitor under the cursor, primary monitor and the whole desktop. Print Screen is managed by the desktop.

On Wayland, install `xdg-desktop-portal` and a backend that provides Screenshot for your desktop. Region, Monitor and Primary request the desktop's interactive picker; available choices depend on the compositor. Desktop requests a full screenshot and may still require permission. Direct window selection is unavailable. The portal may keep its own copy of the image.

### Packaging (not published)

`packaging/linux/` contains scripts to build Linux artifacts for validation. They have only been checked structurally on Windows: no real package has been built or installed on Linux, and nothing is published.

To download and install a prebuilt Linux artifact (today only the CI artifact from GitHub Actions; release assets when they exist), see [Downloading the Linux package](docs/linux-validacion.md#81-descargar-el-paquete-linux) in the Linux validation guide (in Spanish).

- **Debian package:** `bash packaging/linux/build-deb.sh` writes `packaging/linux/out/capturador_<version>-1_<arch>.deb` (add `--skip-build` to reuse `target/release/capturador`). It would be installed with `sudo apt install ./packaging/linux/out/capturador_*.deb`, or with `sudo dpkg -i` followed by `sudo apt -f install` to resolve dependencies; remove it with `sudo apt remove capturador`.
- **AppImage:** `bash packaging/linux/build-appimage.sh` needs `linuxdeploy` and `appimagetool`; run the result after `chmod +x packaging/linux/out/Capturador-<version>-<arch>.AppImage`.
- **Tarball:** `bash packaging/linux/build-tarball.sh`; extract it and run `./install.sh` for a per-user install under `~/.local` (`PREFIX` overrides the location).

The full requirements, test expectations and manual checklist are in [docs/linux-validacion.md](docs/linux-validacion.md) (in Spanish); packaging details are in [packaging/linux/README.md](packaging/linux/README.md).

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

Capturador pairs Rust with [Rune](https://github.com/anomalyco/rune), Anomaly's UI toolkit. The interface is written with Rune, while platform-specific code handles capture and desktop integration; Windows is the only supported platform, and the Linux backend is integrated and in validation.

## Privacy

No accounts, no telemetry, no cloud. Capturador works offline and does not send screenshots or text anywhere. Screenshots, history and preferences stay on your computer; on Windows settings live in `%LOCALAPPDATA%\Capturador\preferences.json`, and on Linux they follow the XDG base directories. Temporary clipboard PNGs are kept alongside them and are not deleted automatically.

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

Capturador is released under the [MIT License](LICENSE). Third-party licenses are documented in [packaging/TERCEROS.txt](packaging/TERCEROS.txt) and [packaging/licenses/](packaging/licenses/).