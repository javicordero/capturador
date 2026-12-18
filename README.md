<h1 align="center">Capturador</h1>

<p align="center"><img src="docs/assets/capturador-header-light.png" alt="Capturador" width="88"></p>

<p align="center"><strong>Take three screenshots. Paste them all at once.</strong></p>

<p align="center">Batch screenshot tool for Windows · Linux in testing · Project #001 in <em>My PC, My Software</em></p>

<p align="center">
  <a href="docs/linux-validacion.md"><img alt="Linux · in testing" src="https://img.shields.io/badge/Linux-in_testing-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=linux&amp;logoColor=FF6868"></a>
  <a href="https://github.com/javicordero/capturador/releases/tag/v0.2.0-rc2"><img alt="Windows x64 · 0.2.0-rc2" src="https://img.shields.io/badge/Windows_x64-0.2.0--rc2-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iI0ZGNjg2OCIgZD0iTTAgMy40NDlMOS43NSAyLjF2OS40NTFIMG0xMC45NDktOS42MDJMMjQgMHYxMS40SDEwLjk0OU0wIDEyLjZoOS43NXY5LjQ1MUwwIDIwLjY5OU0xMC45NDkgMTIuNkgyNFYyNGwtMTIuOS0xLjgwMSIvPjwvc3ZnPg%3D%3D"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=rust&amp;logoColor=FF6868"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-73353B?style=flat-square&amp;labelColor=1E222C&amp;logo=x&amp;logoColor=FF6868"></a>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<p align="center">
  <a href="#my-pc-my-software">The project</a> · <a href="#install-with-ai">Install with AI</a> · <a href="#manual-installation">Manual installation</a>
  · <a href="#highlights">Highlights</a> · <a href="#performance">Performance</a> · <a href="#shortcuts">Shortcuts</a>
</p>

![Dark panel with a sunset, a sailboat and a night sky in one batch](docs/capturas/actual/panel-lote-oscuro.png)

**Try it on Windows:** press `Ctrl+Print Screen` and select a region. Repeat for two more regions, then press `Ctrl+Shift+Print Screen` to end the session. Open an empty folder in File Explorer and press `Ctrl+V`. You should see three PNG files.

## My PC, My Software

