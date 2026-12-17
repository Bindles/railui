# Actions

Buttons run actions. A button node has a `label` and an `action` name. railui
has five built-in actions and supports custom actions written in Rust.

## Built-in actions

| Action | Works on | Behavior |
|---|---|---|
| `new_record` | list | Opens `<table>.new` for the screen's resource. |
| `save_record` | new, edit | Reads the form, validates, inserts or updates the row, then opens the list. Validation errors stay on the form. |
| `delete_record` | edit | First click arms a confirmation. Second click deletes the row and opens the list. |
| `back` | any | Opens the resource list. |
| `refresh` | any | Reloads the current list or record from SQLite. |

Built-in actions take precedence over custom actions. Do not register those
names.

Form screens need at least one `save_record` button. The generated new and
edit screens have Save, Back, and (on edit) Delete buttons.

When a save fails, the runtime shows the message in a banner. Field-level
messages show in red in the matching field's label row. Some examples:

- Empty required field.
- Wrong number format in an integer or float field.
- Invalid datetime text. Use RFC 3339, for example
  `2026-12-16T10:30:00Z`.
- Duplicate value in a unique field.

## Custom actions

Register custom actions in `src/actions.rs` in your generated project:

```rust
use railui_runtime::{ActionContext, ActionOutcome, ActionRegistry};

pub fn register(registry: &mut ActionRegistry) {
    registry.register("posts.archive", |ctx: &ActionContext<'_>| {
        let resource = ctx.resource_name.unwrap_or("none");
        let id = ctx
            .record_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "none".to_string());
        Ok(ActionOutcome::Message(format!(
            "Archive requested for {resource} #{id}"
        )))
    });
}
```

`src/main.rs` creates the registry and passes it to the runtime:

```rust
mod actions;

fn main() {
    let mut registry = railui_runtime::ActionRegistry::new();
    actions::register(&mut registry);
    railui_runtime::run_project_default(registry);
}
```

`run_project_default` resolves the project folder at runtime from
`RAILUI_PROJECT_DIR`, the current directory, or the executable directory (each
directory search checks up to 8 ancestor levels). The old
`railui_runtime::run_project(project_dir, registry)` entry point still exists
when an app needs to pass a path explicitly.

After you change Rust code, restart `railui dev`. Screen files reload live;
Rust code does not in 1.0. A Rust generation hot swap is a roadmap candidate,
not part of this release; see [hot-reload.md](hot-reload.md).

### Repository access

Both `ActionContext` and `ActionTask` have `open_repository()`. It returns a
`railui_runtime::Repository` connection to `<project>/railui.db` with the
loaded schema. The runtime applies migrations at startup. Actions do not apply
migrations. Each call opens a separate SQLite connection; WAL mode and the busy
timeout let it share the database with the running window. `railui_runtime`
re-exports the data types that actions need: `Repository`, `Record`,
`ListQuery`, `ListResult`, `Page`, `Sort`, `SortDir`, `DataError`,
`FieldError`, `FieldErrorCode`, `MigrationReport`, and `MigrationStatus`.

### Async actions

Sync actions run on the UI thread. Keep them short. For database work or other
slow work, use `register_async`. The handler gets an owned `ActionTask` and
returns a future. The runtime runs the future on GPUI's background executor
(worker threads), so the window stays responsive. It applies the returned
`ActionOutcome` on the UI thread.

```rust
use railui_runtime::{ActionOutcome, ActionRegistry};

pub fn register(registry: &mut ActionRegistry) {
    registry.register_async("posts.count", |task| async move {
        let resource = task
            .resource_name
            .clone()
            .unwrap_or_else(|| "Post".to_string());
        let repo = task
            .open_repository()
            .map_err(|err| err.to_string())?;
        let result = repo
            .list(&resource, &railui_runtime::ListQuery::default())
            .map_err(|err| err.to_string())?;
        Ok(ActionOutcome::Message(format!(
            "{} {}",
            result.total, resource
        )))
    });
}
```

The runtime shows `Running <action>...` until the action finishes. An async
action that returns `Refresh` reloads the current screen and discards unsaved
form edits; save first if you changed other fields. If you start another
action, move to another screen, or a successful screen reload happens first,
the runtime ignores the old result. The background work is not cancelled.
There is no progress bar or cancel button. To reuse a shared helper that takes
`&ActionContext`, call `task.context()` inside the async block.

### Add a button

Add a button node in Studio, or edit a screen file. Set the action to your
custom name:

```json
{
  "id": "archive-1",
  "kind": "button",
  "rect": { "x": 1, "y": 20, "w": 8, "h": 2 },
  "label": "Archive",
  "action": "posts.archive"
}
```

Action names use lowercase snake_case, optionally with one dot:
`^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)?$`. For example `posts.archive` or
`rebuild_index`.

### `ActionContext` and `ActionTask`

A sync action receives:

```rust
pub struct ActionContext<'a> {
    pub project_dir: &'a Path,
    pub schema: &'a Schema,
    pub resource_name: Option<&'a str>,
    pub record_id: Option<i64>,
}
```

An async action receives an owned task:

```rust
pub struct ActionTask {
    pub project_dir: PathBuf,
    pub schema: Schema,
    pub resource_name: Option<String>,
    pub record_id: Option<i64>,
}
```

- `project_dir`: the project folder.
- `schema`: the loaded schema.
- `resource_name`: the resource `name` (for example `Post`) on resource
  screens; `None` on non-resource screens.
- `record_id`: `Some(id)` on edit screens; `None` on list and new screens.

Both types have `open_repository()` for database access. `ActionTask::context()`
borrows the task as an `ActionContext` so sync and async handlers can share
helpers. Use `ActionOutcome` to ask the runtime to refresh data or open a
screen. A sync handler runs on the UI thread. An async handler runs on GPUI's
background executor and returns its outcome to the UI thread.

### `ActionOutcome`

```rust
pub enum ActionOutcome {
    Stay,
    Refresh,
    OpenScreen(String),
    Message(String),
}
```

| Outcome | Result |
|---|---|
| `Stay` | Keep the current screen and data. |
| `Refresh` | Reload the current list or record. |
| `OpenScreen(id)` | Open a screen by id, for example `posts.list`. |
| `Message(text)` | Show a notice banner with `text`. |

Return `Err(message)` to show an error banner. The action must not panic. A
missing screen id or other runtime error is shown in a banner.

### Missing actions

Screen validation accepts any valid custom action name. If a button names an
action that is not registered when clicked, the runtime shows:

```text
Unknown action: <name>
```

It does not change data and does not crash. Check the spelling of the action
and that `actions::register` registers the same name.

### Custom action checklist

1. Register the action in `src/actions.rs` with the exact name used by the
   button.
2. Add a button node and set its action in Studio's inspector or in the
   screen JSON.
3. Save the screen.
4. Restart `railui dev` if you changed Rust code (screen-only edits reload
   live; see [hot-reload.md](hot-reload.md)).
5. Click the button and check the banner or data result.
