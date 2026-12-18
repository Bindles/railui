# Hot reload

Status: railui 1.0 reloads screen layout files while the app runs. It does not
reload Rust code, custom actions, schema changes, or migrations. This page
defines the 1.0 behavior, states what is measured, and records the
Iron-informed design for later phases.

## At a glance

| Change | 1.0 behavior |
|---|---|
| `screens/*.json` | Reloads while the app runs. Files are content-hashed, validated as one set, and swapped in memory. Short two-step saves settle before an error banner; broken files retry while the old screens stay active. |
| `schema.json` | Restart the app. A running app detects edits and shows a restart notice; it does not reload the schema or apply migrations. |
| `migrations/*.sql` | Restart the app. Pending migrations run at startup or with `railui migrate`. |
| Rust code (`src/`, actions, generated models) | Restart the app; Rust is not rebuilt or reloaded. |
| `Cargo.toml` | Restart the app. |
| `railui.db` | Not watched. Data changes appear on refresh or after the next query. |

## What reloads

The runtime watches top-level `screens/*.json` files in the project folder.
Any screen file can change: `posts.list.json`, `posts.new.json`,
`posts.edit.json`, or another valid screen file. Studio writes these files;
a text editor works too.

All screens are loaded and validated as one set. A change is not merged file
by file into the running screen map. If every screen is valid, the runtime
replaces the set in memory and redraws. If any screen is invalid, the whole
reload is rejected and the previous good set stays active.

Only screen definitions reload. The runtime does not hot-reload:

- `schema.json` or generated Rust models;
- SQL migrations or the open database connection;
- custom Rust actions in `src/actions.rs`;
- `Cargo.toml`, dependencies, or the app binary.

Those changes need a restart.

## How it works

1. At startup the runtime loads `schema.json`, validates all screens, opens
   the SQLite store and applies pending migrations, then checks that every
   schema resource has its table and expected columns in `railui.db`. A
   mismatch stops startup with a `schema/database mismatch:` error that names
   the resource, table, and missing columns, and tells the user to match
   `schema.json`, migrations, and the database (running `railui migrate` if
   needed) and restart. In watch mode the runtime creates a `ScreenWatcher` on
   `<project>/screens` and a `SchemaWatcher` on `<project>/schema.json`.
2. On each scan the watcher lists top-level `.json` entries, reads each file,
   and computes a 64-bit FNV-1a content hash. The hash map is the watcher's
   fingerprint. Unreadable files are skipped; non-JSON entries are ignored.
3. A GPUI task polls the watcher about every 100 ms. When the new hash map
   differs from the stored one, the watcher returns the sorted list of added,
   changed, or removed paths and records the new hashes.
4. When a change is detected, the runtime calls `load_all_screens` immediately.
   It parses and validates every screen file against the loaded schema. Valid
   changes take this path with no added delay.
5. On success the runtime swaps the screen map, redraws, clears the error
   banner, and shows the green notice `Screens reloaded in N ms`, where `N` is
   the measured reload-handler time in milliseconds. Form inputs and list
   query state are kept where they still apply. If the active screen no longer
   exists, the runtime opens the first resource's list screen, or the empty
   welcome page when there are no resources.
6. On failure the runtime keeps the previous screen map and does not show the
   error banner yet. It starts an 80 ms settling window, checked on the next
   100 ms poll. If the file changes again or the settle check finds valid
   screens, the runtime applies them and no error banner appears, so a quick
   two-step editor save does not flash an error. If the files are still invalid
   after the window, the UI shows a red error banner with the file name and
   validation or parse messages and clears the notice.
7. While the reload error is visible, the runtime retries `load_all_screens`
   about every 500 ms and immediately on any content change. If the files are
   still invalid, the previous screens stay and the reload error stays tracked;
   its text is updated only if it changed. Timed retries do not clear a form
   validation, save, or action message; the reload error shows whenever no
   other app error is active. When a retry or change loads a valid set, the
   runtime swaps in the screens, clears the error, and shows the green notice.
   These retries only read and validate screen files against the loaded schema;
   they never run migrations, schema changes, or actions.
