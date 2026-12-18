use railui_core::{Schema, relation_display_key};
use railui_data::{DataError, FieldErrorCode, ListQuery, Page, Record, Repository, Sort, SortDir};
use serde_json::{Value, json};

const RELATION_SCHEMA: &str = r#"{
  "version": 1,
  "resources": [
    {
      "name": "Author",
      "table": "authors",
      "fields": [
        { "name": "name", "type": "text", "required": true },
        { "name": "code", "type": "text" },
        { "name": "bio", "type": "long_text" }
      ]
    },
    {
      "name": "Post",
      "table": "posts",
      "fields": [
        { "name": "title", "type": "text", "required": true, "searchable": true },
        { "name": "author", "type": "integer", "references": "Author" },
        { "name": "editor", "type": "integer", "references": "Author", "display_field": "code" }
      ]
    }
  ]
}"#;

const RELATION_DDL: &str = r#"
CREATE TABLE "authors" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "code" TEXT,
  "bio" TEXT,
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE TABLE "posts" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "title" TEXT NOT NULL,
  "author" INTEGER REFERENCES "authors"("id"),
  "editor" INTEGER REFERENCES "authors"("id"),
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE VIRTUAL TABLE "railui_fts_posts" USING fts5(
  "title",
  content='posts', content_rowid='id',
  tokenize='unicode61 remove_diacritics 2'
);
CREATE TRIGGER "railui_ai_posts" AFTER INSERT ON "posts" BEGIN
  INSERT INTO "railui_fts_posts"(rowid, "title") VALUES (new."id", new."title");
END;
CREATE TRIGGER "railui_ad_posts" AFTER DELETE ON "posts" BEGIN
  INSERT INTO "railui_fts_posts"("railui_fts_posts", rowid, "title")
  VALUES ('delete', old."id", old."title");
END;
CREATE TRIGGER "railui_au_posts" AFTER UPDATE ON "posts" BEGIN
  INSERT INTO "railui_fts_posts"("railui_fts_posts", rowid, "title")
  VALUES ('delete', old."id", old."title");
  INSERT INTO "railui_fts_posts"(rowid, "title") VALUES (new."id", new."title");
END;
"#;

const SELF_SCHEMA: &str = r#"{
  "version": 1,
  "resources": [
    {
      "name": "Node",
      "table": "nodes",
      "fields": [
        { "name": "name", "type": "text", "required": true },
        { "name": "parent", "type": "integer", "references": "Node" }
      ]
    }
  ]
}"#;

const SELF_DDL: &str = r#"
CREATE TABLE "nodes" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "parent" INTEGER REFERENCES "nodes"("id"),
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
"#;

fn relation_repo() -> Repository {
    let schema = Schema::from_json_str(RELATION_SCHEMA).unwrap();
    let repo = Repository::open_in_memory(schema).unwrap();
    repo.connection().execute_batch(RELATION_DDL).unwrap();
    repo
}

fn self_repo() -> Repository {
    let schema = Schema::from_json_str(SELF_SCHEMA).unwrap();
    let repo = Repository::open_in_memory(schema).unwrap();
    repo.connection().execute_batch(SELF_DDL).unwrap();
    repo
}

fn record(pairs: &[(&str, Value)]) -> Record {
    let mut out = Record::new();
    for (key, value) in pairs {
        out.insert((*key).to_string(), value.clone());
    }
    out
}

fn insert_author(repo: &mut Repository, name: &str, code: Option<&str>) -> i64 {
    let mut pairs = vec![("name", json!(name))];
    if let Some(code) = code {
        pairs.push(("code", json!(code)));
    }
    let saved = repo.insert("Author", &record(&pairs)).unwrap();
    saved["id"].as_i64().unwrap()
}

