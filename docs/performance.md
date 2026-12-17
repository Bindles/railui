# Performance and verification — railui 1.0.0

Measured on 2026-12-16; screen-reload runs were added on 2026-12-17: a one-off
run at 1240×800 on an earlier build, then a repeatable harness covering
1280×800, 1600×1000, and a loaded system on the current release build. The
error settling delay and timed retry path were added on 2026-12-17; the
repeatable harness measures the settling banner and recovery at 1280×800. UI
interaction timings were added on 2026-12-17 with a repeatable XTest + grim
harness at 1240×800 as an X11 client under isolated Sway + Xwayland. Startup
spawn-to-first-render measurements with `scripts/cold_start_harness.py` were
added on 2026-12-17; they start before process spawn and include project load,
with warm-cache, evicted-file-cache, and fresh-database runs. Search tail-spike
measurements with `scripts/search_harness.py` were added on 2026-12-17; they
run the release CLI benchmark with idle, 6-CPU-hog, and 12-CPU-hog load.
Every number here is from a release build on the host below unless the row says
otherwise. Labels: **verified** = command or
instrumented output retained, **partial** = only part of the path measured,
**unverified** = not measured, **miss** = measured outside the 1.0 target.

## Host and method

| Item | Value |
|---|---|
| Date | 2026-12-16; reload, UI interaction, cold-start, and search tail-spike runs on 2026-12-17 |
| OS / kernel | Linux 7.3.6-17-omarchy, x86_64 |
| CPU | 12th Gen Intel Core i5-12400F, 12 logical CPUs |
| RAM | 31 GiB |
| GPU | NVIDIA GeForce RTX 3060 (GA106) |
| Session | Wayland, Hyprland 0.57.2. The screen-reload runs used isolated headless Sway 1.12 Wayland outputs on the same host: 1240×800 for the one-off run and 1280×800 / 1600×1000 for the repeatable harness (Xwayland disabled; the interactive desktop was not captured). The UI interaction timing harness used isolated headless Sway 1.12 + Xwayland at 1240×800; the interactive desktop was not captured. The cold-start harness used an isolated headless Sway 1.12 Wayland output at 1240×800 with Xwayland disabled; the interactive desktop was not captured. |
| Toolchain | rustc 1.100.1, cargo 1.100.1 |
| Build profile | `release` (`cargo build --release --workspace --bins --examples`) |
| Pins | `gpui =0.3.0`, `gpui_platform =0.3.0`, `gpui-component =1.0.0`, `rusqlite =0.44.0` (bundled) |
| Data workload | Posts schema (`title`, `body`, `published`), 100,000 deterministic rows, FTS5 index |
| Runtime workload | `crates/railui-runtime/tests/fixtures/posts` copied to a temp folder, list screen |
| Studio workload | `crates/railui-studio/tests/fixtures/demo` copied to a temp folder, `posts.list` |

The machine was also running a desktop session and other applications during
the 2026-12-16 benchmarks. Shared CPU, GPU, and memory may add noise; single-run
outliers are kept in the raw samples below rather than trimmed. The 2026-12-17
screen-reload runs used separate headless Sway sessions so the active desktop
did not cover the test window. The 2026-12-17 search tail-spike harness runs the
release CLI benchmark on the same host without a compositor; its load runs use
Python CPU busy-loop processes.

## Results against 1.0 targets

| Target | Measurement | Label | Notes |
|---|---|---|---|
| Cold start under 300 ms | `scripts/cold_start_harness.py` (2026-12-17, release `shop`, isolated headless Sway Wayland 1240×800): 10 fresh processes on migrated DB, warm cache: median **119.31 ms**, max **130.06 ms**; 10 fresh processes with app binary/project cache evicted: median **140.31 ms**, max **162.54 ms**; 5 fresh-DB migration trials evicted: median **140.95 ms**, max **152.42 ms**. Release `roadmap` evicted: max **150.84 ms** (5 migrated-DB trials), **142.84 ms** (3 fresh-DB trials). | **Verified (spawn to first-render log)** | Measured from immediately before `subprocess.Popen` to the observed first-render trace line; includes process spawn, project load, window creation, first render call, and log read. See the cold-start section below for stage split, raw samples, and limits. Shared libraries and OS-wide page cache were not evicted, and GPU presentation/scanout are excluded; warm-cache project load was under 1 ms and evicted project load was 2–4 ms. |
| Idle memory under 100 MB | Final runtime run after 5 s idle: RSS **187,884 kB (183.5 MiB)**, PSS **99,848 kB (97.5 MiB)**. Earlier 3 runs: RSS 186,200–187,308 kB, PSS 110,719–111,783 kB (108.1–109.2 MiB) | **Miss** | RSS clearly exceeds 100 MB. PSS varies around the target (97.5–109.2 MiB across runs) and is not consistently under 100 MB. Measured on the list screen with 1 resource. |
| Search 100,000 rows under 50 ms | `scripts/search_harness.py` (2026-12-17, current release with weighted BM25 ranking and dual FTS5 migration SQL; 100,000 rows, 100 queries per run, 2 runs each): idle median **4.099 ms**, p95 **26.695 ms**, max **48.974 ms**; 6 CPU hogs median **3.800 ms**, p95 **24.483 ms**, max **38.826 ms**; 12 CPU hogs median **3.506 ms**, p95 **23.411 ms**, max **38.461 ms** (0 samples at or above 50 ms). Earlier run before ranking/CJK: idle median **2.394 ms**, p95 **15.669 ms**, max **16.569 ms**; 6 CPU hogs median **3.298 ms**, p95 **16.929 ms**, max **23.641 ms**; 12 CPU hogs median **3.374 ms**, p95 **23.122 ms**, max **28.272 ms**; an earlier 12-hog run had 3 broad-prefix samples at or above 50 ms (max 53.587 ms). Earlier `railui bench --queries 30` runs: final median **2.921 ms**, p95 **15.671 ms**, max **15.708 ms**. | **Verified (data layer; all measured samples under 50 ms)** | Deterministic spikes are single-digit prefix terms `topic1`..`topic9` that match about 11 times more rows. The latest idle max 48.974 ms and upper p95 values are broad-prefix terms; narrow-term maxima were 16.529 ms idle, 20.964 ms with 6 hogs, and 10.508 ms with 12 hogs. The search count query counts matching FTS rows directly without joining the base table. No sample in the latest 600 samples was at or above 50 ms; an earlier 12-hog run had 3 broad-prefix samples at or above 50 ms (max 53.587 ms), showing oversubscribed scheduling variance. The benchmark DDL uses the `unicode61` index only and default weights (1.0); it does not measure trigram index build/write cost, non-default weights, or CJK fallback scan latency. UI keystroke-to-pixel latency is measured separately below as a capture-return upper bound, not an exact render latency. |
| Scroll at 60 fps minimum | `scripts/timing_harness.py` (2026-12-17): scroll-to-repaint over 125 rows (120 seeded + 5 saved), wheel event to first changed frame, median **42.74 ms**, p95 **43.32 ms**, max **43.55 ms** (10 samples, 5 down/up pairs) | **Partial** | Capture-return upper bound under isolated Sway + Xwayland; includes `grim` capture transfer, so it cannot prove 60 fps or frame pacing. One host and compositor. |
| Save edit under 30 ms | Final data-layer run (`Repository::update` + commit, 100,000 rows): median **0.040 ms**, p95 **0.128 ms**, max **0.177 ms**. Earlier 2 runs: median 0.034 ms, p95 0.102–0.104 ms. UI save-to-visible capture-return upper bound from button release (n=5): median **72.34 ms**, max **73.39 ms**. | **Partial** | Data layer is far under target. The UI upper bound includes `grim` transfer and does not prove the 30 ms target is met or missed; each trial checked the saved row in SQLite. See UI interaction timings below. |
| Screen reload under 200 ms | Repeatable harness (2026-12-17, current release): at 1280×800 valid 10/10 under 200 ms, median **73.58 ms**, p95 **106.79 ms**, max **115.13 ms**; same-size unchanged-mtime max **112.64 ms** (5/5). At 1600×1000 valid max **140.24 ms** (10/10); same-size max **112.84 ms** (5/5). At 1600×1000 with 6 CPU hogs valid max **128.08 ms** (10/10). Invalid JSON banner show at 1280×800 (includes the 80 ms settle window): median **192.87 ms**, max **207.33 ms** (2/3 under 200 ms); recovery max **54.50 ms** (3/3). Earlier one-off run (pre-settle build at 1240×800): worst **117.1 ms** on a valid reload (50 trials; median 68.2 ms, p95 100.5 ms), same-size max **100.5 ms** (30 trials), invalid valid-toggle max **101.3 ms** (20 trials, historical). | **Verified (Wayland screen capture, valid reloads)** | Write completion to first changed frame (capture-return upper bound, 60 Hz screencopy, ~16 ms quantization) on release `examples/shop` in isolated headless Sway 1.12 Wayland outputs. See the two measurement sections below for method, raw samples, and limits. Reload-handler trace was 0 ms on all 49 attempts in the repeatable runs (24 + 15 + 10) and all 100 attempts in the one-off run. Still one host/compositor; invalid banner includes the settle window; large screen definitions, other compositors/hardware, GPU-heavy load, and physical monitor response remain unverified. |

