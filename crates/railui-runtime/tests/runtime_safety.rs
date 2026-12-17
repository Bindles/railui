//! Runtime safety checks: project-folder resolution for portable binaries,
//! schema/database mismatch detection, and restart-only schema watching.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use railui_core::load_schema;
use railui_runtime::{RuntimeStore, SchemaWatcher, find_project_dir, resolve_project_dir};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

fn unique_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock is after unix epoch")
        .as_nanos();
    let counter = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "railui-runtime-safety-{tag}-{}-{nanos}-{counter}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create copy dir");
    for entry in fs::read_dir(src).expect("read fixture dir") {
        let entry = entry.expect("fixture entry");
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            fs::copy(&path, &target).expect("copy fixture file");
        }
    }
}

fn temp_posts_project(tag: &str) -> PathBuf {
    let dir = unique_temp_dir(tag);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/posts");
    copy_dir(&fixture, &dir);
    dir
}

fn make_project(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).expect("create project dir");
    fs::write(dir.join("schema.json"), "{}").expect("write schema marker");
    dir.to_path_buf()
}

#[test]
fn find_project_dir_walks_ancestors_up_to_the_limit() {
    let root = make_project(&unique_temp_dir("find-root"));
    let nested = root.join("a").join("b");
    fs::create_dir_all(&nested).expect("create nested dirs");

    assert_eq!(find_project_dir(&nested, 0), None);
    assert_eq!(find_project_dir(&nested, 1), None);
    assert_eq!(find_project_dir(&nested, 2), Some(root.clone()));
    assert_eq!(find_project_dir(&root, 0), Some(root.clone()));

    let unrelated = unique_temp_dir("find-none");
    let unrelated_nested = unrelated.join("a").join("b");
    fs::create_dir_all(&unrelated_nested).expect("create unrelated nested dirs");
    assert_eq!(find_project_dir(&unrelated_nested, 8), None);

    fs::remove_dir_all(&root).expect("cleanup root");
    fs::remove_dir_all(&unrelated).expect("cleanup unrelated");
}

#[test]
fn resolve_project_dir_prefers_env_then_cwd_then_executable_dir() {
    let root = unique_temp_dir("resolve");
    let env_project = make_project(&root.join("env-project"));
    let cwd_project = make_project(&root.join("cwd-project"));
    let cwd_nested = cwd_project.join("src").join("deep");
    fs::create_dir_all(&cwd_nested).expect("create cwd nested dir");
    let exe_project = make_project(&root.join("exe-project"));
    let exe_nested = exe_project.join("bin");
    fs::create_dir_all(&exe_nested).expect("create exe nested dir");
    let empty_cwd = root.join("empty-cwd");
    fs::create_dir_all(&empty_cwd).expect("create empty cwd");

    // Explicit env wins over cwd and exe dirs.
    assert_eq!(
        resolve_project_dir(Some(&env_project), &cwd_nested, Some(&exe_nested)),
        Ok(env_project.clone())
    );
    // An invalid explicit env is an error, not a silent fallback.
    let missing = root.join("missing-project");
    let err = resolve_project_dir(Some(&missing), &cwd_project, Some(&exe_project))
        .expect_err("invalid env override must fail");
    assert!(err.contains("RAILUI_PROJECT_DIR"), "{err}");
    assert!(err.contains("schema.json"), "{err}");
    // An empty env path is ignored.
    assert_eq!(
        resolve_project_dir(Some(Path::new("")), &cwd_nested, Some(&exe_nested)),
        Ok(cwd_project.clone())
    );
    // The cwd is searched upward for schema.json.
    assert_eq!(
        resolve_project_dir(None, &cwd_nested, Some(&exe_nested)),
        Ok(cwd_project.clone())
    );
    // With no project in cwd ancestry, the executable directory is searched.
    assert_eq!(
        resolve_project_dir(None, &empty_cwd, Some(&exe_nested)),
        Ok(exe_project.clone())
    );
    // With no project anywhere, the error explains all three options.
    let err =
        resolve_project_dir(None, &empty_cwd, Some(&empty_cwd)).expect_err("no project must fail");
    assert!(err.contains("no railui project found"), "{err}");
    assert!(err.contains("RAILUI_PROJECT_DIR=<dir>"), "{err}");

    fs::remove_dir_all(&root).expect("cleanup resolve");
}

