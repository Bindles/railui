# Architecture

railui has seven crates, two example apps (`examples/shop` generated and
`examples/roadmap` tasklist), and one optional standalone builder binary. The
framework is split so data, schema, layout, and UI can be tested without
opening a window where possible.

## Crates

```text
railui-cli ──> railui-codegen ──> railui-core
    └──> railui-data ──> railui-core

railui-runtime ──> railui-core, railui-data, railui-ui
railui-studio  ──> railui-core, railui-codegen, railui-ui
railui-ui      ──> GPUI 0.3.0, gpui-component 1.0.0, railui-core

The CLI launches the generated app and Studio as child processes.
```

| Crate | Responsibility |
|---|---|
| `railui-core` | Schema and screen document types, JSON parsing, validation (including relation targets, display resolution, and the `soft_delete` flag), grid geometry, file loaders, atomic writes. No GPUI and no SQLite. |
| `railui-data` | One SQLite connection, migrations, validation, CRUD, soft delete/trash and restore/purge, relation checks and joined display, unique checks, FTS5 search, sorting, paging, benchmark. |
| `railui-codegen` | Project scaffold (including optional `--vendor` framework crates), field-spec parser, default screens, migration SQL (including relation constraints, soft-delete columns, partial unique indexes, and table-rename migrations that rebuild generated indexes/triggers/FTS), generated Rust models. |
| `railui-ui` | Pins GPUI and gpui-component. Theme, grid-to-pixel math, buttons, banners, text input helpers, static preview renderer. No SQL. |
| `railui-runtime` | Resolves the project folder, loads a project, applies migrations, checks schema/database match, opens the GPUI window, renders interactive screens (including trash controls for soft-delete resources), runs actions, watches screen files and schema changes. |
| `railui-studio` | Separate builder binary. Pure `StudioState` for editing, history, recovery snapshots, screen management, resource-table renames that move screen ids/files, and additive schema edits through codegen, plus a GPUI window with keyboard shortcuts, palette, canvas, inspector, dialogs, save, and an unsaved-close prompt. |
| `railui-cli` | The `railui` command. Coordinates codegen, data, and child processes (`new --vendor` supports vendored framework crates). |

Only `railui-ui` lists GPUI crates directly. `railui-runtime` and
`railui-studio` import them through `railui_ui::gpui` and
`railui_ui::gpui_component`. This keeps a future GPUI upgrade in one crate.

GPUI is pinned at `=0.3.0`, `gpui_platform` at `=0.3.0`, and
`gpui-component` at `=1.0.0`. SQLite comes from `rusqlite 0.44.0` with bundled
SQLite and FTS5.

## Project layout

A project created by `railui new` looks like this:

```text
myapp/
  .gitignore
  Cargo.toml              # path dependency on crates/railui-runtime
  README.md
  schema.json             # resources and fields
  migrations/
    0001_create_posts.sql # added by generate resource
  screens/
    posts.list.json       # freeform screen files
    posts.new.json
    posts.edit.json
  src/
    main.rs               # build ActionRegistry, call run_project_default
    actions.rs            # custom Rust actions
    generated/
      mod.rs
      models.rs           # generated typed structs
  railui.db               # created at runtime, ignored by git
  .railui/studio.json     # last Studio screen, ignored by git
  .railui/recovery/       # Studio unsaved-edit snapshots, ignored by git
```

By default the generated `Cargo.toml` uses
`railui-runtime = { path = "<framework-root>/crates/railui-runtime" }` and
keeps the framework checkout available. With `railui new --vendor`, the CLI
copies `railui-core`, `railui-data`, `railui-ui`, and `railui-runtime` into
`vendor/railui/crates` and writes the relative path
`vendor/railui/crates/railui-runtime`; Cargo still resolves registry crates.
Generated `main.rs` calls `run_project_default`, which finds the project folder
from `RAILUI_PROJECT_DIR`, cwd, or the executable dir (checking each directory
and up to 8 ancestor levels).