### Studio release timings (informational, no 1.0 target)

- First render, earlier 5 runs: 553.0, 187.9, 190.4, 189.9, 189.6 ms (median
  189.9 ms). Final 3 runs: 218.2, 188.9, 195.6 ms (median 195.6 ms). Same
  instrumentation caveat as the runtime's older first-render readings: after
  project load, before/without process-spawn measurement.
- Idle memory after 5 s: final run RSS **186,172 kB (181.8 MiB)**, PSS
  **98,507 kB (96.2 MiB)**; earlier run RSS 185,396 kB, PSS 109,955 kB
  (107.4 MiB).

### Reload observation

With the release runtime running on a temp copy of the posts fixture, the
screen file title was changed to `Posts reloaded live`. After 0.6 s the window
showed the new title and a green `Screens reloaded` banner (historical wording;
current builds show `Screens reloaded in N ms`). The file was then
replaced with invalid JSON; after 0.6 s the window kept the old layout and
showed a red error banner naming the file and parse error. Exact latency was
not measured more precisely than the 0.6 s script wait.

That 2026-12-16 observation ran on the original modification-time-and-length
watcher. On 2026-12-17 the watcher moved to 64-bit FNV-1a content hashes so
same-size rewrites with an unchanged modification time are detected. The new
behavior is covered by the unit test
`watch::tests::detects_same_size_rewrite_with_unchanged_mtime`.

### Live content-hash check, 2026-12-17

On the rebuilt release `examples/shop` binary with `RAILUI_SMOKE=1
RAILUI_TRACE=1`, the Posts list title was rewritten from `Posts` to `POSTS`.
The file stayed 773 bytes and its mtime was reset to the original value. The
log showed:

```text
railui: window opened
railui: first render in 198 ms
railui: screen reload attempt took 0 ms (910 ms after launch)
```

Writing invalid JSON triggered one more attempt:

```text
railui: screen reload attempt took 0 ms (1712 ms after launch)
```

The process stayed alive, and the screen file was restored after the check.
This proves the content-hash watcher triggers a reload attempt for a same-size,
unchanged-mtime edit and for an invalid edit on the live binary. It does not
measure write-to-repaint latency by itself; the reload-attempt trace line covers
only reload-handler work (parse, validate, swap or reject, state update), not
the wait for the next poll or the final repaint. The pixel-observation run below
measures the full path.

### Error settling and retry, 2026-12-17

Screen reload now defers an error banner through an 80 ms settling window
(checked on the next 100 ms poll) so a quick two-step editor save can finish
without flashing an error. A file that stays invalid shows the banner, and the
runtime retries about every 500 ms and on content changes while keeping the last
good screens; retries only read and validate screens, and timed failures keep
the reload error separate from form, save, and action messages. Valid reloads
still load as soon as the watcher detects a change and do not wait for the
settling window. The live checks above and the one-off write-to-repaint run below were done
before this follow-up, so they predate the settling window; the repeatable
harness section below measures the settling banner and recovery on the current
release (banner show median 192.87 ms, max 207.33 ms over 3 trials at
1280×800; recovery max 54.50 ms). The behavior is covered by four `railui-runtime`
tests: `watch::tests::reload_flow_settles_resets_and_retries`,
`watch::tests::two_step_editor_write_settles_without_showing_error`,
`watch::tests::broken_screen_shows_error_after_settle_and_recovers_on_retry`,
and `app::tests::reload_failure_actions_preserve_user_feedback`.

A live check on the rebuilt release `examples/shop` binary in isolated headless
Sway at 1240×800 confirmed the behavior but did not time the banner: truncated
JSON followed quickly by final valid JSON loaded `Posts after settle` with a
green notice and no error banner; invalid JSON held for 0.4 s showed the red
banner with the old screen kept, and trace lines continued about 500 ms apart
(1115, 1216, 1717, 2218 ms after launch); fixing the file to `Posts recovered`
cleared the banner. The original screen file was restored.

### One-off write-to-repaint reload measurement, 2026-12-17 (earlier build)

This historical one-off run used an earlier build without the error settling
window, timed success notice, schema safety checks, or runtime project-folder
resolution. The repeatable harness section below re-measures the current
release.

**Setup.** The release `examples/shop` binary ran with `RAILUI_TRACE=1` and
`RAILUI_START_SCREEN=posts.list` in an isolated headless Sway 1.12 Wayland
session at 1240×800. The interactive Hyprland desktop was in use, so the test
used a separate headless output on the same host and GPU. The app window was
the only client; the capture read the top header and banner area.

**Method.** A Python harness wrote a sibling temp file and atomically replaced
`examples/shop/screens/posts.list.json`, then recorded `time.monotonic_ns()`
immediately after `os.replace` (write completion). It then ran
`grim -t ppm -g "<region>" -` in a tight loop and recorded a timestamp before
and after each capture. Captures had a median duration of 16.2 ms, matching
the 60 Hz compositor output. The first frame in the captured region that
differed from the pre-write baseline frame by at least 30 pixels (channel delta
≥ 24) marked the repaint. The next captured frame was checked to ensure the
change stayed. Trials used randomized 180–320 ms gaps so writes landed at all
phases of the 100 ms watcher poll instead of repeating one phase. The write
itself took 0.1 ms median (0.2 ms max). The reported metric is **write
completion to first changed frame (capture-return upper bound)**: the timestamp
is taken when `grim` returns, so it includes the capture call (about 16–17 ms),
not just frame time. Physical monitor response is not included.

