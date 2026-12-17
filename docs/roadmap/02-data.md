# 02 — Data layer (SQLite)

Labels: **verified** = checked locally this run; **decision** = fixed here or inherited from `00-outline.md`; **estimate** = sizing or unmeasured.

## 1.0 scope

**In scope (decision):** one local SQLite file per project, migrations from `migrations/*.sql`, CRUD for the six v1 field types, schema-driven validation, unique-field errors, full-text search through FTS5, sorting, paging, deterministic column order, and a 100,000-row benchmark.

**Out of scope (decision):** relations and joins, multi-user/server sync, transactions that span multiple HTTP requests, authentication, soft deletes, and background write queues. The runtime calls the repository on one thread with synchronous SQLite calls.

**Done when (decision):** `cargo test -p railui-data` passes; generated migrations from `railui-codegen` apply cleanly; `insert`/`get`/`list`/`search`/`update`/`delete` work on a file database and an in-memory database; unique and validation failures return typed errors; the 100k-row benchmark runs in release mode.

## Design

### Dependency (verified, decision)

`cargo info rusqlite` reports **0.44.0** (MIT, Rust 1.89+). `bundled` compiles SQLite from `libsqlite3-sys` 0.41.0. Its `build.rs` passes `-DSQLITE_ENABLE_FTS5` (verified in the local crate cache). The bundled build does not need system SQLite. FTS5 was also verified in the system `sqlite3` 3.54.1.

```toml
[dependencies]
railui-core = { path = "../railui-core" }
rusqlite = { version = "=0.44.0", default-features = false, features = ["bundled", "cache"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"
chrono = { version = "0.4", default-features = false, features = ["std"] }
sha2 = "0.10"
```

`default-features = false` avoids the wasm FFI default. `cache` keeps the prepared-statement cache. `chrono` is only used to validate and normalize `datetime` field values; system timestamps use SQLite expressions. **Proposed change to `00-outline.md`:** record-value validation lives in `railui-data` (types, required, unique). `railui-core` validates schemas and cross-file references, not row values.

### File and connection setup (decision)

- Database file: `<project>/railui.db` (ignored by git in generated projects).
- One `Repository` owns one `rusqlite::Connection`. The connection is `Send` but not `Sync`; the GPUI runtime owns it on the UI thread. If a future worker needs access, wrap it in a `Mutex` outside this crate.
- On open: `PRAGMA foreign_keys = ON`, `PRAGMA busy_timeout = 5000`, `PRAGMA synchronous = NORMAL`; for file databases also `PRAGMA journal_mode = WAL` and `PRAGMA wal_autocheckpoint = 1000`. Skip WAL for `:memory:`. Do not enable WAL for read-only media.
- Open does not apply migrations. Callers call `apply_migrations(&project.migrations_dir())` once, then use the repository. A missing `migrations/` folder applies zero migrations; a present folder with malformed files fails with a typed error.
- `created_at` and `updated_at` use `strftime('%Y-%m-%dT%H:%M:%fZ','now')` inside SQLite (UTC, millisecond ISO-8601). They are never accepted from callers.
- `2` SQLite reads and writes happen in transactions. FTS5 triggers keep the search index current inside the same transaction.

### Schema-driven SQL safety (decision)

The data layer derives every table and column name from `Schema`, never from request text.

- Validate all identifiers before quoting: ASCII `[a-z][a-z0-9_]*`, max 63 bytes. Reject names starting with `sqlite_` or `railui_`, and reserved field names `id`, `created_at`, `updated_at`. Re-check inside the data layer even if core validated the schema.
- Quote identifiers with double quotes; identifiers cannot contain `"`, so quoting is safe. Table `posts` → `"posts"`; FTS table is always `railui_fts_<table>`, never from user input.
- All values are bound parameters (`?`). `ORDER BY` uses a schema field name, or a system field, and a `SortDir` enum (`ASC`/`DESC`). Unknown sort fields return `DataError::UnknownField`.
- Search input is tokenized into Unicode alphanumeric/underscore terms. Each term becomes a quoted FTS5 prefix token: `"term"*`, joined by spaces (AND). This prevents FTS5 syntax injection. Verified locally: `"hel"*`, `"hello world"` (phrase), and `"hello"* "body"*` (AND) behave as expected. If the raw search is non-empty but has no valid terms, return an empty page.
- Searching a resource with zero `searchable` fields returns `DataError::SearchUnsupported(resource)`. Codegen only adds a `search` screen node when at least one field is searchable.

