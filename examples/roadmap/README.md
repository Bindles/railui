# roadmap

Tasklist / Roadmap example app built with railui 1.0. It shows railui's own
roadmap in the native UI: 9 shipped 1.0 milestones, 19 completed post-1.0
candidates, and 8 planned candidates (2 of them partially done) seeded from
[docs/ROADMAP.md](../../docs/ROADMAP.md).

## Run

From this folder (with the `railui` command on `PATH`):

```sh
railui dev --project .
railui studio --project .
railui build --release --project .
```

From the workspace root, run it from the project folder or point at it:

```sh
(cd examples/roadmap && cargo run -p roadmap)
# or: RAILUI_PROJECT_DIR=examples/roadmap cargo run -p roadmap
```

`railui dev` builds and opens the desktop app. `railui studio` opens the screen
builder for `tasks.list`, `tasks.new`, and `tasks.edit`. The release binary is
`target/release/roadmap` in the workspace when built with Cargo.

The first start creates `railui.db` and applies the migrations in
`migrations/`. To reset to the seeded list, stop the app and delete
`railui.db`, `railui.db-wal`, and `railui.db-shm`.

## What the app shows

- A **Tasklist / Roadmap** list screen with search, a **New Task** button, and
  a sortable table with **Title**, **Phase**, **Status**, and **Priority**.
- A **New Task** form with title, phase, status, priority, and details fields.
- An **Edit Task** form with **Save**, **Mark Done**, **Reopen**, **Delete**
  (two-click confirm), and **Back**.

The seed data uses statuses `planned` and `done`. Suggested status values are
`planned`, `in_progress`, `blocked`, and `done`; priority is `1` (high), `2`
(normal), or `3` (later). Both are plain editable fields; the schema does not
restrict them to those values. Search ranks results with weighted BM25: title
matches count 4 times and phase matches count 2 times until a column sort is
clicked. See [search.md](../../docs/search.md).

## Project files

- `schema.json` - the `Task` resource (`title`, `phase`, `status`, `priority`,
  `details`). `title` has `search_weight` `4.0` and `phase` has `2.0`.
- `screens/*.json` - list, new, and edit screens.
- `migrations/0001_create_tasks.sql` - table, both FTS5 indexes, and triggers.
- `migrations/0002_seed_tasks.sql` - 36 roadmap tasks: 9 `Shipped 1.0`
  milestones (`done`), 19 completed post-1.0 candidates (`done`), and 8
  planned candidates (`planned`) across seven phases. Completed candidate rows
  include a `Done 2026-12-17:` or `Done 2026-12-18:` note in `details`; 2
  partially done planned rows (`Watcher hardening`, `Reload latency checks`)
  include a `Partially done 2026-12-17:` note.
- `src/actions.rs` - custom actions registered at startup.
- `src/main.rs`, `src/lib.rs` - app entry point and library exports.
- `src/generated/` - generated Rust models.
- `railui.db` - local SQLite database, created at runtime and ignored by git.

## Custom actions

`src/actions.rs` registers two actions for the edit screen:

- `tasks.mark_done` sets the open task's status to `done`.
- `tasks.reopen` sets the open task's status to `planned`.

Both are async actions: they run on a worker thread, open a separate repository
connection with `task.open_repository()`, update the row in `railui.db`, and
reload the edit form with `ActionOutcome::Refresh`. Unsaved form edits in other
fields are discarded on that reload; click **Save** first if you changed them.
If no task is open or the task is missing, the runtime shows an error banner.

## Roadmap data

`0002_seed_tasks.sql` is a static snapshot of the post-1.0 roadmap in
[docs/ROADMAP.md](../../docs/ROADMAP.md). Editing that document does not change
an existing database. Add tasks in the UI, reset the database, or add a new
migration. Out-of-scope items (multi-user mode, server, auth, sync, and web
access) are not seeded as tasks.

## Live screen reload

The running app watches `screens/*.json` by content hash and reloads valid
edits without a restart, including same-size rewrites. An invalid edit keeps
the last good screens; a short settling window avoids error flashes from
two-step saves, and a file that stays broken shows an error banner while the
runtime retries about every 500 ms until it is fixed. See
[docs/hot-reload.md](../../docs/hot-reload.md).

`schema.json`, migrations, Rust code, and `Cargo.toml` changes need a restart.
Rust hot swap is a roadmap candidate, not part of railui 1.0.

## Tests

From the workspace root:

```sh
cargo test -p roadmap
```

The tests cover schema and screen loading, the seeded migrations, search, and
the Mark Done and Reopen actions.

## Limits

The app is one flat task table on railui's standard CRUD screens. It has no
kanban board, grouping, or status/phase filter, and the example does not use
relations or soft delete. Status and priority are plain fields without value validation. It
uses a local, single-user SQLite database. The full guide is in
[docs/tasklist.md](../../docs/tasklist.md).

## Framework

Built with railui 1.0 (Linux/Wayland, GPUI 0.3.0, local SQLite). The example is
part of the railui workspace, so its `Cargo.toml` uses a relative path
dependency on the framework source checkout.

- Framework and releases: https://github.com/Bindles/railui
- Tasklist guide: https://github.com/Bindles/railui/blob/main/docs/tasklist.md
- Quick start: https://github.com/Bindles/railui/blob/main/docs/quickstart.md
- Hot reload: https://github.com/Bindles/railui/blob/main/docs/hot-reload.md
