#!/usr/bin/env python3
"""Repeatable UI timing harness for the railui runtime.

Runs the release app as an X11 client inside an isolated headless Sway +
Xwayland session and measures three end-to-end interactions with real XTest
input and grim pixel observation:

  1. keystroke-to-pixel: type characters into the new-record Title input and
     measure from the XTest key event to the first changed frame.
  2. save-to-visible: fill a title, click Save, and measure from the button
     release to the first changed frame; the saved row is also checked in
     SQLite.
  3. scroll-to-repaint: with 125 rows (120 seeded + 5 saved), send wheel events
     over the list table and measure each wheel event to the first changed
     frame.

Every latency is measured from the input event to the return of the grim
capture that first shows a changed frame. It includes the capture transfer
time, so it is an upper-bound style measurement like reload_harness.py.

This script targets the examples/shop fixture layout only (Post on table posts
with title, body, and published fields, 1240x800 window).

Requires: Linux with sway, swaymsg, Xwayland, grim, python3, libX11, libXtst,
and a built app binary (default: target/release/shop).
"""

from __future__ import annotations

import argparse
import ctypes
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
    wait_for,
    warm_up_pointer,
)

WIDTH = 1240
HEIGHT = 800
PIXEL_CHANNEL_DELTA = 24
KEYSTROKE_CHANGE_COUNT = 32
PIXEL_CHANGE_COUNT = 80
KEYSTROKE_REGION = "260,135 680x70"
SAVE_REGION = "220,0 1020x420"
SCROLL_REGION = "220,100 1020x560"
TITLE_INPUT_CLICK = (566, 173)
SAVE_CLICK = (296, 423)
SCROLL_POINTER = (640, 380)


class HarnessError(RuntimeError):
    pass


def log(message: str) -> None:
    print(f"[timing_harness] {message}", flush=True)


