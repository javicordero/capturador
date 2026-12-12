# Capturador 0.1.0-rc1 (pre-release)

First preliminary release of the Capturador installer for Windows x64.
It is a **release candidate**: meant for testing the installer and the app,
not a stable version, and it is not signed.

## Download

- `Capturador-0.1.0-x64-setup.exe` (11 618 873 bytes)
- `Capturador-0.1.0-x64-setup.exe.sha256`

SHA-256 of the published installer:

```text
EF03C2DE0720D9FE161182089731B04E9F78274205DAAC939286962965ECD701
```

The size and checksum above identify the published v0.1.0-rc1 asset (verified
against the GitHub release: 11 618 873 bytes, digest
`sha256:ef03c2de…`). They describe that asset only: a local rebuild from the
current source tree is a different file with a different size and SHA-256, so
verify downloads against this release, not against a local build.

## Requirements

- Windows 10 or 11, 64-bit. The validated target is Windows 11; Windows 10
  has not been validated yet.
- On ARM64 it runs under x64 emulation (there is no native binary).
- No administrator needed: the install is per-user in
  `%LOCALAPPDATA%\Programs\Capturador`.

## Installation

1. Download the `.exe` and the `.sha256` from the same release.
2. Verify the checksum (see below).
3. Double-click the installer.
4. If SmartScreen warns ("Windows protected your PC"), check where the file
   came from and use "More info" → "Run anyway" only if you trust the
   download. **Do not disable SmartScreen or your antivirus.**
5. The installer is per-user and does not ask for UAC. The Print Screen
   checkbox is checked by default; you can uncheck it, and a page explains
   what it does before installing.

## Verify the checksum

```powershell
Get-FileHash .\Capturador-0.1.0-x64-setup.exe -Algorithm SHA256

# Must match:
# EF03C2DE0720D9FE161182089731B04E9F78274205DAAC939286962965ECD701
```

You can also compare it with the contents of the `.sha256`:

```powershell
Get-Content .\Capturador-0.1.0-x64-setup.exe.sha256
```

## What's included

- Five capture modes: region, window, monitor under the cursor, primary
  monitor and full virtual desktop.
- Capture sessions and batch management: select, reorder, combine and save
  several screenshots.
- Multi-image clipboard: copy the batch or drag screenshots to other apps.
  The notice shown when copying a single screenshot is translated into the
  active language.
- Local gallery and history, pinned screenshots, customizable shortcuts,
  light/dark/system themes, system tray and a Spanish and English interface.
- The language chosen in the installer (English or Spanish) sets the app's
  initial language; a language set in Settings → Language takes priority and
  the Windows language remains as fallback.
- Visual polish in capture notices: thinner glass border and less rounded
  corners.

## Known limitations of this pre-release

- **Unsigned installer.** SmartScreen and some antivirus tools may warn.
  That is expected; it is not an installer bug.
- Interactive installation and the Print Screen test matrix (M-06) are still
  pending manual validation. Silent install and uninstall were verified on
  the development machine.
- The Print Screen key depends on the Windows setting, on no other app
  holding it, and on no machine policy blocking it.
- Windows 10 and ARM64 are not validated.
- There is no auto-update or version check.
- Generic icon: there is no brand `.ico` yet.
- This is a preliminary version: it may have bugs.

## Uninstall and data

Uninstall from Settings → Apps → Capturador, or from the Start menu
shortcut. It does not require administrator rights. User data
(`%LOCALAPPDATA%\Capturador`: preferences, history and temporary PNGs) **is
not deleted** on uninstall.

If you enabled the Print Screen integration, the uninstaller restores the
previous value only if the current setting is still the one Capturador
wrote; if you changed it yourself, it leaves it alone and warns you.

## Privacy

No accounts, no telemetry and no cloud. Capturador works offline and does
not send screenshots or text to any service.

## License

Capturador is released under the MIT License (see `LICENSE`). This
pre-release was published before the license was adopted; third-party
licenses are documented in `packaging/TERCEROS.txt` and
`packaging/licenses/`.

## Feedback

Open an issue at <https://github.com/javicordero/capturador/issues> stating
the Windows version, architecture and steps to reproduce the problem.
