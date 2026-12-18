# Changelog

All notable changes to railui are documented here. The project follows a
simple `MAJOR.MINOR.PATCH` scheme during its early life.

## Unreleased — Studio screens and schema editing (2026-12-18)

Completed 19 of the 27 post-1.0 roadmap candidates and made partial progress
on 2 more; the tasklist seed now has 28 done and 8 planned tasks. Workspace
tests: 170 passed, 0 failed.

### Added and changed

- **Studio screens and schema editing:** Studio now has **New**, **Rename**,
  and **Delete** screen actions. New lists missing default screens
  (`<table>.list`, `.new`, `.edit`) for loaded resources and writes the chosen
  one through `railui_codegen::render_default_screens`, then opens it. Rename
  edits the screen title and marks the screen dirty for Save. Delete confirms,
  removes the screen file and its recovery snapshot, and opens the next
  remaining screen; it refuses dirty screens, changed-on-disk files
  (`ExternalChange`), and deleting the last screen (`LastScreen`).
  The new **Schema** panel lists resources and fields and provides **+
  Resource** (name, optional table, first field, type), **+ Field** (name,
  optional default, type, Required/Unique/Searchable/In list flags), and
  **Rename table** dialogs. Resource and field dialogs call
  `railui_codegen::generate_resource` or `alter_resource`, so `schema.json`,
  migrations, generated models, and default screens for new resources stay
  consistent. **Rename table** calls new
  `railui_codegen::rename_resource_table`: it rewrites the resource's screen
  ids and files from `<old_table>.<kind>` to `<new_table>.<kind>`, updates
  `schema.json`, writes a `NNNN_rename_<old_table>.sql` migration that drops
  old generated triggers/FTS/indexes, renames the SQLite table with
  `ALTER TABLE`, and recreates those objects under the new name, then
  regenerates models. Existing rows and search data are preserved after
  migration, and the open screen moves to its new id when needed. Studio
  checks that `schema.json` has not changed on disk (`SchemaChanged`), requires
  a clean current screen, and re-reads schema and screen entries from disk if a
  codegen write fails partway through so state is not stale. Default parsing,
  flag rules, and field type cycling moved to GPUI-free `FieldDraft` helpers
  with tests. Migrations are not applied: run `railui migrate` and restart the
  app. Limits: schema panel edits are additive except table rename (no
  resource/field delete, field type/required/default changes, relation
  metadata, soft delete, or search-weight editing), screen ids cannot be added
  beyond the three defaults or renamed independently. The new dialogs and
  refreshed Studio states were captured in a live window and reviewed on
  2026-12-18 (see `docs/visual-review.md`). `railui-studio` now depends on
  `railui-codegen`. Expanded `crates/railui-studio/tests/workspace.rs` to 7
  state integration tests: screen create/switch/guards, title rename/delete/
  guards, resource creation with migrations/screens/models, additive field
  edits with validation/schema-change guards, `FieldDraft` default parsing and
  type cycling, table rename with screen moves, guards, migration SQL, row and
  FTS preservation and old-recovery cleanup, plus partial-failure state resync.
  Captured and reviewed fresh native screenshots: default-size runtime list,
  Studio with the Schema panel, New resource, Add field, Rename table, and New
  screen dialogs (`docs/screenshots/`, `docs/visual-review.md`).
  Docs: updated `docs/studio.md`, `docs/architecture.md`, `docs/limitations.md`,
  `docs/cli.md`, `docs/quickstart.md`, `README.md`, `docs/ROADMAP.md`,
  `docs/tasklist.md`, `examples/roadmap/README.md`, and the tasklist seed.

- **Website, live demo, and screenshots:** added `website/` with the project
  page, a browser simulation of the runtime and Studio (`demo.html`), the
  how-and-why page, and the field-notes blog; published to Freebuff Sites at
  <https://railui-z11tqg.freebuff.site/> (site ID and routes recorded in
  `docs/website.md`) and mirrored in the GitHub Pages site. Refreshed
  `docs/screenshots/` with default-size runtime list and Studio schema-dialog
  captures, and recorded the review in `docs/visual-review.md`.