The title region was 600×56 at x=230 (no sidebar). The invalid-file run used a
1000×160 region at x=230 to include the banner below the header. The valid
normal trials alternated `Posts` and `Reload`. The same-size trials alternated
`Posts` and `T0AST`, kept the file at 773 bytes, and reset the mtime to the
previous value. The invalid-file trials alternated a valid screen and
`{ this is not valid json`, checking the error banner and recovery.

**Results (ms, write completion to first changed frame, capture-return upper
bound).**

| Path | Trials | Min | Median | p95 | Max | Under 200 ms |
|---|---:|---:|---:|---:|---:|---:|
| Valid title change (`Posts` ↔ `Reload`) | 50 | 19.3 | 68.2 | 100.5 | 117.1 | 50/50 |
| Same-size, unchanged-mtime edit (`Posts` ↔ `T0AST`, 773 bytes) | 30 | 19.5 | 68.0 | 100.4 | 100.5 | 30/30 |
| Invalid JSON error banner ↔ valid reload (pre-settle build) | 20 | 19.8 | 36.5 | 100.7 | 101.3 | 20/20 |

In that pre-settle run, all 100 writes produced exactly one reload-attempt
trace line. Every line reported `0 ms` of reload-handler work. A line-timestamped wrapper confirmed
that each trace line was written after the file write and before the first
changed captured frame (100/100): write-to-trace-read was at most 98.4 ms, and
trace-read-to-capture-return was at most 18.6 ms. The next captured frame showed
the change in all 100 trials. The normal trials changed exactly 430 header
pixels; the same-size trials changed 559; all stayed under the 200 ms target.
The worst measured reload was **117.1 ms** (one normal valid-title trial),
leaving 82.9 ms of margin in this setup.

Limits: this is one host, one Wayland compositor, one GPU, one 1240×800 list
screen, and small JSON files. It did not test a large or data-heavy screen,
heavy CPU/GPU load, other monitors/compositors, or physical display response.
`grim`/screencopy also quantizes observation to the output frame rate. The
invalid-JSON trials ran before the error settling delay and timed retries were
added; a broken file left in place now retries about every 500 ms and logs an
attempt line per retry, while valid changes still make one attempt on the next
scan. See
[hot-reload.md](hot-reload.md) for behavior and trace-line limits.

### Repeatable reload harness, 2026-12-17

**Tool.** [scripts/reload_harness.py](../scripts/reload_harness.py) turns the
one-off method into a repeatable script. It copies the project (`schema.json`, `screens/`,
`migrations/`) to a temp folder, starts an isolated headless Sway 1.12 output
at the requested size with Xwayland disabled, launches the app binary with
`RAILUI_TRACE=1` and `RAILUI_PROJECT_DIR` pointing at the temp project, and
polls `grim -t ppm` in the title/banner region `220,0 1000x160`. It needs
Python 3, `sway`/`swaymsg`, and `grim`; it compares PPM bytes directly and does
not need PIL or ImageMagick. A frame counts as changed when at least 30 pixels
differ by a channel delta of at least 24; the next capture must confirm the
change. Each trial waits a randomized 180–320 ms gap (seed 20261217) so writes
hit different watcher poll phases. Progress goes to stderr and a JSON summary
to stdout (and to `--json PATH`).

Run it from the repository root:

```bash
python3 scripts/reload_harness.py --width 1280 --height 800 \
  --trials 10 --same-size-trials 5 --invalid-trials 3 --load 0 \
  --json /tmp/reload_default.json
python3 scripts/reload_harness.py --width 1600 --height 1000 \
  --trials 10 --same-size-trials 5 --invalid-trials 0 --load 0 \
  --json /tmp/reload_large.json
python3 scripts/reload_harness.py --width 1600 --height 1000 \
  --trials 10 --same-size-trials 0 --invalid-trials 0 --load 6 \
  --json /tmp/reload_loaded.json
```

`--help` documents the flags, JSON shape, and metric. Same-size trials
alternate `Posts` ↔ `Toast` in `screens/posts.list.json`, keeping the file at
773 bytes and restoring the previous mtime; the script asserts both are
unchanged. Valid trials alternate `Posts` ↔ `Reload`. Invalid trials write
malformed JSON (`{ this is not valid json`) and restore the original file;
banner-show timing includes the 80 ms settling window plus poll and capture
delay, and recovery timing starts after the restore write completes. The metric
is still **write completion to first changed frame (capture-return upper
bound)**: the write timestamp is taken after `os.replace` returns (and after
mtime restore for same-size trials), and the observation timestamp is taken
when `grim` returns, so it includes the ~16 ms capture at 60 Hz plus the
polling schedule.

The script ran on the release `target/release/shop` binary rebuilt on
2026-12-17 (with runtime project-folder resolution, schema safety checks, and
the `Screens reloaded in N ms` notice). The host has 12 logical CPUs;
`--load 6` runs six Python busy-loop processes. Each run exited 0 with the app
alive and no panic lines. All valid and same-size trials logged one reload
attempt and the app produced 24, 15, and 10 trace lines across the three runs
(49 total); every trace line reported 0 ms of handler work. In the default run,
each invalid trial logged one deferred attempt and one settle attempt for the
banner, then one attempt for recovery.

**Results (ms; write completion to first changed frame, capture-return upper
bound).**

| Run | Output | Load | Path | Trials | Min | Median | p95 | Max | Under 200 ms |
|---|---|---:|---|---:|---:|---:|---:|---:|---:|
| Default | 1280×800 | 0 | Valid title change | 10 | 16.38 | 73.58 | 106.79 | 115.13 | 10/10 |
| Default | 1280×800 | 0 | Same-size, unchanged mtime (773 bytes) | 5 | 32.85 | 64.48 | 103.16 | 112.64 | 5/5 |
| Default | 1280×800 | 0 | Invalid JSON banner show (includes 80 ms settle) | 3 | 160.63 | 192.87 | 205.88 | 207.33 | 2/3 |
| Default | 1280×800 | 0 | Recovery from invalid to valid | 3 | 54.17 | 54.46 | 54.50 | 54.50 | 3/3 |
| Larger output | 1600×1000 | 0 | Valid title change | 10 | 16.89 | 49.14 | 120.77 | 140.24 | 10/10 |
| Larger output | 1600×1000 | 0 | Same-size, unchanged mtime (773 bytes) | 5 | 32.86 | 96.92 | 109.79 | 112.84 | 5/5 |
| Loaded (6 CPU hogs) | 1600×1000 | 6 | Valid title change | 10 | 31.01 | 81.98 | 121.34 | 128.08 | 10/10 |

All valid and same-size reloads stayed under the 200 ms target in all three
runs; the worst valid reload was 140.24 ms at 1600×1000 with no added load
(59.76 ms margin in this setup). Invalid banner-show timing was up to
207.33 ms, about 7 ms over 200 ms in one of three trials, because it includes
the 80 ms settle window; recovery after the fix was 54.2–54.5 ms. The invalid
and same-size samples are small (3 and 5 trials), so p95/max are coarse. Raw
arrays are recorded below; rerun the commands or inspect the `--json` output
for per-trial details.

