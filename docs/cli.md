# CLI reference

The `railui` command creates projects, generates resources, runs apps, opens
Studio, and manages local data.

```text
railui --version
railui --help
```

`--help` prints usage and exits 0. `--version` prints `railui 1.0.0` and exits
0.

## Commands

```text
railui new <PATH> [--name <package>] [--framework-path <dir>]
railui generate resource <Name> <field>... [--table <table>] [--project <dir>]
railui generate [--project <dir>]
railui dev [--project <dir>] [--release]
railui studio [--project <dir>] [--screen <id>]
railui migrate [--project <dir>]
railui build [--project <dir>] [--release]
railui doctor [--project <dir>]
railui bench [--project <dir>] [--rows <n>] [--queries <n>]
```

Project commands use the current directory when `--project` is omitted, and
require `<dir>/schema.json`.

### `railui new`

```text
railui new <PATH> [--name <package>] [--framework-path <dir>]
```

Creates a new railui project.

- `<PATH>` must not exist, or must be an empty directory. Existing files are
  never overwritten.
- `--name` sets the Cargo package name. The default is the target folder name,
  sanitized for Cargo.
- `--framework-path` points at the railui checkout. The generated
  `Cargo.toml` records a path dependency on
  `<framework-path>/crates/railui-runtime`. A relative path resolves from the
  new project folder. The default is the framework root recorded when the CLI
  was built.

The command writes `.gitignore`, `Cargo.toml`, `README.md`, `schema.json`,
`migrations/.gitkeep`, `screens/.gitkeep`, `src/main.rs`, `src/actions.rs`,
`src/generated/mod.rs`, and `src/generated/models.rs`. It does not run Cargo
or Git. It prints `Created <PATH>`.

Run it from your railui checkout and put the new project outside that
checkout:

```bash
railui new /tmp/railui-shop --framework-path "$PWD"
```

### `railui generate resource`

```text
railui generate resource <Name> <field>... [--table <table>]
```

Adds a resource to `schema.json` and generates its table migration, default
screens, and Rust models.

Field spec grammar:

```text
<name>:<type>[:required][:unique][:searchable][:in_list|:no_list][:default=<json>]
```

- Types: `text`, `long_text`, `integer`, `float`, `boolean`, `datetime`.
- `:required` marks the field required. Without it, the field is optional.
- `:unique` adds a uniqueness rule; `:searchable` adds the field to the FTS5
  search index (text types only).
- `:in_list` / `:no_list` controls the default table columns. `in_list`
  defaults to true, except for `long_text` which defaults to false.
- `:default=<json>` sets a JSON default, for example `:default=false`,
  `:default=0`, or `:default='"draft"'`.
- Labels are not set on the command line; edit `label` in `schema.json`.

`--table <table>` overrides the automatic table name. The default is the
singular resource name in snake_case with `s` appended, so `Post` becomes
`posts`. Use `--table categories` for `Category`.

Example:

```bash
railui generate resource Post \
  title:text:required:searchable \
  body:long_text:searchable \
  published:boolean:default=false
```

The command:

1. Loads and validates `schema.json` before writing anything.
2. Rejects a duplicate resource name or table with exit code 1.
3. Appends the resource.
4. Writes `migrations/NNNN_create_<table>.sql` using the next four-digit
   number, starting at `0001`.
5. Saves `schema.json`.
6. Creates `screens/<table>.list.json`, `<table>.new.json`, and
   `<table>.edit.json` only when those files do not exist.
7. Rewrites `src/generated/models.rs` and `src/generated/mod.rs` when they
   change.

Existing screens and migrations are never overwritten. Output lists each
created, updated, or skipped path. Running it from the project folder:

```bash
railui generate resource Post title:text:required:searchable
```

### `railui generate`

```text
railui generate
```

Validates `schema.json` and regenerates `src/generated/models.rs` and
`src/generated/mod.rs`. Files are written only when their bytes change. This
command does not touch screens or migrations.

Use it after you edit `schema.json` by hand. Restart the app after a schema
change; schema files are not hot-reloaded.

### `railui dev`

```text
railui dev [--project <dir>] [--release]
```

Runs `generate`, then runs `cargo run` in the project folder. With `--release`,
it runs `cargo run --release`. Standard input and output pass through to
Cargo and the app.

