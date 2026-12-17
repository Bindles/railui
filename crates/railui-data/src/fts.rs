use railui_core::Resource;

use crate::error::DataError;
use crate::sql::{SYSTEM_FIELDS, fts_table, quote_ident};
use crate::types::{Sort, SortDir};

pub use crate::sql::build_fts_query as query_terms;

pub fn search_supported(resource: &Resource) -> bool {
    resource.has_searchable_fields()
}

pub fn count_sql(resource: &Resource, search_active: bool) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    if search_active {
        let fts = format!("\"{}\"", fts_table(&resource.table));
        Ok(format!(
            "SELECT COUNT(*) FROM {table} JOIN {fts} ON {fts}.\"rowid\" = {table}.\"id\" WHERE {fts} MATCH ?1"
        ))
    } else {
        Ok(format!("SELECT COUNT(*) FROM {table}"))
    }
}

pub fn page_sql(
    resource: &Resource,
    columns_sql: &str,
    search_active: bool,
    sort: Option<&Sort>,
) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let order = order_by_sql(resource, search_active, sort)?;
    if search_active {
        let fts = format!("\"{}\"", fts_table(&resource.table));
        Ok(format!(
            "SELECT {columns_sql} FROM {table} JOIN {fts} ON {fts}.\"rowid\" = {table}.\"id\" WHERE {fts} MATCH ?1 ORDER BY {order} LIMIT ?2 OFFSET ?3"
        ))
    } else {
        Ok(format!(
            "SELECT {columns_sql} FROM {table} ORDER BY {order} LIMIT ?1 OFFSET ?2"
        ))
    }
}

pub fn order_by_sql(
    resource: &Resource,
    search_active: bool,
    sort: Option<&Sort>,
) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let Some(sort) = sort else {
        if search_active {
            let fts = fts_table(&resource.table);
            return Ok(format!("\"{fts}\".rank ASC, {table}.\"id\" DESC"));
        }
        return Ok(format!("{table}.\"id\" DESC"));
    };

    let known = SYSTEM_FIELDS.contains(&sort.field.as_str())
        || resource.fields.iter().any(|f| f.name == sort.field);
    if !known {
        return Err(DataError::UnknownField {
            resource: resource.name.clone(),
            field: sort.field.clone(),
        });
    }
    let column = quote_ident(&sort.field)?;
    let dir = match sort.dir {
        SortDir::Asc => "ASC",
        SortDir::Desc => "DESC",
    };
    if sort.field == "id" {
        Ok(format!("{table}.{column} {dir}"))
    } else {
        Ok(format!("{table}.{column} {dir}, {table}.\"id\" {dir}"))
    }
}
