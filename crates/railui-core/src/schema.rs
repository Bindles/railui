use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::error::ValidationError;

pub const SYSTEM_FIELDS: [&str; 5] = [
    "id",
    "created_at",
    "updated_at",
    "deleted_at",
    "restored_at",
];
pub const DEFAULT_SEARCH_WEIGHT: f64 = 1.0;

fn default_search_weight() -> f64 {
    DEFAULT_SEARCH_WEIGHT
}

fn is_default_search_weight(weight: &f64) -> bool {
    *weight == DEFAULT_SEARCH_WEIGHT
}

fn is_false(value: &bool) -> bool {
    !*value
}

const RUST_KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "true", "try", "type",
    "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    Text,
    LongText,
    Integer,
    Float,
    Boolean,
    DateTime,
}

impl FieldType {
    pub const ALL: [FieldType; 6] = [
        FieldType::Text,
        FieldType::LongText,
        FieldType::Integer,
        FieldType::Float,
        FieldType::Boolean,
        FieldType::DateTime,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FieldType::Text => "text",
            FieldType::LongText => "long_text",
            FieldType::Integer => "integer",
            FieldType::Float => "float",
            FieldType::Boolean => "boolean",
            FieldType::DateTime => "datetime",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|ty| ty.as_str() == value)
    }

    pub fn sql_type(self) -> &'static str {
        match self {
            FieldType::Text | FieldType::LongText | FieldType::DateTime => "TEXT",
            FieldType::Integer | FieldType::Boolean => "INTEGER",
            FieldType::Float => "REAL",
        }
    }

    pub fn is_text_like(self) -> bool {
        matches!(self, FieldType::Text | FieldType::LongText)
    }

    pub fn default_in_list(self) -> bool {
        !matches!(self, FieldType::LongText)
    }
}

impl fmt::Display for FieldType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: FieldType,
    pub required: bool,
    pub unique: bool,
    pub searchable: bool,
    pub in_list: bool,
    pub search_weight: f64,
    pub references: Option<String>,
    pub display_field: Option<String>,
    pub label: Option<String>,
    pub default: Option<Value>,
}

impl Field {
    /// The display label: explicit label if set, otherwise a title-cased field name.
    pub fn display_label(&self) -> String {
        match &self.label {
            Some(label) if !label.trim().is_empty() => label.clone(),
            _ => humanize(&self.name),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldDef {
    name: String,
    #[serde(rename = "type")]
    ty: FieldType,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    unique: bool,
    #[serde(default)]
    searchable: bool,
    #[serde(default)]
    in_list: Option<bool>,
    #[serde(default = "default_search_weight")]
    search_weight: f64,
    #[serde(default)]
    references: Option<String>,
    #[serde(default)]
    display_field: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    default: Option<Value>,
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let def = FieldDef::deserialize(deserializer)?;
        Ok(Field {
            name: def.name,
            ty: def.ty,
            required: def.required,
            unique: def.unique,
            searchable: def.searchable,
            in_list: def.in_list.unwrap_or_else(|| def.ty.default_in_list()),
            search_weight: def.search_weight,
            references: def.references,
            display_field: def.display_field,
            label: def.label,
            default: def.default.filter(|v| !v.is_null()),
        })
    }
}

impl Serialize for Field {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct FieldOut<'a> {
            name: &'a str,
            #[serde(rename = "type")]
            ty: FieldType,
            required: bool,
            unique: bool,
            searchable: bool,
            in_list: bool,
            #[serde(skip_serializing_if = "is_default_search_weight")]
            search_weight: f64,
            #[serde(skip_serializing_if = "Option::is_none")]
            references: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            display_field: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            label: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            default: Option<&'a Value>,
        }
        FieldOut {
            name: &self.name,
            ty: self.ty,
            required: self.required,
            unique: self.unique,
            searchable: self.searchable,
            in_list: self.in_list,
            search_weight: self.search_weight,
            references: self.references.as_deref(),
            display_field: self.display_field.as_deref(),
            label: self.label.as_deref(),
            default: self.default.as_ref(),
        }
        .serialize(serializer)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    pub name: String,
    pub table: String,
    pub fields: Vec<Field>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub soft_delete: bool,
}

impl Resource {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }

    pub fn list_fields(&self) -> Vec<&Field> {
        self.fields.iter().filter(|f| f.in_list).collect::<Vec<_>>()
    }

    pub fn searchable_fields(&self) -> Vec<&Field> {
        self.fields
            .iter()
            .filter(|f| f.searchable)
            .collect::<Vec<_>>()
    }

    pub fn has_searchable_fields(&self) -> bool {
        self.fields.iter().any(|f| f.searchable)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    pub version: u32,
    pub resources: Vec<Resource>,
}

impl Schema {
    pub fn empty() -> Self {
        Self {
            version: 1,
            resources: Vec::new(),
        }
    }