Limits: one host, one Wayland compositor (headless Sway 1.12 with pixman), two
output sizes (1280×800 and 1600×1000), one small Posts list screen, and CPU
busy-loop load only. This does not cover other compositors (X11, Hyprland,
GNOME, KDE), other GPUs/hardware, GPU-heavy load, large screen definitions or
many screen files, physical display response, or interactive human feel. The
capture loop adds screencopy and Python subprocess time to the upper bound. The
invalid-file path is timed at 1280×800 only with 3 trials. The script verifies
that the app stays alive and that trace lines report handler work; it does not
by itself prove pixel content beyond the changed-frame check.

### UI interaction timings — `scripts/timing_harness.py`, 2026-12-17

Method: `scripts/timing_harness.py --trials 5 --json <path>` runs the release
`examples/shop` binary as an X11 client under isolated Sway 1.12 + Xwayland
(1240×800); the script validates that the project matches the `Post`/`posts`
fixture (`title`, `body`, `published`). It copies the project to a temporary
directory, applies migrations, seeds 120 posts with Python `sqlite3`, sends
real XTest key, pointer, and wheel events, and saves 5 more rows during the
save trials (125 rows for the scroll trials). Save timing starts at the button
release; keystroke timing starts at the key event; scroll timing starts at the
wheel press. It polls `grim -t ppm -g <region>` until a frame differs from the
baseline (channel delta ≥ 24; at least 32 changed pixels for keystrokes and 80
for save/scroll), then confirms the change stays visible for 80 ms. Every
latency is from the input event to the return of the first `grim` capture that
shows the change: a capture-return upper bound that includes `grim` transfer
time.

| Interaction | Samples | Min (ms) | Median (ms) | p95 (ms) | Max (ms) | Notes |
|---|---:|---:|---:|---:|---:|---|
| Keystroke-to-pixel (Title input, keys `a`–`e`) | 5 | 32.61 | **32.72** | 32.77 | 32.78 | Key event to first changed frame; caret-blink-only change was 17 px, below the 32 px threshold. |
| Save-to-visible (Save click on new Post) | 5 | 72.12 | **72.34** | 73.28 | 73.39 | Measured from button release; each trial verified saved row id 121–125 in SQLite. The upper bound is above 30 ms but includes capture transfer, so it does not prove a miss. |
| Scroll-to-repaint (wheel over table, 125 rows) | 10 | 26.35 | **42.74** | 43.32 | 43.55 | 125 rows (120 seeded + 5 saved); 5 down/up pairs; samples reached the threshold in 2–3 captures. Cannot prove 60 fps frame pacing. |

Raw samples (ms):

```text
keystroke: 32.61, 32.71, 32.72, 32.75, 32.78
save:      72.12, 72.30, 72.34, 72.83, 73.39
scroll:    26.35, 26.92, 42.27, 42.51, 42.71, 42.76, 42.83, 42.90, 43.03, 43.55
```

Limits: one host, one compositor/X11-client path, one 1240×800 window size,
and one small Posts fixture project (the script validates that fixture and
refuses other schemas). The capture transfer takes up part of each upper
bound, so these numbers do not prove exact render latency, 60 fps scroll
smoothness, or the 30 ms save-to-visible target. The save upper bound is above
30 ms, but it includes capture transfer and does not prove the true
confirmation time misses 30 ms. They do not cover other compositors, GPUs,
hardware, window sizes, physical input devices, or monitor response. The
script does not save its JSON in the repository; rerun it with `--json` to
record a new run.

### Cold start — `scripts/cold_start_harness.py`, 2026-12-17

**Tool.** [scripts/cold_start_harness.py](../scripts/cold_start_harness.py)
copies only `schema.json`, `screens/`, and `migrations/` to a temp folder,
starts an isolated headless Sway 1.12 Wayland output at 1240×800 with Xwayland
disabled, and launches the release app binary as a fresh process per trial.
It needs only Python 3, `sway`, and `swaymsg`; it needs no capture tool because
it uses the runtime's first-render trace marker. One excluded warm-up launch
creates the copied database; measured trials then run against that migrated
database or, with `--fresh-db-trials`, delete `railui.db*` before launching so
pending migrations run as part of project load.

**Method.** The harness records `time.monotonic_ns()` immediately before
`subprocess.Popen`, sets `RAILUI_TRACE=1`, `RAILUI_SMOKE=1`, and
`RAILUI_PROJECT_DIR=<temp project>`, then reads stderr and waits for
`railui: first render in N ms`. It also parses the new
`railui: project load took N ms` line (schema, screens, store open, pending
migrations, schema/database check) and the `railui: window opened` line. The
reported total is **before-spawn to first-render log observation**; it includes
process spawn, dynamic loading, project load, window creation, the first render
call, and the stderr pipe read. It is an upper bound on the first-render log
point and stops before GPU presentation or scanout. Each trial checks that the
process is still alive and has no panic line, then stops it. `overhead_ms` is
the total minus the two integer trace durations: spawn and dynamic loading,
project resolution, registry setup, and log-read latency.

Two `shop` runs and one `roadmap` run were made:

```bash
python3 scripts/cold_start_harness.py --trials 10 --json /tmp/cold_start_warm.json
python3 scripts/cold_start_harness.py --trials 10 --fresh-db-trials 5 \
  --evict-cache --json /tmp/cold_start_evicted.json
python3 scripts/cold_start_harness.py --binary target/release/roadmap \
  --project examples/roadmap --trials 5 --fresh-db-trials 3 --evict-cache \
  --json /tmp/cold_start_roadmap.json
```

With `--evict-cache`, the harness calls `posix_fadvise(fd, 0, 0,
POSIX_FADV_DONTNEED)` on the app binary and every copied project file before
each launch. This evicts clean cached pages for those files; it does not drop
shared libraries or the OS-wide page cache.

**Results (ms; before spawn to first-render log observation).**

| Run | DB and cache | Trials | Min | Median | p95 | Max | Project load | UI first render (median / max) | Under 300 ms |
|---|---|---:|---:|---:|---:|---:|---|---|---:|
| `shop` | migrated DB, warm cache | 10 | 117.65 | **119.31** | 126.87 | **130.06** | <1 ms | 116 / 127 ms | 10/10 |
| `shop` | migrated DB, app/project evicted | 10 | 136.98 | **140.31** | 156.64 | **162.54** | 2 ms | 124.5 / 146 ms | 10/10 |
| `shop` | fresh DB (migrations), app/project evicted | 5 | 139.03 | **140.95** | 150.20 | **152.42** | 2–3 ms | 126 / 136 ms | 5/5 |
| `roadmap` | migrated DB, app/project evicted | 5 | 141.55 | **143.31** | 149.78 | **150.84** | 3 ms | 126 / 133 ms | 5/5 |
| `roadmap` | fresh DB (migrations), app/project evicted | 3 | 140.19 | **140.36** | 142.59 | **142.84** | 3–4 ms | 123 / 125 ms | 3/3 |

