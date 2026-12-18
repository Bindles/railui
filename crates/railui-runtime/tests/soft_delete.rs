//! Runtime soft delete and trash flows through `RuntimeStore`, record helpers,
//! error mapping, and schema/database verification.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use railui_core::Schema;
use railui_data::{DataError, ListQuery, Page, Record};
use railui_runtime::{RuntimeStore, map_data_error, record_is_trashed, record_to_form};
use serde_json::{Value, json};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

const SCHEMA: &str = r#"{
  "version": 1,
  "resources": [
    {
      "name": "Post",
      "table": "posts",
      "soft_delete": true,
      "fields": [
        { "name": "title", "type": "text", "required": true },
        { "name": "slug", "type": "text", "required": false, "unique": true }
      ]
    },
    {
      "name": "Note",
      "table": "notes",
      "fields": [
        { "name": "body", "type": "text", "required": true }
      ]
    }
  ]
}"#;

const SOFT_DELETE_MIGRATION: &str = r#"
CREATE TABLE "posts" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "title" TEXT NOT NULL,
  "slug" TEXT,
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "deleted_at" TEXT,
  "restored_at" TEXT
);
CREATE UNIQUE INDEX "railui_uq_posts_slug" ON "posts" ("slug") WHERE "deleted_at" IS NULL;
CREATE TABLE "notes" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "body" TEXT NOT NULL,
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
"#;

fn unique_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after unix epoch")
        .as_nanos();
    let counter = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "railui-runtime-soft-delete-{tag}-{}-{nanos}-{counter}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn project_with_migration(tag: &str, sql: &str) -> (PathBuf, Schema) {
    let dir = unique_temp_dir(tag);
    let migrations = dir.join("migrations");
    fs::create_dir_all(&migrations).expect("create migrations dir");
    fs::write(dir.join("schema.json"), SCHEMA).expect("write schema");
    fs::write(migrations.join("0001_create_tables.sql"), sql).expect("write migration");
    let schema = Schema::from_json_str(SCHEMA).expect("schema parses");
    (dir, schema)
}

fn open_store(tag: &str) -> (PathBuf, RuntimeStore) {
    let (dir, schema) = project_with_migration(tag, SOFT_DELETE_MIGRATION);
    let store = RuntimeStore::open(&dir, schema).expect("store opens");
    assert_eq!(store.verify_schema_matches_database(), Ok(()));
    (dir, store)
}

fn page_query() -> ListQuery {
    ListQuery {
        search: None,
        sort: None,
        page: Page::new(0, 50),
    }
}

fn insert_post(store: &mut RuntimeStore, title: &str, slug: Option<&str>) -> i64 {
    let mut record = Record::new();
    record.insert("title".into(), json!(title));
    record.insert("slug".into(), json!(slug));
    let saved = store.insert("Post", &record).expect("post inserts");
    saved["id"].as_i64().expect("saved id")
}

fn post_record(title: &str, slug: Option<&str>) -> Record {
    let mut record = Record::new();
    record.insert("title".into(), json!(title));
    record.insert("slug".into(), json!(slug));
    record
}