### Column mapping and DDL (decision)

Explicit column order everywhere: `id`, declared fields in schema order, `created_at`, `updated_at`.

| Field type | SQLite type | JSON value | Notes |
|---|---|---|---|
| `text`, `long_text` | `TEXT` | string | Required means non-null and non-empty after trim; store the trimmed string? No: store original string, validate `trim()` non-empty. |
| `integer` | `INTEGER` | integer number | JSON number must fit `i64` without a fractional part. |
| `float` | `REAL` | number | JSON integer or float accepted; non-finite output is an error. |
| `boolean` | `INTEGER` | bool | Store `0`/`1`; add `CHECK (col IS NULL OR col IN (0,1))`. |
| `datetime` | `TEXT` | string | Parse RFC 3339 with `chrono`; store normalized UTC `YYYY-MM-DDTHH:MM:SS.sssZ`. |
| `id` (system) | `INTEGER PRIMARY KEY AUTOINCREMENT` | integer | Read-only. |
| `created_at`, `updated_at` (system) | `TEXT NOT NULL` | string | SQLite UTC ISO-8601 default; `updated_at` set on every update. |

Canonical DDL emitted by `railui-codegen` for the outline's `Post` example:

```sql
CREATE TABLE "posts" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "title" TEXT NOT NULL,
  "body" TEXT,
  "published" INTEGER DEFAULT 0 CHECK ("published" IS NULL OR "published" IN (0,1)),
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- One index per unique field:
CREATE UNIQUE INDEX "railui_uq_posts_title" ON "posts" ("title");

-- Search: external-content FTS5 over searchable fields (title, body).
CREATE VIRTUAL TABLE "railui_fts_posts" USING fts5(
  "title", "body",
  content='posts', content_rowid='id',
  tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER "railui_ai_posts" AFTER INSERT ON "posts" BEGIN
  INSERT INTO "railui_fts_posts"(rowid, "title", "body") VALUES (new."id", new."title", new."body");
END;

CREATE TRIGGER "railui_ad_posts" AFTER DELETE ON "posts" BEGIN
  INSERT INTO "railui_fts_posts"("railui_fts_posts", rowid, "title", "body")
  VALUES ('delete', old."id", old."title", old."body");
END;

CREATE TRIGGER "railui_au_posts" AFTER UPDATE ON "posts" BEGIN
  INSERT INTO "railui_fts_posts"("railui_fts_posts", rowid, "title", "body")
  VALUES ('delete', old."id", old."title", old."body");
  INSERT INTO "railui_fts_posts"(rowid, "title", "body") VALUES (new."id", new."title", new."body");
END;
```

Rules for generated DDL: `NOT NULL` on required fields; literal defaults from the schema (single quotes doubled, booleans as `0`/`1`, floats with a decimal point); no unique index when the field is nullable (SQLite allows repeated NULLs anyway, but do not add extra semantics); create FTS only when the resource has searchable fields. FTS tokenizer: `unicode61 remove_diacritics 2`. No custom FTS ranking weights in v1; default `rank`. External-content FTS delete/update syntax is the rowid form valid for FTS5; verify the generated trigger SQL in a migration test.

### Migrations (decision)

- `migrations/*.sql`, applied in ascending filename order. Filenames must match `^\d{4}_[a-z0-9_]+\.sql$` (e.g. `0001_create_posts.sql`).
- Tracking table:

```sql
CREATE TABLE IF NOT EXISTS railui_migrations (
  name TEXT PRIMARY KEY,
  checksum TEXT NOT NULL,        -- lowercase SHA-256 hex of raw file bytes
  applied_at TEXT NOT NULL       -- strftime UTC ISO-8601
);
```

- For each pending file, execute the file with `execute_batch` inside one transaction that also inserts the tracking row. DDL rolls back on error. Stop at the first failure; earlier migrations stay applied.
- For an applied migration, compare the stored checksum to the file. A mismatch returns `DataError::MigrationModified(name)` before applying anything. A missing file for an applied migration is ignored with `MigrationReport.missing_files`.
- No down migrations in 1.0. A migration that has shipped is immutable; fixes are new migrations.
- Codegen owns migration SQL content. `railui-cli migrate` passes `<project>/migrations`. `railui dev` migrates before opening the window.

