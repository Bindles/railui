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
          "in_list": true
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
| `RAILUI_FIELD_DEFAULT` | Default value does not match the field type. |
| `RAILUI_FIELD_LABEL` | Label is blank. |

`railui generate resource` validates the whole new schema before it writes
any resource files.

## CLI field spec

```text
railui generate resource <Name> <field>... [--table <table>] [--project <dir>]
```

Field spec grammar:

```text
<name>:<type>[:required][:unique][:searchable][:in_list|:no_list][:default=<json>]
```

Modifiers may be omitted. `:required` marks the field required; absent means
optional. `:in_list` and `:no_list` set table visibility. `label` has no CLI
modifier; edit it in `schema.json`.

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
- **Add or change a field on an existing resource:** edit `schema.json` by
  hand, add a new SQL migration, run `railui generate`, update the screens if
  needed, and restart the app. railui 1.0 does not generate field-edit
  migrations.
- **Change a label only:** edit `schema.json` and restart the runtime. No
  migration or model change is needed.
- **Running `railui generate`:** validates `schema.json` and rewrites
  `src/generated/models.rs` and `src/generated/mod.rs` only when bytes change.
  It does not touch migrations or screens.

Hot reload applies to screen files only. A changed `schema.json` needs a
restart.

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
