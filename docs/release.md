# Release and distribution

railui 1.0.0 is a Linux release built from source and published on GitHub.
There is no crates.io publication yet, installer, auto-update, or network
service.

## Build the release artifact

From the railui checkout:

```bash
scripts/release.sh
```

The script runs these checks unless `SKIP_CHECKS=1` is set:

1. `cargo fmt --all --check`
2. `cargo test --workspace`
3. `cargo build --release --workspace --bins --examples`
4. `python3 scripts/gen_third_party_notices.py` to refresh
   `THIRD_PARTY_NOTICES.md` from `Cargo.lock`

It then stages and writes:

```text
dist/railui-1.0.0-x86_64-linux.tar.gz
dist/railui-1.0.0-x86_64-linux.tar.gz.sha256
```

## GitHub release

Source repository: <https://github.com/Bindles/railui>. The 1.0.0 release at
<https://github.com/Bindles/railui/releases/tag/v1.0.0> carries two assets:

- `railui-1.0.0-x86_64-linux.tar.gz`
- `railui-1.0.0-x86_64-linux.tar.gz.sha256`

`scripts/release.sh` builds and checks the local artifacts only. It does not
tag, push, upload, or publish. The maintainer creates the tag and GitHub
release, then uploads both assets. The framework crates are not published to
crates.io in 1.0.

## Tarball layout

```text
railui-1.0.0-x86_64-linux/
  bin/
    railui                 CLI
    railui-studio          Studio builder binary
    shop                   prebuilt example binary (see caveat below)
  docs/                    all project documentation and screenshots
  share/railui/
    README.md
    crates/                railui-core, railui-data, railui-ui, railui-runtime
    templates/shop/        complete Posts example project source
  README.md
  LICENSE
  NOTICE
  THIRD_PARTY_NOTICES.md
  CHANGELOG.md
```

The framework crates are included because generated projects use a path
dependency on `crates/railui-runtime` by default. The build tools (`cargo`,
rustc, system GPUI/Vulkan development libraries) are still required to build
a project. `railui new --vendor` also copies the four framework crates into
the project so it builds without the checkout path dependency (registry crates
still come from Cargo).

## Use the extracted tarball

```bash
sha256sum -c railui-1.0.0-x86_64-linux.tar.gz.sha256
tar -xzf railui-1.0.0-x86_64-linux.tar.gz
cd railui-1.0.0-x86_64-linux

bin/railui --version
bin/railui new demo --framework-path "$PWD/share/railui"
cd demo
../bin/railui generate resource Post title:text:required:searchable published:boolean:default=false
../bin/railui dev
```

Always pass `--framework-path "$EXTRACT/share/railui"` on a machine other
than the build machine. Without it, `railui new` embeds the framework checkout
path that was compiled into the CLI when the release was built. Add `--vendor`
to copy the framework crates into the new project instead:

```bash
bin/railui new demo --framework-path "$EXTRACT/share/railui" --vendor
```

`railui studio` finds the sibling `bin/railui-studio` next to the `railui`
binary. Keep both files in `bin/`. The Cargo fallback used by a source
checkout is not available in the extracted tarball.

### Prebuilt `bin/shop` and portable layout

Current builds of `bin/shop` (from `examples/shop`) call
`run_project_default`, so project files are found at runtime from
`RAILUI_PROJECT_DIR`, the current directory, or the executable directory (each
directory search checks up to 8 ancestor levels). The bundled project source is at
`share/railui/templates/shop`; run `bin/shop` from that folder or point at it:

```bash
(cd "$EXTRACT/share/railui/templates/shop" && ../../../bin/shop)
# or:
RAILUI_PROJECT_DIR="$EXTRACT/share/railui/templates/shop" bin/shop
```

The binary still needs `schema.json`, `screens/`, `migrations/`, and
`railui.db` together in the project folder; a copied binary alone is not a
standalone app. To build an example binary installed alongside its project,
use the bundled template:

```bash
railui build --project "$EXTRACT/share/railui/templates/shop" --release
"$EXTRACT/share/railui/templates/shop/target/release/shop"
```

A tarball downloaded from the 1.0.0 GitHub release predates the runtime
project-folder resolver; rebuild `scripts/release.sh` from current source to
get a tarball whose `bin/shop` uses the runtime layout. The extracted project
files are still part of the app.

## Release verification

Verified during the 2026-12-16 close-out on the Wayland test desktop:

- `dist/railui-1.0.0-x86_64-linux.tar.gz.sha256` verified with
  `sha256sum -c` (OK); the tarball extracted cleanly.
- Extracted `bin/railui --version` printed `railui 1.0.0`.
- `bin/railui new demo --framework-path "$EXTRACT/share/railui"`,
  `generate resource`, `doctor` before migrate (exit 0 and no `railui.db`
  created), `migrate`, and `doctor` after migrate all exited 0.
- `bin/railui build --project "$EXTRACT/demo"` exited 0, and the built demo
  opened a window in the smoke script and stayed alive for 2 seconds.
- Extracted `bin/railui-studio` opened a window on the studio demo fixture.
- Extracted `bin/shop` opened a window on the build machine and stayed alive
  for 2 seconds.
- Workspace formatting, 81 tests at first close-out, warning-free
  `cargo check --workspace --all-targets`, release build, performance
  measurements, and screenshot review are recorded in
  [performance.md](performance.md), [visual-review.md](visual-review.md), and
  [ROADMAP.md](ROADMAP.md).

After the 2026-12-17 hot-reload follow-up:

- `ScreenWatcher` uses content hashes and has a same-size, same-mtime rewrite
  test (`watch::tests::detects_same_size_rewrite_with_unchanged_mtime`).
- `cargo check --workspace --all-targets` exited 0 after the watcher, codegen
  README, and doc changes.
- `cargo test --workspace` passed 86 tests, 0 failed (82 at the content-hash
  step; four new tests cover the settling window, broken-file retry path, and
  reload-banner feedback).
- A live check on the rebuilt release `examples/shop` binary confirmed a
  same-size, unchanged-mtime screen edit triggered a reload attempt and invalid
  JSON triggered a second attempt while the process stayed alive. A separate
  isolated headless Sway Wayland run measured write-to-repaint (write completion
  to first changed frame, capture-return upper bound) under 200 ms in all 100
  trials (worst 117.1 ms); see [performance.md](performance.md). That latency
  run predates the error settling delay and retry path; the later repeatable
  harness measured valid reloads under 200 ms (worst 140.24 ms across
  1280×800, 1600×1000, and 6 CPU hogs) and invalid banner show max 207.33 ms in
  3 trials including the 80 ms settle window (recovery max 54.50 ms).
- A headless Sway check on the rebuilt release `examples/shop` binary confirmed
  the settle/retry behavior: a quick two-step invalid-then-valid save showed no
  error banner, a persistent invalid file showed the red banner and retried
  about every 500 ms, and fixing the file cleared the banner. The original
  screen file was restored.
- The release tarball and checksum were rebuilt and uploaded to the v1.0.0
  release. Run `sha256sum -c` on the downloaded asset before extracting it.

After the 2026-12-17 roadmap example addition:

- `cargo test --workspace` passed 89 tests, 0 failed; three new tests cover the
  tasklist example (schema/screens, seeded roadmap search and sort, and Mark
  Done/Reopen actions).
- `railui doctor --project examples/roadmap` validated the schema and three
  screens without creating a database.
- The release `target/release/roadmap` binary opened the list and edit screens
  in an isolated headless Sway session with a 1280×720 output (first render
  91 ms and 92 ms), stayed alive, and created `examples/roadmap/railui.db`
  with 36 seeded tasks (9 done, 27 planned). Pointer clicks were not simulated.

