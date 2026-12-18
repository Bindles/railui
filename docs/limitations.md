# Limitations in railui 1.0

This page lists what railui 1.0 does not do, what is untested, and where the
release has sharp edges. Check this list before you rely on railui for real
data.

## Platform and UI

- **Linux only.** There are no macOS or Windows builds in 1.0.
- **Wayland is the primary tested session.** X11 is enabled and passes an
  isolated Xwayland smoke (`scripts/x11_smoke.py`: release app as a pure X11
  client with pointer/keyboard input, live reload, and the schema notice) plus
  Studio X11 pointer selection/drag/resize/conflict captures. A full native
  Xorg/X11 desktop session is still unverified; use Wayland if you can.
- **GPUI is pre-1.0.** railui pins `gpui =0.3.0`, `gpui_platform =0.3.0`, and
  `gpui-component =1.0.0`. GPUI API changes between versions are isolated in
  `railui-ui`, but updating GPUI is a deliberate change, not automatic.
- **No webview or browser mode.** railui is a native desktop app only.
- **Accessibility audit recorded; keyboard-only workflow incomplete.** See
  [accessibility.md](accessibility.md). Runtime navigation, buttons, rows, and
  toggles are still pointer-only; Studio shortcuts cover only Save, Undo/Redo,
  Delete, and Escape; and no screen-reader/AT-SPI path is verified.
- **Input method and non-Latin typing are not verified.** Text input comes
  from gpui-component, but typing with IMEs (for example Chinese or Japanese
  input methods), clipboard behavior, and focus traversal were not manually
  verified on this release.
- **Visual quality needs a human check.** Building and launching the app does
  not prove that layout, contrast, fonts, or clipping look right. If no one
  reviewed screenshots of your app, treat the visuals as unverified.
- **No date picker.** `datetime` fields are text inputs. Enter RFC 3339
  timestamps such as `2026-12-16T10:30:00Z`.
- **Very narrow windows.** The 24-column grid scales with window width. At
  very small widths, button labels use compact text and Studio top-bar titles
  and status paths truncate with ellipsis. Default window sizes are 1240×800
  for the runtime and 1400×900 for Studio.

## App model and data

- **Single user, local SQLite.** There is no server, login, user account,
  role, permission, token, sync, or multi-user conflict handling. Data lives
  in `<project>/railui.db` on one machine and is protected only by OS file
  permissions.
- **Relations are single-valued many-to-one only.** An `integer` field can
  reference another resource's `id`; the target must exist and must have a
  `text`/`long_text` display field (first text-like field by default, or an
  explicit `display_field`). Generated migrations add SQLite `REFERENCES`
  constraints and indexes; inserts/updates reject missing targets
  (`MissingReference`), and deleting a referenced row is refused
  (`ReferenceInUse`). There are no many-to-many relations, embedded records,
  cascades or `SET NULL`, relation pickers/dropdowns, relation filters, or
  joined-display search indexing. Changing `references` on an existing field
  needs a hand-written table rebuild; new relation fields added with `--alter`
  must be optional without a default. See [relations.md](relations.md).
- **No auth or public deployment mode.**
- **One screen per resource kind.** A resource has one `list`, one `new`, and
  one `edit` screen. Extra custom screens are not supported in 1.0.
- **Field edits are generated only for additive changes.**
  `railui generate resource ... --alter` updates an existing resource: it adds
  fields, adds or drops unique indexes, enables soft delete with
  `--soft-delete` (adding the trash columns and rebuilding unique indexes as
  partial), rebuilds or drops FTS5 search, and updates `in_list` in
  `schema.json`. Existing labels and screens are preserved, and existing
  screens are not edited. New required fields need a default; new unique fields
  cannot have a non-null default; making an existing field unique requires
  distinct stored values or the migration fails. Removing a field or changing
  its `type`, `required`, `default`, or `references` is refused, as is changing
  the table; those changes need a hand-written table-rebuild migration and
  screen edits. The generator enables soft delete but does not disable it.
- **No down migrations.** Applied migrations are immutable; make a new
  migration to correct a mistake.
- **Soft delete is opt-in and has no audit log or retention.** Resources with
  `soft_delete: true` keep deleted rows in the table with `deleted_at` and
  `restored_at` timestamps; Delete moves active rows to trash, Restore brings
  them back, and a second Delete on a trashed row purges permanently. There is
  no audit log of who changed what, no old-value history, no retention policy
  or automatic purge, no empty-trash bulk action, no cascade to referencing
  rows, and no benchmark for trash queries or large trash histories. Unique
  indexes must be partial (`WHERE "deleted_at" IS NULL`), as generated
  migrations create them; a hand-written migration must do the same. Resources
  without soft delete still hard-delete immediately (the form requires two
  clicks on Delete to reduce accidents). See [soft-delete.md](soft-delete.md).
