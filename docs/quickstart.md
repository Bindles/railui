# Quick start

This guide builds a small Posts app with railui, edits its layout in Studio,
and builds a release binary. Run the commands from the railui checkout unless
a step says otherwise.

## 1. Build the CLI

```bash
cargo build -p railui-cli
export PATH="$PWD/target/debug:$PATH"
```

`railui --help` lists the commands. `railui --version` prints `railui 1.0.0`.

The development machine used Rust 1.100.1 on Linux Wayland. You need a C
compiler, `pkg-config`, fontconfig, Wayland or X11, xkbcommon, and Vulkan
development libraries for GPUI. SQLite is bundled.

## 2. Create a project

Create the project outside the railui checkout so Cargo does not treat it as
part of the framework workspace.

```bash
railui new /tmp/railui-shop --framework-path "$PWD"
cd /tmp/railui-shop
```

The target path must not exist or must be empty. `new` writes files and prints
`Created /tmp/railui-shop`. It does not run Cargo or Git.

The command creates:

```text
/tmp/railui-shop/
  .gitignore
  Cargo.toml
  README.md
  schema.json
  migrations/.gitkeep
  screens/.gitkeep
  src/main.rs
  src/actions.rs
  src/generated/mod.rs
  src/generated/models.rs
```

`--framework-path` points at the railui checkout. If it is relative, Cargo
resolves it from the new project folder. By default the generated `Cargo.toml`
records a path dependency on `crates/railui-runtime`, so keep the railui source
tree available while you build the project. Pass `--vendor` to copy the four
framework crates (`railui-core`, `railui-data`, `railui-ui`, and
`railui-runtime`) into `vendor/railui/crates` and use the relative path
`vendor/railui/crates/railui-runtime` instead; the project can then build
without the railui source checkout. Cargo still resolves the framework's
crates.io dependencies, such as GPUI, through the local cache or network.

`--name <package>` sets the Cargo package name. The default comes from the
target folder name.

## 3. Generate a resource

Run this inside `/tmp/railui-shop`:

```bash
railui generate resource Post title:text:required:searchable \
  body:long_text:searchable published:boolean:default=false
```

The field spec grammar is:

```text
<name>:<type>[:required][:unique][:searchable][:in_list|:no_list][:weight=<n>][:references=<Resource>][:display=<field>][:default=<json>]
```

`required` is explicit. A field without `required` is optional. Supported
types are `text`, `long_text`, `integer`, `float`, `boolean`, and `datetime`.
`:weight=<n>` sets a searchable field's ranking weight (default `1.0`).
`:references=<Resource>` and `:display=<field>` define a single-valued relation
on an integer field and choose its joined display field; see
[relations.md](relations.md). Add `--soft-delete` to `generate resource` to
enable trash and restore for that resource; see [soft-delete.md](soft-delete.md).
`default=` takes a JSON value and must be last
in a field spec. Use `--table categories` when the automatic plural is wrong.
See [search.md](search.md) for weighted ranking and CJK search routing.

The command adds the resource to `schema.json` and creates:

- `migrations/0001_create_posts.sql` (the next `NNNN` number on later runs)
- `screens/posts.list.json`
- `screens/posts.new.json`
- `screens/posts.edit.json`
- an updated `src/generated/models.rs` with a generated `Post` struct

It also updates `src/generated/mod.rs` if needed. Existing screens and
migrations are never overwritten. Running the same resource command again
fails with `error[RAILUI_RESOURCE_EXISTS]` and exit code 1.

The generated screens pass validation. A list screen gets a search node when
the resource has searchable fields, a New Post button, and a table. New and
edit screens get a heading, one field node per field, and Save/Back buttons.
The edit screen also gets Delete.

## 4. Run the app

```bash
railui dev
```

`dev` regenerates `src/generated/models.rs`, prints what reloads live and what
needs a restart, then runs `cargo run` in the project. The first build compiles
the generated app and its dependencies and can take a little time.

The window opens on the Posts list. The app has a sidebar with one entry for
each resource and a table of rows. You can:

- Search in the search box. Results use SQLite full-text search, weighted by
  each searchable field's `search_weight`, with CJK substring support. Click a
  column header to sort by that column instead of relevance.