All 33 measured fresh-process starts were under the 300 ms target; the worst
was 162.54 ms (a `shop` migrated-DB trial with the app/project cache evicted),
leaving 137.46 ms of margin in this setup. `overhead_ms` was 2.65–3.40 ms
(median 3.09 ms) with a warm cache and 12.95–15.51 ms (median 13.61 ms) with
the app binary and project files evicted; project load stayed under 1 ms warm
and 2–4 ms with eviction/migrations across `shop` and `roadmap`. The runtime's
UI first render after project load dominates the total. There was no miss
against 300 ms, so no startup code-path optimization was needed; this wave
added the project-load trace line and harness. Fresh-DB `shop` trials apply its
`0001_create_posts.sql` migration; `roadmap` fresh-DB trials apply
`0001_create_tasks.sql` and `0002_seed_tasks.sql` (36 seed inserts).

Limits: one host, one headless Sway compositor with the pixman renderer, one
1240×800 output, and two small projects (`shop` and `roadmap`). The OS-wide
page cache was not dropped: warm runs kept all files cached, and evicted runs
used `posix_fadvise` only on the app binary and copied project files, leaving
shared libraries and other OS cache warm. The harness observes the trace line
through a stderr pipe, so the total is an upper bound on the runtime's
first-render call and does not prove GPU presentation, compositor latency,
monitor scanout, or interactive time-to-see. Physical disks, slower machines,
other compositors/GPUs, large schemas, many screens or rows, and sustained load
were not tested. The fresh-DB and roadmap samples are small (3–5 trials).

## Raw samples

### Search tail-spike harness — `scripts/search_harness.py` (2026-12-17)

Release `railui bench` on 100,000 rows, 100 queries per run, 2 runs per load
level. `railui bench` reports each query term and a `broad_prefix` flag;
single-digit terms `topic1`..`topic9` are prefixes of about 11 topic terms and
are classified as broad prefixes.

**Current release rerun after weighted BM25 ranking** (run separately for each
load level; 200 samples per level):

| Load | Samples | Median | p95 | Max | Broad-prefix max | Narrow max | Samples at or above 50 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| Idle | 200 | 4.099 ms | 26.695 ms | 48.974 ms | 48.974 ms | 16.529 ms | 0 |
| 6 CPU hogs | 200 | 3.800 ms | 24.483 ms | 38.826 ms | 38.826 ms | 20.964 ms | 0 |
| 12 CPU hogs | 200 | 3.506 ms | 23.411 ms | 38.461 ms | 38.461 ms | 10.508 ms | 0 |

Per-run medians: idle 4.079 / 4.119 ms; 6 hogs 3.724 / 3.876 ms; 12 hogs
3.458 / 3.558 ms. All 600 samples were under 50 ms; the idle maximum was
48.974 ms on a broad-prefix term. This run used the current release binary
whose generated migration SQL creates both FTS5 indexes, but `railui bench`
itself still uses its original `unicode61` benchmark DDL and default weights
(1.0). It measures the normal Latin query path only; trigram write/index cost,
non-default weights, and CJK fallback scan cost are not benchmarked.

**Earlier run before ranking/CJK** (200 samples per level): idle median
2.394 ms / p95 15.669 ms / max 16.569 ms; 6 CPU hogs median 3.298 ms / p95
16.929 ms / max 23.641 ms; 12 CPU hogs median 3.374 ms / p95 23.122 ms /
max 28.272 ms; 0 samples at or above 50 ms. An earlier 12-hog run (before
harness hardening) had 3 broad-prefix samples at or above 50 ms in run 1:
`topic3` 50.005 ms, `topic5` 53.587 ms, and `topic6` 50.687 ms (max 53.587 ms).
The search count query counts matching FTS rows directly instead of joining
the base table.

Earlier raw samples (ms, per run):

Idle run 1:

```text
2.203, 2.11, 2.87, 2.899, 2.395, 2.43, 2.286, 2.253, 16.091, 2.357,
3.276, 2.526, 2.505, 2.265, 2.217, 15.869, 2.485, 2.261, 3.45, 3.398,
2.329, 2.201, 2.124, 15.287, 2.389, 2.358, 3.36, 2.331, 2.362, 2.393,
15.615, 2.36, 2.213, 2.277, 3.36, 2.397, 2.268, 2.182, 11.767, 2.595,
2.468, 2.379, 2.26, 2.453, 3.618, 15.699, 3.128, 2.321, 2.248, 2.252,
2.238, 2.788, 3.057, 2.373, 2.364, 2.379, 2.289, 2.243, 3.466, 2.621,
15.748, 2.396, 2.274, 2.273, 2.58, 2.459, 3.422, 2.412, 2.478, 2.387,
2.421, 2.249, 3.051, 3.029, 2.306, 15.667, 2.392, 2.315, 2.236, 2.219,
2.897, 2.847, 2.383, 2.401, 2.331, 2.25, 2.286, 3.608, 2.616, 2.303,
15.955, 2.419, 2.702, 2.425, 2.433, 2.343, 2.306, 2.371, 2.375, 2.372
```

Idle run 2:

```text
2.772, 2.308, 3.051, 3.225, 2.368, 2.225, 2.229, 2.599, 16.569, 2.646,
3.287, 2.333, 2.307, 2.406, 2.302, 16.28, 2.63, 2.729, 2.406, 2.294,
2.473, 2.78, 2.29, 15.637, 2.5, 3, 3.042, 3.685, 2.924, 2.275,
16.072, 2.373, 2.838, 3.235, 2.48, 2.248, 2.258, 2.207, 11.893, 2.537,
2.318, 2.492, 3.397, 3.517, 3.129, 16.335, 2.621, 2.286, 2.876, 3.186,
2.376, 2.276, 2.418, 2.296, 2.196, 2.989, 2.998, 2.696, 2.741, 2.74,
16.098, 2.395, 2.305, 2.32, 2.286, 2.226, 2.287, 2.328, 2.264, 2.233,
2.303, 2.282, 2.277, 2.293, 2.246, 14.831, 2.401, 2.254, 2.191, 2.395,
2.302, 2.255, 2.222, 2.251, 2.258, 2.211, 2.416, 2.323, 2.269, 2.397,
14.831, 2.454, 2.392, 2.238, 2.255, 2.628, 2.342, 2.259, 2.327, 2.453
```

6 CPU hogs run 1:

```text
2.67, 2.277, 2.2, 2.263, 2.665, 3.102, 2.751, 2.304, 15.793, 2.356,
2.234, 2.303, 2.374, 2.574, 2.389, 14.343, 2.986, 2.359, 2.23, 2.843,
2.276, 2.767, 2.557, 15.184, 2.607, 2.272, 2.168, 2.145, 2.117, 2.096,
14.761, 2.93, 2.823, 2.698, 2.255, 2.226, 2.187, 2.267, 12.587, 2.38,
2.343, 2.976, 2.917, 3.505, 3.433, 15.345, 2.792, 2.975, 2.688, 2.625,
2.364, 2.225, 2.634, 2.4, 2.397, 2.843, 2.619, 2.253, 2.249, 2.621,
17.513, 2.469, 2.605, 2.616, 2.278, 2.189, 2.193, 2.265, 2.347, 2.703,
2.763, 2.517, 2.275, 2.803, 2.302, 15.165, 2.437, 2.735, 2.417, 2.263,
2.221, 2.207, 2.245, 2.526, 2.738, 2.619, 2.306, 2.219, 2.383, 2.302,
17.514, 2.699, 2.461, 2.489, 2.268, 2.175, 2.544, 2.278, 2.361, 2.429
```

