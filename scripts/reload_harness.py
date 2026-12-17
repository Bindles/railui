#!/usr/bin/env python3
"""Repeatable write-to-repaint screen-reload latency harness for railui.

Runs a release railui binary in an isolated headless Sway session, edits a
temporary copy of the project's list screen, and polls grim screenshots until
the window repaints. The reported latency is write completion to first changed
captured frame, where the timestamp is taken when grim returns (a capture-return
upper bound). It also verifies that the app stays alive during each trial.

Dependencies: Python 3 standard library plus sway, swaymsg, grim, and the
system tools already needed by railui (the binary itself). No PIL, ImageMagick,
or extra Python packages are needed; PPM frames from grim are compared directly.

Output: progress goes to stderr; a JSON summary is printed to stdout and, when
--json PATH is given, also written to that path. The temp project and session
are always removed and all child processes are stopped, including on failure.

JSON summary keys:
  environment: host/date/width/height/load/cpu_count/output name, binary/project paths
  params: trials, same_size_trials, invalid_trials, timeout_ms, seed, capture_region
  valid:      {"trials": [...], "stats": {...}, "under_200ms": n}
  same_size:  {"trials": [...], "stats": {...}, "under_200ms": n} or null
  invalid:    {"show_trials": [...], "show_stats": {...},
              "recover_trials": [...], "recover_stats": {...}} or null
  trace:      {"attempt_ms": [...], "stats": {...}, "count": n}
  app:        {"stayed_alive": bool, "panic_lines": [...]}
  stats objects contain: count, min, median, p95, max, mean, all_ms;
  p95 uses linear interpolation between sorted samples (numpy's default).
  Trial entries contain ms, from, to, write_ms, stayed_changed, trace_attempts,
  trace_attempt_ms; same-size entries also contain size_unchanged and
  mtime_unchanged; invalid entries contain show_ms/recover_ms plus details.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import math
import os
import random
import re
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any


REPO_ROOT = Path(__file__).resolve().parent.parent
PIXEL_CHANNEL_DELTA = 24
PIXEL_CHANGE_COUNT = 30
TRACE_RELOAD_RE = re.compile(
    r"railui: screen reload attempt took (\d+) ms \((\d+) ms after launch\)"
)


class HarnessError(RuntimeError):
    """Setup or measurement failure with a user-facing message."""


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        prog="scripts/reload_harness.py",
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=(
            "Example:\n"
            "  python3 scripts/reload_harness.py --width 1280 --height 800 \\\n"
            "    --trials 10 --same-size-trials 5 --invalid-trials 3 --json /tmp/reload.json\n"
        ),
    )
    parser.add_argument(
        "--binary",
        default=str(REPO_ROOT / "target/release/shop"),
        help="railui app binary (default: target/release/shop in this checkout)",
    )
    parser.add_argument(
        "--project",
        default=str(REPO_ROOT / "examples/shop"),
        help="project folder to copy to a temp dir (default: examples/shop)",
    )
    parser.add_argument("--width", type=int, default=1280, help="headless output width (default 1280)")
    parser.add_argument("--height", type=int, default=800, help="headless output height (default 800)")
    parser.add_argument("--trials", type=int, default=10, help="valid title-change reload trials (default 10)")
    parser.add_argument(
        "--same-size-trials",
        type=int,
        default=5,
        help="same-size unchanged-mtime reload trials (default 5)",
    )
    parser.add_argument(
        "--invalid-trials",
        type=int,
        default=0,
        help="invalid JSON show/recover trial pairs (default 0; includes the 80 ms settle window)",
    )
    parser.add_argument("--load", type=int, default=0, help="CPU hog processes to run during the test (default 0)")
    parser.add_argument(
        "--timeout-ms",
        type=int,
        default=2500,
        help="per-trial timeout for a visible repaint (default 2500)",
    )
    parser.add_argument("--json", dest="json_path", default=None, help="also write the JSON summary to this path")
    parser.add_argument("--seed", type=int, default=20261217, help="random seed for pre-write gaps (default 20261217)")
    parser.add_argument("--gap-min-ms", type=int, default=180, help="minimum gap before a write (default 180)")
    parser.add_argument("--gap-max-ms", type=int, default=320, help="maximum gap before a write (default 320)")
    args = parser.parse_args(argv)
    if args.width < 320 or args.height < 200:
        parser.error("--width must be >= 320 and --height must be >= 200")
    if args.trials < 0 or args.same_size_trials < 0 or args.invalid_trials < 0:
        parser.error("trial counts must be non-negative")
    if args.trials + args.same_size_trials + args.invalid_trials == 0:
        parser.error("at least one trial count must be positive")
    if args.load < 0:
        parser.error("--load must be non-negative")
    if args.timeout_ms < 100:
        parser.error("--timeout-ms must be >= 100")
    if args.gap_min_ms < 0 or args.gap_max_ms < args.gap_min_ms:
        parser.error("--gap-min-ms must be >= 0 and <= --gap-max-ms")
    return args


def log(message: str) -> None:
    print(f"reload_harness: {message}", file=sys.stderr, flush=True)


def parse_ppm(data: bytes) -> bytes:
    """Return raw RGB bytes from a binary P6 PPM, validating its header."""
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
    maxval = int(tokens[3])
    if maxval != 255:
        raise HarnessError(f"unsupported PPM max value {maxval}")
    # A single whitespace byte separates the header from the raster.
    if index >= length or data[index] not in b" \t\r\n":
        raise HarnessError("malformed PPM header terminator")
    index += 1
    pixels = data[index:]
    expected = width * height * 3
    if len(pixels) != expected:
        raise HarnessError(
            f"unexpected PPM raster size {len(pixels)}, expected {expected} for {width}x{height}"
        )
    return pixels


def frame_changed(baseline: bytes, current: bytes) -> bool:
    """True when at least PIXEL_CHANGE_COUNT pixels differ by a channel delta >= 24."""
    if baseline == current:
        return False
    if len(baseline) != len(current):
        return True
    changed = 0
    # Early exit once enough changed pixels confirm a repaint.
    for offset in range(0, len(baseline), 3):
        if (
            abs(baseline[offset] - current[offset]) >= PIXEL_CHANNEL_DELTA
            or abs(baseline[offset + 1] - current[offset + 1]) >= PIXEL_CHANNEL_DELTA
            or abs(baseline[offset + 2] - current[offset + 2]) >= PIXEL_CHANNEL_DELTA
        ):
            changed += 1
            if changed >= PIXEL_CHANGE_COUNT:
                return True
    return False


def percentile(sorted_values: list[float], fraction: float) -> float:
    if not sorted_values:
        return 0.0
    if len(sorted_values) == 1:
        return sorted_values[0]
    position = (len(sorted_values) - 1) * fraction
    lower = math.floor(position)
    upper = math.ceil(position)
    if lower == upper:
        return sorted_values[lower]
    weight = position - lower
    return sorted_values[lower] * (1.0 - weight) + sorted_values[upper] * weight


def stats(values: list[float]) -> dict[str, Any]:
    if not values:
        return {"count": 0, "min": None, "median": None, "p95": None, "max": None, "mean": None, "all_ms": []}
    ordered = sorted(values)
    return {
        "count": len(values),
        "min": round(ordered[0], 2),
        "median": round(statistics.median(ordered), 2),
        "p95": round(percentile(ordered, 0.95), 2),
        "max": round(ordered[-1], 2),
        "mean": round(statistics.fmean(ordered), 2),
        "all_ms": [round(value, 2) for value in values],
    }


def replace_title(text: str, old: str, new: str) -> str:
    pattern = re.compile(r'("title"\s*:\s*")' + re.escape(old) + r'(")')
    matches = pattern.findall(text)
    if len(matches) != 1:
        raise HarnessError(
            f"expected exactly one JSON title equal to {old!r} in the list screen, found {len(matches)}"
        )
    return pattern.sub(lambda match: match.group(1) + new + match.group(2), text, count=1)


def generate_same_size_title(base: str) -> str:
    if not base.isascii():
        raise HarnessError("same-size trials require an ASCII base title")
    if base == "Posts":
        return "Toast"
    if not base:
        raise HarnessError("list screen title is empty")
    # Change the first character while keeping byte length identical.
    first = base[0]
    replacement = "X" if first != "X" else "Y"
    candidate = replacement + base[1:]
    if candidate == base:
        raise HarnessError("could not build a different same-size title")
    return candidate


class Harness:
    def __init__(self, args: argparse.Namespace) -> None:
        self.args = args
        self.repo_root = REPO_ROOT
        self.binary = Path(args.binary).expanduser().resolve()
        self.source_project = Path(args.project).expanduser().resolve()
        self.tmp_dir: Path | None = None
        self.runtime_dir: Path | None = None
        self.project_dir: Path | None = None
        self.sway_proc: subprocess.Popen[bytes] | None = None
        self.app_proc: subprocess.Popen[bytes] | None = None
        self.load_procs: list[subprocess.Popen[bytes]] = []
        self.sway_log = Path()
        self.app_log = Path()
        self.log_handle = None
        self.env: dict[str, str] = {}
        self.grim_env: dict[str, str] = {}
        self.screen_path: Path = Path()
        self.original_text = ""
        self.base_title = ""
        self.current_title = ""
        self.region = ""
        self.output_name = ""
        self.trace_seen = 0
        self.all_trace_ms: list[float] = []
        self.random = random.Random(args.seed)

    # ---- setup and cleanup -------------------------------------------------

    def validate_inputs(self) -> None:
        if not self.binary.is_file() or not os.access(self.binary, os.X_OK):
            raise HarnessError(f"binary is not executable: {self.binary}")
        if not (self.source_project / "schema.json").is_file():
            raise HarnessError(f"project has no schema.json: {self.source_project}")
        screens_dir = self.source_project / "screens"
        if not screens_dir.is_dir():
            raise HarnessError(f"project has no screens/ folder: {self.source_project}")
        candidates = sorted(screens_dir.glob("*.list.json"))
        preferred = screens_dir / "posts.list.json"
        if preferred in candidates:
            self.screen_path = preferred
        elif candidates:
            self.screen_path = candidates[0]
        else:
            raise HarnessError(f"no *.list.json screen found in {screens_dir}")
        for tool in ("sway", "swaymsg", "grim"):
            if shutil.which(tool) is None:
                raise HarnessError(f"required tool not found on PATH: {tool}")

    def setup(self) -> None:
        self.validate_inputs()
        self.tmp_dir = Path(tempfile.mkdtemp(prefix="railui-reload-harness-"))
        os.chmod(self.tmp_dir, 0o700)
        self.runtime_dir = self.tmp_dir / "runtime"
        self.runtime_dir.mkdir(mode=0o700)
        self.project_dir = self.tmp_dir / "project"
        self.project_dir.mkdir()
        self.sway_log = self.tmp_dir / "sway.log"
        self.app_log = self.tmp_dir / "app.log"

        # Copy just the files the runtime needs; never touch the source project.
        shutil.copy2(self.source_project / "schema.json", self.project_dir / "schema.json")
        shutil.copytree(self.source_project / "screens", self.project_dir / "screens")
        migrations = self.source_project / "migrations"
        if migrations.is_dir():
            shutil.copytree(migrations, self.project_dir / "migrations")
        else:
            (self.project_dir / "migrations").mkdir()

        copied_screen = self.project_dir / "screens" / self.screen_path.name
        self.original_text = copied_screen.read_text(encoding="utf-8")
        document = json.loads(self.original_text)
        title = document.get("title")
        if not isinstance(title, str) or not title:
            raise HarnessError(f"{self.screen_path.name} has no string title")
        self.base_title = title
        self.current_title = title
        self.screen_path = copied_screen

        x = min(220, max(0, self.args.width // 4))
        region_width = min(1000, self.args.width - x)
        region_height = min(160, self.args.height)
        if region_width <= 0 or region_height <= 0:
            raise HarnessError("output size is too small for the capture region")
        # grim's -g accepts slurp-style "x,y WxH" geometry.
        self.region = f"{x},0 {region_width}x{region_height}"

        self.start_sway_session()
        self.start_load()
        self.start_app()

    def start_sway_session(self) -> None:
        assert self.tmp_dir is not None and self.runtime_dir is not None
        conf = self.tmp_dir / "sway.conf"
        conf.write_text(
            "default_border none\n"
            "default_floating_border none\n"
            "gaps inner 0\n"
            "gaps outer 0\n"
            "xwayland disable\n",
            encoding="utf-8",
        )
        env = os.environ.copy()
        env.pop("DISPLAY", None)
        env.pop("WAYLAND_DISPLAY", None)
        env.pop("WAYLAND_SOCKET", None)
        env["XDG_RUNTIME_DIR"] = str(self.runtime_dir)
        env["WLR_BACKENDS"] = "headless"
        env["WLR_LIBINPUT_NO_DEVICES"] = "1"
        env["WLR_RENDERER"] = "pixman"
        with self.sway_log.open("wb") as sway_log:
            self.sway_proc = subprocess.Popen(
                ["sway", "--unsupported-gpu", "-c", str(conf)],
                env=env,
                stdout=sway_log,
                stderr=subprocess.STDOUT,
                start_new_session=True,
            )

        deadline = time.monotonic() + 10.0
        sway_sock: Path | None = None
        wayland_sock: Path | None = None
        while time.monotonic() < deadline:
            if self.sway_proc.poll() is not None:
                raise HarnessError(
                    "sway exited during startup:\n" + self.read_log_tail(self.sway_log)
                )
            for entry in self.runtime_dir.iterdir():
                name = entry.name
                if name.startswith("sway-ipc.") and name.endswith(".sock"):
                    sway_sock = entry
                elif name.startswith("wayland-") and not name.endswith(".lock") and entry.is_socket():
                    wayland_sock = entry
            if sway_sock and wayland_sock:
                break
            time.sleep(0.05)
        if sway_sock is None or wayland_sock is None:
            raise HarnessError(
                "timed out waiting for headless sway sockets:\n" + self.read_log_tail(self.sway_log)
            )

        self.sway_env = env.copy()
        self.sway_env["SWAYSOCK"] = str(sway_sock)
        self.sway_env["WAYLAND_DISPLAY"] = wayland_sock.name
        self.grim_env = {
            "PATH": env.get("PATH", "/usr/bin:/bin"),
            "XDG_RUNTIME_DIR": str(self.runtime_dir),
            "WAYLAND_DISPLAY": wayland_sock.name,
            "HOME": env.get("HOME", str(self.tmp_dir)),
        }
        self.env = env.copy()
        self.env["SWAYSOCK"] = str(sway_sock)
        self.env["WAYLAND_DISPLAY"] = wayland_sock.name
        self.env.pop("DISPLAY", None)
        self.env["RAILUI_TRACE"] = "1"
        self.env["RAILUI_SMOKE"] = "1"
        self.env.pop("RAILUI_NO_WATCH", None)
        assert self.project_dir is not None
        self.env["RAILUI_PROJECT_DIR"] = str(self.project_dir)

        outputs = self.swaymsg_json(["-t", "get_outputs"])
        if not outputs:
            raise HarnessError("headless sway reported no outputs")
        self.output_name = outputs[0]["name"]
        mode = f"{self.args.width}x{self.args.height}"
        result = self.run_swaymsg(["output", self.output_name, "resolution", mode])
        replies = result if isinstance(result, list) else [result]
        if not any(isinstance(reply, dict) and reply.get("success") for reply in replies):
            raise HarnessError(f"could not set output resolution {mode}: {result}")
        deadline = time.monotonic() + 3.0
        while time.monotonic() < deadline:
            outputs = self.swaymsg_json(["-t", "get_outputs"])
            current = outputs[0].get("current_mode") if outputs else None
            if current and current.get("width") == self.args.width and current.get("height") == self.args.height:
                break
            time.sleep(0.05)
        else:
            raise HarnessError(
                f"output {self.output_name} did not reach {mode}; got {outputs}"
            )
        time.sleep(0.2)

    def swaymsg_json(self, extra: list[str]) -> Any:
        run = subprocess.run(
            ["swaymsg", "-s", self.sway_env["SWAYSOCK"], *extra],
            env=self.sway_env,
            capture_output=True,
            text=True,
            timeout=5,
            check=False,
        )
        if run.returncode != 0:
            raise HarnessError(
                f"swaymsg {' '.join(extra)} failed ({run.returncode}): {run.stderr.strip()}"
            )
        try:
            return json.loads(run.stdout)
        except json.JSONDecodeError as exc:
            raise HarnessError(f"swaymsg returned invalid JSON: {exc}") from exc

    def run_swaymsg(self, extra: list[str]) -> Any:
        run = subprocess.run(
            ["swaymsg", "-s", self.sway_env["SWAYSOCK"], *extra],
            env=self.sway_env,
            capture_output=True,
            text=True,
            timeout=5,
            check=False,
        )
        if run.returncode != 0:
            raise HarnessError(
                f"swaymsg {' '.join(extra)} failed ({run.returncode}): {run.stderr.strip()}"
            )
        try:
            return json.loads(run.stdout)
        except json.JSONDecodeError:
            return {"stdout": run.stdout.strip()}

    def start_load(self) -> None:
        for _ in range(self.args.load):
            proc = subprocess.Popen(
                [sys.executable, "-c", "while True: pass"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
            self.load_procs.append(proc)

    def start_app(self) -> None:
        assert self.project_dir is not None
        self.log_handle = self.app_log.open("wb")
        self.app_proc = subprocess.Popen(
            [str(self.binary)],
            cwd=self.project_dir,
            env=self.env,
            stdout=self.log_handle,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        startup_timeout = 20.0 if self.args.load else 12.0
        deadline = time.monotonic() + startup_timeout
        saw_window = False
        saw_render = False
        while time.monotonic() < deadline:
            text = self.app_log_text()
            saw_window = "railui: window opened" in text
            saw_render = "first render in" in text
            if saw_window and saw_render:
                break
            if self.app_proc.poll() is not None:
                raise HarnessError(
                    "app exited during startup:\n" + self.read_log_tail(self.app_log)
                )
            if "panicked at" in text:
                raise HarnessError("app panicked during startup:\n" + self.read_log_tail(self.app_log))
            time.sleep(0.05)
        if not (saw_window and saw_render):
            raise HarnessError(
                "timed out waiting for app first render (window_opened="
                f"{saw_window}, first_render={saw_render}):\n" + self.read_log_tail(self.app_log)
            )
        time.sleep(0.25)
        # Wait for the first captured frame to be stable across two captures.
        previous = self.capture()
        deadline = time.monotonic() + 3.0
        while time.monotonic() < deadline:
            time.sleep(0.08)
            current = self.capture()
            if not frame_changed(previous, current):
                break
            previous = current
        else:
            raise HarnessError("initial window capture did not stabilize")
        self.ensure_alive()

    def cleanup(self) -> None:
        for proc in [self.app_proc, *self.load_procs]:
            if proc is None:
                continue
            if proc.poll() is None:
                try:
                    proc.terminate()
                except ProcessLookupError:
                    pass
                try:
                    proc.wait(timeout=2.0)
                except subprocess.TimeoutExpired:
                    try:
                        proc.kill()
                    except ProcessLookupError:
                        pass
                    try:
                        proc.wait(timeout=2.0)
                    except subprocess.TimeoutExpired:
                        pass
        self.app_proc = None
        self.load_procs = []
        if self.log_handle is not None:
            try:
                self.log_handle.close()
            except OSError:
                pass
            self.log_handle = None
        if self.sway_proc is not None:
            if self.sway_proc.poll() is None:
                try:
                    self.sway_proc.terminate()
                except ProcessLookupError:
                    pass
                try:
                    self.sway_proc.wait(timeout=3.0)
                except subprocess.TimeoutExpired:
                    try:
                        self.sway_proc.kill()
                    except ProcessLookupError:
                        pass
                    try:
                        self.sway_proc.wait(timeout=2.0)
                    except subprocess.TimeoutExpired:
                        pass
            self.sway_proc = None
        if self.tmp_dir is not None:
            shutil.rmtree(self.tmp_dir, ignore_errors=True)
            self.tmp_dir = None

    # ---- process/log/capture helpers --------------------------------------

    def read_log_tail(self, path: Path, lines: int = 30) -> str:
        try:
            content = path.read_text(encoding="utf-8", errors="replace").splitlines()
        except OSError:
            return "(log unavailable)"
        return "\n".join(content[-lines:]) or "(empty log)"

    def app_log_text(self) -> str:
        try:
            return self.app_log.read_text(encoding="utf-8", errors="replace")
        except OSError:
            return ""

    def ensure_alive(self) -> None:
        if self.app_proc is None:
            raise HarnessError("app process is missing")
        if self.app_proc.poll() is not None:
            raise HarnessError(
                f"app exited unexpectedly with code {self.app_proc.returncode}:\n"
                + self.read_log_tail(self.app_log)
            )
        text = self.app_log_text()
        if "panicked at" in text:
            raise HarnessError("app panicked:\n" + self.read_log_tail(self.app_log))

    def capture(self) -> bytes:
        run = subprocess.run(
            ["grim", "-t", "ppm", "-g", self.region, "-"],
            env=self.grim_env,
            capture_output=True,
            timeout=3.0,
            check=False,
        )
        if run.returncode != 0:
            raise HarnessError(
                f"grim failed ({run.returncode}): {run.stderr.decode('utf-8', 'replace').strip()}"
            )
        pixels = parse_ppm(run.stdout)
        expected = self.expected_region_bytes()
        if len(pixels) != expected:
            raise HarnessError(
                f"capture returned {len(pixels)} bytes, expected {expected} for region {self.region}"
            )
        return pixels

    def expected_region_bytes(self) -> int:
        match = re.fullmatch(r"\d+,\d+ (\d+)x(\d+)", self.region)
        if match is None:
            raise HarnessError(f"invalid region {self.region}")
        return int(match.group(1)) * int(match.group(2)) * 3

    def trace_lines(self) -> list[tuple[int, int]]:
        result: list[tuple[int, int]] = []
        for match in TRACE_RELOAD_RE.finditer(self.app_log_text()):
            result.append((int(match.group(1)), int(match.group(2))))
        return result

    def collect_new_trace(self, previous_count: int, wait: bool = True) -> tuple[int, int | None]:
        deadline = time.monotonic() + (0.15 if wait else 0.0)
        while True:
            lines = self.trace_lines()
            if len(lines) > previous_count:
                new = lines[previous_count:]
                for handler_ms, _ in new:
                    self.all_trace_ms.append(float(handler_ms))
                self.trace_seen = len(lines)
                return len(new), new[-1][0]
            if time.monotonic() >= deadline:
                self.trace_seen = len(lines)
                return 0, None
            time.sleep(0.02)

    def gap(self) -> None:
        low = self.args.gap_min_ms / 1000.0
        high = self.args.gap_max_ms / 1000.0
        if high <= 0:
            return
        time.sleep(self.random.uniform(low, high))

    def atomic_write(self, text: str) -> float:
        """Write text via sibling temp file + os.replace; return write duration in ms."""
        assert self.project_dir is not None
        start = time.monotonic_ns()
        temp_path = self.screen_path.with_name(f".{self.screen_path.name}.harness.tmp")
        temp_path.write_text(text, encoding="utf-8")
        os.replace(temp_path, self.screen_path)
        return (time.monotonic_ns() - start) / 1_000_000.0

    def write_title(self, old: str, new: str, restore_mtime: bool = False) -> tuple[float, dict[str, Any]]:
        text = self.screen_path.read_text(encoding="utf-8")
        before = self.screen_path.stat()
        new_text = replace_title(text, old, new)
        if restore_mtime and len(new_text.encode("utf-8")) != before.st_size:
            raise HarnessError("same-size title change altered the byte length")
        start_ns = time.monotonic_ns()
        temp_path = self.screen_path.with_name(f".{self.screen_path.name}.harness.tmp")
        temp_path.write_text(new_text, encoding="utf-8")
        os.replace(temp_path, self.screen_path)
        if restore_mtime:
            os.utime(self.screen_path, ns=(before.st_atime_ns, before.st_mtime_ns))
        end_ns = time.monotonic_ns()
        after = self.screen_path.stat()
        info = {
            "size_unchanged": before.st_size == after.st_size,
            "mtime_unchanged": before.st_mtime_ns == after.st_mtime_ns,
            "size_bytes": after.st_size,
        }
        if restore_mtime and (not info["size_unchanged"] or not info["mtime_unchanged"]):
            raise HarnessError(
                f"same-size write check failed: size_unchanged={info['size_unchanged']} "
                f"mtime_unchanged={info['mtime_unchanged']}"
            )
        return (end_ns - start_ns) / 1_000_000.0, info

    def wait_changed(self, baseline: bytes, timeout_ms: int) -> tuple[float, bytes, int]:
        """Poll grim until frame differs from baseline; return elapsed ms, frame, captures."""
        start_ns = time.monotonic_ns()
        deadline = start_ns + timeout_ms * 1_000_000
        captures = 0
        while time.monotonic_ns() < deadline:
            pixels = self.capture()
            return_ns = time.monotonic_ns()
            captures += 1
            if frame_changed(baseline, pixels):
                elapsed_ms = (return_ns - start_ns) / 1_000_000.0
                return elapsed_ms, pixels, captures
            self.ensure_alive()
        raise HarnessError(
            f"timed out after {timeout_ms} ms waiting for a changed frame "
            f"({captures} captures); app log tail:\n{self.read_log_tail(self.app_log)}"
        )

    def verify_stays_changed(self, baseline: bytes, changed: bytes) -> bool:
        if not frame_changed(baseline, changed):
            raise HarnessError("first changed frame reverted before confirmation")
        time.sleep(0.08)
        later = self.capture()
        if not frame_changed(baseline, later):
            raise HarnessError("repainted change was gone on the confirmation capture")
        return True

    def write_valid_for_transition(self, new_title: str) -> None:
        old = self.current_title
        if new_title != old:
            baseline = self.capture()
            self.gap()
            baseline = self.capture()
            self.write_title(old, new_title)
            _, _, _ = self.wait_changed(baseline, self.args.timeout_ms)
            self.current_title = new_title
            time.sleep(0.25)
        else:
            time.sleep(0.2)

    # ---- trial phases ------------------------------------------------------

    def run_valid_trials(self) -> dict[str, Any]:
        entries: list[dict[str, Any]] = []
        alternate = "Reload" if self.base_title != "Reload" else "Reloaded"
        for number in range(1, self.args.trials + 1):
            old = self.current_title
            new = alternate if old == self.base_title else self.base_title
            if new == old:
                raise HarnessError("valid title alternate matches current title")
            self.gap()
            baseline = self.capture()
            trace_before = len(self.trace_lines())
            write_ms, _ = self.write_title(old, new)
            elapsed_ms, frame, captures = self.wait_changed(baseline, self.args.timeout_ms)
            stayed = self.verify_stays_changed(baseline, frame)
            new_trace, handler_ms = self.collect_new_trace(trace_before)
            self.ensure_alive()
            self.current_title = new
            entry = {
                "trial": number,
                "from": old,
                "to": new,
                "ms": round(elapsed_ms, 2),
                "write_ms": round(write_ms, 3),
                "captures": captures,
                "stayed_changed": stayed,
                "trace_attempts": new_trace,
                "trace_attempt_ms": handler_ms,
            }
            entries.append(entry)
            log(
                f"valid {number}/{self.args.trials}: {elapsed_ms:.1f} ms "
                f"({old} -> {new}, {captures} captures, trace attempts={new_trace})"
            )
            time.sleep(0.05)
        values = [entry["ms"] for entry in entries]
        return {
            "trials": entries,
            "stats": stats(values),
            "under_200ms": sum(1 for value in values if value < 200.0),
        }

    def run_same_size_trials(self) -> dict[str, Any] | None:
        if self.args.same_size_trials <= 0:
            return None
        self.write_valid_for_transition(self.base_title)
        alternate = generate_same_size_title(self.base_title)
        if len(alternate.encode("utf-8")) != len(self.base_title.encode("utf-8")):
            raise HarnessError("same-size alternate title has a different byte length")
        entries: list[dict[str, Any]] = []
        for number in range(1, self.args.same_size_trials + 1):
            old = self.current_title
            new = alternate if old == self.base_title else self.base_title
            self.gap()
            baseline = self.capture()
            trace_before = len(self.trace_lines())
            write_ms, info = self.write_title(old, new, restore_mtime=True)
            elapsed_ms, frame, captures = self.wait_changed(baseline, self.args.timeout_ms)
            stayed = self.verify_stays_changed(baseline, frame)
            new_trace, handler_ms = self.collect_new_trace(trace_before)
            self.ensure_alive()
            self.current_title = new
            entry = {
                "trial": number,
                "from": old,
                "to": new,
                "ms": round(elapsed_ms, 2),
                "write_ms": round(write_ms, 3),
                "captures": captures,
                "stayed_changed": stayed,
                "trace_attempts": new_trace,
                "trace_attempt_ms": handler_ms,
                **info,
            }
            entries.append(entry)
            log(
                f"same-size {number}/{self.args.same_size_trials}: {elapsed_ms:.1f} ms "
                f"({old} -> {new}, size={info['size_bytes']}, mtime unchanged)"
            )
            time.sleep(0.05)
        values = [entry["ms"] for entry in entries]
        return {
            "trials": entries,
            "stats": stats(values),
            "under_200ms": sum(1 for value in values if value < 200.0),
        }

    def run_invalid_trials(self) -> dict[str, Any] | None:
        if self.args.invalid_trials <= 0:
            return None
        self.write_valid_for_transition(self.base_title)
        show_entries: list[dict[str, Any]] = []
        recover_entries: list[dict[str, Any]] = []
        invalid_text = "{ this is not valid json\n"
        for number in range(1, self.args.invalid_trials + 1):
            self.gap()
            valid_baseline = self.capture()
            trace_before = len(self.trace_lines())
            show_write_ms = self.atomic_write(invalid_text)
            show_ms, error_frame, show_captures = self.wait_changed(
                valid_baseline, self.args.timeout_ms
            )
            time.sleep(0.12)
            confirmation = self.capture()
            if not frame_changed(valid_baseline, confirmation):
                raise HarnessError("error banner frame disappeared before confirmation")
            show_trace, show_handler_ms = self.collect_new_trace(trace_before)
            self.ensure_alive()
            show_entry = {
                "trial": number,
                "show_ms": round(show_ms, 2),
                "write_ms": round(show_write_ms, 3),
                "captures": show_captures,
                "stayed_changed": True,
                "trace_attempts": show_trace,
                "trace_attempt_ms": show_handler_ms,
            }
            show_entries.append(show_entry)

            trace_before = len(self.trace_lines())
            recover_write_ms = self.atomic_write(self.original_text)
            recover_ms, recovered_frame, recover_captures = self.wait_changed(
                error_frame, self.args.timeout_ms
            )
            time.sleep(0.12)
            recovery_confirmation = self.capture()
            if not frame_changed(error_frame, recovery_confirmation):
                raise HarnessError("recovered frame reverted before confirmation")
            recover_trace, recover_handler_ms = self.collect_new_trace(trace_before)
            self.ensure_alive()
            self.current_title = self.base_title
            recover_entry = {
                "trial": number,
                "recover_ms": round(recover_ms, 2),
                "write_ms": round(recover_write_ms, 3),
                "captures": recover_captures,
                "stayed_changed": True,
                "trace_attempts": recover_trace,
                "trace_attempt_ms": recover_handler_ms,
            }
            recover_entries.append(recover_entry)
            log(
                f"invalid {number}/{self.args.invalid_trials}: banner {show_ms:.1f} ms, "
                f"recovery {recover_ms:.1f} ms (includes 80 ms settle window for banner)"
            )
            time.sleep(0.25)
        return {
            "show_trials": show_entries,
            "show_stats": stats([entry["show_ms"] for entry in show_entries]),
            "recover_trials": recover_entries,
            "recover_stats": stats([entry["recover_ms"] for entry in recover_entries]),
        }

    # ---- report ------------------------------------------------------------

    def run(self) -> dict[str, Any]:
        self.setup()
        self.ensure_alive()
        valid = self.run_valid_trials()
        same_size = self.run_same_size_trials()
        invalid = self.run_invalid_trials()
        self.ensure_alive()
        text = self.app_log_text()
        panic_lines = [line for line in text.splitlines() if "panicked at" in line]
        if panic_lines:
            raise HarnessError("app log contains panic lines: " + "; ".join(panic_lines))
        trace = {
            "attempt_ms": [round(value, 2) for value in self.all_trace_ms],
            "stats": stats(self.all_trace_ms),
            "count": len(self.all_trace_ms),
        }
        summary = {
            "environment": {
                "date": dt.datetime.now().astimezone().isoformat(timespec="seconds"),
                "host": os.uname().nodename,
                "cpu_count": os.cpu_count(),
                "width": self.args.width,
                "height": self.args.height,
                "load": self.args.load,
                "output": self.output_name,
                "binary": str(self.binary),
                "project": str(self.source_project),
                "screen": self.screen_path.name,
                "base_title": self.base_title,
            },
            "params": {
                "trials": self.args.trials,
                "same_size_trials": self.args.same_size_trials,
                "invalid_trials": self.args.invalid_trials,
                "timeout_ms": self.args.timeout_ms,
                "seed": self.args.seed,
                "gap_min_ms": self.args.gap_min_ms,
                "gap_max_ms": self.args.gap_max_ms,
                "capture_region": self.region,
                "pixel_channel_delta": PIXEL_CHANNEL_DELTA,
                "pixel_change_count": PIXEL_CHANGE_COUNT,
                "metric": "write completion to first changed frame (capture-return upper bound)",
                "p95_method": "linear interpolation between sorted samples",
            },
            "valid": valid,
            "same_size": same_size,
            "invalid": invalid,
            "trace": trace,
            "app": {"stayed_alive": True, "panic_lines": panic_lines},
        }
        return summary


def print_summary(summary: dict[str, Any]) -> None:
    env = summary["environment"]
    log(
        f"{env['date']} {env['width']}x{env['height']} load={env['load']} "
        f"cpu_count={env['cpu_count']}"
    )
    for key in ("valid", "same_size"):
        section = summary[key]
        if section:
            st = section["stats"]
            log(
                f"{key}: n={st['count']} median={st['median']} ms p95={st['p95']} ms "
                f"max={st['max']} ms under_200ms={section['under_200ms']}/{st['count']}"
            )
    if summary["invalid"]:
        show = summary["invalid"]["show_stats"]
        rec = summary["invalid"]["recover_stats"]
        log(
            f"invalid banner: n={show['count']} median={show['median']} ms max={show['max']} ms; "
            f"recovery: n={rec['count']} median={rec['median']} ms max={rec['max']} ms"
        )
    trace = summary["trace"]["stats"]
    log(f"reload handler trace: n={trace['count']} median={trace['median']} ms max={trace['max']} ms")


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    harness = Harness(args)

    def handle_sigterm(_signum: int, _frame: Any) -> None:
        raise KeyboardInterrupt

    previous_term = signal.signal(signal.SIGTERM, handle_sigterm)
    try:
        summary = harness.run()
        if args.json_path:
            path = Path(args.json_path).expanduser()
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
        print_summary(summary)
        print(json.dumps(summary, indent=2))
        return 0
    except KeyboardInterrupt:
        log("interrupted; cleaning up")
        return 130
    except HarnessError as exc:
        log(f"error: {exc}")
        if harness.app_log.exists():
            log("app log tail:\n" + harness.read_log_tail(harness.app_log))
        return 1
    except Exception as exc:  # noqa: BLE001 - report unexpected setup errors cleanly
        log(f"unexpected error: {type(exc).__name__}: {exc}")
        return 1
    finally:
        harness.cleanup()
        signal.signal(signal.SIGTERM, previous_term)


if __name__ == "__main__":
    sys.exit(main())