def validate_fixture(project: Path) -> None:
    """Refuse projects that do not match the hardcoded shop fixture layout."""
    try:
        schema = json.loads((project / "schema.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise HarnessError(f"could not read schema.json for {project}: {exc}") from exc
    post = next(
        (
            resource
            for resource in schema.get("resources", [])
            if resource.get("name") == "Post"
        ),
        None,
    )
    fields = {field.get("name") for field in (post or {}).get("fields", [])}
    if post is None or post.get("table") != "posts" or not {
        "title",
        "body",
        "published",
    } <= fields:
        raise HarnessError(
            "timing_harness.py supports the examples/shop fixture only: "
            "resource Post on table posts with title, body, and published fields"
        )


def parse_ppm(data: bytes) -> bytes:
    if not data.startswith(b"P6"):
        raise HarnessError("grim did not return a binary P6 PPM")
    tokens: list[bytes] = []
    index = 0
    length = len(data)
    while len(tokens) < 4:
        while index < length and data[index] in b" \t\r\n":
            index += 1
        if index >= length:
            raise HarnessError("truncated PPM header from grim")
        if data[index] == ord("#"):
            while index < length and data[index] not in b"\r\n":
                index += 1
            continue
        start = index
        while index < length and data[index] not in b" \t\r\n":
            index += 1
        tokens.append(data[start:index])
    if tokens[0] != b"P6":
        raise HarnessError("unexpected PPM magic from grim")
    width = int(tokens[1])
    height = int(tokens[2])
    if int(tokens[3]) != 255:
        raise HarnessError(f"unsupported PPM max value {tokens[3]!r}")
    if index >= length or data[index] not in b" \t\r\n":
        raise HarnessError("malformed PPM header terminator")
    index += 1
    pixels = data[index:]
    if len(pixels) != width * height * 3:
        raise HarnessError(
            f"unexpected PPM raster size {len(pixels)}, expected {width * height * 3}"
        )
    return pixels


def frame_changed(baseline: bytes, current: bytes, min_pixels: int) -> bool:
    if baseline == current:
        return False
    if len(baseline) != len(current):
        return True
    changed = 0
    for offset in range(0, len(baseline), 3):
        if (
            abs(baseline[offset] - current[offset]) >= PIXEL_CHANNEL_DELTA
            or abs(baseline[offset + 1] - current[offset + 1]) >= PIXEL_CHANNEL_DELTA
            or abs(baseline[offset + 2] - current[offset + 2]) >= PIXEL_CHANNEL_DELTA
        ):
            changed += 1
            if changed >= min_pixels:
                return True
    return False


def stats(values: list[float]) -> dict:
    if not values:
        return {
            "count": 0,
            "min": None,
            "median": None,
            "p95": None,
            "max": None,
            "mean": None,
            "all_ms": [],
        }
    ordered = sorted(values)

    def percentile(fraction: float) -> float:
        position = (len(ordered) - 1) * fraction
        lower = int(position)
        upper = min(lower + 1, len(ordered) - 1)
        weight = position - lower
        return ordered[lower] * (1.0 - weight) + ordered[upper] * weight

    return {
        "count": len(ordered),
        "min": round(ordered[0], 2),
        "median": round((ordered[(len(ordered) - 1) // 2] + ordered[len(ordered) // 2]) / 2, 2),
        "p95": round(percentile(0.95), 2),
        "max": round(ordered[-1], 2),
        "mean": round(sum(ordered) / len(ordered), 2),
        "all_ms": [round(value, 2) for value in ordered],
    }


class TimedInput(X11Input):
    """XTest pointer, wheel, and keyboard events without post-event sleeps."""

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
            raise HarnessError(f"no keysym for {name!r}")
        keycode = self.x11.XKeysymToKeycode(self.display, keysym)
        if not keycode:
            raise HarnessError(f"no keycode for {name!r}")
        return keycode

    def tap_key_now(self, key: str) -> int:
        """Send a key down/up and return the monotonic timestamp of the down event."""
        keycode = self.keycode(key)
        start_ns = time.monotonic_ns()
        self.xtst.XTestFakeKeyEvent(self.display, keycode, 1, 0)
        self.sync()
        time.sleep(0.004)
        self.xtst.XTestFakeKeyEvent(self.display, keycode, 0, 0)
        self.sync()
        return start_ns

    def type_text(self, text: str) -> None:
        for ch in text:
            name = "space" if ch == " " else ch
            keycode = self.keycode(name)
            self.xtst.XTestFakeKeyEvent(self.display, keycode, 1, 0)
            self.sync()
            time.sleep(0.015)
            self.xtst.XTestFakeKeyEvent(self.display, keycode, 0, 0)
            self.sync()
            time.sleep(0.025)
        time.sleep(0.2)

    def click_now(self, x: int, y: int) -> int:
        """Move, press and release button 1, return the release timestamp."""
        self.motion(x, y, settle=0.25)
        time.sleep(0.08)
        if not self.xtst.XTestFakeButtonEvent(self.display, 1, 1, 0):
            raise HarnessError("XTestFakeButtonEvent(1, down) failed")
        self.sync()
        time.sleep(0.012)
        start_ns = time.monotonic_ns()
        if not self.xtst.XTestFakeButtonEvent(self.display, 1, 0, 0):
            raise HarnessError("XTestFakeButtonEvent(1, up) failed")
        self.sync()
        return start_ns

    def wheel_now(self, button: int, x: int, y: int) -> int:
        """Move, send a wheel press/release, and return the press timestamp."""
        self.motion(x, y, settle=0.25)
        time.sleep(0.08)
        start_ns = time.monotonic_ns()
        if not self.xtst.XTestFakeButtonEvent(self.display, button, 1, 0):
            raise HarnessError(f"XTestFakeButtonEvent({button}, down) failed")
        self.sync()
        time.sleep(0.004)
        if not self.xtst.XTestFakeButtonEvent(self.display, button, 0, 0):
            raise HarnessError(f"XTestFakeButtonEvent({button}, up) failed")
        self.sync()
        return start_ns


class Harness:
    def __init__(self, args: argparse.Namespace):
        self.args = args
        self.binary = Path(args.binary).expanduser().resolve()
        self.source_project = Path(args.project).expanduser().resolve()
        self.desktop: Desktop | None = None
        self.input: TimedInput | None = None
        self.apps_launched = 0
        self.samples: dict[str, list[float]] = {
            "keystroke": [],
            "save": [],
            "scroll": [],
        }

    def launch(self, name: str, extra_env: dict[str, str], project: Path) -> tuple:
        assert self.desktop is not None
        self.apps_launched += 1
        proc, log_path = self.desktop.launch_app(
            f"{name}-{self.apps_launched}",
            [str(self.binary)],
            cwd=project,
            extra_env={"RAILUI_PROJECT_DIR": str(project), "RAILUI_NO_WATCH": "1", **extra_env},
        )
        return proc, log_path

    def stop(self, proc) -> None:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=3)

    def assert_alive(self, proc, log_path: Path | None = None) -> None:
        if proc.poll() is not None:
            tail = ""
            if log_path is not None and log_path.exists():
                tail = log_path.read_text(errors="replace")[-2000:]
            raise HarnessError(f"app exited early with code {proc.returncode}\n{tail}")

    def capture(self, region: str) -> bytes:
        assert self.desktop is not None
        run = subprocess.run(
            ["grim", "-t", "ppm", "-g", region, "-"],
            env=self.desktop.env,
            capture_output=True,
            timeout=5.0,
            check=False,
        )
        if run.returncode != 0:
            raise HarnessError(
                f"grim failed ({run.returncode}): {run.stderr.decode('utf-8', 'replace').strip()}"
            )
        return parse_ppm(run.stdout)

    def wait_changed(
        self,
        proc,
        log_path: Path,
        baseline: bytes,
        region: str,
        start_ns: int,
        timeout_ms: int,
        min_pixels: int = PIXEL_CHANGE_COUNT,
    ) -> tuple[float, bytes, int]:
        deadline = start_ns + timeout_ms * 1_000_000
        captures = 0
        while time.monotonic_ns() < deadline:
            pixels = self.capture(region)
            return_ns = time.monotonic_ns()
            captures += 1
            if frame_changed(baseline, pixels, min_pixels):
                elapsed_ms = (return_ns - start_ns) / 1_000_000.0
                return elapsed_ms, pixels, captures
            self.assert_alive(proc, log_path)
        raise HarnessError(
            f"timed out after {timeout_ms} ms waiting for a changed frame ({captures} captures)"
        )

    def confirm_stays_changed(
        self,
        baseline: bytes,
        region: str,
        min_pixels: int = PIXEL_CHANGE_COUNT,
    ) -> bool:
        time.sleep(0.08)
        later = self.capture(region)
        if not frame_changed(baseline, later, min_pixels):
            raise HarnessError("a changed frame reverted before the confirmation capture")
        return True

    def seed_rows(self, project: Path) -> None:
        assert self.desktop is not None
        proc, log_path = self.launch("seed", {"RAILUI_NO_WATCH": "1"}, project)
        db = project / "railui.db"
        wait_for(lambda: db.exists(), 5.0, 0.1, "railui.db creation")
        self.assert_alive(proc, log_path)
        self.stop(proc)
        count = sqlite3.connect(db).execute("SELECT COUNT(*) FROM posts").fetchone()[0]
        if count != 0:
            raise HarnessError(f"expected an empty posts table before seeding, found {count}")
        conn = sqlite3.connect(db)
        try:
            for i in range(120):
                conn.execute(
                    'INSERT INTO "posts" ("title", "body", "published") VALUES (?, ?, ?)',
                    (f"Scroll post {i + 1:03}", f"Body text for scroll row {i + 1}", i % 2 == 0),
                )
            conn.commit()
        finally:
            conn.close()
        log("seeded 120 posts before save trials (125 rows for scroll trials)")

    def find_post(self, project: Path, title: str) -> int | None:
        conn = sqlite3.connect(f"file:{project / 'railui.db'}?mode=ro", uri=True)
        try:
            row = conn.execute("SELECT id FROM posts WHERE title = ?", (title,)).fetchone()
        finally:
            conn.close()
        return row[0] if row else None

    def run_keystroke_trials(self, project: Path) -> list[dict]:
        assert self.input is not None
        proc, log_path = self.launch("keystroke", {"RAILUI_START_SCREEN": "posts.new"}, project)
        results = []
        try:
            warm_up_pointer(self.desktop, 40, 20)
            self.input.click(*TITLE_INPUT_CLICK)
            time.sleep(0.5)
            keys = "abcdefghijklmnopqrstuvwxyz"
            for index in range(self.args.trials):
                baseline = self.capture(KEYSTROKE_REGION)
                start_ns = self.input.tap_key_now(keys[index % len(keys)])
                elapsed_ms, _changed, captures = self.wait_changed(
                    proc,
                    log_path,
                    baseline,
                    KEYSTROKE_REGION,
                    start_ns,
                    self.args.timeout_ms,
                    KEYSTROKE_CHANGE_COUNT,
                )
                stayed = self.confirm_stays_changed(
                    baseline, KEYSTROKE_REGION, KEYSTROKE_CHANGE_COUNT
                )
                self.samples["keystroke"].append(elapsed_ms)
                results.append(
                    {
                        "trial": index + 1,
                        "key": keys[index % len(keys)],
                        "ms": round(elapsed_ms, 2),
                        "captures": captures,
                        "stayed_changed": stayed,
                    }
                )
                time.sleep(0.25)
        finally:
            self.stop(proc)
        log(
            "keystroke-to-pixel: "
            + ", ".join(f"{item['ms']} ms ({item['key']})" for item in results)
        )
        return results

    def run_save_trials(self, project: Path) -> list[dict]:
        assert self.input is not None
        results = []
        for index in range(self.args.trials):
            title = f"timing save {index + 1}"
            proc, log_path = self.launch(
                "save", {"RAILUI_START_SCREEN": "posts.new"}, project
            )
            try:
                warm_up_pointer(self.desktop, 40, 20)
                self.input.click(*TITLE_INPUT_CLICK)
                time.sleep(0.3)
                self.input.type_text(title)
                self.input.motion(*SAVE_CLICK, settle=0.25)
                time.sleep(0.25)
                baseline = self.capture(SAVE_REGION)
                start_ns = self.input.click_now(*SAVE_CLICK)
                elapsed_ms, _changed, captures = self.wait_changed(
                    proc,
                    log_path,
                    baseline,
                    SAVE_REGION,
                    start_ns,
                    self.args.timeout_ms,
                )
                stayed = self.confirm_stays_changed(baseline, SAVE_REGION)
                row_id = wait_for(
                    lambda: self.find_post(project, title),
                    5.0,
                    0.05,
                    f"saved row {title!r}",
                )
                self.assert_alive(proc, log_path)
                self.samples["save"].append(elapsed_ms)
                results.append(
                    {
                        "trial": index + 1,
                        "title": title,
                        "row_id": row_id,
                        "ms": round(elapsed_ms, 2),
                        "captures": captures,
                        "stayed_changed": stayed,
                    }
                )
            finally:
                self.stop(proc)
        log("save-to-visible: " + ", ".join(f"{item['ms']} ms" for item in results))
        return results

    def run_scroll_trials(self, project: Path) -> list[dict]:
        assert self.input is not None
        proc, log_path = self.launch("scroll", {}, project)
        results = []
        try:
            warm_up_pointer(self.desktop, 40, 20)
            self.input.motion(*SCROLL_POINTER, settle=0.25)
            time.sleep(0.4)
            trial = 0
            for pair in range(self.args.trials):
                for direction, button in (("down", 5), ("up", 4)):
                    trial += 1
                    baseline = self.capture(SCROLL_REGION)
                    start_ns = self.input.wheel_now(button, *SCROLL_POINTER)
                    elapsed_ms, _changed, captures = self.wait_changed(
                        proc,
                        log_path,
                        baseline,
                        SCROLL_REGION,
                        start_ns,
                        self.args.timeout_ms,
                    )
                    stayed = self.confirm_stays_changed(baseline, SCROLL_REGION)
                    self.samples["scroll"].append(elapsed_ms)
                    results.append(
                        {
                            "trial": trial,
                            "pair": pair + 1,
                            "direction": direction,
                            "ms": round(elapsed_ms, 2),
                            "captures": captures,
                            "stayed_changed": stayed,
                        }
                    )
                    time.sleep(0.2)
        finally:
            self.stop(proc)
        log("scroll-to-repaint: " + ", ".join(f"{item['ms']} ms" for item in results))
        return results

    def run(self) -> dict:
        temp_root = Path(tempfile.mkdtemp(prefix="railui-timing-harness-"))
        kept = False
        try:
            project = temp_root / "shop"
            copy_project(self.source_project, project, include_migrations=True)
            clean_project_database(project)
            with Desktop(WIDTH, HEIGHT, temp_root / "desktop") as desktop:
                self.desktop = desktop
                self.input = TimedInput(desktop.display)
                log(f"isolated Xwayland DISPLAY={desktop.display}")
                try:
                    self.seed_rows(project)
                    keystroke = self.run_keystroke_trials(project)
                    save = self.run_save_trials(project)
                    scroll = self.run_scroll_trials(project)
                finally:
                    self.input.close()
            summary = {
                "environment": {
                    "date": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
                    "host": os.uname().nodename,
                    "cpu_count": os.cpu_count(),
                    "width": WIDTH,
                    "height": HEIGHT,
                    "capture_region": {
                        "keystroke": KEYSTROKE_REGION,
                        "save": SAVE_REGION,
                        "scroll": SCROLL_REGION,
                    },
                    "binary": str(self.binary),
                    "project": str(self.source_project),
                },
                "params": {
                    "trials": self.args.trials,
                    "timeout_ms": self.args.timeout_ms,
                    "pixel_channel_delta": PIXEL_CHANNEL_DELTA,
                    "pixel_change_count": {
                        "keystroke": KEYSTROKE_CHANGE_COUNT,
                        "save": PIXEL_CHANGE_COUNT,
                        "scroll": PIXEL_CHANGE_COUNT,
                    },
                    "metric": "input event to return of first grim capture with a changed frame (save starts at button release; capture-return upper bound)",
                },
                "keystroke_to_pixel": {
                    "trials": keystroke,
                    "stats": stats(self.samples["keystroke"]),
                },
                "save_to_visible": {
                    "trials": save,
                    "stats": stats(self.samples["save"]),
                },
                "scroll_to_repaint": {
                    "trials": scroll,
                    "stats": stats(self.samples["scroll"]),
                },
            }
            return summary
        finally:
            if self.args.keep_temp:
                kept = True
                log(f"temp directory kept at {temp_root}")
            if not kept:
                shutil.rmtree(temp_root, ignore_errors=True)

    def print_summary(self, summary: dict) -> None:
        for label, key in (
            ("keystroke-to-pixel", "keystroke_to_pixel"),
            ("save-to-visible", "save_to_visible"),
            ("scroll-to-repaint", "scroll_to_repaint"),
        ):
            item = summary[key]["stats"]
            print(
                f"timing_harness: {label}: n={item['count']} "
                f"median={item['median']} ms p95={item['p95']} ms max={item['max']} ms",
                file=sys.stderr,
            )


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Measure keystroke-to-pixel, save-to-visible, and scroll-to-repaint "
            "latency for the railui runtime in an isolated headless Sway + "
            "Xwayland session."
        ),
        epilog=(
            "Prerequisites: sway, swaymsg, Xwayland, grim, python3, libX11, "
            "libXtst, and a release binary (default: target/release/shop)."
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
        help="examples/shop fixture folder to copy (default: examples/shop)",
    )
    parser.add_argument(
        "--trials",
        type=int,
        default=5,
        help="trials per metric (scroll uses one down/up pair per trial; default: 5)",
    )
    parser.add_argument(
        "--timeout-ms",
        type=int,
        default=2500,
        help="per-sample changed-frame timeout in ms (default: 2500)",
    )
    parser.add_argument(
        "--json",
        dest="json_path",
        type=Path,
        default=None,
        help="also write the JSON summary to this path",
    )
    parser.add_argument(
        "--keep-temp",
        action="store_true",
        help="keep the temporary directory and print its path",
    )
    return parser.parse_args(argv)


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    if args.trials < 1:
        raise HarnessError("--trials must be at least 1")
    if args.timeout_ms < 100:
        raise HarnessError("--timeout-ms must be at least 100")
    binary = args.binary.expanduser().resolve()
    if not binary.is_file():
        raise HarnessError(f"binary not found: {binary}")
    if not (args.project / "schema.json").is_file():
        raise HarnessError(f"project not found: {args.project}")
    validate_fixture(args.project.expanduser().resolve())
    harness = Harness(args)
    summary = harness.run()
    text = json.dumps(summary, indent=2)
    print(text)
    if args.json_path is not None:
        args.json_path.parent.mkdir(parents=True, exist_ok=True)
        args.json_path.write_text(text + "\n")
    harness.print_summary(summary)
    log("timing harness passed")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main(sys.argv[1:]))
    except Exception as exc:  # noqa: BLE001 - CLI error surface
        print(f"[timing_harness] error: {exc}", file=sys.stderr)
        raise SystemExit(1)