    pub fn from_json_str(input: &str) -> Result<Schema, Vec<ValidationError>> {
        let schema: Schema = serde_json::from_str(input).map_err(|err| {
            vec![ValidationError::new(
                "RAILUI_SCHEMA_JSON",
                "schema.json",
                format!("invalid schema JSON: {err}"),
            )]
        })?;
        match validate_schema(&schema) {
            Ok(()) => Ok(schema),
            Err(errors) => Err(errors),
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        let mut out = serde_json::to_string_pretty(self)?;
        out.push('\n');
        Ok(out)
    }

    pub fn resource(&self, name: &str) -> Option<&Resource> {
        self.resources.iter().find(|r| r.name == name)
    }

    pub fn resource_by_table(&self, table: &str) -> Option<&Resource> {
        self.resources.iter().find(|r| r.table == table)
    }

    /// Resolve a relation field's target resource and joined display field.
    /// Explicit `display_field` values win; otherwise the target's first
    /// text or long_text field is used. Returns `None` when the reference or
    /// display field is absent or not text-like.
    pub fn relation_target<'a>(&'a self, field: &Field) -> Option<(&'a Resource, &'a Field)> {
        let target = self.resource(field.references.as_deref()?)?;
        let display = match &field.display_field {
            Some(name) => target.field(name)?,
            None => target.fields.iter().find(|f| f.ty.is_text_like())?,
        };
        display.ty.is_text_like().then_some((target, display))
    }
}

/// Record key that holds the joined display value for a relation field.
pub fn relation_display_key(field_name: &str) -> String {
    format!("railui_display_{field_name}")
}

pub fn is_snake_case(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 63
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub fn is_pascal_case(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) if first.is_ascii_uppercase() => chars.all(|c| c.is_ascii_alphanumeric()),
        _ => false,
    }
}

pub fn is_reserved_field_name(name: &str) -> bool {
    SYSTEM_FIELDS.contains(&name) || RUST_KEYWORDS.contains(&name)
}

pub fn is_internal_name(name: &str) -> bool {
    name.starts_with("sqlite_") || name.starts_with("railui_")
}

