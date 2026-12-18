use railui_core::Schema;
use railui_data::{DataError, FieldErrorCode, ListQuery, Page, Record, Repository, Sort, SortDir};
use serde_json::{Value, json};

const SOFT_SCHEMA: &str = r#"{
  "version": 1,
  "resources": [
    {
      "name": "Tag",
      "table": "tags",
      "soft_delete": true,
      "fields": [
        { "name": "title", "type": "text", "required": true, "searchable": true },
        { "name": "slug", "type": "text", "unique": true }
      ]
    },
    {
      "name": "Post",
      "table": "posts",
      "fields": [
        { "name": "title", "type": "text", "required": true },
        { "name": "tag", "type": "integer", "references": "Tag" }
      ]
    }
  ]
}"#;

const SOFT_DDL: &str = r#"
CREATE TABLE "tags" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "title" TEXT NOT NULL,
  "slug" TEXT,
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "deleted_at" TEXT,
  "restored_at" TEXT
);
CREATE UNIQUE INDEX "railui_uq_tags_slug" ON "tags"("slug") WHERE "deleted_at" IS NULL;
CREATE UNIQUE INDEX "railui_uq_tags_title" ON "tags"("title") WHERE "deleted_at" IS NULL;
CREATE TABLE "posts" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "title" TEXT NOT NULL,
  "tag" INTEGER REFERENCES "tags"("id"),
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE VIRTUAL TABLE "railui_fts_tags" USING fts5(
  "title",
  content='tags', content_rowid='id',
  tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER "railui_ai_tags" AFTER INSERT ON "tags" BEGIN
  INSERT INTO "railui_fts_tags"(rowid, "title") VALUES (new."id", new."title");
END;
CREATE TRIGGER "railui_ad_tags" AFTER DELETE ON "tags" BEGIN
  INSERT INTO "railui_fts_tags"("railui_fts_tags", rowid, "title")
  VALUES ('delete', old."id", old."title");
END;
CREATE TRIGGER "railui_au_tags" AFTER UPDATE ON "tags" BEGIN
  INSERT INTO "railui_fts_tags"("railui_fts_tags", rowid, "title")
  VALUES ('delete', old."id", old."title");
  INSERT INTO "railui_fts_tags"(rowid, "title") VALUES (new."id", new."title");
END;
"#;

fn soft_repo() -> Repository {
    let schema = Schema::from_json_str(SOFT_SCHEMA).unwrap();
    let repo = Repository::open_in_memory(schema).unwrap();
    repo.connection().execute_batch(SOFT_DDL).unwrap();
    repo
}

fn record(pairs: &[(&str, Value)]) -> Record {
    let mut out = Record::new();
    for (key, value) in pairs {
        out.insert((*key).to_string(), value.clone());
    }
    out
}

fn insert_tag(repo: &mut Repository, title: &str, slug: Option<&str>) -> i64 {
    let mut pairs = vec![("title", json!(title))];
    if let Some(slug) = slug {
        pairs.push(("slug", json!(slug)));
    }
    let saved = repo.insert("Tag", &record(&pairs)).unwrap();
    saved["id"].as_i64().unwrap()
}

fn page_with_search(search: Option<&str>, sort: Option<(&str, SortDir)>) -> ListQuery {
    ListQuery {
        search: search.map(str::to_string),
        sort: sort.map(|(field, dir)| Sort {
            field: field.to_string(),
            dir,
        }),
        page: Page::default(),
    }
}

#[test]
fn soft_delete_hides_rows_and_tracks_timestamps() {
    let mut repo = soft_repo();
    let hello_id = insert_tag(&mut repo, "Hello world", Some("alpha"));
    let world_id = insert_tag(&mut repo, "Goodbye moon", Some("beta"));
    let third_id = insert_tag(&mut repo, "Another hello", Some("gamma"));

    let created = repo.get("Tag", hello_id).unwrap().unwrap();
    assert_eq!(created["deleted_at"], Value::Null);
    assert_eq!(created["restored_at"], Value::Null);

    assert!(repo.delete("Tag", hello_id).unwrap());
    assert!(!repo.delete("Tag", hello_id).unwrap());
    assert!(repo.delete("Tag", world_id).unwrap());

    // Active reads hide both trashed rows.
    assert_eq!(repo.get("Tag", hello_id).unwrap(), None);
    let active = repo.list("Tag", &ListQuery::default()).unwrap();
    assert_eq!(active.total, 1);
    assert_eq!(active.rows.len(), 1);
    assert_eq!(active.rows[0]["id"], json!(third_id));
    assert_eq!(repo.count("Tag", None).unwrap(), 1);
    assert_eq!(repo.count("Tag", Some("hello")).unwrap(), 1);
    assert_eq!(
        repo.list("Tag", &page_with_search(Some("hello"), None))
            .unwrap()
            .total,
        1
    );
    assert!(matches!(
        repo.update(
            "Tag",
            hello_id,
            &record(&[("title", json!("Changed"))])
        )
        .unwrap_err(),
        DataError::RecordInTrash { resource, id } if resource == "Tag" && id == hello_id
    ));
    // The trash check runs before field validation, so even an invalid payload
    // reports that the row is in the trash.
    assert!(matches!(
        repo.update("Tag", hello_id, &record(&[])).unwrap_err(),
        DataError::RecordInTrash { resource, id } if resource == "Tag" && id == hello_id
    ));
    assert!(matches!(
        repo.update("Tag", 9999, &record(&[])).unwrap_err(),
        DataError::NotFound { resource, id } if resource == "Tag" && id == 9999
    ));

    // Trash reads include trashed rows and expose deleted_at.
    let trashed = repo.list_trashed("Tag", &ListQuery::default()).unwrap();
    assert_eq!(trashed.total, 2);
    let trashed_hello = repo.get_any("Tag", hello_id).unwrap().unwrap();
    assert!(trashed_hello["deleted_at"].is_string());
    assert_eq!(trashed_hello["restored_at"], Value::Null);
    let filtered = repo
        .list_trashed("Tag", &page_with_search(Some("hello"), None))
        .unwrap();
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.rows[0]["id"], json!(hello_id));
    assert_eq!(
        repo.list_trashed("Tag", &page_with_search(Some("moon"), None))
            .unwrap()
            .rows
            .len(),
        1
    );
    let sorted = repo
        .list_trashed(
            "Tag",
            &page_with_search(None, Some(("deleted_at", SortDir::Desc))),
        )
        .unwrap();
    assert_eq!(sorted.total, 2);
    assert_eq!(
        repo.list_trashed(
            "Tag",
            &ListQuery {
                page: Page::new(1, 1),
                ..ListQuery::default()
            }
        )
        .unwrap()
        .rows
        .len(),
        1
    );

    // Non-soft resources reject trash sorting and trash listing.
    assert!(matches!(
        repo.list(
            "Post",
            &page_with_search(None, Some(("deleted_at", SortDir::Asc)))
        )
        .unwrap_err(),
        DataError::UnknownField { field, .. } if field == "deleted_at"
    ));
    assert!(matches!(
        repo.list_trashed("Post", &ListQuery::default())
            .unwrap_err(),
        DataError::SoftDeleteNotEnabled { resource } if resource == "Post"
    ));
    assert!(matches!(
        repo.restore("Post", 1).unwrap_err(),
        DataError::SoftDeleteNotEnabled { resource } if resource == "Post"
    ));
    assert_eq!(repo.get_any("Post", 999).unwrap(), None);
}