6 CPU hogs run 2:

```text
3.308, 3.311, 3.215, 3.741, 3.277, 3.461, 3.332, 3.397, 23.641, 3.574,
3.318, 3.411, 3.548, 3.381, 3.54, 22.648, 3.574, 3.501, 3.612, 3.385,
3.349, 3.411, 3.453, 22.77, 3.47, 3.325, 3.404, 3.416, 3.268, 3.335,
23.405, 3.469, 3.309, 3.464, 3.4, 3.298, 3.381, 3.226, 16.898, 3.608,
3.467, 3.501, 3.464, 3.267, 3.383, 23.202, 3.456, 3.297, 3.315, 3.517,
3.541, 3.411, 3.279, 3.337, 3.423, 3.637, 3.273, 3.366, 3.358, 3.387,
23.339, 3.464, 3.341, 3.363, 3.509, 3.618, 3.517, 3.42, 3.526, 3.633,
3.314, 3.446, 3.404, 3.54, 3.273, 23.323, 3.491, 3.539, 3.331, 3.292,
3.402, 3.44, 3.752, 3.351, 3.364, 3.332, 3.379, 3.416, 3.392, 3.298,
23.149, 3.651, 3.402, 3.378, 3.396, 3.485, 3.725, 3.355, 3.467, 3.442
```

12 CPU hogs run 1:

```text
3.282, 3.398, 3.395, 3.37, 3.284, 3.271, 5.475, 3.599, 23.43, 3.466,
3.368, 3.43, 3.334, 3.24, 3.247, 22.827, 3.56, 3.349, 3.224, 3.464,
3.42, 3.315, 3.35, 22.92, 3.498, 3.366, 3.45, 3.351, 3.433, 3.279,
22.764, 3.513, 3.4, 3.348, 3.337, 3.214, 3.239, 3.328, 16.792, 3.453,
3.275, 3.193, 3.206, 3.304, 3.359, 23.221, 3.436, 3.365, 3.295, 3.292,
3.419, 3.369, 4.394, 3.453, 3.378, 3.264, 3.324, 3.348, 3.296, 3.259,
23.494, 3.497, 3.354, 3.295, 3.841, 3.436, 3.339, 3.505, 3.475, 3.302,
3.36, 3.365, 3.371, 3.393, 3.367, 23.737, 3.487, 3.305, 3.301, 3.515,
3.389, 3.374, 3.256, 3.248, 3.333, 3.416, 3.458, 3.331, 3.478, 3.44,
23.782, 3.592, 5.905, 4.255, 3.413, 3.301, 4.101, 6.276, 3.495, 3.402
```

12 CPU hogs run 2:

```text
3.755, 3.38, 4.055, 3.978, 3.378, 3.236, 3.156, 3.256, 23.117, 4.202,
3.944, 3.979, 3.758, 3.526, 3.351, 24.052, 3.549, 3.331, 3.28, 3.341,
3.358, 3.32, 3.311, 23.344, 3.512, 3.374, 3.351, 3.29, 3.49, 3.405,
23.232, 3.766, 3.687, 3.609, 3.534, 3.689, 3.579, 3.361, 17.575, 3.389,
3.236, 3.139, 3.215, 3.24, 3.211, 28.272, 3.847, 3.816, 3.337, 3.412,
4.215, 3.637, 3.352, 3.216, 3.259, 3.299, 3.195, 3.289, 3.297, 3.326,
23.114, 3.426, 3.219, 3.239, 3.291, 3.354, 3.218, 3.267, 3.315, 3.363,
3.308, 3.212, 3.293, 3.241, 3.347, 24.096, 3.537, 3.376, 3.341, 3.378,
3.285, 3.322, 3.374, 3.32, 3.272, 3.265, 18.929, 6.95, 4.581, 3.369,
23.063, 3.466, 3.375, 3.37, 3.324, 12.663, 8.575, 7.418, 3.388, 3.257
```


### Search benchmark — `railui bench --rows 100000 --queries 30`

Final run (median 2.921 ms, p95 15.671 ms, min 2.673 ms, max 15.708 ms):

```text
[2.84, 2.763, 3.44, 2.978, 2.833, 2.879, 2.765, 3.114, 15.708, 3.372,
 2.895, 2.924, 2.691, 2.673, 3.175, 15.492, 3.509, 3.014, 2.82, 2.809,
 2.843, 3.473, 3.105, 15.671, 3.114, 2.813, 2.827, 2.852, 3.435, 2.918]
```

Run 1 (median 5.307 ms, p95 27.909 ms, min 5.044 ms, max 29.227 ms):

```text
[5.286, 5.222, 5.175, 5.301, 5.099, 5.306, 5.198, 5.34, 27.909, 5.314,
 5.134, 5.3, 5.269, 5.226, 5.044, 27.002, 5.394, 5.468, 5.265, 5.279,
 5.489, 5.307, 5.204, 29.227, 5.471, 5.371, 5.449, 16.541, 5.447, 19.198]
```

Run 2 (median 5.307 ms, p95 27.906 ms, min 5.127 ms, max 29.818 ms):

```text
[5.253, 18.164, 24.917, 5.448, 5.234, 5.279, 5.242, 5.304, 27.906, 5.261,
 5.28, 5.356, 5.311, 5.427, 5.241, 26.414, 5.359, 5.253, 5.127, 5.22,
 5.415, 5.231, 5.256, 29.818, 5.161, 5.19, 5.585, 5.31, 5.318, 5.342]
```

Run 3 (median 5.532 ms, p95 45.920 ms, min 5.075 ms, max 116.081 ms):

```text
[5.309, 5.518, 5.343, 5.417, 5.64, 6.767, 5.397, 5.546, 30.109, 5.335,
 5.075, 5.314, 5.263, 5.216, 35.316, 116.081, 18.998, 45.92, 5.492, 5.935,
 5.47, 5.786, 5.871, 32.457, 5.354, 7.656, 7.086, 5.353, 8.625, 5.354]
```

An earlier run on the same build produced median 5.712 ms, p95 31.053 ms, min
5.072 ms, max 34.044 ms.

### Save benchmark — `cargo run --release -p railui-data --example bench_write`

Final run (median 0.040 ms, p95 0.128 ms, min 0.031 ms, max 0.177 ms):

```text
[0.087, 0.066, 0.065, 0.082, 0.074, 0.177, 0.107, 0.071, 0.043, 0.038,
 0.035, 0.032, 0.031, 0.031, 0.046, 0.039, 0.036, 0.036, 0.037, 0.035,
 0.128, 0.06, 0.04, 0.037, 0.036, 0.033, 0.094, 0.045, 0.038, 0.039]
```

Run 1 (median 0.034 ms, p95 0.102 ms, min 0.028 ms, max 0.106 ms):

```text
[0.045, 0.038, 0.034, 0.034, 0.033, 0.102, 0.046, 0.033, 0.032, 0.032,
 0.031, 0.03, 0.028, 0.029, 0.039, 0.035, 0.033, 0.033, 0.033, 0.034,
 0.106, 0.051, 0.035, 0.033, 0.032, 0.028, 0.088, 0.041, 0.035, 0.035]
```

