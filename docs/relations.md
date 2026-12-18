# Relations and joined display fields

A relation is a single-valued many-to-one foreign key from an `integer` field
on one resource to the `id` of another resource. railui stores the target id
in that field, adds a SQLite `REFERENCES` constraint and an index, checks the
target on writes, blocks deleting a referenced row, and returns a joined
display value for list tables.

Relations are for simple lookup-style links such as a Post with one Author.
They are not a full relational model; see [Limits](#limits).

## Schema format

Add `references` to an `integer` field and optionally set `display_field`:

```json
{
  "version": 1,
  "resources": [
    {
      "name": "Author",
      "table": "authors",
      "fields": [
        { "name": "name", "type": "text", "required": true },
        { "name": "email", "type": "text" }
      ]
    },
    {
      "name": "Post",
      "table": "posts",
      "fields": [
        { "name": "title", "type": "text", "required": true },
        { "name": "author", "type": "integer", "references": "Author" },
        {
          "name": "editor",
          "type": "integer",
          "references": "Author",
          "display_field": "email"
        }
      ]
    }
  ]
}
```

Rules:

- `references` is only valid on an `integer` field. Its value is the PascalCase
  name of a resource in the same project. The target resource must exist.
- Self-references are allowed: for example, a `Category` field `parent` can set
  `"references": "Category"`. `Self` is not a valid resource name; use the
  resource's real name.
- `display_field` is optional and only valid with `references`. It must name a
  `text` or `long_text` field on the target resource. Without it, the target's
  first `text` or `long_text` field in schema order is used. A target with no
  text-like field is an error; the target needs at least one `text` or
  `long_text` field for joined display.
- Unset `references` and `display_field` keys are omitted from saved
  `schema.json`. An unset `display_field` means "use the default display
  field", not "no display value".
- A relation field cannot be `searchable` (only `text` and `long_text` can be).
  Its joined display is not added to the target's FTS index.
- Relation configuration and target/display problems use validation code
  `RAILUI_FIELD_REFERENCES`.

The field is still a normal integer column: it can be `required` or `unique`,
it shows in list screens by default (`in_list`), and it is written as an
integer id. The storage type stays `INTEGER`.

## CLI

Field spec grammar:

```text
<name>:<type>[:required][:unique][:searchable][:in_list|:no_list][:weight=<n>][:references=<Resource>][:display=<field>][:default=<json>]
```

Create the target resource first, then the resource that references it:

```bash
railui generate resource Author name:text:required email:text
railui generate resource Post title:text:required \
  author:integer:references=Author:display=email
```

Without `:display=`, the target's first `text` or `long_text` field is used. For
`author`, omitting `:display=email` would show `name` instead. Modifiers may be
in any order, but `:default=<json>` must be last because it consumes the rest
of the field spec as JSON. An empty or repeated `references=` or `display=`
modifier is a field spec error (`RAILUI_FIELD_SPEC`); an unknown target or
invalid display field is `RAILUI_FIELD_REFERENCES`. See
[cli.md](cli.md#railui-generate-resource) for the full field grammar.

## Generated SQL and indexes

For the schema example above, the generated create migration contains:

```sql
"author" INTEGER REFERENCES "authors"("id"),
"editor" INTEGER REFERENCES "authors"("id"),
```

and relation indexes:

```sql
CREATE INDEX "railui_ix_posts_author" ON "posts" ("author");
CREATE INDEX "railui_ix_posts_editor" ON "posts" ("editor");
```

Required relation fields add `NOT NULL` before `REFERENCES`. The display field
does not change the DDL because joined display values are read when a record is
queried.

railui connections enable SQLite foreign keys (`PRAGMA foreign_keys = ON`).
The constraints use the default `NO ACTION` delete rule; railui does not emit
`ON DELETE CASCADE` or `ON DELETE SET NULL`. An external SQLite connection must
enable foreign keys itself to get SQLite-level enforcement.

## Altering an existing resource

Use `--alter` with the full desired field list:

```bash
railui generate resource Post title:text:required \
  author:integer:references=Author --alter
```

Rules:

- A new relation field must be optional and must not have a default. SQLite
  cannot add a `REFERENCES` column with a non-NULL default, and existing rows
  get `NULL`. A required relation or a relation with `:default=` is refused with
  `RAILUI_ALTER_RELATION_ADD`. The generated migration adds the column with its
  `REFERENCES` clause and a `railui_ix_<table>_<field>` index.
- Omitting `:references=` and `:display=` on an existing field preserves the
  stored values. This means an existing relation stays a relation even when the
  spec only says `author:integer`.
- Changing `display_field` (for example from `email` to `name`) updates
  `schema.json` only. No migration is written. Restart the app or Studio to
  load the new schema. You can omit `:references=` when changing only the
  display:

  ```bash
  railui generate resource Post title:text:required \
    author:integer:display=name --alter
  ```

  The stored `references` target is preserved. A spec with `:display=` but no
  existing relation (for example on a plain integer field or a new field) is
  refused with `RAILUI_FIELD_REFERENCES`.
- Changing `references` on an existing field is refused with
  `RAILUI_ALTER_UNSUPPORTED_FIELD`. Changing the target needs a hand-written
  table-rebuild migration.
- Removing a relation, changing its type/required/default, or converting an
  existing plain integer field into a relation also needs a hand-written
  migration and screen updates.

## Writes and deletes

- **Insert and update validation.** Before writing a non-null relation value,
  the repository checks inside the transaction that the target row exists. A
  missing target fails with a validation field error whose code is
  `MissingReference`:

  ```text
  Author must reference an existing Author (Author #99 was not found)
  ```

  The runtime highlights the field message with the other validation errors.
  An optional relation can be cleared with `null`.
- **Delete protection.** Before deleting a row, the repository checks every
  relation field in the schema that targets the same resource. If another row
  still references the id, the delete fails with `ReferenceInUse`:

  ```text
  Author #1 cannot be deleted: referenced by Post.author
  ```

  The reference checks and delete share one transaction. For self-references,
  the check ignores the row's own field value, so a row whose field points to
  itself is not blocked by that self-link. Another row that points to the row
  still blocks deletion. Delete referencing rows first, then delete the target.
  For a soft-delete target, `delete` and `purge` both run this guard. Insert
  and update treat a trashed target as missing: referencing it fails with
  `MissingReference` until the target is restored. See
  [soft-delete.md](soft-delete.md). The enabled SQLite foreign key is a safety
  net for writes that bypass the repository.
- **Display value length.** Joined display values are read from the target's
  stored display field. Updating the target's name or email changes what
  referencing rows show on the next read; no duplicate display text is stored
  on the referencing row.

## Joined display and the runtime

Each select adds a correlated subquery for every relation field. The subquery
reads the target's display field for the stored id and returns it under a
derived record key:

```text
railui_display_<field>
```

For example, a Post record includes:

```json
{
  "id": 1,
  "title": "Hello",
  "author": 2,
  "railui_display_author": "Ada Lovelace"
}
```

This joined key is present in list, search, paging, sort, get, insert, and
update results, and in custom actions that use `Repository`. It is `null` when
the relation is null or the target has no value in that display field.

The key is derived and read-only:

- It is not a declared field in `schema.json`, not a SQLite column, and not a
  field in generated Rust structs.
- Writes must use the integer field name. Passing `railui_display_<field>` as a
  write field returns an unknown-field error.
- Form state is built from declared fields only, so forms do not submit the
  derived key.

In list tables, relation cells use the joined display value when it is not
blank, then fall back to `#<id>` when an id is stored, and to `—` when the
relation is empty. Table cells keep the normal single-line ellipsis behavior.
List sorting on a relation column sorts by the stored integer id, not by the
display text, and search never matches joined display text: only the
resource's own `searchable` fields are indexed in its FTS table. Searching
the target resource finds it in its own list.

Forms still edit the raw integer id as text. The runtime checks that it is a
whole number and sends an integer (or `null` for an empty optional field). There
is no relation dropdown, picker, or autocomplete yet.

## Limits

- Single-valued many-to-one only. There are no many-to-many join resources,
  arrays of ids, embedded records, nested joins, or multiple display fields.
- The target must have a `text` or `long_text` field for display. The target
  resource must exist when the schema is validated.
- No cascades or `SET NULL`. Deleting a referenced target is refused until
  referencing rows are updated or deleted.
- No relation picker, dropdown, relation filter, or joined-display search
  index. Forms require the numeric id.
- Changing `references`, removing a relation, or converting an existing integer
  field to a relation needs a hand-written table-rebuild migration. Re-run the
  generator for display-only metadata changes and restart the app or Studio.
- Joined display uses a correlated subquery per relation field in each select.
  Rows returned per page are bounded by paging, and relation columns and target
  ids are indexed, but join and delete-check cost on very large tables is not
  benchmarked. `railui bench` covers search on one resource only.
- Schema changes, including `display_field` changes, are not hot-reloaded.
- External tools connected to `railui.db` must enable `PRAGMA foreign_keys =
  ON` to enforce the SQLite foreign keys themselves.

## Verification and not verified

Automated tests cover schema validation and resolution, serialization,
generated create/alter SQL and indexes, CLI modifiers and refusals (including
display-only `--alter` without `:references=`), missing reference and in-use
delete errors, self-references, joined values in repository reads and writes,
runtime display fallback, form id conversion, and error mapping. A live
desktop visual check of relation columns and a large-table join/delete
performance measurement were not run for this change.

See also [Schema format](schema-format.md), [CLI reference](cli.md),
[Soft delete](soft-delete.md), [Limitations](limitations.md), and the
[Roadmap](ROADMAP.md).