8. The schema watcher hashes `schema.json` on each poll. When its content
   changes, is deleted, or is recreated, the runtime shows a persistent notice:
   `schema.json changed. Restart the app to apply schema changes.` With
   `RAILUI_TRACE=1` it also prints one line:
   `railui: schema.json changed; restart to apply changes`. The notice stays
   visible independently of screen reload notices and errors. The watcher
   never reloads the schema, never applies migrations, and never clears forms or
   reload errors; the running app keeps using the schema loaded at startup.

### Content hashes instead of timestamps

The 1.0 release first fingerprinted screens by modification time and length.
That can miss a rewrite with the same byte length inside one filesystem
timestamp tick. The watcher now hashes file contents on each poll, so a
same-size rewrite is detected even when the modification time does not move.
This is covered by
`watch::tests::detects_same_size_rewrite_with_unchanged_mtime`.

The hash is FNV-1a 64-bit, computed in the runtime without a new dependency.
A hash collision could in theory hide a change until the next content change.
The probability is negligible for screen files, but it is not zero. Reading
and hashing small screen files every 100 ms is simple and fast; it is not a
kernel file-event watcher.

## Using it

Screen reload is on by default in `railui dev` and in the runtime. Edit a
screen in Studio or save a screen file in an editor; a valid change appears
without a restart.

| Environment variable | Effect |
|---|---|
| `RAILUI_NO_WATCH=1` | Disables the screen watcher. Useful for tests and fixed builds. |
| `RAILUI_START_SCREEN=<id>` | Chooses the screen to open, for example `posts.list`. |
| `RAILUI_TRACE=1` | Prints startup and reload timing lines to standard error. |

With `RAILUI_TRACE=1`, the runtime prints lines of this shape:

```text
railui: project load took N ms
railui: first render in N ms
railui: screen reload attempt took N ms (M ms after launch)
```

The project-load line covers schema and screen loading, SQLite store open,
pending migrations, and the schema/database check. The first-render line is
measured after project load through the first render call; it excludes GPU
presentation. `scripts/cold_start_harness.py` records time before process spawn
and waits for the first-render line, so its total includes process spawn,
project load, and the log read; see [performance.md](performance.md).

The reload line covers the work inside the reload handler: reading, parsing,
validating, swapping or rejecting the screen set, and updating runtime state.
It is printed for a successful reload and for a rejected reload, including
settling reloads and timed retries while an error banner is visible. It does not
include:

- the wait from the file write to the next 100 ms poll;
- task scheduling delay on a busy machine;
- GPUI redraw, layout, and GPU presentation after the handler returns;
- window capture or screenshot time.

So the line is not write-to-repaint latency. A separate pixel-observation run on
2026-12-17 measured write-to-repaint in an isolated headless Sway session (write
completion to first changed frame, capture-return upper bound): all 50 valid
reloads were under 200 ms, with median 68.2 ms and max 117.1 ms. All 100 reloads
in that run logged `0 ms` of handler work. That run predates the error settling
delay and timed retries added later on 2026-12-17. The later repeatable harness
on the current release (`scripts/reload_harness.py`) measured valid reloads
under 200 ms across 1280×800, 1600×1000, and a 6-CPU-hog run (worst 140.24 ms);
same-size unchanged-mtime max 112.84 ms; invalid banner show includes the 80 ms
settling window and maxed at 207.33 ms in 3 trials, recovery max 54.50 ms. See
[performance.md](performance.md) for the method and limits.

## Limits in 1.0

- **Screens only.** Schema, migrations, Rust, and dependency changes need a
  restart. A schema edit while the app runs only shows a restart notice; the
  old schema and database connection stay active until restart.