After the 2026-12-17 post-1.0 tasklist wave (including field edit migrations,
the UI timing harness, and async custom actions):

- `cargo test --workspace` passed 121 tests, 0 failed; new tests cover runtime
  project resolution, schema mismatch/schema watcher, reload notice formatting,
  Studio shortcuts, Studio recovery/conflict cleanup, vendored scaffolds,
  `--vendor`, field edit migration generation and migration of existing rows
  (codegen 14, CLI 10), async action registration and repository access
  (runtime 30), the pending-action stale-result guard, async roadmap actions,
  and updated tasklist counts.
- `cargo check --workspace --all-targets` and `cargo fmt --all --check` exit 0.
- `railui new --vendor --framework-path <workspace>` followed by
  `CARGO_TARGET_DIR=<workspace>/target cargo check --offline` on the generated
  project exited 0, proving the vendored template builds outside the checkout.
- `python3 scripts/x11_smoke.py` passed under isolated headless Sway +
  Xwayland: release `shop` ran as a pure X11 client from a copied
  `portable-app/bin/shop` layout, found the project from the executable-dir
  ancestor, applied migrations, saved a row via XTest pointer/keyboard input,
  reloaded a live screen edit, showed the schema restart notice, and stayed
  alive.
- `python3 scripts/studio_smoke.py` passed under isolated headless Sway +
  Xwayland: Studio handled live X11 Delete, Ctrl+Z, Ctrl+Shift+Z, and Ctrl+S
  key events, wrote and cleared recovery snapshots, interrupted a dirty close
  with the unsaved prompt (Escape cancelled it), and closed cleanly after
  saving. The prompt itself was viewed in a screenshot; its buttons remain
  pointer-only.
- `python3 scripts/capture_review.py` captured runtime new/edit/error and
  Studio selected/drag/resize/conflict states at default window sizes as X11
  clients under Xwayland; see [visual-review.md](visual-review.md).
- `python3 scripts/reload_harness.py` measured release reloads at 1280×800,
  1600×1000, and with 6 CPU hogs (valid reloads all under 200 ms, worst
  140.24 ms); see [performance.md](performance.md).
- `python3 scripts/timing_harness.py --trials 5` passed in an isolated headless
  Sway + Xwayland X11 session: release `shop` keystroke-to-pixel median
  32.72 ms (n=5), save-to-visible from button release median 72.34 ms (n=5,
  saved rows verified in SQLite), and scroll-to-repaint over 125 rows (120
  seeded + 5 saved) median 42.74 ms (n=10, max 43.55 ms). These are
  capture-return upper bounds on one host; the 60 fps scroll target and 30 ms
  save target remain unproven, and the save upper bound is above 30 ms without
  proving a miss.
- `railui generate resource ... --alter` is covered by 3 codegen tests and 2
  CLI e2e tests: schema/screens round-trip, migration of existing rows, FTS5
  rebuild with old and new searchable fields, a required boolean field with a
  default, unique index add/drop, `in_list` updates with labels preserved,
  executed migrations that drop unique and searchable objects and re-add
  search, `doctor` after migration, repeat no-op, and refusals for drops,
  type/required/default changes, unique non-null defaults, missing resources,
  and table changes.
- Custom actions gained repository access through
  `ActionContext`/`ActionTask::open_repository()` and async handlers through
  `ActionRegistry::register_async`, which runs futures on GPUI's background
  executor. `railui_runtime` re-exports the data types used by action code, the
  roadmap Mark Done and Reopen actions use async handlers, and stale results
  after navigation, a newer action, or a successful screen reload are ignored.
  Tests cover sync/async registration replacement, repository access, the
  pending-action stale-result guard, and the async roadmap actions. A one-off
  live X11 smoke with a 1500 ms delay in the async Reopen handler is recorded
  below; a live click on the unmodified roadmap Reopen action changed task 36
  from `done` to `planned`.
