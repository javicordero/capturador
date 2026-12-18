#!/usr/bin/env python3
"""Mide arranque, CPU y memoria de Capturador en un KWin Wayland virtual.

Uso (desde la raíz, con el binario release ya compilado):

    python3 scripts/medir-linux.py --repeticiones 6 --reposo 90 \
        > docs/resultados/rendimiento-linux.jsonl

Cada muestra usa un perfil XDG vacío y un scope de usuario systemd nuevo con
MemoryAccounting=yes. KWin corre con el backend virtual (1920x1080, escala
1,25, 60 Hz) y un bus D-Bus privado para no tocar la sesión real. RUNE_CPU_FIRST
se desactiva para que Rune publique la marca de presentación; sin ella no se
considera arranque medido. La primera muestra es de calentamiento.
"""

import argparse
import json
import os
import shutil
import signal
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def start_private_bus():
    lines = sp.check_output(
        ["dbus-daemon", "--session", "--fork", "--print-address=1", "--print-pid=1"],
        text=True,
    ).splitlines()
    return lines[0].strip(), int(lines[1].strip())


def wait_for(path, timeout, proc=None):
    deadline = time.monotonic() + timeout
    while not path.exists() and time.monotonic() < deadline:
        if proc is not None and proc.poll() is not None:
            raise RuntimeError(f"el proceso terminó antes de crear {path}")
        time.sleep(0.05)
    if not path.exists():
        raise RuntimeError(f"no apareció {path}")


def read_pid_status(pid):
    values = {}
    try:
        for line in Path(f"/proc/{pid}/status").read_text().splitlines():
            if line.startswith(("VmRSS:", "VmHWM:")):
                key, raw = line.split(":", 1)
                values[key] = int(raw.split()[0]) / 1024
    except OSError:
        pass
    return values