#[test]
fn restore_checks_active_unique_conflicts_and_purge_is_permanent() {
    let mut repo = soft_repo();
    let first = insert_tag(&mut repo, "First", Some("same"));
    assert!(matches!(
        repo.insert("Tag", &record(&[("title", json!("Dup")), ("slug", json!("same"))]))
            .unwrap_err(),
        DataError::Unique { resource, field } if resource == "Tag" && field == "slug"
    ));
    assert!(repo.delete("Tag", first).unwrap());
    let second = insert_tag(&mut repo, "Second", Some("same"));

    assert!(matches!(
        repo.restore("Tag", first).unwrap_err(),
        DataError::Unique { resource, field } if resource == "Tag" && field == "slug"
    ));
    let still_trashed = repo.get_any("Tag", first).unwrap().unwrap();
    assert!(still_trashed["deleted_at"].is_string());
    assert_eq!(still_trashed["restored_at"], Value::Null);

    assert!(repo.delete("Tag", second).unwrap());
    assert!(repo.restore("Tag", first).unwrap());
    assert!(!repo.restore("Tag", first).unwrap());
    assert!(!repo.restore("Tag", 9999).unwrap());
    let restored = repo.get("Tag", first).unwrap().unwrap();
    assert_eq!(restored["deleted_at"], Value::Null);
    assert!(restored["restored_at"].is_string());
    assert_eq!(
        repo.list_trashed("Tag", &ListQuery::default())
            .unwrap()
            .total,
        1
    );
    assert!(matches!(
        repo.restore("Tag", second).unwrap_err(),
        DataError::Unique { field, .. } if field == "slug"
    ));

    assert!(repo.purge("Tag", second).unwrap());
    assert!(!repo.purge("Tag", second).unwrap());
    assert_eq!(repo.get_any("Tag", second).unwrap(), None);
    assert_eq!(
        repo.list_trashed("Tag", &ListQuery::default())
            .unwrap()
            .total,
        0
    );
}