- Click column headers to sort.
- Scroll through the table. Only visible rows are drawn.
- Click **New Post** to open the create form.
- Click a table row to open the edit form.
- Save, delete (click Delete twice to confirm), or go back.
- For a resource generated with `--soft-delete`, the list header shows a
  **Trash** toggle. Delete moves an active row to trash with the notice
  `Moved to trash`; open a trashed row to see a banner and **Restore** button.
  Delete on a trashed row requires a second click and purges it permanently.

On first start, the runtime opens `railui.db` in the project folder and
applies pending files from `migrations/`.

## 5. Edit screens in Studio

Leave `railui dev` running and open a second terminal in `/tmp/railui-shop`.
Add the checkout's `target/debug` folder to `PATH` in that terminal the same way
as in step 1, then run:

```bash
railui studio --screen posts.list
```

Studio opens a single window with a screen list, a component palette, a
24-column canvas, layers, and an inspector. Click a node to select it. Drag
it to move it. Drag the east, south, or south-east handle to resize it.
Choose a component in the palette to add it at the first free grid slot. Edit
labels, bindings, and actions in the inspector. Use Undo and Redo as needed.

Press **Save**. Studio validates the screen and writes
`screens/posts.list.json` atomically. The running `railui dev` window watches
screen files by content hash and reloads the valid screen without a restart.
Same-size rewrites are detected even when the modification time does not
change. Studio has keyboard shortcuts: Ctrl+S saves, Ctrl+Z undoes,
Ctrl+Shift+Z or Ctrl+Y redoes, Delete or Backspace deletes the selected node,
and Escape cancels a drag or clears the selection. While a text input is
focused, only Ctrl+S is handled as a shortcut so typing and text editing work
normally. The toolbar and inspector buttons remain available.

If the saved file is invalid, Studio keeps the diagnostics visible and does
not write. If another program changes the screen file while you have unsaved
edits, Studio shows a conflict with **Overwrite** and **Discard** choices.
Studio also writes automatic recovery snapshots while edits are dirty and
shows a Save & Close / Discard & Close / Cancel prompt if you close with
unsaved edits. The left panel can create missing default screens, rename a
screen title, delete a screen (not the last one), add a resource or field, and
rename a resource table (which moves its default screen files and ids) through
the **Schema** section; schema changes write migrations and models, so run
`railui migrate` and restart the app. See [studio.md](studio.md).

See [docs/studio.md](studio.md) for the full builder guide and
[docs/hot-reload.md](hot-reload.md) for reload behavior and limits.

## 6. Change a schema label or add a field

Labels are edited in `schema.json`:

```json
{ "name": "title", "type": "text", "label": "Post title", "required": true, "searchable": true }
```

Restart `railui dev` to load a changed `schema.json`; schema files are not
hot-reloaded. While the app is running, a schema change shows a restart notice
and is not applied to the open window.

To add a field to an existing resource, you can use **+ Field** in Studio's
**Schema** panel, or run `railui generate resource ... --alter` with the full
desired field list (existing fields plus the new one):

```bash
railui generate resource Post \
  title:text:required:searchable \
  body:long_text:searchable \
  published:boolean:default=false \
  summary:text:searchable \
  --alter
```

This writes `migrations/NNNN_alter_posts.sql`, saves `schema.json`, and
regenerates the typed models. The migration adds columns, updates unique
indexes, and rebuilds or drops both FTS5 indexes (normal and CJK) when the
searchable fields change. A weight-only change updates `schema.json` without a
migration; omitting `:weight=` keeps an existing non-default weight, and
`:weight=1` resets it. Existing labels are preserved. Screens are not edited,
so add a field node in Studio or edit the screen JSON to show the new field. A new required field needs a default,
for example `summary:text:required:default='""'`. A new unique field cannot use
a non-null default; leave it optional without a default and fill unique values
first. Adding a unique index to an existing field requires distinct stored
values. Dropping fields and changing `type`, `required`, or `default` on an
existing field are refused; those need a hand-written migration.

To add a relation to an existing resource, create the target resource first
and then add an optional integer relation field with `--alter` (pass any
fields you added earlier too, such as `summary` here):

