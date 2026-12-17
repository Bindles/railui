# 01 — Core types and authoring

Labels: **verified** = checked in this workspace or toolchain; **decision** = normative choice; **estimate** = not measured. This section follows `docs/roadmap/00-outline.md`; gaps in the outline are closed as decisions below.

## 1.0 scope

**In scope (decision):** JSON project files, `railui-core` schema/screen types and validation, grid operations, `railui-codegen` for project scaffolding and resource generation, the `railui` CLI for authoring commands, deterministic typed Rust models, and in-app screen hot reload rules that the runtime must follow. A user can run `railui new`, `railui generate resource`, get a working native CRUD app, add custom actions in Rust, and edit screens in `railui studio`.

**Out of scope for 1.0 (decision):** schema editing in the builder, relations/foreign keys, per-resource schema files, field edits through `generate` (only table creation is generated), remote plugin loading, generated HTTP servers. Multiple screens with the same `(resource, kind)` are not supported; one list, one new form, and one edit form per resource.

**Done when (decision):** the walkthrough in this file runs with exit 0, `cargo test -p railui-core -p railui-codegen -p railui-cli` passes, generated code is byte-stable across runs, and generated default screens pass `validate_screen`.

## Design

- `schema.json` and `screens/*.json` are the source of truth. Generated Rust is disposable output with a marker header.
- `railui-core` has no GPUI and no SQLite. It parses and validates JSON, owns grid math, and provides file helpers used by the runtime, codegen, and studio.
- `railui-codegen` owns templates, default-screen generation, migration SQL text, and typed model text. It writes atomically (same-directory temp file plus rename) and never overwrites user-owned files except `src/generated/models.rs` and `src/generated/mod.rs`.
- Generated apps are normal Cargo packages that depend on `railui-runtime` by path. For 1.0 the framework is used from this checkout, so `railui new` records the framework root in `Cargo.toml` (default: workspace root baked into the CLI at compile time; override with `--framework-path` or `RAILUI_FRAMEWORK_PATH`).
- `railui dev` regenerates typed models, then runs the project with `cargo run`. The app itself watches screen files; the CLI does not run a server.
- Hot reload only reloads screens. Schema changes need a restart; pending migrations are applied by the runtime data layer or `railui migrate`.
- Fixed grid for v1: 24 columns, 32 px rows. Invalid files are rejected before the app opens a window; invalid hot-reload edits keep the last good screens and show an error banner.

## Contracts

### Project layout (`railui new shop`, decision)

```text
shop/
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

`Cargo.toml`: package name from `--name` or sanitised directory basename; `edition = "2024"`; `serde = { version = "1", features = ["derive"] }`; `railui-runtime = { path = "<framework-root>/crates/railui-runtime" }`. The generated example `examples/shop` is a workspace member and uses `path = "../../crates/railui-runtime"`.

`src/main.rs`:

```rust
mod actions;

fn main() {
    let mut registry = railui_runtime::ActionRegistry::new();
    actions::register(&mut registry);
    railui_runtime::run_project(env!("CARGO_MANIFEST_DIR"), registry);
}
```

`src/actions.rs` is user-owned. `new` writes a compilable stub:

```rust
use railui_runtime::ActionRegistry;