## Resource pipeline

1. `railui generate resource Post ...` parses field specs into `railui_core::Field`
   values (including relation `references` and `display_field` modifiers),
   accepts `--soft-delete`, and validates a candidate `Schema`, including
   relation targets and display fields. With `--alter`, it updates an existing
   resource and plans additive fields (new relation fields must be optional
   without a default), unique-index changes, relation `REFERENCES`
   columns/indexes, soft-delete enabling (`deleted_at`/`restored_at` columns
   and partial unique-index rebuilds; omitting `--soft-delete` preserves the
   stored setting), and FTS5 rebuild/drop of both search indexes when
   searchable fields change. Weight changes and `display_field`-only changes
   update `schema.json` without a migration; changing `references` on an
   existing field is refused.
2. `railui-codegen` writes the next create, alter, or rename migration SQL
   (including relation `REFERENCES` constraints, `railui_ix_*` indexes,
   nullable soft-delete columns, and partial unique indexes when `soft_delete`
   is true; table renames drop and recreate generated indexes, triggers, and
   FTS objects around `ALTER TABLE`), missing default screens (create only),
   `schema.json`, and generated models (with optional `deleted_at`/`restored_at`
   fields for soft-delete resources). `rename_resource_table` also rewrites the
   resource's existing screen ids and file names to the new table.
3. On startup, `railui-runtime` loads and validates `schema.json` and every
   screen before opening a window. It applies pending migrations from
   `migrations/`, then checks that each resource's table and columns exist in
   the database (including `deleted_at` and `restored_at` for soft-delete
   resources); a mismatch stops startup with a `railui migrate` hint.
4. Screens are looked up by convention: `<table>.list`, `<table>.new`, and
   `<table>.edit`. Clicking a row opens `.edit`; the new-record button opens
   `.new`; a successful save returns to `.list`.

The dynamic runtime reads rows as JSON maps from `railui-data`. Generated Rust
structs (`Post`, and so on) are for custom actions and compile-time checks.
They are not required by the runtime to draw CRUD screens.

## Data layer

- One `<project>/railui.db` SQLite file, opened with WAL mode (file databases),
  a busy timeout, and synchronous NORMAL.
- `migrations/*.sql` run in ascending file-name order. Each file runs in one
  transaction together with a row in `railui_migrations` containing the file
  name and SHA-256 checksum. A changed applied migration is an error.
- Field values are validated in `railui-data`: required, type, datetime
  format, defaults, read-only system fields, and unique values. Every value is
  bound as a SQL parameter. Identifiers are checked against the schema and
  quoted; user text never becomes an identifier.
- Relation targets are checked inside insert/update transactions; a missing
  target returns a validation field error with code `MissingReference`. Delete
  checks every relation field in the schema that targets the resource and
  deletes in one transaction, returning `ReferenceInUse` if a reference is
  found; self-references exclude the row being deleted. SQLite foreign keys are
  enabled on each connection as a safety net, with the default `NO ACTION`
  delete rule.
- Search uses FTS5 external-content tables with insert, update, and delete
  triggers. Generated migrations create two indexes over the searchable text
  fields: `unicode61 remove_diacritics 2` for normal prefix search and
  `trigram remove_diacritics 2` for CJK substring search. Query input is split
  into alphanumeric terms. Normal text becomes quoted prefix tokens joined with
  AND; CJK input with every term at least three characters uses the trigram
  table; one- or two-character CJK terms, and databases created before the
  trigram index existed, use a bound-parameter substring scan over searchable
  columns. Terms are quoted or bound, so operators in user input do not act as
  FTS syntax. The search count query counts matching FTS rows directly; the
  page query joins the base table for the requested columns. See
  [search.md](search.md) for the how and why.
