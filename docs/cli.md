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
railui new <PATH> [--name <package>] [--framework-path <dir>] [--vendor]
railui generate resource <Name> <field>... [--table <table>] [--alter] [--soft-delete] [--project <dir>]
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
railui new <PATH> [--name <package>] [--framework-path <dir>] [--vendor]
```

Creates a new railui project.

- `<PATH>` must not exist, or must be an empty directory. Existing files are
  never overwritten.
- `--name` sets the Cargo package name. The default is the target folder name,
  sanitized for Cargo.
- `--framework-path` points at the railui checkout. Without `--vendor`, the
  generated `Cargo.toml` records a path dependency on
  `<framework-path>/crates/railui-runtime`. A relative path resolves from the
  new project folder. The default is the framework root recorded when the CLI
  was built.
- `--vendor` copies the four framework crates (`railui-core`, `railui-data`,
  `railui-ui`, and `railui-runtime`) into
  `<PATH>/vendor/railui/crates/<crate>` and records the relative runtime path
  `vendor/railui/crates/railui-runtime` in `Cargo.toml`. The project can then
  build outside the railui source checkout. Cargo still resolves the
  framework's crates.io dependencies, such as GPUI, through the local cache or
  network.

The command writes `.gitignore`, `Cargo.toml`, `README.md`, `schema.json`,
`migrations/.gitkeep`, `screens/.gitkeep`, `src/main.rs`, `src/actions.rs`,
`src/generated/mod.rs`, and `src/generated/models.rs`. With `--vendor`, it
also writes the vendored crate files under `vendor/railui/crates/`. It does
not run Cargo or Git. It prints each created path and `Created <PATH>`.

Run it from your railui checkout and put the new project outside that
checkout:

```bash
railui new /tmp/railui-shop --framework-path "$PWD"
railui new /tmp/railui-shop-vendored --framework-path "$PWD" --vendor
```

### `railui generate resource`

```text
railui generate resource <Name> <field>... [--table <table>] [--alter] [--soft-delete] [--project <dir>]
```

Adds a resource to `schema.json` and generates its table migration, default
screens, and Rust models. With `--alter`, it adds or changes fields on an
existing resource instead; see [Altering an existing resource](#altering-an-existing-resource).
Add `--soft-delete` to enable trash and restore for the resource; see
[soft-delete.md](soft-delete.md).

Field spec grammar:

```text
<name>:<type>[:required][:unique][:searchable][:in_list|:no_list][:weight=<n>][:references=<Resource>][:display=<field>][:default=<json>]
```

- Types: `text`, `long_text`, `integer`, `float`, `boolean`, `datetime`.
- `:required` marks the field required. Without it, the field is optional.
- `:unique` adds a uniqueness rule; `:searchable` adds the field to the FTS5
  search index (text types only).
- `:weight=<n>` sets `search_weight` for a `:searchable` field (finite and
  greater than `0`; default `1.0`). Weighted BM25 uses it when no column sort is
  active. See [search.md](search.md).
- `:references=<Resource>` marks an `integer` field as a single-valued
  many-to-one relation to another resource. The target resource must already
  exist in `schema.json` when the command validates the full schema.
  `:display=<field>` chooses the text or `long_text` field on the target used
  for joined display; without it, the target's first text-like field is used.
  Modifiers may appear in any order before `:default=`; repeated or empty
  relation modifiers fail with `RAILUI_FIELD_SPEC`, and an unknown target or
  invalid display field fails with `RAILUI_FIELD_REFERENCES`. See
  [relations.md](relations.md).
- `:in_list` / `:no_list` controls the default table columns. `in_list`
  defaults to true, except for `long_text` which defaults to false.
- `:default=<json>` sets a JSON default, for example `:default=false`,
  `:default=0`, or `:default='"draft"'`. Put `:default=<json>` last in a spec;
  it consumes the rest of the spec as JSON.
- Labels are not set on the command line; edit `label` in `schema.json`.
  `--alter` keeps existing labels when the field specs omit them, and new
  fields get the default title-cased label.

`--table <table>` overrides the automatic table name. The default is the
singular resource name in snake_case with `s` appended, so `Post` becomes
`posts`. Use `--table categories` for `Category`.

`--soft-delete` sets `soft_delete: true` on the resource. The generated
migration adds nullable `deleted_at TEXT` and `restored_at TEXT` columns and
makes every unique index on that table partial with
`WHERE "deleted_at" IS NULL`; generated models add
`deleted_at: Option<String>` and `restored_at: Option<String>`. The flag is
only valid with `generate resource`; other commands exit with code 2.

Soft delete example:

```bash
railui generate resource Post title:text:required:searchable \
  slug:text:unique --soft-delete