- **Polling with a short error settling window.** The runtime reads files every
  100 ms and applies valid changes at the next scan. A failed load waits through
  an 80 ms settling window, checked on the next 100 ms poll, before the error
  banner is shown. This covers quick two-step editor saves; a file that stays
  invalid longer can still show a brief banner.
- **Whole-set validation.** One broken screen file blocks the reload of every
  screen file until it is fixed.
- **Timed retries while broken.** Once the banner is visible, the runtime retries
  the whole screen set about every 500 ms and on every content change, keeping
  the old screens active while the files stay broken. Timed retry failures keep
  the reload error separate from form, save, and action messages, so they do not
  erase that feedback. Fixing the files clears the reload error on the next
  change or retry. Retries only read and validate screens; they do not run
  migrations, schema changes, or actions.
- **Slow or non-atomic editor saves can still show a brief error.** Studio writes
  atomically, and the settling window covers short truncate-and-rewrite saves,
  but an editor that leaves partial JSON longer than the window can show an
  error banner until the final content loads or a retry succeeds.
- **No state-preserving guarantee.** Screen definitions reload. Form inputs
  are kept where the current form still applies, but arbitrary UI state and a
  removed active screen are not preserved.
- **Live latency is measured on one setup only.** The content-hash watcher is
  unit-tested and live write-to-repaint was measured on 2026-12-17 (write
  completion to first changed frame, capture-return upper bound) in isolated
  headless Sway: the earlier run at 1240×800 had 50 valid reloads max 117.1 ms;
  the repeatable harness on the current release covered 1280×800, 1600×1000,
  and a 6-CPU-hog run (valid reloads all under 200 ms, worst 140.24 ms),
  same-size unchanged-mtime max 112.84 ms, invalid banner show max 207.33 ms in
  3 trials including the 80 ms settle window, and recovery max 54.50 ms. Other
  hardware, compositors, large screen definitions or many screen files, and
  slower machines are unverified. The trace line still covers the reload
  handler only.

See [limitations.md](limitations.md) for the full 1.0 limit list and
[ROADMAP.md](ROADMAP.md) for the candidate work below.

## What railui borrowed from Iron