- `railui migrate --project examples/roadmap` and `railui doctor --project
  examples/roadmap` validate the updated seed (36 tasks: 25 done, 11 planned;
  2 partial planned candidates carry progress notes).
- `scripts/cold_start_harness.py` measured fresh-process starts including
  process spawn and project load in an isolated headless Sway Wayland output
  (1240×800). Release `shop` had median 119.31 ms / max 130.06 ms warm cache
  (n=10), median 140.31 ms / max 162.54 ms with app binary/project cache
  evicted (n=10), and fresh-DB migration max 152.42 ms (n=5); release
  `roadmap` evicted runs maxed at 150.84 ms (n=5) and 142.84 ms (n=3). All 33
  measured starts were under 300 ms; `RAILUI_TRACE=1` now also logs project
  load time. Shared-library cache, OS-wide cache drop, and GPU scanout remain
  unverified.
- `scripts/search_harness.py` measured release `railui bench` on 100,000 rows,
  100 queries per run, 2 runs each: idle median 2.394 ms / max 16.569 ms; 6 CPU
  hogs median 3.298 ms / max 23.641 ms; 12 CPU hogs (all logical CPUs busy)
  median 3.374 ms / max 28.272 ms. The latest runs had no sample at or above
  50 ms; an earlier 12-hog run had 3 broad-prefix samples at or above 50 ms
  (max 53.587 ms). `railui bench` JSON now includes `terms` and
  `broad_prefix`, the search count query counts FTS matches directly without a
  base-table join, and the harness cleans up load processes on failure and
  SIGTERM/SIGINT. See [performance.md](performance.md).

After the 2026-12-17 search ranking and CJK wave:

- `cargo test --workspace` passed 129 tests, 0 failed; this includes the 3
  core tests merged from the CI wave (example project load, atomic writes,
  loader errors) and new tests for weighted BM25 ordering, explicit sort
  override, CJK trigram substring search, one- and two-character fallback,
  quoted CJK input, legacy databases without the trigram table, update/delete
  trigger sync for both indexes, generated migrations, weight validation,
  `--alter` weight preservation, and CLI `:weight=<n>` parsing.
- `cargo fmt --all --check` and `cargo check --workspace --all-targets` exit 0.
- `cargo build --release --workspace --bins --examples` exit 0.
- `railui migrate --project examples/roadmap` and `railui doctor --project
  examples/roadmap` validate the refreshed seed (36 tasks: 25 done, 11 planned).
- The search benchmark rerun on the current release measured idle median
  4.099 ms / max 48.974 ms; 6 CPU hogs median 3.800 ms / max 38.826 ms; 12 CPU
  hogs median 3.506 ms / max 38.461 ms (100,000 rows, 100 queries per run, 2
  runs each; all 600 samples under 50 ms). It covers the normal Latin benchmark
  path only; CJK fallback scan and trigram write cost remain unmeasured. See
  [performance.md](performance.md).

Slow async action smoke: a temporary copy of `examples/roadmap` with a 1500 ms
sleep in the async Reopen handler ran as an X11 client under isolated headless
Sway + Xwayland. After the Reopen click, the database row was still `done`.
Clicking Back during the sleep painted the list screen (diff 797,478 bytes)
while the row was still `done`. The row changed to `planned` after the sleep.
The list screen did not change after the ignored stale `Refresh` result (frame
diff 0 bytes) and the app stayed alive. The temporary copy and logs were
removed.

Running `scripts/release.sh` does not publish, tag, or upload anything.
Publication happens through the GitHub release described above. These checks
also do not prove a native Xorg desktop session, IME/screen-reader
accessibility, OS-wide disk-cold startup or GPU scanout, scroll frame pacing,
the 30 ms save target (timing harness values are capture-return upper bounds
on one host and do not prove the target is met or missed), or every
interactive UI path; see [limitations.md](limitations.md).