- **Search limits.** Normal text search uses FTS5 `unicode61` with quoted
  prefix terms, and quoted input is a phrase. Searchable fields accept a
  positive `search_weight` (default `1.0`); with search active and no explicit
  column sort, results use weighted BM25 then `id DESC`. New generated
  migrations add an FTS5 `trigram` index for CJK substring search at three or
  more characters. One- and two-character CJK terms, and databases created
  before the trigram index existed, use a bound-parameter substring scan over
  searchable columns; that scan has coarse field-weight scoring and costs more
  on large tables. Punctuation-only queries return no results. There is no
  fuzzy matching, stemming, synonyms, or per-query weight override. See
  [search.md](search.md).
- **Paging and sort cost.** Lists are paged. Default sort is by id; with a
  search and no explicit sort, FTS rank is used. Sorting by an unindexed field
  over a large table can be slower than sorting by id or an indexed field.
- **Timestamps** are UTC ISO-8601 text with millisecond precision. The UI does
  not convert them to local time zones.

## Generated projects and building

- **Generated apps need the framework source tree by default.** `railui new`
  writes a path dependency on `crates/railui-runtime` inside your railui
  checkout unless you pass `--vendor`, which copies the four framework crates
  into `<project>/vendor/railui/crates` and uses a relative path. Cargo still
  fetches registry dependencies (GPUI, rusqlite, and so on) unless they are
  cached. A crates.io release is not part of 1.0.
- **The project folder is part of the app.** Generated apps call
  `run_project_default`, which finds `schema.json` from `RAILUI_PROJECT_DIR`,
  the current directory, or the executable directory, checking each directory
  and up to 8 ancestor levels. The binary reads `screens/`, `migrations/`, and
  `railui.db` from
  that folder. A copied binary alone is not standalone; keep the project files
  with it or point at them. The explicit `run_project(dir, registry)` entry
  point still works for projects that want to pass a path themselves.
- **Do not create projects inside the railui checkout.** The checkout is a
  Cargo workspace for the framework crates. Create generated projects in a
  separate folder such as `/tmp/railui-shop`.
- **No installer, auto-update, or desktop menu integration.** Build output is
  a Cargo binary. Distribution packaging is a release task, not a runtime
  feature.
- **Compile time.** GPUI and gpui-component bring a large dependency tree. The
  first debug build of a project can take a while. Screen-only edits do not
  recompile Rust; changing actions or schema-related Rust does.
- **Generated models are not used by the dynamic runtime.** They are there
  for your Rust code and compile checks. Editing `schema.json` does not
  automatically connect typed models to the runtime's JSON records.

## Hot reload

- **Screens only.** Top-level `screens/*.json` files reload while the app runs.
  Changes to `schema.json`, Rust code, custom actions, migrations, or
  `Cargo.toml` need a restart. See [hot-reload.md](hot-reload.md) and the
  candidate phases in [ROADMAP.md](ROADMAP.md).
- **Content-hash polling.** About every   100 ms the runtime reads each
  `screens/*.json` file and hashes its contents. A same-size rewrite with an
  unchanged modification time is detected. Unreadable files are skipped, and a
  64-bit hash collision could in theory hide a change until the next edit.
  There are no kernel file events. On 2026-12-17, `scripts/reload_harness.py`
  measured write-to-repaint (write completion to first changed frame,
  capture-return upper bound) in isolated headless Sway: at 1280×800 valid
  reloads had median 73.58 ms, max 115.13 ms (10/10 under 200 ms); at 1600×1000
  valid reloads max 140.24 ms; with 6 CPU hogs valid max 128.08 ms; same-size
  unchanged-mtime max 112.84 ms; invalid banner show (includes the settle
  window) max 207.33 ms in 3 trials, recovery max 54.50 ms. Still one host and
  compositor: other compositors/hardware, large screen definitions or many
  screen files, GPU-heavy load, and slower machines are unverified.