### Still planned

The tasklist keeps 8 candidates planned: Watcher hardening (other
compositors), Reload latency checks (slower machines), IME/clipboard/focus/
date-picker checks, Rust action hot swap, idle memory below 100 MB,
multi-select and guides, more node kinds, and multiple windows/tabs. Studio
screen/schema dialogs have headless state tests and live screenshot captures
(`docs/visual-review.md`). Native runtime soft-delete/trash and relation-cell
chrome were not captured in a live window. Other unverified limits listed in
earlier entries remain.

## Unreleased — soft delete and trash (2026-12-18)

Completed 18 of the 27 post-1.0 roadmap candidates and made partial progress
on 2 more; the tasklist seed now has 27 done and 9 planned tasks. Workspace
tests: 163 passed, 0 failed.

### Added and changed

- **Soft delete, trash, and audit timestamps:** resources now accept
  `soft_delete: true` in `schema.json` (default `false`, omitted when false)
  and `railui generate resource ... --soft-delete`. `deleted_at` and
  `restored_at` are reserved system field names for every resource and are
  read-only on writes. Generated migrations add nullable `deleted_at TEXT`
  and `restored_at TEXT` columns; every unique index on a soft-delete resource
  is partial with `WHERE "deleted_at" IS NULL`; generated Rust models include
  `Option<String>` fields. `--alter --soft-delete` adds the columns and drops
  and recreates existing unique indexes as partial; omitting `--soft-delete` on
  alter preserves an existing setting, and the generator does not disable it.
  Repository active `list`, `count`, `get`, search, and FTS paths filter out
  trashed rows; new `list_trashed`, `get_any`, `restore`, and `purge` methods
  handle trash. `delete` soft-deletes active rows in one transaction (with the
  existing reference guard), `update` on a trashed row returns
  `RecordInTrash`, `restore` clears `deleted_at`, records `restored_at`, and
  checks active unique conflicts, and references to trashed targets fail with
  `MissingReference`. Non-soft resources reject `list_trashed`/`restore` with
  `SoftDeleteNotEnabled`. Runtime list screens for soft-delete resources show
  a `Trash` / `Back to records` toggle, a `— Trash` title, and `Trash is empty`;
  trashed edit screens show a banner, a `Restore` button, block Save, and send
  Delete through a second-click permanent purge after Delete on an active row
  shows `Moved to trash`. Limits: no audit log beyond the four timestamps, no
  retention or empty-trash bulk action, no cascades, no live visual check, and
  no large-table benchmark. Added 17 tests (5 data, 2 codegen, 1 CLI, 8
  runtime, 1 core). Docs: new `docs/soft-delete.md`; updated `README.md`,
  `docs/schema-format.md`, `docs/cli.md`, `docs/quickstart.md`,
  `docs/architecture.md`, `docs/limitations.md`, `docs/relations.md`,
  `docs/ROADMAP.md`, `docs/tasklist.md`, `docs/hot-reload.md`,
  `examples/roadmap/README.md`, and the tasklist seed.

### Still planned

The tasklist keeps 9 candidates planned: Watcher hardening (other
compositors), Reload latency checks (slower machines), IME/clipboard/focus/
date-picker checks, Rust action hot swap, idle memory below 100 MB, Studio
screen/schema editing, multi-select and guides, more node kinds, and multiple
windows/tabs. Soft delete has automated tests but was not visually checked in a
live desktop window and its query/restore cost on large tables was not
benchmarked. Other unverified limits listed in the 2026-12-17 entry remain.

## Unreleased — relations and joins (2026-12-18)

Completed 17 of the 27 post-1.0 roadmap candidates and made partial progress
on 2 more; the tasklist seed now has 26 done and 10 planned tasks. Workspace
tests: 146 passed, 0 failed.

