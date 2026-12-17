mod common;

use common::*;
use railui_data::{DataError, Repository};
use std::fs;
use tempfile::tempdir;

fn write_migration(dir: &std::path::Path, name: &str, sql: &str) {
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join(name), sql).unwrap();
}

fn applied_names(repo: &Repository) -> Vec<String> {
    let mut stmt = repo
        .connection()
        .prepare("SELECT name FROM railui_migrations ORDER BY name")
        .unwrap();
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    rows
}

#[test]
fn apply_once_then_noop_and_order() {
    let tmp = tempdir().unwrap();
    let migrations = tmp.path().join("migrations");
    write_migration(&migrations, "0001_create_posts.sql", POSTS_DDL);
    write_migration(
        &migrations,
        "0002_add_note.sql",
        "CREATE TABLE \"notes\" (\"id\" INTEGER PRIMARY KEY, \"body\" TEXT);",
    );
    write_migration(&migrations, "README.md", "not a migration");

    let mut repo = Repository::open_in_memory(post_schema()).unwrap();
    let report = repo.apply_migrations(&migrations).unwrap();
    assert_eq!(
        report.applied,
        ["0001_create_posts.sql", "0002_add_note.sql"]
    );
    assert!(report.missing_files.is_empty());
    assert_eq!(
        applied_names(&repo),
        ["0001_create_posts.sql", "0002_add_note.sql"]
    );

    let again = repo.apply_migrations(&migrations).unwrap();
    assert!(again.applied.is_empty());
    assert!(again.missing_files.is_empty());

    // The first migration really created usable schema + FTS triggers.
    for title in ["Hello world", "Other"] {
        insert_post(&mut repo, title, Some("alpha"));
    }
    let found = repo
        .list(
            "Post",
            &railui_data::ListQuery {
                search: Some("hello".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(found.total, 1);
}

#[test]
fn modified_applied_migration_is_rejected_before_new_ones_apply() {
    let tmp = tempdir().unwrap();
    let migrations = tmp.path().join("migrations");
    write_migration(&migrations, "0001_create_posts.sql", POSTS_DDL);
    let mut repo = Repository::open_in_memory(post_schema()).unwrap();
    repo.apply_migrations(&migrations).unwrap();

    fs::write(
        migrations.join("0001_create_posts.sql"),
        format!("{POSTS_DDL}\n-- changed"),
    )
    .unwrap();
    write_migration(
        &migrations,
        "0002_later.sql",
        "CREATE TABLE \"later\" (\"id\" INTEGER PRIMARY KEY);",
    );
    let err = repo.apply_migrations(&migrations).unwrap_err();
    assert!(matches!(err, DataError::MigrationModified(name) if name == "0001_create_posts.sql"));
    assert_eq!(applied_names(&repo), ["0001_create_posts.sql"]);

    let later_exists: i64 = repo
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='later'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(later_exists, 0);
}

#[test]
fn failed_migration_rolls_back_and_is_not_recorded() {
    let tmp = tempdir().unwrap();
    let migrations = tmp.path().join("migrations");
    write_migration(
        &migrations,
        "0001_broken.sql",
        "CREATE TABLE \"half\" (\"id\" INTEGER PRIMARY KEY);\nINSERT INTO \"missing_table\" VALUES (1);",
    );
    let mut repo = Repository::open_in_memory(post_schema()).unwrap();
    let err = repo.apply_migrations(&migrations).unwrap_err();
    assert!(matches!(err, DataError::MigrationFailed(name, _) if name == "0001_broken.sql"));
    assert!(applied_names(&repo).is_empty());

    let half_exists: i64 = repo
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='half'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(half_exists, 0);

    // Fixing the file lets it apply cleanly afterwards.
    fs::write(
        migrations.join("0001_broken.sql"),
        "CREATE TABLE \"half\" (\"id\" INTEGER PRIMARY KEY);",
    )
    .unwrap();
    let report = repo.apply_migrations(&migrations).unwrap();
    assert_eq!(report.applied, ["0001_broken.sql"]);
    assert_eq!(applied_names(&repo), ["0001_broken.sql"]);
}

#[test]
fn invalid_migration_names_are_rejected() {
    for bad in [
        "bad.sql",
        "1_short.sql",
        "0001_Bad.sql",
        "0001_bad-name.sql",
        "0001_.sql",
    ] {
        let tmp = tempdir().unwrap();
        let migrations = tmp.path().join("migrations");
        write_migration(&migrations, bad, "SELECT 1;");
        let mut repo = Repository::open_in_memory(post_schema()).unwrap();
        let err = repo.apply_migrations(&migrations).unwrap_err();
        assert!(
            matches!(err, DataError::InvalidMigrationFile(ref name, _) if name == bad),
            "expected invalid migration for {bad}, got {err:?}"
        );
    }
}

#[test]
fn missing_applied_files_are_reported_not_fatal() {
    let tmp = tempdir().unwrap();
    let migrations = tmp.path().join("migrations");
    write_migration(&migrations, "0001_create_posts.sql", POSTS_DDL);
    let mut repo = Repository::open_in_memory(post_schema()).unwrap();
    repo.apply_migrations(&migrations).unwrap();

    fs::remove_file(migrations.join("0001_create_posts.sql")).unwrap();
    let report = repo.apply_migrations(&migrations).unwrap();
    assert!(report.applied.is_empty());
    assert_eq!(report.missing_files, ["0001_create_posts.sql"]);
}

#[test]
fn missing_directory_applies_zero_migrations() {
    let tmp = tempdir().unwrap();
    let mut repo = Repository::open_in_memory(post_schema()).unwrap();
    let report = repo
        .apply_migrations(&tmp.path().join("does-not-exist"))
        .unwrap();
    assert!(report.applied.is_empty());
    assert!(report.missing_files.is_empty());
    assert!(applied_names(&repo).is_empty());
}

#[test]
fn file_database_migration_works() {
    let tmp = tempdir().unwrap();
    let migrations = tmp.path().join("migrations");
    write_migration(&migrations, "0001_create_posts.sql", POSTS_DDL);
    let db_path = tmp.path().join("data").join("railui.db");
    let mut repo = Repository::open(&db_path, post_schema()).unwrap();
    let report = repo.apply_migrations(&migrations).unwrap();
    assert_eq!(report.applied.len(), 1);
    assert!(db_path.exists());
    let mode: String = repo
        .connection()
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode.to_ascii_lowercase(), "wal");

    // Reopening keeps migration state.
    drop(repo);
    let mut reopened = Repository::open(&db_path, post_schema()).unwrap();
    let again = reopened.apply_migrations(&migrations).unwrap();
    assert!(again.applied.is_empty());
}