- **Invalid edits keep the old screens and settle before showing an error.** A
  failed whole-set load keeps the previous screens active. The runtime waits an
  80 ms settling window (checked on the next 100 ms poll) before showing the
  error banner, so a quick two-step editor save can finish without flashing an
  error. Once the banner is visible, the runtime retries the whole screen set
  about every 500 ms and on each content change. Timed retry failures keep the
  reload error separate, so they do not clear form, save, or action messages.
  Retries only read and validate screens; they never run schema changes,
  migrations, or actions. A file that stays broken still blocks reload of every
  other screen file until it is fixed.
- **Schema and migration boundaries are checked.** At startup the runtime
  verifies each schema resource's table and columns exist in `railui.db` and
  fails with a `schema/database mismatch:` message plus `railui migrate`
  guidance instead of failing later. While running, editing `schema.json`
  shows a persistent restart notice and traces the change; the watcher never
  reloads the schema or applies migrations. The success notice reads
  `Screens reloaded in N ms`.
- **Slow or non-atomic saves can still show a brief error.** Studio writes
  atomically, and the settling window covers short truncate-and-rewrite saves,
  but an editor that leaves partial JSON longer than the window can show an
  error banner until the final content loads or a retry succeeds.
- **Removing the active screen** sends the app to the first resource's list
  screen, or an empty welcome page.
- **No state-preserving reload guarantees.** Form inputs are kept on reload
  where possible, but the contract covers screen definitions, not arbitrary
  in-flight state.

## Studio

- Single selection; no marquee, multi-select, groups, rotation, alignment
  guides, or arrow-key nudging. Snap is grid-only.
- No palette drag-to-canvas. Click a palette entry to add a node; drag
  existing nodes on the canvas.
- No rotation and no z-order commands (file order is z-order). Screen ids and
  file names follow `<table>.<list|new|edit>`: Studio can create missing
  default screens, rename a screen title, delete screens, and rename a
  resource table (which moves its three default screen files and ids to the
  new table name). Studio cannot add extra screen ids or rename one screen
  file independently. Deleting the last screen is refused, and deletion
  requires a clean screen whose file did not change on disk.
- Schema panel editing is additive except for table renames: create a
  resource with one first field, add a field with type, default, and flags,
  or rename a resource table through codegen. Studio does not delete
  resources or fields, remove relation metadata, change existing field
  type/required/default or soft delete, or edit search weights. Table rename
  migrations rename the SQLite table and rebuild generated indexes, triggers,
  and FTS objects; verify custom indexes or triggers outside railui's naming
  conventions before applying one. Schema edits require a clean screen and an
  unchanged `schema.json`; they write migrations and models but do not run
  migrations. Run `railui migrate` and restart the app after a schema change.
- Studio has keyboard shortcuts for Save (`Ctrl+S`), Undo (`Ctrl+Z`), Redo
  (`Ctrl+Shift+Z` or `Ctrl+Y`), Delete/Backspace, and Escape, with input-focus
  protection. Duplicate, screen management, schema editing dialogs, adding
  components, canvas select/move/resize, and the close-prompt buttons are still
  pointer-only. See [studio.md](studio.md).
- Closing with unsaved edits shows a Save & Close / Discard & Close / Cancel
  prompt (`Escape` cancels); dirty screens write automatic recovery snapshots
  under `.railui/recovery/` and restore them on open. Snapshots refresh about
  every 300 ms, so the newest edits before a hard crash can be lost; corrupt
  or schema-invalid snapshots are ignored.
- Switching screens is refused while edits are dirty.
- External edits to the open file while you have unsaved edits cause a
  conflict. You must choose Overwrite or Discard; there is no automatic merge.
- One window only. No multi-user merge or simultaneous editing.
- Maximum 120 grid rows (3840 pixels). The canvas is not virtualized.
- Studio previews are static mock nodes. They do not prove the runtime's final
  rendering; check the running app.
- Studio is a separate binary. `railui studio` needs the `railui-studio` binary
  or the framework source tree for its Cargo fallback.

## Custom actions

- Sync actions run on the UI thread. Keep them short. Async actions registered
  with `register_async` run on GPUI's background executor and apply their
  outcome on the UI thread.
- `ActionContext` and `ActionTask` expose the project folder, schema, resource
  name, and record id. Both have `open_repository()`, which opens a separate
  connection to `<project>/railui.db` with the loaded schema. Actions do not
  run migrations or share the runtime's live store connection. `railui_runtime`
  re-exports the common repository and record types for action code.
- Async actions are not cancelled. A newer action, navigation, or a
  successful screen reload makes the runtime ignore the stale result. An async
  action that returns `Refresh` reloads the current form and discards unsaved
  edits. There is no progress bar or cancel button; the notice reads
  `Running <action>...` until the action finishes.