### Added and changed

- **Relations, foreign keys, and joined display fields:** integer fields now
  accept `references` (target resource name) and optional `display_field` in
  `schema.json`, plus `:references=<Resource>` and `:display=<field>` in
  `railui generate resource`. The default display is the target's first
  `text`/`long_text` field; explicit display fields must be text-like; targets
  must exist, and self-references are allowed. Validation reports
  `RAILUI_FIELD_REFERENCES`. Generated create migrations emit SQLite
  `REFERENCES <target_table>("id")` constraints and `railui_ix_<table>_<field>`
  indexes. `--alter` adds relation fields only when they are optional without
  a default (`RAILUI_ALTER_RELATION_ADD`), refuses changing `references` on an
  existing field (`RAILUI_ALTER_UNSUPPORTED_FIELD`), preserves existing
  relation metadata when modifiers are omitted (including a display-only spec
  with `:display=` and no `:references=`), and treats a `display_field` change
  as schema-only. Insert/update validate target ids inside the transaction and
  return a validation field error with code `MissingReference`; delete checks
  references and deletes in one transaction and refuses referenced rows with
  `ReferenceInUse` (self-references exclude the row being deleted). Reads
  include a derived `railui_display_<field>` value from a correlated subquery
  in list, search, paging, sort, get, insert, and update results. Runtime list
  cells show the joined display with `#<id>` and `—` fallbacks; forms still
  edit the numeric id as text. Relations are single-valued many-to-one only,
  with no cascades, picker, relation filter, or relation search indexing. Added
  17 tests (5 data, 4 codegen, 4 CLI, 3 runtime, 1 core). Docs: new
  `docs/relations.md`;
  updated `README.md`, `docs/schema-format.md`, `docs/cli.md`,
  `docs/quickstart.md`, `docs/architecture.md`, `docs/limitations.md`,
  `docs/ROADMAP.md`, `docs/tasklist.md`, `examples/roadmap/README.md`, and
  the tasklist seed.

### Still planned

The tasklist keeps 10 candidates planned: Watcher hardening (other
compositors), Reload latency checks (slower machines), IME/clipboard/focus/
date-picker checks, Rust action hot swap, idle memory below 100 MB, soft
delete and audit, Studio screen/schema editing, multi-select and guides, more
node kinds, and multiple windows/tabs. Relations have automated tests but
were not visually checked in a live desktop window and their join/delete cost
on large tables was not benchmarked. Other unverified limits listed in the
2026-12-17 entry remain.

## Unreleased — post-1.0 tasklist wave (2026-12-17)

Completed 16 of the 27 post-1.0 roadmap candidates and made partial progress
on 2 more; the tasklist seed now has 25 done and 11 planned tasks. Workspace
tests: 129 passed, 0 failed.

### Added and changed

- **Search ranking controls and CJK-aware tokenization:** searchable fields
  now accept `search_weight` in `schema.json` (default `1.0`, finite and
  greater than `0`; omitted from serialized defaults) and `:weight=<n>` in
  `railui generate resource`. With search active and no explicit column sort,
  queries order by weighted `bm25("railui_fts_<table>", weight...) ASC, id
  DESC`; explicit column sorts still override relevance. Generated migrations
  now create a second FTS5 `trigram remove_diacritics 2` table and update
  triggers for CJK substring search of 3+ characters alongside the existing
  `unicode61` table. One- and two-character CJK terms, and databases created
  before the trigram table existed, use a bound-parameter `instr(lower(...))`
  substring scan over searchable columns with coarse weighted match scoring;
  old databases keep working without a forced migration. Quoted CJK input and
  punctuation-only input keep safe handling. `--alter` preserves an existing
  non-default `search_weight` when `weight=` is omitted, and an explicit
  `:weight=1` resets it; changing only a weight updates `schema.json` without a
  migration, and removing `:searchable` resets the weight. Added tests for
  weighted BM25 order, sort override, weighted scan fallback with paging, CJK
  trigram and short-term fallback (including Extension G/H characters), legacy
  databases, FTS trigger sync on update and delete, generated dual-index
  migrations, validation, CLI weight parsing, and explicit weight reset. A
  current-release `scripts/search_harness.py` rerun (100,000 rows, 100 queries
  per run, 2 runs per load level) measured idle median 4.099 ms /
  max 48.974 ms; 6 CPU hogs median 3.800 ms / max 38.826 ms; 12 CPU hogs
  median 3.506 ms / max 38.461 ms, all under 50 ms. The benchmark covers the
  normal Latin path only; CJK fallback scan latency and trigram write cost are
  unmeasured. Docs: new `docs/search.md` (how and why), plus updates to
  `README.md`, `docs/schema-format.md`, `docs/cli.md`, `docs/architecture.md`,
  `docs/limitations.md`, the roadmap/tasklist examples, the website, and this
  changelog.