### Query behavior (decision)

- `list`: optional search filter, optional sort, required page. Page limit is clamped to `1..=500` (default 50 when 0); offset is `u32` and bound as `i64`.
- Sort default: if search is active and no sort is given, `ORDER BY railui_fts_posts.rank, id DESC`; otherwise `ORDER BY id DESC`. With an explicit sort, append `id <same direction>` as a deterministic tiebreaker. The `in_list` flag does not affect query rules.
- `list` returns `ListResult { rows, total }`. Always run the count and page queries with the same `WHERE` clause. Both use bound parameters.
- Search SQL joins the external-content table directly:

```sql
SELECT "posts"."id", "posts"."title", "posts"."body", "posts"."published",
       "posts"."created_at", "posts"."updated_at"
FROM "posts"
JOIN "railui_fts_posts" ON "railui_fts_posts"."rowid" = "posts"."id"
WHERE "railui_fts_posts" MATCH ?
ORDER BY "posts"."id" DESC
LIMIT ? OFFSET ?;
```

- `get(id)` returns `None` when absent. `update` returns `DataError::NotFound { resource, id }` when absent. `delete` returns `false` when absent (idempotent from the UI's point of view; the UI shows "already deleted" or refreshes).
- `insert` applies schema defaults for omitted optional fields. `update` is a full replacement of editable fields: omitted optional fields become `NULL` (or their default), omitted required fields fail validation, and `id`/`created_at`/`updated_at` are rejected with `ReadOnlyField`. Forms always send every editable field.
- Unknown input keys fail with `Validation`/`UnknownField`; they are never silently dropped.
- Unique fields: pre-check with `SELECT 1 FROM "table" WHERE "field" = ? [AND "id" <> ?] LIMIT 1` inside the write transaction for a clean `Unique` error; the unique index is the final guard. Map `SQLITE_CONSTRAINT_UNIQUE` (extended code 2067) as a fallback using the error message's column name.
- `insert`/`update` re-read the saved row with `get` before returning, so the caller receives final defaults and timestamps.

### Row conversion (decision)

- Rows are `railui_data::Record = serde_json::Map<String, serde_json::Value>`. Keys are the schema fields (plus system fields). The map does not preserve column order; callers that need order use the schema (UI tables and forms already do). Generated typed models deserialize from `Value::Object(record.clone())`; no data-layer dependency on generated code.
- SQLite → JSON by declared field type: `Null`→`Null`, text/long_text/datetime `Text`→`String`, integer `Integer`→`Number`, float `Real`/`Integer`→finite `f64` number, boolean `Integer(0|1)`→`Bool`; any other value for a boolean is a `CorruptValue` error. Non-finite floats are `CorruptValue`.
- JSON → SQLite by declared field type: validate first, then `rusqlite::types::Value`: `Null`→`Null`, strings→`Text`, integer→`Integer(i64)`, float→`Real(f64)`, boolean→`Integer(0|1)`. Bind with `rusqlite::params_from_iter`. Never interpolate values into SQL.

## Contracts

```rust
// crates/railui-data/src/lib.rs (integrator-owned module stub)
pub mod error;
pub mod fts;
pub mod migrations;
pub mod repo;
pub mod sql;
pub mod types;
pub mod validate;

pub use error::{DataError, FieldError, FieldErrorCode};
pub use repo::Repository;
pub use types::{ListQuery, ListResult, MigrationReport, Page, Record, Sort, SortDir};
```

```rust
// types.rs
pub type Record = serde_json::Map<String, serde_json::Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page { pub offset: u32, pub limit: u32 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDir { Asc, Desc }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sort { pub field: String, pub dir: SortDir }

#[derive(Debug, Clone, Default)]
pub struct ListQuery {
    pub search: Option<String>,
    pub sort: Option<Sort>,
    pub page: Page, // Default: offset 0, limit 50
}

#[derive(Debug, Clone)]
pub struct ListResult { pub rows: Vec<Record>, pub total: u64 }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    pub applied: Vec<String>,
    pub missing_files: Vec<String>,
}
```

```rust
// error.rs
#[derive(Debug, thiserror::Error)]
pub enum DataError {
    #[error("unknown resource `{0}`")] UnknownResource(String),
    #[error("unknown field `{field}` on `{resource}`")] UnknownField { resource: String, field: String },
    #[error("field `{0}` is read-only")] ReadOnlyField(String),
    #[error("validation failed")] Validation(Vec<FieldError>),
    #[error("`{resource}.{field}` must be unique")] Unique { resource: String, field: String },
    #[error("{resource} #{id} was not found")] NotFound { resource: String, id: i64 },
    #[error("search is not supported for `{0}`: no searchable fields")] SearchUnsupported(String),
    #[error("unsafe identifier `{0}`")] UnsafeIdentifier(String),
    #[error("migration `{0}` failed: {1}")] MigrationFailed(String, String),
    #[error("applied migration `{0}` was modified")] MigrationModified(String),
    #[error("invalid migration file `{0}`: {1}")] InvalidMigrationFile(String, String),
    #[error("corrupt value in `{resource}.{field}`: {message}")] CorruptValue { resource: String, field: String, message: String },
    #[error("database error: {0}")] Sqlite(#[from] rusqlite::Error),
    #[error("I/O error: {0}")] Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldError { pub field: String, pub code: FieldErrorCode, pub message: String }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldErrorCode { Required, WrongType, InvalidDateTime }
```

```rust
// repo.rs
impl Repository {
    pub fn open(path: impl AsRef<std::path::Path>, schema: railui_core::Schema) -> Result<Self, DataError>;
    pub fn open_in_memory(schema: railui_core::Schema) -> Result<Self, DataError>;
    pub fn schema(&self) -> &railui_core::Schema;
    pub fn connection(&self) -> &rusqlite::Connection;
    pub fn apply_migrations(&mut self, dir: &std::path::Path) -> Result<MigrationReport, DataError>;
    pub fn count(&self, resource: &str, search: Option<&str>) -> Result<u64, DataError>;
    pub fn list(&self, resource: &str, query: &ListQuery) -> Result<ListResult, DataError>;
    pub fn get(&self, resource: &str, id: i64) -> Result<Option<Record>, DataError>;
    pub fn insert(&mut self, resource: &str, values: &Record) -> Result<Record, DataError>;
    pub fn update(&mut self, resource: &str, id: i64, values: &Record) -> Result<Record, DataError>;
    pub fn delete(&mut self, resource: &str, id: i64) -> Result<bool, DataError>;
}
```

Internal module contracts:

- `sql.rs`: `validate_ident(&str) -> Result<(), DataError>`, `quote_ident(&str) -> Result<String, DataError>`, `column_list(resource) -> Result<String, DataError>`, `validate_schema(&Schema) -> Result<(), DataError>`, `fts_table(table) -> String`, `build_fts_query(input: &str) -> Option<String>`, `page_limit(u32) -> u32`.
- `validate.rs`: `validate_and_convert(resource: &Resource, values: &Record, mode: WriteMode) -> Result<Vec<(String, rusqlite::types::Value)>, DataError>`; applies defaults; checks required/type/datetime/unknown/read-only fields; `normalize_now` not needed (SQL does it).
- `fts.rs`: `count_sql`, `page_sql`, query term builder, search support check.
- `migrations.rs`: `migration_files(dir) -> Result<Vec<MigrationFile>, DataError>`, `apply(conn: &mut Connection, dir: &Path) -> Result<MigrationReport, DataError>`, `checksum_hex(bytes: &[u8]) -> String`.

## Implementation plan

| Card | Owns (write) | Depends on | Deliverable | Acceptance |
|---|---|---|---|---|
| DATA-1 | `crates/railui-data/src/error.rs`, `types.rs`, `sql.rs`, `validate.rs`, `repo.rs` | Integrator: `Cargo.toml`, `src/lib.rs` stubs, `railui-core` schema types | CRUD repository without search/migrations | `cargo test -p railui-data --test repository`; `connection()` setup checks |
| DATA-2 | `crates/railui-data/src/migrations.rs`, `fts.rs`, `migrations` tests | DATA-1 types and repo hooks; integrator wires `mod` and `Repository` methods | Migration runner and FTS5 search/list | `cargo test -p railui-data --test migrations --test search` |
| DATA-3 | `crates/railui-data/examples/bench_100k.rs`, `benches` if needed, `docs/roadmap/evidence/data-bench.md` not in data crate | DATA-1/2 | 100k seed + search/list timings | `cargo run --release -p railui-data --example bench_100k` prints timings and exits 0 |
| DATA-T | `crates/railui-data/tests/repository.rs`, `tests/migrations.rs`, `tests/search.rs` | Can be written against contract stubs in parallel, but must pass only after DATA-1/2 | Integration tests | `cargo test -p railui-data` |

Cards DATA-1 and DATA-2 both need `Repository` methods in `repo.rs`; to keep one owner per file, DATA-2 exposes free functions in `migrations.rs`/`fts.rs`, and the integrator adds the two `Repository` method bodies in `repo.rs` (or DATA-1 implements `apply_migrations`/`list` hooks calling the DATA-2 stubs fixed in the contract). Tests for unique/validation belong to DATA-1; FTS/migration tests to DATA-2. No card edits `Cargo.toml` or `Cargo.lock`.

## Acceptance checks

Run from the workspace root unless noted:

1. `cargo test -p railui-data` → 0 failures. Coverage:
   - insert applies defaults and returns `id`, `created_at`, `updated_at`; update changes fields and `updated_at`; get/list/delete behavior; delete-missing returns `false`.
   - unknown resource/field, read-only field, missing required, empty required text, wrong JSON type, bad datetime, integer overflow, non-finite float.
   - unique pre-check and DB constraint fallback return `Unique { resource, field }`; updating the same row with its own unique value succeeds.
   - pagination boundaries: offset 0/limit 1/last partial page; limit 0→50 and >500→500; deterministic order for ties; sort ASC/DESC by `id`, text, integer; unknown sort field rejected.
   - identifier safety rejects `Bad-Name`, `sqlite_master`, `railui_fts_posts`, system field names, and empty names; sort/search inputs with `"`, `*`, `OR`, `-` never reach SQL as syntax.
   - row conversion round-trips all six types and booleans come back as JSON `true`/`false`.
2. `cargo test -p railui-data --test migrations` → applies `0001_*` once, rerun applies nothing, checksum drift fails with `MigrationModified`, SQL error rolls back that migration, invalid filename fails.
3. FTS5 checks: insert/update/delete row updates search results; multi-term prefix AND; phrase search; empty/whitespace search returns all; punctuation-only non-empty search returns empty; search on a resource with no searchable fields returns `SearchUnsupported`; empty database returns total 0.
4. `cargo run --release -p railui-data --example bench_100k` → seeds 100,000 rows into a file DB in a transaction, runs warm searches (rare term, common term + rare term) at least 20 times, and list pages; prints p50/p95 in milliseconds. Expected target: search p95 under 50 ms; page fetch (`id DESC`, limit 50) under 30 ms. **Unverified until run.**
5. Local sanity observation (verified this run, system sqlite3 3.54.1, in-memory, 100k rows): bulk insert plus FTS build took about 0.12 s; rare-term prefix count took about 0.1 ms; common-term AND rare-term count took about 2.6 ms. This is an observation, not a benchmark pass.

## Risks and open questions

- **Unindexed sort cost (estimate):** FTS and unique fields are indexed; sorting by an arbitrary non-indexed column on 100k rows still sorts in SQLite and may exceed 30 ms. Default sort is `id DESC`. Add an `indexed` schema flag later if measured sorting becomes a problem.
- **Unicode tokenization (decision/limitation):** FTS5 `unicode61` plus prefix tokens works for Latin words and partial prefixes. CJK text is not word-segmented; whole CJK spans become single tokens, so substring search inside a CJK phrase may miss. Document as a 1.0 limitation.
- **Validation ownership (decision proposed):** row-level validation is placed in `railui-data`; `railui-core` keeps schema validation. The outline lists field validation under core, so the integrator must accept this boundary or move the function and keep the error contract.
- **Defaults at DDL vs runtime (estimate):** codegen must escape literal defaults and handle optional unique fields; a mismatch between DDL defaults and runtime validation defaults could cause surprises. Migration tests generated by codegen are the guard.
- **Connection topology (decision):** one synchronous connection on the UI thread is enough for the 50 ms search target on 100k rows, but long writes will block frames. Writes are small user actions; background work is out of scope for 1.0.
- **Benchmark honesty (decision):** a single local run is an observation. Port target claims only after running the release bench on the named Linux test machine with the JSON output retained.
- **Backup/recovery:** WAL leaves `-wal`/`-shm` files. No backup command in 1.0; users copy the database while the app is closed. Document it.
