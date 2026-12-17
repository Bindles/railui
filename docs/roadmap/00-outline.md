# railui 1.0 roadmap: shared outline

This file fixes the terms, scope, and section files for the research wave. Each research card writes one section file. Label each claim as **verified** (with source path or URL), **decision** (fixed here or proposed), or **estimate**.

## Product in one line

railui is a Rails-like native desktop framework for internal CRUD apps. A resource definition gives you SQLite storage, validation, CRUD queries, and working screens. Screens are freeform layout files on a fixed grid. Logic and custom widgets are Rust. The runtime is GPUI. Version 1.0 targets Linux, one user per app, and a local SQLite file.

## Fixed technology choices

| Part | Choice |
|---|---|
| Language | Rust 2024 edition, Cargo workspace |
| UI | GPUI `=0.3.0` plus `gpui_platform =0.3.0`, pinned. No webview. |
| Data | SQLite through `rusqlite` with bundled SQLite and FTS5 |
| Platform | Linux first (Wayland tested here; X11 feature can stay on) |
| Project name | `railui` (working name) |
| CLI binary | `railui` |
| Runtime crate | `railui-runtime` (or a facade crate `railui` that re-exports it) |
| Builder | `railui-studio`, a separate binary sharing the renderer widgets |

## Crates (proposed, names fixed for the roadmap)

- `railui-core`: schema types, field validation, screen document types, grid editing operations, screen validation. No GPUI, no SQLite.
- `railui-data`: SQLite migrations, CRUD repository, search, sort, paging, validation errors.
- `railui-codegen`: project template and resource generator (schema update, migration SQL, default screens, typed Rust model).
- `railui-ui`: pin/wrap GPUI. Theme, widgets (input, button, table), and the screen renderer.
- `railui-runtime`: desktop app shell that loads a project folder, runs CRUD actions, and live-reloads screen files. Re-exported for generated apps.
- `railui-studio`: freeform drag-and-drop builder binary.
- `railui-cli`: `railui new`, `generate resource`, `dev`, `studio`, `migrate`, `build`, `doctor`, `bench`.
- `examples/shop`: generated example app kept in the workspace so `cargo build` proves the generated code.

## Field types (v1)

`text`, `long_text`, `integer`, `float`, `boolean`, `datetime` (ISO-8601 text in the UI, stored as TEXT). No relations in v1.0. Every resource gets an implicit `id INTEGER PRIMARY KEY AUTOINCREMENT`, `created_at TEXT`, and `updated_at TEXT`.

## Schema file contract (proposed)

`schema.json` at the project root:

```json
{
  "version": 1,
  "resources": [
    {
      "name": "Post",
      "table": "posts",
      "fields": [
        { "name": "title", "type": "text", "required": true, "searchable": true, "in_list": true },
        { "name": "body", "type": "long_text", "required": false, "searchable": true, "in_list": false },
        { "name": "published", "type": "boolean", "required": false, "default": false, "in_list": true }
      ]
    }
  ]
}
```

- Resource names are singular PascalCase. Table names are plural snake_case. Field names are snake_case.
- Defaults for field flags: `required = false`, `searchable = false`, `in_list = true` for short types and `false` for `long_text`.
- `unique = true` is supported.
- `label` is an optional display label; default is a title-cased field name.

## Screen file contract (proposed)

`screens/<resource>.<list|new|edit>.json`. A screen is one page inside the framework's app chrome (sidebar and top bar). The page is a fixed 24-column freeform grid. Node `rect` values are grid units. The renderer maps columns to page width and uses a constant row height.

```json
{
  "version": 1,
  "id": "posts.list",
  "kind": "list",
  "resource": "Post",
  "title": "Posts",
  "grid": { "cols": 24, "row_height": 32 },
  "nodes": [
    { "id": "search-1", "kind": "search", "rect": { "x": 1, "y": 0, "w": 8, "h": 2 }, "placeholder": "Search posts" },
    { "id": "table-1", "kind": "table", "rect": { "x": 1, "y": 3, "w": 22, "h": 14 } }
  ]
}
```

Node kinds for v1: `heading`, `text`, `field`, `button`, `search`, `table`, `divider`. Reserved button actions: `new_record`, `save_record`, `delete_record`, `back`, `refresh`. Any other action name is a custom Rust action; a missing action must show a visible error, not panic.

`.list` screens edit a record by opening `<resource>.edit` and create through `<resource>.new`. Clicking a table row opens the edit screen for that row.

## Grid and freeform editing rules

- 24 columns, 32 px row height, origin at the top-left of the page content.
- Node minimum sizes by kind: heading `4x1`, text `3x1`, field `4x2`, button `3x2`, search `4x2`, table `8x4`, divider `2x1`.
- Moves and resizes clamp to the grid. Nodes may overlap (freeform), but the builder snaps to grid cells.
- Undo/redo is part of the builder state layer, not GPUI.

## Performance targets (proposed; verify in spike/bench)

| Check | Target |
|---|---|
| Cold start to window | under 300 ms |
| Idle memory | under 100 MB |
| Search across 100,000 rows | first results under 50 ms |
| Scroll | 60 fps minimum |
| Save edit to visible result | under 30 ms |
| Screen file reload | under 200 ms |

## Required headings for every roadmap section

1. `## 1.0 scope`
2. `## Design`
3. `## Contracts` (concrete JSON, Rust types, or command shapes)
4. `## Implementation plan` (cards with file ownership and dependencies)
5. `## Acceptance checks` (commands and expected results)
6. `## Risks and open questions`

## Research wave ownership

- `docs/roadmap/01-core-and-authoring.md` — core, schema, CLI, codegen, project layout, hot reload, custom actions.
- `docs/roadmap/02-data.md` — SQLite, migrations, repository API, FTS5, validation, benchmarks.
- `docs/roadmap/03-ui-runtime.md` — exact GPUI 0.3 patterns, widgets, renderer, app shell, hot reload.
- `docs/roadmap/04-studio-builder.md` — freeform builder state, interactions, property panel, undo/redo, save flow.
- `docs/roadmap/05-quality-and-release.md` — 1.0 definition of done, test matrix, perf measurement, docs, release.

No research card may edit `00-outline.md`, `Cargo.toml`, or another card's file.