- Unknown custom action names pass screen validation and fail when clicked
  with an `Unknown action: <name>` banner.
- A Rust change needs an app restart; hot reload does not rebuild actions.
  Rust action hot swap is a candidate phase in [hot-reload.md](hot-reload.md),
  not a 1.0 feature.

## Performance

The 1.0 targets are cold start to window under 300 ms, idle memory under
100 MB, first search results over 100,000 rows under 50 ms, scrolling at 60 fps
minimum, save-to-visible under 30 ms, and screen reload under 200 ms. These are
goals, not guarantees.

- `railui bench` measures the data layer in a release build on temporary data.
  It does not measure typing latency, GPU presentation, or scroll frame rate.
  `scripts/timing_harness.py` measures UI interaction timings with XTest input
  and `grim` capture under an isolated Sway + Xwayland session (see below).
- Relation joins use one correlated subquery per relation field and row, and
  delete checks scan referencing columns. Relation join and delete cost on
  large tables is not benchmarked.
- `scripts/cold_start_harness.py` measures fresh-process cold start from before
  process spawn through project load to the runtime's first-render log line.
  On 2026-12-17, 10 warm-cache trials on release `shop` had median 119.31 ms
  and max 130.06 ms; 10 trials with the app binary and copied project files
  evicted via `posix_fadvise` had median 140.31 ms and max 162.54 ms; fresh-DB
  migration trials maxed at 152.42 ms, and release `roadmap` evicted starts
  maxed at 150.84 ms. All 33 measured starts were under 300 ms. Shared
  libraries and the OS-wide page cache were not evicted, and the metric ends
  at the first-render call, so disk-cold start, GPU presentation, compositor
  latency, and physical monitor response remain unverified.
- `scripts/search_harness.py` runs release `railui bench` with optional CPU
  hogs and reports prefix breadth from the benchmark's `broad_prefix` flags.
  On 2026-12-17 (100,000 rows, 100 queries per run, 2 runs each), idle median
  2.394 ms / max 16.569 ms; 6 CPU hogs median 3.298 ms / max 23.641 ms; 12 CPU
  hogs (all logical CPUs busy) median 3.374 ms / max 28.272 ms. The latest runs
  had no sample at or above 50 ms; an earlier 12-hog run had 3 broad-prefix
  samples at or above 50 ms (max 53.587 ms). Deterministic spikes are
  single-digit prefix terms (`topic1`..`topic9`) that match about 11 times more
  rows. Real desktop sessions, other hardware, and UI typing latency remain
  unverified.
- Debug-build timings and single informal runs are not evidence of a target
  pass.
- Screen reload met its 200 ms target for valid reloads in the repeatable
  harness (1280×800, 1600×1000, and with 6 CPU hogs; worst valid 140.24 ms).
  Invalid banner show includes the 80 ms settling window and reached 207.33 ms
  in 3 trials. Other compositors, hardware, large screen definitions or many
  screen files, and slower machines remain unverified. See
  [performance.md](performance.md).
- The UI timing harness (`scripts/timing_harness.py`, 2026-12-17) measured
  release `shop` as an X11 client under isolated Sway + Xwayland with `grim`
  capture-return bounds: keystroke-to-pixel median 32.72 ms (n=5, max 32.78),
  save-to-visible from button release median 72.34 ms (n=5, max 73.39, rows
  checked in SQLite), and scroll-to-repaint median 42.74 ms (n=10, max 43.55)
  over 125 rows (120 seeded + 5 saved). The bound includes capture transfer,
  so it does not prove 60 fps scroll pacing or the 30 ms save target. The save
  upper bound is above 30 ms, but that is not proof the true confirmation time
  misses the target. The script supports only the `examples/shop` fixture at
  1240×800. Other compositors, GPUs, hardware, window sizes, and physical
  display latency remain untested. See [performance.md](performance.md).
- Real numbers depend on the machine, GPU driver, compositor, window size,
  and data shape. Record host details with any measurement you publish.
- Visual and scroll-smoothness checks need a person at a real desktop session.
  If those checks were not run, report them as unverified.

## Licensing

railui is Apache-2.0. GPUI and gpui-component are Apache-2.0; rusqlite is MIT;
bundled SQLite is public domain. Any binary distribution should include
`LICENSE`, `NOTICE`, and a license list generated from the final `Cargo.lock`.
See [licensing.md](licensing.md).