pub fn register(_registry: &mut ActionRegistry) {
    // Example:
    // _registry.register("posts.hello", |ctx| {
    //     Ok(railui_runtime::ActionOutcome::Message(
    //         format!("resource={:?}", ctx.resource_name())
    //     ))
    // });
}
```

### Schema (`schema.json`)

See `00-outline.md` for the JSON example. Added rules (decision):

- `version` must be `1`. `resources` may be empty for a new project.
- `Resource.name` is PascalCase (`^[A-Z][A-Za-z0-9]*$`); `table` and field names are snake_case (`^[a-z][a-z0-9_]*$`). Field names `id`, `created_at`, `updated_at` are reserved. A resource needs at least one declared field, no duplicate fields, no duplicate tables, and no duplicate resource names.
- `searchable` is allowed only on `text` and `long_text`. A `default` must match the field type: string for text/long_text/datetime, integer for integer, number for float, boolean for boolean. Defaults are optional.
- `in_list` defaults to `true` except `long_text`, which defaults to `false`. `required`, `unique`, and `searchable` default to `false`. `label` defaults to title-cased field name.

```rust
// railui-core::schema
pub struct Schema { pub version: u32, pub resources: Vec<Resource> }
pub struct Resource { pub name: String, pub table: String, pub fields: Vec<Field> }
pub struct Field {
    pub name: String,
    #[serde(rename = "type")] pub ty: FieldType,
    pub required: bool,
    pub unique: bool,
    pub searchable: bool,
    pub in_list: bool,
    pub label: Option<String>,
    pub default: Option<serde_json::Value>,
}
pub enum FieldType { Text, LongText, Integer, Float, Boolean, DateTime }
impl FieldType { pub fn sql_type(self) -> &'static str; } // TEXT, INTEGER, REAL
impl Schema {
    pub fn from_json_str(s: &str) -> Result<Schema, Vec<ValidationError>>;
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error>;
    pub fn resource(&self, name: &str) -> Option<&Resource>;
}
pub fn validate_schema(schema: &Schema) -> Result<(), Vec<ValidationError>>;
pub fn resource_name_to_table(name: &str) -> String; // snake_case + "s"; --table overrides
```

`Field` uses a custom deserializer so omitted `in_list` resolves from the field type. All JSON structs use `#[serde(deny_unknown_fields)]`.

### Screen document (`screens/<table>.<list|new|edit>.json`)

`ScreenKind` is `list`, `new`, or `edit`. `new` and `edit` are form screens. The file name and `id` must be `<resource.table>.<kind>`; this guarantees one screen per resource and kind and makes runtime lookup deterministic. The screen JSON matches the outline example. Node bodies use a serde tag plus flattened fields:

```rust
// railui-core::screen
pub struct ScreenDoc {
    pub version: u32,
    pub id: String,
    pub kind: ScreenKind,
    pub resource: String,
    pub title: String,
    pub grid: Grid,
    pub nodes: Vec<Node>,
}
pub struct Grid { pub cols: u32, pub row_height: f32 }
pub enum ScreenKind { List, New, Edit }
pub struct Node { pub id: String, pub rect: Rect, #[serde(flatten)] pub body: NodeBody }
pub enum NodeBody {
    Heading { text: String },
    Text { text: String },
    Field { field: String, label: Option<String> },
    Button { label: String, action: String },
    Search { placeholder: Option<String> },
    Table { columns: Option<Vec<String>> },
    Divider,
}
```

Validation (decision): `version == 1`; grid is exactly `{cols: 24, row_height: 32}`; id/resource/kind match as above; title is non-empty; node ids are unique and match `^[a-z][a-z0-9-]*$`; rects satisfy minimum size and stay inside columns with `x >= 0`, `y >= 0`; `field` nodes reference a field on the resource; `columns`, when present, reference fields on the resource; `label` and `action` are non-empty; custom action names match `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)?$`. Reserved actions are `new_record`, `save_record`, `delete_record`, `back`, `refresh`. Unknown custom action names are allowed by validation and produce a visible runtime error when invoked. List screens need at least one `table` node; form screens need at least one `field` and one `save_record` button (decision; keeps generated apps usable and gives the builder a clear error).

```rust
impl ScreenDoc {
    pub fn from_json_str(s: &str) -> Result<ScreenDoc, Vec<ValidationError>>;
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error>;
}
pub fn validate_screen(schema: &Schema, screen: &ScreenDoc) -> Result<(), Vec<ValidationError>>;
pub fn load_schema(project_dir: &Path) -> Result<Schema, Vec<ValidationError>>;
pub fn load_screen(project_dir: &Path, schema: &Schema, path: &Path) -> Result<ScreenDoc, Vec<ValidationError>>;
pub fn load_all_screens(project_dir: &Path, schema: &Schema) -> Result<Vec<ScreenDoc>, Vec<ValidationError>>; // sorted by id
```

`ValidationError { code: &'static str, path: String, message: String }` (e.g. `RAILUI_SCREEN_FIELD_UNKNOWN`, `RAILUI_SCREEN_RECT_TOO_SMALL`). Codes are stable strings; human output goes to stderr as `error[CODE] path: message`.

### Grid operations (`railui-core::grid`)

```rust
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
pub struct Size { pub w: i32, pub h: i32 }
pub const COLS: i32 = 24;
pub const ROW_HEIGHT_PX: f32 = 32.0;
pub fn min_size(kind: NodeKind) -> Size;
// heading 4x1, text 3x1, field 4x2, button 3x2, search 4x2, table 8x4, divider 2x1
pub fn clamp_rect(rect: Rect, kind: NodeKind, cols: i32) -> Rect;
```

`clamp_rect` rounds nothing; callers snap to cells first. It enforces min size, moves negative origins to 0, and pushes width/height inside `cols`. Rows are unbounded. `NodeKind` is the tag enum for `NodeBody` with `Heading`, `Text`, `Field`, `Button`, `Search`, `Table`, `Divider`.

### CLI commands (decision)

```text
railui new <PATH> [--name <package>] [--framework-path <dir>]
railui generate resource <Name> <field>... [--table <table>]
railui generate
railui dev [--project <dir>] [--release]
railui studio [--project <dir>] [--screen <id>]
railui migrate [--project <dir>]
railui build [--project <dir>] [--release]
railui doctor [--project <dir>]
railui bench [--project <dir>] [--rows <n>]
```

Field spec grammar:

```text
<name>:<type>[:required][:unique][:searchable][:in_list|:no_list][:default=<json>]
```

Example: `railui generate resource Post title:text:required:searchable body:long_text:searchable published:boolean:default=false`. `required` is explicit because the default is optional. `default=` takes a JSON literal; datetime defaults are quoted ISO-8601 strings. `label=` is not a CLI modifier; edit `schema.json` for a custom label (keeps parsing simple).

Command rules (decision):

- `new`: target must not exist or be an empty directory; creates the files above; does not run Cargo or git; prints `Created <path>`. Missing existing target files are never overwritten.
- `generate resource`: loads and validates `schema.json` first; rejects a duplicate resource name or table; appends the resource; writes a new `migrations/NNNN_create_<table>.sql` (4-digit max+1, starting `0001`); rewrites `schema.json`; creates the three default screens only when a screen file is missing; regenerates models. It never overwrites an existing screen or migration. Output reports created/updated/skipped paths.
- `generate`: validates `schema.json` and rewrites `src/generated/models.rs` and `src/generated/mod.rs` only if bytes changed. No screens or migrations are touched.
- `dev`: runs `generate`, then `cargo run` (with `--release` when asked) in the project directory; inherits stdio. The app runs in-process screen hot reload.
- `studio`: launches the `railui-studio` binary next to the CLI, or falls back to `cargo run -p railui-studio --manifest-path <framework-root>/Cargo.toml -- --project <dir> [--screen <id>]`.
- `build`: runs `cargo build` (optionally `--release`) in the project directory and propagates its exit code. `migrate`, `doctor`, and `bench` delegate to the runtime/data crates and are specified in their sections.
- Project commands resolve `--project` (default `.`) and require `<dir>/schema.json`. Exit codes: `0` success, `1` validation/user error, `2` CLI usage error, `3` I/O or child-process launch error.

### Codegen API and outputs (`railui-codegen`, decision)

```rust
pub struct NewProjectOptions { pub name: String, pub dir: PathBuf, pub framework_root: PathBuf }
pub struct GenerateReport { pub created: Vec<PathBuf>, pub updated: Vec<PathBuf>, pub skipped: Vec<PathBuf> }
pub fn scaffold_project(opts: &NewProjectOptions) -> Result<GenerateReport, CodegenError>;
pub fn parse_field_specs(specs: &[String]) -> Result<Vec<Field>, Vec<ValidationError>>;
pub fn generate_resource(project_dir: &Path, resource: Resource) -> Result<GenerateReport, CodegenError>;
pub fn generate_models(project_dir: &Path, schema: &Schema) -> Result<GenerateReport, CodegenError>;
pub fn render_models(schema: &Schema) -> String;
pub fn render_default_screens(resource: &Resource) -> Vec<ScreenDoc>;
pub fn render_migration(resource: &Resource) -> String;
```

Generated models use `i64` for id and integer, `f64` for float, `bool` for boolean, and `String` for text/long_text/datetime. Non-required fields are `Option<T>`. Field order is system fields first (`id`, declared fields, `created_at`, `updated_at`). Example:

```rust
// @generated by railui. Do not edit. Run `railui generate`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub body: Option<String>,
    pub published: Option<bool>,
    pub created_at: String,
    pub updated_at: String,
}
```

Default list screen `<table>.list.json`: title from table name, `search-1` (`x:1,y:0,w:8,h:2`), `new-1` button (`x:17,y:0,w:6,h:2`, label `New <Resource>`, action `new_record`), `table-1` (`x:1,y:3,w:22,h:14`, explicit `columns` from fields with `in_list`). Default new/edit screens: `heading-1`, one `field-N` node per field stacked from `y:2` (width 12, height 2; `long_text` height 3), then buttons: new has `save-1` and `back-1`; edit has `save-1`, `delete-1` (destructive styling handled by action), and `back-1`. All generated JSON is pretty-printed with 2 spaces and one trailing newline.

Migration SQL is generated by `render_migration` using the table/column rules from `railui-core`; it includes the table, unique indexes, and the searchable-field index objects required by the data section. It starts with `-- Generated by railui. Do not edit.` and is executed by `railui-data`; the exact FTS5 SQL is finalized with that section. Schema additions only create migrations; changing fields in 1.0 is a manual schema edit plus a hand-written migration and `railui generate`.

### Custom actions and hot reload (runtime seam, decision)

```rust
// railui-runtime (owned by runtime card; shape fixed here)
pub struct ActionContext<'a> {
    pub project_dir: &'a Path,
    pub schema: &'a Schema,
    pub resource_name: Option<&'a str>,
    pub record_id: Option<i64>,
}
pub enum ActionOutcome { Stay, Refresh, OpenScreen(String), Message(String) }
impl ActionRegistry {
    pub fn new() -> Self;
    pub fn register(&mut self, name: impl Into<String>, f: impl Fn(&ActionContext<'_>) -> Result<ActionOutcome, String> + Send + Sync + 'static);
}
```

Missing action name on a button: runtime shows a non-blocking error banner `Unknown action: <name>` and performs no data change. Built-in actions are implemented by the runtime; a `save_record` button on a form validates and writes the record. `run_project(project_dir, registry)` loads and validates everything, applies migrations, opens the GPUI window, and starts the watcher.

Hot reload contract: runtime polls `screens/*.json` metadata about every 100 ms. On a valid change it swaps the in-memory screen set and redraws within the 200 ms target. On an invalid change it keeps the last good screens and shows a red banner with the validation message until a valid reload or manual dismissal. Removed active screen: fall back to the first resource's list screen, or an empty welcome page. Schema file changes are ignored until restart. Studio must not auto-reload a screen with unsaved edits (studio section owns its reload UX).

## Implementation plan

Cards below cover only this section's code; data, UI, runtime, studio, examples, and docs have their own cards. Shared Cargo manifests and lockfile are integrator-owned.

| Card | Owns (write) | Reads only | Deliverable | Acceptance | Depends |
|---|---|---|---|---|---|
| K1 Core | `crates/railui-core/src/**`, `crates/railui-core/tests/**` | `docs/roadmap/00-outline.md`, `docs/roadmap/01-core-and-authoring.md` | Schema, screen parsing/validation, grid clamp, file loaders | `cargo test -p railui-core` passes | workspace stub |
| K2 Codegen | `crates/railui-codegen/src/**`, `crates/railui-codegen/tests/**` | K1, this doc | `scaffold_project`, `generate_resource`, models, default screens, migration text | `cargo test -p railui-codegen` passes; byte-stable output; existing screens/migrations untouched | K1 |
| K3 CLI | `crates/railui-cli/src/**`, `crates/railui-cli/tests/**` | K1, K2, data/runtime/studio docs | Binary with all CLI commands, field-spec parser wiring, exit codes | `cargo test -p railui-cli` passes; walkthrough below exits 0 | K1, K2, runtime and studio binaries available |

K1 must land first. K2 can follow immediately. K3 can start once K2 is green, but its `migrate`/`studio`/`dev` smoke tests wait for the runtime, studio, and data crates. Do not dispatch K1 and K2 in the same wave without the K1 public contract above frozen.

## Acceptance checks

1. `cargo test -p railui-core` exits 0. Tests cover: schema defaults (`in_list` for long_text, booleans), duplicate/unknown fields, invalid names, defaults type mismatch, custom and reserved actions, all seven node kinds, missing fields, min sizes, grid overflow, fixed grid rejection, and deterministic pretty JSON.
2. `cargo test -p railui-codegen -p railui-cli` exits 0. Tests run in temp dirs and never write into the repository.
3. Walkthrough from the workspace root:
   - `cargo build -p railui-cli` exits 0.
   - `./target/debug/railui new /tmp/railui-shop --framework-path "$PWD"` exits 0 and creates the file list above.
   - From `/tmp/railui-shop`, `railui generate resource Post title:text:required:searchable body:long_text:searchable published:boolean:default=false` exits 0.
   - Check: `schema.json` has one `Post` resource; `migrations/0001_create_posts.sql`, `screens/posts.list.json`, `screens/posts.new.json`, `screens/posts.edit.json`, and `src/generated/models.rs` exist; `posts.list` passes validation; `models.rs` contains the `Post` struct.
   - Re-running the same command exits 1 with `RAILUI_RESOURCE_EXISTS` and leaves all files unchanged. Re-running with an existing screen file missing leaves that file created only when absent.
   - `railui generate` twice leaves file hashes unchanged. `railui build` exits 0 for the generated project when the runtime crate exists.
4. `railui new` on a non-empty directory exits 1 and writes nothing; bad subcommand exits 2; unknown field type exits 1 and writes nothing.
5. Runtime hot-reload check (owned by runtime): edit `screens/posts.list.json` title while `railui dev` runs; new title is visible within 200 ms. Write invalid JSON; app keeps the old title and shows a banner. Remove the active screen; app falls back to the first list.
6. `cargo run -p railui-cli -- studio --project /tmp/railui-shop` eventually opens studio (checked by the studio/runtime card; CLI owner verifies the process launches and a missing studio binary gives exit 3 with a clear message).

## Risks and open questions

- **Path dependency on this checkout (decision, limitation):** generated apps point at `<framework-root>/crates/railui-runtime`, so `railui new` from an installed binary outside the repo needs `--framework-path`. Publishing crates/wheels is a 1.x task; document it in `docs/limitations.md`.
- **FTS migration split:** codegen writes migration text while data owns migration execution and FTS5 queries. The first integration must run the generated `0001` SQL against the data layer on the 100k-row fixture and fix any drift in one owner (propose data owns a pure `render_ddl` helper if drift appears).
- **Typed models are not used by the dynamic runtime:** they exist for custom actions and compile-time checks. Manual schema edits need `railui generate`; stale models are not detected by the app. `railui dev` always regenerates them.
- **Action API**: runtime may need richer context (record values, repository handle, UI callback) than the minimal shape above. Change the contract in the runtime section and at the integration gate, not separately in generated templates.
- **Strict screen invariants**: requiring a table on list screens and a save button + field on form screens simplifies runtime behavior, but a user who deletes those nodes in studio gets a validation error. Studio should prevent saving invalid screens or show the validation list clearly.
- **File watching cost**: polling every screen's metadata is simple and portable on Linux; no `notify` dependency is required for 1.0. If screen counts grow, switch to inotify in 1.x.
- **Name pluralisation:** default table names append `s`; irregular words need `--table`. Accepted limitation for 1.0.
- **Atomicity across files:** schema, migration, screens, and models are written one by one. A crash mid-generation can leave a partial set; re-running generation repairs missing screens/models, but a half-written schema must be caught by validation. The writer must validate the complete in-memory project before the first write.