- **Async custom actions and repository access:** `ActionContext::open_repository()`
  and the new owned `ActionTask::open_repository()` open a separate connection
  to `<project>/railui.db` with the loaded schema (no migrations).
  `railui_runtime` re-exports `Repository`, `Record`, `ListQuery`, `ListResult`,
  `Page`, `Sort`, `SortDir`, and data error types for action code.
  `ActionRegistry::register_async` runs handler futures on GPUI's background
  executor, shows `Running <action>...`, applies outcomes on the UI thread, and
  ignores stale results after navigation, a newer action, or a successful
  screen reload. `ActionTask::context()` lets async handlers reuse sync
  helpers. An async `Refresh` outcome reloads the current form and discards
  unsaved edits. The roadmap Mark Done and Reopen actions now use
  `register_async` and `open_repository()`. Added 4 runtime action tests for
  async handler registration and repository access, replacement of sync/async
  registrations, and the pending-action stale-result guard, plus updated
  roadmap action tests. A one-off live X11 smoke with a 1500 ms delayed Reopen
  handler confirmed Back navigation painted during the sleep, the database
  updated after the sleep, and the stale result did not repaint the list. Docs
  updated in `docs/actions.md`, `docs/quickstart.md`, `docs/architecture.md`,
  `docs/limitations.md`, and `README.md`. Sync actions still run on the UI
  thread; async work is not cancelled and has no progress bar or cancel button.
- **Field edit migrations:** `railui generate resource <Name> <field>... --alter`
  updates an existing resource with new fields and `in_list`/`unique`/
  `searchable` changes; existing labels and screens are preserved. It writes
  `migrations/NNNN_alter_<table>.sql` with `ALTER TABLE ADD COLUMN`,
  unique-index changes, and FTS5 rebuild/drop when the searchable field set
  changes. New required fields need a `:default=...` value. New unique fields
  cannot use a non-null default on an existing table because every existing
  row would get the same value; make them optional without a default and fill
  unique values first. Adding a unique index to an existing field requires
  distinct existing values, or the migration fails at the SQLite index.
  Dropping fields, changing type/required/default, or changing the table are
  refused with hand-written migration guidance (`RAILUI_ALTER_DROP_FIELD`,
  `RAILUI_ALTER_UNSUPPORTED_FIELD`, `RAILUI_ALTER_REQUIRED_DEFAULT`,
  `RAILUI_ALTER_UNIQUE_DEFAULT`, `RAILUI_TABLE_IMMUTABLE`). Repeating the same
  alter is a no-op. A duplicate create error now points to `--alter`. Added 3
  codegen tests and 2 CLI e2e tests covering additive fields and a required
  boolean default, existing-row migration and search on old/new fields,
  `doctor`, repeat no-op, refusals, and executed migrations that drop a unique
  index, remove/rebuild searchable fields, drop all FTS objects, and re-add
  search. Docs updated in `docs/cli.md`, `docs/quickstart.md`, and
  `docs/schema-format.md`.
