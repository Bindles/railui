# Performance and verification — railui 1.0.0

Measured on 2026-12-16. Every number here is from a release build on the host
below unless the row says otherwise. Labels: **verified** = command or
instrumented output retained, **partial** = only part of the path measured,
**unverified** = not measured, **miss** = measured outside the 1.0 target.

## Host and method

| Item | Value |
|---|---|
| Date | 2026-12-16 |
| OS / kernel | Linux 7.3.6-17-omarchy, x86_64 |
| CPU | 12th Gen Intel Core i5-12400F, 12 logical CPUs |
| RAM | 31 GiB |
| GPU | NVIDIA GeForce RTX 3060 (GA106) |
| Session | Wayland, Hyprland 0.57.2 |
| Toolchain | rustc 1.100.1, cargo 1.100.1 |
| Build profile | `release` (`cargo build --release --workspace --bins --examples`) |
| Pins | `gpui =0.3.0`, `gpui_platform =0.3.0`, `gpui-component =1.0.0`, `rusqlite =0.44.0` (bundled) |
| Data workload | Posts schema (`title`, `body`, `published`), 100,000 deterministic rows, FTS5 index |
| Runtime workload | `crates/railui-runtime/tests/fixtures/posts` copied to a temp folder, list screen |
| Studio workload | `crates/railui-studio/tests/fixtures/demo` copied to a temp folder, `posts.list` |

The machine was also running a desktop session and other applications. Shared
CPU, GPU, and memory may add noise; single-run outliers are kept in the raw
samples below rather than trimmed.

## Results against 1.0 targets

| Target | Measurement | Label | Notes |
|---|---|---|---|
| Cold start under 300 ms | Final 5-run check: median **191 ms**, range 188–201 ms. Earlier 10-run check: median **250.5 ms**, range 216–556 ms (3 of 10 above 300 ms) | **Partial** | Not a cold start. Trace covers window creation to first render, starting after project load, migrations, and store open. Process spawn, page-cache state, and GPU presentation are excluded. |
| Idle memory under 100 MB | Final runtime run after 5 s idle: RSS **187,884 kB (183.5 MiB)**, PSS **99,848 kB (97.5 MiB)**. Earlier 3 runs: RSS 186,200–187,308 kB, PSS 110,719–111,783 kB (108.1–109.2 MiB) | **Miss** | RSS clearly exceeds 100 MB. PSS varies around the target (97.5–109.2 MiB across runs) and is not consistently under 100 MB. Measured on the list screen with 1 resource. |
| Search 100,000 rows under 50 ms | Final run: median **2.921 ms**, p95 **15.671 ms**, max **15.708 ms**. Earlier 3 runs: median **5.307 / 5.307 / 5.532 ms**; p95 **27.909 / 27.906 / 45.920 ms**; max **29.227 / 29.818 / 116.081 ms** | **Verified (data layer)** | Median and p95 pass in all 4 runs. Earlier run 3 had tail spikes above 50 ms (largest 116.081 ms). Keystroke-to-pixel latency in the UI is **unverified**. |
| Scroll at 60 fps minimum | No frame counter or scroll harness was built | **Unverified** | Launch, screenshots, and unit tests do not prove frame rate. |
| Save edit under 30 ms | Final data-layer run (`Repository::update` + commit, 100,000 rows): median **0.040 ms**, p95 **0.128 ms**, max **0.177 ms**. Earlier 2 runs: median 0.034 ms, p95 0.102–0.104 ms | **Partial** | Data layer is far under target. Full UI save-to-confirmation time was not instrumented. |
| Screen reload under 200 ms | Live reload and invalid-file banner observed with a 0.6 s wait before screenshots on 2026-12-16. On 2026-12-17 a live same-size, unchanged-mtime edit triggered a reload attempt on the rebuilt release binary; trace logged the attempt in 0 ms and invalid JSON triggered a second attempt. | **Partial** | Reload works and keeps the old screen on error. The 2026-12-17 check logged reload-handler time only, not write-to-repaint latency. The 200 ms target is not proven. |

### Studio release timings (informational, no 1.0 target)

- First render, earlier 5 runs: 553.0, 187.9, 190.4, 189.9, 189.6 ms (median
  189.9 ms). Final 3 runs: 218.2, 188.9, 195.6 ms (median 195.6 ms). Same
  instrumentation caveat as the runtime: after project load, before/without
  process-spawn measurement.
- Idle memory after 5 s: final run RSS **186,172 kB (181.8 MiB)**, PSS
  **98,507 kB (96.2 MiB)**; earlier run RSS 185,396 kB, PSS 109,955 kB
  (107.4 MiB).

### Reload observation

With the release runtime running on a temp copy of the posts fixture, the
screen file title was changed to `Posts reloaded live`. After 0.6 s the window
showed the new title and a green `Screens reloaded` banner. The file was then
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
measure write-to-repaint latency, and the reload-attempt trace line covers only
reload-handler work (parse, validate, swap or reject, state update), not the
wait for the next poll or the final repaint. The 200 ms target is still not
proven. See [hot-reload.md](hot-reload.md).

## Raw samples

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

### Runtime warm first-render samples (ms)

With `RAILUI_TRACE=1 RAILUI_NO_WATCH=1 RAILUI_SMOKE=1`, ten fresh processes
against the fixture folder after one warm-up run:

```text
556, 523, 313, 237, 260, 252, 246, 224, 216, 249
```

Sorted: 216, 224, 237, 246, 249, 252, 260, 313, 523, 556. Median 250.5 ms.
A final 5-run check on the rebuilt release binary gave 192, 188, 191, 199,
201 ms (median 191 ms). These are the application's `first render in … ms`
lines, measured from after project load and store open. They are not
process-spawn-to-pixel measurements.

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

- `cargo test --workspace`: **82 passed, 0 failed** (includes the runtime CRUD
  state-flow test, the same-size/same-mtime content-hash watcher test, and the
  read-only `doctor` CLI test added during close-out).
- `cargo check --workspace --all-targets`: exit 0, no warnings (rechecked on
  2026-12-17 after the watcher and README changes).
- `cargo build --release --workspace --bins --examples`: exit 0.
- `cargo fmt --all --check`: exit 0 (run after formatting; see release
  checklist).
- CLI walkthrough (`new`, `generate resource`, `migrate`, `doctor`, `bench`,
  bad usage): exit codes and outputs recorded in the closeout log and covered
  by `crates/railui-cli/tests/cli.rs` (7 tests).
- Runtime state flow (`crates/railui-runtime/tests/crud_flow.rs`): list, new
  form defaults, required-field validation, data-layer error mapping, save,
  edit round-trip, update, two-click delete, custom action context, and valid
  and invalid screen reload. GPUI event wiring is covered by smoke launches
  and screenshot review, not by this state test.

## What these numbers do not prove

- No true cold-start test was run. The OS page cache was warm and the filesystem
  cache was not dropped; the instrumented timer starts after project loading.
- UI keystroke-to-pixel latency, save-to-visible latency, and scroll frame rate
  were not measured.
- Memory was measured on one small project at idle, not during long sessions
  or with very large screens.
- Benchmark rows are synthetic and local. Real data, larger text, slower disks,
  different GPUs, and different compositors will change the numbers.
- The 100 MB idle-memory target is **not met** by RSS in this environment
  (about 183 MiB). PSS varies around the target (about 97.5–109.2 MiB across
  runs) and is not consistently under 100 MB.
