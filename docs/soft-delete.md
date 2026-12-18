# Soft delete, trash, and audit timestamps

Soft delete is an optional per-resource setting. When it is enabled, Delete
moves a row to a trash state instead of removing it. The row can be restored
later or permanently purged. railui also adds two nullable system timestamp
columns so you can see when a row was deleted and when it was last restored.

Soft delete is for simple undo and recovery on one local database. It is not a
full audit log or a retention system; see [Limits](#limits).

## Schema format

Set `soft_delete` to `true` on a resource in `schema.json`:

```json
{
  "version": 1,
  "resources": [
    {
      "name": "Post",
      "table": "posts",
      "soft_delete": true,
      "fields": [
        { "name": "title", "type": "text", "required": true, "searchable": true },
        { "name": "slug", "type": "text", "unique": true }
      ]
    }
  ]
}
```

Rules:

- `soft_delete` defaults to `false` and is omitted from saved `schema.json` when
  false. Only the literal key `soft_delete` is valid; unknown keys are still
  rejected.
- `deleted_at` and `restored_at` are reserved system field names for every
  resource, even when soft delete is off. They cannot be declared as fields,
  and the data layer rejects attempts to write them as `ReadOnlyField`.
- A soft-delete resource needs the two nullable columns `deleted_at TEXT` and
  `restored_at TEXT`, just like any other database change. Starting the runtime
  against a soft-delete resource whose table lacks them fails the schema
  check with a `railui migrate` hint.
- Historical rows that were never deleted have `deleted_at` and `restored_at`
  set to `null`.

## CLI

`railui generate resource` accepts `--soft-delete` on create:

```bash
railui generate resource Post title:text:required:searchable \
  slug:text:unique --soft-delete
```

The generated migration adds the two nullable columns. Every unique field on a
soft-delete resource gets a partial unique index:

```sql
CREATE UNIQUE INDEX "railui_uq_posts_slug" ON "posts" ("slug")
WHERE "deleted_at" IS NULL;
```

The partial index allows a new active row to reuse a unique value from a row
in the trash. Generated Rust models also include:

```rust
pub deleted_at: Option<String>,
pub restored_at: Option<String>,
```

To enable soft delete on an existing resource, pass `--alter --soft-delete`
with the full field list:

```bash
railui generate resource Post title:text:required:searchable \
  slug:text:unique --alter --soft-delete
```

The generated alter migration adds `deleted_at` and `restored_at` and drops
and recreates existing unique indexes for that table as partial indexes. On
`--alter`, omitting `--soft-delete` preserves the stored setting. Once a
resource is soft-delete enabled, the generator will not disable it; changing
that requires a hand-written table-rebuild migration.

`--soft-delete` is only valid with `generate resource`; other commands exit
with code 2. See [cli.md](cli.md#railui-generate-resource) for the full
command reference.

## Data-layer behavior

For a resource with `soft_delete: true`:

- **Active reads only by default.** `Repository::list`, `Repository::count`,
  `Repository::get`, and search exclude rows with a non-null `deleted_at`.
  FTS counts and pages join or filter the base table so trashed rows never
  leak into active results.
- **Trash reads.** `Repository::list_trashed(resource, query)` lists only
  trashed rows. It supports search, paging, sorting, `search` and `limit`
  with the same rules as active lists. `Repository::get_any(resource, id)`
  returns either an active or trashed row. Sorting on `deleted_at` and
  `restored_at` is allowed only for soft-delete resources.
- **Delete moves to trash.** `Repository::delete` sets `deleted_at` and
  `updated_at` to the current UTC timestamp for an active row and returns
  `true`. It returns `false` when the row is missing or already trashed. It
  still checks references first and returns `ReferenceInUse` if another row
  (active or trashed) references the active row.
- **Purge removes permanently.** `Repository::purge` hard-deletes an active
  or trashed row and enforces the same reference check across all rows,
  including rows in the trash.
- **Update rejects trashed rows.** Updating a trashed row returns
  `DataError::RecordInTrash`:

  ```text
  `Post` #12 is in the trash; restore it before editing
  ```

  Restore the row before editing it. The trash check runs before field
  validation: updating a trashed row returns `RecordInTrash` even when the
  payload has missing or invalid fields, while a missing id returns `NotFound`.
  Active rows keep the normal validation, unique, and reference checks.
- **Restore brings a row back.** `Repository::restore` clears `deleted_at`,
  sets `restored_at` and `updated_at` to the current time, and returns `true`.
  It returns `false` when the row is missing or not in the trash. Before
  writing, it checks every unique field against active rows and returns
  `DataError::Unique` when an active row now uses the same value.
- **References point at active rows only.** Inserting or updating a relation
  whose target is trashed fails validation with `MissingReference`, just like
  a missing target. Deleting or purging a target that active rows still
  reference fails with `ReferenceInUse`; delete or move those referencing rows
  first.
- **Non-soft resources reject trash methods.** `list_trashed` and `restore`
  on a resource without soft delete return
  `DataError::SoftDeleteNotEnabled`. `get_any` behaves like `get`, and `delete`
  keeps the normal hard-delete behavior.
- **System fields stay read-only.** `deleted_at` and `restored_at` are returned
  in records for soft-delete resources and are rejected on insert and update
  with `DataError::ReadOnlyField`.

The database schema check at runtime expects `deleted_at` and `restored_at`
only for resources where `soft_delete` is true. Tables for other resources
keep their three original system columns.

## Runtime UI

The runtime adds trash controls only for resources with `soft_delete: true`:

- **List screens** show a **Trash** button in the header; in trash it changes
  to **Back to records**. The title gets a ` — Trash` suffix and an empty trash
  shows `Trash is empty`. Opening a row from trash uses the trashed record.
- **Trashed edit screens** show a banner that the record is in the trash and a
  **Restore** button. The Restore action calls `Repository::restore`; on
  success it returns to the active list with the notice `Restored`. A unique
  conflict is shown as an error banner and the row stays in the trash.
- **Save is blocked on trashed records.** The runtime shows an error instead
  of calling update. Restore first, then edit. If another writer moves an open
  active row to the trash before Save, the `RecordInTrash` error switches the
  form to the trashed state and shows the Restore banner.
- **Delete on an active soft-delete row** moves it to the trash and returns to
  the active list with the notice `Moved to trash`.
- **Delete on a trashed row** asks for a second click to confirm permanent
  deletion, then calls `Repository::purge` and returns to the trash list with
  the notice `Permanently deleted`.

Existing screen JSON files do not need changes. The header Trash toggle and
the restore banner are runtime chrome layered around existing screens.
Custom actions that need trash operations can open a `Repository` and use
`list_trashed`, `get_any`, `restore`, and `purge`.

## Limits

- **Audit timestamps only.** railui records `created_at`, `updated_at`,
  `deleted_at`, and `restored_at`. There is no audit log of who changed what,
  no old-value history, no event table, and no multiple deletion/restore
  history. `restored_at` is the most recent restore time; a row restored more
  than once keeps only the latest value.
- **No retention policy or automatic cleanup.** Trashed rows stay in the
  table and in backups until you purge them or delete the database. There is
  no "empty trash" bulk action, scheduled purge, or row limit for trash.
- **No cascades.** Soft-deleting or purging a target row is refused while any
  other row references it, including a row in the trash; trash does not
  cascade to referencing rows. A trashed referencing row must be purged (or
  have its reference changed) before the target can be deleted or purged.
- **No bulk restore or undo stack.** Restore and purge act on one row at a
  time; the runtime Restore button is on a trashed edit screen. Purge is
  permanent and is not undoable.
- **Unique indexes depend on generated migrations.** Soft delete relies on
  partial unique indexes (`WHERE "deleted_at" IS NULL`) to let active and
  trashed rows share a value. A hand-written migration must use the same
  partial index; otherwise the database may reject inserts that should be
  allowed or allow duplicates if the index is missing. The repository still
  checks unique values inside its transactions.
- **Soft delete is per resource and opt-in.** Existing resources and
  hand-written migrations are unchanged until you enable it.
- **Not benchmarked at scale.** Trash filters add a predicate to list, search,
  and count queries; large-table soft-delete performance and a large trash
  history have not been benchmarked.
- **No live visual check for this change.** Runtime trash chrome and the
  trashed-form restore banner are covered by state/helper tests and data
  tests, but were not visually reviewed in a live desktop window for this
  change.
- Schema changes, including enabling soft delete, are not hot-reloaded; restart
  the runtime after applying the generated migration.

## Verification

Automated tests cover schema serialization and reserved field names, create
and alter SQL (columns and partial unique indexes), generated models, CLI flag
handling and alter preservation, active versus trash list/search/count/get,
update rejection, unique conflicts on restore, purge reference checks,
relations to trashed targets, runtime store helpers, error mapping, and
schema column verification. The full workspace suite passes; see the
[changelog](../CHANGELOG.md) for the current count.

See also [Schema format](schema-format.md), [CLI reference](cli.md),
[Relations](relations.md), [Limitations](limitations.md), and the
[Roadmap](ROADMAP.md).