The app watches `screens/*.json` by content hash and reloads valid screen
edits without a restart. This detects same-size rewrites even when the
modification time does not change. Invalid edits keep the last good screens
and show an error banner. A Rust, migration, `schema.json`, or `Cargo.toml`
change needs a restart of this command. See [hot-reload.md](hot-reload.md).

Runtime environment switches:

| Variable | Effect |
|---|---|
| `RAILUI_NO_WATCH=1` | Disables screen polling. |
| `RAILUI_START_SCREEN=<id>` | Opens a screen id such as `posts.list` at startup. |
| `RAILUI_TRACE=1` | Prints first-render timing and one line per screen reload attempt to standard error. The reload line measures reload work, not write-to-repaint latency. |

### `railui studio`

```text
railui studio [--project <dir>] [--screen <id>]
```

Opens the Studio screen builder for the project. `--screen` selects a screen
id such as `posts.list`. If it is omitted, Studio restores the last screen
from `.railui/studio.json`, then falls back to the first screen sorted by id.

The CLI launches the `railui-studio` binary next to itself. If that binary is
missing, it tries
`cargo run -p railui-studio --manifest-path <framework-root>/Cargo.toml -- <dir> [--screen <id>]`.
The fallback builds Studio from the framework source tree and takes a little
time on the first run. If the binary cannot be launched, the command exits 3.

Studio edits screens only. It does not edit `schema.json`, create screens, or
rename files. See [studio.md](studio.md).

### `railui migrate`

```text
railui migrate [--project <dir>]
```

Applies pending SQL files from `migrations/` to `<project>/railui.db` in
ascending file name order. Each migration runs in one transaction and is
recorded in `railui_migrations` with its SHA-256 checksum.

Migration file names must match `NNNN_name.sql`, for example
`0001_create_posts.sql`. An applied migration whose file has changed fails
with a checksum error before any new migration runs. railui 1.0 has no down
migrations; add a new migration instead.

The runtime applies migrations automatically when it opens the project.
Use this command to migrate without opening a window or to test migrations.

### `railui build`

```text
railui build [--project <dir>] [--release]
```

Runs `cargo build` in the project folder, adding `--release` when requested.
The build uses the project's `Cargo.toml`. Non-zero Cargo exit codes pass
through.

The generated binary reads the project folder recorded at compile time
(`CARGO_MANIFEST_DIR`) for `schema.json`, screens, migrations, and
`railui.db`. Keep that folder with the binary.

### `railui doctor`

```text
railui doctor [--project <dir>]
```

Checks the project setup and reports problems. It checks that the project
files exist, validates `schema.json` and the screen files, and checks the
local database and migration state. It is read-only: it does not create
`railui.db` and does not apply migrations. If the database does not exist yet,
it reports that and exits 0. If migrations are pending or an applied migration
file changed, it reports the problem and exits 1; run `railui migrate` to
apply pending files. It exits 0 when all checks pass. A missing project or
unreadable path exits 3.

### `railui bench`

```text
railui bench [--project <dir>] [--rows <n>] [--queries <n>]
```

Runs the SQLite benchmark in a temporary database. It does not open a window
and does not change the project database. It seeds `--rows` deterministic rows,
builds the search index, and times `--queries` searches.

It prints one JSON object to standard output:

```json
{
  "rows": 100000,
  "queries": 30,
  "median_ms": 0.4,
  "p95_ms": 1.2,
  "min_ms": 0.2,
  "max_ms": 2.0,
  "samples_ms": [0.3, 0.4, 0.4]
}
```

Numbers above are an example of the shape, not measured results. See
[limitations.md](limitations.md) for what these timings do and do not prove.

Example:

```bash
railui bench --rows 100000 --queries 30
```

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success. |
| `1` | Validation or user error: bad schema or screen, duplicate resource, invalid field spec, failed migration, failed build or check. |
| `2` | CLI usage error: unknown command, missing argument, unknown flag. |
| `3` | Environment or I/O error: missing project files, unreadable or unwritable path, missing `cargo`, failed process launch. |

`railui build` passes through the non-zero exit code from Cargo when Cargo
fails. `railui dev` also passes through the child process exit code.

Errors print to standard error. Validation errors use
`error[CODE] path: message`, for example:

```text
error[RAILUI_RESOURCE_EXISTS] schema.json: resource `Post` already exists
```

`bench` writes its JSON result to standard output. Other commands print short
human-readable status lines.
