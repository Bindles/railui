#!/usr/bin/env python3
"""Repeatable search-latency harness for railui.

Runs the release `railui bench` command against a temporary 100,000-row
database and records per-query samples. `railui bench` reports each query term
and a `broad_prefix` flag; single-digit terms `topic1`..`topic9` are prefixes
of about 11 topic terms (for example `topic1` matches `topic1` and
`topic10`..`topic19`), while other terms match one term. Those broad prefixes
are the deterministic tail-spike samples.

`--load N` starts N CPU busy-loop processes before the benchmark runs to
approximate desktop CPU load. The processes run in their own sessions and are
stopped after the run, also on failure or SIGTERM/SIGINT. The benchmark itself
creates and removes its temporary database.

Dependencies: Python 3 standard library plus the release `railui` binary. No
extra Python packages are needed.

Output: progress goes to stderr; a JSON summary is printed to stdout and, when
--json PATH is given, also written to that path.

JSON summary keys:
  environment: date, kernel, machine, cpu_count, binary, rows, queries, load
  params: rows, queries, runs, load, timeout_ms
  runs: list of {run, samples_ms, terms, broad, stats, broad_prefix, narrow,
        at_or_over_50_ms}
  summary: {samples, stats, broad_prefix, narrow, at_or_over_50_ms,
        all_under_50_ms}
  stats objects contain count, min, median, p95, max, mean; p95 uses linear
  interpolation between sorted samples. at_or_over_50_ms entries contain run
  (1-based), index (0-based), term, broad, and ms. A sample exactly 50.000 ms
  counts as at or over the target because the target is under 50 ms.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import math
import os
import platform
import signal
import statistics
import subprocess
import sys
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

REPO_ROOT = Path(__file__).resolve().parent.parent
TARGET_MS = 50.0
_cleaning_up = False


class HarnessError(RuntimeError):
    """Setup or measurement failure with a user-facing message."""


class TerminationRequested(Exception):
    """Raised by the SIGTERM/SIGINT handler so cleanup runs."""

    def __init__(self, signum: int) -> None:
        super().__init__(f"signal {signum}")
        self.signum = signum


def log(message: str) -> None:
    print(f"search_harness: {message}", file=sys.stderr, flush=True)


def handle_signal(signum: int, _frame: Any) -> None:
    if _cleaning_up:
        return
    raise TerminationRequested(signum)


def install_signal_handlers() -> None:
    signal.signal(signal.SIGTERM, handle_signal)
    signal.signal(signal.SIGINT, handle_signal)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        prog="scripts/search_harness.py",
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=(
            "Example:\n"
            "  python3 scripts/search_harness.py --rows 100000 --queries 100 \\\n"
            "    --runs 2 --load 6 --json /tmp/search.json\n"
        ),
    )
    parser.add_argument(
        "--binary",
        default=str(REPO_ROOT / "target/release/railui"),
        help="release railui binary (default: target/release/railui in this checkout)",
    )
    parser.add_argument("--rows", type=int, default=100_000, help="benchmark rows (default 100000)")
    parser.add_argument("--queries", type=int, default=100, help="queries per run (default 100)")
    parser.add_argument("--runs", type=int, default=2, help="benchmark runs (default 2)")
    parser.add_argument(
        "--load",
        type=int,
        default=0,
        help="CPU busy-loop processes to run during the benchmark (default 0)",
    )
    parser.add_argument(
        "--timeout-ms",
        type=int,
        default=120_000,
        help="timeout for each benchmark run (default 120000)",
    )
    parser.add_argument("--json", dest="json_path", default=None, help="also write the JSON summary to this path")
    args = parser.parse_args(argv)
    if args.rows <= 0:
        parser.error("--rows must be positive")
    if args.queries <= 0:
        parser.error("--queries must be positive")
    if args.runs <= 0:
        parser.error("--runs must be positive")
    if args.load < 0:
        parser.error("--load must be non-negative")
    if args.timeout_ms <= 0:
        parser.error("--timeout-ms must be positive")
    binary = Path(args.binary)
    if not binary.is_file():
        parser.error(f"binary not found: {binary}")
    return args


def percentile(sorted_values: list[float], p: float) -> float:
    if not sorted_values:
        return 0.0
    if len(sorted_values) == 1:
        return sorted_values[0]
    position = (len(sorted_values) - 1) * p
    lower = math.floor(position)
    upper = math.ceil(position)
    if lower == upper:
        return sorted_values[lower]
    fraction = position - lower
    return sorted_values[lower] + (sorted_values[upper] - sorted_values[lower]) * fraction


def stats(samples: list[float]) -> dict[str, Any]:
    if not samples:
        return {
            "count": 0,
            "min": 0.0,
            "median": 0.0,
            "p95": 0.0,
            "max": 0.0,
            "mean": 0.0,
        }
    ordered = sorted(samples)
    return {
        "count": len(samples),
        "min": round(ordered[0], 3),
        "median": round(statistics.median(ordered), 3),
        "p95": round(percentile(ordered, 0.95), 3),
        "max": round(ordered[-1], 3),
        "mean": round(statistics.fmean(ordered), 3),
    }


def start_load(count: int) -> list[subprocess.Popen[bytes]]:
    processes: list[subprocess.Popen[bytes]] = []
    try:
        for _ in range(count):
            processes.append(
                subprocess.Popen(
                    [sys.executable, "-c", "while True: pass"],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    start_new_session=True,
                )
            )
    except Exception:
        stop_load(processes)
        raise
    return processes


def stop_load(processes: list[subprocess.Popen[bytes]]) -> None:
    global _cleaning_up
    _cleaning_up = True
    for process in processes:
        if process.poll() is None:
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except (ProcessLookupError, PermissionError):
                pass
    for process in processes:
        try:
            process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except (ProcessLookupError, PermissionError):
                pass
            try:
                process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                pass


def run_bench(binary: Path, rows: int, queries: int, timeout_ms: int) -> dict[str, Any]:
    try:
        completed = subprocess.run(
            [str(binary), "bench", "--rows", str(rows), "--queries", str(queries)],
            capture_output=True,
            text=True,
            timeout=timeout_ms / 1000.0,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise HarnessError(f"benchmark timed out after {timeout_ms} ms") from exc
    if completed.returncode != 0:
        detail = completed.stderr.strip() or completed.stdout.strip() or "no output"
        raise HarnessError(f"benchmark exited {completed.returncode}: {detail}")
    try:
        report = json.loads(completed.stdout)
    except json.JSONDecodeError as exc:
        raise HarnessError(f"benchmark did not print valid JSON: {exc}") from exc
    if not isinstance(report, dict):
        raise HarnessError("benchmark JSON is not an object")
    if report.get("rows") != rows or report.get("queries") != queries:
        raise HarnessError(
            f"benchmark reported rows={report.get('rows')!r} queries={report.get('queries')!r}, "
            f"expected rows={rows} queries={queries}"
        )
    samples = report.get("samples_ms")
    if not isinstance(samples, list) or len(samples) != queries:
        raise HarnessError(
            f"benchmark returned {len(samples) if isinstance(samples, list) else 'no'} samples, expected {queries}"
        )
    if not all(isinstance(value, (int, float)) and not isinstance(value, bool) for value in samples):
        raise HarnessError("benchmark samples are not all numbers")
    terms = report.get("terms")
    if not isinstance(terms, list) or len(terms) != queries or not all(isinstance(term, str) for term in terms):
        raise HarnessError(f"benchmark returned invalid terms, expected {queries} strings")
    broad = report.get("broad_prefix")
    if not isinstance(broad, list) or len(broad) != queries or not all(isinstance(flag, bool) for flag in broad):
        raise HarnessError(f"benchmark returned invalid broad_prefix flags, expected {queries} booleans")
    return report


def summarize_run(run_index: int, report: dict[str, Any]) -> dict[str, Any]:
    samples = [float(value) for value in report["samples_ms"]]
    terms = list(report["terms"])
    broad = list(report["broad_prefix"])
    broad_samples = [sample for sample, flag in zip(samples, broad) if flag]
    narrow_samples = [sample for sample, flag in zip(samples, broad) if not flag]
    at_or_over_50 = [
        {
            "run": run_index,
            "index": index,
            "term": term,
            "broad": flag,
            "ms": round(sample, 3),
        }
        for index, (sample, term, flag) in enumerate(zip(samples, terms, broad))
        if sample >= TARGET_MS
    ]
    return {
        "run": run_index,
        "samples_ms": [round(sample, 3) for sample in samples],
        "terms": terms,
        "broad": broad,
        "stats": stats(samples),
        "broad_prefix": stats(broad_samples),
        "narrow": stats(narrow_samples),
        "at_or_over_50_ms": at_or_over_50,
    }


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    binary = Path(args.binary).resolve()
    runs: list[dict[str, Any]] = []
    all_samples: list[float] = []
    all_broad: list[float] = []
    all_narrow: list[float] = []
    all_at_or_over_50: list[dict[str, Any]] = []
    processes: list[subprocess.Popen[bytes]] = []
    install_signal_handlers()
    try:
        if args.load:
            log(f"starting {args.load} CPU load process(es)")
            processes = start_load(args.load)
        for run_index in range(1, args.runs + 1):
            log(
                f"run {run_index}/{args.runs}: rows={args.rows} "
                f"queries={args.queries} load={args.load}"
            )
            report = run_bench(binary, args.rows, args.queries, args.timeout_ms)
            run = summarize_run(run_index, report)
            runs.append(run)
            all_samples.extend(run["samples_ms"])
            all_broad.extend(
                sample for sample, flag in zip(run["samples_ms"], run["broad"]) if flag
            )
            all_narrow.extend(
                sample for sample, flag in zip(run["samples_ms"], run["broad"]) if not flag
            )
            all_at_or_over_50.extend(run["at_or_over_50_ms"])
    except TerminationRequested as exc:
        log(f"terminated by signal {exc.signum}")
        return 128 + exc.signum
    except HarnessError as exc:
        log(f"error: {exc}")
        return 1
    finally:
        stop_load(processes)

    summary = {
        "samples": len(all_samples),
        "stats": stats(all_samples),
        "broad_prefix": stats(all_broad),
        "narrow": stats(all_narrow),
        "at_or_over_50_ms": all_at_or_over_50,
        "all_under_50_ms": not all_at_or_over_50,
    }
    output = {
        "environment": {
            "date": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
            "kernel": platform.release(),
            "machine": platform.machine(),
            "cpu_count": os.cpu_count(),
            "binary": str(binary),
            "rows": args.rows,
            "queries": args.queries,
            "load": args.load,
        },
        "params": {
            "rows": args.rows,
            "queries": args.queries,
            "runs": args.runs,
            "load": args.load,
            "timeout_ms": args.timeout_ms,
        },
        "runs": runs,
        "summary": summary,
    }
    text = json.dumps(output, indent=2)
    if args.json_path:
        path = Path(args.json_path)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text + "\n", encoding="utf-8")
    print(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
