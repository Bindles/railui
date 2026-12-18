use railui_core::Resource;

use crate::error::DataError;
use crate::sql::{
    contains_cjk, fts_table, parse_search, quote_ident, render_prefix_query, render_trigram_query,
    trigram_eligible,
};
use crate::types::{Sort, SortDir};

pub use crate::sql::build_fts_query as query_terms;

/// Name of the secondary FTS5 trigram table used for CJK substring search.
pub fn cjk_fts_table(table: &str) -> String {
    format!("railui_fts_{table}_cjk")
}

pub fn search_supported(resource: &Resource) -> bool {
    resource.has_searchable_fields()
}

#[derive(Debug, Clone)]
pub enum SearchPlan {
    /// No search input; list all rows.
    None,
    /// Search input with no terms (for example punctuation only); return no rows.
    NoTerms,
    /// Query an FTS5 table with a safe MATCH expression.
    Fts { table: String, query: String },
    /// Scan searchable columns with substring matches (short CJK terms or a
    /// database created before the CJK trigram index existed).
    Scan { terms: Vec<String> },
}

impl SearchPlan {
    /// Bound text parameters for the plan, in placeholder order.
    pub fn params(&self) -> Vec<String> {
        match self {
            SearchPlan::Fts { query, .. } => vec![query.clone()],
            SearchPlan::Scan { terms } => terms.clone(),
            SearchPlan::None | SearchPlan::NoTerms => Vec::new(),
        }
    }
}

/// Choose the search path for the parsed input.
///
/// Latin text keeps the unicode61 prefix index. Input with CJK characters uses
/// the trigram index when every term has at least three characters and that
/// index exists. Short CJK terms, or databases without the trigram index, use
/// a bound-parameter substring scan over the searchable columns.
pub fn plan_search(
    resource: &Resource,
    raw: &str,
    has_cjk_index: bool,
) -> Result<SearchPlan, DataError> {
    let Some(parsed) = parse_search(raw) else {
        return Ok(SearchPlan::NoTerms);
    };
    if parsed.terms.iter().any(|term| contains_cjk(term)) {
        if has_cjk_index && trigram_eligible(&parsed) {
            return Ok(SearchPlan::Fts {
                table: cjk_fts_table(&resource.table),
                query: render_trigram_query(&parsed),
            });
        }
        let terms = if parsed.quoted {
            vec![parsed.terms.join(" ")]
        } else {
            parsed.terms
        };
        return Ok(SearchPlan::Scan { terms });
    }
    Ok(SearchPlan::Fts {
        table: fts_table(&resource.table),
        query: render_prefix_query(&parsed),
    })
}

fn trash_filter_sql(resource: &Resource, trashed: bool) -> Result<Option<String>, DataError> {
    if !resource.soft_delete {
        return Ok(None);
    }
    let table = quote_ident(&resource.table)?;
    let column = format!("{table}.\"deleted_at\"");
    Ok(Some(if trashed {
        format!("{column} IS NOT NULL")
    } else {
        format!("{column} IS NULL")
    }))
}

fn combine_where(first: &str, second: Option<&str>) -> String {
    match second {
        Some(second) => format!("{first} AND {second}"),
        None => first.to_string(),
    }
}

pub fn count_sql(
    resource: &Resource,
    plan: &SearchPlan,
    trashed: bool,
) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let filter = trash_filter_sql(resource, trashed)?;
    match plan {
        SearchPlan::None => Ok(match &filter {
            Some(filter) => format!("SELECT COUNT(*) FROM {table} WHERE {filter}"),
            None => format!("SELECT COUNT(*) FROM {table}"),
        }),
        SearchPlan::NoTerms => Ok("SELECT 0".to_string()),
        SearchPlan::Fts { table: fts, .. } => match &filter {
            Some(filter) => Ok(format!(
                "SELECT COUNT(*) FROM \"{fts}\" JOIN {table} ON \"{fts}\".\"rowid\" = {table}.\"id\" WHERE \"{fts}\" MATCH ?1 AND {filter}"
            )),
            None => Ok(format!(
                "SELECT COUNT(*) FROM \"{fts}\" WHERE \"{fts}\" MATCH ?1"
            )),
        },
        SearchPlan::Scan { terms } => {
            let where_sql = combine_where(&scan_where_sql(resource, terms)?, filter.as_deref());
            Ok(format!("SELECT COUNT(*) FROM {table} WHERE {where_sql}"))
        }
    }
}

