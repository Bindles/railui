use railui_core::{Resource, Schema, relation_display_key};

use crate::error::DataError;

pub use railui_core::SYSTEM_FIELDS;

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
    let mut names = Vec::with_capacity(resource.fields.len() + 5);
    names.push("id".to_string());
    names.extend(resource.fields.iter().map(|f| f.name.clone()));
    names.push("created_at".to_string());
    names.push("updated_at".to_string());
    if resource.soft_delete {
        names.push("deleted_at".to_string());
        names.push("restored_at".to_string());
    }
    names
}

pub fn select_columns_sql(schema: &Schema, resource: &Resource) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let mut cols = Vec::with_capacity(resource.fields.len() * 2 + 4);
    cols.push(format!("{table}.\"id\""));
    for field in &resource.fields {
        let column = quote_ident(&field.name)?;
        cols.push(format!("{table}.{column}"));
    }
    for field in &resource.fields {
        if field.references.is_none() {
            continue;
        }
        validate_field_ident(&field.name)?;
        let (target, display) = schema.relation_target(field).ok_or_else(|| {
            DataError::UnsafeIdentifier(format!("invalid relation `{}`", field.name))
        })?;
        let target_table = quote_ident(&target.table)?;
        let display_col = quote_ident(&display.name)?;
        let field_col = quote_ident(&field.name)?;
        let ref_alias = format!("\"railui_ref_{}\"", field.name);
        let display_alias = relation_display_key(&field.name);
        cols.push(format!(
            "(SELECT {ref_alias}.{display_col} FROM {target_table} AS {ref_alias} WHERE {ref_alias}.\"id\" = {table}.{field_col}) AS \"{display_alias}\""
        ));
    }
    cols.push(format!("{table}.\"created_at\""));
    cols.push(format!("{table}.\"updated_at\""));
    if resource.soft_delete {
        cols.push(format!("{table}.\"deleted_at\""));
        cols.push(format!("{table}.\"restored_at\""));
    }
    Ok(cols.join(", "))
}

/// One parsed search input: either an unquoted set of terms joined with AND,
/// or a quoted phrase (keeping the original terms and whether quotes were used).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchTerms {
    pub quoted: bool,
    pub terms: Vec<String>,
}

/// Parse arbitrary user search text into safe terms.
///
/// Terms are runs of Unicode alphanumeric characters or underscores. Input
/// wrapped in double quotes is marked as a phrase. Returns `None` when there
/// are no searchable terms.
pub fn parse_search(input: &str) -> Option<SearchTerms> {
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
    Some(SearchTerms { quoted, terms })
}

/// Build a safe unicode61 FTS5 MATCH expression: quoted prefix tokens joined
/// with an implicit AND, or a quoted phrase.
pub fn render_prefix_query(search: &SearchTerms) -> String {
    if search.quoted {
        format!("\"{}\"", search.terms.join(" "))
    } else {
        search
            .terms
            .iter()
            .map(|term| format!("\"{term}\"*"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Build a safe trigram FTS5 MATCH expression. Trigram tokens search for a
/// substring instead of a prefix, so terms are quoted without a trailing `*`.
pub fn render_trigram_query(search: &SearchTerms) -> String {
    if search.quoted {
        format!("\"{}\"", search.terms.join(" "))
    } else {
        search
            .terms
            .iter()
            .map(|term| format!("\"{term}\""))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Return true when a Unicode scalar is in a CJK script range that unicode61
/// keeps as one token but users commonly search as a substring.
pub fn is_cjk_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x11FF
            | 0x3040..=0x30FF
            | 0x3100..=0x31BF
            | 0x31F0..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFF66..=0xFF9F
            | 0x20000..=0x2FA1F
            | 0x30000..=0x3134A
            | 0x31350..=0x323AF
    )
}

pub fn contains_cjk(value: &str) -> bool {
    value.chars().any(is_cjk_char)
}

/// FTS5 trigram tokenizes each 3-character sequence. A query can use it only
/// when every term has at least 3 characters; shorter terms fall back to a
/// substring scan that also supports legacy databases without the CJK index.
pub fn trigram_eligible(search: &SearchTerms) -> bool {
    if search.terms.is_empty() {
        return false;
    }
    if search.quoted {
        search.terms.join(" ").chars().count() >= 3
    } else {
        search.terms.iter().all(|term| term.chars().count() >= 3)
    }
}

/// Turn arbitrary user search text into a safe FTS5 MATCH expression.
///
/// Normal input becomes quoted prefix tokens joined with an implicit AND.
/// Input wrapped in double quotes becomes a quoted phrase.
/// Returns `None` when the input has no searchable terms.
pub fn build_fts_query(input: &str) -> Option<String> {
    parse_search(input).map(|search| render_prefix_query(&search))
}

pub fn page_limit(limit: u32) -> u32 {
    if limit == 0 { 50 } else { limit.min(500) }
}