- **UI timing harness:** `scripts/timing_harness.py` runs release `shop` as an
  X11 client inside isolated headless Sway + Xwayland with XTest input and
  `grim` pixel polling. It is validated for the `examples/shop` fixture layout.
  It measures keystroke-to-pixel (n=5 median 32.72 ms, max 32.78 ms),
  save-to-visible from button release (n=5 median 72.34 ms, max 73.39 ms, with
  SQLite row checks), and scroll-to-repaint over 125 rows (120 seeded + 5
  saved; n=10 median 42.74 ms, p95 43.32 ms, max 43.55 ms). These are
  capture-return upper bounds on one host; the 60 fps scroll target and 30 ms
  save target remain unproven (the save upper bound is above 30 ms but
  includes capture transfer and does not prove a miss). Results and limits are
  recorded in `docs/performance.md`.
- **Cold-start harness and trace:** `RAILUI_TRACE=1` now prints
  `railui: project load took N ms` before the existing first-render line.
  `scripts/cold_start_harness.py` launches a fresh release process per trial
  in an isolated headless Sway Wayland output, records time before spawn
  through the first-render log line, splits out project load and UI first
  render, supports fresh-DB migration trials, and can evict the app binary and
  copied project files via `posix_fadvise(POSIX_FADV_DONTNEED)`. Release `shop`
  measured median 119.31 ms / max 130.06 ms warm cache (n=10) and median
  140.31 ms / max 162.54 ms with app/project cache evicted (n=10); 5 fresh-DB
  trials maxed at 152.42 ms; release `roadmap` evicted runs maxed at 150.84 ms
  (n=5 migrated DB) and 142.84 ms (n=3 fresh DB). All 33 measured starts were
  under the 300 ms target, so no startup-path reduction was needed.
  Shared-library cache, OS-wide cache drop, and GPU scanout remain unverified;
  results are in `docs/performance.md`.
- **Search tail-spike investigation and count query:** `railui bench` JSON now
  includes each query's `terms` and `broad_prefix` flags, and
  `scripts/search_harness.py` runs release `railui bench` with optional CPU
  hogs and reports prefix breadth from those flags. On 100,000 rows, 100
  queries per run, 2 runs each: idle median 2.394 ms / p95 15.669 ms / max
  16.569 ms; 6 CPU hogs median 3.298 ms / p95 16.929 ms / max 23.641 ms; 12
  CPU hogs (all logical CPUs busy) median 3.374 ms / p95 23.122 ms / max 28.272
  ms. The latest runs had no sample at or above 50 ms; an earlier 12-hog run
  had 3 broad-prefix samples at or above 50 ms (max 53.587 ms). Deterministic
  spikes are single-digit prefix terms `topic1`..`topic9` that match about 11
  times more rows. The search count query now counts matching FTS rows directly
  without joining the base table. The harness stops load processes on failure
  and SIGTERM/SIGINT. The earlier 116.081 ms outlier did not reproduce under
  idle or 6-hog load; real desktop sessions and other hardware remain
  unverified.
- **Runtime project resolution and portable binaries:** generated and example
  `main.rs` call `railui_runtime::run_project_default(registry)`. The runtime
  resolves the project folder from `RAILUI_PROJECT_DIR`, the current directory
  and the executable directory, each searched through up to 8 ancestor levels.
  The old
  explicit `run_project(dir, registry)` entry point remains. Verified by
  running release `shop` from a copied `portable-app/bin/shop` layout and by
  runtime resolver tests.
- **Self-contained template:** `railui new --vendor` (codegen
  `NewProjectOptions.self_contained`) copies `railui-core`, `railui-data`,
  `railui-ui`, and `railui-runtime` into `vendor/railui/crates` and writes a
  relative runtime path in `Cargo.toml`. A generated vendored project passed
  `cargo check --offline`.