#[test]
fn soft_delete_hides_from_active_list_and_trash_lists_and_restores() {
    let (project, mut store) = open_store("flow");

    let first_id = insert_post(&mut store, "First", Some("first"));
    let second_id = insert_post(&mut store, "Second", Some("second"));
    let query = page_query();
    assert_eq!(store.list("Post", &query).unwrap().total, 2);

    assert!(store.delete("Post", first_id).unwrap());
    // A second delete of an already trashed row is a no-op.
    assert!(!store.delete("Post", first_id).unwrap());

    let active = store.list("Post", &query).unwrap();
    assert_eq!(active.total, 1);
    assert_eq!(active.rows[0]["id"], json!(second_id));

    let trashed = store.list_trashed("Post", &query).unwrap();
    assert_eq!(trashed.total, 1);
    assert_eq!(trashed.rows[0]["id"], json!(first_id));
    let trashed_record = &trashed.rows[0];
    assert!(
        trashed_record["deleted_at"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
    );
    assert!(trashed_record["restored_at"].is_null());
    assert!(record_is_trashed(trashed_record));

    // Active get hides the row, get_any still returns it, and editing is blocked.
    assert!(store.get("Post", first_id).unwrap().is_none());
    let any = store
        .get_any("Post", first_id)
        .unwrap()
        .expect("trashed row");
    assert!(record_is_trashed(&any));
    assert!(
        record_to_form(store.schema().resource("Post").unwrap(), &any)
            .text
            .contains_key("title")
    );

    let err = store
        .update("Post", first_id, &post_record("Changed", Some("first")))
        .unwrap_err();
    assert!(matches!(
        err,
        DataError::RecordInTrash { ref resource, id } if resource == "Post" && id == first_id
    ));
    let ui = map_data_error(err);
    assert!(ui.message.contains("in the trash"), "{}", ui.message);
    assert!(
        ui.message.contains("restore it before editing"),
        "{}",
        ui.message
    );

    // Restore returns the row to active lists and records restored_at.
    assert!(store.restore("Post", first_id).unwrap());
    assert!(!store.restore("Post", first_id).unwrap());
    assert_eq!(store.list("Post", &query).unwrap().total, 2);
    assert_eq!(store.list_trashed("Post", &query).unwrap().total, 0);
    let restored = store.get("Post", first_id).unwrap().expect("active row");
    assert!(restored["deleted_at"].is_null());
    assert!(
        restored["restored_at"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
    );
    assert!(!record_is_trashed(&restored));

    fs::remove_dir_all(project).expect("cleanup");
}

#[test]
fn restore_reports_unique_conflicts_and_keeps_row_in_trash() {
    let (project, mut store) = open_store("unique");
    let query = page_query();

    let trashed_id = insert_post(&mut store, "Original", Some("taken"));
    assert!(store.delete("Post", trashed_id).unwrap());
    let active_id = insert_post(&mut store, "Replacement", Some("taken"));

    let err = store.restore("Post", trashed_id).unwrap_err();
    assert!(matches!(
        err,
        DataError::Unique { ref resource, ref field } if resource == "Post" && field == "slug"
    ));
    let ui = map_data_error(err);
    assert_eq!(ui.message, "`slug` must be unique");
    assert!(ui.fields.contains_key("slug"));

    assert_eq!(store.list("Post", &query).unwrap().total, 1);
    assert_eq!(
        store.list("Post", &query).unwrap().rows[0]["id"],
        json!(active_id)
    );
    let trashed = store.list_trashed("Post", &query).unwrap();
    assert_eq!(trashed.total, 1);
    assert_eq!(trashed.rows[0]["id"], json!(trashed_id));

    // Once the active conflicting row is trashed, restoring the first succeeds.
    assert!(store.delete("Post", active_id).unwrap());
    assert!(store.restore("Post", trashed_id).unwrap());
    let active = store.list("Post", &query).unwrap();
    assert_eq!(active.total, 1);
    assert_eq!(active.rows[0]["id"], json!(trashed_id));

    fs::remove_dir_all(project).expect("cleanup");
}

#[test]
fn purge_permanently_removes_rows_from_trash_and_active_tables() {
    let (project, mut store) = open_store("purge");
    let query = page_query();
    let id = insert_post(&mut store, "Temporary", Some("temp"));

    assert!(store.delete("Post", id).unwrap());
    assert_eq!(store.list_trashed("Post", &query).unwrap().total, 1);
    assert!(store.purge("Post", id).unwrap());
    assert!(!store.purge("Post", id).unwrap());
    assert_eq!(store.list_trashed("Post", &query).unwrap().total, 0);
    assert!(store.get_any("Post", id).unwrap().is_none());

    // Purging an active row is also a hard delete.
    let active_id = insert_post(&mut store, "Active", Some("active"));
    assert!(store.purge("Post", active_id).unwrap());
    assert!(store.get("Post", active_id).unwrap().is_none());

    fs::remove_dir_all(project).expect("cleanup");
}

#[test]
fn non_soft_resources_reject_trash_operations_and_keep_hard_delete() {
    let (project, mut store) = open_store("non-soft");
    let query = page_query();

    let mut note = Record::new();
    note.insert("body".into(), json!("hello"));
    let saved = store.insert("Note", &note).unwrap();
    let note_id = saved["id"].as_i64().unwrap();
    assert!(!saved.contains_key("deleted_at"));

    let err = store.list_trashed("Note", &query).unwrap_err();
    assert!(matches!(
        err,
        DataError::SoftDeleteNotEnabled { ref resource } if resource == "Note"
    ));
    let ui = map_data_error(err);
    assert!(
        ui.message.contains("does not use soft delete"),
        "{}",
        ui.message
    );

    let err = store.restore("Note", note_id).unwrap_err();
    assert!(matches!(
        err,
        DataError::SoftDeleteNotEnabled { ref resource } if resource == "Note"
    ));

    assert!(store.get_any("Note", note_id).unwrap().is_some());
    assert!(store.delete("Note", note_id).unwrap());
    assert!(store.get("Note", note_id).unwrap().is_none());
    assert!(store.get_any("Note", note_id).unwrap().is_none());

    fs::remove_dir_all(project).expect("cleanup");
}

#[test]
fn verify_schema_requires_soft_delete_columns_only_for_soft_resources() {
    let missing_columns_sql = r#"
CREATE TABLE "posts" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "title" TEXT NOT NULL,
  "slug" TEXT,
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE UNIQUE INDEX "railui_uq_posts_slug" ON "posts" ("slug");
CREATE TABLE "notes" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "body" TEXT NOT NULL,
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
"#;
    let (project, schema) = project_with_migration("verify-missing", missing_columns_sql);
    let store = RuntimeStore::open(&project, schema).unwrap();
    let err = store
        .verify_schema_matches_database()
        .expect_err("missing soft delete columns must fail");
    assert!(err.contains("resource `Post`"), "{err}");
    assert!(err.contains("missing column(s)"), "{err}");
    assert!(err.contains("`deleted_at`"), "{err}");
    assert!(err.contains("`restored_at`"), "{err}");
    assert!(err.contains("railui migrate"), "{err}");
    fs::remove_dir_all(project).expect("cleanup");
}

#[test]
fn record_is_trashed_only_when_deleted_at_has_a_value() {
    let mut record = Record::new();
    record.insert("id".into(), json!(1));
    assert!(!record_is_trashed(&record));
    record.insert("deleted_at".into(), Value::Null);
    assert!(!record_is_trashed(&record));
    record.insert("deleted_at".into(), json!(""));
    assert!(!record_is_trashed(&record));
    record.insert("deleted_at".into(), json!("2026-12-18T10:00:00.000Z"));
    assert!(record_is_trashed(&record));
}

#[test]
fn delete_confirm_and_error_messages_cover_trash_actions() {
    let ui = map_data_error(DataError::RecordInTrash {
        resource: "Post".into(),
        id: 7,
    });
    assert_eq!(
        ui.message,
        "`Post` #7 is in the trash; restore it before editing"
    );
    assert!(ui.fields.is_empty());

    let ui = map_data_error(DataError::SoftDeleteNotEnabled {
        resource: "Note".into(),
    });
    assert_eq!(ui.message, "`Note` does not use soft delete");
    assert!(ui.fields.is_empty());
}
