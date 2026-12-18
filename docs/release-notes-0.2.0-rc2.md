# Capturador 0.2.0-rc2 (pre-release)

Release candidate for testing the Capturador installers and app on Linux and
Windows. It is **not** a stable release, the executables are not code-signed
with Authenticode, and it is distributed for testing only.

## Download

- Windows x64 installer: `Capturador-0.2.0-x64-setup.exe`
- Linux portable tarball (per-user install, no root):
  `Capturador-0.2.0-x86_64.tar.gz`
- Debian/Ubuntu package: `capturador_0.2.0-1_amd64.deb`
- `SHA256SUMS` with the SHA-256 of every asset in this release

## Verify the downloads

On Linux, from the folder containing the downloaded files:

```bash
sha256sum -c SHA256SUMS --ignore-missing
```

On Windows PowerShell:

```powershell
Get-FileHash .\Capturador-0.2.0-x64-setup.exe -Algorithm SHA256
Get-Content .\SHA256SUMS
```

## Requirements

- **Windows:** Windows 10 or 11, 64-bit. Windows 11 is the validated test
  target; Windows 10 is not yet validated. On ARM64 it runs under x64
  emulation (there is no native ARM64 binary). No administrator rights are
  needed: the installer installs per-user in
  `%LOCALAPPDATA%\Programs\Capturador`.
- **Linux:** x86_64, X11 or Wayland. A Vulkan driver, `libxkbcommon`,
  `libwayland-client`, `libxcb` on X11, GStreamer 1.0 for scroll capture
  (`pipewiresrc` and `videoconvert`), and `xdg-desktop-portal` with the
  desktop's backends for file dialogs, screenshots, screen sharing and global
  shortcuts. The release binaries are built on Ubuntu 24.04 and require glibc
  2.39 or newer.

## Installation

### Windows x64

1. Download `Capturador-0.2.0-x64-setup.exe` and `SHA256SUMS`.
2. Verify the hash (see above).
3. Run the installer. If SmartScreen warns ("Windows protected your PC"),
   check where the file came from and use "More info" -> "Run anyway" only if
   you trust the download. **Do not disable SmartScreen or your antivirus.**
4. The installer is per-user and does not ask for UAC. The Print Screen
   checkbox is checked by default; you can uncheck it, and a page explains
   what it does before installing.

### Linux: portable tarball (recommended for a clean per-user test)

```bash
tar -xzf Capturador-0.2.0-x86_64.tar.gz
PREFIX="$HOME/.local" bash Capturador-0.2.0-x86_64/install.sh
~/.local/bin/capturador
```

The installer copies the binary, desktop entry, icons, AppStream metadata and
docs under `${PREFIX:-$HOME/.local}` and does not need root. Make sure
`~/.local/bin` is in your `PATH` or launch `capturador` with its full path.

### Linux: Debian package

```bash
sudo apt install ./capturador_0.2.0-1_amd64.deb
capturador
```

The package installs the same binary and desktop metadata system-wide. It is
built for glibc 2.39 or newer (Ubuntu 24.04 and later).

## What's included

- Linux desktop support in testing: native X11 capture (region, window,
  monitor under the pointer, primary monitor and full desktop), Wayland
  capture through the desktop Screenshot portal, on-screen rolling scroll
  capture on X11 and Wayland, global shortcuts, XDG paths and autostart, and
  per-user packaging (tarball and `.deb`).
- Capture sessions and batch management: stacked thumbnails, right-click
  selection, selection-aware actions, reorder and combine into one PNG.
- Scroll capture on Linux no longer draws the red fill inside the selection outline;
  the interior stays transparent so the live page remains visible.
- Drag screenshots or the whole selection to other applications as PNG files.
- Pin one or several captures above other windows, with save, copy, copy path,
  show in folder, open and unpin actions.
- Save, copy, copy path, open and show in folder for one capture or the batch;
  existing names get a suffix and are never overwritten.
- Local gallery and history, retention controls, light/dark/system themes,
  customizable shortcuts and a Spanish and English interface.

## Known limitations of this pre-release

- **Unsigned executables.** SmartScreen and some antivirus tools may warn on
  Windows; Linux packages have no signature beyond `SHA256SUMS`.
- **Linux is still being tested.** The candidate validation matrix in
  `docs/linux-validacion.md` (installation, capture/cancel, batch/save and
  external paste on two physical machines) is pending. Wayland behavior
  depends on the desktop portal: region/monitor pickers are controlled by the
  desktop, direct window selection is unavailable, and scroll capture may ask
  for screen-sharing and remote-control permissions.
- **Windows 10 and ARM64 are not validated.**
- Interactive Windows installer testing and the Print Screen test matrix
  (M-06) are still pending manual validation.
- There is no winget package yet. This pre-release is not published through
  signed update manifests; use the installers from this release explicitly.
- This is a preliminary version: it may have bugs.

## Uninstall and data

- **Windows:** uninstall from Settings -> Apps -> Capturador, or from the
  Start menu shortcut. User data in `%LOCALAPPDATA%\Capturador`
  (preferences, history and temporary PNGs) is not deleted. If Print Screen
  integration was enabled, the uninstaller restores the previous value only
  if the current value is still the one Capturador wrote.
- **Linux:** remove the files installed by `install.sh` (the binary in
  `$PREFIX/bin/capturador`, desktop entry, icons, metadata and docs) or
  uninstall the Debian package with `sudo apt remove capturador`. Remove
  Capturador's XDG data/config/cache folders separately if you also want to
  delete preferences, history and temporary files.

## Privacy

No accounts, no telemetry and no cloud. Capturador works offline and does
not send screenshots or text to any service.

## License

Capturador is released under the MIT License (see `LICENSE`). Third-party
licenses are documented in `packaging/TERCEROS.txt` and
`packaging/licenses/`.

## Feedback

Open an issue at <https://github.com/javicordero/capturador/issues> stating
the operating system, version, desktop session (on Linux), and steps to
reproduce the problem.
