# railui

[![CI](https://github.com/Bindles/railui/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Bindles/railui/actions/workflows/ci.yml)

railui is a Rails-like native desktop framework for internal CRUD apps. Write a
resource once. railui gives you a local SQLite table, validation, CRUD queries,
and working list, new, and edit screens. Screens are freeform layout files on a
24-column grid. Actions and custom logic are Rust.

**Live site:** <https://railui-z11tqg.freebuff.site/> · **Live interactive demo:**
<https://railui-z11tqg.freebuff.site/demo> · **How and why:**
<https://railui-z11tqg.freebuff.site/how-and-why> · **Field notes blog:**
<https://railui-z11tqg.freebuff.site/blog> · **GitHub Pages:**
<https://bindles.github.io/railui.html>

Version 1.0 targets Linux, one user per app, and a local SQLite database. It
draws with GPUI 0.3.0 on the GPU. It does not use a browser or webview.

> railui is an early 1.0 release. Read [Limitations](docs/limitations.md)
> before you use it for production data.

## Quick start

Run these commands from the railui checkout. The project goes in `/tmp` so it
stays outside the framework's Cargo workspace.

```bash
cargo build -p railui-cli
export PATH="$PWD/target/debug:$PATH"

# Create a new project outside the framework checkout.
railui new /tmp/railui-shop --framework-path "$PWD"

cd /tmp/railui-shop
railui generate resource Post title:text:required:searchable \
  body:long_text:searchable published:boolean:default=false
railui dev
```

Add `--vendor` to `railui new` if you want the four framework crates copied
into the project so it builds without a path dependency on the checkout.

The first `railui dev` builds the generated app and opens a native window. The
first screen is an empty Posts list with search, a New Post button, and a
table. Click New Post to create a row. Click a row to edit it.

Open a second terminal in `/tmp/railui-shop` (with the same `PATH` change) to
edit the screens:

```bash
railui studio --screen posts.list
```

Save a screen in Studio. The running app reloads valid screen files without a
restart. Changes to `schema.json` need a restart.

Build the app binary with:

```bash
railui build --release
```

The binary is at `target/release/railui-shop`. It finds the project folder at
runtime from `RAILUI_PROJECT_DIR`, the current directory, or the executable
directory (each directory search checks up to 8 ancestor levels), and reads
the project files from there. Keep that folder with the app; a copied binary alone is not standalone.
See [Limitations](docs/limitations.md).

The full walkthrough is in [docs/quickstart.md](docs/quickstart.md).

## Website, demo, and screenshots

The public site lives at <https://railui-z11tqg.freebuff.site/> and is mirrored
on GitHub Pages at <https://bindles.github.io/railui.html>. The source is in
[`website/`](website/) with no build step:

- [Live interactive demo](https://railui-z11tqg.freebuff.site/demo) — an
  in-memory browser simulation of the native runtime (Posts CRUD, relations
  and `ReferenceInUse`, validation, soft delete/trash/restore/purge, weighted
  CJK search, async Duplicate) and Studio (grid drag/resize, inspector,
  undo/redo, screens and schema dialogs including Rename table).
- [How and why](https://railui-z11tqg.freebuff.site/how-and-why) — why railui
  is native, how codegen, SQLite, relations, trash, search, live reload, and
  Studio work, and the tradeoffs behind them.
- [Field notes blog](https://railui-z11tqg.freebuff.site/blog) — the full
  2026-12-16 → 18 work log with measurements and open limits.
- [Launch note](https://bindles.github.io/railui-1-0.html) — the 1.0 release
  and hot-reload story.
- `docs/screenshots/` — native screenshots captured at default window sizes
  (runtime 1240×800, Studio 1400×900), reviewed in
  [docs/visual-review.md](docs/visual-review.md).
- [docs/website.md](docs/website.md) — site URLs, published site ID, demo
  coverage, and redeploy notes.
- [`scripts/sync_github_pages.py`](scripts/sync_github_pages.py) — mirrors
  `website/` into the GitHub Pages checkout, rewrites links and canonical/OG
  URLs, and updates the root project page and portfolio card.

## What you get

- **One schema file.** Define resources and fields in `schema.json`. railui
  adds the table, system fields, validation, CRUD queries, and typed Rust
  models.
- **Local SQLite.** Each project uses `railui.db` in the project folder.
  Migrations run on startup. Search uses SQLite FTS5 with field weights and
  CJK substring support.
- **Relations.** Add a single-valued foreign key with an integer field and
  `:references=<Resource>`. Generated migrations add a SQLite `REFERENCES`
  constraint and index; writes reject missing targets; deleting a referenced
  row is refused; list tables show a joined display value (optional
  `:display=<field>`, default first text field). See
  [Relations](docs/relations.md).
- **Soft delete and trash.** Add `--soft-delete` to `railui generate resource`
  (or `soft_delete: true` in `schema.json`) to keep deleted rows in a trash
  with `deleted_at` / `restored_at` timestamps, partial unique indexes, a
  Trash toggle in the runtime, Restore, and permanent purge. See
  [Soft delete](docs/soft-delete.md).
- **Generated CRUD screens.** `railui generate resource` writes
  `posts.list.json`, `posts.new.json`, and `posts.edit.json`, plus migration
  SQL and generated Rust models.
- **Field edit migrations.** `railui generate resource ... --alter` adds
  fields and updates unique/searchable indexes with a generated migration,
  and `--soft-delete` can enable trash on an existing resource, while
  preserving existing labels and screens; new unique fields cannot use
  a non-null default, and destructive changes are refused with hand-written
  migration guidance.
- **Freeform Studio.** Add, move, resize, and configure nodes on a grid.
  Undo and redo changes. Save atomically. Resolve file conflicts without
  silent data loss. Create missing default screens, rename screen titles,
  delete screens, add resources or fields, and rename a resource table (which
  moves its default screen files and ids and writes a rename migration)
  through the same code generator as the CLI. Keyboard shortcuts cover save,
  undo/redo, delete, and escape;
  unsaved edits are recovered after a restart and closing with unsaved edits
  shows a Save & Close / Discard & Close / Cancel prompt. Schema edits write
  migrations; run `railui migrate` and restart the app.
- **Live screen reload.** The runtime watches `screens/*.json` by content
  hash and reloads valid edits, including same-size rewrites that keep the
  same modification time. The success notice shows reload time in ms. Bad
  edits keep the last good screens; a short settling window avoids error
  flashes from two-step saves, and broken files retry about every 500 ms until
  fixed. A `schema.json` edit shows a restart notice and is never applied by
  the watcher; startup checks schema/database mismatches with a migrate hint.
- **Self-contained and portable.** `railui new --vendor` copies the framework
  crates into the project for a relative path build, and generated apps find
  their project folder at runtime instead of using a compile-time checkout
  path.
- **Search controls.** Set `search_weight` on searchable fields in
  `schema.json`, or add `:weight=<n>` in `railui generate resource`. Weighted
  BM25 orders results when no column sort is active. New databases also get an
  FTS5 trigram index for CJK substring search; short terms and older databases
  use a safe fallback scan. See [Search](docs/search.md).
- **Custom actions.** Register Rust actions and call them from buttons. Sync
  actions run on the UI thread; async actions run on worker threads and can
  open the project repository. The runtime also has five built-in actions:
  create, save, delete, back, and refresh.
- **Native UI.** GPUI is pinned to 0.3.0. GPUI Component 1.0.0 supplies the
  text input controls. All GPUI use stays behind `railui-ui`.

## Crates

| Crate | What it does |
|---|---|
| `railui-core` | Schema and screen types, validation, grid math, file loaders |
| `railui-data` | SQLite migrations, CRUD, relations and joined display, soft delete and trash, validation, FTS5 search, paging |
| `railui-codegen` | Project template, resource generator, migration and model output |
| `railui-ui` | Pinned GPUI wrapper, theme, widgets, static preview renderer |
| `railui-runtime` | Native app shell, CRUD actions, live screen reload |
| `railui-studio` | Separate freeform drag-and-drop screen builder |
| `railui-cli` | The `railui` command |
| `examples/shop` | Generated example project kept in the workspace |
| `examples/roadmap` | Tasklist / Roadmap UI example seeded from the project roadmap |

## Documentation

- [Quick start](docs/quickstart.md)
- [Website and live demo](docs/website.md)
- [Tasklist / Roadmap example](docs/tasklist.md)
- [CLI reference](docs/cli.md)
- [Schema format](docs/schema-format.md)
- [Relations and joined display](docs/relations.md)
- [Soft delete, trash, and audit timestamps](docs/soft-delete.md)
- [Search, ranking, and CJK](docs/search.md)
- [Screen format](docs/screen-format.md)
- [Studio guide](docs/studio.md)
- [Custom actions](docs/actions.md)
- [Architecture](docs/architecture.md)
- [Hot reload](docs/hot-reload.md)
- [Development loop](docs/dev-loop.md)
- [Accessibility audit](docs/accessibility.md)
- [Limitations](docs/limitations.md)
- [Performance and verification](docs/performance.md)
- [Visual review](docs/visual-review.md)
- [Release instructions](docs/release.md)
- [macOS and Windows review](docs/platform-support.md)
- [Roadmap](docs/ROADMAP.md)
- [Changelog](CHANGELOG.md)
- [Licensing and attribution](docs/licensing.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)

## Development

GitHub Actions runs on Ubuntu for pushes to `main` and for pull requests:

```bash
cargo fmt --all --check
cargo check --workspace --all-targets --locked
cargo test --workspace --locked
```

Run the same commands locally. Tests cover the core, data, codegen, CLI, UI
grid math, runtime state flow, and Studio state. They do not prove window
launch, rendering, or input; use [docs/limitations.md](docs/limitations.md)
for the checks that still need a desktop.

## Requirements

- Linux desktop with Wayland or X11. Wayland is the primary tested session;
  X11 passes an isolated Xwayland smoke, while a full native Xorg desktop
  session is unverified.
- Rust stable. Development used Rust 1.100.1.
- The usual GPUI Linux build dependencies: a C compiler, `pkg-config`,
  fontconfig, Wayland or X11, xkbcommon, and Vulkan development libraries.
- A GPU and driver that support Vulkan.

SQLite is bundled with `rusqlite`; you do not need a system SQLite package.

## Repository and releases

Source: <https://github.com/Bindles/railui>. The 1.0.0 GitHub release at
<https://github.com/Bindles/railui/releases/tag/v1.0.0> carries the Linux
x86_64 tarball and its SHA-256 checksum. The crates are not published to
crates.io yet.

## Status

railui 1.0 is Linux-only and single-user. It has no server, login, sync, or
multi-user mode. GPUI is pre-1.0. See
[docs/limitations.md](docs/limitations.md) for the full list.

## License

Apache-2.0. See [LICENSE](LICENSE), [NOTICE](NOTICE),
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and
[docs/licensing.md](docs/licensing.md).