Run 2 (median 0.034 ms, p95 0.104 ms, min 0.028 ms, max 0.106 ms):

```text
[0.045, 0.034, 0.033, 0.034, 0.032, 0.104, 0.045, 0.035, 0.033, 0.033,
 0.032, 0.029, 0.028, 0.032, 0.042, 0.036, 0.033, 0.033, 0.033, 0.034,
 0.106, 0.043, 0.033, 0.032, 0.032, 0.028, 0.088, 0.04, 0.035, 0.035]
```

Each sample includes row validation, the update transaction, the FTS5 update
trigger, and commit against a WAL database. It does not include GPUI form
parsing, rendering, or GPU presentation.

### Screen reload write-to-repaint samples (ms)

Write completion to capture return, in trial order. Valid title change (50):

```text
48.2, 68.2, 51.9, 84.1, 51.9, 68.9, 100.3, 52.2, 68.2, 84.1, 52.2, 35.8, 19.6,
67.9, 84.7, 100.3, 84.2, 51.8, 36.0, 68.4, 68.4, 68.1, 19.3, 68.4, 85.7, 68.0,
84.7, 100.5, 69.0, 84.5, 20.0, 117.1, 68.1, 36.7, 35.7, 100.5, 84.1, 19.3,
100.5, 51.8, 100.1, 100.2, 35.5, 35.5, 36.7, 84.4, 68.2, 84.3, 19.3, 35.7
```

Same-size, unchanged-mtime edit (30):

```text
80.6, 84.6, 51.8, 68.6, 51.7, 84.0, 84.0, 67.9, 68.0, 84.3, 51.9, 19.5, 35.8,
51.5, 100.5, 84.0, 84.8, 67.8, 35.7, 68.0, 51.7, 84.9, 19.8, 68.0, 83.9, 51.5,
84.1, 100.2, 67.8, 100.4
```

Invalid JSON error banner / valid reload (20, pre-settle build):

```text
64.7, 52.2, 20.0, 36.5, 19.9, 36.0, 68.4, 20.0, 36.4, 36.3, 20.2, 53.4, 101.3,
19.8, 52.3, 68.7, 52.8, 19.9, 100.7, 35.9
```

### Repeatable reload harness raw samples, 2026-12-17 (ms)

Default 1280×800, load 0. Valid title change (10):

```text
66.66, 115.13, 96.59, 32.41, 48.29, 80.5, 16.38, 48.44, 82.09, 95.5
```

Same-size, unchanged-mtime edit (5):

```text
64.48, 112.64, 32.85, 65.24, 64.12
```

Invalid JSON banner show (3):

```text
207.33, 160.63, 192.87
```

Recovery invalid to valid (3):

```text
54.5, 54.17, 54.46
```

Larger output 1600×1000, load 0. Valid title change (10):

```text
140.24, 96.94, 48.68, 32.59, 48.96, 64.71, 16.89, 49.32, 33.13, 96.98
```

Same-size, unchanged-mtime edit (5):

```text
96.92, 112.84, 32.86, 48.76, 97.58
```

Loaded 1600×1000, 6 CPU hogs. Valid title change (10):

```text
113.1, 81.83, 32.85, 112.61, 31.01, 81.38, 82.13, 128.08, 48.3, 111.05
```

### Cold start harness raw samples (ms)

Before-spawn to first-render log observation. `shop` migrated DB, warm cache (10):

```text
120.79, 119.3, 118.75, 119.17, 118.12, 130.06, 120.4, 117.65, 122.98, 119.32
```

`shop` migrated DB, app/project cache evicted (10):

```text
136.98, 139.89, 139.47, 138.37, 162.54, 144.51, 140.74, 140.8, 149.43, 137.19
```

`shop` fresh DB, app/project cache evicted (5):

```text
140.95, 152.42, 141.34, 139.03, 140.73
```

`roadmap` migrated DB, app/project cache evicted (5):

```text
141.55, 142.28, 143.31, 150.84, 145.52
```

`roadmap` fresh DB, app/project cache evicted (3):

```text
140.36, 142.84, 140.19
```

### Runtime warm first-render samples (ms)

With `RAILUI_TRACE=1 RAILUI_NO_WATCH=1 RAILUI_SMOKE=1`, ten fresh processes
against the fixture folder after one warm-up run:

```text
556, 523, 313, 237, 260, 252, 246, 224, 216, 249
```