```

Example:

```bash
railui generate resource Post \
  title:text:required:searchable:weight=4 \
  body:long_text:searchable \
  published:boolean:default=false
```

Relation example (create the target first):

```bash
railui generate resource Author name:text:required email:text
railui generate resource Post title:text:required \
  author:integer:references=Author:display=email
```

The generated Post migration includes a `REFERENCES "authors"("id")`
constraint on `author` and an index `railui_ix_posts_author`. Without
`:display=`, the joined display uses Author's first text-like field (`name`).

A relation field must be an `integer` and its target resource must exist. The
command:

1. Loads and validates `schema.json` before writing anything.
2. Rejects a duplicate resource name or table with exit code 1. The
   duplicate-name error points to `--alter` for adding fields.
3. Appends the resource.
4. Writes `migrations/NNNN_create_<table>.sql` using the next four-digit
   number, starting at `0001`, including unique indexes (partial when soft
   delete is enabled), relation `REFERENCES` constraints and relation
   indexes, soft-delete columns, and FTS5 objects.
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

#### Altering an existing resource

```text
railui generate resource <Name> <field>... [--table <table>] --alter [--soft-delete] [--project <dir>]
```

With `--alter`, the command updates an existing resource. Pass the full desired
field list: all existing fields plus any new fields. Existing fields keep
stored labels and generated screens are left untouched. If the resource uses
a custom table, pass the same `--table` value; changing the table is refused.

Supported changes:

- Add fields of any type. A new `:required` field needs a `:default=<json>`
  value, because SQLite must fill existing rows. New fields may be searchable
  or unique. A new unique field cannot have a non-null default (all existing
  rows would get the same value); leave it optional without a default, fill
  unique values, then add the index in a later alter.
- Add relation fields. A new field with `:references=<Resource>` must be
  optional and must not have a `:default=<json>` value; existing rows get
  `NULL`. The migration adds the column with its `REFERENCES` clause and a
  `railui_ix_<table>_<field>` index. Adding a required relation or a relation
  with a default is refused with `RAILUI_ALTER_RELATION_ADD`.
- Add or drop `:unique` indexes on existing fields. Adding a unique index to
  an existing field succeeds only when the stored values are distinct (or
  null); otherwise the migration fails at the SQLite unique index and the
  duplicate values must be fixed before retrying.
- Add or remove `:searchable` on existing fields. The migration rebuilds or
  drops both FTS5 tables and their triggers and reindexes existing rows.
- Change `search_weight` with `:weight=<n>` on a searchable field. This updates
  `schema.json` only; no migration is written and existing FTS indexes are
  reused. `--alter` keeps an existing non-default weight when the spec omits
  `weight=`, and an explicit `:weight=1` resets it to the default `1.0`.
  Removing `:searchable` also resets the weight to `1.0`.
- Enable soft delete with `--soft-delete`. The migration adds nullable
  `deleted_at` and `restored_at` columns and drops and recreates existing
  unique indexes on the table as partial unique indexes with
  `WHERE "deleted_at" IS NULL`. Omitting `--soft-delete` preserves an existing
  `soft_delete: true` setting. The generator does not disable soft delete on
  an existing resource; write a hand-written table-rebuild migration if you
  need to turn it off.
- Change `:in_list` on existing fields. This updates `schema.json` only; screens
  are not edited.
- Change `:display=<field>` on an existing relation. This updates
  `schema.json` only; no migration is written. `--alter` preserves existing
  `references` and `display_field` values when the field spec omits them, so a
  display-only change can omit `:references=` (for example
  `author:integer:display=email --alter`). Changing `references` on an existing
  field is refused with `RAILUI_ALTER_UNSUPPORTED_FIELD`; that needs a
  hand-written table rebuild.

The command:

1. Loads the existing resource and rejects a missing resource with
   `RAILUI_RESOURCE_NOT_FOUND`.
2. Validates the full candidate schema before writing anything.
3. Writes `migrations/NNNN_alter_<table>.sql` only when the database needs a
   change. The migration runs `ALTER TABLE ADD COLUMN` for new fields
   (including relation `REFERENCES` clauses and relation indexes), enables
   soft delete when requested (adds the two nullable timestamp columns and
   rebuilds unique indexes as partial), adds or drops unique indexes, and
   rebuilds or drops both FTS5 search tables and triggers when the searchable
   field set changes.
4. Saves `schema.json` and regenerates models when their bytes change.
5. Leaves existing screens in place. Add a Field node in Studio or edit the
   screen JSON if a new field should appear.

Repeating the same `--alter` command writes nothing when the schema and models
match. Refused changes exit with code 1 and print a hand-written migration
hint:

| Code | Refused change |
|---|---|
| `RAILUI_ALTER_DROP_FIELD` | Removing an existing field. |
| `RAILUI_ALTER_UNSUPPORTED_FIELD` | Changing `type`, `required`, `default`, or `references` on an existing field. |
| `RAILUI_ALTER_REQUIRED_DEFAULT` | Adding a required field without a `:default=<json>` value. |
| `RAILUI_ALTER_UNIQUE_DEFAULT` | Adding a unique field with a non-null default on an existing table. |
| `RAILUI_ALTER_RELATION_ADD` | Adding a relation field that is required or has a default. |
| `RAILUI_TABLE_IMMUTABLE` | Changing the resource table. |
| `RAILUI_RESOURCE_NOT_FOUND` | Using `--alter` for a resource that does not exist. |

Example: add a searchable `summary` field to `Post`:

```bash
railui generate resource Post \
  title:text:required:searchable \
  body:long_text:searchable \
  published:boolean:default=false \
  summary:text:searchable \
  --alter