#[test]
fn joined_displays_flow_through_crud_list_search_paging_and_sort() {
    let mut repo = relation_repo();
    let ada = insert_author(&mut repo, "Ada", Some("A1"));
    let grace = insert_author(&mut repo, "Grace", Some("G2"));

    let created = repo
        .insert(
            "Post",
            &record(&[("title", json!("Hello")), ("author", json!(ada))]),
        )
        .unwrap();
    let post_id = created["id"].as_i64().unwrap();
    assert_eq!(created["author"], json!(ada));
    assert_eq!(created[&relation_display_key("author")], json!("Ada"));
    assert_eq!(created["editor"], Value::Null);
    assert_eq!(
        created.get(&relation_display_key("editor")),
        Some(&Value::Null)
    );
    assert_eq!(repo.get("Post", post_id).unwrap().unwrap(), created);

    let updated = repo
        .update(
            "Post",
            post_id,
            &record(&[
                ("title", json!("Hello")),
                ("author", json!(grace)),
                ("editor", json!(ada)),
            ]),
        )
        .unwrap();
    assert_eq!(updated[&relation_display_key("author")], json!("Grace"));
    assert_eq!(updated[&relation_display_key("editor")], json!("A1"));

    let ada_record = repo.get("Author", ada).unwrap().unwrap();
    repo.update(
        "Author",
        ada,
        &record(&[
            ("name", json!("Ada Lovelace")),
            ("code", json!("A1")),
            ("bio", ada_record["bio"].clone()),
        ]),
    )
    .unwrap();

    let listed = repo.list("Post", &ListQuery::default()).unwrap();
    assert_eq!(listed.total, 1);
    assert_eq!(
        listed.rows[0][&relation_display_key("author")],
        json!("Grace")
    );
    assert_eq!(listed.rows[0][&relation_display_key("editor")], json!("A1"));

    let mut pairs = vec![("title", json!("Other")), ("author", json!(ada))];
    pairs.push(("editor", json!(null)));
    repo.insert("Post", &record(&pairs)).unwrap();

    let found = repo
        .list(
            "Post",
            &ListQuery {
                search: Some("Hello".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.rows[0]["id"], json!(post_id));
    assert_eq!(found.rows[0][&relation_display_key("editor")], json!("A1"));

    let paged = repo
        .list(
            "Post",
            &ListQuery {
                search: None,
                sort: None,
                page: Page::new(1, 1),
            },
        )
        .unwrap();
    assert_eq!(paged.total, 2);
    assert_eq!(paged.rows.len(), 1);
    assert_eq!(paged.rows[0]["id"], json!(post_id));
    assert_eq!(
        paged.rows[0][&relation_display_key("author")],
        json!("Grace")
    );

    let sorted = repo
        .list(
            "Post",
            &ListQuery {
                search: None,
                sort: Some(Sort {
                    field: "author".into(),
                    dir: SortDir::Asc,
                }),
                page: Page::new(0, 50),
            },
        )
        .unwrap();
    let ids: Vec<i64> = sorted
        .rows
        .iter()
        .map(|row| row["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, [2, 1]);
    assert_eq!(
        sorted.rows[0][&relation_display_key("author")],
        json!("Ada Lovelace")
    );
}

#[test]
fn missing_references_fail_validation_without_writing() {
    let mut repo = relation_repo();
    let ada = insert_author(&mut repo, "Ada", Some("A1"));

    let err = repo
        .insert(
            "Post",
            &record(&[("title", json!("Bad")), ("author", json!(999))]),
        )
        .unwrap_err();
    match err {
        DataError::Validation(errors) => {
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].field, "author");
            assert_eq!(errors[0].code, FieldErrorCode::MissingReference);
            assert!(errors[0].message.contains("Author"));
            assert!(errors[0].message.contains("999"));
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert_eq!(repo.list("Post", &ListQuery::default()).unwrap().total, 0);

    let saved = repo
        .insert(
            "Post",
            &record(&[("title", json!("Ok")), ("author", json!(ada))]),
        )
        .unwrap();
    let post_id = saved["id"].as_i64().unwrap();
    let err = repo
        .update(
            "Post",
            post_id,
            &record(&[
                ("title", json!("Changed")),
                ("author", json!(999)),
                ("editor", json!(ada)),
            ]),
        )
        .unwrap_err();
    assert!(matches!(
        err,
        DataError::Validation(errors)
            if errors.iter().any(|e| e.field == "author" && e.code == FieldErrorCode::MissingReference)
    ));
    let unchanged = repo.get("Post", post_id).unwrap().unwrap();
    assert_eq!(unchanged["title"], json!("Ok"));
    assert_eq!(unchanged["author"], json!(ada));
    assert_eq!(unchanged["editor"], Value::Null);
    assert_eq!(unchanged[&relation_display_key("author")], json!("Ada"));
}

#[test]
fn optional_relations_can_be_cleared_to_null() {
    let mut repo = relation_repo();
    let ada = insert_author(&mut repo, "Ada", Some("A1"));
    let saved = repo
        .insert(
            "Post",
            &record(&[
                ("title", json!("Optional")),
                ("author", json!(ada)),
                ("editor", json!(ada)),
            ]),
        )
        .unwrap();
    let post_id = saved["id"].as_i64().unwrap();

    let cleared = repo
        .update(
            "Post",
            post_id,
            &record(&[
                ("title", json!("Optional")),
                ("author", json!(null)),
                ("editor", json!(null)),
            ]),
        )
        .unwrap();
    assert_eq!(cleared["author"], Value::Null);
    assert_eq!(cleared["editor"], Value::Null);
    assert_eq!(
        cleared.get(&relation_display_key("author")),
        Some(&Value::Null)
    );
    assert_eq!(
        cleared.get(&relation_display_key("editor")),
        Some(&Value::Null)
    );
    let listed = repo.list("Post", &ListQuery::default()).unwrap();
    assert_eq!(
        listed.rows[0].get(&relation_display_key("author")),
        Some(&Value::Null)
    );
}

#[test]
fn referenced_rows_cannot_be_deleted_until_references_are_cleared() {
    let mut repo = relation_repo();
    let ada = insert_author(&mut repo, "Ada", Some("A1"));
    let grace = insert_author(&mut repo, "Grace", Some("G2"));
    let saved = repo
        .insert(
            "Post",
            &record(&[
                ("title", json!("Linked")),
                ("author", json!(ada)),
                ("editor", json!(grace)),
            ]),
        )
        .unwrap();
    let post_id = saved["id"].as_i64().unwrap();

    let err = repo.delete("Author", ada).unwrap_err();
    assert!(matches!(
        err,
        DataError::ReferenceInUse { ref resource, id, ref by_resource, ref by_field }
            if resource == "Author" && id == ada && by_resource == "Post" && by_field == "author"
    ));
    assert!(repo.get("Author", ada).unwrap().is_some());

    let err = repo.delete("Author", grace).unwrap_err();
    assert!(matches!(
        err,
        DataError::ReferenceInUse { ref by_field, .. } if by_field == "editor"
    ));
    assert!(repo.get("Author", grace).unwrap().is_some());
    assert_eq!(
        repo.get("Post", post_id).unwrap().unwrap()["title"],
        json!("Linked")
    );

    repo.update(
        "Post",
        post_id,
        &record(&[
            ("title", json!("Linked")),
            ("author", json!(null)),
            ("editor", json!(null)),
        ]),
    )
    .unwrap();
    assert!(repo.delete("Author", ada).unwrap());
    assert!(repo.get("Author", ada).unwrap().is_none());
    assert!(!repo.delete("Author", ada).unwrap());
}

#[test]
fn self_references_block_other_rows_and_allow_deleting_the_row_itself() {
    let mut repo = self_repo();
    let root = repo
        .insert("Node", &record(&[("name", json!("Root"))]))
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let child = repo
        .insert(
            "Node",
            &record(&[("name", json!("Child")), ("parent", json!(root))]),
        )
        .unwrap()["id"]
        .as_i64()
        .unwrap();

    let err = repo.delete("Node", root).unwrap_err();
    assert!(matches!(
        err,
        DataError::ReferenceInUse { ref resource, id, ref by_resource, ref by_field }
            if resource == "Node" && id == root && by_resource == "Node" && by_field == "parent"
    ));
    assert!(repo.get("Node", root).unwrap().is_some());

    let self_id = repo
        .insert("Node", &record(&[("name", json!("Self"))]))
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let updated = repo
        .update(
            "Node",
            self_id,
            &record(&[("name", json!("Self")), ("parent", json!(self_id))]),
        )
        .unwrap();
    assert_eq!(updated[&relation_display_key("parent")], json!("Self"));
    assert!(repo.delete("Node", self_id).unwrap());
    assert!(repo.get("Node", self_id).unwrap().is_none());

    assert!(repo.delete("Node", child).unwrap());
    assert!(repo.delete("Node", root).unwrap());
    assert!(repo.get("Node", root).unwrap().is_none());
}
