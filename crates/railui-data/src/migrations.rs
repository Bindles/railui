use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};

use crate::error::DataError;
use crate::types::{MigrationReport, MigrationStatus};

#[derive(Debug, Clone)]
pub struct MigrationFile {
    pub name: String,
    pub path: PathBuf,
}

pub fn checksum_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn is_valid_migration_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".sql") else {
        return false;
    };
    let Some((prefix, rest)) = stem.split_once('_') else {
        return false;
    };
    prefix.len() == 4
        && prefix.bytes().all(|b| b.is_ascii_digit())
        && !rest.is_empty()
        && rest
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub fn migration_files(dir: &Path) -> Result<Vec<MigrationFile>, DataError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("sql") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| {
                DataError::InvalidMigrationFile(
                    path.display().to_string(),
                    "file name is not valid UTF-8".to_string(),
                )
            })?
            .to_string();
        if !is_valid_migration_name(&name) {
            return Err(DataError::InvalidMigrationFile(
                name,
                "expected NNNN_lowercase_name.sql".to_string(),
            ));
        }
        files.push(MigrationFile { name, path });
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

pub fn apply(conn: &mut Connection, dir: &Path) -> Result<MigrationReport, DataError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS railui_migrations (
            name TEXT PRIMARY KEY,
            checksum TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )?;

    let files = migration_files(dir)?;
    let by_name: BTreeMap<String, MigrationFile> = files
        .iter()
        .cloned()
        .map(|file| (file.name.clone(), file))
        .collect();

    let applied: BTreeMap<String, String> = {
        let mut stmt = conn.prepare("SELECT name, checksum FROM railui_migrations")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.collect::<Result<BTreeMap<_, _>, _>>()?
    };

    // Verify every applied migration that still exists before applying anything new.
    for (name, stored_checksum) in &applied {
        if let Some(file) = by_name.get(name) {
            let bytes = fs::read(&file.path)?;
            if checksum_hex(&bytes) != *stored_checksum {
                return Err(DataError::MigrationModified(name.clone()));
            }
        }
    }

    let mut report = MigrationReport::default();
    for file in &files {
        if applied.contains_key(&file.name) {
            continue;
        }
        let bytes = fs::read(&file.path)?;
        let checksum = checksum_hex(&bytes);
        let sql = String::from_utf8(bytes).map_err(|err| {
            DataError::InvalidMigrationFile(
                file.name.clone(),
                format!("migration is not valid UTF-8: {err}"),
            )
        })?;
        let tx = conn.transaction()?;
        tx.execute_batch(&sql)
            .map_err(|err| DataError::MigrationFailed(file.name.clone(), err.to_string()))?;
        tx.execute(
            "INSERT INTO railui_migrations (name, checksum, applied_at)
             VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%fZ','now'))",
            params![file.name, checksum],
        )
        .map_err(|err| DataError::MigrationFailed(file.name.clone(), err.to_string()))?;
        tx.commit()
            .map_err(|err| DataError::MigrationFailed(file.name.clone(), err.to_string()))?;
        report.applied.push(file.name.clone());
    }

    let present: BTreeSet<&str> = by_name.keys().map(String::as_str).collect();
    for name in applied.keys() {
        if !present.contains(name.as_str()) {
            report.missing_files.push(name.clone());
        }
    }
    Ok(report)
}

/// Inspect migration state without creating tables, applying files, or writing.
pub fn status(conn: &Connection, dir: &Path) -> Result<MigrationStatus, DataError> {
    let files = migration_files(dir)?;
    let by_name: BTreeMap<String, MigrationFile> = files
        .iter()
        .cloned()
        .map(|file| (file.name.clone(), file))
        .collect();

    let has_table: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'railui_migrations')",
        [],
        |row| row.get::<_, i64>(0),
    )? != 0;
    let applied: BTreeMap<String, String> = if has_table {
        let mut stmt = conn.prepare("SELECT name, checksum FROM railui_migrations")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.collect::<Result<BTreeMap<_, _>, _>>()?
    } else {
        BTreeMap::new()
    };

    let mut status = MigrationStatus {
        applied: applied.len(),
        ..MigrationStatus::default()
    };
    for (name, stored_checksum) in &applied {
        match by_name.get(name) {
            Some(file) => {
                let bytes = fs::read(&file.path)?;
                if checksum_hex(&bytes) != *stored_checksum {
                    status.modified.push(name.clone());
                }
            }
            None => status.missing_files.push(name.clone()),
        }
    }
    for file in &files {
        if !applied.contains_key(&file.name) {
            status.pending.push(file.name.clone());
        }
    }
    Ok(status)
}