- Paging is offset/limit with a limit clamped to 1–500. The runtime requests
  pages of 200 rows and renders visible rows through GPUI's `uniform_list`.
  Default sort is `id DESC`. With an active search and no explicit sort, the
  page query orders by weighted `bm25(<fts>, weight...) ASC` using each
  searchable field's `search_weight` (default `1.0`), then `id DESC`. The scan
  fallback uses a coarse weighted field-match score. Explicit sorts add `id`
  as a tiebreaker and override relevance.
- Relation selects add one correlated subquery per relation field (alias
  `railui_ref_<field>`) and return a derived record key
  `railui_display_<field>` with the target display value in list, search,
  paging, sort, get, insert, and update results. The key is read-only and is
  not a stored column or declared field. Generated relation indexes
  (`railui_ix_<table>_<field>`) hold the target id. Relation join and
  delete-check cost on large tables is not benchmarked. See
  [relations.md](relations.md).
- Soft-delete resources store nullable `deleted_at` and `restored_at` columns.
  Active `list`/`count`/`get` and FTS count/page queries filter on
  `deleted_at IS NULL`; `list_trashed` and `get_any` expose trash rows,
  `delete` sets `deleted_at`, `restore` clears it and records `restored_at`
  after checking active unique conflicts, and `purge` hard-deletes with the
  same reference guard. Unique indexes are partial (`WHERE "deleted_at" IS
  NULL`). References to trashed targets count as missing on insert/update.
  `deleted_at` and `restored_at` are reserved, read-only system fields. See
  [soft-delete.md](soft-delete.md).
- Timestamps are generated by SQLite `strftime` in UTC with millisecond
  precision. Datetime field input is parsed as RFC 3339 and normalized to UTC.

## UI and screen rendering

- `railui-ui` holds the dark theme, grid math, raw GPUI buttons and banners,
  input helpers built on `gpui-component`, and a static preview renderer.
- GPUI Component supplies `Input` and `Textarea` state and controls, along with
  the `Root` wrapper required around the window view. Buttons, table rows,
  sidebar, banners, and canvas painting are raw GPUI elements.
- The 24-column grid maps columns to page width; rows are 32 pixels. Nodes are
  absolutely positioned inside a relative page. Minimum sizes and clamping are
  enforced by `railui-core` and Studio.
- Runtime and Studio do not share one generic interactive renderer. GPUI event
  handlers belong to a concrete view type, so the runtime owns interactive
  nodes, while Studio uses the static preview renderer plus its own selection
  and drag overlay. Both use the same theme, grid math, and node bounds.
- List screens use a virtualized table, a search input, sortable headers, and
  a paged row cache. Relation columns show the joined `railui_display_<field>`
  value, falling back to `#<id>` and then `—`. Soft-delete resources add a
  header `Trash` / `Back to records` toggle, a ` — Trash` title, and
  `Trash is empty`; trashed edit screens show a banner, a `Restore` button,
  block Save, and make Delete confirm a permanent purge. Form screens build
  one input state per field when the screen opens; boolean fields use a
  clickable checkbox row. Form screens still edit a relation's numeric id as
  text (no picker or dropdown). Saving converts form text to JSON values, then
  calls the repository.
- Errors, validation messages, and notices appear in a banner above content.
  A missing custom action shows `Unknown action: <name>` without panicking.
- Sync custom actions run on the UI thread. `ActionRegistry::register_async`
  runs futures on GPUI's background executor; handlers get an owned `ActionTask`
  and can open a separate repository connection with `open_repository()`. The
  runtime applies outcomes on the UI thread and ignores stale results after
  navigation or a newer action.

## Hot reload

The runtime's `ScreenWatcher` fingerprints top-level `screens/*.json` files by
a 64-bit FNV-1a content hash. It reads each file on every scan; this catches
same-size rewrites even when the modification time does not change. A GPUI
task polls it about every 100 ms.

- Any change triggers a whole-set `load_all_screens` pass. A valid set replaces
  the in-memory screen map immediately. The target is to repaint within 200 ms
  of the write. On 2026-12-17 the repeatable harness
  (`scripts/reload_harness.py`, isolated headless Sway Wayland) measured valid
  reloads from write completion to first changed frame (capture-return upper
  bound): worst 115.13 ms at 1280×800, 140.24 ms at 1600×1000, and 128.08 ms
  with 6 CPU hogs (10 trials each). See [performance.md](performance.md) for
  method, raw samples, and limits.
