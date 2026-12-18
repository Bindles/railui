#![allow(dead_code)]

use railui_core::{Field, FieldType, Resource, Schema};
use railui_data::{Record, Repository};
use serde_json::{Value, json};

pub fn field(
    name: &str,
    ty: FieldType,
    required: bool,
    unique: bool,
    searchable: bool,
    in_list: bool,
    default: Option<Value>,
) -> Field {
    Field {
        name: name.to_string(),
        ty,
        required,
        unique,
        searchable,
        in_list,
        search_weight: 1.0,
        references: None,
        display_field: None,
        label: None,
        default,
    }
}

pub fn posts_resource() -> Resource {
    Resource {
        name: "Post".to_string(),
        table: "posts".to_string(),
        soft_delete: false,
        fields: vec![
            field("title", FieldType::Text, true, false, true, true, None),
            field("body", FieldType::LongText, false, false, true, false, None),
            field(
                "published",
                FieldType::Boolean,
                false,
                false,
                false,
                true,
                Some(Value::Bool(false)),
            ),
        ],
    }
}

pub fn post_schema() -> Schema {
    Schema {
        version: 1,
        resources: vec![posts_resource()],
    }
}

pub fn items_resource() -> Resource {
    Resource {
        name: "Item".to_string(),
        table: "items".to_string(),
        soft_delete: false,
        fields: vec![
            field("name", FieldType::Text, true, false, false, true, None),
            field(
                "notes",
                FieldType::LongText,
                false,
                false,
                false,
                false,
                None,
            ),
            field("qty", FieldType::Integer, false, false, false, true, None),
            field("price", FieldType::Float, false, false, false, true, None),
            field(
                "active",
                FieldType::Boolean,
                false,
                false,
                false,
                true,
                Some(Value::Bool(true)),
            ),
            field("due", FieldType::DateTime, false, false, false, true, None),
            field("code", FieldType::Text, false, true, false, true, None),
        ],
    }
}

pub fn item_schema() -> Schema {
    Schema {
        version: 1,
        resources: vec![items_resource()],
    }
}

pub const POSTS_DDL: &str = r#"
CREATE TABLE "posts" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "title" TEXT NOT NULL,
  "body" TEXT,
  "published" INTEGER DEFAULT 0 CHECK ("published" IS NULL OR "published" IN (0,1)),
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE VIRTUAL TABLE "railui_fts_posts" USING fts5(
  "title", "body",
  content='posts', content_rowid='id',
  tokenize='unicode61 remove_diacritics 2'
);
CREATE VIRTUAL TABLE "railui_fts_posts_cjk" USING fts5(
  "title", "body",
  content='posts', content_rowid='id',
  tokenize='trigram remove_diacritics 2'
);
CREATE TRIGGER "railui_ai_posts" AFTER INSERT ON "posts" BEGIN
  INSERT INTO "railui_fts_posts"(rowid, "title", "body") VALUES (new."id", new."title", new."body");
  INSERT INTO "railui_fts_posts_cjk"(rowid, "title", "body") VALUES (new."id", new."title", new."body");
END;
CREATE TRIGGER "railui_ad_posts" AFTER DELETE ON "posts" BEGIN
  INSERT INTO "railui_fts_posts"("railui_fts_posts", rowid, "title", "body")
  VALUES ('delete', old."id", old."title", old."body");
  INSERT INTO "railui_fts_posts_cjk"("railui_fts_posts_cjk", rowid, "title", "body")
  VALUES ('delete', old."id", old."title", old."body");
END;
CREATE TRIGGER "railui_au_posts" AFTER UPDATE ON "posts" BEGIN
  INSERT INTO "railui_fts_posts"("railui_fts_posts", rowid, "title", "body")
  VALUES ('delete', old."id", old."title", old."body");
  INSERT INTO "railui_fts_posts"(rowid, "title", "body") VALUES (new."id", new."title", new."body");
  INSERT INTO "railui_fts_posts_cjk"("railui_fts_posts_cjk", rowid, "title", "body")
  VALUES ('delete', old."id", old."title", old."body");
  INSERT INTO "railui_fts_posts_cjk"(rowid, "title", "body") VALUES (new."id", new."title", new."body");
END;
"#;

/// DDL from railui 1.0 before the CJK trigram index existed.
pub const POSTS_DDL_LEGACY: &str = r#"
CREATE TABLE "posts" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "title" TEXT NOT NULL,
  "body" TEXT,
  "published" INTEGER DEFAULT 0 CHECK ("published" IS NULL OR "published" IN (0,1)),
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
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
"#;

pub const ITEMS_DDL: &str = r#"
CREATE TABLE "items" (
  "id" INTEGER PRIMARY KEY AUTOINCREMENT,
  "name" TEXT NOT NULL,
  "notes" TEXT,
  "qty" INTEGER,
  "price" REAL,
  "active" INTEGER DEFAULT 1 CHECK ("active" IS NULL OR "active" IN (0,1)),
  "due" TEXT,
  "code" TEXT,
  "created_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  "updated_at" TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE UNIQUE INDEX "railui_uq_items_code" ON "items" ("code");
"#;

pub fn posts_repo() -> Repository {
    posts_repo_with_schema(post_schema())
}

pub fn posts_repo_with_schema(schema: Schema) -> Repository {
    let repo = Repository::open_in_memory(schema).unwrap();
    repo.connection().execute_batch(POSTS_DDL).unwrap();
    repo
}

pub fn legacy_posts_repo() -> Repository {
    let repo = Repository::open_in_memory(post_schema()).unwrap();
    repo.connection().execute_batch(POSTS_DDL_LEGACY).unwrap();
    repo
}

pub fn items_repo() -> Repository {
    let repo = Repository::open_in_memory(item_schema()).unwrap();
    repo.connection().execute_batch(ITEMS_DDL).unwrap();
    repo
}

pub fn rec(pairs: impl IntoIterator<Item = (&'static str, Value)>) -> Record {
    let mut map = Record::new();
    for (key, value) in pairs {
        map.insert(key.to_string(), value);
    }
    map
}

pub fn insert_post(repo: &mut Repository, title: &str, body: Option<&str>) -> Record {
    let mut record = rec([("title", json!(title))]);
    if let Some(body) = body {
        record.insert("body".to_string(), json!(body));
    }
    repo.insert("Post", &record).unwrap()
}

pub fn insert_item(repo: &mut Repository, name: &str, extra: &[(&'static str, Value)]) -> Record {
    let mut record = rec([("name", json!(name))]);
    for (key, value) in extra {
        record.insert((*key).to_string(), value.clone());
    }
    repo.insert("Item", &record).unwrap()
}