```bash
railui generate resource Author name:text:required email:text
railui generate resource Post \
  title:text:required:searchable \
  body:long_text:searchable \
  published:boolean:default=false \
  summary:text:searchable \
  author:integer:references=Author:display=name \
  --alter
```

The target must exist before the referencing resource is validated. Without
`:display=`, the target's first `text` or `long_text` field is used. List
tables show the joined author name; edit forms still take the numeric id, and
deleting an Author that a Post references is refused. A new relation field
must be optional without a default (`RAILUI_ALTER_RELATION_ADD`); changing
`references` on an existing field is refused, while changing only `:display=`
updates `schema.json` without a migration. For a display-only change you can
omit `:references=`, for example `author:integer:display=email --alter`; the
stored target is preserved. Omitting relation modifiers on an existing field
preserves its stored values. See [relations.md](relations.md).

To enable soft delete on a new or existing resource, add `--soft-delete`
(`--alter --soft-delete` with the full field list for an existing resource):

```bash
railui generate resource Post \
  title:text:required:searchable \
  body:long_text:searchable \
  published:boolean:default=false \
  summary:text:searchable \
  author:integer:references=Author:display=name \
  --alter --soft-delete
```

The migration adds nullable `deleted_at` and `restored_at` columns and rebuilds
unique indexes as partial indexes. Omitting `--soft-delete` on `--alter`
preserves an existing soft-delete setting; the generator does not disable it.
Rows deleted from the runtime move to trash and can be restored or purged. See
[soft-delete.md](soft-delete.md).

Adding a new resource uses `railui generate resource ...` without `--alter`.
The generator writes the next migration and the default screens.

Apply pending migrations to an existing database with `railui migrate`:

```bash
railui migrate
```

## 7. Add a custom action

Edit `src/actions.rs`:

```rust
use railui_runtime::{ActionContext, ActionOutcome, ActionRegistry};

pub fn register(registry: &mut ActionRegistry) {
    registry.register("posts.archive", |ctx: &ActionContext<'_>| {
        let resource = ctx.resource_name.unwrap_or("none");
        Ok(ActionOutcome::Message(format!("Archive requested for {resource}")))
    });
}
```

Then add a Button node in Studio with label `Archive` and action
`posts.archive`, and save. A custom Rust change needs a restart of
`railui dev`, because only screen files reload in 1.0. Built-in actions start
with `new_record`, `save_record`, `delete_record`, `back`, and `refresh`.

For slow work or database access, register an async action instead. It runs
on a worker thread and can open the project repository:

```rust
use railui_runtime::{ActionOutcome, ActionRegistry};

pub fn register(registry: &mut ActionRegistry) {
    registry.register_async("posts.count", |task| async move {
        let repo = task.open_repository().map_err(|err| err.to_string())?;
        let result = repo
            .list("Post", &railui_runtime::ListQuery::default())
            .map_err(|err| err.to_string())?;
        Ok(ActionOutcome::Message(format!("{} posts", result.total)))
    });
}
```

See [docs/actions.md](actions.md) and [docs/hot-reload.md](hot-reload.md).

## 8. Build a release binary

```bash
railui build --release
```

This runs `cargo build --release` in `/tmp/railui-shop`. The binary is
`target/release/railui-shop`. At startup it resolves its project folder from
`RAILUI_PROJECT_DIR` when set, then from the current directory, then from the
binary directory, looking for `schema.json` in each directory and up to 8
ancestor levels. Keep `schema.json`, `screens/`, `migrations/`, and `railui.db`
together; a copied binary alone is not a standalone app. To ship a portable
app folder, keep the binary inside or beside the project folder, or set
`RAILUI_PROJECT_DIR` to the project folder. Use `railui new --vendor` so the
project build does not need the railui source checkout.

Check the project setup at any time with:

```bash
railui doctor
```

Measure the SQLite search path with 100,000 seeded rows in a temporary
database:

```bash
railui bench --rows 100000 --queries 30
```

The output is JSON with median and p95 timings in milliseconds.

## Next steps

- [CLI reference](cli.md)
- [Schema format](schema-format.md)
- [Relations and joined display](relations.md)
- [Screen format](screen-format.md)
- [Studio guide](studio.md)
- [Custom actions](actions.md)
- [Architecture](architecture.md)
- [Hot reload](hot-reload.md)
- [Limitations](limitations.md)
