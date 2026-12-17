#!/usr/bin/env python3
"""X11 session smoke test for a railui release app.

Runs the release shop binary as a pure X11 client (DISPLAY set, no
WAYLAND_DISPLAY) inside an isolated headless Sway + Xwayland session. The
binary and project files are copied to a fresh temp folder with the binary in
a `bin/` subfolder, so the run also proves runtime project-folder discovery
from the executable directory (no CARGO_MANIFEST_DIR dependency) and no
RAILUI_PROJECT_DIR override.

Checks:
  1. Window opens and creates/migrates railui.db in the copied project.
  2. XTest pointer clicks New-screen Title, keyboard events type a title, and
     clicking Save inserts the row into SQLite.
  3. A live screen edit reloads while staying alive.
  4. A schema.json edit shows the restart notice without crashing.

Requires: Linux with sway, swaymsg, Xwayland, grim, python3, libX11, libXtst,
and built binaries (default: target/release/shop).
Nothing touches the user's desktop or files outside temp folders; the optional
screenshot is written to the requested path.
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.util
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent
sys.path.insert(0, str(SCRIPT_DIR))

from capture_review import (  # noqa: E402
    Desktop,
    X11Input,
    clean_project_database,
    copy_project,
    log,
    wait_for,
    wait_for_log,
    warm_up_pointer,
)

# Window coordinates for examples/shop packages/screens at 1240x800.
TITLE_INPUT_CLICK = (566, 173)
SAVE_CLICK = (296, 423)


class KeyboardInput(X11Input):
    """XTest wrapper with simple ASCII typing for X11 clients."""

    def __init__(self, display_name: str):
        super().__init__(display_name)
        self.x11.XStringToKeysym.argtypes = [ctypes.c_char_p]
        self.x11.XStringToKeysym.restype = ctypes.c_ulong
        self.x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.x11.XKeysymToKeycode.restype = ctypes.c_uint
        self.xtst.XTestFakeKeyEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xtst.XTestFakeKeyEvent.restype = ctypes.c_int

    def type_text(self, text: str) -> None:
        for ch in text:
            name = "space" if ch == " " else ch
            keysym = self.x11.XStringToKeysym(name.encode())
            if not keysym:
                raise RuntimeError(f"no keysym for {ch!r}")
            keycode = self.x11.XKeysymToKeycode(self.display, keysym)
            if not keycode:
                raise RuntimeError(f"no keycode for {ch!r}")
            if not self.xtst.XTestFakeKeyEvent(self.display, keycode, 1, 0):
                raise RuntimeError(f"XTestFakeKeyEvent down failed for {ch!r}")
            self.sync()
            time.sleep(0.025)
            if not self.xtst.XTestFakeKeyEvent(self.display, keycode, 0, 0):
                raise RuntimeError(f"XTestFakeKeyEvent up failed for {ch!r}")
            self.sync()
            time.sleep(0.035)
        time.sleep(0.15)


def find_row(project: Path, title: str, timeout: float = 5.0) -> int:
    def check():
        db = project / "railui.db"
        if not db.exists():
            return None
        try:
            conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
            try:
                rows = conn.execute("SELECT id, title FROM posts").fetchall()
            finally:
                conn.close()
        except sqlite3.Error:
            return None
        matches = [row[0] for row in rows if row[1] == title]
        return matches[0] if matches else None

    return wait_for(check, timeout, 0.1, f"saved row {title!r} in posts")


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Run a railui release app as a pure X11 client in an isolated "
            "headless Sway + Xwayland session and check input, project "
            "resolution, live reload, and the schema restart notice."
        ),
        epilog=(
            "Prerequisites: sway, swaymsg, Xwayland, grim, libX11, libXtst, "
            "and a release binary (default: target/release/shop)."
        ),
    )
    parser.add_argument(
        "--binary",
        type=Path,
        default=REPO_ROOT / "target" / "release" / "shop",
        help="release railui app binary (default: target/release/shop)",
    )
    parser.add_argument(
        "--project",
        type=Path,
        default=REPO_ROOT / "examples" / "shop",
        help="project folder to copy (default: examples/shop)",
    )
    parser.add_argument(
        "--screenshot",
        type=Path,
        default=None,
        help="optional path to save the final 1240x800 X11 screenshot",
    )
    parser.add_argument(
        "--keep-temp",
        action="store_true",
        help="keep the temporary directory and print its path",
    )
    return parser.parse_args(argv)


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    if not args.binary.is_file():
        print(f"error: binary not found: {args.binary}", file=sys.stderr)
        return 2
    if not (args.project / "schema.json").is_file():
        print(f"error: project not found: {args.project}", file=sys.stderr)
        return 2

    temp_root = Path(tempfile.mkdtemp(prefix="railui-x11-smoke-"))
    kept = False
    try:
        app_root = temp_root / "portable-app"
        project = app_root
        copy_project(args.project, project, include_migrations=True)
        clean_project_database(project)
        bin_dir = app_root / "bin"
        bin_dir.mkdir(parents=True)
        binary = bin_dir / "shop"
        shutil.copy2(args.binary, binary)
        binary.chmod(0o755)
        # The app runs from a cwd without schema.json and without
        # RAILUI_PROJECT_DIR, so the exe-dir ancestor lookup must find the
        # project files next to bin/.
        run_cwd = temp_root / "outside"
        run_cwd.mkdir()

        with Desktop(1240, 800, temp_root / "desktop") as desktop:
            log(f"isolated Xwayland DISPLAY={desktop.display}")
            env = os.environ.copy()
            env.pop("RAILUI_PROJECT_DIR", None)
            proc, log_path = desktop.launch_app(
                "shop-x11",
                [str(binary)],
                cwd=run_cwd,
                extra_env={
                    "RAILUI_START_SCREEN": "posts.new",
                    "RAILUI_NO_WATCH": "0",
                },
            )
            log(f"window opened as X11 client; log={log_path.name}")
            warm_up_pointer(desktop, 40, 20)

            db = project / "railui.db"
            wait_for(lambda: db.exists(), 5.0, 0.1, "railui.db creation")
            conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
            try:
                migrations = conn.execute(
                    "SELECT COUNT(*) FROM railui_migrations"
                ).fetchone()[0]
                rows = conn.execute("SELECT COUNT(*) FROM posts").fetchone()[0]
            finally:
                conn.close()
            if migrations < 1 or rows != 0:
                raise RuntimeError(
                    f"unexpected initial database state: migrations={migrations}, rows={rows}"
                )
            log(f"project found from exe dir; migrations={migrations}, rows=0")

            keyboard = KeyboardInput(desktop.display)
            try:
                keyboard.click(*TITLE_INPUT_CLICK)
                keyboard.type_text("x11 smoke")
                keyboard.click(*SAVE_CLICK)
            finally:
                keyboard.close()
            row_id = find_row(project, "x11 smoke")
            log(f"pointer + keyboard input saved row id={row_id}")

            screen_path = project / "screens" / "posts.list.json"
            data = json.loads(screen_path.read_text())
            data["title"] = "Posts X11 reload"
            screen_path.write_text(json.dumps(data, indent=2) + "\n")
            wait_for_log(log_path, "screen reload attempt took", proc, timeout=8.0)
            log("live screen reload attempt observed while running as X11 client")

            schema_path = project / "schema.json"
            schema_path.write_text(schema_path.read_text() + "\n")
            wait_for_log(
                log_path,
                "schema.json changed; restart to apply changes",
                proc,
                timeout=5.0,
            )
            time.sleep(0.5)
            log("schema.json change notice observed; app still running")

            if proc.poll() is not None:
                raise RuntimeError(f"app exited early with code {proc.returncode}")
            text = log_path.read_text(errors="replace")
            if "panicked" in text.lower():
                raise RuntimeError(f"panic in app log:\n{text[-3000:]}")
            if args.screenshot is not None:
                args.screenshot.parent.mkdir(parents=True, exist_ok=True)
                desktop.grim(args.screenshot)
                log(f"saved screenshot {args.screenshot}")
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                pass

        log("X11 smoke passed")
        if args.keep_temp:
            kept = True
            log(f"temp directory kept at {temp_root}")
        return 0
    finally:
        if not kept:
            shutil.rmtree(temp_root, ignore_errors=True)


if __name__ == "__main__":
    try:
        raise SystemExit(main(sys.argv[1:]))
    except Exception as exc:  # noqa: BLE001 - CLI error surface
        print(f"[x11_smoke] error: {exc}", file=sys.stderr)
        raise SystemExit(1)