#[test]
fn restore_translates_sqlite_unique_conflicts_for_undeclared_indexes() {
    let mut repo = soft_repo();
    let first = insert_tag(&mut repo, "Same title", Some("first"));
    assert!(repo.delete("Tag", first).unwrap());
    let replacement = insert_tag(&mut repo, "Same title", Some("second"));

    // `title` has a partial unique index in the database but is not declared
    // `unique` in the schema. Restore must still report DataError::Unique.
    let err = repo.restore("Tag", first).unwrap_err();
    assert!(
        matches!(&err, DataError::Unique { resource, field } if resource == "Tag" && field == "title"),
        "{err:?}"
    );
    assert!(repo.get_any("Tag", first).unwrap().unwrap()["deleted_at"].is_string());

    assert!(repo.delete("Tag", replacement).unwrap());
    assert!(repo.restore("Tag", first).unwrap());
    assert_eq!(repo.list("Tag", &ListQuery::default()).unwrap().total, 1);
}

#[test]
fn soft_delete_blocks_hard_delete_and_references_to_trashed_targets() {
    let mut repo = soft_repo();
    let tag_id = insert_tag(&mut repo, "Referenced", Some("ref"));
    let post = repo
        .insert(
            "Post",
            &record(&[("title", json!("Post one")), ("tag", json!(tag_id))]),
        )
        .unwrap();
    let post_id = post["id"].as_i64().unwrap();

    assert!(matches!(
        repo.delete("Tag", tag_id).unwrap_err(),
        DataError::ReferenceInUse { resource, id, by_resource, by_field }
            if resource == "Tag" && id == tag_id && by_resource == "Post" && by_field == "tag"
    ));
    assert!(matches!(
        repo.purge("Tag", tag_id).unwrap_err(),
        DataError::ReferenceInUse { .. }
    ));

    assert!(repo.delete("Post", post_id).unwrap());
    assert!(!repo.delete("Post", post_id).unwrap());
    assert_eq!(repo.get("Post", post_id).unwrap(), None);
    assert!(repo.delete("Tag", tag_id).unwrap());
    assert!(matches!(
        repo.insert(
            "Post",
            &record(&[("title", json!("Late")), ("tag", json!(tag_id))])
        )
        .unwrap_err(),
        DataError::Validation(errors)
            if errors.iter().any(|e| e.field == "tag" && e.code == FieldErrorCode::MissingReference)
    ));
}

#[test]
fn system_fields_are_read_only() {
    let mut repo = soft_repo();
    for field in ["deleted_at", "restored_at"] {
        let err = repo
            .insert(
                "Tag",
                &record(&[("title", json!("X")), (field, json!("now"))]),
            )
            .unwrap_err();
        assert!(
            matches!(&err, DataError::ReadOnlyField(name) if name == field),
            "{err:?}"
        );
    }
    let id = insert_tag(&mut repo, "Editable", Some("edit"));
    let err = repo
        .update(
            "Tag",
            id,
            &record(&[("title", json!("Y")), ("deleted_at", json!("now"))]),
        )
        .unwrap_err();
    assert!(
        matches!(&err, DataError::ReadOnlyField(name) if name == "deleted_at"),
        "{err:?}"
    );
}
