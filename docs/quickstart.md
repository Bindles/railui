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
resolves it from the new project folder. The generated `Cargo.toml` records a
path dependency on `crates/railui-runtime`, so keep the railui source tree
available while you build the project.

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
<name>:<type>[:required][:unique][:searchable][:in_list|:no_list][:default=<json>]
```

`required` is explicit. A field without `required` is optional. Supported
types are `text`, `long_text`, `integer`, `float`, `boolean`, and `datetime`.
`default=` takes a JSON value. Use `--table categories` when the automatic
plural is wrong.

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

`dev` regenerates `src/generated/models.rs`, then runs `cargo run` in the
project. The first build compiles the generated app and its dependencies and
can take a little time.

The window opens on the Posts list. The app has a sidebar with one entry for
each resource and a table of rows. You can:

- Search in the search box. Results use SQLite full-text search.
- Click column headers to sort.
- Scroll through the table. Only visible rows are drawn.
- Click **New Post** to open the create form.
- Click a table row to open the edit form.
- Save, delete (click Delete twice to confirm), or go back.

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
change. Studio 1.0 has no keyboard shortcuts; use the toolbar and inspector
buttons.

If the saved file is invalid, Studio keeps the diagnostics visible and does
not write. If another program changes the screen file while you have unsaved
edits, Studio shows a conflict with **Overwrite** and **Discard** choices.

See [docs/studio.md](studio.md) for the full builder guide and
[docs/hot-reload.md](hot-reload.md) for reload behavior and limits.

## 6. Change a schema label or add a field

Labels are edited in `schema.json`:

```json
{ "name": "title", "type": "text", "label": "Post title", "required": true, "searchable": true }
```

Restart `railui dev` to load a changed `schema.json`; schema files are not
hot-reloaded.

Adding a new field to an existing resource in 1.0 is manual:

1. Edit the field list in `schema.json`.
2. Write a new SQL file in `migrations/`, for example
   `migrations/0002_add_post_summary.sql` with `ALTER TABLE ...`.
3. Run `railui generate` to refresh the typed models.
4. Add a field node in Studio or edit the screen JSON.
5. Restart `railui dev`.

Adding a new resource is easier: use `railui generate resource ...` again.
The generator writes the next migration and the default screens.

For a new field in an existing database, use `railui migrate` to apply
pending migrations without opening the window:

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
with `new_record`, `save_record`, `delete_record`, `back`, and `refresh`. See
[docs/actions.md](actions.md) and [docs/hot-reload.md](hot-reload.md).

## 8. Build a release binary

```bash
railui build --release
```

This runs `cargo build --release` in `/tmp/railui-shop`. The binary is
`target/release/railui-shop`. It reads `schema.json`, `screens/`,
`migrations/`, and `railui.db` from the project folder recorded at build
time, so keep the project folder with the binary. A copied binary alone is
not a standalone app in 1.0.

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
- [Screen format](screen-format.md)
- [Studio guide](studio.md)
- [Custom actions](actions.md)
- [Architecture](architecture.md)
- [Hot reload](hot-reload.md)
- [Limitations](limitations.md)