- **Schema safety:** startup now verifies each schema resource's table and
  expected columns in `railui.db` and exits with a `schema/database mismatch:`
  message plus `railui migrate` guidance. The watcher detects `schema.json`
  content changes and shows a persistent restart notice; it never reloads the
  schema or applies migrations. Added `SchemaWatcher` and resolver/schema tests.
- **Reload feedback and harness (partial; Watcher hardening stays planned):**
  success notice is now `Screens reloaded in N ms`; `scripts/reload_harness.py`
  measures write-to-repaint across output sizes and CPU load (1280×800,
  1600×1000, and 6 CPU hogs; valid reload worst 140.24 ms in 35 valid/same-size
  trials, all under 200 ms; invalid banner show max 207.33 ms over 3 trials
  including the 80 ms settle window). Other compositors remain unverified, so
  the tasklist keeps this candidate planned with a partial-progress note.
- **Studio keyboard shortcuts:** `Ctrl+S` save (also while an input is
  focused), `Ctrl+Z` undo, `Ctrl+Shift+Z`/`Ctrl+Y` redo, Delete/Backspace
  delete selected node, Escape cancels drag or clears selection; shortcuts
  other than save are ignored while a text input is focused. Added pure
  `resolve_shortcut` tests and `scripts/studio_smoke.py`, a live X11 key-input
  and dirty-close-prompt smoke under Xwayland.
- **Studio unsaved-edit recovery and close prompt:** dirty screens write
  automatic snapshots under `.railui/recovery/`; `StudioState::open` and
  `switch_screen` restore valid snapshots as unsaved edits (or conflicts when
  the disk file changed); save/overwrite/discard/reload/switch clear them.
  Attempting to close a dirty window shows Save & Close / Discard & Close /
  Cancel (Escape cancels). Added 7 recovery tests; `scripts/studio_smoke.py`
  checks the live recovery snapshot, Escape cancel, and clean close.
- **X11 and screenshots:** `scripts/x11_smoke.py` runs release `shop` as a pure
  X11 client under isolated Sway + Xwayland and verifies executable-dir
  project discovery, migrations, XTest pointer/keyboard save, live reload, and
  the schema change notice. `scripts/capture_review.py` and seven new
  default-size screenshots cover runtime new/edit/error and Studio
  selected/drag/resize/conflict states (X11 clients under Xwayland);
  `scripts/studio_smoke.py` adds the live key-input/close-prompt smoke and
  `studio-close-prompt-1400x900.png`. A review
  finding that per-field validation messages were clipped was fixed by showing
  them in the field label row. Added `docs/accessibility.md`,
  `docs/platform-support.md`, `docs/dev-loop.md`, `docs/visual-review.md`
  section, and `x11-session-1240x800.png`.
- **Dev loop:** `railui dev` prints clear live-reload vs restart messages;
  `docs/dev-loop.md` evaluates fast linkers and records measured rebuild times.
- Docs and tasklist updated across `README.md`, `docs/cli.md`,
  `docs/quickstart.md`, `docs/studio.md`, `docs/hot-reload.md`,
  `docs/limitations.md`, `docs/ROADMAP.md`, `docs/tasklist.md`,
  `examples/roadmap/README.md`, and refreshed tasklist seed statuses/details.

### Still planned

The tasklist keeps 11 candidates planned: Watcher hardening (other
compositors), Reload latency checks (slower machines), IME/clipboard/focus/
date-picker checks, Rust action hot swap, idle memory below 100 MB, relations,
soft delete and audit, Studio screen/schema editing, multi-select and guides,
more node kinds, and multiple windows/tabs. Cold start measured under 300 ms in spawn-to-first-render runs,
including evicted app/project file cache; OS-wide cache drop, GPU scanout,
native Xorg desktops, real IME/screen-reader testing, other compositors,
slower machines, large screen definitions, scroll frame pacing, and the 30 ms
save target remain unverified. Async actions have no cancel or progress UI,
background work keeps running if superseded, and an async `Refresh` discards
unsaved form edits.

