#!/usr/bin/env bash
# Execute a clipboard test in an isolated virtual compositor, not the user's session.
set -euo pipefail
cd "$(dirname "$0")/../.."
test_exe=$(cargo test --locked --no-run --message-format=json | python3 -c '
import json,sys
for line in sys.stdin:
    obj = json.loads(line)
    if obj.get("executable") and obj["target"]["name"] == "capturador" and obj["profile"]["test"]:
        print(obj["executable"])')
test -x "$test_exe"
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
export HOME=$root XDG_RUNTIME_DIR=$root/run XDG_CONFIG_HOME=$root/config XDG_CACHE_HOME=$root/cache XDG_DATA_HOME=$root/data
mkdir -m 700 "$XDG_RUNTIME_DIR"
unset DISPLAY WAYLAND_DISPLAY SESSION_MANAGER DBUS_SESSION_BUS_ADDRESS WAYLAND_SOCKET
cat > "$root/check" <<'SCRIPT'
#!/bin/bash
set -eu
export WAYLAND_DISPLAY=capturador-test
test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
"$TEST_EXE" wayland_multi_format_roundtrip --ignored --nocapture
touch "$HOME/ok"
SCRIPT
chmod +x "$root/check"
export TEST_EXE=$test_exe
timeout 30 dbus-run-session -- kwin_wayland --virtual --width 1024 --height 768 --no-lockscreen --no-global-shortcuts --socket capturador-test --exit-with-session "$root/check"
test -f "$root/ok"
