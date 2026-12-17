#!/usr/bin/env python3
"""Desde la raíz:
cargo build --locked
dbus-run-session --config-file=tests/toast-bus.conf -- python tests/toast_linux.py

Requiere KWin Wayland, Xwayland y python-xlib. Escritorio virtual de 1920×1080
al 100 %. Solo observa la geometría: no mueve ni redimensiona ninguna ventana.
"""
from contextlib import contextmanager
import os
import re
import subprocess as sp
import tempfile
import time
from pathlib import Path

from Xlib import X, display

APP = "target/debug/capturador"
HEIGHTS = [256, 520, 784, 1048, 784, 520, 256]


@contextmanager
def process(args, **kwargs):
    with sp.Popen(args, **kwargs) as child:
        try:
            yield child
        finally:
            child.terminate()
            try:
                child.wait(3)
            except sp.TimeoutExpired:
                child.kill()


def check_x11():
    with process(["Xwayland", "-geometry", "1920x1080", "-noreset",
                  "-nolisten", "tcp", "-displayfd", "1"], stdout=sp.PIPE) as server:
        name = ":" + str(int(server.stdout.readline()))
        env = dict(os.environ, DISPLAY=name, XDG_SESSION_TYPE="x11")
        del env["WAYLAND_DISPLAY"]
        x = display.Display(name)
        root = x.screen().root
        with process([APP], env=env) as app:
            for height in HEIGHTS + [None]:
                expected = (1546, 1064 - height, 358, height) if height else None
                deadline = time.monotonic() + 4
                while True:
                    actual = None
                    for window in root.query_tree().children:
                        if ("Aviso" in (window.get_wm_name() or "")
                                and window.get_attributes().map_state == X.IsViewable):
                            g = window.get_geometry()
                            actual = (g.x, g.y, g.width, g.height)
                    assert app.poll() is None
                    if actual == expected:
                        print("X11:", actual)
                        break
                    assert time.monotonic() < deadline, (expected, actual)
                    # El primer ajuste puede durar un solo fotograma al crear la ventana.
                    time.sleep(0.005)
        x.close()


def check_wayland():
    # Comprobar la respuesta del compositor, no solo el set_size del cliente.
    with tempfile.TemporaryFile() as log:
        with process([APP], env=dict(os.environ, WAYLAND_DEBUG="client"), stderr=log) as app:
            try:
                app.wait(timeout=11)
            except sp.TimeoutExpired:
                pass
            else:
                raise AssertionError(f"Capturador salió antes de tiempo: {app.returncode}")
        log.seek(0)
        trace = log.read().decode(errors="replace")
    match = re.search(
        r'get_layer_surface\(new id (zwlr_layer_surface_v1[#@]\d+), '
        r'(wl_surface[#@]\d+), .*"capturador-aviso"', trace
    )
    assert match, trace[-1000:]
    surface, content = match.groups()
    events = [line.split(surface + ".")[1] for line in trace.splitlines() if surface + "." in line]
    assert "set_anchor(10)" in events and "set_margin(0, 16, 16, 0)" in events
    sizes = []
    for event in events:
        if m := re.fullmatch(r"configure\(\d+, (\d+), (\d+)\)", event):
            size = (int(m[1]), int(m[2]))
            if not sizes or sizes[-1] != size:
                sizes.append(size)
    expected = [(358, h) for h in HEIGHTS]
    assert sizes == expected and events[-1] == "destroy()", events

    # Además del configure, verificar los búferes que Rune entrega a KWin
    # (DMA-BUF de Mesa o memoria compartida, escala 1).
    buffers = {}
    frames = []
    pending = None
    for line in trace.splitlines():
        if m := re.search(r"create_(immed|buffer)\(new id (wl_buffer[#@]\d+), (\d+), (\d+), (\d+)", line):
            fields = m.groups()[2:]
            dims = fields[1:] if m[1] == "buffer" else fields[:2]
            buffers[m[2]] = tuple(map(int, dims))
        if content + ".attach(" in line:
            pending = buffers.get(line.split(".attach(")[1].split(",")[0])
        if content + ".commit()" in line and pending:
            if not frames or frames[-1] != pending:
                frames.append(pending)
            pending = None
    print("Wayland:", frames)
    assert frames == expected, frames


def main():
    with tempfile.TemporaryDirectory() as home:
        for key in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XAUTHORITY",
                    "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME"):
            os.environ.pop(key, None)
        os.environ.update(HOME=home, TMPDIR=home, XDG_RUNTIME_DIR=home,
                          XDG_SESSION_TYPE="wayland", CAPTURADOR_DEMO="1",
                          CAPTURADOR_DEMO_TOAST="stack")
        with process(["kwin_wayland", "--virtual", "--width", "1920", "--height", "1080",
                      "--no-lockscreen", "--no-kactivities", "--no-global-shortcuts",
                      "--socket", "toast-test"]) as kwin:
            os.environ["WAYLAND_DISPLAY"] = "toast-test"
            deadline = time.monotonic() + 10
            while not (Path(home) / "toast-test").exists():
                assert kwin.poll() is None and time.monotonic() < deadline
                time.sleep(0.05)
            check_x11()
            check_wayland()


if __name__ == "__main__":
    main()