#[test]
fn schema_watcher_reports_content_changes_once() {
    let project = unique_temp_dir("schema-watch");
    let schema = project.join("schema.json");
    fs::write(&schema, "aaaa").expect("write initial schema");

    let mut watcher = SchemaWatcher::new(&project);
    assert_eq!(watcher.path(), schema.as_path());
    assert!(!watcher.poll(), "initial scan must not notify");
    assert!(!watcher.poll(), "unchanged schema must not notify");

    // Same-size rewrite is detected by the content hash.
    fs::write(&schema, "bbbb").expect("rewrite schema");
    assert!(watcher.poll(), "content change must notify once");
    assert!(!watcher.poll(), "repeated poll must not notify");

    // Deleting and recreating schema.json are changes too.
    fs::remove_file(&schema).expect("delete schema");
    assert!(watcher.poll(), "deletion must notify");
    assert!(!watcher.poll(), "missing schema stays quiet");
    fs::write(&schema, "bbbb").expect("recreate schema");
    assert!(watcher.poll(), "recreation must notify");
    assert!(!watcher.poll(), "unchanged recreated schema stays quiet");

    // A new watcher records the current content and does not notify at start.
    let mut fresh = SchemaWatcher::new(&project);
    assert!(!fresh.poll(), "new watcher initial scan must be quiet");

    fs::remove_dir_all(&project).expect("cleanup schema watch");
}

#[test]
fn verify_schema_matches_migrated_database() {
    let project = temp_posts_project("db-ok");
    let schema = load_schema(&project).expect("fixture schema loads");
    let store = RuntimeStore::open(&project, schema).expect("store opens");
    assert_eq!(store.verify_schema_matches_database(), Ok(()));
    fs::remove_dir_all(&project).expect("cleanup db-ok");
}

#[test]
fn verify_schema_reports_missing_table() {
    let project = temp_posts_project("db-missing-table");
    let schema = load_schema(&project).expect("fixture schema loads");
    let migrations = project.join("migrations");
    fs::remove_dir_all(&migrations).expect("remove migrations");
    fs::create_dir_all(&migrations).expect("recreate empty migrations dir");

    let store = RuntimeStore::open(&project, schema).expect("store opens with empty db");
    let err = store
        .verify_schema_matches_database()
        .expect_err("missing table must fail");
    assert!(err.contains("resource `Post`"), "{err}");
    assert!(err.contains("table `posts`"), "{err}");
    assert!(err.contains("table is missing"), "{err}");
    assert!(err.contains("railui migrate"), "{err}");
    assert!(err.contains("restart"), "{err}");
    fs::remove_dir_all(&project).expect("cleanup db-missing-table");
}

#[test]
fn verify_schema_reports_missing_columns() {
    let project = temp_posts_project("db-missing-column");
    let migration_path = project.join("migrations/0001_create_posts.sql");
    let sql = fs::read_to_string(&migration_path).expect("read migration");
    let sql = sql.replace("  \"body\" TEXT,\n", "");
    fs::write(&migration_path, sql).expect("write altered migration");

    let schema = load_schema(&project).expect("fixture schema loads");
    let store = RuntimeStore::open(&project, schema).expect("store opens");
    let err = store
        .verify_schema_matches_database()
        .expect_err("missing column must fail");
    assert!(err.contains("resource `Post`"), "{err}");
    assert!(err.contains("table `posts`"), "{err}");
    assert!(err.contains("missing column(s) `body`"), "{err}");
    assert!(err.contains("railui migrate"), "{err}");
    assert!(err.contains("restart"), "{err}");
    fs::remove_dir_all(&project).expect("cleanup db-missing-column");
}
