//! Release benchmark for the data-layer save path: update plus commit.
//!
//! Run with: cargo run --release -p railui-data --example bench_write
//! Seeds 100,000 rows in a temporary SQLite database, then times 30 full-row
//! updates through `Repository::update` (validation, transaction, FTS trigger,
//! commit). It prints one JSON object and removes the temporary database.

use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use railui_core::{Field, FieldType, Resource, Schema};
use railui_data::Repository;
use rusqlite::params;
use serde_json::{Map, Value, json};

fn bench_schema() -> Schema {
    Schema {
        version: 1,
        resources: vec![Resource {
            name: "Post".to_string(),
            table: "posts".to_string(),
            soft_delete: false,
            fields: vec![
                Field {
                    name: "title".to_string(),
                    ty: FieldType::Text,
                    required: true,
                    unique: false,
                    searchable: true,
                    in_list: true,
                    search_weight: 1.0,
                    references: None,
                    display_field: None,
                    label: None,
                    default: None,
                },
                Field {
                    name: "body".to_string(),
                    ty: FieldType::LongText,
                    required: false,
                    unique: false,
                    searchable: true,
                    in_list: false,
                    search_weight: 1.0,
                    references: None,
                    display_field: None,
                    label: None,
                    default: None,
                },
                Field {
                    name: "published".to_string(),
                    ty: FieldType::Boolean,
                    required: false,
                    unique: false,
                    searchable: false,
                    in_list: true,
                    search_weight: 1.0,
                    references: None,
                    display_field: None,
                    label: None,
                    default: Some(Value::Bool(false)),
                },
            ],
        }],
    }
}

const DDL: &str = r#"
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

fn temp_db_path() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "railui-bench-write-{}-{nonce}.db",
        std::process::id()
    ))
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p * sorted.len() as f64).ceil() as usize).saturating_sub(1);
    sorted[rank.min(sorted.len() - 1)]
}

fn rounded(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

fn main() {
    let rows: usize = 100_000;
    let updates: usize = 30;
    let path = temp_db_path();
    let result = run(&path, rows, updates);
    for suffix in ["", "-wal", "-shm"] {
        let mut file = path.as_os_str().to_os_string();
        file.push(suffix);
        let _ = std::fs::remove_file(file);
    }
    match result {
        Ok(report) => println!("{}", serde_json::to_string_pretty(&report).unwrap()),
        Err(err) => {
            eprintln!("write benchmark failed: {err}");
            std::process::exit(1);
        }
    }
}

fn run(
    path: &std::path::Path,
    rows: usize,
    updates: usize,
) -> Result<Value, railui_data::DataError> {
    let mut repo = Repository::open(path, bench_schema())?;
    repo.connection().execute_batch(DDL)?;

    {
        let conn = repo.connection();
        let tx = conn.unchecked_transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO \"posts\" (\"title\", \"body\", \"published\") VALUES (?1, ?2, ?3)",
            )?;
            for i in 0..rows {
                let title = format!("Post {i} topic{}", i % 97);
                let body = format!(
                    "Record {i} covers topic{} with sample notes for search benchmarking",
                    i % 97
                );
                stmt.execute(params![title, body, if i % 2 == 0 { 1 } else { 0 }])?;
            }
        }
        tx.commit()?;
        let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    }

    // Warm up validation and statement caches on scratch rows that are not timed.
    for warm in 0..5 {
        let id = (rows as i64) - warm as i64;
        let mut record = Map::new();
        record.insert("title".into(), json!(format!("Warm {warm}")));
        record.insert("body".into(), json!("warmup"));
        record.insert("published".into(), json!(false));
        let _ = repo.update("Post", id, &record)?;
    }

    let mut samples = Vec::with_capacity(updates);
    for q in 0..updates {
        let id = (q + 1) as i64;
        let mut record = Map::new();
        record.insert(
            "title".into(),
            json!(format!("Edited post {q} topic{}", q % 97)),
        );
        record.insert(
            "body".into(),
            json!(format!("Edited body {q} for save benchmark")),
        );
        record.insert("published".into(), json!(q % 2 == 0));
        let started = Instant::now();
        let saved = repo.update("Post", id, &record)?;
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(saved);
        samples.push(rounded(elapsed));
    }
    drop(repo);

    let mut sorted = samples.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
    };
    Ok(json!({
        "rows": rows,
        "updates": updates,
        "median_ms": rounded(median),
        "p95_ms": rounded(percentile(&sorted, 0.95)),
        "min_ms": rounded(sorted.first().copied().unwrap_or(0.0)),
        "max_ms": rounded(sorted.last().copied().unwrap_or(0.0)),
        "samples_ms": samples,
        "note": "Repository::update with full-row validation, transaction, FTS update trigger, and commit in a WAL database"
    }))
}