## 1.0.0 — 2026-12-16

First release. Linux/Wayland native desktop framework for single-user CRUD
apps, built with Rust and GPUI 0.3.0.

### Added

- `railui-core`: schema and resource model, validation, screen document and
  node types, 24×32 grid geometry, clamping and move/resize rules, JSON file
  loaders, and atomic writes.
- `railui-data`: bundled SQLite storage, checksummed SQL migrations, CRUD,
  field validation, unique checks, FTS5 search with triggers, sorting, paging,
  and a 100,000-row benchmark.
- `railui-codegen`: project scaffolding, resource generator, default list/new/
  edit screens, migration DDL, and typed Rust models.
- `railui-ui`: pinned GPUI wrapper, dark theme, grid-to-pixel math, buttons,
  banners, gpui-component text inputs, and a static preview renderer.
- `railui-runtime`: native app shell with sidebar, search/sort/paged list
  table, create/edit forms, built-in and custom Rust actions, error banners,
  and live `screens/*.json` reload with error fallback.
- `railui-studio`: separate freeform screen builder with palette, draggable
  grid-snapped nodes, resize handles, layers, inspector, undo/redo, atomic save,
  and external-change conflict handling.
- `railui-cli`: `new`, `generate resource`, `generate`, `dev`, `studio`,
  `migrate`, `build`, `doctor`, and `bench`, with documented exit codes.
- `examples/shop`: generated Posts example project in the workspace.
- Documentation set: README, quickstart, CLI/schema/screen/studio/actions/
  architecture/limitations/licensing guides, canonical roadmap, performance
  and visual-review reports, and release instructions.
- Release tooling: `scripts/smoke_ui.sh`, `scripts/gen_third_party_notices.py`,
  and `scripts/release.sh`; release tarball layout with framework crates,
  template project, docs, notices, and SHA-256 checksum.

### Changed and fixed during close-out

- Studio documentation now describes the actual button-driven interaction;
  keyboard shortcuts are documented as not present in 1.0.
- `docs/cli.md` now shows the real positional Studio fallback invocation, and
  `docs/schema-format.md` shows the correct `field:type:default=<json>` syntax
  and current generated-model header.
- `railui doctor` is now read-only: it does not create `railui.db` or apply
  migrations, reports pending migrations as a failure, and tells the user to
  run `railui migrate`.
- Studio refreshes the inspector after a clean external screen reload instead
  of dropping the inspector controls.
- Shared button sizing is more compact so runtime form buttons and Studio
  toolbar buttons keep full labels at narrow tiled window widths; Studio
  top-bar titles and status paths truncate with ellipsis.
- Added a runtime CRUD state-flow test covering list, new/edit forms,
  validation, save, delete, custom actions, and valid/invalid screen reload.
- Removed unused `thiserror` from `railui-codegen`, unused CLI scaffolding,
  and unused Studio drag-preview fields; `cargo check --workspace
  --all-targets` is warning-free.
- Generated Rust models include `#[allow(dead_code)]` so generated projects
  build without unused-struct warnings.

### Follow-up, 2026-12-17

- `ScreenWatcher` now fingerprints `screens/*.json` by 64-bit FNV-1a content
  hash instead of modification time and length, so same-size rewrites with an
  unchanged modification time are detected. Added
  `watch::tests::detects_same_size_rewrite_with_unchanged_mtime`; the workspace
  suite grew to 82 tests, 0 failed.
- `RAILUI_TRACE=1` now also prints `railui: screen reload attempt took N ms`
  for each detected change. This measures the reload work, not write-to-repaint
  latency.