Iron has two reload layers: a content watcher for templates and assets, and an
in-process generation swap for Rust worker code. The generation swap runs a
rebuilt `cdylib` in a long-lived host. The host keeps its listener and runtime,
the worker exports a small stable C ABI with a versioned JSON envelope, and a
new generation replaces the old one atomically. In-flight work finishes on the
old generation before it unloads. A failed build keeps the old generation
serving. Iron also provides a development loop with fast linking, compiler
replay, browser refresh, and an error overlay. See Iron's
[`HOT_RELOAD.md`](https://github.com/Bindles/iron/blob/main/HOT_RELOAD.md).

Railui 1.0 uses the first layer only, adapted to native screen files. The
second layer is a design reference for Rust actions, not a shipped feature.

| Concern | Iron | railui 1.0 |
|---|---|---|
| Content changes | Content-hash watcher with a stamp cache and parallel hashing; separate template/asset refresh. | Reads and hashes top-level `screens/*.json` every 100 ms; no stamp cache or parallel scan. |
| Rust changes | Rebuilds a worker `cdylib` and swaps it as a new generation. | Restart required; no code reload. |
| Failed change | Failed build keeps the old generation serving. | Invalid screen file keeps the old screen set, shows a banner after the settling window, and retries about every 500 ms while broken. |
| In-flight work | Requests on the old generation finish before it unloads. | Screen map swap only; no action generation lifetime exists yet. |
| Dev feedback | Fast linker/replay, browser refresh, compiler error overlay. | `railui dev` runs Cargo; in-app notices and error banners; optional trace timings. |
| Runtime shape | Long-lived HTTP listener and worker boundary. | Native GPUI window, local SQLite store, sync or background actions in one process; no code generation lifetime yet. |

## Roadmap: Iron-informed phases

These are candidates, not commitments. No dates are promised. The order puts
feedback and safety before Rust code swapping.

### Phase 1 — 1.0 baseline (shipped)

- Content-hash watcher for `screens/*.json`, 100 ms polling.
- Whole-set validation, in-memory screen map swap, last-good fallback, and
  error banner.
- `RAILUI_NO_WATCH`, `RAILUI_START_SCREEN`, and `RAILUI_TRACE` switches.
- Unit tests for content-hash detection plus the runtime CRUD/reload flow.

### Phase 2 — Watcher and feedback hardening (partly shipped)

- Shipped after the 1.0 baseline: an 80 ms error settling window defers
  transient banners from quick two-step editor writes, and broken screen files
  retry about every 500 ms while keeping the last good screens and error
  visible. Timed retries leave form, save, and action messages alone.
- Surface reload status and timing in the app or a status file, not only on
  standard error.
- Turn the 2026-12-17 one-off write-to-repaint measurement into a repeatable
  harness, and cover other compositors, window sizes, large screens, and loaded
  systems.
- Consider moving the scan off the UI thread and a kernel event backend on
  Linux, with the 100 ms content-hash poll as the portable fallback. The
  same-size rewrite guarantee must remain.

### Phase 3 — Schema and migration safety (candidate)

- Keep `schema.json` and migrations restart-only unless a safe model is
  designed.
- Detect a schema that no longer matches the open database or generated
  models, and give a clear restart or `railui migrate` message instead of a
  partial reload.
- Never apply a migration from the file watcher. A migration is a deliberate
  action; a screen-style atomic swap is not enough for data changes.

### Phase 4 — Rust action hot swap (candidate)

Use Iron's generation pattern for custom actions first, not for arbitrary UI
code:

- Build custom actions as a worker `cdylib`. The host keeps the GPUI window,
  event loop, SQLite store, schema, and screen map.
- Cross the library edge with stable C symbols and a versioned JSON envelope
  for action name, context, outcome, and error. No Rust struct, trait object,
  `String`, `Vec`, or GPUI type crosses the boundary. The worker owns its
  allocations and exports a free function. A bad magic or protocol version
  rejects the load.
- Build to a unique artifact path and load a new generation only after the
  build succeeds. Swap an `Arc` generation atomically; keep the old generation
  on a build, load, or validation failure and show the error in the existing
  banner.
- Track in-flight actions so the old library stays loaded until its calls
  finish. Call an optional shutdown hook before unload.
- Keep the current in-process `ActionRegistry` as the default. Add the worker
  behind an explicit option so projects without dynamic actions do not carry
  the loader complexity.

Exit criteria for this phase: edit a custom action and click its button
without restarting the window; the new action runs; a compile error keeps the
old action and shows the error; an action in flight finishes; the database
connection survives.

Arbitrary GPUI widgets cannot cross a C ABI safely because GPUI elements and
entities are Rust generic types tied to the host build. If custom widgets are
wanted later, the reloadable layer should return data-only descriptions
rendered by host-owned built-in renderers, or the app should restart.

### Phase 5 — Development loop (candidate)

- Add a fast linker and direct rebuild/replay path for the dev loop, following
  Iron's measurements rather than assuming a speedup.
- Keep restart boundaries clear in output: what reloaded, what stayed old, and
  what needs a restart.
- Budget and report dev rebuild time, swap time, and memory per generation
  with repeatable commands.

## Verification

- `watch::tests::detects_same_size_rewrite_with_unchanged_mtime` proves a
  same-size rewrite with an unchanged modification time triggers `poll`.
- The watcher tests also cover unchanged scans and added, changed, and removed
  paths while ignoring non-JSON files.
- `watch::tests::reload_flow_settles_resets_and_retries` checks the settling,
  reset, deferred-error, timed-retry, and success transitions without sleeping.
- `watch::tests::two_step_editor_write_settles_without_showing_error` writes
  truncated invalid JSON and then final valid JSON to a temp fixture. It
  confirms the old screens remain available after the partial write, the final
  edit loads, and the failure only defers an error (`FailureAction::Defer`).
- `watch::tests::broken_screen_shows_error_after_settle_and_recovers_on_retry`
  confirms the banner is deferred during settling, shown after the settle
  check with no new change, and cleared when a timed retry loads the fixed
  file. The old screens remain available before recovery.
- `app::tests::reload_failure_actions_preserve_user_feedback` checks that a
  deferred or repeated failure does not clear a user notice, `Show` clears an
  old notice, and `Keep` updates only the reload error text when needed.
- The runtime CRUD state-flow test loads valid edited screens and confirms the
  new title. For invalid JSON it confirms `load_all_screens` returns an error
  while the previously loaded screen vector is still available. It does not
  exercise the GPUI reload handler or banner state; banner behavior was observed
  in the 2026-12-16 smoke screenshots on the earlier watcher. The settle/retry
  tests exercise the state machine, files, and banner bookkeeping; the live
  headless check below covers the GPUI task loop and banner clearing.
- `runtime_safety` integration tests cover runtime project-folder resolution
  (cwd, executable directory, up to 8 ancestor levels each, `RAILUI_PROJECT_DIR` override and
  errors), `SchemaWatcher` change-once behavior, database schema matching, and
  missing table/column mismatch messages.
- `app::tests::reload_notice_reports_elapsed_milliseconds` checks the
  `Screens reloaded in N ms` notice format.
- The workspace test suite (170 tests) includes the runtime tests above and
  the tasklist example tests.
- Live check on the rebuilt release `examples/shop` binary (2026-12-17, before
  the settle/retry change): a same-size edit from `Posts` to `POSTS` with the
  mtime reset to the original value triggered a reload attempt (`railui: screen
  reload attempt took 0 ms (910 ms after launch)`); invalid JSON triggered a
  second attempt (at 1712 ms after launch) and the process stayed alive. The
  file was restored afterward.
- Live settle/retry check on the rebuilt release `examples/shop` binary
  (2026-12-17, isolated headless Sway 1240×800, `RAILUI_TRACE=1`): truncated
  JSON was written and detected, then final valid JSON with title `Posts after
  settle` was written before the settle check. The window showed the new title
  and green `Screens reloaded` notice with no error banner. Writing invalid JSON
  and waiting 0.4 s showed the red error banner while keeping the old title and
  layout; trace lines continued about 500 ms apart (1115, 1216, 1717, 2218 ms
  after launch). Writing `Posts recovered` cleared the banner and showed the
  green notice. The original screen file was restored afterward.
- Write-to-repaint latency (write completion to first changed frame,
  capture-return upper bound) was measured on 2026-12-17 in an isolated headless
  Sway Wayland session with 60 Hz screencopy sampling: 50 valid reloads had
  median 68.2 ms, p95 100.5 ms, max 117.1 ms; 30 same-size unchanged-mtime
  reloads had max 100.5 ms; 20 invalid/valid toggles had max 101.3 ms (earlier
  pre-settle build). The repeatable harness (`scripts/reload_harness.py`, same
  day, current release) measured valid reloads under 200 ms in every trial
  across 1280×800, 1600×1000, and a 6-CPU-hog run (worst valid 140.24 ms);
  same-size unchanged-mtime max 112.84 ms; invalid banner show includes the
  80 ms settle window and maxed at 207.33 ms in 3 trials, recovery max
  54.50 ms. All 49 harness reload attempts reported 0 ms of handler work. See
  [performance.md](performance.md) for method and limits.
- Live X11 smoke (`scripts/x11_smoke.py`, 2026-12-17): release `shop` ran as a
  pure X11 client under isolated Sway + Xwayland, detected a live screen title
  change (`railui: screen reload attempt took ...`), and showed the schema
  change restart notice while staying alive. The schema/database mismatch check
  was also exercised against a temp project and exited 1 with the `railui
  migrate` guidance. Real native Xorg sessions, other compositors, and large
  screen definitions remain unverified.