Sorted: 216, 224, 237, 246, 249, 252, 260, 313, 523, 556. Median 250.5 ms.
A final 5-run check on the rebuilt release binary gave 192, 188, 191, 199,
201 ms (median 191 ms). These are the application's historical `first render
in … ms` lines, measured from after project load and store open. They are not
process-spawn-to-pixel measurements. The 2026-12-17 cold-start harness above
measures from before spawn and splits project load from UI first render.

### Idle memory samples (kB, 5 s after launch)

```text
Runtime RSS (earlier 3 runs): 187308, 186200, 186924
Runtime PSS (earlier 3 runs): 111783, 110719, 111489
Runtime RSS (final run):      187884
Runtime PSS (final run):      99848
Studio  RSS (earlier run):    185396
Studio  PSS (earlier run):    109955
Studio  RSS (final run):      186172
Studio  PSS (final run):      98507
```

RSS is `VmRSS` from `/proc/<pid>/status`; PSS is `Pss` from
`/proc/<pid>/smaps_rollup`.

## Workspace checks recorded on this build

- `cargo test --workspace`: **129 passed, 0 failed** after the 2026-12-17
  search ranking and CJK wave: 30 runtime tests (including CRUD state flow,
  watcher settle/retry, resolver/schema-safety/reload-notice tests, and async
  action registry/repository-access and pending-result tests), 32 Studio tests
  (19 state, 6 shortcut resolver, 7 recovery), 15 codegen (including 3 alter
  tests and search weight/CJK migration tests), 10 CLI (including `--alter`
  e2e tests and weight parsing), 25 data (migrations, repository, and 9 search
  tests covering weights, CJK trigram/fallback, and legacy databases), 11 core,
  3 UI, and 3 roadmap tasklist tests covering schema/screens, seeded roadmap
  search/sort with 25 done and 11 planned tasks, and the async Mark
  Done/Reopen actions.
- `cargo check --workspace --all-targets`: exit 0, no warnings (rechecked after
  the post-1.0 wave changes).
- `cargo build --release --workspace --bins --examples`: exit 0 (rechecked
  after the 2026-12-17 cold-start wave; final checks are recorded in the
  closeout log and [release.md](release.md)).
- `examples/roadmap` release smoke (2026-12-17, isolated headless Sway with a
  1280×720 output): `target/release/roadmap` opened the list and edit screens,
  stayed alive, and created `railui.db` with 36 seeded tasks. After the async
  search-ranking seed update, `railui migrate --project examples/roadmap` and
  `railui doctor --project examples/roadmap` validated 36 tasks: 25 done and
  11 planned (2 partial planned rows with progress notes). Earlier first
  render was 91 ms for the list and 92 ms for the edit screen; these are two
  single warm runs, not a benchmark. Pointer clicks were not simulated in that
  smoke.
- X11 smoke (`python3 scripts/x11_smoke.py`, 2026-12-17, isolated headless Sway
  + Xwayland): release `shop` ran as a pure X11 client from a copied
  `portable-app/bin/shop` layout with no `RAILUI_PROJECT_DIR`; the exe-dir
  ancestor lookup found the project, migrations applied, XTest pointer/keyboard
  input saved row `x11 smoke`, a live screen edit reloaded, and the schema
  change notice appeared while the process stayed alive. `capture_review.py`
  also captured runtime new/edit/error and Studio selection/drag/resize/conflict
  as X11 clients under Xwayland; see [visual-review.md](visual-review.md).
- Studio live keyboard smoke (`python3 scripts/studio_smoke.py`, 2026-12-17,
  isolated headless Sway + Xwayland): Studio handled X11 Delete, Ctrl+Z,
  Ctrl+Shift+Z, and Ctrl+S key events, wrote and cleared recovery snapshots,
  interrupted a dirty close with the unsaved prompt, cancelled it with Escape,
  and closed cleanly after saving; the prompt screenshot was viewed.
- UI timing harness (`python3 scripts/timing_harness.py --trials 5`,
  2026-12-17, isolated Sway + Xwayland X11 session): keystroke-to-pixel n=5
  median 32.72 ms max 32.78 ms; save-to-visible from button release n=5 median
  72.34 ms max 73.39 ms with rows verified in SQLite; scroll-to-repaint over
  125 rows n=10 median 42.74 ms p95 43.32 ms max 43.55 ms. All samples stayed
  changed on confirmation captures. See UI interaction timings above for
  method and limits.
- Cold start harness (`python3 scripts/cold_start_harness.py --trials 10`,
  2026-12-17, isolated headless Sway Wayland 1240×800): release `shop` warm
  cache median 119.31 ms max 130.06 ms (n=10); app/project cache evicted median
  140.31 ms max 162.54 ms (n=10); fresh-DB migration trials max 152.42 ms
  (n=5). Release `roadmap` evicted max 150.84 ms (n=5 migrated DB) and
  142.84 ms (n=3 fresh DB). All 33 measured starts were under 300 ms, with no
  panic or early exit. `RAILUI_TRACE=1` now prints `railui: project load took
  N ms` before the first-render line. See the cold-start section above for
  method and limits.
- Search tail-spike harness (`python3 scripts/search_harness.py --rows 100000
  --queries 100 --runs 2 --load 0|6|12`, 2026-12-17): idle median 2.394 ms /
  p95 15.669 ms / max 16.569 ms; 6 CPU hogs median 3.298 ms / p95 16.929 ms /
  max 23.641 ms; 12 CPU hogs median 3.374 ms / p95 23.122 ms / max 28.272 ms.
  The latest runs had no sample at or above 50 ms; an earlier 12-hog run had 3
  broad-prefix samples at or above 50 ms (max 53.587 ms). `railui bench` JSON
  now includes `terms` and `broad_prefix`, and the search count query counts
  FTS matches directly without a base-table join. The harness stops load
  processes on failure and SIGTERM/SIGINT. A current-release rerun after
  weighted BM25 ranking measured idle median 4.099 ms / max 48.974 ms; 6 CPU
  hogs median 3.800 ms / max 38.826 ms; 12 CPU hogs median 3.506 ms / max
  38.461 ms, all 600 samples under 50 ms. See the search tail-spike section
  above for method and limits.
- `cargo fmt --all --check`: exit 0 (run after formatting; see release
  checklist).
- CLI walkthrough (`new`, `generate resource`, `generate resource ... --alter`,
  `migrate`, `doctor`, `bench`, bad usage): exit codes and outputs covered by
  `crates/railui-cli/tests/cli.rs` (10 tests), including field-edit migration
  generation and migration of existing rows, plus executed drop/rebuild path
  tests.
- Release CLI walkthrough (2026-12-17, rebuilt release `railui`): on a temp
  copy of `examples/shop` with a stored post, `--alter` added a searchable
  `summary` field and wrote `0002_alter_posts.sql`; `migrate` applied it,
  `doctor` passed, FTS search found the old row by title and then by the new
  summary after an update; a repeat alter wrote nothing and a drop attempt
  exited 1 with `RAILUI_ALTER_DROP_FIELD`.
- Runtime state flow (`crates/railui-runtime/tests/crud_flow.rs`): list, new
  form defaults, required-field validation, data-layer error mapping, save,
  edit round-trip, update, two-click delete, custom action context, and valid
  and invalid screen reload. GPUI event wiring is covered by smoke launches
  and screenshot review, not by this state test.

## What these numbers do not prove

- Process-spawn-to-first-render is now measured, but the OS-wide page cache was
  not dropped: the warm run kept all files cached, and the evicted run used
  `posix_fadvise(POSIX_FADV_DONTNEED)` only on the app binary and copied
  project files, leaving shared libraries and other OS cache warm. The metric
  also ends at the first-render trace line; it excludes GPU presentation,
  compositor latency, monitor scanout, and physical display response. Results
  cover release `shop` and `roadmap` on one host and one headless Sway output;
  other hardware, compositors, large schemas, and disk-cold starts remain
  unverified.
- UI interaction timings come only from `scripts/timing_harness.py` on one
  isolated headless Sway + Xwayland session at 1240×800 using the validated
  `examples/shop` fixture. They are input-event-to-capture-return upper bounds
  (including `grim` transfer), not exact render latency or frame pacing. They
  do not prove 60 fps scrolling or the 30 ms save-to-visible target. The save
  upper bound is 72.34 ms median, 73.39 ms max, above 30 ms, but includes
  capture transfer and does not prove the true confirmation time misses the
  target. They do not cover other compositors, hardware, window sizes,
  physical input, or monitor response.
- Screen-reload latency was measured on one isolated headless Sway Wayland
  compositor with 60 Hz screencopy sampling: one-off at 1240×800 on an earlier
  build, and repeatable runs at 1280×800 and 1600×1000 with 6 CPU busy-loop
  processes or none on the current release. The repeatable harness measured
  the settling invalid-banner show (3 trials, max 207.33 ms) and recovery at
  1280×800. It does not prove latency on other compositors, GPUs, hardware,
  larger screen definitions, many screen files, GPU-heavy load, or physical
  monitor response.
- Memory was measured on one small project at idle, not during long sessions
  or with very large screens.
- Search tail-spike results use the synthetic `railui bench` vocabulary on one
  host and release CLI. Broad-prefix cost depends on how many indexed terms
  share a prefix; real text, CJK, larger rows, and other hardware were not
  tested. The 6-hog run is a CPU-load approximation, not a real desktop
  session; the 12-hog run oversubscribes all logical CPUs. The latest 12-hog
  run had no sample at or above 50 ms, while an earlier run had 3 broad-prefix
  samples at or above 50 ms (max 53.587 ms), so oversubscribed scheduling can
  still push broad prefixes past the target. `railui bench` measures the data
  layer, not UI typing-to-pixel latency.
- Benchmark rows are synthetic and local. Real data, larger text, slower disks,
  different GPUs, and different compositors will change the numbers.
- The 100 MB idle-memory target is **not met** by RSS in this environment
  (about 183 MiB). PSS varies around the target (about 97.5–109.2 MiB across
  runs) and is not consistently under 100 MB.