- Screen reload now has an 80 ms error-settling window and a safe retry path for
  broken screen files. Valid reloads still apply immediately. A failed load keeps
  the old screens and defers the error banner for the settling window, so a
  quick two-step editor save can finish without flashing an error. If the files
  stay invalid, the banner shows and the runtime retries about every 500 ms and
  on content changes while keeping the last good screens active; timed retry
  failures keep the reload error separate so they do not erase form, save, or
  action messages. Retries only read and validate screens, never run schema
  changes, migrations, or actions. Added
  `watch::tests::reload_flow_settles_resets_and_retries`,
  `watch::tests::two_step_editor_write_settles_without_showing_error`,
  `watch::tests::broken_screen_shows_error_after_settle_and_recovers_on_retry`,
  and `app::tests::reload_failure_actions_preserve_user_feedback`; the workspace
  suite is now 86 tests, 0 failed. A headless Sway check of the
  rebuilt release `examples/shop` binary confirmed the banner stays hidden for
  a quick two-step save, appears for a persistent error with retries about
  500 ms apart, and clears when fixed. Updated
  [docs/hot-reload.md](docs/hot-reload.md),
  [docs/limitations.md](docs/limitations.md),
  [docs/architecture.md](docs/architecture.md),
  [docs/ROADMAP.md](docs/ROADMAP.md), and
  [docs/performance.md](docs/performance.md).
- Measured real write-to-repaint screen reload (write completion to first
  changed frame, capture-return upper bound) on 2026-12-17 in an isolated
  headless Sway Wayland session: all 100 trials under 200 ms; 50 valid reloads
  had median 68.2 ms and max 117.1 ms. That run predates the error settling and
  retry path; valid reloads still take the same path, but invalid-file timing
  was not re-measured. Results and limits are in
  [docs/performance.md](docs/performance.md).
- Added [docs/hot-reload.md](docs/hot-reload.md): 1.0 behavior, limits,
  Iron-informed design notes, and a dedicated roadmap category.
- Upgraded the generated project README template and
  [examples/shop/README.md](examples/shop/README.md) with run commands, project
  files, live reload behavior, and framework links.
- Added `examples/roadmap`, a native tasklist/roadmap example UI built with
  railui. It has a `Task` resource (title, phase, status, priority, details),
  custom screens, `tasks.mark_done` and `tasks.reopen` custom actions, and
  migrations seeded with 36 tasks from `docs/ROADMAP.md` (9 shipped 1.0
  milestones and 27 post-1.0 candidates across seven phases). Added
  [docs/tasklist.md](docs/tasklist.md),
  [examples/roadmap/README.md](examples/roadmap/README.md), and three
  integration tests covering schema/screens, seed search/sort, and the
  actions; the workspace suite is now 89 tests, 0 failed. Updated
  [README.md](README.md), [docs/ROADMAP.md](docs/ROADMAP.md),
  [docs/architecture.md](docs/architecture.md),
  [docs/hot-reload.md](docs/hot-reload.md), and
  [docs/performance.md](docs/performance.md).
- Published the source repository at <https://github.com/Bindles/railui> and the
  1.0.0 GitHub release with the Linux tarball and checksum. Crates are not
  published to crates.io.
- Added GitHub Actions CI (`.github/workflows/ci.yml`) running formatting, an
  all-targets check, and the workspace tests on Linux. Added core
  tests for the shipped `examples/shop` project, atomic writes, and loader
  error paths; the workspace suite is now 85 tests.

### Known limitations at the 1.0.0 tag

See [docs/limitations.md](docs/limitations.md) for the current list and
[docs/performance.md](docs/performance.md). In short: Linux only, Wayland
tested and X11 untested; no relations, auth, multi-user, sync, or crates.io
publishing; generated apps keep a path dependency on the framework source
tree and keep project files at the build-time `CARGO_MANIFEST_DIR`; Studio has
no keyboard shortcuts; accessibility and IME behavior are unverified; idle
memory (~187 MB RSS; PSS varied ~98–112 MB across runs) misses the 100 MB
target on RSS and is borderline on PSS; scroll frame rate and full UI save
latency are not measured. Screen reload met its 200 ms target in one headless
Wayland setup (worst 117.1 ms) but was not measured on other hardware or
compositors.
