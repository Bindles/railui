#!/usr/bin/env python3
"""Repeatable startup-latency harness for railui.

Starts an isolated headless Sway output, launches a fresh release app process
per trial, and measures from immediately before subprocess.Popen until the
runtime's `railui: first render in N ms` trace line is observed. The total is a
spawn-to-first-render-log upper bound: it includes process spawn, dynamic
linking, project load, window creation, the first render call, and the stderr
pipe read. It does not prove that a frame reached the compositor or monitor.

The runtime also prints `railui: project load took N ms` with RAILUI_TRACE=1,
so each trial reports the project-load part (schema, screens, store open,
migrations, schema check) and the later UI first-render part separately.

By default, measured processes run against an already migrated project copy
(created by one excluded warm-up launch). `--fresh-db-trials N` deletes the
SQLite files before each of N additional launches so migrations are included.
`--evict-cache` calls posix_fadvise(POSIX_FADV_DONTNEED) on the app binary and
copied project files before each launch; shared libraries and OS-wide cache are
not dropped. Without `--evict-cache`, the OS page cache is warm.

Dependencies: Python 3 standard library plus sway and swaymsg. No PIL,
ImageMagick, or extra Python packages are needed. The temp project and session
are always removed and child processes are stopped, including on failure.

JSON summary keys:
  environment: date, kernel, machine, cpu_count, width, height, binary,
               project, evict_cache, cache_scope
  params:      trials, fresh_db_trials, timeout_ms, warmup_runs
  warmup:      the excluded DB-initializing launch
  existing_db: {"trials": [...], "stats": {...}, ...} or null
  fresh_db:    {"trials": [...], "stats": {...}, ...} or null
Each group has stats for total_ms (spawn to first-render log), project_load_ms,
ui_render_ms, overhead_ms (the remainder), window_opened_ms, the trial list,
under_300_ms, and all_under_300_ms. stats objects contain count, min, median,
p95, max, mean, and all_ms; p95 uses linear interpolation between sorted samples.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import math
import os
import re
import selectors
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

REPO_ROOT = Path(__file__).resolve().parent.parent
PROJECT_LOAD_RE = re.compile(r"railui: project load took (\d+) ms")
FIRST_RENDER_RE = re.compile(r"railui: first render in (\d+) ms")
TARGET_MS = 300.0


class HarnessError(RuntimeError):
    """Setup or measurement failure with a user-facing message."""


def log(message: str) -> None:
    print(f"cold_start_harness: {message}", file=sys.stderr, flush=True)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        prog="scripts/cold_start_harness.py",
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=(
            "Example:\n"
            "  python3 scripts/cold_start_harness.py --trials 10 --fresh-db-trials 5 \\\n"
            "    --evict-cache --json /tmp/cold_start.json\n"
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
    parser.add_argument("--width", type=int, default=1240, help="headless output width (default 1240)")
    parser.add_argument("--height", type=int, default=800, help="headless output height (default 800)")
    parser.add_argument(
        "--trials",
        type=int,
        default=10,
        help="fresh-process launches against the migrated project copy (default 10)",
    )
    parser.add_argument(
        "--fresh-db-trials",
        type=int,
        default=0,
        help="additional launches that delete railui.db before starting so migrations run (default 0)",
    )
    parser.add_argument(
        "--evict-cache",
        action="store_true",
        help="evict the app binary and copied project files from the page cache before each launch",
    )
    parser.add_argument(
        "--timeout-ms",
        type=int,
        default=10000,
        help="per-launch timeout waiting for the first-render line (default 10000)",
    )
    parser.add_argument(
        "--json",
        dest="json_path",
        default=None,
        help="also write the JSON summary to this path",
    )
    args = parser.parse_args(argv)
    if args.width < 320 or args.height < 200:
        parser.error("--width must be >= 320 and --height must be >= 200")
    if args.trials < 0 or args.fresh_db_trials < 0:
        parser.error("trial counts must be non-negative")
    if args.trials + args.fresh_db_trials == 0:
        parser.error("at least one trial count must be positive")
    if args.timeout_ms < 100:
        parser.error("--timeout-ms must be >= 100")
    return args


def stats(values: list[float]) -> dict[str, Any]:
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
    position = (len(ordered) - 1) * 0.95
    lower = math.floor(position)
    upper = math.ceil(position)
    p95 = ordered[lower] if lower == upper else (
        ordered[lower] * (upper - position) + ordered[upper] * (position - lower)
    )
    return {
        "count": len(ordered),
        "min": round(ordered[0], 2),
        "median": round(statistics.median(ordered), 2),
        "p95": round(p95, 2),
        "max": round(ordered[-1], 2),
        "mean": round(statistics.fmean(ordered), 2),
        "all_ms": [round(value, 2) for value in values],
    }


def evict_file(path: Path) -> None:
    fd = os.open(path, os.O_RDONLY)
    try:
        os.posix_fadvise(fd, 0, 0, os.POSIX_FADV_DONTNEED)
    finally:
        os.close(fd)


def terminate_process(proc: subprocess.Popen | None) -> None:
    if proc is None or proc.poll() is not None:
        return
    try:
        proc.terminate()
        proc.wait(timeout=3.0)
    except Exception:
        try:
            proc.kill()
            proc.wait(timeout=2.0)
        except Exception:
            pass


class StartupHarness:
    def __init__(self, args: argparse.Namespace) -> None:
        self.args = args
        self.binary = Path(args.binary).resolve()
        self.source_project = Path(args.project).resolve()
        self.tmp_dir: Path | None = None
        self.runtime_dir: Path | None = None
        self.project_dir: Path | None = None
        self.sway_log: Path | None = None
        self.sway_log_handle: Any = None
        self.sway_proc: subprocess.Popen | None = None
        self.env: dict[str, str] = {}
        self.sway_env: dict[str, str] = {}
        self.app_proc: subprocess.Popen | None = None
        self.panic_lines: list[str] = []

    def validate_inputs(self) -> None:
        if not self.binary.is_file() or not os.access(self.binary, os.X_OK):
            raise HarnessError(f"binary is not executable: {self.binary}")
        if not (self.source_project / "schema.json").is_file():
            raise HarnessError(f"project has no schema.json: {self.source_project}")
        if not (self.source_project / "screens").is_dir():
            raise HarnessError(f"project has no screens/ folder: {self.source_project}")
        if shutil.which("sway") is None or shutil.which("swaymsg") is None:
            raise HarnessError("required tool not found on PATH: sway and swaymsg")
        if self.args.evict_cache and not hasattr(os, "posix_fadvise"):
            raise HarnessError("--evict-cache needs os.posix_fadvise (Linux)")

    def setup(self) -> None:
        self.validate_inputs()
        self.tmp_dir = Path(tempfile.mkdtemp(prefix="railui-cold-start-harness-"))
        os.chmod(self.tmp_dir, 0o700)
        self.runtime_dir = self.tmp_dir / "runtime"
        self.runtime_dir.mkdir(mode=0o700)
        self.project_dir = self.tmp_dir / "project"
        self.project_dir.mkdir()
        self.sway_log = self.tmp_dir / "sway.log"

        # Copy only the files the runtime needs; never touch the source project.
        shutil.copy2(self.source_project / "schema.json", self.project_dir / "schema.json")
        shutil.copytree(self.source_project / "screens", self.project_dir / "screens")
        migrations = self.source_project / "migrations"
        if migrations.is_dir():
            shutil.copytree(migrations, self.project_dir / "migrations")
        else:
            (self.project_dir / "migrations").mkdir()

        self.start_sway_session()

    def start_sway_session(self) -> None:
        assert self.tmp_dir is not None and self.runtime_dir is not None
        conf = self.tmp_dir / "sway.conf"
        conf.write_text(
            "xwayland disable\n"
            "default_border none\n"
            "default_floating_border none\n"
            "gaps inner 0\n"
            "gaps outer 0\n"
            f"output * resolution {self.args.width}x{self.args.height}\n",
            encoding="utf-8",
        )
        env = os.environ.copy()
        env.pop("DISPLAY", None)
        env.pop("WAYLAND_DISPLAY", None)
        env.pop("WAYLAND_SOCKET", None)
        env.pop("SWAYSOCK", None)
        env["XDG_RUNTIME_DIR"] = str(self.runtime_dir)
        env["WLR_BACKENDS"] = "headless"
        env["WLR_LIBINPUT_NO_DEVICES"] = "1"
        env["WLR_RENDERER"] = "pixman"
        assert self.sway_log is not None
        self.sway_log_handle = self.sway_log.open("wb")
        self.sway_proc = subprocess.Popen(
            ["sway", "--unsupported-gpu", "-c", str(conf)],
            env=env,
            stdout=self.sway_log_handle,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )

        deadline = time.monotonic() + 10.0
        sway_sock: Path | None = None
        wayland_sock: Path | None = None
        while time.monotonic() < deadline:
            if self.sway_proc.poll() is not None:
                raise HarnessError(
                    "sway exited during startup:\n" + self.read_sway_log_tail()
                )
            for entry in self.runtime_dir.iterdir():
                name = entry.name
                if name.startswith("sway-ipc.") and name.endswith(".sock"):
                    sway_sock = entry
                elif name.startswith("wayland-") and not name.endswith(".lock") and entry.is_socket():
                    wayland_sock = entry
            if sway_sock and wayland_sock:
                break
            time.sleep(0.02)
        if sway_sock is None or wayland_sock is None:
            raise HarnessError(
                "timed out waiting for headless sway sockets:\n" + self.read_sway_log_tail()
            )

        self.sway_env = env.copy()
        self.sway_env["SWAYSOCK"] = str(sway_sock)
        self.sway_env["WAYLAND_DISPLAY"] = wayland_sock.name
        self.env = self.sway_env.copy()
        self.env["HOME"] = env.get("HOME", str(self.tmp_dir))
        self.env["RAILUI_TRACE"] = "1"
        self.env["RAILUI_SMOKE"] = "1"
        self.env.pop("RAILUI_NO_WATCH", None)
        self.env.pop("RAILUI_START_SCREEN", None)
        assert self.project_dir is not None
        self.env["RAILUI_PROJECT_DIR"] = str(self.project_dir)

        outputs = self.swaymsg(["-t", "get_outputs"])
        if not outputs:
            raise HarnessError("headless sway reported no outputs")
        output = outputs[0]
        current = output.get("current_mode") or {}
        if (current.get("width"), current.get("height")) != (self.args.width, self.args.height):
            mode = f"{self.args.width}x{self.args.height}"
            self.swaymsg(["output", output["name"], "resolution", mode], require_json=False)
            deadline = time.monotonic() + 3.0
            while time.monotonic() < deadline:
                outputs = self.swaymsg(["-t", "get_outputs"])
                current = (outputs[0].get("current_mode") or {}) if outputs else {}
                if (current.get("width"), current.get("height")) == (
                    self.args.width,
                    self.args.height,
                ):
                    break
                time.sleep(0.05)
            else:
                raise HarnessError(
                    f"output {output.get('name')} did not reach {mode}; got {outputs}"
                )
        time.sleep(0.2)

    def read_sway_log_tail(self) -> str:
        if self.sway_log is None or not self.sway_log.exists():
            return "(no sway log)"
        return self.sway_log.read_text(errors="replace")[-4000:]

    def swaymsg(self, extra: list[str], *, require_json: bool = True) -> Any:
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
            if require_json:
                raise HarnessError(f"swaymsg returned invalid JSON: {exc}") from exc
            return {"stdout": run.stdout.strip()}

    def evict_cache(self) -> None:
        assert self.project_dir is not None
        evict_file(self.binary)
        for path in sorted(self.project_dir.rglob("*")):
            if path.is_file():
                evict_file(path)

    def run_trial(self, *, fresh_db: bool) -> dict[str, Any]:
        assert self.project_dir is not None
        if fresh_db:
            for name in ("railui.db", "railui.db-wal", "railui.db-shm"):
                try:
                    (self.project_dir / name).unlink()
                except FileNotFoundError:
                    pass
        if self.args.evict_cache:
            self.evict_cache()

        t0_ns = time.monotonic_ns()
        proc = subprocess.Popen(
            [str(self.binary)],
            cwd=self.project_dir,
            env=self.env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            start_new_session=True,
        )
        self.app_proc = proc
        spawn_call_ms = (time.monotonic_ns() - t0_ns) / 1_000_000

        selector = None
        try:
            selector = selectors.DefaultSelector()
            assert proc.stderr is not None
            selector.register(proc.stderr, selectors.EVENT_READ)
            buf = b""
            lines: list[str] = []
            project_load_ms: int | None = None
            ui_render_ms: int | None = None
            window_obs_ns: int | None = None
            render_obs_ns: int | None = None
            deadline = time.monotonic() + self.args.timeout_ms / 1000.0
            while time.monotonic() < deadline:
                for key, _ in selector.select(0.05):
                    chunk = os.read(key.fileobj.fileno(), 4096)
                    if not chunk:
                        continue
                    now_ns = time.monotonic_ns()
                    buf += chunk
                    while b"\n" in buf:
                        raw, buf = buf.split(b"\n", 1)
                        text = raw.decode("utf-8", errors="replace")
                        lines.append(text)
                        if "panicked at" in text:
                            self.panic_lines.append(text)
                        if project_load_ms is None:
                            match = PROJECT_LOAD_RE.search(text)
                            if match:
                                project_load_ms = int(match.group(1))
                        if window_obs_ns is None and "railui: window opened" in text:
                            window_obs_ns = now_ns
                        if render_obs_ns is None:
                            match = FIRST_RENDER_RE.search(text)
                            if match:
                                render_obs_ns = now_ns
                                ui_render_ms = int(match.group(1))
                if render_obs_ns is not None:
                    break
                if proc.poll() is not None:
                    break
            if lines and any("panicked at" in line for line in lines):
                raise HarnessError("app panicked during startup:\n" + "\n".join(lines[-20:]))
            if render_obs_ns is None:
                tail = "\n".join(lines[-20:])
                raise HarnessError(
                    f"timed out or exited before first render (exit={proc.poll()}):\n{tail}"
                )
            if project_load_ms is None:
                raise HarnessError(
                    "binary did not print `railui: project load took N ms`; rebuild the release binary"
                )
            if window_obs_ns is None:
                tail = "\n".join(lines[-20:])
                raise HarnessError(
                    "binary did not print `railui: window opened`; use RAILUI_SMOKE=1 and check the binary:\n"
                    + tail
                )
            if proc.poll() is not None:
                raise HarnessError(
                    f"app exited immediately after first render (exit={proc.returncode})"
                )
            total_ms = (render_obs_ns - t0_ns) / 1_000_000
            window_ms = (window_obs_ns - t0_ns) / 1_000_000
            overhead_ms = total_ms - project_load_ms - ui_render_ms
            return {
                "total_ms": round(total_ms, 2),
                "project_load_ms": project_load_ms,
                "ui_render_ms": ui_render_ms,
                "overhead_ms": round(overhead_ms, 2),
                "spawn_call_ms": round(spawn_call_ms, 2),
                "window_opened_ms": round(window_ms, 2),
                "stayed_alive": True,
            }
        finally:
            if selector is not None:
                try:
                    selector.close()
                except Exception:
                    pass
            terminate_process(proc)
            if proc.stderr is not None:
                try:
                    proc.stderr.close()
                except OSError:
                    pass
            self.app_proc = None

    def group(self, trials: list[dict[str, Any]]) -> dict[str, Any]:
        totals = [trial["total_ms"] for trial in trials]
        windows = [trial["window_opened_ms"] for trial in trials if trial["window_opened_ms"] is not None]
        return {
            "trials": trials,
            "stats": stats(totals),
            "project_load_ms": stats([float(trial["project_load_ms"]) for trial in trials]),
            "ui_render_ms": stats([float(trial["ui_render_ms"]) for trial in trials]),
            "overhead_ms": stats([float(trial["overhead_ms"]) for trial in trials]),
            "spawn_call_ms": stats([float(trial["spawn_call_ms"]) for trial in trials]),
            "window_opened_ms": stats(windows),
            "under_300_ms": sum(1 for value in totals if value < TARGET_MS),
            "all_under_300_ms": all(value < TARGET_MS for value in totals),
        }

    def run(self) -> dict[str, Any]:
        try:
            self.setup()
            # One excluded launch creates the database in the copied project.
            warmup = self.run_trial(fresh_db=True)
            existing_trials: list[dict[str, Any]] = []
            if self.args.trials:
                log(f"running {self.args.trials} fresh-process trials on migrated DB")
                existing_trials = [self.run_trial(fresh_db=False) for _ in range(self.args.trials)]
            fresh_trials: list[dict[str, Any]] = []
            if self.args.fresh_db_trials:
                log(f"running {self.args.fresh_db_trials} fresh-process trials with fresh DB")
                fresh_trials = [
                    self.run_trial(fresh_db=True) for _ in range(self.args.fresh_db_trials)
                ]
            existing = self.group(existing_trials) if existing_trials else None
            fresh = self.group(fresh_trials) if fresh_trials else None
            if existing is not None:
                log(
                    "migrated DB: total median "
                    f"{existing['stats']['median']} ms max {existing['stats']['max']} ms "
                    f"({existing['under_300_ms']}/{len(existing_trials)} under 300 ms)"
                )
            if fresh is not None:
                log(
                    "fresh DB: total median "
                    f"{fresh['stats']['median']} ms max {fresh['stats']['max']} ms "
                    f"({fresh['under_300_ms']}/{len(fresh_trials)} under 300 ms)"
                )
            uname = os.uname()
            cache_scope = (
                "app binary and copied project files evicted via posix_fadvise(POSIX_FADV_DONTNEED); "
                "shared libraries and OS-wide cache not evicted"
                if self.args.evict_cache
                else "warm OS page cache; no files evicted"
            )
            return {
                "environment": {
                    "date": dt.datetime.now().astimezone().isoformat(timespec="seconds"),
                    "kernel": uname.release,
                    "machine": uname.machine,
                    "cpu_count": os.cpu_count(),
                    "width": self.args.width,
                    "height": self.args.height,
                    "binary": str(self.binary),
                    "project": str(self.source_project),
                    "evict_cache": bool(self.args.evict_cache),
                    "cache_scope": cache_scope,
                    "session": "isolated headless Sway output, Xwayland disabled",
                },
                "params": {
                    "trials": self.args.trials,
                    "fresh_db_trials": self.args.fresh_db_trials,
                    "timeout_ms": self.args.timeout_ms,
                    "warmup_runs": 1,
                    "target_ms": TARGET_MS,
                },
                "warmup": warmup,
                "existing_db": existing,
                "fresh_db": fresh,
                "app": {
                    "stayed_alive": all(trial["stayed_alive"] for trial in [warmup, *existing_trials, *fresh_trials]),
                    "panic_lines": self.panic_lines,
                },
            }
        finally:
            self.cleanup()

    def cleanup(self) -> None:
        terminate_process(self.app_proc)
        self.app_proc = None
        if self.sway_log_handle is not None:
            try:
                self.sway_log_handle.close()
            except OSError:
                pass
            self.sway_log_handle = None
        terminate_process(self.sway_proc)
        self.sway_proc = None
        if self.tmp_dir is not None:
            shutil.rmtree(self.tmp_dir, ignore_errors=True)
            self.tmp_dir = None


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    harness = StartupHarness(args)
    try:
        summary = harness.run()
    except HarnessError as exc:
        log(f"error: {exc}")
        return 1
    text = json.dumps(summary, indent=2)
    print(text)
    if args.json_path:
        path = Path(args.json_path)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
