use std::path::Path;

use railui_core::{Resource, Schema};
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params, params_from_iter};
use serde_json::{Map, Value};

use crate::error::DataError;
use crate::fts;
use crate::migrations;
use crate::sql::{page_limit, quote_ident, select_columns_sql, validate_ident, validate_schema};
use crate::types::{ListQuery, ListResult, MigrationReport, MigrationStatus, Record};
use crate::validate::{WriteMode, sql_to_json, validate_and_convert};

pub struct Repository {
    conn: Connection,
    schema: Schema,
}

impl Repository {
    pub fn open(path: impl AsRef<Path>, schema: Schema) -> Result<Self, DataError> {
        validate_schema(&schema)?;
        let path = path.as_ref();
        let is_memory = path == Path::new(":memory:");
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() && !parent.exists() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        configure_connection(&conn, !is_memory)?;
        Ok(Self { conn, schema })
    }

    pub fn open_in_memory(schema: Schema) -> Result<Self, DataError> {
        validate_schema(&schema)?;
        let conn = Connection::open_in_memory()?;
        configure_connection(&conn, false)?;
        Ok(Self { conn, schema })
    }

    /// Open an existing database without write access. Used by read-only checks.
    pub fn open_read_only(path: impl AsRef<Path>, schema: Schema) -> Result<Self, DataError> {
        validate_schema(&schema)?;
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(Self { conn, schema })
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn apply_migrations(&mut self, dir: &Path) -> Result<MigrationReport, DataError> {
        migrations::apply(&mut self.conn, dir)
    }

    /// Check migration state without applying or modifying anything.
    pub fn migration_status(&self, dir: &Path) -> Result<MigrationStatus, DataError> {
        migrations::status(&self.conn, dir)
    }

    fn resource(&self, name: &str) -> Result<&Resource, DataError> {
        self.schema
            .resource(name)
            .ok_or_else(|| DataError::UnknownResource(name.to_string()))
    }

    fn has_cjk_index(&self, resource: &Resource) -> Result<bool, DataError> {
        let name = fts::cjk_fts_table(&resource.table);
        let exists = self
            .conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1 LIMIT 1",
                params![name],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        Ok(exists)
    }

    fn search_plan(
        &self,
        resource: &Resource,
        search: Option<&str>,
    ) -> Result<fts::SearchPlan, DataError> {
        let raw_search = search.map(str::trim).filter(|s| !s.is_empty());
        let Some(raw) = raw_search else {
            return Ok(fts::SearchPlan::None);
        };
        if !fts::search_supported(resource) {
            return Err(DataError::SearchUnsupported(resource.name.clone()));
        }
        let has_cjk = self.has_cjk_index(resource)?;
        fts::plan_search(resource, raw, has_cjk)
    }

    pub fn count(&self, resource_name: &str, search: Option<&str>) -> Result<u64, DataError> {
        let resource = self.resource(resource_name)?;
        let plan = self.search_plan(resource, search)?;
        if matches!(plan, fts::SearchPlan::NoTerms) {
            return Ok(0);
        }
        let sql = fts::count_sql(resource, &plan)?;
        let values = plan
            .params()
            .into_iter()
            .map(SqlValue::Text)
            .collect::<Vec<_>>();
        let count: i64 = self
            .conn
            .query_row(&sql, params_from_iter(values.iter()), |row| row.get(0))?;
        Ok(count.max(0) as u64)
    }

    pub fn list(&self, resource_name: &str, query: &ListQuery) -> Result<ListResult, DataError> {
        let resource = self.resource(resource_name)?;
        validate_ident(&resource.table)?;

        let plan = self.search_plan(resource, query.search.as_deref())?;
        if matches!(plan, fts::SearchPlan::NoTerms) {
            return Ok(ListResult {
                rows: Vec::new(),
                total: 0,
            });
        }

        let columns = select_columns_sql(resource)?;
        let count_sql = fts::count_sql(resource, &plan)?;
        let page_sql = fts::page_sql(resource, &columns, &plan, query.sort.as_ref())?;

        let text_values = plan
            .params()
            .into_iter()
            .map(SqlValue::Text)
            .collect::<Vec<_>>();
        let total: i64 =
            self.conn
                .query_row(&count_sql, params_from_iter(text_values.iter()), |row| {
                    row.get(0)
                })?;
        let total = total.max(0) as u64;

        let limit = page_limit(query.page.limit) as i64;
        let offset = query.page.offset as i64;
        let mut page_values = text_values;
        page_values.push(SqlValue::Integer(limit));
        page_values.push(SqlValue::Integer(offset));
        let mut stmt = self.conn.prepare(&page_sql)?;
        let mut rows = stmt.query(params_from_iter(page_values.iter()))?;
        let mut rows_out = Vec::new();
        while let Some(row) = rows.next()? {
            rows_out.push(record_from_row(resource, row)?);
        }
        Ok(ListResult {
            rows: rows_out,
            total,
        })
    }

    pub fn get(&self, resource_name: &str, id: i64) -> Result<Option<Record>, DataError> {
        let resource = self.resource(resource_name)?;
        let table = quote_ident(&resource.table)?;
        let columns = select_columns_sql(resource)?;
        let sql = format!("SELECT {columns} FROM {table} WHERE {table}.\"id\" = ?1");
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(record_from_row(resource, row)?))
        } else {
            Ok(None)
        }
    }

    pub fn insert(&mut self, resource_name: &str, values: &Record) -> Result<Record, DataError> {
        let resource = self.resource(resource_name)?.clone();
        let converted = validate_and_convert(&resource, values, WriteMode::Insert)?;
        let table = quote_ident(&resource.table)?;

        let tx = self.conn.transaction()?;
        for (index, field) in resource.fields.iter().enumerate() {
            if field.unique {
                let value = &converted[index].1;
                if matches!(value, SqlValue::Null) {
                    continue;
                }
                let column = quote_ident(&field.name)?;
                let sql = format!("SELECT 1 FROM {table} WHERE {column} = ?1 LIMIT 1");
                let exists = tx
                    .query_row(&sql, params![value], |_| Ok(()))
                    .optional()?
                    .is_some();
                if exists {
                    return Err(DataError::Unique {
                        resource: resource.name.clone(),
                        field: field.name.clone(),
                    });
                }
            }
        }

        let columns = resource
            .fields
            .iter()
            .map(|f| quote_ident(&f.name))
            .collect::<Result<Vec<_>, _>>()?;
        let placeholders = (0..columns.len())
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({placeholders})",
            columns.join(", ")
        );
        if let Err(err) = tx.execute(
            &sql,
            params_from_iter(converted.iter().map(|(_, value)| value)),
        ) {
            return Err(translate_sqlite_error(&resource, err));
        }
        let id = tx.last_insert_rowid();
        tx.commit()?;
        self.get(&resource.name, id)?
            .ok_or_else(|| DataError::NotFound {
                resource: resource.name.clone(),
                id,
            })
    }

    pub fn update(
        &mut self,
        resource_name: &str,
        id: i64,
        values: &Record,
    ) -> Result<Record, DataError> {
        let resource = self.resource(resource_name)?.clone();
        let converted = validate_and_convert(&resource, values, WriteMode::Update)?;
        let table = quote_ident(&resource.table)?;

        let tx = self.conn.transaction()?;
        let exists = tx
            .query_row(
                &format!("SELECT 1 FROM {table} WHERE \"id\" = ?1 LIMIT 1"),
                params![id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !exists {
            return Err(DataError::NotFound {
                resource: resource.name.clone(),
                id,
            });
        }

        for (index, field) in resource.fields.iter().enumerate() {
            if field.unique {
                let value = &converted[index].1;
                if matches!(value, SqlValue::Null) {
                    continue;
                }
                let column = quote_ident(&field.name)?;
                let sql =
                    format!("SELECT 1 FROM {table} WHERE {column} = ?1 AND \"id\" <> ?2 LIMIT 1");
                let exists = tx
                    .query_row(&sql, params![value, id], |_| Ok(()))
                    .optional()?
                    .is_some();
                if exists {
                    return Err(DataError::Unique {
                        resource: resource.name.clone(),
                        field: field.name.clone(),
                    });
                }
            }
        }

        let mut assignments = Vec::new();
        for field in &resource.fields {
            assignments.push(format!("{} = ?", quote_ident(&field.name)?));
        }
        assignments.push("\"updated_at\" = strftime('%Y-%m-%dT%H:%M:%fZ','now')".to_string());
        let sql = format!(
            "UPDATE {table} SET {} WHERE \"id\" = ?",
            assignments.join(", ")
        );
        let mut params_values: Vec<&SqlValue> = converted.iter().map(|(_, value)| value).collect();
        let id_value = SqlValue::Integer(id);
        params_values.push(&id_value);
        if let Err(err) = tx.execute(&sql, params_from_iter(params_values)) {
            return Err(translate_sqlite_error(&resource, err));
        }
        tx.commit()?;
        self.get(&resource.name, id)?
            .ok_or_else(|| DataError::NotFound {
                resource: resource.name.clone(),
                id,
            })
    }

    pub fn delete(&self, resource_name: &str, id: i64) -> Result<bool, DataError> {
        let resource = self.resource(resource_name)?;
        let table = quote_ident(&resource.table)?;
        let changed = self.conn.execute(
            &format!("DELETE FROM {table} WHERE \"id\" = ?1"),
            params![id],
        )?;
        Ok(changed > 0)
    }
}

fn configure_connection(conn: &Connection, file_backed: bool) -> Result<(), DataError> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA synchronous = NORMAL;",
    )?;
    if file_backed {
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 1000;")?;
    }
    Ok(())
}