```

Apply the migration with `railui migrate`, or restart the app so startup applies
it, then restart Studio or the app to load the new schema.

`--alter` and `--soft-delete` are only valid with `generate resource`; other
commands exit with code 2.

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

Runs `generate`, prints what reloads live and what needs a restart, then runs
`cargo run` in the project folder. With `--release`, it runs
`cargo run --release`. Standard input and output pass through to Cargo and the
app.

The app watches `screens/*.json` by content hash and reloads valid screen
edits without a restart. This detects same-size rewrites even when the
modification time does not change. Invalid edits keep the last good screens;
a short settling window avoids error flashes from quick two-step saves, and a
file that stays broken shows an error banner while the runtime retries about
every 500 ms and on content changes. A Rust, migration, `schema.json`, or
`Cargo.toml` change needs a restart of this command. Before launching Cargo,
`railui dev` prints two lines that say screens reload live and that those
other changes need a restart. See [hot-reload.md](hot-reload.md).

Runtime environment switches:

| Variable | Effect |
|---|---|
| `RAILUI_NO_WATCH=1` | Disables screen polling. |
| `RAILUI_START_SCREEN=<id>` | Opens a screen id such as `posts.list` at startup. |
| `RAILUI_TRACE=1` | Prints project-load and first-render timing lines and one line per screen reload attempt to standard error. The reload line measures reload work, not write-to-repaint latency. |
| `RAILUI_PROJECT_DIR=<dir>` | Chooses the project folder for an app binary. Overrides current-directory and binary-directory discovery. |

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

Studio edits screen files, can create missing default screens, rename screen
titles, delete screens (not the last one), add resources or fields, and rename
a resource table through the code generator. Table renames move the default
screen ids/files to the new table name and write a rename migration. Schema
changes write a migration; run `railui migrate` and restart the app to apply
them. Screen ids and file names stay tied to the resource table. See
[studio.md](studio.md).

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

The generated binary resolves its project folder at runtime for
`schema.json`, screens, migrations, and `railui.db`. It checks, in order:

1. `RAILUI_PROJECT_DIR` when set.
2. The current directory and up to 8 of its ancestor levels for `schema.json`.
3. The binary's directory and up to 8 of its ancestor levels for `schema.json`.

A deeper layout needs `RAILUI_PROJECT_DIR`.

Keep `schema.json`, `screens/`, `migrations/`, and `railui.db` together; a
copied binary alone is not a standalone app. To ship a portable app folder,
keep the binary inside or beside the project folder, or set
`RAILUI_PROJECT_DIR` to the project folder. Use `railui new --vendor` so the
project build does not need the railui source checkout.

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
  "samples_ms": [0.3, 0.4, 0.4],
  "terms": ["topic0", "topic13", "topic26"],
  "broad_prefix": [false, false, false]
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
