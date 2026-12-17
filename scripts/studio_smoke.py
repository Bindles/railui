#!/usr/bin/env python3
"""Live Studio shortcut, recovery, and dirty-close smoke test.

Runs railui-studio as an X11 client (DISPLAY set, no WAYLAND_DISPLAY) inside an
isolated headless Sway + Xwayland session against a copied project. It injects
real XTest pointer and keyboard events and observes files on disk:

  1. Select the Search node and press Delete: the screen is dirty and the
     recovery snapshot appears while the disk file still has the node.
  2. Press Ctrl+Z: the undo restores the node and clears the recovery snapshot.
  3. Press Ctrl+Shift+Z: redo removes the node and writes the snapshot again.
  4. Press Ctrl+S: the screen is saved to disk and the snapshot is cleared.
  5. Press Ctrl+Z (dirty again), then ask the window to close: Studio must
     stay open with the unsaved-close prompt. Escape cancels the prompt.
  6. Press Ctrl+S, then ask the window to close again: the clean window closes.

Requires: Linux with sway, swaymsg, Xwayland, grim, python3, libX11, libXtst,
and a built Studio binary (default: target/debug/railui-studio).
The optional screenshot shows the unsaved-close prompt.
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.util
import json
import os
import shutil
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
    STUDIO_SEARCH_CENTER,
    STUDIO_SIZE,
    Desktop,
    X11Input,
    copy_studio_project,
    wait_for,
    warm_up_pointer,
)


def log(message: str) -> None:
    print(f"[studio_smoke] {message}", flush=True)


class KeyboardInput(X11Input):
    """XTest key events with modifier chords."""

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

    def keycode(self, name: str) -> int:
        keysym = self.x11.XStringToKeysym(name.encode())
        if not keysym:
            raise RuntimeError(f"no keysym for {name!r}")
        keycode = self.x11.XKeysymToKeycode(self.display, keysym)
        if not keycode:
            raise RuntimeError(f"no keycode for {name!r}")
        return keycode

    def key_event(self, name: str, down: bool) -> None:
        if not self.xtst.XTestFakeKeyEvent(
            self.display, self.keycode(name), 1 if down else 0, 0
        ):
            raise RuntimeError(f"XTestFakeKeyEvent failed for {name!r}")
        self.sync()
        time.sleep(0.03)

    def press(self, key: str, modifiers: tuple[str, ...] = ()) -> None:
        for modifier in modifiers:
            self.key_event(modifier, True)
        self.key_event(key, True)
        self.key_event(key, False)
        for modifier in reversed(modifiers):
            self.key_event(modifier, False)
        time.sleep(0.25)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Run Studio as an X11 client in an isolated headless Sway + "
            "Xwayland session and check keyboard shortcuts, recovery "
            "snapshots, and the unsaved-close prompt."
        ),
        epilog=(
            "Prerequisites: sway, swaymsg, Xwayland, grim, python3, libX11, "
            "libXtst, and a built Studio binary "
            "(default: target/debug/railui-studio)."
        ),
    )
    parser.add_argument(
        "--binary",
        type=Path,
        default=REPO_ROOT / "target" / "debug" / "railui-studio",
        help="Studio binary (default: target/debug/railui-studio)",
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
        help="optional path to save the unsaved-close prompt screenshot",
    )
    parser.add_argument(
        "--keep-temp",
        action="store_true",
        help="keep the temporary directory and print its path",
    )
    return parser.parse_args(argv)


def screen_text(path: Path) -> str:
    return path.read_text() if path.exists() else ""


def has_node(path: Path, node_id: str) -> bool:
    try:
        data = json.loads(path.read_text())
    except (OSError, json.JSONDecodeError):
        return False
    return any(node.get("id") == node_id for node in data.get("nodes", []))


def recovery_exists(project: Path) -> bool:
    return (project / ".railui" / "recovery" / "posts.list.json").exists()


def recovery_has_node(project: Path, node_id: str) -> bool:
    path = project / ".railui" / "recovery" / "posts.list.json"
    try:
        record = json.loads(path.read_text())
        screen = json.loads(record["screen_json"])
    except (OSError, json.JSONDecodeError, KeyError, TypeError):
        return False
    return any(node.get("id") == node_id for node in screen.get("nodes", []))


def close_window(desktop: Desktop) -> None:
    result = subprocess.run(
        ["swaymsg", "kill"],
        env=desktop.env,
        capture_output=True,
        text=True,
        timeout=5,
    )
    if result.returncode != 0:
        raise RuntimeError(f"swaymsg kill failed: {result.stderr.strip()}")


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    binary = args.binary.resolve()
    if not binary.is_file():
        print(f"error: Studio binary not found: {binary}", file=sys.stderr)
        return 2
    if not (args.project / "schema.json").is_file():
        print(f"error: project not found: {args.project}", file=sys.stderr)
        return 2

    temp_root = Path(tempfile.mkdtemp(prefix="railui-studio-smoke-"))
    kept = False
    try:
        project = temp_root / "shop"
        copy_studio_project(args.project, project)
        screen_path = project / "screens" / "posts.list.json"
        assert has_node(screen_path, "search-1"), "fixture must contain search-1"

        with Desktop(*STUDIO_SIZE, temp_root / "desktop") as desktop:
            log(f"isolated Xwayland DISPLAY={desktop.display}")
            proc, log_path = desktop.launch_app(
                "studio",
                [str(binary), str(project), "--screen", "posts.list"],
                cwd=project,
                extra_env={},
            )
            log("Studio window opened as an X11 client")
            warm_up_pointer(desktop, 500, 25)

            x11 = desktop.x11()
            keys = KeyboardInput(desktop.display)
            try:
                x11.click(*STUDIO_SEARCH_CENTER)
                time.sleep(0.35)
                keys.press("Delete")
                wait_for(
                    lambda: recovery_exists(project)
                    and not recovery_has_node(project, "search-1"),
                    4.0,
                    0.1,
                    "recovery snapshot after Delete",
                )
                if not has_node(screen_path, "search-1"):
                    raise RuntimeError("Delete touched the disk file before save")
                log("Delete: selected node removed in dirty state, snapshot written")

                keys.press("z", ("Control_L",))
                wait_for(
                    lambda: not recovery_exists(project),
                    4.0,
                    0.1,
                    "recovery cleared after Undo",
                )
                if not has_node(screen_path, "search-1"):
                    raise RuntimeError("Undo did not restore the node on disk")
                log("Ctrl+Z: node restored, screen clean, snapshot cleared")

                keys.press("z", ("Control_L", "Shift_L"))
                wait_for(
                    lambda: recovery_exists(project)
                    and not recovery_has_node(project, "search-1"),
                    4.0,
                    0.1,
                    "recovery snapshot after Redo",
                )
                log("Ctrl+Shift+Z: redo applied and snapshot rewritten")

                keys.press("s", ("Control_L",))
                wait_for(
                    lambda: not has_node(screen_path, "search-1")
                    and not recovery_exists(project),
                    4.0,
                    0.1,
                    "saved screen after Ctrl+S",
                )
                log("Ctrl+S: screen written to disk and snapshot cleared")

                keys.press("z", ("Control_L",))
                wait_for(
                    lambda: recovery_exists(project)
                    and recovery_has_node(project, "search-1"),
                    4.0,
                    0.1,
                    "dirty undo after save",
                )
                close_window(desktop)
                time.sleep(0.9)
                if proc.poll() is not None:
                    raise RuntimeError(
                        "dirty window closed instead of showing the unsaved prompt"
                    )
                prompt_text = log_path.read_text(errors="replace")
                if "panicked" in prompt_text.lower():
                    raise RuntimeError("panic while showing the close prompt")
                if args.screenshot is not None:
                    args.screenshot.parent.mkdir(parents=True, exist_ok=True)
                    desktop.grim(args.screenshot)
                    log(f"saved prompt screenshot {args.screenshot}")
                log("dirty close request interrupted by the unsaved-close prompt")

                keys.press("Escape")
                time.sleep(0.4)
                if proc.poll() is not None:
                    raise RuntimeError("Studio exited after Escape on the prompt")
                if not recovery_exists(project):
                    raise RuntimeError("Escape discarded the dirty screen")
                log("Escape: prompt cancelled, Studio stayed open with edits kept")

                keys.press("s", ("Control_L",))
                wait_for(
                    lambda: has_node(screen_path, "search-1")
                    and not recovery_exists(project),
                    4.0,
                    0.1,
                    "saved restored screen before clean close",
                )
                close_window(desktop)
                try:
                    return_code = proc.wait(timeout=4)
                except subprocess.TimeoutExpired as exc:
                    raise RuntimeError("clean window did not close") from exc
                text = log_path.read_text(errors="replace")
                if return_code != 0 or "panicked" in text.lower():
                    raise RuntimeError(
                        f"clean close failed: exit={return_code}\n{text[-2000:]}"
                    )
                log("clean close: window exited after Ctrl+S and close request")
            finally:
                keys.close()
                x11.close()

        log("Studio smoke passed")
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
        print(f"[studio_smoke] error: {exc}", file=sys.stderr)
        raise SystemExit(1)
