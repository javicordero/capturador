# Code signing policy

**Status:** Windows releases are not signed yet. Capturador is applying to the
SignPath Foundation program for open source projects. This page describes how
signing works from the first signed release, and the release notes will say
which one that is.

Free code signing provided by [SignPath.io](https://signpath.io), certificate
by [SignPath Foundation](https://signpath.org).

## What is signed

- `capturador.exe`, in the installer, the Linux tarball channel and the update
  channel.
- The Windows installer, `Capturador-<version>-x64-setup.exe`.

Only files built from this repository by its
[release workflow](../.github/workflows/release.yml) on GitHub-hosted runners
are submitted for signing. Windows shows SignPath Foundation as the publisher
of signed files. Linux packages are outside this policy.

Every release also includes `SHA256SUMS`. The built-in updater separately
checks an Ed25519 signature before it installs a version.

## Team roles

- **Committers and reviewers:** [Javier Cordero](https://github.com/javicordero).
  Changes from other contributors arrive as pull requests and are reviewed
  before they are merged.
- **Approvers:** [Javier Cordero](https://github.com/javicordero). Each release
  is approved by hand before it is signed.

## Privacy policy

Capturador has no accounts, telemetry or crash reporting, and its author runs
no server that receives data from it. Captures, history and preferences stay
on the computer. It connects to other systems only for this:

- **Updates.** Copies installed with the Windows installer, or per user from
  the Linux tarball, ask GitHub for a new version shortly after starting and
  every six hours, and download it when there is one. Turn off automatic
  checks in **Settings → General** to stop these requests. Ordinary source
  builds and the Linux AppImage do not check for updates.

These requests carry no captures, file names or identifiers created by
Capturador. As with any connection, GitHub sees your IP address and handles
its part under the
[GitHub Privacy Statement](https://docs.github.com/site-policy/privacy-policies/github-privacy-statement).

## Changes to your system

The Windows installer works per user, without administrator rights. If Windows
keeps Print Screen for Snipping Tool, the installer can take that key over
only when the matching task stays checked; it saves the previous value and
the uninstaller restores it when it is still the value Capturador wrote.
Start at login is optional and is chosen in the app. Uninstall Capturador from
**Settings → Apps → Installed apps**.

## Report a problem

If a signed file looks wrong or behaves unexpectedly, open an
[issue](https://github.com/javicordero/capturador/issues).
