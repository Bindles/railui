# Tasklist / Roadmap example

`examples/roadmap` is a runnable tasklist app built with railui. It shows
railui's own roadmap in the native runtime UI: 36 tasks seeded from
[ROADMAP.md](ROADMAP.md), made of 9 shipped 1.0 milestones, 19 completed
post-1.0 candidates, and 8 planned candidates (2 of them partially done).

The app uses one resource (`Task`) and the standard railui list, new, and edit
screens. It is a working example of schema fields, generated screens, custom
actions, and local SQLite storage.

## Run

From the railui checkout, run the app from the project folder or point at it:

```bash
(cd examples/roadmap && cargo run -p roadmap)
# or from the checkout root:
RAILUI_PROJECT_DIR=examples/roadmap cargo run -p roadmap
```

Or with the `railui` command on `PATH`:

```bash
railui dev --project examples/roadmap
```

Open the screen builder for the same project with:

```bash
railui studio --project examples/roadmap
```

Build a release binary with:

```bash
cargo build --release -p roadmap
```

The binary is `target/release/roadmap`. The first start creates
`examples/roadmap/railui.db` and applies the two migrations in
`examples/roadmap/migrations/`.

## Screens

- **Tasklist / Roadmap** (`tasks.list`): a description line, a search box, a
  **New Task** button, and a table with the columns **Title**, **Phase**,
  **Status**, and **Priority**. Click a column header to sort. Click a row to
  open the task in the edit screen. Search covers title, phase, status, and
  details. Title has weight `4.0` and phase has weight `2.0`; weighted BM25
  orders search results until a column header sort is active.
- **New Task** (`tasks.new`): fields for title, phase, status, priority, and
  details, with helper text on the right. **Save** creates the task and returns
  to the list. A new task starts with status `planned` and priority `2`.
- **Edit Task** (`tasks.edit`): the same fields, plus **Save**, **Mark Done**,
  **Reopen**, **Delete**, and **Back**. **Delete** asks for a second click to
  confirm. **Mark Done** and **Reopen** are custom actions; see below.

## Fields

| Field | Type | Notes |
|---|---|---|
| `title` | text | Required, searchable with `search_weight` `4.0`, shown in the list. |
| `phase` | text | Required, searchable with `search_weight` `2.0`, shown in the list. |
| `status` | text | Required, searchable, shown in the list. Default `planned`. |
| `priority` | integer | Required, shown in the list. Default `2`. |
| `details` | long_text | Optional, searchable, shown only on the form screens. |

The seed data uses only `planned` and `done`. Suggested status values are
`planned`, `in_progress`, `blocked`, and `done`; the status field is plain
text, so the form accepts any non-empty text. Priority values in the seed data
are `1` (high), `2` (normal), and `3` (later). The priority field accepts any
whole number.

## Mark Done and Reopen actions

The edit screen has two custom actions registered in
`examples/roadmap/src/actions.rs`:

- **Mark Done** (`tasks.mark_done`) sets the open task's status to `done`.
- **Reopen** (`tasks.reopen`) sets the open task's status to `planned`.

Both actions are async custom actions registered with `register_async`. They
run on a worker thread, read the stored row, change only its status, update
`railui.db` through `open_repository()`, and return `ActionOutcome::Refresh`.
The edit form then reloads the saved row with the new status, so unsaved edits
in other fields are discarded. Click **Save** first if you changed other
fields. The stored values of the other fields are kept unchanged. While an
action runs, the notice shows `Running tasks.mark_done...` or
`Running tasks.reopen...`. If no task is open or the record is missing, the
runtime shows an error banner. See [actions.md](actions.md) for the custom
action API.

## Seeded data

`migrations/0001_create_tasks.sql` creates the `tasks` table and its full-text
search index. `migrations/0002_seed_tasks.sql` seeds 36 tasks:

| Phase | Tasks | Done | Planned |
|---|---:|---:|---:|
| Shipped 1.0 | 9 | 9 | 0 |
| Verification | 6 | 5 | 1 |
| Hot reload | 4 | 2 | 2 |
| Performance | 4 | 2 | 2 |
| Data and modeling | 5 | 5 | 0 |
| Builder UX | 5 | 2 | 3 |
| Distribution | 3 | 3 | 0 |
| **Total** | **36** | **28** | **8** |