def parse_startup(diag_path):
    text = diag_path.read_text() if diag_path.exists() else ""
    for line in text.splitlines():
        prefix = "[startup] primer_frame_real "
        if line.startswith(prefix) and "(frame.first.presented)" in line:
            return float(line.split()[2])
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--repeticiones", type=int, default=6)
    parser.add_argument("--reposo", type=int, default=90)
    parser.add_argument("--bin", default=str(ROOT / "target/release/capturador"))
    parser.add_argument("--etiqueta", default="capturador")
    args = parser.parse_args()

    binary = Path(args.bin).resolve()
    if not binary.exists():
        sys.exit(f"no existe el binario: {binary}")

    host_env = dict(os.environ)
    host_runtime = host_env["XDG_RUNTIME_DIR"]
    base = Path(tempfile.mkdtemp(prefix="capturador-medir-"))
    run_dir = base / "kwin-run"
    run_dir.mkdir(mode=0o700)

    bus_addr, bus_pid = start_private_bus()
    kwin_env = dict(host_env)
    kwin_env.update(
        XDG_RUNTIME_DIR=str(run_dir),
        WAYLAND_DISPLAY="wayland-test",
        DBUS_SESSION_BUS_ADDRESS=bus_addr,
        XDG_CONFIG_HOME=str(base / "kwin-config"),
        XDG_DATA_HOME=str(base / "kwin-data"),
        XDG_CACHE_HOME=str(base / "kwin-cache"),
    )
    kwin_env.pop("DISPLAY", None)
    kwin_log = open(base / "kwin.log", "wb")
    kwin = sp.Popen(
        [
            "kwin_wayland",
            "--virtual",
            "--width",
            "1920",
            "--height",
            "1080",
            "--scale",
            "1.25",
            "--socket",
            "wayland-test",
            "--no-global-shortcuts",
            "--no-lockscreen",
        ],
        env=kwin_env,
        stdout=kwin_log,
        stderr=sp.STDOUT,
    )
    try:
        sock = run_dir / "wayland-test"
        wait_for(sock, 15, kwin)
        for sample in range(args.repeticiones):
            sample_dir = base / f"muestra-{sample}"
            runtime = sample_dir / "runtime"
            profile = sample_dir / "profile"
            runtime.mkdir(parents=True, mode=0o700)
            profile.mkdir(parents=True)
            diag = sample_dir / "diag.txt"
            unit = f"{args.etiqueta}-{os.getpid()}-{time.monotonic_ns()}"
            scope = unit + ".scope"
            command = [
                "systemd-run",
                "--user",
                "--scope",
                "--quiet",
                "--unit=" + unit,
                "-p",
                "MemoryAccounting=yes",
                "--",
                "env",
                "DBUS_SESSION_BUS_ADDRESS=" + bus_addr,
                "WAYLAND_DISPLAY=" + str(sock),
                "XDG_RUNTIME_DIR=" + str(runtime),
                "XDG_CONFIG_HOME=" + str(profile / "config"),
                "XDG_DATA_HOME=" + str(profile / "data"),
                "XDG_CACHE_HOME=" + str(profile / "cache"),
                "RUNE_CPU_FIRST=off",
                "LANG=es_ES.UTF-8",
                "CAPTURADOR_DIAG=1",
                "CAPTURADOR_DIAG_FILE=" + str(diag),
                str(binary),
            ]
            app_log = open(sample_dir / "app.log", "wb")
            started = time.monotonic()
            proc = sp.Popen(command, env=host_env, stdout=app_log, stderr=sp.STDOUT)
            try:
                # Espera a que exista el cgroup y a que se haya presentado el
                # primer fotograma, sin esperar más de dos segundos a la marca.
                group = ""
                deadline = time.monotonic() + 15
                while time.monotonic() < deadline:
                    if proc.poll() is not None:
                        raise RuntimeError("Capturador terminó antes de arrancar")
                    group = sp.check_output(
                        [
                            "systemctl",
                            "--user",
                            "show",
                            "-p",
                            "ControlGroup",
                            "--value",
                            scope,
                        ],
                        env=host_env,
                        text=True,
                    ).strip()
                    if group:
                        break
                    time.sleep(0.01)
                if not group:
                    raise RuntimeError("no se resolvió el cgroup del scope")
                cg = Path("/sys/fs/cgroup" + group)
                while time.monotonic() - started < args.reposo:
                    if proc.poll() is not None:
                        raise RuntimeError("Capturador terminó durante la medición")
                    time.sleep(0.05)
                current = int((cg / "memory.current").read_text())
                peak = int((cg / "memory.peak").read_text())
                cpu_usec = 0
                for line in (cg / "cpu.stat").read_text().splitlines():
                    if line.startswith("usage_usec "):
                        cpu_usec = int(line.split()[1])
                process_mem = {}
                for pid in (cg / "cgroup.procs").read_text().split():
                    status = read_pid_status(int(pid))
                    if "VmRSS" in status:
                        process_mem = status
                        break
                startup_ms = parse_startup(diag)
                row = {
                    "muestra": sample,
                    "calentamiento": sample == 0,
                    "arranque_ms": startup_ms,
                    "cpu_ms": round(cpu_usec / 1000, 3),
                    "memoria_actual_mib": round(current / 2**20, 4),
                    "memoria_pico_mib": round(peak / 2**20, 4),
                    "rss_mib": round(process_mem.get("VmRSS", 0), 4),
                    "rss_pico_mib": round(process_mem.get("VmHWM", 0), 4),
                    "reposo_s": args.reposo,
                }
                print(json.dumps(row), flush=True)
            finally:
                sp.run(
                    ["systemctl", "--user", "stop", scope],
                    env=host_env,
                    stdout=sp.DEVNULL,
                    stderr=sp.DEVNULL,
                )
                try:
                    proc.wait(timeout=5)
                except sp.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=5)
                app_log.close()
    finally:
        kwin.terminate()
        try:
            kwin.wait(timeout=3)
        except sp.TimeoutExpired:
            kwin.kill()
        try:
            os.kill(bus_pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        shutil.rmtree(base, ignore_errors=True)


if __name__ == "__main__":
    main()
