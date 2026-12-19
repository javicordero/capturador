# Capturador 1.0.2

No application feature changes since 1.0.1. This release fixes the Linux
AppImage so its bundled GStreamer plugins also load on distributions whose
GStreamer is newer than the build host's.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/capturador/releases/download/v1.0.2/Capturador-1.0.2-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/capturador/releases/download/v1.0.2/capturador_1.0.2-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/capturador/releases/download/v1.0.2/Capturador-1.0.2-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/capturador/releases/download/v1.0.2/Capturador-1.0.2-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/capturador/releases/download/v1.0.2/SHA256SUMS)

Capture a region, window or screen, then copy the result or save a batch of
PNGs. To try a batch, press **Ctrl+Print Screen** for each region, finish
with **Ctrl+Shift+Print Screen** and save with **Ctrl+S** from the panel.
Global shortcuts depend on your desktop and permissions.

## Changes since 1.0.1

- **Linux AppImage fix:** in 1.0.1 the bundled GStreamer plugins could load
  against the host GStreamer libraries instead of the bundled ones. On a
  distribution newer than the Ubuntu 24.04 build host (for example Arch
  Linux) that mixed library versions and scroll capture reported
  `GStreamer: missing pipewiresrc, videoconvert`. The AppImage entry point
  now puts the bundled libraries and plugins first, so the bundled plugins
  load against the bundled libraries on newer distributions too.
- No changes to capture features or application code since 1.0.1.

The fix was verified on a real Arch Linux / KDE Wayland desktop: the
published 1.0.1 AppImage contents with the new entry point, and a locally
built AppImage, both report `GStreamer: OK` in
`--desktop-capabilities` with no environment forced from outside, via FUSE
and with `--appimage-extract-and-run`. The AppImage published here is built
on Ubuntu 24.04. Interactive use of the published AppImage (scroll capture
included) still needs a manual check on the target desktop.

## Choose one download

Close Capturador before upgrading. Keep a copy of any unsaved captures.

- **Windows x64:** run `Capturador-1.0.2-x64-setup.exe` for a per-user
  installation. Review the optional Print Screen setting. The installer has
  no Authenticode signature. Windows 11 is the test target; Windows 10 and
  ARM64 emulation are unverified.
- **Linux x86_64, per user:** extract `Capturador-1.0.2-x86_64.tar.gz` and
  run `bash Capturador-1.0.2-x86_64/install.sh`. The default location is
  `~/.local/bin/capturador`.
- **Debian/Ubuntu amd64:** run `sudo apt install ./capturador_1.0.2-1_amd64.deb`.
  Use your package manager for upgrades.
- **Linux x86_64, AppImage:** download
  `Capturador-1.0.2-x86_64.AppImage`, verify it against `SHA256SUMS`, run
  `chmod +x Capturador-1.0.2-x86_64.AppImage` and launch it. To uninstall,
  delete the file.

Linux builds target Ubuntu 24.04 or compatible systems. They need a Vulkan
driver and GStreamer. Wayland capture depends on the desktop portal. Scroll
capture may ask for screen sharing and remote control; it needs PipeWire
and the GStreamer `pipewiresrc` and `videoconvert` plugins. On Wayland,
focus the scrollable content first: a focused text field can receive the
arrow keys instead. X11 scroll capture extends downwards only.

## Verification and updates

Compare the download with `SHA256SUMS` from this release. On Linux, run
`sha256sum --check --ignore-missing SHA256SUMS` in the download directory.
On Windows, compare `Get-FileHash .\Capturador-1.0.2-x64-setup.exe -Algorithm SHA256`
with the installer entry. Stop if the hash differs.

The `.bin` and `.update` files are for the built-in updater. Default per-user
installs can check GitHub for stable updates and verify signed manifests.
Manage checks in **Settings → General**. The AppImage does **not** use the
built-in updater: to update it, quit Capturador, download the new AppImage
from the release, verify `SHA256SUMS`, make it executable and replace the
old file. Your settings and history in `~/.local/share/Capturador` are not
stored in the AppImage and are kept when you replace the file. Screenshots
stay on your machine.