pub fn page_sql(
    resource: &Resource,
    columns_sql: &str,
    plan: &SearchPlan,
    sort: Option<&Sort>,
    trashed: bool,
) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let filter = trash_filter_sql(resource, trashed)?;
    match plan {
        SearchPlan::None => {
            let order = order_by_sql(resource, sort)?;
            Ok(match &filter {
                Some(filter) => format!(
                    "SELECT {columns_sql} FROM {table} WHERE {filter} ORDER BY {order} LIMIT ?1 OFFSET ?2"
                ),
                None => {
                    format!("SELECT {columns_sql} FROM {table} ORDER BY {order} LIMIT ?1 OFFSET ?2")
                }
            })
        }
        SearchPlan::NoTerms => Ok(format!(
            "SELECT {columns_sql} FROM {table} WHERE 0 LIMIT ?1 OFFSET ?2"
        )),
        SearchPlan::Fts { table: fts, .. } => {
            let order = match sort {
                Some(sort) => order_by_sql(resource, Some(sort))?,
                None => bm25_order_sql(resource, fts)?,
            };
            let filter_clause = match &filter {
                Some(filter) => format!(" AND {filter}"),
                None => String::new(),
            };
            Ok(format!(
                "SELECT {columns_sql} FROM {table} JOIN \"{fts}\" ON \"{fts}\".\"rowid\" = {table}.\"id\" WHERE \"{fts}\" MATCH ?1{filter_clause} ORDER BY {order} LIMIT ?2 OFFSET ?3"
            ))
        }
        SearchPlan::Scan { terms } => {
            let where_sql = combine_where(&scan_where_sql(resource, terms)?, filter.as_deref());
            let order = match sort {
                Some(sort) => order_by_sql(resource, Some(sort))?,
                None => scan_order_sql(resource, terms)?,
            };
            let limit_index = terms.len() + 1;
            let offset_index = terms.len() + 2;
            Ok(format!(
                "SELECT {columns_sql} FROM {table} WHERE {where_sql} ORDER BY {order} LIMIT ?{limit_index} OFFSET ?{offset_index}"
            ))
        }
    }
}

/// Explicit or default column order. Explicit sorts add `id` as a tiebreaker.
fn order_by_sql(resource: &Resource, sort: Option<&Sort>) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let Some(sort) = sort else {
        return Ok(format!("{table}.\"id\" DESC"));
    };
    let known = match sort.field.as_str() {
        "id" | "created_at" | "updated_at" => true,
        "deleted_at" | "restored_at" => resource.soft_delete,
        _ => resource.fields.iter().any(|f| f.name == sort.field),
    };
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

fn format_weight(weight: f64) -> String {
    let text = format!("{weight}");
    if text.contains('.') || text.contains('e') || text.contains('E') {
        text
    } else {
        format!("{text}.0")
    }
}

/// Weighted BM25 order for FTS matches. Weights follow the searchable field
/// order, matching the FTS5 table's column order. Lower BM25 is better.
fn bm25_order_sql(resource: &Resource, fts: &str) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let searchable = resource.searchable_fields();
    if searchable.is_empty() {
        return Ok(format!("{table}.\"id\" DESC"));
    }
    let weights = searchable
        .iter()
        .map(|field| format_weight(field.search_weight))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!(
        "bm25(\"{fts}\", {weights}) ASC, {table}.\"id\" DESC"
    ))
}

fn scan_where_sql(resource: &Resource, terms: &[String]) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let columns = resource
        .searchable_fields()
        .iter()
        .map(|field| quote_ident(&field.name).map(|column| format!("{table}.{column}")))
        .collect::<Result<Vec<_>, _>>()?;
    let mut clauses = Vec::with_capacity(terms.len());
    for (index, _) in terms.iter().enumerate() {
        let param = index + 1;
        let matches = columns
            .iter()
            .map(|column| format!("instr(lower({column}), lower(?{param})) > 0"))
            .collect::<Vec<_>>();
        clauses.push(format!("({})", matches.join(" OR ")));
    }
    Ok(clauses.join(" AND "))
}

/// Coarse weighted match score for the scan fallback: each matching field
/// contributes its search weight once per query term.
fn scan_order_sql(resource: &Resource, terms: &[String]) -> Result<String, DataError> {
    let table = quote_ident(&resource.table)?;
    let searchable = resource.searchable_fields();
    if searchable.is_empty() {
        return Ok(format!("{table}.\"id\" DESC"));
    }
    let mut parts = Vec::with_capacity(terms.len() * searchable.len());
    for (index, _) in terms.iter().enumerate() {
        let param = index + 1;
        for field in &searchable {
            let column = quote_ident(&field.name)?;
            let weight = format_weight(field.search_weight);
            parts.push(format!(
                "CASE WHEN instr(lower({table}.{column}), lower(?{param})) > 0 THEN {weight} ELSE 0.0 END"
            ));
        }
    }
    Ok(format!("({}) DESC, {table}.\"id\" DESC", parts.join(" + ")))
}
