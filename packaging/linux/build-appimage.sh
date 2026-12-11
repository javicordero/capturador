#!/bin/sh
# Builds a Capturador AppImage on Linux.
#
# Stages an AppDir (binary, desktop file, hicolor icons, AppStream metadata),
# then runs linuxdeploy (if installed) to bundle the shared libraries and
# appimagetool to produce the .AppImage. With --appdir-only it stops after
# staging, which is the only mode that also works outside Linux.
#
# Usage:
#   packaging/linux/build-appimage.sh
#   packaging/linux/build-appimage.sh --skip-build
#   packaging/linux/build-appimage.sh --binary path/to/capturador
#   packaging/linux/build-appimage.sh --appdir-only
#   packaging/linux/build-appimage.sh --output dir
#
# Tools: linuxdeploy and appimagetool in PATH (or LINUXDEPLOY / APPIMAGETOOL).
# This script is not tested on Windows and does not build the real binary here.

set -eu

LINUX_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
. "$LINUX_DIR/common.sh"

usage() {
    awk 'NR > 1 && /^#/ { sub(/^# ?/, ""); print; next } NR > 1 { exit }' "$0"
}

OUTPUT_DIR=$LINUX_DIR/out
BINARY=
SKIP_BUILD=0
APPDIR_ONLY=0

while [ $# -gt 0 ]; do
    case $1 in
        --binary)
            [ $# -ge 2 ] || die "--binary needs a path"
            BINARY=$2
            shift 2
            ;;
        --output)
            [ $# -ge 2 ] || die "--output needs a directory"
            OUTPUT_DIR=$2
            shift 2
            ;;
        --skip-build)
            SKIP_BUILD=1
            shift
            ;;
        --appdir-only)
            APPDIR_ONLY=1
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *) die "unknown option: $1 (see --help)" ;;
    esac
done

if [ "$APPDIR_ONLY" -eq 0 ] && [ "$(uname -s)" != Linux ]; then
    die "AppImage creation needs Linux; use --appdir-only to just stage the AppDir"
fi

VERSION=$(app_version)
TARGET_DIR=${CARGO_TARGET_DIR:-$REPO_ROOT/target}
if [ -z "$BINARY" ]; then
    BINARY=$TARGET_DIR/release/$APP_NAME
    if [ "$SKIP_BUILD" -eq 0 ]; then
        note "Building $APP_NAME $VERSION: cargo build --release --locked"
        (cd "$REPO_ROOT" && cargo build --release --locked)
    elif [ ! -f "$BINARY" ]; then
        die "--skip-build: $BINARY does not exist"
    fi
fi
[ -f "$BINARY" ] || die "binary not found: $BINARY"
check_elf "$BINARY"

APPDIR=$OUTPUT_DIR/Capturador.AppDir
rm -rf "$APPDIR"
install_binary "$APPDIR" "$BINARY"
install_metadata "$APPDIR"

# The AppImage spec expects the desktop file and an icon named like Icon= at
# the AppDir root, plus .DirIcon for file managers.
cp "$LINUX_DIR/$APP_ID.desktop" "$APPDIR/$APP_ID.desktop"
cp "$LINUX_DIR/icons/hicolor/512x512/apps/$APP_NAME.png" "$APPDIR/$APP_NAME.png"
cp "$LINUX_DIR/icons/hicolor/512x512/apps/$APP_NAME.png" "$APPDIR/.DirIcon"

if [ "$APPDIR_ONLY" -eq 1 ]; then
    note "AppDir ready: $APPDIR"
    exit 0
fi

LINUXDEPLOY=${LINUXDEPLOY:-$(command -v linuxdeploy || true)}
APPIMAGETOOL=${APPIMAGETOOL:-$(command -v appimagetool || true)}
if [ -z "$LINUXDEPLOY" ] && [ -z "$APPIMAGETOOL" ]; then
    die "linuxdeploy and appimagetool not found.
  Install both in PATH (https://github.com/linuxdeploy/linuxdeploy,
  https://github.com/AppImage/appimagetool), or use --appdir-only."
fi

if [ -n "$LINUXDEPLOY" ]; then
    note "Bundling shared libraries with $LINUXDEPLOY"
    "$LINUXDEPLOY" --appdir "$APPDIR" \
        --desktop-file "$APPDIR/$APP_ID.desktop" \
        --icon-file "$APPDIR/$APP_NAME.png"
else
    warn "linuxdeploy not found: the AppImage will use the system libraries"
fi

if [ -z "$APPIMAGETOOL" ]; then
    die "appimagetool not found; install it or use --appdir-only"
fi

ARCH=$(appimage_arch)
APPIMAGE=$OUTPUT_DIR/Capturador-${VERSION}-${ARCH}.AppImage
rm -f "$APPIMAGE" "$APPIMAGE.sha256"
ARCH=$ARCH "$APPIMAGETOOL" "$APPDIR" "$APPIMAGE"
chmod +x "$APPIMAGE"
( cd "$OUTPUT_DIR" && sha256sum "$(basename "$APPIMAGE")" > "$(basename "$APPIMAGE").sha256" )

note ""
note "AppImage: $APPIMAGE"
note "  bytes:  $(wc -c < "$APPIMAGE" | tr -d ' ')"
note "  sha256: $(cut -d' ' -f1 "$APPIMAGE.sha256")"
note "  run:    chmod +x \"$APPIMAGE\" && \"$APPIMAGE\" (FUSE) or --appimage-extract-and-run"
exit 0
