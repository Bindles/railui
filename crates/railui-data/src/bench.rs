use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use railui_core::{Field, FieldType, Resource, Schema};
use rusqlite::params;
use serde::Serialize;

use crate::error::DataError;
use crate::repo::Repository;
use crate::types::{ListQuery, Page};

#[derive(Debug, Clone, Serialize)]
pub struct BenchReport {
    pub rows: usize,
    pub queries: usize,
    pub median_ms: f64,
    pub p95_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
    pub samples_ms: Vec<f64>,
    pub terms: Vec<String>,
    pub broad_prefix: Vec<bool>,
}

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
                    default: Some(serde_json::Value::Bool(false)),
                },
            ],
        }],
    }
}

const BENCH_DDL: &str = r#"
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
    std::env::temp_dir().join(format!("railui-bench-{}-{nonce}.db", std::process::id()))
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

fn bench_term(index: usize) -> (String, bool) {
    let number = (index * 13) % 97;
    (format!("topic{number}"), (1..=9).contains(&number))
}

pub fn run_bench(rows: usize, queries: usize) -> Result<BenchReport, DataError> {
    let queries = queries.max(1);
    let path = temp_db_path();
    let result = run_bench_inner(&path, rows, queries);
    for suffix in ["", "-wal", "-shm"] {
        let mut file = path.as_os_str().to_os_string();
        file.push(suffix);
        let _ = std::fs::remove_file(file);
    }
    result
}

fn run_bench_inner(
    path: &std::path::Path,
    rows: usize,
    queries: usize,
) -> Result<BenchReport, DataError> {
    let schema = bench_schema();
    let repo = Repository::open(path, schema)?;
    repo.connection().execute_batch(BENCH_DDL)?;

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

    // Warm up the page cache / FTS index before timing.
    for warm in 0..5 {
        let term = format!("topic{}", (warm * 7) % 97);
        let _ = repo.list(
            "Post",
            &ListQuery {
                search: Some(term),
                sort: None,
                page: Page::new(0, 50),
            },
        )?;
    }

    let mut samples = Vec::with_capacity(queries);
    let mut terms = Vec::with_capacity(queries);
    let mut broad_prefix = Vec::with_capacity(queries);
    for q in 0..queries {
        let (term, broad) = bench_term(q);
        terms.push(term.clone());
        broad_prefix.push(broad);
        let started = Instant::now();
        let result = repo.list(
            "Post",
            &ListQuery {
                search: Some(term),
                sort: None,
                page: Page::new(0, 50),
            },
        )?;
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(result);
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
    let min = sorted.first().copied().unwrap_or(0.0);
    let max = sorted.last().copied().unwrap_or(0.0);
    Ok(BenchReport {
        rows,
        queries,
        median_ms: rounded(median),
        p95_ms: rounded(percentile(&sorted, 0.95)),
        min_ms: rounded(min),
        max_ms: rounded(max),
        samples_ms: samples,
        terms,
        broad_prefix,
    })
}
