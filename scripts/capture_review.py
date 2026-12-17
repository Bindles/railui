#!/usr/bin/env python3
"""Capture default-size railui runtime and Studio screenshots for visual review.

The script runs each app as an X11 client under an isolated headless Sway +
Xwayland session, injects pointer events with XTest (via ctypes), and grabs the
whole output with grim. The output resolution equals the app's default window
size, so each PNG is the app at 1240x800 (runtime) or 1400x900 (Studio).

Prerequisites:
  - Linux tools: sway, swaymsg, Xwayland, grim, python3, libX11, libXtst
  - Built binaries: cargo build -p roadmap -p railui-studio
  - Nothing touches the current desktop or examples/ files. Each state uses a
    fresh temporary project copy and cleans up its processes and temp dirs.

Usage:
  python3 scripts/capture_review.py
  python3 scripts/capture_review.py --only runtime-new,studio-selected
  python3 scripts/capture_review.py --output-dir /tmp/review-shots
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.util
import json
import os
import shlex
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

RUNTIME_SIZE = (1240, 800)
STUDIO_SIZE = (1400, 900)

ALL_STATES = [
    "runtime-new",
    "runtime-edit",
    "runtime-error",
    "studio-selected",
    "studio-drag",
    "studio-resize",
    "studio-conflict",
]

STATE_FILES = {
    "runtime-new": "runtime-new-1240x800.png",
    "runtime-edit": "runtime-edit-1240x800.png",
    "runtime-error": "runtime-error-1240x800.png",
    "studio-selected": "studio-selected-1400x900.png",
    "studio-drag": "studio-drag-1400x900.png",
    "studio-resize": "studio-resize-1400x900.png",
    "studio-conflict": "studio-conflict-1400x900.png",
}

# Studio page geometry at 1400x900 (see crates/railui-studio/src/canvas.rs):
# left panel 240 + 16 padding, top bar 48 + 12 padding, page width 828
# (34.5 px columns), 32 px rows. Coordinates below are window pixels for the
# posts.list search-1 node (rect x=1 y=0 w=8 h=2).
STUDIO_SEARCH_CENTER = (430, 92)
STUDIO_SEARCH_DRAG_START = (350, 86)
STUDIO_SEARCH_DRAG_TARGET = (488, 630)  # preview lands at x=5, y=17
STUDIO_SEARCH_EAST_HANDLE = (566, 92)
STUDIO_SEARCH_RESIZE_TARGET = (640, 92)

# Runtime tasks.new Save button at 1240x800 (sidebar 220, content padding 16,
# header 56 + page padding 16). Save node rect x=1 y=14 w=4 h=2.
RUNTIME_SAVE_CLICK = (300, 552)


def log(message: str) -> None:
    print(f"[capture_review] {message}", flush=True)


def png_size(path: Path) -> tuple[int, int]:
    with path.open("rb") as handle:
        header = handle.read(24)
    if len(header) < 24 or header[:8] != b"\x89PNG\r\n\x1a\n":
        raise RuntimeError(f"not a PNG: {path}")
    return struct.unpack(">II", header[16:24])


def wait_for(predicate, timeout: float, interval: float = 0.05, message: str = "condition"):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(interval)
    raise TimeoutError(f"timed out after {timeout:.1f}s waiting for {message}")


def wait_for_log(path: Path, needle: str, proc: subprocess.Popen, timeout: float = 25.0) -> str:
    def check():
        if proc.poll() is not None:
            text = path.read_text(errors="replace") if path.exists() else ""
            raise RuntimeError(
                f"process exited with code {proc.returncode} before `{needle}`:\n{text[-4000:]}"
            )
        if not path.exists():
            return None
        text = path.read_text(errors="replace")
        return text if needle in text else None

    try:
        return wait_for(check, timeout, 0.05, f"log line `{needle}`")
    except TimeoutError:
        text = path.read_text(errors="replace") if path.exists() else ""
        raise RuntimeError(f"missing `{needle}` in {path}:\n{text[-4000:]}") from None


def copy_project(src: Path, dst: Path, include_migrations: bool) -> None:
    dst.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src / "schema.json", dst / "schema.json")
    shutil.copytree(src / "screens", dst / "screens")
    if include_migrations:
        shutil.copytree(src / "migrations", dst / "migrations")
        # Remove the runtime seed database if a checkout happens to contain one.
        for name in ("railui.db", "railui.db-wal", "railui.db-shm"):
            path = dst / name
            if path.exists():
                path.unlink()


def copy_studio_project(src: Path, dst: Path) -> None:
    dst.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src / "schema.json", dst / "schema.json")
    shutil.copytree(src / "screens", dst / "screens")


class X11Input:
    """Small XTest wrapper so the script needs no xdotool dependency."""

    def __init__(self, display_name: str):
        self.x11 = ctypes.CDLL(ctypes.util.find_library("X11") or "libX11.so.6")
        self.xtst = ctypes.CDLL(ctypes.util.find_library("Xtst") or "libXtst.so.6")
        self.x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        self.x11.XOpenDisplay.restype = ctypes.c_void_p
        self.x11.XFlush.argtypes = [ctypes.c_void_p]
        self.x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
        self.x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
        self.xtst.XTestFakeMotionEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xtst.XTestFakeMotionEvent.restype = ctypes.c_int
        self.xtst.XTestFakeButtonEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xtst.XTestFakeButtonEvent.restype = ctypes.c_int
        self.display = self.x11.XOpenDisplay(display_name.encode())
        if not self.display:
            raise RuntimeError(f"could not open X display {display_name}")

    def sync(self) -> None:
        self.x11.XSync(self.display, 0)

    def motion(self, x: int, y: int, settle: float = 0.04) -> None:
        # Screen 0 is the only Xwayland screen. Passing -1 does not move the
        # pointer reliably under Xwayland in this setup.
        if not self.xtst.XTestFakeMotionEvent(self.display, 0, int(x), int(y), 0):
            raise RuntimeError(f"XTestFakeMotionEvent({x}, {y}) failed")
        self.sync()
        # Sway/Xwayland can deliver the pointer position a little after the
        # XTest call returns, so callers that press a button wait briefly.
        time.sleep(settle)

    def button(self, down: bool) -> None:
        if not self.xtst.XTestFakeButtonEvent(self.display, 1, 1 if down else 0, 0):
            raise RuntimeError("XTestFakeButtonEvent failed")
        self.sync()
        time.sleep(0.06)

    def click(self, x: int, y: int) -> None:
        self.motion(x, y, settle=0.25)
        self.button(True)
        time.sleep(0.06)
        self.button(False)
        time.sleep(0.06)

    def drag(self, start: tuple[int, int], end: tuple[int, int], steps: int = 8) -> None:
        """Press at start, move to end, and leave the button held."""
        self.motion(*start, settle=0.25)
        self.button(True)
        x0, y0 = start
        x1, y1 = end
        for step in range(1, steps + 1):
            t = step / steps
            self.motion(round(x0 + (x1 - x0) * t), round(y0 + (y1 - y0) * t), settle=0.04)
        time.sleep(0.1)

    def close(self) -> None:
        if self.display:
            self.x11.XCloseDisplay(self.display)
            self.display = None


class Desktop:
    """One isolated headless Sway + Xwayland session at a fixed output size."""

    def __init__(self, width: int, height: int, base_dir: Path):
        self.width = width
        self.height = height
        self.dir = base_dir / f"desktop-{width}x{height}"
        self.dir.mkdir(parents=True, exist_ok=True)
        self.runtime_dir = self.dir / "xdg"
        self.runtime_dir.mkdir(mode=0o700)
        self.log_path = self.dir / "sway.log"
        self.procs: list[tuple[str, subprocess.Popen, Path]] = []
        self.wayland_socket = ""
        self.display = ""
        self.env: dict[str, str] = {}

    def __enter__(self):
        try:
            self._start()
        except Exception:
            self._stop()
            raise
        return self

    def __exit__(self, exc_type, exc, tb):
        self._stop()
        return False

    def _start(self) -> None:
        config = self.dir / "sway.conf"
        config.write_text(
            "xwayland enable\n"
            "default_border none\n"
            "gaps inner 0\n"
            "gaps outer 0\n"
            f"output * resolution {self.width}x{self.height}\n"
        )
        env = os.environ.copy()
        env.pop("WAYLAND_DISPLAY", None)
        env.pop("WAYLAND_SOCKET", None)
        env.pop("SWAYSOCK", None)
        env["XDG_RUNTIME_DIR"] = str(self.runtime_dir)
        env["WLR_BACKENDS"] = "headless"
        env["WLR_LIBINPUT_NO_DEVICES"] = "1"
        env["WLR_RENDERER"] = "pixman"
        sway_log = self.log_path.open("wb")
        sway = subprocess.Popen(
            ["sway", "--unsupported-gpu", "-c", str(config)],
            env=env,
            stdout=sway_log,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        self.sway_log_handle = sway_log
        self.procs.append(("sway", sway, self.log_path))

        def find_sockets():
            waylands = [
                entry.name
                for entry in self.runtime_dir.iterdir()
                if entry.name.startswith("wayland-") and entry.is_socket()
            ]
            ipc = [
                entry
                for entry in self.runtime_dir.iterdir()
                if entry.name.startswith("sway-ipc.") and entry.is_socket()
            ]
            return (waylands, ipc) if waylands and ipc else None

        try:
            waylands, ipc = wait_for(find_sockets, 10.0, 0.05, "sway sockets")
        except TimeoutError:
            self._dump_log(self.log_path)
            raise
        self.wayland_socket = waylands[0]
        self.ipc_socket = ipc[0]
        self.env = env.copy()
        self.env["WAYLAND_DISPLAY"] = self.wayland_socket
        self.env["SWAYSOCK"] = str(self.ipc_socket)

        # Ask Sway's own session environment for the DISPLAY it gave Xwayland.
        display_file = self.dir / "display"
        command = (
            "sh -c 'printf %s \"$DISPLAY\" > \"$1\"' sh "
            + shlex.quote(str(display_file))
        )
        subprocess.run(
            ["swaymsg", "exec", "--", command],
            env=self.env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=5,
            check=False,
        )

        def read_display():
            if not display_file.exists():
                return None
            value = display_file.read_text(errors="replace").strip()
            if not value.startswith(":"):
                return None
            # Wait for the X11 socket to exist before returning.
            number = value.lstrip(":")
            if not Path(f"/tmp/.X11-unix/X{number}").exists():
                return None
            return value

        try:
            self.display = wait_for(read_display, 10.0, 0.05, "Xwayland display")
        except TimeoutError:
            self._dump_log(self.log_path)
            raise

        # Verify XOpenDisplay works (libX11 is also needed for XTest).
        def can_open():
            try:
                probe = X11Input(self.display)
            except Exception:
                return None
            probe.close()
            return True

        wait_for(can_open, 10.0, 0.1, f"XOpenDisplay({self.display})")

    def _stop(self) -> None:
        for name, proc, _ in reversed(self.procs):
            terminate_process(name, proc)
        log_handle = getattr(self, "sway_log_handle", None)
        if log_handle is not None:
            try:
                log_handle.close()
            except Exception:
                pass

    def _dump_log(self, path: Path) -> None:
        if path.exists():
            log(f"--- {path.name} ---\n{path.read_text(errors='replace')[-4000:]}")

    def launch_app(
        self,
        name: str,
        argv: list[str],
        cwd: Path,
        extra_env: dict[str, str] | None = None,
    ) -> tuple[subprocess.Popen, Path]:
        env = os.environ.copy()
        env.pop("WAYLAND_DISPLAY", None)
        env.pop("WAYLAND_SOCKET", None)
        env["DISPLAY"] = self.display
        env["XDG_RUNTIME_DIR"] = str(self.runtime_dir)
        env["RAILUI_TRACE"] = "1"
        env["RAILUI_SMOKE"] = "1"
        if extra_env:
            env.update(extra_env)
        log_path = self.dir / f"{name}.log"
        handle = log_path.open("wb")
        proc = subprocess.Popen(
            argv,
            cwd=cwd,
            env=env,
            stdout=handle,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        self.procs.append((name, proc, log_path))
        wait_for_log(log_path, "first render", proc)
        # Give the compositor one or two frames to present the painted frame.
        time.sleep(0.8)
        handle.close()
        return proc, log_path

    def grim(self, path: Path) -> None:
        result = subprocess.run(
            ["grim", str(path)],
            env=self.env,
            capture_output=True,
            text=True,
            timeout=10,
        )
        if result.returncode != 0:
            raise RuntimeError(f"grim failed ({result.returncode}): {result.stderr}")
        if not path.exists():
            raise RuntimeError(f"grim produced no file: {path}")
        size = png_size(path)
        if size != (self.width, self.height):
            raise RuntimeError(
                f"screenshot {path.name} is {size[0]}x{size[1]}, expected {self.width}x{self.height}"
            )
        if path.stat().st_size < 4000:
            raise RuntimeError(f"screenshot {path.name} is suspiciously small ({path.stat().st_size} bytes)")

    def x11(self) -> X11Input:
        return X11Input(self.display)


def terminate_process(name: str, proc: subprocess.Popen, timeout: float = 3.0) -> None:
    if proc.poll() is not None:
        return
    try:
        os.killpg(proc.pid, signal.SIGTERM)
    except ProcessLookupError:
        return
    except Exception:
        try:
            proc.terminate()
        except Exception:
            pass
    try:
        proc.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except Exception:
            try:
                proc.kill()
            except Exception:
                pass
        try:
            proc.wait(timeout=2.0)
        except Exception:
            pass


def clean_project_database(project: Path) -> None:
    for name in ("railui.db", "railui.db-wal", "railui.db-shm"):
        path = project / name
        if path.exists():
            path.unlink()


def warm_up_pointer(desktop: Desktop, x: int, y: int) -> None:
    """Click a harmless point first.

    Under rootless Xwayland in headless Sway, the very first pointer click is
    not delivered to the client as an action. Warming up on a neutral area
    (window chrome/padding with no click handler) makes later clicks and drags
    reliable.
    """
    x11 = desktop.x11()
    try:
        x11.motion(x, y, settle=0.3)
        x11.button(True)
        time.sleep(0.1)
        x11.button(False)
        time.sleep(0.25)
    finally:
        x11.close()


def capture_runtime_state(
    state: str,
    desktop: Desktop,
    temp_root: Path,
    runtime_bin: Path,
    output_dir: Path,
) -> Path:
    project = temp_root / state / "roadmap"
    copy_project(REPO_ROOT / "examples" / "roadmap", project, include_migrations=True)
    clean_project_database(project)
    env = {
        "RAILUI_PROJECT_DIR": str(project),
        "RAILUI_NO_WATCH": "1",
    }
    if state == "runtime-new":
        env["RAILUI_START_SCREEN"] = "tasks.new"
    elif state == "runtime-edit":
        env["RAILUI_START_SCREEN"] = "tasks.edit"
    elif state == "runtime-error":
        env["RAILUI_START_SCREEN"] = "tasks.new"

    proc, log_path = desktop.launch_app(
        state,
        [str(runtime_bin)],
        cwd=project,
        extra_env=env,
    )
    warm_up_pointer(desktop, 60, 24)
    if state == "runtime-error":
        x11 = desktop.x11()
        try:
            x11.click(*RUNTIME_SAVE_CLICK)
        finally:
            x11.close()
        # Let the validation banner and per-field errors paint.
        time.sleep(0.7)
    if proc.poll() is not None:
        desktop._dump_log(log_path)
        raise RuntimeError(f"{state}: runtime exited early with {proc.returncode}")

    target = output_dir / STATE_FILES[state]
    desktop.grim(target)
    log(f"captured {target.name} ({desktop.width}x{desktop.height})")
    return target


def capture_studio_state(
    state: str,
    desktop: Desktop,
    temp_root: Path,
    studio_bin: Path,
    output_dir: Path,
) -> Path:
    project = temp_root / state / "shop"
    copy_studio_project(REPO_ROOT / "examples" / "shop", project)
    proc, log_path = desktop.launch_app(
        state,
        [str(studio_bin), str(project), "--screen", "posts.list"],
        cwd=project,
        extra_env={},
    )
    warm_up_pointer(desktop, 500, 25)
    x11 = desktop.x11()
    try:
        if state == "studio-selected":
            x11.click(*STUDIO_SEARCH_CENTER)
            time.sleep(0.35)
        elif state == "studio-drag":
            x11.motion(*STUDIO_SEARCH_DRAG_START, settle=0.25)
            x11.button(True)
            x0, y0 = STUDIO_SEARCH_DRAG_START
            x1, y1 = STUDIO_SEARCH_DRAG_TARGET
            for step in range(1, 9):
                t = step / 8
                x11.motion(round(x0 + (x1 - x0) * t), round(y0 + (y1 - y0) * t))
            time.sleep(0.3)
        elif state == "studio-resize":
            x11.click(*STUDIO_SEARCH_CENTER)
            time.sleep(0.35)
            x11.motion(*STUDIO_SEARCH_EAST_HANDLE, settle=0.25)
            x11.button(True)
            x0, y0 = STUDIO_SEARCH_EAST_HANDLE
            x1, y1 = STUDIO_SEARCH_RESIZE_TARGET
            for step in range(1, 9):
                t = step / 8
                x11.motion(round(x0 + (x1 - x0) * t), round(y0 + (y1 - y0) * t))
            time.sleep(0.3)
        elif state == "studio-conflict":
            # Commit the same move as the drag state so Studio has local
            # unsaved edits, then change the file externally.
            x11.drag(STUDIO_SEARCH_DRAG_START, STUDIO_SEARCH_DRAG_TARGET)
            x11.button(False)
            time.sleep(0.4)
            # Edit the same screen externally; the 300 ms poll detects conflict.
            screen_path = project / "screens" / "posts.list.json"
            data = json.loads(screen_path.read_text())
            data["title"] = "Posts edited externally"
            screen_path.write_text(json.dumps(data, indent=2) + "\n")
            time.sleep(1.2)
        else:
            raise ValueError(f"unknown state {state}")

        if proc.poll() is not None:
            desktop._dump_log(log_path)
            raise RuntimeError(f"{state}: studio exited early with {proc.returncode}")
        target = output_dir / STATE_FILES[state]
        desktop.grim(target)
        log(f"captured {target.name} ({desktop.width}x{desktop.height})")
        return target
    finally:
        # Release any held pointer button before the session closes.
        try:
            x11.button(False)
        except Exception:
            pass
        x11.close()


def capture_state(
    state: str,
    desktop_cls,
    temp_root: Path,
    runtime_bin: Path,
    studio_bin: Path,
    output_dir: Path,
) -> Path:
    runtime = state.startswith("runtime-")
    width, height = RUNTIME_SIZE if runtime else STUDIO_SIZE
    state_dir = temp_root / state
    state_dir.mkdir(exist_ok=True)
    with desktop_cls(width, height, state_dir) as desktop:
        if runtime:
            return capture_runtime_state(state, desktop, temp_root, runtime_bin, output_dir)
        return capture_studio_state(state, desktop, temp_root, studio_bin, output_dir)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Capture railui runtime and Studio review screenshots in an isolated "
            "headless Sway + Xwayland session."
        ),
        epilog=(
            "Prerequisites: sway, swaymsg, Xwayland, grim, libX11, libXtst, and "
            "built binaries (defaults: target/debug/roadmap and "
            "target/debug/railui-studio). Example: cargo build -p roadmap -p railui-studio"
        ),
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=REPO_ROOT / "docs" / "screenshots",
        help="directory for captured PNGs (default: docs/screenshots)",
    )
    parser.add_argument(
        "--runtime-bin",
        type=Path,
        default=REPO_ROOT / "target" / "debug" / "roadmap",
        help="roadmap runtime binary for runtime new/edit/error states",
    )
    parser.add_argument(
        "--studio-bin",
        type=Path,
        default=REPO_ROOT / "target" / "debug" / "railui-studio",
        help="Studio binary for Studio states",
    )
    parser.add_argument(
        "--only",
        default=",".join(ALL_STATES),
        help="comma-separated subset of states to capture (default: all)",
    )
    parser.add_argument(
        "--keep-temp",
        action="store_true",
        help="keep the temporary directory for debugging (prints its path)",
    )
    return parser.parse_args(argv)


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    states = [part.strip() for part in args.only.split(",") if part.strip()]
    unknown = [state for state in states if state not in ALL_STATES]
    if unknown:
        print(f"unknown state(s): {', '.join(unknown)}", file=sys.stderr)
        print(f"valid states: {', '.join(ALL_STATES)}", file=sys.stderr)
        return 2
    if not states:
        print("no states requested", file=sys.stderr)
        return 2

    output_dir = args.output_dir
    if not output_dir.is_absolute():
        output_dir = (Path.cwd() / output_dir).resolve()
    output_dir.mkdir(parents=True, exist_ok=True)

    runtime_bin = args.runtime_bin
    studio_bin = args.studio_bin
    if any(state.startswith("runtime-") for state in states):
        if not runtime_bin.is_file():
            print(f"runtime binary not found: {runtime_bin}", file=sys.stderr)
            print("build it with: cargo build -p roadmap", file=sys.stderr)
            return 2
    if any(state.startswith("studio-") for state in states):
        if not studio_bin.is_file():
            print(f"Studio binary not found: {studio_bin}", file=sys.stderr)
            print("build it with: cargo build -p railui-studio", file=sys.stderr)
            return 2
    for tool in ("sway", "swaymsg", "Xwayland", "grim"):
        if shutil.which(tool) is None:
            print(f"required tool not found on PATH: {tool}", file=sys.stderr)
            return 2
    if ctypes.util.find_library("X11") is None or ctypes.util.find_library("Xtst") is None:
        print("required libraries not found: libX11 and libXtst", file=sys.stderr)
        return 2

    temp_root = Path(tempfile.mkdtemp(prefix="railui-capture-review-"))
    os.chmod(temp_root, 0o700)
    log(f"temp workspace: {temp_root}")
    failures: list[str] = []
    try:
        for state in states:
            log(f"--- {state} ---")
            try:
                capture_state(
                    state,
                    Desktop,
                    temp_root,
                    runtime_bin.resolve(),
                    studio_bin.resolve(),
                    output_dir,
                )
            except Exception as exc:
                failures.append(f"{state}: {exc}")
                print(f"[capture_review] FAILED {state}: {exc}", file=sys.stderr, flush=True)
    finally:
        if args.keep_temp:
            log(f"keeping temp workspace: {temp_root}")
        else:
            shutil.rmtree(temp_root, ignore_errors=True)

    if failures:
        print("\nFailed states:", file=sys.stderr)
        for failure in failures:
            print(f"  - {failure}", file=sys.stderr)
        return 1
    log(f"done: {len(states)} screenshot(s) written to {output_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