/// Convert a singular PascalCase resource name to a plural snake_case table name.
pub fn resource_name_to_table(name: &str) -> String {
    let mut out = String::new();
    for (index, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if index > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out.push('s');
    out
}

/// Title-case a snake_case name for display.
pub fn humanize(name: &str) -> String {
    name.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn default_matches_type(ty: FieldType, value: &Value) -> bool {
    match ty {
        FieldType::Text | FieldType::LongText | FieldType::DateTime => value.is_string(),
        FieldType::Integer => value.as_i64().is_some(),
        FieldType::Float => value.as_f64().is_some_and(f64::is_finite),
        FieldType::Boolean => value.is_boolean(),
    }
}

pub fn validate_field(field: &Field, path: &str, errors: &mut Vec<ValidationError>) {
    if !is_snake_case(&field.name) || is_internal_name(&field.name) {
        errors.push(ValidationError::new(
            "RAILUI_FIELD_NAME",
            format!("{path}.name"),
            format!(
                "field name `{}` must be snake_case, at most 63 bytes, and not start with sqlite_ or railui_",
                field.name
            ),
        ));
    }
    if is_reserved_field_name(&field.name) {
        errors.push(ValidationError::new(
            "RAILUI_FIELD_RESERVED",
            format!("{path}.name"),
            format!("field name `{}` is reserved", field.name),
        ));
    }
    if field.searchable && !field.ty.is_text_like() {
        errors.push(ValidationError::new(
            "RAILUI_FIELD_SEARCHABLE",
            format!("{path}.searchable"),
            format!(
                "`searchable` is only valid on text and long_text fields, not {}",
                field.ty
            ),
        ));
    }
    if !field.search_weight.is_finite() || field.search_weight <= 0.0 {
        errors.push(ValidationError::new(
            "RAILUI_FIELD_SEARCH_WEIGHT",
            format!("{path}.search_weight"),
            "search_weight must be a finite number greater than 0",
        ));
    } else if field.search_weight != DEFAULT_SEARCH_WEIGHT && !field.searchable {
        errors.push(ValidationError::new(
            "RAILUI_FIELD_SEARCH_WEIGHT",
            format!("{path}.search_weight"),
            "search_weight is only valid on searchable fields",
        ));
    }
    if let Some(references) = &field.references {
        if field.ty != FieldType::Integer {
            errors.push(ValidationError::new(
                "RAILUI_FIELD_REFERENCES",
                format!("{path}.references"),
                format!(
                    "`references` is only valid on integer fields, not {}",
                    field.ty
                ),
            ));
        }
        if !is_pascal_case(references) || references == "Self" {
            errors.push(ValidationError::new(
                "RAILUI_FIELD_REFERENCES",
                format!("{path}.references"),
                format!("`references` must be a resource name like Author, not `{references}`"),
            ));
        }
    } else if field.display_field.is_some() {
        errors.push(ValidationError::new(
            "RAILUI_FIELD_REFERENCES",
            format!("{path}.display_field"),
            "`display_field` is only valid on a field with `references`",
        ));
    }
    if let Some(display_field) = &field.display_field {
        if !is_snake_case(display_field) {
            errors.push(ValidationError::new(
                "RAILUI_FIELD_REFERENCES",
                format!("{path}.display_field"),
                format!("`display_field` must be snake_case, not `{display_field}`"),
            ));
        }
    }
    if let Some(label) = &field.label {
        if label.trim().is_empty() {
            errors.push(ValidationError::new(
                "RAILUI_FIELD_LABEL",
                format!("{path}.label"),
                "label must not be empty",
            ));
        }
    }
    if let Some(default) = &field.default {
        if !default_matches_type(field.ty, default) {
            errors.push(ValidationError::new(
                "RAILUI_FIELD_DEFAULT",
                format!("{path}.default"),
                format!("default value does not match field type {}", field.ty),
            ));
        }
    }
}

pub fn validate_resource(resource: &Resource, path: &str, errors: &mut Vec<ValidationError>) {
    if !is_pascal_case(&resource.name) || resource.name == "Self" {
        errors.push(ValidationError::new(
            "RAILUI_RESOURCE_NAME",
            format!("{path}.name"),
            format!(
                "resource name `{}` must be PascalCase letters and digits, for example Post",
                resource.name
            ),
        ));
    }
    if !is_snake_case(&resource.table) || is_internal_name(&resource.table) {
        errors.push(ValidationError::new(
            "RAILUI_RESOURCE_TABLE",
            format!("{path}.table"),
            format!(
                "table name `{}` must be snake_case, at most 63 bytes, and not start with sqlite_ or railui_",
                resource.table
            ),
        ));
    }
    if resource.fields.is_empty() {
        errors.push(ValidationError::new(
            "RAILUI_FIELDS_EMPTY",
            format!("{path}.fields"),
            "a resource needs at least one declared field",
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for (index, field) in resource.fields.iter().enumerate() {
        let field_path = format!("{path}.fields[{index}]");
        validate_field(field, &field_path, errors);
        if !seen.insert(field.name.as_str()) {
            errors.push(ValidationError::new(
                "RAILUI_FIELD_DUPLICATE",
                format!("{field_path}.name"),
                format!("duplicate field `{}`", field.name),
            ));
        }
    }
}

/// Validate schema structure, resource names, and field rules without checking
/// cross-resource relation targets. Codegen uses this while parsing CLI field
/// specs before the full project schema is available.
pub fn validate_schema_local(schema: &Schema) -> Result<(), Vec<ValidationError>> {
    let mut errors = Vec::new();
    if schema.version != 1 {
        errors.push(ValidationError::new(
            "RAILUI_SCHEMA_VERSION",
            "schema.json.version",
            format!("unsupported schema version {}; expected 1", schema.version),
        ));
    }
    let mut names = std::collections::BTreeSet::new();
    let mut tables = std::collections::BTreeSet::new();
    for (index, resource) in schema.resources.iter().enumerate() {
        let path = format!("resources[{index}]");
        validate_resource(resource, &path, &mut errors);
        if !names.insert(resource.name.as_str()) {
            errors.push(ValidationError::new(
                "RAILUI_RESOURCE_DUPLICATE",
                format!("{path}.name"),
                format!("duplicate resource `{}`", resource.name),
            ));
        }
        if !tables.insert(resource.table.as_str()) {
            errors.push(ValidationError::new(
                "RAILUI_TABLE_DUPLICATE",
                format!("{path}.table"),
                format!("duplicate table `{}`", resource.table),
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

pub fn validate_schema(schema: &Schema) -> Result<(), Vec<ValidationError>> {
    let mut errors = match validate_schema_local(schema) {
        Ok(()) => Vec::new(),
        Err(errors) => errors,
    };
    for (r_index, resource) in schema.resources.iter().enumerate() {
        for (f_index, field) in resource.fields.iter().enumerate() {
            let Some(target_name) = &field.references else {
                continue;
            };
            let path = format!("resources[{r_index}].fields[{f_index}]");
            let Some(target) = schema.resource(target_name) else {
                errors.push(ValidationError::new(
                    "RAILUI_FIELD_REFERENCES",
                    format!("{path}.references"),
                    format!(
                        "field `{}` references unknown resource `{target_name}`",
                        field.name
                    ),
                ));
                continue;
            };
            match &field.display_field {
                Some(display_name) => match target.field(display_name) {
                    None => errors.push(ValidationError::new(
                        "RAILUI_FIELD_REFERENCES",
                        format!("{path}.display_field"),
                        format!(
                            "display_field `{display_name}` does not exist on resource `{}`",
                            target.name
                        ),
                    )),
                    Some(display) if !display.ty.is_text_like() => errors.push(
                        ValidationError::new(
                            "RAILUI_FIELD_REFERENCES",
                            format!("{path}.display_field"),
                            format!(
                                "display_field `{display_name}` on resource `{}` must be text or long_text, not {}",
                                target.name, display.ty
                            ),
                        ),
                    ),
                    _ => {}
                },
                None => {
                    if !target.fields.iter().any(|f| f.ty.is_text_like()) {
                        errors.push(ValidationError::new(
                            "RAILUI_FIELD_REFERENCES",
                            format!("{path}.references"),
                            format!(
                                "resource `{}` has no text or long_text field for joined display; add one to the target resource",
                                target.name
                            ),
                        ));
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