Completed candidates include a `Done 2026-12-17:` or `Done 2026-12-18:` note in
their `details` field describing the delivered result and remaining caveats,
including the `Relations and joins`, `Search ranking and CJK`, `Soft delete and audit`, and `Studio screen editing` rows.
`Search tail spikes` is done for the investigation: idle, 6-hog, and the latest
12-hog runs
had no sample at or above 50 ms, while an earlier 12-hog run did; real desktop
sessions remain unverified. Two partially done candidates stay `planned` and
carry a `Partially done 2026-12-17:` note: `Watcher hardening` (other
compositors unverified) and `Reload latency checks` (slower machines
unverified). The candidates come from [ROADMAP.md](ROADMAP.md). The seed file is a static
snapshot: editing `docs/ROADMAP.md` does not update an existing database. Add
tasks in the UI or add a new migration. Out-of-scope roadmap items (multi-user
mode, server, auth, sync, and web access) are not seeded as tasks.

## Project files

- `schema.json` - the `Task` resource and its fields.
- `screens/*.json` - `tasks.list`, `tasks.new`, and `tasks.edit`.
- `migrations/0001_create_tasks.sql` - table, FTS5 index, and triggers.
- `migrations/0002_seed_tasks.sql` - the 36 seeded roadmap tasks.
- `src/main.rs` - starts the app and registers custom actions.
- `src/actions.rs` - the async Mark Done and Reopen handlers.
- `src/lib.rs`, `src/generated/` - library exports and generated Rust models.
- `railui.db` - local SQLite database, created at runtime and ignored by git.

The screen files follow the format in [screen-format.md](screen-format.md).

## Live reload and restarts

The running app watches `screens/*.json` by content hash and reloads valid
changes without a restart. An invalid edit keeps the last good screens; a
short settling window avoids error flashes from two-step saves, and a broken
file shows an error banner while the runtime retries about every 500 ms. See
[hot-reload.md](hot-reload.md).

Changes to `schema.json`, migrations, Rust code, and `Cargo.toml` need a
restart.

## Reset the local database

Stop the app, delete the database files, and start again. The runtime recreates
the database and re-applies both migrations:

```bash
rm -f examples/roadmap/railui.db examples/roadmap/railui.db-wal examples/roadmap/railui.db-shm
(cd examples/roadmap && cargo run -p roadmap)
```

## Tests

Run the example tests from the workspace root:

```bash
cargo test -p roadmap
```

Run the full workspace suite with:

```bash
cargo test --workspace
```

On 2026-12-17, the release binary opened `tasks.list` and `tasks.edit` in an
isolated headless Sway session with a 1280×720 output, rendered both screens,
and created `railui.db` with 36 seeded tasks. First render was 91 ms for the
list and 92 ms for the edit screen; these are two single warm runs, not a
benchmark. The later default-size review captured `tasks.new` and `tasks.edit`
as X11 clients under Xwayland (see [visual-review.md](visual-review.md)). The
async Mark Done and Reopen handlers and their database updates are covered by
the integration tests.

On 2026-12-17, `scripts/cold_start_harness.py` measured fresh-process starts of
release `shop` from before spawn to the first-render log line in an isolated
headless Sway Wayland session (1240×800): warm-cache migrated-DB trials had
median 119.31 ms and max 130.06 ms (n=10); evicted binary/project cache trials
had median 140.31 ms and max 162.54 ms (n=10); fresh-DB migration trials had
max 152.42 ms (n=5). Release `roadmap` evicted starts maxed at 150.84 ms (n=5)
and 142.84 ms (n=3). All 33 measured starts were under 300 ms; this update
also marks the roadmap task done. See [performance.md](performance.md).

## Limits

- One flat task table. There is no kanban board, grouping, or status/phase
  filter; the example does not use relations or soft delete. Use search and column sort to
  narrow the list. Search uses weighted BM25 for normal and CJK trigram
  queries; 1–2 character CJK terms use the fallback scan. See
  [search.md](search.md).
- Status and priority are ordinary editable values. The schema does not enforce
  the status list or the 1-to-3 priority range.
- It is a local, single-user example with the same limits as railui 1.0. See
  [limitations.md](limitations.md) and the main [README](../README.md).