I put Arch Linux and KDE Plasma on an old HP Pavilion and stopped just before installing my usual apps. What if I built the tools I needed myself, using Rust and [Rune](https://github.com/anomalyco/rune)?

I’d already started Capturador. It became project **#001** because even to show you an empty desktop, I needed a screenshot.

![My PC, My Software: the project laptop and seven project cards, with #001 Capturador highlighted in red](docs/assets/desktop-en.png)

### How would I document a slow build?

| Project | One journal entry, step by step |
| :--- | :--- |
| `#002` Cacharrito | Run the build in the terminal. |
| `#004` Chivato | Check which processes are using the CPU. |
| `#001` **[Capturador](#highlights)** | **Capture both windows and combine them into one image.** |
| `#003` Cajonera | Move the PNG into the journal folder. |
| `#005` Papelillo | Write the explanation in Markdown. |
| `#000` My PC, My Software | Publish the entry in English and Spanish. |

## Install with AI

**Windows:** [download the x64 installer](https://github.com/javicordero/capturador/releases/tag/v0.2.0-rc2). **Linux:** [download the .deb or tarball](https://github.com/javicordero/capturador/releases/tag/v0.2.0-rc2), or paste this into an agent with terminal access. The per-user installation was tested on Arch Linux.

```text
Install Capturador for my Linux user from the public repository
https://github.com/javicordero/capturador (main).
Check the requirements in docs/linux-validacion.md, including the
Screenshot portal on Wayland and GStreamer 1.0 development headers (docs/scroll-manual.md). Use a clean checkout and no sudo.
From the repository root, stop if any step fails:
bash packaging/linux/build-tarball.sh
tar -xzf packaging/linux/out/Capturador-*.tar.gz
PREFIX="$HOME/.local" bash Capturador-*/install.sh
Verify the executable and launcher:
test -x ~/.local/bin/capturador
test -f ~/.local/share/applications/com.capturador.Capturador.desktop
Tell me how to launch it or what is missing.
```

## Manual installation

### Windows x64

[Download v0.2.0-rc2](https://github.com/javicordero/capturador/releases/tag/v0.2.0-rc2) and check the [SHA-256 checksum and installation notes](docs/release-notes-0.2.0-rc2.md) before running the unsigned installer. It installs for your user without administrator access. Open Capturador from Start. Windows 11 is the test target; Windows 10 is unverified.

<details>
<summary>Build the latest Windows version</summary>

Install Git, [Rust](https://rustup.rs/) for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with C++ and the Windows SDK.

```powershell
git clone https://github.com/javicordero/capturador.git
cd capturador
cargo build --release --locked
.\target\release\capturador.exe
```

</details>

### Linux

Linux support is in testing. See [which desktop workflows still need testing](docs/linux-validacion.md#validación-de-la-candidata).

Download the [v0.2.0-rc2 Linux artifacts](https://github.com/javicordero/capturador/releases/tag/v0.2.0-rc2) (built on Ubuntu 24.04, glibc 2.39 or newer):

```bash
# Per-user tarball, no root:
tar -xzf Capturador-0.2.0-x86_64.tar.gz
PREFIX="$HOME/.local" bash Capturador-0.2.0-x86_64/install.sh
~/.local/bin/capturador

# Or Debian/Ubuntu package:
sudo apt install ./capturador_0.2.0-1_amd64.deb
capturador
```

To build from source you’ll need Git, Bash, [rustup](https://rustup.rs/), a C/C++ toolchain, Vulkan drivers, [GStreamer development headers](docs/scroll-manual.md) and the [desktop dependencies](docs/linux-validacion.md). From a fresh checkout:

```bash
git clone https://github.com/javicordero/capturador.git
cd capturador
bash packaging/linux/build-tarball.sh
tar -xzf packaging/linux/out/Capturador-*.tar.gz
PREFIX="$HOME/.local" bash Capturador-*/install.sh
~/.local/bin/capturador
```

**X11** supports direct region, window, monitor and desktop capture. **Wayland** uses the desktop’s Screenshot portal. Choose Region to open its picker. Available options depend on the desktop, which may ask for permission or keep a copy. Direct window selection is unavailable. The desktop manages `Print Screen`.

## Highlights

![Light panel with the capture mode picker expanded](docs/capturas/actual/panel-modos-claro.png)

- **Capture a session step by step.** Start a session and capture each step without stopping to save. A floating counter and stacked thumbnails show how many you have; select several to act on them together.
- **Capture a long page with scroll.** On Windows, start a **Region** capture and drag over a scrollable window. Hold the left mouse button and turn the wheel in either direction or rest the pointer at the top or bottom edge. Move away from the edge to pause. Drag sideways to change the width or back toward the starting point to shorten the capture. Release to finish or press `Esc` to cancel. Large jumps and lazy loading can leave gaps. On native Linux X11 with XTEST, drag to the bottom of the window or turn the wheel down while holding the mouse button; release to finish. On Wayland, focus the page, share the monitor and allow keyboard control: hold the left button at the bottom of the screen or turn the wheel down while dragging. The selection outline stays visible while the page scrolls live: the app sends Down Arrow to the focused window until you release. Keep focus on the page, outside text fields. `Esc` cancels the selection and right-click cancels. With a shared window or without automatic control, scroll manually after release and choose **Finish**. [Requirements and limitations](docs/scroll-manual.md).
- **Drag a capture anywhere (one capture or the whole batch).** From the toast after capturing or the gallery (open it from the counter), drag one capture or the whole selection into a folder, an editor or another app as real PNG files in copy mode. To paste with `Ctrl+V`, on Windows all files go into a folder and the latest image into an editor; on Linux, Rune offers files, paths and the last PNG (up to 32 MiB) together, depending on the backend and destination.
- **Pin captures on screen.** Keep one or several captures above other windows while you work. Drag them or move them with the arrow keys, and use the toolbar to save, copy, copy the path, show in folder, open or remove it; `Esc` or the unpin button closes it.
- **Save, copy, copy path, open, show in folder.** These actions are available from the toast, the gallery and a pinned capture for one capture or the selection or batch. Saving one file opens a file dialog and saving several asks for a folder; an existing name gets a suffix and is never overwritten. Copy publishes the files and offers the latest capture as an image; copy path copies plain text paths, one per line; open uses the default viewer and show in folder reveals the file in your file manager.
- **Reorder and combine the batch.** Open the gallery from the counter, reorder the steps and combine the selection or the whole batch horizontally, vertically or into a two-column grid into one new PNG; the originals stay untouched.
- **Capture modes.** Region, visible window picker, monitor under the pointer, primary monitor and full virtual desktop. `Print Screen` always starts Region; pick the others in the panel. PNG at 1:1 native size with no rescaling; `Esc` cancels without touching the batch. On Wayland the desktop portal decides which options are available.
- **Local history.** Preview earlier captures, set retention in days, number of copies and total MB, protect the newest N copies, and clear only managed copies after a preview and confirmation. History and preferences stay on your computer; Capturador works offline without accounts or telemetry.

## Performance

**Arch Linux · HP Pavilion 15 · Intel Core i7-1255U · 16 GB · NVMe**

| Operation | Median |
| :--- | ---: |
| Scan 50 cached 1080p history entries | **1.0 ms** |
| Import a 4K PNG into history, including disk sync | **4.4 ms** |
| Combine eight 1080p images and encode a 3840 × 4320 PNG in memory | **265.5 ms** |

[Five release runs after one warm-up](docs/rendimiento-linux.md) with synthetic images. These times exclude screen capture and UI. The combined PNG was not written to disk.

**Windows 11 Pro · Ryzen 7 7800X3D · 32 GB**

| Operation | Median |
| :--- | ---: |
| Process start to first Rune frame (5 launches) | **27 ms** |
| Resident memory after 90 seconds idle (3 runs) | **102.5 MiB** |

[Windows release build with Rune tooling](docs/swarm/reports/PERF-AFTER-3.md). Diagnostics were enabled only for startup. Separate Windows tests cover scroll stitching and [gallery selection](docs/rendimiento-historial-galeria.md).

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

On Linux they are registered automatically at startup: through Rune's X11 grabs on X11 and through the desktop's `GlobalShortcuts` portal on Wayland (the desktop may ask for permission). On KDE Plasma 6, Capturador reinforces through KGlobalAccel's D-Bus any entry the portal leaves without an active key (for example Print Screen or Ctrl+Print Screen), without overwriting custom shortcuts; if the portal cannot guarantee Print Screen, the `Ctrl+Alt+C` fallback is registered too (`Ctrl+Alt+X` as reserve).

If Windows keeps `Print Screen` for Snipping Tool, Capturador can take the key over with explicit confirmation. It saves a backup of the previous value and restores it only if the setting is still the one it wrote; the change is reversible. If the key is unavailable, use `Ctrl+Alt+C` (or `Ctrl+Alt+X` if that combination is taken too). Windows may require signing out and back in for the change to apply.

## Privacy and documentation

Signed desktop builds can check GitHub for updates and download them in the background. Use **Settings → General** to disable automatic checks or install on quit. The published RC1 and ordinary source builds do not check for updates.

Capturador works offline, without accounts or telemetry. History and preferences stay on your computer. Temporary clipboard PNGs are not removed automatically.

[Settings](docs/ajustes.md) · [Demo screenshots](docs/capturas/README.md) · [Testing](docs/pruebas.md) · [Windows installer](docs/instalador.md) · [Linux packages](packaging/linux/README.md) · [Architecture](docs/fase-1.md) · [MIT license](LICENSE) · [Third-party licenses](packaging/TERCEROS.txt)

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/">LinkedIn</a></p>
