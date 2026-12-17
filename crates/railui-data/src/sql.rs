use railui_core::{Resource, Schema};

use crate::error::DataError;

pub const SYSTEM_FIELDS: [&str; 3] = ["id", "created_at", "updated_at"];

pub fn is_internal_name(name: &str) -> bool {
    name.starts_with("sqlite_") || name.starts_with("railui_")
}

/// Validate an identifier used as a table, column, or output alias.
pub fn validate_ident(name: &str) -> Result<(), DataError> {
    let valid = !name.is_empty()
        && name.len() <= 63
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if !valid || is_internal_name(name) {
        return Err(DataError::UnsafeIdentifier(name.to_string()));
    }
    Ok(())
}

/// Validate a user-declared field name. System columns cannot be declared.
pub fn validate_field_ident(name: &str) -> Result<(), DataError> {
    validate_ident(name)?;
    if SYSTEM_FIELDS.contains(&name) {
        return Err(DataError::UnsafeIdentifier(name.to_string()));
    }
    Ok(())
}

pub fn quote_ident(name: &str) -> Result<String, DataError> {
    validate_ident(name)?;
    Ok(format!("\"{name}\""))
}

pub fn fts_table(table: &str) -> String {
    format!("railui_fts_{table}")
}

pub fn validate_schema(schema: &Schema) -> Result<(), DataError> {
    if let Err(errors) = railui_core::validate_schema(schema) {
        let message = errors
            .first()
            .map(|e| format!("{}: {}", e.path, e.message))
            .unwrap_or_else(|| "invalid schema".to_string());
        return Err(DataError::UnsafeIdentifier(message));
    }
    for resource in &schema.resources {
        validate_ident(&resource.table)?;
        for field in &resource.fields {
            validate_field_ident(&field.name)?;
        }
    }
    Ok(())
}

pub fn all_column_names(resource: &Resource) -> Vec<String> {
    let mut names = Vec::with_capacity(resource.fields.len() + 3);
    names.push("id".to_string());
    names.extend(resource.fields.iter().map(|f| f.name.clone()));
    names.push("created_at".to_string());
    names.push("updated_at".to_string());
    names
}

pub fn select_columns_sql(resource: &Resource) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let mut cols = Vec::with_capacity(resource.fields.len() + 3);
    cols.push(format!("{table}.\"id\""));
    for field in &resource.fields {
        let column = quote_ident(&field.name)?;
        cols.push(format!("{table}.{column}"));
    }
    cols.push(format!("{table}.\"created_at\""));
    cols.push(format!("{table}.\"updated_at\""));
    Ok(cols.join(", "))
}

/// Turn arbitrary user search text into a safe FTS5 MATCH expression.
///
/// Normal input becomes quoted prefix tokens joined with an implicit AND.
/// Input wrapped in double quotes becomes a quoted phrase.
/// Returns `None` when the input has no searchable terms.
pub fn build_fts_query(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let quoted = trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"');
    let inner = if quoted {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    };
    let mut terms = Vec::new();
    let mut current = String::new();
    for ch in inner.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            current.push(ch);
        } else if !current.is_empty() {
            terms.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        terms.push(current);
    }
    if terms.is_empty() {
        return None;
    }
    if quoted {
        Some(format!("\"{}\"", terms.join(" ")))
    } else {
        Some(
            terms
                .into_iter()
                .map(|term| format!("\"{term}\"*"))
                .collect::<Vec<_>>()
                .join(" "),
        )
    }
}

pub fn page_limit(limit: u32) -> u32 {
    if limit == 0 { 50 } else { limit.min(500) }
}
