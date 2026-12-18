# Capturador 1.0.0-rc1

**Pre-release for testing.** Native desktop and installer checks are still in progress.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/capturador/releases/download/v1.0.0-rc1/Capturador-1.0.0-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/capturador/releases/download/v1.0.0-rc1/capturador_1.0.0-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/capturador/releases/download/v1.0.0-rc1/Capturador-1.0.0-x86_64.tar.gz) |

[SHA256SUMS](https://github.com/javicordero/capturador/releases/download/v1.0.0-rc1/SHA256SUMS)

Capture a region, window or screen, annotate it, then copy the result or
save a batch of PNGs. To try a batch, press **Ctrl+Print Screen** for each
region, finish with **Ctrl+Shift+Print Screen** and save with **Ctrl+S**
from the panel. Global shortcuts depend on your desktop and permissions.

## Changes since 0.2.0-rc2

- On Windows, scrolling is part of **Region**. Start a selection, keep the
  left button down and scroll or move to the edge. You can adjust the region
  and change direction before releasing. Press **Esc** to cancel.
- The Debian package specifies the minimum glibc version required by the
  executable.

## Choose one download

Close Capturador before upgrading. Keep a copy of any unsaved captures.

- **Windows x64:** run `Capturador-1.0.0-x64-setup.exe` for a per-user
  installation. Review the optional Print Screen setting. The installer has
  no Authenticode signature. Windows 11 is the test target; Windows 10 and
  ARM64 emulation are unverified.
- **Linux x86_64, per user:** extract `Capturador-1.0.0-x86_64.tar.gz` and
  run `bash Capturador-1.0.0-x86_64/install.sh`. The default location is
  `~/.local/bin/capturador`.
- **Debian/Ubuntu amd64:** run `sudo apt install ./capturador_1.0.0-1_amd64.deb`.
  Use your package manager for upgrades.

Linux builds target Ubuntu 24.04 or compatible systems. They need a Vulkan
driver and GStreamer. Wayland capture depends on the desktop portal. Scroll
capture may ask for screen sharing and remote control; it needs PipeWire
and the GStreamer `pipewiresrc` and `videoconvert` plugins. On Wayland,
focus the scrollable content first: a focused text field can receive the
arrow keys instead. X11 scroll capture extends downwards only.

## Verification and updates

Compare the download with `SHA256SUMS` from this release. On Linux, run
`sha256sum --check --ignore-missing SHA256SUMS` in the download directory.
On Windows, compare `Get-FileHash .\Capturador-1.0.0-x64-setup.exe -Algorithm SHA256`
with the installer entry. Stop if the hash differs.

This candidate is distributed manually. It uses the same internal version
as 1.0.0, so install the final release manually when available.