fn record_from_row(resource: &Resource, row: &Row<'_>) -> Result<Record, DataError> {
    let mut out = Map::new();
    let id_value: SqlValue = row.get(0)?;
    let id = match id_value {
        SqlValue::Integer(id) => id,
        other => {
            return Err(DataError::CorruptValue {
                resource: resource.name.clone(),
                field: "id".to_string(),
                message: format!("unexpected id value {other:?}"),
            });
        }
    };
    out.insert("id".to_string(), Value::from(id));

    for (index, field) in resource.fields.iter().enumerate() {
        let value: SqlValue = row.get(index + 1)?;
        out.insert(field.name.clone(), sql_to_json(resource, field, value)?);
    }

    for (offset, column) in ["created_at", "updated_at"].iter().enumerate() {
        let value: SqlValue = row.get(resource.fields.len() + 1 + offset)?;
        out.insert(
            (*column).to_string(),
            timestamp_to_json(resource, column, value)?,
        );
    }
    Ok(out)
}

fn timestamp_to_json(
    resource: &Resource,
    field: &str,
    value: SqlValue,
) -> Result<Value, DataError> {
    match value {
        SqlValue::Null => Ok(Value::Null),
        SqlValue::Text(text) => Ok(Value::String(text)),
        other => Err(DataError::CorruptValue {
            resource: resource.name.clone(),
            field: field.to_string(),
            message: format!("unexpected timestamp value {other:?}"),
        }),
    }
}

fn translate_sqlite_error(resource: &Resource, err: rusqlite::Error) -> DataError {
    if let rusqlite::Error::SqliteFailure(failure, message) = &err {
        if failure.code == rusqlite::ErrorCode::ConstraintViolation {
            let text = message.clone().unwrap_or_default();
            if text.contains("UNIQUE constraint failed") {
                if let Some(column) = text
                    .rsplit(':')
                    .next()
                    .and_then(|part| part.trim().rsplit('.').next())
                {
                    if resource.field(column).is_some() {
                        return DataError::Unique {
                            resource: resource.name.clone(),
                            field: column.to_string(),
                        };
                    }
                }
            }
        }
    }
    DataError::Sqlite(err)
}
