# Hot reload

Status: railui 1.0 reloads screen layout files while the app runs. It does not
reload Rust code, custom actions, schema changes, or migrations. This page
defines the 1.0 behavior, states what is measured, and records the
Iron-informed design for later phases.

## At a glance

| Change | 1.0 behavior |
|---|---|
| `screens/*.json` | Reloads while the app runs. Files are content-hashed, validated as one set, and swapped in memory. |
| `schema.json` | Restart the app. |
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

1. At startup the runtime loads `schema.json`, validates all screens, applies
   pending migrations, opens the SQLite store, and opens the window. In watch
   mode it creates a `ScreenWatcher` on `<project>/screens`.
2. On each scan the watcher lists top-level `.json` entries, reads each file,
   and computes a 64-bit FNV-1a content hash. The hash map is the watcher's
   fingerprint. Unreadable files are skipped; non-JSON entries are ignored.
3. A GPUI task polls the watcher about every 100 ms. When the new hash map
   differs from the stored one, the watcher returns the sorted list of added,
   changed, or removed paths and records the new hashes.
4. The runtime calls `load_all_screens`, which parses and validates every
   screen file against the loaded schema.
5. On success the runtime swaps the screen map, redraws, clears the error
   banner, and shows the green notice `Screens reloaded`. Form inputs and list
   query state are kept where they still apply. If the active screen no longer
   exists, the runtime opens the first resource's list screen, or the empty
   welcome page when there are no resources.
6. On failure the runtime keeps the previous screen map and shows a red error
   banner with the file name and validation or parse messages. The notice is
   cleared. The watcher has already recorded the content it read, so the same
   broken file is not retried every 100 ms; the next content change triggers
   another attempt.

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
railui: first render in N ms
railui: screen reload attempt took N ms (M ms after launch)
```

The reload line covers the work inside the reload handler: reading, parsing,
validating, swapping or rejecting the screen set, and updating runtime state.
It is printed for a successful reload and for a rejected reload. It does not
include:

- the wait from the file write to the next 100 ms poll;
- task scheduling delay on a busy machine;
- GPUI redraw, layout, and GPU presentation after the handler returns;
- window capture or screenshot time.

So the line is not write-to-repaint latency. The 1.0 target of under 200 ms
from write to repaint remains unproven; see
[performance.md](performance.md).

## Limits in 1.0

- **Screens only.** Schema, migrations, Rust, and dependency changes need a
  restart.
- **Polling, no settling delay.** The runtime reads files every 100 ms and
  reloads on the first different content hash. There is no debounce or
  write-completion check.
- **Whole-set validation.** One broken screen file blocks the reload of every
  screen file until it is fixed.
- **No retry without a new change.** After an invalid edit, the watcher records
  the broken content. Fixing the file changes the hash and retries; touching
  nothing leaves the error banner in place.
- **Non-atomic editor saves can flash an error.** Studio writes atomically, but
  an editor that truncates and rewrites a file can expose partial JSON. The
  banner clears when the final content is seen.
- **No state-preserving guarantee.** Screen definitions reload. Form inputs
  are kept where the current form still applies, but arbitrary UI state and a
  removed active screen are not preserved.
- **Live latency not measured.** The content-hash watcher is unit-tested and
  a live same-size, unchanged-mtime edit triggered a reload attempt on
  2026-12-17. The trace line covers the reload handler only; exact
  write-to-repaint time has not been measured.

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
| Failed change | Failed build keeps the old generation serving. | Invalid screen file keeps the old screen set and shows a banner. |
| In-flight work | Requests on the old generation finish before it unloads. | Screen map swap only; no action generation lifetime exists yet. |
| Dev feedback | Fast linker/replay, browser refresh, compiler error overlay. | `railui dev` runs Cargo; in-app notices and error banners; optional trace timings. |
| Runtime shape | Long-lived HTTP listener and worker boundary. | Native GPUI window, local SQLite store, synchronous actions on the UI thread. |

## Roadmap: Iron-informed phases

These are candidates, not commitments. No dates are promised. The order puts
feedback and safety before Rust code swapping.

### Phase 1 — 1.0 baseline (shipped)

- Content-hash watcher for `screens/*.json`, 100 ms polling.
- Whole-set validation, in-memory screen map swap, last-good fallback, and
  error banner.
- `RAILUI_NO_WATCH`, `RAILUI_START_SCREEN`, and `RAILUI_TRACE` switches.
- Unit tests for content-hash detection plus the runtime CRUD/reload flow.

### Phase 2 — Watcher and feedback hardening (candidate)

- Add a short settling delay or debounce so an editor that writes a file in
  several steps does not flash a transient parse error.
- Decide whether an invalid file should be retried on a timer while keeping
  the error visible, or stay change-triggered as it is now.
- Surface reload status and timing in the app or a status file, not only on
  standard error.
- Build a small write-to-repaint harness for the 200 ms target and record
  honest results in [performance.md](performance.md).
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
- The runtime CRUD state-flow test loads valid edited screens and confirms the
  new title. For invalid JSON it confirms `load_all_screens` returns an error
  while the previously loaded screen vector is still available. It does not
  exercise the GPUI reload handler or banner state; banner behavior was observed
  in the 2026-12-16 smoke screenshots on the earlier watcher.
- The workspace test suite passes with 82 tests, 0 failed (2026-12-17).
- Live check on the rebuilt release `examples/shop` binary (2026-12-17): a
  same-size edit from `Posts` to `POSTS` with the mtime reset to the original
  value triggered a reload attempt (`railui: screen reload attempt took 0 ms
  (910 ms after launch)`); invalid JSON triggered a second attempt (at 1712 ms
  after launch) and the process stayed alive. The file was restored afterward.
- Exact write-to-repaint latency is still not measured. The trace line covers
  reload-handler work, not the poll wait or final repaint. See
  [performance.md](performance.md) for the earlier 0.6 s observation and its
  limits.
