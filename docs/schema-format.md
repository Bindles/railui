# Schema format

`<project>/schema.json` describes the resources in a railui app. Each resource
becomes a SQLite table, a set of CRUD queries, validation rules, default
screens, and generated Rust structs.

The file is UTF-8 JSON with a two-space pretty form and a trailing newline.
railui writes this form when it updates the file.

## Example

```json
{
  "version": 1,
  "resources": [
    {
      "name": "Post",
      "table": "posts",
      "fields": [
        {
          "name": "title",
          "type": "text",
          "required": true,
          "unique": false,
          "searchable": true,
          "in_list": true,
          "search_weight": 4.0
        },
        {
          "name": "body",
          "type": "long_text",
          "required": false,
          "unique": false,
          "searchable": true,
          "in_list": false
        },
        {
          "name": "published",
          "type": "boolean",
          "required": false,
          "unique": false,
          "searchable": false,
          "in_list": true,
          "default": false
        }
      ]
    }
  ]
}
```

## Top level

| Field | Type | Required | Rules |
|---|---|---|---|
| `version` | integer | yes | Must be `1`. |
| `resources` | array | yes | May be empty. Each item is a resource object. |

Unknown keys in `schema`, resource, or field objects are rejected.

## Resource object

| Field | Type | Rules |
|---|---|---|
| `name` | string | Singular PascalCase letters and digits. For example `Post`. `Self` is reserved. |
| `table` | string | snake_case table name, at most 63 bytes. Default from the CLI is the singular snake_case name with `s` appended. |
| `fields` | array | At least one field. No duplicate field names. |

Resource names must be unique, and table names must be unique. Table and field
names must not start with `sqlite_` or `railui_`; those prefixes are reserved
for framework objects.

Table names can be set with `railui generate resource ... --table <table>`.
Use it for irregular plurals, for example `Category` with
`--table categories`.

## Fields

A field object has these keys:

| Key | Type | Default | Meaning |
|---|---|---|---|
| `name` | string | required | Field name in snake_case. |
| `type` | string | required | One of the six types below. |
| `required` | boolean | `false` | The value must be present and, for text, not blank. |
| `unique` | boolean | `false` | No two rows may share the same value. |
| `searchable` | boolean | `false` | Include the field in the FTS5 search index. Only `text` and `long_text`. |
| `search_weight` | number | `1.0` | Relevance weight for a searchable field in weighted BM25 ranking. Must be finite and greater than `0`; omitted when it is the default. |
| `in_list` | boolean | `true`, except `false` for `long_text` | Show the field in the default table columns. |
| `label` | string | omitted | Display label. Must not be blank if set. Defaults to a title-cased field name. |
| `default` | JSON | omitted | Default value for new rows. Must match the field type. |

A JSON `null` for `default` is treated as no default.

### Field name rules

- Lowercase ASCII snake_case: start with `a-z`, then `a-z`, `0-9`, or `_`.
- At most 63 bytes.
- Not `id`, `created_at`, or `updated_at`.
- Not a Rust keyword such as `type`, `match`, `fn`, `struct`, `self`, or
  `Self`.
- Not starting with `sqlite_` or `railui_`.
- Unique within the resource.

### Field types

| Type | SQLite storage | JSON input | Generated Rust type | Notes |
|---|---|---|---|---|
| `text` | `TEXT` | string | `String` | Single-line input. Required text must not be blank. |
| `long_text` | `TEXT` | string | `String` | Multi-line input. `in_list` defaults to `false`. |
| `integer` | `INTEGER` | integer number | `i64` | Must fit in a 64-bit signed integer. |
| `float` | `REAL` | finite number | `f64` | JSON integers and floats are accepted. |
| `boolean` | `INTEGER` (`0` or `1`) | boolean | `bool` | A table check keeps stored values at `0` or `1`. |
| `datetime` | `TEXT` | RFC 3339 string | `String` | Normalized to UTC with millisecond precision, for example `2026-12-16T10:30:00.000Z`. |

Optional fields are `Option<T>` in generated Rust structs. `text`, `long_text`,
and `datetime` are strings; there is no date picker in 1.0.

### Defaults

`default` must match the field type:

- `text`, `long_text`, `datetime`: a string. For `datetime`, use an RFC 3339
  timestamp such as `"2026-01-01T00:00:00Z"`.
- `integer`: an integer.
- `float`: a finite number.
- `boolean`: `true` or `false`.

CLI field specs take `default=` inside the field spec as a JSON literal, for
example `published:boolean:default=false`, `views:integer:default=42`, or
`status:text:default='"draft"'`.

## System fields

Every resource has three implicit, read-only fields. Do not declare them.

| Field | SQLite type | Meaning |
|---|---|---|
| `id` | `INTEGER PRIMARY KEY AUTOINCREMENT` | Row id. |
| `created_at` | `TEXT NOT NULL` | UTC ISO-8601 text from SQLite `strftime`. |
| `updated_at` | `TEXT NOT NULL` | Set on insert and on every update. |

The data layer rejects attempts to insert or update these fields. Forms and
tables may read them. Generated Rust structs include them after the declared
fields.

## Validation

Schema validation runs when the CLI, runtime, or Studio loads a project. Errors
use stable codes and print as `error[CODE] path: message`. Common codes:

| Code | Cause |
|---|---|
| `RAILUI_SCHEMA_JSON` | Invalid JSON or an unknown key. |
| `RAILUI_SCHEMA_VERSION` | `version` is not `1`. |
| `RAILUI_RESOURCE_NAME` | Resource name is not PascalCase or is reserved. |
| `RAILUI_RESOURCE_TABLE` | Table name is not valid snake_case. |
| `RAILUI_RESOURCE_DUPLICATE` | Two resources share a name. |
| `RAILUI_TABLE_DUPLICATE` | Two resources share a table. |
| `RAILUI_FIELDS_EMPTY` | A resource has no fields. |
| `RAILUI_FIELD_NAME` | Field name breaks snake_case or prefix rules. |
| `RAILUI_FIELD_RESERVED` | Field uses `id`, `created_at`, `updated_at`, or a Rust keyword. |
| `RAILUI_FIELD_DUPLICATE` | Duplicate field name. |
| `RAILUI_FIELD_SEARCHABLE` | `searchable` is set on a non-text field. |
| `RAILUI_FIELD_SEARCH_WEIGHT` | `search_weight` is not a finite positive number, or a non-default value is set on a non-searchable field. |
| `RAILUI_FIELD_DEFAULT` | Default value does not match the field type. |
| `RAILUI_FIELD_LABEL` | Label is blank. |

`railui generate resource` validates the whole new schema before it writes
any resource files.

`railui generate resource ... --alter` adds these alter codes:

| Code | Cause |
|---|---|
| `RAILUI_ALTER_DROP_FIELD` | Removing an existing field; write a table-rebuild migration and update screens instead. |
| `RAILUI_ALTER_UNSUPPORTED_FIELD` | Changing `type`, `required`, or `default` on an existing field; write a hand-written migration. |
| `RAILUI_ALTER_REQUIRED_DEFAULT` | Adding a required field without a `:default=<json>` value. |
| `RAILUI_ALTER_UNIQUE_DEFAULT` | Adding a unique field with a non-null default; existing rows would all get the same value. |
| `RAILUI_TABLE_IMMUTABLE` | Changing the table of an existing resource. |
| `RAILUI_RESOURCE_NOT_FOUND` | Using `--alter` for a resource that is not in `schema.json`. |

## CLI field spec

```text
railui generate resource <Name> <field>... [--table <table>] [--alter] [--project <dir>]
```

Field spec grammar:

```text
<name>:<type>[:required][:unique][:searchable][:in_list|:no_list][:weight=<n>][:default=<json>]
```

Modifiers may be omitted. `:required` marks the field required; absent means
optional. `:in_list` and `:no_list` set table visibility. `:weight=<n>` sets
`search_weight` on a `:searchable` field. `label` has no CLI modifier; edit it
in `schema.json`. With `--alter`, pass the full desired field list for the
existing resource; new required fields need `:default=<json>` so SQLite can
fill existing rows, and new unique fields cannot have a non-null default. See
[cli.md](cli.md#altering-an-existing-resource) for supported and refused
changes.

Example:

```bash
railui generate resource Post \
  title:text:required:searchable \
  body:long_text:searchable \
  published:boolean:default=false
```

## Changing a schema

- **Add a resource:** run `railui generate resource ...`. It adds the resource,
  writes the next migration, creates missing default screens, and regenerates
  the models.
- **Add or change fields on an existing resource:** run
  `railui generate resource <Name> <field>... --alter` with the full desired
  field list. It adds fields, adds or drops unique indexes, rebuilds or drops
  both FTS5 search tables and triggers when searchable fields change, updates
  `in_list` schema settings, preserves existing labels, and keeps an existing
  non-default `search_weight` when `:weight=` is omitted (an explicit
  `:weight=1` resets it to default), and leaves screens untouched. Changing a
  weight alone updates `schema.json` without a migration. It writes the next `NNNN_alter_<table>.sql` migration when the
  database changes and regenerates models. New required fields need a default;
  new unique fields cannot have a non-null default; making an existing field
  unique requires distinct stored values. Existing fields cannot change
  `type`, `required`, or `default`, and fields cannot be removed by the
  generator; those changes need a hand-written table-rebuild migration.
  Changing the table is also refused.
- **Change a label only:** edit `schema.json` and restart the runtime. No
  migration or model change is needed. `--alter` preserves a stored label when
  the CLI spec has no label (CLI specs never set labels).
- **Running `railui generate`:** validates `schema.json` and rewrites
  `src/generated/models.rs` and `src/generated/mod.rs` only when bytes change.
  It does not touch migrations or screens.

Hot reload applies to screen files only. A changed `schema.json` needs a
restart.

## Search and ranking

Searchable fields create two FTS5 tables: a `unicode61` prefix index for
normal text and a `trigram` index for CJK substring search. With an active
search and no explicit column sort, results use weighted BM25 in searchable
field order, then `id DESC`. Field `search_weight` values control that order;
explicit column sorts still win. Queries with one- or two-character CJK terms,
and databases created before the trigram table existed, use a bound-parameter
substring scan. See [search.md](search.md) for the query routing, why the two
indexes exist, and the remaining limits.

## Generated models

`src/generated/models.rs` starts with a generated-file header. Do not edit it
by hand; run `railui generate` or `railui dev`.

```rust
// @generated by railui 1.0.0. Do not edit. Run `railui generate`.

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(dead_code)]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub body: Option<String>,
    pub published: Option<bool>,
    pub created_at: String,
    pub updated_at: String,
}
```

The dynamic runtime reads records as JSON maps. Generated structs are for your
own Rust code, such as custom actions, and for compile-time checks.