- Invalid JSON or validation errors keep the last good screens. A short 80 ms
  settling window (checked on the next 100 ms poll) defers the error banner so
  a quick two-step editor save can finish without flashing an error. If the
  files are still invalid after the window, the banner shows; while it is
  visible the runtime retries the whole set about every 500 ms and on content
  changes, clearing the reload error when a load succeeds. Timed retry failures
  are tracked separately from other app errors and notices, so they do not erase
  form, save, or action feedback. Retries only read and validate screen files;
  they never run schema changes, migrations, or actions.
- If the active screen disappears, the runtime returns to the first
  resource's list screen, or an empty welcome page.
- `schema.json`, migrations, Rust code, and `Cargo.toml` changes need a restart.
  Rust actions are not hot-reloaded. A running app detects a `schema.json`
  content change and shows a persistent restart notice; the watcher never
  reloads schema or runs migrations. A successful screen reload shows
  `Screens reloaded in N ms`.
- `RAILUI_NO_WATCH=1` disables screen polling. `RAILUI_START_SCREEN` selects a
  start screen id. `RAILUI_TRACE=1` prints project-load and first-render timing
  lines and, after each reload attempt (including settling and timed retry
  attempts), a screen reload attempt timing line. That line covers the reload
  handler, not the time from write to repaint.
- The full behavior, limits, Iron comparison, and phased roadmap are in
  [hot-reload.md](hot-reload.md).

## Studio

`railui-studio` keeps its logic in a pure `StudioState` type with no GPUI
imports. The GPUI layer maps pointer events, toolbar and inspector buttons,
and inspector text fields to state calls, then paints the result.

- Selection, grid snapping, clamping, minimum sizes, move and resize drags,
  add/delete/duplicate, and property updates live in the state layer.
- Undo/redo stores screen snapshots plus selection (limit 64). Consecutive
  text edits to the same property coalesce into one undo step.
- Saving validates the screen first, writes pretty JSON to a sibling temp file,
  and renames it over the target. Invalid screens and detected conflicts do not
  touch disk.
- Studio polls the open file for external changes. Clean screens reload;
  dirty screens enter a conflict state where the user can Overwrite or
  Discard. While dirty, Studio writes automatic recovery snapshots under
  `.railui/recovery/`; opening a screen restores a newer recovery snapshot as
  unsaved edits, and closing with unsaved edits shows a Save & Close / Discard
  & Close / Cancel prompt.
- Studio keyboard shortcuts: `Ctrl+S` save, `Ctrl+Z` undo, `Ctrl+Shift+Z` or
  `Ctrl+Y` redo, Delete/Backspace delete selected node, Escape cancel drag or
  clear selection. While an input has focus only `Ctrl+S` is intercepted.
- Last-screen preference is stored in `.railui/studio.json`. Studio can create
  missing default screens from codegen, rename a screen title, delete the open
  screen (not the last one), and add resources or fields. Screen and schema
  changes go through `railui-codegen`, so migrations, defaults screens, and
  generated models stay consistent; schema edits require a saved screen and an
  unchanged `schema.json`, and migrations still run through `railui migrate`
  with an app restart. Removing or renaming resources/fields and editing
  relations or soft-delete settings are not supported in Studio.

## Process and build flow

`railui dev` runs `railui generate` and then `cargo run` in the project folder.
`railui build` runs `cargo build`, optionally with `--release`. Runtime errors
before window creation go to standard error and exit with code 1. The CLI
reports validation and user errors with exit code 1, usage errors with 2, and
I/O or launch failures with 3.

There is no server, account system, network sync, or separate worker process
in 1.0. Everything runs in one desktop process per project on one machine.
Async custom actions use GPUI's background executor inside that process.
